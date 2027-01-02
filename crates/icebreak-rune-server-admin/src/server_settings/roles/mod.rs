//! Server Settings > Roles: role list with search, create, reorder, duplicate,
//! and delete, plus the open role editor (Display / Permissions / Members) and
//! confirmation/add-members dialogs. A wide page has the open role beside the
//! list ([`Spread`]), each part scrolling by itself.

mod editor;
mod list;
mod members;
mod permissions;

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, RoleConfirm, RoleInput, RoleLock, RolesPage, ServerSettings, SettingsAction,
};
use icebreak_text::i18n::{fill, tr};
use rune::{El, ScrollSpec, col, el, row};

use super::over;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    sheet,
    widgets::{Kind, button},
    window::Window,
};

pub fn roles(w: &Window, core: &ServerSettings, page: &RolesPage) -> El {
    let rules = w.client.app.role_rules(&core.server);
    let room = sheet::wide_room(w);
    let spread = Spread::of(w);
    if spread == Spread::One {
        return match &page.open {
            Some(draft) => editor::view(w, page, draft, &rules, room),
            None => list::list(w, page, rules, false),
        };
    }
    let width = if spread == Spread::Columns {
        460.0
    } else {
        380.0
    };
    let height = tall(w);
    let list = part(
        "server-settings/roles/list",
        height,
        list::list(w, page, rules.clone(), true),
    )
    .w(width);
    let rest = room - width - BETWEEN;
    let open = page.open.as_ref().map(|draft| {
        if spread == Spread::Columns {
            return editor::columns(w, page, draft, &rules, (rest, height));
        }
        part(
            "server-settings/roles/open",
            height,
            editor::view(w, page, draft, &rules, rest - GRIP),
        )
        .w(rest)
    });
    row()
        .w_full()
        .gap(BETWEEN)
        .items_start()
        .child(list)
        .children(open)
}

/// The room between a wide page's parts.
const BETWEEN: f32 = 32.0;
/// What a part leaves beside its content for its scroll bar.
const GRIP: f32 = 12.0;

/// How a page lays Roles out, by its width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spread {
    /// The list, or the open role in its place.
    One,
    /// The open role, a tab at a time, beside the list.
    Two,
    /// The open role's tabs in columns beside the list.
    Columns,
}

impl Spread {
    pub fn of(w: &Window) -> Self {
        let room = sheet::wide_room(w);
        if w.compact() || room < 1100.0 {
            Self::One
        } else if room < 1900.0 {
            Self::Two
        } else {
            Self::Columns
        }
    }
}

/// The height the settings leave a page's parts: the window's less the
/// card's margins, its head, and the page's own.
fn tall(w: &Window) -> f32 {
    (w.mobile.layout().height - 80.0 - 51.0 - 32.0 - 24.0 - 2.0).max(320.0)
}

/// `content` scrolling by itself beside the page's other parts.
fn part(key: &str, height: f32, content: El) -> El {
    col()
        .key(key.to_owned())
        .h(height)
        .min_w(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(col().w_full().pr(GRIP).child(content))
}

/// Why a role can't be changed, in Discord's words.
pub fn lock_text(lock: Option<RoleLock>) -> &'static str {
    match lock {
        Some(RoleLock::Highest) => tr(
            "Role is locked because it is your highest ranked role. Please ask a higher rank or Server Owner for help.",
        ),
        Some(RoleLock::Higher) => {
            tr("Role is locked because it is a higher rank than your highest role.")
        }
        None => "",
    }
}

pub fn confirm_dialog(w: &Window, page: &RolesPage) -> El {
    let look = &w.look;
    let Some(confirm) = &page.confirm else {
        return el();
    };
    let (heading, message, ok_label) = match confirm {
        RoleConfirm::Delete(id) => {
            let name = page.role(id).map(|r| r.name.as_str()).unwrap_or_default();
            (
                tr("Delete Role"),
                fill(
                    tr(
                        "Are you sure you want to delete the {} role? This action cannot be undone.",
                    ),
                    &[&name],
                ),
                tr("Delete"),
            )
        }
        RoleConfirm::RemoveMember(member) => {
            let role = page.open_role().map_or("", |role| role.name.as_str());
            (
                tr("Remove member"),
                fill(tr("Remove {0} from role {1}?"), &[&member.name, &role]),
                tr("Remove"),
            )
        }
    };
    let card = col()
        .key("server-settings/role-confirm-dialog")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, heading))
        .child(form::note(look, &message))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(button(
                    look,
                    "server-settings/role-confirm/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| {
                        w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Cancel)));
                    }),
                ))
                .child(button(
                    look,
                    "server-settings/role-confirm/ok",
                    ok_label,
                    Kind::Danger,
                    Some(|w| {
                        w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Confirm)));
                    }),
                )),
        );
    over(look, card)
}

pub fn add_members_dialog(w: &Window, page: &RolesPage) -> El {
    members::add_members_dialog(w, page)
}
