# Changelog

## 0.1.0 - 2026-12-07

- `Translatable` trait for models whose translations live in a table per model, one row per locale.
- `translate`, `translate_or_default`, `translation` and `has_translation`, reading loaded translations without a query.
- `save_translations`: one transaction, an upsert per locale.
- `where_translation`, `where_translation_in` and `order_by_translation` on model queries, with attribute names checked against the model.
- `with_translations` to load the translations of a list, in every configured locale, in one query.
- `translations_table` for the migration.
- `Locale`, parsed against the configured locales, and a per-request current locale.
- `TRANSLATABLE_TABLES_LOCALES`, `TRANSLATABLE_TABLES_LOCALE`, `TRANSLATABLE_TABLES_FALLBACK_LOCALE` and `TRANSLATABLE_TABLES_USE_FALLBACK` settings.
