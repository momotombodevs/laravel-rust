use std::error::Error as StdError;

use sentry::protocol::{self, Event, Exception, Frame, Level, Mechanism, Stacktrace, User, Values};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub(crate) const USER_ID_KEYS: [&str; 3] = ["user_id", "user.id", "auth.id"];
pub(crate) const USER_EMAIL_KEY: &str = "sentry.user_email";
pub(crate) const JOB_KEY: &str = "sentry.job";

const PANIC_TYPE_SUFFIX: &str = "errors::panic::Panic";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct JobDetails {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) connection: String,
    pub(crate) queue: String,
    pub(crate) attempt: u32,
}

pub(crate) fn from_error(error: &laravel::Error) -> Event<'static> {
    let panic = error.type_name().ends_with(PANIC_TYPE_SUFFIX);
    let message = error
        .chain()
        .next()
        .map_or_else(|| error.to_string(), ToString::to_string);
    let outermost = if panic {
        panic_exception(&message)
    } else {
        Exception {
            ty: error_type(error),
            value: Some(message),
            stacktrace: error
                .location()
                .map(|location| stacktrace(location.file(), location.line(), location.column())),
            ..Exception::default()
        }
    };

    let causes = error.chain().skip(1).map(|cause| Exception {
        ty: cause_type(cause),
        value: Some(cause.to_string()),
        ..Exception::default()
    });
    let mut exceptions: Vec<Exception> = std::iter::once(outermost).chain(causes).collect();
    exceptions.reverse();
    if let Some(last) = exceptions.last_mut() {
        last.mechanism = Some(Mechanism {
            ty: if panic { "panic" } else { "laravel" }.to_owned(),
            handled: Some(false),
            ..Mechanism::default()
        });
    }

    let mut event = Event {
        exception: Values::from(exceptions),
        level: if panic { Level::Fatal } else { Level::Error },
        ..Event::default()
    };
    event.tags.insert(
        "status_code".to_owned(),
        error.status().as_u16().to_string(),
    );
    event
}

pub(crate) fn add_context(
    event: &mut Event<'static>,
    values: Map<String, Value>,
    email: Option<String>,
    job: Option<JobDetails>,
) {
    let id = USER_ID_KEYS
        .iter()
        .find_map(|key| values.get(*key))
        .and_then(|id| match id {
            Value::String(id) => Some(id.clone()),
            Value::Number(id) => Some(id.to_string()),
            _ => None,
        });
    if id.is_some() || email.is_some() {
        event.user = Some(User {
            id,
            email,
            ..User::default()
        });
    }

    if !values.is_empty() {
        event.contexts.insert(
            "laravel".to_owned(),
            protocol::Context::Other(values.into_iter().collect()),
        );
    }

    if let Some(job) = job {
        event.tags.insert("job.name".to_owned(), job.name.clone());
        event.tags.insert("job.queue".to_owned(), job.queue.clone());
        event
            .tags
            .insert("job.connection".to_owned(), job.connection.clone());
        event.transaction.get_or_insert_with(|| job.name.clone());
        let details = [
            ("id", Value::from(job.id)),
            ("name", Value::from(job.name)),
            ("connection", Value::from(job.connection)),
            ("queue", Value::from(job.queue)),
            ("attempt", Value::from(job.attempt)),
        ];
        event.contexts.insert(
            "job".to_owned(),
            protocol::Context::Other(
                details
                    .into_iter()
                    .map(|(key, value)| (key.to_owned(), value))
                    .collect(),
            ),
        );
    }
}

fn error_type(error: &laravel::Error) -> String {
    match error.type_name() {
        "anyhow::Error" => error
            .chain()
            .last()
            .map_or_else(|| "Error".to_owned(), cause_type),
        name => name.to_owned(),
    }
}

