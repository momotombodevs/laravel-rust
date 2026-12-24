use std::sync::Arc;
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::Duration;

use sentry::transports::ReqwestHttpTransportOptions;
use sentry::{Transport, TransportFactory, TransportOptions};

// The limits of Sentry's PHP SDK. The `sentry` crate sets none, so a server that accepts a
// connection and never answers would hold back every later event.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(5);

/// The `sentry` crate's HTTP transport, with a limit on how long one event may take.
pub(crate) struct HttpTransportFactory;

impl TransportFactory for HttpTransportFactory {
    fn create_transport_with_options(&self, options: TransportOptions) -> Arc<dyn Transport> {
        let client = http_client(&options);
        let options = ReqwestHttpTransportOptions::from(options);

        Arc::new(match client {
            Ok(client) => options.with_client(client).build(),
            Err(_) => options.build(),
        })
    }
}

// Passing a client to the transport makes it ignore these options, so they're applied here as
// `ReqwestHttpTransport` does. An invalid proxy is skipped, as there.
fn http_client(options: &TransportOptions) -> reqwest::Result<reqwest::Client> {
    let proxies = [
        options.http_proxy.as_deref().map(reqwest::Proxy::http),
        options.https_proxy.as_deref().map(reqwest::Proxy::https),
    ];

    proxies
        .into_iter()
        .flatten()
        .flatten()
        .fold(reqwest::Client::builder(), reqwest::ClientBuilder::proxy)
        .danger_accept_invalid_certs(options.accept_invalid_certs)
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(TIMEOUT)
        .build()
}

/// Runs `work` on a thread of its own and waits for it, for up to `limit`. The `sentry` crate's
/// own timeouts don't cover the event being sent, nor a full queue.
///
/// Returns `None` when the time is up, and leaves the work running until the process ends.
pub(crate) fn within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (done, result) = sync_channel(1);
    // Unlike `thread::spawn`, this doesn't panic when the system has no thread to give.
    thread::Builder::new()
        .name("sentry-flush".to_owned())
        .spawn(move || {
            let _ = done.send(work());
        })
        .ok()?;

    result.recv_timeout(limit).ok()
}
