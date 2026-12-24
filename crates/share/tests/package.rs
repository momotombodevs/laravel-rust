//! Integration tests: share links built in handlers and views of a Laravel Rust application.

use laravel::foundation::{ApplicationBuilder, StartupError};
use laravel::testing::prelude::*;
use laravel_share::{Network, Networks, Share, ShareConfig, ShareLink, ShareServiceProvider};

const PAGE: &str = "https://venis.app/e/abc123";

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(ShareServiceProvider);
        })
        .with_views(|views, _| {
            views.namespace("share-test", "tests/views");
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get(
                    "/events/{id}",
                    async |request: Request| -> laravel::Result<Json<Vec<ShareLink>>> {
                        let links = Share::current_page(&request, "Te invito")?
                            .whatsapp()
                            .links();
                        Ok(Json(links))
                    },
                );
                route.get("/views/picked", async || {
                    view(
                        "share-test::picked",
                        data! {
                            url => PAGE,
                            text => "<script>alert(1)</script> & más",
                            networks => ["x", "whatsapp"],
                        },
                    )
                });
                route.get("/views/defaults", async || {
                    view(
                        "share-test::defaults",
                        data! { url => PAGE, text => "Hola" },
                    )
                });
                route.get("/views/unknown-network", async || {
                    view(
                        "share-test::picked",
                        data! { url => PAGE, text => "Hola", networks => ["myspace"] },
                    )
                });
                route.get("/views/javascript-url", async || {
                    view(
                        "share-test::defaults",
                        data! { url => "javascript:alert(1)", text => "Hola" },
                    )
                });
            });
        })
}

fn create() -> Application {
    configure().create()
}

#[test]
fn links_follow_the_order_the_networks_were_added_in() {
    let networks: Vec<Network> = Share::page(PAGE, "Hola")
        .unwrap()
        .email()
        .reddit()
        .whatsapp()
        .linkedin()
        .telegram()
        .facebook()
        .x()
        .links()
        .into_iter()
        .map(|link| link.network)
        .collect();

    assert_eq!(
        networks,
        [
            Network::Email,
            Network::Reddit,
            Network::WhatsApp,
            Network::LinkedIn,
            Network::Telegram,
            Network::Facebook,
            Network::X,
        ]
    );
}

