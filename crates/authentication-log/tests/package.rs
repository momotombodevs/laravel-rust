//! Integration tests: a test application that calls the package from its login and logout
//! handlers, on an in-memory SQLite database.

use std::sync::{Arc, Mutex};

use laravel::foundation::ApplicationBuilder;
use laravel::mail::Address;
use laravel::notification;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel_authentication_log::{
    AuthenticationLog, AuthenticationLogRecipients, AuthenticationLogServiceProvider, FailedLogin,
    NewDevice, Recipient,
};

const TABLE: &str = "authentication_log_entries";
const LAPTOP: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 14_0) Firefox/133.0";
const PHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Safari/605.1";
const OFFICE: [u8; 4] = [203, 0, 113, 7];
const HOME: [u8; 4] = [198, 51, 100, 20];

fn address(user_id: i64) -> Address {
    Address::new(format!("user{user_id}@example.com"))
}

fn recipient(user_id: i64) -> Recipient {
    Recipient::new(address(user_id))
}

async fn login(Params(user_id): Params<i64>, request: Request) -> laravel::Result<&'static str> {
    AuthenticationLog::login(&request, user_id).await?;

    Ok("signed in")
}

async fn failed(Params(user_id): Params<i64>, request: Request) -> laravel::Result<&'static str> {
    AuthenticationLog::failed(&request, Some(user_id)).await?;

    Ok("failed")
}

async fn failed_for_unknown_account(request: Request) -> laravel::Result<&'static str> {
    AuthenticationLog::failed(&request, None).await?;

    Ok("failed")
}

async fn logout(Params(user_id): Params<i64>, request: Request) -> laravel::Result<&'static str> {
    AuthenticationLog::logout(&request, user_id).await?;

    Ok("signed out")
}

fn without_recipients() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
            ("QUEUE_CONNECTION", "sync"),
            ("MAIL_MAILER", "log"),
        ])
        .refresh_database()
        .with_providers(|providers| {
            providers.add(AuthenticationLogServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/login/{user}", login);
                route.post("/failed/{user}", failed);
                route.post("/failed", failed_for_unknown_account);
                route.post("/logout/{user}", logout);
            });
        })
}

fn configure() -> ApplicationBuilder {
    without_recipients().with_services(|app| {
        app.instance(AuthenticationLogRecipients::new(|user_id| async move {
            Ok(Some(address(user_id)))
        }));
    })
}

fn create() -> Application {
    configure().create()
}

async fn sign_in(app: &Application, user_id: i64, ip: [u8; 4], user_agent: &str) {
    post_from(app, &format!("/login/{user_id}"), ip, user_agent).await;
}

async fn post_from(app: &Application, path: &str, ip: [u8; 4], user_agent: &str) {
    app.post(path)
        .with_ip(ip)
        .header("user-agent", user_agent)
        .await
        .assert_ok();
}

#[laravel::test(app = create)]
async fn login_stores_the_ip_address_and_user_agent_of_the_request(app: Application) {
    sign_in(&app, 7, OFFICE, LAPTOP).await;

    app.assert_database_has(
        TABLE,
        json!({
            "user_id": 7,
            "ip_address": "203.0.113.7",
            "user_agent": LAPTOP,
            "login_successful": true,
            "logout_at": null,
        }),
    )
    .await;

    let entries = AuthenticationLog::for_user(7, 10).await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].ip_address.to_string(), "203.0.113.7");
    assert_eq!(
        AuthenticationLog::last_login_at(7).await.unwrap(),
        Some(entries[0].login_at)
    );
}

#[laravel::test]
async fn the_forwarded_address_counts_only_from_a_trusted_proxy() {
    let app = configure()
        .with_middleware(|middleware, _| {
            middleware.trust_proxies([std::net::IpAddr::from(OFFICE).to_string()]);
        })
        .create();
    app.scope(async || {
        for (proxy, stored) in [(OFFICE, "192.0.2.9"), (HOME, "198.51.100.20")] {
            app.post("/login/7")
                .with_ip(proxy)
                .header("x-forwarded-for", "1.2.3.4, 192.0.2.9")
                .await
                .assert_ok();

            let latest = AuthenticationLog::for_user(7, 1).await.unwrap().remove(0);
            assert_eq!(latest.ip_address.to_string(), stored);
            app.travel(1.minute());
        }
    })
    .await;
}

#[laravel::test(app = create)]
async fn failed_stores_an_unsuccessful_attempt(app: Application) {
    post_from(&app, "/failed/7", OFFICE, LAPTOP).await;
    app.post("/failed").with_ip(HOME).await.assert_ok();

    app.assert_database_has(
        TABLE,
        json!({ "user_id": 7, "ip_address": "203.0.113.7", "login_successful": false }),
    )
    .await;
    app.assert_database_has(
        TABLE,
        json!({ "user_id": null, "ip_address": "198.51.100.20", "user_agent": "", "login_successful": false }),
    )
    .await;
    assert_eq!(AuthenticationLog::last_login_at(7).await.unwrap(), None);
}

