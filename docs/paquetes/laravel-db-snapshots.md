# laravel-db-snapshots

Comandos para guardar una copia de la base de datos en un disco y cargarla de vuelta: `db-snapshots:create`, `db-snapshots:load`, `db-snapshots:list`, `db-snapshots:delete` y `db-snapshots:cleanup`. Es el equivalente de `spatie/laravel-db-snapshots` (3.7 M de descargas). Va en `crates/db-snapshots/`, con el nombre de crate `laravel-db-snapshots`.

Sirve sobre todo en desarrollo y en entornos de prueba: guardar el estado antes de una migración arriesgada, compartir una base con datos de ejemplo, o volver a un punto conocido entre pruebas manuales. No reemplaza los respaldos de producción; para eso ya existe `spatie-laravel-backup`.

> Riesgo: Spatie está portando sus propios paquetes a Laravel Rust (cuenta `freekmurze` en crates.io, unos 40 crates `spatie-laravel-*` en la primera semana de diciembre de 2026). Antes de empezar, busca `spatie-laravel-db-snapshots` en crates.io. Si ya existe, descarta esta especificación.

## Lo que ofrece Laravel Rust

- **Comandos** (`docs/console.md`, "Writing commands"): `#[command("db-snapshots:create")]` sobre una función async. Los parámetros pasan a ser argumentos de clap con `#[arg(long)]`, `Option<T>` y `Vec<T>`. Se pueden inyectar `&mut Console`, `Inject<T>` y `Section<T>`. El comando devuelve `laravel::Result<u8>` para el código de salida. `console.table`, `console.confirm` y `console.progress` cubren `list` y las confirmaciones.
- **Procesos** (`docs/processes.md`): `Process::new([..])` con `.timeout`, `.env`, `.without_inheriting_env()`, `.input(..)` y `.on_output(..)`. Los argumentos no pasan por un shell. El tiempo límite por defecto es de 60 s. Un binario que falta devuelve un `io::Error` de tipo `NotFound`. `process::fake().with("pg_dump *", ..)` y `assert_ran` sirven para los tests. Ojo: el mensaje de `ProcessFailed` incluye el comando, así que nunca pongas contraseñas en los argumentos.
- **Discos** (`docs/filesystem.md`): `storage::disk(name)?` con `read_stream`, `write_stream`, `files`, `size`, `last_modified` y `delete`. `get` rechaza archivos de más de 8 MiB, así que los dumps van siempre por streams. Un `Disk` no expone una ruta local, de modo que el dump se escribe primero en un archivo temporal y después se sube. `storage::fake(disk)` sirve para los tests.
- **Conexiones** (`laravel::config::database`): `Database.connections` es un `BTreeMap` de `ConnectionConfig`, y `connection.driver()` devuelve `Postgres`, `MySql`, `MariaDb` o `Sqlite`. `Source` es `#[non_exhaustive]` y sus variantes con tipos solo existen con las features de driver, así que un paquete sin driver solo puede leer `Source::Url`.
- **Eventos** (`docs/events.md`): structs con `#[derive(Event)]`, despachados con `.dispatch().await`.

## Diseño

- **Volcar y cargar con las herramientas del motor**, no con SQL propio: `pg_dump` y `psql`, `mysqldump` y `mysql` (o `mariadb-dump` y `mariadb`), y `sqlite3` con `.dump`. Un enum `Dumper` por driver arma los argumentos. Así el paquete no necesita la feature `database` de `laravel-rust`.
  - Primero verifica en un crate de prueba que `laravel::config::database` compila sin la feature `database`. Si no compila, el paquete activa `database` y sigue el patrón de `crates/authentication-log/` (`verify = false`, `database-sqlite` solo en `[dev-dependencies]`).
  - PostgreSQL: `pg_dump --clean --if-exists --no-owner`, en formato SQL plano, para que `psql` lo cargue tal cual.
  - SQLite: `sqlite3` no borra tablas al cargar, así que `load` primero elimina el archivo de la base (o sus tablas) y luego carga el dump.
