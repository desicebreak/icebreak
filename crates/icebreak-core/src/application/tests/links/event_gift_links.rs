use super::*;
use icebreak_protocol::chat::{EventPreview, GiftPreview, OAuthGuild, OAuthPreview};

#[test]
fn an_event_link_shows_the_event_and_marks_interest_on_the_click() {
    let event = |interested: bool, over: bool| EventPreview {
        event: "11".into(),
        guild: "10".into(),
        name: "Alien meetup".into(),
        description: Some("Aliens only!".into()),
        starts_at: 1_800_000_000,
        ends_at: None,
        room: Some("discord:10:13".into()),
        location: None,
        creator: Some("Dziurwa".into()),
        interested_count: Some(7),
        active: false,
        over,
        interested,
    };
    let mut app = discord_server();
    let effects = app.dispatch(Action::Place(PlaceAction::OpenEventLink {
        guild: "10".into(),
        event: "11".into(),
    }));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ResolveEvent { guild, event }))]
            if guild == "10" && event == "11"
    ));
    assert!(app.state.scheduled_event.as_ref().unwrap().resolving);
    // Interest changes only from the click, once the event shows.
    assert!(
        app.dispatch(Action::Place(PlaceAction::ToggleEventInterest))
            .is_empty()
    );
    app.apply(Event::Server(ServerEvent::EventResolved {
        event: "other".into(),
        result: Ok(event(false, false)),
    }));
    assert!(
        app.state
            .scheduled_event
            .as_ref()
            .unwrap()
            .preview
            .is_none()
    );
    app.apply(Event::Server(ServerEvent::EventResolved {
        event: "11".into(),
        result: Ok(event(false, false)),
    }));
    let shown = app.state.scheduled_event.clone().unwrap();
    assert!(!shown.resolving);
    assert_eq!(shown.preview.unwrap().name, "Alien meetup");

    let effects = app.dispatch(Action::Place(PlaceAction::ToggleEventInterest));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::SetEventInterest { preview, interested: true }))]
            if preview.event == "11"
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::ToggleEventInterest))
            .is_empty(),
        "one change at a time"
    );
    app.apply(Event::Server(ServerEvent::EventInterestSet {
        event: "11".into(),
        interested: true,
        result: Ok(()),
    }));
    let shown = app.state.scheduled_event.clone().unwrap();
    let preview = shown.preview.unwrap();
    assert!(preview.interested && !shown.marking);
    assert_eq!(preview.interested_count, Some(8));

    // And back again, on the next click.
    let effects = app.dispatch(Action::Place(PlaceAction::ToggleEventInterest));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(
            ServerCommand::SetEventInterest {
                interested: false,
                ..
            }
        ))]
    ));
    app.apply(Event::Server(ServerEvent::EventInterestSet {
        event: "11".into(),
        interested: false,
        result: Ok(()),
    }));
    let preview = app.state.scheduled_event.clone().unwrap().preview.unwrap();
    assert!(!preview.interested);
    assert_eq!(preview.interested_count, Some(7));

    // An event that's over offers no change, and Discord's refusal to
    // show one stays in the dialog.
    app.dispatch(Action::Place(PlaceAction::OpenEventLink {
        guild: "10".into(),
        event: "11".into(),
    }));
    app.apply(Event::Server(ServerEvent::EventResolved {
        event: "11".into(),
        result: Ok(event(false, true)),
    }));
    assert!(
        app.dispatch(Action::Place(PlaceAction::ToggleEventInterest))
            .is_empty()
    );
    app.dispatch(Action::Place(PlaceAction::OpenEventLink {
        guild: "10".into(),
        event: "gone".into(),
    }));
    app.apply(Event::Server(ServerEvent::EventResolved {
        event: "gone".into(),
        result: Err("Unknown Guild Scheduled Event".into()),
    }));
    let shown = app.state.scheduled_event.clone().unwrap();
    assert!(shown.preview.is_none() && !shown.resolving);
    assert_eq!(
        shown.error.as_deref(),
        Some("Unknown Guild Scheduled Event")
    );
}

