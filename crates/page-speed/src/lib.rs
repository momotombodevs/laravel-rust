//! Middleware that shrinks the HTML a Laravel Rust application sends: collapse whitespace, remove
//! comments, elide attributes and quotes, trim URLs, prefetch DNS, and defer JavaScript.
//!
//! A Rust port of [`renatomarinho/laravel-page-speed`](https://github.com/renatomarinho/laravel-page-speed).
//!
//! ```no_run
//! use laravel::Application;
//! use laravel_page_speed::{PageSpeedServiceProvider, page_speed};
//!
//! let app = Application::configure()
//!     .with_providers(|providers| {
//!         providers.add(PageSpeedServiceProvider);
//!     })
//!     .with_middleware(|middleware, _| {
//!         middleware.web(|web| {
//!             web.append(page_speed);
//!         });
//!     });
//! # let _ = app;
//! ```
//!
//! With Inertia, add the middleware before the Inertia middleware, which renders the page.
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
