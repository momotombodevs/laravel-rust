mod elements;
mod tokens;

use std::collections::HashSet;

use self::elements::{
    belongs_in_head, declares_dns_prefetch, has_default_value, is_block, is_boolean_attribute,
    is_custom, is_foreign, is_url_attribute, is_void, keeps_contents, link_loads_resource,
    runs_as_classic_script, shows_whitespace,
};
use self::tokens::{Attribute, Kind, Markup, StartTag};

const MAX_PREFETCHED_HOSTS: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one independent switch per middleware"
)]
pub(crate) struct Optimizations {
    pub(crate) collapse_whitespace: bool,
    pub(crate) remove_comments: bool,
    pub(crate) elide_attributes: bool,
    pub(crate) remove_quotes: bool,
    pub(crate) trim_urls: bool,
    pub(crate) insert_dns_prefetch: bool,
    pub(crate) defer_javascript: bool,
}

impl Optimizations {
    const NONE: Self = Self {
        collapse_whitespace: false,
        remove_comments: false,
        elide_attributes: false,
        remove_quotes: false,
        trim_urls: false,
        insert_dns_prefetch: false,
        defer_javascript: false,
    };
    pub(crate) const COLLAPSE_WHITESPACE: Self = Self {
        collapse_whitespace: true,
        ..Self::NONE
    };
    pub(crate) const REMOVE_COMMENTS: Self = Self {
        remove_comments: true,
        ..Self::NONE
    };
    pub(crate) const ELIDE_ATTRIBUTES: Self = Self {
        elide_attributes: true,
        ..Self::NONE
    };
    pub(crate) const REMOVE_QUOTES: Self = Self {
        remove_quotes: true,
        ..Self::NONE
    };
    pub(crate) const TRIM_URLS: Self = Self {
        trim_urls: true,
        ..Self::NONE
    };
    pub(crate) const INSERT_DNS_PREFETCH: Self = Self {
        insert_dns_prefetch: true,
        ..Self::NONE
    };
    pub(crate) const DEFER_JAVASCRIPT: Self = Self {
        defer_javascript: true,
        ..Self::NONE
    };
    pub(crate) const RECOMMENDED: Self = Self {
        collapse_whitespace: true,
        remove_comments: true,
        elide_attributes: true,
        remove_quotes: true,
        insert_dns_prefetch: true,
        ..Self::NONE
    };
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Page<'a> {
    pub(crate) secure: bool,
    pub(crate) host: &'a str,
}

