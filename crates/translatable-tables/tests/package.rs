//! Integration tests: translatable models in a Laravel Rust application on in-memory SQLite.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "fixtures and helpers fail the test on bad input"
)]

use std::sync::{Arc, Mutex};

use laravel::config::database::ConnectionConfig;
use laravel::db::{self, Builder, Direction};
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Next, Request, Response, middleware};
use laravel::model::{HasMany, Relation, create, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel_translatable_tables::{
    Locale, Locales, Translatable, TranslatableError, TranslatableTablesConfig,
    TranslatableTablesServiceProvider, TranslationQueries, Translations,
};

laravel::db::migrations!(fn migrations = "tests/migrations");

#[model]
struct Post {
    id: i64,
    slug: String,
    #[has_many]
    translations: HasMany<PostTranslation>,
}

#[model]
struct PostTranslation {
    id: i64,
    post_id: i64,
    locale: String,
    title: String,
    body: Option<String>,
    secret: Option<String>,
    created_at: Timestamp,
    updated_at: Timestamp,
}

impl Translatable for Post {
    type Translation = PostTranslation;

    const TRANSLATED_ATTRIBUTES: &'static [&'static str] = &["title", "body"];

    fn translations_relation()
    -> impl Relation<Self, Related = PostTranslation> + Fn(&Self) -> Builder<PostTranslation> {
        Post::translations
    }

    fn loaded_translations(&self) -> &HasMany<PostTranslation> {
        &self.translations
    }
}

fn configure() -> ApplicationBuilder {
    base().refresh_database()
}

fn base() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("TRANSLATABLE_TABLES_LOCALES", "en,es,fr"),
            ("TRANSLATABLE_TABLES_LOCALE", "en"),
            ("TRANSLATABLE_TABLES_FALLBACK_LOCALE", "en"),
        ])
        .with_migrations(migrations())
        .with_providers(|providers| {
            providers.add(TranslatableTablesServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/{locale}/posts", titles_in_locale);
                route
                    .get("/current-locale", current_locale)
                    .middleware(set_locale);
            });
        })
}

fn create() -> Application {
    configure().create()
}

/// `refresh_database` runs the whole test on one connection. Here the writes come from several.
fn on_a_sqlite_file() -> Application {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("translations.sqlite");
    let _ = std::fs::remove_file(&path);
    base()
        .with_env(
            "DATABASE_URL",
            format!("sqlite://{}?mode=rwc", path.display()),
        )
        .create()
}

fn with_fallback() -> Application {
    configure()
        .with_env("TRANSLATABLE_TABLES_USE_FALLBACK", "true")
        .create()
}

fn on_postgres() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("DB_CONNECTION", "pgsql"),
            ("DATABASE_URL", "postgres://127.0.0.1:1/never_connected"),
            ("TRANSLATABLE_TABLES_LOCALES", "en,es"),
        ])
        .with_providers(|providers| {
            providers.add(TranslatableTablesServiceProvider);
        })
        .create()
}

#[middleware]
async fn set_locale(request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(locale) = request.header("x-locale") {
        Locale::parse(locale)?.set_current()?;
    }
    Ok(next.run(request).await)
}

async fn current_locale() -> laravel::Result<String> {
    Ok(Locale::current()?.to_string())
}

async fn titles_in_locale(Params(locale): Params<String>) -> laravel::Result<String> {
    Locale::parse(&locale)?.set_current()?;
    let current = Locale::current()?;

    let posts = Post::query()
        .order_by_translation("title", Direction::Asc)?
        .with(Post::with_translations()?)
        .get()
        .await?;

    let mut titles = Vec::with_capacity(posts.len());
    for post in &posts {
        let translation = post.translation(&current).await?;
        titles.push(translation.map_or_else(|| "-".to_owned(), |translation| translation.title));
    }
    Ok(titles.join(","))
}

fn locale(text: &str) -> Locale {
    Locale::parse(text).unwrap()
}

async fn post(slug: &str, titles: &[(&str, &str)]) -> Post {
    let post = create!(Post { slug }).await.unwrap();
    let translations = titles
        .iter()
        .fold(Translations::new(), |translations, (text, title)| {
            translations.set(&locale(text), "title", *title)
        });
    post.save_translations(translations).await.unwrap();
    post
}

async fn translation_count() -> i64 {
    db::query!("SELECT COUNT(*) FROM post_translations")
        .scalar::<i64>()
        .await
        .unwrap()
        .unwrap()
}

