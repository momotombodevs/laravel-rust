---
title: Apple Wallet and Google Wallet passes with laravel-mobile-pass
description: Issue Apple Wallet and Google Wallet tickets from Laravel Rust and push updates to every saved pass. Signed in pure Rust. A port of spatie/laravel-mobile-pass.
order: 8
ports: spatie/laravel-mobile-pass
portsUrl: https://github.com/spatie/laravel-mobile-pass
---

`laravel-mobile-pass` turns a ticket in your Laravel Rust application into a pass your guests keep in Apple Wallet or Google Wallet. Use it for concerts, conferences, classes or any event with an entry code: you build the ticket once, offer a `.pkpass` download and an "Add to Google Wallet" link, and when the event changes, every saved ticket updates on its own.

{{readme}}

## Frequently asked questions

### Does it need OpenSSL to sign Apple passes?

No. Passes are signed in pure Rust with the RustCrypto crates. You provide your Pass Type ID certificate as a `.p12` file and Apple's WWDR certificate.

### Can I use only Apple Wallet or only Google Wallet?

Yes. Each wallet is optional. A wallet without its settings stays off, and using it returns `MobilePassError::NotConfigured` with the variables you need to set.

### How do saved tickets get updated?

`MobilePass::update_event` changes every ticket of an event, notifies the Apple devices that saved one, and updates the event in Google Wallet. `update_ticket` changes a single guest's ticket. Apple updates need the web service on a public `https://` URL.

### Which pass types are supported?

Version 0.1 covers event tickets. Boarding passes, coupons, store cards and generic passes are not included yet.

### Which databases does it work with?

PostgreSQL, MySQL and SQLite, through the driver your application already uses. `laravel migrate` creates the `mobile_pass_passes` and `mobile_pass_apple_registrations` tables.
