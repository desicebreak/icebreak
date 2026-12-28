//! Cards that open over the window at what was clicked: a role mentioned in
//! a message (who Icebreak knows has it), and a mutual server a profile lists
//! (what it is, and Go to server), and an emoji or a sticker
//! ([`crate::emoji_card`]). Each closes on Escape or a click outside;
//! what they show is the core's.

use icebreak_app_state::{Action, Navigation, OverlayAction};
use icebreak_model::chat::ProfileServer;
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, Side, col, el, row, text};

use crate::widgets::initials;
use crate::{
    look::{rgb, type_},
    motion,
    window::Window,
};

const ROLE_WIDTH: f32 = 260.0;
const ROLE_LIST: f32 = 320.0;
const ROLE_ROW: f32 = 40.0;
const SERVER_WIDTH: f32 = 300.0;
const SERVER_BANNER: f32 = 90.0;
const SERVER_ICON: f32 = 64.0;

pub trait WindowInfoCards {
    /// A role mention clicked at `at`: its card there.
    #[allow(
        dead_code,
        reason = "a role mention in a message opens it as the timeline ports"
    )]
    fn show_role(&mut self, role: String, at: (f32, f32));
    /// A mutual server of the open profile clicked at `at`: its card there.
    #[allow(
        dead_code,
        reason = "the profile's mutual servers open it as they port"
    )]
    fn show_server_card(&mut self, server: String, at: (f32, f32));
    /// Lets go of the cards whose subject went, so they don't hold the keys.
    fn sync_info_cards(&mut self) -> bool;
}

impl WindowInfoCards for Window {
    #[allow(
        dead_code,
        reason = "a role mention in a message opens it as the timeline ports"
    )]
    fn show_role(&mut self, role: String, at: (f32, f32)) {
        self.dispatch(Action::ShowRole(role));
        self.areas.menus.role_at = Some((at.0 + 8.0, at.1 - 8.0));
    }

    #[allow(
        dead_code,
        reason = "the profile's mutual servers open it as they port"
    )]
    fn show_server_card(&mut self, server: String, at: (f32, f32)) {
        self.areas.menus.server_card = Some((server, (at.0 + 8.0, at.1 - 8.0)));
    }

    fn sync_info_cards(&mut self) -> bool {
        let mut changed = crate::emoji_card::sync(self);
        let state = self.client.state();
        let ui = &mut self.areas.menus;
        if state.role.is_none() && ui.role_at.take().is_some() {
            changed = true;
        }
        if let Some((id, _)) = &ui.server_card
            && !state
                .profile
                .as_ref()
                .is_some_and(|view| view.profile.servers.iter().any(|server| server.id == *id))
        {
            ui.server_card = None;
            changed = true;
        }
        changed
    }
}

/// The cards that are open, over a layer that closes them on a click
/// outside.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    let ui = &w.areas.menus;
    if let Some(at) = ui.role_at
        && let Some(card) = role_card(w, at)
    {
        out.push(layer("card/role", card, |w| {
            w.areas.menus.role_at = None;
            w.dispatch(Action::CloseRole);
        }));
    }
    if let Some((id, at)) = &ui.server_card
        && let Some(server) = w
            .client
            .state()
            .profile
            .as_ref()
            .and_then(|view| view.profile.servers.iter().find(|server| server.id == *id))
    {
        out.push(layer("card/server", server_card(w, server, *at), |w| {
            w.areas.menus.server_card = None;
        }));
    }
    if let Some(open) = &ui.emoji_card
        && let Some(card) = crate::emoji_card::view(w, open)
    {
        out.push(layer("card/emoji", card, |w| {
            w.areas.menus.emoji_card = None;
        }));
    }
}

/// Closes the card on Escape.
pub fn escape(w: &mut Window) -> bool {
    if w.areas.menus.emoji_card.take().is_some() {
        return true;
    }
    if w.areas.menus.server_card.take().is_some() {
        return true;
    }
    if w.areas.menus.role_at.take().is_some() {
        w.dispatch(Action::CloseRole);
        return true;
    }
    false
}

fn layer(key: &str, card: El, close: fn(&mut Window)) -> El {
    motion::layer(
        el().key(key)
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key(format!("{key}/backdrop"))
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .on_press(close),
            )
            .child(card),
    )
}

