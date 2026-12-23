//! A phone's ways in and out of the system at 390×844: what another app
//! shares, Icebreak's own links, the share sheet and the system's pictures,
//! with a fake desktop standing for the phone.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use icebreak_app_state::Action;
use icebreak_model::chat::{Attachment, Placement};
use icebreak_protocol::{
    chat::{Event, MediaEvent},
    desktop::{Desktop, Heard},
    share::{ShareSheet, Sharing},
};
use rune::{FileHandle, Runtime, SharedContent};

use super::{mobile_nav::back, press, preview, signed_out};
use crate::{
    desktop::{Around, WindowDesktop},
    window::Window,
};

#[derive(Default)]
struct Inner {
    shared: Mutex<Vec<Sharing>>,
    asked: Mutex<Vec<&'static str>>,
}

#[derive(Clone)]
struct Phone {
    sheet: ShareSheet,
    inner: Arc<Inner>,
}

impl Phone {
    fn new(sheet: ShareSheet) -> Self {
        Self {
            sheet,
            inner: Arc::default(),
        }
    }
}

impl Desktop for Phone {
    fn share_sheet(&self) -> ShareSheet {
        self.sheet
    }

    fn share(&self, sharing: Sharing) {
        self.inner.shared.lock().unwrap().push(sharing);
    }

    fn system_pictures(&self) -> bool {
        true
    }

    fn pick_photos(&self) {
        self.inner.asked.lock().unwrap().push("photos");
    }

    fn take_photo(&self) {
        self.inner.asked.lock().unwrap().push("camera");
    }
}

