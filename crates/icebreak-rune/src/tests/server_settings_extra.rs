//! Headless tests for Server Settings' Integrations, Template, Emoji, Stickers,
//! Soundboard, and Roles pages.

use icebreak_app_state::{
    EmojiPage, IntegrationsPage, RoleDraft, RoleTab, RolesPage, ServerSettings, SettingsPage,
    SoundDraft, SoundboardPage, StickerDraft, StickersPage, TemplatePage,
};
use icebreak_protocol::chat::{
    GuildSettings, RoleDetail, ServerEmoji, ServerIntegration, ServerRoles, ServerSound,
    ServerSticker, ServerTemplate, ServerWebhook, SettingsSection, SoundForm, StickerForm,
};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

const SERVER: &str = "1400000000000000100";

fn open(runtime: &mut Runtime<Window>, section: SettingsSection, page: SettingsPage) {
    runtime.state.client.app.state.server_settings = Some(ServerSettings {
        server: SERVER.into(),
        section,
        page: Some(page),
        reading: None,
        saving: false,
        error: None,
        nudge: 0,
        ownership: None,
    });
    runtime.invalidate();
    settle(runtime);
}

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

fn settings(runtime: &Runtime<Window>) -> &ServerSettings {
    runtime
        .state
        .client
        .state()
        .server_settings
        .as_ref()
        .expect("server settings open")
}

#[test]
fn integrations_renders_webhooks_and_bots_and_confirm_delete() {
    let mut runtime = preview();
    let page = IntegrationsPage {
        webhooks: Some(vec![ServerWebhook {
            id: "wh1".into(),
            kind: 1,
            channel_id: Some("c1".into()),
            name: "Deploy Hook".into(),
            token: Some("tok".into()),
            ..Default::default()
        }]),
        integrations: Some(vec![ServerIntegration {
            id: "i1".into(),
            name: "GitHub Bot".into(),
            kind: "discord".into(),
            enabled: true,
            account_name: Some("org".into()),
            ..Default::default()
        }]),
        ..Default::default()
    };
    open(
        &mut runtime,
        SettingsSection::Integrations,
        SettingsPage::Integrations(Box::new(page)),
    );
    assert!(runtime.find("server-settings/webhook/wh1").is_some());
    assert!(runtime.find("server-settings/integration/i1").is_some());

    press(&mut runtime, "server-settings/webhook/wh1/delete");
    assert!(
        runtime
            .find("server-settings/webhook-delete-dialog")
            .is_some()
    );
    press(&mut runtime, "server-settings/webhook-delete/cancel");
    assert!(
        runtime
            .find("server-settings/webhook-delete-dialog")
            .is_none()
    );
}

#[test]
fn template_renders_form_and_existing_card() {
    let mut runtime = preview();
    open(
        &mut runtime,
        SettingsSection::Template,
        SettingsPage::Template(Box::default()),
    );
    assert!(runtime.find("server-settings/template/name").is_some());
    press(&mut runtime, "server-settings/template/name");
    type_text(&mut runtime, "Starter");
    match &settings(&runtime).page {
        Some(SettingsPage::Template(p)) => assert_eq!(p.new_name, "Starter"),
        _ => panic!("template page"),
    }

    let existing = TemplatePage {
        template: Some(ServerTemplate {
            code: "abc123".into(),
            name: "Club Layout".into(),
            description: "Ready to clone".into(),
            usage_count: 5,
            creator_name: "Alice".into(),
            is_dirty: true,
        }),
        ..Default::default()
    };
    open(
        &mut runtime,
        SettingsSection::Template,
        SettingsPage::Template(Box::new(existing)),
    );
    assert!(runtime.find("server-settings/template/card").is_some());
    assert!(runtime.find("server-settings/template/sync").is_some());
    assert!(runtime.find("server-settings/template/copy").is_some());
    assert!(runtime.find("server-settings/template/delete").is_some());
}