fn role_card(w: &Window, at: (f32, f32)) -> Option<El> {
    let look = &w.look;
    let role = w.client.state().role.as_ref()?;
    let ink = role.color.map_or(look.muted, rgb);
    let mut card = col()
        .key("card/role/card")
        .w(ROLE_WIDTH)
        .padding(12.0)
        .gap(4.0)
        .radius(8.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(
            row()
                .gap(8.0)
                .items_center()
                .pb(4.0)
                .child(el().size(12.0, 12.0).radius(6.0).fill(ink))
                .child(
                    text(format!("@{}", role.name))
                        .font(type_::NAME)
                        .color(
                            role.color
                                .map_or(look.text, |color| look.name(color, look.raised)),
                        )
                        .truncate(),
                ),
        );
    let note = match &role.members {
        None => Some(tr("Loading...")),
        Some(members) if members.is_empty() => {
            Some(tr("Icebreak hasn't seen anyone with this role yet."))
        }
        Some(_) => None,
    };
    if let Some(note) = note {
        card = card.child(text(note).font(type_::SMALL).color(look.muted));
    }
    if let Some(members) = role.members.as_ref().filter(|members| !members.is_empty()) {
        let mut list = col().w_full();
        for member in members {
            let id = member.id.clone();
            list = list.child(
                row()
                    .key(format!("card/role/member/{}", member.id))
                    .role("button")
                    .label(member.name.as_str())
                    .focusable(true)
                    .w_full()
                    .h(ROLE_ROW)
                    .px(6.0)
                    .gap(10.0)
                    .items_center()
                    .radius(6.0)
                    .hover(look.hover)
                    .child(
                        w.icon(member.avatar.as_deref(), 28.0, 14.0)
                            .unwrap_or_else(|| initials(look, &member.name, 28.0)),
                    )
                    .child(
                        text(member.name.as_str())
                            .font(type_::NAME)
                            .color(
                                member
                                    .color
                                    .map_or(look.text, |color| look.name(color, look.raised)),
                            )
                            .truncate(),
                    )
                    .on_press(move |w: &mut Window| {
                        w.areas.menus.role_at = None;
                        w.dispatch(Action::CloseRole);
                        w.dispatch(Action::ShowProfile {
                            user: id.clone(),
                            large: false,
                        });
                    }),
            );
        }
        let tall = (members.len() as f32 * ROLE_ROW).min(ROLE_LIST);
        card = card.child(list.h(tall).min_h(0.0).scroll(ScrollSpec {
            stick_bottom: false,
        }));
    }
    Some(motion::menu(card).anchored_rect_fit(
        [at.0, at.1, 1.0, 1.0],
        Side::Right,
        Align::Start,
        0.0,
    ))
}

fn server_card(w: &Window, server: &ProfileServer, at: (f32, f32)) -> El {
    let look = &w.look;
    let banner = w
        .banner(server.banner.as_deref(), SERVER_BANNER)
        .unwrap_or_else(|| el().w_full().h(SERVER_BANNER).fill(look.raised));
    let icon = w
        .icon(server.icon.as_deref(), SERVER_ICON, 18.0)
        .unwrap_or_else(|| initials(look, &server.name, SERVER_ICON));
    let mut counts = row().gap(14.0);
    if let Some(members) = server.members {
        counts = counts.child(
            text(i18n::trn("{n} member", "{n} members", members as usize))
                .font(type_::SMALL)
                .color(look.secondary),
        );
    }
    counts = counts.child(
        text(i18n::trn("{n} channel", "{n} channels", server.channels))
            .font(type_::SMALL)
            .color(look.secondary),
    );
    let mut body = col().w_full().px(16.0).pb(16.0).gap(14.0).child(
        col()
            .gap(4.0)
            .child(
                text(server.name.as_str())
                    .font(type_::TITLE)
                    .color(look.text)
                    .truncate(),
            )
            .child(counts),
    );
    if let Some(nick) = &server.nick {
        body = body.child(
            col()
                .gap(4.0)
                .child(
                    text(tr("Their nickname"))
                        .font(type_::HEADING)
                        .color(look.muted),
                )
                .child(
                    text(nick.as_str())
                        .font(type_::ROW)
                        .color(look.text)
                        .truncate(),
                ),
        );
    }
    let id = server.id.clone();
    body = body.child(go_to(w, id));
    motion::menu(
        col()
            .key("card/server/card")
            .w(SERVER_WIDTH)
            .radius(12.0)
            .fill(look.sidebar)
            .border(1.0, look.line)
            .child(banner)
            .child(row().px(10.0).mt(-32.0).child(icon))
            .child(body),
    )
    .anchored_rect_fit([at.0, at.1, 1.0, 1.0], Side::Right, Align::Start, 0.0)
}

fn go_to(w: &Window, id: String) -> El {
    // A function item can't capture the id: the press closes over it.
    let look = &w.look;
    row()
        .key("card/server/go")
        .role("button")
        .label(tr("Go to server"))
        .focusable(true)
        .w_full()
        .h(36.0)
        .center()
        .radius(8.0)
        .fill(look.accent)
        .hover(look.lift(look.accent))
        .child(
            text(tr("Go to server"))
                .font(type_::ROW)
                .color(look.on_accent),
        )
        .on_press(move |w: &mut Window| {
            w.areas.menus.server_card = None;
            w.dispatch(Action::CloseProfile);
            w.dispatch(Action::Overlay(OverlayAction::Navigate(
                Navigation::Server(id.clone()),
            )));
        })
}
