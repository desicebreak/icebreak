//! Every setting Settings' pages show, in one table ([`table`]): its name,
//! the card and page it's on, one line saying what it does, the longer
//! explanation behind its info button, and words a search finds it by.
//!
//! The pages draw a setting's row from here (`form::setting`), the search
//! lists the rows that match ([`found`]), and a card's Reset puts back
//! those of its settings that have a default (`restore`). What a page has
//! that isn't a setting (an editor, a list, a button) is a [`Place`] in
//! [`PLACES`]: the search finds it and opens its page.

mod table;

use icebreak_core::i18n::{later, tr};
pub use table::{CATALOG, Key};

use super::Section;

/// Themes' tabs, which a [`Place`] can open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Installed,
    Marketplace,
    AddFromUrl,
    Create,
}

/// A card of a settings page: a titled group of settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Devices,
    Input,
    Processing,
    Video,
    VoiceAdvanced,
    Sounds,
    Soundboard,
    MessageDisplay,
    MessageSending,
    MessageShortcuts,
    Notifications,
    Language,
    DateTime,
    Reading,
    Density,
    Motion,
    Animations,
    Theme,
    Font,
    Text,
    Menus,
    Sidebar,
    People,
    ThemeApplied,
    ThemeMotion,
    AppIcon,
    TitleBar,
    SeeThrough,
    Startup,
    Performance,
    Network,
    Developer,
    DiscordSync,
    Games,
    Updates,
}

impl Card {
    /// The card's title on its page.
    pub fn title(self) -> &'static str {
        match self {
            Card::Devices => later("Devices"),
            Card::Input => later("Input"),
            Card::Processing => later("Voice processing"),
            Card::Video => later("Video and streams"),
            Card::VoiceAdvanced => later("Advanced"),
            Card::Network => later("Network"),
            Card::Sounds => later("Sounds"),
            Card::Soundboard => later("Soundboard"),
            Card::MessageDisplay => later("Display"),
            Card::MessageSending => later("Sending"),
            Card::MessageShortcuts => later("Shortcuts"),
            Card::Notifications => later("Desktop notifications"),
            Card::Language => later("App language"),
            Card::DateTime => later("Date and time"),
            Card::Reading => later("Reading"),
            Card::Density => later("Visual density"),
            Card::Motion => later("Motion"),
            Card::Animations => later("Moving pictures"),
            Card::Theme => later("Theme"),
            Card::Font => later("Font"),
            Card::Text => later("Text"),
            Card::Menus => later("Menus"),
            Card::Sidebar => later("Sidebar and member list"),
            Card::People => later("Other people's profiles"),
            Card::ThemeApplied => later("Applied theme"),
            Card::ThemeMotion => later("Performance and motion"),
            Card::AppIcon => later("Icons"),
            Card::TitleBar => later("Title bar"),
            Card::SeeThrough => later("Transparency"),
            Card::Startup => later("Starting and closing"),
            Card::Performance => later("Performance"),
            Card::Developer => later("Developer"),
            Card::DiscordSync => later("Privacy and sync"),
            Card::Games => later("Sharing"),
            Card::Updates => later("Updates"),
        }
    }

    /// The page it's on.
    pub fn section(self) -> Section {
        match self {
            Card::Devices | Card::Input | Card::Processing | Card::Video | Card::VoiceAdvanced => {
                Section::Voice
            }
            Card::Sounds | Card::Soundboard => Section::Sounds,
            Card::MessageDisplay | Card::MessageSending | Card::MessageShortcuts => {
                Section::Messages
            }
            Card::Notifications => Section::Notifications,
            Card::Language | Card::DateTime => Section::LanguageTime,
            Card::Reading | Card::Density | Card::Motion | Card::Animations => {
                Section::Accessibility
            }
            Card::Theme | Card::Font | Card::Text | Card::Menus | Card::Sidebar | Card::People => {
                Section::Appearance
            }
            Card::ThemeApplied | Card::ThemeMotion => Section::Themes,
            Card::AppIcon | Card::TitleBar | Card::SeeThrough | Card::Startup => Section::Window,
            Card::Performance | Card::Network | Card::Developer => Section::Advanced,
            Card::DiscordSync => Section::Discord,
            Card::Games => Section::Games,
            Card::Updates => Section::About,
        }
    }

    /// Folded until opened: the settings few people change.
    pub fn folds(self) -> bool {
        matches!(self, Card::VoiceAdvanced | Card::Network)
    }
}

/// A setting as the table has it.
pub struct Entry {
    pub key: Key,
    pub card: Card,
    pub label: &'static str,
    /// One line saying what it does.
    pub hint: &'static str,
    /// The rest, behind the row's info button.
    pub more: &'static str,
    /// Words a search finds it by, besides its own.
    pub words: &'static str,
}

