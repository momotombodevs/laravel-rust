# Changelog

## 0.1.0 - 2026-12-07

- Event tickets for Apple Wallet and Google Wallet, built with `EventTicketPassBuilder` and stored in `mobile_pass_passes`.
- Signed `.pkpass` files with a detached CMS signature, in pure Rust.
- "Add to Google Wallet" links: the class and ticket are created through the Google Wallet API first, so the signed JWT only names the ticket and stays under 1,800 characters.
- The Apple Wallet web service under `/mobile-pass/v1`, with per-pass authentication tokens, a per-client throttle, and at most `MOBILE_PASS_APPLE_MAX_DEVICES_PER_PASS` devices per pass.
- `update_event` and `update_ticket`, which notify every registered Apple device and update Google Wallet.
- `MOBILE_PASS_*` settings; each wallet is optional.
