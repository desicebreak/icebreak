//! Headless tests for staged file uploads, drag-and-drop overlays, spoiler
//! toggling, and attachment Save controls.

use std::{path::PathBuf, sync::Arc};

use icebreak_app_state::Action;
use icebreak_model::chat::{Attachment, Placement};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;
use icebreak_rune_kit::uploads::Place;

fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("icebreak-rune-upload-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write temp upload");
    path
}

fn attachable() -> Runtime<Window> {
    let mut rt = preview();
    let state = &mut rt.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("@me:example.org".to_owned());
    state.busy = false;
    state.room_ready = true;
    state.discord_mut().online = true;
    state.primary_mut().trusted = true;
    if let Some(selected) = state.selected.clone()
        && let Some(room) = state.rooms.iter_mut().find(|r| r.id == selected)
    {
        let room = Arc::make_mut(room);
        room.can_attach = true;
        room.read_only = false;
        room.locked = false;
        room.encrypted = true;
        room.upload_limit = 10 * 1024 * 1024;
    }
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

#[test]
fn dropping_a_file_stages_it_toggles_spoiler_and_removes_it() {
    let mut rt = attachable();
    let path = temp_file("notes.txt", b"hello rune");

    assert!(rt.find("composer/tools-toggle").is_some());
    rt.drop_files(vec![path.clone()], Some((560.0, 400.0)));
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }

    assert_eq!(rt.state.client.state().staged().len(), 1);
    assert!(rt.find("upload/channel/tray").is_some());
    assert!(rt.find("upload/channel/tile/0").is_some());

    if rt.find("upload/channel/spoiler/0").is_some() {
        press(&mut rt, "upload/channel/spoiler/0");
        assert!(rt.state.client.state().staged()[0].spoiler);
        press(&mut rt, "upload/channel/spoiler/0");
        assert!(!rt.state.client.state().staged()[0].spoiler);
    }

    press(&mut rt, "upload/channel/remove/0");
    assert!(rt.state.client.state().staged().is_empty());
    assert!(rt.find("upload/channel/tray").is_none());

    let _ = std::fs::remove_file(path);
}

#[test]
fn drop_hover_shows_upload_card_and_refusal_dismisses_with_escape_or_button() {
    let mut rt = attachable();

    rt.state.set_drop_hover(Place::Channel, true);
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("upload/drop-card").is_some());

    rt.state.set_drop_hover(Place::Channel, false);
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("upload/drop-card").is_none());

    rt.state.uploads.refusal = Some(("Too big".to_owned(), "Keep it smaller.".to_owned()));
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("upload/refusal-card").is_some());
    press(&mut rt, "upload/refusal-dismiss");
    assert!(rt.state.uploads.refusal.is_none());
    assert!(rt.find("upload/refusal-card").is_none());

    rt.state.uploads.refusal = Some(("Too many".to_owned(), "Drop fewer files.".to_owned()));
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("upload/refusal-card").is_some());
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.uploads.refusal.is_none());
}

#[test]
fn file_attachment_card_shows_save_and_spoiler_hides_it_until_revealed() {
    let mut rt = attachable();
    let item = {
        let state = &mut rt.state.client.app.state;
        let msg = Arc::make_mut(Arc::make_mut(&mut state.messages).last_mut().unwrap());
        let item = msg.item.clone();
        msg.attachments.clear();
        msg.attachments.push(Attachment {
            name: "report.pdf".to_owned(),
            size: Some(2048),
            image: false,
            dimensions: None,
            preview: None,
            preview_failed: false,
            placement: Placement::Message,
            from_embed: false,
            spoiler: true,
            video: false,
            audio: false,
            gif: None,
            url: None,
            description: None,
        });
        item
    };
    rt.invalidate();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }

    let spoiler_key = format!("spoiler/{item}/0");
    let save_key = format!("attachment/save/{item}/0");
    assert!(rt.find(&spoiler_key).is_some());
    assert!(rt.find(&save_key).is_none());

    press(&mut rt, &spoiler_key);
    assert!(rt.find(&save_key).is_some());

    // Image viewer also offers a Save button.
    {
        let state = &mut rt.state.client.app.state;
        let msg = Arc::make_mut(Arc::make_mut(&mut state.messages).last_mut().unwrap());
        msg.attachments[0].image = true;
        msg.attachments[0].spoiler = false;
    }
    rt.state.dispatch(Action::ViewImage { item, index: 0 });
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.find("viewer/save").is_some());
}

#[test]
fn a_staged_file_is_described_and_renamed_in_its_card() {
    let mut rt = attachable();
    let open = rt.state.client.state().selected.clone();
    for room in &mut rt.state.client.app.state.rooms {
        if Some(&room.id) == open.as_ref() {
            Arc::make_mut(room).capabilities =
                icebreak_model::network::Network::Discord.capabilities();
        }
    }
    let paths: Vec<_> = ["one.txt", "two.txt"]
        .map(|name| temp_file(name, b"words"))
        .into();
    rt.drop_files(paths.clone(), Some((560.0, 400.0)));
    press(&mut rt, "upload/channel/description/1");
    type_in(&mut rt, "A list");
    press(&mut rt, "upload/channel/rename/0");
    press(&mut rt, "upload/channel/name/0");
    rt.key(KeyEvent {
        key: Key::End,
        mods: Mods::default(),
    });
    type_in(&mut rt, "x");
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    let staged = rt.state.client.state().staged();
    assert_eq!(staged[0].name, "one.txtx");
    assert_eq!(staged[1].description, "A list");
    assert!(rt.find("upload/channel/name/0").is_none(), "Enter ends it");

    // The text goes with its file as the one before it leaves.
    press(&mut rt, "upload/channel/remove/0");
    let staged = rt.state.client.state().staged();
    assert_eq!(staged[0].description, "A list");
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

fn type_in(rt: &mut Runtime<Window>, words: &str) {
    for letter in words.chars() {
        rt.key(KeyEvent {
            key: Key::Text(letter.to_string()),
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
    }
}
