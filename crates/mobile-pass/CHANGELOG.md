# Changelog

## 0.2.0 - 2026-12-24

- Breaking: requires Laravel Rust 0.5. For Laravel Rust 0.2, stay on 0.1.
- Breaking: `MobilePassConfig` is `#[non_exhaustive]`, so a new setting is no longer a breaking change. Change it with `config.section_mut`, as before; a struct literal no longer compiles.
- Breaking: `Labels::date_changed` and `Labels::venue_changed` must contain `%@`, where Wallet puts the new value, as Apple requires. Tickets already stored without it still accept other changes.

## 0.1.1 - 2026-12-24

- Fixed: a route handler or a job can call `update_event` and `update_ticket`. Their futures weren't `Send`, so an application that did it didn't compile.
- Fixed: the migrations run on MySQL. The name of an index was longer than MySQL allows. Databases that already ran them keep the old name, and nothing else changes for them.
- Fixed: `update_ticket` and `google_wallet_url` undid an event change when the model was loaded before it, in the database and, for every guest, in Google Wallet. Both now read the stored ticket, and `update_event` and `update_ticket` lock the tickets they change.
- Fixed: `update_ticket` no longer changes the event's class in Google Wallet, which every ticket shares. The class holds the background color, so a color set with `update_ticket` changes only the Apple pass.
- Fixed: `update_event` and `update_ticket` returned an error, with the change already saved, when Apple Wallet wasn't configured and a device was registered. The devices now count in `apple_failed`, and the reason is logged.
- Fixed: the 16 KB body limit of the web service routes also applies to multipart bodies.
- Fixed: errors from Google Wallet include the reason Google gives.
- Fixed: the start date of an Apple pass shows in the time zone of the event. It showed in the time zone of the phone.
- Fixed: an expired certificate, or the certificate of another pass type, is an error that says so. The pass was signed anyway, and Wallet refused it.
- Fixed: a venue without an address is sent to Google Wallet with its name as the address, because Google requires one.
- Fixed: `update_event` removes from Google Wallet an end date that was removed.
- Fixed: simultaneous `update_ticket` and `update_event` calls on SQLite wait for each other. They could fail with "database is locked".
- Changed: passes are signed outside the application's async threads.
- Fixed: docs.rs can build the documentation.
- Documented: Laravel's HTTP client logs push tokens when `laravel::http::client=debug` is enabled.
- Added the copyright notice of `spatie/laravel-mobile-pass` to the license.

## 0.1.0 - 2026-12-07

- Event tickets for Apple Wallet and Google Wallet, built with `EventTicketPassBuilder` and stored in `mobile_pass_passes`.
- Signed `.pkpass` files with a detached CMS signature, in pure Rust.
- "Add to Google Wallet" links: the class and ticket are created through the Google Wallet API first, so the signed JWT only names the ticket and stays under 1,800 characters.
- The Apple Wallet web service under `/mobile-pass/v1`, with per-pass authentication tokens, a per-client throttle, and at most `MOBILE_PASS_APPLE_MAX_DEVICES_PER_PASS` devices per pass.
- `update_event` and `update_ticket`, which notify every registered Apple device and update Google Wallet.
- `MOBILE_PASS_*` settings; each wallet is optional.
