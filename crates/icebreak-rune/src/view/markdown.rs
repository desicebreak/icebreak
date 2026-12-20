//! Discord's block and inline grammar lives in the core. Only the visible
//! rows build Rune spans, and unchanged bodies reuse the mounted subtree.

use icebreak_core::{
    application::Action,
    blocks::{self, Block, Kind},
    chat::{ChatMessage, CustomEmoji},
    inline, links, mention, spoiler,
};
use rune::{Color, El, Link, Span, TextHelp, TextStyle, col, el, memo, rich, row};

use crate::{
    look::{Look, rgb},
    pictures,
    view::code::{self, fence},
    window::Window,
};

const LINK: u32 = 0x70b5ff;

pub fn view(w: &Window, message: &ChatMessage, ink: Color) -> El {
    let build = || {
        if !message.emoji.is_empty()
            && let Some(el) = render_with_emoji(w, message, ink)
        {
            return el;
        }
        if !message.formatted {
            let words = match links::plain_with_links(&message.body) {
                Some(linked) => Line::parse(&linked, &w.look, ink).element(),
                None => rune::text(message.body.as_str()),
            };
            return words
                .font(w.look.size.body())
                .color(ink)
                .wrap()
                .w_full()
                .selectable(true);
        }
        render(
            w,
            &Source {
                body: &message.body,
                item: &message.item,
                mentions: &message.mentions,
                spoilers: message.spoilers,
            },
            ink,
        )
    };
    // Mention targets, colours, and loaded emoji bitmaps may change without an edit.
    if !message.mentions.is_empty() || !message.emoji.is_empty() {
        return build();
    }
    memo(
        message.item.as_str(),
        (
            &message.body,
            message.deleted,
            message.formatted,
            message.spoilers,
            w.client.state().selection_version,
            w.revealed.len(),
            w.look.size,
            code::stamp(w, &message.body),
        ),
        build,
    )
}

enum Piece<'a> {
    Text(&'a str),
    Emoji(&'a CustomEmoji),
}

fn split_emoji<'a>(body: &'a str, emojis: &'a [CustomEmoji]) -> Option<Vec<Piece<'a>>> {
    let mut pieces = Vec::new();
    let mut pos = 0;
    let mut found = false;
    while pos < body.len() {
        let rest = &body[pos..];
        let next = emojis
            .iter()
            .filter(|e| !e.text.is_empty())
            .filter_map(|e| rest.find(&e.text).map(|at| (at, e)))
            .min_by_key(|(at, e)| (*at, std::cmp::Reverse(e.text.len())));
        match next {
            Some((at, emoji)) => {
                found = true;
                if at > 0 {
                    pieces.push(Piece::Text(&rest[..at]));
                }
                pieces.push(Piece::Emoji(emoji));
                pos += at + emoji.text.len();
            }
            None => {
                pieces.push(Piece::Text(rest));
                break;
            }
        }
    }
    found.then_some(pieces)
}

fn render_with_emoji(w: &Window, message: &ChatMessage, ink: Color) -> Option<El> {
    let pieces = split_emoji(&message.body, &message.emoji)?;
    let emoji_only = pieces.iter().all(|p| {
        matches!(p, Piece::Emoji(_)) || matches!(p, Piece::Text(t) if t.trim().is_empty())
    });
    let side = if emoji_only { 48.0 } else { 20.0 };
    let mut line = row()
        .key(format!("emoji-body/{}", message.item))
        .w_full()
        .wrap()
        .items_center()
        .gap(if emoji_only { 4.0 } else { 2.0 });
    for (idx, piece) in pieces.into_iter().enumerate() {
        match piece {
            Piece::Text(words) => {
                let shown = if emoji_only { words.trim() } else { words };
                if !shown.is_empty() {
                    line = line.child(
                        rune::text(shown.to_owned())
                            .font(w.look.size.body())
                            .color(ink)
                            .selectable(true),
                    );
                }
            }
            Piece::Emoji(emoji) => {
                let pic = w
                    .client
                    .state()
                    .pictures
                    .get(emoji.picture.as_str())
                    .and_then(|p| pictures::image_as(p, pictures::Kind::Emoji))
                    .map(|img| img.size(side, side));
                let node = match pic {
                    Some(img) => el()
                        .key(format!("inline-emoji/{}/{idx}", message.item))
                        .size(side, side)
                        .label(emoji.text.as_str())
                        .child(img),
                    None => rune::text(emoji.text.clone())
                        .key(format!("inline-emoji/{}/{idx}", message.item))
                        .font(w.look.size.body())
                        .color(w.look.muted),
                };
                line = line.child(node);
            }
        }
    }
    Some(line)
}

struct Source<'a> {
    body: &'a str,
    item: &'a str,
    mentions: &'a [mention::Mentioned],
    spoilers: bool,
}

