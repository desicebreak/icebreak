//! What Permissions asks before removing an overwrite or syncing, or tells
//! when a change would take a permission from this account, and Add's
//! picker of roles and members.

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, ChannelInput, ChannelSettingsScreen, OverwriteConfirm, PlaceAction,
};
use icebreak_protocol::chat::ChannelOverwrite;
use icebreak_text::i18n::{fill, tr};
use rune::{El, ScrollSpec, col, el, row, text};

use super::super::server_settings::over;
use icebreak_rune_kit::{
    form,
    widgets::{Kind, avatar, button},
};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

pub fn confirm_dialog(w: &Window, core: &ChannelSettingsScreen) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let Some(confirm) = &core.permissions.confirm else {
        return el();
    };
    let channel = {
        let title = app.channel_title(&core.room);
        if core.kind == icebreak_model::chat::ChannelKind::Text {
            format!("#{title}")
        } else {
            title
        }
    };
    let category = app
        .sync_category(&core.room)
        .map(|(_, name)| name)
        .unwrap_or_default();
    let (title, question) = match confirm {
        OverwriteConfirm::Remove(id) => {
            let listed = app.listed_overwrites();
            let overwrite = listed
                .iter()
                .find(|known| known.id == *id)
                .cloned()
                .unwrap_or_else(|| ChannelOverwrite {
                    id: id.clone(),
                    ..Default::default()
                });
            (
                tr("Delete Permission Settings"),
                fill(
                    tr(
                        "Are you sure you want to delete {} permissions? This action cannot be undone.",
                    ),
                    &[&app.overwrite_name(&core.room, &overwrite)],
                ),
            )
        }
        OverwriteConfirm::Sync => (
            tr("Sync permissions?"),
            fill(
                tr("Would you like to sync {0} permissions with {1}?"),
                &[&channel, &category],
            ),
        ),
        OverwriteConfirm::DenySelf(name) => (
            tr("Pretty sure you don't want to do this"),
            fill(
                tr(
                    "You cannot deny this permission to {} because it will deny it to you as well. Allow another role or yourself before trying again.",
                ),
                &[name],
            ),
        ),
    };
    let cancel = |w: &mut Window| {
        w.dispatch(Action::Place(PlaceAction::ChannelSettings(
            ChannelInput::Cancel,
        )));
    };
    let confirm_it = |w: &mut Window| {
        w.dispatch(Action::Place(PlaceAction::ChannelSettings(
            ChannelInput::Confirm,
        )));
    };
    let mut actions = row().w_full().gap(8.0).child(el().grow(1.0));
    match confirm {
        OverwriteConfirm::DenySelf(_) => {
            actions = actions.child(button(
                look,
                "channel-settings/confirm/ok",
                tr("Okay"),
                Kind::Primary,
                Some(cancel),
            ));
        }
        OverwriteConfirm::Remove(_) => {
            actions = actions
                .child(button(
                    look,
                    "channel-settings/confirm/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(cancel),
                ))
                .child(button(
                    look,
                    "channel-settings/confirm/ok",
                    tr("Delete"),
                    Kind::Danger,
                    Some(confirm_it),
                ));
        }
        OverwriteConfirm::Sync => {
            actions = actions
                .child(button(
                    look,
                    "channel-settings/confirm/cancel",
                    tr("Keep Current Permissions"),
                    Kind::Plain,
                    Some(cancel),
                ))
                .child(button(
                    look,
                    "channel-settings/confirm/ok",
                    tr("Sync Permissions"),
                    Kind::Primary,
                    Some(confirm_it),
                ));
        }
    }
    over(
        look,
        col()
            .key("channel-settings/confirm-dialog")
            .w(w.card_width(440.0))
            .padding(20.0)
            .gap(14.0)
            .radius(10.0)
            .fill(look.raised)
            .child(text(title).font(type_::TITLE).color(look.text))
            .child(form::note(look, &question))
            .child(actions),
    )
}

