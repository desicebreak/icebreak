//! A role's permissions: grouped switches, each locked one with why, found
//! by a search.

use icebreak_app_state::{
    Action, PermissionLock, ROLE_PERMISSIONS, RoleDraft, RoleInput, RoleRules, RolesPage,
    SettingsAction,
};
use icebreak_rune_kit::{form, widgets::Kind, window::Window};
use icebreak_text::i18n::tr;
use rune::{El, col, el, row};

use super::super::{chips::across, contains_lower};
use super::BETWEEN;

/// The narrowest a column of switches gets, and the most there are.
const LEAST: f32 = 380.0;
const MOST: usize = 4;

/// The permissions in Discord's groups, over as many columns as `room` has
/// for them, with the search and Clear over them.
pub fn tab(w: &Window, page: &RolesPage, draft: &RoleDraft, rules: &RoleRules, room: f32) -> El {
    let look = &w.look;
    let role = page.role(&draft.id);
    let lock = role.and_then(|role| rules.lock(&role.id, role.position));
    let editable = role.is_some() && lock.is_none();
    let raw_query = &w.server_settings_ui.role_perm_search.edit.text;
    let query = (!raw_query.is_empty()).then(|| raw_query.to_lowercase());
    let clearable = (0..64)
        .map(|bit| 1u64 << bit)
        .filter(|bit| draft.permissions & bit != 0)
        .all(|bit| rules.permission_lock(&draft.id, bit, true).is_none());
    let may_clear = editable && draft.permissions != 0 && clearable;
    let mut clear = col().gap(4.0).child(form::gated(
        may_clear,
        look,
        "server-settings/role-editor/clear-perms",
        tr("Clear permissions"),
        Kind::Plain,
        |w| {
            w.dispatch(Action::Settings(SettingsAction::Roles(
                RoleInput::ClearPermissions,
            )));
        },
    ));
    if !clearable {
        clear = clear.help(tr(
            "You cannot clear permissions because it would remove one or more permissions from you.",
        ));
    }
    let body = col().w_full().gap(14.0).child(
        row()
            .w_full()
            .gap(10.0)
            .items_center()
            .child(el().grow(1.0).min_w(0.0).child(form::field(
                look,
                &w.server_settings_ui.role_perm_search.edit,
                "server-settings/role-editor/perm-search",
                tr("Search permissions"),
                tr("Search permissions"),
                |w| &mut w.server_settings_ui.role_perm_search.edit,
            )))
            .child(clear),
    );

    let count = across(room, LEAST, BETWEEN).min(MOST);
    let mut columns: Vec<(usize, El)> = (0..count)
        .map(|_| (0, col().grow(1.0).w(0.0).min_w(0.0).gap(18.0)))
        .collect();
    let mut any = false;
    for group in &ROLE_PERMISSIONS {
        let matches: Vec<_> = group
            .permissions
            .iter()
            .filter(|perm| page.original.community || !perm.community)
            .filter(|perm| {
                query.as_deref().is_none_or(|q| {
                    contains_lower(tr(perm.title), q) || contains_lower(tr(perm.description), q)
                })
            })
            .collect();
        if matches.is_empty() {
            continue;
        }
        any = true;
        let weight = matches.len() + 1;
        let mut section = col()
            .w_full()
            .gap(6.0)
            .child(form::heading(look, tr(group.heading)));
        for perm in matches {
            let bit = 1u64 << perm.bit;
            let on = draft.permissions & bit != 0;
            let why = match rules.permission_lock(&draft.id, bit, on) {
                Some(PermissionLock::NotHeld) => {
                    tr("You cannot modify this permission because none of your roles have it.")
                }
                Some(PermissionLock::WouldLose) => tr(
                    "You cannot modify this permission because removing it would remove it from you.",
                ),
                None => "",
            };
            let mut desc = tr(perm.description).to_owned();
            if let Some(warning) = perm.warning {
                desc.push(' ');
                desc.push_str(tr(warning));
            }
            // The editor says once why the whole role is locked.
            let locked = if lock.is_some() { "" } else { why };
            if !locked.is_empty() {
                desc.push_str(" — ");
                desc.push_str(locked);
            }
            section = section.child(form::switch(
                look,
                format!("server-settings/role-editor/perm/{}", perm.bit),
                tr(perm.title),
                Some(&desc),
                on,
                (editable && why.is_empty()).then(|| {
                    form::act(RoleInput::Permission(bit), |value| {
                        Action::Settings(SettingsAction::Roles(value))
                    })
                }),
            ));
        }
        // Each group goes under the shortest column so far.
        if let Some((tall, column)) = columns.iter_mut().min_by_key(|(tall, _)| *tall) {
            *tall += weight;
            *column = std::mem::replace(column, el()).child(section);
        }
    }
    if !any {
        return body.child(form::note(look, tr("No permissions found")));
    }
    body.child(
        row()
            .w_full()
            .gap(BETWEEN)
            .items_start()
            .children(columns.into_iter().map(|(_, column)| column)),
    )
}
