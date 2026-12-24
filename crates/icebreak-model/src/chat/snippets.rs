use super::*;

pub fn sort_members(members: &mut [ChatMember]) {
    members.sort_by(|a, b| {
        a.role
            .cmp(&b.role)
            .then_with(|| cmp_ignore_case(&a.name, &b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
}

fn cmp_ignore_case(a: &str, b: &str) -> std::cmp::Ordering {
    if a.is_ascii() && b.is_ascii() {
        let ab = a.bytes().map(|byte| byte.to_ascii_lowercase());
        let bb = b.bytes().map(|byte| byte.to_ascii_lowercase());
        return ab.cmp(bb);
    }
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

/// The first line of a Markdown body as plain text, for reply quotes.
pub fn plain_snippet(markdown: &str) -> String {
    let mut text = String::new();
    first_line(markdown, |part, _| text.push_str(part));
    text
}

/// A reply quote's first line as plain text, as [`plain_snippet`] has it,
/// and those of `emoji` its text shows: each whose `:name:` is in the line
/// out of code, which shows a name as text.
pub fn reply_snippet(markdown: &str, mut emoji: Vec<CustomEmoji>) -> (String, Vec<CustomEmoji>) {
    let mut text = String::new();
    // The line's text with each piece of code as a mark no name holds.
    let mut prose = String::new();
    first_line(markdown, |part, code| {
        text.push_str(part);
        prose.push_str(if code { "\0" } else { part });
    });
    emoji.retain(|each| prose.contains(&each.text));
    (text, emoji)
}

/// Hands `each` the text of a Markdown body's first line, piece by piece,
/// and whether the piece is code.
pub(super) fn first_line(markdown: &str, mut each: impl FnMut(&str, bool)) {
    use pulldown_cmark::{Event, Parser, TagEnd};
    let mut any = false;
    for event in Parser::new(markdown) {
        match event {
            Event::Text(part) => {
                any |= !part.is_empty();
                each(&part, false);
            }
            Event::Code(part) => {
                any |= !part.is_empty();
                each(&part, true);
            }
            Event::SoftBreak | Event::HardBreak | Event::End(TagEnd::Paragraph) if any => break,
            _ => {}
        }
    }
}

/// A Markdown body as plain text, its paragraphs and list items on lines of
/// their own.
pub fn plain_text(markdown: &str) -> String {
    use pulldown_cmark::{Event, Parser, TagEnd};
    let mut text = String::new();
    for event in Parser::new(markdown) {
        match event {
            Event::Text(part) | Event::Code(part) => text.push_str(&part),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::Heading(_))
                if !text.is_empty() && !text.ends_with('\n') =>
            {
                text.push('\n');
            }
            _ => {}
        }
    }
    text.truncate(text.trim_end().len());
    text
}

/// A Markdown body as plain text for a notification: [`plain_text`], cut at
/// about 300 characters.
pub fn notification_text(markdown: &str) -> String {
    const LIMIT: usize = 300;
    let text = plain_text(markdown);
    match text.char_indices().nth(LIMIT) {
        Some((cut, _)) => format!("{}…", text[..cut].trim_end()),
        None => text,
    }
}
