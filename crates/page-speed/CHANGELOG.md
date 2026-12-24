# Changelog

## 0.2.0 - 2026-12-24

- Breaking: requires Laravel Rust 0.5. For Laravel Rust 0.2, stay on 0.1.
- Breaking: `PageSpeedConfig` is `#[non_exhaustive]`, so a new setting is no longer a breaking change. Change it with `config.section_mut`, as before; a struct literal no longer compiles.

## 0.1.1 - 2026-12-24

- Fixed: `remove_comments` keeps the comments that mark Vue's teleports (`<!--teleport start-->`), which Vue reads when it takes over server-rendered markup.
- Fixed: `collapse_whitespace` leaves alone elements that show their whitespace: Tailwind's `whitespace-pre*` and `whitespace-break-spaces` classes, and `white-space` in a `style` attribute. It joined their lines.
- Fixed: `collapse_whitespace` no longer drops the space between inline elements in pages that leave out `</head>`.
- Fixed: `trim_urls` does nothing on a page with a `<base>` that isn't HTTPS, where `//host` meant `http://host`.
- Fixed: responses with `Content-Disposition: attachment` are sent as they are.
- Fixed: `insert_dns_prefetch` adds its links after the `<meta>` with the page's charset. Before it, they could push the charset out of the first 1024 bytes, where browsers look for it.
- Fixed: the `ETag` of a changed page becomes weak, because the bytes are no longer the ones it named.
- Documented: with Inertia, the middleware go before the Inertia middleware. After it, as the README showed, they didn't change any page.
- Added the copyright notice of `renatomarinho/laravel-page-speed` to the license.

## 0.1.0 - 2026-12-07

- `collapse_whitespace`, `remove_comments`, `elide_attributes`, `remove_quotes`, `trim_urls`, `insert_dns_prefetch` and `defer_javascript` middleware, and `page_speed` for the recommended combination in one pass.
- Only complete UTF-8 `text/html` responses with status 200, up to `PAGE_SPEED_MAX_BYTES`, are changed; streamed, compressed, `no-transform` and Inertia responses pass through untouched, and `content-length` follows the new body.
- `<pre>`, `<textarea>`, `<script>`, `<style>`, `<svg>`, IE conditional comments and framework hydration markers are kept as they are.
- `PAGE_SPEED_ENABLE`, `PAGE_SPEED_MAX_BYTES` and `PAGE_SPEED_SKIP` settings.
