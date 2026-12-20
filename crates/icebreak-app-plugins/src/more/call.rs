//! The calls a plugin makes that this area answers.

use super::*;

#[doc(hidden)]
pub trait PluginsMoreCall {
    /// One of round 14b's calls the application answers now; those Discord
    /// answers go by `plugins_ask`.
    fn plugins_more_call(
        &mut self,
        plugin: &PluginId,
        call: icebreak_app_state::plugins::bridge::more_calls::MoreCall,
    ) -> (Vec<AppEffect>, HostReturn);
}
impl PluginsMoreCall for Application {
    fn plugins_more_call(
        &mut self,
        plugin: &PluginId,
        call: icebreak_app_state::plugins::bridge::more_calls::MoreCall,
    ) -> (Vec<AppEffect>, HostReturn) {
        use icebreak_app_state::plugins::bridge::more_calls::MoreCall;
        let kind = |stream: bool| {
            if stream {
                icebreak_app_state::volume::Kind::Stream
            } else {
                icebreak_app_state::volume::Kind::Voice
            }
        };
        let bare = |person: &str| -> String {
            person.strip_prefix("discord:").unwrap_or(person).to_owned()
        };
        match call {
            // The person's own slider moves with it, since it reads the same
            // volume; it lasts until Icebreak closes, as a plugin's setting is
            // its own to keep.
            MoreCall::SetPersonVolume {
                person,
                stream,
                percent,
            } => {
                icebreak_app_state::volume::set(
                    kind(stream),
                    &bare(&person),
                    icebreak_app_state::volume::from_slider(f32::from(percent)),
                );
                (Vec::new(), HostReturn::Ok(Value::Bool(true)))
            }
            MoreCall::PersonVolume { person, stream } => {
                let person = bare(&person);
                let kind = kind(stream);
                let gain = icebreak_app_state::volume::get(kind, &person);
                (
                    Vec::new(),
                    HostReturn::Ok(serde_json::json!({
                        "percent": icebreak_app_state::volume::to_slider(gain).round() as u16,
                        "muted": icebreak_app_state::volume::muted(kind, &person),
                    })),
                )
            }
            MoreCall::Camera { on } => {
                if !self.state.voice.active() {
                    return (Vec::new(), not_in_a_call());
                }
                let effects = self.dispatch(icebreak_app_state::Action::Voice(
                    icebreak_app_state::voice::Command::Video(on),
                ));
                (effects, HostReturn::Ok(Value::Bool(true)))
            }
            MoreCall::GoLive {
                resolution,
                fps,
                source,
                audio,
            } => {
                if !self.state.voice.active() {
                    return (Vec::new(), not_in_a_call());
                }
                // What to share, found before anything starts, so a source
                // that isn't there changes nothing.
                let mut effects = Vec::new();
                let picked = match source.as_ref().map(share_source).transpose() {
                    Ok(picked) => picked,
                    Err(message) => return (Vec::new(), HostReturn::Error { message }),
                };
                if let Some(audio) = audio.as_deref() {
                    use icebreak_app_state::voice::StreamAudio;
                    let audio = match (audio, &picked) {
                        ("off", _) => StreamAudio::Off,
                        ("window", Some(icebreak_media::stream_worker::Source::Window(window))) => {
                            StreamAudio::Window(*window)
                        }
                        _ => StreamAudio::All,
                    };
                    effects.extend(self.dispatch(icebreak_app_state::Action::Voice(
                        icebreak_app_state::voice::Command::StreamAudio(audio),
                    )));
                }
                if let Some(picked) = picked {
                    icebreak_media::stream_worker::pick(picked);
                }
                use icebreak_app_state::voice::{Resolution, StreamQuality};
                let last = self.state.voice.quality;
                let resolution = match resolution.as_deref() {
                    Some("480") => Resolution::P480,
                    Some("720") => Resolution::P720,
                    Some("1080") => Resolution::P1080,
                    Some("1440") => Resolution::P1440,
                    Some("source") => Resolution::Source,
                    _ => last.resolution,
                };
                let quality = StreamQuality {
                    resolution,
                    fps: fps.unwrap_or(last.fps),
                    ..last
                };
                effects.extend(self.dispatch(icebreak_app_state::Action::Voice(
                    icebreak_app_state::voice::Command::GoLive {
                        quality,
                        effective_resolution: resolution,
                    },
                )));
                (effects, HostReturn::Ok(Value::Bool(true)))
            }
            MoreCall::StopLive => {
                let effects = self.dispatch(icebreak_app_state::Action::Voice(
                    icebreak_app_state::voice::Command::StopLive,
                ));
                (effects, HostReturn::Ok(Value::Bool(true)))
            }
            MoreCall::ComposerReplyPing(asked) => {
                // The reply being written there, in the room's composer.
                let set = match self.state.compose.get_mut(&asked.room) {
                    Some(Compose::Reply { ping, .. }) => {
                        *ping = asked.ping;
                        true
                    }
                    _ => false,
                };
                (Vec::new(), HostReturn::Ok(Value::Bool(set)))
            }
            MoreCall::UiLinkOptions(asked) => {
                // Kept with the plugin's other asks of Icebreak's surfaces,
                // which go when it stops.
                let links = (asked.ask_masked.is_some()).then_some(
                    icebreak_app_state::plugins::prefs::LinkOptions {
                        ask_masked: asked.ask_masked,
                    },
                );
                if let Some(slots) = self.state.plugin_slots.as_mut() {
                    slots.apply(icebreak_app_state::plugins::slots::Output::Pref {
                        plugin: plugin.to_string(),
                        pref: icebreak_app_state::plugins::prefs::Pref::Links(links),
                    });
                }
                (Vec::new(), HostReturn::Ok(Value::Bool(true)))
            }
            // As the Decline button: only a call ringing this account.
            MoreCall::VoiceDecline(asked) => {
                let ringing = self
                    .state
                    .rooms
                    .iter()
                    .any(|room| room.id == asked.room && room.incoming);
                if !ringing {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!("no call rings this account in {}", asked.room),
                        },
                    );
                }
                let effects = self.dispatch(icebreak_app_state::Action::DeclineCall(asked.room));
                (effects, HostReturn::Ok(Value::Bool(true)))
            }
            // Quiet on this device alone: the window's ringer and the
            // notification skip the room; the room still shows its call.
            MoreCall::VoiceIgnoreCall(asked) => {
                if asked.ignore {
                    self.state.plugin_quiet_calls.insert(asked.room);
                } else {
                    self.state.plugin_quiet_calls.remove(&asked.room);
                }
                (Vec::new(), HostReturn::Ok(Value::Bool(true)))
            }
            // As a click on the page's own button; Settings is the window's,
            // so it opens by an effect.
            MoreCall::UiOpenPage(asked) => {
                use icebreak_app_state::{Action, DmScreen, Navigation};
                if let Some(section) = asked.settings_section() {
                    return (
                        vec![AppEffect::Plugin(Effect::OpenSettings(section.to_owned()))],
                        HostReturn::Ok(Value::Bool(true)),
                    );
                }
                let action = match asked.page.as_str() {
                    "friends" => Action::OpenDmScreen(DmScreen::Friends),
                    "requests" => Action::OpenDmScreen(DmScreen::Requests),
                    "dms" => Action::Navigate(Navigation::DirectMessages),
                    _ => Action::Navigate(Navigation::Favorites),
                };
                let effects = self.dispatch(action);
                (effects, HostReturn::Ok(Value::Bool(true)))
            }
            MoreCall::PrivacyRequest(asked) => {
                // Kept with the plugin's other asks, which go when it stops;
                // the window works streamer mode out from them as it draws.
                let ask = asked
                    .on
                    .map(|on| icebreak_app_state::plugins::prefs::PrivacyAsk {
                        on,
                        reason: asked.reason,
                    });
                if let Some(slots) = self.state.plugin_slots.as_mut() {
                    slots.apply(icebreak_app_state::plugins::slots::Output::Pref {
                        plugin: plugin.to_string(),
                        pref: icebreak_app_state::plugins::prefs::Pref::Privacy(ask),
                    });
                }
                (Vec::new(), HostReturn::Ok(Value::Bool(true)))
            }
            MoreCall::PrivacyState(_) => (Vec::new(), HostReturn::Ok(self.plugin_privacy_state())),
            // The parts are checked as a manifest's `ui.parts.hide` are: a
            // closed list, and nothing protected. One wrong id refuses the
            // call, so a plugin can't hide half of what it meant to.
            MoreCall::UiHideParts(asked) => {
                use icebreak_app_state::plugins::ui::Part;
                let mut parts: Vec<Part> = Vec::new();
                for id in &asked.parts {
                    let part = if icebreak_app_state::plugins::ui::protected_part(id) {
                        Err(format!("no plugin can hide `{id}`"))
                    } else {
                        match Part::from_id(id) {
                            Some(part) if part.hideable() => Ok(part),
                            Some(_) => Err(format!("`{id}` can't be hidden")),
                            None => Err(format!(
                                "`{id}` isn't a part of the window; the parts are {}",
                                Part::ALL
                                    .iter()
                                    .filter(|part| part.hideable())
                                    .map(|part| part.id())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )),
                        }
                    };
                    match part {
                        Ok(part) if !parts.contains(&part) => parts.push(part),
                        Ok(_) => {}
                        Err(message) => return (Vec::new(), HostReturn::Error { message }),
                    }
                }
                self.plugins_set_look(
                    plugin,
                    icebreak_app_state::plugins::prefs::Pref::HiddenParts(parts),
                )
            }
            // Colours are checked as a manifest's `ui.colors` are: Icebreak's
            // tokens, none of the locked ones, `#rgb`, `#rrggbb` or
            // `#rrggbbaa`. The window leaves out one that would make text
            // hard to read, as it does a manifest's.
            MoreCall::UiSetColors(asked) => {
                use icebreak_app_state::plugins::ui::{COLOURS, LOCKED_COLOURS, parse_colour};
                let mut colours: Vec<(&'static str, u32)> = Vec::new();
                for (name, value) in &asked.colors {
                    if LOCKED_COLOURS.contains(&name.as_str()) {
                        return (
                            Vec::new(),
                            HostReturn::Error {
                                message: format!(
                                    "Icebreak's warnings use `{name}`, so no plugin can set it"
                                ),
                            },
                        );
                    }
                    let Some(token) = COLOURS.into_iter().find(|token| token == name) else {
                        return (
                            Vec::new(),
                            HostReturn::Error {
                                message: format!(
                                    "Icebreak has no colour named `{name}`; ui.colors lists them"
                                ),
                            },
                        );
                    };
                    let Some(colour) = parse_colour(value) else {
                        return (
                            Vec::new(),
                            HostReturn::Error {
                                message: format!(
                                    "`{value}` for `{name}` isn't #rgb, #rrggbb or #rrggbbaa"
                                ),
                            },
                        );
                    };
                    colours.push((token, colour));
                }
                self.plugins_set_look(
                    plugin,
                    icebreak_app_state::plugins::prefs::Pref::Colours(colours),
                )
            }
            // The person's own theme, as the window last reported it
            // ([`Action::ThemeColours`]): what a plugin derives its colours
            // from.
            MoreCall::UiColors(_) => {
                let colours: serde_json::Map<String, Value> = self
                    .state
                    .theme_colours
                    .iter()
                    .map(|(token, argb)| {
                        let [alpha, red, green, blue] = argb.to_be_bytes();
                        let text = if alpha == 0xff {
                            format!("#{red:02x}{green:02x}{blue:02x}")
                        } else {
                            format!("#{red:02x}{green:02x}{blue:02x}{alpha:02x}")
                        };
                        (token.clone(), Value::String(text))
                    })
                    .collect();
                (Vec::new(), HostReturn::Ok(Value::Object(colours)))
            }
            // Kept with the plugin's other asks, which go when it stops;
            // Discord hears the absence again under the new options.
            MoreCall::PresenceIdleOptions(asked) => {
                let options = (asked.after_minutes.is_some() || asked.stay).then_some(
                    icebreak_app_state::plugins::prefs::IdleOptions {
                        after_minutes: asked.after_minutes,
                        stay: asked.stay,
                    },
                );
                let changed = self.state.plugin_slots.as_mut().is_some_and(|slots| {
                    slots.apply(icebreak_app_state::plugins::slots::Output::Pref {
                        plugin: plugin.to_string(),
                        pref: icebreak_app_state::plugins::prefs::Pref::Idle(options),
                    })
                });
                let effects = if changed {
                    self.retell_discord_away()
                } else {
                    Vec::new()
                };
                (effects, HostReturn::Ok(Value::Bool(true)))
            }
            // The absence a plugin kept lets go: Discord hears what the
            // window last said, as if nothing kept it.
            MoreCall::PresenceWake(_) => {
                self.state.away_since = None;
                let effects = self.retell_discord_away();
                (effects, HostReturn::Ok(Value::Bool(true)))
            }
            // A plugin's tab strip and column are kept with its other asks,
            // which go when it stops; the window draws them from there.
            MoreCall::UiSetTabs(asked) => self.plugins_set_look(
                plugin,
                icebreak_app_state::plugins::prefs::Pref::Tabs(Some(
                    icebreak_app_state::plugins::prefs::TabStrip::from_call(&asked),
                )),
            ),
            MoreCall::UiClearTabs(_) => {
                self.plugins_set_look(plugin, icebreak_app_state::plugins::prefs::Pref::Tabs(None))
            }
            MoreCall::UiSetColumn(asked) => self.plugins_set_look(
                plugin,
                icebreak_app_state::plugins::prefs::Pref::Column(Some(
                    icebreak_app_state::plugins::prefs::SideColumn::from_call(&asked),
                )),
            ),
            MoreCall::UiClearColumn(_) => self.plugins_set_look(
                plugin,
                icebreak_app_state::plugins::prefs::Pref::Column(None),
            ),
            // The rail's folders are the window's: the ask is kept for it to
            // take once, and it tells every plugin `folder_toggle` after.
            MoreCall::UiOpenFolder(asked) => {
                if !self.state.servers.iter().any(|server| {
                    server
                        .folder
                        .as_ref()
                        .is_some_and(|folder| folder.id == asked.folder)
                }) {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!("the rail has no folder `{}`", asked.folder),
                        },
                    );
                }
                self.plugins_set_look(
                    plugin,
                    icebreak_app_state::plugins::prefs::Pref::FolderOpen {
                        folder: asked.folder,
                        open: asked.open,
                    },
                )
            }
            // As the soundboard's own button: a sound the call offers, not
            // while deafened or muted by the server, played here at once and
            // sent to Discord, which plays it for everyone there.
            MoreCall::VoiceSoundboardPlay(asked) => {
                let voice = &self.state.voice;
                if !voice.active() {
                    return (Vec::new(), not_in_a_call());
                }
                let refused = |message: &str| {
                    (
                        Vec::new(),
                        HostReturn::Error {
                            message: message.to_owned(),
                        },
                    )
                };
                if voice.deafened {
                    return refused("the soundboard doesn't play while you're deafened");
                }
                if voice
                    .participants
                    .iter()
                    .any(|person| person.local && (person.server_muted || person.speaking_blocked))
                {
                    return refused("the soundboard doesn't play while the server mutes you");
                }
                let Some(groups) = voice.soundboard.as_deref() else {
                    return refused("this call has no soundboard you may use");
                };
                let offered = groups.iter().flat_map(|group| &group.sounds).find(|sound| {
                    sound.id == asked.sound
                        && asked
                            .server
                            .as_ref()
                            .is_none_or(|server| sound.guild.as_ref() == Some(server))
                });
                if offered.is_none() {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!(
                                "the soundboard doesn't offer sound {} in this call",
                                asked.sound
                            ),
                        },
                    );
                }
                let effects = self.dispatch(icebreak_app_state::Action::Voice(
                    icebreak_app_state::voice::Command::Soundboard(asked.sound),
                ));
                (effects, HostReturn::Ok(Value::Bool(true)))
            }
            // Played by the window as its own sounds are, so the person's
            // sound set, the theme's and a plugin's replacements all hold.
            MoreCall::AudioPlayBuiltin(asked) => {
                let Some(sound) = icebreak_app_state::sounds::Sound::ALL
                    .into_iter()
                    .find(|sound| icebreak_app_state::sounds::event_name(*sound) == asked.sound)
                else {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!("`{}` isn't one of Icebreak's sounds", asked.sound),
                        },
                    );
                };
                let share = icebreak_app_state::sounds::gain(asked.volume.unwrap_or(100));
                self.state.plugin_playing = Some(super::PlayingShown {
                    plugin: plugin.clone(),
                    name: self.plugin_name(plugin),
                    at: icebreak_app_state::clock::now_ms(),
                });
                (
                    vec![
                        AppEffect::SoundAt(sound, share),
                        AppEffect::Plugin(super::Effect::Slots),
                    ],
                    HostReturn::Ok(Value::Bool(true)),
                )
            }
            // Typing moves between the two composers in the window, which
            // takes the ask once; nothing moves while no split shows.
            MoreCall::UiFocusBeside(asked) => {
                if !self.state.aside.as_ref().is_some_and(|aside| aside.split) {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: "no room shows in split view".to_owned(),
                        },
                    );
                }
                self.plugins_set_look(
                    plugin,
                    icebreak_app_state::plugins::prefs::Pref::FocusBeside(asked.to),
                )
            }
            MoreCall::UiMarkBeside(asked) => self.plugins_set_look(
                plugin,
                icebreak_app_state::plugins::prefs::Pref::BesideDot(asked.dot),
            ),
            // The owner's defaults fill what the plugin left out. A pane the
            // theme keeps (as the window last reported its layout) is named
            // in the answer; the ask is kept, so it folds once the theme
            // lets it.
            MoreCall::UiFoldPanes(asked) => {
                use icebreak_plugin_api::call::PaneFoldAsk;
                let fold = |ask: Option<PaneFoldAsk>, width: u32| {
                    ask.map(|ask| {
                        let sliver = ask.sliver.unwrap_or_default();
                        icebreak_app_state::plugins::prefs::Fold {
                            width: ask.width.unwrap_or(width) as f32,
                            open_ms: ask.open_ms.unwrap_or(PaneFoldAsk::DEFAULT_OPEN_MS),
                            close_ms: ask.close_ms.unwrap_or(PaneFoldAsk::DEFAULT_CLOSE_MS),
                            over: ask.over.unwrap_or(true),
                            shadow: ask.shadow.unwrap_or(true),
                            animate_ms: ask.animate_ms.unwrap_or(PaneFoldAsk::DEFAULT_ANIMATE_MS),
                            unread: sliver.unread.unwrap_or(true),
                            voice: sliver.voice.unwrap_or(true),
                            server_icon: sliver.server_icon.unwrap_or(true),
                            pin_button: ask.pin_button.unwrap_or(true),
                            pinned: ask.pinned.unwrap_or(false),
                        }
                    })
                };
                let asked_panes: Vec<&str> = [
                    ("sidebar", asked.sidebar.is_some()),
                    ("members", asked.members.is_some()),
                ]
                .into_iter()
                .filter_map(|(pane, asked)| asked.then_some(pane))
                .collect();
                let refused: serde_json::Map<String, Value> = self
                    .state
                    .fixed_panes
                    .iter()
                    .filter(|(pane, _)| asked_panes.contains(&pane.as_str()))
                    .map(|(pane, why)| (pane.clone(), Value::String(why.clone())))
                    .collect();
                let (effects, answer) = self.plugins_set_look(
                    plugin,
                    icebreak_app_state::plugins::prefs::Pref::Folds {
                        sidebar: fold(asked.sidebar, PaneFoldAsk::SIDEBAR_WIDTH),
                        members: fold(asked.members, PaneFoldAsk::MEMBERS_WIDTH),
                    },
                );
                if refused.is_empty() {
                    (effects, answer)
                } else {
                    (
                        effects,
                        HostReturn::Ok(serde_json::json!({ "refused": refused })),
                    )
                }
            }
            // A pin is the window's: it takes the ask once, and tells
            // `pane_fold` after.
            MoreCall::UiPinPane(asked) => {
                use icebreak_app_state::plugins::prefs::FoldPane;
                let Some(pane) = FoldPane::from_id(&asked.pane) else {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!("no pane `{}`", asked.pane),
                        },
                    );
                };
                if self
                    .state
                    .plugin_slots
                    .as_deref()
                    .and_then(|slots| slots.fold(pane))
                    .is_none()
                {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!("no plugin folds `{}`", asked.pane),
                        },
                    );
                }
                self.plugins_set_look(
                    plugin,
                    icebreak_app_state::plugins::prefs::Pref::PinPane {
                        pane,
                        pinned: asked.pinned,
                    },
                )
            }
            _ => (
                Vec::new(),
                HostReturn::Error {
                    message: "this call is answered by Discord, later".to_owned(),
                },
            ),
        }
    }
}
