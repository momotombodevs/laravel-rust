use laravel::config::Section;
use laravel::console::{Console, command};
use laravel::time::{SignedDuration, Timestamp};

use crate::config::ClockworkConfig;
use crate::storage::RequestStore;

/// Delete recorded Clockwork requests older than `CLOCKWORK_STORAGE_EXPIRATION` minutes.
#[command("clockwork:clean")]
pub async fn clean_clockwork_requests(
    /// Delete every recorded request, whatever its age.
    #[arg(long)]
    all: bool,
    config: Section<ClockworkConfig>,
    console: &mut Console,
) -> laravel::Result<()> {
    let cutoff = if all {
        Timestamp::MAX
    } else {
        let expiration = SignedDuration::from_mins(
            i64::try_from(config.storage_expiration).unwrap_or(i64::MAX / 60),
        );
        laravel::now()
            .timestamp()
            .checked_sub(expiration)
            .unwrap_or(Timestamp::MIN)
    };

    let deleted = RequestStore::open()?.delete_older_than(cutoff).await?;

    console.success(format!("Deleted {deleted} Clockwork requests."));
    Ok(())
}
