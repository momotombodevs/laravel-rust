//! Integration tests: Clockwork inside a Laravel Rust application, as the browser extension sees it.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "fixtures and helpers fail the test on bad input"
)]

use std::sync::OnceLock;
use std::time::Duration;

use laravel::db;
use laravel::foundation::{ApplicationBuilder, LogGuard};
use laravel::storage::{self, FakeDisk};
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use laravel_clockwork::ClockworkServiceProvider;
use serde_json::{Value, json};

const MISSING_ID: &str = "1796630400000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5";
const EXPIRED_ID: &str = "1700000000000-Hk3V9qT2LmN8pXr4ZbW7cY1dF6gJ0sA5";

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("APP_DEBUG", "true"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("LOG_LEVEL", "off"),
        ])
        .with_providers(|providers| {
            providers.add(ClockworkServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/users", async || "users");
                route.get("/query", async || -> laravel::Result<String> {
                    let answer = db::query!("SELECT 41 + 1").scalar::<i64>().await?;
                    Ok(format!("{answer:?}"))
                });
                route.get("/log", async || {
                    tracing::info!(order = 7, "Order shipped");
                    tracing::warn!("Stock is low");
                    "logged"
                });
                // As the PostgreSQL driver does for each query.
                route.get("/driver-log", async || {
                    log::debug!(
                        target: "tokio_postgres::query",
                        "executing statement s1 with parameters: [[REDACTED]]"
                    );
                    log::info!(target: "tokio_postgres::connection", "NOTICE: table exists");
                    "logged"
                });
                route.get("/busy", async || -> laravel::Result<&'static str> {
                    for number in 1..=5 {
                        tracing::info!("line {number}");
                    }
                    for _ in 0..3 {
                        db::query!("SELECT 41 + 1").scalar::<i64>().await?;
                    }
                    Ok("busy")
                });
                route.get(
                    "/slow/{name}",
                    async |Params(name): Params<String>| -> laravel::Result<String> {
                        tracing::info!("{name} started");
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        if name == "first" {
                            db::query!("SELECT 'first'").scalar::<String>().await?;
                        } else {
                            db::query!("SELECT 'second'").scalar::<String>().await?;
                        }
                        tracing::info!("{name} finished");
                        Ok(name)
                    },
                );
            });
        })
}

fn create() -> Application {
    configure().create()
}

fn debug_off() -> Application {
    configure().with_env("APP_DEBUG", "false").create()
}

fn clockwork_off() -> Application {
    configure().with_env("CLOCKWORK_ENABLE", "false").create()
}

fn clockwork_forced_on() -> Application {
    configure()
        .with_envs([("APP_DEBUG", "false"), ("CLOCKWORK_ENABLE", "true")])
        .create()
}

fn keeping_two() -> Application {
    configure()
        .with_env("CLOCKWORK_STORAGE_MAX_REQUESTS", "2")
        .create()
}

fn keeping_two_entries() -> Application {
    configure().with_env("CLOCKWORK_MAX_ENTRIES", "2").create()
}

fn production_with_debug() -> Application {
    configure().with_env("APP_ENV", "production").create()
}

fn production_with_clockwork_enabled() -> Application {
    configure()
        .with_envs([("APP_ENV", "production"), ("CLOCKWORK_ENABLE", "true")])
        .create()
}

fn production_allowed() -> Application {
    configure()
        .with_envs([
            ("APP_ENV", "production"),
            ("CLOCKWORK_ALLOW_PRODUCTION", "true"),
        ])
        .create()
}

fn with_password() -> Application {
    configure()
        .with_env("CLOCKWORK_AUTHENTICATION", "hunter2")
        .create()
}

async fn assert_nothing_is_recorded(app: &Application) {
    let disk = local_disk();

    app.get("/users")
        .await
        .assert_ok()
        .assert_header_missing("x-clockwork-id");
    app.get("/__clockwork/latest").await.assert_not_found();
    app.get(format!("/__clockwork/{MISSING_ID}"))
        .await
        .assert_not_found();
    assert_eq!(stored_files(&disk).await, Vec::<String>::new());
}

fn install_process_logger_once(app: &Application) {
    static GUARD: OnceLock<LogGuard> = OnceLock::new();
    GUARD.get_or_init(|| app.init_logging().unwrap());
}

fn local_disk() -> FakeDisk {
    storage::fake("local").unwrap()
}

