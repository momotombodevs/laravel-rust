# Changelog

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