#[laravel::test(app = create)]
async fn logout_closes_only_the_latest_open_entry_of_the_same_device(app: Application) {
    sign_in(&app, 7, OFFICE, LAPTOP).await;
    app.travel(1.minute());
    sign_in(&app, 7, OFFICE, PHONE).await;
    app.travel(1.minute());
    sign_in(&app, 7, OFFICE, LAPTOP).await;
    app.travel(1.minute());
    sign_in(&app, 8, OFFICE, LAPTOP).await;

    post_from(&app, "/logout/7", OFFICE, LAPTOP).await;

    let entries = AuthenticationLog::for_user(7, 10).await.unwrap();
    let closed: Vec<bool> = entries
        .iter()
        .map(|entry| entry.logout_at.is_some())
        .collect();
    assert_eq!(closed, [true, false, false], "newest first");
    assert_eq!(entries[0].user_agent, LAPTOP);
    assert!(
        AuthenticationLog::for_user(8, 10).await.unwrap()[0]
            .logout_at
            .is_none()
    );
}

#[laravel::test(app = create)]
async fn logout_without_an_open_entry_changes_nothing(app: Application) {
    post_from(&app, "/failed/7", OFFICE, LAPTOP).await;

    post_from(&app, "/logout/7", OFFICE, LAPTOP).await;

    app.assert_database_missing(
        TABLE,
        json!({ "logout_at": null, "login_successful": true }),
    )
    .await;
    app.assert_database_has(TABLE, json!({ "user_id": 7, "logout_at": null }))
        .await;
}

#[laravel::test(app = create)]
async fn a_new_device_is_notified_but_not_the_first_login_or_a_known_device(app: Application) {
    let notifications = notification::fake();

    sign_in(&app, 7, OFFICE, LAPTOP).await;
    notifications.assert_nothing_sent();

    sign_in(&app, 7, OFFICE, PHONE).await;
    notifications.assert_sent_to_where::<NewDevice>(&recipient(7), |sent| {
        let mail = sent.mail().unwrap();
        let text = mail.text().unwrap();

        sent.notification().user_agent == PHONE
            && sent.notification().ip_address.to_string() == "203.0.113.7"
            && mail.subject() == "New sign-in to your account"
            && text.contains("Browser: Safari on iPhone\n")
            && text.contains("203.0.113.7")
    });

    sign_in(&app, 7, OFFICE, PHONE).await;
    sign_in(&app, 7, OFFICE, LAPTOP).await;
    notifications.assert_sent_times::<NewDevice>(1);
}

#[laravel::test(app = create)]
async fn a_browser_update_is_the_same_device(app: Application) {
    let notifications = notification::fake();

    for (before, after) in [
        (LAPTOP, LAPTOP.replace("133.0", "134.0.1")),
        (
            PHONE,
            PHONE.replace("18_0", "18_1").replace("605.1", "605.2"),
        ),
    ] {
        sign_in(&app, 7, OFFICE, before).await;
        let sent = notifications.sent::<NewDevice>().len();

        sign_in(&app, 7, OFFICE, &after).await;
        assert_eq!(notifications.sent::<NewDevice>().len(), sent, "{after}");

        post_from(&app, "/logout/7", OFFICE, before).await;
        let latest = AuthenticationLog::for_user(7, 1).await.unwrap().remove(0);
        assert_eq!(latest.user_agent, after);
        assert!(latest.logout_at.is_some(), "{after}");
    }
}

#[laravel::test(app = create)]
async fn another_ip_address_with_a_known_browser_is_a_new_device(app: Application) {
    let notifications = notification::fake();

    sign_in(&app, 7, OFFICE, LAPTOP).await;
    sign_in(&app, 7, HOME, LAPTOP).await;

    notifications.assert_sent_to::<NewDevice>(&recipient(7));
    notifications.assert_not_sent_to::<NewDevice>(&recipient(8));
}

#[laravel::test(app = create)]
async fn failed_attempts_do_not_count_as_known_devices(app: Application) {
    let notifications = notification::fake();

    sign_in(&app, 7, OFFICE, LAPTOP).await;
    post_from(&app, "/failed/7", HOME, PHONE).await;
    sign_in(&app, 7, HOME, PHONE).await;

    notifications.assert_sent_times::<NewDevice>(1);
    notifications.assert_not_sent::<FailedLogin>();
}

