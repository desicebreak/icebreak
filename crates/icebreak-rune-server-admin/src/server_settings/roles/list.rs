//! The role list: Default Permissions (@everyone), the search with Create
//! Role, and the roles in their order, each with its badge, who holds it,
//! Edit (View while it's locked) and a More menu under the row. A role is
//! dragged to another's place, or moved from More.

use icebreak_app_state::{
    Action, RoleInput, RoleLock, RoleRules, RolesPage, SettingsAction, SettingsPage,
};
use icebreak_protocol::chat::{RoleDetail, RoleManager};
use icebreak_rune_kit::{icons, ui::server_settings::RoleDrag};
use icebreak_text::i18n::{fill, tr};
use rune::{DragPayload, El, GrowthSpec, PayloadHover, PointerEvent, Tx, col, el, row, text};

use super::lock_text;
use icebreak_rune_kit::{
    form,
    look::{Look, rgb, type_},
    widgets::{Kind, small_button},
    window::Window,
};

/// A role's row, without its More menu.
const ROW: f32 = 48.0;

/// The role a row drags, by id.
#[derive(Clone)]
struct Dragged(String);

fn act(input: RoleInput) -> Action {
    Action::Settings(SettingsAction::Roles(input))
}

fn page(w: &Window) -> Option<&RolesPage> {
    match &w.client.state().server_settings.as_ref()?.page {
        Some(SettingsPage::Roles(page)) => Some(page),
        _ => None,
    }
}

/// The list, `beside` the open role or alone on the page.
pub(super) fn list(w: &Window, page: &RolesPage, rules: RoleRules, beside: bool) -> El {
    let look = &w.look;
    let listed: Vec<String> = page.listed().iter().map(|role| role.id.clone()).collect();
    let mut body = col().w_full().gap(14.0).child(form::note(
        look,
        tr("Use roles to group your server members and assign permissions."),
    ));
    if let Some(everyone) = page.everyone() {
        let open = page
            .open
            .as_ref()
            .is_some_and(|draft| draft.id == everyone.id);
        body = body.child(everyone_card(look, everyone, beside && open));
    }
    body = body
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(
                    el().grow(1.0).w(0.0).child(form::field(
                        look,
                        &w.server_settings_ui.role_search.edit,
                        "server-settings/roles/search",
                        tr("Search Roles"),
                        tr("Search Roles"),
                        |w| &mut w.server_settings_ui.role_search.edit,
                    )),
                )
                .child(small_button(
                    look,
                    "server-settings/roles/create",
                    tr("Create Role"),
                    Kind::Primary,
                    |w| w.dispatch(act(RoleInput::Create)),
                )),
        )
        .child(form::note(
            look,
            tr(
                "Members use the color of the highest role they have on this list. Drag roles to reorder them.",
            ),
        ))
        .child(
            row()
                .w_full()
                .px(10.0)
                .pb(8.0)
                .gap(10.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], look.line)
                .child(el().grow(1.0).min_w(0.0).child(form::heading(
                    look,
                    &fill(tr("Roles – {}"), &[&listed.len()]),
                )))
                .child(
                    text(tr("Members"))
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .w(COUNT_WIDTH)
                        .truncate(),
                )
                .child(el().w(actions_width(beside))),
        );
    if listed.is_empty() {
        return body.child(form::note(look, tr("No roles")));
    }
    let keys = listed.clone();
    body.child(
        col()
            .key("server-settings/roles/rows")
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                listed.len(),
                ROW,
                move |_: &Window, at| format!("server-settings/role-place/{}", keys[at]).into(),
                move |w: &Window, at| {
                    self::page(w)
                        .and_then(|page| {
                            Some(item(w, page, page.role(&listed[at])?, &rules, beside))
                        })
                        .unwrap_or_else(el)
                },
            ),
    )
}

/// A role's row, with its More menu while it's open.
fn item(w: &Window, page: &RolesPage, role: &RoleDetail, rules: &RoleRules, beside: bool) -> El {
    let locked = rules.lock(&role.id, role.position);
    let can_edit = locked.is_none();
    let place = page.order.iter().position(|id| *id == role.id);
    // A search leaves out the places between.
    let movable = can_edit && page.search.is_empty();
    let free = |at: usize| {
        page.order
            .get(at)
            .and_then(|id| page.role(id))
            .is_some_and(|other| rules.lock(&other.id, other.position).is_none())
    };
    let up = place
        .filter(|_| movable)
        .and_then(|at| at.checked_sub(1))
        .filter(|&at| free(at));
    let down = place
        .filter(|_| movable)
        .map(|at| at + 1)
        .filter(|&at| free(at));
    let open = w.server_settings_ui.role_more.as_deref() == Some(role.id.as_str());
    let line = role_row(
        w,
        page,
        role,
        (locked, can_edit && role.managed.is_none()),
        beside,
    );
    let line = if movable {
        draggable(w, page, role, place.unwrap_or_default(), line)
    } else {
        line
    };
    col()
        .w_full()
        .child(line)
        .children(open.then(|| role_menu(&w.look, role, up, down)))
}

