//! What Members asks first: pruning, with how many it would kick; banning
//! the ticked members; and giving them a role.

use std::fmt::Write as _;

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    BAN_HISTORY, MemberInput, MembersAsk, MembersDialog, MembersPage, PRUNE_DAYS, ServerSettings,
};
use icebreak_rune_kit::{
    form,
    look::type_,
    widgets::{Kind, button},
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, col, el, row, text};

use super::super::{chips::pill, over};
use super::{filters::choices, row::select};

fn history(seconds: u32) -> String {
    match seconds / 3600 {
        0 => tr("Don't delete any").to_owned(),
        1 => tr("The last hour").to_owned(),
        hours if hours <= 24 => i18n::fill(tr("The last {} hours"), &[&hours]),
        hours => i18n::fill(tr("The last {} days"), &[&(hours / 24)]),
    }
}

pub fn view(w: &Window, core: &ServerSettings, page: &MembersPage, dialog: &MembersDialog) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let (title, confirm, ready) = match &dialog.ask {
        MembersAsk::Prune { count, .. } => (
            tr("Prune Members").to_owned(),
            tr("Prune").to_owned(),
            count.is_some_and(|count| count > 0),
        ),
        MembersAsk::Ban { users, .. } => (
            i18n::trn("Ban {n} member?", "Ban {n} members?", users.len()),
            tr("Ban").to_owned(),
            true,
        ),
        MembersAsk::Role(role) => (
            i18n::trn(
                "Give a role to {n} member",
                "Give a role to {n} members",
                page.selected.len(),
            ),
            tr("Give Role").to_owned(),
            role.is_some(),
        ),
    };
    let mut parts = col().w_full().gap(14.0);
    match &dialog.ask {
        MembersAsk::Prune { query, count } => {
            parts = parts
                .child(choices(
                    look,
                    tr("Last seen more than"),
                    PRUNE_DAYS.map(|days| {
                        pill(
                            look,
                            format!("server-settings/members-dialog/days/{days}"),
                            &i18n::trn("{n} day ago", "{n} days ago", usize::from(days)),
                            query.days == days,
                            move |w| w.dispatch(select(MemberInput::PruneDays(days))),
                        )
                    }),
                ))
                .child(choices(
                    look,
                    tr("Also include members with these roles"),
                    app.server_roles(&core.server).into_iter().map(|role| {
                        let on = query.roles.contains(&role.id);
                        let id = role.id;
                        pill(
                            look,
                            format!("server-settings/members-dialog/role/{id}"),
                            &role.name,
                            on,
                            move |w| w.dispatch(select(MemberInput::PruneRole(id.clone()))),
                        )
                    }),
                ))
                .child(form::note(
                    look,
                    tr("Members with any other role are never pruned."),
                ));
            let said = match count {
                Some(0) => tr("No members would be kicked.").to_owned(),
                Some(count) => i18n::trn(
                    "{n} member will be kicked. They can join again with a new invite.",
                    "{n} members will be kicked. They can join again with a new invite.",
                    usize::try_from(*count).unwrap_or(usize::MAX),
                ),
                None if dialog.error.is_some() => String::new(),
                None => tr("Counting...").to_owned(),
            };
            parts = parts.child(
                text(said)
                    .key("server-settings/members-dialog/count")
                    .font(type_::NAME)
                    .color(look.text)
                    .w_full()
                    .wrap(),
            );
        }
        MembersAsk::Ban { users, history: at } => {
            let names: Vec<&str> = page
                .members
                .iter()
                .filter(|member| users.contains(&member.person.id))
                .take(12)
                .map(|member| member.person.name.as_str())
                .collect();
            let mut said = names.join(", ");
            if users.len() > names.len() {
                let _ = write!(said, " +{}", users.len() - names.len());
            }
            parts = parts.child(
                text(said)
                    .font(type_::BODY)
                    .color(look.text)
                    .w_full()
                    .wrap(),
            );
            let kept = page.selected.len().saturating_sub(users.len());
            if kept > 0 {
                parts = parts.child(form::note(
                    look,
                    &i18n::trn(
                        "{n} member you ticked has a role as high as yours or higher, and won't change.",
                        "{n} members you ticked have roles as high as yours or higher, and won't change.",
                        kept,
                    ),
                ));
            }
            parts = parts
                .child(choices(
                    look,
                    tr("Delete their messages from"),
                    BAN_HISTORY.iter().enumerate().map(|(index, seconds)| {
                        pill(
                            look,
                            format!("server-settings/members-dialog/history/{index}"),
                            &history(*seconds),
                            index == *at,
                            move |w| w.dispatch(select(MemberInput::BanHistory(index))),
                        )
                    }),
                ))
                .child(form::field(
                    look,
                    &w.server_settings_ui.reason,
                    "server-settings/members-dialog/reason",
                    tr("Reason (optional)"),
                    tr("Reason (optional)"),
                    |w| &mut w.server_settings_ui.reason,
                ));
        }
        MembersAsk::Role(chosen) => {
            parts = parts.child(
                row().w_full().gap(8.0).flex_wrap().children(
                    app.givable_roles(&core.server)
                        .into_iter()
                        .map(|(id, name)| {
                            let on = chosen.as_ref() == Some(&id);
                            pill(
                                look,
                                format!("server-settings/members-dialog/role/{id}"),
                                &name,
                                on,
                                move |w| w.dispatch(select(MemberInput::PickRole(id.clone()))),
                            )
                        }),
                ),
            );
        }
    }
    let kind = match dialog.ask {
        MembersAsk::Role(_) => Kind::Primary,
        _ => Kind::Danger,
    };
    let mut card = col()
        .key("server-settings/members-dialog")
        .w(w.card_width(560.0))
        .max_w_full()
        .padding(20.0)
        .gap(14.0)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(
            text(title)
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
        )
        .child(
            col()
                .key("server-settings/members-dialog/body")
                .w_full()
                .max_h(w.mobile.layout().height * 0.6)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(parts),
        );
    if let Some(error) = &dialog.error {
        card = card.child(form::error(look, error));
    }
    let confirm = if dialog.sending {
        tr("Working...").to_owned()
    } else {
        confirm
    };
    card = card.child(
        row()
            .w_full()
            .gap(8.0)
            .child(el().grow(1.0))
            .child(button(
                look,
                "server-settings/members-dialog/cancel",
                tr("Cancel"),
                Kind::Plain,
                (!dialog.sending)
                    .then_some(|w: &mut Window| w.dispatch(select(MemberInput::Cancel))),
            ))
            .child(button(
                look,
                "server-settings/members-dialog/confirm",
                &confirm,
                kind,
                (ready && !dialog.sending).then_some(|w: &mut Window| {
                    let reason = w.server_settings_ui.reason.text.clone();
                    w.dispatch(select(MemberInput::Confirm(reason)));
                }),
            )),
    );
    over(look, card)
}