async fn stored_files(disk: &FakeDisk) -> Vec<String> {
    disk.all_files("").try_collect().await.unwrap()
}

async fn clockwork_id_of(app: &Application, uri: &str) -> String {
    let response = app.get(uri).await;
    response.assert_ok();
    response
        .header("x-clockwork-id")
        .expect("the response has no X-Clockwork-Id header")
        .to_owned()
}

async fn metadata(app: &Application, id: &str) -> Value {
    let response = app.get(format!("/__clockwork/{id}")).await;
    response.assert_ok();
    response.json()
}

fn messages(request: &Value) -> Vec<&str> {
    request["log"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["message"].as_str().unwrap())
        .collect()
}

#[laravel::test(app = debug_off)]
async fn with_debug_off_nothing_is_recorded_and_the_routes_are_missing(app: Application) {
    let disk = local_disk();

    let response = app.get("/users").await;

    response
        .assert_ok()
        .assert_header_missing("x-clockwork-id")
        .assert_header_missing("x-clockwork-version");
    app.get("/__clockwork/latest").await.assert_not_found();
    app.get(format!("/__clockwork/{MISSING_ID}"))
        .await
        .assert_not_found();
    app.get(format!("/__clockwork/{MISSING_ID}/next"))
        .await
        .assert_not_found();
    assert_eq!(stored_files(&disk).await, Vec::<String>::new());
}

#[laravel::test(app = clockwork_off)]
async fn clockwork_enable_false_wins_over_debug_mode(app: Application) {
    assert_nothing_is_recorded(&app).await;
}

#[laravel::test(app = clockwork_forced_on)]
async fn clockwork_enable_true_records_even_without_debug_mode(app: Application) {
    local_disk();

    let id = clockwork_id_of(&app, "/users").await;

    assert_eq!(metadata(&app, &id).await["uri"], "/users");
}

#[laravel::test(app = create)]
async fn a_request_is_served_to_the_extension_by_its_id(app: Application) {
    let disk = local_disk();

    let response = app.get("/users").await;
    response
        .assert_ok()
        .assert_header("x-clockwork-version", "5.3.5");
    let id = response.header("x-clockwork-id").unwrap().to_owned();

    let request = metadata(&app, &id).await;

    assert_eq!(request["id"], id.as_str());
    assert_eq!(request["version"], 1);
    assert_eq!(request["type"], "request");
    assert_eq!(request["method"], "GET");
    assert_eq!(request["uri"], "/users");
    assert_eq!(request["responseStatus"], 200);
    assert!(request["time"].as_f64().unwrap() > 1_000_000_000.0);
    assert!(request["responseDuration"].as_f64().unwrap() >= 0.0);
    assert_eq!(
        request["timelineData"][0]["description"],
        "Total execution time"
    );
    for list in [
        "databaseQueries",
        "log",
        "cacheQueries",
        "events",
        "middleware",
        "userData",
    ] {
        assert!(request[list].is_array(), "`{list}` is not an array");
    }
    disk.assert_exists(&format!("clockwork/{id}.json")).await;

    app.get(format!("/__clockwork/{id}/extended"))
        .await
        .assert_ok()
        .assert_json(json!({ "id": id }));
    app.get("/__clockwork/latest")
        .await
        .assert_ok()
        .assert_json(json!({ "id": id }));
}

#[laravel::test(app = create)]
async fn the_extensions_own_requests_are_not_recorded(app: Application) {
    let disk = local_disk();
    let id = clockwork_id_of(&app, "/users").await;

    app.get(format!("/__clockwork/{id}"))
        .await
        .assert_ok()
        .assert_header_missing("x-clockwork-id");

    assert_eq!(stored_files(&disk).await.len(), 1);
}

#[laravel::test(app = create)]
async fn the_queries_of_a_request_appear_with_their_sql_and_duration(app: Application) {
    local_disk();

    let id = clockwork_id_of(&app, "/query").await;
    let request = metadata(&app, &id).await;

    let queries = request["databaseQueries"].as_array().unwrap();
    let query = queries
        .iter()
        .find(|query| query["query"] == "SELECT 41 + 1")
        .expect("the query was not recorded");
    assert!(query["duration"].as_f64().unwrap() >= 0.0);
    assert!(query["file"].as_str().unwrap().ends_with("package.rs"));
    assert_eq!(query["bindings"], json!([]));
    assert_eq!(request["databaseQueriesCount"], queries.len());
    assert!(request["databaseSelects"].as_u64().unwrap() >= 1);
}

