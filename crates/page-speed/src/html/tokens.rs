use std::ops::Range;

use html5gum::emitters::callback::{CallbackEmitter, CallbackEvent};
use html5gum::{Span, State, Tokenizer};

use super::elements::is_foreign;

/// Text has no token of its own: html5gum reports wrong positions for text after a state switch,
/// so text is whatever lies between two pieces of markup.
#[derive(Debug)]
pub(super) struct Markup {
    pub(super) span: Range<usize>,
    pub(super) kind: Kind,
}

#[derive(Debug)]
pub(super) enum Kind {
    StartTag(StartTag),
    EndTag { name: Vec<u8> },
    Comment { text: Vec<u8> },
    Doctype,
    ProcessingInstruction,
}

#[derive(Debug)]
pub(super) struct StartTag {
    pub(super) name: Vec<u8>,
    pub(super) attributes: Vec<Attribute>,
    pub(super) self_closing: bool,
}

impl StartTag {
    pub(super) fn attribute(&self, name: &[u8]) -> Option<&Attribute> {
        self.attributes
            .iter()
            .find(|attribute| attribute.name == name)
    }

    pub(super) fn decoded_value(&self, name: &[u8]) -> Option<&[u8]> {
        self.attribute(name).map(Attribute::decoded_value)
    }
}

#[derive(Debug)]
pub(super) struct Attribute {
    pub(super) name: Vec<u8>,
    pub(super) raw_name: Range<usize>,
    pub(super) value: Option<Value>,
}

impl Attribute {
    pub(super) fn decoded_value(&self) -> &[u8] {
        self.value
            .as_ref()
            .map_or(&[], |value| value.decoded.as_slice())
    }
}

#[derive(Debug)]
pub(super) struct Value {
    pub(super) decoded: Vec<u8>,
    pub(super) raw: Range<usize>,
    pub(super) quote: Option<u8>,
}

enum Event {
    OpenStartTag {
        name: Vec<u8>,
        start: usize,
    },
    AttributeName {
        name: Vec<u8>,
        span: Range<usize>,
    },
    AttributeValue {
        decoded: Vec<u8>,
        span: Range<usize>,
    },
    CloseStartTag {
        self_closing: bool,
        end: usize,
    },
    EndTag {
        name: Vec<u8>,
        span: Range<usize>,
    },
    Comment {
        text: Vec<u8>,
        span: Range<usize>,
    },
    Doctype {
        span: Range<usize>,
    },
    ProcessingInstruction {
        span: Range<usize>,
    },
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "html5gum's callback signature"
)]
fn event(event: CallbackEvent<'_>, span: Span<usize>) -> Option<Event> {
    let range = span.start..span.end;
    Some(match event {
        CallbackEvent::OpenStartTag { name } => Event::OpenStartTag {
            name: name.to_vec(),
            start: span.start,
        },
        CallbackEvent::AttributeName { name } => Event::AttributeName {
            name: name.to_vec(),
            span: range,
        },
        CallbackEvent::AttributeValue { value } => Event::AttributeValue {
            decoded: value.to_vec(),
            span: range,
        },
        CallbackEvent::CloseStartTag { self_closing } => Event::CloseStartTag {
            self_closing,
            end: span.end,
        },
        CallbackEvent::EndTag { name } => Event::EndTag {
            name: name.to_vec(),
            span: range,
        },
        CallbackEvent::Comment { value } => Event::Comment {
            text: value.to_vec(),
            span: range,
        },
        CallbackEvent::Doctype { .. } => Event::Doctype { span: range },
        CallbackEvent::ProcessingInstruction { .. } => Event::ProcessingInstruction { span: range },
        CallbackEvent::String { .. } | CallbackEvent::Error(_) => return None,
    })
}

/// Finding duplicate attributes takes time that grows with the square of their number, so a page
/// with a tag that has more is sent unoptimized.
const MAX_ATTRIBUTES: usize = 100;

pub(super) fn tokenize(html: &[u8]) -> Option<Vec<Markup>> {
    let mut tokenizer = Tokenizer::new_with_emitter(html, CallbackEmitter::new(event));
    let mut markup = Vec::new();
    let mut open: Option<(usize, StartTag)> = None;
    let mut keeping_value = false;
    let mut foreign_depth = 0_usize;

    while let Some(Ok(event)) = tokenizer.next() {
        match event {
            Event::OpenStartTag { name, start } => {
                let tag = StartTag {
                    name,
                    attributes: Vec::new(),
                    self_closing: false,
                };
                open = Some((start, tag));
            }
            Event::AttributeName { name, span } => {
                let Some((_, tag)) = open.as_mut() else {
                    continue;
                };
                if tag.attributes.len() == MAX_ATTRIBUTES {
                    return None;
                }
                keeping_value = tag.attribute(&name).is_none();
                if keeping_value {
                    tag.attributes.push(Attribute {
                        name,
                        raw_name: span,
                        value: None,
                    });
                }
            }
            Event::AttributeValue { decoded, span } => {
                let Some((_, tag)) = open.as_mut() else {
                    continue;
                };
                let Some(attribute) = tag.attributes.last_mut().filter(|_| keeping_value) else {
                    continue;
                };
                let quote = span
                    .start
                    .checked_sub(1)
                    .and_then(|before| html.get(before))
                    .copied()
                    .filter(|byte| matches!(byte, b'"' | b'\''));
                attribute.value = Some(Value {
                    decoded,
                    raw: span,
                    quote,
                });
            }
            Event::CloseStartTag { self_closing, end } => {
                let Some((start, mut tag)) = open.take() else {
                    continue;
                };
                tag.self_closing = self_closing;
                if is_foreign(&tag.name) && !self_closing {
                    foreign_depth += 1;
                } else if foreign_depth == 0
                    && let Some(state) = text_state(&tag.name)
                {
                    tokenizer.set_state(state);
                }
                markup.push(Markup {
                    span: start..end,
                    kind: Kind::StartTag(tag),
                });
            }
            Event::EndTag { name, span } => {
                if is_foreign(&name) {
                    foreign_depth = foreign_depth.saturating_sub(1);
                }
                markup.push(Markup {
                    span,
                    kind: Kind::EndTag { name },
                });
            }
            Event::Comment { text, span } => markup.push(Markup {
                span,
                kind: Kind::Comment { text },
            }),
            Event::Doctype { span } => markup.push(Markup {
                span,
                kind: Kind::Doctype,
            }),
            Event::ProcessingInstruction { span } => markup.push(Markup {
                span,
                kind: Kind::ProcessingInstruction,
            }),
        }
    }

    fits(&markup, html.len()).then_some(markup)
}

