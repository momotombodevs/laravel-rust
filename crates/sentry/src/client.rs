use std::borrow::Cow;
use std::fmt;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use laravel::context::{self, Context};
use sentry::protocol::{Event, Level};
use sentry::types::Uuid;
use sentry::{
    Client, ClientOptions, Envelope, EventSamplingStrategy, Hub, Scope, TracesSamplingStrategy,
    TransportFactory,
};

use crate::config::Settings;
use crate::event::{self, JOB_KEY, JobDetails, USER_EMAIL_KEY};
use crate::provider::ConfigureOptions;
use crate::transport::{self, HttpTransportFactory, within};

const FLUSH_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub(crate) struct Handle(OnceLock<Sentry>);

impl Handle {
    pub(crate) fn set(&self, sentry: Sentry) {
        let _ = self.0.set(sentry);
    }
}

/// The application's connection to Sentry.
///
/// [`SentryServiceProvider`](crate::SentryServiceProvider) makes one when `SENTRY_DSN` is set
/// and reports every failure through it. To send something yourself, inject it or find it with
/// [`Sentry::current`]:
///
/// ```no_run
/// use laravel::prelude::*;
/// use sentry_laravel_rust::Sentry;
/// use sentry_laravel_rust::sentry::Level;
///
/// pub async fn checkout(sentry: Inject<Sentry>) -> &'static str {
///     sentry.capture_message("The legacy checkout was used", Level::Warning);
///     "ok"
/// }
/// ```
///
/// When the application stops, events still waiting are sent, for up to two seconds.
#[derive(Clone)]
pub struct Sentry(Arc<Inner>);

struct Inner {
    client: Arc<Client>,
    hub: Arc<Hub>,
    settings: Settings,
    custom_transport: bool,
}

impl Drop for Inner {
    fn drop(&mut self) {
        let client = Arc::clone(&self.client);
        within(client.options().shutdown_timeout, move || {
            client.close(None)
        });
    }
}

impl fmt::Debug for Sentry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Sentry")
            .field("environment", &self.0.settings.environment)
            .field("release", &self.0.settings.release)
            .finish_non_exhaustive()
    }
}

impl Sentry {
    pub(crate) fn new(
        mut settings: Settings,
        transport: Option<Arc<dyn TransportFactory>>,
        configure: Option<&ConfigureOptions>,
    ) -> Self {
        let mut options = ClientOptions::new();
        options.dsn = Some(settings.dsn.clone());
        options.environment = Some(Cow::Owned(settings.environment.clone()));
        options.release = settings.release.clone().map(Cow::Owned);
        options.event_sampling_strategy = EventSamplingStrategy::FixedRate(settings.sample_rate);
        options.traces_sampling_strategy = if settings.traces() {
            TracesSamplingStrategy::FixedRate(settings.traces_sample_rate)
        } else {
            TracesSamplingStrategy::Disabled
        };
        options.send_default_pii = settings.send_default_pii;
        options.shutdown_timeout = FLUSH_TIMEOUT;
        options.transport = transport;
        if let Some(configure) = configure {
            options = configure(options);
        }
        let custom_transport = options.transport.is_some();
        options
            .transport
            .get_or_insert_with(|| Arc::new(HttpTransportFactory));
        settings.send_default_pii = options.send_default_pii;
        settings.tracing = !matches!(
            options.traces_sampling_strategy,
            TracesSamplingStrategy::Disabled
        );

        let client = Arc::new(Client::from(sentry::apply_defaults(options)));
        let hub = Arc::new(Hub::new(
            Some(Arc::clone(&client)),
            Arc::new(Scope::default()),
        ));

        Self(Arc::new(Inner {
            client,
            hub,
            settings,
            custom_transport,
        }))
    }

    /// The connection of the application this code runs in, or `None` when `SENTRY_DSN` isn't
    /// set or the code runs outside the application.
    #[must_use]
    pub fn current() -> Option<Self> {
        Context::current()?;

        laravel::config()
            .get::<Handle>()
            .and_then(|handle| handle.0.get().cloned())
    }

    /// The hub for the work at hand: the request's own hub while a request is handled, which
    /// carries its URL, headers and breadcrumbs, the job's, scheduled task's or background work's
    /// own while one runs, and the application's hub otherwise.
    #[must_use]
    pub fn hub(&self) -> Arc<Hub> {
        current_hub(&self.0.hub)
    }

    /// Reports an error the way the error handler does, with its causes, where it happened, its
    /// status, the user, and the context's values. Returns the event's ID, which is nil when the
    /// event was sampled out.
    pub fn capture_error(&self, error: &laravel::Error) -> Uuid {
        let mut event = event::from_error(error);

        if Context::current().is_some() {
            let email = if self.0.settings.send_default_pii {
                context::get_hidden::<String>(USER_EMAIL_KEY)
            } else {
                None
            };
            let job = context::get_hidden::<JobDetails>(JOB_KEY);
            event::add_context(&mut event, context::all(), email, job);
        }

        self.hub().capture_event(event)
    }

