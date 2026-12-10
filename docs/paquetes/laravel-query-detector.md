# laravel-query-detector

Detecta, en cada request, la misma consulta ejecutada varias veces desde el mismo lugar del código: el síntoma de un N+1. Avisa en el log, en un header, en las respuestas JSON o en la consola del navegador. Es el equivalente de `beyondcode/laravel-query-detector` (9.2 M de descargas). Va en `crates/query-detector/`, con el nombre de crate `laravel-query-detector`.

Laravel Rust nunca carga relaciones de forma perezosa (`docs/model-relationships.md`, "Introduction"), así que el N+1 clásico de Eloquent no existe. Sigue pasando cuando el código consulta dentro de un bucle: `post.comments().get()`, `Model::find(id)` o `load` por cada modelo, o una traducción por fila con `laravel-translatable-tables`.

`laravel-rust-devtools`, `laravel-rust-studio` y `laravel-rs-toolbar` ya marcan consultas repetidas en sus interfaces. Este paquete se distingue por lo que ellos no anuncian: un umbral, una lista de excepciones, salidas para APIs y una forma de fallar un test cuando aparece un N+1.

## Lo que ofrece Laravel Rust

- **Escuchar consultas** (`docs/database.md`, "Listening for queries"): `db::listen(|query: &QueryInfo| ..)` es global, síncrono y corre después de cada consulta exitosa en todas las conexiones. `QueryInfo` (`#[non_exhaustive]`) trae `connection`, `driver`, `sql` con placeholders y sin valores, `bindings` (solo el tipo), `read`, `elapsed` y `location: &'static Location` con el archivo y la línea donde la app armó la consulta. Las sentencias de transacción (`BEGIN`, `COMMIT`, `SAVEPOINT`) también pasan, con una ubicación dentro de Laravel: hay que ignorarlas.
- **Agrupar por request**: `crates/clockwork/` ya lo resuelve con un `tokio::task_local!` y un middleware que envuelve `next.run(request)` (`src/collector.rs`, `src/http/middleware.rs`, `src/queries.rs`). Las consultas de un `tokio::spawn` quedan fuera.
- **Activarlo solo en desarrollo**: `crates/clockwork/src/config.rs` lee `APP_DEBUG` y `APP_ENV` y se niega a correr en producción sin un permiso explícito. Copia ese patrón.
- **Responder**: `response.with_header(..)` (`docs/middleware.md`, "Middleware and responses"). Para reescribir un cuerpo HTML o JSON, `crates/page-speed/src/integration.rs` lee el cuerpo con límite y arma la respuesta de nuevo.
- **`laravel::db` necesita la feature `database`**: el paquete la activa sin driver y sigue el patrón de `crates/authentication-log/` (`verify = false`, `database-sqlite` solo en `[dev-dependencies]`).

## Diseño

- **Clave de detección**: `(connection, sql, archivo:línea)`. Solo cuentan las lecturas (`read == true`). Una clave que se ejecuta más de `QUERY_DETECTOR_THRESHOLD` veces (por defecto 1) en un request se reporta con el número de ejecuciones, el SQL y la ubicación. Confirma en el código de PHP si el umbral es "más de" o "al menos".
- **Memoria acotada**: como mucho 1000 claves distintas por request; el resto se ignora.
- **Salidas** (`QUERY_DETECTOR_OUTPUT`, separadas por comas, por defecto `log`):
  - `log`: un `tracing::warn!` por consulta repetida. Si la app usa `laravel-clockwork`, aparece en su pestaña Log sin hacer nada más.
  - `header`: `X-Query-Detector: <n>` con el número de consultas repetidas.
  - `json`: agrega una clave `query_detector` a las respuestas JSON que son objetos.
  - `console`: inserta un `<script>` con `console.warn(..)` antes de `</body>` en respuestas HTML. Todo lo que va dentro se serializa como JSON y se escapa para HTML.
  - No toca respuestas comprimidas, en streaming ni de Inertia (`x-inertia`).
- **Evento** `RepeatedQueriesDetected` con la lista, para que la app haga lo que quiera.
- **Excepciones**: `QUERY_DETECTOR_EXCEPT`, una lista de `archivo:línea` o de rutas con comodín (`src/http/handlers/reports/*`).
- **Para tests**: `QueryDetector::detect(future)` corre un futuro y devuelve su resultado junto con las consultas repetidas, para escribir `assert!(detections.is_empty())` alrededor de `app.get("/posts")`. Verifica primero que el request de prueba corre dentro del mismo `task_local`.
- **Configuración**: `QUERY_DETECTOR_ENABLE` (por defecto el valor de `APP_DEBUG`), `QUERY_DETECTOR_ALLOW_PRODUCTION` (por defecto `false`), `QUERY_DETECTOR_THRESHOLD`, `QUERY_DETECTOR_OUTPUT` y `QUERY_DETECTOR_EXCEPT`.
- **Fuera de la versión 0.1**: las salidas `Alert` y `Debugbar` de PHP, y las excepciones por modelo y relación, que en Laravel Rust no tienen sentido porque no hay carga perezosa.

## Seguridad

- Las salidas `header`, `json` y `console` revelan rutas de archivos y la forma del SQL. Nunca corren en producción, aunque `QUERY_DETECTOR_ALLOW_PRODUCTION=true`; ese permiso solo habilita `log`.
- Nunca se emiten valores de las consultas. El framework ya los oculta por defecto; el paquete no los pide.
- El HTML y el JSON que se insertan escapan cada valor.

## Desde PHP

| `beyondcode/laravel-query-detector` | `laravel-query-detector` |
| --- | --- |
| `QUERY_DETECTOR_ENABLED` | `QUERY_DETECTOR_ENABLE` |
| `QUERY_DETECTOR_THRESHOLD` | `QUERY_DETECTOR_THRESHOLD` |
| `output` con `Log`, `Json`, `Console`, `Clockwork` | `QUERY_DETECTOR_OUTPUT` con `log`, `json`, `header`, `console`; Clockwork recibe el log |
| `except` por modelo y relación | `QUERY_DETECTOR_EXCEPT` por archivo y línea |
| Evento `QueryDetected` | Evento `RepeatedQueriesDetected` |

## Tests

1. Un handler que consulta en un bucle 3 veces desde la misma línea se reporta con `count = 3`.
2. La misma consulta desde dos líneas distintas no se reporta.
3. Las escrituras y las sentencias de transacción no cuentan.
4. Dos requests concurrentes no mezclan sus consultas.
5. Con `json`, una respuesta JSON objeto gana la clave `query_detector`; un arreglo JSON queda igual.
6. Con `console`, el `<script>` aparece antes de `</body>` y un SQL con `</script>` queda escapado.
7. Con `APP_ENV=production`, no hay header ni JSON ni script, aunque esté habilitado.
8. Una ubicación en `QUERY_DETECTOR_EXCEPT` no se reporta.
9. `QueryDetector::detect` devuelve las consultas repetidas de un request de prueba.

## Falta verificar

- La semántica exacta del umbral en PHP.
- Si `laravel::task::spawn` propaga un `task_local!` propio. Si no, las consultas de tareas lanzadas desde el handler no se cuentan; dilo en el README.
- Si los requests de `#[laravel::test]` corren en la misma tarea que el test, para `QueryDetector::detect`.

Esfuerzo estimado: 3 a 4 días.
