//! Middleware that shrinks the HTML a Laravel Rust application sends: collapse whitespace, remove
//! comments, elide attributes and quotes, trim URLs, prefetch DNS, and defer JavaScript.
//!
//! A Rust port of [`renatomarinho/laravel-page-speed`](https://github.com/renatomarinho/laravel-page-speed).
//!
//! ```ignore
//! Application::configure()
//!     .with_providers(|providers| {
//!         providers.add(laravel_page_speed::PageSpeedServiceProvider);
//!     })
//!     .with_middleware(|middleware, _| {
//!         middleware.web(|web| {
//!             web.append(laravel_page_speed::page_speed);
//!         });
//!     })
//! ```
//!
//! Only complete `text/html` responses with status 200 are changed. Everything else, including
//! streamed responses, Inertia responses and compressed responses, passes through untouched.

mod config;
mod error;
mod html;
mod http;
mod integration;
mod paths;
mod provider;

pub use config::PageSpeedConfig;
pub use error::PageSpeedError;
pub use http::middleware::{
    collapse_whitespace, defer_javascript, elide_attributes, insert_dns_prefetch, page_speed,
    remove_comments, remove_quotes, trim_urls,
};
pub use paths::SkipPaths;
pub use provider::PageSpeedServiceProvider;
