//! Dragging channels and categories in the sidebar to move them.

use std::sync::Arc;

use icebreak_app_state::{Action, Navigation, OverlayAction};
use icebreak_discord_api::service::{Snapshot, Status};
use icebreak_discord_proto::{
    marked::{MarkedServer, ServerMarks},
    ready::permission,
};
use rune::Runtime;

use super::preview;
use crate::window::Window;

fn with_server() -> Runtime<Window> {
    let mut runtime = preview();
    add_server(&mut runtime);
    runtime
}

/// A Discord server of which user 1, this account, is the owner: #rules
/// outside any category, Talk with #general and #news, Games with #chess,
/// shown.
pub(super) fn add_server(runtime: &mut Runtime<Window>) {
    let bits = |bits: u64| bits.to_string();
    let server = icebreak_discord_proto::ready::server(&serde_json::json!({
        "id": "10", "owner_id": "1",
        "properties": {"name": "Test"},
        "roles": [
            {"id": "10", "name": "@everyone", "position": 0,
             "permissions": bits(permission::VIEW_CHANNEL | permission::SEND_MESSAGES)},
            {"id": "20", "name": "Mods", "position": 1, "permissions": "0"},
        ],
        "channels": [
            {"id": "5", "type": 0, "name": "rules", "position": 0},
            {"id": "4", "type": 4, "name": "Talk", "position": 0},
            {"id": "11", "type": 0, "name": "general", "position": 1, "parent_id": "4"},
            {"id": "12", "type": 0, "name": "news", "position": 2, "parent_id": "4"},
            {"id": "6", "type": 4, "name": "Games", "position": 1,
             "permission_overwrites": [{"id": "20", "type": 0,
                                        "allow": bits(permission::MANAGE_CHANNELS), "deny": "0"}]},
            {"id": "21", "type": 0, "name": "chess", "position": 3, "parent_id": "6"},
        ],
    }))
    .expect("a server");
    let snapshot = Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        servers: vec![MarkedServer {
            server: Arc::new(server),
            marks: Arc::new(ServerMarks::default()),
        }],
        ..Default::default()
    };
    runtime
        .state
        .client
        .apply(icebreak_core::application::discord_view(snapshot));
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::Server("discord:10".into()),
        )));
    runtime.invalidate();
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
}

fn centre(runtime: &Runtime<Window>, key: &str) -> (f32, f32) {
    runtime
        .find(key)
        .unwrap_or_else(|| panic!("no element {key}"))
}

#[test]
fn the_places_are_the_categories_and_channels_in_the_list_order() {
    let runtime = with_server();
    let ids: Vec<&str> = runtime
        .state
        .lists
        .places
        .ids
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(
        ids,
        [
            "discord:10:5",
            "discord:10:4",
            "discord:10:11",
            "discord:10:12",
            "discord:10:6",
            "discord:10:21"
        ]
    );
}

#[test]
fn a_channel_dragged_onto_another_category_asks_about_its_permissions() {
    let mut runtime = with_server();
    let (x, y) = centre(&runtime, "discord:10:5");
    let (_, onto) = centre(&runtime, "discord:10:21");
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    for step in 1..=12 {
        runtime.pointer_move(x, y + (onto - y) * step as f32 / 12.0);
        runtime.frame(1.0 / 60.0);
    }
    assert!(
        runtime.state.areas.server_admin.arranging.is_some(),
        "a drag is on"
    );
    runtime.pointer_up(x, onto);
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.state.areas.server_admin.arranging.is_none(),
        "and over"
    );
    let asked = runtime
        .state
        .client
        .state()
        .move_sync
        .as_ref()
        .expect("#rules had no category: it asks about Games's permissions");
    assert_eq!(
        (asked.channel.as_str(), asked.category.as_str()),
        ("rules", "Games")
    );
}

