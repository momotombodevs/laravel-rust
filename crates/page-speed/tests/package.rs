//! Integration tests: the middleware inside a Laravel Rust application.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "fixtures and helpers fail the test on bad input"
)]

use laravel::foundation::ApplicationBuilder;
use laravel::http::{Response, Streamed};
use laravel::routing::Router;
use laravel::stream;
use laravel::testing::prelude::*;
use laravel_page_speed::{
    PageSpeedServiceProvider, collapse_whitespace, defer_javascript, insert_dns_prefetch,
    page_speed, remove_comments, trim_urls,
};
use scraper::Html;

const PAGE: &str = r#"<!DOCTYPE html>
<html lang="en">
    <head>
        <meta charset="utf-8">
        <!-- Page metadata -->
        <title>Orders</title>
        <link rel="stylesheet" href="/app.css">
    </head>
    <body>
        <!-- Main navigation -->
        <nav class="top bar">
            <a href="/">Home</a>
            <a href="/orders">Orders</a>
        </nav>
        <main>
            <h1>  Your   orders  </h1>
            <p>
                You have <strong>3</strong> open   orders.
            </p>
            <table>
                <tr><td>#1</td>   <td>Shipped</td></tr>
            </table>
        </main>
    </body>
</html>
"#;

const FORM: &str = "<html>
    <body>
        <!-- The order's note -->
        <pre>
  Line   one
      <b>indented</b>   line
</pre>
        <form>
            <textarea name=\"note\">
  Keep   these
    spaces   &amp; <b>tags</b>
</textarea>
        </form>
    </body>
</html>";

const PRE: &str = "<pre>
  Line   one
      <b>indented</b>   line
</pre>";

const TEXTAREA_CONTENTS: &str = ">
  Keep   these
    spaces   &amp; <b>tags</b>
</textarea>";

const SCRIPTS: &str = "<html><head>
<script src=\"/app.js\"></script>
<script>window.ready = true;</script>
<script src=\"https://cdn.example.org/chart.js\" async></script>
</head><body></body></html>";

const LINKS: &str = "<html><head>
<link rel=\"canonical\" href=\"https://example.com/links\">
<script src=\"https://cdn.example.org/app.js\"></script>
</head><body><a href=\"https://example.com/about\">About</a></body></html>";

const JSON: &str = r#"{ "orders":   [ { "id": 1, "note": "<!-- not a comment -->" } ] }"#;

fn html(markup: &'static str) -> Response {
    Response::new(markup).with_header("content-type", "text/html; charset=utf-8")
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(PageSpeedServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route
                    .get("/page", async || html(PAGE))
                    .middleware((collapse_whitespace, remove_comments));
                route
                    .get("/recommended", async || html(PAGE))
                    .middleware(page_speed);
                route
                    .get("/admin/report", async || html(PAGE))
                    .middleware(page_speed);
                route
                    .get("/form", async || html(FORM))
                    .middleware(page_speed);
                route
                    .get("/scripts", async || html(SCRIPTS))
                    .middleware(defer_javascript);
                route
                    .get("/links", async || html(LINKS))
                    .middleware(trim_urls);
                route
                    .get("/prefetch", async || html(LINKS))
                    .middleware(insert_dns_prefetch);
                add_etag_routes(route);
                route
                    .get("/json", async || {
                        Response::new(JSON).with_header("content-type", "application/json")
                    })
                    .middleware(page_speed);
                route
                    .get("/streamed", async || {
                        Streamed::new(stream::iter([
                            "<p>  first  </p>",
                            "\n<!-- streamed comment -->\n",
                        ]))
                        .content_type("text/html; charset=utf-8")
                    })
                    .middleware(page_speed);
                route
                    .get("/inertia", async || {
                        html(PAGE).with_header("x-inertia", "true")
                    })
                    .middleware(page_speed);
                route
                    .get("/missing", async || html(PAGE).with_status(404))
                    .middleware(page_speed);
                route
                    .get("/compressed", async || {
                        html(PAGE).with_header("content-encoding", "br")
                    })
                    .middleware(page_speed);
                route
                    .get("/no-transform", async || {
                        html(PAGE).with_header("cache-control", "public, No-Transform")
                    })
                    .middleware(page_speed);
                route
                    .get("/download", async || {
                        html(PAGE).with_header(
                            "content-disposition",
                            "Attachment; filename=\"orders.html\"",
                        )
                    })
                    .middleware(page_speed);
                route
                    .get("/inline", async || {
                        html(PAGE).with_header("content-disposition", "inline")
                    })
                    .middleware(page_speed);
                route
                    .get("/unoptimizable", async || {
                        Response::new(unoptimizable_page())
                            .with_header("content-type", "text/html; charset=utf-8")
                    })
                    .middleware(page_speed);
                route
                    .get("/latin1", async || {
                        Response::new(PAGE)
                            .with_header("content-type", "text/html; charset=iso-8859-1")
                    })
                    .middleware(page_speed);
            });
        })
}