#[test]
fn a_gift_link_shows_the_gift_and_redeems_on_the_click() {
    let gift = |redeemed: bool, spent: bool| GiftPreview {
        name: "Nitro".into(),
        plan: Some("Nitro Monthly".into()),
        gifter: Some("Gift Giver".into()),
        redeemed,
        spent,
        in_discord: false,
    };
    let code = "2CG6SV9QtRxerJTgCYNDnU7M";
    let mut app = discord_server();
    let effects = app.dispatch(Action::Place(PlaceAction::OpenGiftLink(code.into())));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::ResolveGift { code: asked }))]
            if asked == code
    ));
    assert!(app.state.gift.as_ref().unwrap().resolving);
    // Redeeming before the gift shows, or from looking it up, never
    // happens; only the click does it.
    assert!(
        app.dispatch(Action::Place(PlaceAction::RedeemGift))
            .is_empty()
    );
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::GiftResolved {
            code: "other".into(),
            result: Ok(gift(false, false)),
        },
    ));
    assert!(app.state.gift.as_ref().unwrap().preview.is_none());
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::GiftResolved {
            code: code.into(),
            result: Ok(gift(false, false)),
        },
    ));
    let shown = app.state.gift.clone().unwrap();
    assert!(!shown.resolving && !shown.redeemed);
    assert_eq!(shown.preview.unwrap().name, "Nitro");

    let effects = app.dispatch(Action::Place(PlaceAction::RedeemGift));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::RedeemGift { code: redeemed, .. }))]
            if redeemed == code
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::RedeemGift))
            .is_empty(),
        "one redemption at a time"
    );
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::GiftRedeemed {
            code: code.into(),
            result: Ok(()),
        },
    ));
    let shown = app.state.gift.clone().unwrap();
    assert!(shown.redeemed && app.state.redeeming_gifts.is_empty());
    assert!(shown.preview.unwrap().redeemed);
    assert!(
        app.dispatch(Action::Place(PlaceAction::RedeemGift))
            .is_empty(),
        "and not twice"
    );

    // A gift this account redeemed, or anyone used up, shows but offers
    // nothing to redeem.
    for preview in [gift(true, false), gift(false, true)] {
        app.dispatch(Action::Place(PlaceAction::OpenGiftLink(code.into())));
        app.apply(Event::Account(
            Network::Discord,
            AccountEvent::GiftResolved {
                code: code.into(),
                result: Ok(preview),
            },
        ));
        assert!(
            app.dispatch(Action::Place(PlaceAction::RedeemGift))
                .is_empty()
        );
    }

    // Discord's refusal stays in the dialog.
    app.dispatch(Action::Place(PlaceAction::OpenGiftLink("gone".into())));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::GiftResolved {
            code: "gone".into(),
            result: Err("Unknown Gift Code".into()),
        },
    ));
    let shown = app.state.gift.clone().unwrap();
    assert!(shown.preview.is_none() && !shown.resolving);
    assert_eq!(shown.error.as_deref(), Some("Unknown Gift Code"));
}

#[test]
fn a_gift_only_discord_can_redeem_opens_in_the_browser() {
    let mut app = discord_server();
    app.dispatch(Action::Place(PlaceAction::OpenGiftLink(
        "AbCdEfGhIjKlMnOp".into(),
    )));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::GiftResolved {
            code: "AbCdEfGhIjKlMnOp".into(),
            result: Ok(GiftPreview {
                name: "Nitro".into(),
                plan: None,
                gifter: None,
                redeemed: false,
                spent: false,
                in_discord: true,
            }),
        },
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::RedeemGift))
            .is_empty()
    );
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::OpenGiftInBrowser)).as_slice(),
        [Effect::OpenPage(page)] if page == "https://discord.com/gifts/AbCdEfGhIjKlMnOp"
    ));
    assert!(app.state.gift.is_none());
}

