# laravel-mobile-pass

Apple Wallet and Google Wallet event tickets for [Laravel Rust](https://laravel.com/rust). Build a ticket once, deliver it as a signed `.pkpass` download and as an "Add to Google Wallet" link, store it, and push changes to every issued ticket in both wallets. Change an event's time and every guest's ticket updates itself.

A Rust port of [`spatie/laravel-mobile-pass`](https://github.com/spatie/laravel-mobile-pass) (version 1.12.1). It signs passes in pure Rust with the [RustCrypto](https://github.com/RustCrypto) crates, with no OpenSSL. Community package, not affiliated with Laravel.

```rust
use laravel::http::Download;
use laravel::prelude::*;
use laravel_mobile_pass::{EventTicketPassBuilder, MobilePass};

pub async fn issue(Params(guest): Params<u64>) -> laravel::Result<Download> {
    let pass = EventTicketPassBuilder::new("concert-2026-12-20")
        .event_name("Lakeside Concert")
        .event_start_date("2026-12-20T19:00:00-06:00[America/Managua]".parse()?)
        .venue_name("Teatro Rubén Darío")
        .attendee_name("Ana López")
        .barcode(format!("TICKET-{guest}"))
        .save()
        .await?;

    pass.download().await
}
```

## Installation

```shell
cargo add laravel-mobile-pass
```

Register the service provider in `src/app.rs`. It adds the `MOBILE_PASS_*` settings, the Apple Wallet web service routes, and two migrations:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_mobile_pass::MobilePassServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(MobilePassServiceProvider);
    })
}
```

Then run `laravel migrate` to create the `mobile_pass_passes` and `mobile_pass_apple_registrations` tables.

The package stores tickets through your application's database connection. It works with PostgreSQL, MySQL and SQLite, using the driver your application already enables in its own `laravel-rust` dependency, so there is no driver to choose here.

## Issuing tickets

`EventTicketPassBuilder` checks every value and saves the ticket in `mobile_pass_passes` with a random serial number and a random Wallet authentication token. One row serves both wallets.

```rust
use laravel_mobile_pass::{EventTicketPassBuilder, Labels, Rgb};

let pass = EventTicketPassBuilder::new("concert-2026-12-20")
    .event_name("Lakeside Concert")
    .event_start_date(start)
    .event_end_date(end)
    .venue_name("Teatro Rubén Darío")
    .venue_address("Managua, Nicaragua")
    .attendee_name(&guest.name)
    .barcode(&guest.ticket_code)
    .background_color("#1d4ed8".parse::<Rgb>()?)
    .labels(Labels::spanish())
    .save()
    .await?;
```

The event ID groups the tickets of one event so you can update them together. It holds 1 to 64 ASCII letters, digits, `.`, `_` or `-`. Pass `.serial_number(..)` to use your own serial number instead of a random one.

## Delivering tickets

On an iPhone, `download()` opens the pass in Wallet. `google_wallet_url()` returns the signed `https://pay.google.com/gp/v/save/{jwt}` link for the "Add to Google Wallet" button. It first creates the event's class and the guest's ticket through the Google Wallet API, or updates them when they exist, so the JWT only names the ticket and stays under the 1,800 characters Google supports. Calling it again is safe. A link that would still be longer, for example with many `MOBILE_PASS_GOOGLE_ORIGINS`, returns `MobilePassError::Google` instead of a link that breaks:

```rust
use laravel::http::{Download, Redirect};
use laravel::prelude::*;
use laravel_mobile_pass::MobilePass;

pub async fn apple(Params(serial): Params<String>) -> laravel::Result<Download> {
    let pass = MobilePass::find_by_serial_number(&serial).await?.or_abort(404)?;
    pass.download().await
}

pub async fn google(Params(serial): Params<String>) -> laravel::Result<Redirect> {
    let pass = MobilePass::find_by_serial_number(&serial).await?.or_abort(404)?;
    Ok(Redirect::to(pass.google_wallet_url().await?))
}
```