fn frames(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

/// Frames until `done`, which a copy off the window's thread makes true.
fn until(runtime: &mut Runtime<Window>, done: impl Fn(&Window) -> bool) {
    for _ in 0..600 {
        runtime.frame(1.0 / 60.0);
        if done(&runtime.state) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("it did not happen");
}

/// Signed in on a phone-sized window, with every channel writable and taking
/// files, so a chosen one can be written in without a backend.
fn signed_in(mut runtime: Runtime<Window>) -> Runtime<Window> {
    runtime.set_viewport((390.0, 844.0), 1.0);
    frames(&mut runtime);
    let state = &mut runtime.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("@me:example.org".to_owned());
    state.primary_mut().trusted = true;
    state.discord_mut().online = true;
    state.busy = false;
    for room in &mut state.rooms {
        let room = Arc::make_mut(room);
        room.can_attach = true;
        room.read_only = false;
        room.locked = false;
        room.encrypted = true;
        room.upload_limit = 10 * 1024 * 1024;
    }
    frames(&mut runtime);
    runtime
}

fn phone() -> Runtime<Window> {
    signed_in(preview())
}

/// The first place "Share to" lists that isn't the open one.
fn another_place(runtime: &Runtime<Window>) -> String {
    let state = runtime.state.client.state();
    state
        .share_places("", false)
        .into_iter()
        .find(|room| Some(&room.id) != state.selected.as_ref())
        .expect("another place")
        .id
        .clone()
}

/// Chooses a place and lets its timeline be there, as the backend would.
fn choose(runtime: &mut Runtime<Window>, room: &str) {
    press(runtime, &format!("share/place/{room}"));
    runtime.state.client.app.state.room_ready = true;
    frames(runtime);
}

#[test]
fn shared_text_waits_in_the_chosen_composer_unsent() {
    let mut runtime = phone();
    let room = another_place(&runtime);
    runtime.state.receive_share(
        SharedContent::new()
            .with_text("Look at this https://example.com/a")
            .with_subject("A page"),
    );
    frames(&mut runtime);
    assert!(runtime.find("share").is_some(), "Share to shows");
    assert!(runtime.state.client.state().draft().is_empty());

    choose(&mut runtime, &room);
    let state = runtime.state.client.state();
    assert_eq!(state.selected.as_deref(), Some(room.as_str()));
    assert_eq!(state.draft(), "Look at this https://example.com/a");
    assert_eq!(
        runtime.state.composer.text,
        "Look at this https://example.com/a"
    );
    assert!(state.sending.is_none(), "nothing is sent");
    assert!(runtime.find("share").is_none());
    assert!(runtime.state.incoming.waiting.is_none());
}

#[test]
fn shared_files_are_copied_under_plain_names_and_staged() {
    let mut runtime = phone();
    let room = another_place(&runtime);
    runtime.state.receive_share(
        SharedContent::new()
            .with_file(FileHandle::from_bytes(
                "../../databases/secrets.db",
                b"one".to_vec(),
            ))
            .with_file(FileHandle::from_bytes("two.png", b"two".to_vec())),
    );
    until(&mut runtime, |w| {
        w.incoming
            .waiting
            .as_ref()
            .is_some_and(|s| s.files.is_some())
    });
    frames(&mut runtime);
    choose(&mut runtime, &room);
    let names: Vec<String> = runtime
        .state
        .client
        .state()
        .staged()
        .iter()
        .map(|file| {
            file.path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(names, ["secrets.db", "two.png"]);
    assert!(runtime.state.client.state().sending.is_none());
}

#[test]
fn a_share_of_too_many_files_keeps_ten() {
    let mut runtime = phone();
    let files = (0..14).map(|at| FileHandle::from_bytes(format!("{at}.txt"), b"x".to_vec()));
    runtime
        .state
        .receive_share(SharedContent::new().with_files(files));
    until(&mut runtime, |w| {
        w.incoming
            .waiting
            .as_ref()
            .is_some_and(|s| s.files.is_some())
    });
    let waiting = runtime.state.incoming.waiting.as_ref().unwrap();
    assert_eq!(waiting.files.as_ref().unwrap().len(), 10);
    assert!(waiting.cut);
}

#[test]
fn what_was_shared_waits_for_sign_in() {
    let mut runtime = signed_out();
    runtime.set_viewport((390.0, 844.0), 1.0);
    frames(&mut runtime);
    runtime
        .state
        .receive_share(SharedContent::new().with_text("later"));
    frames(&mut runtime);
    assert!(runtime.find("share/signed-out").is_some());
    assert!(runtime.find("share").is_none(), "nowhere to choose yet");

    let runtime = signed_in({
        runtime.state.dispatch(Action::Preview);
        runtime
    });
    assert!(runtime.find("share/signed-out").is_none());
    assert!(runtime.find("share").is_some());
}

#[test]
fn back_and_cancel_drop_what_was_shared() {
    let mut runtime = phone();
    for cancel in [false, true] {
        runtime
            .state
            .receive_share(SharedContent::new().with_text("no"));
        frames(&mut runtime);
        if cancel {
            press(&mut runtime, "share/cancel");
        } else {
            back(&mut runtime);
        }
        frames(&mut runtime);
        assert!(runtime.state.incoming.waiting.is_none(), "cancel {cancel}");
        assert!(runtime.find("share").is_none());
    }
}

#[test]
fn share_to_leaves_voice_channels_out() {
    let runtime = phone();
    let state = runtime.state.client.state();
    assert!(
        state.rooms.iter().any(|room| room.voice),
        "one to leave out"
    );
    assert!(state.share_places("", false).iter().all(|room| !room.voice));
}

#[test]
fn an_invite_link_asks_before_joining() {
    let mut runtime = phone();
    let link = icebreak_rune_kit::links::link_to_open("icebreak://-/invite/rune-test")
        .expect("Icebreak's own invite link");
    runtime.state.around.hand_over(Some(link), true);
    frames(&mut runtime);
    let join = runtime.state.client.state().join.as_ref();
    let join = join.expect("the join dialog shows");
    assert!(join.from_link);
    assert_eq!(join.code.as_deref(), Some("rune-test"));
}

#[test]
fn a_message_is_shared_through_the_sheet() {
    let mut runtime = phone();
    let phone = Phone::new(ShareSheet::Own);
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    let (item, body) = {
        let state = runtime.state.client.state();
        let message = state
            .messages
            .iter()
            .find(|m| !m.body.is_empty())
            .expect("a message");
        (message.item.clone(), message.body.clone())
    };
    runtime.state.areas.messages.menu = Some(icebreak_rune_timeline::message_menu::Menu::new(
        item,
        (10.0, 100.0),
        None,
    ));
    frames(&mut runtime);
    press(&mut runtime, "message-menu/share-text");
    frames(&mut runtime);
    let shared = phone.inner.shared.lock().unwrap().clone();
    assert_eq!(
        shared,
        [Sharing {
            text: Some(body),
            files: Vec::new()
        }]
    );
}

#[test]
fn where_the_window_shows_the_sheet_runes_is_asked() {
    let mut runtime = phone();
    let phone = Phone::new(ShareSheet::Window);
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    runtime.state.share_text("https://example.com/".into());
    frames(&mut runtime);
    runtime
        .resolve_share(Ok(None))
        .expect("Rune's share sheet was asked for");
    assert!(phone.inner.shared.lock().unwrap().is_empty());
}

#[test]
fn a_desktop_offers_no_share() {
    let mut runtime = preview();
    let item = runtime.state.client.state().messages[0].item.clone();
    runtime.state.areas.messages.menu = Some(icebreak_rune_timeline::message_menu::Menu::new(
        item,
        (300.0, 100.0),
        None,
    ));
    frames(&mut runtime);
    assert!(runtime.find("message-menu/share-text").is_none());
}

#[test]
fn an_attachment_is_saved_under_its_name_and_shared() {
    let mut runtime = phone();
    let phone = Phone::new(ShareSheet::Own);
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    let item = {
        let state = &mut runtime.state.client.app.state;
        let message = Arc::make_mut(&mut Arc::make_mut(&mut state.messages)[0]);
        message.attachments = vec![Attachment {
            name: "notes.txt".into(),
            size: Some(5),
            image: false,
            dimensions: None,
            preview: None,
            preview_failed: false,
            placement: Placement::Message,
            from_embed: false,
            spoiler: false,
            video: false,
            audio: false,
            gif: None,
            url: Some("https://example.com/notes.txt".into()),
            description: None,
        }];
        message.item.clone()
    };
    runtime.state.share_attachment(item, 0, "notes.txt".into());
    let held: PathBuf = runtime
        .state
        .saves_waiting()
        .next()
        .expect("a save under way")
        .to_owned();
    // As the backend would: it writes the file and says it's done.
    std::fs::write(&held, b"notes").unwrap();
    let saved = Event::Media(MediaEvent::Saved {
        room: String::new(),
        name: held.file_name().unwrap().to_string_lossy().into_owned(),
        result: Ok(()),
    });
    assert!(runtime.state.saved_event(saved).is_none());
    frames(&mut runtime);
    let shared = phone.inner.shared.lock().unwrap().clone();
    let named = held.with_file_name("notes.txt");
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].files, std::slice::from_ref(&named));
    assert_eq!(std::fs::read(named).unwrap(), b"notes");
}

#[test]
fn the_plus_offers_the_systems_pictures() {
    let mut runtime = phone();
    let phone = Phone::new(ShareSheet::Own);
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    press(&mut runtime, "composer/tools-toggle");
    press(&mut runtime, "composer/take-photo");
    press(&mut runtime, "composer/tools-toggle");
    press(&mut runtime, "composer/photos");
    assert_eq!(*phone.inner.asked.lock().unwrap(), ["camera", "photos"]);

    let photo = std::env::temp_dir().join(format!("icebreak-photo-{}.jpg", std::process::id()));
    std::fs::write(&photo, b"jpeg").unwrap();
    runtime
        .state
        .heard(Heard::Pictures(Some(vec![photo.clone()])));
    frames(&mut runtime);
    assert_eq!(runtime.state.client.state().staged()[0].path, photo);
    assert!(runtime.state.client.state().sending.is_none());

    // For a conversation left meanwhile, it asks where the photo goes.
    let other = another_place(&runtime);
    runtime
        .state
        .pick_photos(icebreak_rune_kit::uploads::Place::Channel);
    runtime.state.dispatch(Action::Open(other));
    runtime
        .state
        .heard(Heard::Pictures(Some(vec![photo.clone()])));
    frames(&mut runtime);
    assert!(runtime.find("share").is_some());

    runtime.state.heard(Heard::Pictures(None));
    assert!(runtime.state.client.state().notice.is_some());
    let _ = std::fs::remove_file(photo);
}
