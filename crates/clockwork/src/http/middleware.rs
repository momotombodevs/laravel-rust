use std::collections::BTreeMap;

use laravel::config::Section;
use laravel::http::{HeaderMap, Next, Request, Response, middleware};

use crate::collector::Collector;
use crate::config::ClockworkConfig;
use crate::id::RequestId;
use crate::metadata::{CLOCKWORK_VERSION, Recorded, RequestMetadata, truncated};
use crate::storage::RequestStore;

const REDACTED: &str = "[redacted]";
const SECRET_HEADERS: [&str; 2] = ["cookie", "set-cookie"];
const SECRET_HEADER_WORDS: [&str; 11] = [
    "auth",
    "credential",
    "jwt",
    "token",
    "secret",
    "password",
    "key",
    "session",
    "csrf",
    "xsrf",
    "signature",
];

// They repeat a URL, whose query string may hold a token.
const URL_HEADERS: [&str; 5] = [
    "referer",
    "x-forwarded-uri",
    "x-original-uri",
    "x-original-url",
    "x-rewrite-url",
];

/// Records each request and adds the `X-Clockwork-Id` and `X-Clockwork-Version` headers that the
/// Clockwork extension reads.
///
/// The service provider adds it to the global middleware only while Clockwork is enabled. To stop
/// recording in an application that enabled it, remove it in `src/app.rs`:
/// `middleware.remove::<laravel_clockwork::record_clockwork_request>();`
#[middleware]
pub async fn record_clockwork_request(
    config: Section<ClockworkConfig>,
    request: Request,
    next: Next,
) -> Response {
    if is_clockwork_path(request.path()) {
        return next.run(request).await;
    }

    let started = laravel::now().timestamp();
    let id = RequestId::generate(started);
    let collector = Collector::new(started.as_duration().as_secs_f64(), config.max_entries);
    let method = request.method().to_string();
    let url = request.url();
    let uri = request.path().to_owned();
    let headers = recorded_headers(request.headers());

    let response = collector.collect(next.run(request)).await;

    let collected = collector.take();
    let metadata = RequestMetadata::from(Recorded {
        id: id.clone(),
        time: collector.started_at(),
        method,
        url,
        uri,
        headers,
        response_status: response.status().as_u16(),
        response_duration_ms: collector.elapsed().as_secs_f64() * 1000.0,
        database_queries: collected.database_queries,
        log: collected.log,
    });

    let stored = match RequestStore::open() {
        Ok(store) => store.save(&metadata, config.storage_max_requests).await,
        Err(error) => Err(error),
    };
    match stored {
        Ok(()) => response
            .with_header("x-clockwork-id", id.as_str())
            .with_header("x-clockwork-version", CLOCKWORK_VERSION),
        Err(error) => {
            tracing::warn!(error = %error, "Clockwork could not store the request");
            response
        }
    }
}

fn is_clockwork_path(path: &str) -> bool {
    path == "/__clockwork" || path.starts_with("/__clockwork/")
}

fn recorded_headers(headers: &HeaderMap) -> BTreeMap<String, Vec<String>> {
    let mut recorded: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, value) in headers {
        let name = name.as_str();
        let value = if is_secret_header(name) {
            REDACTED.to_owned()
        } else {
            match value.to_str() {
                Ok(url) if URL_HEADERS.contains(&name) => truncated(without_query(url)),
                Ok(value) => truncated(value),
                Err(_) => REDACTED.to_owned(),
            }
        };
        recorded.entry(name.to_owned()).or_default().push(value);
    }
    recorded
}

fn without_query(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or_default()
}

fn is_secret_header(name: &str) -> bool {
    SECRET_HEADERS.contains(&name) || SECRET_HEADER_WORDS.iter().any(|word| name.contains(word))
}

#[cfg(test)]
mod tests {
    use laravel::http::HeaderValue;

    use super::*;

    #[test]
    fn redacts_credentials_cookies_and_tokens() {
        let mut headers = HeaderMap::new();
        for (name, value) in [
            ("authorization", "Bearer abc"),
            ("proxy-authorization", "Basic abc"),
            ("cookie", "laravel_session=abc"),
            ("x-api-key", "abc"),
            ("x-csrf-token", "abc"),
            ("x-xsrf-token", "abc"),
            ("x-clockwork-auth", "abc"),
            ("x-amz-security-token", "abc"),
            ("accept", "text/html"),
        ] {
            headers.append(name, HeaderValue::from_static(value));
        }

        let recorded = recorded_headers(&headers);

        assert_eq!(recorded["accept"], ["text/html"]);
        for (name, values) in &recorded {
            if name != "accept" {
                assert_eq!(values, &[REDACTED], "{name} was not redacted");
            }
        }
        assert!(!format!("{recorded:?}").contains("abc"));
    }

    #[test]
    fn skips_the_extensions_own_requests() {
        assert!(is_clockwork_path("/__clockwork/latest"));
        assert!(is_clockwork_path("/__clockwork"));
        assert!(!is_clockwork_path("/__clockworkers"));
        assert!(!is_clockwork_path("/users"));
    }
}
