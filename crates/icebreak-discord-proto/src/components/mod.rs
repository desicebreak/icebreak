//! A message's components: the buttons and menus apps put under a message,
//! and the cards of text, pictures and files that make up a message sent
//! with the `IS_COMPONENTS_V2` flag, as Discord's own notices are. See
//! <https://docs.discord.food/resources/components>.
//!
//! The tree flattens into [`Card`]s of [`Row`]s, nested no deeper than the
//! UI draws: a container is a card, and components outside one share a card
//! without a frame. Pictures and files go among the message's attachments,
//! placed by a slot their row names, as embeds' do.

use serde_json::Value;

use crate::message::{
    Attachment, IS_SPOILER, PREVIEW_HEIGHT, PREVIEW_WIDTH, Shown, VIEW_HEIGHT, VIEW_WIDTH,
    alt_text, animated, preview_url, scaled_url,
};

mod select;

use select::*;

/// The message flag of a message made of components alone, without content
/// or embeds.
pub const IS_COMPONENTS_V2: u64 = 1 << 15;

const ACTION_ROW: u64 = 1;

const BUTTON: u64 = 2;

const STRING_SELECT: u64 = 3;

const USER_SELECT: u64 = 5;

const ROLE_SELECT: u64 = 6;

const MENTIONABLE_SELECT: u64 = 7;

const CHANNEL_SELECT: u64 = 8;

const SECTION: u64 = 9;

const TEXT_DISPLAY: u64 = 10;

const THUMBNAIL: u64 = 11;

const MEDIA_GALLERY: u64 = 12;

const FILE: u64 = 13;

const SEPARATOR: u64 = 14;

const CONTAINER: u64 = 17;

/// The separator spacing that leaves a large gap.
const LARGE: u64 = 2;

/// The size a section's thumbnail is downloaded at: twice what it shows at,
/// for high-DPI displays.
const THUMBNAIL_SIZE: u64 = 170;

/// A container, or a run of components outside one.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Card {
    /// A container's, which shows framed, with its accent bar when it has
    /// a colour.
    pub framed: bool,
    pub color: Option<u32>,
    pub rows: Vec<Row>,
    /// Came from a `type: "components"` link-preview embed rather than top-level
    /// message components, so link-preview settings and suppress-embeds apply.
    #[serde(default)]
    pub from_embed: bool,
    /// The link was inside a spoiler, which covers the entire card.
    #[serde(default)]
    pub spoiler: bool,
}

