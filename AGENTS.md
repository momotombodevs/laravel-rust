# Laravel Rust packages by Momotombo Devs

A Cargo workspace of Laravel Rust packages. Each package is a library crate in `crates/<name>/` that an application installs with `cargo add` and activates by adding its service provider in `src/app.rs`. The package guide is https://laravel.com/rust/docs/packages. The framework's docs for the exact version these crates use are in Cargo's registry at `~/.cargo/registry/src/*/laravel-rust-<version>/docs/`; read those instead of answering from memory, because the framework is young and changes between minor versions.

Every crate inherits `edition`, `rust-version`, `license`, `authors` and `repository` from `[workspace.package]`, shared dependencies from `[workspace.dependencies]`, and the lints from `[workspace.lints]` (`missing_docs` included: document every public item). A new crate gets a row in the root `README.md` table and a page on the website: `website/src/packages/<directory>.md` (see `website/AGENTS.md`), and its `Cargo.toml` sets `homepage` to that page's URL, `https://laravel-rust.momotombo.dev/packages/<directory>/`. The website renders each crate's `README.md`, so the README is the package's documentation in both places.

The layout below is `crates/pdf-merger/`; other crates follow the same shape.

## Layout

`src/` follows the layout of a Laravel Rust application, so put each kind of code where an application would:

- `src/lib.rs`: only `mod` declarations and the public exports. Declare every new module here; Rust silently skips a file no `mod` line names, so `discover` never sees its commands, services, or config sections.
- `src/provider.rs`: `PdfMergerServiceProvider`. It only registers the package's parts with the application; logic goes in the modules below.
- `src/config.rs`: `#[derive(Section)]` configuration structs, read from `PDF_MERGER_*` environment variables.
- `src/merger.rs`: `PdfMerger` and `MergedPdf`, the merge itself on top of `lopdf`. It has no Laravel types, so it works outside an application.
- `src/pages.rs`: `Pages`, the page selection, and its parsing from text such as `"1-3, 7"`.
- `src/error.rs`: `PdfMergeError`. It converts into `laravel::Error` with `?`.
- `src/integration.rs`: everything that needs Laravel: reading from and writing to storage disks, and the `download` and `inline` responses.
- New kinds of code get their own module, named as in an application: `src/http/middleware/`, `src/console/` for commands, `src/services/` for `#[singleton]` and `#[bind]` services, `src/models/`, `src/jobs/`, `src/events/`, and `src/listeners/`.

## Rules

- Keep `laravel-rust` at `default-features = false` in `[dependencies]` and enable only the features the package's own code uses. Cargo unifies features across an application's dependency graph, so every feature here is forced on every application that installs the package. Features only tests need go in `[dev-dependencies]`.
- A package that uses the database enables `database` and never a driver (`database-postgres`, `database-mysql`, `database-sqlite`): the application picks its driver. Laravel Rust 0.2's `database` feature doesn't compile without one, so such a crate sets `verify = false` under `[package.metadata.release]`, enables `database-sqlite` only in `[dev-dependencies]`, and is checked with `cargo publish -p <crate> --dry-run --features laravel-rust/database-sqlite`. `crates/authentication-log/` is the example.
- Make anything an application may name `pub`, and re-export it from `src/lib.rs`.
- Prefix everything a package puts in an application's shared namespaces with its short name, as `crates/pdf-merger/` does with `pdf-merger`: environment variables (`PDF_MERGER_`), URLs (`/pdf-merger/...`), command names (`pdf-merger:...`), table names (`pdf_merger_...`), and view and asset namespaces. An application can install many packages, and these names collide across them.
- An application's own configuration, routes, middleware, and commands run after every provider and override the package's. Design package defaults to be overridden, not enforced.
- Every file a compiled application needs at build time must be listed in `include` in `Cargo.toml`, because `embed!` and `migrations!` read them when the application compiles the published crate.

## Releasing

Crates are published, tagged `<crate>-v<version>`, and given a GitHub release by the `Release` workflow when a new version reaches `main`; bump a version with `scripts/bump-version.sh`. Never create release tags by hand, and never run `cargo publish` unless the user asks. The steps are in `PUBLICAR.md` and the `releasing` skill.

## Tests

Integration tests live in `tests/package.rs`. Its `configure()` builds a minimal test application with `for_testing` and registers the provider, and `create()` builds one for `#[laravel::test(app = create)]`. Test through HTTP requests (`app.get(..)`), console commands (`app.command(..)`), and resolved services, the way an application uses the package. For one test that needs different settings, build the application from `configure().with_envs([..])` inside the test.

Before you finish a change, run these and fix what they report:

```shell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```
