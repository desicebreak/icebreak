//! The Server Tag picker on the card: the tag worn, and the servers whose
//! tags can be.

use icebreak_app_state::{Action, ProfileEditor};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, row, text};

use super::{EditorUi, Pop};
use crate::members::tag_chip;
use icebreak_rune_kit::{form as kit_form, look::type_, window::Window};

/// The server tag worn, which opens the servers whose tags can be.
pub(super) fn tag_picker(w: &Window, core: &ProfileEditor, ui: &EditorUi) -> El {
    let look = &w.look;
    let state = w.client.state();
    let worn = match &core.chosen_tag {
        Some(Some(chosen)) => state
            .servers
            .iter()
            .find(|server| super::server_id(&server.id) == chosen)
            .and_then(|server| server.tag.as_ref()),
        Some(None) => None,
        None => core
            .profile
            .as_ref()
            .and_then(|profile| profile.fallback.tag.as_ref()),
    };
    let face = match worn {
        Some(tag) => tag_chip(w, tag),
        None => text(tr("Server Tag"))
            .font(type_::SMALL)
            .color(look.secondary),
    };
    let open = ui.pop == Some(Pop::Tag);
    let mut picker = col().gap(4.0).items_start().child(
        row()
            .key("profile-editor/tag")
            .role("button")
            .label(tr("Server Tag"))
            .focusable(true)
            .h(26.0)
            .px(10.0)
            .gap(6.0)
            .items_center()
            .radius(7.0)
            .fill(look.raised)
            .hover(look.hover)
            .on_press(|w: &mut Window| {
                let ui = &mut w.areas.profile.editor;
                ui.pop = (ui.pop != Some(Pop::Tag)).then_some(Pop::Tag);
            })
            .child(face)
            .child(rune::icon(&icons::CHEVRON_DOWN, 14.0).color(look.muted)),
    );
    if open {
        picker = picker.child(tag_list(w, core, ui));
    }
    picker
}

/// The servers whose tags can be worn, found by name or tag, under No
/// Server Tag.
fn tag_list(w: &Window, core: &ProfileEditor, ui: &EditorUi) -> El {
    let look = &w.look;
    let state = w.client.state();
    let chosen = core.chosen_tag.clone().flatten();
    let query = ui.tag_query.text.trim().to_lowercase();
    let entry = |key: String, label: String, on: bool, id: String| {
        row()
            .key(key)
            .role("button")
            .label(label.as_str())
            .focusable(true)
            .w_full()
            .h(32.0)
            .px(8.0)
            .items_center()
            .radius(4.0)
            .fill(if on { look.active } else { look.sidebar })
            .hover(look.hover)
            .on_press(move |w: &mut Window| {
                w.areas.profile.editor.pop = None;
                w.dispatch(Action::ChooseServerTag(id.clone()));
            })
            .child(text(label).font(type_::ROW).color(look.text).truncate())
    };
    let mut rows = col().w_full().gap(2.0).child(entry(
        "profile-editor/tag/none".into(),
        tr("No Server Tag").to_owned(),
        false,
        String::new(),
    ));
    for server in &state.servers {
        let Some(tag) = &server.tag else {
            continue;
        };
        if !query.is_empty()
            && !server.name.to_lowercase().contains(&query)
            && !tag.text.to_lowercase().contains(&query)
        {
            continue;
        }
        let id = super::server_id(&server.id);
        rows = rows.child(entry(
            format!("profile-editor/tag/{id}"),
            format!("{}  {}", server.name, tag.text),
            chosen.as_deref() == Some(id),
            id.to_owned(),
        ));
    }
    col()
        .key("profile-editor/tag-list")
        .w(270.0)
        .max_h(290.0)
        .padding(8.0)
        .gap(6.0)
        .radius(8.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(kit_form::field(
            look,
            &ui.tag_query,
            "profile-editor/tag-search",
            tr("Search"),
            tr("Search"),
            |w| &mut w.areas.profile.editor.tag_query,
        ))
        .child(
            col()
                .w_full()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(rows),
        )
}
