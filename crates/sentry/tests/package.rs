//! The package inside a Laravel Rust application: what reaches Sentry, and what doesn't.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::assert_is_empty,
    reason = "fixtures and helpers fail the test on bad input; is_empty reads clearer than comparing to an empty array"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use laravel::testing::prelude::*;
use sentry_laravel_rust::sentry::protocol::{
    Context, EnvelopeItem, Event, SpanStatus, Transaction,
};
use sentry_laravel_rust::sentry::test::TestTransport;
use sentry_laravel_rust::sentry::{Envelope, TracesSamplingStrategy, Transport, TransportFactory};
use sentry_laravel_rust::{Sentry, SentryConfig, SentryServiceProvider};

laravel::db::migrations!(fn migrations = "tests/app/database/migrations");

const DSN: &str = "https://public@sentry.invalid/1";

#[derive(Debug, thiserror::Error)]
#[error("the card was declined")]
struct Declined;

#[derive(Debug, thiserror::Error)]
#[error("the payment failed")]
struct PaymentFailed(#[source] Declined);

const FAILS_AT: u32 = line!() + 2;
async fn fails(Params(order): Params<u64>) -> laravel::Result<&'static str> {
    let failed: laravel::Result<()> = Err(PaymentFailed(Declined).into());
    failed.map_err(|error| error.context(format!("order {order} can't be charged")))?;

    Ok("charged")
}

async fn missing() -> laravel::Result<&'static str> {
    laravel::abort!(404);
}

async fn panics() -> &'static str {
    panic!("the disk is full")
}

async fn reports() -> &'static str {
    laravel::report(PaymentFailed(Declined));
    "carried on"
}

async fn as_user() -> laravel::Result<&'static str> {
    sentry_laravel_rust::set_user(7);
    sentry_laravel_rust::set_user_email("sara@example.com");
    laravel::context::add("tenant", "acme");

    Err(PaymentFailed(Declined).into())
}

#[derive(Queueable)]
struct ChargeOrder {
    order: i64,
}

#[job]
impl ChargeOrder {
    async fn handle(self) -> laravel::Result<()> {
        laravel::context::add("order", self.order);

        Err(PaymentFailed(Declined).into())
    }
}

async fn queues() -> laravel::Result<&'static str> {
    ChargeOrder { order: 1042 }.dispatch().await?;

    Ok("queued")
}

// A database file per test, so parallel tests don't wait for each other.
fn database_url() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);

    format!(
        "sqlite://{}/sentry-{}.sqlite?mode=rwc",
        env!("CARGO_TARGET_TMPDIR"),
        NEXT.fetch_add(1, Ordering::SeqCst)
    )
}

fn configure(transport: impl TransportFactory + 'static) -> ApplicationBuilder {
    configure_with(SentryServiceProvider::with_transport(transport))
}

fn configure_with(provider: SentryServiceProvider) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("SENTRY_DSN", DSN)
        .with_providers(|providers| {
            providers.add(provider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/orders/{order}/charge", fails);
                route.get("/missing", missing);
                route.get("/panics", panics);
                route.get("/reports", reports);
                route.get("/as-user", as_user);
                route.get("/queues", queues);
            });
        })
}

fn create(transport: &Arc<TestTransport>) -> Application {
    configure(transport.clone()).create()
}

#[track_caller]
fn only(events: Vec<Event<'static>>) -> Event<'static> {
    assert_eq!(events.len(), 1, "expected one event, got {events:#?}");

    events.into_iter().next().unwrap()
}

fn transactions(transport: &TestTransport) -> Vec<Transaction<'static>> {
    transport
        .fetch_and_clear_envelopes()
        .iter()
        .flat_map(Envelope::items)
        .filter_map(|item| match item {
            EnvelopeItem::Transaction(transaction) => Some(transaction.as_ref().clone()),
            _ => None,
        })
        .collect()
}

