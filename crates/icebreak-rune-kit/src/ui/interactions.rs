//! State the window keeps between frames for `view/interactions`.

use rune::TextEdit;

/// Window-local text editors for open select menus and bot modals.
#[derive(Default)]
pub struct InteractionsUi {
    pub select_query: TextEdit,
    pub told_select_query: String,
    pub select_open: bool,
    pub modal_id: Option<String>,
    pub modal_inputs: Vec<TextEdit>,
    pub told_modal_values: Vec<String>,
}
