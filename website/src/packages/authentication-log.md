---
title: "Log sign-ins in Laravel Rust: laravel-authentication-log"
description: Log sign-ins, failed sign-ins and sign-outs in Laravel Rust with IP and browser, and alert users to new devices. A port of rappasoft/laravel-authentication-log.
order: 3
ports: rappasoft/laravel-authentication-log
portsUrl: https://github.com/rappasoft/laravel-authentication-log
---

`laravel-authentication-log` keeps a history of who signed in to your Laravel Rust application, from where and with which browser. Use it to show users their recent sessions, to warn them by email when their account is used from a device they haven't used before, and to give your support team an audit trail of sign-in attempts.

{{readme}}

## Frequently asked questions

### Why do I call it from my handlers instead of listening for events?

The package doesn't listen for Laravel's authentication events yet, which arrived in Laravel Rust 0.4. You call `AuthenticationLog::login`, `failed` and `logout` from your sign-in and sign-out handlers, once the outcome is known.

### How does it decide that a device is new?

A sign-in counts as a new device when the same user has never signed in successfully with the same IP address and the same browser, whatever its version. A user's first sign-in never sends an email, and failed attempts never make a device known.

### Does it work with PostgreSQL, MySQL and SQLite?

Yes. The package enables Laravel Rust's `database` feature and your application picks the driver. Run `laravel migrate` to create the `authentication_log_entries` table.

### Is storing IP addresses allowed under the GDPR?

IP addresses and user agents are personal data. Tell your users you keep them, schedule `authentication-log:purge` with a retention that fits your needs (it keeps each user's last sign-in, to notice new devices), and call `AuthenticationLog::forget_user` when a user deletes their account.

### Does it stop brute-force attacks?

No. It records attempts but doesn't limit them. Throttle your login route as the Laravel Rust authentication guide shows.
