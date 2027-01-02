//! What the person does in the dialog that reports a message or a server.

/// What the window asks of a report, as [`Action::Report`](super::Action).
pub enum ReportAction {
    /// Report the message `item`: opens the dialog and asks for the menu.
    Open(String),
    /// Report a server, by its id: the same dialog, with Discord's menu for one.
    OpenServer(String),
    Close,
    /// Back a page, keeping the answers.
    Back,
    /// Asks for the menu again, or sends the report again, after a failure.
    Retry,
    /// Takes the page's choice, by its place.
    Choose(usize),
    /// The page's button.
    Press,
    /// Ticks or unticks a box of a checkbox element.
    Toggle {
        element: String,
        value: String,
    },
    /// A dropdown's choice, or a free text element's words.
    Set {
        element: String,
        value: String,
    },
}
