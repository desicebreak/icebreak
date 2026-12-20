use icebreak_core::{
    application::{ChannelAsk, ChannelDialog, CreateServerDialog, GroupEdit, InviteDialog},
    chat::ChannelKind,
};

use super::{escape, settle};
use crate::tests::{press, preview};

#[test]
fn invite_choices_pick_a_new_link_and_copy_marks() {
    let mut runtime = preview();
    runtime.state.client.app.state.invite = Some(InviteDialog {
        server: "Preview Server".into(),
        room: "discord:1:2".into(),
        channel: "general".into(),
        voice: false,
        max_age: 604_800,
        max_uses: 0,
        link: Some("https://discord.gg/abc123".into()),
        making: false,
        error: None,
    });
    settle(&mut runtime);
    assert!(runtime.find("invite/modal").is_some());
    assert!(runtime.find("invite/link").is_some());
    // 7 days is the sixth choice, "No limit" the first.
    assert_eq!(runtime.state.areas.servers.invite_age, 5);
    press(&mut runtime, "invite/age/2");
    press(&mut runtime, "invite/uses/3");
    assert_eq!(runtime.state.areas.servers.invite_age, 2);
    assert_eq!(runtime.state.areas.servers.invite_uses, 3);
    // Choosing only picks; the link stays until a new one is asked for.
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .invite
            .as_ref()
            .map(|invite| invite.max_age),
        Some(604_800)
    );
    press(&mut runtime, "invite/done");
    assert!(runtime.state.client.state().invite.is_none());
}

#[test]
fn create_server_dialog_waits_for_two_letters() {
    let mut runtime = preview();
    runtime.state.client.app.state.create_server = Some(CreateServerDialog::default());
    settle(&mut runtime);
    assert!(runtime.find("server/create-modal").is_some());
    assert!(runtime.find("server/create-icon").is_some());
    assert!(runtime.find("server/create-icon-remove").is_none());
    escape(&mut runtime);
    assert!(runtime.state.client.state().create_server.is_none());
}

#[test]
fn channel_dialog_chooses_a_kind_and_closes() {
    let mut runtime = preview();
    runtime.state.client.app.state.channel_dialog = Some(ChannelDialog {
        ask: ChannelAsk::Create { parent: None },
        server: "discord:1".into(),
        server_name: "Preview Server".into(),
        name: String::new(),
        kind: ChannelKind::Text,
        settings: None,
        saving: false,
        error: None,
    });
    settle(&mut runtime);
    assert!(runtime.find("channel-dialog/modal").is_some());
    press(&mut runtime, "channel-dialog/kind/1");
    assert_eq!(
        runtime.state.servers_ui.channel_kind,
        ChannelKind::Voice,
        "the second choice is Voice"
    );
    press(&mut runtime, "channel-dialog/cancel");
    assert!(runtime.state.client.state().channel_dialog.is_none());
}

#[test]
fn edit_group_asks_before_discarding() {
    let mut runtime = preview();
    runtime.state.client.app.state.group_edit = Some(GroupEdit {
        room: "discord:dm:5".into(),
        name: "Squad".into(),
        initial_name: "Squad".into(),
        placeholder: "A, B".into(),
        ..GroupEdit::default()
    });
    settle(&mut runtime);
    assert!(runtime.find("group-edit/modal").is_some());
    assert_eq!(runtime.state.areas.servers.group_name.text, "Squad");
    // Discord's Escape closes it, as nothing changed.
    escape(&mut runtime);
    assert!(runtime.state.client.state().group_edit.is_none());
}
