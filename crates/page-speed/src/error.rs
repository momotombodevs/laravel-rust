/// Why a setting was rejected or a response could not be read.
///
/// It converts into `laravel::Error` with `?`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PageSpeedError {
    /// A `PAGE_SPEED_SKIP` entry is not a path pattern.
    #[error(
        "`{pattern}` is not a path pattern; write a path such as `admin/*`, without spaces, `?` or `#`"
    )]
    InvalidSkipPattern {
        /// The entry as it was written.
        pattern: String,
    },

    /// The body of a response that was going to be optimized failed while it was read.
    #[error("could not read the response body: {0}")]
    Body(#[source] laravel::axum::Error),
}
