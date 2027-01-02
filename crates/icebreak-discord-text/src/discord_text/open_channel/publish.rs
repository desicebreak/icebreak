use super::*;
use freshness::channel_rights;

impl OpenChannel {
    /// The channel as Icebreak's timeline. Starts downloading image previews it
    /// lacks. Messages that didn't change since the last time come from
    /// [`OpenChannel::rendered`].
    pub fn publish(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
    ) -> Vec<Arc<ChatMessage>> {
        self.publish_inner(discord, done, false)
            .expect("publish always returns rows")
    }

    /// Like [`Self::publish`], but returns `None` without allocating a timeline
    /// when every rendered row is still current (for example after a global
    /// `names_version` bump that touched nobody in this channel).
    pub(in super::super) fn publish_if_changed(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
    ) -> Option<Vec<Arc<ChatMessage>>> {
        self.publish_inner(discord, done, true)
    }

    fn publish_inner(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        only_if_changed: bool,
    ) -> Option<Vec<Arc<ChatMessage>>> {
        while self.tasks.try_join_next().is_some() {}
        if !only_if_changed {
            self.load_originals(discord, done);
        }
        let snapshot = discord.snapshots().borrow().clone();
        let me = snapshot.user_id.clone().unwrap_or_default();
        let server = snapshot
            .servers
            .iter()
            .find(|server| server.id == self.guild)
            .cloned();
        let (may_pin, may_forward, deletes, moderates) =
            channel_rights(server.as_ref(), &self.channel, &me);
        let mut wanted = Vec::new();
        let rows = discord.with_names(|names| {
            let rendering = Rendering {
                names: names.version(),
                me: me.clone(),
                blocked: snapshot.blocked.clone(),
                ignored: snapshot.ignored.clone(),
                server: server.clone(),
                may_pin,
                may_forward,
                deletes,
                moderates,
            };
            let names_changed = rendering.names != self.rendered_with.names;
            let alike_except_names = rendering.alike_except_names(&self.rendered_with);
            if !alike_except_names {
                self.rendered.clear();
            }
            self.rendered_with = rendering;
            let server = server.as_ref();
            let server_ref = server.map(|server| &**server);
            let thread_map = freshness::thread_map(
                server_ref,
                self.shown
                    .messages
                    .values()
                    .any(|message| message.thread.is_some()),
            );
            let mut author_cache = (names_changed && alike_except_names).then(|| {
                freshness::AuthorCache::new(&self.guild, server, &me, self.rendered_with.moderates)
            });
            let mut first_changed: Option<(usize, Option<Option<ThreadLink>>)> = None;
            if only_if_changed
                && self.pending.is_empty()
                && self.rendered.len() == self.shown.messages.len()
                && alike_except_names
            {
                for (idx, (order, message)) in self.shown.messages.iter().enumerate() {
                    let (prefix, key) = match &message.nonce {
                        Some(nonce) if self.sent.contains(nonce) => ("n:", nonce),
                        _ => ("d:", &message.id),
                    };
                    let Some(row) = self.rendered.get(order) else {
                        first_changed = Some((idx, None));
                        break;
                    };
                    if row.id.strip_prefix(prefix) != Some(key.as_str()) {
                        first_changed = Some((idx, None));
                        break;
                    }
                    let thread = self.thread_link(names, server_ref, thread_map.as_ref(), message);
                    if row.thread.as_deref() != thread.as_ref()
                        || !author_cache
                            .as_mut()
                            .is_none_or(|cache| cache.row_current(names, message, row))
                    {
                        first_changed = Some((idx, Some(thread)));
                        break;
                    }
                }
                first_changed.as_ref()?;
            }
            // Messages waiting to send show after the newest, not after a window.
            let pending = if self.detached() {
                &[][..]
            } else {
                &self.pending[..]
            };
            let mut rows = Vec::with_capacity(self.shown.messages.len() + pending.len());
            let mut kept = std::mem::take(&mut self.rendered);
            let (verified_prefix, mut changed_thread) = match first_changed {
                Some((idx, thread)) => (Some(idx), thread),
                None => (None, None),
            };
            for (idx, (order, message)) in self.shown.messages.iter().enumerate() {
                if let Some(change_idx) = verified_prefix
                    && idx < change_idx
                    && let Some(row) = kept.remove(order)
                {
                    self.rendered.insert(*order, Arc::clone(&row));
                    rows.push(row);
                    continue;
                }
                // Its row's id, written out only for a row made anew.
                let (prefix, key) = match &message.nonce {
                    Some(nonce) if self.sent.contains(nonce) => ("n:", nonce),
                    _ => ("d:", &message.id),
                };
                let row = if verified_prefix == Some(idx) {
                    let thread = changed_thread.take().unwrap_or_else(|| {
                        self.thread_link(names, server_ref, thread_map.as_ref(), message)
                    });
                    let id = format!("{prefix}{key}");
                    Arc::new(self.render(
                        names,
                        &snapshot,
                        server,
                        thread,
                        message,
                        id,
                        &mut wanted,
                    ))
                } else {
                    match kept.remove(order) {
                        // A thread it leads to changes apart from the message.
                        Some(row) if row.id.strip_prefix(prefix) == Some(key.as_str()) => {
                            let thread =
                                self.thread_link(names, server_ref, thread_map.as_ref(), message);
                            if row.thread.as_deref() == thread.as_ref()
                                && author_cache
                                    .as_mut()
                                    .is_none_or(|cache| cache.row_current(names, message, &row))
                            {
                                row
                            } else {
                                let id = format!("{prefix}{key}");
                                Arc::new(self.render(
                                    names,
                                    &snapshot,
                                    server,
                                    thread,
                                    message,
                                    id,
                                    &mut wanted,
                                ))
                            }
                        }
                        _ => {
                            let thread =
                                self.thread_link(names, server_ref, thread_map.as_ref(), message);
                            let id = format!("{prefix}{key}");
                            Arc::new(self.render(
                                names,
                                &snapshot,
                                server,
                                thread,
                                message,
                                id,
                                &mut wanted,
                            ))
                        }
                    }
                };
                self.rendered.insert(*order, Arc::clone(&row));
                rows.push(row);
            }
            if !pending.is_empty() {
                let guild_ref = guild_id(Some(&self.guild));
                let (me_name, me_avatar) = author_with(names, Some(&self.guild), &me, "You", None);
                let me_roles = server_ref.map(|server| names.roles(&server.id, &me));
                let me_color = server_ref
                    .zip(me_roles)
                    .and_then(|(server, roles)| server.color(roles));
                // Dressed as the sent message will be, so nothing pops in on send.
                let me_decoration = names.decoration(guild_ref, &me);
                let me_style = names
                    .style(guild_ref, &me)
                    .map(|style| Arc::new(style.into()));
                let me_gradient = server_ref
                    .zip(me_roles)
                    .and_then(|(server, roles)| server.gradient(roles));
                let me_tag = discord::server_tag(names.server_tag(&me).cloned());
                for pending in pending {
                    let Rendered {
                        body,
                        mentions,
                        marks,
                        emoji,
                    } = rendered_with(names, server_ref, &pending.body);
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
                            let (body, emoji) = reply_snippet(names, server_ref, &original.content);
                            let (author, avatar) =
                                message_author_with(names, Some(&self.guild), original);
                            Some(Reply {
                                author,
                                avatar: Some(avatar),
                                body,
                                has_image: original.has_image(),
                                emoji,
                                item: Some(format!("d:{id}")),
                                color: server_ref.and_then(|server| {
                                    server.color(names.roles(&server.id, &original.author_id))
                                }),
                                tag: discord::server_tag(
                                    names.server_tag(&original.author_id).cloned(),
                                ),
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
                                description: file.description.clone(),
                            })
                            .collect(),
                        ..Default::default()
                    }));
                }
            }
            Some(rows)
        })?;
        for url in wanted {
            self.fetch_picture(discord, done, url);
        }
        Some(rows)
    }

    /// Whether the list of accounts whose messages are collapsed changed.
    pub(in super::super) fn message_visibility_changed(&self, snapshot: &Snapshot) -> bool {
        let previous = &self.rendered_with;
        (!Arc::ptr_eq(&previous.ignored, &snapshot.ignored) && previous.ignored != snapshot.ignored)
            || (!Arc::ptr_eq(&previous.blocked, &snapshot.blocked)
                && previous.blocked != snapshot.blocked)
    }
}
