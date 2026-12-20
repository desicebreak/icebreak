//! Round 14b in the application: what plugins asked of the picker, and the
//! events of what the person picked.

mod actions;
mod call;

use super::*;

pub use actions::PluginsMoreActions;
pub use call::PluginsMoreCall;
/// What the window asks of this area.
pub trait PluginsMoreQueries {
    /// What plugins asked of the expression picker and the suggestions.
    fn plugin_picker(&self) -> icebreak_app_state::plugins::prefs::PickerOptions;
    /// Whether a plugin listens for keys (`key_down` or `key_up`), which the
    /// window asks before it listens for every key itself.
    fn plugins_hear_keys(&self) -> bool;
    /// What plugins asked of the picture viewer and the players.
    fn plugin_media(&self) -> icebreak_app_state::plugins::prefs::MediaOptions;
    /// How links open, as plugins asked (`ui.link_options`).
    fn plugin_links(&self) -> icebreak_app_state::plugins::prefs::LinkOptions;
    /// What running plugins say of streamer mode (`privacy.request`).
    fn plugin_privacy(&self) -> icebreak_app_state::plugins::prefs::PrivacyAsks;
    /// How the account goes idle, as a plugin asked
    /// (`presence.idle_options`).
    fn plugin_idle_options(&self) -> Option<icebreak_app_state::plugins::prefs::IdleOptions>;
    /// The parts of the window plugins hide while they run
    /// (`ui.hide_parts`), over what their manifests hide, each with its
    /// plugin's id.
    fn plugin_hidden_parts(&self) -> Vec<(icebreak_app_state::plugins::ui::Part, String)>;
    /// The colours plugins lay over the theme while they run
    /// (`ui.set_colors`): token, colour and the plugin's id.
    fn plugin_colours(&self) -> Vec<(&'static str, u32, String)>;
    /// Whether a plugin listens for clicks on messages, which the timeline
    /// asks before it listens for them itself.
    fn plugins_hear_clicks(&self) -> bool;
}

trait PluginsMoreHelpers {
    /// Tells Discord again of the absence the window last reported, as the
    /// plugins' say changed.
    fn retell_discord_away(&mut self) -> Vec<AppEffect>;
    /// Keeps a plugin's ask about the window's look (its hidden parts, its
    /// colours) with its other asks, which go when it stops, and has the
    /// window build its overrides again when the ask changed anything.
    fn plugins_set_look(
        &mut self,
        plugin: &PluginId,
        pref: icebreak_app_state::plugins::prefs::Pref,
    ) -> (Vec<AppEffect>, HostReturn);
    /// The chain's answer about held activities, for the session.
    fn plugins_activities_answered(
        &mut self,
        held: u64,
        activities: Option<Value>,
    ) -> Vec<AppEffect>;
}

impl PluginsMoreQueries for Application {
    fn plugin_picker(&self) -> icebreak_app_state::plugins::prefs::PickerOptions {
        self.state
            .plugin_slots
            .as_deref()
            .map(icebreak_app_state::plugins::slots::Slots::picker_options)
            .unwrap_or_default()
    }

    fn plugins_hear_keys(&self) -> bool {
        self.plugins_on()
            && self.state.plugins.as_ref().is_some_and(|plugins| {
                plugins.subscribes(EventKind::KeyDown) || plugins.subscribes(EventKind::KeyUp)
            })
    }
    fn plugin_media(&self) -> icebreak_app_state::plugins::prefs::MediaOptions {
        self.state
            .plugin_slots
            .as_deref()
            .map(icebreak_app_state::plugins::slots::Slots::media_options)
            .unwrap_or_default()
    }

    fn plugin_links(&self) -> icebreak_app_state::plugins::prefs::LinkOptions {
        self.state
            .plugin_slots
            .as_deref()
            .map(icebreak_app_state::plugins::slots::Slots::link_options)
            .unwrap_or_default()
    }

    fn plugin_privacy(&self) -> icebreak_app_state::plugins::prefs::PrivacyAsks {
        self.state
            .plugin_slots
            .as_deref()
            .map(icebreak_app_state::plugins::slots::Slots::privacy_asks)
            .unwrap_or_default()
    }

    fn plugin_idle_options(&self) -> Option<icebreak_app_state::plugins::prefs::IdleOptions> {
        self.state
            .plugin_slots
            .as_deref()
            .and_then(icebreak_app_state::plugins::slots::Slots::idle_options)
    }

    fn plugin_hidden_parts(&self) -> Vec<(icebreak_app_state::plugins::ui::Part, String)> {
        self.state
            .plugin_slots
            .as_deref()
            .map(icebreak_app_state::plugins::slots::Slots::hidden_parts)
            .unwrap_or_default()
    }

