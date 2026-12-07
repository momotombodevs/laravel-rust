use laravel::http::{Request, header};
use sentry::protocol::{self, Url};

pub(crate) const FILTERED: &str = "[Filtered]";

const MAX_HEADER_VALUE: usize = 2048;
const MAX_QUERY: usize = 4096;

pub(crate) const PERSONAL_HEADER_PARTS: [&str; 12] = [
    "auth",
    "token",
    "secret",
    "password",
    "passwd",
    "key",
    "session",
    "cookie",
    "csrf",
    "xsrf",
    "signature",
    "credential",
];

pub(crate) const CLIENT_ADDRESS_HEADERS: [&str; 6] = [
    "x-forwarded-for",
    "x-real-ip",
    "forwarded",
    "cf-connecting-ip",
    "true-client-ip",
    "x-client-ip",
];

const MIN_TOKEN_SEGMENT: usize = 20;

pub(crate) const SENSITIVE_QUERY_KEY_PARTS: [&str; 16] = [
    "password",
    "passwd",
    "pwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "access_key",
    "private_key",
    "auth",
    "credential",
    "session",
    "sessid",
    "signature",
    "csrf",
    "xsrf",
];

// Matched whole: an OAuth callback's `code` grants access, while a `zip_code` doesn't.
pub(crate) const SENSITIVE_QUERY_KEYS: [&str; 2] = ["code", "otp"];

pub(crate) fn request_data(request: &Request, send_default_pii: bool) -> protocol::Request {
    let query = request.uri().query().filter(|query| !query.is_empty());

    protocol::Request {
        url: url_without_query(&request.full_url(), send_default_pii),
        method: Some(request.method().as_str().to_owned()),
        query_string: query.map(|query| {
            let query = if send_default_pii {
                query.to_owned()
            } else {
                scrub_query(query)
            };
            truncate(query, MAX_QUERY)
        }),
        headers: request
            .headers()
            .iter()
            .filter(|(name, _)| send_default_pii || !is_personal_header(name.as_str()))
            .fold(protocol::Map::new(), |mut headers, (name, value)| {
                let value = match value.to_str() {
                    Ok(value) if name == header::REFERER && !send_default_pii => {
                        scrub_referer(value)
                    }
                    Ok(value) => value.to_owned(),
                    Err(_) => "[not text]".to_owned(),
                };
                let value = truncate(value, MAX_HEADER_VALUE);
                headers
                    .entry(name.as_str().to_owned())
                    .and_modify(|existing: &mut String| {
                        existing.push_str(", ");
                        existing.push_str(&value);
                    })
                    .or_insert(value);
                headers
            }),
        ..protocol::Request::default()
    }
}

fn url_without_query(full_url: &str, send_default_pii: bool) -> Option<Url> {
    let mut url = scrubbed_url(full_url, send_default_pii)?;
    url.set_query(None);

    Some(url)
}

fn scrub_referer(referer: &str) -> String {
    scrubbed_url(referer, false).map_or_else(|| FILTERED.to_owned(), String::from)
}

fn scrubbed_url(raw: &str, send_default_pii: bool) -> Option<Url> {
    let mut url = Url::parse(raw).ok()?;
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    if !send_default_pii {
        let path = mask_token_segments(url.path());
        url.set_path(&path);
        let query = url.query().map(scrub_query);
        url.set_query(query.as_deref());
    }

    Some(url)
}

pub(crate) fn mask_token_segments(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if looks_like_token(segment) {
                "*"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn looks_like_token(segment: &str) -> bool {
    segment.len() >= MIN_TOKEN_SEGMENT
        && segment.bytes().any(|byte| byte.is_ascii_digit())
        && segment.bytes().any(|byte| byte.is_ascii_alphabetic())
}

pub(crate) fn is_personal_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();

    CLIENT_ADDRESS_HEADERS.contains(&name.as_str())
        || PERSONAL_HEADER_PARTS.iter().any(|part| name.contains(part))
}

pub(crate) fn is_sensitive_query_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase().replace('-', "_");

    SENSITIVE_QUERY_KEYS.contains(&key.as_str())
        || SENSITIVE_QUERY_KEY_PARTS
            .iter()
            .any(|part| key.contains(part))
}

