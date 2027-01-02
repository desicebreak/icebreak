//! What plugins asked of the picker, the keys and the notices, and the events of what the person picked.

use super::*;

#[doc(hidden)]
pub trait PluginsMoreActions {
    /// The person picked an emoji, a sticker or a GIF (`kind`), in the
    /// picker or the suggestions: the plugins subscribed to `expression_pick`
    /// are told what and where, which is their gesture. `inserted` says it
    /// went into the composer rather than being sent or reacted with.
    fn plugins_picked(
        &mut self,
        kind: &str,
        key: &str,
        name: &str,
        url: Option<&str>,
        inserted: bool,
    );
    /// A key went down (`down`) or came up while an Icebreak window had the
    /// keyboard: the plugins subscribed to `key_down` or `key_up` are told
    /// its `code` (the web's `KeyboardEvent.code` name), `key` (the web's
    /// `KeyboardEvent.key`, only for a key that types nothing) and whether
    /// it is the key held down repeating, as a page's listener on
    /// `document` is. Not a gesture: a key is not a click on what a plugin
    /// drew, and a send on every key would be one without the person.
    fn plugins_key(&mut self, down: bool, code: &str, key: Option<&str>, repeat: bool);
    /// Streamer mode as the window last told it, or off.
    fn plugin_privacy_state(&self) -> Value;
    /// The window worked streamer mode out (`state` as `privacy.state`
    /// answers it): kept, and when it differs from what was told last, the
    /// plugins subscribed to `privacy_change` are told. The first telling
    /// says nothing unless it's on.
    fn plugins_privacy(&mut self, state: Value);
    /// A message's picture opened in the viewer, or its video, sound file or
    /// voice message (`kind`) started: the plugins subscribed to
    /// `media_open` are told which, with its address and size.
    fn plugins_media_open(&mut self, kind: &str, item: &str, index: usize);
    /// Keeps the cameras plugins hide (`voice.hide_video`) out of the call:
    /// a hidden participant's feed is told it shows nowhere, so its video
    /// stops coming, and is taken out of the call's state, so every surface
    /// draws them as with their camera off; one shown again gets it back.
    /// `fresh` after the call's state came anew, with every camera in it;
    /// otherwise only a change of what plugins hide does anything.
    fn plugins_hide_video(&mut self, fresh: bool);
    /// The person started a reply in `room`: the plugins subscribed to
    /// `reply_start` hear the message it answers, its author, and the reply
    /// bar's @ as it starts, which `composer.reply_ping` may set.
    fn plugins_reply_start(&mut self, room: &str, reply: &Compose);
    /// Whether a plugin gates notifications (`notification_pre_show`).
    fn plugins_gate_notifications(&self) -> bool;
    /// Holds a notification while the plugins that gate them answer; it
    /// shows as Icebreak would when none is asked.
    fn plugins_hold_alert(
        &mut self,
        notification: icebreak_protocol::chat::Notification,
    ) -> Vec<AppEffect>;
    /// Holds the person's leave of the call while the plugins with
    /// `voice_pre_leave` answer, which [`MoreNotice::VoiceLeave`] ends; `None`
    /// when no plugin is asked, and the call closes now.
    ///
    /// [`MoreNotice::VoiceLeave`]: icebreak_plugins::bridge::more_calls::MoreNotice::VoiceLeave
    fn plugins_hold_leave(&mut self) -> Option<Vec<AppEffect>>;
    /// One of round 14b's notices from the bridge.
    fn plugins_more_notice(
        &mut self,
        notice: icebreak_plugins::bridge::more_calls::MoreNotice,
    ) -> Vec<AppEffect>;
    /// The person clicked (`clicks` 1) or double-clicked (2) a message with
    /// these keys held: the plugins subscribed to `message_click` are told,
    /// and it is their gesture.
    fn plugins_message_click(&mut self, item: &str, clicks: u8, keys: [bool; 4]);
    /// The Discord session is about to publish `activities`: the plugins'
    /// `activity_pre_publish` chain is asked, or the session told at once to
    /// publish them as they are.
    fn plugins_activities(&mut self, id: u64, activities: Value) -> Vec<AppEffect>;
}
impl PluginsMoreActions for Application {
    fn plugins_picked(
        &mut self,
        kind: &str,
        key: &str,
        name: &str,
        url: Option<&str>,
        inserted: bool,
    ) {
        if self.state.plugins.is_none() {
            return;
        }
        let room = self.state.selected.clone();
        let mut payload = serde_json::json!({
            "kind": kind,
            "id": key,
            "name": name,
            "inserted": inserted,
        });
        if let Some(url) = url {
            payload["url"] = Value::String(url.to_owned());
        }
        let event = envelope(
            EventKind::ExpressionPick,
            self.on_screen_network(),
            room,
            None,
            true,
            payload,
        );
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.observe_gesture(event);
        }
    }

    fn plugins_key(&mut self, down: bool, code: &str, key: Option<&str>, repeat: bool) {
        let kind = if down {
            EventKind::KeyDown
        } else {
            EventKind::KeyUp
        };
        if !self.plugins_on()
            || !self
                .state
                .plugins
                .as_ref()
                .is_some_and(|plugins| plugins.subscribes(kind))
        {
            return;
        }
        let event = key_envelope(kind, self.on_screen_network(), code, key, repeat);
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.observe(event);
        }
    }

    fn plugin_privacy_state(&self) -> Value {
        self.plugin_privacy.clone().unwrap_or_else(|| {
            serde_json::json!({
                "on": false,
                "why": [],
                "surfaces": {},
                "sounds_silenced": false,
                "notifications_silenced": false,
            })
        })
    }

    fn plugins_privacy(&mut self, state: Value) {
        if self.plugin_privacy.as_ref() == Some(&state) {
            return;
        }
        let quiet = self.plugin_privacy.is_none() && state["on"] != Value::Bool(true);
        self.plugin_privacy = Some(state.clone());
        if quiet
            || !self.plugins_on()
            || !self
                .state
                .plugins
                .as_ref()
                .is_some_and(|plugins| plugins.subscribes(EventKind::PrivacyChange))
        {
            return;
        }
        let event = envelope(
            EventKind::PrivacyChange,
            self.on_screen_network(),
            None,
            None,
            true,
            state,
        );
        self.plugins_observe(event);
    }

    fn plugins_media_open(&mut self, kind: &str, item: &str, index: usize) {
        if !self.plugins_on()
            || !self
                .state
                .plugins
                .as_ref()
                .is_some_and(|plugins| plugins.subscribes(EventKind::MediaOpen))
        {
            return;
        }
        let Some(message) = self.state.message(item) else {
            return;
        };
        let attachment = message.attachments.get(index);
        let mut payload = serde_json::json!({
            "kind": kind,
            "message": item,
            "index": index,
        });
        if let Some(attachment) = attachment {
            payload["name"] = Value::String(attachment.name.clone());
            if let Some(url) = &attachment.url {
                payload["url"] = Value::String(url.to_string());
            }
            if let Some((width, height)) = attachment.dimensions {
                payload["width"] = Value::from(width);
                payload["height"] = Value::from(height);
            }
        }
        let room = self.state.room_of(item).cloned();
        let event = envelope(
            EventKind::MediaOpen,
            self.on_screen_network(),
            room,
            None,
            true,
            payload,
        );
        self.plugins_observe(event);
    }

    fn plugins_hide_video(&mut self, fresh: bool) {
        let wanted = self
            .state
            .plugin_slots
            .as_deref()
            .map(icebreak_plugins_ui::slots::Slots::hidden_video)
            .unwrap_or_default();
        if fresh {
            self.plugin_hidden_feeds.clear();
        } else if wanted == self.plugin_hidden_video {
            return;
        }
        if wanted.is_empty() && self.plugin_hidden_feeds.is_empty() {
            self.plugin_hidden_video = wanted;
            return;
        }
        let mut kept = std::mem::take(&mut self.plugin_hidden_feeds);
        for person in &mut self.state.voice.participants {
            if person.local {
                continue;
            }
            let ids = [
                person.id.as_str(),
                person.user.as_str(),
                person.person.as_str(),
            ];
            if wanted.hides(&ids) {
                if let Some(feed) = person.video.take() {
                    feed.show_at(None);
                    kept.retain(|(id, _)| *id != person.id);
                    kept.push((person.id.clone(), feed));
                }
            } else if person.video.is_none()
                && let Some(at) = kept.iter().position(|(id, _)| *id == person.id)
            {
                person.video = Some(kept.remove(at).1);
            }
        }
        // Only the feeds of people still in the call, and still hidden.
        let participants = &self.state.voice.participants;
        kept.retain(|(id, _)| participants.iter().any(|person| person.id == *id));
        self.plugin_hidden_feeds = kept;
        self.plugin_hidden_video = wanted;
    }

    fn plugins_reply_start(&mut self, room: &str, reply: &Compose) {
        let Compose::Reply { item, ping, .. } = reply;
        if !self.plugins_on()
            || !self
                .state
                .plugins
                .as_ref()
                .is_some_and(|plugins| plugins.subscribes(EventKind::ReplyStart))
        {
            return;
        }
        let Some(message) = self.state.message(item) else {
            return;
        };
        let author = ids::sender_of(&message.sender).unwrap_or(&message.sender);
        let payload = serde_json::json!({
            "room": room,
            "message": item,
            "author": author,
            "author_name": message.author,
            "own": message.own,
            "ping": ping,
        });
        let network = self.on_screen_network();
        // Told to every subscriber, one that leaves out the account's own
        // messages too: the payload says whose message it answers.
        let event = envelope(
            EventKind::ReplyStart,
            network,
            Some(room.to_owned()),
            None,
            false,
            payload,
        );
        self.plugins_observe(event);
    }

    fn plugins_gate_notifications(&self) -> bool {
        self.plugins_on()
            && self
                .state
                .plugins
                .as_ref()
                .is_some_and(|plugins| plugins.gates_notifications())
    }

    fn plugins_hold_alert(
        &mut self,
        notification: icebreak_protocol::chat::Notification,
    ) -> Vec<AppEffect> {
        let dnd = self.state.do_not_disturb();
        let direct = self
            .state
            .rooms
            .iter()
            .find(|room| room.id == notification.room)
            .is_some_and(|room| room.direct);
        let pending = icebreak_plugin_api::hook::NotificationPending {
            room: notification.room.clone(),
            message: notification.message.clone(),
            author: notification.author_id.clone(),
            author_name: notification.author.clone(),
            title: String::new(),
            body: notification.body.clone(),
            mention: notification.mention,
            direct,
            dnd,
            status: self
                .state
                .discord()
                .presence
                .map_or("", icebreak_model::chat::AccountPresence::as_wire)
                .to_owned(),
            silent: notification.silent,
            reply_author: notification.reply_author_id.clone(),
            reply_author_name: notification.reply_author.clone(),
            avatar: true,
            show: !dnd,
            quiet: false,
            volume: None,
            buttons: Vec::new(),
        };
        let alert = self.alert(notification);
        let pending = icebreak_plugin_api::hook::NotificationPending {
            title: alert.title.clone(),
            ..pending
        };
        let held = self
            .state
            .plugins
            .as_mut()
            .and_then(|plugins| plugins.notification(pending));
        match held {
            Some(id) => {
                if let Some(plugins) = self.state.plugins.as_mut() {
                    // A notification nobody answers goes when the chain's
                    // deadline does; these are only a few at a time.
                    if plugins.held_alerts.len() >= 64 {
                        plugins.held_alerts.remove(0);
                    }
                    plugins.held_alerts.push((id, alert, dnd));
                }
                Vec::new()
            }
            None if dnd => Vec::new(),
            None => vec![AppEffect::Notify(alert)],
        }
    }

    fn plugins_hold_leave(&mut self) -> Option<Vec<AppEffect>> {
        if !self.state.voice.active() {
            return None;
        }
        let room = self.state.voice.room.clone()?;
        let plugins = self.state.plugins.as_mut()?;
        // A second click while they answer is the same leave.
        if plugins.held_leave.is_some() {
            return Some(Vec::new());
        }
        let id = plugins.voice_leaving(&room)?;
        plugins.held_leave = Some(id);
        Some(Vec::new())
    }

    fn plugins_more_notice(
        &mut self,
        notice: icebreak_plugins::bridge::more_calls::MoreNotice,
    ) -> Vec<AppEffect> {
        use icebreak_plugin_api::hook::NotificationPending;
        use icebreak_plugins::bridge::more_calls::{MoreNotice, Shown, ToastShown};
        match notice {
            MoreNotice::Activity { id, activities } => {
                self.plugins_activities_answered(id, activities)
            }
            // The plugins had their say, or ran out of time: the call
            // closes, unless it already ended some other way.
            MoreNotice::VoiceLeave { id } => {
                let held = self
                    .state
                    .plugins
                    .as_mut()
                    .and_then(|plugins| plugins.held_leave.take_if(|held| *held == id));
                if held.is_none() || !self.state.voice.active() {
                    return Vec::new();
                }
                self.voice_command(icebreak_model::voice::Command::Leave)
            }
            MoreNotice::Toast { id, shown } => {
                let Some(plugins) = self.state.plugins.as_mut() else {
                    return Vec::new();
                };
                let Some(place) = plugins.held_toasts.iter().position(|(held, _)| *held == id)
                else {
                    return Vec::new();
                };
                let (_, mut alert) = plugins.held_toasts.remove(place);
                match shown {
                    ToastShown::AsIs => vec![AppEffect::Notify(alert)],
                    ToastShown::Dropped => Vec::new(),
                    ToastShown::Changed(changed) if !changed.show => Vec::new(),
                    // The words as the gating plugin answered them, within
                    // what a notification holds.
                    ToastShown::Changed(changed) => {
                        let words = |text: &str, most: usize| -> String {
                            text.trim().chars().take(most).collect()
                        };
                        let title = words(&changed.title, NotificationPending::MAX_TITLE);
                        // Who wrote it, apart, would give away what the plugin hid.
                        if title != alert.title {
                            alert.from = None;
                        }
                        alert.title = title;
                        alert.body = words(&changed.text, NotificationPending::MAX_BODY);
                        vec![AppEffect::Notify(alert)]
                    }
                }
            }
            MoreNotice::Notification { id, shown } => {
                let Some(plugins) = self.state.plugins.as_mut() else {
                    return Vec::new();
                };
                let Some(place) = plugins
                    .held_alerts
                    .iter()
                    .position(|(held, ..)| *held == id)
                else {
                    return Vec::new();
                };
                let (_, mut alert, dnd) = plugins.held_alerts.remove(place);
                // A plugin's buttons after Open: their presses are its own,
                // and a click on the notification opens its room as
                // Icebreak's own does.
                let shown = match shown {
                    Shown::Buttons(changed, plugin, buttons) => {
                        alert.plugin = Some(icebreak_protocol::chat::PluginAlert {
                            plugin,
                            click: true,
                            id: String::new(),
                            room: Some(alert.room.clone()),
                            buttons,
                            own: true,
                        });
                        Shown::Changed(changed)
                    }
                    shown => shown,
                };
                match shown {
                    Shown::AsIs if dnd => Vec::new(),
                    Shown::AsIs => vec![AppEffect::Notify(alert)],
                    Shown::Dropped => Vec::new(),
                    Shown::Buttons(..) => Vec::new(),
                    Shown::Changed(changed) if !changed.show => Vec::new(),
                    // The words as the plugin answered them, an empty one
                    // blank (a plugin that hides who wrote it says nothing
                    // in the title); the picture only while it keeps it.
                    Shown::Changed(changed) => {
                        let words = |text: &str, most: usize| -> String {
                            text.trim().chars().take(most).collect()
                        };
                        let title = words(&changed.title, NotificationPending::MAX_TITLE);
                        // Who wrote it, apart, would give away what the plugin hid.
                        if title != alert.title {
                            alert.from = None;
                        }
                        alert.title = title;
                        alert.body = words(&changed.body, NotificationPending::MAX_BODY);
                        if !changed.avatar {
                            alert.picture = None;
                        }
                        alert.quiet = changed.quiet;
                        alert.volume = changed.volume.map(|volume| volume.min(100));
                        vec![AppEffect::Notify(alert)]
                    }
                }
            }
        }
    }

    fn plugins_message_click(&mut self, item: &str, clicks: u8, keys: [bool; 4]) {
        if !self.plugins_hear_clicks() {
            return;
        }
        let Some(message) = self.state.message(item) else {
            return;
        };
        let own = message.own;
        let [ctrl, shift, alt, meta] = keys;
        let payload = serde_json::json!({
            "message": item,
            "clicks": clicks,
            "own": own,
            "ctrl": ctrl,
            "shift": shift,
            "alt": alt,
            "meta": meta,
        });
        let room = self.state.room_of(item).cloned();
        let event = envelope(
            EventKind::MessageClick,
            self.on_screen_network(),
            room,
            None,
            true,
            payload,
        );
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.observe_gesture(event);
        }
    }

    fn plugins_activities(&mut self, id: u64, activities: Value) -> Vec<AppEffect> {
        let as_is = |id: u64| {
            vec![AppEffect::Backend(Command::Plugin(
                icebreak_protocol::chat::PluginCommand::Presence {
                    id,
                    activities: None,
                },
            ))]
        };
        if !self.plugins_on() {
            return as_is(id);
        }
        let Some(plugins) = self.state.plugins.as_mut() else {
            return as_is(id);
        };
        match plugins.activities(activities.clone()) {
            Some(held) => {
                if plugins.held_presence.len() >= 16 {
                    plugins.held_presence.remove(0);
                }
                plugins.held_presence.push((held, id, activities));
                Vec::new()
            }
            None => as_is(id),
        }
    }
}
