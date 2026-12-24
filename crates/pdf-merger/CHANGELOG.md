# Changelog

## 0.2.0 - 2026-12-24

- Breaking: requires Laravel Rust 0.5. For Laravel Rust 0.2, stay on 0.1.
- Breaking: `PdfMergerConfig` is `#[non_exhaustive]`, so a new setting is no longer a breaking change. Change it with `config.section_mut`, as before; a struct literal no longer compiles.
- Breaking: `Pages` is `#[non_exhaustive]`, so a `match` on it needs a `_` arm.

## 0.1.1 - 2026-12-24

- Security: a damaged or crafted PDF can no longer bring back pages that were left out of another document. A reference to an object that doesn't exist could end up naming one of the document merged before it.
- Security: the values of form fields on pages that were left out are no longer in the merged file.
- Security: a range that no PDF can have, such as `"1-4294967295"`, is refused instead of filling the memory.
- Fixed: a page listed twice in a document's page tree no longer panics or replaces another page.
- Fixed: a link to a page that was left out opens nothing. It opened whatever page took its place.
- Fixed: a damaged page that isn't selected no longer stops the merge, and the error of one that is names the page.
- Fixed: the message of `PdfMergeError::Encrypted` says that the password may be wrong, not only missing.
- Fixed: `inline()` keeps the accents and other non-ASCII characters of the file name, as `download()` does.
- Changed: `duplex_merge` also adds a blank page after the last document when it has an odd number of pages, as the PHP package does.
- Changed: `add_from_disk` reads the PDF outside the application's async threads.
- Added the copyright notice of `webklex/laravel-pdfmerger` to the license.

## 0.1.0

- Merge whole PDFs or selected pages, in any order, from paths, bytes or storage disks.
- Page selections as `Pages::All`, `Pages::list`, `Pages::range`, or text such as `"1-3, 7"`.
- `duplex_merge` for double-sided printing.
- Save to a file or a disk, return as a download or inline, or take the bytes.
- Encrypted PDFs with an empty user password, or with a given password.
- `PDF_MERGER_COMPRESS` and `PDF_MERGER_FILE_NAME` settings.
