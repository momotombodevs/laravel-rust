//! Integration tests: issuing tickets, the signed `.pkpass`, the Google Wallet link, the Apple
//! Wallet web service, and updates, inside a Laravel Rust application. Every credential is
//! generated when the tests start; nothing reaches Apple or Google.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "fixtures and helpers fail the test on bad input"
)]

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::str::FromStr;
use std::sync::LazyLock;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use cms::content_info::ContentInfo;
use cms::signed_data::SignedData;
use const_oid::db::rfc5911;
use der::asn1::OctetString;
use der::pem::LineEnding;
use der::{Decode, Encode, EncodePem};
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Download, Redirect, client};
use laravel::routing::Params;
use laravel::testing::prelude::*;
use laravel::time::ZonedDateTime;
use laravel_mobile_pass::{
    EventTicketPassBuilder, GoogleUpdate, Labels, MobilePass, MobilePassError,
    MobilePassServiceProvider, Rgb,
};
use p12_keystore::{KeyStore, KeyStoreEntry, LocalKeyId, PrivateKeyChain};
use rsa::pkcs1v15::{Signature, SigningKey, VerifyingKey};
use rsa::pkcs8::{DecodePublicKey, EncodePrivateKey, EncodePublicKey};
use rsa::signature::Verifier;
use serde_json::{Value, json};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use x509_cert::builder::profile::BuilderProfile;
use x509_cert::builder::{Builder, CertificateBuilder};
use x509_cert::ext::Extension;
use x509_cert::name::Name;
use x509_cert::serial_number::SerialNumber;
use x509_cert::spki::{SubjectPublicKeyInfoOwned, SubjectPublicKeyInfoRef};
use x509_cert::time::Validity;
use x509_cert::{Certificate, TbsCertificate};

const PASS_TYPE_ID: &str = "pass.com.example.tickets";
const ISSUER_ID: &str = "3388000000012345678";
const EVENT_ID: &str = "concert-2026";
const P12_PASSWORD: &str = "test-only";
const SERVICE_ACCOUNT_EMAIL: &str = "wallet@example-project.iam.gserviceaccount.com";
const WALLET_API: &str = "https://walletobjects.googleapis.com/walletobjects/v1";

struct TestCredentials {
    pass_certificate_p12: String,
    pass_certificate_p12_without_uid: String,
    pass_certificate_der: Vec<u8>,
    wwdr_pem: String,
    service_account_json: String,
    public_key_pem: String,
}

/// A certificate with any subject: the profiles of `x509-cert` refuse the `UID` that Apple's have.
struct SelfSigned(Name);

impl BuilderProfile for SelfSigned {
    fn get_issuer(&self, subject: &Name) -> Name {
        subject.clone()
    }

    fn get_subject(&self) -> Name {
        self.0.clone()
    }

    fn build_extensions(
        &self,
        _: SubjectPublicKeyInfoRef<'_>,
        _: SubjectPublicKeyInfoRef<'_>,
        _: &TbsCertificate,
    ) -> x509_cert::builder::Result<Vec<Extension>> {
        Ok(Vec::new())
    }
}

static CREDENTIALS: LazyLock<TestCredentials> = LazyLock::new(|| {
    let key = rsa::PrivateKey::new(&mut getrandom::SysRng, 2048).unwrap();
    let signing_key = SigningKey::<Sha256>::new(key.clone());
    let public_key = key.to_public_key();

    let certificate = |subject: &str, serial: u32| -> Certificate {
        CertificateBuilder::new(
            SelfSigned(Name::from_str(subject).unwrap()),
            SerialNumber::from(serial),
            Validity::from_now(Duration::from_secs(3600)).unwrap(),
            SubjectPublicKeyInfoOwned::from_key(&public_key).unwrap(),
        )
        .unwrap()
        .build::<_, Signature>(&signing_key)
        .unwrap()
    };
    let pass_certificate = certificate(
        "UID=pass.com.example.tickets,CN=Pass Type ID: pass.com.example.tickets,O=Example Tickets,C=NI",
        7,
    );
    let without_uid = certificate("CN=Self-signed,O=Example Tickets,C=NI", 9);
    let wwdr = certificate("CN=Test WWDR Intermediate,O=Test Only,C=US", 8);

    let pkcs8 = key.to_pkcs8_der().unwrap();
    let pass_certificate_der = pass_certificate.to_der().unwrap();
    let p12 = |certificate_der: &[u8]| {
        let mut store = KeyStore::new();
        store.add_entry(
            "pass",
            KeyStoreEntry::PrivateKeyChain(PrivateKeyChain::new(
                LocalKeyId(vec![1]),
                p12_keystore::PrivateKey::from_der(pkcs8.as_bytes()).unwrap(),
                [p12_keystore::Certificate::from_der(certificate_der).unwrap()],
            )),
        );
        STANDARD.encode(store.writer(P12_PASSWORD).write().unwrap())
    };

    let private_key_pem = key.to_pkcs8_pem(LineEnding::LF).unwrap();
    TestCredentials {
        pass_certificate_p12: p12(&pass_certificate_der),
        pass_certificate_p12_without_uid: p12(&without_uid.to_der().unwrap()),
        pass_certificate_der,
        wwdr_pem: wwdr.to_pem(LineEnding::LF).unwrap(),
        service_account_json: json!({
            "type": "service_account",
            "client_email": SERVICE_ACCOUNT_EMAIL,
            "private_key_id": "test-key-1",
            "private_key": private_key_pem.as_str(),
        })
        .to_string(),
        public_key_pem: public_key.to_public_key_pem(LineEnding::LF).unwrap(),
    }
});

async fn apple_wallet(Params(serial): Params<String>) -> laravel::Result<Download> {
    let pass = MobilePass::find_by_serial_number(&serial)
        .await?
        .or_abort(404)?;
    pass.download().await
}

async fn postpone(Params(event_id): Params<String>) -> laravel::Result<String> {
    let report = MobilePass::update_event(&event_id, |event| {
        event.start_date = date("2026-12-20T20:30:00-06:00[-06:00]");
    })
    .await?;
    Ok(report.passes.to_string())
}

async fn rename(Params(serial): Params<String>) -> laravel::Result<String> {
    let mut pass = MobilePass::find_by_serial_number(&serial)
        .await?
        .or_abort(404)?;
    let report = pass
        .update_ticket(|ticket| ticket.attendee_name = "Ana María López".into())
        .await?;
    Ok(report.passes.to_string())
}

