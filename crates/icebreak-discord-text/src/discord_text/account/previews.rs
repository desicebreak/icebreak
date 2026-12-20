use super::*;
use icebreak_protocol::chat::{VerificationAnswer, VerificationField, VerificationForm};

/// Forum posts' first messages from Discord, by room id, as their cards
/// show them.
pub(super) fn post_starters(
    server: &icebreak_discord_proto::ready::Server,
    names: &icebreak_discord_proto::message::Names,
    starters: &icebreak_discord_api::service::Starters,
) -> icebreak_model::chat::PostStarters {
    starters
        .iter()
        .map(|(post, starter)| {
            (
                discord::room_id(&server.id, post),
                starter
                    .as_ref()
                    .map(|starter| discord::post_starter(server, names, starter)),
            )
        })
        .collect()
}

/// The places used as [`ExpressionEvent::PlacesUsed`] carries them.
pub(in super::super) fn places_used(
    places: Vec<(String, icebreak_discord_proto::frecency::Uses)>,
) -> Vec<(String, icebreak_model::chat::PlaceUses)> {
    places
        .into_iter()
        .map(|(id, uses)| {
            let uses = icebreak_model::chat::PlaceUses {
                total: uses.total,
                recent: uses.recent,
            };
            (id, uses)
        })
        .collect()
}

/// The favourite and used emoji, as the application keeps them.
pub(in super::super) fn emojis(
    emojis: icebreak_discord_proto::frecency::Emojis,
) -> icebreak_model::chat::DiscordEmojis {
    icebreak_model::chat::DiscordEmojis {
        favorites: emojis.favorites,
        used: emojis.used.map(places_used),
        reactions: emojis.reactions.map(places_used),
        sticker_favorites: emojis.sticker_favorites,
        stickers_used: emojis.stickers_used.map(places_used),
    }
}

/// What an invite shows, as the application keeps it.
pub(super) fn invite_preview(preview: &icebreak_discord_proto::invite::Preview) -> InvitePreview {
    InvitePreview {
        code: preview.code.clone(),
        server: discord::server_id(&preview.guild),
        name: preview.name.clone(),
        icon: preview.icon.clone(),
        room: discord::room_id(&preview.guild, &preview.channel),
        channel: preview.channel_name.clone(),
        channel_type: preview.channel_type,
        voice: preview.voice(),
        members: preview.members,
        online: preview.online,
    }
}

pub(super) fn event_preview(
    preview: &icebreak_discord_proto::scheduled_event::Preview,
) -> EventPreview {
    EventPreview {
        event: preview.id.clone(),
        guild: preview.guild.clone(),
        name: preview.name.clone(),
        description: preview.description.clone(),
        starts_at: unix_seconds(&preview.starts_at),
        ends_at: preview.ends_at.as_deref().map(unix_seconds),
        room: preview
            .channel
            .as_deref()
            .map(|channel| discord::room_id(&preview.guild, channel)),
        location: preview.location.clone(),
        creator: preview.creator.clone(),
        interested_count: preview.interested_count,
        active: preview.active,
        over: preview.over,
        interested: preview.interested,
    }
}

/// A Discord timestamp in Unix seconds; 0 for one Discord wrote oddly.
pub(super) fn unix_seconds(timestamp: &str) -> u64 {
    chrono::DateTime::parse_from_rfc3339(timestamp)
        .map(|time| u64::try_from(time.timestamp()).unwrap_or_default())
        .unwrap_or_default()
}

pub(super) fn gift_preview(preview: icebreak_discord_proto::gift::Preview) -> GiftPreview {
    GiftPreview {
        name: preview.name,
        plan: preview.plan,
        gifter: preview.gifter,
        redeemed: preview.redeemed,
        spent: preview.spent,
        in_discord: preview.in_discord,
    }
}

pub(super) fn oauth_preview(
    query: &str,
    preview: &icebreak_discord_proto::oauth::Preview,
    request: &icebreak_discord_proto::oauth::Request,
) -> OAuthPreview {
    OAuthPreview {
        query: query.to_owned(),
        name: preview.name.clone(),
        about: preview.about.clone(),
        icon: preview.icon.clone(),
        bot: preview.bot.clone(),
        wants: request
            .scopes
            .iter()
            .filter_map(|scope| icebreak_discord_proto::oauth::scope_wants(scope))
            .collect(),
        permissions: request.permissions,
        controls_client: request.controls_client(),
        authorized: preview.authorized,
        redirect: preview.redirect_uri.clone(),
        guild_install: request.guild_install(),
        guild_locked: request.guild_locked,
        wanted_guild: request.guild.clone(),
        guilds: preview
            .guilds
            .iter()
            .map(|guild| OAuthGuild {
                id: guild.id.clone(),
                name: guild.name.clone(),
                icon: guild.icon.clone(),
                can_add: guild.can_add,
            })
            .collect(),
    }
}

