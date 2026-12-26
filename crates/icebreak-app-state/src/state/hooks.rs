//! The hook tables: how the areas below call the ones above.
//!
//! An area calls only the areas under it. The few calls that go the other way
//! (an action dispatched from inside an area, a plugin's tap on what the person
//! types, a menu of the admin area's) go through a table of function pointers
//! that the assembler fills once with `icebreak_core::application::install`, so no
//! area names the area it calls: one indirect call per user action. A program
//! calls it before it makes an [`Application`], and a test through its helper;
//! `dispatch` before it panics.

#[cfg(feature = "plugins")]
use icebreak_model::chat::{Profile, Staged};
use icebreak_protocol::backend::Which;
use std::sync::OnceLock;

use super::*;

/// `dispatch` and `apply`: the two ways in, which the assembler runs.
pub struct Driver {
    pub dispatch: fn(&mut Application, Action) -> Vec<Effect>,
    pub apply: fn(&mut Application, Event) -> Vec<Effect>,
    /// Tells Discord of the person's absence, as the plugins' say changes it.
    pub tell_away: fn(&mut Application, Option<u64>, bool) -> Vec<Effect>,
}

/// What the conversation area asks of the admin area, whose menus and
/// settings are built from the conversation's own.
pub struct AdminTaps {
    pub menu_choices: fn(&Application, &str) -> Vec<MenuChoice>,
    pub offer_invite: fn(&Application, &str, &mut Vec<MenuChoice>),
    pub may_transfer_to: fn(&Application, &str, &str) -> bool,
}

/// What the areas below the plugins ask of them, the taps of the events the
/// application sees. Present only in a build with plugins.
#[cfg(feature = "plugins")]
pub struct PluginTaps {
    pub composer: fn(&mut Application, &str, &str),
    pub typing: fn(&mut Application, &str) -> bool,
    pub reply_start: fn(&mut Application, &str, &Compose),
    pub cancel_held_edit: fn(&mut Application),
    pub edit: fn(&mut Application) -> Option<Vec<Effect>>,
    pub typed_command: fn(&mut Application, &str) -> Option<Vec<Effect>>,
    pub send: fn(&mut Application, &str) -> Option<Vec<Effect>>,
    pub upload: fn(&mut Application, &str, &Staged) -> bool,
    pub picker: fn(&Application) -> icebreak_plugins_ui::prefs::PickerOptions,
    pub picked: fn(&mut Application, &str, &str, &str, Option<&str>, bool),
    pub send_sticker:
        fn(&mut Application, String, icebreak_plugin_api::hook::LockedSticker) -> Vec<Effect>,
    pub media_open: fn(&mut Application, &str, &str, usize),
    pub media: fn(&Application) -> icebreak_plugins_ui::prefs::MediaOptions,
    pub icons: fn(&mut Application, Vec<String>) -> Vec<String>,
    pub hold_leave: fn(&mut Application) -> Option<Vec<Effect>>,
    pub identify: fn(&mut Application, &str, &mut Profile),
}

static DRIVER: OnceLock<Driver> = OnceLock::new();
static ADMIN: OnceLock<AdminTaps> = OnceLock::new();
#[cfg(feature = "plugins")]
static PLUGINS: OnceLock<PluginTaps> = OnceLock::new();

/// Fills the tables; the first call wins, so it may be made again.
pub fn install_hooks(
    driver: Driver,
    admin: AdminTaps,
    #[cfg(feature = "plugins")] plugins: PluginTaps,
) {
    let _ = DRIVER.set(driver);
    let _ = ADMIN.set(admin);
    #[cfg(feature = "plugins")]
    let _ = PLUGINS.set(plugins);
}

fn driver() -> &'static Driver {
    DRIVER.get().expect("icebreak_core::application::install()")
}

fn admin() -> &'static AdminTaps {
    ADMIN.get().expect("icebreak_core::application::install()")
}

#[cfg(feature = "plugins")]
fn plugins() -> &'static PluginTaps {
    PLUGINS
        .get()
        .expect("icebreak_core::application::install()")
}

impl Application {
    /// Something the person did.
    pub fn dispatch(&mut self, action: Action) -> Vec<Effect> {
        (driver().dispatch)(self, action)
    }

