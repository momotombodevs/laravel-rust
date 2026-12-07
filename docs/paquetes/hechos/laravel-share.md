# laravel-share

Enlaces para compartir una página en redes y apps de mensajería. Es el equivalente de `jorenvanhocht/laravel-share` (1.39 M de instalaciones; sin versiones nuevas desde febrero de 2022). Va en `crates/share/`, con el nombre de crate `laravel-share`, libre al 7 de diciembre de 2026.

Para Venís sirve para compartir una invitación por WhatsApp, Telegram, Facebook, X o correo. Es un paquete chico: 1 día de trabajo.

## API a replicar

En PHP: `Share::page($url, $texto)->facebook()->twitter()->linkedin()->whatsapp()->telegram()->reddit()`, que devuelve el HTML de los botones, y `->getRawLinks()`, que devuelve solo las URLs. También existe `Share::currentPage()`.

En Rust:

```rust
use laravel_share::Share;

let links = Share::page("https://venis.app/e/abc123", "Te invito a mi cumpleaños")
    .whatsapp()
    .telegram()
    .facebook()
    .x()
    .email()
    .links();               // Vec<ShareLink { network, url }>
```

- **`links()`**: la lista de `ShareLink` con la red y la URL. Es lo que se manda como prop a una página de Inertia, que dibuja los botones en React.
- **`html()`**: los `<a>` listos para vistas MiniJinja, con clases configurables y sin depender de Font Awesome.
- **Función de plantilla `share_links(url, text, networks)`**, registrada con `app.views().minijinja(..)` en el provider.
- **`Share::current_page(&request)`**: toma la URL de la request.

## Redes y formatos de URL

Verifica cada formato contra la documentación actual de cada red antes de publicar, porque cambian:

| Red | URL |
| --- | --- |
| WhatsApp | `https://wa.me/?text=<texto + url>` |
| Telegram | `https://t.me/share/url?url=<url>&text=<texto>` |
| Facebook | `https://www.facebook.com/sharer/sharer.php?u=<url>` |
| X | `https://x.com/intent/post?url=<url>&text=<texto>` |
| LinkedIn | `https://www.linkedin.com/sharing/share-offsite/?url=<url>` |
| Reddit | `https://www.reddit.com/submit?url=<url>&title=<texto>` |
| Correo | `mailto:?subject=<texto>&body=<url>` |

Todo valor va codificado como componente de URL. El texto viene del usuario, así que en `html()` también se escapa para HTML.

## Configuración

`SHARE_DEFAULT_NETWORKS`, la lista separada por comas que usa `share_links` cuando no se le pasan redes; por defecto `whatsapp,telegram,facebook,x,email`.

## Tests

1. Cada red produce su URL, con espacios, acentos, `&` y `#` bien codificados.
2. `links()` respeta el orden en que se pidieron las redes.
3. `html()` escapa un texto con `<script>`.
4. La función `share_links` funciona en una vista MiniJinja de prueba.
5. `current_page` usa la URL completa de la request.
