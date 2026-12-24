/// Why a recorded request could not be stored or read.
///
/// It converts into `laravel::Error` with `?`, so handlers and commands can return `laravel::Result`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ClockworkError {
    /// The text is not an id this package generates, so it never names a stored file.
    #[error("`{0}` is not a Clockwork request id")]
    InvalidId(String),

    /// A stored request could not be written or read as JSON.
    #[error("a Clockwork request could not be encoded or decoded: {0}")]
    Json(#[from] serde_json::Error),

    /// `CLOCKWORK_AUTHENTICATION` is `true`, but no password is set.
    #[error(
        "`CLOCKWORK_AUTHENTICATION` is `true`, so `CLOCKWORK_AUTHENTICATION_PASSWORD` must hold the password"
    )]
    MissingPassword,
}
