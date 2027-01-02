//! Members tab and Add Members dialog for Server Settings > Roles.

use icebreak_app_state::{Action, RoleDraft, RoleInput, RolesPage, SettingsAction};
use icebreak_protocol::chat::RoleMember;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, el, row, text};

use super::super::{
    chips::{across, grid},
    over,
};
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::{Look, type_},
    widgets::{Kind, button, small_button},
    window::Window,
};

pub fn tab(w: &Window, page: &RolesPage, draft: &RoleDraft, editable: bool, room: f32) -> El {
    let look = &w.look;
    let can_assign = editable && page.role(&draft.id).is_some_and(|r| r.managed.is_none());
    let mut header =
        row()
            .w_full()
            .gap(10.0)
            .items_center()
            .child(el().grow(1.0).min_w(0.0).child(form::field(
                look,
                &w.server_settings_ui.role_member_search.edit,
                "server-settings/role-members/search",
                tr("Search Members"),
                tr("Search Members"),
                |w| &mut w.server_settings_ui.role_member_search.edit,
            )));
    if can_assign {
        header = header.child(small_button(
            look,
            "server-settings/role-members/add",
            tr("Add Members"),
            Kind::Primary,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Roles(
                    RoleInput::AddMembers,
                )));
            },
        ));
    }

    let mut body = col().w_full().gap(10.0).child(header);
    let not_all = draft.member_search.is_empty()
        && matches!(&draft.members, Some(Ok(members)) if (members.len() as u64) < page.role(&draft.id).map_or(0, |r| r.members));
    if not_all {
        body = body.child(form::note(
            look,
            tr("Not all members are shown, use Search to find specific members"),
        ));
    }
    match &draft.members {
        None => body = body.child(form::note(look, tr("Loading..."))),
        Some(Err(why)) => body = body.child(form::error(look, why)),
        Some(Ok(_)) => {
            let shown = page.shown_members();
            if shown.is_empty() {
                body = body.child(form::note(look, tr("No members were found.")));
            } else {
                let cards = shown
                    .into_iter()
                    .map(|member| member_row(w, look, member, can_assign))
                    .collect();
                body = body.child(grid(cards, across(room, 280.0, 8.0), 8.0));
            }
        }
    }
    body
}

fn member_row(w: &Window, look: &Look, member: &RoleMember, can_remove: bool) -> El {
    let remove_tip = if can_remove {
        tr("Remove member")
    } else {
        tr("Members cannot be manually added or removed from this role")
    };
    let avatar = w
        .icon(Some(&member.avatar), 28.0, 14.0)
        .unwrap_or_else(|| el().size(28.0, 28.0).radius(14.0).fill(look.field));
    let mut r = row()
        .key(format!("server-settings/role-member/{}", member.id))
        .w_full()
        .padding(8.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .fill(look.raised)
        .child(avatar)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text(member.name.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(member.username.clone().unwrap_or_default())
                        .font(type_::SMALL)
                        .color(look.muted)
                        .truncate(),
                ),
        );
    let id = member.id.clone();
    let key = format!("server-settings/role-member/{}/remove", member.id);
    r = r.child(if can_remove {
        icons::icon_button(look, key, &icons::X, remove_tip, Kind::Danger, move |w| {
            w.dispatch(Action::Settings(SettingsAction::Roles(
                RoleInput::RemoveMember(id.clone()),
            )));
        })
    } else {
        row()
            .key(key)
            .size(30.0, 30.0)
            .center()
            .radius(6.0)
            .fill(look.raised.alpha(0.5))
            .help(remove_tip)
            .child(icons::draw(&icons::X, 16.0, look.muted))
    });
    r
}

pub fn add_members_dialog(w: &Window, page: &RolesPage) -> El {
    let look = &w.look;
    let Some(adding) = &page.adding else {
        return el();
    };
    let mut list = col().w_full().gap(6.0);
    if adding.found.is_empty() {
        list = list.child(form::note(
            look,
            tr("Search for members to add to this role."),
        ));
    } else {
        for member in &adding.found {
            let picked = adding.chosen.iter().any(|c| c.id == member.id);
            let id = member.id.clone();
            let avatar = w
                .icon(Some(&member.avatar), 24.0, 12.0)
                .unwrap_or_else(|| el().size(24.0, 24.0).radius(12.0).fill(look.field));
            list = list.child(
                row()
                    .key(format!("server-settings/role-add/candidate/{}", member.id))
                    .role("button")
                    .label(member.name.as_str())
                    .focusable(true)
                    .w_full()
                    .padding(8.0)
                    .gap(10.0)
                    .items_center()
                    .radius(6.0)
                    .fill(if picked { look.active } else { look.chat })
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| {
                        w.dispatch(Action::Settings(SettingsAction::Roles(RoleInput::Pick(
                            id.clone(),
                        ))));
                    })
                    .child(avatar)
                    .child(
                        text(member.name.clone())
                            .font(type_::ROW)
                            .color(look.text)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(
                        rune::icon(if picked { &icons::CHECK } else { &icons::ADD }, 16.0)
                            .color(if picked { look.text } else { look.muted }),
                    ),
            );
        }
    }

    let card = col()
        .key("server-settings/role-add-dialog")
        .w(w.card_width(460.0))
        .padding(20.0)
        .gap(12.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, tr("Add members")))
        .child(form::note(
            look,
            &fill(
                tr("Select up to 30 members to add to role {}"),
                &[&page.open.as_ref().map_or("", |draft| draft.name.as_str())],
            ),
        ))
        .child(form::field(
            look,
            &w.server_settings_ui.role_add_search.edit,
            "server-settings/role-add/search",
            tr("Search members"),
            tr("Search members"),
            |w| &mut w.server_settings_ui.role_add_search.edit,
        ))
        .child(list)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(button(
                    look,
                    "server-settings/role-add/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| {
                        w.dispatch(Action::Settings(SettingsAction::Roles(
                            RoleInput::CloseAdding,
                        )));
                    }),
                ))
                .child(button(
                    look,
                    "server-settings/role-add/submit",
                    tr("Add"),
                    Kind::Primary,
                    (!adding.chosen.is_empty()).then_some(|w: &mut Window| {
                        w.dispatch(Action::Settings(SettingsAction::Roles(
                            RoleInput::AddPicked,
                        )));
                    }),
                )),
        );
    over(look, card)
}
