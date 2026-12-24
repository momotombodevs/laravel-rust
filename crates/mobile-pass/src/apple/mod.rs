mod credentials;
mod package;
mod pass_json;
mod signature;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use laravel::config::Section;
use laravel::config::app::App;
use laravel::container::singleton;
use laravel::http::client::{Client, reqwest};
use laravel::time::ToSpan;

use self::credentials::AppleCredentials;
pub(crate) use self::package::hex;
use self::package::package;
pub(crate) use self::pass_json::{PassIdentity, WebService, event_ticket_pass, w3c};
use crate::config::MobilePassConfig;
use crate::error::MobilePassError;
use crate::source::{read_credential, read_file};

const PASS_JSON: &str = "pass.json";
pub(crate) const PKPASS_CONTENT_TYPE: &str = "application/vnd.apple.pkpass";
pub(crate) const WEB_SERVICE_PREFIX: &str = "/mobile-pass";
const APNS_URL: &str = "https://api.push.apple.com/3/device";
const APNS_INVALID_TOKEN_REASONS: [&str; 2] = ["BadDeviceToken", "DeviceTokenNotForTopic"];
const IMAGE_NAMES: [&str; 5] = ["icon", "logo", "strip", "thumbnail", "background"];
const IMAGE_SCALES: [&str; 3] = ["", "@2x", "@3x"];
const DEFAULT_ICONS: [(&str, &[u8]); 3] = [
    ("icon.png", include_bytes!("../../resources/apple/icon.png")),
    (
        "icon@2x.png",
        include_bytes!("../../resources/apple/icon@2x.png"),
    ),
    (
        "icon@3x.png",
        include_bytes!("../../resources/apple/icon@3x.png"),
    ),
];

pub(crate) struct AppleWallet(Result<Arc<AppleSettings>, MobilePassError>);

pub(crate) struct AppleSettings {
    pub(crate) team_id: String,
    pub(crate) pass_type_id: String,
    pub(crate) organization_name: String,
    pub(crate) web_service_url: Option<String>,
    credentials: AppleCredentials,
    images: BTreeMap<String, Vec<u8>>,
    apns: Client,
}

#[singleton]
async fn apple_wallet(
    config: Section<MobilePassConfig>,
    app: Section<App>,
) -> laravel::Result<AppleWallet> {
    Ok(AppleWallet(
        AppleSettings::load(&config, &app).map(Arc::new),
    ))
}

impl AppleWallet {
    pub(crate) fn settings(&self) -> Result<Arc<AppleSettings>, MobilePassError> {
        self.0.clone()
    }
}

pub(crate) enum PushResult {
    Sent,
    Unregistered,
    Failed,
}

impl AppleSettings {
    fn load(config: &MobilePassConfig, app: &App) -> Result<Self, MobilePassError> {
        let settings = [
            ("MOBILE_PASS_APPLE_TEAM_ID", config.apple_team_id.as_deref()),
            (
                "MOBILE_PASS_APPLE_PASS_TYPE_ID",
                config.apple_pass_type_id.as_deref(),
            ),
            (
                "MOBILE_PASS_APPLE_CERTIFICATE",
                config.apple_certificate.as_deref(),
            ),
            (
                "MOBILE_PASS_APPLE_WWDR_CERTIFICATE",
                config.apple_wwdr_certificate.as_deref(),
            ),
        ];
        let [
            Some(team_id),
            Some(pass_type_id),
            Some(certificate),
            Some(wwdr),
        ] = settings.map(|(_, value)| non_empty(value))
        else {
            return Err(MobilePassError::NotConfigured {
                wallet: "Apple Wallet",
                missing: missing_settings(&settings),
            });
        };
        if !crate::ticket::is_identifier(pass_type_id, 255) {
            return Err(MobilePassError::invalid_credential(
                "MOBILE_PASS_APPLE_PASS_TYPE_ID",
                "use letters, digits, `.`, `_` or `-`, such as pass.com.example.tickets",
            ));
        }

        let credentials = AppleCredentials::from_pkcs12(
            &read_credential("MOBILE_PASS_APPLE_CERTIFICATE", certificate)?,
            &config.apple_certificate_password,
            &read_credential("MOBILE_PASS_APPLE_WWDR_CERTIFICATE", wwdr)?,
        )?;
        if let Some(certified) = credentials
            .pass_type_id()
            .filter(|certified| certified != pass_type_id)
        {
            return Err(MobilePassError::invalid_credential(
                "MOBILE_PASS_APPLE_CERTIFICATE",
                format!(
                    "it is for {certified}, and MOBILE_PASS_APPLE_PASS_TYPE_ID is {pass_type_id}"
                ),
            ));
        }
        let identity =
            reqwest::Identity::from_pem(&credentials.apns_identity_pem).map_err(|_| {
                MobilePassError::invalid_credential(
                    "MOBILE_PASS_APPLE_CERTIFICATE",
                    "the certificate can't be used as a TLS client identity",
                )
            })?;
        let apns = Client::new()
            .timeout(15.seconds())
            .configure_transport(move |transport| {
                transport
                    .identity(identity.clone())
                    .http2_prior_knowledge()
                    .redirect(reqwest::redirect::Policy::none())
            });

        let web_service_base =
            non_empty(config.apple_web_service_url.as_deref()).unwrap_or(&app.url);
        let web_service_url = web_service_base.starts_with("https://").then(|| {
            format!(
                "{}{WEB_SERVICE_PREFIX}",
                web_service_base.trim_end_matches('/')
            )
        });

        Ok(Self {
            team_id: team_id.to_owned(),
            pass_type_id: pass_type_id.to_owned(),
            organization_name: non_empty(config.organization_name.as_deref())
                .unwrap_or(&app.name)
                .to_owned(),
            web_service_url,
            credentials,
            images: load_images(non_empty(config.apple_images.as_deref()))?,
            apns,
        })
    }

