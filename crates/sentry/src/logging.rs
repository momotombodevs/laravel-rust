use laravel::foundation::LogLayers;
use sentry::Hub;
use sentry::integrations::tracing::{BreadcrumbLayer, SpanLayer};
use tracing_subscriber::Layer;
use tracing_subscriber::filter::{dynamic_filter_fn, filter_fn};

use crate::config::Settings;

// The framework opens this span before the global middleware run, so the request's transaction
// is started by `capture_request` instead.
const REQUEST_SPAN_TARGET: &str = "laravel::request";

pub(crate) fn add_layers(logging: &mut LogLayers, settings: &Settings) {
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

// Errors are reported by the error handler already; as breadcrumbs too they would repeat.
fn is_breadcrumb_level(level: tracing::Level) -> bool {
    level == tracing::Level::WARN || level == tracing::Level::INFO
}

fn is_traced_span(metadata: &tracing::Metadata<'_>) -> bool {
    metadata.is_span()
        && *metadata.level() <= tracing::Level::INFO
        && metadata.target() != REQUEST_SPAN_TARGET
}

fn inside_transaction() -> bool {
    Hub::current().configure_scope(|scope| scope.get_span().is_some())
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
    fn outside_a_transaction_no_span_is_traced() {
        assert!(!inside_transaction());
    }
}