async fn google_wallet(Params(serial): Params<String>) -> laravel::Result<Redirect> {
    let pass = MobilePass::find_by_serial_number(&serial)
        .await?
        .or_abort(404)?;
    Ok(Redirect::to(pass.google_wallet_url().await?))
}

fn base() -> ApplicationBuilder {
    base_without_database().refresh_database()
}

fn base_without_database() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(MobilePassServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/tickets/{serial}/apple-wallet", apple_wallet);
                route.get("/tickets/{serial}/google-wallet", google_wallet);
                route.get("/events/{event_id}/postpone", postpone);
                route.get("/tickets/{serial}/rename", rename);
            });
        })
        .with_envs([
            ("DATABASE_URL", "sqlite::memory:"),
            ("APP_NAME", "Example Tickets"),
            ("APP_URL", "https://tickets.example.com"),
        ])
}

fn configure() -> ApplicationBuilder {
    let credentials = &*CREDENTIALS;
    base().with_envs([
        ("MOBILE_PASS_APPLE_TEAM_ID", "A1B2C3D4E5"),
        ("MOBILE_PASS_APPLE_PASS_TYPE_ID", PASS_TYPE_ID),
        (
            "MOBILE_PASS_APPLE_CERTIFICATE",
            credentials.pass_certificate_p12.as_str(),
        ),
        ("MOBILE_PASS_APPLE_CERTIFICATE_PASSWORD", P12_PASSWORD),
        (
            "MOBILE_PASS_APPLE_WWDR_CERTIFICATE",
            credentials.wwdr_pem.as_str(),
        ),
        ("MOBILE_PASS_GOOGLE_ISSUER_ID", ISSUER_ID),
        (
            "MOBILE_PASS_GOOGLE_SERVICE_ACCOUNT",
            credentials.service_account_json.as_str(),
        ),
    ])
}

fn create() -> Application {
    configure().create()
}

/// `refresh_database` runs the whole test on one connection. Here the writes come from several.
fn create_on_a_sqlite_file() -> Application {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("mobile-pass.sqlite");
    let _ = std::fs::remove_file(&path);
    base_without_database()
        .with_env(
            "DATABASE_URL",
            format!("sqlite://{}?mode=rwc", path.display()),
        )
        .create()
}

fn create_unconfigured() -> Application {
    base().create()
}

fn create_with_three_devices_per_pass() -> Application {
    configure()
        .with_envs([("MOBILE_PASS_APPLE_MAX_DEVICES_PER_PASS", "3")])
        .create()
}

fn create_with_many_google_origins() -> Application {
    let origins: Vec<String> = (0..40)
        .map(|number| format!("https://storefront-{number}.tickets.example.com"))
        .collect();
    configure()
        .with_envs([("MOBILE_PASS_GOOGLE_ORIGINS", origins.join(",").as_str())])
        .create()
}

fn create_with_two_requests_per_minute() -> Application {
    configure()
        .with_envs([("MOBILE_PASS_THROTTLE_PER_MINUTE", "2")])
        .create()
}

fn create_with_another_pass_type() -> Application {
    configure()
        .with_envs([("MOBILE_PASS_APPLE_PASS_TYPE_ID", "pass.com.example.coupons")])
        .create()
}

fn create_with_a_certificate_without_uid() -> Application {
    configure()
        .with_envs([(
            "MOBILE_PASS_APPLE_CERTIFICATE",
            CREDENTIALS.pass_certificate_p12_without_uid.as_str(),
        )])
        .create()
}

fn google_fake() -> client::HttpFake {
    client::fake().with(
        "oauth2.googleapis.com/token",
        json!({ "access_token": "google-access-token", "expires_in": 3599 }),
    )
}

fn date(text: &str) -> ZonedDateTime {
    text.parse().unwrap()
}

fn ticket(attendee: &str, code: &str) -> EventTicketPassBuilder {
    EventTicketPassBuilder::new(EVENT_ID)
        .event_name("Lakeside Concert")
        .event_start_date(date("2026-12-20T19:00:00-06:00[-06:00]"))
        .venue_name("Teatro Rubén Darío")
        .venue_address("Managua, Nicaragua")
        .attendee_name(attendee)
        .barcode(code)
        .background_color("#1d4ed8".parse::<Rgb>().unwrap())
}

fn unzip(pkpass: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(pkpass)).unwrap();
    let mut files = BTreeMap::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        files.insert(file.name().unwrap().into_owned(), bytes);
    }
    files
}

async fn pass_json(pass: &MobilePass) -> Value {
    let files = unzip(&pass.generate().await.unwrap());
    serde_json::from_slice(&files["pass.json"]).unwrap()
}

