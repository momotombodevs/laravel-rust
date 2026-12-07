/// Why the Sentry settings can't be used.
///
/// [`SentryServiceProvider`](crate::SentryServiceProvider) returns it from `boot`, so a
/// misconfigured application stops at startup instead of silently losing its errors. It converts
/// into `laravel::Error` with `?`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SentryError {
    /// `SENTRY_DSN` is set but isn't a Sentry DSN. The value is left out of the message.
    #[error("`SENTRY_DSN` is not a valid Sentry DSN: {reason}")]
    InvalidDsn {
        /// What the DSN parser reported.
        reason: String,
    },

    /// A sample rate is outside `0.0..=1.0`.
    #[error("`{variable}` is {value}, but a sample rate must be between 0.0 and 1.0")]
    SampleRateOutOfRange {
        /// The environment variable that holds the rate.
        variable: &'static str,
        /// The rate that was given.
        value: f32,
    },
}
