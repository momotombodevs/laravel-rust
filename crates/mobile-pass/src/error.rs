/// Why a pass could not be built, signed, stored, delivered or updated.
///
/// It converts into `laravel::Error` with `?`, so handlers can return `laravel::Result`. Messages
/// never contain certificates, keys, passwords, authentication tokens or push tokens.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
#[non_exhaustive]
pub enum MobilePassError {
    /// A wallet was used without the settings it needs.
    #[error("{wallet} is not configured: set {missing}")]
    NotConfigured {
        /// `Apple Wallet` or `Google Wallet`.
        wallet: &'static str,
        /// The environment variables that are missing.
        missing: String,
    },

    /// A credential from the configuration could not be read or parsed.
    #[error("{credential} could not be loaded: {reason}")]
    InvalidCredential {
        /// Which credential, named by its environment variable.
        credential: &'static str,
        /// What went wrong, without the credential itself.
        reason: String,
    },

    /// A value given to the ticket builder is not allowed.
    #[error("invalid {field}: {reason}")]
    #[status(422)]
    InvalidTicket {
        /// The field that was rejected.
        field: &'static str,
        /// Why it was rejected.
        reason: String,
    },

    /// Signing the pass failed.
    #[error("the pass could not be signed: {0}")]
    Signing(String),

    /// Writing the `.pkpass` archive failed.
    #[error("the pass archive could not be written: {0}")]
    Archive(String),

    /// Google Wallet answered with an error or could not be reached.
    #[error("Google Wallet request failed: {0}")]
    Google(String),
}

impl MobilePassError {
    pub(crate) fn signing(error: impl std::fmt::Display) -> Self {
        Self::Signing(error.to_string())
    }

    pub(crate) fn archive(error: impl std::fmt::Display) -> Self {
        Self::Archive(error.to_string())
    }

    pub(crate) fn google(error: impl std::fmt::Display) -> Self {
        Self::Google(error.to_string())
    }

    pub(crate) fn invalid_ticket(field: &'static str, reason: impl Into<String>) -> Self {
        Self::InvalidTicket {
            field,
            reason: reason.into(),
        }
    }

    pub(crate) fn invalid_credential(credential: &'static str, reason: impl Into<String>) -> Self {
        Self::InvalidCredential {
            credential,
            reason: reason.into(),
        }
    }
}
