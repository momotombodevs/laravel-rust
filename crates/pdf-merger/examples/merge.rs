//! Merges PDF files from the command line.
//!
//! ```text
//! cargo run --example merge -- out.pdf invoice.pdf annex.pdf:1,3 contract.pdf:2-5
//! ```
//!
//! Each input may end with `:` and a page selection; without one, every page is taken.

use laravel_pdf_merger::{Pages, PdfMerger};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let output = args
        .next()
        .ok_or("usage: merge <output.pdf> <input.pdf[:pages]>...")?;

    let mut merger = PdfMerger::new();
    for input in args {
        let (path, pages) = match input.rsplit_once(':') {
            Some((path, pages)) if !pages.is_empty() && !pages.contains('/') => {
                (path, pages.parse::<Pages>()?)
            }
            _ => (input.as_str(), Pages::All),
        };
        merger = merger.add_path(path, pages)?;
    }

    let pdf = merger.merge()?;
    pdf.save(&output)?;
    println!("{output}: {} pages", pdf.page_count());
    Ok(())
}
