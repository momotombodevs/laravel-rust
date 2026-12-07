//! Apple Wallet and Google Wallet event tickets for Laravel Rust: build them, deliver them as a
//! `.pkpass` download and an "Add to Google Wallet" link, store them, and push updates to every
//! issued ticket. A port of `spatie/laravel-mobile-pass`.

mod apple;
mod config;
mod error;
mod google;
mod http;
mod models;
mod pass;
mod provider;
mod source;
mod ticket;

pub use config::MobilePassConfig;
pub use error::MobilePassError;
pub use http::{latest_pass, log, register_device, unregister_device, updatable_passes};
pub use models::{AppleMobilePassRegistration, MobilePass, PassType};
pub use pass::{EventTicketPassBuilder, GoogleUpdate, UpdateReport};
pub use provider::MobilePassServiceProvider;
pub use ticket::{Barcode, Colors, EventDetails, EventId, EventTicket, Labels, Rgb};
