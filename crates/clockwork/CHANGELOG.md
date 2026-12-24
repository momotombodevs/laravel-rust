# Changelog

## 0.2.0 - 2026-12-24

- Breaking: requires Laravel Rust 0.5. For Laravel Rust 0.2, stay on 0.1.
- Breaking: `ClockworkConfig` is `#[non_exhaustive]`, so a new setting is no longer a breaking change. Change it with `config.section_mut`, as before; a struct literal no longer compiles.

## 0.1.1 - 2026-12-24

- Security: `APP_DEBUG=true` alone turns Clockwork on only when `APP_ENV` is `local`, `testing`, `development` or `dev`. It did so in every environment not named exactly `production`. Set `CLOCKWORK_ENABLE=true` to use it in others, such as `staging`.
- Security: `prod` and `live`, and any letter case of them and of `production`, count as production, where Clockwork needs `CLOCKWORK_ALLOW_PRODUCTION=true`.
- Security: a token is valid only when the application issued it. Any bcrypt hash of the password was accepted, so a client could try passwords without the login's limit, or slow the server down with an expensive hash. The extension asks for the password again after the update.
- Security: the query string is no longer stored in `Referer` and other headers that repeat a URL, and headers whose name contains `credential` or `jwt` are redacted.
- Fixed: `CLOCKWORK_AUTHENTICATION=true`, as in the PHP package, takes the password from `CLOCKWORK_AUTHENTICATION_PASSWORD`; it made `true` the password. Without that variable the application doesn't start while Clockwork is on. `false` asks for no password.
- Fixed: a damaged request file is skipped instead of making the lists that include it answer `500`.
- Fixed: a request with more queries or log entries than `CLOCKWORK_MAX_ENTRIES` says in its log how many were left out. They disappeared silently.
- Fixed: `next` and `previous` answer an empty list when `type[]` asks only for commands, queued jobs or tests, as the extension does while it polls. They answered with requests.
- Added the copyright notice of `itsgoingd/clockwork` to the license.

## 0.1.0 - 2026-12-07

- Record each request's method, URL, headers, status, duration and log entries, and its database queries with the `database` feature.
- Serve them over the Clockwork protocol (5.3.5) at `/__clockwork/{id}`, `/__clockwork/latest`, `/__clockwork/{id}/extended`, `/__clockwork/{id}/next/{count}` and `/__clockwork/{id}/previous/{count}`, so the Clockwork browser extension shows them.
- `X-Clockwork-Id` and `X-Clockwork-Version` headers on recorded responses.
- Off unless `APP_DEBUG` or `CLOCKWORK_ENABLE` is true, and off in production unless `CLOCKWORK_ALLOW_PRODUCTION` is true; when off, nothing is recorded and the routes don't exist.
- Optional `CLOCKWORK_AUTHENTICATION` password, using the extension's login prompt and `X-Clockwork-Auth` token.
- Random, validated request ids; secret headers redacted; request bodies, cookies and query bindings never recorded.
- Stored as JSON files on the `local` disk under `clockwork/`, capped by `CLOCKWORK_STORAGE_MAX_REQUESTS` and `CLOCKWORK_MAX_ENTRIES`.
- `clockwork:clean` command, which deletes requests older than `CLOCKWORK_STORAGE_EXPIRATION` minutes, or all of them with `--all`.