fn cause_type(cause: &(dyn StdError + 'static)) -> String {
    if cause.is::<std::io::Error>() {
        return "std::io::Error".to_owned();
    }
    let debug = format!("{cause:?}");
    if debug == format!("{:?}", cause.to_string()) {
        return "Error".to_owned();
    }
    sentry::parse_type_from_debug(&debug).to_owned()
}

// The framework writes a caught panic as `panic at src/x.rs:3:9: the message`.
fn panic_exception(message: &str) -> Exception {
    let parsed = message
        .strip_prefix("panic at ")
        .and_then(|rest| rest.split_once(": "))
        .and_then(|(location, message)| {
            let mut parts = location.rsplitn(3, ':');
            let column = parts.next()?.parse().ok()?;
            let line = parts.next()?.parse().ok()?;
            let file = parts.next()?;
            Some((stacktrace(file, line, column), message))
        });

    match parsed {
        Some((stacktrace, message)) => Exception {
            ty: "panic".to_owned(),
            value: Some(message.to_owned()),
            stacktrace: Some(stacktrace),
            ..Exception::default()
        },
        None => Exception {
            ty: "panic".to_owned(),
            value: Some(
                message
                    .strip_prefix("panic: ")
                    .unwrap_or(message)
                    .to_owned(),
            ),
            ..Exception::default()
        },
    }
}

fn stacktrace(file: &str, line: u32, column: u32) -> Stacktrace {
    Stacktrace {
        frames: vec![Frame {
            filename: Some(file.to_owned()),
            lineno: Some(u64::from(line)),
            colno: Some(u64::from(column)),
            in_app: Some(true),
            ..Frame::default()
        }],
        ..Stacktrace::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, thiserror::Error)]
    #[error("the card was declined")]
    struct Declined;

    #[test]
    fn a_caught_panic_points_to_where_it_happened() {
        let exception = panic_exception("panic at src/http/orders.rs:42:9: index out of bounds: 3");

        assert_eq!(exception.ty, "panic");
        assert_eq!(exception.value.as_deref(), Some("index out of bounds: 3"));
        let frame = &exception.stacktrace.unwrap().frames[0];
        assert_eq!(frame.filename.as_deref(), Some("src/http/orders.rs"));
        assert_eq!(frame.lineno, Some(42));
        assert_eq!(frame.colno, Some(9));
    }

    #[test]
    fn a_panic_without_a_location_keeps_its_message() {
        let exception = panic_exception("panic: the disk is full");

        assert_eq!(exception.value.as_deref(), Some("the disk is full"));
        assert!(exception.stacktrace.is_none());
    }

    #[test]
    fn causes_are_named_by_their_type() {
        assert_eq!(cause_type(&Declined), "Declined");
        assert_eq!(cause_type(&std::io::Error::other("full")), "std::io::Error");
    }

    #[test]
    fn the_user_comes_from_the_context_in_the_order_of_its_keys() {
        let mut event = Event::default();
        let mut values = Map::new();
        values.insert("auth.id".to_owned(), Value::from("later"));
        values.insert("user_id".to_owned(), Value::from(7));

        add_context(&mut event, values, None, None);

        let user = event.user.unwrap();
        assert_eq!(user.id.as_deref(), Some("7"));
        assert_eq!(user.email, None);
        assert!(event.contexts.contains_key("laravel"));
    }

    #[test]
    fn a_job_names_the_event_and_tags_it() {
        let mut event = Event::default();
        let job = JobDetails {
            id: "01J".to_owned(),
            name: "app::ChargeOrder".to_owned(),
            connection: "database".to_owned(),
            queue: "default".to_owned(),
            attempt: 3,
        };

        add_context(&mut event, Map::new(), None, Some(job));

        assert_eq!(event.transaction.as_deref(), Some("app::ChargeOrder"));
        assert_eq!(event.tags["job.queue"], "default");
        assert!(event.user.is_none());
        assert!(!event.contexts.contains_key("laravel"));
        assert!(event.contexts.contains_key("job"));
    }
}
