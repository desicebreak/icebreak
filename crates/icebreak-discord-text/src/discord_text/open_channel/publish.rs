use super::*;

impl OpenChannel {
    /// The channel as Icebreak's timeline. Starts downloading image previews it
    /// lacks. Messages that didn't change since the last time come from
    /// [`OpenChannel::rendered`].
    pub fn publish(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
    ) -> Vec<Arc<ChatMessage>> {
        while self.tasks.try_join_next().is_some() {}
        self.load_originals(discord, done);
        let snapshot = discord.snapshots().borrow().clone();
        let me = snapshot.user_id.clone().unwrap_or_default();
        let server = snapshot
            .servers
            .iter()
            .find(|server| server.id == self.guild)
            .cloned();
        let may_pin = server.as_ref().is_none_or(|server| {
            server.server.channel(&self.channel).is_some_and(|channel| {
                server.channel_permissions(channel, &me, &server.marks.roles)
                    & icebreak_discord_proto::ready::permission::PIN_MESSAGES
                    != 0
            })
        });
        let may_forward = server.as_ref().is_none_or(|server| {
            server
                .server
                .channel(&self.channel)
                .is_some_and(|channel| server.forwards_from(channel, &me, &server.marks.roles))
        });
        let deletes = server.as_ref().map_or(Deletes::Own, |server| {
            server
                .server
                .channel(&self.channel)
                .map_or(Deletes::Own, |channel| {
                    server.deletes(channel, &me, &server.marks.roles)
                })
        });
        // In the server, not the channel, as Discord's client asks before it
        // marks a timed out author (canManageUser).
        let moderates = server.as_ref().is_some_and(|server| {
            server.server_permissions(&me, &server.marks.roles)
                & icebreak_discord_proto::ready::permission::MODERATE_MEMBERS
                != 0
        });
        let rendering = Rendering {
            names: discord.names_version(),
            me: me.clone(),
            blocked: snapshot.blocked.clone(),
            ignored: snapshot.ignored.clone(),
            server: server.clone(),
            may_pin,
            may_forward,
            deletes,
            moderates,
        };
        if !rendering.alike(&self.rendered_with) {
            self.rendered.clear();
        }
        self.rendered_with = rendering;
        let server = server.as_ref();
        let mut wanted = Vec::new();
        // Messages waiting to send show after the newest, not after a window.
        let pending = if self.detached() {
            &[][..]
        } else {
            &self.pending[..]
        };
        let mut rows = Vec::with_capacity(self.shown.messages.len() + pending.len());
        let mut kept = std::mem::take(&mut self.rendered);
        for (order, message) in &self.shown.messages {
            // Its row's id, written out only for a row made anew.
            let (prefix, key) = match &message.nonce {
                Some(nonce) if self.sent.contains(nonce) => ("n:", nonce),
                _ => ("d:", &message.id),
            };
            let row = match kept.remove(order) {
                // A thread it leads to changes apart from the message.
                Some(row)
                    if row.id.strip_prefix(prefix) == Some(key.as_str())
                        && row.thread.as_deref()
                            == self
                                .thread_link(
                                    &snapshot.names,
                                    server.map(|server| &**server),
                                    message,
                                )
                                .as_ref() =>
                {
                    row
                }
                _ => {
                    let id = format!("{prefix}{key}");
                    Arc::new(self.render(discord, &snapshot, server, message, id, &mut wanted))
                }
            };
            self.rendered.insert(*order, Arc::clone(&row));
            rows.push(row);
        }
        let (me_name, me_avatar) = discord.author(Some(&self.guild), &me, "You", None);
        let me_color = server.and_then(|server| discord.color(server, &me));
        // Dressed as the sent message will be, so nothing pops in on send.
        let me_decoration = discord.decoration(Some(&self.guild), &me);
        let me_style = discord
            .style(Some(&self.guild), &me)
            .map(|style| Arc::new(style.into()));
        let me_gradient = server.and_then(|server| discord.gradient(server, &me));
        let me_tag = discord::server_tag(discord.server_tag(&me));
        for pending in pending {
            let Rendered {
                body,
                mentions,
                marks,
                emoji,
            } = rendered(discord, server.map(|server| &**server), &pending.body);
            rows.push(Arc::new(ChatMessage {
                id: format!("n:{}", pending.nonce),
                item: format!("n:{}", pending.nonce),
                author: me_name.clone(),
                sender: discord::sender_id(&me),
                spoilers: true,
                avatar: Some(me_avatar.clone()),
                decoration: me_decoration.clone(),
                style: me_style.clone(),
                color: me_color,
                color_end: me_gradient,
                tag: me_tag.clone(),
                // Sent with its mentions in Discord's form, shown with their names.
                body,
                mentions,
                marks,
                emoji,
                formatted: true,
                own: true,
                delivery: if pending.failed {
                    Delivery::Failed
                } else if pending.files.is_empty() {
                    Delivery::Sending
                } else {
                    Delivery::Uploading(pending.upload_percent)
                },
                reply: pending.reply.as_ref().and_then(|id| {
                    let original = self.message(id.parse().unwrap_or_default())?;
                    let (body, emoji) =
                        reply_snippet(discord, server.map(|server| &**server), &original.content);
                    let (author, avatar) = discord.message_author(Some(&self.guild), original);
                    Some(Reply {
                        author,
                        avatar: Some(avatar),
                        body,
                        has_image: original.has_image(),
                        emoji,
                        item: Some(format!("d:{id}")),
                        color: server.and_then(|server| discord.color(server, &original.author_id)),
                        tag: discord::server_tag(discord.server_tag(&original.author_id)),
                    })
                }),
                attachments: pending
                    .files
                    .iter()
                    .map(|file| Attachment {
                        name: file.name.clone(),
                        size: Some(file.size),
                        image: false,
                        dimensions: None,
                        preview: None,
                        preview_failed: false,
                        placement: Placement::Message,
                        from_embed: false,
                        gif: None,
                        url: None,
                        spoiler: file.spoiler,
                        video: false,
                        audio: false,
                        description: None,
                    })
                    .collect(),
                ..Default::default()
            }));
        }
        for url in wanted {
            self.fetch_picture(discord, done, url);
        }
        rows
    }

