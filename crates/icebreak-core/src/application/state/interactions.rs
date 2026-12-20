//! Bots' buttons, select menus and the forms they open, used as this
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;
use crate::chat::Interaction;
use serde_json::{Value, json};

pub fn interaction_nonce() -> String {
    #[cfg(feature = "discord")]
    {
        icebreak_discord::message::nonce()
    }
    #[cfg(not(feature = "discord"))]
    {
        // Only local model tests can submit Discord forms in this build.
        uuid::Uuid::new_v4().simple().to_string()
    }
}

/// What a message says under its controls when its bot didn't answer in
/// time, as Discord's client.
pub const NO_ANSWER: &str = "The application did not respond";

/// The interactions sent and not yet answered, oldest first, by nonce.
#[derive(Default)]
pub struct Interactions {
    pub pending: Vec<(String, Pending)>,
}

/// What an interaction was sent from.
#[derive(Clone, Debug)]
pub struct Pending {
    /// The message whose control was used; none for a form submitted or a
    /// command sent.
    pub control: Option<String>,
    /// The server it was in, which a form it opens may leave out.
    pub guild: Option<String>,
}

impl Interactions {
    /// Whether a control of the message `item` waits for its bot, which
    /// holds back the message's other controls, as in Discord's client.
    pub fn busy(&self, item: &str) -> bool {
        self.pending
            .iter()
            .any(|(_, pending)| pending.control.as_deref() == Some(item))
    }

    /// The message whose control was used last and still waits, for the
    /// window; the core holds back any.
    pub fn newest_busy(&self) -> Option<&str> {
        self.pending
            .iter()
            .rev()
            .find_map(|(_, pending)| pending.control.as_deref())
    }

    pub fn is_pending(&self, nonce: &str) -> bool {
        self.pending.iter().any(|(sent, _)| sent == nonce)
    }

    /// A nonce for a new interaction: a snowflake for now, as Discord's
    /// client sends, one past any still in use from the same millisecond.
    pub fn nonce(&self) -> String {
        let mut nonce = interaction_nonce();
        while self.is_pending(&nonce) {
            nonce = match nonce.parse::<u64>() {
                Ok(number) => (number + 1).to_string(),
                Err(_) => interaction_nonce(),
            };
        }
        nonce
    }

    /// Takes `nonce` as an app's command sent in `guild`, whose answer may
    /// be a form.
    pub fn command_sent(&mut self, nonce: String, guild: Option<String>) {
        self.start(
            nonce,
            Pending {
                control: None,
                guild,
            },
        );
    }

    pub fn start(&mut self, nonce: String, pending: Pending) {
        self.pending.push((nonce, pending));
    }

