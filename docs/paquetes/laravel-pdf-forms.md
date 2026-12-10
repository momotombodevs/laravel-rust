# laravel-pdf-forms

Rellena los campos de un formulario PDF (AcroForm), lee qué campos tiene y, si se pide, lo aplana para que nadie pueda editarlo. Todo en Rust, sin `pdftk` ni Java en el servidor. Cubre lo que en PHP se hace con `mikehaertl/php-pdftk` (14.7 M de descargas) y sus envoltorios para Laravel. Va en `crates/pdf-forms/`, con el nombre de crate `laravel-pdf-forms`.

Sirve para formularios oficiales, contratos y solicitudes que ya existen en PDF: la app los llena con los datos de un modelo y los entrega para descargar, firmar o archivar. Junto a `laravel-pdfmerger`, forma una línea de paquetes PDF de Momotombo sobre `lopdf`.

## Lo que ofrece Laravel Rust y el workspace

- **El patrón de `crates/pdf-merger/`**: leer de una ruta, de bytes o de un disco (`add_from_disk` en `src/integration.rs`), y entregar con `download()`, `inline()`, `save(..)`, `save_to_disk(..)` e `into_bytes()`. El resultado debe tener la misma forma que `MergedPdf`, para que quien usa uno sepa usar el otro.
- **`lopdf` 0.48** ya está en `[workspace.dependencies]`.
- **Discos** (`docs/filesystem.md`): `storage::disk(name)?` con `get` (hasta 8 MiB) y `put`.
- **Descargas** (`laravel::http::Download`), como en `pdf-merger`.

## Diseño

- **Sin crates de AcroForm de terceros**: `acroform` 0.1.3 usa `lopdf` 0.38 y `pdfer_forms` 0.3.4 usa `lopdf` 0.40, así que meterían una segunda versión de `lopdf` y sus tipos no se mezclan con los del workspace. Sirven como referencia; la implementación va directo sobre `lopdf` 0.48.
- **API**:
  - `PdfForm::from_path(..)?`, `from_bytes(..)?`, `from_bytes_with_password(..)?` y `PdfForm::from_disk(disk, path).await?`.
  - `form.fields()` devuelve `Vec<FormField>` con `name` (el nombre completo, como `cliente.nombre`), `kind` (`Text`, `Checkbox`, `Radio`, `Choice`, `Signature`), el valor actual, las opciones de una lista o radio, `required`, `read_only` y `max_len`.
  - `.fill("cliente.nombre", "Ana López")?`, `.check("acepta", true)?`, `.choose("pais", "Nicaragua")?` y `.fill_many(iter)?`. Un nombre que no existe, una opción que no está en la lista o un texto más largo que `max_len` devuelven un error que nombra el campo, nunca el valor.
  - `.flatten()` convierte los campos en contenido de la página y quita el formulario.
  - `.finish()?` devuelve `FilledPdf` con `download()`, `inline()`, `save`, `save_to_disk`, `into_bytes` y `file_name(..)`.
- **Apariencias**: sin aplanar, se marca `NeedAppearances` y además se genera la apariencia de cada campo de texto a partir de su `/DA` (fuente y tamaño), porque algunos visores ignoran `NeedAppearances`. Las casillas y radios ponen `/V` y `/AS` en el estado "on" que el PDF ya trae dibujado.
- **Texto**: con las 14 fuentes estándar del PDF (Helvetica por defecto) solo se dibujan caracteres de WinAnsi, que cubren el español. Un carácter fuera de ese juego en un formulario que se aplana devuelve `UnsupportedCharacter` con el nombre del campo. Incrustar fuentes TrueType queda para después.
- **XFA**: un PDF con formulario XFA se rechaza con un error que lo explica, salvo que se llame `.drop_xfa()`, que deja solo el AcroForm, como el `dropXfa()` de `pdftk`.
- **Configuración**: `PDF_FORMS_MAX_BYTES` (por defecto 20 MB) y `PDF_FORMS_FILE_NAME` (por defecto `form.pdf`).

## Seguridad y privacidad

- Los formularios llevan datos personales. Ningún error, log ni `Debug` repite un valor; solo nombres de campo.
- Se rechaza un PDF más grande que `PDF_FORMS_MAX_BYTES` antes de parsearlo.
- El texto que entra en un flujo de apariencia se escapa (`(`, `)` y `\`), para que un valor no pueda inyectar operadores PDF.
- Al aplanar se quitan las acciones del formulario (`/AA` y JavaScript), que ya no tienen campos sobre los que actuar.

## Desde PHP

| `mikehaertl/php-pdftk` | `laravel-pdf-forms` |
| --- | --- |
| `new Pdf($path)` | `PdfForm::from_path(path)?` |
| `->fillForm(['name' => 'Ana'])` | `.fill("name", "Ana")?` o `.fill_many(..)?` |
| `->needAppearances()` | Siempre, salvo al aplanar |
| `->flatten()` | `.flatten()` |
| `->getDataFields()` | `.fields()` |
| `->dropXfa()` | `.drop_xfa()` |
| `->saveAs($path)` / `->send()` | `.save(path)?` / `.download()` |

## Tests

Los PDF de prueba se generan en los tests con `lopdf`, para no versionar binarios. Además, un formulario real de dominio público (un formulario del IRS) como fixture.

1. `fields()` lista nombres completos, tipos, opciones y `max_len`.
2. Llenar un texto y leerlo de vuelta con `fields()`.
3. Una casilla marcada queda con `/V` y `/AS` en su estado "on".
4. Un nombre desconocido, una opción inválida o un texto que excede `max_len` dan error, y el mensaje no contiene el valor.
5. Un valor con `) Tj (` queda escapado en la apariencia.
6. `flatten()` deja el PDF sin `/AcroForm` y con el texto en el contenido de la página.
7. Un carácter fuera de WinAnsi al aplanar da `UnsupportedCharacter`.
8. Un PDF XFA se rechaza, y con `drop_xfa()` se puede llenar.
9. `from_disk` y `save_to_disk` con `storage::fake`.
10. `download()` responde `application/pdf` con el nombre configurado.

## Falta verificar

- Que el resultado se vea igual en Acrobat Reader, Vista Previa de macOS, Chrome y Firefox, con y sin aplanar. Hazlo a mano antes de publicar.
- El comportamiento con campos que comparten nombre en varias páginas (un solo campo, varios widgets).

Esfuerzo estimado: 5 a 7 días.
