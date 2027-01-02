//! Invites, with Discord's words: the server's invites counting down, each
//! copied or revoked from its row, in two lists where the page is wide
//! enough, and Security Actions' pause of invites and DMs.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{
    Action, InviteInput, InvitesPage, PAUSE_HOURS, ServerSettings, SettingsAction, SettingsPage,
};
use icebreak_model::chat::{Permission, ServerRole};
use icebreak_protocol::chat::ServerInvite;
use icebreak_text::{
    clock,
    i18n::{later, tr},
};
use rune::{El, GrowthSpec, col, el, row, text};

use super::{Drop, chips};
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    icons,
    look::type_,
    sheet,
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

/// Invites: Pause or Enable Invites and Create Invite Link, then the
/// invites, each counting down to when it expires, with Copy and Revoke;
/// dimmed while invites are paused.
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
            if paused { Kind::Primary } else { Kind::Danger },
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
    let room = sheet::wide_room(w);
    // Side by side once two lists have room for every column.
    let across = chips::across(room, TWO_UP, BETWEEN).min(2);
    let width = (room - (across - 1) as f32 * BETWEEN) / across as f32;
    let columns = Columns::of(width);
    if !w.compact() {
        let mut heads = row().w_full().gap(BETWEEN);
        for _ in 0..across.min(page.invites.len()) {
            heads = heads.child(headings(w, &columns).w(width));
        }
        parts = parts.child(heads);
    }
    let roles = std::rc::Rc::new(app.server_roles(&core.server));
    let ids = page.invites.iter().step_by(across);
    let keys: Vec<String> = ids.map(|invite| invite.code.clone()).collect();
    parts.child(
        col()
            .key("server-settings/invites")
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                keys.len(),
                ROW,
                move |_: &Window, at| keys[at].clone().into(),
                move |w: &Window, at| {
                    let Some(page) = self::page(w) else {
                        return el();
                    };
                    let now = clock::now_ms() / 1000;
                    let paused = page.paused(now);
                    row().w_full().gap(BETWEEN).children(
                        page.invites
                            .iter()
                            .skip(at * across)
                            .take(across)
                            .map(|invite| {
                                invite_row(w, invite, &roles, &columns, paused, now).w(width)
                            }),
                    )
                },
            ),
    )
}

/// The open Invites.
fn page(w: &Window) -> Option<&InvitesPage> {
    match &w.client.state().server_settings.as_ref()?.page {
        Some(SettingsPage::Invites(page)) => Some(page),
        _ => None,
    }
}

/// An invite's row, and the room between two lists side by side and the
/// least each needs.
const ROW: f32 = 54.0;
const BETWEEN: f32 = 40.0;
const TWO_UP: f32 = 1050.0;
/// The room between columns, a row's side margins, and its buttons.
const GAP: f32 = 12.0;
const SIDE: f32 = 8.0;
const BUTTONS: f32 = 70.0;

/// The columns' widths; 0 leaves one out. The inviter takes what's left.
struct Columns {
    code: f32,
    uses: f32,
    expires: f32,
    created: f32,
    roles: f32,
}

impl Columns {
    fn of(width: f32) -> Self {
        let full = width >= 1000.0;
        Self {
            code: if full { 170.0 } else { 120.0 },
            uses: if full { 80.0 } else { 60.0 },
            expires: if full { 130.0 } else { 110.0 },
            created: if full { 150.0 } else { 0.0 },
            roles: if full { width * 0.24 } else { 150.0 },
        }
    }
}

fn headings(w: &Window, columns: &Columns) -> El {
    let look = &w.look;
    let head = |words: &str| {
        text(words.to_owned())
            .font(type_::HEADING)
            .color(look.secondary)
            .truncate()
    };
    let mut line = row()
        .h(32.0)
        .px(SIDE)
        .gap(GAP)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], look.line)
        .child(head(tr("Inviter")).grow(1.0).w(0.0))
        .child(head(tr("Invite Code")).w(columns.code))
        .child(head(tr("Uses")).w(columns.uses))
        .child(head(tr("Expires")).w(columns.expires));
    if columns.created > 0.0 {
        line = line.child(head(tr("Created")).w(columns.created));
    }
    line.child(head(tr("Roles")).w(columns.roles))
        .child(el().w(BUTTONS))
}

/// An invite: who made it and to where, its code, uses, countdown and
/// roles, Copy and Revoke. A phone's row has the code under the name, by the
/// channel, and no uses or roles.
fn invite_row(
    w: &Window,
    invite: &ServerInvite,
    roles: &[ServerRole],
    columns: &Columns,
    paused: bool,
    now: u64,
) -> El {
    let look = &w.look;
    // Dimmed while paused, and still read easily.
    let (ink, second) = if paused {
        (look.muted, look.muted)
    } else {
        (look.text, look.secondary)
    };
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
    let cell = |words: String, width: f32| {
        text(words)
            .font(type_::CONTEXT)
            .color(ink)
            .w(width)
            .truncate()
    };
    let mut place = invite.channel.clone();
    if w.compact() {
        place = format!("{place} · {}", invite.code);
    }
    if invite.temporary {
        place = format!("{place} · {}", tr("Temporary"));
    }
    let who = row()
        .grow(1.0)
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
                        .color(ink)
                        .truncate(),
                )
                .child(text(place).font(type_::SMALL).color(second).truncate()),
        );
    let link = format!("https://discord.gg/{}", invite.code);
    let revoked = invite.code.clone();
    let buttons = row()
        .w(BUTTONS)
        .gap(8.0)
        .justify_end()
        .child(
            row()
                .key(format!("server-settings/invite/{}/copy", invite.code))
                .role("button")
                .label(tr("Copy invite link"))
                .help(tr("Copy invite link"))
                .focusable(true)
                .size(30.0, 30.0)
                .center()
                .radius(6.0)
                .fill(look.button())
                .hover(look.lift(look.button()))
                .child(icons::draw(&icons::COPY, 16.0, look.text))
                .on_press(move |_: &mut Window, tx: &mut rune::Tx| tx.copy(link.clone())),
        )
        .child(icons::icon_button(
            look,
            format!("server-settings/invite/{}/revoke", invite.code),
            &icons::X,
            tr("Revoke invite"),
            Kind::Danger,
            move |w| {
                w.dispatch(Action::Settings(SettingsAction::Invites(
                    InviteInput::Revoke(revoked.clone()),
                )));
            },
        ));
    let ends = countdown(invite.expires, now);
    let line = row()
        .key(format!("server-settings/invite/{}", invite.code))
        .h(ROW)
        .px(SIDE)
        .gap(GAP)
        .items_center()
        .radius(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], look.line)
        .hover(look.hover)
        .child(who);
    if w.compact() {
        return line.child(cell(ends, 86.0)).child(buttons);
    }
    let mut line = line
        .child(cell(invite.code.clone(), columns.code).selectable(true))
        .child(cell(uses, columns.uses))
        .child(cell(ends, columns.expires));
    if columns.created > 0.0 {
        line = line.child(cell(clock::day(invite.created), columns.created));
    }
    let held: Vec<&ServerRole> = roles
        .iter()
        .filter(|role| invite.roles.contains(&role.id))
        .collect();
    line.child(
        row()
            .w(columns.roles)
            .child(chips::roles(look, &held, columns.roles)),
    )
    .child(buttons)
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