#[laravel::test(app = create)]
async fn saves_spanish_and_english_and_reads_each_back() {
    let post = post("hello", &[("es", "Hola"), ("en", "Hello")]).await;

    let spanish = post.translate(&locale("es")).await.unwrap().unwrap();
    let english = post.translate(&locale("en")).await.unwrap().unwrap();

    assert_eq!(spanish.title, "Hola");
    assert_eq!(spanish.locale, "es");
    assert_eq!(english.title, "Hello");
    assert!(post.has_translation(&locale("es")).await.unwrap());
    assert!(!post.has_translation(&locale("fr")).await.unwrap());
}

#[laravel::test(app = create)]
async fn saving_again_updates_the_same_rows_and_keeps_unset_attributes() {
    let post = post("hello", &[("es", "Hola")]).await;
    let first = post.translate(&locale("es")).await.unwrap().unwrap();
    post.save_translations(Translations::new().set(&locale("es"), "body", "Cuerpo"))
        .await
        .unwrap();
    post.save_translations(
        Translations::new()
            .set(&locale("es"), "title", "Hola de nuevo")
            .set(&locale("es"), "body", "Cuerpo"),
    )
    .await
    .unwrap();

    let spanish = post.translate(&locale("es")).await.unwrap().unwrap();
    assert_eq!(spanish.title, "Hola de nuevo");
    assert_eq!(spanish.body.as_deref(), Some("Cuerpo"));
    assert_eq!(spanish.id, first.id);
    assert_eq!(spanish.created_at, first.created_at);
    assert!(spanish.updated_at >= first.updated_at);
    assert_eq!(translation_count().await, 1);
}

#[laravel::test(app = create)]
async fn saving_is_all_or_nothing() {
    let post = post("hello", &[("es", "Hola")]).await;

    let error = post
        .save_translations(
            Translations::new()
                .set(&locale("en"), "title", "Hello")
                .set(&locale("es"), "secret", "leaked"),
        )
        .await
        .unwrap_err();

    assert!(
        error
            .to_string()
            .contains("\"secret\" is not a translated attribute of `Post`")
    );
    assert_eq!(translation_count().await, 1);
    assert!(post.translate(&locale("en")).await.unwrap().is_none());
}

#[laravel::test(app = create)]
async fn a_failed_row_rolls_back_the_rows_before_it() {
    let post = post("hello", &[]).await;

    let error = post
        .save_translations(
            Translations::new()
                .set(&locale("en"), "title", "Hello")
                .set(&locale("es"), "body", "Cuerpo sin título"),
        )
        .await;

    assert!(
        error.is_err(),
        "a row without its required title should fail"
    );
    assert_eq!(translation_count().await, 0);
}