#[laravel::test]
async fn a_failure_is_reported_from_inside_the_request() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/orders/1042/charge").await.assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    let request = event
        .request
        .expect("the request hub's data is on the event");
    assert_eq!(request.method.as_deref(), Some("GET"));
    assert!(
        request
            .url
            .is_some_and(|url| url.path() == "/orders/1042/charge")
    );
    assert_eq!(
        event.transaction.as_deref(),
        Some("GET /orders/{order}/charge")
    );
}

#[laravel::test]
async fn a_server_error_is_an_event_with_its_causes_location_and_status() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/orders/1042/charge").await.assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    let exceptions = &event.exception.values;
    let messages: Vec<_> = exceptions
        .iter()
        .map(|exception| exception.value.as_deref().unwrap_or_default())
        .collect();
    assert_eq!(
        messages,
        [
            "the card was declined",
            "the payment failed",
            "order 1042 can't be charged",
        ]
    );
    assert_eq!(exceptions[0].ty, "Declined");
    let outermost = exceptions.last().unwrap();
    assert!(outermost.ty.ends_with("PaymentFailed"), "{}", outermost.ty);
    let mechanism = outermost.mechanism.as_ref().unwrap();
    assert_eq!(mechanism.ty, "laravel");
    assert_eq!(mechanism.handled, Some(false));
    let frame = &outermost.stacktrace.as_ref().unwrap().frames[0];
    assert!(
        frame
            .filename
            .as_deref()
            .is_some_and(|file| file.ends_with("tests/package.rs")),
        "{frame:?}"
    );
    assert_eq!(frame.lineno, Some(u64::from(FAILS_AT)));
    assert_eq!(frame.in_app, Some(true));
    assert_eq!(event.tags["status_code"], "500");
    assert_eq!(event.environment.as_deref(), Some("testing"));
}

#[laravel::test]
async fn an_expected_outcome_is_not_reported() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/missing").await.assert_not_found();

    assert!(transport.fetch_and_clear_events().is_empty());
}

#[laravel::test]
async fn a_panic_is_reported_where_it_happened() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/panics").await.assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    let exception = event.exception.values.last().unwrap();
    assert_eq!(exception.ty, "panic");
    assert_eq!(exception.value.as_deref(), Some("the disk is full"));
    assert_eq!(exception.mechanism.as_ref().unwrap().ty, "panic");
    let frame = &exception.stacktrace.as_ref().unwrap().frames[0];
    assert!(
        frame
            .filename
            .as_deref()
            .is_some_and(|file| file.ends_with("package.rs")),
        "{frame:?}"
    );
}

#[laravel::test]
async fn a_reported_error_is_sent_while_the_request_carries_on() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/reports")
        .await
        .assert_ok()
        .assert_see("carried on");

    let event = only(transport.fetch_and_clear_events());
    assert_eq!(
        event.exception.values.last().unwrap().value.as_deref(),
        Some("the payment failed")
    );
}

#[laravel::test]
async fn personal_headers_ip_and_secret_query_values_stay_out_by_default() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/orders/1042/charge?page=2&api_key=abc123")
        .header("authorization", "Bearer secret-token")
        .header("cookie", "laravel_session=abc")
        .header("x-forwarded-for", "203.0.113.9")
        .header("x-auth-token", "secret")
        .header("x-access-token", "secret")
        .header("api-key", "secret")
        .header("x-goog-api-key", "secret")
        .header("x-amz-security-token", "secret")
        .header("x-session-id", "secret")
        .header("stripe-signature", "secret")
        .header("x-hub-signature-256", "secret")
        .header(
            "referer",
            "https://shop.test/invoices?page=3&token=secret&signature=secret",
        )
        .header("user-agent", "tests")
        .await
        .assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    let request = event.request.unwrap();
    for name in [
        "authorization",
        "cookie",
        "x-forwarded-for",
        "x-auth-token",
        "x-access-token",
        "api-key",
        "x-goog-api-key",
        "x-amz-security-token",
        "x-session-id",
        "stripe-signature",
        "x-hub-signature-256",
    ] {
        assert!(!request.headers.contains_key(name), "{name} was sent");
    }
    assert!(
        request
            .headers
            .values()
            .all(|value| !value.contains("secret")),
        "{:?}",
        request.headers
    );
    assert_eq!(
        request.headers["referer"],
        "https://shop.test/invoices?page=3&token=[Filtered]&signature=[Filtered]"
    );
    assert_eq!(request.headers["user-agent"], "tests");
    assert_eq!(
        request.query_string.as_deref(),
        Some("page=2&api_key=[Filtered]")
    );
    assert!(request.url.is_some_and(|url| url.query().is_none()));
    assert!(
        event
            .user
            .is_none_or(|user| user.ip_address.is_none() && user.email.is_none())
    );
}

