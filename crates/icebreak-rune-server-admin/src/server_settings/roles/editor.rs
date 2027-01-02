//! Role editor inside Server Settings > Roles: Display (name, colour, icon,
//! hoist, mentionable), with the Permissions and Members tabs beside it in
//! columns on a wide page.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_state::{
    Action, DEFAULT_ROLE_COLOR, ROLE_COLORS, RoleDraft, RoleInput, RoleLock, RoleRules, RoleTab,
    RolesPage, SettingsAction,
};
use icebreak_protocol::chat::{RoleManager, ServerPicture};
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, el, row, text};

use super::{BETWEEN, GRIP, Spread, lock_text, members, part, permissions};
use icebreak_rune_kit::form;
use icebreak_rune_kit::icons;
use icebreak_rune_kit::{
    look::{Look, type_},
    widgets::{Kind, line, small_button, swatches},
    window::Window,
};

/// The open role, a tab at a time, in a page or part `room` wide.
pub fn view(w: &Window, page: &RolesPage, draft: &RoleDraft, rules: &RoleRules, room: f32) -> El {
    let look = &w.look;
    let everyone = page.is_everyone(&draft.id);
    let role = page.role(&draft.id);
    let editable = role.is_some_and(|r| rules.lock(&r.id, r.position).is_none());

    // Beside the list, there's nothing to go back to.
    let back = (Spread::of(w) == Spread::One).then(|| {
        small_button(
            look,
            "server-settings/role-editor/back",
            tr("← Back"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Open(
                    None,
                ))));
            },
        )
    });
    let header = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .children(back)
        .child(form::title(look, &title(page, draft)));
    let lock = role.and_then(|r| rules.lock(&r.id, r.position));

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
        RoleTab::Display => display_tab(w, page, draft, rules, editable, room),
        RoleTab::Permissions => permissions::tab(w, page, draft, rules, room),
        RoleTab::Members => members::tab(w, page, draft, editable, room),
    };

    let mut editor = col()
        .key("server-settings/role-editor")
        .w_full()
        .gap(16.0)
        .child(header);
    if let Some(notice) = notice(look, page, draft, lock) {
        editor = editor.child(notice);
    }
    editor.child(tabs).child(line(look)).child(content)
}

/// The open role with its tabs side by side, each scrolling by itself, in
/// `room` by `height`: @everyone has only permissions.
pub fn columns(
    w: &Window,
    page: &RolesPage,
    draft: &RoleDraft,
    rules: &RoleRules,
    (room, height): (f32, f32),
) -> El {
    let look = &w.look;
    let role = page.role(&draft.id);
    let lock = role.and_then(|r| rules.lock(&r.id, r.position));
    let editable = role.is_some() && lock.is_none();
    let everyone = page.is_everyone(&draft.id);
    let (display, holders) = if everyone {
        (0.0, 0.0)
    } else {
        (room * 0.2, room * 0.24)
    };
    let gaps = if everyone { 0.0 } else { 2.0 * BETWEEN };
    let permissions = room - display - holders - gaps;
    let headed = |key: &str, title: &str, width: f32, content: El| {
        part(
            &format!("server-settings/role-editor/{key}"),
            height,
            col()
                .w_full()
                .gap(14.0)
                .child(text(title.to_owned()).font(type_::TITLE).color(look.text))
                .child(content),
        )
        .w(width)
    };
    let notice = notice(look, page, draft, lock);
    let mut editor = row()
        .key("server-settings/role-editor")
        .w(room)
        .gap(BETWEEN)
        .items_start();
    if everyone {
        return editor.child(headed(
            "permissions",
            tr("Default Permissions"),
            permissions,
            col()
                .w_full()
                .gap(14.0)
                .children(notice)
                .child(super::permissions::tab(
                    w,
                    page,
                    draft,
                    rules,
                    permissions - GRIP,
                )),
        ));
    }
    editor = editor
        .child(headed(
            "display",
            &draft.name,
            display,
            col().w_full().gap(16.0).children(notice).child(display_tab(
                w,
                page,
                draft,
                rules,
                editable,
                display - GRIP,
            )),
        ))
        .child(headed(
            "permissions",
            tr("Permissions"),
            permissions,
            super::permissions::tab(w, page, draft, rules, permissions - GRIP),
        ));
    let count = role.map_or(0, |r| r.members);
    editor.child(headed(
        "members",
        &fill(tr("Manage Members ({})"), &[&count]),
        holders,
        members::tab(w, page, draft, editable, holders - GRIP),
    ))
}

fn title(page: &RolesPage, draft: &RoleDraft) -> String {
    if page.is_everyone(&draft.id) {
        tr("Default Permissions").to_owned()
    } else {
        fill(tr("Edit Role — {}"), &[&draft.name])
    }
}

/// Why the open role can't be changed, or what manages it.
fn notice(look: &Look, page: &RolesPage, draft: &RoleDraft, lock: Option<RoleLock>) -> Option<El> {
    let managed = page.role(&draft.id).and_then(|role| role.managed);
    let words = match (lock, managed) {
        (Some(_), _) => lock_text(lock),
        (None, Some(RoleManager::Booster)) => tr(
            "This role is automatically managed by Discord for Server Boosting. It cannot be manually assigned to members or deleted.",
        ),
        (None, Some(_)) => tr("This role is automatically managed by an integration."),
        (None, None) => return None,
    };
    Some(
        text(words)
            .font(type_::ROW)
            .color(look.secondary)
            .w_full()
            .wrap()
            .px(12.0)
            .py(10.0)
            .radius(6.0)
            .fill(look.raised),
    )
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
    room: f32,
) -> El {
    let look = &w.look;
    let mut body = col().w_full().gap(16.0);

    body = body.child(form::group([
        form::heading(look, tr("Role name")),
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

    let chosen = match draft.color {
        0 => DEFAULT_ROLE_COLOR,
        color => color,
    };
    let colors = swatches(
        "server-settings/role-editor/color",
        DEFAULT_ROLE_COLOR,
        &ROLE_COLORS,
        chosen,
        editable.then_some(|w: &mut Window, color| {
            w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Color(
                color,
            ))));
        }),
    );
    body = body.child(form::group([
        form::heading(look, tr("Role color")),
        form::note(
            look,
            tr("Members use the color of the highest role they have on the roles list."),
        ),
        colors,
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
                    .child(match &draft.emoji {
                        Some(emoji) => text(emoji.clone()).font(type_::ROW).color(look.text),
                        None => icons::draw(&icons::STAR_FILLED, 18.0, look.secondary),
                    })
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
            form::heading(look, tr("Role icon")),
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

    let switches = col()
        .w_full()
        .gap(16.0)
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
    if room < 860.0 {
        return body.child(switches);
    }
    row()
        .w_full()
        .gap(BETWEEN)
        .items_start()
        .child(body.grow(1.0).w(0.0))
        .child(switches.grow(1.0).w(0.0))
}
