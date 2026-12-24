//! Integration tests: merging generated PDFs, and the merger inside a Laravel Rust application.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "fixtures and helpers fail the test on bad input"
)]

use laravel::foundation::ApplicationBuilder;
use laravel::http::Download;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel_pdfmerger::{
    Pages, PdfMergeError, PdfMerger, PdfMergerConfig, PdfMergerServiceProvider,
};
use lopdf::content::{Content, Operation};
use lopdf::{Document, Object, Stream, dictionary};

/// A PDF whose page N reads "{label} pN".
fn pdf(label: &str, pages: u32) -> Vec<u8> {
    let mut doc = Document::with_version("1.5");
    let page_tree_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier",
    });
    let resources_id = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });

    let mut kids = Vec::new();
    for number in 1..=pages {
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 24.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new(
                    "Tj",
                    vec![Object::string_literal(format!("{label} p{number}"))],
                ),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => page_tree_id, "Contents" => content_id,
        });
        kids.push(page_id.into());
    }

    // MediaBox and Resources are inherited from the page tree, as many generators write them.
    doc.objects.insert(
        page_tree_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Kids" => kids, "Count" => pages,
            "Resources" => resources_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        }),
    );
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => page_tree_id });
    doc.trailer.set("Root", catalog_id);

    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

/// The text of every page of a PDF, in order.
fn page_texts(bytes: &[u8]) -> Vec<String> {
    let doc = Document::load_mem(bytes).unwrap();
    let count = u32::try_from(doc.get_pages().len()).unwrap();
    (1..=count)
        .map(|page| doc.extract_text(&[page]).unwrap().trim().to_owned())
        .collect()
}

#[test]
fn merges_every_page_in_the_order_documents_are_added() {
    let merged = PdfMerger::new()
        .add_bytes(pdf("A", 2), Pages::All)
        .unwrap()
        .add_bytes(pdf("B", 3), Pages::All)
        .unwrap()
        .merge()
        .unwrap();

    assert_eq!(merged.page_count(), 5);
    assert_eq!(
        page_texts(merged.as_bytes()),
        ["A p1", "A p2", "B p1", "B p2", "B p3"]
    );
}

#[test]
fn takes_selected_pages_in_the_requested_order_even_twice() {
    let merged = PdfMerger::new()
        .add_bytes(pdf("A", 3), Pages::list([3, 1, 3]))
        .unwrap()
        .add_bytes(pdf("B", 5), "2-3".parse::<Pages>().unwrap())
        .unwrap()
        .merge()
        .unwrap();

    assert_eq!(
        page_texts(merged.as_bytes()),
        ["A p3", "A p1", "A p3", "B p2", "B p3"]
    );
}

#[test]
fn keeps_inherited_page_size_and_fonts() {
    let merged = PdfMerger::new()
        .add_bytes(pdf("A", 1), Pages::All)
        .unwrap()
        .merge()
        .unwrap();

    let doc = Document::load_mem(merged.as_bytes()).unwrap();
    let page = doc.get_dictionary(doc.get_pages()[&1]).unwrap();
    assert_eq!(
        page.get(b"MediaBox").unwrap(),
        &Object::Array(vec![0.into(), 0.into(), 595.into(), 842.into()])
    );
    assert!(
        page.get_deref(b"Resources", &doc)
            .unwrap()
            .as_dict()
            .unwrap()
            .has(b"Font")
    );
}

fn reference(id: u32) -> Object {
    Object::Reference((id, 0))
}

/// A page whose content is object `content`, in the page tree of [`document`].
fn page(content: u32) -> lopdf::Dictionary {
    dictionary! { "Type" => "Page", "Parent" => reference(1), "Contents" => reference(content) }
}

fn text(text: &str) -> Object {
    let content = Content {
        operations: vec![
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 24.into()]),
            Operation::new("Tj", vec![Object::string_literal(text)]),
            Operation::new("ET", vec![]),
        ],
    };
    Stream::new(dictionary! {}, content.encode().unwrap()).into()
}