#[laravel::test(app = create)]
async fn saving_writes_to_the_connection_the_model_was_read_from() {
    let file = std::env::temp_dir().join(format!("translatable-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let url = format!("sqlite://{}?mode=rwc", file.display());
    db::manager().add_connection("tenant", ConnectionConfig::new(url));
    let tenant = db::connection("tenant").unwrap();
    for sql in [
        "create table posts (id integer primary key, slug text not null)",
        "create table post_translations (id integer primary key, post_id integer not null, \
         locale text not null, title text not null, body text, secret text, created_at text, \
         updated_at text, unique (post_id, locale))",
        "insert into posts values (1, 'theirs')",
    ] {
        tenant.query(sql).statement().await.unwrap();
    }
    let titles = async || {
        let query = PostTranslation::query().connection("tenant");
        let rows = query.order_by("locale").get().await.unwrap();
        rows.into_iter().map(|row| row.title).collect::<Vec<_>>()
    };

    // A post with the same key in the default database.
    let ours = post("ours", &[("es", "Nuestro")]).await;
    let theirs = Post::query().connection("tenant").first().await;
    let theirs = theirs.unwrap().unwrap();
    assert_eq!((ours.id, theirs.slug.as_str()), (theirs.id, "theirs"));

    theirs
        .save_translations(Translations::new().set(&locale("es"), "title", "Suyo"))
        .await
        .unwrap();
    // The second row misses its title, so neither is saved.
    let half = Translations::new()
        .set(&locale("en"), "title", "Theirs")
        .set(&locale("fr"), "body", "Corps");
    assert!(theirs.save_translations(half).await.is_err());

    let ours = ours.translate(&locale("es")).await.unwrap().unwrap();
    assert_eq!(ours.title, "Nuestro");
    assert_eq!(translation_count().await, 1);
    assert_eq!(titles().await, ["Suyo"]);
    std::fs::remove_file(&file).unwrap();
}

#[model]
struct Article {
    id: i64,
    slug: String,
    #[has_many]
    translations: HasMany<ArticleTranslation>,
}

#[model]
struct ArticleTranslation {
    id: Uuid,
    article_id: i64,
    locale: String,
    title: String,
}

impl Translatable for Article {
    type Translation = ArticleTranslation;

    const TRANSLATED_ATTRIBUTES: &'static [&'static str] = &["title"];

    fn translations_relation()
    -> impl Relation<Self, Related = ArticleTranslation> + Fn(&Self) -> Builder<ArticleTranslation>
    {
        Article::translations
    }

    fn loaded_translations(&self) -> &HasMany<ArticleTranslation> {
        &self.translations
    }
}

#[laravel::test(app = create)]
async fn translations_with_a_uuid_key_get_one() {
    for sql in [
        "create table articles (id integer primary key, slug text not null)",
        "create table article_translations (id text not null primary key, \
         article_id integer not null, locale text not null, title text not null, \
         unique (article_id, locale))",
    ] {
        let connection = db::default_connection().unwrap();
        connection.query(sql).statement().await.unwrap();
    }
    let article = create!(Article { slug: "hello" }).await.unwrap();
    let title = |text: &str| Translations::new().set(&locale("es"), "title", text.to_owned());

    article.save_translations(title("Hola")).await.unwrap();
    let first = article.translate(&locale("es")).await.unwrap().unwrap();
    article.save_translations(title("Buenas")).await.unwrap();
    let second = article.translate(&locale("es")).await.unwrap().unwrap();

    assert_eq!(
        (first.title.as_str(), second.title.as_str()),
        ("Hola", "Buenas")
    );
    assert_eq!(first.id, second.id);
}

#[laravel::test(app = with_fallback)]
async fn a_missing_locale_falls_back_when_the_fallback_is_on() {
    let post = post("hello", &[("en", "Hello")]).await;

    let french = post.translation(&locale("fr")).await.unwrap().unwrap();

    assert_eq!(french.locale, "en");
    assert_eq!(french.title, "Hello");
    assert!(post.translate(&locale("fr")).await.unwrap().is_none());
}

#[laravel::test(app = create)]
async fn a_missing_locale_is_none_when_the_fallback_is_off() {
    let post = post("hello", &[("en", "Hello")]).await;

    assert!(post.translation(&locale("fr")).await.unwrap().is_none());
    let default = post
        .translate_or_default(&locale("fr"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(default.locale, "en");
}

#[laravel::test(app = create)]
async fn where_translation_finds_the_model() {
    let hello = post("hello", &[("es", "Hola"), ("en", "Hello")]).await;
    post("bye", &[("es", "Adiós")]).await;

    let found = Post::query()
        .where_translation("title", "Hola")
        .unwrap()
        .get()
        .await
        .unwrap();
    let in_english = Post::query()
        .where_translation_in(&locale("en"), "title", "Hola")
        .unwrap()
        .get()
        .await
        .unwrap();
    let injected = Post::query()
        .where_translation("title", "' OR 1=1 --")
        .unwrap()
        .get()
        .await
        .unwrap();

    assert_eq!(
        found.iter().map(|post| post.id).collect::<Vec<_>>(),
        [hello.id]
    );
    assert!(in_english.is_empty());
    assert!(injected.is_empty());
}

#[laravel::test(app = create)]
async fn where_translation_binds_the_value_and_refuses_other_columns() {
    let sql = Post::query()
        .where_translation("title", "' OR 1=1 --")
        .unwrap()
        .to_sql()
        .unwrap();
    assert!(!sql.text().contains("OR 1=1"), "{}", sql.text());

    for attribute in [
        "secret",
        "locale",
        "post_id",
        "id",
        "title = title OR 1=1 --",
        "title\"",
    ] {
        let refused = Post::query().where_translation(attribute, "x");
        assert!(
            matches!(refused, Err(TranslatableError::UnknownAttribute { .. })),
            "{attribute:?} should be refused"
        );
        let refused = Post::query().order_by_translation(attribute, Direction::Asc);
        assert!(
            matches!(refused, Err(TranslatableError::UnknownAttribute { .. })),
            "{attribute:?} should be refused"
        );
    }
}

#[laravel::test(app = create)]
async fn order_by_translation_orders_by_the_current_locale() {
    post("one", &[("es", "Bravo"), ("en", "Zulu")]).await;
    post("two", &[("es", "Alfa"), ("en", "Yankee")]).await;
    post("three", &[("en", "Alpha")]).await;
    post("four", &[("es", "Charlie"), ("en", "Xray")]).await;

    locale("es").set_current().unwrap();
    let ascending = Post::query()
        .order_by_translation("title", Direction::Asc)
        .unwrap()
        .get()
        .await
        .unwrap();
    let descending = Post::query()
        .order_by_translation("title", Direction::Desc)
        .unwrap()
        .get()
        .await
        .unwrap();

    let slugs = |posts: &[Post]| {
        posts
            .iter()
            .map(|post| post.slug.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(slugs(&ascending), ["two", "one", "four", "three"]);
    assert_eq!(slugs(&descending), ["four", "one", "two", "three"]);
}

#[laravel::test(app = create)]
async fn the_translated_order_can_be_paginated_by_number_but_not_by_cursor() {
    for (slug, title) in [("b", "Banana"), ("a", "Apple"), ("c", "Cherry")] {
        post(slug, &[("en", title)]).await;
    }
    let query = Post::query();
    let query = query.order_by_translation("title", Direction::Asc).unwrap();

    let page = query.paginate(2).await.unwrap();
    let simple = query.simple_paginate(2).await.unwrap();

    let slugs = |posts: &[Post]| {
        posts
            .iter()
            .map(|post| post.slug.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(slugs(page.items()), ["a", "b"]);
    assert_eq!(slugs(simple.items()), ["a", "b"]);
    assert!(query.cursor_paginate(2).await.is_err());
}

#[laravel::test(app = create)]
async fn deleting_the_model_deletes_its_translations() {
    let hello = post("hello", &[("es", "Hola"), ("en", "Hello")]).await;
    post("bye", &[("es", "Adiós")]).await;

    hello.delete().await.unwrap();

    assert_eq!(translation_count().await, 1);
}

#[laravel::test(app = create)]
async fn a_list_of_50_models_with_translations_runs_2_queries() {
    for number in 0..50 {
        post(
            &format!("post-{number}"),
            &[("en", &format!("Post {number}")), ("es", "Entrada")],
        )
        .await;
    }
    let english = locale("en");

    let queries = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&queries);
    db::listen(move |query| recorded.lock().unwrap().push(query.sql.clone()));

    let posts = Post::query()
        .with(Post::with_translations().unwrap())
        .get()
        .await
        .unwrap();
    let mut titles = Vec::new();
    for post in &posts {
        titles.push(post.translate(&english).await.unwrap().unwrap().title);
    }

    assert_eq!(titles.len(), 50);
    assert_eq!(titles.first().map(String::as_str), Some("Post 0"));
    let queries = queries.lock().unwrap().clone();
    assert_eq!(queries.len(), 2, "{queries:#?}");
    assert!(queries[1].contains("post_translations"), "{queries:#?}");
}

#[laravel::test(app = create)]
async fn loaded_translations_answer_every_locale_without_a_query() {
    post("hello", &[("en", "Hello"), ("fr", "Bonjour")]).await;
    let posts = Post::query()
        .with(Post::with_translations().unwrap())
        .get()
        .await
        .unwrap();
    let post = posts.first().unwrap();

    let queries = Arc::new(Mutex::new(0_usize));
    let recorded = Arc::clone(&queries);
    db::listen(move |_| *recorded.lock().unwrap() += 1);

    let french = post.translate(&locale("fr")).await.unwrap().unwrap();
    assert_eq!(french.title, "Bonjour");
    assert!(post.has_translation(&locale("fr")).await.unwrap());
    assert!(!post.has_translation(&locale("es")).await.unwrap());
    assert!(post.translate(&locale("es")).await.unwrap().is_none());
    assert_eq!(*queries.lock().unwrap(), 0);
}

#[laravel::test(app = create)]
async fn without_the_eager_load_each_model_runs_its_own_query() {
    for number in 0..5 {
        post(&format!("post-{number}"), &[("en", "Post")]).await;
    }

    let queries = Arc::new(Mutex::new(0_usize));
    let recorded = Arc::clone(&queries);
    db::listen(move |_| *recorded.lock().unwrap() += 1);

    for post in Post::query().get().await.unwrap() {
        post.translate(&locale("en")).await.unwrap();
    }

    assert_eq!(*queries.lock().unwrap(), 6);
}

#[laravel::test(app = create)]
async fn a_route_lists_posts_in_the_locale_it_names(app: Application) {
    post("one", &[("es", "Bravo"), ("en", "Zulu")]).await;
    post("two", &[("es", "Alfa"), ("en", "Yankee")]).await;
    post("three", &[("en", "Alpha")]).await;

    app.get("/es/posts")
        .await
        .assert_ok()
        .assert_see("Alfa,Bravo,-");
    app.get("/en/posts")
        .await
        .assert_ok()
        .assert_see("Alpha,Yankee,Zulu");
    app.get("/de/posts").await.assert_not_found();
}

#[laravel::test(app = create)]
async fn a_middleware_sets_the_locale_for_its_request_only(app: Application) {
    app.get("/current-locale")
        .header("x-locale", "es")
        .await
        .assert_ok()
        .assert_see("es");
    app.get("/current-locale")
        .await
        .assert_ok()
        .assert_see("en");
    app.get("/current-locale")
        .header("x-locale", "' OR 1=1")
        .await
        .assert_not_found();
}

#[laravel::test(app = create)]
async fn the_current_locale_is_the_configured_one_until_a_request_sets_another() {
    assert_eq!(Locale::current().unwrap().as_str(), "en");

    locale("fr").set_current().unwrap();

    assert_eq!(Locale::current().unwrap().as_str(), "fr");
    let locales = Locales::configured().unwrap();
    assert_eq!(locales.all().len(), 3);
    assert_eq!(locales.fallback().map(Locale::as_str), Some("en"));
    assert!(matches!(
        Locale::parse("de"),
        Err(TranslatableError::UnsupportedLocale(_))
    ));
}

#[laravel::test(app = create)]
async fn the_provider_loads_the_settings(app: Application) {
    let config = app.config();
    let section = config.section::<TranslatableTablesConfig>();

    assert_eq!(section.locales, ["en", "es", "fr"]);
    assert_eq!(section.fallback_locale.as_deref(), Some("en"));
    assert!(!section.use_fallback);
}

#[laravel::test]
async fn inconsistent_settings_stop_the_application_from_booting() {
    let error = configure()
        .with_env("TRANSLATABLE_TABLES_LOCALE", "de")
        .create()
        .boot()
        .await
        .expect_err("booting should fail")
        .to_string();

    assert!(error.contains("TRANSLATABLE_TABLES_LOCALE"), "{error}");
}

#[laravel::test(app = on_postgres)]
async fn translated_queries_compile_to_bound_sql_on_postgres() {
    let sql = Post::query()
        .where_translation("title", "Hola")
        .unwrap()
        .order_by_translation("title", Direction::Desc)
        .unwrap()
        .to_sql()
        .unwrap();

    assert!(sql.text().contains("exists"), "{}", sql.text());
    assert!(sql.text().contains("$3"), "{}", sql.text());
    assert!(!sql.text().contains("Hola"), "{}", sql.text());
    assert!(!sql.text().contains("'en'"), "{}", sql.text());
}

#[laravel::test(app = on_a_sqlite_file)]
async fn simultaneous_saves_wait_for_each_other_on_sqlite(app: Application) {
    app.command("migrate --force").await;
    let mut posts = Vec::new();
    for number in 0..10 {
        let post = create!(Post {
            slug: format!("post-{number}")
        })
        .await;
        posts.push(post.unwrap().id);
    }

    for title in ["created", "updated"] {
        let pending: Vec<_> = posts
            .iter()
            .map(|&id| {
                laravel::task::spawn(async move {
                    let post = Post::find(id).await?.or_abort(404)?;
                    let translations = Translations::new()
                        .set(&Locale::parse("en")?, "title", title)
                        .set(&Locale::parse("es")?, "title", title);
                    post.save_translations(translations).await
                })
            })
            .collect();
        for save in pending {
            save.await.unwrap().unwrap();
        }
        let saved = PostTranslation::query()
            .filter(PostTranslation::title.eq(title))
            .count()
            .await
            .unwrap();
        assert_eq!(saved, 20);
    }
}
