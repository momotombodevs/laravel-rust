# Changelog

## 0.2.0 - 2026-12-24

- Breaking: requires Laravel Rust 0.5. For Laravel Rust 0.2, stay on 0.1.
- Breaking: `SentryConfig` is `#[non_exhaustive]`, so a new setting is no longer a breaking change. Change it with `config.section_mut`, as before; a struct literal no longer compiles.

## 0.1.1 - 2026-12-24

- Fixed: the application no longer keeps running after it should stop when Sentry accepts a connection and never answers. It stops once `shutdown_timeout` is over, and `Sentry::flush` keeps to its timeout even when the queue is full.
- Fixed: an event Sentry doesn't answer is given up after five seconds, two of them to connect, instead of holding back every later event.
- Fixed: `sentry:test` checks Sentry's answer. It said the event was sent even when the server couldn't be reached or answered with an error.
- Security: with `SENTRY_SEND_DEFAULT_PII` off, more secrets, email addresses and client addresses are left out: query string keys such as `key`, `jwt`, `sid`, `sig`, `pass` and `email`, and headers such as `fly-client-ip`, `x-cluster-client-ip`, `x-original-forwarded-for`, `x-user-email` and `x-original-url`. The README has the full rules.
- Security: an event of a job carries only the breadcrumbs of that job, not those of jobs that ran before it on the same thread.
- Security: so does an event of a scheduled task, a tick, work started with `laravel::task::background`, or a streamed response that fails part way. They could carry log lines of other requests that ran on the same thread, with their paths. An error in a streamed response now also carries its request.
- Changed: with tracing on, work started with `laravel::task::background` is no longer a span of the request that started it.
- Documented: the queue holds 30 events and drops new ones while it is full, and how to make it larger.
- Added the copyright notice of `sentry/sentry-laravel` to the license.

## 0.1.0 - 2026-12-09

- Report every failure the error handler reports to Sentry: `5xx` errors, handler panics, jobs that fail for good, failed commands, and `laravel::report`.
- Events carry the chain of causes, the file and line of the error, the status code, the request (method, URL, query and headers), the user, and the `laravel::context` values.
- Personal data stays out unless `SENTRY_SEND_DEFAULT_PII=true`: headers whose names look like credentials, forwarded-IP headers, secret-looking query values (in the request and the `referer`), token-like path segments, the client's IP address, and the user's email.
- An incoming `sentry-trace` header continues the caller's trace but can't force a request to be traced.
- `set_user` and `set_user_email`.
- Failed jobs are tagged with their name, queue and connection.
- Request transactions named after their route, with child spans, when `SENTRY_TRACES_SAMPLE_RATE` is above 0.
- `info` and `warn` log lines as breadcrumbs.
- The `sentry:test` command.
- Queued events are sent when the application stops, for up to two seconds.
- `SENTRY_DSN`, `SENTRY_ENVIRONMENT`, `SENTRY_RELEASE`, `SENTRY_SAMPLE_RATE`, `SENTRY_TRACES_SAMPLE_RATE`, `SENTRY_SEND_DEFAULT_PII` and `SENTRY_BREADCRUMBS_LOGS_ENABLED` settings.
- `SentryServiceProvider::with_options` to change the `sentry` crate's `ClientOptions`, such as `before_send`, `traces_sampler` or `server_name`.
