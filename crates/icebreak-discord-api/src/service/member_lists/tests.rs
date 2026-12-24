use serde_json::json;

use super::*;

/// Discord's sync of list `id` in server 10, listing Bob.
fn sync(id: &str) -> Value {
    json!({
        "guild_id": "10", "id": id, "member_count": 1,
        "groups": [{"id": "online", "count": 1}],
        "ops": [{"op": "SYNC", "range": [0, 99], "items": [
            {"group": {"id": "online", "count": 1}},
            {"member": {"user": {"id": "2", "username": "bob"}, "roles": [], "nick": null}},
        ]}],
    })
}

#[tokio::test]
async fn the_list_on_screen_is_kept_through_a_disconnect() {
    let (live, _) = broadcast::channel(8);
    let mut lists = MemberLists::new(Vec::new(), live, Arc::default(), Presence::Online);
    let mut list = MemberList::new("10".into(), "11".into(), "everyone".into());
    list.apply(&sync("everyone"), &mut Names::default(), true);
    assert!(list.synced());
    lists.listing = Some(("10".into(), "11".into()));
    lists.shown = Some(list);
    lists.disconnected();
    assert!(lists.shown.is_none());
    // The next session takes it up again rather than starting empty.
    let taken = lists.take("10", "11", "everyone");
    assert!(taken.synced());
    assert_eq!(taken.count(), Some(1));
}

#[tokio::test]
async fn a_channel_shown_before_keeps_its_list() {
    let (live, _) = broadcast::channel(8);
    let names = Arc::<RwLock<Names>>::default();
    let tracker = Tracker::from_ready("1".into(), &json!({}), names.clone());
    let mut lists = MemberLists::new(Vec::new(), live, names, Presence::Online);
    lists.shown = Some(MemberList::new("10".into(), "11".into(), "everyone".into()));
    lists.update(&tracker, &sync("everyone"));
    // Another channel, with other readers, is shown: Discord stops sending
    // the first list, and its sync comes once more, late.
    let second = MemberList::new("10".into(), "12".into(), "3007946959".into());
    let first = lists.shown.replace(second).unwrap();
    lists.keep(first);
    lists.update(
        &tracker,
        &json!({"guild_id": "10", "id": "everyone", "ops": [{"op": "INVALIDATE", "range": [0, 99]}]}),
    );
    lists.update(&tracker, &sync("everyone"));
    assert!(
        !lists.shown.as_ref().unwrap().synced(),
        "the first channel's list isn't the second's"
    );
    // Shown again, the first channel lists Bob still.
    let names = lists.names.clone();
    let taken = lists.take("10", "11", "everyone");
    let members = taken.members(None, &names.read().unwrap());
    assert_eq!(members.len(), 1);
}

#[tokio::test]
async fn this_account_shows_the_presence_it_set() {
    let (live, mut shown) = broadcast::channel(8);
    let names = Arc::<RwLock<Names>>::default();
    let tracker = Tracker::from_ready("2".into(), &json!({}), names.clone());
    let mut lists = MemberLists::new(Vec::new(), live, names, Presence::Offline);
    lists.shown = Some(MemberList::new("10".into(), "11".into(), "everyone".into()));
    // Invisible, the account is listed online, as Discord sends it.
    let mut sync = sync("everyone");
    sync["ops"][0]["items"][1]["member"]["presence"] = json!({"status": "online"});
    lists.update(&tracker, &sync);
    let mut presence = || match shown.try_recv() {
        Ok(Live::Members { members, .. }) => members[0].presence,
        _ => panic!("no member list"),
    };
    assert_eq!(presence(), Presence::Offline);
    lists.own_presence(&tracker, Presence::Idle);
    assert_eq!(presence(), Presence::Idle);
}

#[tokio::test]
async fn presence_updates_coalesce_until_flushed() {
    let (live, mut shown) = broadcast::channel(8);
    let names = Arc::<RwLock<Names>>::default();
    let tracker = Tracker::from_ready("1".into(), &json!({}), names.clone());
    let mut lists = MemberLists::new(Vec::new(), live, names, Presence::Online);
    lists.shown = Some(MemberList::new("10".into(), "11".into(), "everyone".into()));
    lists.update(&tracker, &sync("everyone"));
    let _ = shown.try_recv().expect("sync publishes immediately");
    assert!(!lists.dirty());

    lists.presence(&json!({"guild_id": "10", "user": {"id": "2"}, "status": "idle"}));
    lists.presence(&json!({"guild_id": "10", "user": {"id": "2"}, "status": "dnd"}));
    assert!(lists.dirty());
    assert!(shown.try_recv().is_err(), "burst waits for flush");

    lists.flush(&tracker);
    assert!(!lists.dirty());
    match shown.try_recv() {
        Ok(Live::Members { members, .. }) => {
            assert_eq!(members[0].presence, Presence::DoNotDisturb);
        }
        _ => panic!("flush publishes latest presence"),
    }
    assert!(shown.try_recv().is_err());
}
