//! The sidebar's top beyond the title: a server's boost goal and its Events
//! and Server Boosts rows, the DMs' filter and the Invite people button.

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, Navigation, OverlayAction, PlaceAction};
use icebreak_model::chat::{ChatServer, Permission};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, tr};
use rune::{Align, El, col, el, row, text, text_input};

use super::channels::WIDTH;
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};
use icebreak_rune_server_admin::boosts::PINK;

/// The boosts the goal counts to, as Discord's bar.
const BOOST_GOAL: u32 = 33;
const PILL: f32 = 26.0;

/// The DM list's search: its filter field, or with "Search DMs in the
/// quick switcher" (`dm_search_switcher`) Discord's Find or start a
/// conversation button, which opens the switcher Ctrl+K opens too.
pub fn search(w: &Window) -> El {
    if w.prefs.dm_search_switcher() {
        switcher_button(w)
    } else {
        filter(w)
    }
}

/// A button that looks like the filter and opens the quick switcher.
fn switcher_button(w: &Window) -> El {
    let look = &w.look;
    row()
        .key("sidebar/switcher")
        .role("button")
        .label(tr("Find or start a conversation"))
        .focusable(true)
        .w_full()
        .h(32.0)
        .px(8.0)
        .center()
        .radius(8.0)
        .fill(look.hover)
        .border(1., look.line)
        .hover(look.active)
        .on_press(|w: &mut Window| w.dispatch(Action::ToggleSwitcher))
        .child(
            text(tr("Find or start a conversation"))
                .font(rune::TextStyle::new(13., 600.))
                .color(look.text)
                .truncate(),
        )
}

/// The DM list's filter field.
fn filter(w: &Window) -> El {
    let look = &w.look;
    text_input(&w.areas.server_admin.filter, type_::SMALL)
        .key("sidebar/filter")
        .label(tr("Find a conversation"))
        .placeholder(tr("Find a conversation"), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(32.0)
        .px(8.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.areas.server_admin.filter)
}

/// The header's Invite people button, for a server this account may invite
/// to.
pub fn invite_button(w: &Window, server: &str) -> Option<El> {
    let look = &w.look;
    w.client
        .app
        .header_choices(server)
        .contains(&icebreak_app_state::MenuChoice::Invite)
        .then(|| {
            let id = server.to_owned();
            row()
                .key("sidebar/invite")
                .role("button")
                .label(tr("Invite people"))
                .focusable(true)
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(look.hover)
                .help(tr("Invite people"))
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::OpenInvite(id.clone())));
                })
                .child(rune::icon(&icons::USER_PLUS, 18.0).color(look.secondary))
        })
}

/// Discord's badge before the name of a verified or a Community server.
pub fn badge(w: &Window, id: &str) -> Option<El> {
    let server = w.client.state().servers.iter().find(|s| s.id == id)?;
    let (icon, key) = if server.verified {
        (&icons::VERIFIED, "server/verified")
    } else if server.community {
        (&icons::COMMUNITY, "server/community")
    } else {
        return None;
    };
    Some(icons::draw(icon, 18.0, w.look.text).key(key).ml(4.0))
}

