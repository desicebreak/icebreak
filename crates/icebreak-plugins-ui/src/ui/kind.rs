use super::*;

/// What a widget tree's cell is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Text,
    Heading,
    /// A group's heading, as Settings' THEME: small bold capitals.
    Caption,
    /// A dialog's or a page's title, larger than a heading.
    Title,
    /// One row of a list, as Settings' lists draw theirs: a picture (`src`),
    /// its name (`text`) with `description` under it, and its actions
    /// (`cells`) at the end; pressed as a whole when it has an `id`.
    Item,
    /// What a list or page shows with nothing in it: one of Icebreak's icons
    /// (`icon`), what isn't there (`text`) and what to do (`description`),
    /// centred.
    Empty,
    /// A setting's row, as Settings draws one: `text` with `description`
    /// under it at the start, and `cells` (its controls) at the end.
    Setting,
    Muted,
    Code,
    Badge,
    Icon,
    Image,
    Button,
    Link,
    Toggle,
    Select,
    /// A few choices side by side on a sunken track, the chosen one raised:
    /// Settings' own row of choices.
    Segmented,
    Input,
    Slider,
    Progress,
    Divider,
    Spacer,
    /// A drop-down of `options`, `value` the chosen one.
    Dropdown,
    /// A number field: `value`, between `min` and `max` when they're given,
    /// in steps of `step`.
    Number,
    /// A text field of several lines.
    Textarea,
    /// A colour, `#rrggbb`, chosen from swatches or typed.
    Color,
    /// A colour shown, not chosen: a small square of `colour` with `text`
    /// beside it, as a role's dot.
    Swatch,
    /// Something is happening: a turning mark beside `text`.
    Spinner,
    /// `items`, each markdown, numbered when `ordered`.
    List,
    /// `header` over `table`'s rows, each cell markdown.
    Table,
    /// `tabs`, one shown at a time; which one the window keeps.
    Tabs,
    /// `text` over `rows`, folded open or shut by the person.
    Section,
    /// `cells` laid out in `columns`.
    Grid,
    /// A picture over its label in one card of a fixed width, a button when it
    /// has an `id`: a picker's choice, laid out in a grid that lines up.
    Tile,
    /// The plugin's manifest settings, drawn and saved as its page draws them,
    /// where this row is: only on the plugin's own settings page, and nothing
    /// anywhere else. `options` names the settings' keys it shows, every
    /// shown setting when empty.
    SettingsForm,
}

impl Kind {
    /// It reports what the person does with it, by its id.
    pub const fn interactive(self) -> bool {
        matches!(
            self,
            Self::Button
                | Self::Link
                | Self::Toggle
                | Self::Select
                | Self::Segmented
                | Self::Input
                | Self::Slider
                | Self::Dropdown
                | Self::Number
                | Self::Textarea
                | Self::Color
        )
    }

    /// The window keeps something of it by its id (an open tab, a folded
    /// section), so it needs one as a control does.
    pub const fn keeps_state(self) -> bool {
        matches!(self, Self::Tabs | Self::Section)
    }

    /// It holds other rows or cells.
    pub const fn container(self) -> bool {
        matches!(
            self,
            Self::Tabs | Self::Section | Self::Grid | Self::Setting | Self::Item
        )
    }

    /// It holds cells of its own (`cells`).
    pub const fn holds_cells(self) -> bool {
        matches!(self, Self::Grid | Self::Setting | Self::Item)
    }
}

/// What a slot lets a tree be: how many rows and cells, how deep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub nodes: usize,
    pub depth: usize,
}

impl Limits {
    /// A small surface's: a toast, a message's decoration, a row of buttons.
    pub const SMALL: Self = Self {
        nodes: TREE_NODES,
        depth: TREE_DEPTH,
    };
    /// A large surface's: a banner, a dialog, a page.
    pub const PAGE: Self = Self {
        nodes: PAGE_NODES,
        depth: TREE_DEPTH,
    };
}

/// A cell's colour, as a token the theme maps: plugins name no colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Normal,
    Muted,
    Accent,
    Success,
    Warning,
    Danger,
    /// A link's ink, as an embed's title that leads somewhere.
    Link,
    /// The colour of Discord's status dot for someone online (the theme's live
    /// green), idle or on do not disturb, so a mark of a status matches the
    /// dot on the avatar.
    StatusOnline,
    StatusIdle,
    StatusDnd,
}

/// A button's face, as Icebreak's own buttons have them: one main action in
/// the accent, the neutral face, a red one for what destroys, one with no
/// face until it is pointed at, the accent's words, and the green one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Variant {
    Primary,
    #[default]
    Secondary,
    Danger,
    Ghost,
    Link,
    Success,
}