#[test]
fn a_gift_closed_while_redeeming_shows_the_answer_when_opened_again() {
    let gift = || GiftPreview {
        name: "Nitro".into(),
        plan: None,
        gifter: None,
        redeemed: false,
        spent: false,
        in_discord: false,
    };
    let code = "2CG6SV9QtRxerJTgCYNDnU7M";
    let mut app = discord_server();
    let open = |app: &mut Application| {
        app.dispatch(Action::Place(PlaceAction::OpenGiftLink(code.into())));
        app.apply(Event::Account(
            Network::Discord,
            AccountEvent::GiftResolved {
                code: code.into(),
                result: Ok(gift()),
            },
        ));
    };
    open(&mut app);
    assert_eq!(
        app.dispatch(Action::Place(PlaceAction::RedeemGift)).len(),
        1
    );
    app.dispatch(Action::Place(PlaceAction::CloseGift));

    // Opened again before Discord answers, and looked up before it does:
    // the gift is still redeeming, so it isn't redeemed a second time.
    open(&mut app);
    assert_eq!(app.state.redeeming_gifts, [code]);
    assert!(
        app.dispatch(Action::Place(PlaceAction::RedeemGift))
            .is_empty()
    );
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::GiftRedeemed {
            code: code.into(),
            result: Ok(()),
        },
    ));
    let shown = app.state.gift.clone().unwrap();
    assert!(shown.redeemed && shown.preview.unwrap().redeemed);
    assert!(app.state.redeeming_gifts.is_empty());

    // A refusal reaches the reopened dialog too, and the gift can be
    // tried again.
    open(&mut app);
    app.dispatch(Action::Place(PlaceAction::RedeemGift));
    app.dispatch(Action::Place(PlaceAction::CloseGift));
    app.dispatch(Action::Place(PlaceAction::OpenGiftLink(code.into())));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::GiftRedeemed {
            code: code.into(),
            result: Err("Couldn't redeem the gift".into()),
        },
    ));
    let shown = app.state.gift.clone().unwrap();
    assert_eq!(shown.error.as_deref(), Some("Couldn't redeem the gift"));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::GiftResolved {
            code: code.into(),
            result: Ok(gift()),
        },
    ));
    assert_eq!(
        app.dispatch(Action::Place(PlaceAction::RedeemGift)).len(),
        1
    );
}

#[test]
fn an_authorization_link_shows_the_app_and_authorizes_on_the_click() {
    let bot_preview = |locked: bool| OAuthPreview {
        query: "client_id=157730590492196864&scope=bot&permissions=2048&guild_id=10".into(),
        name: "Alien App".into(),
        about: Some("Beams messages up.".into()),
        icon: None,
        bot: Some("Alien App".into()),
        wants: vec!["Add a bot to a server"],
        permissions: Some(2048),
        controls_client: false,
        authorized: false,
        redirect: None,
        guild_install: true,
        guild_locked: locked,
        wanted_guild: Some("10".into()),
        guilds: vec![
            OAuthGuild {
                id: "10".into(),
                name: "Server".into(),
                icon: None,
                can_add: true,
            },
            OAuthGuild {
                id: "20".into(),
                name: "Builders".into(),
                icon: None,
                can_add: true,
            },
            OAuthGuild {
                id: "30".into(),
                name: "Elsewhere".into(),
                icon: None,
                can_add: false,
            },
        ],
    };
    let query = "client_id=157730590492196864&scope=bot&permissions=2048&guild_id=10";
    let mut app = discord_server();
    let effects = app.dispatch(Action::Place(PlaceAction::OpenOAuthLink(query.into())));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Apps(AppsCommand::ResolveOAuth { query: sent }))]
            if sent == query
    ));
    // Authorizing before the app shows, or from looking it up, never
    // happens; only the click does it.
    assert!(
        app.dispatch(Action::Place(PlaceAction::AuthorizeOAuth))
            .is_empty()
    );
    app.apply(Event::Apps(AppsEvent::OAuthResolved {
        query: query.into(),
        result: Ok(bot_preview(false)),
    }));
    let shown = app.state.oauth.clone().unwrap();
    assert!(!shown.resolving);
    assert_eq!(
        shown.guild.as_deref(),
        Some("10"),
        "the link's server first"
    );
    // Another managed server can be picked; one she doesn't manage can't.
    app.dispatch(Action::Place(PlaceAction::ChooseOAuthGuild("30".into())));
    assert_eq!(
        app.state.oauth.as_ref().unwrap().guild.as_deref(),
        Some("10")
    );
    app.dispatch(Action::Place(PlaceAction::ChooseOAuthGuild("20".into())));
    assert_eq!(
        app.state.oauth.as_ref().unwrap().guild.as_deref(),
        Some("20")
    );

    let effects = app.dispatch(Action::Place(PlaceAction::AuthorizeOAuth));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Apps(AppsCommand::AuthorizeOAuth { guild: Some(guild), .. }))]
            if guild == "20"
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::AuthorizeOAuth))
            .is_empty(),
        "once at a time"
    );
    app.apply(Event::Apps(AppsEvent::OAuthAuthorized {
        query: query.into(),
        result: Ok("https://discord.com/channels/@me".into()),
    }));
    let shown = app.state.oauth.clone().unwrap();
    assert!(shown.done && !shown.authorizing);

    // A link that locks its server keeps it, whatever is picked.
    app.dispatch(Action::Place(PlaceAction::OpenOAuthLink(query.into())));
    app.apply(Event::Apps(AppsEvent::OAuthResolved {
        query: query.into(),
        result: Ok(bot_preview(true)),
    }));
    app.dispatch(Action::Place(PlaceAction::ChooseOAuthGuild("20".into())));
    assert_eq!(
        app.state.oauth.as_ref().unwrap().guild.as_deref(),
        Some("10")
    );

    // A sign-in flow sends her on to the app's own address, with its code.
    let sign_in = "response_type=code&client_id=157730590492196864&scope=identify";
    app.dispatch(Action::Place(PlaceAction::OpenOAuthLink(sign_in.into())));
    app.apply(Event::Apps(AppsEvent::OAuthResolved {
        query: sign_in.into(),
        result: Ok(OAuthPreview {
            query: sign_in.into(),
            guild_install: false,
            guilds: vec![],
            wanted_guild: None,
            ..bot_preview(false)
        }),
    }));
    app.dispatch(Action::Place(PlaceAction::AuthorizeOAuth));
    let effects = app.apply(Event::Apps(AppsEvent::OAuthAuthorized {
        query: sign_in.into(),
        result: Ok("https://nicememe.website/?code=fake".into()),
    }));
    assert!(matches!(
        effects.as_slice(),
        [Effect::OpenPage(page)] if page == "https://nicememe.website/?code=fake"
    ));
    assert!(app.state.oauth.is_none());

    // Discord's refusal stays in the dialog.
    app.dispatch(Action::Place(PlaceAction::OpenOAuthLink(query.into())));
    app.apply(Event::Apps(AppsEvent::OAuthResolved {
        query: query.into(),
        result: Err("Unknown Application".into()),
    }));
    let shown = app.state.oauth.clone().unwrap();
    assert!(shown.preview.is_none() && !shown.resolving);
    assert_eq!(shown.error.as_deref(), Some("Unknown Application"));

    // A link locked to a server she can't add apps to is refused, never
    // moved to another server.
    let locked_elsewhere =
        "client_id=157730590492196864&scope=bot&guild_id=30&disable_guild_select=true";
    app.dispatch(Action::Place(PlaceAction::OpenOAuthLink(
        locked_elsewhere.into(),
    )));
    app.apply(Event::Apps(AppsEvent::OAuthResolved {
        query: locked_elsewhere.into(),
        result: Ok(OAuthPreview {
            query: locked_elsewhere.into(),
            wanted_guild: Some("30".into()),
            ..bot_preview(true)
        }),
    }));
    let shown = app.state.oauth.clone().unwrap();
    assert_eq!(shown.guild, None);
    assert!(shown.error.is_some());
    app.dispatch(Action::Place(PlaceAction::ChooseOAuthGuild("10".into())));
    assert_eq!(app.state.oauth.as_ref().unwrap().guild, None);
    assert!(
        app.dispatch(Action::Place(PlaceAction::AuthorizeOAuth))
            .is_empty()
    );
}

