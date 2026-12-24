//! A message's Discord markup as the text Icebreak shows, and where its tags are in it.

use super::*;
use icebreak_text::{
    discord_markdown,
    rich::{Mark, Marked},
};

/// A message's text as Icebreak shows it: its tags as text, and where they are.
pub(super) struct Rendered {
    pub body: String,
    /// Who and what it mentions, and where, in `body`.
    pub mentions: Vec<Mentioned>,
    /// The places in `body` that are mentions, emoji, times and the like
    /// rather than the words there, for [`icebreak_text::discord_markdown::parse`].
    pub marks: Vec<Mark>,
    /// The custom emoji in it, which its marks are of.
    pub emoji: Vec<CustomEmoji>,
}

/// A message's body as Icebreak shows it, and who and what it mentions there.
/// Discord's markup is read by the parser that draws it, so a tag in code or
/// after a backslash is no tag here either.
pub(super) fn rendered(
    discord: &Discord,
    server: Option<&icebreak_discord_proto::ready::Server>,
    content: &str,
) -> Rendered {
    discord.with_names(|names| rendered_with(names, server, content))
}

/// Like [`rendered`], reusing a caller-held [`Names`] read guard and
/// collecting custom emoji in the same single `discord_markdown::tags` pass.
pub(super) fn rendered_with(
    names: &Names,
    server: Option<&icebreak_discord_proto::ready::Server>,
    content: &str,
) -> Rendered {
    let mut rendered = Rendered {
        body: String::with_capacity(content.len()),
        mentions: Vec::new(),
        marks: Vec::new(),
        emoji: Vec::new(),
    };
    let mut last = 0;
    for (range, tag) in discord_markdown::tags(content) {
        let inner = content[range.clone()]
            .strip_prefix('<')
            .and_then(|tag| tag.strip_suffix('>'))
            .unwrap_or(&content[range.clone()]);
        let Some(text) = names.tag_text(server, inner) else {
            continue;
        };
        let target = match &tag {
            discord_markdown::Tag::User(id) => Some(Target::User((*id).to_owned())),
            discord_markdown::Tag::Role(id) => Some(Target::Role((*id).to_owned())),
            // One the server doesn't list shows as `#channel`, and opens nothing.
            discord_markdown::Tag::Channel(id)
                if server.is_some_and(|server| server.channel_name(id).is_some()) =>
            {
                let guild = server.map_or("", |server| server.id.as_str());
                Some(Target::Channel(discord::room_id(guild, id)))
            }
            discord_markdown::Tag::Everyone | discord_markdown::Tag::Here => Some(Target::Everyone),
            _ => None,
        };
        rendered.body.push_str(&content[last..range.start]);
        let at = rendered.body.len();
        rendered.body.push_str(&text);
        last = range.end;
        let what = match (&tag, target) {
            (_, Some(target)) => {
                // Only a role's mention has a colour of its own, as in
                // Discord's client. A member's, like @everyone's and
                // @here's, takes the colour of mentions, not that of the
                // member's highest role.
                let color = match &target {
                    Target::Role(id) => server
                        .and_then(|server| server.role_colors.get(id))
                        .map(|(_, color)| *color),
                    _ => None,
                };
                let known = rendered
                    .mentions
                    .iter()
                    .position(|known| known.target == target && known.text == text);
                let index = known.unwrap_or_else(|| {
                    rendered.mentions.push(Mentioned {
                        text: text.clone(),
                        target,
                        color,
                        at: Vec::new(),
                    });
                    rendered.mentions.len() - 1
                });
                rendered.mentions[index].at.push(at);
                Marked::Mention(index as u32)
            }
            (discord_markdown::Tag::Emoji { id, animated, .. }, None) => {
                let index = rendered
                    .emoji
                    .iter()
                    .position(|known| known.id == *id)
                    .unwrap_or_else(|| {
                        rendered.emoji.push(CustomEmoji {
                            text: text.clone(),
                            // Its address says whether it moves, which is how its frames come:
                            // Discord serves an animated emoji as a GIF and a still one as a PNG.
                            picture: icebreak_discord_proto::ready::custom_emoji(
                                id,
                                *animated,
                                icebreak_model::chat::EMOJI_PICTURE_SIZE,
                            ),
                            id: (*id).to_owned(),
                            animated: *animated,
                            usable: true,
                        });
                        rendered.emoji.len() - 1
                    });
                Marked::Emoji(index as u32)
            }
            (discord_markdown::Tag::Time { .. }, None) => Marked::Time,
            (discord_markdown::Tag::Command { .. }, None) => Marked::Command,
            (discord_markdown::Tag::Navigation(_), None) => Marked::Navigation,
            _ => continue,
        };
        rendered.marks.push(Mark {
            at: at as u32,
            len: text.len() as u32,
            what,
        });
    }
    rendered.body.push_str(&content[last..]);
    rendered
}