/// A plugin's widgets for one slot: rows of cells, as Slint can't draw a
/// tree of any depth.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    #[serde(default)]
    pub rows: Vec<Row>,
    /// The part it is drawn as, `<plugin-id>/<name>`, when its plugin's
    /// manifest names one for its slot ([`part_id`]). The bridge sets it, not
    /// the tree's JSON, so a plugin can only be a part its manifest declares.
    #[serde(skip)]
    pub part: Option<String>,
    /// What a dialog is about, which its widgets' inputs name: set by the
    /// bridge from `ui.open_dialog`'s `subject`.
    #[serde(skip)]
    pub subject: Option<String>,
    /// A dialog the person can't close (`ui.open_dialog` `lock`, under
    /// `ui.lock`): the window draws no close button and ignores Escape and
    /// clicks outside it. Set by the bridge, never by the tree's JSON.
    #[serde(skip)]
    pub lock: bool,
    /// What a click on a toast does, when `ui.toast` named a room or an id:
    /// set by the bridge, never by the tree's JSON.
    #[serde(skip)]
    pub click: Option<Box<Click>>,
    /// A toast's card, when `ui.toast` made the tree (its words are the
    /// tree's one text cell, its picture an image cell before it): set by
    /// the bridge, never by the tree's JSON. A tree a plugin draws in the
    /// toast slot itself has none and is drawn as it is, in a card.
    #[serde(skip)]
    pub toast: Option<Box<ToastCard>>,
}

/// What `ui.toast` gave a toast besides its words: the bold title, the muted
/// line saying where it came from, the picture's source (as an image cell's
/// `src`), the name its initial falls back to, and how long it shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToastCard {
    pub title: String,
    pub from: String,
    pub avatar: String,
    /// One of Icebreak's icons by name, which leads a toast with no picture.
    pub icon: String,
    /// The person's own time in milliseconds, `Some(0)` until it's closed,
    /// or `None` for the time the person chose.
    pub timeout_ms: Option<u64>,
}

/// A click a plugin asked for on its own toast or notification: the room it
/// opens, and the id its `clicked` input carries (empty when it gave none).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Click {
    pub room: Option<String>,
    pub id: String,
    /// The message in `room` the click jumps to.
    pub message: Option<String>,
}

impl Click {
    /// The click `room` and `id` ask for, or none when they name neither: a
    /// toast or notification without them is only a line.
    pub fn asked(room: Option<String>, id: Option<String>) -> Option<Self> {
        let room = room.filter(|room| !room.trim().is_empty());
        if room.is_none() && id.is_none() {
            return None;
        }
        Some(Self {
            room,
            id: id.unwrap_or_default(),
            message: None,
        })
    }
}

