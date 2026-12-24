use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

use laravel::context::Context;
use laravel::foundation::LogLayers;
use sentry::integrations::tracing::{BreadcrumbLayer, SpanLayer};
use sentry::{Hub, HubSwitchGuard, Scope};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Metadata, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::{LevelFilter, dynamic_filter_fn, filter_fn};
use tracing_subscriber::layer;
use tracing_subscriber::registry::LookupSpan;

use crate::client::{current_hub, process_hub};
use crate::config::Settings;

// The framework opens this span before the global middleware run, so the request's transaction
// is started by `capture_request` instead.
const REQUEST_SPAN: (&str, &str) = ("laravel::request", "request");

// The framework runs a job, settles it and reports its error inside this span.
const JOB_SPAN: (&str, &str) = ("laravel::queue", "job");

// Work that no request, job or command waits for, so it shares nothing with what started it. The
// framework reports its error inside these spans too.
const DETACHED_SPANS: [(&str, &str); 3] = [
    ("laravel::task", "background"),
    ("laravel::schedule", "scheduled_task"),
    ("laravel::tick", "tick"),
];

// The connection whose jobs run where they are dispatched, which receives their error.
const INLINE_CONNECTION: &str = "sync";

pub(crate) fn add_layers(logging: &mut LogLayers, settings: &Settings, application_hub: &Arc<Hub>) {
    logging.layer(work_layer(application_hub));

    if settings.breadcrumbs_logs {
        logging.layer(BreadcrumbLayer::new().with_filter(filter_fn(|metadata| {
            metadata.is_event() && is_breadcrumb_level(*metadata.level())
        })));
    }

    if settings.traces() {
        logging.layer(
            SpanLayer::new().with_filter(dynamic_filter_fn(|metadata, _| {
                is_traced_span(metadata) && inside_transaction()
            })),
        );
    }
}

// Without the hint, the layer would turn on every `debug` and `trace` line in the process.
fn work_layer<S>(application_hub: &Arc<Hub>) -> impl Layer<S> + use<S>
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    let layer = WorkHubLayer {
        application_hub: Arc::clone(application_hub),
    };

    layer.with_filter(filter_fn(is_work_span).with_max_level_hint(LevelFilter::INFO))
}

// Errors are reported by the error handler already; as breadcrumbs too they would repeat.
fn is_breadcrumb_level(level: tracing::Level) -> bool {
    level == tracing::Level::WARN || level == tracing::Level::INFO
}

fn is_traced_span(metadata: &Metadata<'_>) -> bool {
    metadata.is_span()
        && *metadata.level() <= tracing::Level::INFO
        && span_key(metadata) != REQUEST_SPAN
        && !is_detached(metadata)
}

fn inside_transaction() -> bool {
    Hub::current().configure_scope(|scope| scope.get_span().is_some())
}

fn is_work_span(metadata: &Metadata<'_>) -> bool {
    metadata.is_span()
        && (span_key(metadata) == REQUEST_SPAN
            || span_key(metadata) == JOB_SPAN
            || is_detached(metadata))
}

fn is_detached(metadata: &Metadata<'_>) -> bool {
    DETACHED_SPANS.contains(&span_key(metadata))
}

fn span_key<'a>(metadata: &Metadata<'a>) -> (&'a str, &'a str) {
    (metadata.target(), metadata.name())
}

/// The hub of the request being handled, which the rest of its response keeps after the middleware
/// return: a streamed body, and the framework's line about the request.
pub(crate) fn request_hub(application_hub: &Arc<Hub>) -> Arc<Hub> {
    let current = current_hub(application_hub);
    let in_work = ENTERED_WORK.with_borrow(|entered| !entered.is_empty());

    if in_work && !Arc::ptr_eq(&current, application_hub) {
        current
    } else {
        Arc::new(Hub::new_from_top(application_hub))
    }
}

/// Gives each request, each job a worker runs, and each piece of detached work a Sentry hub of its
/// own, wherever its future is polled, so its events don't carry the breadcrumbs of other work that
/// ran on the same thread.
///
/// It holds the hub rather than a `Sentry`: the logger may never be dropped, and would keep the
/// `Sentry` from sending what is queued when the application stops.
struct WorkHubLayer {
    application_hub: Arc<Hub>,
}

struct WorkHub(Arc<Hub>);

thread_local! {
    static ENTERED_WORK: RefCell<Vec<(Id, HubSwitchGuard)>> = const { RefCell::new(Vec::new()) };
}

impl<S> Layer<S> for WorkHubLayer
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: layer::Context<'_, S>) {
        let metadata = attributes.metadata();
        let parent = if span_key(metadata) == REQUEST_SPAN {
            Arc::clone(&self.application_hub)
        } else if is_detached(metadata) {
            process_hub(&self.application_hub)
        } else if runs_inline(attributes) {
            return;
        } else {
            current_hub(&self.application_hub)
        };
        let Some(span) = context.span(id) else {
            return;
        };

        let hub = Hub::new_from_top(parent);
        hub.configure_scope(Scope::clear_breadcrumbs);
        span.extensions_mut().insert(WorkHub(Arc::new(hub)));
    }

    fn on_enter(&self, id: &Id, context: layer::Context<'_, S>) {
        let Some(span) = context.span(id) else {
            return;
        };

        if let Some(WorkHub(hub)) = span.extensions().get::<WorkHub>() {
            let guard = HubSwitchGuard::new(Arc::clone(hub));
            ENTERED_WORK.with_borrow_mut(|entered| entered.push((id.clone(), guard)));
        }
    }

    fn on_exit(&self, id: &Id, _: layer::Context<'_, S>) {
        let left = ENTERED_WORK.with_borrow_mut(|entered| {
            let position = entered.iter().rposition(|(work, _)| work == id)?;
            Some(entered.remove(position))
        });
        drop(left);
    }
}

/// Whether the job is part of the work that dispatched it, so it shares that work's hub.
fn runs_inline(attributes: &Attributes<'_>) -> bool {
    let mut connection = InlineConnection(false);
    attributes.record(&mut connection);

    connection.0 || Context::current().is_some_and(|context| context.is_request())
}

struct InlineConnection(bool);

impl Visit for InlineConnection {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "connection" {
            self.0 = value == INLINE_CONNECTION;
        }
    }

    fn record_debug(&mut self, _: &Field, _: &dyn fmt::Debug) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_info_and_warn_lines_become_breadcrumbs() {
        assert!(is_breadcrumb_level(tracing::Level::INFO));
        assert!(is_breadcrumb_level(tracing::Level::WARN));
        assert!(!is_breadcrumb_level(tracing::Level::ERROR));
        assert!(!is_breadcrumb_level(tracing::Level::DEBUG));
    }

    #[test]
    fn the_work_layer_leaves_the_log_level_alone() {
        let layer = work_layer::<tracing_subscriber::Registry>(&Hub::current());

        assert_eq!(layer.max_level_hint(), Some(LevelFilter::INFO));
    }
}
