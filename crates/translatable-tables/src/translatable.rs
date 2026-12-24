use std::future::Future;

use laravel::db::Builder;
use laravel::model::{Eager, HasMany, Model, Relation};
use laravel::str::Str;

use crate::columns::{TranslationColumns, locale_of};
use crate::error::TranslatableError;
use crate::locale::{Locale, Locales};
use crate::translations::{Translations, save_translations};

/// A model whose translated attributes live in a translations table, one row per locale.
///
/// Implement it next to the model's `#[has_many]` relation to its translation model:
///
/// ```no_run
/// use laravel::db::Builder;
/// use laravel::model::{HasMany, Relation, model};
/// use laravel_translatable_tables::Translatable;
///
/// #[model]
/// pub struct Post {
///     pub id: i64,
///     #[has_many]
///     pub translations: HasMany<PostTranslation>,
/// }
///
/// #[model]
/// pub struct PostTranslation {
///     pub id: i64,
///     pub post_id: i64,
///     pub locale: String,
///     pub title: String,
///     pub body: Option<String>,
/// }
///
/// impl Translatable for Post {
///     type Translation = PostTranslation;
///
///     const TRANSLATED_ATTRIBUTES: &'static [&'static str] = &["title", "body"];
///
///     fn translations_relation()
///     -> impl Relation<Self, Related = PostTranslation> + Fn(&Self) -> Builder<PostTranslation> {
///         Post::translations
///     }
///
///     fn loaded_translations(&self) -> &HasMany<PostTranslation> {
///         &self.translations
///     }
/// }
/// ```
///
/// When the model's translations are loaded, with [`with_translations`](Self::with_translations)
/// or `with(Post::translations)`, the reading methods take the loaded rows as all of the model's
/// translations and run no query. Otherwise each call runs one query. Don't load a filtered subset
/// of the relation into the model: its missing locales would read as untranslated.
pub trait Translatable: Model {
    /// The model of one row of the translations table. It needs a `locale` column and the
    /// [`translation_foreign_key`](Self::translation_foreign_key) column.
    type Translation: Model;

