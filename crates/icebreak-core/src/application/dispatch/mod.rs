//! The assembler of the application: the `match`es that send every action and every event to
//! the area that handles it.

mod actions;
mod driver;
mod events;

pub use actions::*;
pub use driver::*;
pub use events::*;

use crate::application::prelude::*;
use icebreak_app_admin::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::Application;

/// Fills the hook tables with this crate's `dispatch`, `apply` and taps. A program calls it once
/// before it makes an [`Application`], or makes it with [`new_application`], which does; calling it
/// again does nothing.
pub fn install() {
    #[cfg(feature = "plugins")]
    use icebreak_app_state::state::PluginTaps;
    use icebreak_app_state::state::{AdminTaps, Driver, install_hooks};
    #[cfg(feature = "plugins")]
    icebreak_app_state::plugins::set_log_file(crate::logging::log_file);
    icebreak_app_state::state::install_network_taps(super::network_taps::network_taps());
    install_hooks(
        Driver {
            dispatch: |app, action| app.drive(action),
            apply: |app, event| app.drive_event(event),
            tell_away: |app, since, show_idle| app.tell_discord_away(since, show_idle),
        },
        AdminTaps {
            menu_choices: |app, id| app.menu_choices(id),
            offer_invite: |app, user, choices| app.offer_invite(user, choices),
            may_transfer_to: |app, place, user| app.may_transfer_to(place, user),
        },
        #[cfg(feature = "plugins")]
        PluginTaps {
            composer: |app, room, text| app.plugins_composer(room, text),
            typing: |app, room| app.plugins_typing(room),
            reply_start: |app, room, reply| app.plugins_reply_start(room, reply),
            cancel_held_edit: |app| app.cancel_held_edit(),
            edit: |app| app.plugins_edit(),
            typed_command: |app, room| app.plugins_typed_command(room),
            send: |app, room| app.plugins_send(room),
            upload: |app, room, file| app.plugins_upload(room, file),
            picker: |app| app.plugin_picker(),
            picked: |app, kind, key, name, url, inserted| {
                app.plugins_picked(kind, key, name, url, inserted);
            },
            send_sticker: |app, room, sticker| app.plugins_send_sticker(room, sticker),
            media_open: |app, kind, item, index| app.plugins_media_open(kind, item, index),
            media: |app| app.plugin_media(),
            icons: |app, urls| app.plugin_icons(urls),
            hold_leave: |app| app.plugins_hold_leave(),
            identify: |app, room, profile| app.plugins_identify(room, profile),
        },
    );
}

/// An application with the hook tables filled: what a program or a test makes one with, since
/// an [`Application`] cannot dispatch before [`install`] has run.
pub fn new_application() -> Application {
    install();
    Application::default()
}
