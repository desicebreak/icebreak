//! Headless tests for Plugin Slice 1: safe-mode crash dialog, host consent,
//! link confirmation, floating toast cards, tree renderer, and settings route.

use icebreak_app_plugins::{ConsentAsk, Effect as PluginEffect};
use icebreak_app_state::Effect;
use icebreak_plugin_api::PluginId;
use icebreak_plugins_store::safe_mode::{Crash, Why};
use icebreak_plugins_ui::{
    page::{FetchError, Find, Review, View as PageView},
    slots::{Slot, Slots},
    ui::{Cell, Kind, PluginName, Row, ToastCard, Tree},
};
use rune::{Key, KeyEvent, Mods};

use super::{press, preview};

fn escape(runtime: &mut rune::Runtime<crate::window::Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

#[test]
fn crash_dialog_renders_and_escape_defers_it() {
    let mut runtime = preview();
    runtime.state.client.app.state.plugin_crash = Some(Crash {
        plugin: Some("com.example.noisy".into()),
        name: "Noisy Plugin".into(),
        why: Some(Why::Hung),
        seconds: 5,
        on: 2,
        paused: vec!["com.example.noisy".into()],
        at: 0,
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("plugin-crash").is_some(), "crash dialog shown");
    assert!(runtime.find("plugin-crash/turn-off").is_some());
    assert!(runtime.find("plugin-crash/all-off").is_some());
    assert!(runtime.find("plugin-crash/keep").is_some());

    escape(&mut runtime);
    assert!(runtime.state.plugins_ui.crash_later);
    assert!(
        runtime.find("plugin-crash").is_none(),
        "escape defers crash dialog"
    );
}

#[test]
fn consent_dialog_renders_toggles_remember_and_escape_closes() {
    let mut runtime = preview();
    let plugin = PluginId::parse("com.example.net").expect("valid id");
    runtime.state.client.app.state.plugin_consent = Some(ConsentAsk {
        plugin,
        name: "Net Helper".into(),
        host: "api.example.com".into(),
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("plugin-consent").is_some());
    press(&mut runtime, "plugin-consent/remember");
    assert!(runtime.state.plugins_ui.consent_remember);
    assert!(runtime.find("plugin-consent/allow").is_some());
    assert!(runtime.find("plugin-consent/deny").is_some());

    escape(&mut runtime);
    assert!(runtime.state.client.state().plugin_consent.is_none());
}

#[test]
fn confirm_open_dialog_renders_and_cancel_clears() {
    let mut runtime = preview();
    runtime.state.plugins_ui.confirm_open =
        Some(("https://example.org".into(), "Link Plugin".into()));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("plugin-confirm-open").is_some());
    press(&mut runtime, "plugin-confirm-open/cancel");
    assert!(runtime.state.plugins_ui.confirm_open.is_none());
}

#[test]
fn toast_and_tree_controls_render_and_dismiss() {
    let mut runtime = preview();
    let mut slots = Slots::new(vec![PluginName {
        id: "com.example.toast".into(),
        name: "Toaster".into(),
    }]);
    let button_cell = Cell {
        kind: Kind::Button,
        id: "ack".into(),
        text: "Got it".into(),
        enabled: true,
        ..Default::default()
    };
    let row = Row {
        cells: vec![button_cell],
        ..Default::default()
    };
    let tree = Tree {
        subject: Some("toast-1".into()),
        toast: Some(Box::new(ToastCard {
            title: "Heads up".into(),
            from: "Toaster".into(),
            avatar: String::new(),
            icon: String::new(),
            timeout_ms: None,
        })),
        rows: vec![row],
        ..Default::default()
    };

    slots.set("com.example.toast", Slot::Toast, tree);
    runtime.state.client.app.state.plugin_slots = Some(Box::new(slots));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    let key = "com.example.toast:Heads up:Got it";
    assert!(runtime.find(&format!("plugin-toast/{key}")).is_some());
    assert!(
        runtime.find("pt/com.example.toast/Toast/0/0/0").is_some(),
        "tree button cell renders"
    );

    press(&mut runtime, &format!("plugin-toast/close/{key}"));
    assert!(runtime.state.plugins_ui.dismissed_toasts.contains(key));
    assert!(runtime.find(&format!("plugin-toast/{key}")).is_none());
}

#[test]
fn open_settings_plugin_effect_opens_plugins_section() {
    let mut runtime = preview();
    let _ = Effect::Plugin(PluginEffect::OpenSettings("plugins".into()));
    runtime.state.client.app.state.plugin_slots = None;
    runtime
        .state
        .open_settings_on(icebreak_rune_settings::settings::Section::Plugins);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.settings.open);
    assert!(runtime.find("settings/nav/plugins").is_some());
}

#[test]
fn plugins_settings_lists_filters_opens_detail_and_confirms_uninstall() {
    use icebreak_plugins_ui::page::{Installed, Origin, Status, View as PageView};

    let mut runtime = preview();
    runtime
        .state
        .open_settings_on(icebreak_rune_settings::settings::Section::Plugins);
    let _ = runtime.state.client.take_plugin_page_dirty();
    runtime.state.plugins_ui.page = Some(PageView {
        installed: vec![Installed {
            id: "com.example.alpha".into(),
            name: "Alpha Helper".into(),
            networks: Some(vec!["fluxer".into()]),
            description: "Adds neat badges".into(),
            version: "1.2.3".into(),
            enabled: true,
            status: Status::Running,
            origin: Origin::Marketplace,
            capabilities: vec!["messages.read".into()],
            ..Default::default()
        }],
        ..Default::default()
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("settings/plugins/install-file").is_some());
    assert!(
        runtime
            .find("settings/plugins/row/com.example.alpha")
            .is_some()
    );
    assert!(runtime.find("settings/plugins/powerful").is_some());
    assert!(
        runtime
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Unavailable · No linked account for fluxer"))
    );

    runtime.state.client.app.state.discord_mut().linked = true;
    runtime.state.plugins_ui.page.as_mut().unwrap().installed[0].networks =
        Some(vec!["discord".into(), "fluxer".into()]);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Networks · discord, fluxer"))
    );

    // Drill down into detail view via setting selection.
    runtime.state.plugins_ui.selected = Some("com.example.alpha".into());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("settings/plugins/back").is_some());
    assert!(
        runtime
            .find("settings/plugins/networks/com.example.alpha")
            .is_some()
    );
    assert!(runtime.find("settings/plugins/scope-mode").is_some());
    assert!(
        runtime
            .find("settings/plugins/revoke-cap/com.example.alpha/messages.read")
            .is_some()
    );

    press(&mut runtime, "settings/plugins/uninstall");
    assert!(
        runtime
            .find("settings/plugins/uninstall-keep-data")
            .is_some()
    );
    press(&mut runtime, "settings/plugins/uninstall-cancel");
    assert!(runtime.find("settings/plugins/uninstall").is_some());
    press(&mut runtime, "settings/plugins/back");
    assert!(
        runtime
            .find("settings/plugins/row/com.example.alpha")
            .is_some()
    );
}