#[test]
fn folding_a_category_keeps_the_open_room_and_follows_selection() {
    let mut rt = with_server();
    super::press(&mut rt, "discord:10:11");
    super::press(&mut rt, "category/discord:10:4");
    assert!(
        rt.state
            .client
            .state()
            .folded_categories
            .contains("discord:10:4")
    );
    assert!(rt.find("discord:10:11").is_some());
    assert!(rt.find("discord:10:12").is_none());
    assert!(rt.find("discord:10:21").is_some());
    let saved: std::collections::BTreeMap<String, Vec<String>> =
        rt.state.prefs.value("collapsed").unwrap();
    assert_eq!(saved["discord:10"], ["discord:10:4"]);
    super::press(&mut rt, "discord:10:5");
    assert!(rt.find("discord:10:11").is_none());
    super::press(&mut rt, "category/discord:10:4");
    assert!(rt.find("discord:10:12").is_some());
    assert!(rt.state.client.state().folded_categories.is_empty());
}

#[test]
fn a_categorys_menu_folds_it_and_every_other() {
    use icebreak_rune_kit::ui::menu::{Act, Check, Row};
    use icebreak_rune_people::menu::place::WindowMenuPlace;
    let mut rt = with_server();
    let fold = |rt: &mut rune::Runtime<crate::window::Window>, act: &Act| -> Row {
        rt.state
            .open_place_menu("discord:10:4", (10.0, 10.0), false);
        let menu = rt.state.areas.menus.menu.as_ref().expect("a menu");
        let at = menu.rows.iter().position(|row| row.act == *act).unwrap();
        let row = menu.rows[at].clone();
        rt.invalidate();
        super::press(rt, &format!("menu/row/{at}"));
        row
    };
    let folded =
        |rt: &rune::Runtime<crate::window::Window>| rt.state.client.state().folded_categories.len();
    assert_eq!(fold(&mut rt, &Act::FoldCategory).check, Check::Box(false));
    assert_eq!(folded(&rt), 1);
    assert_eq!(fold(&mut rt, &Act::FoldCategories).check, Check::Box(false));
    assert!(folded(&rt) > 1);
    assert_eq!(fold(&mut rt, &Act::FoldCategory).check, Check::Box(true));
    assert_eq!(fold(&mut rt, &Act::FoldCategories).check, Check::Box(false));
    assert_eq!(fold(&mut rt, &Act::FoldCategories).check, Check::Box(true));
    assert_eq!(folded(&rt), 0);
}

#[test]
fn a_categorys_plus_opens_creation_without_toggling_it() {
    let mut rt = with_server();
    rt.state.client.app.state.preview = false;
    rt.state.client.app.state.primary_mut().signed_in = Some("1".into());
    rt.state.client.app.state.discord_mut().online = true;
    rt.invalidate();
    super::press(&mut rt, "category/create/discord:10:4");
    let state = rt.state.client.state();
    assert!(state.folded_categories.is_empty());
    assert_eq!(state.channel_dialog.as_ref().unwrap().name, "Talk");
}

#[test]
fn saved_category_folds_are_restored_without_publishing_other_sections() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("layout.toml"),
        "[collapsed]\n\"discord:10\" = [\"discord:10:4\", \"VOICE CHANNELS\"]\n",
    )
    .unwrap();
    let mut rt = super::signed_out_in(dir.path().to_owned());
    super::press(&mut rt, "signin/preview");
    let folded = &rt.state.client.state().folded_categories;
    assert_eq!(folded.len(), 1);
    assert!(folded.contains("discord:10:4"));
}

#[test]
fn an_unread_post_keeps_its_forum_in_a_folded_category() {
    let mut rt = with_server();
    let state = &mut rt.state.client.app.state;
    for room in &mut state.rooms {
        match room.id.as_str() {
            "discord:10:11" => Arc::make_mut(room).forum = true,
            "discord:10:12" => {
                let post = Arc::make_mut(room);
                post.parent = Some("discord:10:11".into());
                post.unread = 5;
                post.mentions = 2;
            }
            _ => {}
        }
    }
    state.list_changes += 1;
    rt.invalidate();
    super::press(&mut rt, "category/discord:10:4");
    assert_eq!(rt.state.lists.forum_counts["discord:10:11"], (1, 2));
    assert!(rt.find("row/posts").is_some());
    assert!(rt.find("row/branch").is_some());
    assert!(rt.find("row/unread").is_some());
}