    /// A loaded message as the timeline shows it, with `id` for its row.
    /// Previews it lacks go in `wanted`.
    pub(super) fn render(
        &self,
        discord: &Discord,
        snapshot: &Snapshot,
        server: Option<&MarkedServer>,
        message: &Message,
        id: String,
        wanted: &mut Vec<String>,
    ) -> ChatMessage {
        let me = snapshot.user_id.as_deref().unwrap_or_default();
        let own = message.author_id == me;
        let (author, avatar) = discord.message_author(Some(&self.guild), message);
        let marks = server.map(|server| &*server.marks);
        let server = server.map(|server| &*server.server);
        let Rendered {
            body,
            mentions,
            marks: text_marks,
            ..
        } = rendered(discord, server, &message.content);
        let guild =
            (self.guild != icebreak_discord_proto::ready::PRIVATE).then_some(self.guild.as_str());
        let notice = chat_notice(discord, guild, server, message);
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
            .map(|embed| chat_embed(discord, server, embed))
            .collect();
        let cards = message
            .components
            .iter()
            .map(|card| chat_card(discord, server, card))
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
                let (body, emoji) = reply_snippet(discord, server, content);
                let (author, avatar) =
                    discord.author(Some(&self.guild), author_id, author, webhook.as_deref());
                Reply {
                    author,
                    avatar: Some(avatar),
                    body,
                    has_image: *has_image,
                    emoji,
                    item: Some(format!("d:{id}")),
                    color: server.and_then(|server| discord.color(server, author_id)),
                    tag: discord::server_tag(discord.server_tag(author_id)),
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
        ChatMessage {
            id,
            item: format!("d:{}", message.id),
            application_id: message.application_id.clone(),
            interaction: message
                .interaction
                .as_ref()
                .map(|interaction| interaction.id.clone()),
            used: used_command(discord, Some(&self.guild), server, message).map(Box::new),
            flags: message.flags,
            author,
            sender: discord::sender_id(&message.author_id),
            spoilers: true,
            avatar: Some(avatar),
            decoration: discord.decoration(Some(&self.guild), &message.author_id),
            style: discord
                .style(Some(&self.guild), &message.author_id)
                .map(|style| Arc::new(style.into())),
            color: server.and_then(|server| discord.color(server, &message.author_id)),
            color_end: server.and_then(|server| discord.gradient(server, &message.author_id)),
            bot: message.bot,
            webhook: message.webhook.is_some(),
            tag: discord::server_tag(discord.server_tag(&message.author_id)),
            // Discord's client marks a person, not a bot, who joined in the
            // last week, unless the server itself is that new.
            new_member: server.is_some() && !message.bot && {
                let now = icebreak_text::clock::now_ms();
                now.saturating_sub(icebreak_discord_proto::message::snowflake_ms(&self.guild))
                    >= NEW_MEMBER_MS
                    && discord
                        .joined_at(&self.guild, &message.author_id)
                        .is_some_and(|joined| now.saturating_sub(joined) < NEW_MEMBER_MS)
            },
            author_timed_out_until: self.moderated_timeout(
                discord,
                server.zip(marks),
                me,
                &message.author_id,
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
            emoji: custom_emoji(message),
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
            thread: self
                .thread_link(&snapshot.names, server, message)
                .map(Box::new),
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
        discord: &Discord,
        server: Option<(
            &icebreak_discord_proto::ready::Server,
            &icebreak_discord_proto::marked::ServerMarks,
        )>,
        me: &str,
        author: &str,
    ) -> Option<u64> {
        let (server, marks) = server.filter(|_| self.rendered_with.moderates)?;
        let until = discord.timed_out_until(&self.guild, author)?;
        let roles = discord.roles(&self.guild, author);
        shown_timeout(
            server,
            (me, marks.roles.as_slice()),
            (author, &roles[..]),
            until,
        )
    }

    /// Whether the list of accounts whose messages are collapsed changed.
    pub(in super::super) fn message_visibility_changed(&self, snapshot: &Snapshot) -> bool {
        let previous = &self.rendered_with;
        (!Arc::ptr_eq(&previous.ignored, &snapshot.ignored) && previous.ignored != snapshot.ignored)
            || (!Arc::ptr_eq(&previous.blocked, &snapshot.blocked)
                && previous.blocked != snapshot.blocked)
    }

    /// Whether a thread link's name, count, or archived state changed.
    pub(in super::super) fn links_changed(&self, snapshot: &Snapshot) -> bool {
        let server = snapshot
            .servers
            .iter()
            .find(|server| server.id == self.guild)
            .map(|server| &*server.server);
        self.rendered.iter().any(|(order, row)| {
            row.thread.is_some()
                && self.shown.messages.get(order).is_some_and(|message| {
                    row.thread.as_deref()
                        != self.thread_link(&snapshot.names, server, message).as_ref()
                })
        })
    }

    fn thread_link(
        &self,
        names: &icebreak_discord_api::service::SharedNames,
        server: Option<&icebreak_discord_proto::ready::Server>,
        message: &Message,
    ) -> Option<ThreadLink> {
        let link = message.thread.as_ref()?;
        let known =
            server.and_then(|server| server.threads.iter().find(|known| known.id == link.id));
        let details = known.and_then(|known| known.thread.as_deref());
        let recent = server
            .zip(details.and_then(|details| details.recent.as_deref()))
            .map(|(server, recent)| discord::recent_message(server, &names.read(), recent));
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
