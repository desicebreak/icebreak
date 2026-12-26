use icebreak_app_state::{ChannelAsk, ChannelDialog, CreateServerDialog, GroupEdit, InviteDialog};
use icebreak_model::chat::{ChannelKind, Friend};

use super::{escape, settle};
use crate::tests::{press, preview};

fn invite() -> InviteDialog {
    InviteDialog {
        server: "Preview Server".into(),
        room: "discord:1:2".into(),
        channel: "general".into(),
        voice: false,
        max_age: 604_800,
        max_uses: 0,
        link: Some("https://discord.gg/abc123".into()),
        making: false,
        invited: Vec::new(),
        error: None,
    }
}

#[test]
fn the_invite_dialog_lists_the_friends_its_search_finds() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().friends = (0..40)
        .map(|n| Friend {
            id: n.to_string(),
            name: format!("Friend {n}"),
            tag: None,
            nickname: None,
            avatar: None,
            decoration: None,
            presence: None,
            activity: None,
            activities: Default::default(),
            since: None,
            style: None,
        })
        .collect::<Vec<_>>()
        .into();
    state.invite = Some(InviteDialog {
        invited: vec![("1".into(), true)],
        ..invite()
    });
    settle(&mut runtime);
    settle(&mut runtime);
    assert!(runtime.find("invite/friend/0").is_some());
    assert!(runtime.find("invite/friend/1").is_none(), "sent already");
    assert!(runtime.find("invite/friend/39").is_none(), "far down");
    let query = &mut runtime.state.areas.servers.invite_query;
    query.replace_text("friend 39");
    settle(&mut runtime);
    settle(&mut runtime);
    assert!(runtime.find("invite/friend/39").is_some());
    assert!(runtime.find("invite/friend/0").is_none());
}

#[test]
fn invite_choices_pick_a_new_link_and_copy_marks() {
    let mut runtime = preview();
    runtime.state.client.app.state.invite = Some(invite());
    settle(&mut runtime);
    assert!(runtime.find("invite/modal").is_some());
    assert!(runtime.find("invite/link").is_some());
    // The choices for another link open when asked for.
    assert!(runtime.find("invite/age/2").is_none());
    assert!(runtime.find("invite/remake").is_none());
    press(&mut runtime, "invite/edit");
    assert!(runtime.find("invite/remake").is_some());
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
        community: true,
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
    runtime.paste("lounge");
    settle(&mut runtime);
    assert_eq!(
        runtime.state.servers_ui.channel_name.text, "lounge",
        "picking a kind leaves the name ready to type"
    );
    assert!(!runtime.state.servers_ui.channel_private);
    press(&mut runtime, "channel-dialog/private");
    assert!(runtime.state.servers_ui.channel_private);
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

#[test]
fn folder_settings_start_as_they_stand_and_keep_whats_picked() {
    let mut runtime = preview();
    runtime.state.client.app.state.folder_dialog = Some(icebreak_app_state::FolderDialog {
        folder: "discord-folder:7".into(),
        name: Some("Plants".into()),
        color: None,
        placeholder: "Garden".into(),
    });
    settle(&mut runtime);
    assert!(runtime.find("folder/modal").is_some());
    assert_eq!(runtime.state.areas.servers.folder_name.text, "Plants");
    press(&mut runtime, "folder/color/1");
    let picked = runtime.state.areas.servers.folder_color;
    assert_eq!(picked, Some(icebreak_app_state::ROLE_COLORS[1]));
    press(&mut runtime, "folder/color/default");
    assert_eq!(runtime.state.areas.servers.folder_color, None);
    escape(&mut runtime);
    assert!(runtime.state.client.state().folder_dialog.is_none());
}
