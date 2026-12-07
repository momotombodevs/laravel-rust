use std::fmt;
use std::sync::Arc;

use laravel::context::{self, Context};

use crate::config::TranslatableTablesConfig;
use crate::error::{TranslatableError, echoed};

const CURRENT_LOCALE_KEY: &str = "translatable_tables.locale";
const MAX_LOCALE_LENGTH: usize = 35;

/// One of the locales in `TRANSLATABLE_TABLES_LOCALES`, such as `es` or `pt-BR`.
///
/// The only ways to get one are [`Locale::parse`], [`Locale::current`], and [`Locales`], which
/// check the text against the configuration, so a `Locale` is always a configured locale.
///
/// ```ignore
/// let spanish = Locale::parse("es")?;
/// let title = post.translate(&spanish).await?.map(|translation| translation.title);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Locale(String);

impl Locale {
    /// Returns the configured locale written as `text`, such as a route parameter or a header.
    ///
    /// # Errors
    ///
    /// [`TranslatableError::UnsupportedLocale`] when `text` is not a configured locale, and the
    /// errors of [`Locales::configured`].
    pub fn parse(text: &str) -> Result<Self, TranslatableError> {
        Locales::configured()?.parse(text)
    }

    /// Returns the locale of the current request or command: the one set with
    /// [`set_current`](Self::set_current), or `TRANSLATABLE_TABLES_LOCALE`.
    ///
    /// # Errors
    ///
    /// The errors of [`Locales::configured`].
    pub fn current() -> Result<Self, TranslatableError> {
        Locales::configured()?.current()
    }

    /// Makes this the locale of the current request or command, such as from a middleware.
    ///
    /// It lasts until the request or command ends, and a queued job dispatched from it starts
    /// with the same locale.
    ///
    /// # Errors
    ///
    /// [`TranslatableError::OutsideApplication`] outside a request, command, or test.
    pub fn set_current(&self) -> Result<(), TranslatableError> {
        inside_application()?;
        context::add_hidden(CURRENT_LOCALE_KEY, self.as_str());
        Ok(())
    }

    /// The locale's text, such as `"es"`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl AsRef<str> for Locale {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// The configured locales, checked: each is a language tag, and the default and fallback locales
/// are among them.
#[derive(Debug, Clone)]
pub struct Locales(Arc<LocaleSettings>);

#[derive(Debug)]
struct LocaleSettings {
    all: Vec<Locale>,
    default: Locale,
    fallback: Option<Locale>,
    use_fallback: bool,
}

impl Locales {
    /// Checks `config` and returns its locales.
    ///
    /// # Errors
    ///
    /// [`TranslatableError::InvalidConfig`] when no locale is configured, when one is not a
    /// language tag or is listed twice, when the default or fallback locale is not listed, or
    /// when `use_fallback` is on without a fallback locale.
    pub fn from_config(config: &TranslatableTablesConfig) -> Result<Self, TranslatableError> {
        let mut all: Vec<Locale> = Vec::with_capacity(config.locales.len());
        for text in &config.locales {
            if !is_language_tag(text) {
                return Err(invalid(format!(
                    "TRANSLATABLE_TABLES_LOCALES has {:?}, which is not a language tag such as `en` or `pt-BR`",
                    echoed(text)
                )));
            }
            if all.iter().any(|locale| locale.0 == *text) {
                return Err(invalid(format!(
                    "TRANSLATABLE_TABLES_LOCALES lists {text:?} twice"
                )));
            }
            all.push(Locale(text.clone()));
        }
        if all.is_empty() {
            return Err(invalid("TRANSLATABLE_TABLES_LOCALES is empty".to_owned()));
        }

        let listed = |variable: &str, text: &str| {
            all.iter()
                .find(|locale| locale.0 == text)
                .cloned()
                .ok_or_else(|| {
                    invalid(format!(
                        "{variable} is {:?}, which TRANSLATABLE_TABLES_LOCALES doesn't list",
                        echoed(text)
                    ))
                })
        };
        let default = listed("TRANSLATABLE_TABLES_LOCALE", &config.locale)?;
        let fallback = match config.fallback_locale.as_deref() {
            None | Some("") => None,
            Some(text) => Some(listed("TRANSLATABLE_TABLES_FALLBACK_LOCALE", text)?),
        };
        if config.use_fallback && fallback.is_none() {
            return Err(invalid(
                "TRANSLATABLE_TABLES_USE_FALLBACK is on, but TRANSLATABLE_TABLES_FALLBACK_LOCALE is not set".to_owned(),
            ));
        }

        Ok(Self(Arc::new(LocaleSettings {
            all,
            default,
            fallback,
            use_fallback: config.use_fallback,
        })))
    }

    /// Returns the locales of the running application's configuration, checked once per
    /// application.
    ///
    /// # Errors
    ///
    /// [`TranslatableError::OutsideApplication`] outside a request, command, or test,
    /// [`TranslatableError::NotRegistered`] when the service provider isn't registered, and the
    /// errors of [`from_config`](Self::from_config).
    pub fn configured() -> Result<Self, TranslatableError> {
        inside_application()?;
        let config = laravel::config();
        let section = config
            .get::<TranslatableTablesConfig>()
            .ok_or(TranslatableError::NotRegistered)?;
        section.locales()
    }

    /// Returns the configured locale written as `text`.
    ///
    /// # Errors
    ///
    /// [`TranslatableError::UnsupportedLocale`] when `text` is not one of them.
    pub fn parse(&self, text: &str) -> Result<Locale, TranslatableError> {
        self.0
            .all
            .iter()
            .find(|locale| locale.0 == text)
            .cloned()
            .ok_or_else(|| TranslatableError::UnsupportedLocale(echoed(text)))
    }

