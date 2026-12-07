# Changelog

## 0.1.0 - 2026-12-07

- Record each request's method, URL, headers, status, duration and log entries, and its database queries with the `database` feature.
- Serve them over the Clockwork protocol (5.3.5) at `/__clockwork/{id}`, `/__clockwork/latest`, `/__clockwork/{id}/extended`, `/__clockwork/{id}/next/{count}` and `/__clockwork/{id}/previous/{count}`, so the Clockwork browser extension shows them.
- `X-Clockwork-Id` and `X-Clockwork-Version` headers on recorded responses.
- Off unless `APP_DEBUG` or `CLOCKWORK_ENABLE` is true, and off in production unless `CLOCKWORK_ALLOW_PRODUCTION` is true; when off, nothing is recorded and the routes don't exist.
- Optional `CLOCKWORK_AUTHENTICATION` password, using the extension's login prompt and `X-Clockwork-Auth` token.
- Random, validated request ids; secret headers redacted; request bodies, cookies and query bindings never recorded.
- Stored as JSON files on the `local` disk under `clockwork/`, capped by `CLOCKWORK_STORAGE_MAX_REQUESTS` and `CLOCKWORK_MAX_ENTRIES`.
- `clockwork:clean` command, which deletes requests older than `CLOCKWORK_STORAGE_EXPIRATION` minutes, or all of them with `--all`.
