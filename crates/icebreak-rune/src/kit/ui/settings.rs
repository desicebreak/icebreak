//! State the window keeps between frames for `view/settings`, `view/settings/account`, `view/settings/catalog`, `view/settings/catalog/table`, `view/settings/connected_apps`, `view/settings/desktop`, `view/settings/games`, `view/settings/sounds`, `view/settings/theme`, `view/settings/theme/editor`, `view/settings/theme/page`.

use crate::look::Look;
use crate::prefs::Prefs;
use crate::window::Window;
use icebreak_core::desktop::Autostart;
use icebreak_core::i18n::later;
use icebreak_core::i18n::tr;
use icebreak_core::ring::Ringer;
use icebreak_core::theme as palette;
use icebreak_core::theme::Custom;
use icebreak_core::themes::install::Themes;
use icebreak_core::themes::options;
use icebreak_core::themes::options::Choices;
use icebreak_core::themes::package::Mode;
use icebreak_core::themes::window;
use rune::TextEdit;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Account,
    Profiles,
    Voice,
    Messages,
    LanguageTime,
    Accessibility,
    Notifications,
    Discord,
    Sounds,
    Advanced,
    Appearance,
    Themes,
    Window,
    Games,
    ConnectedApps,
    Keybinds,
    #[cfg(feature = "plugins")]
    Plugins,
    StreamerMode,
    About,
}

impl Section {
    pub fn key(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Profiles => "profiles",
            Self::Voice => "voice",
            Self::Messages => "messages",
            Self::LanguageTime => "language-time",
            Self::Accessibility => "accessibility",
            Self::Notifications => "notifications",
            Self::Discord => "discord",
            Self::Sounds => "sounds",
            Self::Advanced => "advanced",
            Self::Appearance => "appearance",
            Self::Themes => "themes",
            Self::Window => "window",
            Self::Games => "games",
            Self::ConnectedApps => "connected-apps",
            Self::Keybinds => "keybinds",
            #[cfg(feature = "plugins")]
            Self::Plugins => "plugins",
            Self::StreamerMode => "streamer-mode",
            Self::About => "about",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Account => tr("My Account"),
            Self::Profiles => tr("Profiles"),
            Self::Voice => tr("Voice & Video"),
            Self::Messages => tr("Messages"),
            Self::LanguageTime => tr("Language & Time"),
            Self::Accessibility => tr("Accessibility"),
            Self::Notifications => tr("Notifications"),
            Self::Discord => "Discord",
            Self::Sounds => tr("Sounds"),
            Self::Advanced => tr("Advanced"),
            Self::Appearance => tr("Appearance"),
            Self::Themes => tr("Themes"),
            Self::Window => tr("Window"),
            Self::Games => tr("Game Activity"),
            Self::ConnectedApps => tr("Connected Apps"),
            Self::Keybinds => tr("Keybinds"),
            #[cfg(feature = "plugins")]
            Self::Plugins => tr("Plugins"),
            Self::StreamerMode => tr("Streamer Mode"),
            Self::About => tr("About"),
        }
    }

    /// Whether the nav lists this section: Discord's own pages need a
    /// Discord account, not the preview.
    pub fn shown(self, w: &Window) -> bool {
        let state = w.client.state();
        match self {
            // A phone has no keys to bind and no window to close to a tray.
            Self::Keybinds | Self::Window => !w.compact(),
            Self::Discord | Self::Games | Self::ConnectedApps => !state.preview,
            Self::Profiles => {
                !state.preview && (state.discord_linked || state.servers.iter().any(|s| s.discord))
            }
            _ => true,
        }
    }
}

#[derive(Default)]
pub struct SettingsUi {
    pub open: bool,
    pub section: Section,
    pub platform: Platform,
}

