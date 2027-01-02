//! Safety Setup: what members must have done before they may talk, whose
//! images Discord filters, and whether moderators need two-factor
//! authentication, who may prune, and where Discord's alerts go. As in
//! Discord's client, each choice is saved as it's
//! made, without the bar: all with `PATCH /guilds/{id}`, but
//! two-factor authentication's with `POST /guilds/{id}/mfa`.

#[cfg(test)]
use icebreak_app_state::state::server_settings::safety::MfaRule;
#[cfg(test)]
use icebreak_app_state::state::server_settings::safety::SafetyChoice;
#[cfg(test)]
use icebreak_app_state::state::server_settings::safety::SafetyPage;
#[cfg(test)]
use icebreak_protocol::chat::GuildSettings;
#[cfg(test)]
use icebreak_protocol::chat::ServerSettingsChange;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_community_server_keeps_its_lowest_choices_out_of_reach() {
        let mut page = SafetyPage::new(GuildSettings {
            verification_level: 1,
            ..Default::default()
        });
        assert!(page.offers_verification(0) && page.offers_filter(0));
        page.settings.features = vec!["COMMUNITY".into()];
        assert!(!page.offers_verification(0) && page.offers_verification(4));
        assert!(!page.offers_filter(1) && page.offers_filter(2));
        assert!(
            page.choose(SafetyChoice::Verification(0), MfaRule::May)
                .is_none()
        );
        assert!(matches!(
            page.choose(SafetyChoice::Verification(3), MfaRule::May),
            Some(ServerSettingsChange::Guild {
                verification_level: Some(3),
                explicit_content_filter: None,
                ..
            })
        ));
    }

    #[test]
    fn only_an_owner_with_2fa_changes_whether_moderators_need_it() {
        let mut page = SafetyPage::new(GuildSettings::default());
        let on = SafetyChoice::RequireMfa(true);
        assert!(page.choose(on, MfaRule::NotOwner).is_none());
        assert!(page.choose(on, MfaRule::OwnerWithoutMfa).is_none());
        assert!(matches!(
            page.choose(on, MfaRule::May),
            Some(ServerSettingsChange::MfaLevel(1))
        ));
        page.settings.mfa_level = 1;
        page.settings.features = vec!["DISCOVERABLE".into()];
        assert_eq!(
            page.mfa_lock(MfaRule::May),
            Some("2FA is required while this server is in Server Discovery")
        );
    }

    #[test]
    fn a_switch_sends_every_feature_with_its_own_changed() {
        let mut page = SafetyPage::new(GuildSettings {
            features: vec!["BANNER".into()],
            ..Default::default()
        });
        let sent = |page: &SafetyPage, choice, rule| match page.choose(choice, rule) {
            Some(ServerSettingsChange::Safety {
                features: Some(features),
                alerts_channel: None,
            }) => features,
            _ => vec![],
        };
        assert_eq!(
            sent(&page, SafetyChoice::ShowMembers(true), MfaRule::NotOwner),
            ["BANNER", "ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY"]
        );
        let prune = SafetyChoice::PruneAdmins(true);
        assert!(sent(&page, prune, MfaRule::NotOwner).is_empty());
        assert_eq!(
            sent(&page, prune, MfaRule::OwnerWithoutMfa),
            ["BANNER", "PRUNE_REQUIRES_ADMIN"]
        );
        // Activity Alerts wait for a channel, and on a Community server are
        // on until turned off.
        let (on, off) = (SafetyChoice::Alerts(true), SafetyChoice::Alerts(false));
        assert!(sent(&page, on, MfaRule::NotOwner).is_empty());
        assert!(page.alerts_lock().is_some());
        assert!(matches!(
            page.choose(SafetyChoice::AlertsChannel(11), MfaRule::NotOwner),
            Some(ServerSettingsChange::Safety { features: None, alerts_channel: Some(channel) })
                if channel == "11"
        ));
        page.settings.alerts_channel = Some("11".into());
        assert_eq!(
            sent(&page, on, MfaRule::NotOwner),
            ["BANNER", "NON_COMMUNITY_RAID_ALERTS"]
        );
        page.settings.features = vec!["COMMUNITY".into()];
        assert!(page.alerts() && page.shows_members() && page.members_lock().is_some());
        assert_eq!(
            sent(&page, off, MfaRule::NotOwner),
            ["COMMUNITY", "RAID_ALERTS_DISABLED"]
        );
    }
}
