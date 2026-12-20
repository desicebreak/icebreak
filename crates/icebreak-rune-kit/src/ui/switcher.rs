//! State the window keeps between frames for `view/switcher`.

use rune::TextEdit;

#[derive(Default)]
pub struct SwitcherUi {
    pub query: TextEdit,
    pub chosen: usize,
    pub open: bool,
    pub told_query: String,
}
