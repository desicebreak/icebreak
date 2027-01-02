//! The sidebar beside the rail: the open server's channels under their
//! categories, or the DM list, and the account's card at its foot
//! (docs/client/navigation.md). Rows are virtualized, so a server with
//! hundreds of channels builds only those in view.

use icebreak_app_state::{Action, Ahead, Navigation};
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
use icebreak_text::i18n::{self, tr};
use rune::{El, GrowthSpec, ScrollSpec, col, el, row, text};

use icebreak_rune_kit::widgets::{count_pill, line, rows_to_come};
use icebreak_rune_kit::{
    lists::Row,
    look::{Look, type_},
    window::Window,
};
use icebreak_rune_plugins_ui::look::{Part, Sized};

pub(crate) mod category;
pub mod direct;
mod suggested;
mod voice_people;

pub const WIDTH: f32 = 304.0;
pub(super) const ROW: f32 = 34.0;

/// A row's height: a plugin's while one sets it (`channel-row-height`).
fn row_height(w: &Window) -> f32 {
    w.plugin_size(Sized::ChannelRow).unwrap_or(
        if w.client.state().navigation == Navigation::DirectMessages {
            44.0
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
    header = match &state.navigation {
        Navigation::DirectMessages => header.px(9.).pt(1.).child(super::sidebar_top::search(w)),
        Navigation::Favorites => header.px(16.).child(
            text(tr("Favorites"))
                .font(type_::TITLE)
                .color(look.text)
                .truncate(),
        ),
        Navigation::Server(id) => {
            let name = state
                .servers
                .iter()
                .find(|server| server.id == *id)
                .map_or("", |server| server.name.as_str());
            let menu = w.areas.menus.menu.as_ref();
            let menu_open = menu.is_some_and(|menu| menu.under == Some("server/menu-toggle"));
            let server = id.clone();
            let named = id.clone();
            header
                .px(12.)
                .gap(8.)
                .children(super::sidebar_top::badge(w, id))
                .child(
                    row()
                        .key("server/menu-toggle")
                        .role("button")
                        .label(name)
                        .focusable(true)
                        .grow(1.)
                        .shrink()
                        .min_w(0.)
                        .h(36.)
                        .px(4.)
                        .gap(6.)
                        .items_center()
                        .radius(6.)
                        .hover(look.hover)
                        .on_press(move |w: &mut Window| {
                            w.open_server_menu(&named, "server/menu-toggle");
                        })
                        .child(
                            text(name)
                                .font(type_::TITLE)
                                .color(look.text)
                                .shrink()
                                .min_w(0.)
                                .truncate(),
                        )
                        .child(icons::draw(
                            if menu_open {
                                &icons::CHEVRON_UP
                            } else {
                                &icons::CHEVRON_DOWN
                            },
                            14.,
                            look.secondary,
                        )),
                )
                .children(super::sidebar_top::invite_button(w, id))
                .on_secondary_press(move |w: &mut Window, at, tx| {
                    w.felt(tx);
                    w.open_place_menu(&server, (at.x, at.y), true);
                })
        }
    };
    let count = w.lists.rows.len();
    let dms = state.navigation == Navigation::DirectMessages;
    let people_index = std::cell::RefCell::new(voice_people::PeopleIndex::default());
    let rows = col()
        .key("sidebar/rows")
        .w_full()
        .px(if dms { 9. } else { 8. })
        .growth(GrowthSpec::default());
    // A conversation that gets a message moves to the DM list's top, and the
    // rows move for it however far down the list is, as Discord's do.
    let rows = if dms {
        rows.no_scroll_anchor()
    } else {
        rows.scroll_anchor_off_top()
    };
    let rows = rows
        .virtual_rows(
            count,
            row_h,
            |w: &Window, index| match w.lists.rows.get(index) {
                Some(Row::Room(room)) => room.id.as_str().into(),
                Some(Row::Suggested(room)) => format!("suggested/{}", room.id).into(),
                Some(Row::Person(room, id)) => format!("person/{}/{id}", room.id).into(),
                Some(Row::Heading(heading)) => format!("heading/{heading}").into(),
                Some(Row::Category(_, id)) => format!("category/{id}").into(),
                Some(Row::Empty(_)) => "empty".into(),
                Some(Row::VoiceToggle(_)) => "voice-toggle".into(),
                None => "".into(),
            },
            move |w: &Window, index| match w.lists.rows.get(index) {
                Some(Row::Heading(heading)) => heading_row(&w.look, heading, row_h),
                Some(Row::Category(heading, id)) => {
                    super::arrange::arm(w, category::heading(w, heading, id, row_h + 6.0), index)
                }
                Some(Row::Room(room)) => room_row(w, room, index),
                Some(Row::Suggested(room)) => suggested::view(w, room, row_h),
                Some(Row::Person(room, id)) => voice_people::row_of(w, room, id, &people_index),
                Some(Row::Empty(_)) if w.client.state().discord_opening() => {
                    rows_to_come(&w.look, 10, 32.0, row_h)
                }
                Some(Row::Empty(words)) => empty_row(&w.look, words, row_h),
                Some(Row::VoiceToggle(open)) => voice_toggle(w, *open),
                None => el(),
            },
        )
        .on_visible_rows(Window::sidebar_visible);
    let list = col()
        .key("sidebar/list")
        .pt(if dms { 2. } else { 6. })
        // Shown again, the first row leaves the list at its very top.
        .scroll_margin(6.)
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
    // Discord's frame: a line on top, one before the conversation and one
    // after the rail, curving into the top left corner.
    if !w.compact() {
        sidebar = sidebar
            .border_sides([1.0, 1.0, 0.0, 1.0], look.line)
            .corners([8.0, 0.0, 0.0, 0.0]);
    }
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
    if let Some(top) = super::sidebar_top::server_top(w) {
        sidebar = sidebar.child(top);
    }
    if state.navigation == Navigation::DirectMessages {
        sidebar = sidebar.child(direct::navigation(w));
    }
    sidebar = sidebar.child(list);
    if let Some(dock) = icebreak_rune_calls::voice::dock(w) {
        // Its ground stays between the frame's side lines.
        let side = if w.compact() { 0.0 } else { 1.0 };
        sidebar = sidebar.child(col().w_full().px(side).child(dock));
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
    let open = state.chosen() == Some(room.id.as_str());
    let (posts, post_mentions) = if room.forum {
        w.lists
            .forum_counts
            .get(&room.id)
            .copied()
            .unwrap_or_default()
    } else {
        (0, 0)
    };
    let mentions = room.mentions + post_mentions;
    let unread = (room.unread > 0 || posts > 0) && !room.muted;
    let lit = direct::lit(w, room, open);
    let ink = if open || unread || lit {
        look.text
    } else if room.direct {
        look.muted
    } else if room.muted || room.locked || room.join_locked {
        look.faint
    } else {
        look.muted
    };
    let lead = if room.direct {
        direct::face(w, room, open)
    } else {
        category::lead(w, room, index, row_h, ink)
    };
    let id: std::rc::Rc<str> = room.id.as_str().into();
    let in_call = state.voice.active() && state.voice.room.as_deref() == Some(room.id.as_str());
    let occupants = if in_call {
        state.voice.participants.len()
    } else {
        room.people.len()
    };
    let menu_id = id.clone();
    let hover_id = id.clone();
    let mut item = row()
        .key("row")
        .role("button")
        .label(room.name.as_str())
        .focusable(true)
        .w_full()
        .h(row_h - 2.0)
        .px(8.)
        .gap(if room.direct { 12. } else { 8. })
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| w.dispatch(Action::SelectRoom(id.to_string())))
        .on_secondary_press(move |w: &mut Window, at, tx| {
            w.felt(tx);
            w.open_place_menu(&menu_id, (at.x, at.y), false);
        });
    if open {
        item = item.fill(look.active).hover(look.active);
    }
    item = direct::plated(w, room, item, row_h - 2.0, open)
        .child(lead)
        .child(direct::caption(w, room, ink, unread, lit));
    // Discord's DM list marks an unread conversation with the same pill at its
    // edge; its count is on the rail.
    let dm_list = room.direct && state.navigation == Navigation::DirectMessages;
    if !open && (unread && !room.direct || dm_list && (unread || mentions > 0)) {
        item = item.child(
            el().key("row/unread")
                .absolute(-12., (row_h - 10.) / 2.)
                .size(8., 8.)
                .radius(4.)
                .fill(look.text),
        );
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
    let actions = open || w.areas.server_admin.peek.row.as_deref() == Some(&room.id);
    if !room.direct && actions && room.parent.is_none() {
        item = category::actions(w, item, room);
    }
    if room.voice && !room.people.is_empty() {
        item = icebreak_rune_calls::call::roster::mark(item, room);
    }
    if room.voice && room.mentions == 0 {
        item = category::occupancy(item, look, room, occupants, open);
    }
    if posts > 0 {
        item = item.child(
            text(i18n::fill(tr("{} New"), &[&posts]))
                .key("row/posts")
                .font(rune::TextStyle::new(12., 600.))
                .color(ink),
        );
    }
    if mentions > 0 && !dm_list {
        item = item.child(count_pill(look, mentions));
    }
    if room.direct
        && actions
        && let Some(close) = direct::close(w, room)
    {
        item = item.child(close);
    }
    // Keep pointer tracking on the wrapper so a voice row's roster
    // and a plugin's drag target can each keep their own event handlers.
    item = super::ahead::pressed(item, Ahead::Room(hover_id.to_string()));
    super::peek::track(w, el().w_full().h(row_h), hover_id)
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
    el().w_full().h(row_h + 14.0).pt(4.0).px(8.0).child(
        row()
            .key("sidebar/voice-toggle")
            .role("button")
            .label(label)
            .focusable(true)
            .w_full()
            .h(40.0)
            .px(8.0)
            .gap(8.0)
            .center()
            .radius(8.0)
            .fill(look.raised)
            .border(1.0, look.line)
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
