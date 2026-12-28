//! Headless tests for Channel Settings: Overview fields and save bar,
//! Permissions overwrites and add picker, and Escape ordering.

use icebreak_app_state::{ChannelSection, ChannelSettingsScreen, Overwrites};
use icebreak_model::chat::{ChannelKind, ChannelSettings};
use icebreak_protocol::chat::ChannelOverwrite;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

const SERVER: &str = "1400000000000000100";
const ROOM: &str = "room-1";

fn settle(runtime: &mut Runtime<Window>) {
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
}

fn type_text(runtime: &mut Runtime<Window>, text: &str) {
    for ch in text.chars() {
        runtime.key(KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Mods::default(),
        });
    }
    settle(runtime);
}

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(runtime);
}

fn open(runtime: &mut Runtime<Window>, section: ChannelSection) {
    let settings = ChannelSettings {
        private: false,
        name: "general".into(),
        topic: "Say hi".into(),
        slowmode: 0,
        nsfw: false,
        rtc_region: None,
        voice_regions: vec![].into(),
        voice_regions_unavailable: false,
    };
    let overwrites = Overwrites::new(
        vec![ChannelOverwrite {
            id: SERVER.into(),
            member: false,
            allow: 0,
            deny: 0,
        }],
        SERVER.into(),
    );
    runtime.state.client.app.state.channel_settings = Some(ChannelSettingsScreen {
        room: ROOM.into(),
        server: SERVER.into(),
        kind: ChannelKind::Text,
        section,
        overview: Some((settings.clone(), settings)),
        region_override: false,
        region_picker: false,
        permissions: overwrites,
        saving: false,
        error: None,
        nudge: 0,
    });
    runtime.invalidate();
    settle(runtime);
}

#[test]
fn channel_settings_overview_edits_show_bar_and_reset() {
    let mut runtime = preview();
    open(&mut runtime, ChannelSection::Overview);
    assert!(runtime.find("channel-settings").is_some());
    assert!(runtime.find("channel-settings/bar").is_none());

    press(&mut runtime, "channel-settings/name");
    type_text(&mut runtime, "-chat");
    assert!(runtime.find("channel-settings/bar").is_some());
    let draft = runtime
        .state
        .client
        .state()
        .channel_settings
        .as_ref()
        .unwrap()
        .overview
        .as_ref()
        .unwrap()
        .1
        .name
        .clone();
    assert_eq!(draft, "general-chat");

    press(&mut runtime, "channel-settings/reset");
    assert!(runtime.find("channel-settings/bar").is_none());
    assert_eq!(runtime.state.channel_settings_ui.name.text, "general");
}

#[test]
fn channel_settings_permissions_renders_and_escape_closes_add_dialog_first() {
    let mut runtime = preview();
    open(&mut runtime, ChannelSection::Permissions);
    assert!(runtime.find("channel-settings/perms/private").is_some());
    assert!(
        runtime
            .find(&format!("channel-settings/perms/target/{SERVER}"))
            .is_some()
    );
    assert!(runtime.find("channel-settings/perms/bit/10/deny").is_some());

    runtime
        .state
        .client
        .app
        .state
        .channel_settings
        .as_mut()
        .unwrap()
        .permissions
        .adding = Some(Default::default());
    runtime.invalidate();
    settle(&mut runtime);
    assert!(runtime.find("channel-settings/add-dialog").is_some());

    // First Escape closes dialog (or releases input focus if focused)
    escape(&mut runtime);
    if runtime.find("channel-settings/add-dialog").is_some() {
        escape(&mut runtime);
    }
    assert!(runtime.find("channel-settings/add-dialog").is_none());
    assert!(runtime.find("channel-settings").is_some());
}

#[test]
fn slowmode_is_chosen_from_a_list_which_escape_closes_first() {
    let mut runtime = preview();
    open(&mut runtime, ChannelSection::Overview);
    let slowmode = |runtime: &Runtime<Window>| {
        let settings = runtime.state.client.state().channel_settings.as_ref();
        settings.map(|core| core.overview.as_ref().expect("the draft").1.slowmode)
    };
    press(&mut runtime, "server-settings/slowmode");
    settle(&mut runtime);
    press(&mut runtime, "server-settings/slowmode/4");
    settle(&mut runtime);
    assert_eq!(slowmode(&runtime), Some(30));
    assert!(runtime.find("server-settings/slowmode/4").is_none());
    press(&mut runtime, "server-settings/slowmode");
    settle(&mut runtime);
    escape(&mut runtime);
    assert!(runtime.find("server-settings/slowmode/4").is_none());
    assert_eq!(slowmode(&runtime), Some(30), "the settings stay open");
}
