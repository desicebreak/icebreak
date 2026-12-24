use super::*;

impl OpenChannel {
    /// A loaded message as the timeline shows it, with `id` for its row.
    /// Previews it lacks go in `wanted`.
    #[expect(
        clippy::too_many_arguments,
        reason = "internal helper borrowing publish-scoped snapshot, names guard, and precomputed thread link"
    )]
    pub(super) fn render(
        &self,
        names: &Names,
        snapshot: &Snapshot,
        server: Option<&MarkedServer>,
        thread: Option<ThreadLink>,
        message: &Message,
        id: String,
        wanted: &mut Vec<String>,
    ) -> ChatMessage {
        let me = snapshot.user_id.as_deref().unwrap_or_default();
        let own = message.author_id == me;
        let (author, avatar) = message_author_with(names, Some(&self.guild), message);
        let marks = server.map(|server| &*server.marks);
        let server = server.map(|server| &*server.server);
        let Rendered {
            body,
            mentions,
            marks: text_marks,
            emoji,
        } = rendered_with(names, server, &message.content);
        let guild = guild_id(Some(&self.guild));
        let notice = chat_notice(names, guild, server, message);
        let body = match notice
            .as_ref()
            .map(|notice| notice.text.as_str())
            .or(message.system.as_deref())
        {
            Some(system) => system_body(&author, system),
            None => body,
        };
        let attachments = message
            .attachments
            .iter()
            .map(|attachment| {
                let mut preview_of = |url: &String| match self.pictures.get(url) {
                    Some(picture) => Some(picture.clone()),
                    None => {
                        if !self.visible.contains(&message.order()) {
                            return None;
                        }
                        if let Some(picture) = self
                            .previews
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .get(url)
                        {
                            return Some(Some(picture));
                        }
                        wanted.push(url.clone());
                        None
                    }
                };
                let mut preview = attachment.preview_url.as_ref().and_then(&mut preview_of);
                // A GIF's video that can't be shown gives way to its picture.
                if matches!(preview, Some(None))
                    && let Some(still) = &attachment.still_url
                {
                    preview = preview_of(still);
                }
                Attachment {
                    name: attachment.name.clone(),
                    size: attachment.size,
                    image: attachment.image && attachment.preview_url.is_some(),
                    dimensions: attachment.dimensions,
                    preview_failed: matches!(preview, Some(None)),
                    preview: preview.flatten(),
                    placement: match attachment.shown {
                        Shown::Message => Placement::Message,
                        Shown::Embed(index) | Shown::Poster(index) => Placement::Embed(index),
                        Shown::Thumbnail(index) => Placement::Thumbnail(index),
                        Shown::Sticker => Placement::Sticker,
                        Shown::Component(slot) => Placement::Component(slot),
                    },
                    from_embed: attachment.from_embed,
                    spoiler: attachment.spoiler,
                    video: attachment.video_url.is_some(),
                    audio: attachment.audio,
                    gif: super::gifs::favorite_gif(attachment),
                    url: Some(
                        attachment
                            .link_url
                            .clone()
                            .unwrap_or_else(|| attachment.url.clone()),
                    ),
                    description: attachment.description.clone(),
                }
            })
            .collect();
        let embeds = message
            .embeds
            .iter()
            .map(|embed| chat_embed(names, server, embed))
            .collect();
        let cards = message
            .components
            .iter()
            .map(|card| chat_card(names, server, card))
            .collect();
        let reply = message.reply.as_ref().map(|reply| match reply {
            DiscordReply::Message {
                id,
                author_id,
                author,
                webhook,
                content,
                has_image,
            } => {
                let (body, emoji) = reply_snippet(names, server, content);
                let (author, avatar) = author_with(
                    names,
                    Some(&self.guild),
                    author_id,
                    author,
                    webhook.as_deref(),
                );
                Reply {
                    author,
                    avatar: Some(avatar),
                    body,
                    has_image: *has_image,
                    emoji,
                    item: Some(format!("d:{id}")),
                    color: server
                        .and_then(|server| server.color(names.roles(&server.id, author_id))),
                    tag: discord::server_tag(names.server_tag(author_id).cloned()),
                }
            }
            DiscordReply::Deleted => Reply {
                body: "The original message was deleted.".into(),
                ..Default::default()
            },
            DiscordReply::Unknown { id } => Reply {
                body: if id.is_empty() || self.originals.get(id) == Some(&true) {
                    "The original message couldn't be loaded."
                } else {
                    "Loading the original message..."
                }
                .into(),
                item: (!id.is_empty()).then(|| format!("d:{id}")),
                ..Default::default()
            },
        });
        let timestamp = message.timestamp();
        let ordinary = message.system.is_none();
        // An answer only this account sees can only be dismissed, as in
        // Discord's client: Discord has no copy to reply to, react to, pin
        // or delete.
        let shared = !message.ephemeral;
        let has_embeds = !message.embeds.is_empty()
            || message.components.iter().any(|card| card.from_embed)
            || message
                .attachments
                .iter()
                .any(|attachment| attachment.from_embed);
        // Discord's client offers to remove embeds only from a message that
        // keeps something else: its text, stickers, components or a poll.
        let keeps_more = !message.content.is_empty()
            || message.components.iter().any(|card| !card.from_embed)
            || message.poll.is_some()
            || message
                .attachments
                .iter()
                .any(|attachment| attachment.shown == Shown::Sticker);
        let may_suppress = match self.rendered_with.deletes {
            icebreak_discord_proto::ready::Deletes::Any => true,
            icebreak_discord_proto::ready::Deletes::Own => own,
            icebreak_discord_proto::ready::Deletes::None => false,
        };
        let roles = server.map(|server| names.roles(&server.id, &message.author_id));
        ChatMessage {
            id,
            item: format!("d:{}", message.id),
            application_id: message.application_id.clone(),
            interaction: message
                .interaction
                .as_ref()
                .map(|interaction| interaction.id.clone()),
            used: used_command(names, Some(&self.guild), server, message).map(Box::new),
            flags: message.flags,
            author,
            sender: discord::sender_id(&message.author_id),
            spoilers: true,
            avatar: Some(avatar),
            decoration: names.decoration(guild, &message.author_id),
            style: names
                .style(guild, &message.author_id)
                .map(|style| Arc::new(style.into())),
            color: server
                .zip(roles)
                .and_then(|(server, roles)| server.color(roles)),
            color_end: server
                .zip(roles)
                .and_then(|(server, roles)| server.gradient(roles)),
            bot: message.bot,
            webhook: message.webhook.is_some(),
            tag: discord::server_tag(names.server_tag(&message.author_id).cloned()),
            // Discord's client marks a person, not a bot, who joined in the
            // last week, unless the server itself is that new.
            new_member: server.is_some() && !message.bot && {
                let now = icebreak_text::clock::now_ms();
                now.saturating_sub(icebreak_discord_proto::message::snowflake_ms(&self.guild))
                    >= NEW_MEMBER_MS
                    && names
                        .joined_at(&self.guild, &message.author_id)
                        .is_some_and(|joined| now.saturating_sub(joined) < NEW_MEMBER_MS)
            },
            author_timed_out_until: self.moderated_timeout(
                names,
                server.zip(marks),
                me,
                &message.author_id,
                roles,
            ),
            forwarded: message.forwarded,
            forward_origin: message.forward_origin.as_ref().map(|origin| {
                let guild = origin.guild_id.as_deref().unwrap_or(discord::DM_GUILD);
                icebreak_model::chat::ForwardOrigin {
                    room: discord::room_id(guild, &origin.channel_id),
                    item: format!("d:{}", origin.message_id),
                    timestamp: origin.timestamp,
                }
            }),
            body,
            formatted: ordinary,
            time: icebreak_text::clock::time(timestamp),
            timestamp,
            own,
            edited: message.edited,
            deleted: false,
            blocked: snapshot.blocked.contains(&message.author_id),
            ignored: snapshot.ignored.contains(&message.author_id),
            mentions_me: message.highlights_me(me, marks),
            replies_to_me: message.replies_to(me),
            delivery: Delivery::Sent,
            reply,
            reactions: message
                .reactions
                .iter()
                .map(|reaction| Reaction {
                    key: reaction.key.clone(),
                    count: reaction.count,
                    mine: reaction.me,
                })
                .collect(),
            attachments,
            embeds,
            cards,
            mentions,
            marks: text_marks,
            emoji: custom_emoji_with(message, emoji),
            left_out: message.left_out.clone().unwrap_or_default(),
            linked: message.linked.clone(),
            can_reply: ordinary && shared,
            can_edit: own && message.editable,
            can_delete: shared && self.rendered_with.deletes.allow(message, me),
            can_react: ordinary && shared,
            can_forward: message.forwardable && self.rendered_with.may_forward,
            pinned: message.pinned,
            can_pin: ordinary && shared && self.rendered_with.may_pin,
            can_suppress_embeds: shared
                && !message.forwarded
                && has_embeds
                && keeps_more
                && message.flags & icebreak_discord_proto::message::SUPPRESS_EMBEDS == 0
                && may_suppress,
            thread: thread.map(Box::new),
            poll: message.poll.as_ref().map(|poll| chat_poll(poll, own)),
            voice: chat_voice(message),
            notice,
        }
    }

    /// When `author`'s timeout ends, for an account that may time them out;
    /// see [`shown_timeout`]. Their roles are looked up only while they're
    /// timed out.
    fn moderated_timeout(
        &self,
        names: &Names,
        server: Option<(
            &icebreak_discord_proto::ready::Server,
            &icebreak_discord_proto::marked::ServerMarks,
        )>,
        me: &str,
        author: &str,
        roles: Option<&[String]>,
    ) -> Option<u64> {
        let (server, marks) = server.filter(|_| self.rendered_with.moderates)?;
        let until = names.timed_out_until(&self.guild, author)?;
        let roles = roles.unwrap_or_else(|| names.roles(&server.id, author));
        shown_timeout(server, (me, marks.roles.as_slice()), (author, roles), until)
    }

    /// Whether a thread link's name, count, or archived state changed.
    pub(in super::super) fn links_changed(&self, snapshot: &Snapshot) -> bool {
        if !self.rendered.values().any(|row| row.thread.is_some()) {
            return false;
        }
        let server = snapshot
            .servers
            .iter()
            .find(|server| server.id == self.guild)
            .map(|server| &*server.server);
        let thread_map = freshness::thread_map(server, true);
        let names = snapshot.names.read();
        self.rendered.iter().any(|(order, row)| {
            row.thread.is_some()
                && self.shown.messages.get(order).is_some_and(|message| {
                    row.thread.as_deref()
                        != self
                            .thread_link(&names, server, thread_map.as_ref(), message)
                            .as_ref()
                })
        })
    }

    pub(super) fn thread_link(
        &self,
        names: &Names,
        server: Option<&icebreak_discord_proto::ready::Server>,
        thread_map: Option<&freshness::ThreadMap<'_>>,
        message: &Message,
    ) -> Option<ThreadLink> {
        let link = message.thread.as_ref()?;
        let known = thread_map.and_then(|map| map.get(link.id.as_str()).copied());
        let details = known.and_then(|known| known.thread.as_deref());
        let recent = server
            .zip(details.and_then(|details| details.recent.as_deref()))
            .map(|(server, recent)| discord::recent_message(server, names, recent));
        // Its newest message's time, else its start's, which its id holds.
        let last = details
            .map(|details| details.last_message)
            .filter(|&last| last != 0)
            .or_else(|| link.id.parse().ok())
            .unwrap_or_default();
        Some(ThreadLink {
            room: discord::room_id(&self.guild, &link.id),
            name: known.map_or_else(|| link.name.clone(), |known| known.name.clone()),
            // A notice of a thread doesn't carry its count.
            messages: details
                .map(|details| details.messages)
                .or((message.system.is_none()).then_some(link.messages)),
            archived: details.map_or(link.archived, |details| details.archived),
            recent,
            active_ms: discord::snowflake_ms(last),
        })
    }
}
