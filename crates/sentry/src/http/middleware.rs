use std::sync::Arc;

use laravel::http::{Next, Request, Response, StatusCode, middleware};
use sentry::protocol::{IpAddress, SpanStatus};
use sentry::{Hub, SentryFutureExt, TransactionContext, TransactionOrSpan};

use crate::client::Sentry;
use crate::logging::request_hub;
use crate::request::{mask_token_segments, request_data};

#[derive(Clone)]
struct RequestHub(Arc<Hub>);

/// Gives each request a Sentry hub of its own, so errors reported while it's handled carry its
/// method, URL, headers and query, and, with tracing on, records the request as a transaction.
///
/// [`SentryServiceProvider`](crate::SentryServiceProvider) adds it to the global middleware when
/// `SENTRY_DSN` is set. It reads the request's headers and query string, never its body.
#[middleware]
pub async fn capture_request(mut request: Request, next: Next) -> Response {
    let Some(sentry) = Sentry::current() else {
        return next.run(request).await;
    };
    let settings = sentry.settings();
    let name = format!(
        "{} {}",
        request.method(),
        mask_token_segments(request.path())
    );
    let data = request_data(&request, settings.send_default_pii);
    let ip = settings.send_default_pii.then(|| request.ip());
    let request_id = request.id().map(str::to_owned);

    let hub = request_hub(sentry.application_hub());
    let transaction = settings.traces().then(|| {
        let headers = request
            .headers()
            .iter()
            .filter_map(|(name, value)| Some((name.as_str(), value.to_str().ok()?)));
        let context = trace_context(&name, headers);
        let transaction = hub.start_transaction(context);
        transaction.set_request(data.clone());
        transaction
    });

    hub.configure_scope(|scope| {
        scope.set_transaction(Some(&name));
        if let Some(id) = &request_id {
            scope.set_tag("request_id", id);
        }
        if let Some(transaction) = &transaction {
            scope.set_span(Some(TransactionOrSpan::from(transaction.clone())));
        }
        scope.add_event_processor(move |mut event| {
            event.request.get_or_insert_with(|| data.clone());
            if let Some(ip) = ip {
                event
                    .user
                    .get_or_insert_default()
                    .ip_address
                    .get_or_insert(IpAddress::Exact(ip));
            }
            Some(event)
        });
    });

    request
        .extensions_mut()
        .insert(RequestHub(Arc::clone(&hub)));
    let response = next.run(request).bind_hub(hub).await;

    if let Some(transaction) = transaction {
        transaction.set_status(span_status(response.status()));
        transaction.set_data(
            "http.response.status_code",
            response.status().as_u16().into(),
        );
        transaction.finish();
    }

    response
}

/// Names the request's events and transaction after its route, as in `GET /users/{user}`, so
/// requests to the same route are grouped together.
///
/// [`SentryServiceProvider`](crate::SentryServiceProvider) adds it to the `web` and `api` groups,
/// which run after routing.
#[middleware]
pub async fn name_transaction(request: Request, next: Next) -> Response {
    if let (Some(RequestHub(hub)), Some(route)) =
        (request.extension::<RequestHub>(), request.current_route())
    {
        let name = format!("{} {}", request.method(), route.uri());
        hub.configure_scope(|scope| {
            scope.set_transaction(Some(&name));
            if let Some(span) = scope.get_span() {
                span.set_name(&name);
            }
        });
    }

    next.run(request).await
}

// The caller's trace is continued, but its sampling decision is not trusted: a client could send
// `sentry-trace: ...-1` on every request to have them all traced, past `SENTRY_TRACES_SAMPLE_RATE`.
fn trace_context<'a>(
    name: &str,
    headers: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> TransactionContext {
    let mut context = TransactionContext::continue_from_headers(name, "http.server", headers);
    context.set_sampled(None);
    context
}

fn span_status(status: StatusCode) -> SpanStatus {
    match status.as_u16() {
        100..400 => SpanStatus::Ok,
        401 => SpanStatus::Unauthenticated,
        403 => SpanStatus::PermissionDenied,
        404 => SpanStatus::NotFound,
        409 => SpanStatus::AlreadyExists,
        429 => SpanStatus::ResourceExhausted,
        499 => SpanStatus::Cancelled,
        400..500 => SpanStatus::InvalidArgument,
        501 => SpanStatus::Unimplemented,
        503 => SpanStatus::Unavailable,
        504 => SpanStatus::DeadlineExceeded,
        500..600 => SpanStatus::InternalError,
        _ => SpanStatus::UnknownError,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_callers_trace_is_continued_without_its_sampling_decision() {
        let trace_id = "4bf92f3577b34da6a3ce929d0e0e4736";
        let header = format!("{trace_id}-00f067aa0ba902b7-1");

        let context = trace_context("GET /", [("sentry-trace", header.as_str())]);

        assert_eq!(context.trace_id().to_string(), trace_id);
        assert_eq!(context.sampled(), None);
    }

    #[test]
    fn statuses_map_to_span_statuses() {
        assert_eq!(span_status(StatusCode::OK), SpanStatus::Ok);
        assert_eq!(span_status(StatusCode::FOUND), SpanStatus::Ok);
        assert_eq!(span_status(StatusCode::NOT_FOUND), SpanStatus::NotFound);
        assert_eq!(
            span_status(StatusCode::UNPROCESSABLE_ENTITY),
            SpanStatus::InvalidArgument
        );
        assert_eq!(
            span_status(StatusCode::SERVICE_UNAVAILABLE),
            SpanStatus::Unavailable
        );
        assert_eq!(
            span_status(StatusCode::INTERNAL_SERVER_ERROR),
            SpanStatus::InternalError
        );
    }
}
