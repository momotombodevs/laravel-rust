use std::sync::Arc;

use laravel::db;
use laravel::http::{IntoResponse, Json, Request, Response, StatusCode};
use laravel::model::{create, update};
use laravel::routing::Params;
use laravel::time::Timestamp;
use laravel::time::fmt::rfc2822::{DateTimeParser, DateTimePrinter};
use serde::Deserialize;
use serde_json::json;

use crate::apple::{AppleSettings, AppleWallet, PKPASS_CONTENT_TYPE};
use crate::config::MobilePassConfig;
use crate::models::{AppleMobilePassRegistration, MobilePass};
use crate::ticket::is_identifier;

const MAX_DEVICE_ID: usize = 128;
const MAX_PUSH_TOKEN: usize = 200;
const MAX_LOG_ENTRIES: usize = 20;
const MAX_LOG_CHARS: usize = 500;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Registration {
    push_token: String,
}

#[derive(Deserialize)]
struct Logs {
    logs: Vec<String>,
}

/// Registers a device to receive update notifications for a pass, as Apple Wallet asks with
/// `POST /mobile-pass/v1/devices/{device}/registrations/{pass_type}/{serial}`.
///
/// Answers `201` for a new registration, `200` when the device was already registered, and
/// `401` unless the request carries the pass's `Authorization: ApplePass <token>`.
pub async fn register_device(
    Params((device, pass_type, serial)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let Some((_, pass)) = authenticate(&pass_type, &serial, &request).await? else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    let Some(push_token) = request
        .content()
        .and_then(|body| serde_json::from_slice::<Registration>(body).ok())
        .map(|registration| registration.push_token)
        .filter(|token| is_push_token(token))
    else {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    };
    if !is_device_id(&device) {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    }

    if refresh_push_token(&pass, &device, &push_token).await? {
        return Ok(StatusCode::OK.into_response());
    }
    evict_oldest_registrations(&pass).await?;
    let created = create!(AppleMobilePassRegistration {
        mobile_pass_id: pass.id,
        device_library_identifier: &device,
        push_token: &push_token,
    })
    .await;
    match created {
        Ok(_) => Ok(StatusCode::CREATED.into_response()),
        Err(error) if db::is_unique_violation(&error) => {
            refresh_push_token(&pass, &device, &push_token).await?;
            Ok(StatusCode::OK.into_response())
        }
        Err(error) => Err(error),
    }
}

async fn refresh_push_token(
    pass: &MobilePass,
    device: &str,
    push_token: &str,
) -> laravel::Result<bool> {
    let Some(mut registration) = registration(pass, device).await? else {
        return Ok(false);
    };
    update!(registration {
        push_token: push_token
    })
    .await?;
    Ok(true)
}

/// Stops update notifications for a pass on a device, as Apple Wallet asks with
/// `DELETE /mobile-pass/v1/devices/{device}/registrations/{pass_type}/{serial}`.
pub async fn unregister_device(
    Params((device, pass_type, serial)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let Some((_, pass)) = authenticate(&pass_type, &serial, &request).await? else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    if !is_device_id(&device) {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    }
    if let Some(registration) = registration(&pass, &device).await? {
        registration.delete().await?;
    }
    Ok(StatusCode::OK.into_response())
}

/// Lists the serial numbers of a device's passes that changed since `passesUpdatedSince`, as
/// Apple Wallet asks with `GET /mobile-pass/v1/devices/{device}/registrations/{pass_type}`.
///
/// Answers `200` with `{"serialNumbers": [..], "lastUpdated": ".."}`, or `204` when nothing
/// changed. Apple sends no credentials with this request.
pub async fn updatable_passes(
    Params((device, pass_type)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let no_content = || Ok(StatusCode::NO_CONTENT.into_response());
    let Ok(apple) = laravel::resolve::<AppleWallet>().await?.settings() else {
        return no_content();
    };
    if pass_type != apple.pass_type_id || !is_device_id(&device) {
        return no_content();
    }

    let pass_ids: Vec<i64> = AppleMobilePassRegistration::query()
        .filter(AppleMobilePassRegistration::device_library_identifier.eq(&device))
        .get()
        .await?
        .iter()
        .map(|registration| registration.mobile_pass_id)
        .collect();
    if pass_ids.is_empty() {
        return no_content();
    }

    let mut passes = MobilePass::query().filter(MobilePass::id.is_in(pass_ids));
    if let Some(since) = passes_updated_since(&request) {
        passes = passes.filter(MobilePass::updated_at.gt(since));
    }
    let passes = passes.get().await?;
    let Some(last_updated) = passes.iter().map(|pass| pass.updated_at).max() else {
        return no_content();
    };

    let serial_numbers: Vec<&str> = passes
        .iter()
        .map(|pass| pass.serial_number.as_str())
        .collect();
    Ok(Json(json!({
        "serialNumbers": serial_numbers,
        "lastUpdated": last_updated.as_microsecond().to_string(),
    }))
    .into_response())
}

/// Sends the latest version of a pass, as Apple Wallet asks with
/// `GET /mobile-pass/v1/passes/{pass_type}/{serial}`.
///
/// Answers `304` when the pass hasn't changed since `If-Modified-Since`, and `401` unless the
/// request carries the pass's `Authorization: ApplePass <token>`.
pub async fn latest_pass(
    Params((pass_type, serial)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let Some((apple, pass)) = authenticate(&pass_type, &serial, &request).await? else {
        return Ok(StatusCode::UNAUTHORIZED.into_response());
    };
    let modified_second = pass.updated_at.as_second();
    let unchanged = request
        .header("if-modified-since")
        .and_then(|value| DateTimeParser::new().parse_timestamp(value).ok())
        .is_some_and(|since| modified_second <= since.as_second());
    if unchanged {
        return Ok(StatusCode::NOT_MODIFIED.into_response());
    }

    let response = pass
        .pkpass(&apple)?
        .with_header("content-type", PKPASS_CONTENT_TYPE);
    // `Last-Modified` has one-second precision: a version served in the second it changed could
    // be followed by another change in that same second, which a later `If-Modified-Since` would
    // hide. Such a version is sent without the header, so the device fetches it again in full.
    if laravel::now().timestamp().as_second() <= modified_second {
        return Ok(response);
    }
    let last_modified = DateTimePrinter::new().timestamp_to_rfc9110_string(&pass.updated_at)?;
    Ok(response.with_header("last-modified", last_modified))
}

/// Records the problems Apple Wallet reports about the web service, as it sends them with
/// `POST /mobile-pass/v1/log`. Each message is written as a warning, shortened and stripped of
/// control characters.
pub async fn log(request: Request) -> StatusCode {
    let logs = request
        .content()
        .and_then(|body| serde_json::from_slice::<Logs>(body).ok())
        .map(|logs| logs.logs)
        .unwrap_or_default();
    for message in logs.iter().take(MAX_LOG_ENTRIES) {
        let message: String = message
            .chars()
            .filter(|character| !character.is_control())
            .take(MAX_LOG_CHARS)
            .collect();
        tracing::warn!(target: "laravel_mobile_pass", %message, "Apple Wallet reported a problem");
    }
    StatusCode::OK
}

async fn authenticate(
    pass_type: &str,
    serial: &str,
    request: &Request,
) -> laravel::Result<Option<(Arc<AppleSettings>, MobilePass)>> {
    let Ok(apple) = laravel::resolve::<AppleWallet>().await?.settings() else {
        return Ok(None);
    };
    let Some(token) = request
        .header("authorization")
        .and_then(|value| value.strip_prefix("ApplePass "))
    else {
        return Ok(None);
    };
    if pass_type != apple.pass_type_id || !is_identifier(serial, 64) {
        return Ok(None);
    }
    let pass = MobilePass::find_by_serial_number(serial).await?;
    Ok(pass
        .filter(|pass| pass.has_authentication_token(token))
        .map(|pass| (apple, pass)))
}

async fn registration(
    pass: &MobilePass,
    device: &str,
) -> laravel::Result<Option<AppleMobilePassRegistration>> {
    AppleMobilePassRegistration::query()
        .filter(AppleMobilePassRegistration::mobile_pass_id.eq(pass.id))
        .filter(AppleMobilePassRegistration::device_library_identifier.eq(device))
        .first()
        .await
}

async fn evict_oldest_registrations(pass: &MobilePass) -> laravel::Result<()> {
    let max_devices = laravel::config()
        .section::<MobilePassConfig>()
        .apple_max_devices_per_pass
        .max(1);
    let registrations = AppleMobilePassRegistration::query()
        .filter(AppleMobilePassRegistration::mobile_pass_id.eq(pass.id))
        .order_by(AppleMobilePassRegistration::id)
        .get()
        .await?;
    let keep = usize::try_from(max_devices - 1).unwrap_or(usize::MAX);
    let evicted: Vec<i64> = registrations
        .iter()
        .rev()
        .skip(keep)
        .map(|registration| registration.id)
        .collect();
    if !evicted.is_empty() {
        AppleMobilePassRegistration::query()
            .filter(AppleMobilePassRegistration::id.is_in(evicted))
            .delete()
            .await?;
    }
    Ok(())
}

fn passes_updated_since(request: &Request) -> Option<Timestamp> {
    request
        .uri()
        .query()?
        .split('&')
        .find_map(|pair| pair.strip_prefix("passesUpdatedSince="))
        .and_then(|tag| tag.parse::<i64>().ok())
        .and_then(|microseconds| Timestamp::from_microsecond(microseconds).ok())
}

fn is_device_id(device: &str) -> bool {
    (1..=MAX_DEVICE_ID).contains(&device.len())
        && device.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn is_push_token(token: &str) -> bool {
    (1..=MAX_PUSH_TOKEN).contains(&token.len())
        && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}
