//! Role editor inside Server Settings > Roles: Display (name, colour, icon,
//! hoist, mentionable), Permissions (grouped switches with lock explanations),
//! and Members tab delegation.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_state::{
    Action, DEFAULT_ROLE_COLOR, PermissionLock, ROLE_COLORS, ROLE_PERMISSIONS, RoleDraft,
    RoleInput, RoleLock, RoleRules, RoleTab, RolesPage, SettingsAction,
};
use icebreak_protocol::chat::{RoleManager, ServerPicture};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, el, row, text};

use super::{lock_text, members};
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    widgets::{Kind, line, small_button},
    window::Window,
};

pub fn view(w: &Window, page: &RolesPage, draft: &RoleDraft, rules: &RoleRules) -> El {
    let look = &w.look;
    let everyone = page.is_everyone(&draft.id);
    let role = page.role(&draft.id);
    let editable = role.is_some_and(|r| rules.lock(&r.id, r.position).is_none());

    let header = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(small_button(
            look,
            "server-settings/role-editor/back",
            tr("← Back"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
                    None,
                ))));
            },
        ))
        .child(form::title(
            look,
            &if everyone {
                tr("Default Permissions").to_owned()
            } else {
                fill(tr("Edit Role — {}"), &[&draft.name])
            },
        ));
    let lock = role.and_then(|r| rules.lock(&r.id, r.position));
    let notice = match (lock, role.and_then(|r| r.managed)) {
        (Some(_), _) => lock_text(lock),
        (None, Some(RoleManager::Booster)) => tr(
            "This role is automatically managed by Discord for Server Boosting. It cannot be manually assigned to members or deleted.",
        ),
        (None, Some(_)) => tr("This role is automatically managed by an integration."),
        (None, None) => "",
    };

    let mut tabs = row().w_full().gap(8.0);
    if !everyone {
        tabs = tabs.child(tab_btn(
            look,
            "display",
            tr("Display"),
            draft.tab == RoleTab::Display,
            RoleTab::Display,
        ));
    }
    tabs = tabs.child(tab_btn(
        look,
        "permissions",
        tr("Permissions"),
        draft.tab == RoleTab::Permissions,
        RoleTab::Permissions,
    ));
    if !everyone {
        tabs = tabs.child(tab_btn(
            look,
            "members",
            &fill(tr("Manage Members ({})"), &[&role.map_or(0, |r| r.members)]),
            draft.tab == RoleTab::Members,
            RoleTab::Members,
        ));
    }

    let content = match draft.tab {
        RoleTab::Display => display_tab(w, page, draft, rules, editable),
        RoleTab::Permissions => permissions_tab(w, page, draft, rules, editable, lock, notice),
        RoleTab::Members => members::tab(w, page, draft, editable),
    };

    let mut editor = col()
        .key("server-settings/role-editor")
        .w_full()
        .gap(16.0)
        .child(header);
    if !notice.is_empty() {
        editor = editor.child(
            text(notice)
                .font(type_::ROW)
                .color(look.secondary)
                .w_full()
                .wrap()
                .px(12.0)
                .py(10.0)
                .radius(6.0)
                .fill(look.raised),
        );
    }
    editor.child(tabs).child(line(look)).child(content)
}

fn tab_btn(look: &Look, key: &str, label: &str, active: bool, tab: RoleTab) -> El {
    row()
        .key(format!("server-settings/role-editor/tab/{key}"))
        .role("button")
        .label(label)
        .focusable(true)
        .h(32.0)
        .px(12.0)
        .center()
        .radius(6.0)
        .fill(if active { look.active } else { look.rail })
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Tab(tab))));
        })
        .child(
            text(label.to_owned())
                .font(if active { type_::NAME } else { type_::ROW })
                .color(if active { look.text } else { look.secondary }),
        )
}

