use std::net::IpAddr;

use laravel::db;
use laravel::time::Timestamp;
use serde::Serialize;

pub(crate) const TABLE: &str = "authentication_log_entries";

/// One sign-in attempt, as stored in the `authentication_log_entries` table.
///
/// It serializes to JSON, so a profile page can return a user's history with `Json(entries)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, db::FromRow)]
#[non_exhaustive]
pub struct AuthenticationLogEntry {
    /// The entry's ID.
    pub id: i64,
    /// The user who signed in, or `None` for a failed attempt on an unknown account.
    pub user_id: Option<i64>,
    /// The client's IP address, as [`Request::ip`](laravel::http::Request::ip) reported it.
    pub ip_address: IpAddr,
    /// The browser's `User-Agent` header, without control characters and cut to 512
    /// characters. Empty when the browser sent none.
    pub user_agent: String,
    /// When the attempt happened, in UTC.
    pub login_at: Timestamp,
    /// Whether the attempt signed the user in.
    pub login_successful: bool,
    /// When the user signed out of this session, if they have.
    pub logout_at: Option<Timestamp>,
}
