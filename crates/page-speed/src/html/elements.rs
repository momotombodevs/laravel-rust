use super::tokens::{Attribute, StartTag};

pub(super) fn keeps_contents(name: &[u8]) -> bool {
    matches!(
        name,
        b"pre"
            | b"listing"
            | b"textarea"
            | b"script"
            | b"style"
            | b"title"
            | b"xmp"
            | b"plaintext"
            | b"iframe"
            | b"noembed"
            | b"noframes"
            | b"noscript"
            | b"svg"
            | b"math"
    )
}

/// Whether the element's own class or style makes the browser show its whitespace. The classes are
/// Tailwind's, with any variant: `md:whitespace-pre-line`.
pub(super) fn shows_whitespace(tag: &StartTag) -> bool {
    let has_class = tag
        .decoded_value(b"class")
        .unwrap_or_default()
        .split(u8::is_ascii_whitespace)
        .filter_map(|class| class.rsplit(|byte| *byte == b':').next())
        .map(|class| class.strip_prefix(b"!").unwrap_or(class))
        .any(|class| {
            class.starts_with(b"whitespace-pre") || class.starts_with(b"whitespace-break-spaces")
        });
    let style = tag
        .decoded_value(b"style")
        .unwrap_or_default()
        .to_ascii_lowercase();
    has_class
        || style.split(|byte| *byte == b';').any(|declaration| {
            let mut parts = declaration.splitn(2, |byte| *byte == b':');
            let property = parts.next().unwrap_or_default().trim_ascii();
            let value = parts.next().unwrap_or_default().trim_ascii();
            matches!(property, b"white-space" | b"white-space-collapse")
                && (value.starts_with(b"pre") || value.starts_with(b"break-spaces"))
        })
}

pub(super) fn is_void(name: &[u8]) -> bool {
    matches!(
        name,
        b"area"
            | b"base"
            | b"br"
            | b"col"
            | b"embed"
            | b"hr"
            | b"img"
            | b"input"
            | b"link"
            | b"meta"
            | b"source"
            | b"track"
            | b"wbr"
    )
}

pub(super) fn belongs_in_head(name: &[u8]) -> bool {
    matches!(
        name,
        b"base"
            | b"basefont"
            | b"bgsound"
            | b"link"
            | b"meta"
            | b"noframes"
            | b"noscript"
            | b"script"
            | b"style"
            | b"template"
            | b"title"
    )
}

pub(super) fn is_foreign(name: &[u8]) -> bool {
    matches!(name, b"svg" | b"math")
}

/// `li` and `select` are left out: pages often restyle them as inline, where the space shows.
pub(super) fn is_block(name: &[u8]) -> bool {
    matches!(
        name,
        b"html"
            | b"head"
            | b"body"
            | b"address"
            | b"article"
            | b"aside"
            | b"blockquote"
            | b"caption"
            | b"col"
            | b"colgroup"
            | b"details"
            | b"dialog"
            | b"div"
            | b"dl"
            | b"fieldset"
            | b"figcaption"
            | b"figure"
            | b"footer"
            | b"form"
            | b"h1"
            | b"h2"
            | b"h3"
            | b"h4"
            | b"h5"
            | b"h6"
            | b"header"
            | b"hgroup"
            | b"hr"
            | b"legend"
            | b"main"
            | b"menu"
            | b"nav"
            | b"ol"
            | b"optgroup"
            | b"option"
            | b"p"
            | b"pre"
            | b"section"
            | b"summary"
            | b"table"
            | b"tbody"
            | b"td"
            | b"tfoot"
            | b"th"
            | b"thead"
            | b"tr"
            | b"ul"
    )
}

pub(super) fn is_custom(name: &[u8]) -> bool {
    name.contains(&b'-')
}