#[laravel::test(app = create)]
async fn the_logs_of_a_request_appear(app: Application) {
    install_process_logger_once(&app);
    local_disk();

    let id = clockwork_id_of(&app, "/log").await;
    let request = metadata(&app, &id).await;

    app.get(format!("/__clockwork/{id}"))
        .await
        .assert_json_fragment(
            json!({ "message": "Order shipped", "level": "info", "context": { "order": 7 } }),
        )
        .assert_json_fragment(json!({ "message": "Stock is low", "level": "warning" }));
    assert!(request["log"][0]["time"].as_f64().unwrap() >= request["time"].as_f64().unwrap());
}

#[laravel::test(app = keeping_two_entries)]
async fn the_log_says_how_many_entries_were_left_out(app: Application) {
    install_process_logger_once(&app);
    local_disk();

    let id = clockwork_id_of(&app, "/busy").await;
    let request = metadata(&app, &id).await;

    assert_eq!(request["databaseQueriesCount"], 2);
    let messages = messages(&request);
    assert_eq!(messages[..2], ["line 1", "line 2"]);
    let [notice] = messages[2..] else {
        panic!("expected one notice: {messages:?}");
    };
    assert!(notice.contains("3 log entries"), "{notice}");
    assert!(notice.contains("CLOCKWORK_MAX_ENTRIES"), "{notice}");
    assert!(notice.contains("queries"), "{notice}");
    assert_eq!(request["log"][2]["level"], "warning");
}

#[laravel::test(app = create)]
async fn a_request_within_the_limit_has_no_notice(app: Application) {
    install_process_logger_once(&app);
    local_disk();

    let id = clockwork_id_of(&app, "/busy").await;

    assert_eq!(messages(&metadata(&app, &id).await).len(), 5);
}

#[laravel::test(app = create)]
async fn the_queries_a_database_driver_logs_are_not_log_entries(app: Application) {
    install_process_logger_once(&app);
    local_disk();

    let id = clockwork_id_of(&app, "/driver-log").await;
    let request = metadata(&app, &id).await;

    assert_eq!(messages(&request), ["NOTICE: table exists"]);
}

#[laravel::test(app = create)]
async fn concurrent_requests_keep_their_own_queries_and_logs(app: Application) {
    install_process_logger_once(&app);
    local_disk();

    let (first, second) = tokio::join!(
        clockwork_id_of(&app, "/slow/first"),
        clockwork_id_of(&app, "/slow/second")
    );

    for (id, own, other) in [(first, "first", "second"), (second, "second", "first")] {
        let request = metadata(&app, &id).await;
        assert_eq!(
            messages(&request),
            [format!("{own} started"), format!("{own} finished")]
        );
        let queries = request["databaseQueries"].to_string();
        assert!(queries.contains(own), "{own}'s query is missing: {queries}");
        assert!(
            !queries.contains(other),
            "{other}'s query leaked into {own}'s"
        );
    }
}

#[laravel::test(app = create)]
async fn secret_headers_are_redacted(app: Application) {
    let disk = local_disk();

    let response = app
        .get("/users")
        .header("authorization", "Bearer super-secret-token")
        .header("cookie", "laravel_session=super-secret-session")
        .header("x-api-key", "super-secret-key")
        .header("accept-language", "es")
        .await;
    let id = response.header("x-clockwork-id").unwrap().to_owned();

    let request = metadata(&app, &id).await;
    assert_eq!(request["headers"]["authorization"], json!(["[redacted]"]));
    assert_eq!(request["headers"]["cookie"], json!(["[redacted]"]));
    assert_eq!(request["headers"]["x-api-key"], json!(["[redacted]"]));
    assert_eq!(request["headers"]["accept-language"], json!(["es"]));
    let stored = disk.get(&format!("clockwork/{id}.json")).await.unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("super-secret"));
}

