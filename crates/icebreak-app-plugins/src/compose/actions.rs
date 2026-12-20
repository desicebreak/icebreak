//! What a plugin does to what is being written: sending, editing, drafts and stickers.

use super::*;

#[doc(hidden)]
pub trait PluginsComposeActions {
    /// The send path's interception: hands a composer's draft to the
    /// `message.pre_send` chain, before any of the send itself is composed.
    ///
    /// `None` leaves the send exactly as it was, which is what a build
    /// without plugins, a run without one enabled, and a chain that answered
    /// without changing anything all do.
    fn plugins_send(&mut self, room: &str) -> Option<Vec<AppEffect>>;
    /// The edit path's interception: hands an edit's text to the
    /// `message.pre_edit` chain, before any of the edit itself is composed.
    ///
    /// `None` leaves the edit exactly as it was, which is what a build without
    /// plugins, a run without one enabled, and a chain that answered without
    /// changing anything all do. An edit has its own chain and its own answer:
    /// a `Changed` draft replaces the text the person is editing, and a held
    /// chain keeps the edit back until it answers rather than sending it.
    #[cfg(feature = "plugins")]
    fn plugins_edit(&mut self) -> Option<Vec<AppEffect>>;
    /// Carries out what a chain decided about an edit.
    ///
    /// Separate from [`Self::plugins_edit`], as [`Self::plugins_answer`] is
    /// from [`Self::plugins_send`], so that the answer can be replayed without
    /// a bridge: a `Changed` draft has already replaced the edit's text, and a
    /// hold leaves the edit where it is until the answer comes.
    fn plugins_edit_answer(&mut self, decided: PreSend) -> Option<Vec<AppEffect>>;
    /// The draft a hook sees: the composer's text as the person typed it,
    /// before its mentions are wired and its `@silent` taken off; while a
    /// plugin asked for them, the custom emoji in it this account can't use
    /// written as Discord's markup and named ([`Draft::locked_emoji`]).
    fn plugins_draft(&self, room: &str) -> Draft;
    /// While a plugin asked for the emoji this account can't use
    /// (`ui.picker_options` `locked_emoji`): those `draft`'s text names,
    /// written in it as Discord's `<:name:id>` and listed, with what the
    /// room allows of links and files. FakeNitro's pre-send listener reads
    /// the same of Discord's message: its `validNonShortcutEmojis` and the
    /// channel's permissions.
    fn plugins_locked_facts(&self, draft: &mut Draft);
    /// `text`, as the composer writes custom emoji (`:name:`), with those
    /// this account can't use in `room` but the composer offers
    /// ([`Application::chat_emoji_sets_for`]) as Discord's `<:name:id>`
    /// (`<a:name:id>`), and each of them. A name an emoji usable there has
    /// too stays that one's, as the send wires it. Nothing unless a plugin
    /// asked for them.
    fn locked_emoji_in(&self, room: &str, text: &str) -> (String, Vec<LockedEmoji>);
    /// A sticker this account can't send where it is, picked while a plugin
    /// asked for such stickers (`ui.picker_options` `locked_stickers`): it
    /// goes through the `message.pre_send` chain as a draft carrying it
    /// ([`Draft::stickers`], [`Draft::locked_stickers`]), as Discord's
    /// client runs FakeNitro's pre-send listener on a sticker's
    /// `stickerIds`. The answer is sent by [`Self::plugins_sticker_answer`];
    /// the composer's own text stays where it is.
    fn plugins_send_sticker(&mut self, room: String, sticker: LockedSticker) -> Vec<AppEffect>;
    /// Carries out what a chain decided about a picked sticker: separate from
    /// [`Self::plugins_send_sticker`], as [`Self::plugins_answer`] is from
    /// [`Self::plugins_send`], so that the answer can be replayed without a
    /// bridge.
    fn plugins_sticker_decided(&mut self, room: String, decision: PreSend) -> Vec<AppEffect>;
    /// What a chain's answer says of a reply's ping: the reply bar's switch
    /// as the answer has it, so the send carries it.
    fn plugins_reply_ping(&mut self, room: &str, draft: &Draft);
    /// Carries out what a chain decided about a send.
    ///
    /// Separate from [`Self::plugins_send`] so that the answer can be replayed
    /// without a bridge: the helper is another process, and this half is what
    /// the application does with what it says.
    fn plugins_answer(&mut self, room: &str, decision: PreSend) -> Option<Vec<AppEffect>>;
    /// The `typing.pre_send` chain, asked before a typing indicator goes.
    ///
    /// True when a plugin may withhold it: the indicator then goes when the
    /// chain answers, as [`Notice::Typing`], so the composer never waits on a
    /// plugin. A chain that runs out of time lets it go, as every hook does.
    fn plugins_typing(&mut self, room: &str) -> bool;
}
impl PluginsComposeActions for Application {
    fn plugins_send(&mut self, room: &str) -> Option<Vec<AppEffect>> {
        // A preview has no account and no helper to ask, and a plugin system
        // with nothing intercepting has nothing to ask either. A send a plugin
        // asked for isn't intercepted: the chain is for what the person wrote.
        if self.state.preview || !self.plugins_on() || self.plugin_sending {
            return None;
        }
        if !self
            .state
            .plugins
            .as_ref()
            .is_some_and(|plugins| plugins.intercepts_sends())
        {
            return None;
        }
        let draft = self.plugins_draft(room);
        let decision = self.state.plugins.as_mut()?.pre_send(draft);
        self.plugins_answer(room, decision)
    }

