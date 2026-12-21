//! Server Settings > Roles: role list with search, create, reorder, duplicate,
//! and delete, plus the open role editor (Display / Permissions / Members) and
//! confirmation/add-members dialogs.

mod editor;
mod list;
mod members;

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, RoleConfirm, RoleInput, RoleLock, RolesPage, ServerSettings, SettingsAction,
};
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, el, row};

use super::over;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    widgets::{Kind, button},
    window::Window,
};

pub fn roles(w: &Window, core: &ServerSettings, page: &RolesPage) -> El {
    let rules = w.client.app.role_rules(&core.server);
    if let Some(draft) = &page.open {
        return editor::view(w, page, draft, &rules);
    }
    list::list(w, page, &rules)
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
