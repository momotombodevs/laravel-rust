use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::id::RequestId;

pub(crate) const CLOCKWORK_VERSION: &str = "5.3.5";

pub(crate) const REQUEST_TYPE: &str = "request";

const MAX_TEXT_LENGTH: usize = 10_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RequestMetadata {
    pub id: RequestId,
    pub version: u8,
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub time: f64,
    pub method: String,
    pub url: String,
    pub uri: String,
    pub headers: BTreeMap<String, Vec<String>>,
    pub controller: Option<String>,
    pub get_data: [(); 0],
    pub post_data: [(); 0],
    pub request_data: [(); 0],
    pub session_data: [(); 0],
    pub cookies: [(); 0],
    pub authenticated_user: Option<()>,
    pub response_time: f64,
    pub response_status: u16,
    pub response_duration: f64,
    pub memory_usage: u64,
    pub middleware: [(); 0],
    pub database_queries: Vec<DatabaseQuery>,
    pub database_queries_count: usize,
    pub database_slow_queries: usize,
    pub database_selects: usize,
    pub database_inserts: usize,
    pub database_updates: usize,
    pub database_deletes: usize,
    pub database_others: usize,
    pub database_duration: f64,
    pub cache_queries: [(); 0],
    pub redis_commands: [(); 0],
    pub queue_jobs: [(); 0],
    pub timeline_data: Vec<TimelineEvent>,
    pub log: Vec<LogEntry>,
    pub events: [(); 0],
    pub routes: [(); 0],
    pub notifications: [(); 0],
    pub views_data: [(); 0],
    pub user_data: [(); 0],
    pub http_requests: [(); 0],
    pub subrequests: [(); 0],
    pub models_actions: [(); 0],
    pub parent: Option<()>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct DatabaseQuery {
    pub query: String,
    pub bindings: [(); 0],
    pub duration: f64,
    pub connection: String,
    pub time: f64,
    pub file: String,
    pub line: u32,
    pub trace: [(); 0],
    pub model: Option<()>,
    pub tags: [(); 0],
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct LogEntry {
    pub message: String,
    pub exception: Option<()>,
    pub context: Map<String, Value>,
    pub level: &'static str,
    pub time: f64,
    pub trace: [(); 0],
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct TimelineEvent {
    pub description: String,
    pub start: f64,
    pub end: f64,
    pub duration: f64,
    pub color: &'static str,
    pub data: Option<()>,
}

pub(crate) struct Recorded {
    pub id: RequestId,
    pub time: f64,
    pub method: String,
    pub url: String,
    pub uri: String,
    pub headers: BTreeMap<String, Vec<String>>,
    pub response_status: u16,
    pub response_duration_ms: f64,
    pub database_queries: Vec<DatabaseQuery>,
    pub log: Vec<LogEntry>,
}

impl From<Recorded> for RequestMetadata {
    fn from(recorded: Recorded) -> Self {
        let queries = &recorded.database_queries;
        let count_starting_with = |keyword: &str| {
            queries
                .iter()
                .filter(|query| statement_keyword(&query.query) == keyword)
                .count()
        };
        let selects = count_starting_with("select");
        let inserts = count_starting_with("insert");
        let updates = count_starting_with("update");
        let deletes = count_starting_with("delete");
        let response_time = recorded.time + recorded.response_duration_ms / 1000.0;

        Self {
            version: 1,
            kind: REQUEST_TYPE,
            time: recorded.time,
            method: recorded.method,
            url: recorded.url,
            uri: recorded.uri,
            headers: recorded.headers,
            controller: None,
            get_data: [],
            post_data: [],
            request_data: [],
            session_data: [],
            cookies: [],
            authenticated_user: None,
            response_time,
            response_status: recorded.response_status,
            response_duration: recorded.response_duration_ms,
            memory_usage: 0,
            middleware: [],
            database_queries_count: queries.len(),
            database_slow_queries: 0,
            database_selects: selects,
            database_inserts: inserts,
            database_updates: updates,
            database_deletes: deletes,
            database_others: queries.len() - selects - inserts - updates - deletes,
            database_duration: queries.iter().map(|query| query.duration).sum(),
            cache_queries: [],
            redis_commands: [],
            queue_jobs: [],
            timeline_data: vec![TimelineEvent {
                description: "Total execution time".to_owned(),
                start: recorded.time,
                end: response_time,
                duration: recorded.response_duration_ms,
                color: "grey",
                data: None,
            }],
            log: recorded.log,
            events: [],
            routes: [],
            notifications: [],
            views_data: [],
            user_data: [],
            http_requests: [],
            subrequests: [],
            models_actions: [],
            parent: None,
            database_queries: recorded.database_queries,
            id: recorded.id,
        }
    }
}

fn statement_keyword(sql: &str) -> String {
    sql.trim_start()
        .split(|character: char| !character.is_ascii_alphabetic())
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub(crate) fn truncated(text: &str) -> String {
    if text.chars().nth(MAX_TEXT_LENGTH).is_none() {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(MAX_TEXT_LENGTH).collect();
    short.push('…');
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_statements_by_their_first_keyword() {
        assert_eq!(statement_keyword("  SELECT * FROM users"), "select");
        assert_eq!(statement_keyword("insert into users"), "insert");
        assert_eq!(statement_keyword("BEGIN"), "begin");
        assert_eq!(statement_keyword(""), "");
    }

    #[test]
    fn truncates_long_text_on_a_character_boundary() {
        let long = "é".repeat(MAX_TEXT_LENGTH + 5);

        let short = truncated(&long);

        assert_eq!(short.chars().count(), MAX_TEXT_LENGTH + 1);
        assert!(short.ends_with('…'));
        assert_eq!(truncated("short"), "short");
    }
}
