//! Merge PDF files for Laravel Rust: whole documents or selected pages, from paths, bytes or
//! storage disks, saved to a file or a disk, downloaded, or shown in the browser.
//!
//! A Rust port of [`webklex/laravel-pdfmerger`](https://github.com/Webklex/laravel-pdfmerger).
//!
//! ```ignore
//! use laravel::http::Download;
//! use laravel::prelude::*;
//! use laravel_pdf_merger::{Pages, PdfMerger};
//!
//! pub async fn case_file(Params(id): Params<u64>) -> laravel::Result<Download> {
//!     let merged = PdfMerger::new()
//!         .file_name(format!("case-{id}.pdf"))
//!         .add_from_disk("local", &format!("invoices/{id}.pdf"), Pages::All)
//!         .await?
//!         .add_from_disk("local", &format!("annexes/{id}.pdf"), Pages::list([1, 3]))
//!         .await?
//!         .merge()?;
//!
//!     Ok(merged.download())
//! }
//! ```

mod config;
mod error;
mod integration;
mod merger;
mod pages;
mod provider;

pub use config::PdfMergerConfig;
pub use error::PdfMergeError;
pub use merger::{MergedPdf, PdfMerger};
pub use pages::Pages;
pub use provider::PdfMergerServiceProvider;