/// A PDF written object by object, to reproduce what damaged and unusual files contain.
/// Object 1 is the page tree, with `kids`, and object 2 the catalog.
fn document(kids: &[u32], objects: Vec<(u32, Object)>) -> Vec<u8> {
    let font = dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier" };
    let mut doc = Document::with_version("1.5");
    doc.objects.insert(
        (1, 0),
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids.iter().map(|&id| reference(id)).collect::<Vec<_>>(),
            "Count" => u32::try_from(kids.len()).unwrap(),
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        }),
    );
    doc.objects.insert(
        (2, 0),
        Object::Dictionary(dictionary! { "Type" => "Catalog", "Pages" => reference(1) }),
    );
    for (id, object) in objects {
        doc.objects.insert((id, 0), object);
    }
    doc.max_id = doc.objects.keys().map(|id| id.0).max().unwrap();
    doc.trailer.set("Root", reference(2));

    let mut bytes = Vec::new();
    doc.save_to(&mut bytes).unwrap();
    bytes
}

fn merge(bytes: Vec<u8>, pages: Pages) -> Result<Vec<u8>, PdfMergeError> {
    let merged = PdfMerger::new().add_bytes(bytes, pages)?.merge()?;
    Ok(merged.into_bytes())
}

#[test]
fn a_reference_to_a_missing_object_never_reaches_another_document() {
    // Whatever number the reference has, it must not end up naming an object of the PDF
    // merged before, whose first page was left out.
    for missing in 3..20 {
        let mut kid = page(20);
        kid.set("Contents", vec![reference(20), reference(missing)]);
        let other = document(&[21], vec![(20, text("B p1")), (21, kid.into())]);

        let merged = PdfMerger::new()
            .add_bytes(pdf("SECRET", 2), Pages::list([2]))
            .unwrap()
            .add_bytes(other, Pages::All)
            .unwrap()
            .merge()
            .unwrap();

        assert_eq!(
            page_texts(merged.as_bytes()),
            ["SECRET p2", "B p1"],
            "with a reference to object {missing}"
        );
    }
}

#[test]
fn a_page_listed_twice_in_a_document_is_kept_twice() {
    let bytes = document(
        &[8, 8, 7, 6],
        vec![
            (3, text("four")),
            (4, text("five")),
            (5, text("six")),
            (6, page(3).into()),
            (7, page(4).into()),
            (8, page(5).into()),
        ],
    );

    let merged = merge(bytes, Pages::All).unwrap();

    assert_eq!(page_texts(&merged), ["six", "six", "five", "four"]);
}

#[test]
fn links_follow_their_page_and_never_open_another_one() {
    let link = |to: u32| {
        Object::Dictionary(dictionary! {
            "Type" => "Annot", "Subtype" => "Link",
            "Rect" => vec![0.into(), 0.into(), 9.into(), 9.into()],
            "Dest" => vec![reference(to), "Fit".into()],
        })
    };
    let mut second = page(4);
    second.set("Annots", vec![reference(9), reference(10)]);
    let bytes = document(
        &[6, 7, 8],
        vec![
            (3, text("one")),
            (4, text("two")),
            (5, text("three")),
            (6, page(3).into()),
            (7, second.into()),
            (8, page(5).into()),
            (9, link(6)),
            (10, link(8)),
        ],
    );

    let merged = merge(bytes, Pages::list([3, 2])).unwrap();

    let doc = Document::load_mem(&merged).unwrap();
    let pages = doc.get_pages();
    let annotations = doc.get_page_annotations(pages[&2]).unwrap();
    let targets: Vec<&Object> = annotations
        .iter()
        .map(|link| &link.get(b"Dest").unwrap().as_array().unwrap()[0])
        .collect();
    assert_eq!(targets, [&Object::Null, &Object::Reference(pages[&1])]);
}

#[test]
fn form_values_of_pages_left_out_are_left_out() {
    let field = |name: &str, value: &str| {
        Object::Dictionary(dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "FT" => "Tx", "Parent" => reference(9),
            "T" => Object::string_literal(name), "V" => Object::string_literal(value),
            "Rect" => vec![0.into(), 0.into(), 9.into(), 9.into()],
        })
    };
    let (mut first, mut second) = (page(3), page(4));
    first.set("Annots", vec![reference(7)]);
    second.set("Annots", vec![reference(8)]);
    let bytes = document(
        &[5, 6],
        vec![
            (3, text("one")),
            (4, text("two")),
            (5, first.into()),
            (6, second.into()),
            (7, field("salary", "SECRET")),
            (8, field("name", "Ana")),
            (
                9,
                Object::Dictionary(dictionary! {
                    "T" => Object::string_literal("form"),
                    "Kids" => vec![reference(7), reference(8)],
                }),
            ),
        ],
    );

    let merged = merge(bytes, Pages::list([2])).unwrap();

    let doc = Document::load_mem(&merged).unwrap();
    let values: Vec<&[u8]> = doc
        .objects
        .values()
        .filter_map(|object| object.as_dict().ok()?.get(b"V").ok()?.as_str().ok())
        .collect();
    assert_eq!(values, [b"Ana"]);
}