- **Credenciales por variables de entorno del proceso**, nunca en los argumentos: `PGPASSWORD` y `MYSQL_PWD` con `.without_inheriting_env()`, pasando solo `PATH`, `HOME` y lo que el binario necesita.
- **Conexión**: la de `--connection`, o la predeterminada. Si la conexión no es `Source::Url`, el comando falla con un mensaje que lo explica. Con réplicas de lectura, siempre se vuelca desde la conexión de escritura.
- **Nombres**: por defecto la fecha y hora (`2026-12-09_20-30-00`), o `<conexión>_<fecha>` con `--connection`. Un nombre solo admite letras, dígitos, `.`, `_` y `-`; el disco solo rechaza `..` y la `/` inicial, así que el paquete valida el resto.
- **Archivos**: `<nombre>.sql`, o `<nombre>.sql.gz` con `--compress` o `DB_SNAPSHOTS_COMPRESS=true` (crate `flate2`). El archivo temporal se crea con permisos 0600 y se borra al terminar, también si el comando falla.
- **Tablas**: `--table` y `--exclude` (repetibles) solo aceptan identificadores válidos antes de llegar a los argumentos del binario.
- **`load` es destructivo**: pide confirmación, salvo con `--force`. Cuando `APP_ENV` es `production`, se niega a cargar sin `--force`.
- **`cleanup --keep=N`** borra todos menos los N más recientes, por `last_modified`.
- **Eventos**: `SnapshotCreating`, `SnapshotCreated`, `SnapshotLoading`, `SnapshotLoaded`, `SnapshotDeleting` y `SnapshotDeleted`.
- **Configuración**: `DB_SNAPSHOTS_DISK` (por defecto `local`), `DB_SNAPSHOTS_PATH` (por defecto `db-snapshots`), `DB_SNAPSHOTS_COMPRESS` (por defecto `false`), `DB_SNAPSHOTS_TABLES`, `DB_SNAPSHOTS_EXCLUDE`, `DB_SNAPSHOTS_TIMEOUT` (segundos, por defecto 300) y `DB_SNAPSHOTS_TEMPORARY_DIRECTORY`.
- **Fuera de la versión 0.1**: el `--stream` de PHP (aquí todo va por streams) y las opciones extra por conexión de `spatie/db-dumper`.

## Desde PHP

| PHP | Rust |
| --- | --- |
| `php artisan snapshot:create` | `laravel db-snapshots:create` |
| `snapshot:load {name} --drop-tables=0` | `db-snapshots:load {name}`; siempre reemplaza las tablas |
| `snapshot:list`, `snapshot:delete`, `snapshot:cleanup --keep` | `db-snapshots:list`, `db-snapshots:delete`, `db-snapshots:cleanup --keep` |
| `config/db-snapshots.php` | `DB_SNAPSHOTS_*` |

Los comandos cambian de nombre por la regla del workspace: todo lo que un paquete pone en un espacio compartido lleva su prefijo.

## Tests

1. `create` con `process::fake()` ejecuta `pg_dump` con los argumentos esperados, sin la contraseña en ellos y con `PGPASSWORD` en el entorno.
2. El dump queda en el disco falso con el nombre por defecto, y con `.sql.gz` cuando se comprime.
3. Un nombre con `/`, `..` o espacios se rechaza antes de ejecutar nada.
4. `--table` con un nombre inválido se rechaza.
5. `load` sin `--force` en `production` sale con código distinto de 0 y no ejecuta `psql`.
6. Un binario que falta devuelve un mensaje que dice cuál instalar.
7. `cleanup --keep=2` deja los dos más recientes.
8. El archivo temporal no queda en disco después de un `create` que falla.
9. Ida y vuelta real con SQLite cuando `sqlite3` está instalado; si no está, el test se marca `#[ignore]` con la razón.

## Falta verificar

- Si `laravel::config::database` compila sin la feature `database`.
- Si una conexión configurada con variables sueltas (`DB_HOST`, `DB_DATABASE`...) llega como `Source::Url` o como variante con tipos.
- Una ida y vuelta manual contra PostgreSQL, MySQL y MariaDB reales antes de publicar, con las versiones de cliente que coincidan con el servidor.

Esfuerzo estimado: 5 a 7 días.
