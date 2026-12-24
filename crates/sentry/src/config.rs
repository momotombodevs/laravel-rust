use std::fmt;

use laravel::config::Section;
use sentry::types::Dsn;

use crate::error::SentryError;

/// The package's settings, read from `SENTRY_*` environment variables.
///
/// Applications can override any field in their `with_config` callback:
/// `config.section_mut::<SentryConfig>().traces_sample_rate = 0.2;`
#[derive(Clone, Section)]
#[non_exhaustive]
pub struct SentryConfig {
    /// Where events go. Without it, nothing is sent and the application runs as usual.
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,

    /// The environment events are tagged with. Defaults to the application's `APP_ENV`.
    #[env("SENTRY_ENVIRONMENT")]
    pub environment: Option<String>,

    /// The release events are tagged with, such as a version or a commit.
    #[env("SENTRY_RELEASE")]
    pub release: Option<String>,

    /// The share of error events that is sent, from `0.0` to `1.0`.
    #[env("SENTRY_SAMPLE_RATE", default = 1.0)]
    pub sample_rate: f32,

    /// The share of requests traced for performance, from `0.0` to `1.0`. `0.0` turns tracing off,
    /// unless a `traces_sampler` set with
    /// [`with_options`](crate::SentryServiceProvider::with_options) decides instead.
    #[env("SENTRY_TRACES_SAMPLE_RATE", default = 0.0)]
    pub traces_sample_rate: f32,

    /// Whether personal data is sent: the client's IP address, the user's email address, headers
    /// whose names look like credentials (such as cookies, authorization, tokens, keys and
    /// signatures), secret-looking query values, and path segments that look like tokens.
    #[env("SENTRY_SEND_DEFAULT_PII", default = false)]
    pub send_default_pii: bool,

    /// Whether `info` and `warn` log lines are kept as breadcrumbs on the next event.
    #[env("SENTRY_BREADCRUMBS_LOGS_ENABLED", default = true)]
    pub breadcrumbs_logs: bool,
}

impl fmt::Debug for SentryConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SentryConfig")
            .field("dsn", &self.dsn.as_ref().map(|_| "[Filtered]"))
            .field("environment", &self.environment)
            .field("release", &self.release)
            .field("sample_rate", &self.sample_rate)
            .field("traces_sample_rate", &self.traces_sample_rate)
            .field("send_default_pii", &self.send_default_pii)
            .field("breadcrumbs_logs", &self.breadcrumbs_logs)
            .finish()
    }
}

#[derive(Clone)]
pub(crate) struct Settings {
    pub(crate) dsn: Dsn,
    pub(crate) environment: String,
    pub(crate) release: Option<String>,
    pub(crate) sample_rate: f32,
    pub(crate) traces_sample_rate: f32,
    pub(crate) send_default_pii: bool,
    pub(crate) breadcrumbs_logs: bool,
    pub(crate) tracing: bool,
}

impl fmt::Debug for Settings {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Settings")
            .field("dsn", &"[Filtered]")
            .field("environment", &self.environment)
            .field("release", &self.release)
            .field("sample_rate", &self.sample_rate)
            .field("traces_sample_rate", &self.traces_sample_rate)
            .field("send_default_pii", &self.send_default_pii)
            .field("breadcrumbs_logs", &self.breadcrumbs_logs)
            .field("tracing", &self.tracing)
            .finish()
    }
}

impl Settings {
    pub(crate) fn traces(&self) -> bool {
        self.tracing
    }
}

impl SentryConfig {
    pub(crate) fn settings(&self, app_env: &str) -> Result<Option<Settings>, SentryError> {
        let Some(dsn) = non_blank(self.dsn.as_deref()) else {
            return Ok(None);
        };
        let dsn = dsn
            .parse::<Dsn>()
            .map_err(|error| SentryError::InvalidDsn {
                reason: error.to_string(),
            })?;

        Ok(Some(Settings {
            dsn,
            environment: non_blank(self.environment.as_deref())
                .unwrap_or(app_env)
                .to_owned(),
            release: non_blank(self.release.as_deref()).map(str::to_owned),
            sample_rate: rate("SENTRY_SAMPLE_RATE", self.sample_rate)?,
            traces_sample_rate: rate("SENTRY_TRACES_SAMPLE_RATE", self.traces_sample_rate)?,
            send_default_pii: self.send_default_pii,
            breadcrumbs_logs: self.breadcrumbs_logs,
            tracing: self.traces_sample_rate > 0.0,
        }))
    }
}

fn non_blank(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn rate(variable: &'static str, value: f32) -> Result<f32, SentryError> {
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(SentryError::SampleRateOutOfRange { variable, value })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DSN: &str = "https://public@sentry.example.com/1";

    fn config() -> SentryConfig {
        SentryConfig {
            dsn: Some(DSN.to_owned()),
            ..SentryConfig::default()
        }
    }

    #[test]
    fn defaults_send_errors_without_personal_data_or_tracing() {
        let config = SentryConfig::default();

        assert_eq!(config.dsn, None);
        assert!((config.sample_rate - 1.0).abs() < f32::EPSILON);
        assert!(config.traces_sample_rate.abs() < f32::EPSILON);
        assert!(!config.send_default_pii);
        assert!(config.breadcrumbs_logs);
    }

    #[test]
    fn a_missing_or_blank_dsn_turns_reporting_off() {
        assert!(
            SentryConfig::default()
                .settings("production")
                .unwrap()
                .is_none()
        );

        let blank = SentryConfig {
            dsn: Some("  ".to_owned()),
            ..SentryConfig::default()
        };
        assert!(blank.settings("production").unwrap().is_none());
    }

    #[test]
    fn the_environment_defaults_to_the_application_environment() {
        let settings = config().settings("staging").unwrap().unwrap();
        assert_eq!(settings.environment, "staging");
        assert!(!settings.traces());

        let named = SentryConfig {
            environment: Some("eu-production".to_owned()),
            release: Some("1.4.0".to_owned()),
            traces_sample_rate: 0.25,
            ..config()
        };
        let settings = named.settings("staging").unwrap().unwrap();
        assert_eq!(settings.environment, "eu-production");
        assert_eq!(settings.release.as_deref(), Some("1.4.0"));
        assert!(settings.traces());
    }

    #[test]
    fn an_invalid_dsn_is_an_error_that_does_not_repeat_it() {
        let config = SentryConfig {
            dsn: Some("not-a-dsn-secret".to_owned()),
            ..SentryConfig::default()
        };

        let error = config.settings("production").unwrap_err();
        assert!(matches!(error, SentryError::InvalidDsn { .. }));
        assert!(!error.to_string().contains("not-a-dsn-secret"));
    }

    #[test]
    fn sample_rates_outside_zero_to_one_are_errors() {
        let too_high = SentryConfig {
            sample_rate: 1.5,
            ..config()
        };
        assert!(matches!(
            too_high.settings("production"),
            Err(SentryError::SampleRateOutOfRange {
                variable: "SENTRY_SAMPLE_RATE",
                ..
            })
        ));

        let negative = SentryConfig {
            traces_sample_rate: -0.1,
            ..config()
        };
        assert!(matches!(
            negative.settings("production"),
            Err(SentryError::SampleRateOutOfRange {
                variable: "SENTRY_TRACES_SAMPLE_RATE",
                ..
            })
        ));
    }

    #[test]
    fn debug_output_leaves_the_dsn_out() {
        let config = config();
        let settings = config.settings("production").unwrap().unwrap();

        assert!(!format!("{config:?}").contains("public@"));
        assert!(!format!("{settings:?}").contains("public@"));
    }
}
