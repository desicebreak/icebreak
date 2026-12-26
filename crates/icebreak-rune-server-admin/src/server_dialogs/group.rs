//! Discord's Edit Group: the group's icon, which a click changes, with
//! Remove Icon under it while it has one, the name's field, empty with the
//! members' names suggested for a group without a name of its own, then
//! Cancel and Save, which waits for a change. Closing it with changes
//! unsaved asks first, over it, in Discord's words.

use crate::area::servers::WindowAreaServers;
use icebreak_app_state::{Action, GroupEdit, PlaceAction};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{Align, El, SurfaceFit, col, el, text_input};

use super::{NARROW, frame};
use icebreak_rune_kit::{
    form,
    look::type_,
    pictures::image_fit,
    pump::DialogIcon,
    widgets::{Kind, button, initials, small_button, typed_first},
    window::Window,
};

/// The icon's size, and the pencil on it.
const ICON: f32 = 120.0;
const PENCIL: f32 = 32.0;
/// The question before discarding the changes.
const DISCARD: f32 = 400.0;

pub fn group_edit_modal(w: &Window, edit: &GroupEdit) -> El {
    let look = &w.look;
    let room = w
        .client
        .state()
        .rooms
        .iter()
        .find(|room| room.id == edit.room);
    let busy = edit.saving || edit.reading_icon;
    let name = room.map_or("", |room| room.name.as_str());
    let placeholder = || initials(look, name, ICON);
    let picture = match &edit.icon {
        Some(Some(picked)) => image_fit(&picked.preview, SurfaceFit::Fill)
            .map(|picture| picture.size(ICON, ICON).radius(ICON / 2.0))
            .unwrap_or_else(placeholder),
        Some(None) => placeholder(),
        None => room
            .and_then(|room| w.icon(room.avatar.as_deref(), ICON, ICON / 2.0))
            .unwrap_or_else(placeholder),
    };
    let pencil = el()
        .size(PENCIL, PENCIL)
        .absolute(ICON - PENCIL, 0.0)
        .radius(PENCIL / 2.0)
        .fill(look.hover)
        .center()
        .child(rune::icon(&icons::PENCIL, 16.0).color(look.secondary));
    let mut icon = el()
        .key("group-edit/icon")
        .role("button")
        .label(tr("Edit Group Icon"))
        .focusable(!busy)
        .size(ICON, ICON)
        .child(picture)
        .child(pencil);
    if !busy {
        icon = icon.on_press(|w: &mut Window| w.pick_dialog_icon(DialogIcon::Group));
    }
    let shows_icon = match &edit.icon {
        Some(icon) => icon.is_some(),
        None => edit.has_icon,
    };
    let mut icon_section = col().w_full().gap(12.0).items_center().child(icon);
    if shows_icon {
        icon_section = icon_section.child(small_button(
            look,
            "group-edit/remove-icon",
            tr("Remove Icon"),
            Kind::Danger,
            move |w| {
                if !busy {
                    w.dispatch(Action::Place(PlaceAction::GroupEditIcon(None)));
                }
            },
        ));
    }
    let changed = edit.changed();
    let mut body = vec![
        icon_section,
        typed_first(
            w,
            text_input(&w.areas.servers.group_name, type_::ROW)
                .key("group-edit/name")
                .label(tr("Edit Group"))
                .placeholder(edit.placeholder.as_str(), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(40.0)
                .px(12.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.areas.servers.group_name)
                .on_submit(|w: &mut Window, _| save(w)),
        ),
    ];
    if edit.reading_icon {
        body.push(form::note(look, tr("Reading picture...")));
    } else if edit.saving {
        body.push(form::note(look, tr("Saving...")));
    }
    if let Some(error) = &edit.error {
        body.push(form::error(look, error));
    }
    let buttons = vec![
        button(
            look,
            "group-edit/cancel",
            tr("Cancel"),
            Kind::Plain,
            (!edit.saving)
                .then_some(|w: &mut Window| w.dispatch(Action::Place(PlaceAction::CloseGroupEdit))),
        ),
        button(
            look,
            "group-edit/save",
            tr("Save"),
            Kind::Primary,
            (changed && !busy).then_some(save),
        ),
    ];
    let dialog = frame(
        w,
        "group-edit/",
        NARROW,
        tr("Edit Group"),
        |w| w.dispatch(Action::Place(PlaceAction::CloseGroupEdit)),
        body,
        buttons,
    );
    if !edit.discarding {
        return dialog;
    }
    let ask = frame(
        w,
        "group-discard/",
        DISCARD,
        tr("Discard unsaved changes?"),
        |w| w.dispatch(Action::Place(PlaceAction::KeepEditingGroup)),
        vec![form::note(
            look,
            tr("You have unsaved changes. Are you sure you want to discard them?"),
        )],
        vec![
            button(
                look,
                "group-discard/keep",
                tr("Keep Editing"),
                Kind::Plain,
                Some(|w| w.dispatch(Action::Place(PlaceAction::KeepEditingGroup))),
            ),
            button(
                look,
                "group-discard/discard",
                tr("Discard"),
                Kind::Danger,
                Some(|w| w.dispatch(Action::Place(PlaceAction::DiscardGroupEdit))),
            ),
        ],
    );
    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(dialog)
        .child(ask)
}

/// Saves the name and icon, once something changed.
fn save(w: &mut Window) {
    w.sync_group_edit();
    let ready = w
        .client
        .state()
        .group_edit
        .as_ref()
        .is_some_and(|edit| edit.changed() && !edit.saving && !edit.reading_icon);
    if ready {
        w.dispatch(Action::Place(PlaceAction::SaveGroupEdit));
    }
}
