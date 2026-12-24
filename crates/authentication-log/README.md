# laravel-authentication-log

Log every sign-in, failed sign-in and sign-out of a [Laravel Rust](https://laravel.com/rust) application with its IP address, browser and time, email users when someone signs in to their account from a new device, show them their history, and purge old entries.

A Rust port of [`rappasoft/laravel-authentication-log`](https://github.com/rappasoft/laravel-authentication-log). Community package, not affiliated with Laravel.

```rust
use laravel::auth::Auth;
use laravel::db::col;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use laravel_authentication_log::AuthenticationLog;

pub async fn login(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let Some(user) = auth.validate(&login.email, &login.password).await? else {
        let account = User::query().filter(col("email").eq(&login.email)).first().await?;
        AuthenticationLog::failed(login.request(), account.map(|user| user.id)).await?;

        invalid!(email => "These credentials do not match our records.");
    };

    auth.login(&user).remember(login.remember).await?;
    AuthenticationLog::login(login.request(), user.id).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}
```

## Installation

```shell
cargo add laravel-authentication-log
```

Register the service provider in `src/app.rs`. It adds the settings, the `authentication_log_entries` migration and the `authentication-log:purge` command:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_authentication_log::AuthenticationLogServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(AuthenticationLogServiceProvider);
    })
}
```

Then create the table:

```shell
laravel migrate
```

The package needs the `database` feature of `laravel-rust` and enables it; your application chooses the driver (`database-postgres`, `database-mysql` or `database-sqlite`).

## Recording sign-ins and sign-outs

Laravel Rust 0.2 has no authentication events, so the package can't listen for sign-ins the way the PHP package does. Call it from your handlers instead, after the outcome is known:

| Call | When | Records |
| --- | --- | --- |
| `AuthenticationLog::login(&request, user_id)` | After a successful sign-in | A successful entry, and a `NewDevice` email when the device is new |
| `AuthenticationLog::failed(&request, Some(user_id))` | After a failed sign-in for an existing account | A failed entry, and a `FailedLogin` email when turned on |
| `AuthenticationLog::failed(&request, None)` | After a failed sign-in for an unknown account | A failed entry without a user |
| `AuthenticationLog::logout(&request, user_id)` | After `auth.logout()` | `logout_at` on the user's latest open entry from the same IP address and browser |

Each call takes the request, for its IP address and `User-Agent` header. A login handler that validates a form gets it from `ValidRequest::request()`, as above. A logout handler can take `Request` as its last argument:

```rust
use laravel::auth::Auth;
use laravel::prelude::*;
use laravel_authentication_log::AuthenticationLog;

pub async fn logout(
    auth: Auth<User>,
    user: Authenticated<User>,
    request: Request,
) -> laravel::Result<Redirect> {
    auth.logout().await?;
    // The user is signed out even when the log can't be written.
    if let Err(error) = AuthenticationLog::logout(&request, user.id).await {
        laravel::report(error);
    }

    Ok(Redirect::to("/"))
}
```

A visitor whose "remember me" cookie signs them in again doesn't go through your login handler, so that sign-in is not recorded.

User IDs are `i64`, the type of an `id()` column and of a model's ID. Applications whose users have UUID keys can't use 0.1.

What is stored:

- `ip_address` comes from `request.ip()`. Behind a load balancer or CDN, that's the proxy's address unless you trust it in `src/app.rs` with `middleware.trust_proxies([...])`, as [Trusting proxies](https://laravel.com/rust/docs/middleware#trusting-proxies) explains. Without it, every entry has the proxy's IP address, and a new device is noticed only by its browser.
- `user_agent` is the `User-Agent` header without control characters, cut to 512 characters, or empty when the browser sent none.
- `login_at` and `logout_at` come from `laravel::now()`, in UTC.

## New-device emails

On a successful sign-in, the package looks for an earlier successful sign-in of the same user with the same IP address and the same browser. Versions don't count, so updating the browser or its system isn't a new device. When there is none, it sends the user a `NewDevice` email with the time, IP address and browser. It skips a user's first sign-in, since every device is new then. Failed attempts never make a device known.

The package knows users only by their ID, so tell it where to email them. Register an `AuthenticationLogRecipients` in `src/app.rs`; until you do, no email is sent:

```rust
use laravel::mail::Address;
use laravel_authentication_log::AuthenticationLogRecipients;

