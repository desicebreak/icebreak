//! The sidebar beside the rail: the open server's channels under their
//! categories, or the DM list, and the account's card at its foot
//! (docs/client/navigation.md). Rows are virtualized, so a server with
//! hundreds of channels builds only those in view.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, Navigation, OverlayAction, PlaceAction};
use icebreak_model::chat::ChatRoom;
use icebreak_rune_kit::icons;
use icebreak_rune_kit::theme_art::WindowThemeArt;
use icebreak_rune_people::menu::place::WindowMenuPlace;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::row_drag::WindowPluginsRowDrag;
use icebreak_text::i18n::{fill, tr};
use rune::{El, GrowthSpec, ScrollSpec, col, el, row, text};

use icebreak_rune_kit::widgets::{count_pill, initials, line};
use icebreak_rune_kit::{
    lists::Row,
    look::{Look, type_},
    window::Window,
};
use icebreak_rune_plugins_ui::look::{Part, Sized};

pub const WIDTH: f32 = 304.0;
pub(super) const ROW: f32 = 34.0;

/// A row's height: a plugin's while one sets it (`channel-row-height`).
fn row_height(w: &Window) -> f32 {
    w.plugin_size(Sized::ChannelRow).unwrap_or(
        if w.client.state().navigation == Navigation::DirectMessages {
            40.0
        } else {
            ROW
        },
    )
}

