# laravel-oracle

Oracle como base de datos de una app Laravel Rust. Es el equivalente de `yajra/laravel-oci8` (3.7 M de descargas), muy usado en bancos y gobierno.

## Por qué no se puede hacer como paquete hoy

`yajra/laravel-oci8` agrega Oracle como un driver más de la base de datos de Laravel, así que los modelos, el query builder y las migraciones funcionan igual. En Laravel Rust 0.2 eso no es posible desde un paquete:

- La capa de base de datos usa `sqlx`, y la conexión es un `enum AnyConnection` con tres variantes fijas: `Postgres`, `MySql` y `Sqlite` (`laravel-rust-database-0.2.0/src/db/neutral.rs`). Un paquete no puede agregar una variante.
- `sqlx` no tiene driver de Oracle.

Un port completo necesita que el framework permita drivers externos. Vale la pena proponérselo al equipo de Laravel Rust en su repositorio, con este caso de uso.

## Lo que sí se puede hacer como paquete

Un cliente de Oracle aparte, sin modelos:

- Usa el crate `oracle` (rust-oracle, sobre ODPI-C). Necesita Oracle Instant Client instalado en el servidor y en CI; documéntalo bien en el README.
- Conexiones con nombre desde `.env` (`ORACLE_<NOMBRE>_DSN`, usuario y contraseña) y un pool, registrados como servicio para pedirlos con `Inject<Oracle>`.
- Consultas con parámetros enlazados (nunca concatenando texto), mapeo de filas a structs con `serde`, y transacciones.
- Las llamadas de `oracle` son bloqueantes: córrelas en `tokio::task::spawn_blocking` para no frenar el servidor.

Este alcance sirve, por ejemplo, para que una app nueva lea de una base Oracle existente de un sistema bancario. Pero no es el port de `laravel-oci8`, y el README tiene que decirlo desde la primera línea.

## Decisión pendiente

Antes de invertir tiempo: ¿hay una necesidad real (un cliente o un proyecto con Oracle)? Si no la hay, este es el último de la lista.