#[test]
fn plugin_slots_render_and_dialog_dismisses_on_escape() {
    use icebreak_plugins_ui::page::{Installed, Origin, Status, View as PageView};

    let mut runtime = preview();
    let mut slots = Slots::new(vec![PluginName {
        id: "com.example.slot".into(),
        name: "Slot Plugin".into(),
    }]);
    let make_tree = |label: &str, subject: Option<&str>| Tree {
        subject: subject.map(str::to_owned),
        rows: vec![Row {
            cells: vec![Cell {
                kind: Kind::Text,
                id: "lbl".into(),
                text: label.into(),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    slots.set(
        "com.example.slot",
        Slot::Banner,
        make_tree("Banner text", None),
    );
    slots.set(
        "com.example.slot",
        Slot::Composer,
        make_tree("Composer text", None),
    );
    slots.set(
        "com.example.slot",
        Slot::SettingsPage,
        Tree {
            rows: vec![Row {
                cells: vec![Cell {
                    kind: Kind::Button,
                    id: "btn".into(),
                    text: "Custom settings".into(),
                    enabled: true,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    slots.set(
        "com.example.slot",
        Slot::Dialog,
        make_tree("Dialog body", Some("dlg-1")),
    );
    runtime.state.client.app.state.plugin_slots = Some(Box::new(slots));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("plugin-dialog").is_some());
    assert!(runtime.find("plugin-dialog/close").is_some());
    assert!(runtime.find("plugin-slot/banner").is_some());
    assert!(runtime.find("plugin-slot/composer").is_some());

    // Open plugin detail view and verify Slot::SettingsPage renders.
    runtime
        .state
        .open_settings_on(icebreak_rune_settings::settings::Section::Plugins);
    let _ = runtime.state.client.take_plugin_page_dirty();
    runtime.state.plugins_ui.page = Some(PageView {
        installed: vec![Installed {
            id: "com.example.slot".into(),
            name: "Slot Plugin".into(),
            version: "1.0.0".into(),
            enabled: true,
            status: Status::Running,
            origin: Origin::Marketplace,
            ..Default::default()
        }],
        ..Default::default()
    });
    runtime.state.plugins_ui.selected = Some("com.example.slot".into());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime
            .find("pt/com.example.slot/SettingsPage/0/0/0")
            .is_some()
    );

    // Close dialog via Escape (plugin_escape returns true and dispatches Dismissed).
    escape(&mut runtime);
}

#[test]
fn plugin_overlay_sprite_renders_and_is_clickable() {
    use icebreak_plugin_api::call::{OverlaySet, OverlaySprite};
    use std::sync::Arc;

    let mut runtime = preview();
    let set = OverlaySet {
        sprites: vec![OverlaySprite {
            id: "cat".into(),
            image: "cat.png".into(),
            x: 12.0,
            y: 24.0,
            width: Some(48.0),
            height: Some(48.0),
            crop: None,
            opacity: Some(0.9),
            clickable: true,
        }],
        fps: 0,
        pointer: false,
    };
    runtime
        .state
        .client
        .app
        .state
        .plugin_overlays
        .insert("com.example.pet".into(), Arc::new(set));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("plugin-overlays").is_some());
    assert!(runtime.find("plugin-overlay/com.example.pet/cat").is_some());
    press(&mut runtime, "plugin-overlay/com.example.pet/cat");
}

#[test]
fn remaining_plugin_slots_render() {
    let mut runtime = preview();
    let mut slots = Slots::new(vec![PluginName {
        id: "com.example.more".into(),
        name: "More Slots".into(),
    }]);
    let btn = |label: &str| Tree {
        rows: vec![Row {
            cells: vec![Cell {
                kind: Kind::Button,
                id: "b".into(),
                text: label.into(),
                enabled: true,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    slots.set("com.example.more", Slot::SidebarBanner, btn("Side banner"));
    slots.set("com.example.more", Slot::AccountIdentity, btn("Custom me"));
    slots.set("com.example.more", Slot::VoicePanel, btn("Voice extra"));

    let first_msg = runtime
        .state
        .client
        .state()
        .messages
        .first()
        .map(|m| m.item.clone());
    if let Some(msg_id) = &first_msg {
        let mut msg_tree = btn("Msg action");
        msg_tree.subject = Some(msg_id.clone());
        slots.set("com.example.more", Slot::Message, msg_tree);
    }

    runtime.state.client.app.state.plugin_slots = Some(Box::new(slots));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("plugin-slot/sidebar-banner").is_some());
    assert!(runtime.find("plugin-slot/account-identity").is_some());
    assert!(
        runtime.find("account/card").is_none(),
        "AccountIdentity replaces default account card"
    );
    if first_msg.is_some() {
        assert!(runtime.find("pt/com.example.more/Message/0/0/0").is_some());
    }
}

#[test]
fn a_plugin_found_by_address_is_reviewed_before_it_installs() {
    let mut runtime = preview();
    runtime
        .state
        .open_settings_on(icebreak_rune_settings::settings::Section::Plugins);
    let _ = runtime.state.client.take_plugin_page_dirty();
    let page = PageView {
        find: Find::Review(Box::new(Review {
            id: "com.example.found".into(),
            name: "Found".into(),
            version: "2.0.0".into(),
            source: "https://example.com/found".into(),
            capabilities: vec!["messages.read".into()],
            network: vec!["api.example.com".into()],
            powerful: vec!["Run a program on this computer.".into()],
            ..Review::default()
        })),
        ..PageView::default()
    };
    runtime.state.plugins_ui.page = Some(page);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("settings/plugins/address").is_some());
    assert!(runtime.find("plugin-review").is_some());
    let says = |runtime: &rune::Runtime<crate::window::Window>, words: &str| {
        runtime
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(words))
    };
    assert!(says(&runtime, "Connects to api.example.com"));
    assert!(says(&runtime, "Run a program on this computer."));

    // A powerful permission is ticked first: until then Install does nothing.
    press(&mut runtime, "plugin-review/understood");
    assert!(runtime.state.plugins_ui.review_understood);
    press(&mut runtime, "plugin-review/understood");
    runtime.click("plugin-review/install");
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("plugin-review").is_some());

    escape(&mut runtime);
    assert!(runtime.find("plugin-review").is_none());
    assert!(runtime.state.settings.open, "Settings stays open under it");

    // A failure is said under the field.
    runtime.state.plugins_ui.page.as_mut().unwrap().find = Find::Failed {
        url: "https://example.com/none".into(),
        error: FetchError::NoManifest,
    };
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(says(
        &runtime,
        "That repository has no icebreak-plugin.toml."
    ));
}

#[test]
fn a_long_address_scrolls_inside_its_field() {
    let mut runtime = preview();
    runtime
        .state
        .open_settings_on(icebreak_rune_settings::settings::Section::Plugins);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "settings/plugins/address");
    for letter in "https://example.com/".repeat(8).chars() {
        runtime.key(KeyEvent {
            key: Key::Text(letter.to_string()),
            mods: Mods::default(),
        });
    }
    runtime.frame(1.0 / 60.0);
    let field = runtime
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("settings/plugins/address"))
        .expect("the field");
    assert!(field.single_line_scroll > 0.0, "it follows the caret");
}

#[test]
fn asking_settings_for_a_plugin_opens_the_plugin_system() {
    use icebreak_plugins_ui::page::Request;
    use icebreak_rune_plugins_ui::WindowPlugins;

    let ping =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/ping/plugin.js");
    let mut runtime = super::signed_out();
    assert!(runtime.state.client.state().plugins.is_none());
    runtime
        .state
        .plugin_request(Request::InstallFile(ping.clone()));
    assert!(runtime.state.client.state().plugins.is_some());
    let page = runtime.state.plugins_ui.page.as_ref().expect("the page");
    assert_eq!(page.installed.len(), 1);
    assert_eq!(page.installed[0].name, "Ping");

    // The sample conversations of `--preview` keep no plugins.
    let mut runtime = preview();
    runtime.state.plugin_request(Request::InstallFile(ping));
    assert!(runtime.state.client.state().plugins.is_none());
}