#[laravel::test]
async fn new_device_notifications_can_be_turned_off() {
    let app = configure()
        .with_env("AUTHENTICATION_LOG_NOTIFY_NEW_DEVICE", "false")
        .create();
    app.scope(async || {
        let notifications = notification::fake();

        sign_in(&app, 7, OFFICE, LAPTOP).await;
        sign_in(&app, 7, HOME, PHONE).await;

        notifications.assert_nothing_sent();
    })
    .await;
}

#[laravel::test]
async fn failed_logins_are_notified_when_turned_on() {
    let app = configure()
        .with_env("AUTHENTICATION_LOG_NOTIFY_FAILED", "true")
        .create();
    app.scope(async || {
        let notifications = notification::fake();

        post_from(&app, "/failed/7", HOME, PHONE).await;
        app.post("/failed").with_ip(HOME).await.assert_ok();

        notifications.assert_sent_to_where::<FailedLogin>(&recipient(7), |sent| {
            sent.mail()
                .is_some_and(|mail| mail.subject() == "Failed sign-in to your account")
        });
        notifications.assert_sent_times::<FailedLogin>(1);
    })
    .await;
}

#[laravel::test]
async fn emails_never_repeat_what_the_client_wrote() {
    let app = configure()
        .with_env("AUTHENTICATION_LOG_NOTIFY_FAILED", "true")
        .create();
    app.scope(async || {
        let notifications = notification::fake();

        let bait = "Your account is locked. Restore it at https://evil.example/x";
        post_from(&app, "/failed/7", HOME, bait).await;

        notifications.assert_sent_to_where::<FailedLogin>(&recipient(7), |sent| {
            let mail = sent.mail().unwrap();
            let text = mail.text().unwrap();
            sent.notification().user_agent == bait
                && text.contains("Browser: Unknown\n")
                && !text.contains("evil")
        });
    })
    .await;
}

#[laravel::test]
async fn a_failed_login_email_that_is_not_sent_does_not_use_up_the_window() {
    let lookups = Arc::new(Mutex::new(0));
    let app = without_recipients()
        .with_env("AUTHENTICATION_LOG_NOTIFY_FAILED", "true")
        .with_services(move |app| {
            app.instance(AuthenticationLogRecipients::new(move |user_id| {
                let mut lookups = lookups.lock().unwrap();
                *lookups += 1;
                let down = *lookups == 1;
                async move {
                    if down {
                        return Err(laravel::abort_with(500, "the user directory is down"));
                    }
                    Ok(Some(address(user_id)))
                }
            }));
        })
        .create();
    app.scope(async || {
        let notifications = notification::fake();

        post_from(&app, "/failed/7", HOME, PHONE).await;
        notifications.assert_nothing_sent();

        post_from(&app, "/failed/7", HOME, PHONE).await;
        post_from(&app, "/failed/7", HOME, PHONE).await;
        notifications.assert_sent_times::<FailedLogin>(1);
    })
    .await;
}

#[laravel::test]
async fn failed_login_emails_are_sent_at_most_once_per_window() {
    let app = configure()
        .with_envs([
            ("AUTHENTICATION_LOG_NOTIFY_FAILED", "true"),
            ("AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW", "60"),
        ])
        .create();
    app.scope(async || {
        let notifications = notification::fake();

        app.post("/failed/7").with_ip(HOME).await.assert_ok();
        app.post("/failed/7").with_ip(HOME).await.assert_ok();
        app.post("/failed/8").with_ip(HOME).await.assert_ok();

        assert_eq!(notifications.sent::<FailedLogin>().len(), 2);

        app.travel(61.minutes());
        app.post("/failed/7").with_ip(HOME).await.assert_ok();

        assert_eq!(notifications.sent::<FailedLogin>().len(), 3);
        app.assert_database_count(TABLE, 4).await;
    })
    .await;
}

#[laravel::test]
async fn a_zero_failed_notify_window_skips_the_email_but_not_the_entry() {
    let app = configure()
        .with_envs([
            ("AUTHENTICATION_LOG_NOTIFY_FAILED", "true"),
            ("AUTHENTICATION_LOG_FAILED_NOTIFY_WINDOW", "0"),
        ])
        .create();
    app.scope(async || {
        let notifications = notification::fake();

        app.post("/failed/7").with_ip(HOME).await.assert_ok();

        notifications.assert_nothing_sent();
        app.assert_database_count(TABLE, 1).await;
    })
    .await;
}

#[laravel::test(app = create)]
async fn failed_logins_are_not_notified_by_default(app: Application) {
    let notifications = notification::fake();

    app.post("/failed/7").with_ip(HOME).await.assert_ok();

    notifications.assert_nothing_sent();
}

#[laravel::test]
async fn without_recipients_nobody_is_notified() {
    let app = without_recipients().create();
    app.scope(async || {
        let notifications = notification::fake();

        sign_in(&app, 7, OFFICE, LAPTOP).await;
        sign_in(&app, 7, HOME, PHONE).await;

        notifications.assert_nothing_sent();
        app.assert_database_count(TABLE, 2).await;
    })
    .await;
}

