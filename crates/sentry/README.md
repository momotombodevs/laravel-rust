# sentry-laravel-rust

[![crates.io](https://img.shields.io/crates/v/sentry-laravel-rust.svg)](https://crates.io/crates/sentry-laravel-rust)
[![docs.rs](https://img.shields.io/docsrs/sentry-laravel-rust)](https://docs.rs/sentry-laravel-rust)
[![CI](https://github.com/momotombodevs/laravel-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/momotombodevs/laravel-rust/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE.md)
![MSRV 1.99](https://img.shields.io/badge/rustc-1.99+-orange.svg)

Report the errors of a [Laravel Rust](https://laravel.com/rust) application to [Sentry](https://sentry.io), with the request, the user, the context's values and the failed job, optional performance tracing, and a `sentry:test` command.

A Rust port of [`sentry/sentry-laravel`](https://github.com/getsentry/sentry-laravel), built on the official [`sentry`](https://crates.io/crates/sentry) crate. Community package, not affiliated with Laravel or Sentry.

## Installation

```shell
cargo add sentry-laravel-rust
```

Register the service provider in `src/app.rs`:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use sentry_laravel_rust::SentryServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(SentryServiceProvider::new());
    })
}
```

Set your project's DSN in `.env`, and check that events arrive:

```ini
SENTRY_DSN=https://examplePublicKey@o0.ingest.sentry.io/0
```

```shell
laravel sentry:test
```

Without `SENTRY_DSN`, nothing is sent and the application runs as usual. An invalid DSN or sample rate stops the application at startup with a message that names the variable, so a typo is found when you deploy, not when the first error goes missing.

> [!IMPORTANT]
> Sentry's [Laravel Rust guide](https://docs.sentry.io/platforms/rust/guides/laravel-rust/) and the logging guide of Laravel Rust (`docs/logging.md`) set Sentry up by hand: `sentry::init` in a boot hook, plus Sentry's `tracing` layer. This package replaces that setup. If you have it, remove it, or every failure reaches Sentry twice.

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
| The operating system, the device, the Rust version and the host name | Contexts and `server_name` |

The stack trace has one frame: the place Laravel Rust recorded for the error or the panic. Laravel Rust catches panics itself and errors carry their location rather than a backtrace, so the `sentry` crate's backtrace and panic integrations are left off.

Every event is marked as unhandled (`handled: false`), including errors passed to `laravel::report`, because all of them reach Sentry through Laravel Rust's error handler.

## Personal data

By default, `SENTRY_SEND_DEFAULT_PII` is `false`, as in [Sentry's guidance on sensitive data](https://docs.sentry.io/platforms/rust/data-management/sensitive-data/), and the package leaves out:

- request headers whose name looks secret: `authorization`, `cookie`, `x-csrf-token`, `x-api-key`, `x-user-email`, `x-goog-api-key`, `x-amz-security-token`, `stripe-signature` and the like (see the list below), or contains `cookie` or `key`;
- the headers that carry the client's address: `forwarded`, any whose name contains `forwarded-for`, `clientip` or `socketip`, and any that has the word `ip`, `ipv4`, `ipv6`, `addr` or `address`, such as `x-real-ip`, `cf-connecting-ip`, `fly-client-ip`, `x-cluster-client-ip` or `cloudfront-viewer-address`;
- the headers in which a proxy repeats the URL with its query string: `x-original-url`, `x-original-uri`, `x-rewrite-url` and `x-forwarded-uri`;
- the client's IP address;
- the user's email address;
- the values of query string keys that look secret, or that are exactly `code`, in the request and in the `referer` header. The value is replaced with `[Filtered]`: `?page=2&api_key=abc` is sent as `?page=2&api_key=[Filtered]`. A `referer` that isn't a valid URL is sent as `[Filtered]`;
- path segments that look like tokens, in the URL, the `referer` and the transaction name: a segment of 20 characters or more with both letters and digits, such as a password reset token or a UUID, is sent as `*`. `/reset-password/9f86d0…` is sent as `/reset-password/*`.

The name of a header or a query string key looks secret, in any letter case, when it:

- contains, with `-` read as `_`, `access_key`, `accesskey`, `api_key`, `apikey`, `auth`, `bearer`, `credential`, `csrf`, `email`, `identity`, `jwt`, `passwd`, `password`, `private_key`, `privatekey`, `pwd`, `remember`, `saml`, `secret`, `sessid`, `session`, `signature`, `token` or `xsrf`;
- or has the whole word `key`, `keys`, `otp`, `pass`, `sid`, `sig` or `sso`, as in `license_key`, `licenseKey` or `license[key]`, but not `keyword`.

> [!WARNING]
> With `SENTRY_SEND_DEFAULT_PII=true`, all of the above is sent as it is, including `authorization` headers, session cookies and secret query values. Turn it on only when your Sentry project is allowed to store them, and consider [server-side scrubbing](https://docs.sentry.io/security-legal-pii/scrubbing/) as well.

Transaction names always mask token-like segments. The URL and the `referer` never carry a fragment or credentials, and the URL never carries the query string, which is sent on its own. Header values are cut at 2 KiB and the query string at 4 KiB.

Whatever the setting, these are sent as your code wrote them, so keep personal data out of them:

- exception messages and `.context(..)` messages;
- the context's values (use `laravel::context::add_hidden` for anything personal: hidden values are never sent);
- the messages of `info` and `warn` log lines, which become breadcrumbs (turn them off with `SENTRY_BREADCRUMBS_LOGS_ENABLED=false`). The framework's own line about a request, written in the `local` environment, has its path as it came. An error in work started with `tokio::spawn` may also carry log lines of other such work that ran on the same thread;
- the server's host name, as `server_name`. Replace it with [`with_options`](#sentry-options) (`options.server_name(..)`) if it identifies something you'd rather not send.

To drop or edit events before they leave the application, use `before_send` in [`with_options`](#sentry-options).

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

To report an error, pass it to `laravel::report(error)`: it goes through the error handler, so it is logged and reported like any other failure.

`Sentry::current()` returns the service in code that runs inside the application, such as handlers, middleware, jobs and commands. It returns `None` without a DSN, and in a task spawned with `tokio::spawn`, which runs outside the application's context. `sentry.hub()` is the request's own hub while a request is handled, and the job's own while a worker runs one, for anything else the `sentry` crate offers, such as `configure_scope`. The crate is re-exported as `sentry_laravel_rust::sentry`, so you don't need to add it to your `Cargo.toml`.

## Performance

Set `SENTRY_TRACES_SAMPLE_RATE` above `0` to trace that share of requests:

```ini
SENTRY_TRACES_SAMPLE_RATE=0.2
```

Each traced request is a transaction named after its route, as in `GET /orders/{order}`, with its status. The `info` spans your code and the framework open while the request is handled become its child spans, such as calls made with Laravel's HTTP client.

For a different rate per route, use a `traces_sampler` in [`with_options`](#sentry-options). It traces requests even when `SENTRY_TRACES_SAMPLE_RATE` is `0`.

Distributed tracing works in one direction:

- **Incoming:** while tracing is on, a `sentry-trace` header on the request continues the caller's trace, so the request and its errors show in the caller's trace. The caller's sampling decision is not followed: whether a request is traced depends only on your sample rate or sampler, so a client can't have all its requests traced. Of the `baggage` header, only `sentry-org_id` is read, for `strict_trace_continuation`.
- **Outgoing:** requests your application makes don't carry `sentry-trace` or `baggage` headers, so the services it calls start traces of their own.

A route outside the `web` and `api` groups keeps the name `capture_request` gives it, its method and path, with token-like path segments masked as `*`.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `SENTRY_DSN` | not set | Where events go. Without it, nothing is sent. |
| `SENTRY_ENVIRONMENT` | `APP_ENV` | The environment events are tagged with. |
| `SENTRY_RELEASE` | not set | The release events are tagged with, such as a version or a commit. |
| `SENTRY_SAMPLE_RATE` | `1.0` | The share of error events sent, from `0.0` to `1.0`. |
| `SENTRY_TRACES_SAMPLE_RATE` | `0.0` | The share of requests traced, from `0.0` to `1.0`. `0.0` turns tracing off, unless a [`traces_sampler`](#sentry-options) decides instead. |
| `SENTRY_SEND_DEFAULT_PII` | `false` | Whether personal data is sent. See [Personal data](#personal-data). |
| `SENTRY_BREADCRUMBS_LOGS_ENABLED` | `true` | Whether `info` and `warn` log lines are kept as breadcrumbs. |

The `sentry` crate also reads `HTTP_PROXY` and `HTTPS_PROXY` (or `http_proxy` and `https_proxy`) to reach Sentry through a proxy, and `SSL_VERIFY`: set to `false`, it turns off the verification of Sentry's TLS certificate. Leave it unset outside local testing.

You may also change the settings in `src/app.rs`. To tag events with your application's version, for example:

```rust
use laravel::Application;
use sentry_laravel_rust::SentryConfig;

Application::configure()
    .with_config(|config, _| {
        let sentry = config.section_mut::<SentryConfig>();
        sentry.release = Some(format!("{}@{}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")));
        sentry.traces_sample_rate = 0.05;
    })
```

`env!` reads your application's own `Cargo.toml` here, because `src/app.rs` is compiled as part of it. The package can't fill the release in for you, since it would read its own version instead.

### Sentry options

For anything the variables don't cover, `with_options` gives you the `sentry` crate's [`ClientOptions`](https://docs.rs/sentry/latest/sentry/struct.ClientOptions.html) after the package fills them in, so you can set any of [Sentry's options](https://docs.sentry.io/platforms/rust/configuration/options/), such as [`before_send`](https://docs.sentry.io/platforms/rust/configuration/filtering/), `before_breadcrumb`, `traces_sampler`, `server_name`, `max_breadcrumbs` or `in_app_include`:

```rust
use laravel::Application;
use sentry_laravel_rust::SentryServiceProvider;

Application::configure()
    .with_providers(|providers| {
        providers.add(SentryServiceProvider::new().with_options(|options| {
            options
                .before_send(|event| {
                    let noisy = event.message.as_deref() == Some("expected");
                    (!noisy).then_some(event)
                })
                .traces_sampler(|transaction| {
                    if transaction.name().ends_with("/up") { 0.0 } else { 0.1 }
                })
        }));
    })
```

The closure runs once, at startup, and only when `SENTRY_DSN` is set. What it returns wins over the variables: requests are traced whenever the options trace anything, and the package's own filtering of personal data follows the `send_default_pii` it returns.

Keep the DSN, the environment, the release and the sample rates in their variables. The package reads those, and an empty `dsn` in the closure doesn't stop reporting, since the `sentry` crate falls back to `SENTRY_DSN`.

## The `sentry:test` command

```shell
laravel sentry:test
```

It sends an event, waits up to five seconds for Sentry's answer, and prints the event's ID once Sentry has accepted it. It exits with status `1`, and says why, when `SENTRY_DSN` is not set, when the sample rate or a `before_send` set with `with_options` drops the event, when Sentry can't be reached, or when it answers with an error, such as a `403` for a wrong key.

With a `transport` of your own, it checks that the transport delivered the event within two seconds, but not what Sentry answered.

## Middleware

The provider adds two middleware when `SENTRY_DSN` is set: `capture_request` to the global middleware, which gives each request its own Sentry hub, and `name_transaction` to the `web` and `api` groups, which names it after the matched route. To leave one out, remove it in `src/app.rs`:

```rust
.with_middleware(|middleware, _| {
    middleware.remove::<sentry_laravel_rust::name_transaction>();
})
```

## Delivery

Events are queued and sent in the background, so reporting never makes a request wait. When the application stops, events still queued are sent for up to two seconds, so failures of short commands are not lost. The application then stops even if Sentry hasn't answered. Change that limit with `shutdown_timeout` in [`with_options`](#sentry-options).

As in Sentry's PHP SDK, each event has two seconds to connect and five in all. An event that takes longer, or that Sentry refuses, is given up: the package doesn't retry it.

The queue holds 30 events. While it is full, as when a command reports hundreds of errors in a row, new events are dropped without a warning. If your application reports in bursts, make it larger:

```rust
SentryServiceProvider::new().with_options(|options| options.transport_channel_capacity(1000))
```

A larger queue takes memory while Sentry is slow, and may need a longer `shutdown_timeout` to be sent when the application stops. To wait for delivery yourself, call `sentry.flush(timeout)`, which blocks the thread: in async code, call it inside `laravel::task::spawn_blocking`. It returns `true` when the queue is empty, not when Sentry has accepted the events.

These limits are the package's own transport's. A `transport` you set in `with_options` keeps its own.

## Coming from PHP

| `sentry/sentry-laravel` | `sentry-laravel-rust` |
| --- | --- |
| `Integration::handles($exceptions)` in `bootstrap/app.php` | `providers.add(SentryServiceProvider::new())` |
| `config/sentry.php` | `SENTRY_*` variables, `SentryConfig` in `with_config`, or `with_options` |
| `send_default_pii` | `SENTRY_SEND_DEFAULT_PII` |
| `traces_sample_rate` | `SENTRY_TRACES_SAMPLE_RATE` |
| `traces_sampler` | `with_options(\|options\| options.traces_sampler(..))` |
| `before_send` | `with_options(\|options\| options.before_send(..))` |
| `breadcrumbs.logs` | `SENTRY_BREADCRUMBS_LOGS_ENABLED` |
| `php artisan sentry:test` | `laravel sentry:test` |
| `\Sentry\captureMessage(..)` | `sentry.capture_message(..)` |
| `\Sentry\captureException($e)` | `laravel::report(error)` |
| `\Sentry\configureScope(fn ($scope) => $scope->setUser([...]))` | `sentry_laravel_rust::set_user(id)` |

For what `sentry/sentry-laravel` does and this package doesn't, see [Limitations](#limitations).

## Limitations

Version 0.2 doesn't include:

- transactions for queued jobs, commands, scheduled tasks and background work (their errors are reported, they aren't traced), and spans for database queries, which the framework logs at the `debug` level;
- `sentry-trace` and `baggage` headers on outgoing requests;
- Sentry's [structured logs](https://docs.sentry.io/platforms/rust/logs/), metrics, profiling, cron monitors and release health sessions;
- stack traces with more than one frame (see [What is reported](#what-is-reported));
- request bodies and uploaded files, which are never sent.

Each request, job a worker runs, scheduled task, [tick](https://laravel.com/rust/docs/tasks#ticks) and work started with `laravel::task::background` has breadcrumbs of its own. A job on the `sync` connection shares those of the request or command that dispatched it. In other commands, and in work started with `tokio::spawn`, breadcrumbs are kept per thread, as the `sentry` crate does, so an event may also show log lines of other work that ran on the same thread.

## Compatibility

| sentry-laravel-rust | Laravel Rust | Rust | sentry |
| --- | --- | --- | --- |
| 0.2 | 0.5 | 1.99 or later | 0.49 |
| 0.1 | 0.2 | 1.99 or later | 0.49 |

The minimum Rust version follows Laravel Rust's. Raising it is a minor version change while the package is at `0.y`.

The `sentry` crate is used without its default features: it sends over HTTPS with `reqwest` and `rustls`, using the TLS crypto provider Laravel Rust installs (no OpenSSL, no second provider), and leaves panics to Laravel's error handler.

## Testing

```shell
cargo test
```

The tests hand events to `sentry::test::TestTransport` through `SentryServiceProvider::with_transport(..)`, so nothing reaches the network. Use the same in your application's tests, with the `sentry` crate's `test` feature in your `[dev-dependencies]`:

```rust
let transport = sentry::test::TestTransport::new();
let app = app::testing::configure()
    .with_env("SENTRY_DSN", "https://public@sentry.invalid/1")
    .with_providers(|providers| {
        providers.add(sentry_laravel_rust::SentryServiceProvider::with_transport(transport.clone()));
    })
    .create();
```

With a transport of its own, the provider doesn't touch Sentry's process-wide hub, so tests that run in parallel don't see each other's events. `with_options` works on it too.

## Learn more

- [Sentry for Rust](https://docs.sentry.io/platforms/rust/): the SDK this package is built on.
- [Configuration options](https://docs.sentry.io/platforms/rust/configuration/options/), [filtering](https://docs.sentry.io/platforms/rust/configuration/filtering/) and [sampling](https://docs.sentry.io/platforms/rust/configuration/sampling/).
- [Tracing](https://docs.sentry.io/platforms/rust/tracing/) and [sensitive data](https://docs.sentry.io/platforms/rust/data-management/sensitive-data/).
- The [API documentation](https://docs.rs/sentry-laravel-rust) of this package.

## Credits

- [Sentry](https://github.com/getsentry), for `sentry-laravel` and the `sentry` crate.
- [`laravel-bugsnag`](https://crates.io/crates/laravel-bugsnag), whose integration with Laravel Rust this package follows.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
