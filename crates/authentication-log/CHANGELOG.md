# Changelog

## 0.2.0 - 2026-12-24

- Breaking: requires Laravel Rust 0.5. For Laravel Rust 0.2, stay on 0.1.
- Breaking: `AuthenticationLogConfig` is `#[non_exhaustive]`, so a new setting is no longer a breaking change. Change it with `config.section_mut`, as before; a struct literal no longer compiles.
- Breaking: `AuthenticationLogEntry`, `NewDevice` and `FailedLogin` are `#[non_exhaustive]`. Read their fields as before; a struct literal no longer compiles.

## 0.1.1 - 2026-12-24

- Security: `authentication-log:purge` keeps each user's last successful sign-in, however old it is. It deleted it, and the next sign-in from a new device sent no `NewDevice` email. `AuthenticationLog::forget_user` still deletes everything.
- Security: the emails name only browsers and systems they know, such as `Safari on iPhone`. They repeated the `User-Agent` header, where whoever fails a sign-in can write a message or a link.
- Fixed: an update of the browser or its system is no longer a new device, and signing out after one closes the sign-in's entry.
- Fixed: a `FailedLogin` email that can't be sent no longer uses up the window; the next failed sign-in tries again.
- Fixed: docs.rs can build the documentation.
- Fixed: the examples of the documentation compile, and signing out in them works even when the log can't be written.
- Documented: sign-ins made by a "remember me" cookie are not recorded.
- Added the copyright notice of `rappasoft/laravel-authentication-log` to the license.

## 0.1.0 - 2026-12-07

- `AuthenticationLog::login`, `failed` and `logout` record each sign-in, failed sign-in and sign-out with the request's IP address, user agent and time, in an `authentication_log_entries` table (`id`, `user_id`, `ip_address`, `user_agent`, `login_at`, `login_successful`, `logout_at`) created by an embedded migration.
- `NewDevice` email when a user signs in from an IP address and browser they have not used before, skipping their first sign-in. `FailedLogin` email for failed sign-ins, off by default, at most one per user per `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW` minutes.
- `AuthenticationLogRecipients`, which tells the package where to email a user ID.
- `AuthenticationLog::for_user` and `last_login_at` for a user's history, and `forget_user` to erase it.
- `authentication-log:purge` command, which deletes entries older than `AUTHENTICATION_LOG_PURGE_DAYS` days.
- `AUTHENTICATION_LOG_NOTIFY_NEW_DEVICE`, `AUTHENTICATION_LOG_NOTIFY_FAILED`, `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW` and `AUTHENTICATION_LOG_PURGE_DAYS` settings.