/// The HTML parser's tree builder switches the tokenizer into these states; html5gum has no tree
/// builder, so it has to be told.
fn text_state(name: &[u8]) -> Option<State> {
    match name {
        b"title" | b"textarea" => Some(State::RcData),
        b"script" => Some(State::ScriptData),
        b"style" | b"xmp" | b"iframe" | b"noembed" | b"noframes" | b"noscript" => {
            Some(State::RawText)
        }
        b"plaintext" => Some(State::PlainText),
        _ => None,
    }
}

fn fits(markup: &[Markup], length: usize) -> bool {
    let mut end = 0;
    markup.iter().all(|item| {
        let in_order =
            end <= item.span.start && item.span.start < item.span.end && item.span.end <= length;
        let attributes_inside = match &item.kind {
            Kind::StartTag(tag) => tag.attributes.iter().all(|attribute| {
                let ranges = [
                    Some(&attribute.raw_name),
                    attribute.value.as_ref().map(|value| &value.raw),
                ];
                ranges.into_iter().flatten().all(|range| {
                    item.span.start < range.start
                        && range.start <= range.end
                        && range.end < item.span.end
                })
            }),
            _ => true,
        };
        end = item.span.end;
        in_order && attributes_inside
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slices<'a>(html: &'a str, markup: &[Markup]) -> Vec<&'a str> {
        markup.iter().map(|item| &html[item.span.clone()]).collect()
    }

    #[test]
    fn spans_cover_each_piece_of_markup_exactly() {
        let html = "<!DOCTYPE html><p class=\"a\">x &amp; y</p ><!-- c --><?php ?><br/>";
        let markup = tokenize(html.as_bytes()).unwrap();

        assert_eq!(
            slices(html, &markup),
            [
                "<!DOCTYPE html>",
                "<p class=\"a\">",
                "</p >",
                "<!-- c -->",
                "<?php ?>",
                "<br/>"
            ]
        );
    }

    #[test]
    fn attributes_keep_their_raw_value_and_quote() {
        let html = "<p a=\"1&amp;2\" b='x' c=y d E=\"\" a=dup>";
        let markup = tokenize(html.as_bytes()).unwrap();
        let Kind::StartTag(tag) = &markup[0].kind else {
            panic!()
        };

        let attributes: Vec<_> = tag
            .attributes
            .iter()
            .map(|attribute| {
                (
                    &html[attribute.raw_name.clone()],
                    attribute.value.as_ref().map(|value| {
                        (
                            &html[value.raw.clone()],
                            value.decoded.as_slice(),
                            value.quote,
                        )
                    }),
                )
            })
            .collect();
        assert_eq!(
            attributes,
            [
                ("a", Some(("1&amp;2", b"1&2".as_slice(), Some(b'"')))),
                ("b", Some(("x", b"x".as_slice(), Some(b'\'')))),
                ("c", Some(("y", b"y".as_slice(), None))),
                ("d", None),
                ("E", None),
            ]
        );
        assert_eq!(tag.attributes[4].name, b"e");
    }

    #[test]
    fn script_and_textarea_contents_are_text_not_markup() {
        let html = "<script>if (a<b) { x('</p>') }</script><textarea><b>&lt;</b></textarea><b>";
        let markup = tokenize(html.as_bytes()).unwrap();

        assert_eq!(
            slices(html, &markup),
            ["<script>", "</script>", "<textarea>", "</textarea>", "<b>"]
        );
    }

    #[test]
    fn spans_count_bytes_of_multibyte_text() {
        let html = "<p title=\"ñandú\">café — 日本</p><i>";
        let markup = tokenize(html.as_bytes()).unwrap();

        assert_eq!(
            slices(html, &markup),
            ["<p title=\"ñandú\">", "</p>", "<i>"]
        );
    }

    #[test]
    fn a_tag_with_too_many_attributes_is_not_tokenized() {
        let attributes: String = (0..=MAX_ATTRIBUTES).map(|n| format!(" a{n}")).collect();

        assert!(tokenize(format!("<p{attributes}>").as_bytes()).is_none());
        let one_fewer = attributes.strip_prefix(" a0").unwrap();
        assert!(tokenize(format!("<p{one_fewer}>").as_bytes()).is_some());
    }

    #[test]
    fn a_tag_cut_off_by_the_end_of_the_document_is_left_as_text() {
        let html = "<p>x</p><a href=\"y";
        let markup = tokenize(html.as_bytes()).unwrap();

        assert_eq!(slices(html, &markup), ["<p>", "</p>"]);
    }
}