pub(super) fn is_boolean_attribute(element: &[u8], attribute: &[u8], value: &[u8]) -> bool {
    match attribute {
        b"autofocus" | b"inert" | b"itemscope" => true,
        b"hidden" => !value.eq_ignore_ascii_case(b"until-found"),
        b"allowfullscreen" => element == b"iframe",
        b"async" | b"defer" | b"nomodule" => element == b"script",
        b"autoplay" | b"controls" | b"loop" | b"muted" => matches!(element, b"audio" | b"video"),
        b"playsinline" => element == b"video",
        b"checked" => element == b"input",
        b"default" => element == b"track",
        b"disabled" => matches!(
            element,
            b"button"
                | b"fieldset"
                | b"input"
                | b"link"
                | b"optgroup"
                | b"option"
                | b"select"
                | b"textarea"
        ),
        b"formnovalidate" => matches!(element, b"button" | b"input"),
        b"ismap" => element == b"img",
        b"multiple" => matches!(element, b"input" | b"select"),
        b"novalidate" => element == b"form",
        b"open" => matches!(element, b"details" | b"dialog"),
        b"readonly" => matches!(element, b"input" | b"textarea"),
        b"required" => matches!(element, b"input" | b"select" | b"textarea"),
        b"reversed" => element == b"ol",
        b"selected" => element == b"option",
        _ => false,
    }
}

pub(super) fn has_default_value(tag: &StartTag, attribute: &Attribute) -> bool {
    let value = attribute.decoded_value();
    match (tag.name.as_slice(), attribute.name.as_slice()) {
        (b"form", b"method") => value.eq_ignore_ascii_case(b"get"),
        (b"script", b"type") => {
            tag.attribute(b"language").is_none() && is_javascript_essence(value)
        }
        (b"style" | b"link", b"type") => value.eq_ignore_ascii_case(b"text/css"),
        _ => false,
    }
}

pub(super) fn runs_as_classic_script(tag: &StartTag) -> bool {
    match tag.attribute(b"type") {
        Some(kind) => kind.value.is_none() || is_javascript_essence(kind.decoded_value()),
        None => tag.attribute(b"language").is_none(),
    }
}

fn is_javascript_essence(value: &[u8]) -> bool {
    let value = value.trim_ascii();
    [
        b"text/javascript".as_slice(),
        b"application/javascript",
        b"text/ecmascript",
        b"application/ecmascript",
    ]
    .iter()
    .any(|javascript| value.eq_ignore_ascii_case(javascript))
}

pub(super) fn is_url_attribute(element: &[u8], attribute: &[u8]) -> bool {
    match attribute {
        b"href" => matches!(element, b"a" | b"area" | b"base" | b"link"),
        b"src" => matches!(
            element,
            b"audio"
                | b"embed"
                | b"iframe"
                | b"img"
                | b"input"
                | b"script"
                | b"source"
                | b"track"
                | b"video"
        ),
        b"action" => element == b"form",
        b"formaction" => matches!(element, b"button" | b"input"),
        b"poster" => element == b"video",
        b"data" => element == b"object",
        b"cite" => matches!(element, b"blockquote" | b"del" | b"ins" | b"q"),
        _ => false,
    }
}

/// Canonical and alternate links stay absolute: crawlers expect them that way.
pub(super) fn link_loads_resource(rel: &[u8]) -> bool {
    rel.split(u8::is_ascii_whitespace).any(|kind| {
        [
            b"stylesheet".as_slice(),
            b"icon",
            b"apple-touch-icon",
            b"preload",
            b"modulepreload",
            b"prefetch",
            b"preconnect",
            b"dns-prefetch",
        ]
        .iter()
        .any(|loading| kind.eq_ignore_ascii_case(loading))
    })
}

pub(super) fn declares_dns_prefetch(rel: &[u8]) -> bool {
    rel.split(u8::is_ascii_whitespace).any(|kind| {
        kind.eq_ignore_ascii_case(b"dns-prefetch") || kind.eq_ignore_ascii_case(b"preconnect")
    })
}
