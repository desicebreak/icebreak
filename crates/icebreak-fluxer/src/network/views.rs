//! Translate only the channel kinds this session can open.
use super::{Login, pictures::is_picture, saved};
use crate::model::{Channel, ChannelKind, Message, message::EmojiRef};
use icebreak_model::{
    chat::{Attachment, ChatMessage, ChatRoom, ChatServer, Placement, Reaction, Reacts},
    network::Network,
    secrets,
};
use icebreak_protocol::chat::{AccountView, Connection, OwnAccount, SignedIn};
use std::sync::Arc;

/// The account of a saved login whose instance can't be reached: signed in,
/// with no rooms until it can.
pub(super) fn unreachable(record: &saved::Record, reason: String) -> AccountView {
    let name = if record.name.is_empty() {
        url::Url::parse(&record.instance)
            .ok()
            .and_then(|url| url.host_str().map(str::to_owned))
            .unwrap_or_else(|| record.instance.clone())
    } else {
        record.name.clone()
    };
    let mut view = AccountView::new(Network::Fluxer);
    view.status = Connection::Offline(reason);
    view.user = Some(record.user.clone());
    view.account = Some(OwnAccount {
        name: name.clone(),
        ..Default::default()
    });
    view.signed_in = Some(SignedIn {
        user: name,
        trusted: false,
        storage: secrets::notice(),
    });
    view
}

impl Login {
    pub(super) fn view(&mut self, name: String) -> anyhow::Result<AccountView> {
        let mut view = AccountView::new(Network::Fluxer);
        view.status = Connection::Online;
        view.user = Some(self.user.clone());
        view.account = Some(OwnAccount {
            name: name.clone(),
            ..Default::default()
        });
        view.signed_in = Some(SignedIn {
            user: name,
            trusted: false,
            // Set by the session once it knows where the login is kept.
            storage: "",
        });
        let mut rooms = Vec::new();
        let mut servers = Vec::new();
        for channel in self.account.direct_messages(&self.http)? {
            if matches!(channel.kind, ChannelKind::Dm | ChannelKind::GroupDm) {
                rooms.push(room(
                    format!("f:@me:{}.{}", self.id, channel.id.0),
                    &channel,
                    true,
                ));
            }
        }
        let guilds = self.account.guilds(&self.http)?;
        let guild_ids: Vec<_> = guilds.iter().map(|guild| guild.id.clone()).collect();
        let guild_channels = self.account.channels_many(&self.http, &guild_ids)?;
        for (guild, channels) in guilds.into_iter().zip(guild_channels) {
            let mut server = ChatServer {
                id: format!("f:{}.{}", self.id, guild.id.0),
                name: guild.name,
                ..Default::default()
            };
            for channel in channels {
                if channel.kind != ChannelKind::Text {
                    continue;
                }
                let id = format!("{}:{}", server.id, channel.id.0);
                server.channels.push(id.clone());
                rooms.push(room(id, &channel, false));
            }
            servers.push(Arc::new(server));
        }
        view.rooms = rooms.into();
        view.servers = servers.into();
        Ok(view)
    }
}

fn room(id: String, channel: &Channel, direct: bool) -> Arc<ChatRoom> {
    Arc::new(ChatRoom {
        id,
        network: Network::Fluxer,
        capabilities: Default::default(),
        name: channel.display_name(),
        direct,
        voice: false,
        voice_limit: None,
        encrypted: false,
        members: 0,
        unread: 0,
        mentions: 0,
        muted: false,
        last_read: None,
        locked: false,
        join_locked: false,
        read_only: false,
        can_attach: false,
        reacts: Reacts::Any,
        slowmode: 0,
        slowed: false,
        timed_out_until: None,
        category: String::new(),
        category_id: None,
        request: false,
        person: None,
        people: vec![],
        ringing: vec![],
        recipients: vec![],
        call_region: None,
        incoming: false,
        avatar: None,
        group_avatars: None,
        named: false,
        decoration: None,
        nameplate: None,
        style: None,
        upload_limit: 0,
        presence: None,
        activity: None,
        activities: Default::default(),
        parent: None,
        forum: false,
        mark: Default::default(),
        unlisted: false,
        tag: None,
        official: false,
        empty: false,
        preview: None,
        voice_started: None,
        allowed: Default::default(),
    })
}

pub(super) fn message(message: Message, user: &str) -> ChatMessage {
    let timestamp = message
        .timestamp
        .as_deref()
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .and_then(|date| u64::try_from(date.timestamp()).ok())
        .unwrap_or_default();
    ChatMessage {
        id: format!("f:{}", message.id.0),
        item: message.id.0,
        author: message.author.display_name().to_owned(),
        own: message.author.id.as_str() == user,
        sender: format!("f:{}", message.author.id.0),
        bot: message.author.bot,
        body: message.content,
        formatted: true,
        edited: message.edited_timestamp.is_some(),
        timestamp,
        time: icebreak_text::clock::time(timestamp),
        attachments: message.attachments.iter().map(attachment).collect(),
        reactions: message
            .reactions
            .iter()
            .map(|reaction| Reaction {
                key: shown(&reaction.emoji),
                count: reaction.count as usize,
                mine: reaction.me,
            })
            .collect(),
        can_react: true,
        ..Default::default()
    }
}

/// What a reaction shows: the emoji, or a custom one's name.
pub(super) fn shown(emoji: &EmojiRef) -> String {
    match (&emoji.id, &emoji.name) {
        (Some(_), Some(name)) => format!(":{name}:"),
        _ => emoji.text().to_owned(),
    }
}

fn attachment(file: &crate::model::Attachment) -> Attachment {
    Attachment {
        name: file.filename.clone(),
        size: Some(file.size),
        image: is_picture(file),
        dimensions: file.width.zip(file.height),
        preview: None,
        preview_failed: false,
        placement: Placement::default(),
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: None,
        description: file.description.clone(),
    }
}
