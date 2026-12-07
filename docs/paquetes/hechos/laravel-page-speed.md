# laravel-page-speed

Middlewares que reducen el HTML que la app devuelve: quitan comentarios y espacios, eliminan atributos y comillas innecesarios, y difieren el JavaScript. Es el equivalente de `renatomarinho/laravel-page-speed` (1.8 M de descargas). Va en `crates/page-speed/`, con el nombre de crate `laravel-page-speed`.

Sirve sobre todo para apps con vistas MiniJinja. En una app con Inertia, el HTML es casi solo la vista raíz y las respuestas siguientes son JSON, así que el beneficio es menor; hay que decirlo en el README.

## Lo que ofrece Laravel Rust

- **Middleware que trabaja después del handler**: el código que va después de `next.run(request).await` ve la respuesta lista (`docs/middleware.md`, sección sobre middleware que actúa después del handler).
- **El cuerpo de la respuesta**: `Response` envuelve un `http::Response<Body>`, con `into_http()` y `Response::from_http(..)`. Para reescribir el HTML hay que juntar el cuerpo (`http_body_util::BodyExt::collect`), transformarlo y armar la respuesta de nuevo.

## Diseño

- Un middleware por transformación, como en PHP, para que cada app elija: `collapse_whitespace`, `remove_comments`, `elide_attributes`, `remove_quotes`, `trim_urls`, `insert_dns_prefetch` y `defer_javascript`. Además, un middleware `page_speed` que aplica la combinación recomendada.
- Solo se tocan respuestas con `content-type` que empiece con `text/html`, con estado 200 y que no vengan en streaming. Si el cuerpo no tiene tamaño conocido o pasa de `PAGE_SPEED_MAX_BYTES` (por defecto 2 MB), se devuelve sin cambios.
- No reescribas el HTML a mano con expresiones regulares para lo que ya resuelve un minificador: usa el crate `minify-html` para espacios, comentarios, atributos y comillas, y deja como código propio solo `insert_dns_prefetch` y `defer_javascript`.
- **Nunca tocar** lo que está dentro de `<pre>`, `<textarea>`, `<script>` y `<style>`; los comentarios condicionales de IE; ni las respuestas de Inertia con el header `x-inertia`.
- **Configuración**: `PAGE_SPEED_ENABLE` (por defecto true; en local conviene false para depurar) y `PAGE_SPEED_SKIP`, una lista de rutas con comodín como `admin/*`, separadas por comas.
- Actualiza `content-length` después de transformar.

## Tests

1. HTML con comentarios y espacios → más corto y con el mismo DOM (compáralo con un parser como `scraper`).
2. Una respuesta JSON → sin cambios, byte por byte.
3. `<pre>` y `<textarea>` → sin cambios dentro.
4. `PAGE_SPEED_ENABLE=false` → sin cambios.
5. Una ruta en `PAGE_SPEED_SKIP` → sin cambios.
6. `defer_javascript` agrega `defer` a los `<script src>` y no a los scripts en línea.
7. `content-length` coincide con el cuerpo nuevo.