/// Everything under the header the open server adds: the boost goal, then
/// the Events, Browse channels and Server Boosts rows it shows, and the line
/// Discord draws under them.
pub fn server_top(w: &Window) -> Option<El> {
    let Navigation::Server(id) = &w.client.state().navigation else {
        return None;
    };
    let server = w.client.state().servers.iter().find(|s| s.id == *id)?;
    let mut top = col()
        .key("sidebar/server-top")
        .w_full()
        .px(8.0)
        .pt(13.)
        .gap(2.0);
    let mut any = false;
    if let Some(boosts) = server.boosts {
        top = top.child(boost_goal(w, boosts));
        any = true;
    }
    let app = &w.client.app;
    let events = (!server.events.is_empty() || app.may(id, Permission::CreateEvents))
        .then_some(server.events.len());
    if let Some(count) = events {
        let label = match count {
            0 => tr("Events").to_owned(),
            1 => tr("1 Event").to_owned(),
            count => fill(tr("{} Events"), &[&count]),
        };
        let open = w.areas.server_admin.events_open;
        top = top.child(link(
            w,
            "sidebar/events",
            &icons::CALENDAR,
            &label,
            open,
            |w| {
                let ui = &mut w.areas.server_admin;
                ui.events_open = !ui.events_open;
            },
        ));
        if open {
            top = top.child(events_list(w, server));
        }
        any = true;
    }
    if server.community && w.client.state().discord().online {
        let open = w.client.state().browse.is_some();
        top = top.child(link(
            w,
            "sidebar/browse",
            &icons::LIST_SEARCH,
            tr("Browse channels"),
            open,
            |w| w.dispatch(Action::Overlay(OverlayAction::BrowseChannels)),
        ));
        any = true;
    }
    if server.discord && app.may(id, Permission::Administrator) {
        top = top.child(link(
            w,
            "sidebar/boosts",
            &icons::GEM,
            tr("Server Boosts"),
            w.areas.server_admin.boosts_open,
            |w| w.areas.server_admin.boosts_open = true,
        ));
        any = true;
    }
    any.then(|| {
        top.pb(7.0).child(
            row()
                .w_full()
                .px(8.0)
                .pt(9.0)
                .child(el().grow(1.0).h(1.0).fill(w.look.line)),
        )
    })
}

/// The scheduled events a server has, under its Events row.
fn events_list(w: &Window, server: &ChatServer) -> El {
    let look = &w.look;
    // Under the row's words, past its icon.
    let mut list = col().w_full().pl(34.0).pr(8.0).pt(2.0).pb(6.0).gap(4.0);
    if server.events.is_empty() {
        list = list.child(
            text(tr("No upcoming events"))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    for event in &server.events {
        let line = match &event.location {
            Some(place) => format!("{} · {place}", event.name),
            None => event.name.clone(),
        };
        list = list.child(
            text(line)
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate(),
        );
    }
    list
}

/// An Events or Server Boosts row, drawn as a channel row is.
fn link(
    w: &Window,
    key: &str,
    icon: &'static rune::Icon,
    label: &str,
    active: bool,
    press: fn(&mut Window),
) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .fill(if active { look.active } else { look.sidebar })
        .hover(look.hover)
        .on_press(press)
        .child(icons::draw(icon, 18.0, look.muted))
        .child(
            text(label.to_owned())
                .font(if active { type_::NAME } else { type_::ROW })
                .color(if active { look.text } else { look.muted })
                .grow(1.0)
                .truncate(),
        )
}

/// Discord's boost goal under the server's name: a pill whose pink fill is
/// the share of the goal the boosts reach, with "Boost Goal" and how many
/// of the goal's boosts.
fn boost_goal(w: &Window, boosts: u32) -> El {
    let look = &w.look;
    let share = (boosts as f32 / BOOST_GOAL as f32).clamp(0.0, 1.0);
    let inner = PILL - 4.0;
    let width = WIDTH - 16.0;
    let mut track = row().w(width - 4.0).h(inner);
    if share > 0.0 {
        track = track.child(
            el().grow(share)
                .h(inner)
                .radius(inner / 2.0)
                .fill(rgb(PINK).alpha(0.3)),
        );
    }
    if share < 1.0 {
        track = track.child(el().grow(1.0 - share));
    }
    el().key("sidebar/boost-goal")
        .w(width)
        .h(PILL)
        .radius(PILL / 2.0)
        .fill(look.field)
        .child(track.absolute(2.0, 2.0))
        .child(
            row()
                .w(width)
                .h(PILL)
                .px(8.0)
                .gap(6.0)
                .items_center()
                .absolute(0.0, 0.0)
                .child(
                    text(tr("Boost Goal"))
                        .font(type_::NAME)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    text(fill(tr("{0}/{1} Boosts"), &[&boosts, &BOOST_GOAL]))
                        .font(type_::SMALL)
                        .color(look.secondary),
                ),
        )
}
