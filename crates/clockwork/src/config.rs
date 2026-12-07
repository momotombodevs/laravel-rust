use std::fmt;

use laravel::config::{Config, Section};

/// The package's settings, read from `CLOCKWORK_*` environment variables.
///
/// Applications can override any field in their `with_config` callback:
/// `config.section_mut::<ClockworkConfig>().enable = Some(false);`
#[derive(Clone, Section)]
pub struct ClockworkConfig {
    /// Whether requests are recorded and served to the extension. Unset, it follows `APP_DEBUG`.
    #[env("CLOCKWORK_ENABLE")]
    pub enable: Option<bool>,

    /// Whether Clockwork may run when `APP_ENV` is `production`. Off, it stays disabled there
    /// whatever `CLOCKWORK_ENABLE` and `APP_DEBUG` say.
    #[env("CLOCKWORK_ALLOW_PRODUCTION", default = false)]
    pub allow_production: bool,

    /// A password the extension must send before it can read recorded requests. Unset, anyone who
    /// can reach `/__clockwork` can read them.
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
    On,
}

impl ClockworkConfig {
    /// Whether Clockwork is on for this application: `CLOCKWORK_ENABLE`, or `APP_DEBUG` when unset,
    /// and never in production unless `CLOCKWORK_ALLOW_PRODUCTION` is true.
    #[must_use]
    pub fn is_enabled(config: &Config) -> bool {
        Self::activation(config) == Activation::On
    }

    pub(crate) fn activation(config: &Config) -> Activation {
        let clockwork = config.section::<Self>();
        if !clockwork.enable.unwrap_or(config.app.debug) {
            Activation::Off
        } else if config.app.env.is_production() && !clockwork.allow_production {
            Activation::RefusedInProduction
        } else {
            Activation::On
        }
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
