use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

use laravel::context::Context;
use laravel::foundation::LogLayers;
use sentry::integrations::tracing::{BreadcrumbLayer, SpanLayer};
use sentry::{Hub, HubSwitchGuard, Scope};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{Metadata, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::{LevelFilter, dynamic_filter_fn, filter_fn};
use tracing_subscriber::layer;
use tracing_subscriber::registry::LookupSpan;

use crate::client::current_hub;
use crate::config::Settings;

// The framework opens this span before the global middleware run, so the request's transaction
// is started by `capture_request` instead.
const REQUEST_SPAN_TARGET: &str = "laravel::request";

// The framework runs a job, settles it and reports its error inside this span.
const JOB_SPAN_TARGET: &str = "laravel::queue";
const JOB_SPAN_NAME: &str = "job";

// The connection whose jobs run where they are dispatched, which receives their error.
const INLINE_CONNECTION: &str = "sync";

pub(crate) fn add_layers(logging: &mut LogLayers, settings: &Settings, application_hub: &Arc<Hub>) {
    logging.layer(job_layer(application_hub));

    if settings.breadcrumbs_logs {
        logging.layer(BreadcrumbLayer::new().with_filter(filter_fn(|metadata| {
            metadata.is_event() && is_breadcrumb_level(*metadata.level())
        })));
    }

    if settings.traces() {
        logging.layer(
            SpanLayer::new().with_filter(dynamic_filter_fn(|metadata, _| {
                is_traced_span(metadata) && inside_transaction()
            })),
        );
    }
}

// Without the hint, the layer would turn on every `debug` and `trace` line in the process.
fn job_layer<S>(application_hub: &Arc<Hub>) -> impl Layer<S> + use<S>
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    let layer = JobHubLayer {
        application_hub: Arc::clone(application_hub),
    };

    layer.with_filter(filter_fn(is_job_span).with_max_level_hint(LevelFilter::INFO))
}

// Errors are reported by the error handler already; as breadcrumbs too they would repeat.
fn is_breadcrumb_level(level: tracing::Level) -> bool {
    level == tracing::Level::WARN || level == tracing::Level::INFO
}

fn is_traced_span(metadata: &Metadata<'_>) -> bool {
    metadata.is_span()
        && *metadata.level() <= tracing::Level::INFO
        && metadata.target() != REQUEST_SPAN_TARGET
}

fn inside_transaction() -> bool {
    Hub::current().configure_scope(|scope| scope.get_span().is_some())
}

fn is_job_span(metadata: &Metadata<'_>) -> bool {
    metadata.is_span() && metadata.target() == JOB_SPAN_TARGET && metadata.name() == JOB_SPAN_NAME
}

/// Gives each job a worker runs a Sentry hub of its own, wherever its future is polled, so its
/// events don't carry the breadcrumbs of another job that ran on the same thread.
///
/// It holds the hub rather than a `Sentry`: the logger may never be dropped, and would keep the
/// `Sentry` from sending what is queued when the application stops.
struct JobHubLayer {
    application_hub: Arc<Hub>,
}

struct JobHub(Arc<Hub>);

thread_local! {
    static ENTERED_JOBS: RefCell<Vec<(Id, HubSwitchGuard)>> = const { RefCell::new(Vec::new()) };
}

impl<S> Layer<S> for JobHubLayer
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: layer::Context<'_, S>) {
        if runs_inline(attributes) {
            return;
        }
        let Some(span) = context.span(id) else {
            return;
        };

        let hub = Hub::new_from_top(current_hub(&self.application_hub));
        hub.configure_scope(Scope::clear_breadcrumbs);
        span.extensions_mut().insert(JobHub(Arc::new(hub)));
    }

    fn on_enter(&self, id: &Id, context: layer::Context<'_, S>) {
        let Some(span) = context.span(id) else {
            return;
        };

        if let Some(JobHub(hub)) = span.extensions().get::<JobHub>() {
            let guard = HubSwitchGuard::new(Arc::clone(hub));
            ENTERED_JOBS.with_borrow_mut(|entered| entered.push((id.clone(), guard)));
        }
    }

    fn on_exit(&self, id: &Id, _: layer::Context<'_, S>) {
        let left = ENTERED_JOBS.with_borrow_mut(|entered| {
            let position = entered.iter().rposition(|(job, _)| job == id)?;
            Some(entered.remove(position))
        });
        drop(left);
    }
}

/// Whether the job is part of the work that dispatched it, so it shares that work's hub.
fn runs_inline(attributes: &Attributes<'_>) -> bool {
    let mut connection = InlineConnection(false);
    attributes.record(&mut connection);

    connection.0 || Context::current().is_some_and(|context| context.is_request())
}

struct InlineConnection(bool);

impl Visit for InlineConnection {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "connection" {
            self.0 = value == INLINE_CONNECTION;
        }
    }

    fn record_debug(&mut self, _: &Field, _: &dyn fmt::Debug) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_info_and_warn_lines_become_breadcrumbs() {
        assert!(is_breadcrumb_level(tracing::Level::INFO));
        assert!(is_breadcrumb_level(tracing::Level::WARN));
        assert!(!is_breadcrumb_level(tracing::Level::ERROR));
        assert!(!is_breadcrumb_level(tracing::Level::DEBUG));
    }
    #[test]
    fn the_job_layer_leaves_the_log_level_alone() {
        let layer = job_layer::<tracing_subscriber::Registry>(&Hub::current());

        assert_eq!(layer.max_level_hint(), Some(LevelFilter::INFO));
    }
}
