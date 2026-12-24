# Changelog

## 0.2.0 - 2026-12-24

- Breaking: requires Laravel Rust 0.5. For Laravel Rust 0.2, stay on 0.1.
- Breaking: `ShareConfig` is `#[non_exhaustive]`, so a new setting is no longer a breaking change. Change it with `config.section_mut`, as before; a struct literal no longer compiles.
- Breaking: `ShareLink` is `#[non_exhaustive]`. Read its fields as before; a struct literal no longer compiles.
- Breaking: `Network::ALL` is a slice instead of an array of 7, so a new network is no longer a breaking change. Iterate it with `for &network in Network::ALL`.

## 0.1.1 - 2026-12-24

- Fixed: `Share::current_page` leaves out the query string when it makes the URL longer than 2048 bytes. The page answered `500`.
- Added: `twitter`, the name of X in the PHP package, is read as `x` in `SHARE_DEFAULT_NETWORKS`, in `share_links` and when parsing a `Network`.
- Fixed: the email link of `html()` and `share_links` no longer opens an empty tab.
- Fixed: line breaks in the text reach the email's subject as spaces.
- Fixed: the examples of the documentation compile.
- Added the copyright notice of `jorenvanhocht/laravel-share` to the license.

## 0.1.0 - 2026-12-07

- Share links for WhatsApp, Telegram, Facebook, X, LinkedIn, Reddit and email, with every value percent-encoded.
- `Share::page(url, text)` and `Share::current_page(&request, text)`, which accept only absolute `http` and `https` URLs.
- `links()`, a list of `ShareLink { network, url }` to pass as an Inertia prop, and `html()`, escaped `<a>` tags that open in a new tab with `rel="noopener noreferrer"`.
- The `share_links(url, text, networks)` function for MiniJinja views, behind the optional `minijinja` feature.
- The `SHARE_DEFAULT_NETWORKS` setting; an unknown name stops the application from starting.