    /// Something the backend reported.
    pub fn apply(&mut self, event: Event) -> Vec<Effect> {
        (driver().apply)(self, event)
    }

    /// Tells Discord of the person's absence.
    pub fn tap_tell_discord_away(&mut self, since: Option<u64>, show_idle: bool) -> Vec<Effect> {
        (driver().tell_away)(self, since, show_idle)
    }

    /// The choices of a place's or a person's menu, as the admin area lists them.
    pub fn tap_menu_choices(&self, id: &str) -> Vec<MenuChoice> {
        (admin().menu_choices)(self, id)
    }

    /// Adds "Invite to server" to a person's menu where the admin area allows it.
    pub fn tap_offer_invite(&self, user: &str, choices: &mut Vec<MenuChoice>) {
        (admin().offer_invite)(self, user, choices);
    }

    /// Whether the server's ownership may go to `user`.
    pub fn tap_may_transfer_to(&self, place: &str, user: &str) -> bool {
        (admin().may_transfer_to)(self, place, user)
    }
}

#[cfg(feature = "plugins")]
impl Application {
    pub fn tap_plugins_composer(&mut self, room: &str, text: &str) {
        (plugins().composer)(self, room, text);
    }
    pub fn tap_plugins_typing(&mut self, room: &str) -> bool {
        (plugins().typing)(self, room)
    }
    pub fn tap_plugins_reply_start(&mut self, room: &str, reply: &Compose) {
        (plugins().reply_start)(self, room, reply);
    }
    pub fn tap_cancel_held_edit(&mut self) {
        (plugins().cancel_held_edit)(self);
    }
    pub fn tap_plugins_edit(&mut self) -> Option<Vec<Effect>> {
        (plugins().edit)(self)
    }
    pub fn tap_plugins_typed_command(&mut self, room: &str) -> Option<Vec<Effect>> {
        (plugins().typed_command)(self, room)
    }
    pub fn tap_plugins_send(&mut self, room: &str) -> Option<Vec<Effect>> {
        (plugins().send)(self, room)
    }
    pub fn tap_plugins_upload(&mut self, room: &str, file: &Staged) -> bool {
        (plugins().upload)(self, room, file)
    }
    pub fn tap_plugin_picker(&self) -> icebreak_plugins_ui::prefs::PickerOptions {
        (plugins().picker)(self)
    }
    pub fn tap_plugins_picked(
        &mut self,
        kind: &str,
        key: &str,
        name: &str,
        url: Option<&str>,
        inserted: bool,
    ) {
        (plugins().picked)(self, kind, key, name, url, inserted);
    }
    pub fn tap_plugins_send_sticker(
        &mut self,
        room: String,
        sticker: icebreak_plugin_api::hook::LockedSticker,
    ) -> Vec<Effect> {
        (plugins().send_sticker)(self, room, sticker)
    }
    pub fn tap_plugins_media_open(&mut self, kind: &str, item: &str, index: usize) {
        (plugins().media_open)(self, kind, item, index);
    }
    pub fn tap_plugin_media(&self) -> icebreak_plugins_ui::prefs::MediaOptions {
        (plugins().media)(self)
    }
    pub fn tap_plugin_icons(&mut self, urls: Vec<String>) -> Vec<String> {
        (plugins().icons)(self, urls)
    }
    pub fn tap_plugins_hold_leave(&mut self) -> Option<Vec<Effect>> {
        (plugins().hold_leave)(self)
    }
    pub fn tap_plugins_identify(&mut self, room: &str, profile: &mut Profile) {
        (plugins().identify)(self, room, profile);
    }
}

impl Application {
    pub fn start(&mut self, which: Which) -> Vec<Effect> {
        let network = match &which {
            Which::SignIn(answers) => answers.network,
            Which::Saved => self.state.primary().network,
        };
        self.state.busy = true;
        self.state
            .show_news(format!("Connecting to {}...", network.info().name));
        let mut effects = vec![Effect::Start(which)];
        // The network lists its rooms by the preference from its start.
        if self.state.show_hidden_channels {
            effects.push(Effect::Backend(Command::Account(
                AccountCommand::ShowHiddenChannels(true),
            )));
        }
        effects
    }
}