#[laravel::test(app = create)]
async fn ids_that_could_name_other_files_are_rejected(app: Application) {
    let disk = local_disk();
    disk.put("secret.json", r#"{"password":"hunter2"}"#)
        .await
        .unwrap();
    disk.put("clockwork/notes.json", r#"{"note":"hidden"}"#)
        .await
        .unwrap();

    for uri in [
        "/__clockwork/..%2Fsecret",
        "/__clockwork/..%2F..%2F.env",
        "/__clockwork/%2E%2E%2Fsecret",
        "/__clockwork/notes",
        "/__clockwork/secret",
        "/__clockwork/1796630400000-..%2F..%2F..%2Fsecret",
        "/__clockwork/..%2Fsecret/next",
        "/__clockwork/..%2Fsecret/previous/5",
    ] {
        let response = app.get(uri).await;
        response.assert_not_found();
        assert!(!response.text().contains("hunter2"), "{uri} leaked a file");
        assert!(!response.text().contains("hidden"), "{uri} leaked a file");
    }

    app.get(format!("/__clockwork/{MISSING_ID}"))
        .await
        .assert_not_found();
}

#[laravel::test(app = create)]
async fn ids_are_random(app: Application) {
    local_disk();

    let first = clockwork_id_of(&app, "/users").await;
    let second = clockwork_id_of(&app, "/users").await;

    assert_ne!(first, second);
    let random = |id: &str| id.split_once('-').unwrap().1.to_owned();
    assert_eq!(random(&first).len(), 32);
    assert_ne!(random(&first), random(&second));
}

#[laravel::test(app = create)]
async fn the_extension_can_walk_to_the_next_and_previous_requests(app: Application) {
    local_disk();
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(clockwork_id_of(&app, "/users").await);
        app.travel(1.seconds());
    }
    let ids_of = |requests: Value| -> Vec<String> {
        requests
            .as_array()
            .unwrap()
            .iter()
            .map(|request| request["id"].as_str().unwrap().to_owned())
            .collect()
    };

    let next = app
        .get(format!("/__clockwork/{}/next", ids[0]))
        .await
        .json();
    let next_one = app
        .get(format!("/__clockwork/{}/next/1", ids[0]))
        .await
        .json();
    let previous = app
        .get(format!("/__clockwork/{}/previous", ids[2]))
        .await
        .json();
    let previous_one = app
        .get(format!("/__clockwork/{}/previous/1", ids[2]))
        .await
        .json();

    assert_eq!(ids_of(next), ids[1..]);
    assert_eq!(ids_of(next_one), ids[1..2]);
    assert_eq!(ids_of(previous), ids[..2]);
    assert_eq!(ids_of(previous_one), ids[1..2]);
    app.get("/__clockwork/latest")
        .await
        .assert_json(json!({ "id": ids[2] }));
}

// The extension polls `next` for the commands, jobs and tests that ran since the last request.
#[laravel::test(app = create)]
async fn lists_of_other_types_have_no_requests(app: Application) {
    local_disk();
    let first = clockwork_id_of(&app, "/users").await;
    app.travel(1.seconds());
    let second = clockwork_id_of(&app, "/users").await;

    for (path, found) in [
        (
            format!("{first}/next?type%5B%5D=command&type%5B%5D=queue-job&type%5B%5D=test"),
            0,
        ),
        (format!("{first}/next?type[]=command"), 0),
        (format!("{first}/next?type[]=command&type[]=request"), 1),
        (format!("{first}/next?other=command"), 1),
        (format!("{second}/previous/5?type[]=test"), 0),
        (format!("{second}/previous/5?type[]=request"), 1),
    ] {
        let response = app.get(format!("/__clockwork/{path}")).await;
        response.assert_ok();
        assert_eq!(response.json().as_array().unwrap().len(), found, "{path}");
    }
}

#[laravel::test(app = keeping_two)]
async fn storage_keeps_only_the_newest_requests(app: Application) {
    let disk = local_disk();
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(clockwork_id_of(&app, "/users").await);
        app.travel(1.seconds());
    }

    app.get(format!("/__clockwork/{}", ids[0]))
        .await
        .assert_not_found();
    metadata(&app, &ids[1]).await;
    metadata(&app, &ids[2]).await;
    assert_eq!(stored_files(&disk).await.len(), 2);
}

#[laravel::test(app = create)]
async fn clean_deletes_requests_older_than_the_expiration(app: Application) {
    let disk = local_disk();
    let old = clockwork_id_of(&app, "/users").await;
    app.travel(8.days());
    let recent = clockwork_id_of(&app, "/users").await;

    app.command("clockwork:clean")
        .await
        .assert_successful()
        .assert_error_output_contains("Deleted 1 Clockwork requests.");

    disk.assert_missing(&format!("clockwork/{old}.json")).await;
    disk.assert_exists(&format!("clockwork/{recent}.json"))
        .await;
}

