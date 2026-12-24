# laravel-clockwork

See what each request of your [Laravel Rust](https://laravel.com/rust) application did (its database queries, its log entries, its status and how long it took) in the [Clockwork](https://underground.works/clockwork) browser extension for Chrome and Firefox. If you already have the extension installed, there is nothing else to install.

A Rust port of [`itsgoingd/clockwork`](https://github.com/itsgoingd/clockwork), speaking the same protocol, so the same extension reads it. Community package, not affiliated with Laravel or Clockwork.

> [!CAUTION]
> **Never enable Clockwork in production.** It stores every request's URL, headers, SQL and log messages, and serves them to anyone who can reach `/__clockwork`. It turns itself on only with `APP_DEBUG=true` in a development environment, and it refuses to run when `APP_ENV` is `production` (the default), `prod` or `live` unless you also set `CLOCKWORK_ALLOW_PRODUCTION=true`. Keep it off on any server that real users or the internet can reach, and set `CLOCKWORK_AUTHENTICATION` on any machine others can reach.

## Installation

```shell
cargo add laravel-clockwork
```

Register the service provider in `src/app.rs`:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_clockwork::ClockworkServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(ClockworkServiceProvider);
    })
}
```

Then open your application with `APP_ENV=local` and `APP_DEBUG=true`, open the browser's developer tools, and pick the Clockwork tab. Each page load appears in its list.

To record database queries, enable the `database` feature. It turns on Laravel's `database` feature, so add it only in an application that already uses a database driver (`database-postgres`, `database-mysql` or `database-sqlite`):

```shell
cargo add laravel-clockwork --features database
```

## What it records

| Clockwork tab | What you see |
| --- | --- |
| Request | Method, URL, path, status, duration, and request headers (secret ones redacted). |
| Database | Each query's SQL, duration, connection, and the file and line that built it (with the `database` feature). |
| Log | Every `tracing` event at `debug` level or above written while the request ran, with its fields. |
| Timeline | The request's total execution time. |

Queries come from [`db::listen`](https://laravel.com/rust/docs/database#query-diagnostics), and log entries from a `tracing` layer the provider adds with `app.logging()`. Both are tied to the request whose task wrote them, so concurrent requests never mix their data. Work started with `laravel::task::spawn` or a queued job is not part of the request it came from.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `CLOCKWORK_ENABLE` | the value of `APP_DEBUG` when `APP_ENV` is `local`, `testing`, `development` or `dev`; `false` elsewhere | Whether requests are recorded and served. In another environment, such as `staging`, set it to `true` to turn Clockwork on. When false, the package adds no middleware, no log layer, no query listener and no routes, so `/__clockwork/...` answers `404`. |
| `CLOCKWORK_ALLOW_PRODUCTION` | `false` | Whether Clockwork may run when `APP_ENV` is `production`, `prod` or `live`, in any letter case. While false, Clockwork stays off there whatever `CLOCKWORK_ENABLE` and `APP_DEBUG` say, and logs one warning at startup. |
| `CLOCKWORK_AUTHENTICATION` | unset | A password the extension asks for before it shows recorded requests. Unset or `false`, `/__clockwork` has no authentication. With `true`, as in the PHP package, the password is `CLOCKWORK_AUTHENTICATION_PASSWORD`. |
| `CLOCKWORK_AUTHENTICATION_PASSWORD` | unset | The password when `CLOCKWORK_AUTHENTICATION` is `true`. Without it, the application doesn't start while Clockwork is on: there is no default password. |
| `CLOCKWORK_STORAGE_EXPIRATION` | `10080` (7 days) | Minutes a recorded request is kept before `clockwork:clean` deletes it. |
| `CLOCKWORK_STORAGE_MAX_REQUESTS` | `100` | How many requests are kept on disk. Recording a new one deletes the oldest past this number. |
| `CLOCKWORK_MAX_ENTRIES` | `500` | How many queries, and how many log entries, one request keeps. When a request has more, its log ends with a warning that says how many were left out. |

Override them in `src/app.rs` too:

```rust
Application::configure()
    .with_config(|config, _| {
        config.section_mut::<laravel_clockwork::ClockworkConfig>().storage_max_requests = 20;
    })