#[test]
fn an_authorization_never_opens_an_address_that_isnt_a_web_page() {
    let sign_in = "response_type=code&client_id=157730590492196864&scope=identify";
    for next in [
        "myapp://cb?code=x",
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://discord.com@evil.example/?code=x",
    ] {
        let mut app = discord_server();
        app.dispatch(Action::Place(PlaceAction::OpenOAuthLink(sign_in.into())));
        app.apply(Event::Apps(AppsEvent::OAuthResolved {
            query: sign_in.into(),
            result: Ok(OAuthPreview {
                query: sign_in.into(),
                name: "Alien App".into(),
                about: None,
                icon: None,
                bot: None,
                wants: vec!["Access your username, avatar, and banner"],
                permissions: None,
                controls_client: false,
                authorized: false,
                redirect: Some("myapp://cb".into()),
                guild_install: false,
                guild_locked: false,
                wanted_guild: None,
                guilds: vec![],
            }),
        }));
        app.dispatch(Action::Place(PlaceAction::AuthorizeOAuth));
        let effects = app.apply(Event::Apps(AppsEvent::OAuthAuthorized {
            query: sign_in.into(),
            result: Ok(next.into()),
        }));
        assert!(effects.is_empty(), "{next}");
        let shown = app.state.oauth.clone().unwrap();
        assert!(shown.done, "{next}");
        assert_eq!(shown.next.as_deref(), Some(next), "shown to copy");
    }
}