fn add_etag_routes(route: &mut Router) {
    route
        .get("/etag", async || {
            html(PAGE).with_header("etag", "\"orders-1\"")
        })
        .middleware(page_speed);
    route
        .get("/etag/weak", async || {
            html(PAGE).with_header("etag", "W/\"orders-1\"")
        })
        .middleware(page_speed);
    route
        .get("/etag/unchanged", async || {
            html("<p>a b</p>").with_header("etag", "\"orders-1\"")
        })
        .middleware(page_speed);
}

fn create() -> Application {
    configure().create()
}

fn unoptimizable_page() -> String {
    let attributes: String = (0..200).map(|n| format!(" data-a{n}")).collect();
    format!(
        "<html>\n  <body>\n    <!-- a comment -->\n    <p{attributes}>x</p>\n  </body>\n</html>"
    )
}

#[laravel::test(app = create)]
async fn no_transform_responses_are_left_alone(app: Application) {
    assert_eq!(app.get("/no-transform").await.text(), PAGE);
}

#[laravel::test(app = create)]
async fn downloads_are_left_alone(app: Application) {
    assert_eq!(app.get("/download").await.text(), PAGE);
    assert_ne!(app.get("/inline").await.text(), PAGE);
}

#[laravel::test(app = create)]
async fn a_page_that_cannot_be_optimized_is_sent_unchanged(app: Application) {
    let response = app.get("/unoptimizable").await;

    response.assert_ok();
    assert_eq!(response.text(), unoptimizable_page());
}

fn dom_without_comments_or_spacing(markup: &str) -> String {
    let serialized = Html::parse_document(markup).html();
    let mut without_comments = String::new();
    let mut rest = serialized.as_str();
    while let Some(start) = rest.find("<!--") {
        without_comments.push_str(&rest[..start]);
        let end = start + rest[start..].find("-->").unwrap() + 3;
        rest = &rest[end..];
    }
    without_comments.push_str(rest);

    without_comments
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("> ", ">")
        .replace(" <", "<")
}

#[laravel::test(app = create)]
async fn removes_comments_and_whitespace_without_changing_the_dom(app: Application) {
    let response = app.get("/page").await;
    response.assert_ok();
    let optimized = response.text();

    assert!(optimized.len() < PAGE.len() * 3 / 4, "{optimized}");
    assert!(!optimized.contains("<!--"), "{optimized}");
    assert!(!optimized.contains('\n'), "{optimized}");
    assert!(
        optimized.contains("You have <strong>3</strong> open orders."),
        "{optimized}"
    );
    assert_eq!(
        dom_without_comments_or_spacing(&optimized),
        dom_without_comments_or_spacing(PAGE)
    );
}

#[laravel::test(app = create)]
async fn the_recommended_combination_keeps_the_dom(app: Application) {
    let response = app.get("/recommended").await;
    response.assert_ok();
    let optimized = response.text();

    assert!(optimized.len() < PAGE.len() * 3 / 4, "{optimized}");
    assert!(optimized.contains("<nav class=\"top bar\">"), "{optimized}");
    assert!(
        optimized.contains("<link rel=stylesheet href=/app.css>"),
        "{optimized}"
    );
    assert_eq!(
        dom_without_comments_or_spacing(&optimized),
        dom_without_comments_or_spacing(PAGE)
    );
}

#[laravel::test(app = create)]
async fn json_responses_are_sent_byte_for_byte(app: Application) {
    let response = app.get("/json").await;
    response
        .assert_ok()
        .assert_header("content-type", "application/json");

    assert_eq!(response.text(), JSON);
}

#[laravel::test(app = create)]
async fn pre_and_textarea_contents_are_left_alone(app: Application) {
    let optimized = app.get("/form").await.text();

    assert!(optimized.contains(PRE), "{optimized}");
    assert!(optimized.contains(TEXTAREA_CONTENTS), "{optimized}");
    assert!(!optimized.contains("<!--"), "{optimized}");
    assert!(optimized.len() < FORM.len(), "{optimized}");
    assert_eq!(
        dom_without_comments_or_spacing(&optimized),
        dom_without_comments_or_spacing(FORM)
    );
}

