use std::fmt;

use laravel::config::{Config, Env, Section};

use crate::error::ClockworkError;

// Names a production server goes by besides Laravel's own `production`, in any letter case.
const PRODUCTION_NAMES: [&str; 3] = ["production", "prod", "live"];

// Where `APP_DEBUG` alone turns Clockwork on.
const DEVELOPMENT_NAMES: [&str; 4] = ["local", "testing", "development", "dev"];

/// The package's settings, read from `CLOCKWORK_*` environment variables.
///
/// Applications can override any field in their `with_config` callback:
/// `config.section_mut::<ClockworkConfig>().enable = Some(false);`
#[derive(Clone, Section)]
#[non_exhaustive]
pub struct ClockworkConfig {
    /// Whether requests are recorded and served to the extension. Unset, it follows `APP_DEBUG`
    /// when `APP_ENV` is `local`, `testing`, `development` or `dev`, and is off elsewhere.
    #[env("CLOCKWORK_ENABLE")]
    pub enable: Option<bool>,

    /// Whether Clockwork may run when `APP_ENV` is `production`, `prod` or `live`, in any letter
    /// case. Off, it stays disabled there whatever `CLOCKWORK_ENABLE` and `APP_DEBUG` say.
    #[env("CLOCKWORK_ALLOW_PRODUCTION", default = false)]
    pub allow_production: bool,

    /// A password the extension must send before it can read recorded requests. Unset, anyone who
    /// can reach `/__clockwork` can read them.
    ///
    /// As in the PHP package, `CLOCKWORK_AUTHENTICATION=true` takes the password from
    /// `CLOCKWORK_AUTHENTICATION_PASSWORD`, and `false` asks for none.
    #[env("CLOCKWORK_AUTHENTICATION")]
    pub authentication: Option<String>,

    /// How many minutes a stored request is kept before `clockwork:clean` deletes it.
    #[env("CLOCKWORK_STORAGE_EXPIRATION", default = 10080)]
    pub storage_expiration: u64,

    /// How many requests are kept on disk; the oldest are deleted past this number.
    #[env("CLOCKWORK_STORAGE_MAX_REQUESTS", default = 100)]
    pub storage_max_requests: usize,

    /// How many queries, and how many log entries, one request keeps.
    #[env("CLOCKWORK_MAX_ENTRIES", default = 500)]
    pub max_entries: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Activation {
    Off,
    RefusedInProduction,
    NeedsEnable,
    On,
}

impl ClockworkConfig {
    /// Whether Clockwork is on for this application: `CLOCKWORK_ENABLE`, or `APP_DEBUG` in a
    /// development environment when unset, and never in production unless
    /// `CLOCKWORK_ALLOW_PRODUCTION` is true.
    #[must_use]
    pub fn is_enabled(config: &Config) -> bool {
        Self::activation(config) == Activation::On
    }

    pub(crate) fn activation(config: &Config) -> Activation {
        let clockwork = config.section::<Self>();
        let environment = config.app.env.as_str();
        if !clockwork.enable.unwrap_or(config.app.debug) {
            Activation::Off
        } else if is_one_of(environment, &PRODUCTION_NAMES) {
            if clockwork.allow_production {
                Activation::On
            } else {
                Activation::RefusedInProduction
            }
        } else if clockwork.enable.is_none() && !is_one_of(environment, &DEVELOPMENT_NAMES) {
            Activation::NeedsEnable
        } else {
            Activation::On
        }
    }

    /// Reads `CLOCKWORK_AUTHENTICATION` as the switch it is in the PHP package too.
    pub(crate) fn resolve_password(&mut self, env: &Env) {
        match self.authentication.as_deref().and_then(as_switch) {
            Some(true) => {
                if let Some(password) = env.get("CLOCKWORK_AUTHENTICATION_PASSWORD") {
                    self.authentication = Some(password);
                }
            }
            Some(false) => self.authentication = None,
            None => {}
        }
    }

    /// Refuses a switch without a password, which would make `true` the password.
    pub(crate) fn validate(&self) -> Result<(), ClockworkError> {
        match self.authentication.as_deref().and_then(as_switch) {
            Some(true) => Err(ClockworkError::MissingPassword),
            _ => Ok(()),
        }
    }
}

fn is_one_of(environment: &str, names: &[&str]) -> bool {
    names
        .iter()
        .any(|name| environment.eq_ignore_ascii_case(name))
}

fn as_switch(value: &str) -> Option<bool> {
    if value.eq_ignore_ascii_case("true") {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

impl fmt::Debug for ClockworkConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClockworkConfig")
            .field("enable", &self.enable)
            .field("allow_production", &self.allow_production)
            .field(
                "authentication",
                &self.authentication.as_ref().map(|_| "[redacted]"),
            )
            .field("storage_expiration", &self.storage_expiration)
            .field("storage_max_requests", &self.storage_max_requests)
            .field("max_entries", &self.max_entries)
            .finish()
    }
}
