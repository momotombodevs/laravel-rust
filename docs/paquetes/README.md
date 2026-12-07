# Paquetes

Especificaciones de los paquetes de este monorepo. Cada archivo dice qué portar, qué ofrece Laravel Rust para hacerlo, cómo armarlo, qué probar y qué falta verificar. Están escritas para que las complete una persona o un agente siguiendo `AGENTS.md`. Las de los paquetes ya construidos están en `hechos/`; una especificación nueva va en esta carpeta y se agrega a la tabla.

Estado al 7 de diciembre de 2026: los siete están construidos y ninguno está publicado todavía. Los dos primeros son los que necesita Venís, si se construye sobre Laravel Rust; lo demás que Venís usa (QR, enlaces cortos, "agregar al calendario", imágenes de vista previa y estadísticas) ya existe como crates de otros: `laravel-qrcode`, `laravel-short-url`, `spatie-calendar-links`, `spatie-laravel-og-image` y `laravel-trend`.

| Paquete | Port de | Descargas en Packagist | Esfuerzo | Estado |
| --- | --- | --- | --- | --- |
| [laravel-mobile-pass](hechos/laravel-mobile-pass.md) | `spatie/laravel-mobile-pass` | 287 mil | 1–2 semanas | Hecho: [`crates/mobile-pass/`](../../crates/mobile-pass) 0.1.0 |
| [laravel-share](hechos/laravel-share.md) | `jorenvanhocht/laravel-share` | 1.4 M | 1 día | Hecho: [`crates/share/`](../../crates/share) 0.1.0 |
| [laravel-sentry](hechos/laravel-sentry.md) | `sentry/sentry-laravel` | 165 M | 2–3 días | Hecho: [`crates/sentry/`](../../crates/sentry) 0.1.0 |
| [laravel-clockwork](hechos/laravel-clockwork.md) | `itsgoingd/clockwork` | 34 M | 1 semana | Hecho: [`crates/clockwork/`](../../crates/clockwork) 0.1.0 |
| [laravel-translatable-tables](hechos/laravel-translatable-tables.md) | `astrotomic/laravel-translatable` | 9.7 M | 4–5 días | Hecho: [`crates/translatable-tables/`](../../crates/translatable-tables) 0.1.0 |
| [laravel-authentication-log](hechos/laravel-authentication-log.md) | `rappasoft/laravel-authentication-log` | 2.8 M | 2–3 días | Hecho: [`crates/authentication-log/`](../../crates/authentication-log) 0.1.0 |
| [laravel-page-speed](hechos/laravel-page-speed.md) | `renatomarinho/laravel-page-speed` | 1.8 M | 1–2 días | Hecho: [`crates/page-speed/`](../../crates/page-speed) 0.1.0 |

Antes de empezar cualquiera, confirma que el nombre sigue libre: `https://crates.io/api/v1/crates/<nombre>` debe responder 404. En el ecosistema salen unos 30 crates al día.

## Cómo empezar un paquete

1. Crea `crates/<nombre-corto>/` con la misma forma que `crates/pdf-merger/`: `Cargo.toml` que hereda de `[workspace.package]`, `src/lib.rs`, `src/provider.rs`, `src/config.rs`, `tests/package.rs`, `README.md`, `CHANGELOG.md` y `LICENSE.md`.
2. Lee la documentación de la versión exacta del framework en `~/.cargo/registry/src/*/laravel-rust-0.2.0/docs/`. Cambia entre versiones menores.
3. Cuando pasen `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` y `cargo test --workspace`, agrega la fila del crate al `README.md` de la raíz y publícalo siguiendo `PUBLICAR.md`.
4. Mueve el archivo de su especificación a `docs/paquetes/hechos/`, o bórralo.
