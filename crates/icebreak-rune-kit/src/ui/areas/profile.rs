//! State the window keeps between frames for `area/profile`.

use crate::ui::accounts::Accounts;
use crate::ui::profile_card::CardUi;
use crate::ui::profile_editor::EditorUi;
use crate::ui::profile_full::FullUi;
use crate::ui::settings::AppsUi;
use crate::ui::settings::UsernameDraft;
use crate::ui::status::Draft;
use rune::TextEdit;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The custom status being written, while the core's dialog is open.
    pub status: Option<Draft>,
    pub status_text: TextEdit,
    /// Manage Accounts' Add Account step.
    pub accounts: Accounts,
    /// Settings' "Change your username" dialog.
    pub username: Option<UsernameDraft>,
    pub username_text: TextEdit,
    pub password_text: TextEdit,
    /// The account footer's input (true) or output device menu.
    pub device_menu: Option<bool>,
    /// Settings' Connected Apps.
    pub apps: AppsUi,
    /// The profile editor: its fields, its card and the name style window.
    pub editor: EditorUi,
    /// The card a click on someone opens: where, and its message box.
    pub card: CardUi,
    /// The full profile: its tab, search and the card's More actions.
    pub full: FullUi,
}