#[test]
fn emoji_and_stickers_render_items_and_dialogs() {
    let mut runtime = preview();
    let emoji_page = EmojiPage::new(
        vec![
            ServerEmoji {
                id: "e1".into(),
                name: "wave".into(),
                animated: false,
                available: true,
                ..Default::default()
            },
            ServerEmoji {
                id: "e2".into(),
                name: "dance".into(),
                animated: true,
                available: true,
                ..Default::default()
            },
        ],
        GuildSettings::default(),
    );
    open(
        &mut runtime,
        SettingsSection::Emoji,
        SettingsPage::Emoji(Box::new(emoji_page)),
    );
    assert!(runtime.find("server-settings/emoji/e1").is_some());
    assert!(runtime.find("server-settings/emoji/e2").is_some());

    let mut sticker_page = StickersPage::new(
        vec![ServerSticker {
            id: "s1".into(),
            form: StickerForm {
                name: "Hi".into(),
                tags: "wave".into(),
                description: "Friendly wave".into(),
            },
            format: 1,
            available: true,
            ..Default::default()
        }],
        GuildSettings::default(),
    );
    sticker_page.draft = Some(StickerDraft::default());
    open(
        &mut runtime,
        SettingsSection::Stickers,
        SettingsPage::Stickers(Box::new(sticker_page)),
    );
    assert!(runtime.find("server-settings/sticker/s1").is_some());
    assert!(runtime.find("server-settings/sticker-dialog").is_some());
    press(&mut runtime, "server-settings/sticker-dialog/name");
    type_text(&mut runtime, "Sparkle");
    match &settings(&runtime).page {
        Some(SettingsPage::Stickers(p)) => {
            assert_eq!(p.draft.as_ref().unwrap().form.name, "Sparkle");
        }
        _ => panic!("stickers page"),
    }
}

#[test]
fn soundboard_renders_sounds_and_draft_dialog() {
    let mut runtime = preview();
    let mut page = SoundboardPage::new(
        vec![ServerSound {
            id: "snd1".into(),
            form: SoundForm {
                name: "Airhorn".into(),
                volume_pct: 80,
                emoji_name: Some("📣".into()),
            },
            available: true,
            ..Default::default()
        }],
        GuildSettings::default(),
    );
    page.draft = Some(SoundDraft {
        form: SoundForm {
            name: "Chime".into(),
            volume_pct: 50,
            emoji_name: None,
        },
        ..Default::default()
    });
    open(
        &mut runtime,
        SettingsSection::Soundboard,
        SettingsPage::Soundboard(Box::new(page)),
    );
    assert!(runtime.find("server-settings/sound/snd1").is_some());
    assert!(runtime.find("server-settings/sound-dialog").is_some());
    press(&mut runtime, "server-settings/sound-dialog/cancel");
    assert!(runtime.find("server-settings/sound-dialog").is_none());
}

#[test]
fn roles_renders_list_and_editor_tabs() {
    let mut runtime = preview();
    let mod_role = RoleDetail {
        id: "r1".into(),
        name: "Moderator".into(),
        position: 2,
        color: 0x3498db,
        members: 3,
        ..Default::default()
    };
    let everyone = RoleDetail {
        id: SERVER.into(),
        name: "@everyone".into(),
        position: 0,
        ..Default::default()
    };
    let mut page = RolesPage {
        original: ServerRoles {
            roles: vec![mod_role.clone(), everyone],
            ..Default::default()
        },
        order: vec!["r1".into()],
        open: None,
        search: String::new(),
        permission_search: String::new(),
        confirm: None,
        adding: None,
    };
    open(
        &mut runtime,
        SettingsSection::Roles,
        SettingsPage::Roles(Box::new(page.clone())),
    );
    assert!(runtime.find("server-settings/role/r1").is_some());
    assert!(
        runtime
            .find(&format!("server-settings/role/{SERVER}"))
            .is_some()
    );

    page.open = Some(RoleDraft {
        id: "r1".into(),
        tab: RoleTab::Display,
        name: mod_role.name,
        color: mod_role.color,
        secondary_color: None,
        tertiary_color: None,
        hoist: false,
        mentionable: false,
        permissions: 0,
        icon: icebreak_app_state::PictureEdit::Keep,
        emoji: None,
        members: Some(Ok(vec![])),
        member_search: String::new(),
    });
    open(
        &mut runtime,
        SettingsSection::Roles,
        SettingsPage::Roles(Box::new(page)),
    );
    assert!(runtime.find("server-settings/role-editor").is_some());
    press(&mut runtime, "server-settings/role-editor/tab/permissions");
    assert!(
        runtime
            .find("server-settings/role-editor/perm-search")
            .is_some()
    );
    press(&mut runtime, "server-settings/role-editor/tab/members");
    assert!(
        runtime
            .find("server-settings/role-members/search")
            .is_some()
    );
}
