//! Discord inline Markdown shared by the windows. Each piece borrows the
//! parser's text so a renderer can append it directly to its own buffer.

use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::{
    blocks::Block,
    links,
    mention::{self, Mentioned},
    spoiler,
};

pub struct Run<'a> {
    pub text: &'a str,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<&'a str>,
    pub color: Option<u32>,
}

/// How a window represents unrevealed text.
pub enum Spoilers<'a> {
    /// The window paints a cover sized to the underlying text.
    Cover(&'a str),
    /// No hidden text in selectable spans.
    Placeholder(&'a str),
    /// This network treats vertical bars as ordinary text.
    Literal,
}

/// Resolve mention offsets and spoiler numbers before parsing a non-code block.
pub fn prepare(
    block: &Block,
    typed: &str,
    mentions: &[Mentioned],
    link_color: u32,
    mode: Spoilers<'_>,
    spoilers: &mut usize,
    revealed: impl Fn(usize) -> bool,
) -> String {
    // The mentions in this block, at their places in its text.
    let linked = if matches!(block.runs.as_slice(), [range] if range.start == 0) {
        mention::linked(typed, mentions, link_color)
    } else {
        let here: Vec<Mentioned> = mentions
            .iter()
            .filter_map(|mention| {
                let at: Vec<usize> = mention
                    .at
                    .iter()
                    .filter_map(|&at| block.offset(at, mention.text.len()))
                    .collect();
                (!at.is_empty()).then(|| Mentioned {
                    at,
                    ..mention.clone()
                })
            })
            .collect();
        mention::linked(typed, &here, link_color)
    };
    let marked = if linked.contains("||") {
        let first = *spoilers;
        *spoilers += spoiler::count(&linked);
        match mode {
            Spoilers::Literal => linked,
            Spoilers::Cover(item) => spoiler::mark(&linked, item, first, revealed),
            Spoilers::Placeholder(item) => {
                spoiler::mark_with(&linked, item, first, revealed, |_| "spoiler".into())
            }
        }
    } else {
        linked
    };
    let linked = links::linkify(&marked);
    match links::mark_masked(&linked) {
        std::borrow::Cow::Borrowed(_) => linked,
        std::borrow::Cow::Owned(marked) => marked,
    }
}

/// The style the parser is in.
#[derive(Default)]
struct Style {
    bold: usize,
    italic: usize,
    underline: usize,
    strike: usize,
    links: Vec<String>,
    colors: Vec<u32>,
}

/// Inline Markdown as runs. Paragraphs and list items keep the line breaks
/// between them as typed; block syntax Discord hasn't shows as typed.
pub fn parse<T>(markdown: &str, runs: &mut T, emit: impl Fn(&mut T, Run<'_>)) {
    let mut style = Style::default();
    // Where the last paragraph or item ended in `markdown`, for the line
    // breaks between it and the next.
    let mut ended: Option<usize> = None;
    // Lists open, each with its next number when ordered.
    let mut lists: Vec<Option<u64>> = Vec::new();
    // Inside block syntax shown as typed, until it ends.
    let mut typed: Option<Range<usize>> = None;
    let push = |out: &mut T, style: &Style, text: &str, code: bool| {
        if text.is_empty() {
            return;
        }
        emit(
            out,
            Run {
                text,
                code,
                bold: style.bold > 0,
                italic: style.italic > 0,
                underline: style.underline > 0,
                strike: style.strike > 0,
                link: style.links.last().map(String::as_str),
                color: style.colors.last().copied(),
            },
        );
    };
    // The line breaks typed between the end of one paragraph or item and
    // the start of the next, at least one.
    let breaks = |runs: &mut T, ended: Option<usize>, start: usize| {
        if let Some(end) = ended {
            let count = markdown
                .get(end..start)
                .map_or(1, |gap| gap.matches('\n').count().max(1));
            push(runs, &Style::default(), &"\n".repeat(count), false);
        }
    };
    // Where a block's text ends, before the line breaks it takes in.
    let end =
        |range: &Range<usize>| range.start + markdown[range.clone()].trim_end_matches('\n').len();
    // Discord strikes only `~~words~~`: with subscript on, the parser reads
    // a single `~words~` as subscript, which Discord hasn't, so its tildes
    // show as typed.
    let options = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_SUBSCRIPT;
    for (event, range) in Parser::new_ext(markdown, options).into_offset_iter() {
        if let Some(shown) = &typed {
            if range.end <= shown.end && range != *shown {
                continue;
            }
            if range == *shown && matches!(event, Event::End(_)) {
                typed = None;
                ended = Some(end(&range));
                continue;
            }
        }
        match event {
            Event::Start(Tag::Heading { .. })
                if setext_underline(&markdown[range.clone()]).is_some() =>
            {
                breaks(runs, ended.take(), range.start);
            }
            Event::End(TagEnd::Heading(_))
                if let Some(underline) = setext_underline(&markdown[range.clone()]) =>
            {
                push(runs, &Style::default(), "\n", false);
                push(runs, &Style::default(), underline, false);
                ended = Some(end(&range));
            }
            Event::Start(
                Tag::Heading { .. }
                | Tag::CodeBlock(_)
                | Tag::BlockQuote(_)
                | Tag::HtmlBlock
                | Tag::Table(_),
            ) => {
                breaks(runs, ended.take(), range.start);
                let text = markdown[range.clone()].trim_end_matches('\n');
                push(runs, &Style::default(), text, false);
                typed = Some(range);
            }
            Event::Rule => {
                breaks(runs, ended.take(), range.start);
                let text = markdown[range.clone()].trim_end_matches('\n');
                push(runs, &Style::default(), text, false);
                ended = Some(end(&range));
            }
            Event::Start(Tag::Paragraph) => {
                breaks(runs, ended.take(), range.start);
            }
            Event::End(TagEnd::Paragraph) => ended = Some(end(&range)),
            Event::Start(Tag::List(start)) => {
                breaks(runs, ended.take(), range.start);
                lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
                ended = Some(end(&range));
            }
            Event::Start(Tag::Item) => {
                breaks(runs, ended.take(), range.start);
                let depth = lists.len().saturating_sub(1);
                let marker = match lists.last_mut() {
                    Some(Some(number)) => {
                        *number += 1;
                        format!("{}. ", *number - 1)
                    }
                    _ => "• ".to_owned(),
                };
                push(
                    runs,
                    &Style::default(),
                    &format!("{}{marker}", "    ".repeat(depth)),
                    false,
                );
            }
            Event::End(TagEnd::Item) => {
                ended = Some(end(&range));
            }
            // `__text__` is Discord's underline; CommonMark reads it as
            // strong, so the delimiter tells them apart.
            Event::Start(Tag::Strong) if markdown[range.start..].starts_with("__") => {
                style.underline += 1;
            }
            Event::End(TagEnd::Strong) if markdown[range.start..].starts_with("__") => {
                style.underline = style.underline.saturating_sub(1);
            }
            Event::Start(Tag::Strong) => style.bold += 1,
            Event::End(TagEnd::Strong) => style.bold = style.bold.saturating_sub(1),
            Event::Start(Tag::Emphasis) => style.italic += 1,
            Event::End(TagEnd::Emphasis) => style.italic = style.italic.saturating_sub(1),
            Event::Start(Tag::Strikethrough) => style.strike += 1,
            Event::End(TagEnd::Strikethrough) => style.strike = style.strike.saturating_sub(1),
            Event::Start(Tag::Subscript) | Event::End(TagEnd::Subscript) => {
                push(runs, &style, "~", false);
            }
            Event::Start(Tag::Link { dest_url, .. }) => style.links.push(dest_url.into_string()),
            Event::End(TagEnd::Link) => {
                style.links.pop();
            }
            // An image's text shows as typed, as Discord has none.
            Event::Start(Tag::Image { .. }) => {
                push(runs, &style, &markdown[range.clone()], false);
                typed = Some(range);
            }
            Event::Text(text) => {
                // Discord's `emoticon` rule keeps the shrug's backslash,
                // which CommonMark takes as an escape.
                if markdown[..range.start].ends_with(SHRUG_ESCAPED)
                    && markdown[range.start..].starts_with(SHRUG_REST)
                {
                    push(runs, &style, "\\", false);
                }
                push(runs, &style, &text, false);
            }
            Event::Code(code) => push(runs, &style, &code, true),
            Event::SoftBreak | Event::HardBreak => push(runs, &style, "\n", false),
            Event::InlineHtml(html) | Event::Html(html) => {
                if let Some(color) = font_color(&html) {
                    style.colors.push(color);
                } else if html.trim().eq_ignore_ascii_case("</font>") {
                    style.colors.pop();
                } else {
                    push(runs, &style, &html, false);
                }
            }
            _ => {}
        }
    }
}

/// The shrug, `¯\_(ツ)_/¯`, either side of its backslash, which Discord keeps.
const SHRUG_ESCAPED: &str = "\u{af}\\";
const SHRUG_REST: &str = "_(\u{30c4})_/\u{af}";

// Discord leaves Setext underlines visible and still styles the text above them.
fn setext_underline(heading: &str) -> Option<&str> {
    let (_, last) = heading.trim_end_matches('\n').rsplit_once('\n')?;
    let line = last.trim();
    (!line.is_empty()
        && (line.bytes().all(|byte| byte == b'-') || line.bytes().all(|byte| byte == b'=')))
    .then_some(last)
}

/// The colour of a `<font color="#rrggbb">` tag.
fn font_color(html: &str) -> Option<u32> {
    let hex = html
        .trim()
        .strip_prefix("<font color=\"#")?
        .strip_suffix("\">")?;
    u32::from_str_radix(hex, 16).ok()
}