impl Key {
    pub fn entry(self) -> &'static Entry {
        &CATALOG[self as usize]
    }

    pub fn card(self) -> Card {
        self.entry().card
    }

    pub fn section(self) -> Section {
        self.card().section()
    }
}

/// The settings on `card`, in their order.
pub fn keys(card: Card) -> impl Iterator<Item = Key> {
    CATALOG
        .iter()
        .filter(move |entry| entry.card == card)
        .map(|entry| entry.key)
}

/// Whether a search for `query` finds something described by `texts`:
/// every word of it is in one of them, whatever the case. No words find
/// nothing.
pub fn matches(query: &str, texts: &[&str]) -> bool {
    let query = query.to_lowercase();
    let mut words = query.split_whitespace().peekable();
    words.peek().is_some()
        && words.all(|word| texts.iter().any(|text| text.to_lowercase().contains(word)))
}

/// The settings a search for `query` finds: every word of it is in the
/// setting's name, what it does, its card or page, or its search words.
pub fn found(query: &str) -> impl Iterator<Item = &'static Entry> {
    let query = query.to_owned();
    CATALOG.iter().filter(move |entry| {
        matches(
            &query,
            &[
                entry.label,
                entry.hint,
                entry.more,
                entry.words,
                entry.card.title(),
                entry.card.section().label(),
                tr(entry.label),
                tr(entry.hint),
                tr(entry.more),
                tr(entry.card.title()),
            ],
        )
    })
}

/// Something a page has that isn't a setting with a row in the table: an
/// editor, a list, a button. A search finds it and opens its page, on
/// its tab where the page has tabs.
pub struct Place {
    pub section: Section,
    pub label: &'static str,
    pub hint: &'static str,
    pub words: &'static str,
    /// Only there with a Discord account linked, outside the preview.
    pub linked: bool,
    /// The tab of Themes it's on.
    pub tab: Option<Tab>,
}

const fn place(
    section: Section,
    label: &'static str,
    hint: &'static str,
    words: &'static str,
) -> Place {
    Place {
        section,
        label,
        hint,
        words,
        linked: false,
        tab: None,
    }
}

const fn linked(place: Place) -> Place {
    Place {
        linked: true,
        ..place
    }
}

const fn on_tab(place: Place, tab: Tab) -> Place {
    Place {
        tab: Some(tab),
        ..place
    }
}

/// The places, in their pages' order.
pub const PLACES: &[Place] = &[
    linked(place(
        Section::Account,
        later("Username"),
        later("Change your Discord username."),
        "name handle rename",
    )),
    linked(place(
        Section::Account,
        later("Custom status"),
        later("The line and emoji under your name."),
        "emoji away message",
    )),
    place(
        Section::Account,
        later("Sign out"),
        later("Leave this account on this device."),
        "log out logout switch account",
    ),
    place(
        Section::Profiles,
        later("Main profile"),
        later("Your display name, pronouns, avatar, banner and bio."),
        "about me nickname picture colour edit",
    ),
    place(
        Section::Profiles,
        later("Per-server profiles"),
        later("A name, avatar, banner and bio for one server."),
        "nickname guild edit",
    ),
    place(
        Section::ConnectedApps,
        later("Connections"),
        later("Accounts linked to your Discord account, such as Steam, Spotify or GitHub."),
        "link twitch youtube xbox playstation reddit",
    ),
    place(
        Section::ConnectedApps,
        later("Authorized apps"),
        later("Apps and bots allowed to use your Discord account."),
        "oauth bot deauthorize permissions",
    ),
    place(
        Section::Keybinds,
        later("Custom keybinds"),
        later("Mute, deafen or talk from any app."),
        "global hotkey shortcut push to talk push to mute toggle mute toggle deafen vad",
    ),
    on_tab(
        place(
            Section::Themes,
            later("Installed themes"),
            later("Apply, update or remove the themes you have."),
            "uninstall delete",
        ),
        Tab::Installed,
    ),
    on_tab(
        place(
            Section::Themes,
            later("Theme marketplace"),
            later("Browse themes people made and install one."),
            "download get more store",
        ),
        Tab::Marketplace,
    ),
    on_tab(
        place(
            Section::Themes,
            later("Add a theme from a URL"),
            later("Install a theme from its GitHub repository."),
            "link import",
        ),
        Tab::AddFromUrl,
    ),
    on_tab(
        place(
            Section::Themes,
            later("Create a theme"),
            later("Make a theme of your own from a colour or a picture."),
            "custom new editor make",
        ),
        Tab::Create,
    ),
];

/// The places a search for `query` finds, each with its place in
/// [`PLACES`].
pub fn places(query: &str) -> impl Iterator<Item = (usize, &'static Place)> {
    let query = query.to_owned();
    PLACES.iter().enumerate().filter(move |(_, place)| {
        matches(
            &query,
            &[
                place.label,
                place.hint,
                place.words,
                place.section.label(),
                tr(place.label),
                tr(place.hint),
            ],
        )
    })
}
