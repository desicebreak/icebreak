//! State the window keeps between frames for `window/mobile`.

use rune::El;
use std::cell::Cell;
use std::cell::RefCell;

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

const TOUCH: bool = cfg!(any(target_os = "android", target_os = "ios"));

pub struct Mobile {
    pub pane: Pane,
    /// The conversation a press chose, whose page is pushed once its
    /// messages came.
    pub entering: Option<String>,
    /// Whether this is a touch screen: a phone or a tablet. A test sets it
    /// to draw as one.
    pub touch: bool,
    /// The conversation's page under a swiping finger.
    pub swipe: crate::mobile::Swipe,
    /// The message a finger pulls to the side.
    pub pull: crate::mobile::Pull,
    /// What an action just done is felt as, at the next frame.
    pub feels: Option<rune::Haptic>,
    /// The conversation's "more" sheet, holding the header's actions.
    pub more_open: bool,
    /// A settings screen shows a section's page, not its list of sections.
    pub detail: bool,
    /// How far down the list of sections was, and whether Back has just
    /// returned to it.
    pub sections_at: f32,
    pub sections_back: bool,
    /// The conversation header's actions, as this frame's view built them,
    /// for the sheet that shows them.
    pub tools: RefCell<Option<El>>,
    pub layout: Cell<Layout>,
    /// Whether the system bars were last told the theme under them is dark.
    pub bars_dark: Option<bool>,
}

impl Default for Mobile {
    fn default() -> Self {
        Self {
            pane: Pane::default(),
            entering: None,
            touch: TOUCH,
            swipe: Default::default(),
            pull: Default::default(),
            feels: None,
            more_open: false,
            detail: false,
            sections_at: 0.0,
            sections_back: false,
            tools: Default::default(),
            layout: Default::default(),
            bars_dark: None,
        }
    }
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
