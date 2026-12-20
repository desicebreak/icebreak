//! Bans: the server's bans, as Discord's client lists them. They're
//! fetched [`BANS_BATCH`] at a time, in Discord's order, and shown
//! [`BANS_PER_PAGE`] to a page; a search asks Discord for more by name or
//! id, and filters those fetched. A ban opens a dialog with its reason and
//! Revoke Ban, which takes Ban Members.

#[cfg(test)]
use icebreak_app_state::chat::Ban;
#[cfg(test)]
use icebreak_app_state::state::server_settings::bans::BANS_BATCH;
#[cfg(test)]
use icebreak_app_state::state::server_settings::bans::BANS_PER_PAGE;
#[cfg(test)]
use icebreak_app_state::state::server_settings::bans::BansPage;

#[cfg(test)]
mod tests {
    use super::*;
    use icebreak_app_state::chat::RoleMember;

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
    fn a_full_batch_offers_a_page_past_it_which_fetches_the_next() {
        let bans: Vec<Ban> = (0..BANS_BATCH)
            .map(|n| ban(&n.to_string(), "someone", None))
            .collect();
        let mut page = BansPage::new(bans);
        assert_eq!(page.pages(), 11);
        assert_eq!(page.on_page().len(), BANS_PER_PAGE);
        assert_eq!(page.go(9), None);
        // A search's find doesn't move where the next batch starts.
        page.take(vec![ban("5000", "found", None)], true);
        assert_eq!(page.go(10), Some("999".into()));
        assert_eq!(page.go(10), None, "once");
        page.take(vec![ban("1000", "last", None)], false);
        assert!(!page.more);
        assert_eq!(page.pages(), 11);
        assert_eq!(page.on_page().len(), 2);
    }

    #[test]
    fn a_search_filters_by_the_first_name_and_every_id() {
        let mut page = BansPage::new(vec![
            ban("1", "Mallory", Some("mal")),
            ban("123456789012345678", "trent", None),
            ban("3", "Eve", Some("eavesdrop")),
        ]);
        page.write("MAL, 123456789012345678, eve".into());
        assert_eq!(page.search(), Some("MAL, 123456789012345678, eve".into()));
        let names: Vec<&str> = page
            .shown()
            .iter()
            .map(|ban| ban.user.name.as_str())
            .collect();
        assert_eq!(names, ["Mallory", "trent"], "only the first name counts");
        page.take(vec![ban("3", "Eve", None), ban("4", "Malcolm", None)], true);
        assert_eq!(page.shown().len(), 3);
        page.write(String::new());
        assert_eq!(page.shown().len(), 4);
    }
}