async fn authentication_token(pass: &MobilePass) -> String {
    pass_json(pass).await["authenticationToken"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn registration_url(device: &str, serial: &str) -> String {
    format!("/mobile-pass/v1/devices/{device}/registrations/{PASS_TYPE_ID}/{serial}")
}

async fn register(app: &Application, pass: &MobilePass, device: &str, push_token: &str) {
    let token = authentication_token(pass).await;
    app.post(registration_url(device, &pass.serial_number))
        .header("authorization", format!("ApplePass {token}"))
        .json(json!({ "pushToken": push_token }))
        .await
        .assert_status(201);
}

#[laravel::test(app = create)]
async fn the_pkpass_holds_pass_json_a_manifest_and_a_signature(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0001").save().await.unwrap();
    let files = unzip(&pass.generate().await.unwrap());

    for name in ["pass.json", "manifest.json", "signature", "icon.png"] {
        assert!(files.contains_key(name), "{name} is missing");
    }

    let manifest: BTreeMap<String, String> =
        serde_json::from_slice(&files["manifest.json"]).unwrap();
    let hashed: Vec<&String> = manifest.keys().collect();
    let expected: Vec<&String> = files
        .keys()
        .filter(|name| *name != "manifest.json" && *name != "signature")
        .collect();
    assert_eq!(hashed, expected);
    for (name, hash) in &manifest {
        let actual: String = Sha1::digest(&files[name])
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(hash, &actual, "the SHA-1 of {name} does not match");
    }

    let pass_json: Value = serde_json::from_slice(&files["pass.json"]).unwrap();
    assert_eq!(pass_json["formatVersion"], 1);
    assert_eq!(pass_json["passTypeIdentifier"], PASS_TYPE_ID);
    assert_eq!(pass_json["teamIdentifier"], "A1B2C3D4E5");
    assert_eq!(pass_json["serialNumber"], pass.serial_number.as_str());
    assert_eq!(pass_json["organizationName"], "Example Tickets");
    assert_eq!(pass_json["backgroundColor"], "rgb(29, 78, 216)");
    assert_eq!(pass_json["relevantDate"], "2026-12-20T19:00:00-06:00");
    assert_eq!(
        pass_json["barcodes"][0],
        json!({
            "format": "PKBarcodeFormatQR",
            "message": "TICKET-0001",
            "messageEncoding": "iso-8859-1",
            "altText": "TICKET-0001",
        })
    );
    let fields = &pass_json["eventTicket"];
    assert_eq!(fields["primaryFields"][0]["value"], "Lakeside Concert");
    assert_eq!(fields["secondaryFields"][0]["value"], "Teatro Rubén Darío");
    assert_eq!(fields["auxiliaryFields"][0]["value"], "Ana López");
    assert_eq!(
        fields["headerFields"][0]["value"],
        "2026-12-20T19:00:00-06:00"
    );
    assert_eq!(
        pass_json["webServiceURL"],
        "https://tickets.example.com/mobile-pass"
    );
    assert!(pass_json["authenticationToken"].as_str().unwrap().len() >= 32);
}

#[laravel::test(app = create)]
async fn the_signature_verifies_with_the_pass_certificate(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0002").save().await.unwrap();
    let files = unzip(&pass.generate().await.unwrap());
    let manifest = &files["manifest.json"];

    let content = ContentInfo::from_der(&files["signature"]).unwrap();
    assert_eq!(content.content_type, rfc5911::ID_SIGNED_DATA);
    let signed: SignedData = content.content.decode_as().unwrap();
    assert!(
        signed.encap_content_info.econtent.is_none(),
        "the signature must be detached"
    );
    let certificates: Vec<Vec<u8>> = signed
        .certificates
        .as_ref()
        .unwrap()
        .0
        .iter()
        .map(|choice| choice.to_der().unwrap())
        .collect();
    assert_eq!(certificates.len(), 2, "the pass and WWDR certificates");

    let signer_info = signed.signer_infos.0.iter().next().unwrap();
    let attributes = signer_info.signed_attrs.as_ref().unwrap();
    let attribute = |oid| {
        attributes
            .iter()
            .find(|attribute| attribute.oid == oid)
            .unwrap()
            .values
            .iter()
            .next()
            .unwrap()
            .clone()
    };
    let digest: OctetString = attribute(rfc5911::ID_MESSAGE_DIGEST).decode_as().unwrap();
    assert_eq!(digest.as_bytes(), Sha256::digest(manifest).as_slice());
    let content_type: const_oid::ObjectIdentifier =
        attribute(rfc5911::ID_CONTENT_TYPE).decode_as().unwrap();
    assert_eq!(content_type, rfc5911::ID_DATA);
    attribute(rfc5911::ID_SIGNING_TIME);

    let certificate = Certificate::from_der(&CREDENTIALS.pass_certificate_der).unwrap();
    let public_key = rsa::PublicKey::from_public_key_der(
        &certificate
            .tbs_certificate()
            .subject_public_key_info()
            .to_der()
            .unwrap(),
    )
    .unwrap();
    let verifying_key = VerifyingKey::<Sha256>::new(public_key);
    let signature = Signature::try_from(signer_info.signature.as_bytes()).unwrap();
    verifying_key
        .verify(&attributes.to_der().unwrap(), &signature)
        .unwrap();
}

#[laravel::test(app = create)]
async fn the_google_link_creates_the_ticket_and_signs_only_its_id(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0003").save().await.unwrap();
    let http = google_fake()
        .with(&format!("{WALLET_API}/eventTicketClass/*"), 404)
        .with(&format!("{WALLET_API}/eventTicketObject/*"), 404)
        .with(&format!("{WALLET_API}/*"), json!({}))
        .prevent_stray_requests();

    let url = pass.google_wallet_url().await.unwrap();

    let jwt = url
        .strip_prefix("https://pay.google.com/gp/v/save/")
        .unwrap();
    assert!(jwt.len() <= 1800);
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(&["google"]);
    validation.required_spec_claims.clear();
    validation.validate_exp = false;
    let key = DecodingKey::from_rsa_pem(CREDENTIALS.public_key_pem.as_bytes()).unwrap();
    let token = jsonwebtoken::decode::<Value>(jwt, &key, &validation).unwrap();
    assert_eq!(token.header.kid.as_deref(), Some("test-key-1"));
    let claims = token.claims;
    assert_eq!(claims["iss"], SERVICE_ACCOUNT_EMAIL);
    assert_eq!(claims["typ"], "savetowallet");
    assert_eq!(claims["origins"], json!(["https://tickets.example.com"]));
    assert_eq!(
        claims["payload"],
        json!({
            "eventTicketObjects": [{
                "id": format!("{ISSUER_ID}.{}", pass.serial_number),
                "classId": format!("{ISSUER_ID}.{EVENT_ID}"),
            }],
        })
    );
    let forged = format!("{jwt}x");
    assert!(jsonwebtoken::decode::<Value>(&forged, &key, &validation).is_err());

    let inserted = |resource: &str| {
        http.sent()
            .into_iter()
            .find(|request| {
                request.method() == "POST" && request.url() == format!("{WALLET_API}/{resource}")
            })
            .unwrap()
            .json::<Value>()
            .unwrap()
    };
    let class = inserted("eventTicketClass");
    assert_eq!(class["id"], format!("{ISSUER_ID}.{EVENT_ID}"));
    assert_eq!(class["issuerName"], "Example Tickets");
    assert_eq!(
        class["eventName"]["defaultValue"]["value"],
        "Lakeside Concert"
    );
    assert_eq!(
        class["venue"]["name"]["defaultValue"]["value"],
        "Teatro Rubén Darío"
    );
    assert_eq!(class["dateTime"]["start"], "2026-12-20T19:00:00-06:00");
    assert_eq!(class["hexBackgroundColor"], "#1d4ed8");
    let object = inserted("eventTicketObject");
    assert_eq!(object["id"], format!("{ISSUER_ID}.{}", pass.serial_number));
    assert_eq!(object["classId"], format!("{ISSUER_ID}.{EVENT_ID}"));
    assert_eq!(object["state"], "ACTIVE");
    assert_eq!(object["ticketHolderName"], "Ana López");
    assert_eq!(object["barcode"]["type"], "QR_CODE");
    assert_eq!(object["barcode"]["value"], "TICKET-0003");
}

#[laravel::test(app = create)]
async fn the_google_link_updates_a_ticket_another_request_just_created(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0018").save().await.unwrap();
    let object_url = format!(
        "{WALLET_API}/eventTicketObject/{ISSUER_ID}.{}",
        pass.serial_number
    );
    let http = google_fake()
        .with(&format!("{WALLET_API}/eventTicketClass/*"), json!({}))
        .with(
            &format!("{WALLET_API}/eventTicketObject/*"),
            client::sequence().push(404).push(json!({})),
        )
        .with(&format!("{WALLET_API}/eventTicketObject"), 409)
        .prevent_stray_requests();

    assert!(pass.google_wallet_url().await.is_ok());

    let calls: Vec<(String, String)> = http
        .sent()
        .into_iter()
        .filter(|request| request.url().contains("eventTicketObject"))
        .map(|request| (request.method().to_string(), request.url().to_owned()))
        .collect();
    assert_eq!(
        calls,
        [
            ("PATCH".to_owned(), object_url.clone()),
            ("POST".to_owned(), format!("{WALLET_API}/eventTicketObject")),
            ("PATCH".to_owned(), object_url),
        ]
    );
}

#[laravel::test(app = create_with_many_google_origins)]
async fn a_google_link_too_long_for_google_is_an_error(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0019").save().await.unwrap();
    let http = client::fake().prevent_stray_requests();

    let error = pass.google_wallet_url().await.unwrap_err().to_string();

    assert!(error.contains("MOBILE_PASS_GOOGLE_ORIGINS"), "{error}");
    http.assert_nothing_sent();
}

#[laravel::test(app = create)]
async fn the_web_service_registers_serves_and_unregisters_a_device(app: Application) {
    let pass = ticket("Ana López", "TICKET-0004").save().await.unwrap();
    let token = authentication_token(&pass).await;
    let authorization = format!("ApplePass {token}");
    let url = registration_url("device1", &pass.serial_number);

    register(&app, &pass, "device1", "a1b2c3").await;
    app.post(&url)
        .header("authorization", &authorization)
        .json(json!({ "pushToken": "d4e5f6" }))
        .await
        .assert_status(200);
    app.assert_database_has(
        "mobile_pass_apple_registrations",
        json!({ "device_library_identifier": "device1", "push_token": "d4e5f6" }),
    )
    .await;
    app.assert_database_count("mobile_pass_apple_registrations", 1)
        .await;

    let list = format!("/mobile-pass/v1/devices/device1/registrations/{PASS_TYPE_ID}");
    let response = app.get(&list).await;
    response
        .assert_status(200)
        .assert_json_path("serialNumbers", json!([pass.serial_number]));
    let tag = response.json()["lastUpdated"].as_str().unwrap().to_owned();
    app.get(format!("{list}?passesUpdatedSince={tag}"))
        .await
        .assert_status(204);
    app.get(format!(
        "/mobile-pass/v1/devices/unknown/registrations/{PASS_TYPE_ID}"
    ))
    .await
    .assert_status(204);

    app.travel(2.seconds());
    let latest = format!(
        "/mobile-pass/v1/passes/{PASS_TYPE_ID}/{}",
        pass.serial_number
    );
    let response = app
        .get(&latest)
        .header("authorization", &authorization)
        .await;
    response
        .assert_status(200)
        .assert_header("content-type", "application/vnd.apple.pkpass")
        .assert_header_present("last-modified");
    let last_modified = response.header("last-modified").unwrap().to_owned();
    app.get(&latest)
        .header("authorization", &authorization)
        .header("if-modified-since", &last_modified)
        .await
        .assert_status(304);

    app.delete(&url)
        .header("authorization", &authorization)
        .await
        .assert_status(200);
    app.assert_database_count("mobile_pass_apple_registrations", 0)
        .await;
}

#[laravel::test(app = create)]
async fn the_web_service_rejects_requests_without_the_pass_token(app: Application) {
    let pass = ticket("Ana López", "TICKET-0005").save().await.unwrap();
    let other = ticket("Luis Pérez", "TICKET-0006").save().await.unwrap();
    let token = authentication_token(&pass).await;
    let other_token = authentication_token(&other).await;
    let url = registration_url("device1", &pass.serial_number);
    let body = json!({ "pushToken": "a1b2c3" });

    app.post(&url).json(&body).await.assert_status(401);
    app.post(&url)
        .header("authorization", format!("ApplePass {other_token}"))
        .json(&body)
        .await
        .assert_status(401);
    app.post(&url)
        .header("authorization", format!("Bearer {token}"))
        .json(&body)
        .await
        .assert_status(401);
    app.post(registration_url("device1", "no-such-serial"))
        .header("authorization", format!("ApplePass {token}"))
        .json(&body)
        .await
        .assert_status(401);
    app.post(format!(
        "/mobile-pass/v1/devices/device1/registrations/pass.com.other/{}",
        pass.serial_number
    ))
    .header("authorization", format!("ApplePass {token}"))
    .json(&body)
    .await
    .assert_status(401);
    app.get(format!(
        "/mobile-pass/v1/passes/{PASS_TYPE_ID}/{}",
        pass.serial_number
    ))
    .await
    .assert_status(401);
    app.delete(&url).await.assert_status(401);

    app.post(&url)
        .header("authorization", format!("ApplePass {token}"))
        .json(json!({ "pushToken": "not hex!" }))
        .await
        .assert_status(400);
    app.post(registration_url("device%201", &pass.serial_number))
        .header("authorization", format!("ApplePass {token}"))
        .json(&body)
        .await
        .assert_status(400);
    app.assert_database_count("mobile_pass_apple_registrations", 0)
        .await;

    app.post("/mobile-pass/v1/log")
        .json(json!({ "logs": ["Web service error for pass.com.example.tickets"] }))
        .await
        .assert_status(200);
}

#[laravel::test(app = create)]
async fn updating_the_event_pushes_to_every_device_and_patches_google(app: Application) {
    let first = ticket("Ana López", "TICKET-0007").save().await.unwrap();
    let second = ticket("Luis Pérez", "TICKET-0008").save().await.unwrap();
    let elsewhere = EventTicketPassBuilder::new("another-event")
        .event_name("Another Event")
        .event_start_date(date("2026-12-21T19:00:00-06:00[-06:00]"))
        .venue_name("Elsewhere")
        .attendee_name("Marta Ruiz")
        .barcode("TICKET-0009")
        .save()
        .await
        .unwrap();
    register(&app, &first, "phone1", "aaaa01").await;
    register(&app, &first, "watch1", "aaaa02").await;
    register(&app, &second, "phone2", "aaaa03").await;
    register(&app, &elsewhere, "phone3", "aaaa04").await;

    let http = google_fake()
        .with("api.push.apple.com/*", 200)
        .with("walletobjects.googleapis.com/*", json!({}))
        .prevent_stray_requests();

    let report = MobilePass::update_event(EVENT_ID, |event| {
        event.start_date = date("2026-12-20T20:30:00-06:00[-06:00]");
    })
    .await
    .unwrap();

    assert_eq!(report.passes, 2);
    assert_eq!(report.apple_notified, 3);
    assert_eq!(report.apple_failed, 0);
    assert!(matches!(report.google, GoogleUpdate::Updated));
    assert!(report.is_complete());

    let pushes: Vec<_> = http
        .sent()
        .into_iter()
        .filter(|request| request.url().contains("api.push.apple.com"))
        .collect();
    assert_eq!(pushes.len(), 3);
    for request in &pushes {
        assert_eq!(request.method(), "POST");
        assert_eq!(request.header("apns-topic"), Some(PASS_TYPE_ID));
        assert_eq!(request.body(), b"{}");
    }
    let mut tokens: Vec<&str> = pushes
        .iter()
        .map(|request| request.url().rsplit('/').next().unwrap())
        .collect();
    tokens.sort_unstable();
    assert_eq!(tokens, ["aaaa01", "aaaa02", "aaaa03"]);

    http.assert_sent(|request| {
        request.url().contains("oauth2.googleapis.com/token")
            && String::from_utf8_lossy(request.body())
                .contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer")
    });
    http.assert_sent(|request| {
        request.method() == "PATCH"
            && request.url().ends_with(&format!(
                "/walletobjects/v1/eventTicketClass/{ISSUER_ID}.{EVENT_ID}"
            ))
            && request.header("authorization") == Some("Bearer google-access-token")
            && request.json::<Value>().unwrap()["dateTime"]["start"] == "2026-12-20T20:30:00-06:00"
    });

    let reloaded = MobilePass::find_by_serial_number(&second.serial_number)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        pass_json(&reloaded).await["relevantDate"],
        "2026-12-20T20:30:00-06:00"
    );
}

#[laravel::test(app = create)]
async fn updating_a_ticket_patches_its_google_object_and_drops_gone_devices(app: Application) {
    let mut pass = ticket("Ana López", "TICKET-0010").save().await.unwrap();
    register(&app, &pass, "phone1", "bbbb01").await;
    register(&app, &pass, "phone2", "bbbb02").await;

    let http = google_fake()
        .with("api.push.apple.com/3/device/bbbb01", 200)
        .with(
            "api.push.apple.com/3/device/bbbb02",
            client::response()
                .status(410)
                .json(json!({ "reason": "Unregistered" })),
        )
        .with(&format!("{WALLET_API}/eventTicketObject/*"), 404)
        .with(&format!("{WALLET_API}/*"), json!({}))
        .prevent_stray_requests();

    let report = pass
        .update_ticket(|ticket| ticket.attendee_name = "Ana María López".to_owned())
        .await
        .unwrap();

    assert_eq!(report.apple_notified, 1);
    assert_eq!(report.apple_unregistered, 1);
    assert!(matches!(report.google, GoogleUpdate::Updated));
    http.assert_sent(|request| {
        request.method() == "PATCH"
            && request.url().ends_with(&format!(
                "/eventTicketObject/{ISSUER_ID}.{}",
                pass.serial_number
            ))
    });
    http.assert_sent(|request| {
        request.method() == "POST"
            && request.url() == format!("{WALLET_API}/eventTicketObject")
            && request.json::<Value>().unwrap()["ticketHolderName"] == "Ana María López"
    });
    app.assert_database_count("mobile_pass_apple_registrations", 1)
        .await;
    app.assert_database_missing(
        "mobile_pass_apple_registrations",
        json!({ "device_library_identifier": "phone2" }),
    )
    .await;

    let moved = pass
        .update_ticket(|ticket| ticket.event.venue_name = "Somewhere else".to_owned())
        .await;
    assert!(moved.is_err(), "the event changes through update_event");
}

#[laravel::test(app = create)]
async fn google_errors_are_reported_without_stopping_apple(app: Application) {
    let pass = ticket("Ana López", "TICKET-0011").save().await.unwrap();
    register(&app, &pass, "phone1", "cccc01").await;

    let _http = client::fake()
        .with("api.push.apple.com/*", 200)
        .with("oauth2.googleapis.com/token", 401)
        .prevent_stray_requests();

    let report = MobilePass::update_event(EVENT_ID, |event| {
        event.venue_name = "Teatro Nacional".to_owned();
    })
    .await
    .unwrap();
    assert_eq!(report.apple_notified, 1);
    assert!(matches!(
        report.google,
        GoogleUpdate::Failed(MobilePassError::Google(_))
    ));
    assert!(!report.is_complete());
}

#[laravel::test(app = create_unconfigured)]
async fn a_wallet_without_settings_fails_clearly_when_used(app: Application) {
    let pass = ticket("Ana López", "TICKET-0012").save().await.unwrap();

    let apple = pass.generate().await.unwrap_err().to_string();
    assert!(apple.contains("Apple Wallet is not configured"), "{apple}");
    assert!(apple.contains("MOBILE_PASS_APPLE_TEAM_ID"), "{apple}");
    let google = pass.google_wallet_url().await.unwrap_err().to_string();
    assert!(
        google.contains("Google Wallet is not configured"),
        "{google}"
    );
    assert!(
        google.contains("MOBILE_PASS_GOOGLE_SERVICE_ACCOUNT"),
        "{google}"
    );

    app.get(format!(
        "/mobile-pass/v1/passes/{PASS_TYPE_ID}/{}",
        pass.serial_number
    ))
    .header("authorization", "ApplePass anything")
    .await
    .assert_status(401);

    let report = MobilePass::update_event(EVENT_ID, |event| {
        event.name = "Lakeside Concert (moved)".to_owned();
    })
    .await
    .unwrap();
    assert_eq!(report.passes, 1);
    assert!(matches!(report.google, GoogleUpdate::NotConfigured));
}

#[laravel::test(app = create)]
async fn a_rejected_event_change_leaves_every_ticket_untouched(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0015").save().await.unwrap();
    let _http = client::fake().prevent_stray_requests();

    let rejected = MobilePass::update_event(EVENT_ID, |event| event.venue_name.clear()).await;

    assert!(rejected.is_err());
    let stored = MobilePass::find_by_serial_number(&pass.serial_number)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.content.event.venue_name, "Teatro Rubén Darío");
}

