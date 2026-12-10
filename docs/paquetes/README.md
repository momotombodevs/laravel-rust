# Paquetes

Especificaciones de los próximos paquetes del monorepo. Cada archivo dice qué portar, qué ofrece Laravel Rust para hacerlo, cómo armarlo, qué probar y qué falta verificar. Están escritas para que las complete una persona o un agente siguiendo `AGENTS.md`.

Estado al 9 de diciembre de 2026: los ocho paquetes anteriores están construidos y publicados; sus especificaciones se borraron al terminarlos. Ninguno de estos cuatro tiene port en crates.io ni lo cubre el framework.

| Paquete | Cubre en PHP | Descargas en Packagist | Esfuerzo |
| --- | --- | --- | --- |
| [laravel-query-detector](laravel-query-detector.md) | `beyondcode/laravel-query-detector` | 9.2 M | 3–4 días |
| [laravel-pdf-forms](laravel-pdf-forms.md) | `mikehaertl/php-pdftk` (formularios) | 14.7 M | 5–7 días |
| [laravel-pdf-stamp](laravel-pdf-stamp.md) | `setasign/fpdi` (marcas de agua y sellos) | 196 M | 4–6 días |
| [laravel-db-snapshots](laravel-db-snapshots.md) | `spatie/laravel-db-snapshots` | 3.7 M | 5–7 días |

Los dos de PDF siguen a `laravel-pdfmerger`: los tres trabajan sobre `lopdf`, sin herramientas del sistema, con la misma forma de entrada (ruta, bytes, disco) y de salida (`download`, `inline`, `save_to_disk`). Juntos forman la línea de paquetes PDF de Momotombo.

## Cómo se eligieron

A principios de diciembre de 2026 ya había unos 600 crates con "laravel" en crates.io, y Spatie está portando sus propios paquetes (cuenta `freekmurze`, crates `spatie-laravel-*` y `spatie-*`). Se buscó cada candidato por nombre, por el paquete de PHP y por sinónimos, y se descartaron:

| Candidato | Por qué no |
| --- | --- |
| `spatie/laravel-image-optimizer` | Spatie ya publicó `spatie-image-optimizer`; su versión para Laravel Rust probablemente sale pronto. |
| `spatie/laravel-prometheus` | `monitor-for-laravel-rust` ya expone un endpoint de Prometheus. |
| `spatie/laravel-google-fonts`, `spatie/laravel-model-status` | El riesgo de que Spatie los publique primero, con menos demanda. |
| `wildside/userstamps` | `jeffersongoncalves-laravel-rust-created-by` ya llena `created_by`, `updated_by` y `deleted_by`. |
| `cyrildewit/eloquent-viewable` | `laravisit` ya cuenta visitas por modelo. |
| `smalot/pdfparser` | `laravel-anydoc` ya convierte PDF (y Word) a texto Markdown. |
| Discos SFTP, Dropbox y Google Drive | Laravel Rust 0.2 no deja que un paquete agregue drivers de disco (`Backend` es `pub(crate)` en `storage/disk.rs`). |

`laravel-db-snapshots` es de Spatie y tiene ese riesgo; se mantuvo porque no tiene port y tiene demanda. Su especificación dice qué revisar antes de empezar.

Antes de empezar cualquiera, confirma que el nombre sigue libre (`https://crates.io/api/v1/crates/<nombre>` debe responder 404) y que nadie publicó un port con otro nombre: busca en crates.io el nombre del paquete de PHP y lo que hace.

## Cómo empezar un paquete

1. Crea `crates/<nombre-corto>/` con la misma forma que `crates/pdf-merger/`: `Cargo.toml` que hereda de `[workspace.package]`, `src/lib.rs`, `src/provider.rs`, `src/config.rs`, `tests/package.rs`, `README.md`, `CHANGELOG.md` y `LICENSE.md`.
2. Lee la documentación de la versión exacta del framework en `~/.cargo/registry/src/*/laravel-rust-0.2.0/docs/`. Cambia entre versiones menores.
3. Agrega su página al sitio: `website/src/packages/<nombre-corto>.md` (ver `website/AGENTS.md`). Sin ella, el build del sitio falla.
4. Cuando pasen `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, y `npm test` y `npm run build` en `website/`, agrega la fila del crate al `README.md` de la raíz y publícalo siguiendo `PUBLICAR.md`.
5. Borra su especificación de esta carpeta y su fila de la tabla.
