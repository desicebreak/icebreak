//! Server Profile: the server's name, icon and description, as Discord's
//! client shows them on that page and saves them with `PATCH
//! /guilds/{id}/profile`.

#[cfg(test)]
use icebreak_app_state::PictureEdit;
#[cfg(test)]
use icebreak_app_state::chat::ServerProfile;
#[cfg(test)]
use icebreak_app_state::chat::ServerSettingsChange;
#[cfg(test)]
use icebreak_app_state::state::server_settings::profile::NAME_LIMIT;
#[cfg(test)]
use icebreak_app_state::state::server_settings::profile::ProfilePage;
#[cfg(test)]
use icebreak_app_state::state::server_settings::profile::SettingsText;

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> ProfilePage {
        ProfilePage::new(ServerProfile {
            name: "Crew".into(),
            description: String::new(),
            icon: Some("https://cdn/icon.png".into()),
        })
    }

    #[test]
    fn a_page_changes_only_what_the_draft_does() {
        let mut page = page();
        assert!(page.change().is_none());
        page.write(SettingsText::Name, " Crew ".into());
        assert!(page.change().is_none(), "spaces at the ends don't count");
        page.write(SettingsText::Description, "Hi".into());
        page.icon = PictureEdit::Reset;
        let Some(ServerSettingsChange::Profile {
            name,
            description,
            icon,
        }) = page.change()
        else {
            panic!("a change");
        };
        assert_eq!((name, description.as_deref()), (None, Some("Hi")));
        assert!(matches!(icon, Some(None)));
        page.undo();
        assert!(page.change().is_none());
        assert_eq!(page.description, "");
    }

    #[test]
    fn a_name_discord_refuses_holds_the_save_back() {
        let mut page = page();
        page.write(SettingsText::Name, "C".into());
        assert!(page.problem().is_some());
        page.write(SettingsText::Name, "C".repeat(NAME_LIMIT + 1));
        assert!(page.problem().is_some());
        page.write(SettingsText::Name, "Co".into());
        assert!(page.problem().is_none());
    }

    #[test]
    #[cfg(feature = "discord")]
    fn a_change_elsewhere_follows_unless_the_draft_changed_it() {
        let mut page = page();
        page.follow("Crew 2".into(), None);
        assert_eq!(page.name, "Crew 2");
        assert!(page.change().is_none());
        page.write(SettingsText::Name, "Mine".into());
        page.follow("Crew 3".into(), None);
        assert_eq!(page.name, "Mine");
        assert_eq!(page.original.name, "Crew 3");
    }
}