#[laravel::test(app = create)]
async fn the_builder_rejects_invalid_tickets(app: Application) {
    let missing = EventTicketPassBuilder::new(EVENT_ID)
        .event_name("Lakeside Concert")
        .save()
        .await;
    assert!(missing.is_err());

    for builder in [
        ticket("Ana", "CODE").event_name(""),
        ticket("Ana\u{0}López", "CODE"),
        ticket("Ana", &"x".repeat(513)),
        ticket("Ana", "CODE").serial_number("../etc/passwd"),
        EventTicketPassBuilder::new("event with spaces")
            .event_name("Lakeside Concert")
            .event_start_date(date("2026-12-20T19:00:00-06:00[-06:00]"))
            .venue_name("Teatro")
            .attendee_name("Ana")
            .barcode("CODE"),
        ticket("Ana", "CODE").event_end_date(date("2026-12-19T19:00:00-06:00[-06:00]")),
    ] {
        assert!(builder.save().await.is_err());
    }
    app.assert_database_count("mobile_pass_passes", 0).await;

    let pass = ticket("Ana", "CODE")
        .serial_number("ticket-0013")
        .save()
        .await
        .unwrap();
    assert_eq!(pass.serial_number, "ticket-0013");
    assert!(
        ticket("Ana", "CODE")
            .serial_number("ticket-0013")
            .save()
            .await
            .is_err(),
        "serial numbers are unique"
    );
}