/// The part a plugin's tree in `slot` is drawn as: `asked`, which the
/// manifest's `parts` must give that slot, or else the first name they give it;
/// `None` when they give it none. Refused, with the reason, for a name the
/// manifest doesn't declare or gives another slot.
pub fn part_id(
    plugin: &str,
    parts: &[PartDecl],
    slot: Slot,
    asked: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(asked) = asked else {
        return Ok(parts
            .iter()
            .find(|part| part.slot == slot.id())
            .map(|part| manifest::part_id(plugin, &part.name)));
    };
    match parts.iter().find(|part| part.name == asked) {
        None => Err(format!("the manifest names no part `{asked}`")),
        Some(part) if part.slot != slot.id() => Err(format!(
            "the manifest gives the part `{asked}` to the {} slot, not {}",
            part.slot,
            slot.id()
        )),
        Some(part) => Ok(Some(manifest::part_id(plugin, &part.name))),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// Drawn as a card: a wash over the ground it lies on and a hairline
    /// round it, so it shows on a page, a dialog and a toast alike.
    #[serde(default)]
    pub framed: bool,
    /// Steps in from the start, 0 to 3.
    #[serde(default)]
    pub indent: u8,
    /// Its cells centred across its width, as a player's buttons are.
    #[serde(default)]
    pub center: bool,
    /// A framed row's colour, `#rrggbb`: under a message, the bar at the
    /// left of its card, as a link's or a bot's embed has one.
    #[serde(default)]
    pub colour: String,
    #[serde(default)]
    pub cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    #[serde(default)]
    pub kind: Kind,
    /// What an interactive cell reports itself as.
    #[serde(default)]
    pub id: String,
    /// Markdown for text, a label for a control.
    #[serde(default)]
    pub text: String,
    /// What a setting's row, a toggle or a list's row says under its label:
    /// plain words in the muted ink.
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tone: Tone,
    /// Its own colour, `#rrggbb`, in place of the tone's ink, on the cells
    /// that draw words or a badge; a swatch's colour.
    #[serde(default)]
    pub colour: String,
    /// An input's text, a select's chosen option, a slider's or a progress
    /// bar's number.
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub checked: bool,
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// An icon's or image's picture: the plugin's own asset, or a URL
    /// through the network gate. Not drawn until the runtime fetches them.
    /// A button's `src` is a logo before its words (a service's, on a link).
    #[serde(default)]
    pub src: String,
    #[serde(default)]
    pub options: Vec<String>,
    /// A drop-down's pictures, one per option by its place (a server's icon,
    /// a person's avatar), each as an image's `src`; an empty one has none.
    #[serde(default)]
    pub icons: Vec<String>,
    /// A slider's or progress bar's range.
    #[serde(default)]
    pub min: f32,
    #[serde(default = "one")]
    pub max: f32,
    /// A number field's step; 0 takes any number.
    #[serde(default)]
    pub step: f32,
    /// Said when the pointer rests on it, plain text.
    #[serde(default)]
    pub tooltip: String,
    /// A button's icon, one of Icebreak's own by name ([`ICONS`]); the text
    /// is then what the tooltip and a screen reader say. A name this build
    /// doesn't have draws the text instead.
    #[serde(default)]
    pub icon: String,
    /// A button's face ([`Variant`]); the neutral one when not given.
    #[serde(default)]
    pub variant: Variant,
    /// A button drawn small (28 px tall), as in a row or a list; a
    /// progress bar drawn thin (3 px), as a player's seek bar.
    #[serde(default)]
    pub small: bool,
    /// A progress bar, a slider or a drop-down as wide as its row, on a line
    /// of its own.
    #[serde(default)]
    pub fill: bool,
    /// Drawn at its row's end (with the row's other end cells after it), or
    /// at a grid cell's end, as a dialog's buttons or a row's action are.
    #[serde(default)]
    pub end: bool,
    /// A section's rows.
    #[serde(default)]
    pub rows: Vec<Row>,
    /// A grid's cells.
    #[serde(default)]
    pub cells: Vec<Cell>,
    /// How many columns a grid lays its cells in, 1 to [`COLUMNS`].
    #[serde(default)]
    pub columns: u8,
    /// A `tabs` cell's tabs.
    #[serde(default)]
    pub tabs: Vec<Pane>,
    /// A list's items, markdown.
    #[serde(default)]
    pub items: Vec<String>,
    /// A list is numbered.
    #[serde(default)]
    pub ordered: bool,
    /// A table's column names, and its rows of cells.
    #[serde(default)]
    pub header: Vec<String>,
    #[serde(default)]
    pub table: Vec<Vec<String>>,
    /// A section starts folded shut.
    #[serde(default)]
    pub collapsed: bool,
    /// The part of an image's or tile's picture shown, `[x, y, width,
    /// height]` in its own pixels: one frame of an atlas.
    #[serde(default)]
    pub crop: Option<[u32; 4]>,
    /// The picture drawn pixel-sharp (nearest neighbour), for pixel art.
    #[serde(default)]
    pub pixelated: bool,
    /// An image's or tile picture's size on screen, 8 to [`PICTURE_SIDE`].
    #[serde(default)]
    pub width: Option<f32>,
    #[serde(default)]
    pub height: Option<f32>,
    /// Drawn as the chosen one: an accent ring round it (a list's row: lit).
    #[serde(default)]
    pub selected: bool,
    /// Its picture drawn round, as an avatar is.
    #[serde(default)]
    pub round: bool,
    /// What an image or tile shows while the pointer is on it: another
    /// picture, or (with `hover_crop` alone) another part of the same.
    #[serde(default)]
    pub hover_src: String,
    #[serde(default)]
    pub hover_crop: Option<[u32; 4]>,
    /// The pictures of the custom emoji the `text` names by Discord's markup
    /// (`<:name:id>`, `<a:name:id>`), as [`emoji_markup`] finds them: the
    /// window fetches these and draws each in the words' place. Filled when
    /// the tree is checked, never read from a plugin.
    #[serde(skip)]
    pub emoji_pictures: Vec<String>,
    /// Streamer mode covers it: `true` as what plugins mark private, or a
    /// surface's name ([`PRIVATE_SURFACES`]) to follow that surface's
    /// switch and level; `false` or none leaves it as it is.
    #[serde(default, deserialize_with = "private_cover")]
    pub private: Option<String>,
}

/// One custom emoji named in a text by Discord's markup: where its markup
/// sits in the text, its name, and its picture's address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmojiMarkup {
    pub range: std::ops::Range<usize>,
    pub name: String,
    pub url: String,
}

/// The custom emoji `text` names by Discord's markup (`<:name:id>`,
/// `<a:name:id>`), in order: what a text cell draws as pictures.
pub fn emoji_markup(text: &str) -> Vec<EmojiMarkup> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find('<') {
        let start = from + open;
        let Some(close) = text[start..].find('>') else {
            break;
        };
        let end = start + close + 1;
        let markup = &text[start..end];
        if (markup.starts_with("<:") || markup.starts_with("<a:"))
            && let Some(emoji) =
                icebreak_plugin_api::shapes::emoji(markup).filter(|emoji| emoji.id.is_some())
        {
            found.push(EmojiMarkup {
                range: start..end,
                name: emoji.name,
                url: emoji.url.unwrap_or_default(),
            });
        }
        from = end;
    }
    found
}
