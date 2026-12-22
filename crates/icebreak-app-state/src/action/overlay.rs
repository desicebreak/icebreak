//! What the window asks for selects, modals, app commands, discovery,
//! connected apps and onboarding.

use crate::state::prelude::*;

/// What the window asks for selects, modals, app commands, discovery,
/// connected apps and onboarding, as [`Action::Overlay`].
pub enum OverlayAction {
    UseButton {
        item: String,
        custom_id: String,
    },
    OpenSelect {
        item: String,
        custom_id: String,
    },
    OpenModalSelect(usize),
    ToggleSelect(usize),
    SearchSelect(String),
    SubmitSelect,
    /// Closes the open menu: a menu of several options sends what changed,
    /// as Discord's does when its dropdown closes.
    CloseSelect,
    /// The form's field at `index` takes `value`: a text input's text, the
    /// option a radio group picks, the option a checkbox group checks or
    /// unchecks; a checkbox is checked or unchecked whatever it is.
    SetModalField {
        index: usize,
        value: String,
    },
    /// Files for the form's file upload at `index`, after those it has.
    AddModalFiles {
        index: usize,
        files: Vec<PathBuf>,
    },
    /// The form's file upload at `index` leaves out its `file`th file.
    RemoveModalFile {
        index: usize,
        file: usize,
    },
    SubmitModal,
    CloseModal,
    /// The draft is `/` and what follows it, to find an app command by.
    /// See application/slash.rs.
    SlashQuery(String),
    /// One of the commands the picker offers, by its place.
    PickCommand(usize),
    /// The composer writes this command of the open room, chosen in the apps
    /// launcher: by its id and its subcommand's path, as two apps may share a
    /// name. The message the composer held comes back once the command is
    /// done.
    WriteCommand {
        command: String,
        path: Vec<String>,
    },
    /// What the person entered for an option of the command being written.
    SetCommandOption {
        index: usize,
        value: String,
    },
    /// Runs the command `command` (its id in the index), on `target`, the
    /// message item or user a context-menu command acts on, or as written
    /// in the composer with none.
    RunAppCommand {
        command: String,
        target: Option<String>,
    },
    /// A message's or a person's menu opened: asks for the open room's
    /// command index, unless it's kept, for the menu's "Apps".
    AskAppCommands,
    /// The composer writes this option of the command, as Tab or a click on
    /// its pill moves to it.
    FocusCommandOption(usize),
    /// Escape closes the list over the composer, then the command being
    /// written; with `true`, Backspace in an empty first option puts the
    /// command's name back to pick another.
    CloseCommand(bool),
    /// Hides an ephemeral message, the item, as Discord's "Dismiss message"
    /// does: only here, with no request. Phase 1d; application/ephemeral.rs.
    DismissEphemeral(String),
    Navigate(Navigation),
    /// Items in or near the selected timeline's viewport, in timeline order,
    /// and whether it follows the newest message.
    VisibleMessages {
        room: String,
        items: Vec<String>,
        at_end: bool,
    },
    /// People in or near the open room's member list viewport, in the list's
    /// order: what a plugin that badges people is asked about, so a large
    /// server costs what its list shows.
    VisibleMembers {
        room: String,
        ids: Vec<String>,
    },
    /// Show a screen of the DM list in place of the conversation.
    OpenDmScreen(DmScreen),
    /// Open Discord Server Discovery, filter by category or search query, load
    /// more results, or open/join a discovered server.
    OpenDiscover,
    DiscoverCategory(u32),
    DiscoverQuery(String),
    DiscoverSearch,
    DiscoverMore,
    OpenDiscoveredServer(String),
    /// Show Browse Channels for the Discord server navigated to in place
    /// of its conversation.
    BrowseChannels,
    /// Tick a channel's box in Browse Channels, by its room id, or a
    /// category's switch, or clear it with `follow` false.
    BrowseFollow {
        room: String,
        follow: bool,
    },
    /// List the accounts linked to the Discord account and the apps it
    /// authorized, as Settings' Connected Apps opens.
    LoadConnectedApps,
    /// Show a linked account on the profile, or what it does as the status,
    /// or not.
    SetLinkedAccount {
        kind: String,
        id: String,
        on_profile: Option<bool>,
        show_activity: Option<bool>,
    },
    /// Unlink an account.
    RemoveLinkedAccount {
        kind: String,
        id: String,
    },
    /// Link an account of the service `kind`, signing in to it in the
    /// browser.
    LinkAccount(String),
    /// Take back an app's authorization, by its id.
    Deauthorize(String),
    /// Open a server's onboarding prompts and/or membership verification form.
    OpenOnboarding {
        server: String,
        edit_prompts: bool,
    },
    /// Toggle an answer option in the open onboarding prompt.
    ToggleOnboardingOption {
        prompt: String,
        option: String,
    },
    /// Move to the next onboarding step, or submit on the final step.
    OnboardingNext,
    /// Move back to the previous onboarding question.
    OnboardingBack,
    /// Submit the onboarding answers and/or membership verification form.
    SubmitOnboarding,
    /// Close the onboarding screen for now, leaving the banner available.
    DismissOnboarding,
    /// Update a TERMS checkbox on the verification step.
    SetVerificationTerms {
        index: usize,
        agreed: bool,
    },
    /// Update a TEXT_INPUT or PARAGRAPH field on the verification step.
    SetVerificationText {
        index: usize,
        text: String,
    },
    /// Update a MULTIPLE_CHOICE field on the verification step.
    SetVerificationChoice {
        index: usize,
        choice: usize,
    },
    /// The person used a plugin's menu row or widget.
    #[cfg(feature = "plugins")]
    PluginInput(icebreak_plugins_ui::Input),
}
