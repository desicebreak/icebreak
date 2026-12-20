//! Pasting a web address over selected text in the composer makes the text a
//! masked link, `[selection](address)`, as Discord's own composer does.
//!
//! What Discord's client does with it (its code isn't published; this is
//! from how it behaves and from the one setting that switches it off,
//! Vencord's NoMaskedUrlPaste, which skips the branch taken when the
//! selection is expanded):
//!
//! - It needs a selection, and the clipboard's text is one address, with
//!   nothing else around it but blank space.
//! - Only `http://` and `https://` addresses count. Discord's markdown
//!   refuses a masked link whose text contains one, so a selection that is
//!   or holds an address is replaced as in any paste.
//! - The selection stays on one line: a link is one inline piece of text.
//! - One undo brings the plain selection back, as the paste is one edit.
//!   The window does that by pasting the result once.

use url::Url;

/// What a paste of `clipboard` over `selected` writes instead of the plain
/// paste, or `None` to paste as always.
pub fn mask_selection(selected: &str, clipboard: &str) -> Option<String> {
    let address = clipboard.trim();
    if !is_web_address(address) {
        return None;
    }
    // Blank space around the words stays outside the brackets.
    let text = selected.trim();
    if text.is_empty() || text.contains(['\n', '\r']) || holds_address(text) {
        return None;
    }
    // A backslash at the end would escape the bracket that closes the text.
    if text.ends_with('\\') {
        return None;
    }
    let before = &selected[..selected.len() - selected.trim_start().len()];
    let after = &selected[before.len() + text.len()..];
    let mut masked = String::with_capacity(selected.len() + address.len() + 8);
    masked.push_str(before);
    masked.push('[');
    push_text(&mut masked, text);
    masked.push_str("](");
    // Parentheses that don't pair up would end the address early.
    let paired = paired(address, '(', ')');
    if !paired {
        masked.push('<');
    }
    masked.push_str(address);
    if !paired {
        masked.push('>');
    }
    masked.push(')');
    masked.push_str(after);
    Some(masked)
}

/// Whether the whole of `text` is one `http://` or `https://` address.
fn is_web_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && !text.contains(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>'))
        && Url::parse(text).is_ok_and(|url| url.has_host())
}

/// Whether `text` has `http://` or `https://` anywhere in it.
fn holds_address(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("http://") || lower.contains("https://")
}

/// Whether every `open` in `text` has its `close`, and none comes first.
fn paired(text: &str, open: char, close: char) -> bool {
    let mut depth = 0usize;
    for character in text.chars() {
        if character == open {
            depth += 1;
        } else if character == close {
            let Some(less) = depth.checked_sub(1) else {
                return false;
            };
            depth = less;
        }
    }
    depth == 0
}

/// The link's words: brackets that pair up stay, as Markdown reads them
/// inside a link; any other would end the text, so they are escaped.
fn push_text(out: &mut String, text: &str) {
    if paired(text, '[', ']') {
        out.push_str(text);
        return;
    }
    for character in text.chars() {
        if matches!(character, '[' | ']') {
            out.push('\\');
        }
        out.push(character);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_becomes_a_masked_link() {
        assert_eq!(
            mask_selection("the docs", "https://example.com/docs"),
            Some("[the docs](https://example.com/docs)".into())
        );
        assert_eq!(
            mask_selection("x", "http://example.com"),
            Some("[x](http://example.com)".into())
        );
        // The clipboard's blank space and an upper-case scheme don't matter.
        assert_eq!(
            mask_selection("x", "  HTTPS://Example.com/A \n"),
            Some("[x](HTTPS://Example.com/A)".into())
        );
        // Formatting inside the selection stays.
        assert_eq!(
            mask_selection("**bold** and `code`", "https://e.example"),
            Some("[**bold** and `code`](https://e.example)".into())
        );
    }

    #[test]
    fn blank_space_around_the_selection_stays_outside() {
        assert_eq!(
            mask_selection("  the docs ", "https://e.example"),
            Some("  [the docs](https://e.example) ".into())
        );
        assert_eq!(mask_selection("   ", "https://e.example"), None);
        assert_eq!(mask_selection("", "https://e.example"), None);
    }

    #[test]
    fn only_a_single_web_address_on_the_clipboard_counts() {
        for clipboard in [
            "example.com",
            "www.example.com",
            "ftp://example.com/a",
            "mailto:a@example.com",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "https://",
            "https:// example.com",
            "https://a.example https://b.example",
            "see https://a.example",
            "https://a.example\nhttps://b.example",
            "<https://a.example>",
            "",
        ] {
            assert_eq!(mask_selection("words", clipboard), None, "{clipboard:?}");
        }
    }

    #[test]
    fn a_selection_that_is_or_holds_an_address_is_replaced() {
        assert_eq!(
            mask_selection("https://a.example", "https://b.example"),
            None
        );
        assert_eq!(
            mask_selection("go to HTTP://a.example now", "https://b.example"),
            None
        );
        // A bare domain isn't an address to Discord's markdown.
        assert!(mask_selection("a.example", "https://b.example").is_some());
    }

    #[test]
    fn a_selection_over_more_than_one_line_is_replaced() {
        assert_eq!(mask_selection("one\ntwo", "https://e.example"), None);
        assert_eq!(mask_selection("one\r\ntwo", "https://e.example"), None);
        // A line break at its end is only blank space around the words.
        assert_eq!(
            mask_selection("one\n", "https://e.example"),
            Some("[one](https://e.example)\n".into())
        );
    }

    #[test]
    fn brackets_and_parentheses_cannot_end_the_link_early() {
        assert_eq!(
            mask_selection("a [b] c", "https://e.example"),
            Some("[a [b] c](https://e.example)".into())
        );
        assert_eq!(
            mask_selection("a ] b", "https://e.example"),
            Some("[a \\] b](https://e.example)".into())
        );
        assert_eq!(
            mask_selection("[a", "https://e.example"),
            Some("[\\[a](https://e.example)".into())
        );
        assert_eq!(mask_selection("a\\", "https://e.example"), None);
        assert_eq!(
            mask_selection("w", "https://en.wikipedia.org/wiki/A_(b)"),
            Some("[w](https://en.wikipedia.org/wiki/A_(b))".into())
        );
        assert_eq!(
            mask_selection("w", "https://e.example/a)b"),
            Some("[w](<https://e.example/a)b>)".into())
        );
    }

    #[test]
    fn the_result_reads_back_as_the_link_it_made() {
        let made = mask_selection("paypal", "https://paypal.com.evil.example/x").unwrap();
        // Text that doesn't show its address asks before leaving.
        let read = crate::discord_markdown::parse(
            &made,
            &[],
            crate::discord_markdown::Options {
                spoilers: true,
                tags: false,
                extras: false,
            },
        );
        assert!(read.links[0].masked);
        assert!(read.links[0].id().starts_with("icebreak:leave"));
    }
}
