# Laravel Rust packages by Momotombo Devs

Packages for [Laravel Rust](https://laravel.com/rust). Each crate lives in [`crates/`](crates) and is published on crates.io on its own, so you install only the ones you need. The documentation is at [laravel-rust.momotombo.dev](https://laravel-rust.momotombo.dev/).

> [!NOTE]
> These packages are maintained by the community. They are not affiliated with, or endorsed by, Laravel.

| Crate | What it does |
| --- | --- |
| [`laravel-pdfmerger`](crates/pdf-merger) | Merge PDF files: whole documents or selected pages, from paths, bytes or storage disks, saved to a file or a disk, downloaded, or shown in the browser. A port of `webklex/laravel-pdfmerger` |
| [`laravel-share`](crates/share) | Share links for WhatsApp, Telegram, Facebook, X, LinkedIn, Reddit and email, as data for Inertia or HTML for views. A port of `jorenvanhocht/laravel-share` |
| [`laravel-authentication-log`](crates/authentication-log) | Log sign-ins, failed sign-ins and sign-outs with IP address, browser and time, email users about new devices, and purge old entries. A port of `rappasoft/laravel-authentication-log` |
| [`laravel-page-speed`](crates/page-speed) | Middleware that shrinks HTML responses: collapse whitespace, remove comments, elide attributes and quotes, trim URLs, prefetch DNS and defer JavaScript. A port of `renatomarinho/laravel-page-speed` |
| [`sentry-laravel-rust`](crates/sentry) | Report errors to Sentry with request, user, context and job data, optional performance tracing, and a `sentry:test` command. A port of `sentry/sentry-laravel` |
| [`laravel-clockwork`](crates/clockwork) | Records each request's timing, database queries and logs, and shows them in the Clockwork browser extension. A port of `itsgoingd/clockwork` |
| [`laravel-translatable-tables`](crates/translatable-tables) | Model translations stored in a translations table per model, one row per locale. A port of `astrotomic/laravel-translatable` |
| [`laravel-mobile-pass`](crates/mobile-pass) | Apple Wallet and Google Wallet event tickets: build, deliver, store and push updates. A port of `spatie/laravel-mobile-pass` |

## Compatibility

| Packages | Laravel Rust | Rust |
| --- | --- | --- |
| 0.2 | 0.5 | 1.99 or later |
| 0.1 | 0.2 | 1.99 or later |

Laravel Rust is in beta, and a new minor version may change its API.

## Installing a package

Every package is a normal crate. Add it, and register its service provider in `src/app.rs` when it has one:

```shell
cargo add laravel-pdfmerger
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_pdfmerger::PdfMergerServiceProvider);
    })
```

Each package's README explains its configuration and API.

## Development

```shell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

A new package goes in `crates/<name>/`, inherits the workspace's package fields, dependencies and lints, and gets a row in the table above and a page in [`website/`](website), which builds the documentation site from each crate's README.

## Releasing

The full guide, in Spanish, is [PUBLICAR.md](PUBLICAR.md).

Merging a new crate, or a version bump, into `main` publishes it: the release workflow publishes every crate whose current version is not on crates.io yet, tags it `<crate>-v<version>`, and creates a GitHub release from its `CHANGELOG.md`. `scripts/bump-version.sh <crate> <patch|minor|major>` prepares a version bump. It needs a repository secret named `CARGO_REGISTRY_TOKEN` with a crates.io API token that can publish new crates and update existing ones. A crate with `publish = false` is left alone.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
