use laravel::config::Section;

/// The package's settings, read from `AUTHENTICATION_LOG_*` environment variables.
///
/// Applications can override any field in their `with_config` callback:
/// `config.section_mut::<AuthenticationLogConfig>().notify_failed = true;`
#[derive(Debug, Clone, Section)]
#[non_exhaustive]
pub struct AuthenticationLogConfig {
    /// Whether a user is emailed when they sign in from an IP address and browser they have not
    /// signed in from before. A user's first sign-in never sends one.
    #[env("AUTHENTICATION_LOG_NOTIFY_NEW_DEVICE", default = true)]
    pub notify_new_device: bool,

    /// Whether a user is emailed when a sign-in to their account fails.
    #[env("AUTHENTICATION_LOG_NOTIFY_FAILED", default = false)]
    pub notify_failed: bool,

    /// For how many minutes after a failed sign-in email no other one is sent to the same user,
    /// however many attempts fail. Must be at least 1.
    #[env("AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW", default = 60)]
    pub failed_notify_window: u32,

    /// How many days `authentication-log:purge` keeps entries for. Must be at least 1.
    #[env("AUTHENTICATION_LOG_PURGE_DAYS", default = 365)]
    pub purge_days: u32,
}