pub fn field(w: &Window, key: String, value: &str) -> El {
    memo(
        key.as_str(),
        (
            value,
            w.client.state().selection_version,
            w.revealed.len(),
            code::stamp(w, value),
        ),
        || {
            render(
                w,
                &Source {
                    body: value,
                    item: &key,
                    mentions: &[],
                    spoilers: true,
                },
                w.look.text,
            )
        },
    )
}

fn render(w: &Window, source: &Source<'_>, ink: Color) -> El {
    let mut spoilers = 0;
    if let Some(blocks) = blocks::split(source.body) {
        let mut body = col().w_full().gap(4.0);
        for block in blocks {
            body = body.child(part(w, source, ink, &block, &mut spoilers));
        }
        body
    } else {
        let block = Block {
            kind: Kind::Text,
            quoted: false,
            runs: std::iter::once(0..source.body.len()).collect(),
        };
        part(w, source, ink, &block, &mut spoilers)
    }
}

fn part(w: &Window, message: &Source<'_>, ink: Color, block: &Block, spoilers: &mut usize) -> El {
    let look = &w.look;
    let typed = block.text(message.body);
    let content = if block.kind == Kind::Code {
        let at = block.runs.first().map_or(0, |run| run.start);
        let lang = fence::language(message.body, block);
        code::block(w, message.item, at, ink, lang, &typed)
    } else if block.kind == Kind::Text
        && let Some(pieces) = code::math_pieces(w, &typed)
    {
        let mut stack = col().w_full().gap(4.0);
        for piece in pieces {
            stack = stack.child(match piece {
                code::Piece::Text(words) => words_part(w, message, ink, block, words, spoilers),
                code::Piece::Math(tex) => code::formula(w, ink, tex),
            });
        }
        stack
    } else {
        words_part(w, message, ink, block, &typed, spoilers)
    };
    if block.quoted {
        row()
            .w_full()
            .gap(10.0)
            .child(el().w(3.0).self_stretch().fill(look.faint).radius(1.5))
            .child(content.shrink().min_w(0.0))
    } else {
        content
    }
}

/// The inline text `typed` of a block: its styles, mentions and links.
fn words_part(
    w: &Window,
    message: &Source<'_>,
    ink: Color,
    block: &Block,
    typed: &str,
    spoilers: &mut usize,
) -> El {
    let look = &w.look;
    let content = {
        let marked = inline::prepare(
            block,
            typed,
            message.mentions,
            LINK,
            if message.spoilers {
                inline::Spoilers::Placeholder(message.item)
            } else {
                inline::Spoilers::Literal
            },
            spoilers,
            |i| w.revealed.contains(&spoiler::link(message.item, i)),
        );
        let (font, color) = match block.kind {
            Kind::Heading(level) => (
                look.size.scaled(TextStyle::new(
                    match level {
                        1 => 24.0,
                        2 => 20.0,
                        _ => 17.0,
                    },
                    700.0,
                )),
                ink,
            ),
            Kind::Subtext => (look.size.small(), look.muted),
            _ => (look.size.body(), ink),
        };
        Line::parse(&marked, look, color)
            .element()
            .font(font)
            .color(color)
    };
    content.selectable(true).wrap().w_full()
}

#[derive(Default)]
struct Line {
    text: String,
    spans: Vec<Span>,
    strikes: Vec<(usize, usize, Option<Color>)>,
    links: Vec<Link>,
    /// The host a web link leads to, over the link.
    helps: Vec<TextHelp>,
}

