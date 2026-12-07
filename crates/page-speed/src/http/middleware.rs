use laravel::http::{Next, Request, Response, middleware};

use crate::html::Optimizations;
use crate::integration::optimize;

/// Collapses runs of whitespace in text to one space, and removes whitespace that can't show:
/// next to block elements such as `<div>` and `<p>`, and between the tags of `<head>`.
///
/// Whitespace inside `<pre>`, `<textarea>`, `<script>`, `<style>`, `<svg>` and similar elements
/// is kept.
#[middleware]
pub async fn collapse_whitespace(request: Request, next: Next) -> laravel::Result<Response> {
    optimize(request, next, Optimizations::COLLAPSE_WHITESPACE).await
}

/// Removes HTML comments, keeping IE conditional comments and the comment markers that React,
/// Vue and Knockout read when they take over server-rendered markup.
#[middleware]
pub async fn remove_comments(request: Request, next: Next) -> laravel::Result<Response> {
    optimize(request, next, Optimizations::REMOVE_COMMENTS).await
}

/// Removes attributes set to their default value, such as `method="get"` on a form and
/// `type="text/javascript"` on a script, and writes boolean attributes such as
/// `disabled="disabled"` as `disabled`.
#[middleware]
pub async fn elide_attributes(request: Request, next: Next) -> laravel::Result<Response> {
    optimize(request, next, Optimizations::ELIDE_ATTRIBUTES).await
}

/// Removes the quotes around attribute values that don't need them, such as `class="card"`.
#[middleware]
pub async fn remove_quotes(request: Request, next: Next) -> laravel::Result<Response> {
    optimize(request, next, Optimizations::REMOVE_QUOTES).await
}

/// Writes `https://cdn.example.com/app.js` as `//cdn.example.com/app.js` in links and sources,
/// on pages served over HTTPS only, where both mean the same URL.
///
/// Canonical and alternate links and `<meta>` URLs stay absolute.
#[middleware]
pub async fn trim_urls(request: Request, next: Next) -> laravel::Result<Response> {
    optimize(request, next, Optimizations::TRIM_URLS).await
}

/// Adds `<link rel=dns-prefetch>` hints to the top of `<head>` for up to 10 other hosts the page
/// links to or loads from, so the browser resolves them early.
#[middleware]
pub async fn insert_dns_prefetch(request: Request, next: Next) -> laravel::Result<Response> {
    optimize(request, next, Optimizations::INSERT_DNS_PREFETCH).await
}

/// Adds `defer` to external scripts (`<script src>`), so they run after the page is parsed.
///
/// Inline scripts, modules, `async` scripts and scripts marked `data-pagespeed-no-defer` are left
/// as they are. An inline script that uses a library loaded by a deferred script would run
/// before the library: mark the library's tag `data-pagespeed-no-defer`.
#[middleware]
pub async fn defer_javascript(request: Request, next: Next) -> laravel::Result<Response> {
    optimize(request, next, Optimizations::DEFER_JAVASCRIPT).await
}

/// The recommended combination, in one pass: [`collapse_whitespace`], [`remove_comments`],
/// [`elide_attributes`], [`remove_quotes`] and [`insert_dns_prefetch`].
///
/// [`trim_urls`] and [`defer_javascript`] can change how a page behaves, so add them yourself
/// when they suit it.
#[middleware]
pub async fn page_speed(request: Request, next: Next) -> laravel::Result<Response> {
    optimize(request, next, Optimizations::RECOMMENDED).await
}
