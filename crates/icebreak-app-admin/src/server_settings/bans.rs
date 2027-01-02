//! Bans: the server's bans, as Discord's client lists them. They're
//! fetched [`BANS_BATCH`] at a time, in Discord's order, and shown
//! in one list; what's typed narrows those fetched, and a search asks Discord
//! for more by name or id. A ban opens a dialog with its reason and Revoke
//! Ban, which takes Ban Members.

#[cfg(test)]
use icebreak_app_state::state::server_settings::bans::BANS_BATCH;
#[cfg(test)]
use icebreak_app_state::state::server_settings::bans::BansPage;
#[cfg(test)]
use icebreak_protocol::chat::Ban;

#[cfg(test)]
mod tests {
    use super::*;
    use icebreak_protocol::chat::RoleMember;

    fn ban(id: &str, name: &str, username: Option<&str>) -> Ban {
        Ban {
            user: RoleMember {
                id: id.into(),
                name: name.into(),
                username: username.map(str::to_owned),
                avatar: String::new(),
            },
            reason: None,
        }
    }

    #[test]
    fn the_last_bans_coming_near_fetch_the_next_batch_once() {
        let bans: Vec<Ban> = (0..BANS_BATCH)
            .map(|n| ban(&n.to_string(), "someone", None))
            .collect();
        let mut page = BansPage::new(bans);
        assert_eq!(page.look(0..20), None, "far from the end");
        assert_eq!(page.on_screen().count(), 20);
        // A search's find doesn't move where the next batch starts.
        page.take(vec![ban("5000", "found", None)], true);
        assert_eq!(page.look(960..980), Some("999".into()));
        assert_eq!(page.look(970..990), None, "once");
        // After a refusal only Load More asks.
        page.refused(false);
        assert_eq!(page.look(980..1000), None);
        assert_eq!(page.fetch_more(), Some("999".into()));
        page.take(
            vec![ban("1000", "last", None), ban("7", "again", None)],
            false,
        );
        assert!(!page.more);
        assert_eq!(page.matches.len(), BANS_BATCH + 2);
        assert_eq!(page.look(980..1000), None);
    }

    #[test]
    fn what_is_typed_filters_by_the_first_name_and_every_id() {
        let mut page = BansPage::new(vec![
            ban("1", "Mallory", Some("mal")),
            ban("123456789012345678", "trent", None),
            ban("3", "Eve", Some("eavesdrop")),
        ]);
        page.write("MAL, 123456789012345678, eve".into());
        let names: Vec<&str> = (0..page.matches.len())
            .filter_map(|place| page.at(place))
            .map(|ban| ban.user.name.as_str())
            .collect();
        assert_eq!(names, ["Mallory", "trent"], "only the first name counts");
        assert!(!page.asked());
        assert_eq!(page.search(), Some("MAL, 123456789012345678, eve".into()));
        assert!(page.asked());
        page.take(vec![ban("3", "Eve", None), ban("4", "Malcolm", None)], true);
        assert_eq!(page.matches.len(), 3);
        page.write(String::new());
        assert_eq!(page.matches.len(), 4);
    }

    #[test]
    fn the_details_show_the_chosen_ban_else_the_first() {
        let mut page = BansPage::new(vec![ban("1", "Mallory", None), ban("2", "Trent", None)]);
        let shown = |page: &BansPage| page.chosen_ban().map(|ban| ban.user.id.clone());
        assert_eq!(shown(&page).as_deref(), Some("1"));
        page.chosen = Some("2".into());
        assert_eq!(shown(&page).as_deref(), Some("2"));
        page.follow(ban("2", "Trent", None), false);
        assert_eq!(shown(&page).as_deref(), Some("1"));
    }

    #[test]
    fn each_ban_is_looked_up_once_and_again_after_it_was_lifted() {
        use icebreak_protocol::chat::BanRecord;
        let mallory = || ban("1", "Mallory", None);
        let mut page = BansPage::new(vec![mallory(), ban("2", "Trent", None)]);
        let record = BanRecord {
            by: Some("bob".into()),
            at: 5,
        };
        assert_eq!(page.trace("9".into()), None, "no such ban");
        assert_eq!(page.trace("1".into()), Some("1".into()));
        assert_eq!(page.trace("2".into()), Some("2".into()));
        assert_eq!(page.trace("1".into()), None, "while Discord answers");
        // An answer is its own ban's, whichever shows when it comes.
        page.traced("1", Some(record.clone()));
        page.traced("2", None);
        assert_eq!(page.record("1"), Some(&record));
        assert_eq!(page.record("2"), None);
        assert_eq!(page.trace("1".into()), None);
        assert_eq!(page.trace("2".into()), None, "gone from the log");
        page.follow(mallory(), false);
        page.traced("1", Some(record));
        page.follow(mallory(), true);
        assert_eq!(page.record("1"), None);
        assert_eq!(page.trace("1".into()), Some("1".into()));
    }
}