pub fn view(w: &Window) -> El {
    if w.plugin_hides(Part::Sidebar) {
        return el().key("sidebar").w(0.0).h_full();
    }
    let row_h = row_height(w);
    let look = &w.look;
    let state = w.client.state();
    let mut header = row().key("sidebar/header").w_full().h(49.0).items_center();
    header = if state.navigation == Navigation::DirectMessages {
        header.px(8.0).child(super::sidebar_top::search(w))
    } else {
        let title = match &state.navigation {
            Navigation::Server(id) => state
                .servers
                .iter()
                .find(|server| server.id == *id)
                .map_or("", |server| server.name.as_str()),
            _ => tr("Favorites"),
        };
        header.px(16.0).gap(8.0).child(
            text(title)
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
    };
    if matches!(state.navigation, Navigation::Server(_)) {
        if let Navigation::Server(id) = &state.navigation
            && let Some(invite) = super::sidebar_top::invite_button(w, id)
        {
            header = header.child(invite);
        }
        header = header.child(
            row()
                .key("server/menu-toggle")
                .role("button")
                .label("Server Menu")
                .focusable(true)
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(look.hover)
                .on_press(|w: &mut Window| {
                    w.servers_ui.server_menu_open = !w.servers_ui.server_menu_open;
                })
                .child(rune::icon(&icons::CHEVRON_DOWN, 18.0).color(look.secondary)),
        );
    }
    if let Navigation::Server(server_id) = &state.navigation {
        let server_id = server_id.clone();
        header = header.on_secondary_press(move |w: &mut Window, at, _| {
            w.open_place_menu(&server_id, (at.x, at.y), true);
        });
    }
    let count = w.lists.rows.len();
    let rows = col()
        .key("sidebar/rows")
        .w_full()
        .px(8.0)
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            row_h,
            |w: &Window, index| match w.lists.rows.get(index) {
                Some(Row::Room(room)) => room.id.as_str().into(),
                Some(Row::Heading(heading)) => format!("heading/{heading}").into(),
                Some(Row::Category(_, id)) => format!("category/{id}").into(),
                Some(Row::Empty(_)) => "empty".into(),
                Some(Row::VoiceToggle(_)) => "voice-toggle".into(),
                None => "".into(),
            },
            move |w: &Window, index| match w.lists.rows.get(index) {
                Some(Row::Heading(heading)) => heading_row(&w.look, heading, row_h),
                Some(Row::Category(heading, _)) => {
                    super::arrange::arm(w, heading_row(&w.look, heading, row_h), index)
                }
                Some(Row::Room(room)) => room_row(w, room, index),
                Some(Row::Empty(words)) => empty_row(&w.look, words, row_h),
                Some(Row::VoiceToggle(open)) => voice_toggle(w, *open),
                None => el(),
            },
        )
        .on_visible_rows(Window::sidebar_visible);
    let list = col()
        .key("sidebar/list")
        .pt(6.0)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(rows);
    let mut sidebar = col()
        .key("sidebar")
        .w(w.sidebar_width(w.plugin_size(Sized::SidebarWidth).unwrap_or(WIDTH)))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .children(w.art_under(icebreak_themes::themes::package::art::ArtSurface::Sidebar))
        .child(header)
        .child(line(look));
    if let Some(banner) = icebreak_rune_plugins_ui::plugin_sidebar_banner(w) {
        sidebar = sidebar.child(
            col()
                .key("plugin-slot/sidebar-banner")
                .w_full()
                .px(8.0)
                .pt(6.0)
                .child(banner),
        );
    }
    if let Navigation::Server(server_id) = &state.navigation
        && state.discord().online
        && state
            .servers
            .iter()
            .any(|s| s.id == *server_id && s.community)
    {
        let active = state.browse.is_some();
        sidebar = sidebar.child(
            col().w_full().px(8.0).pt(6.0).child(
                row()
                    .key("sidebar/browse")
                    .role("button")
                    .label(tr("Browse channels"))
                    .focusable(true)
                    .w_full()
                    .h(row_h - 2.0)
                    .px(8.0)
                    .items_center()
                    .radius(6.0)
                    .fill(if active { look.active } else { look.sidebar })
                    .hover(look.hover)
                    .on_press(|w: &mut Window| {
                        w.dispatch(Action::Overlay(OverlayAction::BrowseChannels));
                    })
                    .child(
                        text(tr("Browse channels"))
                            .font(if active { type_::NAME } else { type_::ROW })
                            .color(if active { look.text } else { look.muted })
                            .truncate(),
                    ),
            ),
        );
    }
    if let Some(top) = super::sidebar_top::server_top(w) {
        sidebar = sidebar.child(top);
    }
    if state.navigation == Navigation::DirectMessages {
        let screen = state
            .selected
            .is_none()
            .then_some(state.dm_screen)
            .flatten();
        let pending = icebreak_rune_people::requests::waiting(state) as u64;
        let nav_row = |key: &str, label: &str, target: icebreak_app_state::DmScreen, badge: u64| {
            let active = screen == Some(target);
            let ink = if active { look.text } else { look.secondary };
            let icon = if target == icebreak_app_state::DmScreen::Friends {
                &icons::USERS
            } else {
                &icons::INBOX
            };
            let mut r = row()
                .key(key)
                .role("button")
                .label(label)
                .focusable(true)
                .w_full()
                .h(row_h - 2.0)
                .px(8.0)
                .gap(8.0)
                .items_center()
                .radius(6.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(target)));
                })
                .child(icons::draw(icon, 20.0, ink))
                .child(
                    text(label)
                        .font(rune::TextStyle::new(16.0, 500.0))
                        .color(ink)
                        .grow(1.0)
                        .truncate(),
                );
            if active {
                r = r.fill(look.active);
            }
            if badge > 0 {
                r = r.child(count_pill(look, badge));
            }
            r
        };
        sidebar = sidebar.child(
            col()
                .w_full()
                .px(8.0)
                .py(6.0)
                .gap(2.0)
                .child(nav_row(
                    "dm/friends",
                    tr("Friends"),
                    icebreak_app_state::DmScreen::Friends,
                    0,
                ))
                .child(nav_row(
                    "dm/requests",
                    tr("Requests"),
                    icebreak_app_state::DmScreen::Requests,
                    pending,
                ))
                .child(
                    row()
                        .w_full()
                        .h(32.0)
                        .items_center()
                        .px(8.0)
                        .child(
                            text(tr("Direct Messages"))
                                .font(type_::ROW)
                                .color(look.secondary)
                                .grow(1.0)
                                .truncate(),
                        )
                        .child(
                            row()
                                .key("dm/new")
                                .role("button")
                                .label("New DM")
                                .focusable(true)
                                .size(28.0, 28.0)
                                .center()
                                .radius(6.0)
                                .hover(look.hover)
                                .on_press(|w: &mut Window| w.dispatch(Action::OpenNewDm))
                                .child(text("+").font(type_::TITLE).color(look.secondary)),
                        ),
                ),
        );
    }
    sidebar = sidebar.child(list);
    if let Some(dock) = icebreak_rune_calls::voice::dock(w) {
        sidebar = sidebar.child(dock);
    }
    if w.plugin_hides(Part::AccountPanel) || super::account::shared(w) {
        return sidebar;
    }
    sidebar.child(super::account::bar(w))
}

fn heading_row(look: &Look, heading: &str, row_h: f32) -> El {
    row()
        .w_full()
        .h(row_h)
        .px(8.0)
        .pt(12.0)
        .items_center()
        .child(
            text(heading.to_owned())
                .font(rune::TextStyle::new(14.0, 500.0))
                .color(look.muted)
                .truncate(),
        )
}

