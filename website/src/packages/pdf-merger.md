---
title: "Merge PDFs in Laravel Rust: laravel-pdfmerger"
description: Merge PDF files in Laravel Rust, whole or selected pages, from paths, bytes or S3 disks. Pure Rust, no Ghostscript. A port of webklex/laravel-pdfmerger.
order: 1
ports: webklex/laravel-pdfmerger
portsUrl: https://github.com/Webklex/laravel-pdfmerger
---

`laravel-pdfmerger` joins several PDF files into one inside a Laravel Rust application. Use it when your users need a single document built from many: an invoice with its annexes, a case file, a batch of labels to print. It runs in pure Rust on top of `lopdf`, so your server needs no Ghostscript, `pdftk` or other system tool.

{{readme}}

## Frequently asked questions

### Can I merge only some pages of a PDF?

Yes. Every document takes a page selection: `Pages::All`, a list such as `Pages::list([1, 3])`, a range such as `Pages::range(2..=5)`, or text such as `"1-3, 7"` parsed into `Pages`. Pages come out in the order you list them, and a page can appear more than once.

### Can I merge PDFs stored on S3 or another storage disk?

Yes. `add_from_disk("s3", "path/file.pdf", Pages::All)` reads from any disk configured in your application, and `save_to_disk` writes the result back to one.

### Does it need Ghostscript, pdftk or a C library?

No. The merge is done in Rust by the `lopdf` crate. Nothing has to be installed on the server.

### What happens with password-protected PDFs?

Open them with `add_bytes_with_password(..)`. PDFs encrypted with an empty user password open without one. The merged document is not encrypted.

### What is not copied into the merged file?

Pages, their content, fonts, images and annotations are copied. Bookmarks, editable form fields, digital signatures, document metadata and links to named destinations are not carried over yet.
