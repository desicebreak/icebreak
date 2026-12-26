//! A notice from the plugin system, turned into effects.

use super::*;

#[doc(hidden)]
pub trait PluginsEventsActions {
    /// A plugin's name as its manifest gives it, or its id.
    fn plugin_name(&self, plugin: &PluginId) -> String;
    /// [`Effect::Interface`] when the enabled plugins changed what the window
    /// draws since it last built their changes, and nothing otherwise: a
    /// status that only says a plugin went idle costs one hash of the enabled
    /// entries and no manifest read.
    fn plugins_interface_moved(&mut self) -> Option<AppEffect>;
    /// Applies what the plugin system sent, from [`icebreak_protocol::chat::PluginEvent::News`].
    fn plugins_news(&mut self, news: News) -> Vec<AppEffect>;
}
impl PluginsEventsActions for Application {
    fn plugin_name(&self, plugin: &PluginId) -> String {
        self.state
            .plugins
            .as_ref()
            .and_then(|plugins| plugins.name(plugin))
            .unwrap_or_else(|| plugin.to_string())
    }

    fn plugins_interface_moved(&mut self) -> Option<AppEffect> {
        let key = self.state.plugins.as_ref()?.interface_key();
        if key == self.plugin_interface {
            return None;
        }
        self.plugin_interface = key;
        Some(AppEffect::Plugin(Effect::Interface))
    }

