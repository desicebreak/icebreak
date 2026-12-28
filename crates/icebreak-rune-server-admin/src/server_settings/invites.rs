//! Invites, with Discord's words: the server's invites counting down, each
//! revoked from its row, and Security Actions' pause of invites and DMs.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{
    Action, InviteInput, InvitesPage, PAUSE_HOURS, ServerSettings, SettingsAction,
};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::ServerInvite;
use icebreak_text::{
    clock,
    i18n::{later, tr},
};
use rune::{El, col, el, row, text};

use super::Drop;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, avatar, small_button},
    window::Window,
};

const PAUSES: [&str; 6] = [
    later("1 hour"),
    later("2 hours"),
    later("4 hours"),
    later("6 hours"),
    later("12 hours"),
    later("24 hours"),
];

/// The room Revoke has at a row's end, which the headings leave free.
const REVOKE_WIDTH: f32 = 96.0;

/// Invites: Pause or Enable Invites and Create Invite Link, then the
/// invites, each counting down to when it expires, with Revoke; dimmed
/// while invites are paused.
pub fn invites(w: &Window, core: &ServerSettings, page: &InvitesPage) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let now = clock::now_ms() / 1000;
    let paused = page.paused(now);
    let mut buttons = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            form::heading(look, tr("Active invite links"))
                .grow(1.0)
                .min_w(0.0),
        )
        .child(small_button(
            look,
            "server-settings/invites-security",
            if paused {
                tr("Enable Invites")
            } else {
                tr("Pause Invites")
            },
            if paused { Kind::Primary } else { Kind::Plain },
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Invites(
                    InviteInput::Security,
                )));
            },
        ));
    if app.may(&core.server, Permission::CreateInvite) {
        buttons = buttons.child(small_button(
            look,
            "server-settings/invites-create",
            tr("Create Invite Link"),
            Kind::Primary,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Invites(
                    InviteInput::Create,
                )));
            },
        ));
    }
    let mut parts = col()
        .w_full()
        .gap(14.0)
        .child(form::note(
            look,
            tr("Create an invite link anyone can use to join, or invite friends directly."),
        ))
        .child(buttons);
    if page.invites.is_empty() {
        return parts.child(super::moderation::empty(
            look,
            tr("No active invite links"),
            tr("Links you create show up here."),
        ));
    }
    let heads = [
        (tr("Inviter"), 3.0),
        (tr("Invite code"), 2.0),
        (tr("Uses"), 1.0),
        (tr("Expires"), 1.5),
    ];
    let mut head = row().w_full().gap(10.0).px(8.0);
    for (words, share) in heads {
        head = head.child(
            text(words)
                .font(type_::HEADING)
                .color(look.muted)
                .grow(share)
                .w(0.0)
                .truncate(),
        );
    }
    if !w.compact() {
        parts = parts.child(head.child(el().w(REVOKE_WIDTH)));
    }
    let mut list = col().key("server-settings/invites").w_full().gap(2.0);
    for invite in &page.invites {
        list = list.child(invite_row(w, invite, paused, now));
    }
    parts.child(list)
}

/// An invite: who made it and to where, its code, uses, countdown, and
/// Revoke. A phone's row has the code under the name, by the channel, and
/// no uses.
fn invite_row(w: &Window, invite: &ServerInvite, paused: bool, now: u64) -> El {
    let look = &w.look;
    let alpha = if paused { 0.5 } else { 1.0 };
    // Discord's list names the inviter by their username.
    let (inviter, face) = invite.inviter.as_ref().map_or(("", ""), |inviter| {
        (
            inviter.username.as_deref().unwrap_or(&inviter.name),
            inviter.avatar.as_str(),
        )
    });
    let uses = if invite.max_uses > 0 {
        format!("{}/{}", invite.uses, invite.max_uses)
    } else {
        invite.uses.to_string()
    };
    let cell = |words: String, share: f32| {
        text(words)
            .font(type_::SMALL)
            .color(look.secondary.alpha(alpha))
            .grow(share)
            .w(0.0)
            .truncate()
    };
    let code = invite.code.clone();
    let place = if w.compact() {
        format!("{} · {}", invite.channel, invite.code)
    } else {
        invite.channel.clone()
    };
    let ends = cell(countdown(invite.expires, now), 1.5);
    let cells = if w.compact() {
        vec![ends]
    } else {
        vec![cell(invite.code.clone(), 2.0), cell(uses, 1.0), ends]
    };
    row()
        .key(format!("server-settings/invite/{}", invite.code))
        .w_full()
        .h(52.0)
        .px(8.0)
        .gap(10.0)
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .child(
            row()
                .grow(3.0)
                .w(0.0)
                .gap(10.0)
                .items_center()
                .child(avatar(
                    w,
                    Some(face).filter(|url| !url.is_empty()),
                    inviter,
                    32.0,
                    None,
                    look.chat,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(inviter.to_owned())
                                .font(type_::NAME)
                                .color(look.text.alpha(alpha))
                                .truncate(),
                        )
                        .child(
                            text(place)
                                .font(type_::SMALL)
                                .color(look.secondary.alpha(alpha))
                                .truncate(),
                        ),
                ),
        )
        .children(cells)
        .child(row().min_w(REVOKE_WIDTH).justify_end().child(small_button(
            look,
            format!("server-settings/invite/{}/revoke", invite.code),
            tr("Revoke"),
            Kind::Plain,
            move |w| {
                w.dispatch(Action::Settings(SettingsAction::Invites(
                    InviteInput::Revoke(code.clone()),
                )));
            },
        )))
}

