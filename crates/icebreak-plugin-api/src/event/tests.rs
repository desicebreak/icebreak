use super::*;

fn event(kind: EventKind, room: Option<&str>, own: bool) -> EventEnvelope {
    EventEnvelope {
        kind,
        network: Network::new("discord"),
        at: 0,
        room: room.map(str::to_owned),
        author: None,
        own,
        payload: serde_json::Value::Null,
    }
}

#[test]
fn a_filter_keeps_only_its_room_and_leaves_own_messages_behind() {
    let filter = SubscriptionFilter {
        room: Some("room-1".into()),
        exclude_own: true,
    };
    assert!(filter.allows(&event(EventKind::MessageCreate, Some("room-1"), false)));
    assert!(!filter.allows(&event(EventKind::MessageCreate, Some("room-1"), true)));
    assert!(!filter.allows(&event(EventKind::MessageCreate, Some("room-2"), false)));
    assert!(!filter.allows(&event(EventKind::MessageCreate, None, false)));
}

#[test]
fn an_empty_filter_lets_everything_through() {
    let filter = SubscriptionFilter::default();
    assert!(filter.allows(&event(EventKind::MessageCreate, None, true)));
    assert!(filter.allows(&event(EventKind::AppFocus, None, false)));
}

#[test]
fn a_large_payload_is_cut_and_flagged_rather_than_dropped() {
    let mut big = event(EventKind::MessageCreate, Some("room-1"), false);
    big.payload = serde_json::json!({ "body": "x".repeat(limits::MAX_PAYLOAD_BYTES * 2) });
    let cut = big.truncated();
    assert_eq!(cut.payload["truncated"], true);
    assert!(serde_json::to_string(&cut.payload).unwrap().len() < limits::MAX_PAYLOAD_BYTES * 2);
}

#[test]
fn kind_names_are_the_manifest_s_names() {
    for kind in EventKind::ALL {
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(json, format!("\"{}\"", kind.as_str()));
    }
    assert_eq!(EventKind::BesideFocus.as_str(), "beside_focus");
    assert_eq!(EventKind::PaneFold.as_str(), "pane_fold");
    assert_eq!(EventKind::FolderToggle.as_str(), "folder_toggle");
}

#[test]
fn keys_are_told_as_they_go_down_and_up_never_batched() {
    // A sound for a key is late if it waits for a batch, as the web's
    // `keydown` and `keyup` are told at once.
    for (kind, name) in [
        (EventKind::KeyDown, "key_down"),
        (EventKind::KeyUp, "key_up"),
    ] {
        assert_eq!(kind.as_str(), name);
        assert!(EventKind::ALL.contains(&kind));
        assert!(!kind.is_coalesced(), "{name}");
        assert_eq!(
            serde_json::from_str::<EventKind>(&format!("\"{name}\"")).unwrap(),
            kind
        );
    }
}
