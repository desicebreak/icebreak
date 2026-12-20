//! Channel Permissions' draft: the channel's overwrites as Discord has
//! them, and those the draft changes, whole.

#[cfg(test)]
use icebreak_app_state::chat::ChannelOverwrite;
#[cfg(test)]
use icebreak_app_state::chat::OverwriteChange;
#[cfg(test)]
use icebreak_app_state::state::channel_settings::overwrites::OverwriteRules;
#[cfg(test)]
use icebreak_app_state::state::channel_settings::overwrites::OverwriteState;
#[cfg(test)]
use icebreak_app_state::state::channel_settings::overwrites::Overwrites;

#[cfg(test)]
mod tests {
    use super::*;

    fn overwrite(id: &str, member: bool, allow: u64, deny: u64) -> ChannelOverwrite {
        ChannelOverwrite {
            id: id.into(),
            member,
            allow,
            deny,
        }
    }

    #[test]
    fn a_change_back_to_discords_leaves_the_draft_unchanged() {
        let mut page = Overwrites::new(vec![overwrite("20", false, 1 << 11, 0)], "10".into());
        page.selected = "20".into();
        let denied = page.with(&page.shown(), 11, OverwriteState::Deny);
        assert_eq!((denied.allow, denied.deny), (0, 1 << 11));
        page.edit(denied);
        assert!(page.changed());
        let back = page.with(&page.shown(), 11, OverwriteState::Allow);
        page.edit(back);
        assert!(!page.changed());
        // @everyone has none, and neutral is as good as none.
        page.selected = "10".into();
        let neutral = page.with(&page.shown(), 11, OverwriteState::Neutral);
        page.edit(neutral);
        assert!(!page.changed());
    }

    #[test]
    fn private_denies_everyone_access_and_keeps_it_for_this_account() {
        let mut page = Overwrites::new(vec![], "10".into());
        let rules = OverwriteRules {
            me: "1".into(),
            ..Default::default()
        };
        let access = (1 << 10) | (1 << 20);
        page.make_private(true, access, &rules);
        assert!(page.private(access));
        assert_eq!(
            page.draft(),
            [
                overwrite("10", false, 0, access),
                overwrite("1", true, access, 0)
            ]
        );
        page.make_private(false, access, &rules);
        assert!(!page.private(access));
        assert_eq!(page.edits, [overwrite("1", true, access, 0)]);
    }

    #[test]
    fn an_older_snapshot_doesnt_undo_what_discord_took() {
        let before = vec![overwrite("20", false, 0, 0)];
        let mut page = Overwrites::new(before.clone(), "10".into());
        page.selected = "20".into();
        let allowed = page.with(&page.shown(), 11, OverwriteState::Allow);
        page.edit(allowed.clone());
        page.took(OverwriteChange::Put(page.edits.clone()));
        assert!(!page.changed());
        page.follow(before);
        assert_eq!(
            page.original,
            std::slice::from_ref(&allowed),
            "the same snapshot as before"
        );
        let elsewhere = overwrite("20", false, 0, 1 << 11);
        page.follow(vec![elsewhere.clone()]);
        assert_eq!(page.original, [elsewhere]);
    }

    #[test]
    fn locks_follow_discords_rules() {
        let held = OverwriteRules {
            held: 1 << 11,
            ..Default::default()
        };
        assert!(!held.locked(11) && held.locked(13) && held.locked(28));
        let granted = OverwriteRules {
            granted: true,
            ..held
        };
        assert!(!granted.locked(13) && !granted.locked(28));
    }
}
