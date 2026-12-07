use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::metadata::{DatabaseQuery, LogEntry};

tokio::task_local! {
    static CURRENT: Arc<Collector>;
}

#[derive(Debug, Default)]
pub(crate) struct Collected {
    pub database_queries: Vec<DatabaseQuery>,
    pub log: Vec<LogEntry>,
}

#[derive(Debug)]
pub(crate) struct Collector {
    started_at: f64,
    started: Instant,
    max_entries: usize,
    collected: Mutex<Collected>,
}

impl Collector {
    pub(crate) fn new(started_at: f64, max_entries: usize) -> Arc<Self> {
        Arc::new(Self {
            started_at,
            started: Instant::now(),
            max_entries,
            collected: Mutex::default(),
        })
    }

    pub(crate) async fn collect<F: Future>(self: &Arc<Self>, work: F) -> F::Output {
        CURRENT.scope(Arc::clone(self), work).await
    }

    pub(crate) fn with_current(record: impl FnOnce(&Self)) {
        let _ = CURRENT.try_with(|collector| record(collector));
    }

    pub(crate) fn started_at(&self) -> f64 {
        self.started_at
    }

    pub(crate) fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub(crate) fn now(&self) -> f64 {
        self.started_at + self.elapsed().as_secs_f64()
    }

    #[cfg(feature = "database")]
    pub(crate) fn add_query(&self, query: DatabaseQuery) {
        let mut collected = self.lock();
        if collected.database_queries.len() < self.max_entries {
            collected.database_queries.push(query);
        }
    }

    pub(crate) fn add_log(&self, entry: LogEntry) {
        let mut collected = self.lock();
        if collected.log.len() < self.max_entries {
            collected.log.push(entry);
        }
    }

    pub(crate) fn take(&self) -> Collected {
        std::mem::take(&mut *self.lock())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Collected> {
        self.collected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}
