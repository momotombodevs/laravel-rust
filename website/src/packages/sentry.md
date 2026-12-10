---
title: Report errors to Sentry with sentry-laravel-rust
description: Send Laravel Rust errors, panics and failed jobs to Sentry with request and user context, personal data filtered, plus tracing. A port of sentry/sentry-laravel.
order: 5
ports: sentry/sentry-laravel
portsUrl: https://github.com/getsentry/sentry-laravel
---

`sentry-laravel-rust` connects a Laravel Rust application to [Sentry](https://sentry.io). Use it in production to be alerted when a request fails, a handler panics or a job fails for good, with the route, the user and the context you need to fix it. It replaces the manual `sentry::init` setup with one service provider and a few `SENTRY_*` variables.

{{readme}}

## Frequently asked questions

### Does it report 404 and validation errors?

No. Only failures the error handler reports reach Sentry: `5xx` errors, panics, jobs that fail for good, failed commands and anything you pass to `laravel::report`. Expected outcomes such as a `404` or a validation error are not sent.

### How do I check that Sentry receives events?

Run `laravel sentry:test`. It sends an event, waits up to two seconds for Sentry to accept it and prints its ID, or exits with status `1` and the reason.

### Does it send passwords, cookies or IP addresses?

Not by default. With `SENTRY_SEND_DEFAULT_PII=false`, secret headers, client IP addresses, email addresses, secret query values and token-like path segments are left out or masked. Request bodies are never sent.

### Can I filter events or sample traces per route?

Yes. `SentryServiceProvider::new().with_options(..)` gives you the `sentry` crate's `ClientOptions`, where you can set `before_send`, `traces_sampler` and any other Sentry option.

### Does it need OpenSSL?

No. Events are sent over HTTPS with `reqwest` and `rustls`, using the TLS provider Laravel Rust installs.