pub(crate) fn optimize(
    html: &[u8],
    optimizations: Optimizations,
    page: Page<'_>,
) -> Option<Vec<u8>> {
    let markup = tokens::tokenize(html)?;
    let prefetch = if optimizations.insert_dns_prefetch {
        hosts_to_prefetch(&markup, page.host)
    } else {
        Vec::new()
    };
    let mut rewriter = Rewriter {
        html,
        optimizations,
        trims_urls: optimizations.trim_urls && page.secure && !has_insecure_base(&markup),
        prefetch_after: prefetch_position(&markup),
        prefetch,
        out: Vec::with_capacity(html.len()),
        text: Vec::new(),
        text_ends_mid_markup: false,
        before_text: Side::Block,
        verbatim: None,
        in_head: false,
    };

    let mut cursor = 0;
    for item in &markup {
        rewriter.visit(html.get(cursor..item.span.start)?, item)?;
        cursor = item.span.end;
    }
    Some(rewriter.finish(html.get(cursor..)?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Block,
    Inline,
}

impl Side {
    fn of(kind: &Kind) -> Self {
        let is_block = match kind {
            Kind::StartTag(tag) => is_block(&tag.name),
            Kind::EndTag { name } => is_block(name),
            Kind::Doctype => true,
            Kind::Comment { .. } | Kind::ProcessingInstruction => false,
        };
        if is_block { Self::Block } else { Self::Inline }
    }
}

#[derive(Debug)]
enum Verbatim {
    Element { name: Vec<u8>, depth: usize },
    RevealedConditionalComment,
}

impl Verbatim {
    fn ends_at(&mut self, kind: &Kind) -> bool {
        match (self, kind) {
            (Self::Element { name, depth }, Kind::StartTag(tag)) if tag.name == *name => {
                *depth += 1;
                false
            }
            (Self::Element { name, depth }, Kind::EndTag { name: closing }) if closing == name => {
                *depth -= 1;
                *depth == 0
            }
            (Self::RevealedConditionalComment, Kind::Comment { text }) => is_conditional_end(text),
            _ => false,
        }
    }
}

struct Rewriter<'a> {
    html: &'a [u8],
    optimizations: Optimizations,
    trims_urls: bool,
    prefetch: Vec<String>,
    /// Where the tag that the prefetch links follow starts.
    prefetch_after: Option<usize>,
    out: Vec<u8>,
    text: Vec<u8>,
    text_ends_mid_markup: bool,
    before_text: Side,
    verbatim: Option<Verbatim>,
    in_head: bool,
}

struct Written<'a> {
    name: &'a [u8],
    value: Option<(&'a [u8], Option<u8>)>,
}

impl<'a> Rewriter<'a> {
    fn visit(&mut self, text: &[u8], item: &Markup) -> Option<()> {
        let raw = self.html.get(item.span.clone())?;

        if let Some(verbatim) = &mut self.verbatim {
            self.out.extend_from_slice(text);
            self.out.extend_from_slice(raw);
            if verbatim.ends_at(&item.kind) {
                self.verbatim = None;
                self.before_text = Side::of(&item.kind);
            }
            return Some(());
        }

        self.push_text(text);
        if let Kind::Comment { text } = &item.kind
            && self.removes_comment(text)
        {
            return Some(());
        }
        self.flush_text(Side::of(&item.kind));

        match &item.kind {
            Kind::StartTag(tag) => {
                self.write_start_tag(tag, raw)?;
                if self.prefetch_after == Some(item.span.start) {
                    self.write_prefetch_links();
                }
                self.enter(tag);
            }
            Kind::EndTag { name } => {
                self.out.extend_from_slice(raw);
                if name == b"head" {
                    self.in_head = false;
                }
            }
            Kind::Comment { text } => {
                self.out.extend_from_slice(raw);
                if opens_revealed_conditional(text) {
                    self.verbatim = Some(Verbatim::RevealedConditionalComment);
                }
            }
            Kind::Doctype | Kind::ProcessingInstruction => self.out.extend_from_slice(raw),
        }
        self.before_text = Side::of(&item.kind);
        Some(())
    }

    fn finish(mut self, text: &[u8]) -> Vec<u8> {
        if self.verbatim.is_some() {
            self.out.extend_from_slice(text);
        } else {
            self.push_text(text);
            self.flush_text(Side::Block);
        }
        self.out
    }

    fn write_prefetch_links(&mut self) {
        for host in std::mem::take(&mut self.prefetch) {
            self.out
                .extend_from_slice(b"<link rel=dns-prefetch href=//");
            self.out.extend_from_slice(host.as_bytes());
            self.out.push(b'>');
        }
    }

    fn enter(&mut self, tag: &StartTag) {
        match tag.name.as_slice() {
            b"head" => self.in_head = true,
            // The end tag of `head` is optional: whatever can't be in it closes it.
            name if !belongs_in_head(name) => self.in_head = false,
            _ => {}
        }
        let closes_itself = is_foreign(&tag.name) && tag.self_closing;
        let shows_whitespace =
            self.optimizations.collapse_whitespace && !is_void(&tag.name) && shows_whitespace(tag);
        if (keeps_contents(&tag.name) || shows_whitespace) && !closes_itself {
            self.verbatim = Some(Verbatim::Element {
                name: tag.name.clone(),
                depth: 1,
            });
        }
    }

    /// Removing a comment joins the text around it, so it stays when the text before it ends in
    /// the middle of what could become a tag or a character reference, such as `&amp` or `<b`.
    fn removes_comment(&self, comment: &[u8]) -> bool {
        self.optimizations.remove_comments
            && is_removable_comment(comment)
            && !self.text_ends_mid_markup
    }

    fn push_text(&mut self, text: &[u8]) {
        let starts_markup = |byte: &u8| matches!(byte, b'<' | b'&');
        self.text_ends_mid_markup = match text.iter().rposition(u8::is_ascii_whitespace) {
            Some(space) => text
                .get(space..)
                .is_some_and(|word| word.iter().any(starts_markup)),
            None => self.text_ends_mid_markup || text.iter().any(starts_markup),
        };
        self.text.extend_from_slice(text);
    }

    fn flush_text(&mut self, after_text: Side) {
        self.text_ends_mid_markup = false;
        let whitespace_only = self.text.iter().all(u8::is_ascii_whitespace);
        self.in_head &= whitespace_only;
        if !self.optimizations.collapse_whitespace {
            self.out.extend_from_slice(&self.text);
        } else if !self.in_head {
            let mut text = self.text.as_slice();
            if self.before_text == Side::Block {
                text = text.trim_ascii_start();
            }
            if after_text == Side::Block {
                text = text.trim_ascii_end();
            }
            let mut in_whitespace = false;
            for &byte in text {
                if !byte.is_ascii_whitespace() {
                    self.out.push(byte);
                } else if !in_whitespace {
                    self.out.push(b' ');
                }
                in_whitespace = byte.is_ascii_whitespace();
            }
        }
        self.text.clear();
    }

    fn rewrites_tags(&self) -> bool {
        self.optimizations.elide_attributes
            || self.optimizations.remove_quotes
            || self.optimizations.defer_javascript
            || self.trims_urls
    }

    fn write_start_tag(&mut self, tag: &StartTag, raw: &[u8]) -> Option<()> {
        if is_foreign(&tag.name) || !self.rewrites_tags() {
            self.out.extend_from_slice(raw);
            return Some(());
        }

        let mut written = Vec::with_capacity(tag.attributes.len() + 1);
        let mut changed = false;
        for attribute in &tag.attributes {
            let rewritten = self.rewrite_attribute(tag, attribute)?;
            changed |= !matches!(rewritten, Rewritten::Unchanged(_));
            if let Rewritten::Unchanged(attribute) | Rewritten::Changed(attribute) = rewritten {
                written.push(attribute);
            }
        }
        if self.optimizations.defer_javascript && should_defer(tag) {
            written.push(Written {
                name: b"defer",
                value: None,
            });
            changed = true;
        }

        if !changed && !self.optimizations.remove_quotes {
            self.out.extend_from_slice(raw);
            return Some(());
        }

        self.out.push(b'<');
        self.out.extend_from_slice(&tag.name);
        let mut ends_unquoted = false;
        for attribute in written {
            self.out.push(b' ');
            self.out.extend_from_slice(attribute.name);
            ends_unquoted = false;
            if let Some((value, quote)) = attribute.value {
                self.out.push(b'=');
                let quote =
                    quote.filter(|_| !(self.optimizations.remove_quotes && can_unquote(value)));
                self.out.extend(quote);
                self.out.extend_from_slice(value);
                self.out.extend(quote);
                ends_unquoted = quote.is_none();
            }
        }
        if tag.self_closing {
            if ends_unquoted {
                self.out.push(b' ');
            }
            self.out.push(b'/');
        }
        self.out.push(b'>');
        Some(())
    }

    fn rewrite_attribute(&self, tag: &StartTag, attribute: &Attribute) -> Option<Rewritten<'a>> {
        let name = self.html.get(attribute.raw_name.clone())?;
        let Some(value) = &attribute.value else {
            return Some(Rewritten::Unchanged(Written { name, value: None }));
        };
        let raw_value = self.html.get(value.raw.clone())?;

        let elides = self.optimizations.elide_attributes && !is_custom(&tag.name);
        if elides && has_default_value(tag, attribute) {
            return Some(Rewritten::Removed);
        }
        if elides && is_boolean_attribute(&tag.name, &attribute.name, &value.decoded) {
            return Some(Rewritten::Changed(Written { name, value: None }));
        }

        let trimmed_url = raw_value
            .get(..8)
            .filter(|scheme| scheme.eq_ignore_ascii_case(b"https://"))
            .and_then(|_| raw_value.get(6..))
            .filter(|_| self.trims_urls && trims_url_of(tag, attribute));
        Some(match trimmed_url {
            Some(url) => Rewritten::Changed(Written {
                name,
                value: Some((url, value.quote)),
            }),
            None => Rewritten::Unchanged(Written {
                name,
                value: Some((raw_value, value.quote)),
            }),
        })
    }
}

