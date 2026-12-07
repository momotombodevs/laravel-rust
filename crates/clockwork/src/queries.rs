use laravel::db::QueryInfo;

use crate::collector::Collector;
use crate::metadata::{DatabaseQuery, truncated};

pub(crate) fn record_query(query: &QueryInfo) {
    Collector::with_current(|collector| {
        let duration = query.elapsed.as_secs_f64();
        collector.add_query(DatabaseQuery {
            query: truncated(&query.sql),
            bindings: [],
            duration: duration * 1000.0,
            connection: query.connection.clone(),
            time: collector.now() - duration,
            file: query.location.file().to_owned(),
            line: query.location.line(),
            trace: [],
            model: None,
            tags: [],
        });
    });
}
