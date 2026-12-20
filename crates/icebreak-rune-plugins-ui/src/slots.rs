//! Renders plugin `Slot::*` trees at their host locations in the Rune window.

use icebreak_core::{
    application::Action,
    i18n::tr,
    plugins::{Input, slots::Slot},
};
use rune::{El, col, el, row, text};

use super::tree;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

fn render_slot(w: &Window, slot: Slot, horizontal: bool) -> Option<El> {
    let slots = w.client.state().plugin_slots.as_deref()?;
    let drawn: Vec<_> = slots.drawn(slot).collect();
    if drawn.is_empty() {
        return None;
    }
    let mut wrap = if horizontal {
        row().gap(6.0).items_center()
    } else {
        col().w_full().gap(6.0)
    };
    for entry in drawn {
        let plugin_id = slots
            .names()
            .get(entry.plugin)
            .map_or("", |p| p.id.as_str());
        wrap = wrap.child(tree::render(w, plugin_id, slot, &entry.tree));
    }
    Some(wrap)
}

fn render_slot_for(w: &Window, slot: Slot, subject: &str, horizontal: bool) -> Option<El> {
    let slots = w.client.state().plugin_slots.as_deref()?;
    let drawn = slots.drawn_for(slot, subject);
    if drawn.is_empty() {
        return None;
    }
    let mut wrap = if horizontal {
        row().gap(6.0).items_center()
    } else {
        col().w_full().gap(6.0)
    };
    for entry in drawn {
        let plugin_id = slots
            .names()
            .get(entry.plugin)
            .map_or("", |p| p.id.as_str());
        wrap = wrap.child(tree::render(w, plugin_id, slot, &entry.tree));
    }
    Some(wrap)
}

pub(crate) fn banner(w: &Window) -> Option<El> {
    let inner = render_slot(w, Slot::Banner, false)?;
    Some(
        el().key("plugin-slot/banner")
            .w_full()
            .px(16.0)
            .py(6.0)
            .fill(w.look.raised)
            .border(1.0, w.look.line)
            .child(inner),
    )
}

pub(crate) fn composer(w: &Window) -> Option<El> {
    let inner = render_slot(w, Slot::Composer, true)?;
    Some(
        row()
            .key("plugin-slot/composer")
            .w_full()
            .px(16.0)
            .py(4.0)
            .gap(6.0)
            .items_center()
            .child(inner),
    )
}

pub(crate) fn call_actions(w: &Window) -> Option<El> {
    let inner = render_slot(w, Slot::CallActions, true)?;
    Some(row().key("plugin-slot/call-actions").gap(6.0).child(inner))
}

pub(crate) fn voice_panel(w: &Window) -> Option<El> {
    let inner = render_slot(w, Slot::VoicePanel, true)?;
    Some(row().key("plugin-slot/voice-panel").gap(6.0).child(inner))
}

pub(crate) fn profile_badges(w: &Window, user_id: &str) -> Option<El> {
    render_slot_for(w, Slot::ProfileBadges, user_id, true)
}

pub(crate) fn profile_section(w: &Window, user_id: &str) -> Option<El> {
    render_slot_for(w, Slot::ProfileSection, user_id, false)
}

pub(crate) fn message(w: &Window, message_id: &str) -> Option<El> {
    render_slot_for(w, Slot::Message, message_id, false)
}

pub(crate) fn sidebar_banner(w: &Window) -> Option<El> {
    render_slot(w, Slot::SidebarBanner, false)
}

pub(crate) fn account_identity(w: &Window) -> Option<El> {
    render_slot(w, Slot::AccountIdentity, true)
}

pub(crate) fn settings_page(w: &Window, plugin_id: &str) -> Option<El> {
    let slots = w.client.state().plugin_slots.as_deref()?;
    let drawn = slots.drawn_by(plugin_id, Slot::SettingsPage)?;
    Some(tree::render(w, plugin_id, Slot::SettingsPage, &drawn.tree))
}

pub(crate) fn has_dialog(w: &Window) -> bool {
    w.client
        .state()
        .plugin_slots
        .as_deref()
        .is_some_and(|s| s.any(Slot::Dialog))
}

pub(crate) fn dismiss_dialog(w: &mut Window) -> bool {
    let info = w.client.state().plugin_slots.as_deref().and_then(|slots| {
        let drawn = slots.drawn(Slot::Dialog).next()?;
        let plugin = slots.names().get(drawn.plugin)?.id.clone();
        Some((plugin, drawn.tree.subject.clone()))
    });
    let Some((plugin, toast)) = info else {
        return false;
    };
    w.dispatch(Action::PluginInput(Input::Dismissed {
        plugin,
        slot: Slot::Dialog,
        toast,
    }));
    true
}

pub(crate) fn dialog(w: &Window) -> Option<El> {
    let slots = w.client.state().plugin_slots.as_deref()?;
    let drawn = slots.drawn(Slot::Dialog).next()?;
    let plugin_name = slots.names().get(drawn.plugin)?;
    let plugin_id = plugin_name.id.clone();
    let title = plugin_name.name.as_str();
    let subject = drawn.tree.subject.clone();
    let look = &w.look;
    let body = col()
        .w_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(text(title).font(type_::TITLE).color(look.text).grow(1.0))
                .child(small_button(
                    look,
                    "plugin-dialog/close",
                    tr("Close"),
                    Kind::Plain,
                    move |w| {
                        w.dispatch(Action::PluginInput(Input::Dismissed {
                            plugin: plugin_id.clone(),
                            slot: Slot::Dialog,
                            toast: subject.clone(),
                        }));
                    },
                )),
        )
        .child(tree::render(w, &plugin_name.id, Slot::Dialog, &drawn.tree));

    Some(
        col()
            .key("plugin-dialog")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(look.rail.alpha(0.75))
            .center()
            .child(
                col()
                    .w(460.0)
                    .padding(20.0)
                    .gap(12.0)
                    .radius(12.0)
                    .fill(look.raised)
                    .border(1.0, look.line)
                    .child(body),
            ),
    )
}
