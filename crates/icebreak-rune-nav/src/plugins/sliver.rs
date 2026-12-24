//! What a folded pane shows while only its sliver does (`ui.fold_panes`):
//! the channel list's rows as icons at their places, the server's icon where
//! the header was, and the member list's faces. The window draws the rows
//! again from the same lists, so unrolling the pane moves nothing but its
//! width.

use icebreak_app_state::{Action, Navigation};
use icebreak_model::chat::ChatRoom;
use icebreak_plugins_ui::prefs::Fold;
use rune::{El, GrowthSpec, ScrollSpec, col, el, row};

use icebreak_rune_kit::{
    lists::Row,
    widgets::{count_pill, initials},
    window::Window,
};
use icebreak_rune_plugins_ui::kit_icons::kit_icon;
use icebreak_rune_plugins_ui::look::Sized;

/// The channel list's header height, which the sliver's head takes.
const HEAD: f32 = 48.0;
/// How large a DM's picture is in the sliver.
const FACE: f32 = 24.0;
/// The green of the dot on a voice channel someone is in.
const LIVE: u32 = 0x23a559;

/// The sliver of the channel list: the server's icon (or the logo on the DM
/// home) over each row's icon, bright while unread, with the unread notch at
/// the edge and its mentions on the corner.
pub(super) fn sidebar(w: &Window, fold: &Fold) -> El {
    let look = &w.look;
    let row_h = w.plugin_size(Sized::ChannelRow).unwrap_or(34.0);
    let count = w.lists.rows.len();
    let fold = fold.clone();
    let rows = col()
        .key("fold/sidebar/rows")
        .w_full()
        .growth(GrowthSpec::default())
        .scroll_anchor_off_top()
        .virtual_rows(
            count,
            row_h,
            |w: &Window, index| match w.lists.rows.get(index) {
                Some(Row::Room(room)) => room.id.as_str().into(),
                _ => format!("other/{index}").into(),
            },
            move |w: &Window, index| match w.lists.rows.get(index) {
                Some(Row::Room(room)) => tile(w, room, &fold, row_h),
                _ => el().w_full().h(row_h),
            },
        );
    col()
        .key("fold/sidebar/sliver")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(head(w, fold_server_icon(w)))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(rows),
        )
        .fill(look.sidebar)
}

fn fold_server_icon(w: &Window) -> bool {
    w.client
        .state()
        .plugin_slots
        .as_deref()
        .and_then(|slots| slots.fold(icebreak_plugins_ui::prefs::FoldPane::Sidebar))
        .is_some_and(|(_, fold)| fold.server_icon)
}

/// Where the header was: the open server's icon, or a speech bubble on the
/// DM home, when the plugin asked for it.
fn head(w: &Window, shown: bool) -> El {
    let look = &w.look;
    let slot = el().key("fold/sidebar/head").w_full().h(HEAD).center();
    if !shown {
        return slot;
    }
    let state = w.client.state();
    let side = 32.0;
    match &state.navigation {
        Navigation::Server(id) => {
            let Some(server) = state.servers.iter().find(|server| server.id == *id) else {
                return slot;
            };
            slot.child(
                w.icon(server.icon.as_deref(), side, side / 3.0)
                    .unwrap_or_else(|| initials(look, &server.name, side)),
            )
        }
        _ => match kit_icon("message") {
            Some(icon) => slot.child(rune::icon(icon, 24.0).color(look.text)),
            None => slot,
        },
    }
}

/// A room's row in the sliver.
fn tile(w: &Window, room: &ChatRoom, fold: &Fold, row_h: f32) -> El {
    let look = &w.look;
    let selected = w.client.state().chosen() == Some(room.id.as_str());
    let unread = room.unread > 0 && !room.muted;
    let lit = selected || (fold.unread && unread);
    let ink = if lit { look.text } else { look.muted };
    let face = if room.direct {
        w.icon(room.avatar.as_deref(), FACE, FACE / 2.0)
            .unwrap_or_else(|| initials(look, &room.name, FACE))
    } else {
        let name = if room.voice {
            "volume"
        } else if room.forum {
            "message"
        } else if room.locked {
            "lock"
        } else {
            "hash"
        };
        match kit_icon(name) {
            Some(icon) => rune::icon(icon, 20.0).color(ink),
            None => el().size(20.0, 20.0),
        }
    };
    let id = room.id.clone();
    let mut item = row()
        .key(format!("fold/sidebar/{}", room.id))
        .role("button")
        .label(room.name.as_str())
        .help(room.name.as_str())
        .focusable(true)
        .w_full()
        .h(row_h - 2.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| w.dispatch(Action::SelectRoom(id.clone())))
        .child(face);
    if selected {
        item = item.fill(look.active);
    }
    // The unread notch at the sliver's edge, as the rail's.
    if fold.unread && unread && !selected {
        item = item.child(
            el().absolute(0.0, (row_h - 2.0 - 8.0) / 2.0)
                .size(4.0, 8.0)
                .radius(2.0)
                .fill(look.text),
        );
    }
    if fold.unread && room.mentions > 0 {
        item = item.child(
            el().absolute(2.0, 0.0)
                .child(count_pill(look, room.mentions)),
        );
    }
    // Who is in a voice channel: a green dot on the icon's corner.
    if fold.voice && room.voice && !room.people.is_empty() {
        item = item.child(
            el().absolute(0.0, row_h - 2.0 - 10.0)
                .size(8.0, 8.0)
                .radius(4.0)
                .fill(rune::Color::srgb(LIVE)),
        );
    }
    el().w_full().h(row_h).child(item)
}

/// The sliver of the member list: its faces.
pub(super) fn members(w: &Window) -> El {
    icebreak_rune_people::members::sliver(w)
}