#[laravel::test]
async fn a_failing_recipient_lookup_does_not_fail_the_login() {
    let reported = Arc::new(Mutex::new(Vec::<String>::new()));
    let app = without_recipients()
        .with_services(|app| {
            app.instance(AuthenticationLogRecipients::new(|_| async {
                Err(laravel::abort_with(500, "the user directory is down"))
            }));
        })
        .with_errors({
            let reported = Arc::clone(&reported);
            move |errors, _| {
                errors.report_all(move |error| reported.lock().unwrap().push(error.to_string()));
            }
        })
        .create();
    app.scope(async || {
        let notifications = notification::fake();

        sign_in(&app, 7, OFFICE, LAPTOP).await;
        sign_in(&app, 7, HOME, PHONE).await;

        notifications.assert_nothing_sent();
        app.assert_database_count(TABLE, 2).await;
    })
    .await;

    assert_eq!(*reported.lock().unwrap(), ["the user directory is down"]);
}

#[laravel::test(app = create)]
async fn long_user_agents_are_cut_to_512_characters(app: Application) {
    sign_in(&app, 7, OFFICE, &"A".repeat(2_000)).await;

    let entries = AuthenticationLog::for_user(7, 1).await.unwrap();
    assert_eq!(entries[0].user_agent, "A".repeat(512));
}

#[laravel::test(app = create)]
async fn purge_deletes_only_entries_older_than_the_purge_window(app: Application) {
    sign_in(&app, 7, OFFICE, LAPTOP).await;
    app.travel(200.days());
    sign_in(&app, 7, OFFICE, LAPTOP).await;
    app.travel(200.days());

    app.command("authentication-log:purge")
        .await
        .assert_successful()
        .assert_error_output_contains("Deleted 1 authentication log entries.");

    let remaining = AuthenticationLog::for_user(7, 10).await.unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(
        remaining[0].login_at.as_second(),
        laravel::now().minus(200.days()).timestamp().as_second()
    );
}

#[laravel::test(app = create)]
async fn purge_keeps_the_last_sign_in_so_a_new_device_is_still_noticed(app: Application) {
    let notifications = notification::fake();
    sign_in(&app, 7, OFFICE, PHONE).await;
    app.travel(1.day());
    sign_in(&app, 7, OFFICE, LAPTOP).await;
    post_from(&app, "/failed/7", OFFICE, LAPTOP).await;
    post_from(&app, "/failed/8", OFFICE, LAPTOP).await;
    app.post("/failed").with_ip(HOME).await.assert_ok();
    let sent = notifications.sent::<NewDevice>().len();
    app.travel(400.days());

    assert_eq!(AuthenticationLog::purge().await.unwrap(), 4);
    assert_eq!(AuthenticationLog::purge().await.unwrap(), 0);

    let kept = AuthenticationLog::for_user(7, 10).await.unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].user_agent, LAPTOP);
    sign_in(&app, 7, HOME, PHONE).await;
    assert_eq!(notifications.sent::<NewDevice>().len(), sent + 1);

    assert_eq!(AuthenticationLog::purge().await.unwrap(), 1);
    assert_eq!(AuthenticationLog::forget_user(7).await.unwrap(), 1);
    app.assert_database_count(TABLE, 0).await;
}

#[laravel::test]
async fn purge_refuses_a_window_of_zero_days() {
    let app = configure()
        .with_env("AUTHENTICATION_LOG_PURGE_DAYS", "0")
        .create();
    app.scope(async || {
        sign_in(&app, 7, OFFICE, LAPTOP).await;

        app.command("authentication-log:purge")
            .await
            .assert_failed();

        app.assert_database_count(TABLE, 1).await;
    })
    .await;
}

#[laravel::test(app = create)]
async fn forget_user_deletes_only_that_users_entries(app: Application) {
    sign_in(&app, 7, OFFICE, LAPTOP).await;
    sign_in(&app, 8, OFFICE, LAPTOP).await;

    assert_eq!(AuthenticationLog::forget_user(7).await.unwrap(), 1);

    app.assert_database_missing(TABLE, json!({ "user_id": 7 }))
        .await;
    app.assert_database_has(TABLE, json!({ "user_id": 8 }))
        .await;
}

#[laravel::test(app = create)]
async fn for_user_returns_the_latest_entries_first(app: Application) {
    sign_in(&app, 7, OFFICE, LAPTOP).await;
    app.travel(1.minute());
    sign_in(&app, 7, HOME, PHONE).await;

    let latest = AuthenticationLog::for_user(7, 1).await.unwrap();

    assert_eq!(latest.len(), 1);
    assert_eq!(latest[0].user_agent, PHONE);
}
