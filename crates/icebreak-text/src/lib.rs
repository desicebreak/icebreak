//! The text the app reads and writes: Discord's and Matrix's Markdown, the
//! links and mentions in messages, the clock, and the translated strings.
//! A leaf crate, below the chat model; `icebreak-core` re-exports every
//! module at its old path.

pub mod clock;
pub mod clock_format;
pub mod discord_markdown;
pub mod i18n;
pub mod link_host;
pub mod links;
pub mod matrix_markdown;
pub mod mention;
pub mod moment;
pub mod new_tags;
pub mod paste_link;
pub mod rich;
pub mod search_words;
pub mod spoiler;