/// The new username's and the password's fields, while the dialog is open.
pub struct UsernameDraft {
    pub submitted: bool,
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

/// What the page keeps of its own: the search, the app opened to show what
/// it may do, and the account or app whose unlinking or deauthorizing asks
/// to be sure.
#[derive(Default)]
pub struct AppsUi {
    pub search: TextEdit,
    pub expanded: Option<String>,
    /// A linked account's [`account_key`] or an app's id.
    pub confirming: Option<String>,
    /// The page was entered, and the core asked.
    pub asked: bool,
}

/// What the desktop said of itself as Settings opened; none where it
/// can't do it (the preview, a build without the root crate).
#[derive(Clone, Copy, Debug, Default)]
pub struct Platform {
    pub autostart: Option<Autostart>,
    pub discord_links: Option<bool>,
}

/// What the page's fields hold.
#[derive(Default)]
pub struct GamesUi {
    pub executable: TextEdit,
    pub name: TextEdit,
    /// The custom game being edited, by its place.
    pub editing: Option<usize>,
    pub invalid: bool,
    pub blocked: TextEdit,
    pub blocked_invalid: bool,
    /// The games detection found, while their list is open.
    pub detected: Option<Vec<String>>,
}

/// What the Sounds page keeps between frames.
#[derive(Default)]
pub struct SoundsUi {
    /// A call tone playing as a preview, stopped as it's dropped.
    pub ring_preview: Option<Ringer>,
    /// Entrance sounds: the server chosen ("All servers" first).
    pub entrance_server: usize,
    /// Whether Choose's list of sounds is open.
    pub choosing: bool,
}

/// An installed package as Settings lists it, with the colours it
/// resolves to.
pub struct Packaged {
    pub id: String,
    pub name: String,
    pub description: String,
    pub authors: Vec<String>,
    pub palette: palette::Theme,
    /// What its person can switch, choose or slide in it.
    pub options: Vec<icebreak_core::themes::options::ThemeOption>,
    /// What it makes of the window behind it, if anything.
    pub window: Option<window::Window>,
}

/// What Settings has read of the themes, kept while it's open.
#[derive(Default)]
pub struct Shelf {
    pub loaded: bool,
    pub custom: Vec<Custom>,
    pub installed: Vec<Packaged>,
    /// Installed themes that couldn't be opened, and why.
    pub refused: Vec<(String, String)>,
}

impl Shelf {
    /// Reads the themes again, as Settings opens Appearance or Themes.
    pub fn load(w: &mut Window) {
        let custom = custom_of(&w.prefs);
        let (installed, refused) = installed(&w.prefs, w.client.root());
        let shelf = &mut w.areas.themes.shelf;
        shelf.custom = custom;
        shelf.installed = installed;
        shelf.refused = refused;
        shelf.loaded = true;
    }

    /// The name theme `id` goes by.
    pub fn name<'a>(&'a self, id: &'a str) -> Option<&'a str> {
        if let Some(built_in) = palette::find(id) {
            return Some(built_in.name);
        }
        self.custom
            .iter()
            .find(|custom| custom.id == id)
            .map(|custom| custom.name.as_str())
            .or_else(|| {
                self.installed
                    .iter()
                    .find(|package| package.id == id)
                    .map(|package| package.name.as_str())
            })
    }
}

/// The person's own themes, as `layout.toml` keeps them.
pub fn custom_of(prefs: &Prefs) -> Vec<Custom> {
    prefs.get("custom_themes").unwrap_or_default()
}

/// Every installed package that opens, and those that don't, with why.
pub fn installed(prefs: &Prefs, root: &Path) -> (Vec<Packaged>, Vec<(String, String)>) {
    let choices: BTreeMap<String, Choices> = prefs.get("theme_options").unwrap_or_default();
    let (found, mut refused) = Themes::open(root).installed_and_refused();
    let mut shown = Vec::with_capacity(found.len());
    for theme in found {
        let none = Choices::default();
        let chosen = choices.get(&theme.id).unwrap_or(&none);
        match palette_of(&theme.package, chosen) {
            Ok((palette, window)) => shown.push(Packaged {
                name: theme.package.name.clone(),
                description: theme.package.description.clone(),
                authors: theme.package.authors.clone(),
                options: theme.package.options.clone(),
                id: theme.id,
                palette,
                window,
            }),
            Err(error) => refused.push((theme.id, error)),
        }
    }
    (shown, refused)
}

/// A colour's field: its name as `layout.toml` has it, its text, the text
/// last read, and whether that's a colour.
pub struct Field {
    pub token: String,
    pub text: TextEdit,
    pub seen: String,
    pub wrong: bool,
}

/// The editor while it's open.
pub struct Editor {
    /// The theme edited, by id; none for a new one.
    pub editing: Option<String>,
    pub base: &'static str,
    pub theme: palette::Theme,
    /// The parts it colours on its own; the rest follow its colours.
    pub parts: palette::Parts,
    pub name: TextEdit,
    pub fields: Vec<Field>,
    /// The theme a new one started as, among `palette::starts`.
    pub start: usize,
    /// Delete was pressed once; the next press deletes.
    pub confirming: bool,
    /// The window's look before the editor opened, for Cancel.
    pub before: Look,
}

impl Editor {
    pub fn new(
        editing: Option<String>,
        base: &'static str,
        theme: palette::Theme,
        parts: palette::Parts,
        name: &str,
        before: Look,
    ) -> Self {
        let mut editor = Self {
            editing,
            base,
            theme,
            parts,
            name: TextEdit::new(name),
            fields: Vec::new(),
            start: 0,
            confirming: false,
            before,
        };
        editor.fill();
        editor
    }

    /// Every field's text from the theme's colours.
    pub fn fill(&mut self) {
        self.fields = palette::Theme::NAMES
            .iter()
            .map(|name| palette::token(name))
            .chain(palette::Parts::TOKENS.iter().map(|&part| part.to_owned()))
            .enumerate()
            .filter_map(|(index, token)| {
                let hex = palette::hex(self.colour(index)?);
                Some(Field {
                    token,
                    text: TextEdit::new(&hex),
                    seen: hex,
                    wrong: false,
                })
            })
            .collect();
    }

    /// Field `index`'s colour as the window shows it: a part not set shows
    /// the colour it follows.
    pub fn colour(&self, index: usize) -> Option<palette::Colour> {
        match index.checked_sub(palette::Theme::NAMES.len()) {
            None => self.theme.colour(index),
            Some(part) => self.parts.shown(part, &self.theme),
        }
    }

