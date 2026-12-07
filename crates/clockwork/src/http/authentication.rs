use laravel::config::Section;
use laravel::hash;
use laravel::http::{Json, Next, Request, Response, StatusCode, middleware};
use serde_json::{Value, json};

use crate::config::ClockworkConfig;

const TOKEN_HEADER: &str = "x-clockwork-auth";

#[laravel::input]
pub(crate) struct Credentials {
    password: Option<String>,
}

#[middleware]
pub(crate) async fn require_clockwork_token(
    config: Section<ClockworkConfig>,
    request: Request,
    next: Next,
) -> Response {
    let Some(secret) = &config.authentication else {
        return next.run(request).await;
    };
    let token = request.header(TOKEN_HEADER).unwrap_or_default();
    if !token.is_empty() && hash::check(secret, token).await {
        return next.run(request).await;
    }
    authentication_required("Authentication required.")
}

/// `POST /__clockwork/auth`: with `CLOCKWORK_AUTHENTICATION` set, a token for the right
/// `password`, which the extension then sends in `X-Clockwork-Auth`; otherwise `403`, or `404`
/// when no password is configured.
pub async fn authenticate(
    config: Section<ClockworkConfig>,
    request: Request,
) -> laravel::Result<Response> {
    let Some(secret) = &config.authentication else {
        return Err(laravel::abort(404));
    };
    let credentials: Credentials = request.parse()?;
    let password = credentials.password.unwrap_or_default();
    if !same_secret(password.as_bytes(), secret.as_bytes()) {
        return Ok(authentication_required("The password is incorrect."));
    }
    let token = hash::make(secret).await?;
    Ok(Response::new(Json(json!({ "token": token.as_str() }))))
}

fn authentication_required(message: &str) -> Response {
    let body: Value = json!({ "message": message, "requires": ["password"] });
    Response::new(Json(body)).with_status(StatusCode::FORBIDDEN)
}

fn same_secret(given: &[u8], expected: &[u8]) -> bool {
    given.len() == expected.len()
        && given
            .iter()
            .zip(expected)
            .fold(0_u8, |difference, (left, right)| {
                difference | (left ^ right)
            })
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_secrets_byte_for_byte() {
        assert!(same_secret(b"hunter2", b"hunter2"));
        assert!(!same_secret(b"hunter3", b"hunter2"));
        assert!(!same_secret(b"hunter", b"hunter2"));
        assert!(!same_secret(b"", b"hunter2"));
    }
}