/// Fetches the Activity panel's feed, retrying as Discord's client does, and
/// says when to ask again if the feed doesn't leave that to Discord.
pub(super) async fn activity_feed(discord: Discord, events: UnboundedSender<Event>) {
    let mut retries = [1, 2, 4, 8].into_iter();
    let feed = loop {
        match discord.activity_feed().await {
            Ok(feed) => break feed,
            Err(error) => {
                tracing::warn!(%error, "could not fetch the Discord activity feed");
                let Some(minutes) = retries.next() else {
                    let _ = events.send(Event::People(PeopleEvent::ActivityFeed(Arc::default())));
                    return;
                };
                tokio::time::sleep(Duration::from_secs(minutes * 60)).await;
            }
        }
    };
    drop(discord);
    let _ = events.send(Event::People(PeopleEvent::ActivityFeed(feed.entries)));
    if feed.stale_after_ms.is_none() {
        let wait = feed.wait_ms.unwrap_or(FEED_WAIT_MS).max(FEED_LEAST_WAIT_MS);
        tokio::time::sleep(Duration::from_millis(wait)).await;
        let _ = events.send(Event::People(PeopleEvent::ActivityFeedDue));
    }
}

/// How long until asking again when Discord doesn't say, in milliseconds.
pub(super) const FEED_WAIT_MS: u64 = 5 * 60 * 1000;
/// The least wait however Discord answers, in milliseconds.
pub(super) const FEED_LEAST_WAIT_MS: u64 = 60 * 1000;

pub(super) fn to_chat_verification(
    form: icebreak_discord_proto::onboarding::VerificationForm,
) -> VerificationForm {
    use icebreak_discord_proto::onboarding::{
        VerificationKind as DKind, VerificationResponse as DResp,
    };
    VerificationForm {
        version: form.version,
        description: form.description,
        fields: form
            .fields
            .into_iter()
            .map(|field| VerificationField {
                kind: match field.kind {
                    DKind::Terms => icebreak_protocol::chat::VerificationKind::Terms,
                    DKind::TextInput => icebreak_protocol::chat::VerificationKind::TextInput,
                    DKind::Paragraph => icebreak_protocol::chat::VerificationKind::Paragraph,
                    DKind::MultipleChoice => {
                        icebreak_protocol::chat::VerificationKind::MultipleChoice
                    }
                    DKind::Other(other) => icebreak_protocol::chat::VerificationKind::Other(other),
                },
                label: field.label,
                required: field.required,
                values: field.values,
                choices: field.choices,
                answer: field.response.map(|response| match response {
                    DResp::Terms(agreed) => VerificationAnswer::Terms(agreed),
                    DResp::Text(text) => VerificationAnswer::Text(text),
                    DResp::Choice(choice) => VerificationAnswer::Choice(choice),
                }),
            })
            .collect(),
    }
}

pub(super) fn to_discord_verification_field(
    field: VerificationField,
) -> icebreak_discord_proto::onboarding::VerificationField {
    use icebreak_discord_proto::onboarding::{
        VerificationKind as DKind, VerificationResponse as DResp,
    };
    icebreak_discord_proto::onboarding::VerificationField {
        kind: match field.kind {
            icebreak_protocol::chat::VerificationKind::Terms => DKind::Terms,
            icebreak_protocol::chat::VerificationKind::TextInput => DKind::TextInput,
            icebreak_protocol::chat::VerificationKind::Paragraph => DKind::Paragraph,
            icebreak_protocol::chat::VerificationKind::MultipleChoice => DKind::MultipleChoice,
            icebreak_protocol::chat::VerificationKind::Other(other) => DKind::Other(other),
        },
        label: field.label,
        required: field.required,
        values: field.values,
        choices: field.choices,
        response: field.answer.map(|answer| match answer {
            VerificationAnswer::Terms(agreed) => DResp::Terms(agreed),
            VerificationAnswer::Text(text) => DResp::Text(text),
            VerificationAnswer::Choice(choice) => DResp::Choice(choice),
        }),
    }
}
