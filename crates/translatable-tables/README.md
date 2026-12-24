# laravel-translatable-tables

Model translations for [Laravel Rust](https://laravel.com/rust), stored in a translations table per model: `post_translations` holds one row per post and locale. Read a translation with a fallback, save several locales at once, filter and order by a translated column, and load the translations of a whole list in one extra query.

A Rust port of [`astrotomic/laravel-translatable`](https://github.com/Astrotomic/laravel-translatable). Community package, not affiliated with Laravel.

```rust
use laravel::db::Direction;
use laravel::prelude::*;
use laravel_translatable_tables::{Locale, Translatable, TranslationQueries};

pub async fn index(Params(locale): Params<String>) -> laravel::Result<String> {
    Locale::parse(&locale)?.set_current()?;
    let current = Locale::current()?;

    let posts = Post::query()
        .order_by_translation("title", Direction::Asc)?
        .with(Post::with_translations()?)
        .get()
        .await?;

    let mut titles = Vec::new();
    for post in &posts {
        if let Some(translation) = post.translation(&current).await? {
            titles.push(translation.title);
        }
    }
    Ok(titles.join("\n"))
}
```

## Installation

```shell
cargo add laravel-translatable-tables
```

There is no driver to choose: the crate uses the database driver your application enables on its own `laravel-rust` dependency (`database-postgres`, `database-mysql` or `database-sqlite`).

Register the service provider in `src/app.rs`. It reads the `TRANSLATABLE_TABLES_*` settings and refuses to boot when they don't agree with each other:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_translatable_tables::TranslatableTablesServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(TranslatableTablesServiceProvider);
    })
}
```

## The translations table

`translations_table` writes the migration for you. For `posts` it creates `post_translations` with an `id`, a `post_id` that references `posts.id` and is deleted with its post, an indexed `locale`, your columns, and a unique index on (`post_id`, `locale`):

```rust
// database/migrations/2026_12_07_000001_create_post_translations_table.rs
use laravel::db::Transaction;
use laravel_translatable_tables::translations_table;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    translations_table(tx.schema(), "posts", |table| {
        table.string("title");
        table.text("body").nullable();
    })
    .await
}
```

The parent table needs an integer `id`. For a UUID or ULID key, write the migration by hand with the same columns and unique index.

## The models

Give the model a `#[has_many]` relation to its translation model and implement `Translatable`:

```rust
use laravel::db::Builder;
use laravel::model::{HasMany, Relation, model};
use laravel_translatable_tables::Translatable;

#[model]
pub struct Post {
    pub id: i64,
    #[has_many]
    pub translations: HasMany<PostTranslation>,
}

#[model]
pub struct PostTranslation {
    pub id: i64,
    pub post_id: i64,
    pub locale: String,
    pub title: String,
    pub body: Option<String>,
}

impl Translatable for Post {
    type Translation = PostTranslation;

    const TRANSLATED_ATTRIBUTES: &'static [&'static str] = &["title", "body"];

    fn translations_relation()
    -> impl Relation<Self, Related = PostTranslation> + Fn(&Self) -> Builder<PostTranslation> {
        Post::translations
    }

    fn loaded_translations(&self) -> &HasMany<PostTranslation> {
        &self.translations
    }
}
```

`TRANSLATED_ATTRIBUTES` is the allow list: only these columns can be saved, filtered, or ordered by. The foreign key is the model's name in snake case with `_id` (`post_id`, `blog_post_id`); override `translation_foreign_key` when your relation names another one.

## Reading translations

```rust
let spanish = Locale::parse("es")?;

post.translate(&spanish).await?;            // Option<PostTranslation>, exactly `es`
post.translate_or_default(&spanish).await?; // `es`, else the fallback locale
post.translation(&spanish).await?;          // follows TRANSLATABLE_TABLES_USE_FALLBACK
post.has_translation(&spanish).await?;      // bool
```

