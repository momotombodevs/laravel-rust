# laravel-pdf-merger

Merge PDF files in [Laravel Rust](https://laravel.com/rust): whole documents or selected pages, from paths, bytes or storage disks, then save the result, store it on a disk, download it, or show it in the browser.

A Rust port of [`webklex/laravel-pdfmerger`](https://github.com/Webklex/laravel-pdfmerger), built on [`lopdf`](https://crates.io/crates/lopdf). Community package, not affiliated with Laravel.

```rust
use laravel::http::Download;
use laravel::prelude::*;
use laravel_pdf_merger::{Pages, PdfMerger};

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
cargo add laravel-pdf-merger
```

The merger works on its own. To read the `PDF_MERGER_*` settings, register the service provider in `src/app.rs`:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_pdf_merger::PdfMergerServiceProvider);
    })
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

A page may be taken more than once. Asking for a page that does not exist returns `PdfMergeError::PageOutOfRange` instead of a broken file. PDFs encrypted with an empty user password are opened without one; the merged document is not encrypted.

## Getting the result

```rust
let merged = merger.merge()?;          // or .duplex_merge()?

merged.page_count();                    // 7
merged.save("storage/app/case.pdf")?;   // a file
merged.save_to_disk("s3", "cases/7.pdf").await?;
let bytes: Vec<u8> = merged.into_bytes();
```

From a handler, return `merged.download()` to make the browser save the file, or `merged.inline()` to show it in the browser. Both send `application/pdf` with the merger's file name (`merged.pdf` unless you call `.file_name(..)`).

`duplex_merge()` adds a blank page after any document that ends on an odd page, so each document starts on a new sheet when printed on both sides.

## Coming from PHP

| `webklex/laravel-pdfmerger` | `laravel-pdf-merger` |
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

## Configuration

| Variable | Default | Description |
| --- | --- | --- |
| `PDF_MERGER_COMPRESS` | `true` | Whether merged documents are compressed. |
| `PDF_MERGER_FILE_NAME` | `merged.pdf` | The file name for downloads and inline display. |

Apply them with `PdfMerger::with_config(&laravel::config().section::<PdfMergerConfig>().clone())`, or override them in `src/app.rs`:

```rust
Application::configure()
    .with_config(|config, _| {
        config.section_mut::<laravel_pdf_merger::PdfMergerConfig>().compress = false;
    })
```

## Limitations

Pages, their content, fonts, images and annotations are copied. Bookmarks (outlines), form fields (AcroForm) and digital signatures from the source documents are not carried into the merged document yet.

## Command line

```shell
cargo run --example merge -- out.pdf invoice.pdf annex.pdf:1,3 contract.pdf:2-5
```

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
