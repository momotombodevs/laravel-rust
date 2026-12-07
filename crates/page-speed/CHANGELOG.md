# Changelog

## 0.1.0 - 2026-12-07

- `collapse_whitespace`, `remove_comments`, `elide_attributes`, `remove_quotes`, `trim_urls`, `insert_dns_prefetch` and `defer_javascript` middleware, and `page_speed` for the recommended combination in one pass.
- Only complete UTF-8 `text/html` responses with status 200, up to `PAGE_SPEED_MAX_BYTES`, are changed; streamed, compressed, `no-transform` and Inertia responses pass through untouched, and `content-length` follows the new body.
- `<pre>`, `<textarea>`, `<script>`, `<style>`, `<svg>`, IE conditional comments and framework hydration markers are kept as they are.
- `PAGE_SPEED_ENABLE`, `PAGE_SPEED_MAX_BYTES` and `PAGE_SPEED_SKIP` settings.