/// `line` as something to drag, and while another role is dragged, a place
/// to drop it, with a line where it would land.
fn draggable(w: &Window, page: &RolesPage, role: &RoleDetail, place: usize, line: El) -> El {
    let Some(drag) = &w.server_settings_ui.role_drag else {
        return line
            .drag_payload(Dragged(role.id.clone()))
            .on_payload_drag_start(|w: &mut Window, payload: &DragPayload, _: &mut Tx| {
                if let Some(Dragged(role)) = payload.downcast_ref::<Dragged>() {
                    w.server_settings_ui.role_more = None;
                    w.server_settings_ui.role_drag = Some(RoleDrag {
                        role: role.clone(),
                        over: None,
                    });
                }
            })
            .on_payload_drag_end(|w: &mut Window, _: rune::PayloadDragOutcome, _: &mut Tx| {
                w.server_settings_ui.role_drag = None;
            });
    };
    if drag.role == role.id {
        return line;
    }
    let from = page.order.iter().position(|id| *id == drag.role);
    let mut line = line;
    if drag.over.as_ref() == Some(&role.id) {
        // Dragged up, it lands above the row; dragged down, below it.
        let y = if from.is_some_and(|from| place < from) {
            0.0
        } else {
            ROW - 3.0
        };
        line = line.child(
            el().absolute(0.0, y)
                .w_full()
                .h(3.0)
                .radius(1.5)
                .fill(w.look.accent),
        );
    }
    let over = role.id.clone();
    line.child(
        el().key(format!("server-settings/role/{}/drop", role.id))
            .absolute(0.0, 0.0)
            .w_full()
            .h(ROW)
            .accepts_payload(|_: &Window, payload: &DragPayload| payload.is::<Dragged>())
            .on_payload_hover(move |w: &mut Window, hover: &PayloadHover, _: &mut Tx| {
                let Some(drag) = w.server_settings_ui.role_drag.as_mut() else {
                    return;
                };
                if hover.over() {
                    drag.over = Some(over.clone());
                } else if drag.over.as_ref() == Some(&over) {
                    drag.over = None;
                }
            })
            .on_payload_drop(
                move |w: &mut Window, payload: &DragPayload, _: PointerEvent, _: &mut Tx| {
                    if let Some(Dragged(role)) = payload.downcast_ref::<Dragged>() {
                        w.dispatch(act(RoleInput::Move {
                            role: role.clone(),
                            to: place,
                        }));
                    }
                },
            ),
    )
}

/// The width of a role's member count.
const COUNT_WIDTH: f32 = 56.0;

/// The room a role's buttons have at its row's end, which the headings leave
/// free.
fn actions_width(beside: bool) -> f32 {
    if beside { 30.0 } else { 68.0 }
}

/// @everyone's card, which opens its permissions.
fn everyone_card(look: &Look, everyone: &RoleDetail, open: bool) -> El {
    let id = everyone.id.clone();
    row()
        .key(format!("server-settings/role/{}", everyone.id))
        .role("button")
        .label(tr("Default Permissions"))
        .focusable(true)
        .w_full()
        .padding(14.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(if open { look.active } else { look.raised })
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.server_settings_ui.role_more = None;
            w.dispatch(act(RoleInput::Open(Some(id.clone()))));
        })
        .child(icons::draw(&icons::USERS, 20.0, look.secondary))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(tr("Default Permissions"))
                        .font(type_::NAME)
                        .color(look.text),
                )
                .child(
                    text(fill(
                        tr("{} • applies to all server members"),
                        &[&everyone.name],
                    ))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
                ),
        )
        .child(icons::draw(&icons::CHEVRON_RIGHT, 18.0, look.secondary))
}

/// A role's mark: its icon, its emoji, or its colour's dot.
fn mark(w: &Window, look: &Look, role: &RoleDetail) -> El {
    let badge = if let Some(url) = role.icon.as_deref()
        && let Some(pic) = w.icon(Some(url), 20.0, 4.0)
    {
        pic
    } else if let Some(emoji) = &role.unicode_emoji {
        text(emoji.clone()).font(type_::ROW).color(look.text)
    } else {
        let ink = if role.color == 0 {
            look.muted
        } else {
            rgb(role.color)
        };
        icons::draw(&icons::SHIELD, 20.0, ink)
    };
    row().size(22.0, 22.0).center().child(badge)
}

