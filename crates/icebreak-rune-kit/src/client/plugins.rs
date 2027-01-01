//! The plugin system, which the window opens: with a session that starts
//! where plugins are kept, and with the first thing Settings → Plugins asks.

use icebreak_app_plugins::prelude::*;
use icebreak_app_state::plugins;
use icebreak_plugins_ui::page::Request;
use icebreak_protocol::chat::Event;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::Client;

/// The plugin system's notices on their way to the window. They outlive a
/// session: signing out takes the system with it, and the next one sends on.
#[derive(Default)]
pub(super) struct Notices {
    sender: Option<UnboundedSender<Event>>,
    receiver: Option<UnboundedReceiver<Event>>,
}

impl Client {
    /// The plugin system's notices, once, for the pump.
    pub fn take_plugin_events(&mut self) -> Option<UnboundedReceiver<Event>> {
        self.plugin_notices.receiver.take()
    }

    /// Opens the plugin system for a session that starts. With no plugin kept
    /// and no development folder it waits for Settings to ask; with every
    /// plugin off it still opens, as the last run may have crashed on one.
    pub(super) fn start_plugins(&mut self) {
        if plugins::any_kept(&self.root) {
            self.open_plugins();
        }
    }

    /// Opens it unless it is open, or this run has none: `--no-plugins`, and
    /// the sample conversations of `--preview`.
    fn open_plugins(&mut self) {
        let state = &self.app.state;
        if state.plugins.is_some() || state.preview || plugins::safe_mode() {
            return;
        }
        let notices = &mut self.plugin_notices;
        let sender = notices.sender.get_or_insert_with(|| {
            let (sender, receiver) = unbounded_channel();
            notices.receiver = Some(receiver);
            sender
        });
        let effects = self
            .app
            .open_plugins(&self.root, &self.version, sender.clone());
        self.execute(effects);
    }

    /// Carries out what Settings → Plugins asked. Where the system can't
    /// open, the request's own answer says so.
    pub fn plugins_page_request(&mut self, request: Request) {
        self.open_plugins();
        let effects = self.app.plugins_page_request(request);
        self.execute(effects);
    }
}
