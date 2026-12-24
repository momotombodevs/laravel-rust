use std::fmt;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use sentry::{ClientOptions, Hub, TransportFactory};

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
    options: Option<Arc<ConfigureOptions>>,
}

pub(crate) type ConfigureOptions = dyn Fn(ClientOptions) -> ClientOptions + Send + Sync;

impl fmt::Debug for SentryServiceProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SentryServiceProvider")
            .field("custom_transport", &self.transport.is_some())
            .field("custom_options", &self.options.is_some())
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
            ..Self::default()
        }
    }

    /// Changes the `sentry` crate's [`ClientOptions`] after the package fills them in from the
    /// `SENTRY_*` settings, for what those settings don't cover, such as `before_send`,
    /// `traces_sampler`, `server_name` or `max_breadcrumbs`:
    ///
    /// ```no_run
    /// use laravel::Application;
    /// use sentry_laravel_rust::SentryServiceProvider;
    ///
    /// let app = Application::configure().with_providers(|providers| {
    ///     providers.add(SentryServiceProvider::new().with_options(|options| {
    ///         options
    ///             .before_send(|event| {
    ///                 let expected = event.message.as_deref() == Some("expected");
    ///                 (!expected).then_some(event)
    ///             })
    ///             .traces_sampler(|transaction| {
    ///                 if transaction.name().ends_with("/up") { 0.0 } else { 0.1 }
    ///             })
    ///     }));
    /// });
    /// # let _ = app;
    /// ```
    ///
    /// It runs only when `SENTRY_DSN` is set. Requests are traced whenever the options it returns
    /// trace anything, so a `traces_sampler` works without `SENTRY_TRACES_SAMPLE_RATE`, and the
    /// package's own filtering of personal data follows the `send_default_pii` it returns.
    ///
    /// Set the DSN, the environment, the release and the sample rates with their `SENTRY_*`
    /// settings instead: the package reads those, and an empty `dsn` here doesn't stop reporting,
    /// since the `sentry` crate falls back to the `SENTRY_DSN` variable.
    #[must_use]
    pub fn with_options(
        mut self,
        configure: impl Fn(ClientOptions) -> ClientOptions + Send + Sync + 'static,
    ) -> Self {
        self.options = Some(Arc::new(configure));
        self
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

        let sentry = Sentry::new(settings, self.transport.clone(), self.options.as_deref());
        if self.transport.is_none() {
            Hub::main().bind_client(Some(Arc::clone(sentry.client())));
        }
        app.config().section::<Handle>().set(sentry.clone());
        app.instance(sentry.clone());
        logging::add_layers(app.logging(), sentry.settings(), sentry.application_hub());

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
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let config = app.config();
        config
            .section::<SentryConfig>()
            .settings(config.app.env.as_str())?;

        Ok(())
    }
}
