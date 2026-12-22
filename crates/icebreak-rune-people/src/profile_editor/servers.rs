//! Settings' Profiles tabs, and the server the Per-server tab edits.

use icebreak_app_state::{Action, PlaceAction, ProfileEditor};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, row, text};

use super::{Tab, page_editor, unsaved};
use icebreak_rune_kit::{form, look::type_, window::Window};

pub(super) fn tab_head(w: &Window, label: &str, tab: Tab, shown: Tab) -> El {
    let look = &w.look;
    let key = if tab == Tab::Main { "main" } else { "servers" };
    let on = tab == shown;
    col()
        .key(format!("profiles/tab/{key}"))
        .role("button")
        .label(label)
        .focusable(true)
        .gap(4.0)
        .on_press(move |w: &mut Window| choose_tab(w, tab))
        .child(
            text(label.to_owned())
                .font(if on { type_::NAME } else { type_::ROW })
                .color(if on { look.text } else { look.muted }),
        )
        .child(rune::el().w_full().h(2.0).fill(if on {
            look.accent
        } else {
            look.rail.alpha(0.0)
        }))
}

pub(super) fn choose_tab(w: &mut Window, tab: Tab) {
    if unsaved(w) {
        return;
    }
    w.areas.profile.editor.choosing = false;
    w.areas.profile.editor.tab = tab;
    let main = page_editor(w).map(ProfileEditor::main);
    match tab {
        Tab::Main if main != Some(true) => {
            w.dispatch(Action::Place(PlaceAction::EditProfileInSettings));
        }
        Tab::Servers if main == Some(true) => {
            w.dispatch(Action::Place(PlaceAction::CloseProfileEditor));
        }
        _ => {}
    }
}

/// The tab to show: the open editor's, else the one chosen.
pub(super) fn shown(w: &Window) -> Tab {
    match page_editor(w) {
        Some(core) if core.main() => Tab::Main,
        Some(_) => Tab::Servers,
        None => w.areas.profile.editor.tab,
    }
}

/// The servers to choose from on the Per-server Profiles tab.
pub(super) fn server_choice(w: &Window) -> El {
    let look = &w.look;
    let servers: Vec<_> = w
        .client
        .state()
        .servers
        .iter()
        .filter(|server| server.discord)
        .collect();
    let chosen = page_editor(w).and_then(|core| core.server.as_deref());
    let current = servers
        .iter()
        .find(|server| Some(server.id.as_str()) == chosen)
        .map(|server| server.name.as_str());
    let open = w.areas.profile.editor.choosing;
    let mut dropdown = col().w_full().gap(4.0).child(
        row()
            .key("profiles/server")
            .role("button")
            .label(tr("Choose a server"))
            .focusable(true)
            .w_full()
            .h(40.0)
            .px(12.0)
            .items_center()
            .radius(6.0)
            .fill(look.field)
            .hover(look.hover)
            .on_press(|w: &mut Window| {
                let ui = &mut w.areas.profile.editor;
                ui.choosing = !ui.choosing;
            })
            .child(
                text(current.unwrap_or(tr("Choose a server")).to_owned())
                    .font(type_::ROW)
                    .color(if current.is_some() {
                        look.text
                    } else {
                        look.muted
                    })
                    .grow(1.0)
                    .truncate(),
            )
            .child(
                rune::icon(
                    if open {
                        &icons::CHEVRON_DOWN
                    } else {
                        &icons::CHEVRON_RIGHT
                    },
                    16.0,
                )
                .color(look.muted),
            ),
    );
    if open {
        let mut list = col()
            .key("profiles/server-list")
            .w_full()
            .max_h(260.0)
            .padding(6.0)
            .gap(2.0)
            .radius(8.0)
            .fill(look.sidebar)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            });
        for server in servers {
            let id = server.id.clone();
            list = list.child(
                row()
                    .key(format!("profiles/server/{}", server.id))
                    .role("button")
                    .label(&server.name)
                    .focusable(true)
                    .w_full()
                    .h(34.0)
                    .px(10.0)
                    .items_center()
                    .radius(4.0)
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| {
                        if unsaved(w) {
                            return;
                        }
                        w.areas.profile.editor.choosing = false;
                        w.dispatch(Action::Place(PlaceAction::EditServerProfile(id.clone())));
                    })
                    .child(
                        text(&server.name)
                            .font(type_::ROW)
                            .color(look.text)
                            .truncate(),
                    ),
            );
        }
        dropdown = dropdown.child(list);
    }
    col()
        .w_full()
        .max_w(360.0)
        .gap(8.0)
        .child(form::heading(look, tr("Server")))
        .child(dropdown)
}
