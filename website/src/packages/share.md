---
title: "Social share links in Laravel Rust: laravel-share"
description: Build WhatsApp, Telegram, Facebook, X, LinkedIn, Reddit and email share links in Laravel Rust, as Inertia props or HTML. A port of jorenvanhocht/laravel-share.
order: 2
ports: jorenvanhocht/laravel-share
portsUrl: https://github.com/jorenvanhocht/laravel-share
---

`laravel-share` builds the "share on" links for a page of your Laravel Rust application. Use it on event invitations, articles, products or any page your users send to friends: you get correct, encoded links for each network, either as data to render buttons in React through Inertia or as ready HTML for a MiniJinja view.

{{readme}}

## Frequently asked questions

### Does it add icons or CSS?

No. You get plain links, as data or as `<a>` tags with a class and a `data-network` attribute, so the buttons match your own design.

### How do I pass share links to a React page with Inertia?

Call `.links()` and pass the list as a prop. Each link serializes as `{"network": "whatsapp", "url": "..."}`, ready to map to buttons.

### Can I share the current page's URL?

Yes, with `Share::current_page(&request, text)`. Behind a load balancer, trust it as a proxy so the URL has your public scheme and host, and don't share pages whose query string holds a token.

### Is it safe to put user-written text in a share link?

Yes. The URL and the text are percent-encoded in each link, and `html()` escapes every attribute and label. Only absolute `http` and `https` URLs are accepted.

### Which networks are supported?

WhatsApp, Telegram, Facebook, X, LinkedIn, Reddit and email.