#[laravel::test(app = create)]
async fn clean_with_all_deletes_every_request(app: Application) {
    let disk = local_disk();
    clockwork_id_of(&app, "/users").await;
    clockwork_id_of(&app, "/users").await;

    app.command("clockwork:clean --all")
        .await
        .assert_successful()
        .assert_error_output_contains("Deleted 2 Clockwork requests.");

    assert_eq!(stored_files(&disk).await, Vec::<String>::new());
}

#[laravel::test(app = debug_off)]
async fn clean_works_while_clockwork_is_disabled(app: Application) {
    let disk = local_disk();
    disk.put(&format!("clockwork/{EXPIRED_ID}.json"), "{}")
        .await
        .unwrap();

    app.command("clockwork:clean").await.assert_successful();

    disk.assert_missing(&format!("clockwork/{EXPIRED_ID}.json"))
        .await;
}

#[laravel::test(app = production_with_debug)]
async fn production_stays_off_even_with_debug_mode(app: Application) {
    assert_nothing_is_recorded(&app).await;
}

#[laravel::test(app = production_with_clockwork_enabled)]
async fn production_stays_off_even_with_clockwork_enable(app: Application) {
    assert_nothing_is_recorded(&app).await;
}

#[laravel::test(app = production_allowed)]
async fn production_records_only_when_explicitly_allowed(app: Application) {
    local_disk();

    let id = clockwork_id_of(&app, "/users").await;

    assert_eq!(metadata(&app, &id).await["uri"], "/users");
}

#[laravel::test(app = with_password)]
async fn a_password_guards_every_clockwork_endpoint(app: Application) {
    local_disk();
    let id = clockwork_id_of(&app, "/users").await;

    for uri in [
        format!("/__clockwork/{id}"),
        format!("/__clockwork/{id}/extended"),
        format!("/__clockwork/{id}/next"),
        format!("/__clockwork/{id}/previous/1"),
        "/__clockwork/latest".to_owned(),
    ] {
        app.get(&uri)
            .await
            .assert_forbidden()
            .assert_json(json!({ "requires": ["password"] }));
        app.get(&uri)
            .header("x-clockwork-auth", "hunter2")
            .await
            .assert_forbidden();
    }
}

#[laravel::test(app = with_password)]
async fn the_extension_logs_in_with_the_password_and_reads_with_the_token(app: Application) {
    local_disk();
    let id = clockwork_id_of(&app, "/users").await;

    app.post("/__clockwork/auth")
        .json(json!({ "username": "", "password": "wrong" }))
        .await
        .assert_forbidden()
        .assert_json(json!({ "requires": ["password"] }));

    let login = app
        .post("/__clockwork/auth")
        .json(json!({ "username": "", "password": "hunter2" }))
        .await;
    login.assert_ok();
    let token = login.json()["token"].as_str().unwrap().to_owned();
    assert!(!token.contains("hunter2"));

    app.get(format!("/__clockwork/{id}"))
        .header("x-clockwork-auth", &token)
        .await
        .assert_ok()
        .assert_json(json!({ "id": id }));
}

#[laravel::test(app = with_password)]
async fn a_token_the_application_did_not_issue_is_refused(app: Application) {
    local_disk();
    let id = clockwork_id_of(&app, "/users").await;

    // A bcrypt hash of the right password, which anyone who guesses it could make.
    for forged in [
        "$2y$04$sKFtVPp8j3Vf.ZynuphXP.oIBDaabXP7z1ehvkAm9SJIUnfOFDDPm",
        "hunter2",
        "",
    ] {
        app.get(format!("/__clockwork/{id}"))
            .header("x-clockwork-auth", forged)
            .await
            .assert_forbidden();
    }
}

fn php_style_password() -> Application {
    configure()
        .with_envs([
            ("CLOCKWORK_AUTHENTICATION", "true"),
            ("CLOCKWORK_AUTHENTICATION_PASSWORD", "hunter2"),
        ])
        .create()
}

#[laravel::test(app = php_style_password)]
async fn the_php_packages_variables_set_the_password(app: Application) {
    app.post("/__clockwork/auth")
        .json(json!({ "password": "true" }))
        .await
        .assert_forbidden();
    app.post("/__clockwork/auth")
        .json(json!({ "password": "hunter2" }))
        .await
        .assert_ok();
}

fn authentication_off() -> Application {
    configure()
        .with_env("CLOCKWORK_AUTHENTICATION", "false")
        .create()
}