impl Card {
    /// The Markdown of its texts, in order.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().filter_map(|row| match row {
            Row::Text { text, .. } if !text.is_empty() => Some(text.as_str()),
            _ => None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Row {
    /// Discord Markdown with mentions still as `<@id>`, and what a section
    /// shows beside it.
    Text {
        text: String,
        beside: Option<Beside>,
    },
    /// The attachments placed [`Shown::Component`] with this slot: a
    /// gallery's pictures, or a file.
    Media(usize),
    /// A gap, and with `divider` a line across it.
    Separator {
        divider: bool,
        large: bool,
    },
    Buttons(Vec<Button>),
    /// A menu, by what it shows before it's opened: the options picked by
    /// default, or its placeholder.
    /// A select menu, by the options it picks by default or its
    /// placeholder; `kind` is its component type, 3 for its own options and
    /// 5 to 8 for users, roles, both or channels, of `channel_types`.
    Select {
        text: String,
        disabled: bool,
        #[serde(default)]
        kind: u64,
        #[serde(default)]
        custom_id: String,
        #[serde(default)]
        options: Vec<SelectOption>,
        #[serde(default)]
        defaults: Vec<String>,
        #[serde(default)]
        channel_types: Vec<u64>,
        #[serde(default)]
        min_values: u64,
        #[serde(default)]
        max_values: u64,
    },
    /// Components of a kind Icebreak can't show, one or more.
    Unknown,
}

/// What a section shows beside its text.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Beside {
    /// The picture placed [`Shown::Component`] with this slot.
    Thumbnail(usize),
    Button(Button),
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Button {
    pub label: String,
    /// In Discord's markup: the emoji itself, or `<:name:id>`.
    pub emoji: Option<String>,
    pub style: Style,
    /// Where a link button leads.
    pub url: Option<String>,
    /// What its app knows it by, when using it asks the app.
    pub custom_id: Option<String>,
    /// What a premium button offers in its app's store.
    pub sku_id: Option<String>,
    pub disabled: bool,
}

/// An option of a string select menu.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SelectOption {
    pub label: String,
    pub value: String,
    pub description: Option<String>,
    pub default: bool,
    /// Shown before its label, in Discord's markup, as a button's.
    #[serde(default)]
    pub emoji: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Style {
    Primary,
    Secondary,
    Success,
    Danger,
    Link,
    Premium,
}

/// A message's components as cards, and their pictures and files as
/// attachments, placed by slot.
#[derive(Default)]
pub struct Parsed {
    pub cards: Vec<Card>,
    pub media: Vec<Attachment>,
}

pub fn parse(components: &Value) -> Parsed {
    let mut parsed = Parsed::default();
    parsed.append(components, false);
    parsed
}

impl Parsed {
    /// Appends `components` into this parsed set, continuing `Shown::Component`
    /// slot numbers so top-level message components and `type: "components"`
    /// embeds never collide. When `from_embed` is true, media loads through
    /// Discord's media proxy (`proxy_url`) and cards/attachments are marked as
    /// coming from an embed.
    pub(crate) fn append(&mut self, components: &Value, from_embed: bool) {
        let loose_card = || Card {
            from_embed,
            ..Card::default()
        };
        let mut loose = loose_card();
        for component in components.as_array().into_iter().flatten() {
            if component["type"].as_u64() == Some(CONTAINER) {
                if !loose.rows.is_empty() {
                    self.cards.push(loose);
                    loose = loose_card();
                }
                let spoiler = component["spoiler"].as_bool().unwrap_or(false);
                let mut card = Card {
                    framed: true,
                    color: component["accent_color"]
                        .as_u64()
                        .and_then(|color| u32::try_from(color).ok()),
                    from_embed,
                    ..Card::default()
                };
                for inner in component["components"].as_array().into_iter().flatten() {
                    self.row(inner, spoiler, from_embed, &mut card.rows);
                }
                self.cards.push(card);
            } else {
                self.row(component, false, from_embed, &mut loose.rows);
            }
        }
        if !loose.rows.is_empty() {
            self.cards.push(loose);
        }
    }

    /// The slot the next row's media takes.
    fn slot(&self) -> usize {
        self.media
            .iter()
            .filter_map(|media| match media.shown {
                Shown::Component(slot) => Some(slot + 1),
                _ => None,
            })
            .max()
            .unwrap_or_default()
    }

