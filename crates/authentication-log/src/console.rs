use laravel::console::{Console, command};

use crate::log::AuthenticationLog;

/// Delete authentication log entries older than `AUTHENTICATION_LOG_PURGE_DAYS` days.
#[command("authentication-log:purge")]
pub async fn purge(console: &mut Console) -> laravel::Result<()> {
    let deleted = AuthenticationLog::purge().await?;

    console.success(format!("Deleted {deleted} authentication log entries."));

    Ok(())
}