```

Requests are stored as JSON files on the `local` disk (`storage/app/private/clockwork/` by default).

## Cleaning up

```shell
laravel clockwork:clean        # requests older than CLOCKWORK_STORAGE_EXPIRATION minutes
laravel clockwork:clean --all  # every recorded request
```

The command works whether Clockwork is enabled or not. To run it daily, add it to your schedule:

```rust
use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("clockwork:clean").daily();
}
```

## Security

- **Off by default outside development.** Without `CLOCKWORK_ENABLE`, Clockwork runs only with `APP_DEBUG=true` and `APP_ENV` set to `local`, `testing`, `development` or `dev`. Elsewhere nothing is recorded, no headers are sent, and the `/__clockwork` routes don't exist.
- **Off in production.** When `APP_ENV` is `production`, which is Laravel's default when `APP_ENV` is unset, or `prod` or `live`, Clockwork stays off even with `APP_DEBUG=true` or `CLOCKWORK_ENABLE=true`, and logs a warning at startup. Only `CLOCKWORK_ALLOW_PRODUCTION=true` overrides this.
- **Optional password.** With `CLOCKWORK_AUTHENTICATION` set, every `/__clockwork` endpoint answers `403` until the extension logs in. The extension asks for the password, posts it to `/__clockwork/auth` (limited to 10 attempts a minute), and sends the token it receives in `X-Clockwork-Auth`. The token is encrypted with the application's key, so only your application can make one, and it stays valid until the password or `APP_KEY` changes. Without `CLOCKWORK_AUTHENTICATION`, anyone who can reach the application while Clockwork is on can read recorded requests.
- **What is stored.** Each request's method, URL without the query string, status, duration, request headers (including client IP headers such as `X-Forwarded-For`, `X-Real-IP`, `Forwarded` and `CF-Connecting-IP`, and `User-Agent`), SQL with placeholders, and log messages with their fields.
- **Unguessable ids.** Each request id is its start time in milliseconds followed by 32 random letters and digits from the operating system's secure generator. Ids are validated strictly before they become a file name, so a URL can never read a file outside `clockwork/`.
- **Secrets stay out.** Request bodies, cookies, query strings and query bindings are never recorded. The query string is also cut from the headers that repeat a URL: `Referer`, `X-Original-URL`, `X-Original-URI`, `X-Rewrite-URL` and `X-Forwarded-URI`. The values of `Authorization`, `Proxy-Authorization`, `Cookie` and `Set-Cookie`, and of any header whose name contains `auth`, `credential`, `jwt`, `token`, `secret`, `password`, `key`, `session`, `csrf`, `xsrf` or `signature`, are stored as `[redacted]`. Log entries are stored as your application wrote them, so don't log secrets.
- **Bounded storage.** At most `CLOCKWORK_STORAGE_MAX_REQUESTS` files and `CLOCKWORK_MAX_ENTRIES` queries and log entries per request are kept, each text is cut at 10,000 characters, and a stored file is read only up to 16 MiB.

## Protocol

This package targets the protocol of Clockwork **5.3.5** (`X-Clockwork-Version: 5.3.5`), as written by `itsgoingd/clockwork` v5.3.5 and read by the [`clockwork-app`](https://github.com/underground-works/clockwork-app) extension:

| Endpoint | Returns |
| --- | --- |
| `GET /__clockwork/{id}` | One request, or `404`. |
| `GET /__clockwork/{id}/extended` | The same request; this package records no extended data. |
| `GET /__clockwork/latest` | The newest request, or `404`. |
| `GET /__clockwork/{id}/next/{count?}` | Up to `count` requests (10 by default, at most 100) recorded after `id`, oldest first. |
| `GET /__clockwork/{id}/previous/{count?}` | Up to `count` requests recorded before `id`, oldest first. |
| `POST /__clockwork/auth` | With `CLOCKWORK_AUTHENTICATION` set: `{"token": ...}` for the right `password`, otherwise `403` with `{"message": ..., "requires": ["password"]}`. |

Recorded responses carry `X-Clockwork-Id` and `X-Clockwork-Version`. `X-Clockwork-Path` is not sent, so the extension uses its default `/__clockwork/`; an application served from a sub-path is not supported yet.

## Coming from PHP

| `itsgoingd/clockwork` | `laravel-clockwork` |
| --- | --- |
| `composer require itsgoingd/clockwork --dev` | `cargo add laravel-clockwork`, and register the provider |
| `config/clockwork.php` | `CLOCKWORK_*` variables, or `ClockworkConfig` in `with_config` |
| Without `CLOCKWORK_ENABLE`, runs in debug mode on `localhost`, `*.local`, `*.test` and `*.wip` | Runs in debug mode when `APP_ENV` is a development environment: a client can send any `Host` |
| `CLOCKWORK_AUTHENTICATION=true` and `CLOCKWORK_AUTHENTICATION_PASSWORD` | The same, or the password itself in `CLOCKWORK_AUTHENTICATION` |
| The password is `VerySecretPassword` by default | There is no default password |
| The token is a bcrypt hash of the password | The token is encrypted with `APP_KEY` |
| Expired requests are deleted after each request | `CLOCKWORK_STORAGE_MAX_REQUESTS` limits them, and `clockwork:clean` deletes expired ones |
| `php artisan clockwork:clean` | `laravel clockwork:clean` |

What the PHP package does and this one doesn't is in the next section.

## Limitations

What 0.2 does not do yet:

- **No web UI at `/clockwork`.** Use the browser extension. `clockwork-app` is MIT-licensed, so embedding its built assets is possible in a later version.
- **Only HTTP requests.** Console commands, queued jobs and tests are not recorded.
- No cache, Redis, events, views, mail, notifications, middleware list, controller name, session or authenticated-user data, memory usage, or stack traces.
- No `only` / `except` filters, `PUT` client metrics, toolbar or `Server-Timing` header.
- Query bindings are not shown, so queries appear with their placeholders.

## Compatibility

- Laravel Rust 0.5. Version 0.1 of this package works with Laravel Rust 0.2
- Rust 1.99 or later

## Testing

```shell
cargo test
```

## Credits

- [Miroslav Rigler (itsgoingd)](https://github.com/itsgoingd), for Clockwork, its protocol and its extension.
- [Ryan Chandler's package skeleton](https://github.com/ryangjchandler/laravel-rust-package-skeleton), which the workspace's crates start from.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