fn room_row(w: &Window, room: &ChatRoom, index: usize) -> El {
    let look = &w.look;
    let row_h = row_height(w);
    let state = w.client.state();
    let open = state.selected.as_deref() == Some(room.id.as_str());
    let unread = room.unread > 0 && !room.muted;
    let ink = if open || unread {
        look.text
    } else if room.muted {
        look.faint
    } else {
        look.muted
    };
    let lead = if room.direct {
        if let Some(picture) = w.icon(room.avatar.as_deref(), 32.0, 16.0) {
            picture
        } else if let Some(group) = &room.group_avatars {
            icebreak_rune_kit::widgets::group_avatar(w, group, 32.0, look.sidebar)
        } else {
            initials(look, &room.name, 32.0)
        }
    } else {
        el().w(20.0).center().child(icons::draw(
            if room.voice {
                &icons::VOICE
            } else if room.forum {
                &icons::FORUM
            } else {
                &icons::HASH
            },
            20.0,
            ink,
        ))
    };
    let id = room.id.clone();
    let in_call = state.voice.active() && state.voice.room.as_deref() == Some(room.id.as_str());
    let occupants = if in_call {
        state.voice.participants.len()
    } else {
        room.people.len()
    };
    let menu_id = room.id.clone();
    let mut item = row()
        .key("row")
        .role("button")
        .label(room.name.as_str())
        .focusable(true)
        .w_full()
        .h(row_h - 2.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| w.dispatch(Action::SelectRoom(id.clone())))
        .on_secondary_press(move |w: &mut Window, at, _| {
            w.open_place_menu(&menu_id, (at.x, at.y), false);
        })
        .child(lead)
        .child(
            text(room.name.clone())
                .font(rune::TextStyle::new(
                    16.0,
                    if unread { 600.0 } else { 500.0 },
                ))
                .color(ink)
                .grow(1.0)
                .truncate(),
        );
    if open {
        item = item.fill(look.active);
    }
    if room.official {
        item = item.help(tr("Official Discord Message")).child(
            el().px(4.0)
                .h(16.0)
                .radius(4.0)
                .fill(look.accent)
                .center()
                .child(
                    text(tr("OFFICIAL"))
                        .font(type_::SMALL)
                        .color(look.on_accent),
                ),
        );
    }
    if room.direct
        && room.person.is_none()
        && room
            .capabilities
            .contains(icebreak_model::capability::Capability::GroupDms)
    {
        item = item.child(
            text(fill(tr("{} members"), &[&room.members]))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    // Wave, which Discord offers in a DM nobody has written in yet.
    if let Some(user) = room
        .person
        .clone()
        .filter(|_| room.direct && room.empty && !room.request)
    {
        item = item.child(
            row()
                .key("row/wave")
                .role("button")
                .label(tr("Wave"))
                .focusable(true)
                .h(24.0)
                .px(8.0)
                .center()
                .radius(4.0)
                .fill(look.accent)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::MessageFromProfile {
                        user: user.clone(),
                        text: "\u{1F44B}".to_owned(),
                    });
                })
                .child(text(tr("Wave")).font(type_::SMALL).color(look.on_accent)),
        );
    }
    // Discord's invite button on the open channel's row, for one who may
    // invite.
    if open
        && !room.direct
        && room.parent.is_none()
        && let icebreak_app_state::Navigation::Server(server) = &state.navigation
        && w.client
            .app
            .header_choices(server)
            .contains(&icebreak_app_state::MenuChoice::Invite)
    {
        let place = room.id.clone();
        item = item.child(
            row()
                .key("row/invite")
                .role("button")
                .label(tr("Create invite"))
                .focusable(true)
                .size(24.0, 24.0)
                .center()
                .radius(4.0)
                .hover(look.hover)
                .help(tr("Create invite"))
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::OpenInvite(place.clone())));
                })
                .child(rune::icon(&icons::USER, 14.0).color(look.secondary)),
        );
    }
    if room.voice && !room.people.is_empty() {
        item = icebreak_rune_calls::call::roster::mark(item, room);
    }
    item = super::peek::track(w, item, &room.id);
    if room.voice && occupants > 0 {
        item = item.child(
            text(occupants.to_string())
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    if room.mentions > 0 {
        item = item.child(count_pill(look, room.mentions));
    }
    el().w_full()
        .h(row_h)
        // A plugin that takes row drags picks the row up in place of the
        // sidebar's own arranging.
        .child(w.plugin_row_drag(super::arrange::arm(w, item, index), &room.id))
}

/// What the list says when it has no rows.
fn empty_row(look: &Look, words: &str, row_h: f32) -> El {
    el().w_full().h(row_h).px(8.0).child(
        text(words.to_owned())
            .font(type_::SMALL)
            .color(look.muted)
            .w_full()
            .wrap(),
    )
}

/// Show All, or Hide Voice Channels while they all show.
fn voice_toggle(w: &Window, open: bool) -> El {
    let look = &w.look;
    let row_h = row_height(w);
    let label = if open {
        tr("Hide Voice Channels")
    } else {
        tr("Show All")
    };
    el().w_full().h(row_h).child(
        row()
            .key("sidebar/voice-toggle")
            .role("button")
            .label(label)
            .focusable(true)
            .w_full()
            .h(row_h - 2.0)
            .px(8.0)
            .gap(8.0)
            .items_center()
            .radius(6.0)
            .fill(look.raised)
            .hover(look.hover)
            .on_press(|w: &mut Window| {
                let Navigation::Server(id) = w.client.state().navigation.clone() else {
                    return;
                };
                let all = &mut w.areas.server_admin.voice_all;
                if !all.remove(&id) {
                    all.insert(id);
                }
            })
            .child(rune::icon(&icons::VOICE, 16.0).color(look.muted))
            .child(text(label).font(type_::ROW).color(look.text)),
    )
}
