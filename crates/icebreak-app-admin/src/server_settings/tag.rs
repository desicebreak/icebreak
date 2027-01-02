//! Server Tag and Boost Perks' custom invite link, whose drafts the bar
//! saves.

use super::*;
use icebreak_app_state::TagInput;

#[doc(hidden)]
pub trait ServerSettingsTagActions {
    /// Something done on Server Tag.
    fn tag_input(&mut self, input: TagInput);
    /// Writes the custom invite link, which takes Create Invite too.
    fn write_vanity(&mut self, text: String);
}

impl ServerSettingsTagActions for Application {
    fn tag_input(&mut self, input: TagInput) {
        if let Some(Page::Tag(page)) = self.editable_page() {
            page.input(input);
        }
    }

    fn write_vanity(&mut self, text: String) {
        let may = self
            .settings_server()
            .is_some_and(|server| self.may(&server, Permission::CreateInvite));
        if let Some(Page::BoostPerks(page)) = self.editable_page()
            && may
        {
            page.write_vanity(&text);
        }
    }
}