    #[cfg(feature = "plugins")]
    fn plugins_edit(&mut self) -> Option<Vec<AppEffect>> {
        // A preview has no account and no helper to ask, and a plugin system
        // with nothing intercepting has nothing to ask either. An edit a plugin
        // asked for isn't intercepted: the chain is for what the person wrote.
        if self.state.preview || !self.plugins_on() || self.plugin_sending {
            return None;
        }
        if !self
            .state
            .plugins
            .as_ref()
            .is_some_and(|plugins| plugins.intercepts_sends())
        {
            return None;
        }
        let edit = self.state.edit.clone()?;
        let mut draft = Draft {
            room: edit.room.clone(),
            body: edit.text,
            // An edit is its own field, apart from a reply the composer has
            // open, so the chain sees no reply to keep.
            reply_to: None,
            attachments: Vec::new(),
            reply_ping: None,
            ..Default::default()
        };
        self.plugins_locked_facts(&mut draft);
        let decided = self.state.plugins.as_mut()?.pre_edit(draft);
        self.plugins_edit_answer(decided)
    }

    fn plugins_edit_answer(&mut self, decided: PreSend) -> Option<Vec<AppEffect>> {
        match decided {
            PreSend::Send(draft) => {
                if let Some(edit) = self.state.edit.as_mut() {
                    edit.text = draft.body;
                }
                None
            }
            PreSend::Held { id } => {
                let edit = self.state.edit.as_ref()?;
                self.pending_send = Some(Box::new(PendingSend {
                    id,
                    room: edit.room.clone(),
                    kind: PendingKind::Edit {
                        item: edit.item.clone(),
                    },
                }));
                self.state.sending = Some(edit.room.clone());
                Some(Vec::new())
            }
        }
    }

    fn plugins_draft(&self, room: &str) -> Draft {
        let mut draft = Draft {
            room: room.to_owned(),
            body: self.state.drafts.get(room).cloned().unwrap_or_default(),
            reply_to: match self.state.compose.get(room) {
                Some(Compose::Reply { item, .. }) => Some(item.clone()),
                _ => None,
            },
            // A hook changes text; files are `attachment.pre_upload`'s, and
            // they stay with the composer until the send they belong to.
            attachments: Vec::new(),
            reply_ping: match self.state.compose.get(room) {
                Some(Compose::Reply { ping, .. }) => Some(*ping),
                _ => None,
            },
            ..Draft::default()
        };
        self.plugins_locked_facts(&mut draft);
        draft
    }

    fn plugins_locked_facts(&self, draft: &mut Draft) {
        if !draft.body.contains(':') {
            return;
        }
        let (body, locked) = self.locked_emoji_in(&draft.room, &draft.body);
        if locked.is_empty() {
            return;
        }
        draft.body = body;
        draft.locked_emoji = locked;
        self.plugins_room_facts(draft);
    }

    fn locked_emoji_in(&self, room: &str, text: &str) -> (String, Vec<LockedEmoji>) {
        let none = || (text.to_owned(), Vec::new());
        if !self.unlocks_emoji() || Network::of(room) != Network::Discord {
            return none();
        }
        #[cfg(feature = "discord")]
        if let Some(snapshot) = &self.discord {
            let usable = self.emoji_rule(Some(room));
            let here = icebreak_app_state::discord::parse_room(room).map(|(guild, _)| guild);
            let mut servers: Vec<_> = snapshot.servers.iter().collect();
            servers.sort_by_key(|server| Some(server.id.as_str()) != here);
            let usable_names: std::collections::HashSet<&str> = servers
                .iter()
                .flat_map(|server| server.emojis.iter().map(move |emoji| (server, emoji)))
                .filter(|(server, emoji)| usable(&server.id, emoji))
                .map(|(_, emoji)| emoji.name.as_str())
                .collect();
            let (locked, sources): (Vec<icebreak_app_state::chat::CustomEmoji>, Vec<&str>) =
                servers
                    .iter()
                    .flat_map(|server| server.emojis.iter().map(move |emoji| (server, emoji)))
                    .filter(|(server, emoji)| {
                        !usable(&server.id, emoji) && !usable_names.contains(emoji.name.as_str())
                    })
                    .map(|(server, emoji)| {
                        (
                            icebreak_app_state::chat::CustomEmoji {
                                text: format!(":{}:", emoji.name),
                                id: emoji.id.clone(),
                                animated: emoji.animated,
                                usable: true,
                                picture: String::new(),
                            },
                            server.id.as_str(),
                        )
                    })
                    .unzip();
            if locked.is_empty() {
                return none();
            }
            let wired = icebreak_app_state::chat::wire_emoji(text, &locked);
            if wired == text {
                return none();
            }
            let mut named: Vec<LockedEmoji> = Vec::new();
            for (emoji, server) in locked.into_iter().zip(sources) {
                let name = emoji.text.trim_matches(':');
                if named.len() < Draft::MAX_LOCKED
                    && !named.iter().any(|known| known.id == emoji.id)
                    && wired.contains(&format!(":{name}:{}>", emoji.id))
                {
                    named.push(LockedEmoji {
                        id: emoji.id,
                        name: name.to_owned(),
                        animated: emoji.animated,
                        server: server.to_owned(),
                    });
                }
            }
            return (wired, named);
        }
        none()
    }