fn role_row(
    w: &Window,
    page: &RolesPage,
    role: &RoleDetail,
    (locked, can_copy): (Option<RoleLock>, bool),
    beside: bool,
) -> El {
    let look = &w.look;
    let mut name = row().grow(1.0).min_w(0.0).gap(8.0).items_center().child(
        text(role.name.clone())
            .font(type_::NAME)
            .color(look.text)
            .min_w(0.0)
            .truncate(),
    );
    if locked.is_some() {
        name = name.child(icons::draw(&icons::LOCK, 14.0, look.muted).help(lock_text(locked)));
    }
    let badge = match role.managed {
        Some(RoleManager::Bot) => Some(tr("BOT")),
        Some(RoleManager::Booster) => Some(tr("BOOSTER")),
        Some(RoleManager::Integration) => Some(tr("INTEGRATION")),
        None => None,
    };
    if let Some(badge) = badge {
        name = name.child(
            el().px(4.0)
                .h(16.0)
                .radius(3.0)
                .fill(look.accent)
                .center()
                .child(text(badge).font(type_::SMALL).color(look.on_accent)),
        );
    }
    let opens = |id: String| {
        move |w: &mut Window| {
            w.server_settings_ui.role_more = None;
            w.dispatch(act(RoleInput::Open(Some(id.clone()))));
        }
    };
    let open = beside && page.open.as_ref().is_some_and(|draft| draft.id == role.id);
    let mut line = row()
        .key(format!("server-settings/role/{}", role.id))
        .role("button")
        .label(role.name.as_str())
        .focusable(true)
        .w_full()
        .h(ROW)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], look.line)
        .hover(look.hover)
        .on_press(opens(role.id.clone()))
        .child(mark(w, look, role))
        .child(name)
        .child(
            row()
                .w(COUNT_WIDTH)
                .gap(5.0)
                .items_center()
                .child(
                    text(role.members.to_string())
                        .font(type_::ROW)
                        .color(look.secondary),
                )
                .child(icons::draw(&icons::USER, 14.0, look.muted)),
        );
    if open {
        line = line.fill(look.active);
    }
    let edit = (!beside).then(|| {
        let (icon, label) = if locked.is_none() {
            (&icons::PENCIL, tr("Edit"))
        } else {
            (&icons::EYE, tr("View"))
        };
        icons::icon_button(
            look,
            format!("server-settings/role/{}/edit", role.id),
            icon,
            label,
            Kind::Plain,
            opens(role.id.clone()),
        )
    });
    let more = can_copy.then(|| {
        let id = role.id.clone();
        icons::icon_button(
            look,
            format!("server-settings/role/{}/more", role.id),
            &icons::ELLIPSIS,
            tr("More"),
            Kind::Plain,
            move |w| {
                let more = &mut w.server_settings_ui.role_more;
                *more = (more.as_deref() != Some(id.as_str())).then(|| id.clone());
            },
        )
    });
    line.child(
        row()
            .w(actions_width(beside))
            .gap(8.0)
            .items_center()
            .justify_end()
            .children(edit)
            .children(more),
    )
}

/// A role's More menu, open under its row: Move Up, Move Down,
/// Duplicate Role and Delete.
fn role_menu(look: &Look, role: &RoleDetail, up: Option<usize>, down: Option<usize>) -> El {
    let mut menu = row().w_full().gap(6.0).flex_wrap().px(10.0).py(6.0);
    let button = |key: &str, label: &str, kind: Kind, input: RoleInput| {
        small_button(
            look,
            format!("server-settings/role/{}/{key}", role.id),
            label,
            kind,
            move |w| {
                w.server_settings_ui.role_more = None;
                w.dispatch(act(input.clone()));
            },
        )
    };
    for (label, key, to) in [(tr("Move Up"), "up", up), (tr("Move Down"), "down", down)] {
        if let Some(to) = to {
            let role = role.id.clone();
            menu = menu.child(button(
                key,
                label,
                Kind::Plain,
                RoleInput::Move { role, to },
            ));
        }
    }
    menu.child(button(
        "duplicate",
        tr("Duplicate Role"),
        Kind::Plain,
        RoleInput::Duplicate(role.id.clone()),
    ))
    .child(button(
        "delete",
        tr("Delete"),
        Kind::Danger,
        RoleInput::Delete(role.id.clone()),
    ))
}
