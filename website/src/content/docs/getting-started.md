---
title: Getting started
description: Install a Laravel Rust package from crates.io, register its service provider, configure it from .env, and check which versions it supports.
sidebar:
  order: 1
---

Every package is a normal Rust crate for [Laravel Rust](https://laravel.com/rust). You add it to your application with Cargo, register its service provider when it has one, and configure it from your `.env` file.

## Install a package

Add the crate from crates.io:

```shell
cargo add laravel-pdfmerger
```

Then register its service provider in `src/app.rs`, so the application reads the package's settings and loads its routes, commands, middleware or migrations:

```rust title="src/app.rs"
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_pdfmerger::PdfMergerServiceProvider);
    })
```

Each package page lists the provider's name and what it registers. Some packages, such as `laravel-pdfmerger` and `laravel-share`, also work without their provider when you don't need their settings.

## Configure it

Packages read their settings from environment variables that start with the package's name, so they never collide with your own or another package's:

```ini title=".env"
PDF_MERGER_FILE_NAME=documents.pdf
SENTRY_DSN=https://key@o0.ingest.sentry.io/0
PAGE_SPEED_ENABLE=false
```

Your application's own configuration runs after every provider, so you can also override a setting in code:

```rust title="src/app.rs"
Application::configure()
    .with_config(|config, _| {
        config.section_mut::<laravel_pdfmerger::PdfMergerConfig>().compress = false;
    })
```

## Optional features

Packages turn on only the Laravel Rust features their own code needs, because Cargo enables a feature for your whole application once any dependency asks for it. Extra integrations are opt-in Cargo features. For example, `laravel-share` adds a MiniJinja view function only when you ask for it:

```shell
cargo add laravel-share --features minijinja
```

Packages that store data, such as `laravel-authentication-log` and `laravel-translatable-tables`, enable Laravel Rust's `database` feature but never a database driver. Your application chooses PostgreSQL, MySQL or SQLite.

## Compatibility

| Packages | Laravel Rust | Rust |
| --- | --- | --- |
| 0.1 | 0.2 | 1.99 or later |

Laravel Rust is in beta, and a new minor version may change its API. Each package's changelog is in its folder on [GitHub](https://github.com/momotombodevs/laravel-rust/tree/main/crates).

## Get help or contribute

Found a bug or a missing feature? [Open an issue](https://github.com/momotombodevs/laravel-rust/issues) on GitHub. Pull requests are welcome; the repository's `AGENTS.md` explains how a package is laid out and tested.
