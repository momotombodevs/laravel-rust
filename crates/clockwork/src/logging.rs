use std::fmt;

use serde_json::{Map, Value};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

use crate::collector::Collector;
use crate::metadata::{LogEntry, truncated};

// The PostgreSQL driver logs each query at `debug`, and the queries are recorded already.
const POSTGRES_DRIVER: &str = "tokio_postgres";

// Lines from crates that use `log` have the target `log`, and their own target in this field.
const LOG_TARGET_FIELD: &str = "log.target";

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ClockworkLogLayer;

impl<S: Subscriber> Layer<S> for ClockworkLogLayer {
    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let metadata = event.metadata();
        if *metadata.level() == Level::TRACE {
            return;
        }

        Collector::with_current(|collector| {
            let mut fields = Fields::default();
            event.record(&mut fields);
            if *metadata.level() == Level::DEBUG && fields.are_from(POSTGRES_DRIVER) {
                return;
            }
            collector.add_log(LogEntry {
                message: fields.message,
                exception: None,
                context: fields.context,
                level: psr_level(*metadata.level()),
                time: collector.now(),
                trace: [],
            });
        });
    }
}

fn psr_level(level: Level) -> &'static str {
    match level {
        Level::ERROR => "error",
        Level::WARN => "warning",
        Level::INFO => "info",
        _ => "debug",
    }
}

#[derive(Default)]
struct Fields {
    message: String,
    context: Map<String, Value>,
}

impl Fields {
    fn are_from(&self, crate_name: &str) -> bool {
        self.context
            .get(LOG_TARGET_FIELD)
            .and_then(Value::as_str)
            .is_some_and(|target| target.starts_with(crate_name))
    }

    fn insert(&mut self, field: &Field, value: Value) {
        self.context.insert(field.name().to_owned(), value);
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = truncated(value);
        } else {
            self.insert(field, Value::String(truncated(value)));
        }
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.insert(field, Value::Bool(value));
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.insert(field, Value::from(value));
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.insert(field, Value::from(value));
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.insert(field, Value::from(value));
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.record_str(field, &format!("{value:?}"));
    }
}
