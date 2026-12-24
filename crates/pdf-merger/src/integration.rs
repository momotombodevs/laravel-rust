//! What ties the merger to a Laravel Rust application: storage disks and HTTP responses.

use laravel::http::Download;
use laravel::{storage, task};

use crate::merger::{MergedPdf, PdfMerger};
use crate::pages::Pages;

impl PdfMerger {
    /// Adds the selected pages of a PDF stored on one of the application's disks.
    ///
    /// ```no_run
    /// # use laravel_pdfmerger::{Pages, PdfMerger};
    /// # async fn run() -> laravel::Result<()> {
    /// let merged = PdfMerger::new()
    ///     .add_from_disk("s3", "invoices/0001.pdf", Pages::All)
    ///     .await?
    ///     .merge()?;
    /// # let _ = merged;
    /// # Ok(()) }
    /// ```
    pub async fn add_from_disk(
        self,
        disk: &str,
        path: &str,
        pages: impl Into<Pages>,
    ) -> laravel::Result<Self> {
        let name = format!("{disk}:{path}");
        let pages = pages.into();
        let bytes = storage::disk(disk)?.get(path).await?;
        // Reading a large PDF takes long enough to hold up the other requests of the thread.
        Ok(task::spawn_blocking(move || self.add_named(name, &bytes, None, &pages)).await??)
    }
}

impl MergedPdf {
    /// Writes the merged document to one of the application's disks.
    pub async fn save_to_disk(&self, disk: &str, path: &str) -> laravel::Result<()> {
        storage::disk(disk)?.put(path, self.bytes.clone()).await
    }

    /// A response that makes the browser save the merged document under its
    /// [file name](crate::PdfMerger::file_name). The equivalent of `download()` in PHP.
    pub fn download(self) -> Download {
        Download::new(self.file_name, self.bytes).content_type("application/pdf")
    }

    /// A response that shows the merged document in the browser instead of saving it.
    /// The equivalent of `stream()` in PHP.
    pub fn inline(self) -> Download {
        let disposition = format!("inline; filename=\"{}\"", header_safe(&self.file_name));
        Download::new(self.file_name, self.bytes)
            .content_type("application/pdf")
            .with_header("content-disposition", disposition)
    }
}

/// A file name that fits in a quoted header parameter: ASCII only, without quotes or
/// backslashes.
fn header_safe(name: &str) -> String {
    name.chars()
        .map(|character| match character {
            '"' | '\\' => '_',
            character if character.is_ascii() && !character.is_ascii_control() => character,
            _ => '_',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::header_safe;

    #[test]
    fn header_names_are_ascii_without_quotes() {
        assert_eq!(header_safe("Factura 0001.pdf"), "Factura 0001.pdf");
        assert_eq!(header_safe("a\"b\\c.pdf"), "a_b_c.pdf");
        assert_eq!(header_safe("año.pdf"), "a_o.pdf");
    }
}