    fn plugin_colours(&self) -> Vec<(&'static str, u32, String)> {
        self.state
            .plugin_slots
            .as_deref()
            .map(icebreak_app_state::plugins::slots::Slots::colours)
            .unwrap_or_default()
    }
    fn plugins_hear_clicks(&self) -> bool {
        self.plugins_on()
            && self
                .state
                .plugins
                .as_ref()
                .is_some_and(|plugins| plugins.subscribes(EventKind::MessageClick))
    }
}

impl PluginsMoreHelpers for Application {
    fn retell_discord_away(&mut self) -> Vec<AppEffect> {
        match self.state.away_told {
            Some((since, show_idle)) => self.tap_tell_discord_away(since, show_idle),
            None => Vec::new(),
        }
    }
    fn plugins_set_look(
        &mut self,
        plugin: &PluginId,
        pref: icebreak_app_state::plugins::prefs::Pref,
    ) -> (Vec<AppEffect>, HostReturn) {
        let changed = self.state.plugin_slots.as_mut().is_some_and(|slots| {
            slots.apply(icebreak_app_state::plugins::slots::Output::Pref {
                plugin: plugin.to_string(),
                pref,
            })
        });
        let effects = if changed {
            vec![AppEffect::Plugin(Effect::Interface)]
        } else {
            Vec::new()
        };
        (effects, HostReturn::Ok(Value::Bool(true)))
    }

    fn plugins_activities_answered(
        &mut self,
        held: u64,
        activities: Option<Value>,
    ) -> Vec<AppEffect> {
        let Some(plugins) = self.state.plugins.as_mut() else {
            return Vec::new();
        };
        let Some(place) = plugins
            .held_presence
            .iter()
            .position(|(chain, ..)| *chain == held)
        else {
            return Vec::new();
        };
        let (_, id, before) = plugins.held_presence.remove(place);
        // The custom status is the person's own, never a plugin's to take:
        // it stays first whatever the chain left.
        let activities = activities.map(|answer| {
            let custom = before
                .as_array()
                .into_iter()
                .flatten()
                .filter(|activity| activity["type"].as_u64() == Some(4))
                .cloned();
            let theirs = answer
                .as_array()
                .into_iter()
                .flatten()
                .filter(|activity| activity.is_object() && activity["type"].as_u64() != Some(4))
                .take(10)
                .cloned();
            Value::Array(custom.chain(theirs).collect())
        });
        vec![AppEffect::Backend(Command::Discord(
            icebreak_app_state::chat::DiscordCommand::PluginPresence { id, activities },
        ))]
    }
}

/// A `key_down` or `key_up` as the plugins are told it: the whole window's,
/// as `document`'s listener is, so it has no room and a room filter never
/// narrows it to one conversation; `key` only for a key that types nothing,
/// and a key coming up never repeats.
pub fn key_envelope(
    kind: EventKind,
    network: icebreak_plugin_api::event::Network,
    code: &str,
    key: Option<&str>,
    repeat: bool,
) -> EventEnvelope {
    let mut payload =
        serde_json::json!({ "code": code, "repeat": repeat && kind == EventKind::KeyDown });
    if let Some(key) = key {
        payload["key"] = serde_json::Value::from(key);
    }
    envelope(kind, network, None, None, false, payload)
}

/// The source `voice.go_live` names, from what Go Live's menu would list:
/// a screen, a window or a camera by its id or a name its title contains.
/// Where the system's dialog picks (a Wayland session), a screen or a window
/// is whatever it picks.
fn share_source(
    asked: &icebreak_plugin_api::call::ShareSource,
) -> Result<icebreak_media::stream_worker::Source, String> {
    use icebreak_media::stream_worker::Source;
    let name = asked.name.as_deref().map(str::to_lowercase);
    let named = |title: &str, program: Option<&str>| {
        name.as_deref().is_none_or(|name| {
            title.to_lowercase().contains(name)
                || program.is_some_and(|program| program.to_lowercase().contains(name))
        })
    };
    let id_is = |id: &str| asked.id.as_deref().is_none_or(|wanted| wanted == id);
    if asked.kind == "camera" {
        return icebreak_media::camera::list()
            .into_iter()
            .find(|device| id_is(&device.id) && named(&device.name, None))
            .map(|device| Source::Camera(device.id))
            .ok_or_else(|| "no camera like that is here".to_owned());
    }
    if icebreak_media::stream_worker::portal_picks() {
        return Ok(Source::Screen);
    }
    let window = asked.kind == "window";
    icebreak_media::stream_worker::shareable()
        .into_iter()
        .find(|listed| match listed.source {
            Source::Display(id) if !window => id_is(&id.to_string()) && named(&listed.title, None),
            Source::Window(id) if window => {
                (asked.id.is_some() || asked.name.is_some())
                    && id_is(&id.to_string())
                    && named(&listed.title, listed.program.as_deref())
            }
            _ => false,
        })
        .map(|listed| listed.source)
        .ok_or_else(|| {
            if window {
                "no window like that is open: give its id or a name its title holds".to_owned()
            } else {
                "no screen like that is here".to_owned()
            }
        })
}

fn not_in_a_call() -> HostReturn {
    HostReturn::Error {
        message: "this account isn't in a call".to_owned(),
    }
}
