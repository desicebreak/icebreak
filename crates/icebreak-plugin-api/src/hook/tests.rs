use super::*;

#[test]
fn every_hook_has_a_budget_inside_its_chain() {
    for hook in HookKind::ALL {
        let budget = hook.budget();
        assert!(budget.per_plugin_ms > 0);
        if let Some(chain) = budget.chain_ms {
            assert!(budget.per_plugin_ms <= chain);
        }
    }
}

#[test]
fn the_two_message_hooks_share_one_budget() {
    assert_eq!(
        HookKind::MessagePreSend.budget().chain_ms,
        Some(100),
        "a whole send may wait 100 ms, and no more"
    );
    assert_eq!(
        HookKind::MessagePreEdit.budget(),
        HookKind::MessagePreSend.budget()
    );
}

#[test]
fn a_ranking_keeps_to_the_places_it_was_given() {
    let place = |id: &str| SwitcherPlace {
        id: id.into(),
        name: id.into(),
        kind: "channel".into(),
    };
    let given = SwitcherPending {
        query: "ge".into(),
        places: vec![place("a"), place("b"), place("c")],
    };
    let answer = |ids: &[&str]| SwitcherPending {
        query: "ge".into(),
        places: ids.iter().map(|id| place(id)).collect(),
    };
    assert_eq!(
        given.reordered(&answer(&["c", "a"])),
        Some(vec!["c".to_owned(), "a".to_owned()]),
        "reordered, and b left out"
    );
    assert_eq!(given.reordered(&answer(&["a", "z"])), None, "z was added");
    assert_eq!(given.reordered(&answer(&["a", "a"])), None, "a twice");
    let mut other = answer(&["a"]);
    other.query = "x".into();
    assert_eq!(given.reordered(&other), None, "about another search");
}

#[test]
fn a_draft_survives_a_round_trip() {
    let request = HookRequest {
        hook: HookKind::MessagePreSend,
        subject: HookSubject::Draft(Draft {
            room: "room-1".into(),
            body: "hello".into(),
            reply_to: None,
            attachments: Vec::new(),
            reply_ping: None,
            ..Draft::default()
        }),
    };
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(serde_json::from_str::<HookRequest>(&text).unwrap(), request);
    assert!(
        !text.contains("stickers") && !text.contains("locked"),
        "a typed draft says nothing of stickers: {text}"
    );
}

#[test]
fn an_answer_keeps_what_icebreak_said_of_the_draft() {
    let asked = Draft {
        room: "discord:1:2".into(),
        body: String::new(),
        stickers: Some(vec!["7".into()]),
        locked_stickers: vec![LockedSticker {
            id: "7".into(),
            name: "wave".into(),
            format: 1,
            server: "1".into(),
        }],
        locked_emoji: vec![LockedEmoji {
            id: "9".into(),
            name: "pog".into(),
            animated: false,
            server: "1".into(),
        }],
        embed_links: Some(false),
        attach_files: Some(true),
        ..Draft::default()
    };
    // An answer from a plugin built before these fields leaves them out:
    // the sticker stays, and the facts with it.
    let mut old: Draft =
        serde_json::from_str(r#"{ "room": "discord:1:2", "body": "hi" }"#).unwrap();
    old.answered(&asked);
    assert_eq!(old.stickers, Some(vec!["7".to_owned()]));
    assert_eq!(old.locked_emoji, asked.locked_emoji);
    assert_eq!(old.embed_links, Some(false));
    // One that takes the sticker out sends the text alone; one that adds
    // a sticker, or forges the facts, is held to what was asked.
    let mut link: Draft = serde_json::from_str(
        r#"{ "room": "discord:1:2", "body": "L", "stickers": [], "embed_links": true }"#,
    )
    .unwrap();
    link.answered(&asked);
    assert_eq!(link.stickers, Some(Vec::new()));
    assert_eq!(link.embed_links, Some(false));
    let mut more: Draft =
        serde_json::from_str(r#"{ "room": "discord:1:2", "body": "", "stickers": ["7", "8"] }"#)
            .unwrap();
    more.answered(&asked);
    assert_eq!(more.stickers, Some(vec!["7".to_owned()]));
    let mut typed = Draft {
        stickers: Some(vec!["8".into()]),
        ..Draft::default()
    };
    typed.answered(&Draft::default());
    assert_eq!(typed.stickers, None, "a typed message gets no sticker");
}