impl Line {
    fn parse(marked: &str, look: &Look, ink: Color) -> Self {
        let mut line = Self::default();
        inline::parse(marked, &mut line, |line, run| {
            let start = line.text.len();
            let hidden = run.link.is_some_and(|id| spoiler::target(id).is_some());
            line.text
                .push_str(if hidden { spoiler::HIDDEN } else { run.text });
            let end = line.text.len();
            let mut span = Span::new(start, end);
            span.italic = run.italic;
            span.weight = run.bold.then_some(700.0);
            span.underline = run.underline.then_some(ink);
            span.color = run.color.map(rgb);
            if run.code {
                span = span.mono().bg(look.rail, 2.0);
            }
            if run.strike {
                line.strikes.push((start, end, Some(ink)));
            }
            if let Some(id) = run.link {
                let target = mention::target(id);
                let web = links::openable(id) || links::masked(id).is_some();
                if hidden {
                    span = span.bg(look.raised, 2.0).color(look.secondary);
                } else if target.is_some() {
                    span = span.bg(look.accent.alpha(0.22), 2.0).bold();
                } else if web {
                    span = span.color(rgb(LINK)).underline(rgb(LINK));
                }
                if web && !hidden {
                    line.helps.extend(super::link_tip::help(start..end, id));
                }
                if hidden
                    || matches!(
                        target,
                        Some(mention::Target::Channel(_) | mention::Target::User(_))
                    )
                    || web
                {
                    line.links.push(Link::new(start..end, id));
                }
            }
            if span != Span::new(start, end) {
                line.spans.push(span);
            }
        });
        line
    }

    fn element(self) -> El {
        let mut words = rich(self.text, self.spans);
        if !self.strikes.is_empty() {
            words = words.strikes(self.strikes);
        }
        if self.links.is_empty() {
            return words;
        }
        if !self.helps.is_empty() {
            words = words.text_helps(self.helps);
        }
        for link in self.links {
            words = words.link(link);
        }
        words.on_link(|w: &mut Window, id, _| follow(w, id))
    }
}

pub(super) fn follow(w: &mut Window, id: &str) {
    if spoiler::target(id).is_some() {
        w.revealed.insert(id.to_owned());
    } else if let Some(target) = mention::target(id) {
        match target {
            mention::Target::Channel(room)
                if w.client
                    .state()
                    .rooms
                    .iter()
                    .any(|r| r.id == room && !r.locked) =>
            {
                w.dispatch(Action::SelectRoom(room));
            }
            mention::Target::User(user) => w.dispatch(Action::ShowProfile { user, large: false }),
            _ => {}
        }
    } else if let Some(action) = crate::links::discord_action(w.client.state(), id) {
        w.dispatch(action);
    } else if links::masked(id).is_some() || links::openable(id) {
        // Kept as the link says it, so the question can warn about its text.
        w.leaving = Some(id.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_styles_are_utf8_byte_ranges_and_code_stays_literal() {
        let look = Look::default();
        let line = Line::parse("👋 **hi** _é_ __u__ ~~x~~ `**y**`", &look, look.text);
        assert_eq!(line.text, "👋 hi é u x **y**");
        let slice = |span: &Span| &line.text[span.start as usize..span.end as usize];
        assert!(
            line.spans
                .iter()
                .any(|s| s.weight.is_some() && slice(s) == "hi")
        );
        assert!(line.spans.iter().any(|s| s.italic && slice(s) == "é"));
        assert!(
            line.spans
                .iter()
                .any(|s| s.underline.is_some() && slice(s) == "u")
        );
        assert!(line.spans.iter().any(|s| s.mono && slice(s) == "**y**"));
        let (start, end, _) = line.strikes[0];
        assert_eq!(&line.text[start..end], "x");
    }

    #[test]
    fn only_web_destinations_and_supported_internal_targets_are_active() {
        let look = Look::default();
        let line = Line::parse(
            "[local](file:///tmp/test) [web](https://example.org) [bad](https://user@example.org)",
            &look,
            look.text,
        );
        assert_eq!(line.links.len(), 1);
        assert_eq!(line.links[0].id, "https://example.org");
    }
}
