# laravel-sentry

Reporta a [Sentry](https://sentry.io) los errores de una app Laravel Rust, con la request, el usuario y el contexto. Es el equivalente de `sentry/sentry-laravel` (165 M de descargas en Packagist). Va en `crates/sentry/`, con el nombre de crate `laravel-sentry` (libre al 7 de diciembre de 2026).

## Por qué existe, si Laravel Rust ya habla de Sentry

La documentación oficial (`docs/logging.md`, sección Sentry) trae una receta de unas 10 líneas: registrar la capa de `tracing` de Sentry con filtro `ERROR` e iniciar `sentry::init` en un hook de arranque. Además, `src/config/services.rs` de una app nueva ya trae una sección para Sentry. Con eso los errores llegan a Sentry como líneas de log.

Lo que la receta no cubre, y es lo que aporta este paquete:

- Configuración solo con variables `SENTRY_*` y un `ServiceProvider`, sin tocar `src/app.rs` más que para registrarlo.
- Errores como excepciones de verdad: la cadena de causas, el archivo y la línea, y el código de estado como tag.
- Datos de la request (método, URL, query, headers sin datos sensibles) y del usuario.
- Los valores de `laravel::context`. La propia documentación avisa que la capa de tracing no los incluye.
- Contexto del job cuando un job falla.
- Rendimiento por request (transacciones) cuando `SENTRY_TRACES_SAMPLE_RATE` es mayor que 0.
- Un comando `sentry:test` para comprobar la configuración.

## Dependencias

```toml
[dependencies]
laravel-rust = { workspace = true }
sentry = { version = "0.49", default-features = false, features = ["backtrace", "contexts", "reqwest", "rustls", "tracing"] }
serde_json = "1"
tracing-subscriber = { version = "0.3", default-features = false, features = ["registry", "std"] }

[dev-dependencies]
laravel-rust = { workspace = true }
sentry = { version = "0.49", default-features = false, features = ["test"] }
```

Sin las features por defecto de `sentry` se evita OpenSSL (`native-tls`) y la integración de panics propia de Sentry: Laravel ya atrapa los panics de los handlers y los pasa a los reporters.

## Configuración

```rust
#[derive(Debug, Clone, Section)]
pub struct SentryConfig {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,                 // sin DSN no se envía nada
    #[env("SENTRY_ENVIRONMENT")]
    pub environment: Option<String>,         // por defecto, el de la app (`config.app.env.as_str()`)
    #[env("SENTRY_RELEASE")]
    pub release: Option<String>,
    #[env("SENTRY_SAMPLE_RATE", default = 1.0)]
    pub sample_rate: f32,
    #[env("SENTRY_TRACES_SAMPLE_RATE", default = 0.0)]
    pub traces_sample_rate: f32,             // 0 = sin rendimiento
    #[env("SENTRY_SEND_DEFAULT_PII", default = false)]
    pub send_default_pii: bool,              // IP, cookies, headers de auth y correo del usuario
    #[env("SENTRY_BREADCRUMBS_LOGS", default = true)]
    pub breadcrumbs_logs: bool,
}
```

Falta verificar que `#[derive(Section)]` acepte `Option<String>` y `f32`. La documentación muestra `Option` sin `default` y números con `default = 10`.

## Diseño

### Cliente y hub por app

- En `register`, construye las opciones con `sentry::apply_defaults(ClientOptions { dsn, environment, release, sample_rate, traces_sample_rate, send_default_pii, .. })`, que agrega el transporte HTTP por defecto. Crea un `Client` y un `Hub` propios de la app: `Hub::new(Some(client), Arc::new(Scope::default()))`.
- Guarda el cliente donde todo el código de la app lo encuentre, con el mismo patrón que usa `laravel-bugsnag`: `config.set(Handle::default())` en `config()`, y en `register` `config.section::<Handle>().set(...)`. Para leerlo, usa `laravel::config().get::<Handle>()` cuando `laravel::context::Context::current().is_some()`.
- Solo en producción (con DSN real) enlaza también el hub global, `Hub::main().bind_client(Some(client))`, como hace `sentry::init`, para que la capa de tracing y el código fuera de una request también lleguen. Con un transporte de prueba no lo enlaces: los tests corren en paralelo en el mismo proceso y se mezclarían.
- Expón `Sentry` con `app.instance(...)` para que los handlers lo pidan con `Inject<Sentry>`.

### Errores

- `app.errors().report_all(move |error: &laravel::Error| { ... })`. Laravel solo pasa a los reporters las fallas `5xx`, los panics de handlers, los jobs que fallan del todo, los comandos fallidos y lo que se pase a `laravel::report`.
- Elige el hub: si `Hub::current()` tiene el mismo cliente (`Arc::ptr_eq`), usa ese, que trae la request. Si no, usa el hub de la app.
- Arma el `sentry::protocol::Event`:
  - `exception`: un valor por elemento de `error.chain()`. `chain()` va del contexto exterior a la causa raíz; Sentry los quiere de la causa raíz al exterior, así que inviértelo. El último lleva `mechanism { ty: "laravel", handled: Some(false) }`.
  - `stacktrace`: un frame con `error.location()` (archivo, línea y columna, `in_app: true`).
  - `tags`: `status_code = error.status().as_u16()`.
  - `contexts["laravel"]`: `laravel::context::all()`, solo si hay contexto activo (sin él, `all()` hace panic).
  - `user`: desde las claves de contexto `user_id`, `user.id` o `auth.id`. Laravel no pone el usuario en el contexto por su cuenta, y el guard depende del modelo de cada app, así que el paquete expone `laravel_sentry::set_user(id)`, que llama a `laravel::context::add("user_id", id)`. El correo va solo si `send_default_pii` es true.

### Request

- Un middleware `#[middleware] pub async fn capture_request(request: Request, next: Next) -> Response`, registrado con `app.middleware().append(capture_request)`.
- Crea `Arc::new(Hub::new_from_top(&app_hub))`, agrega al scope un event processor que ponga `event.request` y fija la transacción como `"{método} {ruta}"`. Luego corre `next.run(request).bind_hub(hub).await`, usando `sentry::SentryFutureExt`.
- `sentry::protocol::Request`: `url` (`request.full_url()`), `method` (`request.method()`), `query_string` (`request.uri().query()`) y `headers` (`request.headers()`).
- Sin `send_default_pii`, quita los headers `authorization`, `proxy-authorization`, `cookie`, `set-cookie`, `x-csrf-token`, `x-xsrf-token` y `x-api-key`, y no envíes `request.ip()`.

### Logs y rendimiento

- `app.logging().layer(sentry::integrations::tracing::layer().event_filter(..).span_filter(..))`.
- `event_filter`: los eventos `ERROR` van a `EventFilter::Ignore`, porque ya los reporta `report_all` y si no saldrían duplicados. `WARN` e `INFO` van a breadcrumb si `breadcrumbs_logs` está activo.
- `span_filter`: spans de nivel `INFO` o mayor. Con `traces_sample_rate > 0` se vuelven transacciones.

### Jobs

`app.events().listen(async |event: Event<JobFailed>| { ... })`. `JobFailed` trae `job: JobInfo` y `error`. Laravel anuncia el fallo antes de reportar el error, así que el listener puede dejar el nombre del job y la cola como tags en el scope del hub de la app, o en el contexto. Revisa qué campos tiene `JobInfo` en `laravel-rust-queue-0.2.0/src/queue/events.rs`.

### Comando y cierre

- `#[command("sentry:test")]`: envía un evento de prueba y muestra su id, o un aviso claro si falta `SENTRY_DSN`.
- Antes de que termine el proceso, vacía la cola de envío: `client.close(Some(Duration::from_secs(2)))`. `laravel-bugsnag` lo hace con `app.ticks().every(..).run_on_shutdown()`. Sin esto, los errores de comandos cortos se pierden.

## Tests

Usa `sentry::test::TestTransport`: `let transport = TestTransport::new();` y luego `transport.fetch_and_clear_events()`. Para inyectarlo, el provider necesita una forma de recibir un transporte, por ejemplo `SentryServiceProvider::with_transport(transport)`.

1. Un handler que devuelve un error `500` → un evento con la cadena de causas, el archivo y la línea, y `status_code=500`.
2. Un error `404` → ningún evento.
3. Un panic en un handler → un evento.
4. `laravel::report(error)` desde un handler que responde bien → un evento.
5. Datos de la request en el evento, sin `authorization` ni `cookie` con PII desactivado, y con ellos si está activado.
6. `set_user(7)` → `event.user.id == "7"`.
7. Valores de `laravel::context::add` → `contexts["laravel"]`.
8. Sin `SENTRY_DSN` → nada se envía y la app arranca igual.
9. `sentry:test` → un evento y salida `0`.

Primero verifica con un test que el reporter corre dentro del future del middleware, de modo que `Hub::current()` es el hub de la request. Si no, la request no llegará al evento y hay que guardarla en un task-local, como hace `laravel-bugsnag` con su `scope::with_request`.

## README

Instalación (`cargo add laravel-sentry` y `providers.add(...)`), tabla de variables, qué se envía y qué no (PII), `set_user`, rendimiento, `sentry:test`, la equivalencia con `sentry-laravel`, y una nota: si ya usas la receta de `docs/logging.md`, quítala para no duplicar eventos.
