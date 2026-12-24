//! Clockwork for Laravel Rust: records each request's timing, database queries and logs, and serves
//! them to the [Clockwork](https://underground.works/clockwork) browser extension.
//!
//! A Rust port of [`itsgoingd/clockwork`](https://github.com/itsgoingd/clockwork). A development
//! tool: never enable it in production.
//!
//! ```no_run
//! use laravel::Application;
//! use laravel_clockwork::ClockworkServiceProvider;
//!
//! let app = Application::configure().with_providers(|providers| {
//!     providers.add(ClockworkServiceProvider);
//! });
//! # let _ = app;
//! ```

mod collector;
mod config;
mod console;
mod error;
mod http;
mod id;
mod logging;
mod metadata;
mod provider;
#[cfg(feature = "database")]
mod queries;
mod storage;

pub use config::ClockworkConfig;
pub use console::clean_clockwork_requests;
pub use error::ClockworkError;
pub use http::authentication::authenticate;
pub use http::handlers::{
    show_extended_request, show_latest_request, show_next_requests, show_previous_requests,
    show_request,
};
pub use http::middleware::record_clockwork_request;
pub use id::RequestId;
pub use provider::ClockworkServiceProvider;