    /// Sends a message as an event of its own. Returns the event's ID, which is nil when the event
    /// was sampled out.
    pub fn capture_message(&self, message: &str, level: Level) -> Uuid {
        self.hub().capture_message(message, level)
    }

    /// Waits until the queue of events is empty, for up to `timeout`. Returns whether it is, not
    /// whether Sentry accepted the events: `sentry:test` checks that. It blocks the thread, so call
    /// it from `laravel::task::spawn_blocking` in async code.
    pub fn flush(&self, timeout: Duration) -> bool {
        let client = Arc::clone(&self.0.client);

        within(timeout, move || client.flush(Some(timeout))).unwrap_or(false)
    }

    /// The event a message makes, or `None` when the sample rate or `before_send` drops it.
    pub(crate) fn prepare_message(&self, message: &str, level: Level) -> Option<Event<'static>> {
        let event = Event {
            message: Some(message.to_owned()),
            level,
            ..Event::default()
        };
        let scope = self.hub().configure_scope(|scope| scope.clone());

        self.0.client.prepare_event(event, Some(&scope))
    }

    /// Sends an event ahead of the queue and waits until Sentry accepts it, or until a custom
    /// transport delivers it. Returns why it wasn't.
    pub(crate) async fn deliver(&self, event: Event<'static>) -> Result<(), String> {
        let envelope = Envelope::from(event);
        if !self.0.custom_transport {
            return transport::post(self.0.client.options(), &envelope).await;
        }

        let sentry = self.clone();
        let delivered = laravel::task::spawn_blocking(move || {
            sentry.0.client.send_envelope(envelope);
            sentry.flush(FLUSH_TIMEOUT)
        });
        match delivered.await {
            Ok(true) => Ok(()),
            Ok(false) => Err(format!(
                "the transport didn't deliver it within {} seconds",
                FLUSH_TIMEOUT.as_secs()
            )),
            Err(error) => Err(error.to_string()),
        }
    }

    pub(crate) fn application_hub(&self) -> &Arc<Hub> {
        &self.0.hub
    }

    pub(crate) fn client(&self) -> &Arc<Client> {
        &self.0.client
    }

    pub(crate) fn settings(&self) -> &Settings {
        &self.0.settings
    }
}

/// The thread's hub when it sends to the application's client, or the application's hub.
pub(crate) fn current_hub(application_hub: &Arc<Hub>) -> Arc<Hub> {
    ours_or(Hub::current(), application_hub)
}

/// The process's hub, which has what the application set while it started, when it sends to the
/// application's client, or the application's hub.
pub(crate) fn process_hub(application_hub: &Arc<Hub>) -> Arc<Hub> {
    ours_or(Hub::main(), application_hub)
}

fn ours_or(hub: Arc<Hub>, application_hub: &Arc<Hub>) -> Arc<Hub> {
    let is_ours = match (hub.client(), application_hub.client()) {
        (Some(client), Some(application)) => Arc::ptr_eq(&client, &application),
        _ => false,
    };

    if is_ours {
        hub
    } else {
        Arc::clone(application_hub)
    }
}

/// Tells Sentry which user the current request or job acts for. Errors reported afterwards carry
/// the ID as `user.id`.
///
/// It adds `user_id` to the [context](laravel::context::add), so log lines carry it too. A
/// middleware after authentication is a good place to call it:
///
/// ```no_run
/// use laravel::http::{Next, Request, Response, middleware};
///
/// #[middleware]
/// pub async fn identify_user(request: Request, next: Next) -> Response {
///     if let Some(id) = request.header("x-user-id") {
///         sentry_laravel_rust::set_user(id);
///     }
///
///     next.run(request).await
/// }
/// ```
///
/// Outside the application, such as in a task spawned with `tokio::spawn`, it does nothing.
#[expect(
    clippy::needless_pass_by_value,
    reason = "public API that takes IDs of any type by value"
)]
pub fn set_user(id: impl ToString) {
    if Context::current().is_some() {
        context::add("user_id", id.to_string());
    }
}

/// Adds the user's email address to errors reported afterwards, only when
/// `SENTRY_SEND_DEFAULT_PII` is `true`.
///
/// The address is kept as a [hidden](laravel::context::add_hidden) context value, so log lines
/// never carry it. Outside the application, it does nothing.
pub fn set_user_email(email: &str) {
    if Context::current().is_some() {
        context::add_hidden(USER_EMAIL_KEY, email);
    }
}
