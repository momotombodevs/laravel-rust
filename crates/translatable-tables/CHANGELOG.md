# Changelog

## 0.2.0 - 2026-12-24

- Breaking: requires Laravel Rust 0.5. For Laravel Rust 0.2, stay on 0.1. Migrations take `Transaction` instead of `AnyTransaction`, as Laravel's [upgrade guide](https://laravel.com/rust/docs/upgrade) explains.
- Breaking: `TranslatableTablesConfig` is `#[non_exhaustive]`, so a new setting is no longer a breaking change. Change it with `config.section_mut`, as before; a struct literal no longer compiles.
- Breaking: `TranslationQueries` is sealed, so a new method is no longer a breaking change. Calling its methods stays the same; only implementing the trait for another type stops compiling.
- Laravel Rust 0.4 and later store `Ulid` keys in lowercase. If your translations have `Ulid` keys, follow the upgrade guide to lowercase the stored ones.

## 0.1.1 - 2026-12-24

- Security: `save_translations` writes to the connection the model was read from. With several databases, such as one per tenant, it wrote to the default one, and could overwrite the translation of another model with the same key.
- Fixed: translations with a `Uuid` or `Ulid` key are saved. The insert failed because the key was missing.
- Fixed: simultaneous `save_translations` calls on SQLite wait for each other. Most of them failed with "database is locked".
- Fixed: docs.rs can build the documentation.
- Documented: falling back runs a second query unless the translations are loaded, and `cursor_paginate` doesn't support `order_by_translation`.
- Added the copyright notices of `Astrotomic/laravel-translatable` to the license.

## 0.1.0 - 2026-12-07

- `Translatable` trait for models whose translations live in a table per model, one row per locale.
- `translate`, `translate_or_default`, `translation` and `has_translation`, reading loaded translations without a query.
- `save_translations`: one transaction, an upsert per locale.
- `where_translation`, `where_translation_in` and `order_by_translation` on model queries, with attribute names checked against the model.
- `with_translations` to load the translations of a list, in every configured locale, in one query.
- `translations_table` for the migration.
- `Locale`, parsed against the configured locales, and a per-request current locale.
- `TRANSLATABLE_TABLES_LOCALES`, `TRANSLATABLE_TABLES_LOCALE`, `TRANSLATABLE_TABLES_FALLBACK_LOCALE` and `TRANSLATABLE_TABLES_USE_FALLBACK` settings.
