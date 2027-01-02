use super::*;

/// A Discord profile as Icebreak's profile card shows it, with the server's role
/// names, colours and names known now.
/// A profile's badges, as the card shows them.
pub(in super::super) fn chat_badges(
    badges: Vec<icebreak_discord_proto::profile::Badge>,
) -> Vec<ProfileBadge> {
    badges
        .into_iter()
        .map(|badge| ProfileBadge {
            description: badge.description,
            icon: badge.icon,
            link: badge.link,
            level: badge.level.map(|level| ProfileBadgeLevel {
                kind: level.kind,
                title: level.title,
                progress: level.progress,
                picture: level.picture,
            }),
        })
        .collect()
}

pub(in super::super) fn chat_profile(
    discord: &Discord,
    guild: &str,
    profile: icebreak_discord_proto::profile::Profile,
) -> Profile {
    let snapshot = discord.snapshots().borrow().clone();
    let server = snapshot
        .servers
        .iter()
        .find(|server| server.id == guild)
        .map(|server| &*server.server);
    let bio_emoji = profile.bio.as_deref().map(emoji_in).unwrap_or_default();
    let (decoration, style, bio) = discord.with_names(|names| {
        let guild_ref = guild_id(Some(guild));
        (
            names.decoration(guild_ref, &profile.user_id),
            names
                .style(guild_ref, &profile.user_id)
                .map(|style| Arc::new(style.into())),
            profile
                .bio
                .map(|bio| names.render(server, &bio))
                .unwrap_or_default(),
        )
    });
    Profile {
        name: profile.name,
        avatar: Some(profile.avatar),
        decoration,
        style,
        effect: profile.effect,
        // `chat_profile`'s caller adds the frame's layers, which the shop
        // describes.
        frame: Default::default(),
        theme: profile.theme,
        private: profile.private,
        banner: profile.banner,
        accent: profile.accent,
        pronouns: profile.pronouns.unwrap_or_default(),
        bio,
        roles: server
            .map(|server| server.named_roles_with_ids(&profile.roles))
            .unwrap_or_default()
            .into_iter()
            .map(|(id, name, color)| ProfileRole { id, name, color })
            .collect(),
        created: Some(icebreak_text::clock::profile_day(profile.created / 1000)),
        joined: profile
            .joined
            .map(|ms| icebreak_text::clock::profile_day(ms / 1000)),
        // The server whose date `joined` is, drawn beside it.
        server_name: server
            .filter(|_| profile.joined.is_some())
            .map(|server| server.name.clone())
            .unwrap_or_default(),
        server_icon: server
            .filter(|_| profile.joined.is_some())
            .and_then(|server| server.icon.clone()),
        servers: profile
            .mutual_servers
            .into_iter()
            .filter_map(|mutual| {
                let server = snapshot
                    .servers
                    .iter()
                    .find(|server| server.id == mutual.id)?;
                Some(ProfileServer {
                    id: discord::server_id(&server.id),
                    name: server.name.clone(),
                    icon: server.icon.clone(),
                    banner: server.banner.clone(),
                    members: server.member_count,
                    channels: server.text_channels.len() + server.voice_channels.len(),
                    nick: mutual.nick,
                })
            })
            .collect(),
        friends: profile
            .mutual_friends
            .into_iter()
            .map(|friend| ProfileFriend {
                id: friend.id,
                name: friend.name,
                avatar: Some(friend.avatar),
            })
            .collect(),
        tag: discord::server_tag(profile.tag),
        badges: chat_badges(profile.badges),
        bio_emoji,
        // The note comes with its own request; see `fill_profile`.
        note: String::new(),
        connections: profile
            .connections
            .into_iter()
            .map(|connection| ProfileConnection {
                kind: connection.kind,
                name: connection.name,
                verified: connection.verified,
                url: connection.url,
                since: connection
                    .since
                    .map(|ms| icebreak_text::clock::day(ms / 1000)),
            })
            .collect(),
        widgets: profile
            .widgets
            .into_iter()
            .map(|widget| icebreak_model::chat::ProfileWidget {
                title: widget.title,
                application: widget.application,
                lists_games: widget.lists_games,
                card: widget.card,
                games: widget
                    .games
                    .into_iter()
                    .map(|game| icebreak_model::chat::ProfileGame {
                        id: game.id,
                        name: game.name,
                        icon: game.icon,
                        comment: game.comment,
                        tags: game.tags,
                    })
                    .collect(),
            })
            .collect(),
        wishlist_place: profile
            .wishlist
            .map(|place| icebreak_model::chat::WishlistPlace {
                id: place.id,
                private: place.private,
            }),
        // Each tab of the full profile asks for its own when it opens.
        wishlist: Default::default(),
        board_asked: false,
        board_named: false,
        recent: Vec::new(),
        recent_asked: false,
        recent_came: false,
        handle: profile.username,
        id: profile.user_id,
        // What the member list knows; the profile doesn't say.
        presence: None,
        activity: None,
        activities: Default::default(),
    }
}

/// The emoji of a row's buttons and menu options, in Discord's markup.
pub(super) fn button_emoji(row: &icebreak_discord_proto::components::Row) -> Vec<&str> {
    use icebreak_discord_proto::components::{Beside, Row};
    if let Row::Select { options, .. } = row {
        return options
            .iter()
            .filter_map(|option| option.emoji.as_deref())
            .collect();
    }
    let buttons = match row {
        Row::Buttons(buttons) => buttons.iter().collect(),
        Row::Text {
            beside: Some(Beside::Button(button)),
            ..
        } => vec![button],
        _ => Vec::new(),
    };
    buttons
        .into_iter()
        .filter_map(|button| button.emoji.as_deref())
        .collect()
}