/// Add's picker: the roles without an overwrite, then the members found by
/// what's typed; one chosen is added at once.
pub fn add_dialog(w: &Window, core: &ChannelSettingsScreen) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let Some(adding) = &core.permissions.adding else {
        return el();
    };
    let listed = app.listed_overwrites();
    let taken: std::collections::HashSet<&str> =
        listed.iter().map(|known| known.id.as_str()).collect();
    let free = |id: &str| !taken.contains(id);
    let trimmed = adding.query.trim();
    let q = (!trimmed.is_empty()).then(|| trimmed.to_lowercase());
    let roles: Vec<_> = app
        .server_roles(&core.room)
        .into_iter()
        .filter(|r| free(&r.id))
        .filter(|r| {
            q.as_deref()
                .is_none_or(|needle| crate::server_settings::contains_lower(&r.name, needle))
        })
        .collect();
    let members: Vec<_> = adding.found.iter().filter(|m| free(&m.id)).collect();

    let mut list = col().w_full().gap(4.0);
    if !roles.is_empty() {
        list = list.child(form::heading(look, tr("ROLES")));
    }
    for role in roles {
        let id = role.id.clone();
        list = list.child(
            row()
                .key(format!("channel-settings/add/role/{}", role.id))
                .role("button")
                .label(role.name.as_str())
                .focusable(true)
                .w_full()
                .h(36.0)
                .px(8.0)
                .items_center()
                .gap(10.0)
                .radius(4.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                        ChannelInput::Add(id.clone(), None),
                    )));
                })
                .child(
                    el().size(10.0, 10.0)
                        .radius(5.0)
                        .fill(rgb(role.color.filter(|&c| c != 0).unwrap_or(0x99aab5))),
                )
                .child(text(role.name).font(type_::ROW).color(look.text).truncate()),
        );
    }
    if !members.is_empty() {
        list = list.child(form::heading(look, tr("MEMBERS")));
    }
    for member in members {
        let id = member.id.clone();
        let copy = member.clone();
        let mut names = row().gap(6.0).items_center().child(
            text(member.name.clone())
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        );
        if let Some(username) = &member.username {
            names = names.child(
                text(username.clone())
                    .font(type_::SMALL)
                    .color(look.muted)
                    .truncate(),
            );
        }
        list = list.child(
            row()
                .key(format!("channel-settings/add/member/{}", member.id))
                .role("button")
                .label(member.name.as_str())
                .focusable(true)
                .w_full()
                .h(40.0)
                .px(6.0)
                .items_center()
                .gap(10.0)
                .radius(4.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                        ChannelInput::Add(id.clone(), Some(copy.clone())),
                    )));
                })
                .child(avatar(
                    w,
                    Some(member.avatar.as_str()).filter(|url| !url.is_empty()),
                    &member.name,
                    26.0,
                    None,
                    look.raised,
                ))
                .child(names.grow(1.0).min_w(0.0)),
        );
    }
    over(
        look,
        col()
            .key("channel-settings/add-dialog")
            .w(w.card_width(400.0))
            .max_h(480.0)
            .padding(16.0)
            .gap(12.0)
            .radius(10.0)
            .fill(look.raised)
            .child(text(tr("Add:")).font(type_::TITLE).color(look.text))
            .child(form::field(
                look,
                &w.channel_settings_ui.add_query,
                "channel-settings/add/query",
                tr("Role/Member"),
                tr("Role/Member"),
                |w| &mut w.channel_settings_ui.add_query,
            ))
            .child(
                col()
                    .key("channel-settings/add/list")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(list),
            )
            .child(row().w_full().child(el().grow(1.0)).child(button(
                look,
                "channel-settings/add/cancel",
                tr("Cancel"),
                Kind::Plain,
                Some(|w| {
                    w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                        ChannelInput::Adding(false),
                    )));
                }),
            ))),
    )
}
