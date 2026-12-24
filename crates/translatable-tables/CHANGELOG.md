# Changelog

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
