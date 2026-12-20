//! State the window keeps between frames for `view/account`.

/// What the footer keeps: whether its popover is open, and its choices.
#[derive(Default)]
pub struct AccountUi {
    pub open: bool,
    pub popover: super::status::Popover,
}