pub(crate) fn scrub_query(query: &str) -> String {
    query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, _)) if is_sensitive_query_key(&decode(key)) => format!("{key}={FILTERED}"),
            _ => pair.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn decode(key: &str) -> String {
    url::form_urlencoded::parse(format!("{key}=").as_bytes())
        .next()
        .map_or_else(|| key.to_owned(), |(key, _)| key.into_owned())
}

fn truncate(mut text: String, max: usize) -> String {
    if text.len() > max {
        let mut end = max;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('…');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_query_values_are_filtered_and_others_kept() {
        assert_eq!(
            scrub_query("page=2&api_key=abc&Access-Token=xyz&q=shoes&code=4/0Ab&zip_code=10115"),
            "page=2&api_key=[Filtered]&Access-Token=[Filtered]&q=shoes&code=[Filtered]&zip_code=10115"
        );
    }

    #[test]
    fn encoded_keys_and_keys_without_values_are_handled() {
        assert_eq!(
            scrub_query("api%5Fkey=abc&flag&password="),
            "api%5Fkey=[Filtered]&flag&password=[Filtered]"
        );
    }

    #[test]
    fn signed_url_signatures_and_sessions_are_filtered() {
        assert!(is_sensitive_query_key("signature"));
        assert!(is_sensitive_query_key("PHPSESSID"));
        assert!(is_sensitive_query_key("client_secret"));
        assert!(!is_sensitive_query_key("sort"));
    }

    #[test]
    fn headers_that_look_like_credentials_are_personal_in_any_case() {
        for name in [
            "Authorization",
            "proxy-authorization",
            "Cookie",
            "set-cookie",
            "x-csrf-token",
            "X-Auth-Token",
            "x-access-token",
            "api-key",
            "x-goog-api-key",
            "x-amz-security-token",
            "x-session-id",
            "stripe-signature",
            "x-hub-signature-256",
            "x-client-secret",
            "x-forwarded-for",
            "forwarded",
        ] {
            assert!(is_personal_header(name), "{name}");
        }
        for name in [
            "accept",
            "user-agent",
            "content-type",
            "referer",
            "x-request-id",
        ] {
            assert!(!is_personal_header(name), "{name}");
        }
    }

    #[test]
    fn urls_lose_their_query_fragment_and_credentials() {
        let url =
            url_without_query("https://user:pass@example.com/orders?token=abc#top", true).unwrap();

        assert_eq!(url.as_str(), "https://example.com/orders");
    }

    #[test]
    fn referers_keep_their_page_but_not_its_secrets() {
        assert_eq!(
            scrub_referer(
                "https://user:pass@example.com/invoices?page=2&token=abc&signature=f00#top"
            ),
            "https://example.com/invoices?page=2&token=[Filtered]&signature=[Filtered]"
        );
        assert_eq!(scrub_referer("not a url"), FILTERED);
    }

    #[test]
    fn path_segments_that_look_like_tokens_are_masked() {
        assert_eq!(
            mask_token_segments("/reset-password/9f86d081884c7d659a2feaa0c55ad015a3bf4f1b"),
            "/reset-password/*"
        );
        assert_eq!(
            mask_token_segments("/orders/3f2504e0-4f89-11d3-9a0c-0305e82c3301/items"),
            "/orders/*/items"
        );
        assert_eq!(
            mask_token_segments("/posts/my-long-blog-post-title/1042"),
            "/posts/my-long-blog-post-title/1042"
        );
    }

    #[test]
    fn long_values_are_cut_on_a_character_boundary() {
        let cut = truncate("é".repeat(10), 5);

        assert_eq!(cut, "éé…");
    }
}
