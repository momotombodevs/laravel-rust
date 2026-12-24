use laravel::console::{Console, command};
use sentry::protocol::Level;

use crate::client::Sentry;

const TEST_MESSAGE: &str = "This is a test event sent from sentry-laravel-rust.";

/// Send a test event to Sentry to check the configuration
#[command("sentry:test")]
pub async fn send_test_event(console: &mut Console) -> laravel::Result<u8> {
    let Some(sentry) = Sentry::current() else {
        console.error("SENTRY_DSN is not set, so nothing is sent to Sentry. Set it and run `sentry:test` again.");
        return Ok(1);
    };

    let Some(event) = sentry.prepare_message(TEST_MESSAGE, Level::Info) else {
        console.error("Sentry dropped the test event. Check that SENTRY_SAMPLE_RATE is above 0 and that no `before_send` set with `with_options` drops it.");
        return Ok(1);
    };
    let id = event.event_id;

    if let Err(reason) = sentry.deliver(event).await {
        console.error(format!(
            "The test event {id} couldn't be delivered: {reason}. Check the DSN and the network."
        ));
        return Ok(1);
    }

    console.success(format!("Sent a test event to Sentry with ID {id}."));
    Ok(0)
}