    pub(crate) fn package(
        &self,
        pass_json: &serde_json::Value,
    ) -> Result<Vec<u8>, MobilePassError> {
        self.credentials.check_expiry(laravel::now().timestamp())?;
        let mut files = self.images.clone();
        files.insert(
            PASS_JSON.to_owned(),
            serde_json::to_vec(pass_json).map_err(MobilePassError::archive)?,
        );
        package(&files, &self.credentials)
    }

    // Wallet only accepts an empty payload, sent with the pass certificate as the TLS identity.
    pub(crate) async fn push(&self, push_token: &str) -> PushResult {
        let response = self
            .apns
            .post(format!("{APNS_URL}/{push_token}"))
            .header("apns-topic", &self.pass_type_id)
            .body("{}", "application/json")
            .send()
            .await;

        match response {
            Ok(response) if response.successful() => PushResult::Sent,
            Ok(response) => {
                let reason = apns_reason(response.text().as_ref());
                if response.status() == 410 || APNS_INVALID_TOKEN_REASONS.contains(&reason.as_str())
                {
                    return PushResult::Unregistered;
                }
                tracing::warn!(
                    target: "laravel_mobile_pass",
                    status = %response.status(),
                    reason,
                    "APNs rejected a pass update notification",
                );
                PushResult::Failed
            }
            Err(error) => {
                tracing::warn!(
                    target: "laravel_mobile_pass",
                    timeout = error.is_timeout(),
                    "APNs could not be reached for a pass update notification",
                );
                PushResult::Failed
            }
        }
    }
}

fn apns_reason(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|json| json.get("reason")?.as_str().map(str::to_owned))
        .filter(|reason| {
            reason.len() <= 64 && reason.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .unwrap_or_default()
}

fn load_images(directory: Option<&str>) -> Result<BTreeMap<String, Vec<u8>>, MobilePassError> {
    let Some(directory) = directory else {
        return Ok(DEFAULT_ICONS
            .iter()
            .map(|(name, bytes)| ((*name).to_owned(), bytes.to_vec()))
            .collect());
    };

    let mut images = BTreeMap::new();
    for name in IMAGE_NAMES {
        for scale in IMAGE_SCALES {
            let file_name = format!("{name}{scale}.png");
            let path = Path::new(directory).join(&file_name);
            if path.is_file() {
                images.insert(file_name, read_file("MOBILE_PASS_APPLE_IMAGES", &path)?);
            }
        }
    }
    if !images.contains_key("icon.png") {
        return Err(MobilePassError::invalid_credential(
            "MOBILE_PASS_APPLE_IMAGES",
            "the directory has no icon.png, which every pass needs",
        ));
    }
    Ok(images)
}

pub(crate) fn missing_settings(settings: &[(&'static str, Option<&str>)]) -> String {
    settings
        .iter()
        .filter(|(_, value)| non_empty(*value).is_none())
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}
