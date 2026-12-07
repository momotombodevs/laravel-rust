//! Log every sign-in, failed sign-in and sign-out of a Laravel Rust application, with the IP
//! address, browser and time, email users when they sign in from a new device, and purge old
//! entries.
//!
//! A Rust port of
//! [`rappasoft/laravel-authentication-log`](https://github.com/rappasoft/laravel-authentication-log).
//!
//! ```ignore
//! use laravel::auth::Auth;
//! use laravel::prelude::*;
//! use laravel_authentication_log::AuthenticationLog;
//!
//! pub async fn logout(auth: Auth<User>, user: Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
//!     AuthenticationLog::logout(&request, user.id).await?;
//!     auth.logout().await?;
//!
//!     Ok(Redirect::to("/"))
//! }
//! ```

mod config;
mod console;
mod device;
mod entry;
mod error;
mod log;
mod notifications;
mod provider;

pub use config::AuthenticationLogConfig;
pub use entry::AuthenticationLogEntry;
pub use error::AuthenticationLogError;
pub use log::AuthenticationLog;
pub use notifications::{AuthenticationLogRecipients, FailedLogin, NewDevice, Recipient};
pub use provider::AuthenticationLogServiceProvider;
