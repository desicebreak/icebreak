//! Discord's messages, profiles, embeds and members as Icebreak's chat shows
//! them.

use super::rendered::{Rendered, rendered};
use super::{channels::SharedPreviews, *};
use icebreak_discord_proto::ready::Access;
use icebreak_text::discord_markdown;

mod cards;
mod emoji_topics;
mod messages;
mod previews;

use cards::button_emoji;
pub(super) use cards::{
    chat_badges, chat_card, chat_embed, chat_member, chat_profile, publish, sent_id,
};
pub(super) use emoji_topics::{
    custom_emoji, emoji_in, forum_topic, mention_groups, reply_snippet, send_topic,
};
pub(super) use messages::{
    chat_notice, chat_poll, chat_voice, found, notification, system_body, used_command,
};
pub(super) use previews::{
    cached_still, decode, found_in, hits_in, mentioned, preview, with_previews,
};

#[cfg(test)]
mod tests;
