# Laravel Rust packages by Momotombo Devs

Packages for [Laravel Rust](https://laravel.com/rust). Each crate lives in [`crates/`](crates) and is published on crates.io on its own, so you install only the ones you need.

> [!NOTE]
> These packages are maintained by the community. They are not affiliated with, or endorsed by, Laravel.

| Crate | What it does |
| --- | --- |
| [`laravel-pdf-merger`](crates/pdf-merger) | Merge PDF files: whole documents or selected pages, from paths, bytes or storage disks, saved to a file or a disk, downloaded, or shown in the browser. A port of `webklex/laravel-pdfmerger` |

## Compatibility

| Packages | Laravel Rust | Rust |
| --- | --- | --- |
| 0.1 | 0.2 | 1.99 or later |

Laravel Rust is in beta, and a new minor version may change its API.

## Installing a package

Every package is a normal crate. Add it, and register its service provider in `src/app.rs` when it has one:

```shell
cargo add laravel-pdf-merger
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_pdf_merger::PdfMergerServiceProvider);
    })
```

Each package's README explains its configuration and API.

## Development

```shell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

A new package goes in `crates/<name>/`, inherits the workspace's package fields, dependencies and lints, and gets a row in the table above.

## Releasing

Merging a new crate, or a version bump, into `main` publishes it: the release workflow publishes every crate whose current version is not on crates.io yet. It needs a repository secret named `CARGO_REGISTRY_TOKEN` with a crates.io API token that can publish new crates and update existing ones. A crate with `publish = false` is left alone.

The CI and release workflows are adapted from [laravel-rust/crates](https://github.com/laravel-rust/crates) (MIT).

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
