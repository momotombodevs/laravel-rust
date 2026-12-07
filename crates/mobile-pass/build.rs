//! Rebuilds the crate when a migration is added, so `laravel::db::migrations!` includes it.

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
}