    /// Returns the locale set with [`Locale::set_current`] in this request or command, or the
    /// default locale.
    ///
    /// # Errors
    ///
    /// [`TranslatableError::OutsideApplication`] outside a request, command, or test, and
    /// [`TranslatableError::UnsupportedLocale`] when the context holds a locale that isn't
    /// configured.
    pub fn current(&self) -> Result<Locale, TranslatableError> {
        inside_application()?;
        match context::get_hidden::<String>(CURRENT_LOCALE_KEY) {
            Some(text) => self.parse(&text),
            None => Ok(self.0.default.clone()),
        }
    }

    /// Every configured locale, in the configured order.
    #[must_use]
    pub fn all(&self) -> &[Locale] {
        &self.0.all
    }

    /// `TRANSLATABLE_TABLES_LOCALE`, the locale when a request or command doesn't set one.
    #[must_use]
    pub fn default_locale(&self) -> &Locale {
        &self.0.default
    }

    /// `TRANSLATABLE_TABLES_FALLBACK_LOCALE`, if set.
    #[must_use]
    pub fn fallback(&self) -> Option<&Locale> {
        self.0.fallback.as_ref()
    }

    /// `TRANSLATABLE_TABLES_USE_FALLBACK`.
    #[must_use]
    pub fn use_fallback(&self) -> bool {
        self.0.use_fallback
    }
}

fn invalid(message: String) -> TranslatableError {
    TranslatableError::InvalidConfig(message)
}

fn inside_application() -> Result<(), TranslatableError> {
    Context::current()
        .map(|_| ())
        .ok_or(TranslatableError::OutsideApplication)
}

fn is_language_tag(text: &str) -> bool {
    if text.len() > MAX_LOCALE_LENGTH {
        return false;
    }
    let mut subtags = text.split(['-', '_']);
    let primary_is_valid = subtags.next().is_some_and(|primary| {
        (2..=8).contains(&primary.len()) && primary.bytes().all(|byte| byte.is_ascii_alphabetic())
    });
    primary_is_valid
        && subtags.all(|subtag| {
            (1..=8).contains(&subtag.len())
                && subtag.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(
        locales: &[&str],
        locale: &str,
        fallback: Option<&str>,
        use_fallback: bool,
    ) -> TranslatableTablesConfig {
        TranslatableTablesConfig {
            locales: locales.iter().map(|&locale| locale.to_owned()).collect(),
            locale: locale.to_owned(),
            fallback_locale: fallback.map(str::to_owned),
            use_fallback,
            ..TranslatableTablesConfig::default()
        }
    }

    #[test]
    fn language_tags_are_letters_then_short_alphanumeric_subtags() {
        for tag in ["en", "es", "pt-BR", "zh_Hant", "es-419", "sr-Latn-RS"] {
            assert!(is_language_tag(tag), "{tag} should be a language tag");
        }
        for text in [
            "",
            "e",
            "e1",
            "en-",
            "en--US",
            "en US",
            "en;drop",
            "../en",
            "en-ÜS",
            "en-toolongsubtag",
        ] {
            assert!(
                !is_language_tag(text),
                "{text:?} should not be a language tag"
            );
        }
        assert!(!is_language_tag(&format!("en{}", "-abc".repeat(10))));
    }

    #[test]
    fn parsing_accepts_only_configured_locales() {
        let locales =
            Locales::from_config(&config(&["en", "es"], "en", Some("en"), false)).unwrap();

        assert_eq!(locales.parse("es").unwrap().as_str(), "es");
        assert!(matches!(
            locales.parse("fr"),
            Err(TranslatableError::UnsupportedLocale(text)) if text == "fr"
        ));
        assert!(matches!(
            locales.parse("ES"),
            Err(TranslatableError::UnsupportedLocale(_))
        ));
    }

    #[test]
    fn an_unsupported_locale_echoes_at_most_64_characters() {
        let locales = Locales::from_config(&config(&["en"], "en", None, false)).unwrap();

        let Err(TranslatableError::UnsupportedLocale(text)) = locales.parse(&"x".repeat(10_000))
        else {
            panic!("a long text should be unsupported");
        };
        assert_eq!(text.len(), 64);
    }

    #[test]
    fn the_default_and_fallback_locales_must_be_listed() {
        assert!(Locales::from_config(&config(&["en"], "es", None, false)).is_err());
        assert!(Locales::from_config(&config(&["en"], "en", Some("fr"), false)).is_err());
        assert!(Locales::from_config(&config(&[], "en", None, false)).is_err());
        assert!(Locales::from_config(&config(&["en", "en"], "en", None, false)).is_err());
        assert!(Locales::from_config(&config(&["en", "e n"], "en", None, false)).is_err());
    }

    #[test]
    fn using_the_fallback_needs_a_fallback_locale() {
        assert!(Locales::from_config(&config(&["en"], "en", None, true)).is_err());
        assert!(Locales::from_config(&config(&["en"], "en", Some(""), true)).is_err());

        let locales = Locales::from_config(&config(&["en", "es"], "es", Some("en"), true)).unwrap();
        assert_eq!(locales.default_locale().as_str(), "es");
        assert_eq!(locales.fallback().map(Locale::as_str), Some("en"));
        assert!(locales.use_fallback());
    }

    #[test]
    fn the_current_locale_needs_the_application() {
        let locales = Locales::from_config(&config(&["en"], "en", None, false)).unwrap();

        assert!(matches!(
            locales.current(),
            Err(TranslatableError::OutsideApplication)
        ));
        assert!(matches!(
            Locale::current(),
            Err(TranslatableError::OutsideApplication)
        ));
    }
}