#[laravel::test]
async fn keys_tokens_emails_and_proxied_addresses_stay_out_by_default() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/orders/1042/charge?page=2&key=secret&jwt=secret&email=secret%40example.com")
        .header("x-cluster-client-ip", "203.0.113.9")
        .header("fly-client-ip", "203.0.113.9")
        .header("x-original-forwarded-for", "203.0.113.9")
        .header("x-user-email", "secret@example.com")
        .await
        .assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    let request = event.request.unwrap();
    assert_eq!(
        request.query_string.as_deref(),
        Some("page=2&key=[Filtered]&jwt=[Filtered]&email=[Filtered]")
    );
    let sent = format!("{:?}", request.headers);
    assert!(!sent.contains("203.0.113.9"), "{sent}");
    assert!(!sent.contains("secret"), "{sent}");
}

#[laravel::test]
async fn personal_data_is_sent_when_allowed() {
    let transport = TestTransport::new();
    let app = configure(transport.clone())
        .with_env("SENTRY_SEND_DEFAULT_PII", "true")
        .create();

    app.get("/as-user?api_key=abc123")
        .header("authorization", "Bearer secret-token")
        .header("cookie", "laravel_session=abc")
        .await
        .assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    let request = event.request.unwrap();
    assert_eq!(request.headers["authorization"], "Bearer secret-token");
    assert_eq!(request.headers["cookie"], "laravel_session=abc");
    assert_eq!(request.query_string.as_deref(), Some("api_key=abc123"));
    let user = event.user.unwrap();
    assert_eq!(user.email.as_deref(), Some("sara@example.com"));
    assert!(user.ip_address.is_some());
}

#[laravel::test]
async fn set_user_names_the_user_without_their_email_by_default() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/as-user").await.assert_server_error();

    let user = only(transport.fetch_and_clear_events()).user.unwrap();
    assert_eq!(user.id.as_deref(), Some("7"));
    assert_eq!(user.email, None);
}

#[laravel::test]
async fn context_values_are_sent_as_the_laravel_context() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/as-user").await.assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    let Some(Context::Other(values)) = event.contexts.get("laravel") else {
        panic!("no laravel context in {:#?}", event.contexts);
    };
    assert_eq!(values["tenant"], "acme");
    assert_eq!(values["user_id"], "7");
    assert!(!values.contains_key("sentry.user_email"));
}

#[laravel::test]
async fn without_a_dsn_nothing_is_sent_and_the_application_runs() {
    let transport = TestTransport::new();
    let app = configure(transport.clone())
        .with_env("SENTRY_DSN", "")
        .create();

    app.get("/reports").await.assert_ok();
    app.get("/orders/1042/charge").await.assert_server_error();
    app.command("sentry:test")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("SENTRY_DSN is not set");

    assert!(transport.fetch_and_clear_envelopes().is_empty());
    assert!(app.scope(async || Sentry::current()).await.is_none());
}

#[laravel::test]
async fn an_invalid_dsn_stops_the_application_at_boot() {
    let error = configure(TestTransport::new())
        .with_env("SENTRY_DSN", "not a dsn")
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();

    assert!(error.contains("SENTRY_DSN"), "{error}");
    assert!(!error.contains("not a dsn"), "{error}");
}

#[laravel::test]
async fn sentry_test_sends_one_event() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.command("sentry:test")
        .await
        .assert_successful()
        .assert_error_output_contains("Sent a test event to Sentry");

    let event = only(transport.fetch_and_clear_events());
    assert_eq!(
        event.message.as_deref(),
        Some("This is a test event sent from sentry-laravel-rust.")
    );
}

