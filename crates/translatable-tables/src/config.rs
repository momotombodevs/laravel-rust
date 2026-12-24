use std::fmt;
use std::sync::OnceLock;

use laravel::config::Section;

use crate::error::TranslatableError;
use crate::locale::Locales;

/// The package's locale settings, read from environment variables.
///
/// The service provider checks them when the application boots: every locale must be a
/// language tag such as `en` or `pt-BR`, and the default and fallback locales must be among
/// [`locales`](field@Self::locales). Applications can override any field in their `with_config`
/// callback:
/// `config.section_mut::<TranslatableTablesConfig>().use_fallback = true;`
#[derive(Debug, Clone, Section)]
#[non_exhaustive]
pub struct TranslatableTablesConfig {
    /// The locales a model may be translated into, such as `en,es,fr`.
    #[env("TRANSLATABLE_TABLES_LOCALES", separator = ",", default = vec!["en".to_owned()])]
    pub locales: Vec<String>,

    /// The current locale when a request or command doesn't set one.
    #[env("TRANSLATABLE_TABLES_LOCALE", default = "en")]
    pub locale: String,

    /// The locale to read when a model has no translation in the requested one.
    #[env("TRANSLATABLE_TABLES_FALLBACK_LOCALE")]
    pub fallback_locale: Option<String>,

    /// Whether [`Translatable::translation`](crate::Translatable::translation) falls back to
    /// [`fallback_locale`](Self::fallback_locale).
    #[env("TRANSLATABLE_TABLES_USE_FALLBACK", default = false)]
    pub use_fallback: bool,

    pub(crate) parsed: ParsedLocales,
}

impl TranslatableTablesConfig {
    pub(crate) fn locales(&self) -> Result<Locales, TranslatableError> {
        self.parsed
            .0
            .get_or_init(|| Locales::from_config(self))
            .clone()
    }
}

#[derive(Default)]
pub(crate) struct ParsedLocales(OnceLock<Result<Locales, TranslatableError>>);

impl Clone for ParsedLocales {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl fmt::Debug for ParsedLocales {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ParsedLocales")
    }
}
