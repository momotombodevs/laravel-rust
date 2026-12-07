# Changelog

## 0.1.0 - 2026-12-07

- `AuthenticationLog::login`, `failed` and `logout` record each sign-in, failed sign-in and sign-out with the request's IP address, user agent and time, in an `authentication_log_entries` table (`id`, `user_id`, `ip_address`, `user_agent`, `login_at`, `login_successful`, `logout_at`) created by an embedded migration.
- `NewDevice` email when a user signs in from an IP address and browser they have not used before, skipping their first sign-in. `FailedLogin` email for failed sign-ins, off by default, at most one per user per `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW` minutes.
- `AuthenticationLogRecipients`, which tells the package where to email a user ID.
- `AuthenticationLog::for_user` and `last_login_at` for a user's history, and `forget_user` to erase it.
- `authentication-log:purge` command, which deletes entries older than `AUTHENTICATION_LOG_PURGE_DAYS` days.
- `AUTHENTICATION_LOG_NOTIFY_NEW_DEVICE`, `AUTHENTICATION_LOG_NOTIFY_FAILED`, `AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW` and `AUTHENTICATION_LOG_PURGE_DAYS` settings.
