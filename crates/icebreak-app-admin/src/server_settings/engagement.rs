//! Engagement: where system messages go and which, how members who set
//! nothing are notified, and where idle members move, as Discord's client
//! shows them on that page and saves them with `PATCH /guilds/{id}`.

#[cfg(test)]
use icebreak_app_state::chat::GuildSettings;
#[cfg(test)]
use icebreak_app_state::chat::ServerSettingsChange;
#[cfg(test)]
use icebreak_app_state::state::server_settings::engagement::BOOSTED;
#[cfg(test)]
use icebreak_app_state::state::server_settings::engagement::EngagementPage;
#[cfg(test)]
use icebreak_app_state::state::server_settings::engagement::SETUP_TIPS;
#[cfg(test)]
use icebreak_app_state::state::server_settings::engagement::WELCOME;

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> EngagementPage {
        EngagementPage::new(GuildSettings {
            system_channel: Some("11".into()),
            system_flags: 16,
            afk_timeout: 300,
            ..Default::default()
        })
    }

    #[test]
    fn a_toggle_flips_its_bit_and_keeps_the_rest() {
        let mut page = page();
        assert!(page.sends(WELCOME));
        page.toggle(WELCOME);
        page.toggle(SETUP_TIPS);
        assert!(!page.sends(WELCOME) && !page.sends(SETUP_TIPS));
        let Some(ServerSettingsChange::Guild { system_flags, .. }) = page.change() else {
            panic!("a change");
        };
        assert_eq!(system_flags, Some(16 | WELCOME | SETUP_TIPS));
        page.toggle(WELCOME);
        page.toggle(SETUP_TIPS);
        assert!(page.change().is_none());

        // Without a channel, there's nothing to send them to.
        page.system_channel = None;
        page.toggle(BOOSTED);
        assert!(page.sends(BOOSTED));
    }

    #[test]
    fn a_change_elsewhere_follows_unless_the_draft_changed_it() {
        let mut page = page();
        page.afk_timeout = 900;
        page.follow(GuildSettings {
            system_channel: None,
            afk_timeout: 60,
            default_notifications: 1,
            ..Default::default()
        });
        assert_eq!(page.system_channel, None);
        assert_eq!(page.default_notifications, 1);
        assert_eq!(page.afk_timeout, 900, "her own edit stays");
        let Some(ServerSettingsChange::Guild {
            afk_timeout,
            system_channel,
            ..
        }) = page.change()
        else {
            panic!("a change");
        };
        assert_eq!((afk_timeout, system_channel), (Some(900), None));
    }
}