    /// Ends the interaction `nonce`, if this account sent it and it was
    /// pending.
    pub fn finish(&mut self, nonce: &str) -> Option<Pending> {
        let at = self.pending.iter().position(|(sent, _)| sent == nonce)?;
        Some(self.pending.remove(at).1)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct SelectChoice {
    pub label: String,
    pub value: String,
    pub description: String,
    pub selected: bool,
    /// Shown before its label: the emoji itself, or a custom one by
    /// `:name:`; empty for none.
    pub emoji: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SelectMenu {
    pub item: String,
    pub room: String,
    pub custom_id: String,
    pub kind: u64,
    pub label: String,
    pub min: usize,
    pub max: usize,
    pub choices: Vec<SelectChoice>,
    pub query: String,
    pub modal_field: Option<usize>,
    /// The values picked when it opened: a menu of several options sends
    /// when it closes only if they changed.
    pub initial: Vec<String>,
}

impl SelectMenu {
    pub fn picked(&self) -> Vec<String> {
        self.choices
            .iter()
            .filter(|choice| choice.selected)
            .map(|choice| choice.value.clone())
            .collect()
    }
}

/// A field of a bot's form: a text input ([`TEXT_INPUT`]), a select menu
/// (3, 5-8), text to read ([`TEXT_DISPLAY`], Markdown in `value`), files
/// ([`FILE_UPLOAD`]), options to pick one of ([`RADIO_GROUP`]) or some of
/// ([`CHECKBOX_GROUP`]), a [`CHECKBOX`], or a part Icebreak can't fill
/// ([`UNSUPPORTED`]), which shows as such and keeps the form from being sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModalField {
    pub label: String,
    /// Its label's description, said under the label.
    pub description: String,
    pub custom_id: String,
    pub value: String,
    pub placeholder: String,
    pub required: bool,
    pub min_length: usize,
    pub max_length: usize,
    pub paragraph: bool,
    pub kind: u64,
    pub options: Vec<SelectChoice>,
    pub values: Vec<String>,
    pub min_values: usize,
    pub max_values: usize,
    pub channel_types: Vec<u64>,
    /// A checkbox's state.
    pub checked: bool,
    /// A file upload's files, in the order chosen.
    pub files: Vec<PathBuf>,
}

pub const TEXT_INPUT: u64 = 4;
pub const TEXT_DISPLAY: u64 = 10;
pub const FILE_UPLOAD: u64 = 19;
pub const RADIO_GROUP: u64 = 21;
pub const CHECKBOX_GROUP: u64 = 22;
pub const CHECKBOX: u64 = 23;
pub const UNSUPPORTED: u64 = 0;

/// Whether a field of this kind is a select menu.
pub fn select_kind(kind: u64) -> bool {
    matches!(kind, 3 | 5..=8)
}

/// Whether a field of this kind is filled by picking some of its `values`.
pub fn picked_kind(kind: u64) -> bool {
    select_kind(kind) || matches!(kind, RADIO_GROUP | CHECKBOX_GROUP)
}

/// Whether a form field of this kind is one Icebreak fills.
pub fn fillable(kind: u64) -> bool {
    picked_kind(kind) || matches!(kind, TEXT_INPUT | FILE_UPLOAD | CHECKBOX)
}

#[derive(Clone, Debug)]
pub struct InteractionModal {
    pub title: String,
    pub id: String,
    pub application_id: String,
    pub guild_id: Option<String>,
    pub channel_id: String,
    pub custom_id: String,
    pub fields: Vec<ModalField>,
    /// Every field is one Icebreak can fill.
    pub supported: bool,
    pub error: Option<String>,
    /// The nonce it was sent with, until Discord answers.
    pub nonce: Option<String>,
    pub shape: Value,
}

impl InteractionModal {
    /// Whether it was sent and waits for Discord.
    pub fn saving(&self) -> bool {
        self.nonce.is_some()
    }

    /// The form INTERACTION_MODAL_CREATE gave, or none without what
    /// submitting it takes. A part Icebreak doesn't know shows as one and
    /// keeps it from being sent, rather than hiding the whole form.
    pub fn parse(value: Value) -> Option<Self> {
        let mut parsed = Vec::new();
        let mut supported = true;
        let unsupported = |label: Option<&str>| ModalField {
            label: label.unwrap_or_default().to_owned(),
            kind: UNSUPPORTED,
            required: false,
            ..ModalField::default()
        };
        for row in value["components"].as_array().into_iter().flatten() {
            let (outer_label, inner) = match row["type"].as_u64() {
                Some(1) => (None, &row["components"][0]),
                Some(LABEL) => (row["label"].as_str(), &row["component"]),
                Some(TEXT_DISPLAY) => {
                    parsed.push(ModalField {
                        kind: TEXT_DISPLAY,
                        value: row["content"].as_str().unwrap_or_default().to_owned(),
                        required: false,
                        ..ModalField::default()
                    });
                    continue;
                }
                _ => {
                    supported = false;
                    parsed.push(unsupported(row["label"].as_str()));
                    continue;
                }
            };
            let kind = inner["type"].as_u64().unwrap_or_default();
            let Some(custom_id) = inner["custom_id"].as_str().filter(|_| fillable(kind)) else {
                supported = false;
                parsed.push(unsupported(outer_label.or_else(|| inner["label"].as_str())));
                continue;
            };
            let options: Vec<SelectChoice> = inner["options"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|option| {
                    Some(SelectChoice {
                        label: option["label"].as_str()?.to_owned(),
                        value: option["value"].as_str()?.to_owned(),
                        description: option["description"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                        selected: option["default"].as_bool().unwrap_or(false),
                        emoji: emoji(&option["emoji"]),
                    })
                })
                .collect();
            let values = options
                .iter()
                .filter(|choice| choice.selected)
                .map(|choice| choice.value.clone())
                .chain(
                    inner["default_values"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|value| value["id"].as_str().map(str::to_owned)),
                )
                .collect();
            // As docs.discord.food gives each kind's defaults: a file upload
            // and a checkbox may be left alone, a checkbox group takes up to
            // all of its options, a file upload up to ten files.
            let (required, min_values, max_values) = match kind {
                FILE_UPLOAD => (false, 0, 10),
                CHECKBOX => (false, 0, 1),
                RADIO_GROUP => (true, 1, 1),
                CHECKBOX_GROUP => (true, 1, options.len().max(1) as u64),
                _ => (true, 1, 1),
            };
            let required = inner["required"].as_bool().unwrap_or(required);
            let mut min_values = inner["min_values"].as_u64().unwrap_or(min_values) as usize;
            if kind == FILE_UPLOAD && required {
                min_values = min_values.max(1);
            }
            parsed.push(ModalField {
                label: outer_label
                    .or_else(|| inner["label"].as_str())
                    .unwrap_or("Answer")
                    .to_owned(),
                description: row["description"].as_str().unwrap_or_default().to_owned(),
                custom_id: custom_id.to_owned(),
                value: inner["value"].as_str().unwrap_or_default().to_owned(),
                placeholder: inner["placeholder"].as_str().unwrap_or_default().to_owned(),
                required,
                min_length: inner["min_length"].as_u64().unwrap_or_default() as usize,
                max_length: inner["max_length"].as_u64().unwrap_or(4000) as usize,
                paragraph: inner["style"].as_u64() == Some(2),
                kind,
                options,
                values,
                min_values,
                max_values: inner["max_values"].as_u64().unwrap_or(max_values) as usize,
                checked: kind == CHECKBOX && inner["default"].as_bool().unwrap_or(false),
                files: Vec::new(),
                channel_types: inner["channel_types"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_u64)
                    .collect(),
            });
        }
        Some(Self {
            title: value["title"].as_str().unwrap_or_default().to_owned(),
            id: value["id"].as_str()?.to_owned(),
            application_id: value["application"]["id"]
                .as_str()
                .or_else(|| value["application_id"].as_str())?
                .to_owned(),
            guild_id: value["guild_id"].as_str().map(str::to_owned),
            channel_id: value["channel_id"].as_str()?.to_owned(),
            custom_id: value["custom_id"].as_str()?.to_owned(),
            fields: parsed,
            supported,
            error: None,
            nonce: None,
            shape: value["components"].clone(),
        })
    }

    pub fn valid(&self) -> bool {
        let count = |found: usize, field: &ModalField| {
            (!field.required && found == 0)
                || (found >= field.min_values.max(1) && found <= field.max_values)
        };
        self.supported
            && self.fields.iter().all(|field| {
                if matches!(field.kind, TEXT_DISPLAY | CHECKBOX) {
                    true
                } else if picked_kind(field.kind) {
                    count(field.values.len(), field)
                } else if field.kind == FILE_UPLOAD {
                    count(field.files.len(), field)
                } else {
                    let length = field.value.chars().count();
                    (!field.required && field.value.is_empty())
                        || (!field.value.is_empty()
                            && length >= field.min_length
                            && length <= field.max_length)
                }
            })
    }

    /// What was entered, as Discord takes it, and the files its file
    /// uploads carry, which their `values` name by place.
    pub fn submitted(&self) -> (Value, Vec<PathBuf>) {
        let mut rows = self.shape.clone();
        let mut files = Vec::new();
        for row in rows.as_array_mut().into_iter().flatten() {
            // Discord's client sends a text display back as its kind alone.
            if row["type"] == TEXT_DISPLAY {
                *row = json!({"type": TEXT_DISPLAY});
                continue;
            }
            let label = row["type"] == LABEL;
            let inner = if label {
                &mut row["component"]
            } else {
                &mut row["components"][0]
            };
            let id = inner["custom_id"].as_str().unwrap_or_default();
            if let Some(field) = self.fields.iter().find(|field| field.custom_id == id) {
                *inner = match field.kind {
                    kind if select_kind(kind) || kind == CHECKBOX_GROUP => {
                        json!({"type": kind, "custom_id": id, "values": field.values})
                    }
                    // A radio group left alone, when it may be, says null,
                    // as Discord's client sends it.
                    RADIO_GROUP => {
                        json!({"type": RADIO_GROUP, "custom_id": id, "value": field.values.first()})
                    }
                    CHECKBOX => json!({"type": CHECKBOX, "custom_id": id, "value": field.checked}),
                    FILE_UPLOAD => {
                        let start = files.len();
                        files.extend(field.files.iter().cloned());
                        // Each file by its index among them, a number.
                        let ids: Vec<usize> = (start..files.len()).collect();
                        json!({"type": FILE_UPLOAD, "custom_id": id, "values": ids})
                    }
                    _ => json!({"type": TEXT_INPUT, "custom_id": id, "value": field.value}),
                };
            }
            let submitted = inner.clone();
            // The submit payload contains the input shape and values, not
            // labels, placeholders or validation metadata.
            if label {
                *row = json!({"type": LABEL, "component": submitted});
            } else {
                *row = json!({"type": 1, "components": [submitted]});
            }
        }
        (rows, files)
    }
}

/// The component that labels a form's field.
pub const LABEL: u64 = 18;

/// The most files a form carries, as an interaction's attachments.
pub const MOST_FILES: usize = 25;

/// A partial emoji object as an option shows it: the emoji itself, or a
/// custom one by `:name:`.
pub fn emoji(emoji: &Value) -> String {
    match (emoji["id"].as_str(), emoji["name"].as_str()) {
        (Some(_), Some(name)) => format!(":{name}:"),
        (None, Some(name)) => name.to_owned(),
        _ => String::new(),
    }
}
