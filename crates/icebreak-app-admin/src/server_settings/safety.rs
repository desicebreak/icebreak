//! Safety Setup: what members must have done before they may talk, whose
//! images Discord filters, and whether moderators need two-factor
//! authentication. As in Discord's client, each choice is saved as it's
//! made, without the bar: the first two with `PATCH /guilds/{id}`, the
//! last with `POST /guilds/{id}/mfa`.

#[cfg(test)]
use icebreak_app_state::chat::GuildSettings;
#[cfg(test)]
use icebreak_app_state::chat::ServerSettingsChange;
#[cfg(test)]
use icebreak_app_state::state::server_settings::safety::MfaRule;
#[cfg(test)]
use icebreak_app_state::state::server_settings::safety::SafetyChoice;
#[cfg(test)]
use icebreak_app_state::state::server_settings::safety::SafetyPage;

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
}
