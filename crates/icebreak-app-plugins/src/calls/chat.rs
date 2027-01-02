//! The calls that write, read or show a message, and the ones that copy or open.

use super::*;
use icebreak_app_state::plugins::state::AppCall;

pub(super) trait PluginsCallsChat {
    /// The calls that write, read or show a message, and the ones that copy or open.
    fn plugins_call_chat(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        request: AppCall,
        done: HostReturn,
    ) -> (Vec<AppEffect>, HostReturn);
}

impl PluginsCallsChat for Application {
    fn plugins_call_chat(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        request: AppCall,
        done: HostReturn,
    ) -> (Vec<AppEffect>, HostReturn) {
        match request {
            AppCall::Send {
                room,
                body,
                mut files,
                made,
                agent,
            } => {
                if !self.state.rooms.iter().any(|listed| listed.id == room) {
                    return (
                        Vec::new(),
                        icebreak_plugin_api::call::HostReturn::Error {
                            message: format!("{room} isn't a conversation this account can see"),
                        },
                    );
                }
                let name = self
                    .state
                    .plugins
                    .as_ref()
                    .and_then(|plugins| plugins.name(plugin))
                    .unwrap_or_else(|| plugin.to_string());
                let now = icebreak_text::clock::now_ms();
                if agent {
                    self.state.plugin_agent = Some(super::AgentShown {
                        plugin: plugin.clone(),
                        name: name.clone(),
                        at: now,
                    });
                }
                // A plugin's own files are written where the upload reads them,
                // and go as a person's attached files do.
                if !made.is_empty() {
                    match self.plugins_write_made(plugin, made) {
                        Ok(written) => files.extend(written),
                        Err(message) => return (Vec::new(), HostReturn::Error { message }),
                    }
                }
                // Said under the message once the timeline shows it, so the
                // person can tell what a plugin sent from what they typed.
                self.plugin_sent_pending
                    .push((room.clone(), body.clone(), name, now));
                match self.plugins_send_a_message(&room, body, files) {
                    Ok(effects) => (effects, done),
                    Err(message) => (Vec::new(), HostReturn::Error { message }),
                }
            }
            AppCall::Edit {
                room,
                message,
                body,
            } => {
                // Wired as a send is: `@Name` and `:emoji:` become Discord's
                // `<@id>` and `<:name:id>`, and raw tags go as they are.
                let body = self.outgoing_body(&room, &body, Vec::new(), &[]);
                (
                    vec![AppEffect::Backend(Command::Room(RoomCommand::Edit {
                        room,
                        item: message,
                        body,
                    }))],
                    done,
                )
            }
            AppCall::Delete { room, message } => (
                vec![AppEffect::Backend(Command::Room(RoomCommand::Delete {
                    room,
                    item: message,
                }))],
                done,
            ),
            AppCall::React {
                room,
                message,
                emoji,
                add,
            } => {
                // One emoji whatever shape it came in, and a reaction that is
                // there already (or isn't) left as asked.
                let Some((key, mine)) = self.plugin_reaction(&message, &emoji) else {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!(
                                "`{emoji}` isn't an emoji this message or this account has"
                            ),
                        },
                    );
                };
                if add.is_some_and(|add| add == mine) {
                    return (Vec::new(), done);
                }
                (
                    vec![AppEffect::Backend(Command::Room(RoomCommand::React {
                        room,
                        item: message,
                        key,
                    }))],
                    done,
                )
            }
            AppCall::JumpTo { room, message } => (
                self.dispatch(AppAction::JumpInRoom {
                    room,
                    item: message,
                }),
                done,
            ),
            AppCall::SetSetting { key, value } => {
                let answer = match self.state.plugins.as_mut() {
                    Some(plugins) => match plugins.set_own_setting(plugin, &key, &value) {
                        Ok(()) => done,
                        Err(message) => icebreak_plugin_api::call::HostReturn::Error { message },
                    },
                    None => icebreak_plugin_api::call::HostReturn::Unsupported,
                };
                let mut effects = vec![AppEffect::Plugin(Effect::Page)];
                if self.plugin_menus_follow_settings(plugin.as_str()) {
                    effects.push(AppEffect::Plugin(Effect::Interface));
                }
                (effects, answer)
            }
            AppCall::RetainStyle(style) => {
                let look = &mut self.state.retained_look;
                for (field, asked) in [
                    (&mut look.red_text, style.red_text),
                    (&mut look.red_ground, style.red_ground),
                    (&mut look.strike, style.strike),
                    (&mut look.faded, style.faded),
                    (&mut look.tag, style.tag),
                ] {
                    if let Some(asked) = asked {
                        *field = asked;
                    }
                }
                (Vec::new(), done)
            }
            AppCall::GetDraft { room, detail } => {
                let body = self.state.drafts.get(&room).cloned().unwrap_or_default();
                if !detail {
                    return (
                        Vec::new(),
                        icebreak_plugin_api::call::HostReturn::Ok(serde_json::Value::String(body)),
                    );
                }
                // The caret as the window said it, for this room and inside
                // this text; the end of the draft otherwise.
                let (caret, selection) = self
                    .plugin_caret
                    .as_ref()
                    .filter(|(shown, caret, _)| *shown == room && *caret <= body.len())
                    .map_or((body.len(), None), |(_, caret, selection)| {
                        (
                            *caret,
                            selection.filter(|(start, end)| start < end && *end <= body.len()),
                        )
                    });
                (
                    Vec::new(),
                    icebreak_plugin_api::call::HostReturn::Ok(serde_json::json!({
                        "body": body,
                        "caret": caret,
                        "selection": selection.map(|(start, end)| [start, end]),
                    })),
                )
            }
            AppCall::SetDraft { room, body } => (self.set_draft_in(room, body), done),
            AppCall::Insert { room, text } => {
                // Insert is what a widget does to the composer: after whatever
                // the person has already written, never in place of it.
                let mut draft = self.state.drafts.get(&room).cloned().unwrap_or_default();
                draft.push_str(&text);
                (self.set_draft_in(room, draft), done)
            }
            AppCall::Notify {
                text,
                click,
                buttons,
            } => {
                if let Some(room) = click.as_ref().and_then(|click| click.room.as_deref())
                    && !self.listed_place(room)
                {
                    return (Vec::new(), not_listed(room));
                }
                // Titled with the plugin's name, as everything it shows is, and
                // tagged with it, so a click on it can only be this plugin's.
                let name = self
                    .state
                    .plugins
                    .as_ref()
                    .and_then(|plugins| plugins.name(plugin))
                    .unwrap_or_else(|| plugin.to_string());
                let room = click
                    .as_ref()
                    .and_then(|click| click.room.clone())
                    .or_else(|| self.state.selected.clone())
                    .unwrap_or_default();
                let alert = icebreak_protocol::chat::Alert {
                    room,
                    title: format!("{name} plugin"),
                    body: text,
                    picture: None,
                    call: false,
                    from: None,
                    mention: false,
                    quiet: false,
                    volume: None,
                    plugin: Some(icebreak_protocol::chat::PluginAlert {
                        plugin: plugin.to_string(),
                        click: click.is_some(),
                        id: click
                            .as_ref()
                            .map(|click| click.id.clone())
                            .unwrap_or_default(),
                        room: click.and_then(|click| click.room),
                        buttons,
                        own: false,
                    }),
                };
                // Another plugin that gates toasts (`toast_pre_show`) sees it
                // first, and it shows as that chain answers.
                if let Some(plugins) = self.state.plugins.as_mut()
                    && plugins.gates_toasts(plugin)
                {
                    let pending = icebreak_plugin_api::hook::ToastPending {
                        plugin: plugin.to_string(),
                        kind: "notification".to_owned(),
                        title: alert.title.clone(),
                        text: alert.body.clone(),
                        // The room it is about: the click's, or the open
                        // one, so a gating plugin applies that room's level.
                        room: alert.room.clone(),
                        show: true,
                        ..Default::default()
                    };
                    if let Some(id) = plugins.toast(pending, plugin) {
                        if plugins.held_toasts.len() >= 64 {
                            plugins.held_toasts.remove(0);
                        }
                        plugins.held_toasts.push((id, alert));
                        return (Vec::new(), done);
                    }
                }
                (vec![AppEffect::Notify(alert)], done)
            }
            AppCall::Copy { text } => (vec![AppEffect::CopyText(text)], done),
            // The link goes through the leaving dialog a masked message link
            // does: a plugin asks, and the person sees where it goes and
            // chooses. This used to open the page straight away.
            AppCall::Open { url } => {
                let name = self
                    .state
                    .plugins
                    .as_ref()
                    .and_then(|plugins| plugins.name(plugin))
                    .unwrap_or_else(|| plugin.to_string());
                let plugin = format!("{name} ({plugin})");
                (vec![AppEffect::ConfirmOpen { url, plugin }], done)
            }
            _ => unreachable!("`plugins_call` routes only these"),
        }
    }
}
