# sentry-laravel-rust

Report the errors of a [Laravel Rust](https://laravel.com/rust) application to [Sentry](https://sentry.io), with the request, the user, the context's values and the failed job, optional performance tracing, and a `sentry:test` command.

A Rust port of [`sentry/sentry-laravel`](https://github.com/getsentry/sentry-laravel), built on the official [`sentry`](https://crates.io/crates/sentry) crate. Community package, not affiliated with Laravel or Sentry.

## Installation

```shell
cargo add sentry-laravel-rust
```

Register the service provider in `src/app.rs`:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(sentry_laravel_rust::SentryServiceProvider::new());
    })
```

Set your project's DSN in `.env`, and check that events arrive:

```ini
SENTRY_DSN=https://examplePublicKey@o0.ingest.sentry.io/0
```

```shell
laravel sentry:test
```

Without `SENTRY_DSN`, nothing is sent and the application runs as usual. An invalid DSN or sample rate stops the application at startup with a message that names the variable.

> [!IMPORTANT]
> If you followed the Sentry recipe in Laravel Rust's logging guide (`docs/logging.md`: Sentry's `tracing` layer plus `sentry::init` in a boot hook), remove it. With both, every failure reaches Sentry twice.

## What is reported

Every failure the error handler reports goes to Sentry as an event:

- an error a handler returns with a `5xx` status,
- a panic in a handler,
- a job that fails for good (not the attempts that are retried),
- a command that fails,
- anything you pass to `laravel::report`.

Expected outcomes, such as a `404` or a validation error, are not reported, as they aren't logged either. Types you exclude with `errors.dont_report::<T>()` are left out too.

Each event carries:

| Data | Where it shows in Sentry |
| --- | --- |
| The error and each of its causes, from the root cause out, including `.context(..)` messages | Exception |
| The file, line and column the error was raised at, or where the panic happened | Stack trace |
| The response status | `status_code` tag |
| The request's method, URL, query string and headers, never its body | Request |
| The request's route, as in `GET /orders/{order}` | Transaction |
| The request ID | `request_id` tag |
| The values added with `laravel::context::add` (not hidden ones) | `laravel` context |
| The user's ID, from `set_user` or the context keys `user_id`, `user.id` or `auth.id` | User |
| The job's name, queue, connection, ID and attempt | `job.*` tags and `job` context |
| `info` and `warn` log lines written before the error | Breadcrumbs |
| `SENTRY_ENVIRONMENT` (or `APP_ENV`) and `SENTRY_RELEASE` | Environment and release |

## Personal data

By default, `SENTRY_SEND_DEFAULT_PII` is `false`, and the package leaves out:

- request headers whose name contains, in any letter case, any of `auth`, `token`, `secret`, `password`, `passwd`, `key`, `session`, `cookie`, `csrf`, `xsrf`, `signature` or `credential`. That covers `authorization`, `cookie`, `x-csrf-token`, `x-api-key`, `x-auth-token`, `x-goog-api-key`, `x-amz-security-token`, `stripe-signature`, `x-hub-signature-256` and the like;
- the headers that carry the client's address: `x-forwarded-for`, `x-real-ip`, `forwarded`, `cf-connecting-ip`, `true-client-ip` and `x-client-ip`;
- the client's IP address;
- the user's email address;
- the values of query string keys that look secret, in the request and in the `referer` header. A key is filtered when it contains, in any letter case and with `-` read as `_`, any of `password`, `passwd`, `pwd`, `secret`, `token`, `api_key`, `apikey`, `access_key`, `private_key`, `auth`, `credential`, `session`, `sessid`, `signature`, `csrf` or `xsrf`, or when it is exactly `code` or `otp`. Its value is replaced with `[Filtered]`: `?page=2&api_key=abc` is sent as `?page=2&api_key=[Filtered]`. A `referer` that isn't a valid URL is sent as `[Filtered]`;
- path segments that look like tokens, in the URL, the `referer` and the transaction name: a segment of 20 characters or more with both letters and digits, such as a password reset token or a UUID, is sent as `*`. `/reset-password/9f86d0…` is sent as `/reset-password/*`.

With `SENTRY_SEND_DEFAULT_PII=true`, all of them are sent as they are, except that transaction names always mask token-like segments. The URL and the `referer` never carry a fragment or credentials, and the URL never carries the query string, which is sent on its own. Header values are cut at 2 KiB and the query string at 4 KiB.

Exception messages and the context's values are sent as your code wrote them, so keep personal data out of them, or add it with `laravel::context::add_hidden`, which is never sent.

## The user

Tell Sentry who the request or job acts for, for example in a middleware after authentication:

```rust
use laravel::http::{Next, Request, Response, middleware};

#[middleware]
pub async fn identify_user(request: Request, next: Next) -> Response {
    if let Some(id) = request.header("x-user-id") {
        sentry_laravel_rust::set_user(id);
    }

    next.run(request).await
}
```

`set_user` adds `user_id` to the context, so your log lines carry it too, and errors reported afterwards have it as the user's ID. A context value named `user.id` or `auth.id` works the same. `sentry_laravel_rust::set_user_email(email)` adds the email address, which is sent only when `SENTRY_SEND_DEFAULT_PII` is `true` and never written to the logs.

## Sending events yourself

The `Sentry` service is available in handlers when `SENTRY_DSN` is set:

```rust
use laravel::prelude::*;
use sentry_laravel_rust::Sentry;
use sentry_laravel_rust::sentry::Level;

pub async fn legacy_checkout(sentry: Inject<Sentry>) -> &'static str {
    sentry.capture_message("The legacy checkout was used", Level::Warning);
    "ok"
}
```

`Sentry::current()` finds it anywhere in the application and returns `None` without a DSN. `sentry.hub()` is the request's own hub while a request is handled, for anything else the `sentry` crate offers, such as `configure_scope`. The crate is re-exported as `sentry_laravel_rust::sentry`.

## Performance

Set `SENTRY_TRACES_SAMPLE_RATE` above `0` to trace that share of requests:

```ini
SENTRY_TRACES_SAMPLE_RATE=0.2
```

Each traced request is a transaction named after its route, as in `GET /orders/{order}`, with its status. The `info` spans your code and the framework open while the request is handled become its child spans, such as calls made with Laravel's HTTP client. A `sentry-trace` header on the request continues the caller's trace, but not its sampling decision: whether a request is traced depends only on `SENTRY_TRACES_SAMPLE_RATE`, so a client can't have all its requests traced.

A route outside the `web` and `api` groups keeps the name `capture_request` gives it, its method and path, with token-like path segments masked as `*`.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `SENTRY_DSN` | not set | Where events go. Without it, nothing is sent. |
| `SENTRY_ENVIRONMENT` | `APP_ENV` | The environment events are tagged with. |
| `SENTRY_RELEASE` | not set | The release events are tagged with, such as a version or a commit. |
| `SENTRY_SAMPLE_RATE` | `1.0` | The share of error events sent, from `0.0` to `1.0`. |
| `SENTRY_TRACES_SAMPLE_RATE` | `0.0` | The share of requests traced, from `0.0` to `1.0`. `0.0` turns tracing off. |
| `SENTRY_SEND_DEFAULT_PII` | `false` | Whether personal data is sent. See [Personal data](#personal-data). |
| `SENTRY_BREADCRUMBS_LOGS` | `true` | Whether `info` and `warn` log lines are kept as breadcrumbs. |

`HTTP_PROXY` and `HTTPS_PROXY` are used to reach Sentry when they are set. You may also change the settings in `src/app.rs`:

```rust
Application::configure()
    .with_config(|config, _| {
        config.section_mut::<sentry_laravel_rust::SentryConfig>().traces_sample_rate = 0.05;
    })
```

## The `sentry:test` command

```shell
laravel sentry:test
```

It sends an event, waits up to two seconds for Sentry to accept it, and prints its ID. It exits with status `1` when `SENTRY_DSN` is not set, when the sample rate drops the event, or when the event can't be delivered.

## Middleware

The provider adds two middleware when `SENTRY_DSN` is set: `capture_request` to the global middleware, which gives each request its own Sentry hub, and `name_transaction` to the `web` and `api` groups, which names it after the matched route. To leave one out, remove it in `src/app.rs`:

```rust
.with_middleware(|middleware, _| {
    middleware.remove::<sentry_laravel_rust::name_transaction>();
})
```

## Delivery

Events are queued and sent in the background, so reporting never makes a request wait. When the application stops, events still queued are sent for up to two seconds, so failures of short commands are not lost.

## Coming from PHP

| `sentry/sentry-laravel` | `sentry-laravel-rust` |
| --- | --- |
| `Integration::handles($exceptions)` in `bootstrap/app.php` | `providers.add(SentryServiceProvider::new())` |
| `config/sentry.php` | `SENTRY_*` variables, or `SentryConfig` in `with_config` |
| `send_default_pii` | `SENTRY_SEND_DEFAULT_PII` |
| `traces_sample_rate` | `SENTRY_TRACES_SAMPLE_RATE` |
| `breadcrumbs.logs` | `SENTRY_BREADCRUMBS_LOGS` |
| `php artisan sentry:test` | `laravel sentry:test` |
| `\Sentry\captureMessage(..)` | `sentry.capture_message(..)` |
| `\Sentry\captureException($e)` | `laravel::report(error)` |
| `\Sentry\configureScope(fn ($scope) => $scope->setUser([...]))` | `sentry_laravel_rust::set_user(id)` |

## Limitations

Version 0.1 doesn't include:

- transactions for queued jobs, commands and scheduled tasks (their errors are reported, they aren't traced), and spans for database queries, which the framework logs at the `debug` level;
- Sentry's structured logs, metrics, profiling, cron monitors and release health sessions;
- `before_send` callbacks and ignore lists (use `errors.dont_report::<T>()` for the latter);
- request bodies and uploaded files, which are never sent.

Each request has breadcrumbs of its own. Outside requests, as in a queue worker, breadcrumbs are kept per thread, as the `sentry` crate does, so a job's event may also show log lines of an earlier job that ran on the same thread.

## Compatibility

| sentry-laravel-rust | Laravel Rust | Rust | sentry |
| --- | --- | --- | --- |
| 0.1 | 0.2 | 1.99 or later | 0.49 |

The `sentry` crate is used without its default features: it sends over HTTPS with `reqwest` and `rustls`, using the TLS crypto provider Laravel Rust installs (no OpenSSL, no second provider), and leaves panics to Laravel's error handler.

## Testing

```shell
cargo test
```

The tests hand events to `sentry::test::TestTransport` through `SentryServiceProvider::with_transport(..)`, so nothing reaches the network. Use the same in your application's tests:

```rust
let transport = sentry::test::TestTransport::new();
let app = app::testing::configure()
    .with_env("SENTRY_DSN", "https://public@sentry.invalid/1")
    .with_providers(|providers| {
        providers.add(sentry_laravel_rust::SentryServiceProvider::with_transport(transport.clone()));
    })
    .create();
```

With a transport of its own, the provider doesn't touch Sentry's process-wide hub, so tests that run in parallel don't see each other's events.

## Credits

- [Sentry](https://github.com/getsentry), for `sentry-laravel` and the `sentry` crate.
- [`laravel-bugsnag`](https://crates.io/crates/laravel-bugsnag), whose integration with Laravel Rust this package follows.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
