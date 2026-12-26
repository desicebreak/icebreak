//! Discord's Folder Settings: a rail folder's name, its servers' names
//! suggested while it has none, and its colour, then Cancel and Done.

use icebreak_app_state::{Action, FolderDialog, PlaceAction, ROLE_COLORS};
use icebreak_rune_kit::{
    form,
    look::type_,
    rail::FOLDER_COLOR,
    widgets::{Kind, button, swatches, typed_first},
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{Align, El, text_input};

use super::{NARROW, frame};

pub fn folder_modal(w: &Window, dialog: &FolderDialog) -> El {
    let look = &w.look;
    let ui = &w.areas.servers;
    let name = typed_first(
        w,
        text_input(&ui.folder_name, type_::ROW)
            .key("folder/name")
            .label(tr("Folder Name"))
            .placeholder(dialog.placeholder.as_str(), look.faint)
            .align_y(Align::Center)
            .color(look.text)
            .w_full()
            .h(40.0)
            .px(12.0)
            .radius(6.0)
            .fill(look.field)
            .on_edit(|w: &mut Window| &mut w.areas.servers.folder_name)
            .on_submit(|w: &mut Window, _| save(w)),
    );
    let colors = swatches(
        "folder/color",
        FOLDER_COLOR,
        &ROLE_COLORS,
        ui.folder_color.unwrap_or(FOLDER_COLOR),
        Some(|w: &mut Window, color| {
            w.areas.servers.folder_color = (color != FOLDER_COLOR).then_some(color);
        }),
    );
    let body = vec![
        form::group([form::heading(look, tr("FOLDER NAME")), name]),
        form::group([form::heading(look, tr("FOLDER COLOR")), colors]),
    ];
    let buttons = vec![
        button(
            look,
            "folder/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(close),
        ),
        button(look, "folder/save", tr("Done"), Kind::Primary, Some(save)),
    ];
    frame(
        w,
        "folder/",
        NARROW,
        tr("Folder Settings"),
        close,
        body,
        buttons,
    )
}

fn close(w: &mut Window) {
    w.dispatch(Action::Place(PlaceAction::CloseFolderSettings));
}

fn save(w: &mut Window) {
    let ui = &w.areas.servers;
    let (name, color) = (ui.folder_name.text.clone(), ui.folder_color);
    w.dispatch(Action::Place(PlaceAction::SaveFolder { name, color }));
}
