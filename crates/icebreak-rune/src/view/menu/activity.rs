//! A profile activity's More menu: View All Activity opens the full
//! profile's Activity tab; on one's own game, Manage Privacy opens
//! Settings' Game Activity.

use crate::view::settings::WindowSettings;
use icebreak_core::{application::Action, i18n::tr};

use super::{Act, Menu, Row};
use crate::{
    view::{profile_look::Tab, settings::Section},
    window::Window,
};

pub(crate) trait WindowMenuActivity {
    /// The menu at `at` on the card of `user`; `privacy` adds Manage Privacy.
    fn open_activity_menu(&mut self, user: &str, privacy: bool, at: (f32, f32));
    /// View All Activity: the full profile, on its Activity tab.
    fn show_all_activity(&mut self);
    /// Manage Privacy: the profile closes and Settings opens on Games.
    fn show_activity_privacy(&mut self);
}

impl WindowMenuActivity for Window {
    fn open_activity_menu(&mut self, user: &str, privacy: bool, at: (f32, f32)) {
        let mut rows = vec![Row::plain(Act::AllActivity, tr("View All Activity"))];
        if privacy {
            rows.push(Row::plain(Act::ActivityPrivacy, tr("Manage Privacy")));
        }
        self.areas.menus.menu = Some(Menu::new(at, user, rows));
    }

    fn show_all_activity(&mut self) {
        crate::view::profile_actions::enlarge(self, Some(Tab::Activity));
    }

    fn show_activity_privacy(&mut self) {
        self.dispatch(Action::CloseProfile);
        self.open_settings_on(Section::Games);
    }
}
