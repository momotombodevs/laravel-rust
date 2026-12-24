//! Breadcrumbs of queued jobs. The test installs the process's logger and binds Sentry's
//! process-wide hub, as an application does when it runs, so it has a test binary of its own.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "fixtures and helpers fail the test on bad input"
)]

use std::time::Duration;

use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use laravel::testing::prelude::*;
use sentry_laravel_rust::SentryServiceProvider;
use sentry_laravel_rust::sentry::protocol::Event;
use sentry_laravel_rust::sentry::test::TestTransport;

laravel::db::migrations!(fn migrations = "tests/app/database/migrations");

#[derive(Debug, thiserror::Error)]
#[error("the email can't be sent")]
struct NotSent;

#[derive(Queueable)]
struct SendInvoice {
    to: String,
    fails: bool,
}

#[job]
impl SendInvoice {
    async fn handle(self) -> laravel::Result<()> {
        tracing::info!("sending an invoice to {}", self.to);
        laravel::task::sleep(Duration::from_millis(5)).await;
        tracing::info!("still sending to {}", self.to);

        if self.fails {
            return Err(NotSent.into());
        }
        Ok(())
    }
}

async fn queue_invoices() -> laravel::Result<&'static str> {
    for (to, fails) in [
        ("ana", false),
        ("luis", true),
        ("eva", false),
        ("sara", true),
    ] {
        SendInvoice {
            to: to.to_owned(),
            fails,
        }
        .dispatch()
        .await?;
    }

    Ok("queued")
}

async fn send_now() -> laravel::Result<&'static str> {
    tracing::info!("before the job");
    SendInvoice {
        to: "ana".to_owned(),
        fails: true,
    }
    .dispatch_sync()
    .await?;

    Ok("sent")
}

fn breadcrumbs(event: &Event<'_>) -> Vec<String> {
    event
        .breadcrumbs
        .iter()
        .filter_map(|breadcrumb| breadcrumb.message.clone())
        .filter(|message| !message.starts_with("Job "))
        .collect()
}

#[laravel::test]
async fn an_event_has_the_breadcrumbs_of_its_own_job() {
    let transport = TestTransport::new();
    let options_transport = transport.clone();
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_migrations(migrations())
        .with_env("DB_CONNECTION", "sqlite")
        .with_env(
            "DATABASE_URL",
            format!(
                "sqlite://{}/sentry-breadcrumbs.sqlite?mode=rwc",
                env!("CARGO_TARGET_TMPDIR")
            ),
        )
        .with_env("QUEUE_CONNECTION", "database")
        .with_env("SENTRY_DSN", "https://public@sentry.invalid/1")
        .with_providers(|providers| {
            providers.add(
                SentryServiceProvider::new().with_options(move |mut options| {
                    options.transport = Some(std::sync::Arc::new(options_transport.clone()));
                    options
                }),
            );
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/queue-invoices", queue_invoices);
                route.get("/send-now", send_now);
            });
        })
        .refresh_database()
        .create();
    let _logger = app.init_logging().unwrap();

    for work in [
        "queue:work --stop-when-empty",
        "queue:work --stop-when-empty --concurrency 4",
    ] {
        app.get("/queue-invoices").await.assert_ok();
        app.command(work).await;

        let events = transport.fetch_and_clear_events();
        let mut of_jobs = events.iter().map(breadcrumbs).collect::<Vec<_>>();
        of_jobs.sort();
        assert_eq!(
            of_jobs,
            [
                ["sending an invoice to luis", "still sending to luis"],
                ["sending an invoice to sara", "still sending to sara"],
            ],
            "{work}"
        );
    }

    // A job that runs inline is part of the request: its error is the request's.
    app.get("/send-now").await.assert_server_error();

    let events = transport.fetch_and_clear_events();
    assert_eq!(events.len(), 1, "{events:#?}");
    assert_eq!(
        breadcrumbs(&events[0]),
        [
            "before the job",
            "sending an invoice to ana",
            "still sending to ana"
        ]
    );
    assert!(events[0].request.is_some());
}
