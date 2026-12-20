//! The compact (phone) layout's state and navigation: which page a narrow
//! window shows, and how Back (Escape) steps out of it (docs/client/rune.md,
//! "Compact layout"). The pages draw in `view/mobile/`.
//!
//! The window owns the stack, not the core: `AppState.selected` stays what
//! it is, so drafts, history and unread marks work as on the desktop. The
//! stack has two levels of its own, [`Pane::Home`] (the servers and the
//! channel list) and [`Pane::Conversation`] (the open room, or the Friends,
//! Browse Channels and onboarding screens). The panels (members, threads,
//! pins, search, a profile, the inbox) and the dialogs are layers over the
//! conversation that the core and the areas already keep, and Escape
//! already closes them one by one; Back is Escape, so it pops the topmost
//! of all of them through the same chain.

use std::cell::{Cell, RefCell};

use icebreak_core::application::Action;
use rune::{BackGestureEvent, El, Tx};

use super::Window;

/// Narrower than this many logical points, the window draws one page at a
/// time.
pub const BREAKPOINT: f32 = 700.0;

/// A phone or tablet has no wide window to fall back to: it draws compact
/// at any width.
const TOUCH_ONLY: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// Whether a window `width` points wide draws the compact layout. The only
/// place that decides.
pub fn is_compact(width: f32) -> bool {
    TOUCH_ONLY || width < BREAKPOINT
}

/// The page the compact layout shows under the panels and dialogs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pane {
    /// The server rail beside the channel list.
    #[default]
    Home,
    /// The open room, or the screen that takes its place.
    Conversation,
}

/// What the last view found of the window, for the handlers that run
/// between views.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layout {
    /// Set once a view has drawn.
    pub known: bool,
    pub compact: bool,
    /// The window's width, less the safe area's sides.
    pub width: f32,
    pub height: f32,
    /// `[top, right, bottom, left]`, the bottom grown to the keyboard's.
    pub inset: [f32; 4],
}

#[derive(Default)]
pub struct Mobile {
    pub pane: Pane,
    /// The conversation's "more" sheet, holding the header's actions.
    pub more_open: bool,
    /// A settings screen shows a section's page, not its list of sections.
    pub detail: bool,
    /// The conversation header's actions, as this frame's view built them,
    /// for the sheet that shows them.
    pub tools: RefCell<Option<El>>,
    layout: Cell<Layout>,
}

impl Mobile {
    /// Records the window as the view found it.
    pub fn note(&self, layout: Layout) {
        self.layout.set(layout);
    }

    pub fn layout(&self) -> Layout {
        self.layout.get()
    }
}

impl Window {
    /// True when the window draws the compact layout.
    pub fn compact(&self) -> bool {
        self.mobile.layout().compact
    }

    /// `wide` points on the desktop; across the window in the compact layout,
    /// for a panel that is a page there.
    pub fn side(&self, wide: f32) -> f32 {
        let layout = self.mobile.layout();
        if layout.compact { layout.width } else { wide }
    }

    /// Back, at the head of a panel's header on a phone, where the panel is
    /// a page.
    pub fn back_lead(&self) -> Option<El> {
        self.compact()
            .then(|| crate::view::mobile::back(self, "mobile/back"))
    }

    /// `desktop` points on the desktop, and a finger's 44 on a phone: the
    /// height of a row or button that is pressed.
    pub fn tap(&self, desktop: f32) -> f32 {
        if self.compact() {
            desktop.max(crate::view::mobile::TAP)
        } else {
            desktop
        }
    }

    /// A dialog card's width: `wide` points on the desktop, and on a phone no
    /// wider than the window less a margin.
    pub fn card_width(&self, wide: f32) -> f32 {
        let layout = self.mobile.layout();
        if layout.compact {
            wide.min((layout.width - 24.0).max(0.0))
        } else {
            wide
        }
    }

    /// A dialog card's height, as [`Self::card_width`] is its width.
    pub fn card_height(&self, wide: f32) -> f32 {
        let layout = self.mobile.layout();
        let room = layout.height - layout.inset[0] - layout.inset[2] - 48.0;
        if layout.compact {
            wide.min(room.max(0.0))
        } else {
            wide
        }
    }

    /// The same for the channel list, which shares the Home page with the
    /// rail.
    pub fn sidebar_width(&self, wide: f32) -> f32 {
        let layout = self.mobile.layout();
        if layout.compact {
            (layout.width - crate::view::mobile::rail_width()).max(0.0)
        } else {
            wide
        }
    }

    /// A press that opens a conversation or the screen beside it pushes the
    /// Conversation page. Called before the action reaches the core.
    pub(crate) fn mobile_enter(&mut self, action: &Action) {
        let state = self.client.state();
        let enters = match action {
            Action::SelectRoom(_)
            | Action::Open(_)
            | Action::OpenChat(_)
            | Action::Jump(_)
            | Action::JumpInRoom { .. }
            | Action::OpenDmScreen(_)
            | Action::OpenDiscover
            | Action::OpenDiscoveredServer(_)
            | Action::BrowseChannels
            | Action::OpenOnboarding { .. } => true,
            Action::SwitchTo(id) => state.rooms.iter().any(|room| room.id == *id),
            _ => false,
        };
        if enters {
            self.mobile.pane = Pane::Conversation;
        }
    }

    /// Each frame: a wide window keeps its conversation for a later narrow
    /// one, and the "more" sheet goes once what it opened shows. True when
    /// the view has something new to show.
    pub(crate) fn mobile_sync(&mut self) -> bool {
        let layout = self.mobile.layout();
        if !layout.known {
            return false;
        }
        let state = self.client.state();
        // The sign-in screen notes the window too, but has no pane to keep.
        if !(state.preview || state.account.is_some()) {
            return false;
        }
        let before = (self.mobile.pane, self.mobile.more_open, self.mobile.detail);
        if !layout.compact {
            self.mobile.pane = Pane::Conversation;
        }
        if self.mobile.detail
            && !(self.settings.open
                || state.server_settings.is_some()
                || state.channel_settings.is_some())
        {
            self.mobile.detail = false;
        }
        if !layout.compact || crate::view::mobile::panel_open(self, self.roster.open == Some(true))
        {
            self.mobile.more_open = false;
        }
        before != (self.mobile.pane, self.mobile.more_open, self.mobile.detail)
    }

    /// The end of Escape's chain, after every dialog, menu and panel: the
    /// members page, the "more" sheet, then the Conversation page. True when
    /// one closed; false on Home, where Back leaves the app to the system.
    pub(crate) fn mobile_escape(&mut self) -> bool {
        if !self.compact() {
            return false;
        }
        if self.mobile.more_open {
            self.mobile.more_open = false;
            return true;
        }
        if self.roster.open == Some(true) {
            self.roster.open = Some(false);
            return true;
        }
        if self.mobile.pane == Pane::Conversation {
            self.mobile.pane = Pane::Home;
            return true;
        }
        false
    }

    /// Back from a settings screen's section to its list of sections.
    pub(crate) fn mobile_detail_back(&mut self) -> bool {
        let back = self.compact() && self.mobile.detail;
        self.mobile.detail = false;
        back
    }

    /// Android's predictive back gesture. Declining everything leaves the
    /// system to send Escape for it (`Key::Escape` through `on_key`), which
    /// is the one path Back takes; having a handler at all is what makes
    /// Android hand Back to Rune rather than leave the app.
    pub fn on_back_gesture(&mut self, _event: BackGestureEvent, _tx: &mut Tx) -> bool {
        false
    }
}