#[laravel::test(app = create)]
async fn handlers_deliver_the_pkpass_and_the_google_link(app: Application) {
    let pass = ticket("Ana López", "TICKET-0014").save().await.unwrap();
    let serial = &pass.serial_number;
    let _http = google_fake()
        .with(&format!("{WALLET_API}/*"), json!({}))
        .prevent_stray_requests();

    app.get(format!("/tickets/{serial}/apple-wallet"))
        .await
        .assert_ok()
        .assert_header("content-type", "application/vnd.apple.pkpass")
        .assert_header(
            "content-disposition",
            &format!("inline; filename=\"{serial}.pkpass\""),
        );
    app.get(format!("/tickets/{serial}/google-wallet"))
        .await
        .assert_redirect_contains("https://pay.google.com/gp/v/save/");
    app.get("/tickets/unknown/apple-wallet")
        .await
        .assert_status(404);
}

#[laravel::test(app = create_with_three_devices_per_pass)]
async fn registrations_past_the_limit_replace_the_oldest(app: Application) {
    let pass = ticket("Ana López", "TICKET-0016").save().await.unwrap();
    for (device, push_token) in [
        ("device1", "dd01"),
        ("device2", "dd02"),
        ("device3", "dd03"),
        ("device4", "dd04"),
        ("device5", "dd05"),
    ] {
        register(&app, &pass, device, push_token).await;
    }

    app.assert_database_count("mobile_pass_apple_registrations", 3)
        .await;
    for gone in ["device1", "device2"] {
        app.assert_database_missing(
            "mobile_pass_apple_registrations",
            json!({ "device_library_identifier": gone }),
        )
        .await;
    }
    for kept in ["device3", "device4", "device5"] {
        app.assert_database_has(
            "mobile_pass_apple_registrations",
            json!({ "device_library_identifier": kept }),
        )
        .await;
    }
}

