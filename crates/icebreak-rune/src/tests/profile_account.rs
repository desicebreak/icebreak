//! The account's popover, the custom status dialog, Manage Accounts and
//! My Account's username dialog.

use icebreak_app_state::{ManageAccounts, StatusEditor};
use icebreak_protocol::chat::DiscordAccount;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn the_popover_lists_its_rows_and_opens_settings() {
    let mut runtime = preview();
    runtime.state.client.app.state.discord_mut().user = Some("100".into());
    press(&mut runtime, "account/card");
    for key in [
        "account/edit-profile",
        "account/status-row",
        "account/custom-status",
        "account/copy-id",
        "account/open-settings",
    ] {
        assert!(runtime.find(key).is_some(), "{key} shows");
    }
    assert!(runtime.find("account/status/online").is_none());
    press(&mut runtime, "account/status-row");
    assert!(runtime.find("account/status/dnd").is_some());
    press(&mut runtime, "account/open-settings");
    assert!(!runtime.state.account_ui.open);
    assert!(runtime.state.settings.open);
}

#[test]
fn the_custom_status_dialog_opens_from_the_core_and_closes_on_escape() {
    let mut runtime = preview();
    runtime.state.client.app.state.discord_mut().user = Some("100".into());
    runtime.state.client.app.state.status_editor = Some(StatusEditor::default());
    settle(&mut runtime);
    assert!(runtime.find("status/dialog").is_some());
    assert!(runtime.state.areas.profile.status.is_some());
    press(&mut runtime, "status/clear/2");
    assert_eq!(
        runtime.state.areas.profile.status.as_ref().map(|d| d.clear),
        Some(2)
    );
    escape(&mut runtime);
    settle(&mut runtime);
    assert!(runtime.state.client.state().status_editor.is_none());
    assert!(runtime.find("status/dialog").is_none());
}

#[test]
fn manage_accounts_lists_accounts_and_adds_one() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().saved = vec![
        DiscordAccount {
            id: "1".into(),
            username: "first".into(),
            name: "First".into(),
            avatar: None,
        },
        DiscordAccount {
            id: "2".into(),
            username: "second".into(),
            name: "Second".into(),
            avatar: None,
        },
    ];
    state.discord_mut().active = "1".into();
    state.manage_accounts = Some(ManageAccounts::default());
    settle(&mut runtime);
    assert!(runtime.find("accounts").is_some());
    assert!(runtime.find("accounts/switch/2").is_some());
    assert!(
        runtime.find("accounts/switch/1").is_none(),
        "the active one has no Switch"
    );
    press(&mut runtime, "accounts/add");
    assert!(runtime.state.areas.profile.accounts.adding());
    escape(&mut runtime);
    assert!(!runtime.state.areas.profile.accounts.adding());
    assert!(
        runtime.find("accounts").is_some(),
        "Back leaves the dialog open"
    );
    escape(&mut runtime);
    settle(&mut runtime);
    assert!(runtime.state.client.state().manage_accounts.is_none());
}

#[test]
fn the_account_page_edits_the_username_in_a_dialog() {
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.preview = false;
        state.primary_mut().signed_in = Some("me".into());
        state.discord_mut().linked = true;
        state.discord_mut().user = Some("100".into());
        state.discord_mut().username = Some("me_user".into());
    }
    runtime.state.open_settings();
    settle(&mut runtime);
    assert!(runtime.find("settings/edit-profile").is_some());
    press(&mut runtime, "account/username-edit");
    assert!(runtime.find("account/username-dialog").is_some());
    escape(&mut runtime);
    assert!(runtime.find("account/username-dialog").is_none());
    assert!(runtime.state.settings.open, "Settings stay open under it");
}

#[test]
fn the_mic_toggles_how_the_next_call_joins() {
    let mut runtime = preview();
    let before = runtime.state.prefs.unmute_on_join;
    press(&mut runtime, "account/mic");
    assert_eq!(runtime.state.prefs.unmute_on_join, !before);
    press(&mut runtime, "account/mic-options");
    assert_eq!(runtime.state.areas.profile.device_menu, Some(true));
    escape(&mut runtime);
    assert_eq!(runtime.state.areas.profile.device_menu, None);
}

#[test]
fn connected_apps_lists_links_and_confirms_before_unlinking() {
    use icebreak_protocol::chat::{AuthorizedApp, LinkedAccount};
    let mut runtime = preview();
    {
        let state = &mut runtime.state.client.app.state;
        state.preview = false;
        state.primary_mut().signed_in = Some("me".into());
        state.discord_mut().linked = true;
        state.connected_apps.accounts = vec![LinkedAccount {
            id: "7".into(),
            kind: "spotify".into(),
            name: "Listener".into(),
            has_activity: true,
            ..Default::default()
        }];
        state.connected_apps.apps = vec![AuthorizedApp {
            id: "app1".into(),
            name: "Some Bot".into(),
            permissions: vec!["Read".into()],
            ..Default::default()
        }];
    }
    runtime
        .state
        .open_settings_on(icebreak_rune_settings::settings::Section::ConnectedApps);
    settle(&mut runtime);
    assert!(runtime.find("settings").is_some(), "settings");
    assert!(
        runtime.find("apps/profile/spotify/7").is_some(),
        "profile switch"
    );
    assert!(runtime.find("apps/link/steam").is_some(), "grid");
    assert!(runtime.find("apps/profile/spotify/7").is_some());
    assert!(runtime.find("apps/status/spotify/7").is_some());
    press(&mut runtime, "apps/disconnect/spotify/7");
    assert!(runtime.find("apps/unlink/yes").is_some());
    press(&mut runtime, "apps/unlink/cancel");
    assert!(runtime.find("apps/unlink/yes").is_none());
    // The card is below the window's fold: its state is set, not pressed.
    runtime.state.areas.profile.apps.expanded = Some("app1".into());
    settle(&mut runtime);
    assert!(runtime.find("apps/deauthorize/app1").is_some());
    runtime.state.areas.profile.apps.confirming = Some("app1".into());
    settle(&mut runtime);
    assert!(runtime.find("apps/deauthorize-sure/yes").is_some());
}
