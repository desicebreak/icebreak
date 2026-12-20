//! What the fence says that the block doesn't: the language typed right after
//! its backticks. `blocks` keeps the code's own range in `runs` and drops the
//! language, so it's read from the message just before that range.

use icebreak_core::blocks::Block;

/// The language of the fenced block `block` in `body`: one or more of
/// `[A-Za-z0-9_+\-.#]` right after the opening backticks and alone on their
/// line. `None` for a fence without one, or one on the code's own line.
pub fn language<'a>(body: &'a str, block: &Block) -> Option<&'a str> {
    let start = block.runs.first()?.start;
    let mut before = body.get(..start)?;
    if block.quoted {
        // The quote's `> ` stands between the language's line and the code.
        before = before.trim_end_matches([' ', '>']);
    }
    let before = before.strip_suffix('\n')?;
    let length = before
        .bytes()
        .rev()
        .take_while(|byte| byte.is_ascii_alphanumeric() || b"_+-.#".contains(byte))
        .count();
    let (open, language) = before.split_at(before.len() - length);
    (length > 0 && open.ends_with("```")).then_some(language)
}

#[cfg(test)]
mod tests {
    use icebreak_core::blocks::{self, Kind};

    use super::*;

    fn fence(markdown: &str) -> Option<String> {
        let blocks = blocks::split(markdown)?;
        let code = blocks.iter().find(|block| block.kind == Kind::Code)?;
        language(markdown, code).map(str::to_owned)
    }

    #[test]
    fn the_language_is_the_word_after_the_backticks() {
        assert_eq!(fence("```rust\nfn x() {}\n```").as_deref(), Some("rust"));
        assert_eq!(fence("hi\n```c++\nint x;\n```").as_deref(), Some("c++"));
        assert_eq!(fence("```C#\nint x;\n```").as_deref(), Some("C#"));
    }

    #[test]
    fn no_language_when_there_is_none_or_it_shares_the_code_line() {
        assert_eq!(fence("```\ncode\n```"), None);
        assert_eq!(fence("```js x```"), None);
        assert_eq!(fence("```code```"), None);
        assert_eq!(fence("```js\n```"), None);
    }

    #[test]
    fn a_quoted_fence_keeps_its_language() {
        assert_eq!(fence("> ```py\n> x = 1\n> ```").as_deref(), Some("py"));
        assert_eq!(fence("> ```\n> x = 1\n> ```"), None);
    }
}
