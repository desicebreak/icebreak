use super::*;
use icebreak_model::chat::{RecentActivity, Wishlist, WishlistItem, WishlistPlace};

/// The account's card keeps its main profile: a card of the account opened
/// in a server, whose banner, bio and theme are the server's, leaves it be.
#[test]
fn the_account_card_keeps_the_main_profile_not_a_servers() {
    let mut app = new_application();
    app.state.discord_mut().user = Some("1".into());
    let main = Profile {
        id: "1".into(),
        bio: "main".into(),
        theme: Some([1, 2]),
        ..Default::default()
    };
    app.apply(Event::People(PeopleEvent::Profile {
        user: "1".into(),
        result: Ok(Box::new(main.clone())),
    }));
    app.apply(Event::People(PeopleEvent::KeptProfile {
        user: "1".into(),
        profile: Box::new(Profile {
            bio: "server".into(),
            theme: Some([3, 4]),
            joined: Some("1 September 2026".into()),
            ..main.clone()
        }),
    }));
    app.apply(Event::People(PeopleEvent::Profile {
        user: "1".into(),
        result: Ok(Box::new(Profile {
            bio: "server".into(),
            joined: Some("1 September 2026".into()),
            ..main.clone()
        })),
    }));
    assert_eq!(app.state.discord().profile.as_deref(), Some(&main));
}

#[test]
fn the_wishlist_is_asked_for_only_when_its_tab_opens() {
    let mut app = discord_server();
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    let loaded = app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile_with_wishlist(Some("90")))),
        },
    ));
    assert_eq!(wishlist_asked(&loaded), None, "not with the profile");
    assert_eq!(
        wishlist_asked(&app.dispatch(Action::OpenWishlist)),
        Some("90")
    );
    let editor = |app: &Application| app.state.profile_editor.clone().unwrap();
    assert_eq!(editor(&app).wishlist, Wishlist::Loading);
    assert_eq!(
        wishlist_asked(&app.dispatch(Action::OpenWishlist)),
        None,
        "once"
    );

    // Another's answer changes nothing, and this one's stays.
    let items = Wishlist::Loaded(vec![WishlistItem {
        name: "Nitro".into(),
        picture: None,
    }]);
    app.apply(Event::People(PeopleEvent::Wishlist {
        id: "91".into(),
        wishlist: items.clone(),
    }));
    assert_eq!(editor(&app).wishlist, Wishlist::Loading);
    app.apply(Event::People(PeopleEvent::Wishlist {
        id: "90".into(),
        wishlist: items.clone(),
    }));
    assert_eq!(editor(&app).wishlist, items);
    assert_eq!(wishlist_asked(&app.dispatch(Action::OpenWishlist)), None);
}

#[test]
fn a_wishlist_that_failed_is_asked_for_again() {
    let mut app = discord_server();
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile_with_wishlist(Some("90")))),
        },
    ));
    app.dispatch(Action::OpenWishlist);
    app.apply(Event::People(PeopleEvent::Wishlist {
        id: "90".into(),
        wishlist: Wishlist::Failed,
    }));
    assert_eq!(
        app.state.profile_editor.as_ref().unwrap().wishlist,
        Wishlist::Failed
    );
    assert_eq!(
        wishlist_asked(&app.dispatch(Action::OpenWishlist)),
        Some("90")
    );
}

#[test]
fn a_wishlist_opened_early_waits_for_the_profile() {
    let mut app = discord_server();
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    assert_eq!(wishlist_asked(&app.dispatch(Action::OpenWishlist)), None);
    let wishlist = |app: &Application| app.state.profile_editor.clone().unwrap().wishlist;
    assert_eq!(wishlist(&app), Wishlist::Loading);
    let loaded = app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile_with_wishlist(Some("90")))),
        },
    ));
    assert_eq!(wishlist_asked(&loaded), Some("90"));

    // A profile that didn't come can't say where it is, and that's the end of it.
    let mut app = discord_server();
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    app.dispatch(Action::OpenWishlist);
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Err("no".into()),
        },
    ));
    assert_eq!(wishlist(&app), Wishlist::Failed);
}

