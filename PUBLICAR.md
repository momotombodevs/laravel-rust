# Cómo publicar los paquetes

Los crates de este repo se publican en [crates.io](https://crates.io) solos: al hacer merge a `main`, el workflow [`release.yml`](.github/workflows/release.yml) publica cada crate de `crates/` cuya versión todavía no esté en crates.io. Después crea, por cada versión publicada, el tag `<crate>-v<versión>` (por ejemplo `laravel-pdfmerger-v0.1.0`) y un GitHub Release con la sección de esa versión del `CHANGELOG.md`. Publicar es, entonces, subir el número de versión y hacer merge.

Una versión publicada no se puede reemplazar ni borrar, solo retirar (`yank`). Antes de hacer merge de un cambio de versión, revisa todo con los pasos de abajo.

## Configuración inicial (una sola vez)

1. **Cuenta en crates.io.** Entra en [crates.io](https://crates.io) con tu cuenta de GitHub y verifica tu correo en [Account Settings](https://crates.io/settings/profile). Sin un correo verificado, crates.io no deja publicar.
2. **Token de API.** En [API Tokens](https://crates.io/settings/tokens) crea uno nuevo:
   - Nombre: `momotombodevs/laravel-rust release`.
   - Permisos: `publish-new` y `publish-update`. No hace falta `yank` ni `change-owners`.
   - Crates: `laravel-*` y `sentry-laravel-rust`, para que el token no sirva con otros nombres. Si agregas un crate con otro nombre, agrégalo al token.
   - Vencimiento: el que prefieras. Cuando venza, crea otro y reemplaza el secreto del paso 3.
3. **Secreto en GitHub.** Guarda el token como secreto del repo, con el nombre exacto `CARGO_REGISTRY_TOKEN`:
   - Desde la web: repo → Settings → Secrets and variables → Actions → New repository secret.
   - O desde la terminal: `gh secret set CARGO_REGISTRY_TOKEN -R momotombodevs/laravel-rust` (pega el token cuando lo pida).
4. **Proteger `main` (recomendado).** En Settings → Branches, exige que el workflow `CI` pase antes de hacer merge. Así nada se publica con pruebas rotas.

Sin el secreto, el workflow de publicación falla con el mensaje `Add a repository secret named CARGO_REGISTRY_TOKEN`, y no publica nada.

## Publicar una versión nueva de un crate

1. **Anota los cambios** mientras trabajas, en una sección `## Unreleased` arriba de `crates/<nombre>/CHANGELOG.md`. Esa sección se vuelve las notas del GitHub Release.
2. **Sube la versión** con el script, desde la raíz del repo. Mientras un crate esté en `0.y.z`, un cambio que rompe la API pública usa `minor` (`0.1.3` → `0.2.0`). Rompe la API quitar o renombrar algo público, cambiar una ruta, agregar un ajuste obligatorio, renombrar una variable de entorno o cambiar una migración. Cualquier otro cambio usa `patch` (`0.1.3` → `0.1.4`).

   ```shell
   scripts/bump-version.sh pdf-merger patch
   ```

   En lugar de `patch` acepta `minor`, `major` o una versión exacta como `0.3.0`. El script cambia la versión en `Cargo.toml` y en `Cargo.lock`, y convierte `## Unreleased` en `## 0.1.4 - <fecha de hoy>`. Si no hay sección `## Unreleased` o está vacía, no cambia nada.
3. **Revisa todo localmente**, desde la raíz del repo (hace falta Rust 1.99 o más nuevo: `rustup update`):

   ```shell
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cargo package -p laravel-pdfmerger --list
   cargo publish -p laravel-pdfmerger --dry-run
   ```

   `cargo package --list` muestra los archivos que se van a subir. Si falta alguno que la app necesita al compilar (vistas, migraciones, assets), agrégalo a `include` en el `Cargo.toml` del crate. Un archivo que falta compila aquí, pero rompe a todas las apps que instalen esa versión.

   Los crates que usan la base de datos (`laravel-authentication-log`, `laravel-translatable-tables` y `laravel-mobile-pass`) no compilan solos: en Laravel Rust 0.2 el feature `database` necesita un driver, y el driver lo elige cada app. Por eso tienen `verify = false` en `[package.metadata.release]`, y el workflow los prueba desempaquetados en lugar de compilarlos con `cargo publish`. Para revisarlos a mano, agrega un driver solo para esa prueba:

   ```shell
   cargo publish -p laravel-authentication-log --dry-run --features laravel-rust/database-sqlite
   ```
4. **Abre un PR** con el cambio. Cuando `CI` pase, haz merge a `main`.
5. **Confirma la publicación.** En la pestaña Actions, el workflow `Release` dice qué crates publicó. La versión nueva aparece en `https://crates.io/crates/<nombre>` en un par de minutos, y la documentación en docs.rs un rato después. El tag y el release quedan en la página Releases del repo (`gh release list`).

   El tag apunta al commit en que corrió el workflow, que normalmente es el que publicó el crate. Si una corrida publica algunos crates y falla en otros, los publicados igual reciben su tag, y al volver a correr `Release` desde Actions se crean los tags que falten. No crees estos tags a mano: el workflow salta las versiones que ya tienen release.

## Publicar un crate nuevo

Es igual que una versión nueva, con tres cosas más:

1. **Confirma que el nombre está libre** justo antes del merge: `https://crates.io/api/v1/crates/<nombre>` debe responder 404. El token de arriba solo publica los nombres que tiene permitidos: agrega el nuevo si no empieza con `laravel-`.
2. **Estructura:** el crate va en `crates/<nombre-corto>/`, hereda los campos de `[workspace.package]` (`edition.workspace = true`, etc.), tiene su `README.md`, `CHANGELOG.md` y `LICENSE.md`, y agrega su fila a la tabla del `README.md` de la raíz.
3. **Dueños.** Después de la primera publicación, el único dueño es la cuenta del token. Para que otra persona pueda publicar a mano o retirar versiones:

   ```shell
   cargo owner --add <usuario-de-github> laravel-pdfmerger
   ```

## Publicar a mano (sin el workflow)

Solo si el workflow no está disponible. Desde la raíz del repo, con los cambios ya en `main`:

```shell
cargo login            # pega un token con permiso de publicar
cargo publish -p laravel-pdfmerger
```

## Retirar una versión

Si se publicó una versión con un error grave, retírala para que las apps nuevas no la elijan. Las que ya la usan siguen funcionando:

```shell
cargo yank --version 0.1.0 laravel-pdfmerger
cargo yank --version 0.1.0 laravel-pdfmerger --undo   # si te equivocaste
```

Luego publica la corrección como una versión nueva.

## Problemas comunes

| Mensaje | Qué pasa | Qué hacer |
| --- | --- | --- |
| `crate version 0.1.0 is already uploaded` | Esa versión ya existe | Sube el número de versión |
| `Add a repository secret named CARGO_REGISTRY_TOKEN` | Falta el secreto | Paso 3 de la configuración inicial |
| `403 Forbidden` / `this token does not have the required permissions` | El token venció o no cubre ese nombre | Crea un token nuevo y reemplaza el secreto |
| `the remote server responded with an error: crate name is already taken` | Otra persona publicó ese nombre | Elige otro nombre |
| `... was published from <otro repo> ... The name belongs to someone else` | Otra persona ya publicó ese nombre y versión, y el workflow no lo publica ni le crea tag | Renombra el crate con un nombre libre |
| `package ... requires rustc 1.99` | Tu Rust es viejo | `rustup update` |
| `429 Too Many Requests` al publicar crates nuevos | crates.io limita cuántos crates nuevos publica una cuenta seguidos: unos pocos de golpe y luego uno cada varios minutos | Espera unos minutos y vuelve a correr el workflow `Release` desde la pestaña Actions (`Run workflow`). Solo publica los que faltan |
| La app no compila con el crate publicado, pero aquí sí | Falta un archivo en `include` | Revisa `cargo package --list` |