    fn plugins_send_sticker(&mut self, room: String, sticker: LockedSticker) -> Vec<AppEffect> {
        let mut draft = Draft {
            room: room.clone(),
            body: String::new(),
            reply_to: match self.state.compose.get(&room) {
                Some(Compose::Reply { item, .. }) => Some(item.clone()),
                _ => None,
            },
            reply_ping: match self.state.compose.get(&room) {
                Some(Compose::Reply { ping, .. }) => Some(*ping),
                _ => None,
            },
            stickers: Some(vec![sticker.id.clone()]),
            locked_stickers: vec![sticker],
            ..Draft::default()
        };
        self.plugins_room_facts(&mut draft);
        let intercepts = !self.state.preview
            && self.plugins_on()
            && self
                .state
                .plugins
                .as_ref()
                .is_some_and(|plugins| plugins.intercepts_sends());
        let decision = match self.state.plugins.as_mut() {
            Some(plugins) if intercepts => plugins.pre_send(draft),
            _ => PreSend::Send(draft),
        };
        self.plugins_sticker_decided(room, decision)
    }

    fn plugins_sticker_decided(&mut self, room: String, decision: PreSend) -> Vec<AppEffect> {
        let compose = self.state.compose.get(&room).cloned();
        match decision {
            PreSend::Send(draft) => self.plugins_sticker_answer(room, draft, compose),
            // The answer comes as [`Notice::SendReady`] under this id;
            // `sending` keeps the room's next message behind it, and nothing
            // of the composer's is taken.
            PreSend::Held { id } => {
                self.pending_send = Some(Box::new(PendingSend {
                    id,
                    room: room.clone(),
                    kind: PendingKind::Sticker { compose },
                }));
                self.state.sending = Some(room);
                self.state.notice = None;
                vec![]
            }
        }
    }

    fn plugins_reply_ping(&mut self, room: &str, draft: &Draft) {
        if let (Some(answered), Some(Compose::Reply { ping, .. })) =
            (draft.reply_ping, self.state.compose.get_mut(room))
        {
            *ping = answered;
        }
    }

    fn plugins_answer(&mut self, room: &str, decision: PreSend) -> Option<Vec<AppEffect>> {
        match decision {
            // Nothing intercepts sends, or the chain is done in one step: the
            // message goes as it always does, carrying whatever the chain made
            // of it. A chain that changed nothing leaves no trace at all.
            PreSend::Send(draft) => {
                self.plugins_reply_ping(room, &draft);
                let typed = self.state.drafts.get(room).cloned().unwrap_or_default();
                if draft.body == typed {
                    return None;
                }
                // The answered text goes out in place of the typed one, and
                // the composer clears as it does after any send: this is what
                // a send that fails keeps, so the person sends what was
                // attempted.
                self.state.drafts.insert(room.to_owned(), draft.body);
                Some(self.send_composed_in(room.to_owned()))
            }
            // Interceptors are running: the composer empties now, so the next
            // message can be written while they think, and the send waits for
            // their answer.
            PreSend::Held { id } => {
                self.pending_send = Some(Box::new(PendingSend {
                    id,
                    room: room.to_owned(),
                    kind: PendingKind::Message {
                        original: self.state.drafts.remove(room).unwrap_or_default(),
                        compose: self.state.compose.get(room).cloned(),
                        files: self.outgoing_files(room),
                    },
                }));
                self.state.sending = Some(room.to_owned());
                self.state.notice = None;
                Some(vec![])
            }
        }
    }

    fn plugins_typing(&mut self, room: &str) -> bool {
        /// As often as the indicator itself goes out: Discord shows one for
        /// ten seconds, and Icebreak sends it again after eight.
        const ASK_AGAIN: std::time::Duration = std::time::Duration::from_secs(8);
        if self.state.preview || !self.plugins_on() {
            return false;
        }
        // Within that, what the chain answered for this room still stands: it
        // sent the indicator itself or withheld it, and either way nothing
        // should go out for the next keystroke. Asking on every key was a
        // round trip to the helper per character typed.
        let now = std::time::Instant::now();
        if let Some((asked, at)) = &self.plugin_typing
            && asked == room
            && now.duration_since(*at) < ASK_AGAIN
        {
            return true;
        }
        let held = self
            .state
            .plugins
            .as_mut()
            .and_then(|plugins| plugins.typing(room))
            .is_some();
        self.plugin_typing = held.then(|| (room.to_owned(), now));
        held
    }
}
