# laravel-authentication-log

Registra cada inicio y cierre de sesión (IP, user agent, fecha y si tuvo éxito) y avisa al usuario cuando alguien entra desde un dispositivo nuevo. Es el equivalente de `rappasoft/laravel-authentication-log` (2.8 M de descargas). Va en `crates/authentication-log/`, con el nombre de crate `laravel-authentication-log`.

## Lo que cambia respecto a PHP

En Laravel PHP el paquete escucha los eventos `Login`, `Logout` y `Failed`. **Laravel Rust 0.2 no emite eventos de autenticación**: ni `laravel-rust-http-0.2.0/src/auth/` ni `docs/authentication.md` los tienen. Por eso el paquete no puede engancharse solo, y la app tiene que llamarlo en sus handlers de login y logout:

```rust
use laravel_authentication_log::AuthenticationLog;

// después de un login correcto
AuthenticationLog::login(&request, user.id).await?;
// después de un intento fallido
AuthenticationLog::failed(&request, Some(user.id)).await?;
// en el logout
AuthenticationLog::logout(&request, user.id).await?;
```

Si una versión futura agrega eventos de autenticación, el paquete puede escucharlos con `app.events().listen(...)` y estas llamadas pasan a ser opcionales. Revisa las notas de versión de `laravel-rust` antes de empezar.

## Alcance de la 0.1

- **Migración** `authentication_log_entries`: `id`, `user_id`, `ip_address`, `user_agent`, `login_at`, `login_successful`, `logout_at` y `cleared_by_user`. Va embebida con `laravel::db::migrations!` y un `build.rs`, como en la parte opcional de migraciones del skeleton de Ryan Chandler. Prefijo de tabla: `authentication_log_`.
- **`AuthenticationLog::login / failed / logout`**: guardan la fila. `logout` completa `logout_at` en la última fila abierta del usuario con la misma IP y el mismo user agent.
- **Dispositivo nuevo**: si en un login correcto la combinación IP + user agent no aparece en las filas previas del usuario, se dispara una notificación `NewDevice` (por correo, con el sistema de notificaciones de Laravel Rust; revisa `docs/notifications.md`). Se activa con `AUTHENTICATION_LOG_NOTIFY_NEW_DEVICE` (por defecto true) y se omite en el primer login de cada usuario.
- **Intentos fallidos**: notificación opcional `FailedLogin`, con `AUTHENTICATION_LOG_NOTIFY_FAILED` (por defecto false).
- **Limpieza**: comando `#[command("authentication-log:purge")]` que borra las filas con más de `AUTHENTICATION_LOG_PURGE_DAYS` días (por defecto 365), para agendarlo con `app.schedule()`.
- **Consulta**: `AuthenticationLog::for_user(id)` (las últimas N filas) y `last_login_at(id)`, para mostrar el historial en el perfil.

## Datos de la request

`request.ip()` (cuidado con los proxies: detrás de un balanceador, la app tiene que confiar en él con `middleware.trust_proxies(..)`, como explica `docs/middleware.md` en "Trusting proxies") y el header `user-agent` con `request.headers()`.

## Fuera de la 0.1

La ubicación por IP (el paquete de PHP usa `torann/geoip`): se puede agregar después, como opcional, con `laravel-geoip` si existe un port.

## Tests

Con SQLite en memoria (`database-sqlite` en `[dev-dependencies]`):

1. `login` guarda una fila con la IP y el user agent de la request.
2. `failed` guarda `login_successful = false`.
3. `logout` cierra la última fila abierta del usuario.
4. Primer login sin notificación. Segundo login desde otro user agent: con notificación; desde el mismo: sin notificación (usa el fake de notificaciones de Laravel Rust).
5. `authentication-log:purge` borra solo las filas viejas.
