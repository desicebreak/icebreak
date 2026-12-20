//! How the window turns plugins on and off and hands their input to the runtime.

use crate::prelude::*;
use icebreak_app_state::state::prelude::*;

/// What the window asks of this area.
pub trait PluginsGlueQueries {
    /// The enabled plugins' manifests from the store, as the interface reads
    /// them: what a plugin installed from Settings changes in the window.
    #[cfg(feature = "plugins")]
    fn plugin_interfaces(&self) -> Vec<icebreak_app_state::plugins::Manifest>;
}

#[doc(hidden)]
pub trait PluginsGlueActions {
    /// Keeps track of what these plugins draw, by their ids and names; none
    /// drops it all.
    #[cfg(feature = "plugins")]
    fn enable_plugins(&mut self, names: Vec<icebreak_app_state::plugins::ui::PluginName>);
    /// Adds these plugins to the ones whose drawings are kept, leaving what the
    /// others drew where it is: what turning a plugin on, or installing one,
    /// does while the window is open.
    #[cfg(feature = "plugins")]
    fn add_plugin_names(&mut self, names: Vec<icebreak_app_state::plugins::ui::PluginName>);
    /// What the person did with a plugin's row or widget goes to its
    /// runtime; a closed notice or toast goes from the interface at once.
    #[cfg(feature = "plugins")]
    fn plugin_input(&mut self, input: icebreak_app_state::plugins::Input) -> Vec<Effect>;
}

impl PluginsGlueQueries for Application {
    #[cfg(feature = "plugins")]
    fn plugin_interfaces(&self) -> Vec<icebreak_app_state::plugins::Manifest> {
        self.state
            .plugins
            .as_ref()
            .map_or_else(Vec::new, |plugins| plugins.interfaces())
    }
}

impl PluginsGlueActions for Application {
    #[cfg(feature = "plugins")]
    fn enable_plugins(&mut self, names: Vec<icebreak_app_state::plugins::ui::PluginName>) {
        self.state.plugin_slots = (!names.is_empty())
            .then(|| Box::new(icebreak_app_state::plugins::slots::Slots::new(names)));
        self.plugin_place_seen = None;
    }

    #[cfg(feature = "plugins")]
    fn add_plugin_names(&mut self, names: Vec<icebreak_app_state::plugins::ui::PluginName>) {
        // A plugin named now may be one off where the person is.
        self.plugin_place_seen = None;
        match &mut self.state.plugin_slots {
            Some(slots) => {
                slots.add_names(names);
            }
            None if !names.is_empty() => {
                self.state.plugin_slots = Some(Box::new(
                    icebreak_app_state::plugins::slots::Slots::new(names),
                ));
            }
            None => {}
        }
        // The rows on screen may have been reported before there were slots to
        // draw in, which asks nothing; a report of the same rows asks nothing
        // either, so they are asked about now.
        if let Some(room) = self.state.selected.clone()
            && !self.visible_messages.is_empty()
        {
            let items = self.visible_messages.clone();
            self.plugins_decorate_visible(&room, &items);
            self.plugins_colour_code_visible(&room, &items);
        }
    }

    #[cfg(feature = "plugins")]
    fn plugin_input(&mut self, input: icebreak_app_state::plugins::Input) -> Vec<Effect> {
        let mut effects = Vec::new();
        // The interface changed when the person clicked, so this is delivered
        // here rather than handed back to the interface to deliver: the runtime
        // that would take it is the one this application owns.
        // A click on the plugin's own toast or notification opens the room it
        // named (at its message, when it named one), as a click in the
        // sidebar would, while that room is still one this account sees; the
        // toast leaves the screen as a notification does.
        if let icebreak_app_state::plugins::Input::Clicked {
            plugin,
            notification,
            room,
            message,
            toast,
            ..
        } = &input
        {
            if let Some(room) = room
                && self.listed_place(room)
            {
                effects.extend(match message {
                    Some(message) => self.dispatch(Action::JumpInRoom {
                        room: room.clone(),
                        item: message.clone(),
                    }),
                    None => self.dispatch(Action::Open(room.clone())),
                });
            }
            if !notification
                && let Some(slots) = &mut self.state.plugin_slots
                && slots.clear_for(
                    plugin,
                    icebreak_app_state::plugins::slots::Slot::Toast,
                    toast.as_deref(),
                )
            {
                effects.push(Effect::Plugin(crate::Effect::Slots));
            }
        }
        // A closed toast of several leaves the screen at once; the plugin
        // hears `dismissed` once the last of its toasts has gone, which is
        // what its slot being empty always told it.
        if let icebreak_app_state::plugins::Input::Dismissed {
            plugin,
            slot,
            toast,
        } = &input
            && let Some(slots) = &mut self.state.plugin_slots
        {
            if slots.clear_for(plugin, *slot, toast.as_deref()) {
                // It leaves the screen now rather than when the plugin next
                // draws: the person closed it, and the plugin hears about it
                // afterwards.
                effects.push(Effect::Plugin(crate::Effect::Slots));
            }
            if toast.is_some() && slots.drawn_by(plugin, *slot).is_some() {
                return effects;
            }
        }
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.deliver(&input);
        }
        effects
    }
}
