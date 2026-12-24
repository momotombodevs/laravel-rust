# laravel-page-speed

Middleware that shrinks the HTML a [Laravel Rust](https://laravel.com/rust) application sends: collapse whitespace, remove comments, elide attributes and quotes, trim URLs, prefetch DNS, and defer JavaScript.

A Rust port of [`renatomarinho/laravel-page-speed`](https://github.com/renatomarinho/laravel-page-speed), built on the [`html5gum`](https://crates.io/crates/html5gum) HTML tokenizer. Community package, not affiliated with Laravel.

```html
<!-- before -->
<!DOCTYPE html>
<html lang="en">
    <head>
        <meta charset="utf-8">
        <!-- Page metadata -->
        <title>Orders</title>
        <link rel="stylesheet" href="/app.css">
    </head>
    ...

<!-- after page_speed -->
<!DOCTYPE html><html lang=en><head><meta charset=utf-8><title>Orders</title><link rel=stylesheet href=/app.css></head>...
```

> [!NOTE]
> The gain is largest for pages rendered from MiniJinja views. In an Inertia application only the first visit returns HTML (the root view), and every later visit returns JSON, which the middleware leave alone, so the benefit is small there. Compression (gzip, Brotli) at your proxy or CDN saves more than minification; the two add up.

## Installation

```shell
cargo add laravel-page-speed
```

Register the service provider to read the `PAGE_SPEED_*` settings, and add the middleware to the `web` group in `src/app.rs`:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_page_speed::{PageSpeedServiceProvider, page_speed};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(PageSpeedServiceProvider);
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(page_speed);
            });
        })
}
```

The provider adds no middleware by itself: each application chooses which ones run, and where. Without the provider, the middleware use the default settings.

### With Inertia

Add `page_speed` **before** the Inertia middleware. The first one added is the outermost, and the Inertia middleware renders the HTML of the first visit on the way out, so a middleware added after it never sees that page:

```rust
.with_middleware(|middleware, _| {
    middleware.web(|web| {
        web.append(page_speed)
            .append(inertia::middleware(HandleInertiaRequests));
    });
})
```

If the application also renders its pages on the server (SSR), leave `collapse_whitespace` out: React and Vue compare the text of the page with the text they would render, and they report a mismatch when the whitespace differs. Add `remove_comments`, `elide_attributes`, `remove_quotes` and `insert_dns_prefetch` instead of `page_speed`.

## Middleware

| Middleware | What it does | PHP class |
| --- | --- | --- |
| `page_speed` | The recommended combination in one pass: the five below marked "yes". | (the list in the PHP README) |
| `collapse_whitespace` (yes) | Collapses runs of whitespace in text to one space, and removes whitespace that can't show: next to block elements such as `<div>` and `<p>`, and between the tags of `<head>`. | `CollapseWhitespace` |
| `remove_comments` (yes) | Removes HTML comments, keeping IE conditional comments and the markers frameworks hydrate from. | `RemoveComments` |
| `elide_attributes` (yes) | Removes default values (`method="get"`, `type="text/javascript"`, `type="text/css"`) and writes boolean attributes as `disabled` instead of `disabled="disabled"`. | `ElideAttributes` |
| `remove_quotes` (yes) | Removes quotes from attribute values that don't need them: `class="card"` becomes `class=card`. | `RemoveQuotes` |
| `insert_dns_prefetch` (yes) | Adds `<link rel=dns-prefetch>` at the top of `<head>`, after the charset, for up to 10 other hosts the page links to or loads from. | `InsertDNSPrefetch` |
| `trim_urls` | On HTTPS pages, writes `https://cdn.example.com/a.js` as `//cdn.example.com/a.js` in links and sources. | `TrimUrls` |
| `defer_javascript` | Adds `defer` to external scripts (`<script src>`). | `DeferJavascript` |

Each one can be used alone, on the whole application, a group, or a route:

