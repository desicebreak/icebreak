//! Boost Perks: the banner, the invite background and the boost progress
//! bar, each at the boost level that unlocks it, as Discord's client shows
//! them on that page and saves them with `PATCH /guilds/{id}`.

#[cfg(test)]
use icebreak_app_state::PictureEdit;
#[cfg(test)]
use icebreak_app_state::chat::GuildSettings;
#[cfg(test)]
use icebreak_app_state::chat::ServerPicture;
#[cfg(test)]
use icebreak_app_state::chat::ServerSettingsChange;
#[cfg(test)]
use icebreak_app_state::state::server_settings::boost::BoostPage;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_picture_unlocks_at_its_level() {
        let at = |premium_tier, features: &[&str]| {
            BoostPage::new(GuildSettings {
                premium_tier,
                features: features
                    .iter()
                    .map(|feature| (*feature).to_owned())
                    .collect(),
                ..Default::default()
            })
        };
        let none = at(0, &[]);
        assert!(!none.unlocked(ServerPicture::Splash) && !none.unlocked(ServerPicture::Banner));
        let one = at(1, &[]);
        assert!(one.unlocked(ServerPicture::Splash) && !one.unlocked(ServerPicture::Banner));
        let two = at(2, &[]);
        assert!(two.unlocked(ServerPicture::Banner) && !two.animated(ServerPicture::Banner));
        assert!(at(0, &["BANNER", "ANIMATED_BANNER"]).animated(ServerPicture::Banner));
    }

    #[test]
    fn removing_a_picture_discord_has_changes_it() {
        let mut page = BoostPage::new(GuildSettings {
            premium_tier: 2,
            banner: Some("https://cdn/banner.png".into()),
            ..Default::default()
        });
        page.splash = PictureEdit::Reset;
        assert!(page.change().is_none(), "there was no background to remove");
        page.banner = PictureEdit::Reset;
        let Some(ServerSettingsChange::Guild { banner, splash, .. }) = page.change() else {
            panic!("a change");
        };
        assert!(matches!(banner, Some(None)) && splash.is_none());
        assert_eq!(page.picture(ServerPicture::Banner), (None, None));
    }
}