#[test]
fn only_the_selected_pages_need_to_be_readable() {
    // The second page doesn't exist, and the third one's parent doesn't either.
    let mut orphan = page(4);
    orphan.set("Parent", reference(77));
    orphan.set("Resources", dictionary! {});
    orphan.set("MediaBox", vec![0.into(), 0.into(), 200.into(), 100.into()]);
    let bytes = document(
        &[5, 99, 6],
        vec![
            (3, text("one")),
            (4, text("three")),
            (5, page(3).into()),
            (6, orphan.into()),
        ],
    );

    assert_eq!(
        page_texts(&merge(bytes.clone(), Pages::list([1])).unwrap()),
        ["one"]
    );
    let merged = Document::load_mem(&merge(bytes.clone(), Pages::list([3])).unwrap()).unwrap();
    assert_eq!(merged.get_pages().len(), 1);

    let error = merge(bytes, Pages::All).unwrap_err();
    assert!(matches!(error, PdfMergeError::Unreadable { .. }));
    assert!(error.to_string().contains("page 2"), "{error}");
}

#[test]
fn a_wrong_password_is_not_reported_as_a_missing_one() {
    use lopdf::Permissions;
    use lopdf::encryption::{EncryptionState, EncryptionVersion};

    let mut doc = Document::load_mem(&pdf("A", 1)).unwrap();
    let id = Object::string_literal("0123456789abcdef");
    doc.trailer.set("ID", vec![id.clone(), id]);
    let version = EncryptionVersion::V2 {
        document: &doc,
        owner_password: "owner",
        user_password: "user",
        key_length: 128,
        permissions: Permissions::all(),
    };
    let state = EncryptionState::try_from(version).unwrap();
    doc.encrypt(&state).unwrap();
    let mut locked = Vec::new();
    doc.save_to(&mut locked).unwrap();

    let opened = PdfMerger::new()
        .add_bytes_with_password(&locked, "user", Pages::All)
        .unwrap()
        .merge()
        .unwrap();
    assert_eq!(page_texts(opened.as_bytes()), ["A p1"]);

    for error in [
        PdfMerger::new()
            .add_bytes_with_password(&locked, "wrong", Pages::All)
            .unwrap_err(),
        PdfMerger::new().add_bytes(&locked, Pages::All).unwrap_err(),
    ] {
        assert!(matches!(error, PdfMergeError::Encrypted { .. }));
        assert_eq!(
            error.to_string(),
            "`document 1` is encrypted, and its password is missing or wrong"
        );
    }
}

#[test]
fn duplex_merge_starts_each_document_on_a_new_sheet() {
    let merged = PdfMerger::new()
        .add_bytes(pdf("A", 3), Pages::All)
        .unwrap()
        .add_bytes(pdf("B", 2), Pages::All)
        .unwrap()
        .add_bytes(pdf("C", 1), Pages::All)
        .unwrap()
        .duplex_merge()
        .unwrap();

    // A and C end on an odd page, so a blank one follows them. C is last, and PHP pads it too:
    // whatever is printed after the merged document also starts on a new sheet.
    assert_eq!(
        page_texts(merged.as_bytes()),
        ["A p1", "A p2", "A p3", "", "B p1", "B p2", "C p1", ""]
    );
}

#[test]
fn a_missing_page_is_an_error_not_a_panic() {
    let error = PdfMerger::new()
        .add_bytes(pdf("A", 2), Pages::list([3]))
        .unwrap_err();

    assert!(matches!(
        error,
        PdfMergeError::PageOutOfRange {
            page: 3,
            total: 2,
            ..
        }
    ));
    assert_eq!(
        error.to_string(),
        "`document 1` has 2 pages, so page 3 does not exist"
    );
}

#[test]
fn bytes_that_are_not_a_pdf_are_rejected() {
    let error = PdfMerger::new()
        .add_bytes(b"not a pdf", Pages::All)
        .unwrap_err();

    assert!(matches!(error, PdfMergeError::Unreadable { .. }));
}

#[test]
fn merging_nothing_is_an_error() {
    assert!(matches!(
        PdfMerger::new().merge(),
        Err(PdfMergeError::NothingToMerge)
    ));
}