#[test]
fn someone_elses_lists_are_asked_for_only_when_a_full_profiles_tab_opens() {
    // A card asks for nothing.
    let mut card = full_profile_with_tabs(false);
    assert!(
        card.dispatch(Action::OpenProfileTab(ProfileTab::Wishlist))
            .is_empty()
    );

    let mut app = full_profile_with_tabs(true);
    let asked = app.dispatch(Action::OpenProfileTab(ProfileTab::Wishlist));
    assert_eq!(wishlist_asked(&asked), Some("90"));
    assert!(
        app.dispatch(Action::OpenProfileTab(ProfileTab::Wishlist))
            .is_empty(),
        "once"
    );
    // Only the list it asked for counts.
    app.apply(Event::People(PeopleEvent::Wishlist {
        id: "91".into(),
        wishlist: Wishlist::Hidden,
    }));
    let wishlist = |app: &Application| app.state.profile.as_ref().unwrap().profile.wishlist.clone();
    assert_eq!(wishlist(&app), Wishlist::Loading);
    app.apply(Event::People(PeopleEvent::Wishlist {
        id: "90".into(),
        wishlist: Wishlist::Hidden,
    }));
    assert_eq!(wishlist(&app), Wishlist::Hidden);
    assert!(
        app.dispatch(Action::OpenProfileTab(ProfileTab::Wishlist))
            .is_empty(),
        "private stays private"
    );

    let asked = app.dispatch(Action::OpenProfileTab(ProfileTab::Board));
    let [Effect::Backend(Command::People(PeopleCommand::ProfileBoard { user, widgets }))] =
        asked.as_slice()
    else {
        panic!("it should ask for the names on the board");
    };
    assert_eq!(user, "2");
    let mut named = widgets.clone();
    named[0].games[0].name = "Made-up Racers".into();
    assert!(
        app.dispatch(Action::OpenProfileTab(ProfileTab::Board))
            .is_empty(),
        "once"
    );
    app.apply(Event::People(PeopleEvent::ProfileBoard {
        user: "2".into(),
        widgets: named,
    }));
    let profile = app.state.profile.as_ref().unwrap().profile.clone();
    assert!(profile.board_named);
    assert_eq!(profile.widgets[0].games[0].name, "Made-up Racers");
}

#[test]
fn a_profile_coming_after_a_tab_opened_keeps_what_it_asked_and_asks_what_it_didnt() {
    let mut app = full_profile_with_tabs(true);
    {
        let view = app.state.profile.as_mut().map(Arc::make_mut).unwrap();
        view.loading = true;
        view.profile.wishlist_place = None;
    }
    assert!(
        app.dispatch(Action::OpenProfileTab(ProfileTab::Wishlist))
            .is_empty(),
        "the profile will say where it is"
    );
    let fresh = Profile {
        id: "2".into(),
        wishlist_place: Some(WishlistPlace {
            id: "90".into(),
            private: false,
        }),
        ..Default::default()
    };
    let asked = app.apply(Event::People(PeopleEvent::Profile {
        user: "2".into(),
        result: Ok(Box::new(fresh)),
    }));
    assert_eq!(wishlist_asked(&asked), Some("90"));
}

#[test]
fn recent_activity_is_asked_for_once_when_the_activity_tab_opens() {
    let mut app = full_profile_with_tabs(true);
    let asked = app.dispatch(Action::OpenProfileTab(ProfileTab::Activity));
    assert!(matches!(
        asked.as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::ProfileRecent { user }))] if user == "2"
    ));
    assert!(
        app.dispatch(Action::OpenProfileTab(ProfileTab::Activity))
            .is_empty()
    );
    app.apply(Event::People(PeopleEvent::ProfileRecent {
        user: "2".into(),
        recent: vec![RecentActivity {
            title: "A song".into(),
            ..Default::default()
        }],
    }));
    let view = app.state.profile.as_ref().unwrap();
    assert_eq!(view.profile.recent[0].title, "A song");
    // A card asks for none of it.
    let mut card = full_profile_with_tabs(false);
    assert!(
        card.dispatch(Action::OpenProfileTab(ProfileTab::Activity))
            .is_empty()
    );
}

#[test]
fn a_profile_without_a_wishlist_has_an_empty_one() {
    let mut app = discord_server();
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile_with_wishlist(None))),
        },
    ));
    assert_eq!(wishlist_asked(&app.dispatch(Action::OpenWishlist)), None);
    assert_eq!(
        app.state.profile_editor.as_ref().unwrap().wishlist,
        Wishlist::Loaded(Vec::new())
    );
}