Authorize these routes the way you authorize the rest of your guest's data: anyone holding a ticket's link can add the ticket to their wallet. `generate()` returns the `.pkpass` bytes, for example to attach the ticket to an email.

## Updating tickets

`update_event` changes the event of every ticket with that event ID. It then sends an update notification to every Apple device that registered one of the tickets, and updates the event in Google Wallet, which shows the change on every saved ticket:

```rust
use laravel_mobile_pass::MobilePass;

let report = MobilePass::update_event("concert-2026-12-20", |event| {
    event.start_date = new_start.clone();
})
.await?;

if !report.is_complete() {
    tracing::warn!(?report.google, failed = report.apple_failed, "some wallets missed the update");
}
```

`update_ticket` changes one guest's ticket, such as the name or ticket code. It changes the stored ticket, not the copy your model was loaded with, and it can't change the event:

```rust
pass.update_ticket(|ticket| ticket.attendee_name = "Ana María López".into()).await?;
```

The `UpdateReport` counts the Apple devices that were notified, that could not be reached, and that no longer have the pass. The registrations of devices that no longer have the pass are deleted, as are those whose push token APNs rejects as `BadDeviceToken` or `DeviceTokenNotForTopic`. A device that could not be reached still gets the new version the next time Wallet refreshes the pass. In Google Wallet, `update_event` updates the event's class and `update_ticket` the guest's ticket, creating them if no link was generated yet. The background color belongs to the class, so `update_ticket` changes it only in Apple Wallet. Removing the end date with `update_event` also removes it in Google Wallet. Google requires an address, so a venue without one is sent with its name as the address. `GoogleUpdate::Failed` holds the error, with the reason Google gives, when Google refuses the change or can't be reached.

The change is saved before any wallet is told. If Apple Wallet isn't configured where the update runs, such as in a queue worker without the certificate, every registered device counts in `apple_failed` and the reason is logged as a warning.

Notifications go out 16 at a time while `update_event` runs. For an event with thousands of registered devices, call it from a queued job.

## The Apple Wallet web service

Apple Wallet asks your application for new versions of a pass. The provider registers Apple's endpoints under `/mobile-pass`, outside the `web` and `api` middleware groups, with request bodies limited to 16 KB and each client throttled to `MOBILE_PASS_THROTTLE_PER_MINUTE` requests a minute (keyed by IP address, as resolved by your trusted proxies):

| Method | Path | Answers |
| --- | --- | --- |
| `POST` | `/mobile-pass/v1/devices/{device}/registrations/{passType}/{serial}` | `201` registered, `200` already registered |
| `DELETE` | `/mobile-pass/v1/devices/{device}/registrations/{passType}/{serial}` | `200` |
| `GET` | `/mobile-pass/v1/devices/{device}/registrations/{passType}?passesUpdatedSince={tag}` | `200` with the changed serial numbers, `204` when none |
| `GET` | `/mobile-pass/v1/passes/{passType}/{serial}` | `200` with the pass, `304` when unchanged |
| `POST` | `/mobile-pass/v1/log` | `200`, and writes each message as a warning |

Passes carry this web service only when its URL is `https://`, because Wallet refuses plain HTTP. Without it, Apple passes are issued without updates.

## Coming from PHP

| `spatie/laravel-mobile-pass` | `laravel-mobile-pass` |
| --- | --- |
| `EventTicketPassBuilder::make()` | `EventTicketPassBuilder::new(event_id)` |
| `->setEventName()`, `->setVenueName()`, `->setAttendeeName()` | `.event_name()`, `.venue_name()`, `.attendee_name()` |
| `->setEventStartDate()` | `.event_start_date()` |
| `->setBarcode(BarcodeType::QR, $message, $altText)` | `.barcode(message)` or `.barcode_with_text(message, text)` |
| `->setBackgroundColor('#1d4ed8')` | `.background_color("#1d4ed8".parse()?)` |
| `->save()` | `.save().await?` |
| `$mobilePass->download()` | `pass.download().await?` |
| `$mobilePass->generate()` | `pass.generate().await?` |
| `$mobilePass->addToWalletUrl()` (Google) | `pass.google_wallet_url().await?` |
| `$mobilePass->updateField(...)` | `pass.update_ticket(\|ticket\| ..)` or `MobilePass::update_event(id, \|event\| ..)` |
| `MobilePass` model | `MobilePass` model, table `mobile_pass_passes` |
| `AppleMobilePassRegistration` model | `AppleMobilePassRegistration` model, table `mobile_pass_apple_registrations` |
| `/passkit/v1/...` routes | `/mobile-pass/v1/...` routes |