#[test]
fn saves_to_a_file_and_reads_from_a_path() {
    let dir = std::env::temp_dir().join(format!("pdf-merger-{}", std::process::id()));
    let source = dir.join("in/a.pdf");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, pdf("A", 2)).unwrap();

    let target = dir.join("out/merged.pdf");
    PdfMerger::new()
        .add_path(&source, Pages::list([2]))
        .unwrap()
        .merge()
        .unwrap()
        .save(&target)
        .unwrap();

    assert_eq!(page_texts(&std::fs::read(&target).unwrap()), ["A p2"]);
    std::fs::remove_dir_all(dir).unwrap();
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(PdfMergerServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/merged/download", async || -> laravel::Result<Download> {
                    let config = laravel::config().section::<PdfMergerConfig>().clone();
                    let merged = PdfMerger::with_config(&config)
                        .add_bytes(pdf("A", 1), Pages::All)?
                        .add_bytes(pdf("B", 1), Pages::All)?
                        .merge()?;
                    Ok(merged.download())
                });
                route.get("/merged/inline", async || -> laravel::Result<Download> {
                    let merged = PdfMerger::new()
                        .file_name("Expediente 7.pdf")
                        .add_bytes(pdf("A", 1), Pages::All)?
                        .merge()?;
                    Ok(merged.inline())
                });
                route.get(
                    "/merged/inline/quotes",
                    async || -> laravel::Result<Download> {
                        let merged = PdfMerger::new()
                            .file_name("a\"b\\c.pdf")
                            .add_bytes(pdf("A", 1), Pages::All)?
                            .merge()?;
                        Ok(merged.inline())
                    },
                );
                route.get(
                    "/merged/inline/accents",
                    async || -> laravel::Result<Download> {
                        let merged = PdfMerger::new()
                            .file_name("Año 2026.pdf")
                            .add_bytes(pdf("A", 1), Pages::All)?
                            .merge()?;
                        Ok(merged.inline())
                    },
                );
            });
        })
}

fn create() -> Application {
    configure().create()
}

#[laravel::test(app = create)]
async fn downloads_the_merged_pdf(app: Application) {
    app.get("/merged/download")
        .await
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_download("merged.pdf");
}

#[laravel::test]
async fn the_download_name_comes_from_the_environment() {
    configure()
        .with_envs([("PDF_MERGER_FILE_NAME", "expediente.pdf")])
        .create()
        .get("/merged/download")
        .await
        .assert_ok()
        .assert_download("expediente.pdf");
}

#[laravel::test(app = create)]
async fn shows_the_merged_pdf_in_the_browser(app: Application) {
    app.get("/merged/inline")
        .await
        .assert_ok()
        .assert_header("content-type", "application/pdf")
        .assert_header(
            "content-disposition",
            "inline; filename=\"Expediente 7.pdf\"",
        );
}

#[laravel::test(app = create)]
async fn the_inline_name_keeps_accents_and_escapes_quotes(app: Application) {
    app.get("/merged/inline/accents").await.assert_header(
        "content-disposition",
        "inline; filename=\"Ano 2026.pdf\"; filename*=UTF-8''A%C3%B1o%202026.pdf",
    );
    app.get("/merged/inline/quotes").await.assert_header(
        "content-disposition",
        "inline; filename=\"a_b_c.pdf\"; filename*=UTF-8''a%22b%5Cc.pdf",
    );
}

#[laravel::test(app = create)]
async fn reads_from_and_writes_to_storage_disks(_app: Application) -> laravel::Result<()> {
    let disk = storage::fake("local")?;
    disk.put("invoices/1.pdf", pdf("Invoice", 2)).await?;
    disk.put("annexes/1.pdf", pdf("Annex", 4)).await?;

    let merged = PdfMerger::new()
        .add_from_disk("local", "invoices/1.pdf", Pages::All)
        .await?
        .add_from_disk("local", "annexes/1.pdf", Pages::list([1, 4]))
        .await?
        .merge()?;
    merged.save_to_disk("local", "case-files/1.pdf").await?;

    disk.assert_exists("case-files/1.pdf").await;
    let stored = disk.get("case-files/1.pdf").await?;
    assert_eq!(
        page_texts(&stored),
        ["Invoice p1", "Invoice p2", "Annex p1", "Annex p4"]
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn a_missing_file_on_a_disk_is_an_error(_app: Application) -> laravel::Result<()> {
    storage::fake("local")?;

    let result = PdfMerger::new()
        .add_from_disk("local", "nope.pdf", Pages::All)
        .await;

    assert!(result.is_err());
    Ok(())
}