// In `configure()`, after `with_providers`:
.with_services(|app| {
    app.instance(AuthenticationLogRecipients::new(|user_id| async move {
        let user = User::find(user_id).await?;

        Ok(user.map(|user| Address::new(user.email).with_name(user.name)))
    }));
})
```

Return `Ok(None)` to skip a user, for example one who turned these emails off.

Emails are queued with `notification::to(..).queue(..)`, so they need a queue worker unless `QUEUE_CONNECTION` is `sync`. If finding the address or queueing the email fails, the error goes to `laravel::report` and the sign-in still succeeds.

The email names the browser and system only when it knows them, as in `Safari on iPhone`. The rest of the user agent is left out: whoever tries to sign in writes it, and could put a message or a link in an email that you send.

Set `AUTHENTICATION_LOG_NOTIFY_FAILED=true` to also email users about failed sign-ins to their account (`FailedLogin`). Anyone who knows a user's email can make sign-ins fail, so a user gets at most one `FailedLogin` email per `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW` minutes (60 by default), however many attempts fail. The package counts this in your application's [cache](https://laravel.com/rust/docs/cache) under `authentication_log:failed:{user_id}` keys. Use a store that all your servers share, such as `database` or `redis`; with the `memory` store each server keeps its own window. When the cache or the send fails, the error is reported and no email is sent; the attempt is still recorded, and the next one tries again.

> [!IMPORTANT]
> Throttle your login route whether or not you turn this on, as [Throttling login attempts](https://laravel.com/rust/docs/authentication#throttling-login-attempts) shows. The window limits emails, not attempts: without throttling, an attacker can still guess passwords and fill `authentication_log_entries` with failed entries.

In tests, `notification::fake()` records them:

```rust
use laravel::mail::Address;
use laravel_authentication_log::{NewDevice, Recipient};

let notifications = notification::fake();
// sign in twice, from two browsers...
notifications.assert_sent_to::<NewDevice>(&Recipient::new(Address::new("taylor@example.com")));
```

## Showing the history

```rust
use laravel_authentication_log::{AuthenticationLog, AuthenticationLogEntry};

