use std::sync::{Arc, Mutex, PoisonError};

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use laravel::config::Section;
use laravel::config::app::App;
use laravel::container::singleton;
use laravel::http::client::{self, Client, PendingRequest, Response};
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::apple::{missing_settings, non_empty, w3c};
use crate::config::MobilePassConfig;
use crate::error::MobilePassError;
use crate::source::read_credential;
use crate::ticket::EventTicket;

const SAVE_URL: &str = "https://pay.google.com/gp/v/save/";
const API_URL: &str = "https://walletobjects.googleapis.com/walletobjects/v1";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPE: &str = "https://www.googleapis.com/auth/wallet_object.issuer";
const SERVICE_ACCOUNT: &str = "MOBILE_PASS_GOOGLE_SERVICE_ACCOUNT";
const MAX_SAVE_JWT_LENGTH: usize = 1800;
const MAX_REASON_CHARACTERS: usize = 300;

pub(crate) struct GoogleWallet(Result<Arc<GoogleSettings>, MobilePassError>);

pub(crate) struct GoogleSettings {
    issuer_id: String,
    issuer_name: String,
    origins: Vec<String>,
    client_email: String,
    private_key_id: Option<String>,
    signing_key: EncodingKey,
    http: Client,
    access_token: Mutex<Option<AccessToken>>,
}

struct AccessToken {
    value: String,
    expires_at: Timestamp,
}

#[derive(Deserialize)]
struct ServiceAccountKey {
    client_email: String,
    private_key: String,
    private_key_id: Option<String>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: i64,
}

#[derive(Serialize)]
struct SaveClaims<'a> {
    iss: &'a str,
    aud: &'static str,
    typ: &'static str,
    iat: i64,
    origins: &'a [String],
    payload: Value,
}

#[derive(Serialize)]
struct AssertionClaims<'a> {
    iss: &'a str,
    scope: &'static str,
    aud: &'static str,
    iat: i64,
    exp: i64,
}

#[singleton]
async fn google_wallet(
    config: Section<MobilePassConfig>,
    app: Section<App>,
) -> laravel::Result<GoogleWallet> {
    Ok(GoogleWallet(
        GoogleSettings::load(&config, &app).map(Arc::new),
    ))
}

impl GoogleWallet {
    pub(crate) fn settings(&self) -> Result<Arc<GoogleSettings>, MobilePassError> {
        self.0.clone()
    }
}

impl GoogleSettings {
    fn load(config: &MobilePassConfig, app: &App) -> Result<Self, MobilePassError> {
        let settings = [
            (
                "MOBILE_PASS_GOOGLE_ISSUER_ID",
                config.google_issuer_id.as_deref(),
            ),
            (SERVICE_ACCOUNT, config.google_service_account.as_deref()),
        ];
        let [Some(issuer_id), Some(service_account)] = settings.map(|(_, value)| non_empty(value))
        else {
            return Err(MobilePassError::NotConfigured {
                wallet: "Google Wallet",
                missing: missing_settings(&settings),
            });
        };
        if !issuer_id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(MobilePassError::invalid_credential(
                "MOBILE_PASS_GOOGLE_ISSUER_ID",
                "the issuer ID is a number",
            ));
        }

        let key: ServiceAccountKey =
            serde_json::from_slice(&read_credential(SERVICE_ACCOUNT, service_account)?).map_err(
                |_| {
                    MobilePassError::invalid_credential(
                        SERVICE_ACCOUNT,
                        "not a service account key: client_email or private_key is missing",
                    )
                },
            )?;
        let signing_key = EncodingKey::from_rsa_pem(key.private_key.as_bytes()).map_err(|_| {
            MobilePassError::invalid_credential(SERVICE_ACCOUNT, "private_key is not an RSA key")
        })?;

        let origins = config
            .google_origins
            .iter()
            .map(|origin| origin.trim().trim_end_matches('/').to_owned())
            .filter(|origin| !origin.is_empty())
            .collect::<Vec<_>>();
        let origins = if origins.is_empty() {
            vec![app.url.trim_end_matches('/').to_owned()]
        } else {
            origins
        };

