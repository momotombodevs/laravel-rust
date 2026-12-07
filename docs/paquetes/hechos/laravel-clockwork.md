# laravel-clockwork

Herramienta de desarrollo: guarda lo que pasó en cada request (consultas, logs, tiempos, caché y eventos) y lo muestra en la extensión de navegador de Clockwork o en su interfaz web. Es el equivalente de `itsgoingd/clockwork` (34 M de descargas). Va en `crates/clockwork/`, con el nombre de crate `laravel-clockwork`.

## Por qué vale la pena aunque ya haya debugbars

Ya existen varios ports de debugbar y de Telescope para Laravel Rust. Lo que solo tiene este paquete es que **habla el protocolo de Clockwork**: la extensión de Chrome y Firefox que mucha gente ya tiene instalada funciona sin instalar nada más. Ese es el argumento del README.

## Cómo funciona el protocolo (verificar contra el repo de Clockwork)

- La app agrega a cada respuesta los headers `X-Clockwork-Id` (el id de la request) y `X-Clockwork-Version`.
- La extensión pide los datos a `GET /__clockwork/{id}` y recibe un JSON con el formato de metadata de Clockwork: request, tiempos, consultas, logs, timeline, etc.
- `GET /clockwork` sirve la interfaz web, para quien no usa la extensión.

Antes de escribir código, saca el formato exacto del JSON de la documentación y el código de `itsgoingd/clockwork` (el serializador de `Request`) y de la app `clockwork-app`. Es lo que más tiempo toma, y lo que decide si la extensión lo muestra.

## Lo que ofrece Laravel Rust

- **Request y respuesta**: un middleware que mide el tiempo, junta método, URL, headers, estado y ruta, y agrega los headers.
- **Consultas**: `db::listen` (en `docs/database.md`, "Listening for queries"), registrado en el `boot` del provider. Entrega un `QueryInfo` con el SQL y la duración.
- **Logs**: una capa de `tracing` con `app.logging().layer(..)`, igual que hace `laravel-bugsnag`.
- **Almacenamiento**: archivos JSON en el disco `local` (con `storage::put`) bajo `clockwork/`, o en memoria con un límite. Comando `clockwork:clean` para borrar los viejos.

## Seguridad

Solo debe estar activo en desarrollo: `CLOCKWORK_ENABLE` por defecto `config.app.debug`. Con debug apagado, las rutas `/__clockwork` deben responder 404 y no se debe guardar nada. Es lo primero que se prueba.

## Tests

1. Una request con debug → la respuesta trae `X-Clockwork-Id` y `GET /__clockwork/{id}` devuelve su JSON.
2. Las consultas de la request aparecen con su SQL y su duración.
3. Los logs de la request aparecen.
4. Con debug apagado → sin headers, y `/__clockwork/...` responde 404.
5. `clockwork:clean` borra los archivos viejos.
6. A mano: abrir la app con la extensión de Clockwork instalada y ver que muestra la request.
