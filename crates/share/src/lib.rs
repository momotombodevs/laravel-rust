//! Share links for Laravel Rust: WhatsApp, Telegram, Facebook, X, LinkedIn, Reddit and email
//! links for a page, as data for an Inertia page or as HTML for a MiniJinja view.
//!
//! A Rust port of [`jorenvanhocht/laravel-share`](https://github.com/jorenvanhocht/laravel-share).
//!
//! ```
//! use laravel_share::Share;
//!
//! let links = Share::page("https://venis.app/e/abc123", "Te invito a mi cumpleaños")?
//!     .whatsapp()
//!     .telegram()
//!     .facebook()
//!     .x()
//!     .email()
//!     .links();
//!
//! assert_eq!(links.len(), 5);
//! # Ok::<(), laravel_share::ShareError>(())
//! ```

mod config;
mod error;
mod integration;
mod network;
mod provider;
mod share;

pub use config::{Networks, ShareConfig};
pub use error::ShareError;
pub use network::Network;
pub use provider::ShareServiceProvider;
pub use share::{Share, ShareLink};
