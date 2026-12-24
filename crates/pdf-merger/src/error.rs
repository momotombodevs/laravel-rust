/// Why a PDF could not be added, merged or saved.
///
/// It converts into `laravel::Error` with `?`, so handlers can return `laravel::Result`.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PdfMergeError {
    /// The source could not be read as a PDF.
    #[error("could not read `{document}` as a PDF: {message}")]
    Unreadable {
        /// The path, disk path or position of the source.
        document: String,
        /// What the PDF reader reported.
        message: String,
    },

    /// The source is encrypted and the password is missing or wrong.
    #[error("`{document}` is encrypted, and its password is missing or wrong")]
    Encrypted {
        /// The path, disk path or position of the source.
        document: String,
    },

    /// A requested page does not exist in the source.
    #[error("`{document}` has {total} pages, so page {page} does not exist")]
    PageOutOfRange {
        /// The path, disk path or position of the source.
        document: String,
        /// The page that was asked for, counted from 1.
        page: u32,
        /// How many pages the source has.
        total: u32,
    },

    /// The selection for a source names no pages.
    #[error("no pages were selected from `{document}`")]
    EmptySelection {
        /// The path, disk path or position of the source.
        document: String,
    },

    /// A page selection written as text could not be parsed.
    #[error("`{text}` is not a page selection; use \"all\", \"1, 3\" or \"2-5\"")]
    InvalidPages {
        /// The text that was given.
        text: String,
    },

    /// `merge` was called before any document was added.
    #[error("add at least one PDF before merging")]
    NothingToMerge,

    /// The merged document could not be written.
    #[error("could not write the merged PDF: {0}")]
    Write(String),

    /// Reading or writing a file failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