#[laravel::test(app = authentication_off)]
async fn authentication_false_asks_for_no_password(app: Application) {
    local_disk();
    let id = clockwork_id_of(&app, "/users").await;

    assert_eq!(metadata(&app, &id).await["uri"], "/users");
}

#[laravel::test]
async fn authentication_true_without_a_password_stops_the_application() {
    let error = configure()
        .with_env("CLOCKWORK_AUTHENTICATION", "true")
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();

    assert!(
        error.contains("CLOCKWORK_AUTHENTICATION_PASSWORD"),
        "{error}"
    );
}

#[laravel::test]
async fn authentication_true_without_a_password_is_fine_while_clockwork_is_off() {
    configure()
        .with_envs([
            ("CLOCKWORK_AUTHENTICATION", "true"),
            ("APP_ENV", "production"),
        ])
        .create()
        .boot()
        .await
        .unwrap();
}

#[laravel::test]
async fn debug_mode_turns_it_on_only_in_development_environments() {
    for (environment, records) in [
        ("local", true),
        ("testing", true),
        ("development", true),
        ("dev", true),
        ("staging", false),
        ("preview", false),
        ("prod", false),
        ("live", false),
        ("Production", false),
    ] {
        let app = configure().with_env("APP_ENV", environment).create();

        let response = app
            .scope(async || {
                local_disk();
                app.get("/users").await
            })
            .await;

        let recorded = response.header("x-clockwork-id").is_some();
        assert_eq!(recorded, records, "{environment}");
    }
}

#[laravel::test]
async fn clockwork_enable_turns_it_on_in_other_environments_but_not_in_production() {
    for (environment, records) in [
        ("staging", true),
        ("preview", true),
        ("prod", false),
        ("live", false),
        ("Production", false),
        ("PROD", false),
    ] {
        let app = configure()
            .with_envs([("APP_ENV", environment), ("CLOCKWORK_ENABLE", "true")])
            .create();

        let response = app
            .scope(async || {
                local_disk();
                app.get("/users").await
            })
            .await;

        let recorded = response.header("x-clockwork-id").is_some();
        assert_eq!(recorded, records, "{environment}");
    }
}

#[laravel::test(app = create)]
async fn urls_in_headers_lose_their_query_string(app: Application) {
    let disk = local_disk();

    let response = app
        .get("/users?token=super-secret")
        .header(
            "referer",
            "https://shop.test/reset?token=super-secret&page=2#super-secret",
        )
        .header("x-original-url", "/users?token=super-secret")
        .header("cf-access-jwt-assertion", "super-secret")
        .header("sec-ch-ua-mobile", "?1")
        .await;
    let id = response.header("x-clockwork-id").unwrap().to_owned();

    let request = metadata(&app, &id).await;
    assert_eq!(
        request["headers"]["referer"],
        json!(["https://shop.test/reset"])
    );
    assert_eq!(request["headers"]["x-original-url"], json!(["/users"]));
    assert_eq!(request["headers"]["sec-ch-ua-mobile"], json!(["?1"]));
    let stored = disk.get(&format!("clockwork/{id}.json")).await.unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains("super-secret"));
}

#[laravel::test(app = create)]
async fn a_damaged_file_does_not_hide_the_other_requests(app: Application) {
    let disk = local_disk();
    let first = clockwork_id_of(&app, "/users").await;
    app.travel(1.seconds());
    let second = clockwork_id_of(&app, "/users").await;
    app.travel(1.seconds());
    let damaged = clockwork_id_of(&app, "/users").await;
    disk.put(&format!("clockwork/{damaged}.json"), r#"{"id":"#)
        .await
        .unwrap();

    let next = app.get(format!("/__clockwork/{first}/next")).await;

    next.assert_ok();
    let ids = next.json();
    assert_eq!(ids.as_array().unwrap().len(), 1);
    assert_eq!(ids[0]["id"], second.as_str());
    app.get("/__clockwork/latest")
        .await
        .assert_ok()
        .assert_json(json!({ "id": second }));
    app.get(format!("/__clockwork/{damaged}"))
        .await
        .assert_not_found();
}

#[laravel::test(app = create)]
async fn without_a_password_there_is_no_login_route(app: Application) {
    app.post("/__clockwork/auth")
        .json(json!({ "password": "anything" }))
        .await
        .assert_not_found();
}
