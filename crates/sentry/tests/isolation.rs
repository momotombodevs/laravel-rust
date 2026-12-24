//! Breadcrumbs of work that outlives a request or runs outside one. The test installs the process's
//! logger and binds Sentry's process-wide hub, as an application does when it runs, so it has a
//! test binary of its own.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "fixtures and helpers fail the test on bad input"
)]

use std::sync::Arc;
use std::time::Duration;

use laravel::http::Streamed;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use sentry_laravel_rust::SentryServiceProvider;
use sentry_laravel_rust::sentry::protocol::Event;
use sentry_laravel_rust::sentry::test::TestTransport;

const TOKEN: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b";

#[derive(Debug, thiserror::Error)]
#[error("the report can't be built")]
struct NotBuilt;

async fn build_report() -> laravel::Result<()> {
    tracing::info!("building the report");
    laravel::task::sleep(Duration::from_millis(5)).await;

    Err(NotBuilt.into())
}

async fn reset_password() -> &'static str {
    "ok"
}

async fn start_report() -> laravel::Result<&'static str> {
    tracing::info!("before the background work");
    laravel::task::background(build_report())?;

    Ok("started")
}

async fn stream_report() -> Streamed {
    tracing::info!("before the stream");

    Streamed::channel(|sender| async move {
        sender.send("first").await?;
        build_report().await
    })
}

async fn finish_report() -> &'static str {
    tracing::info!("before the callback");
    laravel::context::on_finish(build_report);

    "finished"
}

fn breadcrumbs(event: &Event<'static>) -> Vec<String> {
    event
        .breadcrumbs
        .iter()
        .filter_map(|breadcrumb| breadcrumb.message.clone())
        .collect()
}

/// The one event sent within a second.
async fn event(transport: &TestTransport) -> Event<'static> {
    for _ in 0..100 {
        let mut events = transport.fetch_and_clear_events();
        if let Some(event) = events.pop() {
            assert!(events.is_empty(), "{events:#?}");
            return event;
        }
        laravel::task::sleep(Duration::from_millis(10)).await;
    }
    panic!("no event was sent");
}

#[laravel::test]
async fn an_event_has_no_breadcrumbs_of_other_work() {
    let transport = TestTransport::new();
    let options_transport = transport.clone();
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        // The framework logs each request, with its path, in the `local` environment.
        .with_env("APP_ENV", "local")
        .with_env("SENTRY_DSN", "https://public@sentry.invalid/1")
        // Tracing switches hubs too, so both have to agree.
        .with_env("SENTRY_TRACES_SAMPLE_RATE", "1.0")
        .with_providers(|providers| {
            providers.add(
                SentryServiceProvider::new().with_options(move |mut options| {
                    options.transport = Some(Arc::new(options_transport.clone()));
                    options
                }),
            );
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/reset-password/{token}", reset_password);
                route.get("/start-report", start_report);
                route.get("/stream-report", stream_report);
                route.get("/finish-report", finish_report);
            });
        })
        .with_schedule(|schedule, _| {
            schedule.call(build_report).every_minute();
        })
        .create();
    let _logger = app.init_logging().unwrap();
    let reset_password = format!("/reset-password/{TOKEN}");

    app.get(&reset_password).await.assert_ok();
    app.get("/start-report").await.assert_ok();
    let background = event(&transport).await;
    app.get(&reset_password).await.assert_ok();
    app.command("schedule:run").await;
    let scheduled = event(&transport).await;
    app.get(&reset_password).await.assert_ok();
    app.get("/stream-report").await.assert_body_failed();
    let streamed = event(&transport).await;
    app.get(&reset_password).await.assert_ok();
    app.get("/finish-report").await.assert_ok();
    let finished = event(&transport).await;

    assert_eq!(
        [&background, &scheduled, &streamed, &finished].map(breadcrumbs),
        [
            vec!["building the report"],
            vec!["building the report"],
            vec!["before the stream", "building the report"],
            vec!["before the callback", "building the report"],
        ]
    );
    assert!(background.request.is_none());
    assert!(scheduled.request.is_none());
    assert!(streamed.request.is_some());
    assert!(finished.request.is_some());
}
