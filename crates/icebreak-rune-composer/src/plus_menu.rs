//! The menu over the composer's + button: Upload a File, Create Thread,
//! Create Poll, a voice message and what plugins add. Where a file is all it could offer,
//! the + opens the file dialog itself.

use icebreak_app_account::prelude::*;
use icebreak_app_expressions::prelude::*;
use icebreak_app_state::{Action, PickerAction, ThreadFrom};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces;
use icebreak_text::i18n::tr;
use rune::{Align, El, Icon, Side, Tx, col, el, row, text};

use icebreak_rune_kit::{
    icons,
    look::type_,
    mobile,
    uploads::Place,
    widgets::{menu_panel, menu_width},
    window::Window,
};
use icebreak_rune_plugins_ui::look::Surface;

/// How wide the menu is at least.
const WIDTH: f32 = 222.0;

/// What a phone's + holds for the desktop's buttons beside the field.
fn phone_rows(w: &Window) -> Vec<crate::chrome::phone::Row> {
    w.client
        .state()
        .selected_room()
        .filter(|_| w.phone_composer())
        .map(|room| crate::chrome::phone::rows(w, room))
        .unwrap_or_default()
}

/// Whether the + has anything to offer in the open room.
pub fn offers(w: &Window) -> bool {
    w.client.state().can_attach() || offers_more(w)
}

/// Whether it offers something beside a file.
fn offers_more(w: &Window) -> bool {
    let app = &w.client.app;
    !phone_rows(w).is_empty()
        || pictures(w) && app.state.can_attach()
        || app.can_start_threads()
        || app.can_create_polls()
        || app.can_record_voice_messages()
        || app
            .state
            .selected
            .as_deref()
            .is_some_and(|room| !w.plugin_surface_rows(Surface::Attach, room).is_empty())
}

/// Whether the system's photo picker and camera app are there.
fn pictures(w: &Window) -> bool {
    w.around.desktop().system_pictures()
}

/// The + was pressed.
pub fn press(w: &mut Window) {
    if offers_more(w) {
        w.composer_tools.tools_open = !w.composer_tools.tools_open;
    } else {
        w.attach_files(Place::Channel);
    }
}

/// The menu, over the composer's left end; on a phone a sheet from the
/// bottom.
pub fn view(w: &Window) -> El {
    let app = &w.client.app;
    let mut rows = Vec::new();
    if app.state.can_attach() {
        rows.push(entry(
            w,
            "composer/attach",
            tr("Upload a File"),
            None,
            Some(&icons::FILE),
            |w, _| w.attach_files(Place::Channel),
        ));
    }
    if app.state.can_attach() && pictures(w) {
        rows.push(entry(
            w,
            "composer/photos",
            tr("Photos"),
            None,
            Some(&icons::IMAGE),
            |w, _| w.pick_photos(Place::Channel),
        ));
        rows.push(entry(
            w,
            "composer/take-photo",
            tr("Take Photo"),
            None,
            Some(&icons::CAMERA),
            |w, _| w.take_photo(Place::Channel),
        ));
    }
    if app.can_start_threads() {
        rows.push(entry(
            w,
            "composer/create-thread",
            tr("Create Thread"),
            None,
            Some(&icons::THREAD),
            |w, tx| {
                w.dispatch(Action::Picker(PickerAction::NewThread {
                    message: None,
                    from: ThreadFrom::PlusButton,
                }));
                tx.focus_when_shown("new-thread/name", false);
            },
        ));
    }
    if app.can_create_polls() {
        rows.push(entry(
            w,
            "composer/create-poll",
            tr("Create Poll"),
            None,
            Some(&icons::CHART_BAR),
            |w, _| w.dispatch(Action::OpenPollDraft),
        ));
    }
    if app.can_record_voice_messages() {
        rows.push(entry(
            w,
            "composer/record",
            tr("Record Voice Message"),
            None,
            Some(&icons::MIC),
            |w, _| w.dispatch(Action::StartVoiceRecording),
        ));
    }
    for row in phone_rows(w) {
        rows.push(entry(
            w,
            row.key,
            row.label,
            None,
            Some(row.icon),
            move |w, _| (row.press)(w),
        ));
    }
    // What plugins add, each named with its plugin.
    if let Some(room) = app.state.selected.as_deref() {
        let added = w.plugin_surface_rows(Surface::Attach, room);
        for (at, added) in added.into_iter().enumerate() {
            let key = added.key;
            rows.push(entry(
                w,
                &format!("composer/plugin/{at}"),
                &added.label,
                added.subtitle,
                added.icon,
                move |w, _| w.plugin_menu_row(&key),
            ));
        }
    }
    let width = menu_width(WIDTH, rows.iter().map(|(label, _)| (label.as_str(), 28.0)));
    let list = col()
        .w_full()
        .children(rows.into_iter().map(|(_, row)| row));
    if w.compact() {
        let list = list.key("composer/tools-menu").padding(8.0);
        return mobile::bottom_sheet(w, "composer/tools-sheet", list, |w| {
            w.composer_tools.tools_open = false;
        });
    }
    let at = w.picker.composer_bounds.unwrap_or_default();
    icebreak_rune_kit::motion::layer(
        el().w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key("composer/tools-backdrop")
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .on_press(|w: &mut Window| w.composer_tools.tools_open = false),
            )
            .child(
                icebreak_rune_kit::motion::popover(
                    menu_panel(&w.look, "composer/tools-menu", width, list),
                    Side::Top,
                    Align::Start,
                )
                .anchored_rect_fit(at, Side::Top, Align::Start, 8.0),
            ),
    )
}

/// A row of the menu, after its label.
fn entry(
    w: &Window,
    key: &str,
    label: &str,
    credit: Option<String>,
    icon: Option<&'static Icon>,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> (String, El) {
    let look = &w.look;
    let line = row()
        .key(key)
        .role("menuitem")
        .label(label)
        .focusable(true)
        .w_full()
        .min_h(w.tap(36.0))
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .hover(look.hover)
        .children(icon.map(|icon| icons::draw(icon, 20.0, look.text)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(label.to_owned())
                        .font(type_::MENU)
                        .color(look.text)
                        .truncate(),
                )
                .children(
                    credit
                        .map(|credit| text(credit).font(type_::SMALL).color(look.muted).truncate()),
                ),
        )
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            w.composer_tools.tools_open = false;
            press(w, tx);
        });
    (label.to_owned(), line)
}