fn display_tab(
    w: &Window,
    page: &RolesPage,
    draft: &RoleDraft,
    rules: &RoleRules,
    editable: bool,
) -> El {
    let look = &w.look;
    let mut body = col().w_full().gap(16.0);

    body = body.child(form::group([
        form::heading(look, tr("ROLE NAME")),
        if editable {
            form::field(
                look,
                &w.server_settings_ui.role_name.edit,
                "server-settings/role-editor/name",
                tr("Role Name"),
                tr("New Role"),
                |w| &mut w.server_settings_ui.role_name.edit,
            )
        } else {
            text(draft.name.clone()).font(type_::ROW).color(look.muted)
        },
    ]));

    let mut row1 = row().w_full().gap(6.0).child(swatch(
        look,
        "default",
        DEFAULT_ROLE_COLOR,
        draft.color == 0 || draft.color == DEFAULT_ROLE_COLOR,
        editable,
    ));
    let mut row2 = row().w_full().gap(6.0);
    for (idx, &color) in ROLE_COLORS.iter().enumerate() {
        let chip = swatch(
            look,
            &format!("{idx}"),
            color,
            draft.color == color,
            editable,
        );
        if idx < 10 {
            row1 = row1.child(chip);
        } else {
            row2 = row2.child(chip);
        }
    }
    body = body.child(form::group([
        form::heading(look, tr("ROLE COLOR")),
        form::note(
            look,
            tr("Members use the color of the highest role they have on the roles list."),
        ),
        col().w_full().gap(6.0).child(row1).child(row2),
    ]));

    {
        let usable = editable && page.icon_editable(rules);
        let unlocked = page.original.role_icons;
        let icon_preview = page
            .open_role()
            .and_then(|r| r.icon.as_deref())
            .and_then(|url| w.icon(Some(url), 36.0, 6.0))
            .unwrap_or_else(|| {
                row()
                    .size(36.0, 36.0)
                    .radius(6.0)
                    .fill(look.field)
                    .center()
                    .child(
                        text(draft.emoji.clone().unwrap_or_else(|| "★".into()))
                            .font(type_::ROW)
                            .color(look.text),
                    )
            });
        let has_icon = page.open_role().is_some_and(|r| r.icon.is_some()) || draft.emoji.is_some();
        let mut side = col().grow(1.0).min_w(0.0).gap(8.0);
        if !unlocked {
            side = side.child(form::note(look, tr("Unlocks at Level 2")));
        }
        let mut buttons = row().w_full().gap(8.0).child(form::gated(
            usable,
            look,
            "server-settings/role-editor/upload-icon",
            tr("Choose Image"),
            Kind::Plain,
            |w| w.pick_server_picture(ServerPicture::RoleIcon),
        ));
        if has_icon {
            buttons = buttons.child(form::gated(
                usable,
                look,
                "server-settings/role-editor/remove-icon",
                tr("Remove Icon"),
                Kind::Plain,
                |w| {
                    w.dispatch(Action::Settings(SettingsAction::RemoveServerPicture(
                        ServerPicture::RoleIcon,
                    )));
                },
            ));
        }
        side = side.child(buttons).child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(el().grow(1.0).child(form::field(
                    look,
                    &w.server_settings_ui.role_emoji.edit,
                    "server-settings/role-editor/emoji",
                    tr("Emoji"),
                    tr("Emoji"),
                    |w| &mut w.server_settings_ui.role_emoji.edit,
                )))
                .child(form::gated(
                    usable,
                    look,
                    "server-settings/role-editor/use-emoji",
                    tr("Use Emoji"),
                    Kind::Plain,
                    |w| {
                        let typed = w.server_settings_ui.role_emoji.edit.text.trim().to_owned();
                        if !typed.is_empty() {
                            w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Emoji(
                                typed,
                            ))));
                        }
                    },
                )),
        );
        body = body.child(form::group([
            form::heading(look, tr("ROLE ICON")),
            form::note(
                look,
                tr(
                    "Upload an image under 256 KB or use an emoji. We recommend at least 64x64 pixels. Members will see the icon for their highest role if they have multiple roles.",
                ),
            ),
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(icon_preview)
                .child(side),
        ]));
    }

    body = body
        .child(form::switch(
            look,
            "server-settings/role-editor/hoist",
            tr("Display role members separately from online members"),
            None,
            draft.hoist,
            editable.then(|| form::act(RoleInput::Hoist, |value| Action::Settings(SettingsAction::Roles(value)))),
        ))
        .child(form::switch(
            look,
            "server-settings/role-editor/mentionable",
            tr("Allow anyone to @mention this role"),
            Some(tr(
                "Note: Members with the \"Mention @everyone, @here, and All Roles\" permission will always be able to ping this role.",
            )),
            draft.mentionable,
            editable.then(|| form::act(RoleInput::Mentionable, |value| Action::Settings(SettingsAction::Roles(value)))),
        ));
    body
}

fn swatch(look: &Look, key: &str, color: u32, selected: bool, editable: bool) -> El {
    let mut cell = el()
        .key(format!("server-settings/role-editor/color/{key}"))
        .size(28.0, 28.0)
        .radius(6.0)
        .fill(rgb(color));
    if selected {
        cell = cell.child(
            row()
                .size(28.0, 28.0)
                .center()
                .child(rune::icon(&icons::CHECK, 16.0).color(rgb(0xffffff))),
        );
    }
    if editable {
        cell = cell
            .role("button")
            .label(format!("#{color:06x}"))
            .focusable(true)
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Color(
                    color,
                ))));
            });
    } else {
        let _ = look;
    }
    cell
}

fn permissions_tab(
    w: &Window,
    page: &RolesPage,
    draft: &RoleDraft,
    rules: &RoleRules,
    editable: bool,
    lock: Option<RoleLock>,
    notice: &'static str,
) -> El {
    let look = &w.look;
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
    let mut body = col().w_full().gap(14.0).child(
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

    let mut any = false;
    for group in &ROLE_PERMISSIONS {
        let matches: Vec<_> = group
            .permissions
            .iter()
            .filter(|perm| page.original.community || !perm.community)
            .filter(|perm| {
                query.as_deref().is_none_or(|q| {
                    crate::server_settings::contains_lower(tr(perm.title), q)
                        || crate::server_settings::contains_lower(tr(perm.description), q)
                })
            })
            .collect();
        if matches.is_empty() {
            continue;
        }
        any = true;
        let mut section = col()
            .w_full()
            .gap(6.0)
            .child(form::heading(look, &tr(group.heading).to_uppercase()));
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
            let locked = if lock.is_some() { notice } else { why };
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
        body = body.child(section);
    }
    if !any {
        body = body.child(form::note(look, tr("No permissions found")));
    }
    body
}
