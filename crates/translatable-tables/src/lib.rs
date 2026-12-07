//! Model translations for Laravel Rust, stored in a translations table per model with one row
//! per locale (`post_translations` for `Post`).
//!
//! A Rust port of [`astrotomic/laravel-translatable`](https://github.com/Astrotomic/laravel-translatable).
//!
//! ```no_run
//! use laravel::db::Direction;
//! use laravel_translatable_tables::{Locale, Translatable, TranslationQueries};
//! # use laravel::db::Builder;
//! # use laravel::model::{HasMany, Relation, model};
//! # #[model]
//! # pub struct Post { pub id: i64, #[has_many] pub translations: HasMany<PostTranslation> }
//! # #[model]
//! # pub struct PostTranslation { pub id: i64, pub post_id: i64, pub locale: String, pub title: String }
//! # impl Translatable for Post {
//! #     type Translation = PostTranslation;
//! #     const TRANSLATED_ATTRIBUTES: &'static [&'static str] = &["title"];
//! #     fn translations_relation()
//! #     -> impl Relation<Self, Related = PostTranslation> + Fn(&Self) -> Builder<PostTranslation> {
//! #         Post::translations
//! #     }
//! #     fn loaded_translations(&self) -> &HasMany<PostTranslation> { &self.translations }
//! # }
//!
//! # async fn example() -> laravel::Result<()> {
//! let posts = Post::query()
//!     .where_translation("title", "Hola")?
//!     .order_by_translation("title", Direction::Asc)?
//!     .with(Post::with_translations()?)
//!     .get()
//!     .await?;
//!
//! let spanish = Locale::parse("es")?;
//! for post in &posts {
//!     let title = post.translate_or_default(&spanish).await?.map(|row| row.title);
//! }
//! # Ok(()) }
//! ```

mod columns;
mod config;
mod error;
mod locale;
mod migration;
mod provider;
mod query;
mod translatable;
mod translations;

pub use config::TranslatableTablesConfig;
pub use error::TranslatableError;
pub use locale::{Locale, Locales};
pub use migration::translations_table;
pub use provider::TranslatableTablesServiceProvider;
pub use query::TranslationQueries;
pub use translatable::Translatable;
pub use translations::Translations;