Each call runs one query, and `translate_or_default` and `translation` run a second one when they fall back. When the translations are loaded with `with_translations`, the calls read the loaded rows and run none, so a list of 50 posts costs 2 queries, not 51:

```rust
let posts = Post::query().with(Post::with_translations()?).get().await?;
```

`with_translations` loads every configured locale, so a loaded post answers any locale from memory, the current one, the fallback, or a third. The loaded rows are taken as all of the model's translations, so don't load a filtered subset of the relation into it.

## Saving translations

```rust
use laravel_translatable_tables::Translations;

post.save_translations(
    Translations::new()
        .set(&Locale::parse("es")?, "title", "Hola")
        .set(&Locale::parse("en")?, "title", "Hello"),
)
.await?;
```

Every attribute is checked before any SQL runs, and all locales are written in one transaction: either every row is saved or none is. Saving again updates the row of that locale (the unique index makes it an upsert) and leaves the attributes you didn't set as they were. When the translation model has `created_at` and `updated_at`, they are filled in, and a `Uuid` or `Ulid` key is generated.

With several databases, the translations are saved where the reading methods look for them: on the connection the post was read from, unless the translation model names its own with `#[model(connection = "..")]`.

## Filtering and ordering

```rust
use laravel::db::Direction;
use laravel_translatable_tables::TranslationQueries;

Post::query().where_translation("title", "Hola")?;                     // in any locale
Post::query().where_translation_in(&Locale::parse("es")?, "title", "Hola")?;
Post::query().order_by_translation("title", Direction::Asc)?;           // current locale
```

`where_translation` keeps the models with a matching translation (an `exists` subquery, so no duplicates). `order_by_translation` orders by the column in the current locale and puts models without that translation last, in both directions. Paginate that order with `paginate` or `simple_paginate`: `cursor_paginate` only orders by the model's own columns, and returns an error.

## The current locale

