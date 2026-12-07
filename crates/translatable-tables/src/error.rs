use laravel::errors::Status;

/// Why a locale, an attribute, or the package's configuration was refused.
///
/// It converts into `laravel::Error` with `?`. An unsupported locale responds with `404`, an
/// unknown attribute with `400`, and the other variants with `500`.
#[derive(Debug, Clone, thiserror::Error, Status)]
#[non_exhaustive]
pub enum TranslatableError {
    /// The text is not one of `TRANSLATABLE_TABLES_LOCALES`.
    #[error("{0:?} is not one of the configured locales")]
    #[status(404)]
    UnsupportedLocale(String),

    /// The attribute is not in the model's `TRANSLATED_ATTRIBUTES`.
    #[error("{attribute:?} is not a translated attribute of `{model}`")]
    #[status(400)]
    UnknownAttribute {
        /// The translatable model's name.
        model: &'static str,
        /// The attribute that was asked for.
        attribute: String,
    },

    /// A translation model lacks a column the package reads or writes.
    #[error("`{model}` has no `{column}` column; a translation model needs it")]
    MissingColumn {
        /// The translation model's name.
        model: &'static str,
        /// The missing column.
        column: String,
    },

    /// The `TRANSLATABLE_TABLES_*` settings are inconsistent.
    #[error("invalid translatable-tables configuration: {0}")]
    InvalidConfig(String),

    /// The settings were read before `TranslatableTablesServiceProvider` was registered.
    #[error(
        "register `TranslatableTablesServiceProvider` to read the TRANSLATABLE_TABLES_* settings"
    )]
    NotRegistered,

    /// The current locale was read or set outside a request, command, or test.
    #[error("the current locale can only be used inside the application")]
    OutsideApplication,
}

const ECHOED_INPUT_LIMIT: usize = 64;

pub(crate) fn echoed(input: &str) -> String {
    input.chars().take(ECHOED_INPUT_LIMIT).collect()
}
