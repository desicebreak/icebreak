use super::{PlaceUses, SEARCH_RESULTS, ServerStickers, StickerPicker, room_server};
use icebreak_app_state::chat::{Sticker, StickerCollection};

fn sticker(id: &str, name: &str, tags: &str) -> Sticker {
    Sticker {
        id: id.into(),
        name: name.into(),
        tags: tags.into(),
        ..Sticker::default()
    }
}

fn picker() -> StickerPicker {
    StickerPicker {
        // The list's order is kept, whatever the names are.
        servers: ["Zed", "Alpha", "Mid"]
            .into_iter()
            .enumerate()
            .map(|(index, name)| ServerStickers {
                id: format!("{index}"),
                name: name.into(),
                stickers: vec![sticker(&format!("10{index}"), &format!("{name} one"), "")],
            })
            .collect(),
        packs: vec![
            StickerCollection {
                id: "p1".into(),
                name: "Wumpus Beyond".into(),
                cover: "202".into(),
                stickers: vec![
                    sticker("201", "Smile", "wumpus, smile, grin, :D"),
                    sticker("202", "Love", "wumpus, heart, <3"),
                ],
            },
            StickerCollection {
                id: "p2".into(),
                name: "Chaos Cat".into(),
                cover: String::new(),
                stickers: vec![sticker("301", "Wumpus lookalike", "cat")],
            },
        ],
        ..StickerPicker::default()
    }
}

fn ids(picker: &StickerPicker) -> Vec<(String, Vec<String>)> {
    picker
        .listed(true)
        .into_iter()
        .map(|collection| {
            (
                collection.id.to_owned(),
                collection
                    .stickers
                    .iter()
                    .map(|(sticker, _)| sticker.id.clone())
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn the_rail_lists_servers_in_the_servers_order_then_discords_packs() {
    let mut picker = picker();
    let order = |picker: &StickerPicker| {
        ids(picker)
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&picker), ["0", "1", "2", "p1", "p2"]);
    // The open server comes first, the rest keep their order.
    picker.server_for = Some("2".into());
    assert_eq!(order(&picker), ["2", "0", "1", "p1", "p2"]);
}

#[test]
fn a_pack_carries_its_cover_for_the_rail() {
    let picker = picker();
    let covers: Vec<(String, String)> = picker
        .listed(true)
        .into_iter()
        .map(|collection| (collection.id.to_owned(), collection.cover.to_owned()))
        .filter(|(id, _)| id.starts_with('p'))
        .collect();
    assert_eq!(
        covers,
        [("p1".into(), "202".into()), ("p2".into(), String::new())]
    );
}

#[test]
fn a_search_finds_packs_by_name_and_stickers_by_name_and_tags() {
    let mut picker = picker();
    picker.servers[2].stickers[0].tags = "heart".into();
    picker.query = "wumpus".into();
    // The pack's name matches, and a name with the word first.
    let found = ids(&picker);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, SEARCH_RESULTS);
    assert_eq!(found[0].1, ["301", "201", "202"], "name, then pack");
    // A server sticker's tag finds it; a pack sticker's tags don't, as
    // Discord's client doesn't match them.
    picker.query = "heart".into();
    assert_eq!(ids(&picker)[0].1, ["102"]);
    // The word within a name finds it, as Discord's does.
    picker.query = "one".into();
    assert_eq!(ids(&picker)[0].1, ["100", "101", "102"]);
    // Those usable here come before those that need Nitro.
    picker.server_for = Some("1".into());
    assert_eq!(ids(&picker)[0].1, ["101", "100", "102"]);
    picker.query = "nothing like it".into();
    assert!(ids(&picker).is_empty());
}

#[test]
fn favorites_and_most_used_come_from_the_discord_account() {
    let mut picker = picker();
    let now = icebreak_app_state::clock::now_ms();
    let used = |total: u32| PlaceUses {
        total,
        recent: vec![now; total as usize],
    };
    picker.discord_favorites = vec!["202".into(), "999".into(), "100".into()];
    picker.discord_used = vec![
        ("101".into(), used(2)),
        ("201".into(), used(9)),
        // One no server or pack has is left out, as Discord's client does.
        ("888".into(), used(30)),
    ];
    let listed = ids(&picker);
    assert_eq!(
        listed[0],
        ("favorites".into(), vec!["202".into(), "100".into()])
    );
    assert_eq!(
        listed[1],
        ("frequent".into(), vec!["201".into(), "101".into()])
    );
    // None used, none favourite: neither is listed, nor made up.
    let none = StickerPicker {
        discord_favorites: vec![],
        discord_used: vec![],
        ..picker
    };
    assert!(
        ids(&none)
            .iter()
            .all(|(id, _)| id != "favorites" && id != "frequent")
    );
}

#[test]
fn a_dm_names_no_server_for_stickers() {
    // A server's room names the server before its channel; a DM's names
    // `@me`, which is no server to ask for stickers.
    assert_eq!(
        room_server("discord:1400000000000000100:1400000000000000102"),
        Some("1400000000000000100".into())
    );
    assert_eq!(room_server("discord:@me:1400000000000000120"), None);
    assert_eq!(room_server("matrix:!room:example.org"), None);
}