#[laravel::test(app = create)]
async fn apns_invalid_tokens_remove_the_registration(app: Application) {
    let mut pass = ticket("Ana López", "TICKET-0017").save().await.unwrap();
    register(&app, &pass, "phone1", "ee01").await;
    register(&app, &pass, "phone2", "ee02").await;
    register(&app, &pass, "phone3", "ee03").await;

    let _http = google_fake()
        .with(
            "api.push.apple.com/3/device/ee01",
            client::response()
                .status(400)
                .json(json!({ "reason": "BadDeviceToken" })),
        )
        .with(
            "api.push.apple.com/3/device/ee02",
            client::response()
                .status(400)
                .json(json!({ "reason": "DeviceTokenNotForTopic" })),
        )
        .with(
            "api.push.apple.com/3/device/ee03",
            client::response()
                .status(429)
                .json(json!({ "reason": "TooManyRequests" })),
        )
        .with("walletobjects.googleapis.com/*", json!({}))
        .prevent_stray_requests();

    let report = pass
        .update_ticket(|ticket| ticket.barcode.message = "TICKET-0017-B".to_owned())
        .await
        .unwrap();

    assert_eq!(report.apple_unregistered, 2);
    assert_eq!(report.apple_failed, 1);
    app.assert_database_count("mobile_pass_apple_registrations", 1)
        .await;
    app.assert_database_has(
        "mobile_pass_apple_registrations",
        json!({ "device_library_identifier": "phone3" }),
    )
    .await;
}

#[laravel::test(app = create_with_two_requests_per_minute)]
async fn the_web_service_is_throttled_per_client(app: Application) {
    let logs = json!({ "logs": ["Web service error"] });
    app.post("/mobile-pass/v1/log")
        .json(&logs)
        .await
        .assert_status(200)
        .assert_header("x-ratelimit-limit", "2");
    app.post("/mobile-pass/v1/log")
        .json(&logs)
        .await
        .assert_status(200);
    app.post("/mobile-pass/v1/log")
        .json(&logs)
        .await
        .assert_status(429);
}

#[laravel::test(app = create)]
async fn concurrent_registrations_of_one_device_both_succeed(app: Application) {
    let pass = ticket("Ana López", "TICKET-0020").save().await.unwrap();
    let authorization = format!("ApplePass {}", authentication_token(&pass).await);
    let url = registration_url("device1", &pass.serial_number);
    let registration = |push_token: &'static str| {
        app.post(&url)
            .header("authorization", &authorization)
            .json(json!({ "pushToken": push_token }))
    };

    let (first, second) = laravel::task::join!(registration("ff01"), registration("ff02"));

    let mut statuses = [first.status().as_u16(), second.status().as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 201]);
    app.assert_database_count("mobile_pass_apple_registrations", 1)
        .await;
}