#[laravel::test]
async fn page_speed_enable_false_turns_every_middleware_off() {
    let app = configure()
        .with_envs([("PAGE_SPEED_ENABLE", "false")])
        .create();

    assert_eq!(app.get("/page").await.text(), PAGE);
    assert_eq!(app.get("/recommended").await.text(), PAGE);
}

#[laravel::test]
async fn paths_in_page_speed_skip_are_left_alone() {
    let app = configure()
        .with_envs([("PAGE_SPEED_SKIP", "reports, admin/*")])
        .create();

    assert_eq!(app.get("/admin/report").await.text(), PAGE);
    assert_ne!(app.get("/recommended").await.text(), PAGE);
}

#[test]
#[should_panic(expected = "`PAGE_SPEED_SKIP` is set to `admin users`, which is invalid")]
fn an_invalid_skip_pattern_stops_the_application_from_starting() {
    let _app = configure()
        .with_envs([("PAGE_SPEED_SKIP", "admin users")])
        .create();
}

#[laravel::test(app = create)]
async fn defer_javascript_defers_external_scripts_only(app: Application) {
    let optimized = app.get("/scripts").await.text();

    assert!(
        optimized.contains("<script src=\"/app.js\" defer></script>"),
        "{optimized}"
    );
    assert!(
        optimized.contains("<script>window.ready = true;</script>"),
        "{optimized}"
    );
    assert!(
        optimized.contains("<script src=\"https://cdn.example.org/chart.js\" async></script>"),
        "{optimized}"
    );
}

#[laravel::test(app = create)]
async fn content_length_matches_the_new_body(app: Application) {
    let response = app.get("/recommended").await;
    let optimized = response.text();

    assert!(optimized.len() < PAGE.len());
    response.assert_header("content-length", &optimized.len().to_string());
}

#[laravel::test(app = create)]
async fn streamed_responses_are_not_buffered_or_changed(app: Application) {
    assert_eq!(
        app.get("/streamed").await.text(),
        "<p>  first  </p>\n<!-- streamed comment -->\n"
    );
}

#[laravel::test(app = create)]
async fn inertia_error_compressed_and_non_utf8_responses_are_left_alone(app: Application) {
    for path in ["/inertia", "/compressed", "/latin1"] {
        assert_eq!(app.get(path).await.text(), PAGE, "{path}");
    }
    let missing = app.get("/missing").await;
    missing.assert_status(404);
    assert_eq!(missing.text(), PAGE);
}

#[laravel::test]
async fn bodies_larger_than_the_limit_are_left_alone() {
    let app = configure()
        .with_envs([("PAGE_SPEED_MAX_BYTES", "256")])
        .create();

    assert_eq!(app.get("/recommended").await.text(), PAGE);
}

#[laravel::test(app = create)]
async fn urls_are_trimmed_only_on_https_pages(app: Application) {
    let secure = app.get("https://example.com/links").await.text();

    assert!(
        secure.contains("<script src=\"//cdn.example.org/app.js\">"),
        "{secure}"
    );
    assert!(
        secure.contains("<a href=\"//example.com/about\">"),
        "{secure}"
    );
    assert!(
        secure.contains("href=\"https://example.com/links\""),
        "{secure}"
    );
    assert_eq!(app.get("http://example.com/links").await.text(), LINKS);
}

#[laravel::test(app = create)]
async fn dns_is_prefetched_for_other_hosts_only(app: Application) {
    let optimized = app.get("https://example.com/prefetch").await.text();

    assert!(
        optimized.starts_with("<html><head><link rel=dns-prefetch href=//cdn.example.org>\n"),
        "{optimized}"
    );
    assert_eq!(optimized.matches("dns-prefetch").count(), 1, "{optimized}");
}

#[laravel::test(app = create)]
async fn the_etag_of_a_changed_page_becomes_weak(app: Application) {
    for (path, etag) in [
        ("/etag", "W/\"orders-1\""),
        ("/etag/weak", "W/\"orders-1\""),
        ("/etag/unchanged", "\"orders-1\""),
    ] {
        app.get(path).await.assert_ok().assert_header("etag", etag);
    }
}

#[laravel::test]
async fn the_middleware_work_with_default_settings_without_the_provider() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_routing(|routing, _| {
            routing.web(|route| {
                route
                    .get("/page", async || html(PAGE))
                    .middleware(page_speed);
            });
        })
        .create();

    let optimized = app.get("/page").await.text();
    assert_eq!(
        dom_without_comments_or_spacing(&optimized),
        dom_without_comments_or_spacing(PAGE)
    );
    assert!(optimized.len() < PAGE.len());
}