    /// Adds `component`'s row to `rows`, unless Icebreak can't show it.
    fn row(&mut self, component: &Value, spoiler: bool, from_embed: bool, rows: &mut Vec<Row>) {
        let row = match component["type"].as_u64().unwrap_or_default() {
            TEXT_DISPLAY => text(component).map(|text| Row::Text { text, beside: None }),
            SECTION => {
                let text = component["components"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(text)
                    .collect::<Vec<_>>()
                    .join("\n");
                let accessory = &component["accessory"];
                let beside = match accessory["type"].as_u64() {
                    Some(THUMBNAIL) => {
                        let slot = self.slot();
                        let spoiler = spoiler || accessory["spoiler"].as_bool().unwrap_or(false);
                        let size = (THUMBNAIL_SIZE, THUMBNAIL_SIZE);
                        media(&accessory["media"], slot, size, spoiler, from_embed).map(
                            |mut picture| {
                                picture.description = alt_text(&accessory["description"]);
                                self.media.push(picture);
                                Beside::Thumbnail(slot)
                            },
                        )
                    }
                    Some(BUTTON) => button(accessory, from_embed).map(Beside::Button),
                    _ => None,
                };
                (!text.is_empty() || beside.is_some()).then_some(Row::Text { text, beside })
            }
            MEDIA_GALLERY => {
                let slot = self.slot();
                let before = self.media.len();
                self.media.extend(
                    component["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|item| {
                            let spoiler = spoiler || item["spoiler"].as_bool().unwrap_or(false);
                            let mut picture = media(
                                &item["media"],
                                slot,
                                (PREVIEW_WIDTH, PREVIEW_HEIGHT),
                                spoiler,
                                from_embed,
                            )?;
                            picture.description = alt_text(&item["description"]);
                            Some(picture)
                        }),
                );
                (self.media.len() > before).then_some(Row::Media(slot))
            }
            FILE => {
                let slot = self.slot();
                let spoiler = spoiler || component["spoiler"].as_bool().unwrap_or(false);
                file(component, slot, spoiler, from_embed).map(|file| {
                    self.media.push(file);
                    Row::Media(slot)
                })
            }
            SEPARATOR => Some(Row::Separator {
                divider: component["divider"].as_bool().unwrap_or(true),
                large: component["spacing"].as_u64() == Some(LARGE),
            }),
            ACTION_ROW => {
                let inner = component["components"].as_array();
                let first = inner.and_then(|inner| inner.first());
                match first.and_then(|first| first["type"].as_u64()) {
                    Some(BUTTON) => {
                        let buttons: Vec<_> = inner
                            .into_iter()
                            .flatten()
                            .filter_map(|button_value| button(button_value, from_embed))
                            .collect();
                        (!buttons.is_empty()).then_some(Row::Buttons(buttons))
                    }
                    Some(
                        STRING_SELECT | USER_SELECT | ROLE_SELECT | MENTIONABLE_SELECT
                        | CHANNEL_SELECT,
                    ) => first.map(|value| select(value, from_embed)),
                    _ => None,
                }
            }
            // Content inventory entries, checkpoint cards and kinds newer
            // than Icebreak, told of once for a run of them.
            _ => (rows.last() != Some(&Row::Unknown)).then_some(Row::Unknown),
        };
        rows.extend(row);
    }
}

/// A text display's Markdown, when it has any.
fn text(component: &Value) -> Option<String> {
    if component["type"].as_u64() != Some(TEXT_DISPLAY) {
        return None;
    }
    component["content"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

/// A button as it shows. Premium buttons name a purchase in Discord's store.
fn button(component: &Value, from_embed: bool) -> Option<Button> {
    let style = match component["style"].as_u64()? {
        1 => Style::Primary,
        2 => Style::Secondary,
        3 => Style::Success,
        4 => Style::Danger,
        5 => Style::Link,
        6 => Style::Premium,
        _ => return None,
    };
    let emoji = emoji(&component["emoji"]);
    let label = component["label"].as_str().unwrap_or_default().to_owned();
    if label.is_empty() && emoji.is_none() && style != Style::Premium {
        return None;
    }
    Some(Button {
        label,
        emoji,
        style,
        url: component["url"]
            .as_str()
            .filter(|_| style == Style::Link)
            .map(str::to_owned),
        // Discord disables app interactions in component embeds. Only
        // link buttons can be used there, and only to open their URL.
        custom_id: component["custom_id"]
            .as_str()
            .filter(|_| !from_embed)
            .map(str::to_owned),
        sku_id: component["sku_id"]
            .as_str()
            .filter(|_| !from_embed)
            .map(str::to_owned),
        disabled: (from_embed && style != Style::Link)
            || component["disabled"].as_bool().unwrap_or(false),
    })
}

/// A partial emoji object in Discord's markup: the emoji itself, or
/// `<:name:id>`.
fn emoji(emoji: &Value) -> Option<String> {
    match (emoji["id"].as_str(), emoji["name"].as_str()) {
        (Some(id), name) => {
            let prefix = if emoji["animated"].as_bool().unwrap_or(false) {
                "a"
            } else {
                ""
            };
            Some(format!("<{prefix}:{}:{id}>", name.unwrap_or("emoji")))
        }
        (None, Some(name)) => Some(name.to_owned()),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests;