#[laravel::test]
async fn requests_are_traced_as_transactions_named_after_their_route() {
    let transport = TestTransport::new();
    let app = configure(transport.clone())
        .with_env("SENTRY_TRACES_SAMPLE_RATE", "1.0")
        .create();

    app.get("/orders/1042/charge").await.assert_server_error();
    app.get("/reports").await.assert_ok();

    let transactions = transactions(&transport);
    let names: Vec<_> = transactions
        .iter()
        .map(|transaction| transaction.name.as_deref().unwrap_or_default())
        .collect();
    assert_eq!(names, ["GET /orders/{order}/charge", "GET /reports"]);
    let status = |transaction: &Transaction<'_>| {
        transaction
            .contexts
            .get("trace")
            .and_then(|trace| match trace {
                Context::Trace(trace) => trace.status,
                _ => None,
            })
    };
    assert_eq!(status(&transactions[0]), Some(SpanStatus::InternalError));
    assert_eq!(status(&transactions[1]), Some(SpanStatus::Ok));
}

#[laravel::test]
async fn a_caller_cannot_force_its_request_to_be_traced() {
    let transport = TestTransport::new();
    let app = configure(transport.clone())
        .with_env("SENTRY_TRACES_SAMPLE_RATE", "1e-30")
        .create();
    let trace_id = "4bf92f3577b34da6a3ce929d0e0e4736";

    app.get("/orders/1042/charge")
        .header("sentry-trace", format!("{trace_id}-00f067aa0ba902b7-1"))
        .await
        .assert_server_error();

    let envelopes = transport.fetch_and_clear_envelopes();
    let items: Vec<_> = envelopes.iter().flat_map(Envelope::items).collect();
    assert!(
        !items
            .iter()
            .any(|item| matches!(item, EnvelopeItem::Transaction(_))),
        "the request was traced"
    );
    let Some(EnvelopeItem::Event(event)) = items
        .iter()
        .find(|item| matches!(item, EnvelopeItem::Event(_)))
    else {
        panic!("no event in {items:#?}");
    };
    let Some(Context::Trace(trace)) = event.contexts.get("trace") else {
        panic!("no trace context in {:#?}", event.contexts);
    };
    assert_eq!(trace.trace_id.to_string(), trace_id);
}

#[laravel::test]
async fn without_a_traces_sample_rate_no_transaction_is_sent() {
    let transport = TestTransport::new();
    let app = create(&transport);

    app.get("/reports").await.assert_ok();

    assert!(transactions(&transport).is_empty());
}

#[laravel::test]
async fn with_options_can_drop_events_before_they_are_sent() {
    let transport = TestTransport::new();
    let app = configure_with(
        SentryServiceProvider::with_transport(transport.clone())
            .with_options(|options| options.before_send(|_| None)),
    )
    .create();

    app.get("/orders/1042/charge").await.assert_server_error();

    assert!(transport.fetch_and_clear_events().is_empty());
}

#[laravel::test]
async fn a_traces_sampler_from_with_options_traces_without_a_sample_rate() {
    let transport = TestTransport::new();
    let app = configure_with(
        SentryServiceProvider::with_transport(transport.clone()).with_options(|options| {
            options.traces_sampler(|transaction| {
                if transaction.name().ends_with("/reports") {
                    1.0
                } else {
                    0.0
                }
            })
        }),
    )
    .create();

    app.get("/orders/1042/charge").await.assert_server_error();
    app.get("/reports").await.assert_ok();

    let names: Vec<_> = transactions(&transport)
        .into_iter()
        .filter_map(|transaction| transaction.name)
        .collect();
    assert_eq!(names, ["GET /reports"]);
}

#[laravel::test]
async fn with_options_can_keep_personal_data_out_despite_the_variable() {
    let transport = TestTransport::new();
    let app = configure_with(
        SentryServiceProvider::with_transport(transport.clone())
            .with_options(|options| options.send_default_pii(false)),
    )
    .with_env("SENTRY_SEND_DEFAULT_PII", "true")
    .create();

    app.get("/as-user")
        .header("authorization", "Bearer secret-token")
        .await
        .assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    assert!(!event.request.unwrap().headers.contains_key("authorization"));
    assert!(
        event
            .user
            .is_none_or(|user| user.email.is_none() && user.ip_address.is_none())
    );
}