```rust
use laravel_page_speed::{collapse_whitespace, defer_javascript, page_speed, remove_comments};

// One route.
route.get("/pricing", pages::pricing).middleware(page_speed);

// A group, with two of them.
route.middleware((collapse_whitespace, remove_comments)).group(|route| {
    route.get("/blog", blog::index);
    route.get("/blog/{post}", blog::show);
});

// The recommended set, plus deferred scripts, for every web page.
.with_middleware(|middleware, _| {
    middleware.web(|web| {
        web.append(page_speed).append(defer_javascript);
    });
})
```

To keep one route out of a group's middleware, use `without_middleware`:

```rust
route.get("/export.html", reports::export).without_middleware::<page_speed>();
```

`trim_urls` and `defer_javascript` are not in `page_speed` because they can change how a page behaves:

- `defer_javascript` makes external scripts run after the page is parsed. An inline script that uses a library loaded by a deferred script runs before the library and fails. Mark that library's tag `data-pagespeed-no-defer`, as in the PHP package. Inline scripts, modules, `async` and already deferred scripts are never changed.
- `trim_urls` only acts on pages served over HTTPS, where `//host` means the same URL, and not on pages with a `<base>` that isn't HTTPS, so it never downgrades a link to HTTP. Canonical and alternate links, `<meta>` tags and `srcset` keep their absolute URLs. If your application runs behind a proxy that terminates TLS, [trust the proxy](https://laravel.com/rust/docs/middleware#trusting-proxies) so the request is seen as HTTPS; otherwise this middleware does nothing.

## Which responses change

Only responses that are all of these:

- status `200`, to a request that isn't `HEAD`;
- `content-type` `text/html`, with no charset or a UTF-8 one;
- not a download (no `content-disposition`, or `inline`), not compressed (no `content-encoding`), not marked `Cache-Control: no-transform`, and not an Inertia response (no `x-inertia` header);
- complete, with a known length up to `PAGE_SPEED_MAX_BYTES`.

Everything else, such as JSON, files, redirects, error pages, streamed responses and server-sent events, is sent byte for byte as it came, without being read into memory. After a change, `content-length` is set to the new length, and an `etag` becomes weak (`W/"..."`), which still answers `304` to a browser that has the page.

Inside a page, these are never changed: the contents of `<pre>`, `<textarea>`, `<script>`, `<style>`, `<title>`, `<noscript>`, `<iframe>`, `<svg>` and `<math>`; IE conditional comments and the markup between `<!--[if !IE]><!-->` and `<!--<![endif]-->`; and the comment markers that React (`<!--$-->`, `<!-- -->`), Vue (`<!--[-->`, `<!---->`, `<!--teleport start-->`), Knockout (`<!-- ko -->`) and Livewire read when they take over server-rendered markup. In practice, only comments with words in them are removed.

`collapse_whitespace` also leaves alone the contents of an element whose own `class` or `style` shows its whitespace: Tailwind's `whitespace-pre`, `whitespace-pre-line`, `whitespace-pre-wrap` and `whitespace-break-spaces`, with any variant, and the same values in `style="white-space: ..."`.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `PAGE_SPEED_ENABLE` | `true` | Whether the middleware change responses. Set it to `false` locally to read the markup your views render. |
| `PAGE_SPEED_MAX_BYTES` | `2097152` (2 MB) | The largest body that is optimized. Larger ones are sent unchanged, without being buffered. |
| `PAGE_SPEED_SKIP` | none | Comma-separated paths whose responses are never changed, such as `admin/*, reports/*/print`. |

`PAGE_SPEED_SKIP` patterns match the whole request path, as Laravel's `$request->is(..)` does: leading and trailing slashes are ignored, `*` matches anything including `/`, and `/` is the home page. So `admin/*` matches `/admin/users/7` but not `/admin`; list `admin, admin/*` for both. The patterns are parsed once, when the application starts, and an entry with spaces, `?` or `#` stops it from starting.