    /// Gives field `index` `colour`; a part takes it as its own. The parts
    /// not set show the colours they follow.
    pub fn set(&mut self, index: usize, colour: palette::Colour) -> bool {
        if self.colour(index) == Some(colour) {
            return false;
        }
        match index.checked_sub(palette::Theme::NAMES.len()) {
            None => {
                let Some(slot) = self.theme.colour_mut(index) else {
                    return false;
                };
                *slot = colour;
                let first = palette::Theme::NAMES.len();
                for part in 0..palette::Parts::TOKENS.len() {
                    if self.parts.own(part) == Some(None)
                        && let Some(shown) = self.parts.shown(part, &self.theme)
                        && let Some(field) = self.fields.get_mut(first + part)
                    {
                        let hex = palette::hex(shown);
                        field.text.replace_text(&hex);
                        (field.seen, field.wrong) = (hex, false);
                    }
                }
            }
            Some(part) => {
                let Some(slot) = self.parts.own_mut(part) else {
                    return false;
                };
                *slot = Some(colour);
            }
        }
        true
    }

    pub fn valid(&self) -> bool {
        self.fields.iter().all(|field| !field.wrong)
    }

    /// The name in the field, or "My theme" if it holds none.
    pub fn kept_name(&self) -> String {
        match self.name.text.trim() {
            "" => tr("My theme").to_owned(),
            name => name.to_owned(),
        }
    }

    /// The theme as a file to share, and the name to suggest for it.
    pub fn file(&self) -> Option<(String, String)> {
        let name = self.valid().then(|| self.kept_name())?;
        let text = palette::export(&name, self.base, &self.theme, &self.parts);
        Some((palette::file_name(&name), text))
    }
}

/// An installed package showing for a while: the look to go back to and
/// when.
pub struct Trial {
    pub id: String,
    pub name: String,
    pub before: Look,
    pub until: Instant,
}

/// The colours an installed package resolves to, dark where it has both.
pub fn palette_of(
    package: &icebreak_core::themes::package::Package,
    choices: &Choices,
) -> Result<(palette::Theme, Option<window::Window>), String> {
    let wanted = match choices.get(options::MODE).and_then(|v| v.as_str()) {
        Some("light") => Mode::Light,
        _ => Mode::Dark,
    };
    let resolved = package
        .resolve_with(package.mode_for(wanted), choices)
        .map_err(|error| error.to_string())?;
    let mut colours = palette::find(&resolved.base).map_or(palette::YAP, |base| base.theme);
    colours.dark = resolved.dark;
    for (token, paint) in &resolved.colours {
        if let Some(slot) = palette::token_index(token).and_then(|index| colours.colour_mut(index))
        {
            *slot = palette::Colour::from_argb(paint.solid());
        }
    }
    Ok((colours, resolved.window))
}

/// Themes' tabs, which a [`Place`] can open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Installed,
    Marketplace,
    AddFromUrl,
    Create,
}

/// What a page asked a file for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Game Activity: a game's executable.
    Game,
    /// Game Activity: a program never shown as a game.
    NeverGame,
    /// Appearance: a theme file to import.
    ThemeImport,
    /// Themes' editor: where to save the theme as a file.
    ThemeExport,
    /// Appearance: font files to draw the window in.
    Fonts,
    /// Window: a picture for the app's icon, or the tray's when false.
    Icon(bool),
}

/// A name and the extensions it takes, for a dialog's filter.
pub type Filters = Vec<(&'static str, &'static [&'static str])>;

/// A dialog a Settings page asked for.
pub struct SettingsAsk {
    /// Takes the files chosen, once each has a path: Settings' own.
    pub picked: fn(&mut Window, Purpose, &[std::path::PathBuf]),
    pub purpose: Purpose,
    pub title: &'static str,
    pub filters: Filters,
    /// Open more than one file.
    pub many: bool,
    /// Ask where to save, suggesting this name.
    pub save: Option<String>,
}

/// The colours theme `id` shows, from the built-in, the person's own or an
/// installed package; none for one that's gone.
pub fn colours(id: &str, custom: &[Custom], packaged: &[Packaged]) -> Option<palette::Theme> {
    if let Some((_, theme, _)) = palette::lookup(id, custom) {
        return Some(theme);
    }
    packaged
        .iter()
        .find(|package| package.id == id)
        .map(|package| package.palette)
}


/// The window's look as it starts: the theme `layout.toml` chose, read
/// from disk only when it's an installed package.
pub fn theme_look(prefs: &Prefs, root: &Path) -> Look {
    let Some(id) = prefs.theme.as_deref() else {
        return Look::from_id(None).1;
    };
    let custom = custom_of(prefs);
    if let Some((_, theme, _)) = palette::lookup(id, &custom) {
        return Look::of(&theme);
    }
    let (packaged, _) = installed(prefs, root);
    colours(id, &custom, &packaged).map_or_else(|| Look::from_id(None).1, |theme| Look::of(&theme))
}
