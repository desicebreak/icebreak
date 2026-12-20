/// A Discord link preview or bot card. Empty texts are left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Embed {
    /// The RGB colour of the bar down its side.
    pub color: Option<u32>,
    /// The site, such as "YouTube".
    pub provider: String,
    pub author: String,
    pub title: String,
    /// Where the title leads.
    pub url: String,
    /// Markdown.
    pub description: String,
    pub fields: Vec<EmbedField>,
    pub footer: String,
    /// Its large picture is a video's poster, which opens `url`.
    pub video: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbedField {
    pub name: String,
    /// Markdown.
    pub value: String,
    /// Shares a row with the inline fields beside it.
    pub inline: bool,
}

/// A Discord message's container of components, or a run of components
/// outside one, which shows without a frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub framed: bool,
    /// The RGB colour of a container's accent bar.
    pub color: Option<u32>,
    pub rows: Vec<CardRow>,
    /// Came from a `type: "components"` link-preview embed rather than top-level
    /// message components.
    pub from_embed: bool,
    /// The link was inside a spoiler, which covers the entire card.
    pub spoiler: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardRow {
    /// Markdown, and what a section shows beside it.
    Text {
        text: String,
        beside: Option<Beside>,
    },
    /// The attachments placed [`Placement::Component`] with this slot: a
    /// gallery's pictures, or a file.
    Media(usize),
    /// A gap, and with `divider` a line across it.
    Separator {
        divider: bool,
        large: bool,
    },
    Buttons(Vec<CardButton>),
    /// A menu, by what it shows before it's opened.
    Select {
        text: String,
        disabled: bool,
        kind: u64,
        custom_id: String,
        options: Vec<CardOption>,
        defaults: Vec<String>,
        channel_types: Vec<u64>,
        min_values: u64,
        max_values: u64,
    },
    /// Components of a kind Icebreak can't show.
    Unknown,
}

/// What a section shows beside its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Beside {
    /// The picture placed [`Placement::Component`] with this slot.
    Thumbnail(usize),
    Button(CardButton),
}

/// An app's button. Only a link's does anything in Icebreak: the others
/// would ask the app, which Icebreak can't yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardButton {
    /// Its emoji, a custom one by `:name:`, then its label.
    pub label: String,
    pub style: ButtonStyle,
    /// Where a link button leads.
    pub url: Option<String>,
    /// What its app knows it by, when using it asks the app.
    pub custom_id: Option<String>,
    /// What a premium button offers in its app's store.
    pub sku_id: Option<String>,
    pub disabled: bool,
}

/// An option of a select menu in an app's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardOption {
    pub label: String,
    pub value: String,
    pub description: Option<String>,
    pub default: bool,
    /// Shown before its label: the emoji itself, or a custom one by
    /// `:name:`.
    pub emoji: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Success,
    Danger,
    Link,
    Premium,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForwardOrigin {
    /// The conversation the original message was sent in (its room id).
    pub room: String,
    /// The original message's timeline item (`d:{id}` on Discord).
    pub item: String,
    /// When the original message was sent, in seconds since the Unix epoch;
    /// zero when unknown.
    pub timestamp: u64,
}
