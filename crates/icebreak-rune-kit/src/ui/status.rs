//! State the window keeps between frames for `view/status`, `view/status/editor`.

/// The popover's choices: whether the statuses are listed, and whether the
/// accounts' list is open beside the card.
#[derive(Default)]
pub struct Popover {
    pub expanded: bool,
    pub switching: bool,
    /// That list closing as the pointer moves to another row.
    pub pending: crate::submenu::Pending<()>,
}

/// What the dialog holds while it's open: the core keeps only its saving.
pub struct Draft {
    /// A Unicode emoji, or a custom one's `name:id`.
    pub emoji: Option<String>,
    pub clear: usize,
}
