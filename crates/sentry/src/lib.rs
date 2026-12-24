//! Report the errors of a Laravel Rust application to [Sentry](https://sentry.io), with the
//! request, the user, the context's values and the failed job, optional performance tracing, and
//! a `sentry:test` command.
//!
//! A Rust port of [`sentry/sentry-laravel`](https://github.com/getsentry/sentry-laravel).
//!
//! ```no_run
//! use laravel::Application;
//! use sentry_laravel_rust::SentryServiceProvider;
//!
//! let app = Application::configure().with_providers(|providers| {
//!     providers.add(SentryServiceProvider::new());
//! });
//! # let _ = app;
//! ```
//!
//! Set `SENTRY_DSN`, and every failure the error handler reports is sent to Sentry.

mod client;
mod config;
mod console;
mod error;
mod event;
mod http;
mod listeners;
mod logging;
mod provider;
mod request;
mod transport;

pub use client::{Sentry, set_user, set_user_email};
pub use config::SentryConfig;
pub use console::send_test_event;
pub use error::SentryError;
pub use http::middleware::{capture_request, name_transaction};
pub use provider::SentryServiceProvider;
/// The `sentry` crate this package is built on, for its types such as `Level` and `protocol`.
pub use sentry;