/// A Rich Presence button's address is found as Discord's client finds it:
/// in the presence's own metadata, else in what Discord gave for the person's
/// activity, else asked of Discord once; found, it asks before it opens, and
/// without one nothing happens.
#[test]
fn an_activity_buttons_link_comes_from_the_presence_then_the_activity_then_discord() {
    let mut app = new_application();
    let press = |session: &str, index: usize, metadata: bool, url: Option<&str>| {
        Action::OpenActivityButton(ActivityButtonPress {
            user: "2".into(),
            session: Some(session.into()),
            application: Some("900".into()),
            index,
            metadata,
            url: url.map(str::to_owned),
        })
    };
    let opens = |effects: &[Effect]| -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::AskToOpen(url) => Some(url.clone()),
                _ => None,
            })
            .collect()
    };
    let asked = |effects: &[Effect]| -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Backend(Command::People(PeopleCommand::ActivityLinks {
                    user,
                    session,
                    application,
                })) => Some(format!("{user} {session} {application}")),
                _ => None,
            })
            .collect()
    };
    let came = |session: &str| {
        Event::People(PeopleEvent::ActivityLinks {
            user: "2".into(),
            session: session.into(),
            application: "900".into(),
            result: Ok(vec![
                Some("https://factorio.com/".into()),
                Some("https://mods.factorio.com/".into()),
            ]),
        })
    };
    // The presence's own metadata: its address, with nothing asked.
    let effects = app.dispatch(press("s1", 0, true, Some("https://factorio.com/")));
    assert_eq!(opens(&effects), ["https://factorio.com/"]);
    assert!(asked(&effects).is_empty());
    // Metadata with no address for the button: nothing, and nothing asked.
    assert!(app.dispatch(press("s1", 1, true, None)).is_empty());
    assert_eq!(app.state.notice, None);

    // No metadata: Discord is asked once, by the activity, and its answer
    // opens the button clicked.
    let effects = app.dispatch(press("s1", 1, false, None));
    assert_eq!(asked(&effects), ["2 s1 900"]);
    assert!(
        app.dispatch(press("s1", 1, false, None)).is_empty(),
        "on its way"
    );
    assert_eq!(
        opens(&app.apply(came("s1"))),
        ["https://mods.factorio.com/"]
    );
    // What came is the activity's: a second click, on either button, asks
    // no more.
    for (index, url) in [
        (1, "https://mods.factorio.com/"),
        (0, "https://factorio.com/"),
    ] {
        let effects = app.dispatch(press("s1", index, false, None));
        assert_eq!(opens(&effects), [url]);
        assert!(asked(&effects).is_empty(), "no second request");
    }
    // A list too short for the button does nothing, and asks nothing.
    assert!(app.dispatch(press("s1", 2, false, None)).is_empty());
    assert_eq!(app.state.notice, None);

    // A new activity of the same person's is asked about afresh; an answer
    // for the one before, coming late, opens nothing.
    assert_eq!(
        asked(&app.dispatch(press("s2", 1, false, None))),
        ["2 s2 900"]
    );
    assert!(opens(&app.apply(came("s1"))).is_empty());
    assert_eq!(
        opens(&app.apply(came("s2"))),
        ["https://mods.factorio.com/"]
    );

    // A failed answer says so, and the next click asks again.
    assert_eq!(asked(&app.dispatch(press("s3", 0, false, None))).len(), 1);
    app.apply(Event::People(PeopleEvent::ActivityLinks {
        user: "2".into(),
        session: "s3".into(),
        application: "900".into(),
        result: Err("Discord is unreachable".into()),
    }));
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Couldn't open the button's link: Discord is unreachable")
    );
    assert_eq!(asked(&app.dispatch(press("s3", 0, false, None))).len(), 1);
    app.apply(came("s3"));

    // The account going takes what Discord gave it: the next click asks.
    app.apply(Event::Account(Network::Discord, AccountEvent::Unlinked));
    assert_eq!(asked(&app.dispatch(press("s3", 1, false, None))).len(), 1);
}

#[test]
fn a_dms_panel_asks_once_for_what_it_shows_but_not_a_private_wishlist() {
    use icebreak_discord_api::service::{Conversation, Snapshot, Status};
    let came = |profile: Profile| {
        Event::People(PeopleEvent::Profile {
            user: "2".into(),
            result: Ok(Box::new(profile)),
        })
    };
    let panel = |private: bool| {
        let mut profile = full_profile_with_tabs(false)
            .state
            .profile
            .map(|view| view.profile.clone())
            .unwrap();
        profile.wishlist_place.as_mut().unwrap().private = private;
        let mut app = new_application();
        app.apply(discord_event(Snapshot {
            status: Status::Online,
            conversations: vec![Arc::new(Conversation {
                id: "30".into(),
                name: "Bea".into(),
                person: Some("2".into()),
                people: 2,
                ..Default::default()
            })],
            ..Default::default()
        }));
        app.dispatch(Action::ShowProfilePanel(true));
        assert!(app.state.panel_profile.as_ref().unwrap().loading);
        let asked = app.apply(came(profile.clone()));
        (app, asked, profile)
    };
    let count = |asked: &[Effect]| {
        asked
            .iter()
            .filter(|effect| {
                matches!(
                    effect,
                    Effect::Backend(Command::People(
                        PeopleCommand::ProfileRecent { .. } | PeopleCommand::ProfileBoard { .. }
                    ))
                )
            })
            .count()
    };
    let wishes = |asked: &[Effect]| {
        asked
            .iter()
            .filter(|effect| wishlist_asked(std::slice::from_ref(effect)).is_some())
            .count()
    };
    let (mut app, asked, profile) = panel(false);
    assert_eq!((count(&asked), wishes(&asked)), (2, 1));
    let again = app.apply(came(profile));
    assert_eq!((count(&again), wishes(&again)), (0, 0), "once");
    app.apply(Event::People(PeopleEvent::ProfileRecent {
        user: "2".into(),
        recent: vec![RecentActivity::default()],
    }));
    app.apply(Event::People(PeopleEvent::Wishlist {
        id: "90".into(),
        wishlist: Wishlist::Loaded(Vec::new()),
    }));
    let shown = &app.state.panel_profile.as_ref().unwrap().profile;
    assert_eq!(shown.recent.len(), 1);
    assert_eq!(shown.wishlist, Wishlist::Loaded(Vec::new()));

    let (_, asked, _) = panel(true);
    assert_eq!((count(&asked), wishes(&asked)), (2, 0));
}
