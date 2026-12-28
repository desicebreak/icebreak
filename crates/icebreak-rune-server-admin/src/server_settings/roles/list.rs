//! The role list: Default Permissions (@everyone), the search with Create
//! Role, and the roles in their order, each with its badge, who holds it,
//! Edit (View while it's locked) and a More menu under the row.

use icebreak_app_state::{Action, RoleInput, RoleLock, RoleRules, RolesPage, SettingsAction};
use icebreak_protocol::chat::{RoleDetail, RoleManager};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, el, row, text};

use super::lock_text;
use icebreak_rune_kit::{
    form,
    look::{Look, rgb, type_},
    widgets::{Kind, line, small_button},
    window::Window,
};

pub(super) fn list(w: &Window, page: &RolesPage, rules: &RoleRules) -> El {
    let look = &w.look;
    let listed = page.listed();
    let count = page.order.len();

    let mut body = col().w_full().gap(16.0).child(form::note(
        look,
        tr("Use roles to group your server members and assign permissions."),
    ));
    if let Some(everyone) = page.everyone() {
        body = body.child(everyone_card(look, everyone));
    }
    body = body
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(
                    el().grow(1.0).child(form::field(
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
                    |w| w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Create))),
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
                .gap(10.0)
                .items_center()
                .child(el().grow(1.0).min_w(0.0).child(form::heading(
                    look,
                    &fill(tr("Roles – {}"), &[&listed.len()]),
                )))
                .child(members_heading(w))
                .child(el().w(actions_width(w))),
        )
        .child(line(look));
    if listed.is_empty() {
        body = body.child(form::note(look, tr("No roles")));
    }

    for (idx, role) in listed.iter().enumerate() {
        let locked = rules.lock(&role.id, role.position);
        let can_edit = locked.is_none();
        let can_copy = can_edit && role.managed.is_none();
        let order_pos = page
            .order
            .iter()
            .position(|id| id == &role.id)
            .unwrap_or(idx);
        let movable = can_edit && page.search.is_empty();
        let can_up = movable
            && order_pos > 0
            && page
                .order
                .get(order_pos - 1)
                .and_then(|id| page.role(id))
                .is_some_and(|prev| rules.lock(&prev.id, prev.position).is_none());
        let can_down = movable && order_pos + 1 < count;
        let open = w.server_settings_ui.role_more.as_deref() == Some(role.id.as_str());
        let mut item = col()
            .w_full()
            .gap(2.0)
            .child(role_row(w, look, role, locked, can_copy, open));
        if open {
            item = item.child(role_menu(
                look,
                role,
                can_up.then_some(order_pos - 1),
                can_down.then_some(order_pos + 1),
            ));
        }
        body = body.child(item);
    }
    body
}

/// The width of a role's member count.
const COUNT_WIDTH: f32 = 72.0;

/// The room a role's buttons have at its row's end, which the headings leave
/// free.
fn actions_width(w: &Window) -> f32 {
    if w.compact() { 88.0 } else { 128.0 }
}

/// The heading over the roles' member counts.
fn members_heading(w: &Window) -> El {
    let look = &w.look;
    text(tr("Members"))
        .font(type_::SMALL)
        .color(look.secondary)
        .w(COUNT_WIDTH)
        .truncate()
}

/// @everyone's card, which opens its permissions.
fn everyone_card(look: &Look, everyone: &RoleDetail) -> El {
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
        .fill(look.raised)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.server_settings_ui.role_more = None;
            w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
                Some(id.clone()),
            ))));
        })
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
        .child(rune::icon(&icons::CHEVRON_RIGHT, 18.0).color(look.secondary))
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
        let dot = if role.color == 0 {
            look.muted
        } else {
            rgb(role.color)
        };
        el().size(12.0, 12.0).radius(6.0).fill(dot)
    };
    row().size(22.0, 22.0).center().child(badge)
}

fn role_row(
    w: &Window,
    look: &Look,
    role: &RoleDetail,
    locked: Option<RoleLock>,
    can_copy: bool,
    open: bool,
) -> El {
    let mut name = row().grow(1.0).min_w(0.0).gap(8.0).items_center().child(
        text(role.name.clone())
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if locked.is_some() {
        name = name.child(
            rune::icon(&icons::LOCK, 14.0)
                .color(look.muted)
                .help(lock_text(locked)),
        );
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
    let edit_id = role.id.clone();
    let row_id = role.id.clone();
    let more_id = role.id.clone();
    let r = row()
        .key(format!("server-settings/role/{}", role.id))
        .w_full()
        .padding(10.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .fill(look.raised)
        .child(mark(w, look, role))
        .child(name)
        .child(
            text(role.members.to_string())
                .font(type_::ROW)
                .color(look.secondary)
                .w(COUNT_WIDTH),
        );
    let mut actions = row()
        .min_w(actions_width(w))
        .gap(10.0)
        .items_center()
        .justify_end()
        .child(small_button(
            look,
            format!("server-settings/role/{row_id}/edit"),
            if locked.is_none() {
                tr("Edit")
            } else {
                tr("View")
            },
            Kind::Plain,
            move |w| {
                w.server_settings_ui.role_more = None;
                w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
                    Some(edit_id.clone()),
                ))));
            },
        ));
    if can_copy || open {
        actions = actions.child(icons::icon_button(
            look,
            format!("server-settings/role/{}/more", role.id),
            &icons::ELLIPSIS,
            tr("More"),
            Kind::Plain,
            move |w| {
                let more = &mut w.server_settings_ui.role_more;
                *more = (more.as_deref() != Some(more_id.as_str())).then(|| more_id.clone());
            },
        ));
    }
    r.child(actions)
}

/// A role's More menu, open under its row: Move Up, Move Down,
/// Duplicate Role and Delete.
fn role_menu(look: &Look, role: &RoleDetail, up: Option<usize>, down: Option<usize>) -> El {
    let mut menu = row().w_full().gap(6.0).flex_wrap().px(32.0).pb(6.0);
    for (label, key, to) in [(tr("Move Up"), "up", up), (tr("Move Down"), "down", down)] {
        if let Some(to) = to {
            let id = role.id.clone();
            menu = menu.child(small_button(
                look,
                format!("server-settings/role/{}/{key}", role.id),
                label,
                Kind::Plain,
                move |w| {
                    w.server_settings_ui.role_more = None;
                    w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Move {
                        role: id.clone(),
                        to,
                    })));
                },
            ));
        }
    }
    let dup = role.id.clone();
    let del = role.id.clone();
    menu.child(small_button(
        look,
        format!("server-settings/role/{}/duplicate", role.id),
        tr("Duplicate Role"),
        Kind::Plain,
        move |w| {
            w.server_settings_ui.role_more = None;
            w.dispatch(Action::Settings(SettingsAction::Roles(
                RoleInput::Duplicate(dup.clone()),
            )));
        },
    ))
    .child(small_button(
        look,
        format!("server-settings/role/{}/delete", role.id),
        tr("Delete"),
        Kind::Danger,
        move |w| {
            w.server_settings_ui.role_more = None;
            w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Delete(
                del.clone(),
            ))));
        },
    ))
}
