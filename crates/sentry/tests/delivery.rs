//! Delivery over HTTP, against a local server that answers, fails or never answers.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "fixtures and helpers fail the test on bad input"
)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

use laravel::prelude::*;
use laravel::testing::prelude::*;
use sentry_laravel_rust::sentry::ClientOptions;
use sentry_laravel_rust::sentry::protocol::Level;
use sentry_laravel_rust::{Sentry, SentryServiceProvider};

const SHUTDOWN_TIMEOUT: Duration = Duration::from_millis(300);

// How long a reply that never comes keeps its connection open: longer than any test waits, so a
// regression fails the tests instead of hanging them.
const NEVER: Duration = Duration::from_secs(15);

// Well above `SHUTDOWN_TIMEOUT`, and well below `NEVER`.
const PATIENCE: Duration = Duration::from_secs(4);

#[derive(Clone, Copy)]
enum Reply {
    Status(u16),
    Never,
}

/// A Sentry server that gives its connections these replies, the last one to all that follow.
/// Returns its DSN and the bodies it answered.
fn sentry_server(replies: &'static [Reply]) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (received, bodies) = channel();

    thread::spawn(move || {
        for (index, stream) in listener.incoming().enumerate() {
            let stream = stream.unwrap();
            match replies.get(index).or(replies.last()).unwrap() {
                Reply::Status(status) => {
                    let _ = received.send(answer(stream, *status));
                }
                Reply::Never => {
                    thread::spawn(move || {
                        thread::sleep(NEVER);
                        drop(stream);
                    });
                }
            }
        }
    });

    (format!("http://public@127.0.0.1:{port}/1"), bodies)
}

fn answer(stream: TcpStream, status: u16) -> String {
    let mut reader = BufReader::new(stream);
    let mut length = 0;
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim().to_ascii_lowercase();
        if let Some(value) = line.strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        if line.is_empty() {
            break;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    write!(
        reader.get_mut(),
        "HTTP/1.1 {status} Test\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}"
    )
    .unwrap();

    String::from_utf8_lossy(&body).into_owned()
}

fn create(
    dsn: &str,
    options: impl Fn(ClientOptions) -> ClientOptions + Send + Sync + 'static,
) -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("SENTRY_DSN", dsn)
        .with_providers(|providers| {
            providers.add(SentryServiceProvider::new().with_options(options));
        })
        .create()
}

async fn sentry(app: &Application) -> Sentry {
    app.boot().await.unwrap();

    app.scope(async || Sentry::current()).await.unwrap()
}

/// Runs `work` on a thread of its own, so a test fails instead of hanging with it.
fn within<T: Send + 'static>(
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (done, result) = channel();
    thread::spawn(move || {
        let _ = done.send(work());
    });

    result.recv_timeout(limit).ok()
}

#[laravel::test]
async fn the_application_stops_when_sentry_never_answers() {
    let (dsn, _) = sentry_server(&[Reply::Never]);
    let app = create(&dsn, |options| options.shutdown_timeout(SHUTDOWN_TIMEOUT));
    sentry(&app)
        .await
        .capture_message("the last words", Level::Error);

    assert!(within(PATIENCE, move || drop(app)).is_some());
}

#[laravel::test]
async fn flush_keeps_to_its_timeout_when_the_queue_is_full() {
    let (dsn, _) = sentry_server(&[Reply::Never]);
    let app = create(&dsn, |options| {
        options
            .shutdown_timeout(SHUTDOWN_TIMEOUT)
            .transport_channel_capacity(1)
    });
    let sentry = sentry(&app).await;
    for _ in 0..5 {
        sentry.capture_message("one too many", Level::Error);
    }

    let delivered = within(PATIENCE, move || sentry.flush(SHUTDOWN_TIMEOUT));

    assert_eq!(delivered, Some(false));
}

#[laravel::test]
async fn an_event_sentry_never_answers_does_not_hold_back_the_next_ones() {
    let (dsn, bodies) = sentry_server(&[Reply::Never, Reply::Status(200)]);
    let app = create(&dsn, |options| options.shutdown_timeout(SHUTDOWN_TIMEOUT));
    let sentry = sentry(&app).await;
    sentry.capture_message("never answered", Level::Error);
    sentry.capture_message("the next one", Level::Error);

    let body = bodies.recv_timeout(Duration::from_secs(10)).unwrap();

    assert!(body.contains("the next one"), "{body}");
}

#[laravel::test]
async fn sentry_test_succeeds_once_sentry_accepts_the_event() {
    let (dsn, bodies) = sentry_server(&[Reply::Status(200)]);
    let app = create(&dsn, |options| options.shutdown_timeout(SHUTDOWN_TIMEOUT));

    app.command("sentry:test")
        .await
        .assert_successful()
        .assert_error_output_contains("Sent a test event to Sentry");

    let body = bodies.recv_timeout(PATIENCE).unwrap();
    assert!(body.contains("This is a test event"), "{body}");
}

#[laravel::test]
async fn sentry_test_fails_with_the_status_of_a_server_that_refuses_the_event() {
    for status in [403, 429, 500] {
        let (dsn, _bodies) = sentry_server(match status {
            403 => &[Reply::Status(403)],
            429 => &[Reply::Status(429)],
            _ => &[Reply::Status(500)],
        });
        let app = create(&dsn, |options| options.shutdown_timeout(SHUTDOWN_TIMEOUT));

        app.command("sentry:test")
            .await
            .assert_exit_code(1)
            .assert_error_output_contains(&status.to_string())
            .assert_error_output_missing("Sent a test event");
    }
}

#[laravel::test]
async fn sentry_test_fails_when_nothing_listens_at_the_dsn() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let app = create(&format!("http://public@127.0.0.1:{port}/1"), |options| {
        options.shutdown_timeout(SHUTDOWN_TIMEOUT)
    });

    app.command("sentry:test")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("Check the DSN and the network")
        .assert_error_output_missing("Sent a test event");
}
