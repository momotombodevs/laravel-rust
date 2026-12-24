use laravel::config::Section;
use laravel::crypt;
use laravel::http::{Json, Next, Request, Response, StatusCode, middleware};
use serde_json::json;

use crate::config::ClockworkConfig;

const TOKEN_HEADER: &str = "x-clockwork-auth";

// Sets a token apart from anything else the application encrypts with its key.
const TOKEN_PURPOSE: &str = "laravel-clockwork token:";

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
    if is_token_for(secret, token) {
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
    let token = crypt::encrypt_string(&format!("{TOKEN_PURPOSE}{secret}"))?;
    Ok(Response::new(Json(json!({ "token": token }))))
}

/// Whether the application issued this token for the current password. Only it can: the PHP
/// package accepts any bcrypt hash of the password, so a client can make its own to try passwords
/// past the login's limit, or to keep the server busy with an expensive one.
fn is_token_for(secret: &str, token: &str) -> bool {
    crypt::decrypt_string(token).is_ok_and(|token| {
        token
            .strip_prefix(TOKEN_PURPOSE)
            .is_some_and(|password| same_secret(password.as_bytes(), secret.as_bytes()))
    })
}

fn authentication_required(message: &str) -> Response {
    Response::new(Json(
        json!({ "message": message, "requires": ["password"] }),
    ))
    .with_status(StatusCode::FORBIDDEN)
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