#[laravel::test]
async fn with_options_can_turn_tracing_off_despite_the_variable() {
    let transport = TestTransport::new();
    let app = configure_with(
        SentryServiceProvider::with_transport(transport.clone()).with_options(|mut options| {
            options.traces_sampling_strategy = TracesSamplingStrategy::Disabled;
            options
        }),
    )
    .with_env("SENTRY_TRACES_SAMPLE_RATE", "1.0")
    .create();

    app.get("/reports").await.assert_ok();

    assert!(transactions(&transport).is_empty());
}

#[laravel::test]
async fn send_default_pii_from_with_options_sends_personal_data() {
    let transport = TestTransport::new();
    let app = configure_with(
        SentryServiceProvider::with_transport(transport.clone())
            .with_options(|options| options.send_default_pii(true)),
    )
    .create();

    app.get("/as-user")
        .header("authorization", "Bearer secret-token")
        .await
        .assert_server_error();

    let event = only(transport.fetch_and_clear_events());
    assert_eq!(
        event.request.unwrap().headers["authorization"],
        "Bearer secret-token"
    );
    assert_eq!(
        event.user.unwrap().email.as_deref(),
        Some("sara@example.com")
    );
}

#[laravel::test]
async fn breadcrumbs_from_log_lines_are_turned_off_with_their_enabled_variable() {
    let transport = TestTransport::new();
    let by_default = create(&transport);
    assert!(
        by_default
            .config()
            .section::<SentryConfig>()
            .breadcrumbs_logs
    );

    let turned_off = configure(transport)
        .with_env("SENTRY_BREADCRUMBS_LOGS_ENABLED", "false")
        .create();
    assert!(
        !turned_off
            .config()
            .section::<SentryConfig>()
            .breadcrumbs_logs
    );
}

#[laravel::test]
async fn a_job_that_fails_for_good_is_reported_with_the_job() {
    let transport = TestTransport::new();
    let app = configure(transport.clone())
        .with_migrations(migrations())
        .with_env("DB_CONNECTION", "sqlite")
        .with_env("DATABASE_URL", database_url())
        .with_env("QUEUE_CONNECTION", "database")
        .refresh_database()
        .create();

    app.get("/queues").await.assert_ok();
    assert!(transport.fetch_and_clear_events().is_empty());

    app.command("queue:work --stop-when-empty").await;

    let event = only(transport.fetch_and_clear_events());
    assert!(
        event.tags["job.name"].ends_with("ChargeOrder"),
        "{:?}",
        event.tags
    );
    assert_eq!(event.tags["job.queue"], "default");
    assert_eq!(event.tags["job.connection"], "database");
    assert!(
        event
            .transaction
            .is_some_and(|name| name.ends_with("ChargeOrder"))
    );
    let Some(Context::Other(job)) = event.contexts.get("job") else {
        panic!("no job context in {:#?}", event.contexts);
    };
    assert_eq!(job["attempt"], 1);
    let Some(Context::Other(values)) = event.contexts.get("laravel") else {
        panic!("no laravel context in {:#?}", event.contexts);
    };
    assert_eq!(values["order"], 1042);
    assert!(event.request.is_none());
}

#[derive(Debug, Default)]
struct ClosingTransport {
    closed: AtomicBool,
}

impl Transport for ClosingTransport {
    fn send_envelope(&self, _: Envelope) {}

    fn shutdown(&self, _: Duration) -> bool {
        self.closed.store(true, Ordering::SeqCst);
        true
    }
}

#[laravel::test]
async fn dropping_the_application_closes_the_client_so_queued_events_are_sent() {
    let transport = Arc::new(ClosingTransport::default());
    let app = configure(transport.clone()).create();
    app.boot().await.unwrap();

    drop(app);

    assert!(transport.closed.load(Ordering::SeqCst));
}
