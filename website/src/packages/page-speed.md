---
title: "Minify HTML in Laravel Rust: laravel-page-speed"
description: Middleware that minifies the HTML your Laravel Rust app sends, adds DNS prefetch and defers scripts. A port of renatomarinho/laravel-page-speed.
order: 4
ports: renatomarinho/laravel-page-speed
portsUrl: https://github.com/renatomarinho/laravel-page-speed
---

`laravel-page-speed` makes the HTML pages of a Laravel Rust application smaller before they leave the server. Use it on sites rendered from views, such as marketing pages, blogs and stores, where fewer bytes mean a faster first paint and better Core Web Vitals. Each optimization is its own middleware, so you choose which ones run and on which routes.

{{readme}}

## Frequently asked questions

### Does it help an Inertia or React application?

A little, if you add it before the Inertia middleware. Only the first visit to an Inertia application returns HTML; every later visit returns JSON, which the middleware leave alone. The gain is largest on pages rendered from MiniJinja views.

### Should I still enable gzip or Brotli?

Yes. Compression at your proxy or CDN saves more than minification, and the two add up.

### Can it break my pages?

The recommended `page_speed` set is conservative, and it never touches `<pre>`, `<textarea>`, `<script>`, `<style>` or framework hydration markers. Two cases can still change a page. `collapse_whitespace` can drop a space next to a block element that your CSS makes inline, or join the lines of an element that your CSS gives `white-space: pre-line`. Elided boolean attributes stop matching selectors such as `[disabled="disabled"]`. Exclude such routes with `PAGE_SPEED_SKIP`. `defer_javascript` and `trim_urls` can change behavior, so they are opt-in.

### How do I exclude a route?

List its path in `PAGE_SPEED_SKIP`, for example `admin/*, reports/*/print`, or call `without_middleware::<page_speed>()` on the route.

### Does it minify inline CSS and JavaScript?

No. Inline CSS and JavaScript are left as they are.