pub async fn sessions(user: Authenticated<User>) -> laravel::Result<Json<Vec<AuthenticationLogEntry>>> {
    Ok(Json(AuthenticationLog::for_user(user.id, 20).await?))
}
```

`for_user(user_id, limit)` returns the user's latest entries, newest first, failed attempts included. `last_login_at(user_id)` returns when the user last signed in successfully.

## Purging old entries

`authentication-log:purge` deletes the entries older than `AUTHENTICATION_LOG_PURGE_DAYS` days, except each user's last successful sign-in. Schedule it in your application:

```rust
use laravel::config::Config;
use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule, _config: &Config) {
    schedule.command("authentication-log:purge").daily();
}
```

That last sign-in is kept however old it is, with its IP address and user agent. It is how the package knows that a user who comes back after a year from a new device should be told. If your retention policy doesn't allow it, call `forget_user` for the users who have been inactive for too long.

`AuthenticationLog::forget_user(user_id)` deletes all of one user's entries. Call it when a user deletes their account; the table has no foreign key to your `users` table, so their entries are not deleted with them.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `AUTHENTICATION_LOG_NOTIFY_NEW_DEVICE` | `true` | Email users when they sign in from a new device. |
| `AUTHENTICATION_LOG_NOTIFY_FAILED` | `false` | Email users when a sign-in to their account fails. |
| `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW` | `60` | Minutes after a failed sign-in email during which the same user gets no other. Must be at least 1. |
| `AUTHENTICATION_LOG_PURGE_DAYS` | `365` | How many days `authentication-log:purge` keeps entries, other than each user's last successful sign-in. Must be at least 1. |

To set them in code, add this to `configure()` in `src/app.rs`:

```rust
.with_config(|config, _| {
    config.section_mut::<laravel_authentication_log::AuthenticationLogConfig>().purge_days = 90;
})
```

## Privacy and security

- IP addresses and user agents are personal data under the GDPR and similar laws. Tell your users you keep them, keep them no longer than you need (lower `AUTHENTICATION_LOG_PURGE_DAYS` if a year is more than you need), schedule the purge, which keeps each user's last sign-in, and call `forget_user` when a user asks to be erased.
- The package never writes IP addresses or user agents to the application log, and its own errors don't contain them.
- The emails are plain text and hold the time, the IP address and the names of the browser and system of the attempt, nothing else: no password, token, link or text written by the client.
- `failed` with `None` stores attempts against unknown accounts with no user. They are purged like the rest.
- A new-device email is a signal, not a defense. Your login route must be [throttled](https://laravel.com/rust/docs/authentication#throttling-login-attempts); the package records attempts but doesn't limit them.
- Failed sign-in emails are capped at one per user per `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW` minutes, so failing sign-ins on purpose can't flood a user's inbox or your mail quota.

## Coming from PHP

| `rappasoft/laravel-authentication-log` | `laravel-authentication-log` |
| --- | --- |
| `Login`, `Failed` and `Logout` event listeners | `AuthenticationLog::login`, `failed` and `logout` in your handlers |
| `AuthenticationLoggable` trait on `User` | `AuthenticationLogRecipients` and the `AuthenticationLog::for_user(..)` queries |
| `$user->authentications` | `AuthenticationLog::for_user(user_id, limit)` |
| `$user->lastLoginAt()` | `AuthenticationLog::last_login_at(user_id)` |
| `authentication-log:purge` | `authentication-log:purge` |
| `authentication-log.notifications.new-device.enabled` | `AUTHENTICATION_LOG_NOTIFY_NEW_DEVICE` |
| `authentication-log.notifications.failed-login.enabled` | `AUTHENTICATION_LOG_NOTIFY_FAILED` |
| `authentication-log.purge` | `AUTHENTICATION_LOG_PURGE_DAYS` |

What differs:

- A device is an IP address and a browser. The PHP package also compares the `Accept-Language` and `Accept-Encoding` headers.
- The purge keeps each user's last successful sign-in; the PHP package deletes it too.
- `FailedLogin` emails are limited to one per user and window.

## Limitations

Not in 0.1:

- The PHP package's suspicious activity detection, webhooks, trusted devices, session limits and CSV or JSON export.
- Sign-ins made by a "remember me" cookie, which the application doesn't see.
- Location by IP address (the PHP package uses `torann/geoip`).
- Listening for authentication events, which Laravel Rust 0.2 doesn't have. When a release adds them, the package can listen for them and the calls above become optional.
- Changing the email text or adding channels other than mail. The emails are in English.
- Letting users clear entries from their history (the PHP package's `cleared_by_user`). A later release can add it with a new migration.
- User IDs other than `i64`.

## Compatibility

| `laravel-authentication-log` | Laravel Rust | Rust |
| --- | --- | --- |
| 0.1 | 0.2 | 1.99 or later |

## Testing

```shell
cargo test
```

The tests use an in-memory SQLite database and the notification fake, so they need no services.

## Credits

- [Anthony Rappa](https://github.com/rappasoft), for the original PHP package.
- [Ryan Chandler's package skeleton](https://github.com/ryangjchandler/laravel-rust-package-skeleton), for the embedded-migrations pattern.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