        Ok(Self {
            issuer_id: issuer_id.to_owned(),
            issuer_name: non_empty(config.organization_name.as_deref())
                .unwrap_or(&app.name)
                .to_owned(),
            origins,
            client_email: key.client_email,
            private_key_id: key.private_key_id,
            signing_key,
            http: Client::new()
                .timeout(15.seconds())
                .configure_transport(|transport| {
                    transport.redirect(client::reqwest::redirect::Policy::none())
                }),
            access_token: Mutex::new(None),
        })
    }

    fn class_id(&self, event_id: &str) -> String {
        format!("{}.{event_id}", self.issuer_id)
    }

    fn object_id(&self, serial_number: &str) -> String {
        format!("{}.{serial_number}", self.issuer_id)
    }

    fn event_ticket_class(&self, event_id: &str, ticket: &EventTicket) -> Value {
        let event = &ticket.event;
        let language = &ticket.labels.language;
        let mut date_time = json!({ "start": w3c(&event.start_date) });
        // Google requires an address, so a venue without one sends its name.
        let address = event.venue_address.as_ref().unwrap_or(&event.venue_name);
        let mut class = json!({
            "id": self.class_id(event_id),
            "issuerName": self.issuer_name,
            "reviewStatus": "UNDER_REVIEW",
            "eventName": localized(language, &event.name),
            "venue": {
                "name": localized(language, &event.venue_name),
                "address": localized(language, address),
            },
        });
        if let (Some(end), Value::Object(date_time)) = (&event.end_date, &mut date_time) {
            date_time.insert("end".to_owned(), Value::String(w3c(end)));
        }
        if let Value::Object(class) = &mut class {
            class.insert("dateTime".to_owned(), date_time);
            if let Some(background) = ticket.colors.background {
                class.insert(
                    "hexBackgroundColor".to_owned(),
                    Value::String(background.to_string()),
                );
            }
        }
        class
    }

    fn event_ticket_object(
        &self,
        event_id: &str,
        serial_number: &str,
        ticket: &EventTicket,
    ) -> Value {
        let barcode = &ticket.barcode;
        json!({
            "id": self.object_id(serial_number),
            "classId": self.class_id(event_id),
            "state": "ACTIVE",
            "ticketHolderName": ticket.attendee_name,
            "barcode": {
                "type": "QR_CODE",
                "value": barcode.message,
                "alternateText": barcode.alt_text.as_deref().unwrap_or(&barcode.message),
            },
        })
    }

    pub(crate) async fn save_url(
        &self,
        event_id: &str,
        serial_number: &str,
        ticket: &EventTicket,
    ) -> Result<String, MobilePassError> {
        let claims = SaveClaims {
            iss: &self.client_email,
            aud: "google",
            typ: "savetowallet",
            iat: laravel::now().timestamp().as_second(),
            origins: &self.origins,
            payload: json!({
                "eventTicketObjects": [{
                    "id": self.object_id(serial_number),
                    "classId": self.class_id(event_id),
                }],
            }),
        };
        let token =
            jsonwebtoken::encode(&self.header(), &claims, &self.signing_key).map_err(|error| {
                MobilePassError::Google(format!("the JWT could not be signed: {error}"))
            })?;
        if token.len() > MAX_SAVE_JWT_LENGTH {
            return Err(MobilePassError::Google(format!(
                "the save link's JWT is {} characters, over the {MAX_SAVE_JWT_LENGTH} Google \
                 supports: list fewer MOBILE_PASS_GOOGLE_ORIGINS",
                token.len()
            )));
        }
        self.save_ticket(event_id, serial_number, ticket).await?;
        Ok(format!("{SAVE_URL}{token}"))
    }

    /// Changes the event, which every ticket shares. `end_date_removed` says that this change
    /// removed the end date, so that Google Wallet removes it too.
    pub(crate) async fn update_event(
        &self,
        event_id: &str,
        ticket: &EventTicket,
        end_date_removed: bool,
    ) -> Result<(), MobilePassError> {
        let class = self.event_ticket_class(event_id, ticket);
        let mut changes = class.clone();
        // A patch leaves alone the fields it doesn't name, and removes the ones it sets to null.
        if end_date_removed && let Some(Value::Object(date_time)) = changes.get_mut("dateTime") {
            date_time.insert("end".to_owned(), Value::Null);
        }
        self.upsert(
            "eventTicketClass",
            &self.class_id(event_id),
            &class,
            &changes,
        )
        .await
    }

    pub(crate) async fn save_ticket(
        &self,
        event_id: &str,
        serial_number: &str,
        ticket: &EventTicket,
    ) -> Result<(), MobilePassError> {
        let class = self.event_ticket_class(event_id, ticket);
        self.upsert("eventTicketClass", &self.class_id(event_id), &class, &class)
            .await?;
        let object = self.event_ticket_object(event_id, serial_number, ticket);
        self.upsert(
            "eventTicketObject",
            &self.object_id(serial_number),
            &object,
            &object,
        )
        .await
    }

    /// Changes the guest's ticket and leaves the event, which every ticket shares, as it is. The
    /// event is only sent for a ticket that Google Wallet doesn't have yet.
    pub(crate) async fn update_ticket(
        &self,
        event_id: &str,
        serial_number: &str,
        ticket: &EventTicket,
    ) -> Result<(), MobilePassError> {
        let object = self.event_ticket_object(event_id, serial_number, ticket);
        let object_id = self.object_id(serial_number);
        if self.patch("eventTicketObject", &object_id, &object).await? {
            return Ok(());
        }
        self.save_ticket(event_id, serial_number, ticket).await
    }

    /// Whether Google Wallet had the resource to change.
    async fn patch(&self, resource: &str, id: &str, body: &Value) -> Result<bool, MobilePassError> {
        let token = self.access_token().await?;
        let request = self.http.patch(format!("{API_URL}/{resource}/{id}"));
        let patched = send(request, &token, body).await?;
        if patched.successful() {
            Ok(true)
        } else if patched.status() == 404 {
            Ok(false)
        } else {
            Err(refused("PATCH", resource, &patched))
        }
    }

    /// Changes the resource, or creates it when Google Wallet doesn't have it.
    async fn upsert(
        &self,
        resource: &str,
        id: &str,
        new: &Value,
        changes: &Value,
    ) -> Result<(), MobilePassError> {
        if self.patch(resource, id, changes).await? {
            return Ok(());
        }

        let token = self.access_token().await?;
        let inserted = send(self.http.post(format!("{API_URL}/{resource}")), &token, new).await?;
        if inserted.successful() {
            return Ok(());
        }
        if inserted.status() != 409 {
            return Err(refused("POST", resource, &inserted));
        }
        if self.patch(resource, id, changes).await? {
            Ok(())
        } else {
            Err(MobilePassError::Google(format!(
                "{resource} was neither created nor found"
            )))
        }
    }

    async fn access_token(&self) -> Result<String, MobilePassError> {
        let now = laravel::now().timestamp();
        if let Some(token) = self
            .access_token
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|token| token.expires_at > now)
        {
            return Ok(token.value.clone());
        }

        let issued_at = now.as_second();
        let assertion = jsonwebtoken::encode(
            &self.header(),
            &AssertionClaims {
                iss: &self.client_email,
                scope: SCOPE,
                aud: TOKEN_URL,
                iat: issued_at,
                exp: issued_at + 3600,
            },
            &self.signing_key,
        )
        .map_err(|error| {
            MobilePassError::Google(format!("the JWT could not be signed: {error}"))
        })?;

        let response = self
            .http
            .post(TOKEN_URL)
            .form([
                ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
                ("assertion", assertion.as_str()),
            ])
            .send()
            .await
            .map_err(MobilePassError::google)?;
        if !response.successful() {
            return Err(MobilePassError::Google(format!(
                "the service account was refused an access token ({}){}",
                response.status(),
                reason(&response)
            )));
        }
        let token: TokenResponse = response.json().map_err(|_| {
            MobilePassError::Google("the token response was not understood".to_owned())
        })?;

        let lifetime = token.expires_in.clamp(0, 3600) - 60;
        let expires_at = now
            .checked_add(lifetime.seconds())
            .map_err(MobilePassError::google)?;
        *self
            .access_token
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(AccessToken {
            value: token.access_token.clone(),
            expires_at,
        });
        Ok(token.access_token)
    }

    fn header(&self) -> Header {
        let mut header = Header::new(Algorithm::RS256);
        header.kid.clone_from(&self.private_key_id);
        header
    }
}

async fn send(
    request: PendingRequest,
    token: &str,
    body: &Value,
) -> Result<Response, MobilePassError> {
    request
        .token(token)
        .json(body)
        .send()
        .await
        .map_err(MobilePassError::google)
}

fn refused(method: &str, resource: &str, response: &Response) -> MobilePassError {
    MobilePassError::Google(format!(
        "{method} {resource} returned {}{}",
        response.status(),
        reason(response)
    ))
}

/// What Google says went wrong, on one line, or nothing when it doesn't say.
fn reason(response: &Response) -> String {
    let body: Value = response.json().unwrap_or_default();
    let Some(message) = body
        .pointer("/error/message")
        .or_else(|| body.get("error_description"))
        .and_then(Value::as_str)
    else {
        return String::new();
    };
    let message: String = message
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .take(MAX_REASON_CHARACTERS)
        .collect();
    format!(": {}", message.trim())
}

fn localized(language: &str, value: &str) -> Value {
    json!({ "defaultValue": { "language": language, "value": value } })
}
