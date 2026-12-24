---
title: "Clockwork for Laravel Rust: laravel-clockwork"
description: See each Laravel Rust request's SQL queries, logs and timing in the Clockwork browser extension for Chrome and Firefox. A Rust port of itsgoingd/clockwork.
order: 6
ports: itsgoingd/clockwork
portsUrl: https://github.com/itsgoingd/clockwork
---

`laravel-clockwork` is a development profiler for Laravel Rust. It records what every request did, its database queries, log entries, status and duration, and shows it in the Clockwork extension for Chrome and Firefox. Use it while you build to find slow pages, repeated queries and unexpected log output without adding print statements.

{{readme}}

## Frequently asked questions

### Do I need a different browser extension for Rust?

No. The package speaks the protocol of Clockwork 5.3.5, so the same Clockwork extension you use with PHP Laravel reads it.

### Can I use it in production?

It is not meant for production. It stays off when `APP_ENV` is `production`, `prod` or `live` unless you set `CLOCKWORK_ALLOW_PRODUCTION=true`, and anyone who can reach `/__clockwork` can read what it recorded unless you set `CLOCKWORK_AUTHENTICATION`.

### Why don't I see my database queries?

Queries are recorded only with the package's `database` feature: `cargo add laravel-clockwork --features database`. Add it to an application that already uses a database driver.

### Does it record passwords or cookies?

No. Request bodies, cookies, query strings and query bindings are never recorded, and sensitive headers such as `Authorization` and `Cookie` are stored as `[redacted]`. Log messages are stored as your application wrote them.

### Where are recorded requests stored?

As JSON files on the `local` disk, under `storage/app/private/clockwork/` by default. `laravel clockwork:clean` deletes old ones.
