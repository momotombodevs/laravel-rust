use laravel::axum::body::{Body, HttpBody, to_bytes};
use laravel::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, ETAG,
};
use laravel::http::{HeaderMap, HeaderValue, Method, Next, Request, Response, StatusCode};

use crate::config::PageSpeedConfig;
use crate::error::PageSpeedError;
use crate::html::{self, Optimizations, Page};

pub(crate) async fn optimize(
    request: Request,
    next: Next,
    optimizations: Optimizations,
) -> laravel::Result<Response> {
    let config = laravel::config();
    let defaults;
    let settings = if let Some(settings) = config.get::<PageSpeedConfig>() {
        settings
    } else {
        defaults = PageSpeedConfig::default();
        &defaults
    };
    if !settings.enable || request.method() == Method::HEAD || settings.skip.matches(request.path())
    {
        return Ok(next.run(request).await);
    }

    let secure = request.is_secure();
    let host = request.host();
    let response = next.run(request).await;
    if !is_optimizable(&response, settings.max_bytes) {
        return Ok(response);
    }

    let (mut parts, body) = response.into_http().into_parts();
    let original = to_bytes(body, settings.max_bytes)
        .await
        .map_err(PageSpeedError::Body)?;
    let input = original.clone();
    let optimized = laravel::task::spawn_blocking(move || {
        let page = Page {
            secure,
            host: &host,
        };
        html::optimize(&input, optimizations, page)
    })
    .await
    .ok()
    .flatten();
    let body = if let Some(optimized) = optimized {
        parts
            .headers
            .insert(CONTENT_LENGTH, HeaderValue::from(optimized.len()));
        if original != optimized {
            weaken_etag(&mut parts.headers);
        }
        Body::from(optimized)
    } else {
        tracing::warn!(
            "laravel-page-speed could not optimize an HTML response and sent it unchanged"
        );
        Body::from(original)
    };

    Ok(Response::from_http(
        laravel::axum::http::Response::from_parts(parts, body),
    ))
}

/// A strong `ETag` promises the exact bytes the application rendered. A weak one names the same
/// page, and `If-None-Match` still matches it.
fn weaken_etag(headers: &mut HeaderMap) {
    let weak = headers
        .get(ETAG)
        .map(HeaderValue::as_bytes)
        .filter(|etag| !etag.starts_with(b"W/"))
        .and_then(|etag| HeaderValue::from_bytes(&[b"W/", etag].concat()).ok());
    if let Some(weak) = weak {
        headers.insert(ETAG, weak);
    }
}

fn is_optimizable(response: &Response, max_bytes: usize) -> bool {
    let headers = response.headers();
    let length = response
        .body()
        .size_hint()
        .exact()
        .and_then(|length| usize::try_from(length).ok());

    let forbids_transform = headers
        .get_all(CACHE_CONTROL)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|directives| directives.split(','))
        .any(|directive| directive.trim().eq_ignore_ascii_case("no-transform"));

    // Browsers save a page with any disposition but `inline` as a file.
    let is_download = headers.get(CONTENT_DISPOSITION).is_some_and(|value| {
        let kind = value.as_bytes().split(|byte| *byte == b';').next();
        !kind
            .unwrap_or_default()
            .trim_ascii()
            .eq_ignore_ascii_case(b"inline")
    });

    response.status() == StatusCode::OK
        && !forbids_transform
        && !is_download
        && !headers.contains_key(CONTENT_ENCODING)
        && !headers.contains_key("x-inertia")
        && headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(is_utf8_html)
        && length.is_some_and(|length| length > 0 && length <= max_bytes)
}

fn is_utf8_html(content_type: &str) -> bool {
    let mut parts = content_type.split(';');
    let is_html = parts
        .next()
        .is_some_and(|essence| essence.trim().eq_ignore_ascii_case("text/html"));
    let is_utf8 = parts.all(|parameter| match parameter.split_once('=') {
        Some((name, charset)) if name.trim().eq_ignore_ascii_case("charset") => {
            let charset = charset.trim().trim_matches('"');
            charset.eq_ignore_ascii_case("utf-8") || charset.eq_ignore_ascii_case("utf8")
        }
        _ => true,
    });
    is_html && is_utf8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_utf8_html_content_types() {
        for html in [
            "text/html",
            "text/html; charset=utf-8",
            "TEXT/HTML;Charset=\"UTF-8\"",
            "text/html; q=1",
        ] {
            assert!(is_utf8_html(html), "{html}");
        }
        for other in [
            "text/plain",
            "text/htmlx",
            "application/json",
            "text/html; charset=iso-8859-1",
            "text/html; charset=utf-16",
        ] {
            assert!(!is_utf8_html(other), "{other}");
        }
    }
}
