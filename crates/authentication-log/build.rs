//! Recompiles the crate when a migration file is added or removed, so `migrations!` embeds it.

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
}