The package keeps a current locale of its own, apart from the one [Laravel's localization](https://laravel.com/rust/docs/localization) uses for its messages (`APP_LOCALE`): changing one doesn't change the other. It starts as `TRANSLATABLE_TABLES_LOCALE`, and a request changes it with `Locale::set_current`, which stores it in the request's [context](https://laravel.com/rust/docs/context) as a hidden value. It lasts for that request (and for jobs it dispatches, which carry the context), and never leaks into another request. Set it in a handler, as above, or in a middleware that reads the route or a header:

```rust
use laravel::http::{Next, Request, Response, middleware};
use laravel_translatable_tables::Locale;

#[middleware]
pub async fn set_locale(request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(locale) = request.header("x-locale") {
        Locale::parse(locale)?.set_current()?;
    }
    Ok(next.run(request).await)
}
```

`Locale::parse` accepts only the configured locales and answers anything else with a 404, so an unknown locale in a URL is a missing page, not an error.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `TRANSLATABLE_TABLES_LOCALES` | `en` | The locales the application supports, comma separated, such as `en,es,fr`. |
| `TRANSLATABLE_TABLES_LOCALE` | `en` | The current locale until a request sets another. It must be one of the locales. |
| `TRANSLATABLE_TABLES_FALLBACK_LOCALE` | none | The locale `translate_or_default` falls back to. It must be one of the locales. |
| `TRANSLATABLE_TABLES_USE_FALLBACK` | `false` | Whether `translation` falls back. Needs a fallback locale. |

To set them in code, add this to `configure()` in `src/app.rs`:

```rust
.with_config(|config, _| {
    let translatable = config.section_mut::<laravel_translatable_tables::TranslatableTablesConfig>();
    translatable.locales = vec!["en".into(), "es".into()];
})
```

## Coming from PHP

| PHP | Rust |
| --- | --- |
| `use Translatable;` and `$translatedAttributes` | `impl Translatable for Post` and `TRANSLATED_ATTRIBUTES` |
| `$post->translate('es')` | `post.translate(&locale).await?` |
| `$post->translateOrDefault('fr')` | `post.translate_or_default(&locale).await?` |
| `$post->hasTranslation('es')` | `post.has_translation(&locale).await?` |
| `$post->fill(['es' => ['title' => 'Hola']])->save()` | `post.save_translations(Translations::new().set(..))` |
| `Post::whereTranslation('title', 'Hola')` | `Post::query().where_translation("title", "Hola")?` |
| `Post::orderByTranslation('title')` | `Post::query().order_by_translation("title", Direction::Asc)?` |
| `Post::withTranslation()` | `Post::query().with(Post::with_translations()?)` |
| `config/translatable.php` | `TRANSLATABLE_TABLES_*` variables |

## Design

What the framework offers, read in the laravel-rust sources and docs, decided the shape:

- **No derive.** `#[model]` already gives each model a `META` with its table and columns, and each `#[has_many]` method is a `Relation` that can be eager-loaded with a scoped query. A trait with default methods on top of those is enough; a proc-macro would only save the `translations_relation` and `loaded_translations` lines.
- **One relation, two uses.** `translations_relation` returns the relation function itself. As a `Relation` it builds the eager load (`Relation::query` filtered to the configured locales); called on a model it gives that model's translations query.
- **Scopes as a builder extension.** Laravel Rust has no model scopes, so `where_translation` and `order_by_translation` are a `TranslationQueries` trait on `Builder<M>`. They use correlated subqueries rather than joins, so the result is still a plain `Builder<Post>` with no duplicate rows or column clashes.
- **Column names are identifiers.** They come only from `TRANSLATED_ATTRIBUTES` and the models' `META`, and a name that isn't declared is refused with `UnknownAttribute` before a query is built. Values and locales are always bound parameters.
- **A current locale of its own.** The package keeps one in the request context (see above), and doesn't follow the framework's.
- **Saving uses the unique index.** Each locale is an upsert on (`post_id`, `locale`) inside one transaction. A locale that already has a row is updated in place instead, because PostgreSQL and SQLite check `NOT NULL` columns of the would-be insert before they see the conflict, which would make a partial update fail.
- **Prefixed settings.** The PHP package's `TRANSLATABLE_*` variables are `TRANSLATABLE_TABLES_*` here, following the workspace rule that every package prefixes what it puts in shared namespaces, and avoiding a clash with other translation packages.
- **No driver of its own.** The crate enables only `laravel-rust`'s `database` feature and relies on the driver the application enables, so it never forces a second driver on an application. The `database` feature of laravel-rust 0.5 doesn't compile without a driver, so the crate can't be built on its own and is released without Cargo's standalone verify build.

## Security

- Attribute names, including ones from a request such as `?sort=title`, are checked against `TRANSLATED_ATTRIBUTES` and never reach SQL otherwise. The key, foreign key and `locale` columns are not attributes.
- Every value is a bound parameter.
- Locales are parsed into `Locale` against the configured list. The error for an unknown locale echoes at most 64 characters of it.
- Saving is atomic, so a failed row leaves no half-written translations.

## Limitations

- A translation model with a `String` key can't be saved, because nothing generates one. Use an integer, `Uuid` or `Ulid` key.
- Integer parent keys only for `translations_table`; other keys need a hand-written migration.
- No automatic translated attributes on the model itself (PHP's `$post->title`): read them from the translation.
- No locale-country fallback (`es-MX` to `es`), no per-attribute fallback, and no `translatedAttributes` in JSON output.
- `where_translation` compares with `=`; there is no `like` variant yet.
- The tests run on SQLite. They were also run by hand on PostgreSQL 17 and MySQL 9.7 for version 0.2, but not on every change.

## Compatibility

laravel-rust 0.5 and Rust 1.99 or later. Version 0.1 of this package works with laravel-rust 0.2.

## Testing

```shell
cargo test -p laravel-translatable-tables
```

## Credits

- [Astrotomic](https://github.com/Astrotomic), for the original PHP package and its API.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
