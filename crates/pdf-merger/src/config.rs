use laravel::config::Section;

/// The package's defaults, read from environment variables.
///
/// Read it with `laravel::config().section::<PdfMergerConfig>()` and pass it to
/// [`PdfMerger::with_config`](crate::PdfMerger::with_config). Applications can override any
/// field in their `with_config` callback:
/// `config.section_mut::<PdfMergerConfig>().compress = false;`
#[derive(Debug, Clone, Section)]
#[non_exhaustive]
pub struct PdfMergerConfig {
    /// Whether merged documents are compressed.
    #[env("PDF_MERGER_COMPRESS", default = true)]
    pub compress: bool,

    /// The file name used when a merged document is downloaded or shown in the browser.
    #[env("PDF_MERGER_FILE_NAME", default = "merged.pdf")]
    pub file_name: String,
}
