# laravel-pdfmerger

Merge PDF files in [Laravel Rust](https://laravel.com/rust): whole documents or selected pages, from paths, bytes or storage disks, then save the result, store it on a disk, download it, or show it in the browser.

A Rust port of [`webklex/laravel-pdfmerger`](https://github.com/Webklex/laravel-pdfmerger), built on [`lopdf`](https://crates.io/crates/lopdf). Community package, not affiliated with Laravel.

```rust
use laravel::http::Download;
use laravel::prelude::*;
use laravel_pdfmerger::{Pages, PdfMerger};

pub async fn case_file(Params(id): Params<u64>) -> laravel::Result<Download> {
    let merged = PdfMerger::new()
        .file_name(format!("case-{id}.pdf"))
        .add_from_disk("local", &format!("invoices/{id}.pdf"), Pages::All)
        .await?
        .add_from_disk("local", &format!("annexes/{id}.pdf"), Pages::list([1, 3]))
        .await?
        .merge()?;

    Ok(merged.download())
}
```

## Installation

```shell
cargo add laravel-pdfmerger
```

The merger works on its own: `PdfMerger::new()` needs no provider and ignores the settings below. To read the `PDF_MERGER_*` settings, register the service provider in `src/app.rs`:

```rust
use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel_pdfmerger::PdfMergerServiceProvider;

pub fn configure() -> ApplicationBuilder {
    Application::configure().with_providers(|providers| {
        providers.add(PdfMergerServiceProvider);
    })
}
```

## Adding documents

Documents are merged in the order they are added. Each one takes a page selection:

```rust
let merger = PdfMerger::new()
    .add_path("storage/app/invoice.pdf", Pages::All)?            // every page
    .add_bytes(&generated_pdf, Pages::list([3, 1]))?              // page 3, then page 1
    .add_bytes(&contract, Pages::range(2..=5))?                   // pages 2 to 5
    .add_bytes(&annex, "1-3, 7".parse::<Pages>()?)?               // pages 1, 2, 3 and 7
    .add_from_disk("s3", "scans/id-card.pdf", Pages::All).await?  // from a storage disk
    .add_bytes_with_password(&locked, "secret", Pages::All)?;     // an encrypted PDF
```

A page may be taken more than once. Asking for a page that does not exist returns `PdfMergeError::PageOutOfRange` instead of a broken file. A range longer than any PDF, such as `"1-4294967295"`, is refused before it uses any memory, so the text may come from a form. PDFs encrypted with an empty user password are opened without one; the merged document is not encrypted.

Only the pages you select have to be readable: a damaged page that you leave out doesn't matter, and one that you select returns `PdfMergeError::Unreadable` with its number.

## Getting the result

```rust
let merged = merger.merge()?;          // or .duplex_merge()?

merged.page_count();                    // 7
merged.save("storage/app/case.pdf")?;   // a file
merged.save_to_disk("s3", "cases/7.pdf").await?;
let bytes: Vec<u8> = merged.into_bytes();
```

From a handler, return `merged.download()` to make the browser save the file, or `merged.inline()` to show it in the browser. Both send `application/pdf` with the merger's file name (`merged.pdf` unless you call `.file_name(..)`).

`duplex_merge()` adds a blank page after any document with an odd number of pages, the last one included, so each document starts on a new sheet when printed on both sides.

`add_from_disk` reads the PDF outside the application's async threads. `merge()` and `add_bytes` run where you call them, which takes milliseconds for ordinary documents. Move the merge of thousands of pages, or of large scans, to a blocking thread or to a queued job:

```rust
let merged = laravel::task::spawn_blocking(move || merger.merge()).await??;
```

## Coming from PHP

| `webklex/laravel-pdfmerger` | `laravel-pdfmerger` |
| --- | --- |
| `PDFMerger::init()` | `PdfMerger::new()` |
| `addPDF($path, 'all')` | `.add_path(path, Pages::All)?` |
| `addPDF($path, [1, 3])` | `.add_path(path, Pages::list([1, 3]))?` |
| `addString($content, 'all')` | `.add_bytes(content, Pages::All)?` |
| `merge()` / `duplexMerge()` | `.merge()?` / `.duplex_merge()?` |
| `setFileName($name)` | `.file_name(name)` |
| `save($path)` | `merged.save(path)?` |
| `output()` | `merged.into_bytes()` |
| `download()` | `merged.download()` |
| `stream()` | `merged.inline()` |

What differs:

- Every step returns a `Result`, and a page that doesn't exist is `PdfMergeError::PageOutOfRange`.
- Pages keep their size and rotation. There is no `$orientation` argument.
- Links and other annotations are kept. FPDI, as the PHP package uses it, drops them.
- Compressed cross-references (PDF 1.5 and later) are read without the commercial FPDI parser.

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `PDF_MERGER_COMPRESS` | `true` | Whether merged documents are compressed. |
| `PDF_MERGER_FILE_NAME` | `merged.pdf` | The file name for downloads and inline display. |

With the provider registered, start the merger from the settings instead of `PdfMerger::new()`:

```rust
let config = laravel::config().section::<PdfMergerConfig>().clone();
let merger = PdfMerger::with_config(&config);
```

To set them in code, add this to `configure()` in `src/app.rs`:

```rust
.with_config(|config, _| {
    config.section_mut::<laravel_pdfmerger::PdfMergerConfig>().compress = false;
})
```

## Limitations

Pages, their content, fonts, images and annotations are copied. What belongs to the document and not to a page isn't carried over yet:

- bookmarks (outlines), form fields (AcroForm; a filled field still shows its value, but can't be edited) and digital signatures,
- the title and other metadata, page labels, attachments, accessibility tags and layer settings, so a layer hidden in the source shows,
- links to a named destination, as browsers write them, and links to a page you left out: they stay on the page and open nothing.

Fonts and images that a selected page shares with others are copied whole. When a PDF keeps the images of every page in one shared list, the ones of a page you left out are still in the merged file, though no page shows them.

## Command line

```shell
cargo run --example merge -- out.pdf invoice.pdf annex.pdf:1,3 contract.pdf:2-5
```

## Compatibility

Laravel Rust 0.5 and Rust 1.99 or later. Version 0.1 of this package works with Laravel Rust 0.2.

## Testing

```shell
cargo test
```

## Credits

- [Webklex](https://github.com/Webklex), for the original PHP package and its API.
- [`lopdf`](https://github.com/J-F-Liu/lopdf), which reads and writes the PDFs.
- [Ryan Chandler's package skeleton](https://github.com/ryangjchandler/laravel-rust-package-skeleton), which this crate started from.

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md) for more information.
