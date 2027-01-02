//! The compact (phone) layout: one page at a time, where the desktop draws
//! the rail, the sidebar, the conversation and a panel side by side
//! (docs/client/rune.md, "Compact layout"). `window/mobile.rs` keeps which
//! page shows and how Back steps out of it.
//!
//! This is not a second view. `view::view` builds the same workspace and
//! asks this module, at each piece, whether the compact layout shows it:
//! the rail and the channel list on Home; the conversation, or the
//! screen that takes its place, on Conversation; a panel, when one is
//! open, in place of the conversation, across the whole window. The pieces
//! are the desktop's own, so a feature ported to one is on the other.

mod bar;
mod felt;
mod pages;
mod pull;
mod sheet;
mod swipe;

use rune::{Cx, El, col, el};

use crate::{
    window::Window,
    window_mobile::{Layout, Pane, is_compact},
};

pub use bar::{TAP, back, header, tools};
pub use felt::Vibration;
pub use pages::{section_list, section_list_short, sections};
pub use pull::{Pull, Reach};
pub use sheet::bottom as bottom_sheet;
pub use swipe::{Swipe, over, under};

/// Records the window's size and insets for this view and for the handlers
/// that run before the next. Called first by `view::view`, before anything asks
/// how wide the window is.
pub fn note(w: &Window, cx: &Cx<Window>) {
    let width = cx.window_width();
    let compact = is_compact(width, cx.window_height(), w.touch());
    let mut layout = Layout {
        known: true,
        compact,
        width,
        height: cx.window_height(),
        inset: [0.0; 4],
    };
    if compact || w.touch() {
        let [top, right, bottom, left] = cx.safe_area();
        layout.width = (width - left - right).max(0.0);
        layout.inset = [top, right, bottom.max(cx.keyboard_inset()), left];
    }
    w.mobile.note(layout);
}

/// The rail's width, which the channel list shares Home with.
pub fn rail_width() -> f32 {
    crate::rail::WIDTH
}

/// True on the compact layout's Home page, with the inbox not over it.
pub fn on_home(w: &Window) -> bool {
    w.compact() && w.mobile.pane == Pane::Home && !w.inbox_ui.open
}

/// True when a panel takes the page: Inbox, a profile, pins, search, a new
/// thread, a thread, the thread list or the members. `members` is
/// whether `view::view` shows the member list. A panel added to the
/// workspace there is added here too.
pub fn panel_open(w: &Window, members: bool) -> bool {
    let state = w.client.state();
    w.inbox_ui.open
        || state.profile.is_some()
        || state.pins.is_some()
        || state.search_shown().is_some()
        || state.new_thread().is_some()
        || state.aside.is_some()
        || state.thread_list().is_some()
        || members
}

/// True when the conversation's page isn't the one showing, so `view::view`
/// leaves the conversation unbuilt: Home shows the lists, and a panel
/// covers it.
pub fn skip_main(w: &Window, members: bool) -> bool {
    let away = w.mobile.pane == Pane::Home && !w.mobile.swipe.moving();
    w.compact() && (away || panel_open(w, members))
}

/// The Home page's pieces (the rail, the channel list); nothing on the
/// other pages, save while a swipe shows them. The desktop shows them always.
pub fn home(w: &Window, piece: fn(&Window) -> El) -> El {
    if !w.compact() || on_home(w) || w.mobile.swipe.moving() {
        piece(w)
    } else {
        el()
    }
}

/// The workspace inside the safe area, under `bar` (the running call's),
/// with the conversation's "more" sheet over it. A tablet's wide layout is
/// kept inside the safe area the same way; the desktop's workspace is as it
/// is.
pub fn frame(w: &Window, bar: Option<El>, workspace: El) -> El {
    let layout = w.mobile.layout();
    if !(layout.compact || w.touch()) {
        return workspace;
    }
    let [top, right, bottom, left] = layout.inset;
    let page = col()
        .key("mobile/page")
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom)
        .pl(left)
        .fill(w.look.chat)
        // Held also with no call, for the workspace to keep its place.
        .child(bar.unwrap_or_else(el))
        .child(el().w_full().grow(1.0).min_h(0.0).child(workspace));
    let mut root = el().w_full().h_full().child(page);
    if w.mobile.more_open
        && let Some(tools) = w.mobile.tools.take()
    {
        root = root.child(sheet::more(w, tools));
    }
    root
}
