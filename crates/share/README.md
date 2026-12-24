# laravel-share

Share links for [Laravel Rust](https://laravel.com/rust): WhatsApp, Telegram, Facebook, X, LinkedIn, Reddit and email links for a page, as data for an Inertia page or as HTML for a MiniJinja view.

A Rust port of [`jorenvanhocht/laravel-share`](https://github.com/jorenvanhocht/laravel-share). Community package, not affiliated with Laravel.

```rust
use laravel_share::Share;

let links = Share::page("https://venis.app/e/abc123", "Te invito a mi cumpleaños")?
    .whatsapp()
    .telegram()
    .facebook()
    .x()
    .email()
    .links(); // Vec<ShareLink { network, url }>
```

## Installation

```shell
cargo add laravel-share
```

`Share` works on its own. To read the `SHARE_*` settings and add the `share_links` function to your views, register the service provider in `src/app.rs`:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_share::ShareServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(ShareServiceProvider);
    })
}
```

To use the `share_links` function in MiniJinja views, turn on the `minijinja` feature. An application that renders only Inertia pages leaves it off, so MiniJinja isn't compiled in:

```shell
cargo add laravel-share --features minijinja
```

## Links for an Inertia page

`links()` returns one `ShareLink` per network, in the order you added them. Each serializes as `{"network": "whatsapp", "url": "https://wa.me/?text=..."}`, so you can pass the list as a prop and draw the buttons in React:

```rust
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel_share::Share;

pub async fn show(request: Request) -> laravel::Result<Page> {
    let share = Share::current_page(&request, "Te invito a mi cumpleaños")?
        .whatsapp()
        .telegram()
        .email()
        .links();

    Ok(inertia::render("Events/Show", props! { share }))
}
```

```tsx
type ShareLink = { network: 'whatsapp' | 'telegram' | 'facebook' | 'x' | 'linkedin' | 'reddit' | 'email'; url: string };

export default function Show({ share }: { share: ShareLink[] }) {
    return share.map((link) => (
        <a key={link.network} href={link.url} target={link.network === 'email' ? undefined : '_blank'} rel="noopener noreferrer">
            {link.network}
        </a>
    ));
}
```

`Share::current_page` uses the request's full URL, built from the request's `Host` header. Behind a load balancer, [trust it as a proxy](https://laravel.com/rust/docs/middleware#trusting-proxies) so the URL has the scheme and host your visitors use, and only accept your own hosts, so a forged `Host` can't put another domain in the links. The query string is included, unless it makes the URL longer than 2048 bytes. Don't share a page whose query string holds a token or signature: it ends up in the shared link. Use `Share::page` with a clean URL instead.

Add networks one by one, or several at once with `.networks(..)`, for example the configured defaults:

```rust
use laravel_share::{Network, Share, ShareConfig};

let config = laravel::config().section::<ShareConfig>().clone();
let share = Share::page(url, text)?
    .networks(config.default_networks.iter())
    .network(Network::LinkedIn);
```

## HTML for a view

`html()` returns the `<a>` tags as `laravel::view::Html`, one per line, without icons or a CSS framework:

```html
<a href="https://wa.me/?text=..." class="share-link" data-network="whatsapp" target="_blank" rel="noopener noreferrer">WhatsApp</a>
```

Change the class with `.class("btn btn-sm")`, and style one network with `[data-network="whatsapp"]`. Pass the markup to a view with `with_html`:

```rust
let buttons = Share::page(url, text)?.whatsapp().x().class("btn").html();

Ok(view("events.show", data! { event }).with_html("share_buttons", buttons))
```

In a MiniJinja view, the provider adds `share_links(url, text, networks)`. Without `networks`, it uses `SHARE_DEFAULT_NETWORKS`:

```html
{{ share_links(event_url, "Te invito a mi cumpleaños") }}
{{ share_links(event_url, "Te invito a mi cumpleaños", ["whatsapp", "x"]) }}
```

An invalid URL or an unknown network name makes the render fail with an error that names the problem, so the page responds with `500` instead of showing broken links.

## Networks

| Network | Name | Link | Text |
| --- | --- | --- | --- |
| WhatsApp | `whatsapp` | `https://wa.me/?text=<text> <url>` | Sent with the URL as one message |
| Telegram | `telegram` | `https://t.me/share/url?url=<url>&text=<text>` | Message |
| Facebook | `facebook` | `https://www.facebook.com/sharer/sharer.php?u=<url>` | Not used |
| X | `x` | `https://x.com/intent/tweet?url=<url>&text=<text>` | Post text |
| LinkedIn | `linkedin` | `https://www.linkedin.com/sharing/share-offsite/?url=<url>` | Not used |
| Reddit | `reddit` | `https://www.reddit.com/submit?url=<url>&title=<text>` | Post title |
| Email | `email` | `mailto:?subject=<text>&body=<url>` | Subject, on one line |