fn event_starts_sent_to_google(http: &client::HttpFake) -> Vec<Value> {
    http.sent()
        .into_iter()
        .filter(|request| request.url().contains("eventTicketClass"))
        .map(|request| request.json::<Value>().unwrap()["dateTime"]["start"].clone())
        .collect()
}

#[laravel::test(app = create)]
async fn a_model_loaded_before_an_event_change_does_not_undo_it(_app: Application) {
    let mut pass = ticket("Ana López", "TICKET-0021").save().await.unwrap();
    let http = google_fake()
        .with("walletobjects.googleapis.com/*", json!({}))
        .prevent_stray_requests();
    MobilePass::update_event(EVENT_ID, |event| {
        event.start_date = date("2026-12-20T20:30:00-06:00[-06:00]");
    })
    .await
    .unwrap();

    pass.google_wallet_url().await.unwrap();
    pass.update_ticket(|ticket| ticket.attendee_name = "Ana María López".to_owned())
        .await
        .unwrap();

    let stored = MobilePass::find_by_serial_number(&pass.serial_number)
        .await
        .unwrap()
        .unwrap();
    let start = date("2026-12-20T20:30:00-06:00[-06:00]");
    assert_eq!(stored.content.event.start_date, start);
    assert_eq!(stored.content.attendee_name, "Ana María López");
    assert_eq!(pass.content.event.start_date, start);
    let sent = event_starts_sent_to_google(&http);
    assert_eq!(sent, ["2026-12-20T20:30:00-06:00"; 2], "{sent:?}");
}

#[laravel::test(app = create)]
async fn the_web_service_limits_multipart_bodies_too(app: Application) {
    let boundary = "boundary";
    let body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"file.bin\"\r\n\r\n{}\r\n--{boundary}--\r\n",
        "a".repeat(17 * 1024),
    );

    app.post("/mobile-pass/v1/log")
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .await
        .assert_status(413);
}

#[laravel::test]
async fn a_saved_change_is_not_an_error_when_apple_cannot_be_told() {
    let app = create_unconfigured();
    app.scope(async || {
        let pass = ticket("Ana López", "TICKET-0022").save().await.unwrap();
        laravel::db::query!(
            "INSERT INTO mobile_pass_apple_registrations (mobile_pass_id, device_library_identifier, push_token, created_at, updated_at) VALUES ({pass.id}, 'phone1', 'dddd01', '2026-01-01 00:00:00+00:00', '2026-01-01 00:00:00+00:00')"
        )
        .statement()
        .await
        .unwrap();

        let report = MobilePass::update_event(EVENT_ID, |event| {
            event.venue_name = "Teatro Nacional".to_owned();
        })
        .await
        .unwrap();

        assert_eq!(report.passes, 1);
        assert_eq!(report.apple_failed, 1);
        assert!(!report.is_complete());
    })
    .await;
}

#[laravel::test(app = create)]
async fn google_errors_say_why(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0023").save().await.unwrap();
    let refused = client::FakeResponse::default().status(400).json(json!({
        "error": { "code": 400, "message": format!("Invalid venue.\n{}", "x".repeat(5000)) },
    }));
    let _http = google_fake()
        .with("walletobjects.googleapis.com/*", refused)
        .prevent_stray_requests();

    let error = pass.google_wallet_url().await.unwrap_err().to_string();

    assert!(
        error.contains("returned 400 Bad Request: Invalid venue. xxx"),
        "{error}"
    );
    assert!(error.len() < 500, "{error}");
}

#[laravel::test(app = create)]
async fn a_refused_service_account_says_why(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0024").save().await.unwrap();
    let refused = client::FakeResponse::default().status(400).json(json!({
        "error": "invalid_grant",
        "error_description": "Invalid JWT Signature.",
    }));
    let _http = client::fake()
        .with("oauth2.googleapis.com/token", refused)
        .prevent_stray_requests();

    let error = pass.google_wallet_url().await.unwrap_err().to_string();

    assert!(
        error.contains("(400 Bad Request): Invalid JWT Signature."),
        "{error}"
    );
}

#[laravel::test(app = create_unconfigured)]
async fn handlers_update_tickets(app: Application) {
    let pass = ticket("Ana López", "TICKET-0025").save().await.unwrap();

    app.get(format!("/events/{EVENT_ID}/postpone"))
        .await
        .assert_ok();
    app.get(format!("/tickets/{}/rename", pass.serial_number))
        .await
        .assert_ok();

    let stored = MobilePass::find_by_serial_number(&pass.serial_number)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.content.attendee_name, "Ana María López");
    assert_eq!(
        stored.content.event.start_date,
        date("2026-12-20T20:30:00-06:00[-06:00]")
    );
}

#[test]
fn an_event_change_only_needs_to_be_send() {
    fn assert_send(_: impl Send) {}
    let calls = std::cell::Cell::new(0);

    assert_send(MobilePass::update_event(EVENT_ID, move |event| {
        calls.set(calls.get() + 1);
        event.name.clear();
    }));
}

#[laravel::test(app = create)]
async fn index_names_fit_in_every_database(_app: Application) {
    let longest = laravel::db::query!(
        "select name from sqlite_master where type = 'index' and tbl_name like 'mobile_pass_%' \
         order by length(name) desc limit 1"
    )
    .scalar::<String>()
    .await
    .unwrap()
    .unwrap();

    // PostgreSQL cuts names at 63 bytes, and MySQL rejects those over 64.
    assert!(longest.len() <= 63, "{longest}");
}

#[laravel::test(app = create)]
async fn the_date_shows_in_the_time_zone_of_the_event(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0101").save().await.unwrap();

    let date = &pass_json(&pass).await["eventTicket"]["headerFields"][0];

    assert_eq!(date["value"], "2026-12-20T19:00:00-06:00");
    assert_eq!(date["ignoresTimeZone"], true);
}

#[laravel::test(app = create)]
async fn an_expired_certificate_signs_no_pass(app: Application) {
    let pass = ticket("Ana López", "TICKET-0102").save().await.unwrap();
    pass.generate().await.unwrap();

    app.travel(2.hours());

    let error = pass.generate().await.map(drop).unwrap_err().to_string();
    assert!(error.contains("MOBILE_PASS_APPLE_CERTIFICATE"), "{error}");
    assert!(error.contains("expired"), "{error}");
}

