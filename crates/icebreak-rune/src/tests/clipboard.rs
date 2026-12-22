//! Headless tests for attaching through the system's file dialog and the
//! clipboard: a picked document that has no path is copied before it's
//! staged, a pasted file list stages its files, and a pasted picture keeps
//! the bytes it was copied as.

use std::{path::PathBuf, sync::Arc, time::Duration};

use icebreak_model::{chat::Staged, network::Network};
use rune::{ClipboardContent, FileHandle, Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

/// A preview conversation that takes attachments.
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

/// Runs frames until `done` holds: the copies and reads happen off the
/// window's thread.
fn settle(rt: &mut Runtime<Window>, done: impl Fn(&Window) -> bool) {
    for _ in 0..300 {
        rt.frame(1.0 / 60.0);
        if done(&rt.state) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("nothing was staged");
}

fn staged(window: &Window) -> Vec<Staged> {
    window.client.state().staged().to_vec()
}

/// The +, which asks for files itself where it has nothing else to offer.
fn open_attach(rt: &mut Runtime<Window>) {
    press(rt, "composer/tools-toggle");
}

#[test]
fn the_plus_menu_uploads_a_file_where_polls_start_too() {
    let mut rt = attachable();
    let state = &mut rt.state.client.app.state;
    let selected = state.selected.clone().unwrap();
    let room = state.rooms.iter_mut().find(|r| r.id == selected).unwrap();
    let room = Arc::make_mut(room);
    room.network = Network::Discord;
    room.capabilities = Network::Discord.capabilities();
    room.direct = true;
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    press(&mut rt, "composer/tools-toggle");
    assert!(rt.file_dialog().is_none(), "the menu shows first");
    press(&mut rt, "composer/attach");
    assert!(rt.find("composer/tools-menu").is_none());
    assert!(rt.file_dialog().is_some());
}

#[test]
fn a_document_with_no_path_is_copied_and_staged_under_its_name() {
    let mut rt = attachable();
    open_attach(&mut rt);
    assert!(rt.file_dialog().is_some(), "the attach dialog shows");

    let document = FileHandle::from_bytes("minutes.txt", b"no path here".to_vec());
    assert!(document.path().is_none());
    rt.resolve_file_dialog_handles(Some(vec![document]))
        .unwrap();
    settle(&mut rt, |w| !staged(w).is_empty());

    let files = staged(&rt.state);
    assert_eq!(files[0].name, "minutes.txt");
    assert_eq!(files[0].size, 12);
    assert_eq!(std::fs::read(&files[0].path).unwrap(), b"no path here");
}

#[test]
fn a_picked_file_with_a_path_is_staged_where_it_is() {
    let mut rt = attachable();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kept.txt");
    std::fs::write(&path, b"here").unwrap();

    open_attach(&mut rt);
    rt.resolve_file_dialog_files(Some(vec![path.clone()]))
        .unwrap();
    settle(&mut rt, |w| !staged(w).is_empty());
    assert_eq!(staged(&rt.state)[0].path, path);
}

#[test]
fn cancelling_the_dialog_stages_nothing_and_lets_another_show() {
    let mut rt = attachable();
    open_attach(&mut rt);
    rt.resolve_file_dialog(None).unwrap();
    rt.frame(1.0 / 60.0);
    assert!(staged(&rt.state).is_empty());

    open_attach(&mut rt);
    assert!(rt.file_dialog().is_some(), "a second dialog shows");
}

fn paste(rt: &mut Runtime<Window>) {
    rt.key(KeyEvent {
        key: Key::Text("v".into()),
        mods: Mods {
            cmd: true,
            ctrl: true,
            ..Mods::default()
        },
    });
}

fn board_with(content: ClipboardContent) -> rune::clipboard::MemoryClipboard {
    let board = rune::clipboard::memory();
    board.set_content(content);
    board
}

#[test]
fn pasting_copied_files_stages_them() {
    let mut rt = attachable();
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("copied.txt");
    std::fs::write(&path, b"copied").unwrap();
    let board = board_with(ClipboardContent::default().with_files([path.clone()]));
    rt.use_clipboard(&board);

    paste(&mut rt);
    settle(&mut rt, |w| !staged(w).is_empty());
    assert_eq!(staged(&rt.state)[0].path, path);
}

#[test]
fn pasting_a_gif_keeps_its_bytes_so_it_stays_animated() {
    let mut rt = attachable();
    // A one-pixel GIF: what matters is that these exact bytes are staged.
    let gif: Vec<u8> = vec![
        0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00,
        0x00, 0xff, 0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c, 0x00, 0x00,
        0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3b,
    ];
    let board = board_with(ClipboardContent::default().with_type("image/gif", gif.clone()));
    rt.use_clipboard(&board);

    paste(&mut rt);
    settle(&mut rt, |w| !staged(w).is_empty());
    let files = staged(&rt.state);
    assert_eq!(files[0].name, "image.gif");
    assert_eq!(std::fs::read(&files[0].path).unwrap(), gif);
}

#[test]
fn pasting_plain_text_stages_nothing() {
    let mut rt = attachable();
    let board = board_with(ClipboardContent::new("just words"));
    rt.use_clipboard(&board);

    paste(&mut rt);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(staged(&rt.state).is_empty());
}
