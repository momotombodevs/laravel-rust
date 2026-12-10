---
title: "Translate Laravel Rust models: laravel-translatable-tables"
description: Multilingual Laravel Rust models with a translations table per model, fallback locales and eager loading. A port of astrotomic/laravel-translatable.
order: 7
ports: astrotomic/laravel-translatable
portsUrl: https://github.com/Astrotomic/laravel-translatable
---

`laravel-translatable-tables` stores the translated columns of your Laravel Rust models in a separate table, with one row per record and locale: `posts` gets a `post_translations` table. Use it for multilingual content such as blog posts, product catalogs or help articles, when you want to filter and order by a translated column, add a language without a migration per column, and keep each translation a normal, indexed row.

{{readme}}

## Frequently asked questions

### Should I store translations in a table or as JSON?

This package uses a table per model, one row per locale, which keeps each translated column indexable and lets you filter and order by it in SQL. If you prefer JSON columns, look at a port of `spatie/laravel-translatable` instead.

### How do I avoid N+1 queries when listing translated models?

Load the translations with the list: `Post::query().with(Post::with_translations()?)`. Reading a translation from a loaded model runs no query, so 50 posts cost 2 queries, not 51.

### How is the current locale chosen?

Laravel Rust has no application locale yet, so the package keeps its own. It starts as `TRANSLATABLE_TABLES_LOCALE`, and `Locale::set_current` changes it for one request, for example in a middleware that reads the URL or a header.

### Can a user's input choose which column is sorted or filtered?

Only columns in `TRANSLATED_ATTRIBUTES`. Any other name is refused with `UnknownAttribute` before a query is built, and every value is a bound parameter.

### Which databases does it support?

It uses the driver your application enables: PostgreSQL, MySQL or SQLite. The tests run on SQLite.