#[laravel::test(app = create_with_another_pass_type)]
async fn the_certificate_of_another_pass_type_is_refused(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0103").save().await.unwrap();

    let error = pass.generate().await.map(drop).unwrap_err().to_string();

    assert!(error.contains("pass.com.example.tickets"), "{error}");
    assert!(error.contains("MOBILE_PASS_APPLE_PASS_TYPE_ID"), "{error}");
}

#[laravel::test(app = create_with_a_certificate_without_uid)]
async fn a_certificate_that_names_no_pass_type_is_accepted(_app: Application) {
    let pass = ticket("Ana López", "TICKET-0104").save().await.unwrap();

    pass.generate().await.unwrap();
}

#[laravel::test(app = create)]
async fn google_gets_an_address_for_a_venue_without_one(_app: Application) {
    let pass = EventTicketPassBuilder::new(EVENT_ID)
        .event_name("Lakeside Concert")
        .event_start_date(date("2026-12-20T19:00:00-06:00[-06:00]"))
        .venue_name("Teatro Rubén Darío")
        .attendee_name("Ana López")
        .barcode("TICKET-0105")
        .save()
        .await
        .unwrap();
    let http = google_fake()
        .with("walletobjects.googleapis.com/*", json!({}))
        .prevent_stray_requests();

    pass.google_wallet_url().await.unwrap();

    let class = google_class(&http, "PATCH");
    assert_eq!(class["venue"]["address"], class["venue"]["name"]);
    assert_eq!(
        class["venue"]["address"]["defaultValue"]["value"],
        "Teatro Rubén Darío"
    );
    assert_eq!(
        class["dateTime"].get("end"),
        None,
        "a link removes nothing from the event"
    );
}

#[laravel::test(app = create)]
async fn an_end_date_that_is_removed_is_removed_in_google(_app: Application) {
    let end = date("2026-12-20T22:00:00-06:00[-06:00]");
    ticket("Ana López", "TICKET-0106")
        .event_end_date(end.clone())
        .save()
        .await
        .unwrap();
    let http = google_fake()
        .with(
            &format!("{WALLET_API}/eventTicketClass/*"),
            client::sequence().push(json!({})).push(json!({})).push(404),
        )
        .with(&format!("{WALLET_API}/*"), json!({}))
        .prevent_stray_requests();

    for end_date in [None, Some(end), None] {
        let report = MobilePass::update_event(EVENT_ID, |event| event.end_date = end_date.clone())
            .await
            .unwrap();
        assert!(report.is_complete());
    }

    let patched = google_class(&http, "PATCH");
    assert_eq!(patched["dateTime"].get("end"), Some(&Value::Null));
    let created = google_class(&http, "POST");
    assert_eq!(created["dateTime"].get("end"), None);
}

#[laravel::test(app = create)]
async fn an_event_that_never_had_an_end_date_sends_none_to_google(_app: Application) {
    ticket("Ana López", "TICKET-0107").save().await.unwrap();
    let http = google_fake()
        .with("walletobjects.googleapis.com/*", json!({}))
        .prevent_stray_requests();

    MobilePass::update_event(EVENT_ID, |event| event.name = "Moved".into())
        .await
        .unwrap();

    let patched = google_class(&http, "PATCH");
    assert_eq!(patched["dateTime"].get("end"), None);
}

#[laravel::test(app = create_on_a_sqlite_file)]
async fn simultaneous_updates_wait_for_each_other_on_sqlite(app: Application) {
    app.command("migrate --force").await;
    let mut serial_numbers = Vec::new();
    for number in 0..10 {
        let pass = ticket("Ana López", &format!("TICKET-02{number:02}"))
            .save()
            .await;
        serial_numbers.push(pass.unwrap().serial_number);
    }

    let updates: Vec<_> = serial_numbers
        .iter()
        .cloned()
        .map(|serial| {
            laravel::task::spawn(async move {
                let mut pass = MobilePass::find_by_serial_number(&serial)
                    .await?
                    .or_abort(404)?;
                pass.update_ticket(|ticket| ticket.attendee_name = "Ana María López".into())
                    .await?;
                MobilePass::update_event(EVENT_ID, |event| event.name = "Moved".into()).await
            })
        })
        .collect();
    for update in updates {
        update.await.unwrap().unwrap();
    }

    for serial in serial_numbers {
        let pass = MobilePass::find_by_serial_number(&serial)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(pass.content.attendee_name, "Ana María López");
        assert_eq!(pass.content.event.name, "Moved");
    }
}

#[laravel::test(app = create)]
async fn a_change_message_names_the_new_value(_app: Application) {
    let mut labels = Labels::spanish();
    labels.venue_changed = "El lugar cambió.".to_owned();

    let refused = ticket("Ana López", "TICKET-0301")
        .labels(labels.clone())
        .build();
    let error = refused.map(drop).unwrap_err().to_string();
    assert!(error.contains("venue change message"), "{error}");
    assert!(error.contains("%@"), "{error}");

    let mut pass = ticket("Ana López", "TICKET-0302").save().await.unwrap();
    let relabeled = pass.update_ticket(|ticket| ticket.labels = labels).await;
    assert!(relabeled.is_err());
}

// Version 0.1 stored change messages without `%@`.
#[laravel::test(app = create)]
async fn a_stored_change_message_does_not_stop_an_update(app: Application) {
    let mut pass = ticket("Ana López", "TICKET-0303").save().await.unwrap();
    let mut content = serde_json::to_value(&pass.content).unwrap();
    content["labels"]["venue_changed"] = json!("The venue changed.");
    let content = content.to_string();
    let id = pass.id;
    db::query!("UPDATE mobile_pass_passes SET content = {content} WHERE id = {id}")
        .update()
        .await
        .unwrap();
    app.assert_database_count("mobile_pass_passes", 1).await;

    pass.update_ticket(|ticket| ticket.attendee_name = "Ana María López".into())
        .await
        .unwrap();
    MobilePass::update_event(EVENT_ID, |event| event.name = "Moved".into())
        .await
        .unwrap();

    let stored = MobilePass::find_by_serial_number(&pass.serial_number).await;
    let stored = stored.unwrap().unwrap().content;
    assert_eq!(stored.labels.venue_changed, "The venue changed.");
    assert_eq!(stored.event.name, "Moved");
}

fn google_class(http: &client::HttpFake, method: &str) -> Value {
    http.sent()
        .iter()
        .find(|request| request.method() == method && request.url().contains("/eventTicketClass"))
        .unwrap()
        .json()
        .unwrap()
}
