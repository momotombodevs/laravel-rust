/// Why share links could not be built.
///
/// It converts into `laravel::Error` with `?`, so handlers can return `laravel::Result`. The
/// messages never repeat the page's URL or text, because they may hold personal data or tokens.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ShareError {
    /// The page's URL could not be parsed as an absolute URL.
    #[error("the page URL is not a valid absolute URL: {reason}")]
    InvalidUrl {
        /// What the URL parser reported.
        reason: String,
    },

    /// The page's URL uses a scheme other than `http` or `https`, such as `javascript`.
    #[error("the page URL must use http or https, not `{scheme}`")]
    UnsupportedScheme {
        /// The scheme that was given.
        scheme: String,
    },

    /// The page's URL holds a user name or password, which sharing would publish.
    #[error("the page URL must not contain a user name or password")]
    CredentialsInUrl,

    /// The page's URL is longer than [`Share::MAX_URL_LENGTH`](crate::Share::MAX_URL_LENGTH).
    #[error("the page URL is longer than {max} bytes")]
    UrlTooLong {
        /// The limit, in bytes.
        max: usize,
    },

    /// The text is longer than [`Share::MAX_TEXT_LENGTH`](crate::Share::MAX_TEXT_LENGTH).
    #[error("the share text is longer than {max} bytes")]
    TextTooLong {
        /// The limit, in bytes.
        max: usize,
    },

    /// A network's name is not one this package knows.
    #[error(
        "`{name}` is not a network; use whatsapp, telegram, facebook, x, linkedin, reddit or email"
    )]
    UnknownNetwork {
        /// The name that was given.
        name: String,
    },

    /// A list of networks names none.
    #[error("the list of networks is empty")]
    NoNetworks,
}
