//! How a message's menu draws: its rows at the pointer, or on a phone in a
//! sheet from the bottom, as Discord's app has them.

use icebreak_app_state::{Action, OverlayAction};
use icebreak_rune_kit::{
    look::type_,
    mobile,
    widgets::{menu_panel, menu_width},
    window::Window,
};
use rune::{Align, El, Side, Tx, col, el, row, text};

use super::{Act, Menu, Row, apps, rows, run, saved};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;

/// How wide the menu is at least.
const WIDTH: f32 = 222.0;

pub fn view(w: &Window, menu: &Menu) -> El {
    let look = &w.look;
    let Some(message) = w.client.state().message(&menu.item) else {
        return el();
    };
    let mut rows = rows(w, message);
    if menu.part {
        rows.retain(|entry| folds(entry.act) && unfolded(menu, entry.act));
    }
    let quick = crate::message_quick::view(w, &menu.item, &menu.quick);
    // On a phone the quick reactions end in a button for the others.
    if w.compact() && quick.is_some() {
        rows.retain(|entry| entry.act != Act::AddReaction);
    }
    let width = menu_width(
        WIDTH,
        rows.iter().map(|entry| {
            (
                entry.label.as_ref(),
                28.0 + if folds(entry.act) { 24.0 } else { 0.0 },
            )
        }),
    );
    let mut list = col().w_full().children(quick);
    for (index, entry) in rows.into_iter().enumerate() {
        if index > 0 && entry.separated {
            list = list.child(el().w_full().h(1.0).my(8.0).fill(look.line));
        }
        let act = entry.act;
        list = list.child(line(w, menu, entry));
        if act == Act::Apps && menu.apps {
            list = list.child(app_rows(w, &menu.item));
        }
        if act == Act::Remind && menu.remind {
            list = list.child(saved::reminder_rows(w, &menu.item));
        }
    }
    if w.compact() {
        let list = list.key("message-menu").padding(8.0);
        return mobile::bottom_sheet(w, "message-menu/sheet", list, |w| {
            w.areas.messages.menu = None;
        });
    }
    // Where it was opened, sliding up as far as it takes to show whole.
    let list = menu_panel(look, "message-menu", width, list);
    let at = menu.at;
    icebreak_rune_kit::motion::layer(
        el().w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key("message-menu/backdrop")
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .on_press(|w: &mut Window| w.areas.messages.menu = None)
                    .on_secondary_press(|w: &mut Window, _, _| w.areas.messages.menu = None),
            )
            .child(list.anchored_rect_fit([at.0, at.1, 1.0, 1.0], Side::Right, Align::Start, 0.0)),
    )
}

/// Whether what the row folds is open.
fn unfolded(menu: &Menu, act: Act) -> bool {
    act == Act::Apps && menu.apps || act == Act::Remind && menu.remind
}

/// Whether the row ends in a chevron: it opens a picker, or folds rows open.
fn folds(act: Act) -> bool {
    matches!(act, Act::AddReaction | Act::Apps | Act::Remind)
}

fn line(w: &Window, menu: &Menu, entry: Row) -> El {
    let look = &w.look;
    let Row {
        act,
        label,
        plugin,
        danger,
        ..
    } = entry;
    let item = menu.item.clone();
    let ink = if danger { look.danger } else { look.text };
    let font = if w.compact() {
        type_::MENU
    } else {
        type_::CONTEXT
    };
    let mut line =
        row()
            .key(format!("message-menu/{}", entry.key))
            .role("menuitem")
            .label(label.as_ref())
            .focusable(true)
            .w_full()
            .min_h(w.tap(36.0))
            .px(8.0)
            .items_center()
            .radius(8.0)
            .hover(if danger {
                look.danger.alpha(0.15)
            } else {
                look.active
            })
            .gap(8.0)
            .children(entry.icon.map(|icon| {
                let ink = if danger { ink } else { look.secondary };
                rune::icon(icon, 20.0).color(ink)
            }))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(text(label.as_ref()).font(font).color(ink).truncate())
                    .children(entry.subtitle.map(|credit| {
                        text(credit).font(type_::SMALL).color(look.muted).truncate()
                    })),
            );
    if folds(act) {
        let open = unfolded(menu, act);
        line = line.child(icebreak_rune_kit::motion::chevron(
            open,
            16.0,
            look.secondary,
        ));
    }
    line.on_press(move |w: &mut Window, tx: &mut Tx| {
        if act == Act::Plugin {
            w.areas.messages.menu = None;
            w.plugin_menu_row(&plugin);
        } else {
            run(w, tx, act, &item);
        }
    })
}

/// The apps' commands, under the Apps row.
fn app_rows(w: &Window, item: &str) -> El {
    let look = &w.look;
    let mut list = col().w_full().pl(28.0).gap(2.0);
    let Some(room) = w.client.state().selected.as_deref() else {
        return list;
    };
    for (command, name, app) in apps(w, room) {
        let target = item.to_owned();
        let key = command.clone();
        list = list.child(
            row()
                .key(format!("message-menu/app/{command}"))
                .role("menuitem")
                .label(&name)
                .focusable(true)
                .w_full()
                .h(w.tap(32.0))
                .px(8.0)
                .gap(8.0)
                .items_center()
                .radius(4.0)
                .hover(look.active)
                .child(text(name).font(type_::ROW).color(look.text).truncate())
                .child(text(app).font(type_::SMALL).color(look.muted).truncate())
                .on_press(move |w: &mut Window| {
                    w.areas.messages.menu = None;
                    w.dispatch(Action::Overlay(OverlayAction::RunAppCommand {
                        command: key.clone(),
                        target: Some(target.clone()),
                    }));
                }),
        );
    }
    list
}
