/// Why the authentication log could not do what was asked.
///
/// It converts into `laravel::Error` with `?`, so handlers and commands can return
/// `laravel::Result`. Database and notification failures arrive as `laravel::Error` directly.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AuthenticationLogError {
    /// `AuthenticationLogServiceProvider` isn't registered, so the package has no settings.
    #[error(
        "register laravel_authentication_log::AuthenticationLogServiceProvider in `with_providers`"
    )]
    ProviderNotRegistered,

    /// `AUTHENTICATION_LOG_PURGE_DAYS` is zero, or reaches back before the year -9999.
    #[error(
        "AUTHENTICATION_LOG_PURGE_DAYS must be at least 1 and reach no earlier than the year -9999, but it is {days}"
    )]
    InvalidPurgeDays {
        /// The configured number of days.
        days: u32,
    },

    /// `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW` is zero or too long to represent.
    #[error(
        "AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW must be at least 1 minute, but it is {minutes}"
    )]
    InvalidFailedNotifyWindow {
        /// The configured number of minutes.
        minutes: u32,
    },
}
