//! Engagement: where system messages go and which, how members who set
//! nothing are notified, and where idle members move, as Discord's client
//! shows them on that page and saves them with `PATCH /guilds/{id}`.

#[cfg(test)]
use icebreak_app_state::state::server_settings::engagement::BOOSTED;
#[cfg(test)]
use icebreak_app_state::state::server_settings::engagement::EngagementPage;
#[cfg(test)]
use icebreak_app_state::state::server_settings::engagement::SETUP_TIPS;
#[cfg(test)]
use icebreak_app_state::state::server_settings::engagement::WELCOME;
#[cfg(test)]
use icebreak_protocol::chat::GuildSettings;
#[cfg(test)]
use icebreak_protocol::chat::ServerSettingsChange;
#[cfg(test)]
use icebreak_protocol::chat::{ServerInvite, ServerWidget};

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
    fn the_activity_feed_keeps_the_servers_other_features() {
        let mut page = EngagementPage::new(GuildSettings {
            features: vec!["COMMUNITY".into(), "ACTIVITY_FEED_ENABLED_BY_USER".into()],
            ..Default::default()
        });
        assert_eq!(page.activity_feed, Some(true));
        page.toggle_feed();
        let Some(ServerSettingsChange::Guild { features, .. }) = page.change() else {
            panic!("a change");
        };
        assert_eq!(
            features.unwrap(),
            ["COMMUNITY", "ACTIVITY_FEED_DISABLED_BY_USER"]
        );
        page.toggle_feed();
        assert!(page.change().is_none());

        // A server that never chose is offered to turn it off first.
        let mut page = EngagementPage::new(GuildSettings::default());
        assert_eq!(page.activity_feed, None);
        page.toggle_feed();
        assert_eq!(page.activity_feed, Some(false));
    }

    #[test]
    fn the_widgets_image_follows_its_style_and_shows_only_while_its_on() {
        let settings = |enabled| GuildSettings {
            widget: Some(ServerWidget {
                enabled,
                channel: None,
            }),
            widget_address: "https://discord/api/guilds/1/widget".into(),
            ..Default::default()
        };
        let mut page = EngagementPage::new(settings(false));
        page.show_style(2);
        page.widget.as_mut().unwrap().enabled = true;
        assert_eq!(page.widget_image, None, "not until Discord has it on");
        let page = EngagementPage::new(settings(true)).carry(page);
        let image = page.widget_image.as_deref();
        assert_eq!(
            image,
            Some("https://discord/api/guilds/1/widget.png?style=banner2")
        );
        assert!(page.change().is_none(), "the style isn't saved");
    }

    #[test]
    fn the_widgets_invite_is_one_that_lasts() {
        let invite = |code: &str, uses, max_uses, expires| ServerInvite {
            code: code.into(),
            uses,
            max_uses,
            expires,
            ..Default::default()
        };
        let invites = vec![
            invite("old", 2, 0, None),
            invite("used", 12, 0, None),
            invite("brief", 90, 0, Some(1)),
            invite("few", 80, 99, None),
        ];
        let mut page = EngagementPage::new(GuildSettings::default());
        page.take_invites(invites.clone());
        assert_eq!(page.invite.as_deref(), Some("used"));
        page.take_invites(vec![]);
        assert_eq!(page.invite, None);
        let mut page = EngagementPage::new(GuildSettings {
            vanity: Some("crew".into()),
            ..Default::default()
        });
        page.take_invites(invites);
        assert_eq!(page.invite.as_deref(), Some("crew"));
    }

    #[test]
    fn the_widget_stays_when_an_update_leaves_it_out() {
        let widget = ServerWidget {
            enabled: true,
            channel: Some("11".into()),
        };
        let mut page = EngagementPage::new(GuildSettings {
            widget: Some(widget.clone()),
            ..Default::default()
        });
        page.follow(GuildSettings::default());
        assert_eq!(page.widget, Some(widget));
        assert!(page.change().is_none());
        page.widget.as_mut().unwrap().channel = None;
        let Some(ServerSettingsChange::Guild { widget, .. }) = page.change() else {
            panic!("a change");
        };
        assert_eq!(widget.unwrap().channel, None);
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
