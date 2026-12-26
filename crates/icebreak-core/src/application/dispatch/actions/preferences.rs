//! The `Action`s for the status editor, preferences, panes, profiles, voice and plugins: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for the status editor, preferences, panes, profiles, voice and plugins. It sends this only the [`Action`]s of this group.
pub(super) trait ActionsPreferences {
    fn actions_preferences(&mut self, action: Action) -> Vec<Effect>;
}

impl ActionsPreferences for Application {
    fn actions_preferences(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::FileServer {
                server,
                target,
                before,
            } => {
                if self.state.preview || self.state.discord().user.is_none() || server == target {
                    return vec![];
                }
                let source_folder = icebreak_model::ids::split_folder(&server);
                let Some(server) =
                    source_folder.or_else(|| icebreak_model::ids::split_server(&server))
                else {
                    return vec![];
                };
                let folder = icebreak_model::ids::split_folder(&target);
                let Some(id) = folder.or_else(|| icebreak_model::ids::split_server(&target)) else {
                    return vec![];
                };
                vec![Effect::Backend(Command::Server(
                    ServerCommand::FileServer {
                        server: server.to_owned(),
                        source_folder: source_folder.is_some(),
                        target: id.to_owned(),
                        folder: folder.is_some(),
                        before,
                    },
                ))]
            }
            Action::SetStatus(status) => {
                if self.state.preview
                    || self.state.discord().user.is_none()
                    || self.state.discord().presence == Some(status)
                {
                    return vec![];
                }
                vec![Effect::Backend(Command::Account(
                    AccountCommand::SetStatus(status),
                ))]
            }
            Action::ShowGame(shown) => {
                if self.state.preview
                    || self.state.discord().user.is_none()
                    || self.state.discord().show_game == shown
                {
                    return vec![];
                }
                // The switch moves at once; a refusal moves it back.
                self.state.discord_mut().show_game = shown;
                vec![Effect::Backend(Command::Account(AccountCommand::ShowGame(
                    shown,
                )))]
            }
            Action::SoundboardVolume(slider) => {
                // Discord keeps the volume on its slider's curve.
                let volume = icebreak_audio::volume::from_slider(slider.clamp(0.0, 100.0)) * 100.0;
                if self.state.preview
                    || self.state.discord().user.is_none()
                    || (self.state.discord().soundboard_volume - volume).abs() < 0.01
                {
                    return vec![];
                }
                self.state.discord_mut().soundboard_volume = volume;
                vec![Effect::Backend(Command::Expressions(
                    ExpressionCommand::SoundboardVolume(volume),
                ))]
            }
            Action::LoadSoundCatalog => {
                if self.state.preview || self.state.discord().user.is_none() {
                    return vec![];
                }
                vec![Effect::Backend(Command::Expressions(
                    ExpressionCommand::SoundCatalog,
                ))]
            }
            Action::SetJoinSound { server, sound } => {
                if self.state.preview || self.state.discord().user.is_none() {
                    return vec![];
                }
                // The sound's own server, from the sounds Settings offered.
                let sound = match sound {
                    None => None,
                    Some(id) => {
                        let found = self
                            .state
                            .sound_catalog
                            .iter()
                            .flat_map(|groups| groups.iter())
                            .flat_map(|group| &group.sounds)
                            .find(|sound| sound.id == id);
                        let Some(found) = found else { return vec![] };
                        Some((id, found.guild.clone()))
                    }
                };
                // Shown at once; the settings Discord sends back confirm it.
                let mut joins: Vec<JoinSound> = (self.state.discord().join_sounds.iter())
                    .filter(|join| join.server != server)
                    .cloned()
                    .collect();
                if let Some((id, guild)) = &sound {
                    joins.push(JoinSound {
                        server: server.clone(),
                        sound: id.clone(),
                        guild: guild.clone(),
                    });
                }
                self.state.discord_mut().join_sounds = joins.into();
                vec![Effect::Backend(Command::Expressions(
                    ExpressionCommand::SetJoinSound { server, sound },
                ))]
            }
            Action::FoldedCategories(folded) => {
                let folded: std::collections::BTreeSet<String> = folded.into_iter().collect();
                if folded != self.state.folded_categories {
                    self.state.folded_categories = folded;
                    // Plugins read the folds with the rooms, so the rooms
                    // are published again.
                    self.state.list_changes += 1;
                }
                vec![]
            }
            Action::OpenFolders(open) => {
                let open: std::collections::BTreeSet<String> = open.into_iter().collect();
                if open == self.state.open_folders {
                    return vec![];
                }
                let before = std::mem::replace(&mut self.state.open_folders, open);
                self.state.list_changes += 1;
                #[cfg(feature = "plugins")]
                self.plugins_folders_toggled(&before);
                #[cfg(not(feature = "plugins"))]
                let _ = before;
                vec![]
            }
            Action::ThemeColours(colours) => {
                self.state.theme_colours = colours;
                vec![]
            }
            Action::BesideFocus(beside) => {
                self.state.beside_focus = beside;
                vec![]
            }
            Action::PaneFolded { pane, open, pinned } => {
                #[cfg(feature = "plugins")]
                self.plugins_pane_fold(&pane, open, pinned);
                #[cfg(not(feature = "plugins"))]
                let _ = (pane, open, pinned);
                vec![]
            }
            Action::FixedPanes(panes) => {
                self.state.fixed_panes = panes;
                vec![]
            }
            Action::Inactive { since, show_idle } => {
                // Discord keeps it through reconnecting, so it goes even
                // before Discord connects. On the sign-in screen nothing
                // runs to hear it.
                let signed_out = self.state.primary().signed_in.is_none() && !self.state.busy;
                if self.state.preview || signed_out {
                    return vec![];
                }
                self.state.away_told = Some((since, show_idle));
                self.tell_discord_away(since, show_idle)
            }
            Action::ConfirmVoiceSwitch => self.confirm_voice_switch(),
            Action::CancelVoiceSwitch => {
                self.state.switch_voice = None;
                self.state.pending_watch = None;
                self.state.pending_camera = None;
                vec![]
            }
            Action::ShowVoicePerson { room, user } => self.show_voice_person(room, user),
            Action::DismissVoiceError => {
                self.state.voice.error = None;
                vec![]
            }
            Action::DismissDiscordStopped => {
                if let Some(stopped) = &mut self.state.discord_mut().stopped {
                    stopped.seen = true;
                }
                vec![]
            }
            Action::ReplyPing(ping) => {
                self.state.reply_ping = ping;
                vec![]
            }
            Action::ToggleReplyPing { aside } => {
                let room = if aside {
                    self.state.aside.as_ref().map(|aside| &aside.room)
                } else {
                    self.state.selected.as_ref()
                };
                if let Some(room) = room.cloned()
                    && let Some(Compose::Reply { ping, .. }) = self.state.compose.get_mut(&room)
                {
                    *ping = !*ping;
                }
                vec![]
            }
            Action::StripTracking(strip) => {
                self.state.strip_tracking = strip;
                vec![]
            }
            Action::HideNameplates(hide) => {
                self.state.hide_nameplates = hide;
                vec![]
            }
            Action::OpenProfileTab(tab) => self.open_profile_tab(tab),
            Action::OpenActivityButton(press) => self.open_activity_button(press),
            Action::LoadOwnProfile => self.load_own_profile(),
            Action::OpenWishlist => self.open_wishlist(),
            Action::ChooseServerTag(server) => {
                self.choose_server_tag(server);
                vec![]
            }
            Action::ChooseNameStyle {
                font,
                effect,
                colours,
            } => {
                self.choose_name_style(font, effect, &colours);
                vec![]
            }
            Action::SetCosmetics(cosmetics) => {
                self.state.cosmetics = cosmetics;
                vec![]
            }
            Action::WindowFocused(focused) => {
                #[cfg(feature = "plugins")]
                self.plugins_focus(focused);
                #[cfg(feature = "plugins")]
                let revisited = if focused {
                    self.plugins_catalog_revisit()
                } else {
                    Vec::new()
                };
                #[cfg(not(feature = "plugins"))]
                let revisited = Vec::new();
                let mut effects = self.window_focused(focused);
                effects.extend(revisited);
                effects
            }
            Action::MemberRowsInView { first, last } => self
                .state
                .selected
                .clone()
                .filter(|_| self.state.member_rows.is_some())
                .map(|room| {
                    Effect::Backend(Command::People(PeopleCommand::MemberRows {
                        room,
                        first,
                        last,
                    }))
                })
                .into_iter()
                .collect(),
            Action::ActivityCardsHidden(hidden) => self.set_activity_cards_hidden(hidden),
            Action::SkipCallPrompt(skip) => {
                self.state.skip_call_prompt = skip;
                vec![]
            }
            Action::HideBlocked(hide) => {
                if self.state.hide_blocked == hide {
                    return vec![];
                }
                self.state.hide_blocked = hide;
                let all = match self.with_blocked.take() {
                    Some((all, shown)) if Arc::ptr_eq(&shown, &self.state.messages) => all,
                    _ => self.state.messages.clone(),
                };
                self.state.messages = self.without_blocked(all);
                vec![]
            }
            Action::ShowHiddenChannels(shown) => {
                if self.state.show_hidden_channels == shown {
                    return vec![];
                }
                self.state.show_hidden_channels = shown;
                // The network lists its rooms by it, and sends them again.
                vec![Effect::Backend(Command::Account(
                    AccountCommand::ShowHiddenChannels(shown),
                ))]
            }
            Action::SyncDiscordReads(sync) => {
                self.state.sync_discord_reads = sync;
                vec![]
            }
            Action::ShowProfile { user, large } => self.show_profile(user, large),
            Action::ShowDmProfile(id) => self.show_dm_profile(id),
            Action::PreviewServer(server) => self.preview_server(server),
            Action::OpenServerTag(server) => self.open_server_tag(server),
            Action::ShowFriendProfile { user, large } => self.show_friend_profile(user, large),
            Action::EnlargeProfile => {
                if let Some(view) = self.state.profile.as_mut().filter(|view| !view.large) {
                    Arc::make_mut(view).large = true;
                }
                vec![]
            }
            Action::CloseProfile => {
                self.state.profile = None;
                vec![]
            }
            Action::ShowRole(role) => self.show_role(role),
            Action::CloseRole => {
                self.state.role = None;
                vec![]
            }
            Action::AnswerRequest { room, accept } => self.answer_request(room, accept),
            Action::Voice(icebreak_model::voice::Command::Join(id)) => {
                self.dispatch(Action::RequestJoinVoice(id))
            }
            Action::Voice(icebreak_model::voice::Command::Watch(user)) => self.watch(user, false),
            Action::Voice(icebreak_model::voice::Command::Leave) => self.leave_voice(),
            Action::Voice(command) => self.voice_command(command),
            Action::WatchAlongside(user) => self.watch(user, true),
            Action::UnmuteOnJoin => {
                self.voice_command_quietly(icebreak_model::voice::Command::Mute(false))
            }
            Action::DeafenOnJoin { unmuted } => self.voice_command_quietly(if unmuted {
                icebreak_model::voice::Command::DeafenUnmuted
            } else {
                icebreak_model::voice::Command::Deafen(true)
            }),
            #[cfg(feature = "plugins")]
            Action::Plugin(action) => self.plugins_action(action),
            #[cfg(feature = "plugins")]
            Action::PluginsPage(request) => self.plugins_page_request(request),
            _ => unreachable!("the `match` in `mod.rs` sends only this group's actions here"),
        }
    }
}
