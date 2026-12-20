//! A Discord message as a plugin sees it.

use icebreak_plugin_types::{content_type, web_avatar};

/// The stickers a Discord message carries.
fn discord_stickers(
    message: &icebreak_discord_proto::message::Message,
) -> Vec<icebreak_plugin_api::event::StickerView> {
    message
        .attachments
        .iter()
        .filter(|file| file.shown == icebreak_discord_proto::message::Shown::Sticker)
        .filter_map(|file| {
            let id = icebreak_plugin_api::event::StickerView::id_of(&file.url)?;
            Some(icebreak_plugin_api::event::StickerView {
                id: id.to_owned(),
                name: file.name.clone(),
            })
        })
        .collect()
}

/// A Discord message as a plugin sees it, and whether the account wrote it.
pub(crate) fn message_view(
    discord: &icebreak_discord_api::service::Discord,
    room: &str,
    message: &icebreak_discord_proto::message::Message,
) -> (icebreak_plugin_api::event::MessageView, bool) {
    use icebreak_plugin_api::event::{MessageView, PersonView};
    let snapshot = discord.snapshots().borrow().clone();
    let me = snapshot.user_id.clone().unwrap_or_default();
    let guild = crate::discord::parse_room(room)
        .map_or(icebreak_discord_proto::ready::PRIVATE, |(guild, _)| guild);
    let server = snapshot.servers.iter().find(|server| server.id == guild);
    let own = message.author_id == me;
    let (name, avatar) = discord.message_author(Some(guild), message);
    let author = PersonView {
        id: message.author_id.clone(),
        name,
        display_name: None,
        own,
        bot: message.bot,
        avatar: web_avatar(Some(&avatar)),
    };
    // The message as the timeline names it, `d:<id>`, which is what
    // `messages.get`, a decoration, a menu row and every call about a message
    // use, so one id goes everywhere.
    let view = MessageView {
        id: format!("d:{}", message.id),
        room: room.to_owned(),
        author,
        // The text as the timeline shows it, names for its mentions, and as
        // Discord wrote it: the same two a message of the open room has.
        body: discord.render(server.map(|held| &*held.server), &message.content),
        body_raw: match &message.left_out {
            Some(link) if message.content.is_empty() => link.clone(),
            _ => message.content.clone(),
        },
        at: message.timestamp() * 1000,
        edited: message.edited,
        deleted: false,
        // Each file with its address, which `media.get` reads once Icebreak
        // has the bytes: a plugin gets no token, and the address is Discord's
        // signed CDN link, as the message itself carries it.
        attachments: message
            .attachments
            .iter()
            .enumerate()
            .map(|(index, file)| icebreak_plugin_api::event::AttachmentView {
                // `<message>:<index>`, the message as every surface names it.
                id: format!("d:{}:{index}", message.id),
                name: file.name.clone(),
                bytes: file.size.unwrap_or_default(),
                media: file.url.to_string(),
                content_type: content_type(&file.name),
            })
            .collect(),
        reply_to: match &message.reply {
            Some(icebreak_discord_proto::message::Reply::Message { id, .. }) => {
                Some(format!("d:{id}"))
            }
            Some(icebreak_discord_proto::message::Reply::Unknown { id }) if !id.is_empty() => {
                Some(format!("d:{id}"))
            }
            _ => None,
        },
        mentions_me: message.mentions_me(&me, server.map(|server| &*server.marks)),
        pinned: message.pinned,
        webhook: message.webhook.is_some(),
        stickers: discord_stickers(message),
        flags: message.flags,
        embeds: message
            .embeds
            .iter()
            .map(|embed| icebreak_plugin_api::event::EmbedView {
                url: embed.url.clone().unwrap_or_default(),
                title: embed.title.clone().unwrap_or_default(),
                description: embed.description.clone().unwrap_or_default(),
                provider: embed.provider.clone().unwrap_or_default(),
                author: embed.author.clone().unwrap_or_default(),
                footer: embed.footer.clone().unwrap_or_default(),
                colour: embed.color,
                video: embed.video,
                ..Default::default()
            })
            .collect(),
    };
    (view, own)
}