/// A message's components as Icebreak shows them, their mentions written as
/// names.
pub(in super::super) fn chat_card(
    names: &Names,
    server: Option<&icebreak_discord_proto::ready::Server>,
    card: &icebreak_discord_proto::components::Card,
) -> Card {
    use icebreak_discord_proto::components::{Beside as DiscordBeside, Row, Style};
    let button = |button: &icebreak_discord_proto::components::Button| CardButton {
        label: match &button.emoji {
            Some(emoji) => format!("{} {}", names.render(server, emoji), button.label)
                .trim_end()
                .to_owned(),
            None => button.label.clone(),
        },
        style: match button.style {
            Style::Primary => ButtonStyle::Primary,
            Style::Secondary => ButtonStyle::Secondary,
            Style::Success => ButtonStyle::Success,
            Style::Danger => ButtonStyle::Danger,
            Style::Link => ButtonStyle::Link,
            Style::Premium => ButtonStyle::Premium,
        },
        url: button.url.clone(),
        custom_id: button.custom_id.clone(),
        sku_id: button.sku_id.clone(),
        disabled: button.disabled,
    };
    Card {
        framed: card.framed,
        color: card.color,
        from_embed: card.from_embed,
        spoiler: card.spoiler,
        rows: card
            .rows
            .iter()
            .map(|row| match row {
                Row::Text { text, beside } => CardRow::Text {
                    text: names.render(server, text),
                    beside: beside.as_ref().map(|beside| match beside {
                        DiscordBeside::Thumbnail(slot) => Beside::Thumbnail(*slot),
                        DiscordBeside::Button(each) => Beside::Button(button(each)),
                    }),
                },
                Row::Media(slot) => CardRow::Media(*slot),
                Row::Separator { divider, large } => CardRow::Separator {
                    divider: *divider,
                    large: *large,
                },
                Row::Buttons(buttons) => CardRow::Buttons(buttons.iter().map(button).collect()),
                Row::Select {
                    text,
                    disabled,
                    kind,
                    custom_id,
                    options,
                    defaults,
                    channel_types,
                    min_values,
                    max_values,
                } => CardRow::Select {
                    text: names.render(server, text),
                    disabled: *disabled,
                    kind: *kind,
                    custom_id: custom_id.clone(),
                    options: options
                        .iter()
                        .map(|option| icebreak_model::chat::CardOption {
                            label: option.label.clone(),
                            value: option.value.clone(),
                            description: option.description.clone(),
                            default: option.default,
                            emoji: option
                                .emoji
                                .as_ref()
                                .map(|emoji| names.render(server, emoji)),
                        })
                        .collect(),
                    defaults: defaults.clone(),
                    channel_types: channel_types.clone(),
                    min_values: *min_values,
                    max_values: *max_values,
                },
                Row::Unknown => CardRow::Unknown,
            })
            .collect(),
    }
}

/// An embed as Icebreak shows it, its mentions written as names.
pub(in super::super) fn chat_embed(
    names: &Names,
    server: Option<&icebreak_discord_proto::ready::Server>,
    embed: &icebreak_discord_proto::embed::Embed,
) -> Embed {
    let text = |text: &Option<String>| text.clone().unwrap_or_default();
    Embed {
        color: embed.color,
        provider: text(&embed.provider),
        author: text(&embed.author),
        title: text(&embed.title),
        url: text(&embed.url),
        description: embed
            .description
            .as_deref()
            .map(|description| names.render(server, description))
            .unwrap_or_default(),
        fields: embed
            .fields
            .iter()
            .map(|field| EmbedField {
                name: field.name.clone(),
                value: names.render(server, &field.value),
                inline: field.inline,
            })
            .collect(),
        footer: text(&embed.footer),
        video: embed.video,
    }
}

pub(in super::super) fn chat_member(member: ListedMember) -> ChatMember {
    ChatMember {
        bot: member.bot,
        id: member.user_id,
        name: member.name,
        username: member.username,
        role: Role::Member,
        avatar: Some(member.avatar),
        decoration: member.decoration,
        nameplate: member.nameplate.map(Into::into),
        style: member.style.map(|style| Arc::new(style.into())),
        group: Some(member.group),
        group_icon: member.group_icon,
        role_icon: member.role_icon,
        presence: Some(discord::presence(member.presence)),
        color: member.color,
        color_end: member.color_end,
        activity: member.activity,
        activities: member.activities,
        roles: member.roles,
        timed_out_until: member.timed_out_until,
        tag: discord::server_tag(member.tag),
        boosting_since: member.boosting_since,
    }
}

pub(in super::super) fn publish(
    channel: &mut OpenChannel,
    discord: &Discord,
    done: &UnboundedSender<Done>,
    events: &UnboundedSender<Event>,
) {
    // The timeline stays as it is while the messages around one jumped to
    // are on their way.
    if channel.focusing || !channel.loaded {
        return;
    }
    let messages = channel.publish(discord, done);
    let _ = events.send(Event::Room(RoomEvent::Timeline {
        room: channel.room.clone(),
        messages,
    }));
}

/// Publishes the channel's timeline only when at least one row changed.
pub(in super::super) fn publish_if_changed(
    channel: &mut OpenChannel,
    discord: &Discord,
    done: &UnboundedSender<Done>,
    events: &UnboundedSender<Event>,
) {
    if channel.focusing || !channel.loaded {
        return;
    }
    if let Some(messages) = channel.publish_if_changed(discord, done) {
        let _ = events.send(Event::Room(RoomEvent::Timeline {
            room: channel.room.clone(),
            messages,
        }));
    }
}

/// The Discord message id of a sent message's timeline item.
pub(in super::super) fn sent_id(item: &str) -> Option<&str> {
    item.strip_prefix("d:")
}