What the PHP package has and this one doesn't is under [Limitations](#limitations).

## Configuration

Each wallet is optional. A wallet without its settings stays off: the application boots, and using that wallet returns `MobilePassError::NotConfigured`, naming the variables to set.

| Variable | Default | Description |
| --- | --- | --- |
| `MOBILE_PASS_ORGANIZATION_NAME` | `APP_NAME` | Shown on Apple passes, and as the Google issuer name. |
| `MOBILE_PASS_APPLE_TEAM_ID` | none | Your Apple Developer team ID, such as `A1B2C3D4E5`. |
| `MOBILE_PASS_APPLE_PASS_TYPE_ID` | none | The Pass Type ID, such as `pass.com.example.tickets`. |
| `MOBILE_PASS_APPLE_CERTIFICATE` | none | The Pass Type ID certificate with its private key, as a `.p12`: a path, or the file in base64. It must be the certificate of `MOBILE_PASS_APPLE_PASS_TYPE_ID`. Once it expires, no pass is signed until you renew it. |
| `MOBILE_PASS_APPLE_CERTIFICATE_PASSWORD` | empty | The `.p12` password. |
| `MOBILE_PASS_APPLE_WWDR_CERTIFICATE` | none | [Apple's WWDR intermediate certificate](https://www.apple.com/certificateauthority/) (G4): a path, PEM text, or the DER file in base64. |
| `MOBILE_PASS_APPLE_WEB_SERVICE_URL` | `APP_URL` | The `https://` base URL Wallet calls for updates. |
| `MOBILE_PASS_APPLE_MAX_DEVICES_PER_PASS` | `10` | How many devices may register for one pass's updates. A new registration past the limit replaces the oldest one. |
| `MOBILE_PASS_THROTTLE_PER_MINUTE` | `120` | Requests per minute each client may send to the `/mobile-pass` routes. `0` removes the limit, for applications that throttle these routes themselves. |
| `MOBILE_PASS_APPLE_IMAGES` | none | A directory with `icon.png`, `logo.png`, `strip.png`, `thumbnail.png` and `background.png`, each optionally with `@2x` and `@3x` versions. Without it, passes use a plain icon. |
| `MOBILE_PASS_GOOGLE_ISSUER_ID` | none | Your issuer ID from the Google Pay & Wallet Console. |
| `MOBILE_PASS_GOOGLE_SERVICE_ACCOUNT` | none | The service account key: a path to the JSON file, the JSON itself, or the JSON in base64. |
| `MOBILE_PASS_GOOGLE_ORIGINS` | `APP_URL` | Comma-separated origins allowed to show the "Add to Google Wallet" button. |

Credential files are read once, when a wallet is first used, and may be at most 1 MB. Override any setting in `src/app.rs`:

```rust
Application::configure()
    .with_config(|config, _| {
        config.section_mut::<laravel_mobile_pass::MobilePassConfig>().organization_name =
            Some("Teatro Rubén Darío".into());
    })
```

## Security

- Every pass has its own authentication token: 32 bytes from the operating system's random number generator, stored encrypted with `APP_KEY` and compared in constant time. The web service answers `401` to a missing or wrong `Authorization: ApplePass <token>`, an unknown serial number, and a foreign pass type alike, so it never reveals which serial numbers exist.
- Path parameters are checked before any query: device IDs are 1 to 128 letters and digits, serial numbers 1 to 64 letters, digits, `.`, `_` or `-`, and push tokens up to 200 hex digits.
- Apple sends no credentials when it lists a device's updated passes, so that endpoint answers anyone who knows a device's library identifier, a random value Wallet generates. It returns serial numbers only.
- Certificates, keys, passwords, authentication tokens and push tokens never appear in this package's logs or error messages. Push tokens are kept out of serialized models. Laravel's HTTP client logs the URL of every request at the `debug` level, and APNs takes the push token in the URL, so don't enable `laravel::http::client=debug` in production.
- Image files are only read by their fixed names, so nothing a guest controls becomes a path.
- A ticket holder has the pass's token, so they could register devices with made-up push tokens to slow every update. Each pass keeps at most `MOBILE_PASS_APPLE_MAX_DEVICES_PER_PASS` registrations (the oldest is replaced, so a guest re-adding the pass still works), and push tokens APNs rejects as invalid are deleted on the next update. Apple's web service specification sets no limit of its own.
- The `/mobile-pass` routes are throttled per client, including the unauthenticated log endpoint. Set `MOBILE_PASS_THROTTLE_PER_MINUTE=0` only if your application throttles them another way.

## Limitations

Version 0.2 covers event tickets. These are not included:

- Boarding passes, coupons, store cards and generic passes, in either wallet.
- Localized `.lproj` folders in Apple passes; the labels are written in one language, set with `Labels`.
- Per-pass images, locations, beacons, NFC, expiration and voiding.
- Google Wallet messages (notifications with text) and the Google callback for saves and deletions.
- Notifications are sent while `update_event` runs, not through the queue.

Apple passes are signed with SHA-256, as current Wallet accepts and the PHP package does. Apple's documentation doesn't state the digest.

The signature is built with the pre-release [`cms`](https://crates.io/crates/cms) `0.3.0-rc.2`, the only `cms` release that works with `rsa` 0.10, which fixes the Marvin timing attack. The requirement is `^0.3.0-rc.2`, so Cargo also accepts `cms` 0.3.0 once it is stable; the requirement then moves to `0.3`.

## Manual verification before release

The tests use certificates and keys they generate, and fake Apple's and Google's servers. Before publishing a release, test with real credentials:

1. Open a `.pkpass` from `download()` in Safari on an iPhone and add it to Wallet. Check the event name, date, venue, guest name and QR code.
2. With the web service on a public `https://` URL, run `update_event` with a new start time. The iPhone should show the change notification, and the pass should show the new time.
3. Remove the pass from Wallet, run `update_event` again, and check that the registration is gone.
4. Open the `google_wallet_url()` link on an Android phone, save the ticket, and check the same fields.
5. Run `update_event` again and check that the saved Google ticket shows the change.

## API versions

Written against these, as read on 2026-12-07:

- Apple [Wallet Passes](https://developer.apple.com/documentation/walletpasses) (pass.json keys, the package format, and the web service endpoints) and the [Wallet Developer Guide](https://developer.apple.com/library/archive/documentation/UserExperience/Conceptual/PassKit_PG/).
- Apple [Push Notifications over HTTP/2](https://developer.apple.com/documentation/usernotifications/sending-notification-requests-to-apns), at `api.push.apple.com/3/device`, with certificate authentication.
- [Google Wallet REST API](https://developers.google.com/wallet/reference/rest) v1 (`eventTicketClass` and `eventTicketObject`), and the [Add to Google Wallet JWT](https://developers.google.com/wallet/reference/rest/v1/jwt).

## Compatibility

Laravel Rust 0.5 and Rust 1.99 or later. Version 0.1 of this package works with Laravel Rust 0.2.

## Testing

```shell
cargo test
```

## Credits

- [Spatie](https://github.com/spatie), for the original PHP package and its names.
- [RustCrypto](https://github.com/RustCrypto) for `cms`, `x509-cert` and `rsa`, [`p12-keystore`](https://crates.io/crates/p12-keystore), [`jsonwebtoken`](https://crates.io/crates/jsonwebtoken) and [`zip`](https://crates.io/crates/zip).

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
