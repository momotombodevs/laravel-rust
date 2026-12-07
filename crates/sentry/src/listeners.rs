use laravel::event::{Event, listener};
use laravel::queue::events::JobFailed;

use crate::event::{JOB_KEY, JobDetails};

/// Notes the job that failed for good, so the error reported right after it is tagged with the
/// job's name, queue and connection.
///
/// The worker announces the failure in the job's context before it reports the error, so a
/// hidden context value reaches the reporter without being written to the logs.
#[listener]
pub async fn remember_failed_job(event: Event<JobFailed>) {
    let job = &event.job;

    laravel::context::add_hidden(
        JOB_KEY,
        JobDetails {
            id: job.id.to_string(),
            name: job.name.clone(),
            connection: job.connection.clone(),
            queue: job.queue.clone(),
            attempt: job.attempt,
        },
    );
}