#[test]
fn html_escapes_a_script_in_the_text_and_the_class() {
    let html = Share::page(PAGE, "<script>alert(1)</script>")
        .unwrap()
        .x()
        .class(r#"btn" onmouseover="alert(1)"#)
        .html()
        .into_string();

    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains(r#"" onmouseover"#), "{html}");
    assert_eq!(
        html,
        r#"<a href="https://x.com/intent/tweet?url=https%3A%2F%2Fvenis.app%2Fe%2Fabc123&amp;text=%3Cscript%3Ealert%281%29%3C%2Fscript%3E" class="btn&quot; onmouseover=&quot;alert(1)" data-network="x" target="_blank" rel="noopener noreferrer">X</a>"#
    );
}

#[test]
fn html_writes_one_link_per_network_that_opens_in_a_new_tab() {
    let html = Share::page(PAGE, "")
        .unwrap()
        .whatsapp()
        .telegram()
        .html()
        .into_string();

    let anchors: Vec<&str> = html.lines().collect();
    assert_eq!(anchors.len(), 2);
    for anchor in anchors {
        assert!(anchor.contains(r#"target="_blank" rel="noopener noreferrer""#));
        assert!(anchor.contains(r#"class="share-link""#));
    }
}

#[test]
fn the_email_link_opens_the_mail_app_without_a_new_tab() {
    let html = Share::page(PAGE, "").unwrap().email().html().into_string();

    assert_eq!(
        html,
        r#"<a href="mailto:?body=https%3A%2F%2Fvenis.app%2Fe%2Fabc123" class="share-link" data-network="email">Email</a>"#
    );
}

#[test]
fn an_email_subject_is_one_line() {
    let share = Share::page(PAGE, "Fiesta\r\nBcc: a@example.com\n\ty más").unwrap();

    assert_eq!(
        share.clone().email().links()[0].url,
        "mailto:?subject=Fiesta%20Bcc%3A%20a%40example.com%20y%20m%C3%A1s&body=https%3A%2F%2Fvenis.app%2Fe%2Fabc123"
    );
    assert!(
        share.whatsapp().links()[0].url.contains("%0D%0A"),
        "a message can have several lines"
    );
}

#[laravel::test(app = create)]
async fn current_page_shares_the_full_url_of_the_request(app: Application) {
    let response = app.get("/events/abc123?ref=invite&lang=es").await;
    response.assert_ok();

    let links = response.json();
    let url = links[0]["url"].as_str().unwrap();
    assert_eq!(links[0]["network"], "whatsapp");
    assert!(
        url.starts_with("https://wa.me/?text=Te%20invito%20http"),
        "{url}"
    );
    assert!(
        url.ends_with("%2Fevents%2Fabc123%3Fref%3Dinvite%26lang%3Des"),
        "{url}"
    );
}

#[laravel::test(app = create)]
async fn current_page_leaves_out_a_query_that_makes_the_url_too_long(app: Application) {
    let query = "x".repeat(Share::MAX_URL_LENGTH);
    let response = app.get(format!("/events/abc123?filter={query}")).await;
    response.assert_ok();

    let links = response.json();
    let url = links[0]["url"].as_str().unwrap();
    assert!(url.ends_with("%2Fevents%2Fabc123"), "{url}");
}

#[test]
fn twitter_the_name_of_the_php_package_is_x() {
    assert_eq!("Twitter".parse::<Network>().unwrap(), Network::X);

    let networks: Networks = "twitter,x,whatsapp".parse().unwrap();
    assert_eq!(networks.to_string(), "x,whatsapp");
}

#[laravel::test(app = create)]
async fn share_links_renders_the_networks_a_view_names(app: Application) {
    app.get("/views/picked")
        .await
        .assert_ok()
        .assert_see_html(
            r#"<nav><a href="https://x.com/intent/tweet?url=https%3A%2F%2Fvenis.app%2Fe%2Fabc123&amp;text=%3Cscript%3Ealert%281%29%3C%2Fscript%3E%20%26%20m%C3%A1s" class="share-link" data-network="x" target="_blank" rel="noopener noreferrer">X</a>"#,
        )
        .assert_see_html(r#"data-network="whatsapp""#)
        .assert_dont_see_html("<script>");
}

#[laravel::test(app = create)]
async fn share_links_uses_the_default_networks_when_a_view_names_none(app: Application) {
    let response = app.get("/views/defaults").await;
    response.assert_ok();

    assert_eq!(
        data_networks(&response.text()),
        ["whatsapp", "telegram", "facebook", "x", "email"]
    );
}

#[laravel::test]
async fn the_default_networks_come_from_the_environment() {
    let response = configure()
        .with_envs([("SHARE_DEFAULT_NETWORKS", "Telegram, email")])
        .create()
        .get("/views/defaults")
        .await;
    response.assert_ok();

    assert_eq!(data_networks(&response.text()), ["telegram", "email"]);
}

#[test]
fn an_unknown_default_network_stops_the_application_from_starting() {
    let error = configure()
        .with_envs([("SHARE_DEFAULT_NETWORKS", "whatsapp,myspace")])
        .try_create()
        .err()
        .unwrap();

    assert!(matches!(error, StartupError::Env(_)));
    assert!(
        error.to_string().contains("`myspace` is not a network"),
        "{error}"
    );
}

#[laravel::test(app = create)]
async fn the_config_section_holds_the_default_networks(_app: Application) {
    let config = laravel::config();
    let networks = &config.section::<ShareConfig>().default_networks;

    assert_eq!(networks.to_string(), "whatsapp,telegram,facebook,x,email");
}

#[laravel::test(app = create)]
async fn an_unknown_network_in_a_view_is_an_error_not_a_panic(app: Application) {
    app.get("/views/unknown-network")
        .await
        .assert_server_error();
}

#[laravel::test(app = create)]
async fn a_javascript_url_never_reaches_a_view(app: Application) {
    app.get("/views/javascript-url")
        .await
        .assert_server_error()
        .assert_dont_see("javascript:");
}

fn data_networks(html: &str) -> Vec<&str> {
    html.split(r#"data-network=""#)
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}
