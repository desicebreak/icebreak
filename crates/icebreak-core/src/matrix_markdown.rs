//! A Matrix message's body as [`RichText`]. Matrix writes CommonMark, so
//! this reads the body with pulldown-cmark and keeps what a chat shows:
//! emphasis, strikethrough, code, links, headings, lists, quotes and task
//! lists. A soft break is a break, as Matrix clients draw it, and the text
//! borrows the body wherever pulldown-cmark's does.
//!
//! A message sent as formatted HTML is drawn from its plain body, as before;
//! this reads the Markdown the sender typed.

use std::borrow::Cow;

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::{
    links,
    rich::{self, Block, Inline, Item, Kind, Link, Marker, RichText, Style},
};

/// A body as plain text with its web addresses linked.
pub fn plain(body: &str) -> RichText<'_> {
    let mut reader = Reader::new(false);
    reader.words(body);
    reader.flush();
    reader.out
}

/// `body` read as CommonMark. `extras` turns on task lists, which Matrix
/// clients draw as boxes.
pub fn parse(body: &str, extras: bool) -> RichText<'_> {
    let mut options = Options::ENABLE_STRIKETHROUGH;
    if extras {
        options |= Options::ENABLE_TASKLISTS;
    }
    let mut reader = Reader::new(extras);
    for (event, range) in Parser::new_ext(body, options).into_offset_iter() {
        reader.at = range.start as u32;
        let source = &body[range];
        match event {
            Event::Start(tag) => reader.start(tag, source),
            Event::End(tag) => reader.end(tag),
            Event::Text(text) => {
                if let Some(code) = reader.code.as_mut() {
                    code.push_str(&text);
                } else {
                    reader.text(borrowed(source, &text));
                }
            }
            Event::Code(code) => {
                let inside = source.find(&*code).map_or_else(
                    || source.trim_matches('`'),
                    |at| &source[at..at + code.len()],
                );
                reader.push(Item::Code(inside));
            }
            Event::SoftBreak | Event::HardBreak => reader.push(Item::Break),
            Event::Html(_) | Event::InlineHtml(_) => reader.text(source),
            Event::Rule => {
                reader.flush();
                reader.push(Item::Text("───"));
                reader.flush();
            }
            Event::TaskListMarker(done) => {
                reader.task = Some(done);
                reader.out.extras = true;
            }
            _ => {}
        }
    }
    reader.flush();
    reader.out
}

/// The part of `source` that is `text`, when pulldown-cmark took it from
/// there; `source` as typed when it changed it, as an entity does.
fn borrowed<'a>(source: &'a str, text: &str) -> &'a str {
    match source.strip_suffix(text) {
        Some(_) => &source[source.len() - text.len()..],
        None => source,
    }
}

struct Reader<'a> {
    extras: bool,
    out: RichText<'a>,
    inlines: Vec<Inline<'a>>,
    kind: Kind<'a>,
    task: Option<bool>,
    quotes: u32,
    lists: Vec<Option<u64>>,
    styles: Vec<Style>,
    /// The open link, by its place in `out.links`, and where its text starts.
    link: Option<(u32, usize)>,
    /// The text of the code block being read.
    code: Option<String>,
    lang: Option<&'a str>,
    /// Where the event being read starts in the body.
    at: u32,
    /// Where the code block being read starts.
    code_at: u32,
}

impl<'a> Reader<'a> {
    fn new(extras: bool) -> Self {
        Self {
            extras,
            out: RichText::default(),
            inlines: Vec::new(),
            kind: Kind::Paragraph,
            task: None,
            quotes: 0,
            lists: Vec::new(),
            styles: vec![Style::default()],
            link: None,
            code: None,
            lang: None,
            at: 0,
            code_at: 0,
        }
    }

    fn style(&self) -> Style {
        self.styles.last().copied().unwrap_or_default()
    }

    fn push(&mut self, item: Item<'a>) {
        self.inlines.push(Inline {
            item,
            style: self.style(),
            link: self.link.map(|(index, _)| index),
        });
    }

    /// Text in the open style, with its formulas between `$$` set apart when
    /// extras are on.
    fn text(&mut self, text: &'a str) {
        if !self.extras || self.link.is_some() || !text.contains("$$") {
            return self.words(text);
        }
        let (mut from, mut at) = (0, 0);
        while let Some(found) = text[at..].find("$$") {
            at += found;
            if let Some((tex, after)) = rich::formula(text, at) {
                if from < at {
                    self.words(&text[from..at]);
                }
                self.push(Item::Math(&text[tex]));
                self.out.extras = true;
                (from, at) = (after, after);
            } else {
                at += 2;
            }
        }
        if from < text.len() {
            self.words(&text[from..]);
        }
    }

    /// Text in the open style, with the addresses in it linked when it isn't
    /// in a link already.
    fn words(&mut self, text: &'a str) {
        if self.link.is_some() {
            return self.push(Item::Text(text));
        }
        let mut from = 0;
        for address in links::addresses(text) {
            if address.start > from {
                self.push(Item::Text(&text[from..address.start]));
            }
            let dest = &text[address.clone()];
            self.out.links.push(Link::new(dest));
            self.inlines.push(Inline {
                item: Item::Text(dest),
                style: self.style(),
                link: Some(self.out.links.len() as u32 - 1),
            });
            from = address.end;
        }
        if from < text.len() {
            self.push(Item::Text(&text[from..]));
        }
    }

    fn flush(&mut self) {
        if self.inlines.is_empty() && !matches!(self.kind, Kind::Item { .. }) {
            self.kind = Kind::Paragraph;
            return;
        }
        let kind = std::mem::replace(&mut self.kind, Kind::Paragraph);
        let kind = match kind {
            Kind::Item { depth, marker, .. } => Kind::Item {
                depth,
                marker,
                task: self.task.take(),
            },
            other => other,
        };
        self.out.blocks.push(Block {
            kind,
            quoted: self.quotes > 0,
            inlines: std::mem::take(&mut self.inlines),
        });
    }