Override any setting in `src/app.rs`:

```rust
use laravel_page_speed::PageSpeedConfig;

Application::configure()
    .with_config(|config, _| {
        let page_speed = config.section_mut::<PageSpeedConfig>();
        page_speed.max_bytes = 512 * 1024;
        page_speed.skip = "admin/*, horizon/*".parse().expect("valid skip patterns");
    })
```

## Security

- Bodies are read into memory only when their exact length is known and within `PAGE_SPEED_MAX_BYTES`, so a large or endless response can't exhaust memory and streaming keeps working.
- If a page can't be optimized safely, it is sent exactly as the handler returned it, never as an error. A warning is logged without the page's content or URL.
- `trim_urls` never turns an HTTPS URL into one a browser could load over HTTP.
- Host names added by `insert_dns_prefetch` are taken only from `http`, `https` and `//` URLs, must be plain DNS names (letters, digits, `-` and `.`), and are never the page's own host, so no markup can be injected through them.

## Limitations

- Pages are rewritten from a tokenizer, not a full DOM, so CSS isn't known. If a stylesheet makes a block element such as `div` or `p` inline, a space next to it may disappear, and if it gives an element `white-space: pre-line` or similar, its line breaks are joined. Exclude such routes with `PAGE_SPEED_SKIP` or `without_middleware`, or leave out `collapse_whitespace`. `li` and `select` are treated as inline for this reason.
- Elided boolean attributes change their value in the DOM (`disabled="disabled"` becomes `disabled=""`), as in the PHP package. A CSS selector such as `[disabled="disabled"]` would stop matching.
- Inline CSS and JavaScript are not minified, and `srcset` URLs are not trimmed.
- A page with a tag that carries more than 100 attributes is sent unoptimized, which keeps the work per page bounded.
- Not in 0.2: the PHP package's `InlineCss` middleware, which moves `style` attributes into a generated stylesheet.
- [`minify-html`](https://crates.io/crates/minify-html) and [`lol_html`](https://crates.io/crates/lol_html) were left out because they depend on MPL-2.0 crates (`lightningcss`, `cssparser`, `selectors`); this package and its dependencies are MIT.

## Coming from PHP

| `renatomarinho/laravel-page-speed` | `laravel-page-speed` |
| --- | --- |
| `\RenatoMarinho\LaravelPageSpeed\Middleware\CollapseWhitespace::class` | `laravel_page_speed::collapse_whitespace` |
| `...\RemoveComments::class` | `laravel_page_speed::remove_comments` |
| `...\ElideAttributes::class` | `laravel_page_speed::elide_attributes` |
| `...\RemoveQuotes::class` | `laravel_page_speed::remove_quotes` |
| `...\TrimUrls::class` | `laravel_page_speed::trim_urls` |
| `...\InsertDNSPrefetch::class` | `laravel_page_speed::insert_dns_prefetch` |
| `...\DeferJavascript::class` | `laravel_page_speed::defer_javascript` |
| `config/laravel-page-speed.php` `enable` | `PAGE_SPEED_ENABLE` |
| `config/laravel-page-speed.php` `skip` | `PAGE_SPEED_SKIP` |

The PHP middleware rewrite the page with regular expressions; this port reads it with a WHATWG-compliant tokenizer and copies every byte it doesn't change, so it doesn't touch text that only looks like markup.

## Compatibility

- Laravel Rust 0.5. Version 0.1 of this package works with Laravel Rust 0.2
- Rust 1.99 or later

## Testing

```shell
cargo test
```

## Credits

- [Renato Marinho](https://github.com/renatomarinho), for the original PHP package.
- [`html5gum`](https://github.com/untitaker/html5gum), which tokenizes the HTML.
- [Ryan Chandler's package skeleton](https://github.com/ryangjchandler/laravel-rust-package-skeleton), which this crate started from.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
