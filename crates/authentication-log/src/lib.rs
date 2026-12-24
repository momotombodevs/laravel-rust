//! Log every sign-in, failed sign-in and sign-out of a Laravel Rust application, with the IP
//! address, browser and time, email users when they sign in from a new device, and purge old
//! entries.
//!
//! A Rust port of
//! [`rappasoft/laravel-authentication-log`](https://github.com/rappasoft/laravel-authentication-log).
//!
//! ```no_run
//! use laravel::auth::Auth;
//! use laravel::prelude::*;
//! use laravel_authentication_log::AuthenticationLog;
//!
//! pub async fn logout(
//!     auth: Auth<User>,
//!     user: Authenticated<User>,
//!     request: Request,
//! ) -> laravel::Result<Redirect> {
//!     auth.logout().await?;
//!     // The user is signed out even when the log can't be written.
//!     if let Err(error) = AuthenticationLog::logout(&request, user.id).await {
//!         laravel::report(error);
//!     }
//!
//!     Ok(Redirect::to("/"))
//! }
//! # use laravel::auth::{Authenticatable, RememberToken};
//! # use laravel::hash::PasswordHash;
//! # #[laravel::model::model]
//! # #[derive(Authenticatable)]
//! # pub struct User { id: i64, email: String, #[serde(skip)] password: PasswordHash, #[serde(skip)] remember_token: Option<RememberToken> }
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
