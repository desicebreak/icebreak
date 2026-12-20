//! State the window keeps between frames for `plugins/column`, `plugins/fold`, `plugins/row_drag`, `plugins/tabs`.

use crate::rail::Item;
use icebreak_core::plugins::prefs::FoldPane;
use std::collections::BTreeSet;

/// What the column keeps between frames: the rows it was made into, the
/// folders it takes from the rail, and what both were made from.
#[derive(Default)]
pub struct Column {
    pub made_from: Option<(u64, u64)>,
    pub taken: BTreeSet<String>,
    pub items: Vec<Item>,
}

impl Column {
    /// The rows the column lists, for the tests.
    #[cfg(test)]
    pub fn items(&self) -> &[Item] {
        &self.items
    }
}

/// One pane's fold as the pointer and the pin left it.
#[derive(Default)]
pub struct State {
    pub open: bool,
    pub pinned: bool,
    /// The plugin's ask's `pinned`, last taken in, so a pin restored at start
    /// is taken once and the person's pin then stands.
    pub asked_pin: Option<bool>,
    /// What the plugins were last told, open and pinned.
    pub told: Option<(bool, bool)>,
    /// Where the pane's slot in the window's row is, which the pane
    /// unrolled over the chat is placed from.
    pub left: f32,
}

/// Both panes' folds.
#[derive(Default)]
pub struct Folds {
    pub sidebar: State,
    pub members: State,
    #[cfg(test)]
    pub said: Vec<(String, bool, bool)>,
}

impl Folds {
    pub fn state(&self, pane: FoldPane) -> &State {
        match pane {
            FoldPane::Sidebar => &self.sidebar,
            FoldPane::Members => &self.members,
        }
    }

    pub fn state_mut(&mut self, pane: FoldPane) -> &mut State {
        match pane {
            FoldPane::Sidebar => &mut self.sidebar,
            FoldPane::Members => &mut self.members,
        }
    }

    /// Whether the pane is unrolled, for the tests.
    #[cfg(test)]
    pub fn open(&self, pane: FoldPane) -> bool {
        let state = self.state(pane);
        state.open || state.pinned
    }

    /// What the plugins were told, for the tests.
    #[cfg(test)]
    pub fn said(&self) -> &[(String, bool, bool)] {
        &self.said
    }
}

/// What the person is doing with a row: the room dragged now, and whether
/// the drop zone is under the pointer.
#[derive(Default)]
pub struct Rows {
    pub dragging: Option<String>,
    pub over: bool,
    /// A taker for the tests, which have no plugin runtime to take one from.
    #[cfg(test)]
    pub taker: Option<String>,
}

impl Rows {
    /// The room dragged now, for the tests.
    #[cfg(test)]
    pub fn dragging(&self) -> Option<&str> {
        self.dragging.as_deref()
    }

    /// Whether the drop zone is lit, for the tests.
    #[cfg(test)]
    pub fn over(&self) -> bool {
        self.over
    }
}

/// What the person is doing with the strip: where a drag in progress would
/// drop, as the tab it is over and whether after it.
#[derive(Default)]
pub struct Strip {
    pub over: Option<(usize, bool)>,
    /// What the plugin was told, for the tests.
    #[cfg(test)]
    pub told: Vec<icebreak_core::plugins::Input>,
}

impl Strip {
    /// The slot a drag in progress would drop into: before the tab at the
    /// index.
    pub fn over_slot(&self) -> Option<usize> {
        self.over.map(|(over, after)| over + usize::from(after))
    }
}
