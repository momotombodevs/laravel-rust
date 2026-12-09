---
name: releasing
description: Prepares a new version of one of this workspace's Laravel Rust crates for crates.io. Use when asked to release, publish, tag, or bump the version of a package.
---

# Releasing

Crates are published, tagged and given a GitHub release by the `Release` workflow when a version that isn't on crates.io yet reaches `main`. `PUBLICAR.md` is the full guide for people; these are the steps for one crate, `crates/<name>/`.

1. Make sure `crates/<name>/CHANGELOG.md` has a `## Unreleased` section listing the changes; it becomes the GitHub release notes. Choose the version with Cargo's semver rules for 0.x crates: while the version is `0.y.z`, a breaking change to the public API (a removed or renamed public item, a changed handler path, a new `required` setting, a renamed environment variable, or a changed migration) is `minor`; anything else is `patch`. Run `scripts/bump-version.sh <name> <patch|minor|major|X.Y.Z>`, which sets the version in `Cargo.toml` and `Cargo.lock` and renames `## Unreleased` to `## X.Y.Z - <date>`.
2. From the repository root, run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
3. Run `cargo package -p <crate> --list` and check that it lists every file applications compile. A file missing from the list compiles in this repository but breaks every application that installs the release, so add missing paths to `include` in the crate's `Cargo.toml`. The list must contain `Cargo.toml`, `README.md`, `LICENSE.md`, `CHANGELOG.md`, and every file in `src/`, plus any views, migrations or assets the crate embeds.
4. Run `cargo publish -p <crate> --dry-run`, which builds the packaged crate the way an application would. A crate with `verify = false` under `[package.metadata.release]` uses the database and can't compile without a driver: add `--features laravel-rust/database-sqlite` for this check.
5. Commit the version bump on a branch and open a pull request. Merging it into `main` publishes the crate, then the workflow tags it `<crate>-v<version>` and creates its GitHub release; never create those tags by hand. Never run `cargo publish` yourself unless the user asks: a published version can't be replaced, only yanked.
