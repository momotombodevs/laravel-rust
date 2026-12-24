use laravel::config::Section;

/// The package's settings, read from `MOBILE_PASS_*` environment variables.
///
/// Each wallet is optional. A wallet whose settings are missing stays off: the application
/// boots, and using that wallet returns [`MobilePassError::NotConfigured`](crate::MobilePassError)
/// naming the variables to set. Applications can override any field in `with_config`:
/// `config.section_mut::<MobilePassConfig>().organization_name = Some("Venís".into());`
#[derive(Clone, Section)]
#[non_exhaustive]
pub struct MobilePassConfig {
    /// The organization shown on Apple passes and as the Google issuer name. Defaults to
    /// `APP_NAME`.
    #[env("MOBILE_PASS_ORGANIZATION_NAME")]
    pub organization_name: Option<String>,

    /// The Apple Developer team identifier, such as `A1B2C3D4E5`.
    #[env("MOBILE_PASS_APPLE_TEAM_ID")]
    pub apple_team_id: Option<String>,

    /// The Pass Type ID the certificate was issued for, such as `pass.com.example.tickets`.
    #[env("MOBILE_PASS_APPLE_PASS_TYPE_ID")]
    pub apple_pass_type_id: Option<String>,

    /// The Pass Type ID certificate and its private key as a `.p12` file: a path, or the file's
    /// content in base64.
    #[env("MOBILE_PASS_APPLE_CERTIFICATE")]
    pub apple_certificate: Option<String>,

    /// The password of the `.p12` file.
    #[env("MOBILE_PASS_APPLE_CERTIFICATE_PASSWORD", default = "")]
    pub apple_certificate_password: String,

    /// Apple's WWDR intermediate certificate: a path to the `.cer` or `.pem` file, PEM text, or
    /// the DER file in base64.
    #[env("MOBILE_PASS_APPLE_WWDR_CERTIFICATE")]
    pub apple_wwdr_certificate: Option<String>,

    /// A directory with the pass images (`icon.png`, `logo.png`, `strip.png`, `thumbnail.png`,
    /// `background.png`, each optionally with `@2x` and `@3x` variants). Without it, passes use
    /// the package's plain icon.
    #[env("MOBILE_PASS_APPLE_IMAGES")]
    pub apple_images: Option<String>,

    /// The `https://` base URL Wallet calls for updates; the package's routes live under
    /// `/mobile-pass` on it. Defaults to `APP_URL`. Without an `https://` URL, Apple passes are
    /// issued without update support.
    #[env("MOBILE_PASS_APPLE_WEB_SERVICE_URL")]
    pub apple_web_service_url: Option<String>,

    /// How many Apple devices may register for update notifications of one pass. A new
    /// registration past the limit replaces the oldest one.
    #[env("MOBILE_PASS_APPLE_MAX_DEVICES_PER_PASS", default = 10)]
    pub apple_max_devices_per_pass: u32,

    /// How many requests each client may send to the `/mobile-pass` routes per minute. `0`
    /// removes the limit, for applications that throttle these routes themselves.
    #[env("MOBILE_PASS_THROTTLE_PER_MINUTE", default = 120)]
    pub throttle_per_minute: u32,

    /// The Google Wallet issuer ID from the Google Pay & Wallet Console.
    #[env("MOBILE_PASS_GOOGLE_ISSUER_ID")]
    pub google_issuer_id: Option<String>,

    /// The Google Cloud service account key: a path to the JSON file, the JSON itself, or the
    /// JSON in base64.
    #[env("MOBILE_PASS_GOOGLE_SERVICE_ACCOUNT")]
    pub google_service_account: Option<String>,

    /// The web origins allowed to show the "Add to Google Wallet" link. Defaults to `APP_URL`.
    #[env("MOBILE_PASS_GOOGLE_ORIGINS", separator = ",")]
    pub google_origins: Vec<String>,
}

impl std::fmt::Debug for MobilePassConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MobilePassConfig")
            .field("organization_name", &self.organization_name)
            .field("apple_team_id", &self.apple_team_id)
            .field("apple_pass_type_id", &self.apple_pass_type_id)
            .field("apple_web_service_url", &self.apple_web_service_url)
            .field("google_issuer_id", &self.google_issuer_id)
            .field("google_origins", &self.google_origins)
            .finish_non_exhaustive()
    }
}