Every value is percent-encoded as a URL component (spaces as `%20`, so mail clients read them too). An empty text is left out of the link. Names are read ignoring case, and `twitter`, X's name in the PHP package, is read as `x`.

The formats were checked on 2026-12-07:

- WhatsApp, Telegram and X match their public docs ([WhatsApp click to chat](https://faq.whatsapp.com/5913398998672934), [Telegram share links](https://core.telegram.org/widgets/share), [X web intent](https://docs.x.com/x-for-websites/post-button/guides/web-intent)). X documents `x.com/intent/tweet`, not `intent/post`.
- Facebook documents only its Share Dialog, which needs an app id. `sharer.php` takes no app id and is the link most sites use, but Facebook doesn't document it.
- LinkedIn's `share-offsite` link and Reddit's `submit` link are widely used but have no current official docs. Both take only what the table shows; LinkedIn reads the title and image from the page's Open Graph tags.

## Coming from PHP

| `jorenvanhocht/laravel-share` | `laravel-share` |
| --- | --- |
| `Share::page($url, $title)` | `Share::page(url, text)?` |
| `Share::currentPage($title)` | `Share::current_page(&request, text)?` |
| `->facebook()->twitter()->linkedin()` | `.facebook().x().linkedin()` |
| `->whatsapp()->telegram()->reddit()` | `.whatsapp().telegram().reddit()` |
| `->getRawLinks()` | `.links()` |
| Rendering the chain in Blade | `.html()`, or `share_links(..)` in a view |
| `config/laravel-share.php` with Font Awesome icons | `SHARE_DEFAULT_NETWORKS`; no icons |

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `SHARE_DEFAULT_NETWORKS` | `whatsapp,telegram,facebook,x,email` | The comma-separated networks `share_links` uses when a view names none. |

An unknown name stops the application from starting, with a message that names it. Read the setting with `laravel::config().section::<ShareConfig>()`, or override it in `src/app.rs`:

```rust
Application::configure()
    .with_config(|config, _| {
        config.section_mut::<laravel_share::ShareConfig>().default_networks =
            "whatsapp,email".parse().expect("known networks");
    })
```

## Security

- **Only web pages.** `Share::page` accepts only absolute `http` and `https` URLs. A `javascript:`, `data:` or relative URL is an error (`ShareError::UnsupportedScheme` or `ShareError::InvalidUrl`), never an `href`. A URL with a user name or password is rejected too, because sharing would publish it.
- **Encoded and escaped.** The page URL and the text are percent-encoded inside each link, and `html()` HTML-escapes every attribute and label, so text such as `<script>` never reaches the page as markup.
- **New tabs without access back.** Links from `html()` and `share_links` carry `target="_blank" rel="noopener noreferrer"`. The email link has neither, because it opens the mail app.
- **Bounded input.** The page URL may have up to 2048 bytes and the text up to 1024 (`Share::MAX_URL_LENGTH`, `Share::MAX_TEXT_LENGTH`).
- **Quiet errors.** `ShareError` messages never repeat the URL or the text, which may hold personal data or tokens. A `ShareError` converts into `laravel::Error` with `?` and responds with `500`.

## Limitations

Not in 0.2: icons, Pinterest and other networks the PHP package had, per-link `id` or `title` attributes, and a `class` argument for `share_links`. For your own markup, build it from `links()`.

## Compatibility

laravel-rust 0.5 and Rust 1.99 or newer. Version 0.1 of this package works with laravel-rust 0.2.

## Testing

```shell
cargo test
```

## Credits

- [Joren Van Hocht](https://github.com/jorenvanhocht), for the original PHP package and its API.
- [`url`](https://crates.io/crates/url) and [`percent-encoding`](https://crates.io/crates/percent-encoding), which parse and encode the URLs.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
