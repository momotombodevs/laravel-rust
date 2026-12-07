# Changelog

## 0.1.0 - 2026-12-07

- Share links for WhatsApp, Telegram, Facebook, X, LinkedIn, Reddit and email, with every value percent-encoded.
- `Share::page(url, text)` and `Share::current_page(&request, text)`, which accept only absolute `http` and `https` URLs.
- `links()`, a list of `ShareLink { network, url }` to pass as an Inertia prop, and `html()`, escaped `<a>` tags that open in a new tab with `rel="noopener noreferrer"`.
- The `share_links(url, text, networks)` function for MiniJinja views, behind the optional `minijinja` feature.
- The `SHARE_DEFAULT_NETWORKS` setting; an unknown name stops the application from starting.
