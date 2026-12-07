# laravel-translatable-tables

Traducciones de modelos guardadas en una tabla aparte por modelo (`post_translations`, con una fila por idioma). Es el equivalente de `astrotomic/laravel-translatable` (9.7 M de descargas). Va en `crates/translatable-tables/`, con el nombre de crate `laravel-translatable-tables`: el nombre `laravel-translatable` ya lo tiene el port de `spatie/laravel-translatable`.

## En qué se diferencia del de Spatie

El de Spatie guarda todas las traducciones en una columna JSON del mismo modelo. Este usa una tabla por modelo con columna `locale`, lo que permite indexar, buscar y ordenar por un campo traducido con SQL normal. Es lo que eligen las apps con mucho contenido o con búsqueda por idioma. Ponlo así en el README.

## API a replicar

En PHP: el trait `Translatable` con `$translatedAttributes`, `translate($locale)`, `translateOrDefault($locale)`, `hasTranslation($locale)`, `getTranslation($locale, $withFallback)`, guardar con `['es' => ['title' => '...'], 'en' => [...]]`, y scopes como `whereTranslation('title', 'Hola')` y `orderByTranslation('title')`. Los idiomas y el idioma de respaldo vienen de la configuración.

## Lo que hay que averiguar primero

Esto define todo el diseño. Léelo en `docs/models.md` y `docs/model-relationships.md` de `laravel-rust` 0.2:

1. Cómo declara una app la relación `has_many` del modelo a su tabla de traducciones, y si un paquete puede generarla. Por ejemplo, con un derive `#[derive(Translatable)]` en el crate, o un trait con métodos por defecto.
2. Si los scopes de consulta de un modelo se pueden extender desde un paquete. Si no, `where_translation` y `order_by_translation` se ofrecen como funciones que reciben el builder.
3. De dónde sale el idioma actual. La 0.2 no trae una guía de localización; lo que hay sobre el idioma está en `docs/requests.md` y `docs/session.md`. Si el framework no ofrece un "idioma actual", el paquete lo toma de la configuración y deja que la app lo cambie por request con `laravel::context`.

## Diseño propuesto

- **Migración**: un helper para la tabla de traducciones: `translations_table(tx, "posts", |table| { table.string("title"); ... })`. Crea `post_translations` con `post_id`, `locale`, los campos, un índice único en (`post_id`, `locale`) y la llave foránea con borrado en cascada.
- **Modelo**: `post.translate("es")` devuelve `Option<PostTranslation>`; `translate_or_default` usa el idioma de respaldo; `post.save_translations(map)` crea o actualiza las filas de cada idioma.
- **Carga**: precarga de las traducciones del idioma actual en una sola consulta, para evitar el problema N+1 en listados.
- **Configuración**: `TRANSLATABLE_LOCALES` (lista separada por comas), `TRANSLATABLE_FALLBACK_LOCALE` y `TRANSLATABLE_USE_FALLBACK`.

## Tests

1. Guardar `es` y `en`, leer cada uno.
2. Pedir `fr` sin traducción: con respaldo devuelve `en`; sin respaldo, `None`.
3. `where_translation("title", "Hola")` encuentra el modelo.
4. `order_by_translation("title")` ordena por el idioma actual.
5. Borrar el modelo borra sus traducciones.
6. Un listado de 50 modelos con traducciones hace 2 consultas, no 51.
