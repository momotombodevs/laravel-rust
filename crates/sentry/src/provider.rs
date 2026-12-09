use std::fmt;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use sentry::{Hub, TransportFactory};

use crate::client::{Handle, Sentry};
use crate::config::SentryConfig;
use crate::http::middleware::{capture_request, name_transaction};
use crate::logging;

/// Reports the application's failures to Sentry.
///
/// Register it in `src/app.rs`:
///
/// ```no_run
/// use laravel::Application;
/// use sentry_laravel_rust::SentryServiceProvider;
///
/// let app = Application::configure().with_providers(|providers| {
///     providers.add(SentryServiceProvider::new());
/// });
/// # let _ = app;
/// ```
///
/// With `SENTRY_DSN` set, every failure the error handler reports goes to Sentry: an error a
/// handler returns with a `5xx` status, a panic, a job that fails for good, a failed command, and
/// anything passed to `laravel::report`. Without it, the provider only adds the `sentry:test`
/// command, and nothing is sent.
#[derive(Clone, Default)]
pub struct SentryServiceProvider {
    transport: Option<Arc<dyn TransportFactory>>,
}

impl fmt::Debug for SentryServiceProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SentryServiceProvider")
            .field("custom_transport", &self.transport.is_some())
            .finish()
    }
}

impl SentryServiceProvider {
    /// A provider that sends events over HTTPS to the DSN's Sentry server.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A provider that hands events to `transport` instead, such as
    /// `sentry::test::TestTransport` in tests.
    ///
    /// With a transport of its own, the provider leaves Sentry's process-wide hub alone, so
    /// applications built in parallel tests don't see each other's events.
    #[must_use]
    pub fn with_transport(transport: impl TransportFactory + 'static) -> Self {
        Self {
            transport: Some(Arc::new(transport)),
        }
    }
}

impl ServiceProvider for SentryServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
        config.set(Handle::default());
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));

        let settings = {
            let config = app.config();
            config
                .section::<SentryConfig>()
                .settings(config.app.env.as_str())
        };
        // An invalid setting stops the application in `boot`, which says why.
        let Ok(Some(settings)) = settings else {
            return;
        };

        let sentry = Sentry::new(settings.clone(), self.transport.clone());
        if self.transport.is_none() {
            Hub::main().bind_client(Some(Arc::clone(sentry.client())));
        }
        app.config().section::<Handle>().set(sentry.clone());
        app.instance(sentry.clone());

        app.errors().report_all(move |error| {
            sentry.capture_error(error);
        });
        app.middleware()
            .append(capture_request)
            .web(|web| {
                web.append(name_transaction);
            })
            .api(|api| {
                api.append(name_transaction);
            });
        logging::add_layers(app.logging(), &settings);
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config();
        config
            .section::<SentryConfig>()
            .settings(config.app.env.as_str())?;

        Ok(())
    }
}
