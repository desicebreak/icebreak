//! The sidebar's top beyond the title: a server's boost goal and its Events
//! and Server Boosts rows, the DMs' filter and the Invite people button.

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, Navigation, OverlayAction, PlaceAction};
use icebreak_model::{
    chat::{ChatServer, Permission},
    ids,
};
use icebreak_rune_kit::icons;
use icebreak_text::{
    clock,
    i18n::{fill, tr},
};
use rune::{Align, El, col, el, row, text, text_input};

use super::channels::WIDTH;
use icebreak_rune_kit::{
    look::{rgb, type_},
    times::WindowTimes,
    window::Window,
};
use icebreak_rune_plugins_ui::look::Sized;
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

/// Discord's badge before the name of a verified, a Community or a boosted
/// server: pink once it's boosted, which its tip says with the level.
pub fn badge(w: &Window, id: &str) -> Option<El> {
    let server = w.client.state().servers.iter().find(|s| s.id == id)?;
    let level = server.premium_tier;
    let (icon, key, what) = if server.verified {
        (&icons::VERIFIED, "server/verified", tr("Verified server"))
    } else if server.community {
        (
            &icons::COMMUNITY,
            "server/community",
            tr("Community server"),
        )
    } else if level.is_some() {
        (&icons::SCALLOP, "server/boosted", "")
    } else {
        return None;
    };
    let boosted = level.map(|level| fill(tr("Boost level {}"), &[&level]));
    let tip = match boosted {
        Some(boosted) if what.is_empty() => boosted,
        Some(boosted) => format!("{what} · {boosted}"),
        None => what.to_owned(),
    };
    let ink = if level.is_some() {
        rgb(PINK)
    } else {
        w.look.text
    };
    // A server with no badge of its own has the level written in its scallop.
    let number = level.filter(|_| key == "server/boosted").map(|level| {
        row().size(18.0, 18.0).absolute(0.0, 0.0).center().child(
            text(level.to_string())
                .font(rune::TextStyle::new(11.0, 800.0))
                .color(w.look.sidebar),
        )
    });
    Some(
        el().key(key)
            .ml(4.0)
            .label(tip.as_str())
            .help(tip)
            .size(18.0, 18.0)
            .child(icons::draw(icon, 18.0, ink))
            .children(number),
    )
}

/// Everything under the header the open server adds: the boost goal, then
/// the Events, Channels & Roles (or Browse Channels) and Server Boosts rows
/// it shows, and the line Discord draws under them.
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
    if let Some(boosts) = server.boosts.filter(|_| w.prefs.flag("boost_goal", true)) {
        top = top.child(boost_goal(w, boosts).mb(6.0));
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
        // With onboarding, its page changes the roles picked there too.
        let words = if server.onboarding {
            tr("Channels & Roles")
        } else {
            tr("Browse Channels")
        };
        top = top.child(link(
            w,
            "sidebar/browse",
            &icons::LIST_SEARCH,
            words,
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

/// The scheduled events a server has, under its Events row, each with when
/// and where; one opens its card. Who may adds another.
fn events_list(w: &Window, server: &ChatServer) -> El {
    let look = &w.look;
    // Under the row's words, past its icon.
    let mut list = col().w_full().pl(26.0).pt(2.0).pb(6.0).gap(2.0);
    if server.events.is_empty() {
        list = list.child(
            text(tr("No upcoming events"))
                .font(type_::SMALL)
                .color(look.muted)
                .px(8.0)
                .py(4.0),
        );
    }
    let now = clock::now_ms() / 1000;
    let guild = ids::split_server(&server.id).unwrap_or_default();
    for event in &server.events {
        let when = match u64::try_from(event.start) {
            Ok(_) if event.active => tr("Happening now").to_owned(),
            Ok(start) => clock::event(start, None, now, w.twelve_hour()),
            Err(_) => String::new(),
        };
        let line = match &event.location {
            Some(place) => format!("{when} · {place}"),
            None => when,
        };
        let (guild, id) = (guild.to_owned(), event.id.clone());
        list = list.child(
            col()
                .key(format!("sidebar/event/{}", event.id))
                .role("button")
                .label(&event.name)
                .focusable(true)
                .w_full()
                .px(8.0)
                .py(4.0)
                .radius(6.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::OpenEventLink {
                        guild: guild.clone(),
                        event: id.clone(),
                    }));
                })
                .child(
                    text(event.name.clone())
                        .font(type_::ROW)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(line)
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate(),
                ),
        );
    }
    if w.client.state().discord().online && w.client.app.may(&server.id, Permission::CreateEvents) {
        let id = server.id.clone();
        list = list.child(
            row()
                .key("sidebar/new-event")
                .role("button")
                .label(tr("Create Event"))
                .focusable(true)
                .w_full()
                .h(28.0)
                .px(8.0)
                .gap(6.0)
                .items_center()
                .radius(6.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::OpenNewEvent(id.clone())));
                })
                .child(icons::draw(&icons::ADD, 14.0, look.secondary))
                .child(
                    text(tr("Create Event"))
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate(),
                ),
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
/// of the goal's boosts. It opens the Server Boosts dialog, which says what
/// the server has.
fn boost_goal(w: &Window, boosts: u32) -> El {
    let look = &w.look;
    let share = (boosts as f32 / BOOST_GOAL as f32).clamp(0.0, 1.0);
    let inner = PILL - 4.0;
    // Inside the sidebar's padding and its frame.
    let shown = w.sidebar_width(w.plugin_size(Sized::SidebarWidth).unwrap_or(WIDTH));
    let width = shown - 18.0;
    let count = fill(tr("{0}/{1} Boosts"), &[&boosts, &BOOST_GOAL]);
    let narrow = width < 200.0;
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
        .role("button")
        .label(format!("{}: {count}", tr("Boost Goal")))
        .help(tr("Server Boosts"))
        .focusable(true)
        .on_press(|w: &mut Window| w.areas.server_admin.boosts_open = true)
        .w(width)
        .h(PILL)
        .radius(PILL / 2.0)
        .fill(look.field)
        .border(1.0, look.line)
        .hover(look.hover)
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
                    text(if narrow {
                        format!("{boosts}/{BOOST_GOAL}")
                    } else {
                        count
                    })
                    .font(type_::SMALL)
                    .color(look.secondary),
                )
                .children(
                    (!narrow).then(|| icons::draw(&icons::CHEVRON_RIGHT, 14.0, look.secondary)),
                ),
        )
}