/// Security Actions: how long, and whether invites and DMs pause.
pub fn security_dialog(w: &Window, page: &InvitesPage) -> El {
    let look = &w.look;
    let Some(draft) = page.security.as_ref() else {
        return el();
    };
    let ready = !draft.saving;
    let hours = form::dropdown(
        w,
        Drop::PauseHours,
        PAUSES.iter().map(|name| tr(name).to_owned()).collect(),
        PAUSE_HOURS
            .iter()
            .position(|hours| *hours == draft.hours)
            .unwrap_or(1),
        PAUSE_HOURS
            .iter()
            .map(|hours| {
                form::act(InviteInput::Hours(*hours), |value| {
                    Action::Settings(SettingsAction::Invites(value))
                })
            })
            .collect(),
        ready,
    );
    let mut body = col()
        .key("server-settings/security")
        .w(w.card_width(460.0))
        .max_w_full()
        .padding(20.0)
        .gap(14.0)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(text(tr("Security Actions")).font(type_::TITLE).color(look.text))
        .child(hours)
        .child(form::switch(
            look,
            "server-settings/security/invites",
            tr("Pause Invites"),
            Some(tr(
                "Temporarily stop new members from joining this server via invite or vanity links.",
            )),
            draft.invites,
            ready.then(|| form::act(InviteInput::PauseInvites, |value| Action::Settings(SettingsAction::Invites(value)))),
        ))
        .child(form::switch(
            look,
            "server-settings/security/dms",
            tr("Pause DMs"),
            Some(tr(
                "Temporarily stop new direct messages from being sent between members in your server. Friends can still DM each other, moderators can still DM members, and your Apps can still DM members.",
            )),
            draft.dms,
            ready.then(|| form::act(InviteInput::PauseDms, |value| Action::Settings(SettingsAction::Invites(value)))),
        ));
    if let Some(error) = &draft.error {
        body = body.child(form::error(look, error));
    }
    let save = if draft.saving {
        tr("Saving...")
    } else {
        tr("Save")
    };
    let mut row_of = row()
        .w_full()
        .gap(8.0)
        .child(el().grow(1.0))
        .child(small_button(
            look,
            "server-settings/security/cancel",
            tr("Cancel"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Invites(
                    InviteInput::CloseSecurity,
                )));
            },
        ));
    if ready && draft.changed() {
        row_of = row_of.child(small_button(
            look,
            "server-settings/security/save",
            save,
            Kind::Primary,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::Invites(
                    InviteInput::SaveSecurity,
                )));
            },
        ));
    }
    super::over(look, body.child(row_of))
}

/// An invite's time left as its countdown shows it: "01:02:03:04", the days
/// only when there are some; "∞" for never.
fn countdown(expires: Option<u64>, now: u64) -> String {
    let Some(expires) = expires else {
        return "∞".to_owned();
    };
    let left = expires.saturating_sub(now);
    let (days, hours, minutes, seconds) =
        (left / 86_400, left / 3_600 % 24, left / 60 % 60, left % 60);
    if days > 0 {
        format!("{days:02}:{hours:02}:{minutes:02}:{seconds:02}")
    } else {
        format!("{hours:02}:{minutes:02}:{seconds:02}")
    }
}