    fn start(&mut self, tag: Tag<'_>, source: &'a str) {
        match tag {
            Tag::Paragraph => self.flush(),
            Tag::Heading { level, .. } => {
                self.flush();
                self.kind = Kind::Heading(match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                });
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.quotes += 1;
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.lang = match &kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .and_then(|lang| source.find(lang).map(|at| &source[at..at + lang.len()])),
                    CodeBlockKind::Indented => None,
                };
                // Past the fence's line, where the code starts.
                let skip = match &kind {
                    CodeBlockKind::Fenced(_) => source.find('\n').map_or(0, |line| line + 1),
                    CodeBlockKind::Indented => 0,
                };
                self.code_at = self.at + skip as u32;
                self.code = Some(String::new());
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush();
                let marker = match self.lists.last_mut() {
                    Some(Some(number)) => {
                        let marker = Marker::Number(*number);
                        *number += 1;
                        marker
                    }
                    _ => Marker::Bullet,
                };
                self.kind = Kind::Item {
                    depth: self.lists.len().saturating_sub(1).min(255) as u8,
                    marker,
                    task: None,
                };
            }
            Tag::Emphasis => self.styles.push(self.style().with(Style::ITALIC)),
            Tag::Strong => self.styles.push(self.style().with(Style::BOLD)),
            Tag::Strikethrough => self.styles.push(self.style().with(Style::STRIKE)),
            Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. } => {
                // The address as typed, so it borrows the body; one the
                // reader made, such as a decoded entity, is no link.
                let dest = source
                    .find(&*dest_url)
                    .map(|at| &source[at..at + dest_url.len()]);
                if let (Some(dest), None) = (dest, self.link) {
                    self.out.links.push(Link::new(dest));
                    self.link = Some((self.out.links.len() as u32 - 1, self.inlines.len()));
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item => self.flush(),
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quotes = self.quotes.saturating_sub(1);
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::CodeBlock => {
                let mut text = self.code.take().unwrap_or_default();
                if text.ends_with('\n') {
                    text.pop();
                }
                self.out.blocks.push(Block {
                    kind: Kind::Code {
                        lang: self.lang.take(),
                        text: Cow::Owned(text),
                        at: self.code_at,
                    },
                    quoted: self.quotes > 0,
                    inlines: Vec::new(),
                });
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                if self.styles.len() > 1 {
                    self.styles.pop();
                }
            }
            TagEnd::Link | TagEnd::Image => {
                if let Some((index, from)) = self.link.take() {
                    let shown: String = self.inlines[from..]
                        .iter()
                        .filter_map(|inline| match inline.item {
                            Item::Text(text) | Item::Code(text) => Some(text),
                            _ => None,
                        })
                        .collect();
                    self.out.links[index as usize].show(&shown);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(rich: &RichText<'_>) -> String {
        rich.blocks
            .iter()
            .map(|block| {
                let mut line = String::new();
                for inline in &block.inlines {
                    match inline.item {
                        Item::Text(text) | Item::Code(text) => line.push_str(text),
                        Item::Break => line.push('\n'),
                        _ => {}
                    }
                }
                line
            })
            .collect::<Vec<_>>()
            .join("|")
    }

    #[test]
    fn commonmark_reads_as_blocks_of_styled_text() {
        let rich = parse(
            "# Hi\n\nsome **bold** and `code`\n\n- one\n- two\n\n> quoted",
            true,
        );
        assert_eq!(words(&rich), "Hi|some bold and code|one|two|quoted");
        assert!(matches!(rich.blocks[0].kind, Kind::Heading(1)));
        assert!(rich.blocks[1].inlines.iter().any(|i| i.style.bold()));
        assert!(matches!(
            rich.blocks[2].kind,
            Kind::Item {
                depth: 0,
                marker: Marker::Bullet,
                ..
            }
        ));
        assert!(rich.blocks[4].quoted);
    }

    #[test]
    fn numbers_and_task_lists_follow_the_list() {
        let rich = parse("3. a\n4. b\n\n- [x] done\n- [ ] todo", true);
        assert!(matches!(
            rich.blocks[1].kind,
            Kind::Item {
                marker: Marker::Number(4),
                ..
            }
        ));
        assert!(matches!(
            rich.blocks[2].kind,
            Kind::Item {
                task: Some(true),
                ..
            }
        ));
        assert!(rich.extras);
        assert!(!parse("- [x] done", false).extras);
    }

    #[test]
    fn code_blocks_keep_their_text_and_language() {
        let rich = parse("```rust\nfn main() {}\n```", false);
        match &rich.blocks[0].kind {
            Kind::Code { lang, text, .. } => {
                assert_eq!(*lang, Some("rust"));
                assert_eq!(text, "fn main() {}");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn links_borrow_their_address_and_ask_when_the_text_is_another() {
        let rich = parse("[site](https://example.org) https://example.com/a.", false);
        assert_eq!(rich.links.len(), 2);
        assert_eq!(rich.links[0].dest, "https://example.org");
        assert!(rich.links[0].masked);
        assert_eq!(rich.links[1].dest, "https://example.com/a");
        assert!(!rich.links[1].masked);
    }

    #[test]
    fn plain_text_links_its_addresses_and_keeps_its_breaks() {
        let rich = plain("see https://example.org\nok");
        assert_eq!(words(&rich), "see https://example.org\nok");
        assert_eq!(rich.links.len(), 1);
    }

    #[test]
    fn a_soft_break_is_a_break() {
        assert_eq!(words(&parse("a\nb", false)), "a\nb");
    }
}