enum Rewritten<'a> {
    Unchanged(Written<'a>),
    Changed(Written<'a>),
    Removed,
}

fn trims_url_of(tag: &StartTag, attribute: &Attribute) -> bool {
    is_url_attribute(&tag.name, &attribute.name)
        && (tag.name != b"link"
            || link_loads_resource(tag.decoded_value(b"rel").unwrap_or_default()))
}

fn should_defer(tag: &StartTag) -> bool {
    let has_source = tag
        .decoded_value(b"src")
        .is_some_and(|source| !source.trim_ascii().is_empty());
    let opted_out = [b"async".as_slice(), b"defer", b"data-pagespeed-no-defer"]
        .iter()
        .any(|name| tag.attribute(name).is_some());
    tag.name == b"script" && has_source && !opted_out && runs_as_classic_script(tag)
}

fn can_unquote(value: &[u8]) -> bool {
    !value.is_empty()
        && value.iter().all(|byte| {
            !byte.is_ascii_whitespace() && !matches!(byte, b'"' | b'\'' | b'=' | b'<' | b'>' | b'`')
        })
}

/// IE conditional comments and the markers that frameworks hydrate from (React's `<!--$-->` and
/// `<!-- -->`, Vue's `<!--[-->`, `<!---->` and `<!--teleport start-->`, Knockout's `<!-- ko -->`)
/// are part of how the page works, so only other comments with words in them are removed.
fn is_removable_comment(comment: &[u8]) -> bool {
    let trimmed = comment.trim_ascii();
    let is_conditional = trimmed.starts_with(b"[if") || is_conditional_end(comment);
    let is_marker = trimmed.is_empty() || !comment.iter().any(u8::is_ascii_whitespace);
    let is_knockout = trimmed.starts_with(b"ko ") || trimmed == b"/ko";
    let is_teleport = comment.starts_with(b"teleport ");
    !(is_conditional || is_marker || is_knockout || is_teleport)
}

fn is_conditional_end(comment: &[u8]) -> bool {
    comment.windows(7).any(|window| window == b"[endif]")
}

/// `<!--[if !IE]><!-->` starts markup that every browser but old IE shows, up to `<!--<![endif]-->`.
fn opens_revealed_conditional(comment: &[u8]) -> bool {
    comment.starts_with(b"[if") && comment.ends_with(b"<!")
}

/// Whether `//host` may mean `http://host`, because the page's URLs are relative to a `<base>` that
/// isn't HTTPS.
fn has_insecure_base(markup: &[Markup]) -> bool {
    markup.iter().any(|item| match &item.kind {
        Kind::StartTag(tag) if tag.name == b"base" => {
            tag.decoded_value(b"href").is_some_and(|href| {
                href.contains(&b':') && strip_prefix_ignoring_case(href, b"https:").is_none()
            })
        }
        _ => false,
    })
}

/// Where the tag that the prefetch links follow starts: the `<meta>` with the page's charset, which
/// browsers look for only in the first 1024 bytes, or else `<head>`.
fn prefetch_position(markup: &[Markup]) -> Option<usize> {
    let mut items = markup.iter();
    let head = items
        .find(|item| matches!(&item.kind, Kind::StartTag(tag) if tag.name == b"head"))?
        .span
        .start;

    while let Some(item) = items.next() {
        match &item.kind {
            Kind::StartTag(tag) if declares_charset(tag) => return Some(item.span.start),
            Kind::StartTag(tag) if !belongs_in_head(&tag.name) => break,
            Kind::StartTag(tag) if keeps_contents(&tag.name) => {
                items.find(|item| matches!(&item.kind, Kind::EndTag { name } if *name == tag.name));
            }
            Kind::EndTag { name } if name == b"head" => break,
            _ => {}
        }
    }
    Some(head)
}

fn declares_charset(tag: &StartTag) -> bool {
    let is_content_type = || {
        tag.decoded_value(b"http-equiv")
            .is_some_and(|name| name.trim_ascii().eq_ignore_ascii_case(b"content-type"))
    };
    tag.name == b"meta" && (tag.attribute(b"charset").is_some() || is_content_type())
}

fn hosts_to_prefetch(markup: &[Markup], own_host: &str) -> Vec<String> {
    let tags = || {
        markup.iter().filter_map(|item| match &item.kind {
            Kind::StartTag(tag) => Some(tag),
            _ => None,
        })
    };
    let declares = |tag: &StartTag| {
        tag.name == b"link" && declares_dns_prefetch(tag.decoded_value(b"rel").unwrap_or_default())
    };
    let hosts = |tag: &StartTag| {
        tag.attributes
            .iter()
            .filter(|attribute| is_url_attribute(&tag.name, &attribute.name))
            .filter_map(|attribute| url_host(attribute.decoded_value()))
            .collect::<Vec<_>>()
    };

    let mut skipped: HashSet<String> = tags().filter(|tag| declares(tag)).flat_map(hosts).collect();
    skipped.insert(own_host.to_ascii_lowercase());
    let mut prefetched = Vec::new();
    for host in tags().filter(|tag| !declares(tag)).flat_map(hosts) {
        if prefetched.len() == MAX_PREFETCHED_HOSTS {
            break;
        }
        if skipped.insert(host.clone()) {
            prefetched.push(host);
        }
    }
    prefetched
}

fn url_host(url: &[u8]) -> Option<String> {
    let url = url.trim_ascii();
    let without_scheme = strip_prefix_ignoring_case(url, b"https:")
        .or_else(|| strip_prefix_ignoring_case(url, b"http:"))
        .unwrap_or(url);
    let authority = without_scheme
        .strip_prefix(b"//")?
        .split(|byte| matches!(byte, b'/' | b'?' | b'#'))
        .next()?;
    let host = authority.split(|byte| *byte == b':').next()?;

    let is_host_name = (1..=253).contains(&host.len())
        && host.contains(&b'.')
        && host
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        && !host.starts_with(b".")
        && !host.starts_with(b"-")
        && !host.ends_with(b".");
    is_host_name.then(|| String::from_utf8_lossy(host).to_ascii_lowercase())
}

fn strip_prefix_ignoring_case<'a>(bytes: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    bytes
        .get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .and_then(|_| bytes.get(prefix.len()..))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTTP: Page<'static> = Page {
        secure: false,
        host: "example.com",
    };
    const HTTPS: Page<'static> = Page {
        secure: true,
        host: "example.com",
    };

    fn run(optimizations: Optimizations, html: &str) -> String {
        run_on(HTTP, optimizations, html)
    }

    fn run_on(page: Page<'_>, optimizations: Optimizations, html: &str) -> String {
        String::from_utf8(optimize(html.as_bytes(), optimizations, page).unwrap()).unwrap()
    }

    #[test]
    fn prefetch_links_go_after_the_charset() {
        let link = "<link rel=dns-prefetch href=//cdn.example.org>";
        let body = "<body><img src=https://cdn.example.org/a.png></body></html>";
        for head in [
            "<html><head><meta charset=utf-8>|<title>T</title></head>",
            "<html><head>\n<title><b></title><META CharSet=utf-8>|</head>",
            "<html><head><meta http-equiv=Content-Type content='text/html; charset=utf-8'>|</head>",
            "<html><head><meta charset=utf-8>|",
            "<html><head>|<meta name=viewport content=width=device-width></head>",
            "<html><head>|<title>T</title></head><meta charset=utf-8>",
        ] {
            assert_eq!(
                run(
                    Optimizations::INSERT_DNS_PREFETCH,
                    &format!("{}{body}", head.replace('|', ""))
                ),
                format!("{}{body}", head.replace('|', link)),
            );
        }
    }

    #[test]
    fn collapses_runs_of_whitespace_to_one_space() {
        assert_eq!(
            run(
                Optimizations::COLLAPSE_WHITESPACE,
                "<span>a  \n\t b</span>   <b> c </b>"
            ),
            "<span>a b</span> <b> c </b>"
        );
    }

    #[test]
    fn drops_whitespace_next_to_blocks_and_inside_head() {
        let html = "<!DOCTYPE html>\n<html>\n <head>\n  <meta charset=utf-8>\n  <title>T</title>\n </head>\n <body>\n  <div>\n   <p> Hello <b>world</b> </p>\n  </div>\n </body>\n</html>\n";

        assert_eq!(
            run(Optimizations::COLLAPSE_WHITESPACE, html),
            "<!DOCTYPE html><html><head><meta charset=utf-8><title>T</title></head><body><div><p>Hello <b>world</b></p></div></body></html>"
        );
    }

    #[test]
    fn keeps_the_space_between_inline_elements_and_list_items() {
        let html = "<p><a href=/>Home</a> <a href=/blog>Blog</a></p><ul><li>a</li> <li>b</li></ul>";

        assert_eq!(run(Optimizations::COLLAPSE_WHITESPACE, html), html);
    }

    #[test]
    fn copies_preformatted_code_and_form_contents_byte_for_byte() {
        let html = "<div>\n<pre>  a\n    <b>  b  </b>\n<!-- c --></pre>\n<textarea>\n  x   y\n</textarea>\n<script>\n  if (a  <  b) {}\n</script>\n<style>\n  p  { }\n</style>\n</div>";

        assert_eq!(
            run(Optimizations::RECOMMENDED, html),
            "<div><pre>  a\n    <b>  b  </b>\n<!-- c --></pre><textarea>\n  x   y\n</textarea> <script>\n  if (a  <  b) {}\n</script> <style>\n  p  { }\n</style></div>"
        );
    }

    #[test]
    fn copies_svg_untouched() {
        let html = "<svg viewBox=\"0 0 1 1\">\n  <!-- icon -->\n  <path d=\"M0 0\"/>\n</svg>";

        assert_eq!(run(Optimizations::RECOMMENDED, html), html);
    }

    #[test]
    fn a_self_closing_svg_does_not_swallow_the_rest_of_the_page() {
        assert_eq!(
            run(
                Optimizations::REMOVE_COMMENTS,
                "<svg/><!-- a comment --><p>x</p>"
            ),
            "<svg/><p>x</p>"
        );
    }

    #[test]
    fn removes_comments_but_keeps_conditional_and_framework_ones() {
        let html = "<p>a<!-- a comment -->b</p><!--[if IE]><p>old</p><![endif]--><!--$--><!-- --><!--[--><!----><!-- ko if: x --><!-- /ko --><!--x-->";

        assert_eq!(
            run(Optimizations::REMOVE_COMMENTS, html),
            "<p>ab</p><!--[if IE]><p>old</p><![endif]--><!--$--><!-- --><!--[--><!----><!-- ko if: x --><!-- /ko --><!--x-->"
        );
    }

    #[test]
    fn keeps_the_markers_of_vue_teleports() {
        let html = "<!--teleport start--><p>a</p><!--teleport end--><!--teleport start anchor--><!--teleport anchor-->";

        assert_eq!(run(Optimizations::REMOVE_COMMENTS, html), html);
    }

    #[test]
    fn copies_elements_that_show_their_whitespace() {
        for attribute in [
            "class=\"mt-2 whitespace-pre-line\"",
            "class=\"md:whitespace-pre-wrap\"",
            "class=\"!whitespace-pre\"",
            "class=\"whitespace-break-spaces\"",
            "style=\"color: red; White-Space : PRE-wrap\"",
            "style=\"white-space:break-spaces\"",
            "style=\"white-space-collapse: preserve\"",
        ] {
            let html = format!("<div {attribute}>  a\n  <div> b  c </div>\n</div>");

            assert_eq!(
                run(
                    Optimizations::COLLAPSE_WHITESPACE,
                    &format!("{html}\n<p>  d  </p>")
                ),
                format!("{html}<p>d</p>"),
            );
        }
    }

    #[test]
    fn collapses_whitespace_where_no_style_or_class_shows_it() {
        let html = "<p class=\"whitespace-nowrap prefix\" style=\"white-space: nowrap; content: 'pre'\">  a  b  </p><br class=whitespace-pre-line><p>  c  </p>";

        assert_eq!(
            run(Optimizations::COLLAPSE_WHITESPACE, html),
            "<p class=\"whitespace-nowrap prefix\" style=\"white-space: nowrap; content: 'pre'\">a b</p><br class=whitespace-pre-line><p>c</p>"
        );
    }

    #[test]
    fn whitespace_matters_from_the_first_tag_or_text_that_ends_an_unclosed_head() {
        for (html, optimized) in [
            (
                "<head>\n<title>T</title>\n<b>a</b> <i>b</i>",
                "<head><title>T</title><b>a</b> <i>b</i>",
            ),
            (
                "<head><title>T</title>Hi <b>a</b> <i>b</i>",
                "<head><title>T</title>Hi <b>a</b> <i>b</i>",
            ),
        ] {
            assert_eq!(run(Optimizations::COLLAPSE_WHITESPACE, html), optimized);
        }
    }

    #[test]
    fn keeps_https_in_urls_when_the_base_is_not_https() {
        for base in [
            "http://example.com/",
            " HTTP://example.com/",
            "ht\ntp://example.com/",
        ] {
            let html = format!("<base href=\"{base}\"><a href=\"https://example.org/x\">x</a>");

            assert_eq!(run_on(HTTPS, Optimizations::TRIM_URLS, &html), html);
        }
        for base in ["/shop/", "//example.com/"] {
            assert_eq!(
                run_on(
                    HTTPS,
                    Optimizations::TRIM_URLS,
                    &format!("<base href=\"{base}\"><a href=\"https://example.org/x\">x</a>")
                ),
                format!("<base href=\"{base}\"><a href=\"//example.org/x\">x</a>")
            );
        }
    }

    #[test]
    fn keeps_markup_between_revealed_conditional_comments() {
        let html =
            "<!--[if !IE]><!--><p>  modern  <!-- note --></p><!--<![endif]--><p>a <!-- b --></p>";

        assert_eq!(
            run(Optimizations::RECOMMENDED, html),
            "<!--[if !IE]><!--><p>  modern  <!-- note --></p><!--<![endif]--><p>a</p>"
        );
    }

    #[test]
    fn keeps_a_comment_whose_removal_would_create_a_reference_or_a_tag() {
        let html = "<p>&amp<!-- a b -->;</p><p>x <<!-- a b -->b>y</p>";

        assert_eq!(run(Optimizations::REMOVE_COMMENTS, html), html);
    }

    #[test]
    fn elides_default_values_and_boolean_values() {
        let html = "<form method=\"GET\"><input type=\"text\" disabled=\"disabled\" required=\"\"><select multiple=multiple><option selected=\"selected\">a</option></select></form><script type=\"text/javascript\" src=\"a.js\"></script><style type=\"text/css\"></style><details open=\"open\"></details><div hidden=\"until-found\"></div><my-widget disabled=\"disabled\"></my-widget>";

        assert_eq!(
            run(Optimizations::ELIDE_ATTRIBUTES, html),
            "<form><input type=\"text\" disabled required><select multiple><option selected>a</option></select></form><script src=\"a.js\"></script><style></style><details open></details><div hidden=\"until-found\"></div><my-widget disabled=\"disabled\"></my-widget>"
        );
    }

    #[test]
    fn keeps_script_types_that_are_not_javascript() {
        let html = "<script type=\" \">{}</script><script type=\"text/javascript\" language=\"vbscript\"></script><script type=\"module\"></script>";

        assert_eq!(run(Optimizations::ELIDE_ATTRIBUTES, html), html);
    }

    #[test]
    fn removes_quotes_only_where_the_value_stays_the_same() {
        let html = "<a href=\"/a?b=1&amp;c=2\" class=\"x y\" title='say \"hi\"' data-x=\"a=b\" id=\"main\">x</a><img src=\"a/b.png\" alt=\"\" />";

        assert_eq!(
            run(Optimizations::REMOVE_QUOTES, html),
            "<a href=\"/a?b=1&amp;c=2\" class=\"x y\" title='say \"hi\"' data-x=\"a=b\" id=main>x</a><img src=a/b.png alt/>"
        );
    }

    #[test]
    fn leaves_tags_untouched_when_nothing_changes_them() {
        let html = "<DIV   Class=\"a\"  >x</DIV>";

        assert_eq!(run(Optimizations::ELIDE_ATTRIBUTES, html), html);
    }

    #[test]
    fn trims_https_from_urls_only_on_https_pages() {
        let html = "<a href=\"https://example.org/x\">x</a><img src=\"HTTPS://cdn.example.org/a.png\"><a href=\"http://example.org\">y</a><link rel=\"canonical\" href=\"https://example.com/\"><link rel=\"stylesheet\" href=\"https://cdn.example.org/a.css\"><meta property=\"og:image\" content=\"https://example.com/a.png\">";

        assert_eq!(
            run_on(HTTPS, Optimizations::TRIM_URLS, html),
            "<a href=\"//example.org/x\">x</a><img src=\"//cdn.example.org/a.png\"><a href=\"http://example.org\">y</a><link rel=\"canonical\" href=\"https://example.com/\"><link rel=\"stylesheet\" href=\"//cdn.example.org/a.css\"><meta property=\"og:image\" content=\"https://example.com/a.png\">"
        );
        assert_eq!(run_on(HTTP, Optimizations::TRIM_URLS, html), html);
    }

    #[test]
    fn defers_external_classic_scripts() {
        let html = "<script src=\"a.js\"></script><script>inline()</script><script src=\"b.js\" async></script><script src=\"c.js\" data-pagespeed-no-defer></script><script type=\"module\" src=\"d.js\"></script><script type=\"application/json\" src=\"e.json\"></script><script type=\"text/javascript\" src=\"f.js\"></script>";

        assert_eq!(
            run(Optimizations::DEFER_JAVASCRIPT, html),
            "<script src=\"a.js\" defer></script><script>inline()</script><script src=\"b.js\" async></script><script src=\"c.js\" data-pagespeed-no-defer></script><script type=\"module\" src=\"d.js\"></script><script type=\"application/json\" src=\"e.json\"></script><script type=\"text/javascript\" src=\"f.js\" defer></script>"
        );
    }

    #[test]
    fn prefetches_dns_for_other_hosts_at_the_top_of_the_head() {
        let html = "<html><head><title>x</title><link rel=\"preconnect\" href=\"https://fonts.example.net\"><script src=\"https://cdn.example.org/a.js\"></script></head><body><img src=\"//img.example.org/a.png\"><a href=\"https://example.com/self\">me</a><a href=\"https://CDN.example.org/b\">again</a><a href=\"https://fonts.example.net/x\">font</a><a href=\"mailto:a@b.c\">mail</a><a href=\"https://user@evil.example\">x</a></body></html>";

        assert_eq!(
            run(Optimizations::INSERT_DNS_PREFETCH, html),
            html.replacen(
                "<head>",
                "<head><link rel=dns-prefetch href=//cdn.example.org><link rel=dns-prefetch href=//img.example.org>",
                1
            )
        );
    }

    #[test]
    fn prefetches_at_most_ten_hosts() {
        let images: String = (0..15)
            .map(|n| format!("<img src=\"https://h{n}.example.org/a.png\">"))
            .collect();
        let html = format!("<head></head><body>{images}</body>");

        let optimized = run(Optimizations::INSERT_DNS_PREFETCH, &html);

        assert_eq!(optimized.matches("dns-prefetch").count(), 10);
        assert!(optimized.contains("href=//h9.example.org>"));
        assert!(!optimized.contains("href=//h10.example.org>"));
    }

    #[test]
    fn copies_text_and_bytes_it_does_not_understand() {
        let html =
            "<p>café &nbsp; \u{a0}日本 <x-y z=1>ok</x-y></p><p>a < b</p><a href=\"unterminated";

        assert_eq!(
            run(Optimizations::COLLAPSE_WHITESPACE, html),
            "<p>café &nbsp; \u{a0}日本 <x-y z=1>ok</x-y></p><p>a < b</p><a href=\"unterminated"
        );
    }

    #[test]
    fn invalid_utf8_is_copied_as_it_is() {
        let html = b"<p>\xff\xfe  x</p>";

        assert_eq!(
            optimize(html, Optimizations::COLLAPSE_WHITESPACE, HTTP).unwrap(),
            b"<p>\xff\xfe x</p>"
        );
    }
}