    fn plugins_news(&mut self, news: News) -> Vec<AppEffect> {
        match news {
            News::Notice(Notice::SendReady { id, draft }) => {
                self.plugins_send_answer(id, Ok(draft))
            }
            News::Notice(Notice::SendBlocked { id, reason }) => {
                self.plugins_send_answer(id, Err(reason))
            }
            // A call only the application can carry out: it is done here, and
            // the bridge routes the answer back to the original helper. The plugin's
            // instance never waited on the interface.
            // `files.save` waits on a person: its answer comes when the dialog
            // closes, not now.
            News::Notice(Notice::Call {
                plugin,
                call,
                request: icebreak_app_state::plugins::state::AppCall::SaveFile { name, bytes },
            }) => self.plugins_save_file(plugin, call, name, bytes),
            // `files.open` waits on a person too.
            News::Notice(Notice::Call {
                plugin,
                call,
                request: icebreak_app_state::plugins::state::AppCall::OpenFile(open),
            }) => self.plugins_open_file(plugin, call, open),
            // A recording answers its call when it ends.
            News::Notice(Notice::Call {
                plugin,
                call,
                request:
                    icebreak_app_state::plugins::state::AppCall::Record {
                        format,
                        max_seconds,
                    },
            }) => self.plugins_record(plugin, call, format, max_seconds),
            News::Notice(Notice::RecordingEnded { plugin }) => {
                self.plugins_recording_ended(&plugin)
            }
            News::Notice(Notice::Call {
                plugin,
                call,
                request,
            }) => {
                let effects = self.plugins_ask(&plugin, call, request);
                for_plugin(&plugin, effects)
            }
            News::Notice(Notice::Typing { room, .. }) => {
                vec![AppEffect::Backend(Command::Room(RoomCommand::Typing {
                    room,
                    typing: true,
                }))]
            }
            News::Notice(Notice::Attachment { id, name, blocked }) => {
                self.plugins_upload_answered(id, name, blocked)
            }
            // A plugin's sign-in page goes through the leaving dialog, which
            // names the plugin, as any page a plugin opens does.
            // A service whose own server takes the redirect gives the token
            // back by a link or the person's paste: the sign-in's dialog
            // waits under the leaving one with a field for it.
            News::Notice(Notice::SignIn {
                plugin,
                provider,
                url,
                paste,
            }) => {
                let name = self.plugin_name(&plugin);
                if paste {
                    self.state.plugin_sign_in = Some(SignInAsk {
                        plugin: plugin.clone(),
                        name: name.clone(),
                        provider: provider.clone(),
                    });
                }
                vec![AppEffect::ConfirmOpen {
                    url,
                    plugin: format!("{name} ({plugin}), to sign in to {provider}"),
                }]
            }
            News::Notice(Notice::SignInEnded { plugin }) => {
                if self
                    .state
                    .plugin_sign_in
                    .as_ref()
                    .is_some_and(|ask| ask.plugin == plugin)
                {
                    self.state.plugin_sign_in = None;
                }
                vec![AppEffect::Plugin(Effect::Page)]
            }
            // What a plugin's overlay shows: the window draws it over
            // everything, and paces its frames with the ticker.
            News::Notice(Notice::Overlay { plugin, layer }) => {
                match layer {
                    Some(layer) => {
                        if self.state.plugin_overlay_ticker.is_none() {
                            self.state.plugin_overlay_ticker = self
                                .state
                                .plugins
                                .as_mut()
                                .and_then(|plugins| plugins.overlay_ticker());
                        }
                        self.state
                            .plugin_overlays
                            .insert(plugin.to_string(), Arc::new(layer));
                    }
                    None => {
                        self.state.plugin_overlays.remove(plugin.as_str());
                    }
                }
                vec![AppEffect::Plugin(Effect::Overlay)]
            }
            // A plugin said its decorations changed: the rows on screen are
            // asked again.
            News::Notice(Notice::Redecorate { plugin }) => {
                if let Some(plugins) = self.state.plugins.as_mut() {
                    plugins.decorate_again_for(&plugin);
                }
                if let Some(room) = self.state.selected.clone() {
                    let mut items = self.visible_messages.clone();
                    // A row the plugin hid isn't on the screen to be asked
                    // about: it is asked too, or the hide could never be
                    // taken back (Hide Messages' /unhide).
                    if let Some(slots) = self.state.plugin_slots.as_deref()
                        && let Some(index) = slots
                            .names()
                            .iter()
                            .position(|name| name.id == plugin.as_str())
                    {
                        for kept in slots.all_decorations().filter(|kept| kept.plugin == index) {
                            if !items.contains(&kept.message) {
                                items.push(kept.message.clone());
                            }
                        }
                    }
                    self.plugins_decorate_visible(&room, &items);
                }
                vec![]
            }
            // A plugin said its member badges changed: what it said stays drawn,
            // and the people on screen are asked again.
            News::Notice(Notice::RedecorateMembers { plugin }) => {
                let marked = self
                    .state
                    .plugin_slots
                    .as_deref_mut()
                    .is_some_and(|slots| slots.rebadge(plugin.as_str()));
                if marked && let Some(room) = self.badges_rooms.clone() {
                    let ids = self.visible_members.clone();
                    self.plugins_decorate_members(&room, &ids);
                }
                vec![]
            }
            // A plugin said how someone looks changed: what was kept is asked
            // for again, and stays drawn until the new answer replaces it (a
            // forget here drew every name plain until the plugins answered).
            News::Notice(Notice::IdentityRefresh { person, .. }) => {
                if let Some(plugins) = self.state.plugins.as_mut() {
                    plugins.refresh_identities(person.as_deref());
                }
                // The people on screen are asked again now, or they keep the
                // old answer until the room's messages or members change.
                self.plugin_identity_reask = true;
                let room = self.state.selected.clone().unwrap_or_default();
                for panel in [false, true] {
                    let shown = if panel {
                        self.state.panel_profile.clone()
                    } else {
                        self.state.profile.clone()
                    };
                    let Some(view) = shown else {
                        continue;
                    };
                    if person
                        .as_ref()
                        .is_some_and(|person| *person != view.profile.id)
                    {
                        continue;
                    }
                    let mut profile = view.profile.clone();
                    self.plugins_identify(&room, &mut profile);
                }
                redraw_identity()
            }
            News::Notice(Notice::UploadHeld { id, plugin, name }) => {
                self.plugins_upload_held(id, &plugin, &name)
            }
            News::Notice(Notice::UploadFinished {
                id,
                file,
                name,
                insert,
            }) => self.plugins_upload_finished(id, file, name, insert),
            News::Notice(Notice::Status { plugin, status }) => {
                let mut effects = vec![AppEffect::Plugin(Effect::Status { plugin, status })];
                effects.extend(self.plugins_interface_moved());
                effects
            }
            // A host the plugin wants and nobody has allowed: the person is
            // asked about it here, wherever they are, and the plugin's request
            // waits for the answer. The dialog is application state, so closing
            // Settings doesn't close the question.
            News::Notice(Notice::Consent { plugin, host }) => {
                let name = self
                    .state
                    .plugins
                    .as_ref()
                    .and_then(|plugins| plugins.name(&plugin))
                    .unwrap_or_else(|| plugin.to_string());
                let ask = ConsentAsk { plugin, name, host };
                self.state.plugin_consent = Some(ask.clone());
                vec![AppEffect::Plugin(Effect::Consent(Some(ask)))]
            }
            // A powerful capability's first use: the person is asked in a red
            // dialog of its own, wherever they are, as a host is.
            News::Notice(Notice::Powerful { plugin, capability }) => {
                let (name, sentence) = self
                    .state
                    .plugins
                    .as_ref()
                    .map(|plugins| {
                        (
                            plugins.name(&plugin).unwrap_or_else(|| plugin.to_string()),
                            plugins
                                .permissions(&plugin)
                                .map(|permissions| permissions.powerful_sentence(capability))
                                .unwrap_or_else(|| capability.summary().to_owned()),
                        )
                    })
                    .unwrap_or_else(|| (plugin.to_string(), capability.summary().to_owned()));
                self.state.plugin_powerful = Some(PowerfulAsk {
                    plugin,
                    name,
                    capability,
                    sentence,
                });
                vec![AppEffect::Plugin(Effect::Page)]
            }
            // A plugin sent as an agent: the call itself set the indicator,
            // which the window draws from the state.
            News::Notice(Notice::AgentSent { .. }) => vec![AppEffect::Plugin(Effect::Slots)],
            // An offer for the link the leaving dialog is about; one for a
            // link that has gone is let go.
            News::Notice(Notice::LinkOffer {
                id,
                plugin,
                label,
                uri,
            }) => {
                let name = self.plugin_name(&plugin);
                let Some(link) = self.state.plugin_link.as_mut() else {
                    return Vec::new();
                };
                if !link.ids.contains(&id) || link.offers.len() >= LinkAsk::MOST_OFFERS {
                    return Vec::new();
                }
                link.offers.push(LinkOfferShown {
                    plugin,
                    name,
                    label,
                    uri,
                });
                vec![AppEffect::Plugin(Effect::Slots)]
            }
            News::Notice(Notice::SwitcherRanked {
                plugin,
                query,
                order,
            }) => {
                if self.state.switcher.as_deref() != Some(query.as_str()) {
                    return Vec::new();
                }
                let name = self.plugin_name(&plugin);
                self.state.plugin_switcher = Some(SwitcherRanking {
                    plugin,
                    name,
                    query,
                    order,
                });
                vec![AppEffect::Plugin(Effect::Slots)]
            }
            News::Notice(Notice::WebPicture {
                plugin,
                url,
                picture,
            }) => {
                if let Some(plugins) = self.state.plugins.as_mut() {
                    let state = match picture {
                        Ok(picture) => {
                            icebreak_app_state::plugins::state::WebPictureState::Ready(picture)
                        }
                        Err(_) => icebreak_app_state::plugins::state::WebPictureState::Failed,
                    };
                    plugins.web_pictures.arrived(plugin.as_str(), &url, state);
                }
                vec![AppEffect::Plugin(Effect::Slots)]
            }
            // One plugin's words show at a time: the first to set them keeps
            // the title until it takes them away or stops.
            News::Notice(Notice::WindowTitle { plugin, suffix }) => {
                let owned_by_other = self
                    .state
                    .plugin_title
                    .as_ref()
                    .is_some_and(|shown| shown.plugin != plugin);
                if owned_by_other {
                    return Vec::new();
                }
                let name = self.plugin_name(&plugin);
                self.state.plugin_title = suffix.map(|suffix| TitleShown {
                    plugin,
                    name,
                    suffix,
                });
                vec![AppEffect::Plugin(Effect::Slots)]
            }
            // A command's answer is a line in the conversation it was typed in,
            // and a failure says why where the person is looking.
            News::Notice(Notice::Fetched { url, result }) => {
                let mut effects = self.plugins_fetched(url, result);
                effects.push(AppEffect::Plugin(Effect::Page));
                effects
            }
            // The marketplace was read: its listings and their icons are held
            // until the page closes, which drops them.
            News::Notice(Notice::Catalog { source, result }) => {
                let mut effects = self.plugins_catalog_read(source, result);
                effects.push(AppEffect::Plugin(Effect::Page));
                effects
            }
            News::Notice(Notice::Command { text, failed, .. }) => {
                if failed {
                    self.state.show_error(text);
                } else {
                    self.state.show_news(text);
                }
                vec![]
            }
            // What a plugin drew: the interface keeps it and shows the slots
            // that moved. Only a real change redraws anything: the same tree
            // again costs nothing.
            News::Notice(Notice::Slot(output)) => {
                let changed = self
                    .state
                    .plugin_slots
                    .as_mut()
                    .is_some_and(|slots| slots.apply(output));
                self.plugins_rows_moved();
                redraw_if(changed)
            }
            // A plugin that was turned off or suspended draws nothing, so
            // every tree it left goes with it. An instance evicted for being
            // idle keeps its trees: it is still enabled.
            News::Notice(Notice::SlotsGone(plugin)) => self.plugins_forget(&plugin),
            // The store changed under the instances that drew what's on
            // screen, so all of it goes.
            News::Notice(Notice::More(notice)) => self.plugins_more_notice(notice),
            News::Notice(Notice::SlotsReset) => {
                self.state.plugin_title = None;
                let overlay = !self.state.plugin_overlays.is_empty();
                self.state.plugin_overlays.clear();
                let gone = self
                    .state
                    .plugin_slots
                    .as_mut()
                    .is_some_and(|slots| slots.clear_all());
                self.plugins_rows_moved();
                let identities = self
                    .state
                    .plugins
                    .as_mut()
                    .is_some_and(|plugins| plugins.forget_identities());
                // An uninstall of the last plugin announces no status, so this
                // is where its colours and parts are noticed gone.
                let mut effects = redraw_if(gone || identities);
                if overlay {
                    effects.push(AppEffect::Plugin(Effect::Overlay));
                }
                effects.extend(self.plugins_interface_moved());
                effects
            }
            // How a plugin says somebody looks: what is on screen that shows
            // them is drawn again, and nothing else.
            // How a plugin says somebody looks: what is on screen that shows
            // them is drawn again, and nothing else.
            News::Notice(Notice::Identity {
                person,
                server,
                rank,
                identity,
                ..
            }) => {
                let kept = self.state.plugins.as_mut().is_some_and(|plugins| {
                    plugins.note_identity(&person, server.as_deref(), rank, identity)
                });
                if !kept {
                    return Vec::new();
                }
                self.plugins_identity_arrived(&person, server.as_deref())
            }
            News::Notice(Notice::CodeBlock {
                block, rank, spans, ..
            }) => {
                // Kept by the block's hash. A row reads its block's colours from
                // here when its text is laid out, so one laid out before the
                // answer is laid out again.
                let changed = self
                    .state
                    .plugins
                    .as_mut()
                    .is_some_and(|plugins| plugins.note_code_block(&block, rank, spans));
                redraw_code_blocks_if(changed)
            }
            News::Observed(envelope) => {
                self.plugins_observe(envelope);
                vec![]
            }
        }
    }
}
