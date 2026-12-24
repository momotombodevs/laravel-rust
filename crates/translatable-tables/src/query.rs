use laravel::db::{self, Builder, Condition, Direction, IntoExpr};
use laravel::model::Model;

use crate::columns::TranslationColumns;
use crate::error::TranslatableError;
use crate::locale::Locale;
use crate::translatable::Translatable;

/// Filters and orderings of a [`Translatable`] model's query by its translated attributes,
/// the PHP package's `whereTranslation` and `orderByTranslation` scopes.
///
/// ```no_run
/// use laravel::db::Direction;
/// use laravel_translatable_tables::{Translatable, TranslationQueries};
/// # use laravel::db::Builder;
/// # use laravel::model::{HasMany, Relation, model};
/// # #[model]
/// # pub struct Post { pub id: i64, #[has_many] pub translations: HasMany<PostTranslation> }
/// # #[model]
/// # pub struct PostTranslation { pub id: i64, pub post_id: i64, pub locale: String, pub title: String }
/// # impl Translatable for Post {
/// #     type Translation = PostTranslation;
/// #     const TRANSLATED_ATTRIBUTES: &'static [&'static str] = &["title"];
/// #     fn translations_relation()
/// #     -> impl Relation<Self, Related = PostTranslation> + Fn(&Self) -> Builder<PostTranslation> {
/// #         Post::translations
/// #     }
/// #     fn loaded_translations(&self) -> &HasMany<PostTranslation> { &self.translations }
/// # }
///
/// # async fn example() -> laravel::Result<()> {
/// let posts = Post::query()
///     .where_translation("title", "Hola")?
///     .order_by_translation("title", Direction::Asc)?
///     .with(Post::with_translations()?)
///     .get()
///     .await?;
/// # Ok(()) }
/// ```
///
/// The attribute is checked against the model's
/// [`TRANSLATED_ATTRIBUTES`](Translatable::TRANSLATED_ATTRIBUTES) before it becomes a column
/// name, so it may come from a request (a `?sort=title` parameter, for example). Values are bound
/// as query parameters.
///
/// Only `Builder<M>` implements this trait, so a new method isn't a breaking change.
pub trait TranslationQueries: sealed::Sealed + Sized {
    /// Keeps the models with a translation, in any locale, whose `attribute` equals `value`.
    ///
    /// # Errors
    ///
    /// [`TranslatableError::UnknownAttribute`] when `attribute` isn't a translated attribute, and
    /// [`TranslatableError::MissingColumn`] when the translation model lacks a needed column.
    fn where_translation(
        self,
        attribute: &str,
        value: impl IntoExpr,
    ) -> Result<Self, TranslatableError>;

    /// Keeps the models whose translation in `locale` has `attribute` equal to `value`.
    ///
    /// # Errors
    ///
    /// The errors of [`where_translation`](Self::where_translation).
    fn where_translation_in(
        self,
        locale: &Locale,
        attribute: &str,
        value: impl IntoExpr,
    ) -> Result<Self, TranslatableError>;

    /// Orders the models by `attribute` of their translation in the current locale. Models
    /// without a translation in that locale come last on every database.
    ///
    /// The query can be paginated with `paginate` and `simple_paginate`. `cursor_paginate` returns
    /// an error, because it orders by the model's own columns only.
    ///
    /// # Errors
    ///
    /// The errors of [`where_translation`](Self::where_translation) and of [`Locale::current`].
    fn order_by_translation(
        self,
        attribute: &str,
        direction: Direction,
    ) -> Result<Self, TranslatableError>;
}

fn where_translated<M: Translatable>(
    query: Builder<M>,
    locale: Option<&Locale>,
    attribute: &str,
    value: impl IntoExpr,
) -> Result<Builder<M>, TranslatableError> {
    let matching = translated::<M>(attribute, locale)?;
    Ok(query.filter(db::exists(
        matching.rows.filter(matching.attribute.eq(value)),
    )))
}

mod sealed {
    pub trait Sealed {}

    impl<M: super::Translatable> Sealed for super::Builder<M> {}
}

impl<M: Translatable> TranslationQueries for Builder<M> {
    fn where_translation(
        self,
        attribute: &str,
        value: impl IntoExpr,
    ) -> Result<Self, TranslatableError> {
        where_translated(self, None, attribute, value)
    }

    fn where_translation_in(
        self,
        locale: &Locale,
        attribute: &str,
        value: impl IntoExpr,
    ) -> Result<Self, TranslatableError> {
        where_translated(self, Some(locale), attribute, value)
    }

    fn order_by_translation(
        self,
        attribute: &str,
        direction: Direction,
    ) -> Result<Self, TranslatableError> {
        let current = Locale::current()?;
        let translated = translated::<M>(attribute, Some(&current))?;
        let value = db::expr(translated.rows.select([translated.attribute]).limit(1));

        Ok(self
            .order_by(db::expr(value.clone().is_null()).asc())
            .order_by(value.order(direction)))
    }
}

struct Translated {
    rows: Builder,
    attribute: db::Expr,
}

fn translated<M: Translatable>(
    attribute: &str,
    locale: Option<&Locale>,
) -> Result<Translated, TranslatableError> {
    let columns = TranslationColumns::of::<M>()?;
    let attribute = columns.qualified(columns.attribute::<M>(attribute)?);
    let belongs_to_model: Condition = columns
        .qualified(columns.foreign_key())
        .eq(M::META.key.expr());

    let mut rows = db::table(columns.table()).filter(belongs_to_model);
    if let Some(connection) = M::Translation::META.connection {
        rows = rows.connection(connection);
    }
    if let Some(locale) = locale {
        rows = rows.filter(columns.qualified(columns.locale()).eq(locale.as_str()));
    }
    Ok(Translated { rows, attribute })
}
