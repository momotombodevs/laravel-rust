# laravel-pdf-stamp

Estampa texto, imágenes y números de página sobre un PDF que ya existe: marcas de agua como "CONFIDENCIAL" o "COPIA", el logo de la empresa, un sello de "PAGADO" o "Página 3 de 10". Todo en Rust, sin Ghostscript. Cubre lo que en PHP se hace importando páginas con `setasign/fpdi` (196 M de descargas, la mayoría como dependencia) y dibujando encima. Va en `crates/pdf-stamp/`, con el nombre de crate `laravel-pdf-stamp`.

Completa la línea PDF de Momotombo con `laravel-pdfmerger` y `laravel-pdf-forms`: unir, llenar y marcar documentos sin herramientas del sistema.

## Lo que ofrece Laravel Rust y el workspace

- **El patrón de `crates/pdf-merger/`**: entrada por ruta, bytes o disco, y salida con `download()`, `inline()`, `save`, `save_to_disk` e `into_bytes()`. El resultado tiene la misma forma que `MergedPdf`.
- **`Pages`** de `laravel-pdfmerger` (`src/pages.rs`): `Pages::All`, `Pages::list(..)`, `Pages::range(..)` y el texto `"1-3, 7"`. Depende de `laravel-pdfmerger` y reexporta `Pages`, para que la selección de páginas se escriba igual en los dos paquetes.
- **`lopdf` 0.48** ya está en `[workspace.dependencies]`.
- **Discos** (`docs/filesystem.md`) y **descargas** (`laravel::http::Download`), como en `pdf-merger`.

## Diseño

- **API**:

  ```rust
  let stamped = PdfStamper::from_disk("local", "contracts/7.pdf").await?
      .text("CONFIDENCIAL", Stamp::center().rotate(45.0).size(60.0).opacity(0.15))
      .image(&logo_png, Stamp::top_right().width(96.0).margin(24.0))
      .page_numbers("Página {page} de {total}", Stamp::bottom_center().size(9.0))
      .on(Pages::range(2..=10))
      .finish()?;
  ```

  `.on(..)` aplica al último sello; sin él, el sello va en todas las páginas. `Stamp` tiene posición (las nueve combinaciones de arriba, centro y abajo con izquierda, centro y derecha, o `at(x, y)` en puntos), margen, tamaño, color (`Rgb`), rotación, opacidad y `.behind()` para dibujar debajo del contenido.
- **Cómo se dibuja**: el contenido original de cada página se envuelve en `q ... Q`, y el sello va en un flujo de contenido nuevo, también entre `q` y `Q`, para que no herede transformaciones. La posición respeta el `/CropBox` (o el `/MediaBox`) y el `/Rotate` de cada página, así que "abajo a la derecha" es lo que ve quien lee. La opacidad usa un `ExtGState` con `/ca` y `/CA`.
- **Texto**: las 14 fuentes estándar del PDF (Helvetica, Helvetica-Bold, Times, Courier) con WinAnsi, que cubre el español. Un carácter fuera de ese juego devuelve `UnsupportedCharacter`. Incrustar fuentes TrueType queda para después.
- **Imágenes**: JPEG se incrusta tal cual (`DCTDecode`). PNG se decodifica con el crate `png` (MIT o Apache-2.0) y se guarda comprimido con su canal alfa como `SMask`. Otros formatos dan `UnsupportedImage`.
- **Configuración**: `PDF_STAMP_MAX_BYTES` (por defecto 20 MB), `PDF_STAMP_MAX_IMAGE_PIXELS` (por defecto 25 millones) y `PDF_STAMP_FILE_NAME` (por defecto `stamped.pdf`).

## Seguridad

- El texto de un sello se escapa (`(`, `)` y `\`) antes de entrar al flujo de contenido, para que un texto no pueda inyectar operadores PDF. Es el punto más importante del paquete: el texto suele venir de datos de usuarios, como un nombre en "Copia para Ana López".
- Las imágenes se rechazan si sus dimensiones pasan de `PDF_STAMP_MAX_IMAGE_PIXELS`, antes de decodificarlas, para evitar bombas de descompresión.
- Los PDF más grandes que `PDF_STAMP_MAX_BYTES` se rechazan antes de parsearlos.
- Un PDF cifrado se abre con `from_bytes_with_password`, como `add_bytes_with_password` en `pdf-merger`. El resultado no queda cifrado; dilo en el README.

## Desde PHP

En PHP no hay un paquete de Laravel dominante para esto: se usa FPDI directamente, o la marca de agua de mPDF o TCPDF.

| `setasign/fpdi` | `laravel-pdf-stamp` |
| --- | --- |
| `setSourceFile($path)` + `importPage($n)` + `useTemplate($tpl)` | `PdfStamper::from_path(path)?` |
| `SetFont`, `SetTextColor`, `Text($x, $y, $txt)` | `.text(texto, Stamp::at(x, y).size(..).color(..))` |
| `Image($file, $x, $y, $w)` | `.image(bytes, Stamp::at(x, y).width(w))` |
| Contar páginas y escribir el número a mano | `.page_numbers("Página {page} de {total}", ..)` |
| `Output('D', $name)` | `.download()` |

## Tests

Los PDF de prueba se generan en los tests con `lopdf`.

1. Un sello de texto agrega un flujo de contenido con el texto y deja igual el número de páginas.
2. El contenido original queda entre `q` y `Q`.
3. Un texto con `(`, `)` y `\` queda escapado.
4. `bottom_right` en una página con `/Rotate 90` cae en la esquina inferior derecha visible.
5. `.on(Pages::list([2]))` solo cambia la página 2.
6. `page_numbers` escribe `Página 1 de 3`, `Página 2 de 3` y `Página 3 de 3`.
7. Un PNG con transparencia lleva `SMask`; un JPEG va con `DCTDecode` sin recodificar.
8. Una imagen que pasa del límite de píxeles se rechaza sin decodificarla.
9. Un carácter fuera de WinAnsi da `UnsupportedCharacter`.
10. `from_disk`, `save_to_disk` y `download()` como en `pdf-merger`.

## Falta verificar

- Que el resultado se vea bien en Acrobat Reader, Vista Previa de macOS, Chrome y Firefox, con páginas rotadas y con `/CropBox` distinto del `/MediaBox`. Hazlo a mano antes de publicar.
- Que depender de `laravel-pdfmerger` no complique la publicación: `laravel-pdfmerger` ya está en crates.io, así que basta con que su versión publicada tenga `Pages`.

Esfuerzo estimado: 4 a 6 días.
