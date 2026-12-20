//! Discord's spoilers: text between a pair of `||`, hidden until clicked.
//! The parser ([`crate::discord_markdown`]) finds them; a window covers each
//! while a link to `icebreak:spoiler/{item}/{index}` stands for it, and
//! clicking that link reveals it.

const LINK: &str = "icebreak:spoiler/";

/// What a quote or notification shows for a spoiler.
pub const HIDDEN: &str = "(spoiler)";

/// The address a message's spoiler at `index` links to while hidden.
pub fn link(item: &str, index: usize) -> String {
    format!("{LINK}{item}/{index}")
}

/// The message item and spoiler index a clicked link reveals.
pub fn target(link: &str) -> Option<(&str, usize)> {
    let (item, index) = link.strip_prefix(LINK)?.rsplit_once('/')?;
    Some((item, index.parse().ok()?))
}

/// Discord Markdown with each spoiler replaced by [`HIDDEN`], for quotes and
/// notifications.
pub fn hide(markdown: &str) -> String {
    if !markdown.contains("||") {
        return markdown.to_owned();
    }
    crate::discord_markdown::hide_spoilers(markdown, HIDDEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_name_a_message_and_a_spoiler() {
        assert_eq!(link("d:5", 1), "icebreak:spoiler/d:5/1");
        assert_eq!(target("icebreak:spoiler/d:5/1"), Some(("d:5", 1)));
        assert_eq!(target("icebreak:user/2"), None);
    }

    #[test]
    fn hides_spoilers_but_not_what_is_in_code() {
        assert_eq!(hide("Spoiler: ||it was him||!"), "Spoiler: (spoiler)!");
        assert_eq!(
            hide("`a || b || c` ||x|| \\||no\\||"),
            "`a || b || c` (spoiler) \\||no\\||"
        );
        assert_eq!(hide("no bars"), "no bars");
    }
}