    /// The columns of [`Translation`](Self::Translation) that may be saved, filtered, and ordered
    /// by. Any other name is refused before a query runs.
    const TRANSLATED_ATTRIBUTES: &'static [&'static str];

    /// The model's `#[has_many]` relation to its translations, such as `Post::translations`.
    fn translations_relation()
    -> impl Relation<Self, Related = Self::Translation> + Fn(&Self) -> Builder<Self::Translation>;

    /// The field of that relation, such as `&self.translations`.
    fn loaded_translations(&self) -> &HasMany<Self::Translation>;

    /// The translations table's column that holds the model's key: the model's name in snake case
    /// with `_id`, such as `post_id` for `Post` and `blog_post_id` for `BlogPost`.
    ///
    /// Override it when the `#[has_many]` relation names another `foreign_key`.
    #[must_use]
    fn translation_foreign_key() -> String {
        format!("{}_id", Self::META.name.snake())
    }

    /// The eager load of the translations in every configured locale, for `with` or `load`.
    ///
    /// Every locale is loaded so that the reading methods answer any locale from the loaded rows,
    /// including one other than the current or fallback locale.
    ///
    /// Listing many models with it runs two queries in all, one for the models and one for their
    /// translations:
    ///
    /// ```ignore
    /// let posts = Post::query().with(Post::with_translations()?).get().await?;
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Locales::configured`], and [`TranslatableError::MissingColumn`] when the
    /// translation model lacks the `locale` or foreign key column.
    ///
    /// # Panics
    ///
    /// Panics when [`translations_relation`](Self::translations_relation) isn't a relation method
    /// that `#[model]` generated, as `Relation::query` does.
    fn with_translations() -> Result<Eager<Self, Self::Translation>, TranslatableError> {
        let columns = TranslationColumns::of::<Self>()?;
        let locales = Locales::configured()?;
        let wanted: Vec<String> = locales
            .all()
            .iter()
            .map(|locale| locale.as_str().to_owned())
            .collect();
        let locale = columns.qualified(columns.locale());

        Ok(Self::translations_relation().query(move |query| query.filter(locale.is_in(wanted))))
    }

    /// The translation in exactly `locale`, without falling back. Read from the loaded
    /// translations when they are loaded, and queried otherwise.
    ///
    /// # Errors
    ///
    /// [`TranslatableError::MissingColumn`] when the translation model lacks a needed column, and
    /// the query's error.
    fn translate(
        &self,
        locale: &Locale,
    ) -> impl Future<Output = laravel::Result<Option<Self::Translation>>> + Send {
        async move {
            let columns = TranslationColumns::of::<Self>()?;
            if let Some(loaded) = self.loaded_translations().try_loaded() {
                return Ok(loaded
                    .iter()
                    .find(|translation| locale_of(*translation).as_deref() == Some(locale.as_str()))
                    .cloned());
            }

            (Self::translations_relation())(self)
                .filter(columns.qualified(columns.locale()).eq(locale.as_str()))
                .first()
                .await
        }
    }

    /// The translation in `locale`, or else in `TRANSLATABLE_TABLES_FALLBACK_LOCALE`. Without
    /// loaded translations, falling back runs a second query.
    ///
    /// # Errors
    ///
    /// The errors of [`translate`](Self::translate) and [`Locales::configured`].
    fn translate_or_default(
        &self,
        locale: &Locale,
    ) -> impl Future<Output = laravel::Result<Option<Self::Translation>>> + Send {
        async move {
            if let Some(translation) = self.translate(locale).await? {
                return Ok(Some(translation));
            }
            let locales = Locales::configured()?;
            match locales.fallback().filter(|fallback| *fallback != locale) {
                Some(fallback) => self.translate(fallback).await,
                None => Ok(None),
            }
        }
    }

    /// The translation in `locale`, falling back as `TRANSLATABLE_TABLES_USE_FALLBACK` says: like
    /// [`translate_or_default`](Self::translate_or_default) when it's on, and like
    /// [`translate`](Self::translate) when it's off.
    ///
    /// # Errors
    ///
    /// The errors of [`translate`](Self::translate) and [`Locales::configured`].
    fn translation(
        &self,
        locale: &Locale,
    ) -> impl Future<Output = laravel::Result<Option<Self::Translation>>> + Send {
        async move {
            if Locales::configured()?.use_fallback() {
                self.translate_or_default(locale).await
            } else {
                self.translate(locale).await
            }
        }
    }

    /// Whether the model has a translation in exactly `locale`. Read from the loaded translations
    /// when they are loaded, and queried otherwise.
    ///
    /// # Errors
    ///
    /// The errors of [`translate`](Self::translate).
    fn has_translation(
        &self,
        locale: &Locale,
    ) -> impl Future<Output = laravel::Result<bool>> + Send {
        async move {
            let columns = TranslationColumns::of::<Self>()?;
            if let Some(loaded) = self.loaded_translations().try_loaded() {
                return Ok(loaded.iter().any(|translation| {
                    locale_of(translation).as_deref() == Some(locale.as_str())
                }));
            }

            (Self::translations_relation())(self)
                .filter(columns.qualified(columns.locale()).eq(locale.as_str()))
                .exists()
                .await
        }
    }

    /// Creates or updates the translation of each locale in `translations`, in one transaction, on
    /// the connection that the model was read from.
    ///
    /// Each locale's row is upserted on the unique (foreign key, `locale`) index, so saving the
    /// same translations again changes nothing. Attributes that `translations` doesn't set keep
    /// their stored values. Loaded translations aren't refreshed; load them again to read the
    /// saved values.
    ///
    /// ```ignore
    /// let (es, en) = (Locale::parse("es")?, Locale::parse("en")?);
    ///
    /// post.save_translations(
    ///     Translations::new()
    ///         .set(&es, "title", "Hola")
    ///         .set(&en, "title", "Hello"),
    /// )
    /// .await?;
    /// ```
    ///
    /// # Errors
    ///
    /// [`TranslatableError::UnknownAttribute`] for an attribute outside
    /// [`TRANSLATED_ATTRIBUTES`](Self::TRANSLATED_ATTRIBUTES), before any query runs, and the
    /// error of the query that failed, after rolling every row back.
    fn save_translations(
        &self,
        translations: Translations,
    ) -> impl Future<Output = laravel::Result<()>> + Send {
        save_translations(self, translations)
    }
}
