//! Discord's in-app report menu: the tree of questions a report walks, read
//! from `GET /reporting/menu/{type}` as plain types, and what submitting it
//! sends. An element of a kind Icebreak doesn't know is left out, and a
//! node id that leads nowhere is an error for whoever walks to it.

use std::collections::BTreeMap;

use serde_json::Value;

/// A node's number, unique in its menu.
pub type NodeId = u32;

/// A report menu: its nodes, and where it starts and ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportMenu {
    /// What it reports, such as `message`.
    pub name: String,
    pub version: String,
    pub variant: String,
    pub language: String,
    pub root: NodeId,
    pub success: Option<NodeId>,
    pub fail: Option<NodeId>,
    pub nodes: BTreeMap<NodeId, ReportNode>,
}

/// One page of the menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportNode {
    pub header: String,
    pub subheader: Option<String>,
    pub info: Option<String>,
    /// The choices that lead on, in order.
    pub children: Vec<ReportChoice>,
    pub elements: Vec<ReportElement>,
    pub button: Option<ReportButton>,
    /// The button waits until each checkbox element has something ticked.
    pub multi_select_required: bool,
    /// Submits as soon as the person gets here.
    pub auto_submit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportChoice {
    pub name: String,
    pub target: NodeId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportButton {
    /// On to the node it names.
    Next(Option<NodeId>),
    Submit,
    Done,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportElement {
    /// What its answer goes by.
    pub name: String,
    /// Whether its answer is part of the report.
    pub submit: bool,
    pub kind: ReportElementKind,
}

/// One thing to tick, or choose from a dropdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportOption {
    pub value: String,
    pub label: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportElementKind {
    Checkbox(Vec<ReportOption>),
    Dropdown {
        title: String,
        options: Vec<ReportOption>,
    },
    FreeText {
        title: Option<String>,
        subtitle: Option<String>,
        placeholder: Option<String>,
        rows: u32,
        limit: usize,
    },
    Text {
        header: String,
        body: String,
    },
    ExternalLink {
        url: String,
        text: String,
        description: Option<String>,
    },
    TextLine {
        title: String,
        body: String,
        sms: String,
        sms_body: Option<String>,
    },
    Breadcrumbs,
    MessagePreview,
    /// The server being reported.
    GuildPreview,
    Success,
    Fail,
    BlockUsers,
    MuteUsers,
    DeleteMessage,
    LeaveGuild,
}

/// A finished report, as `POST /reporting/{type}` takes it, about the
/// message `item` of a room, or with no `item` about a server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReportSubmission {
    pub name: String,
    pub version: String,
    pub variant: String,
    pub language: String,
    /// The nodes the person went through, from the first to the one that
    /// submits.
    pub breadcrumbs: Vec<NodeId>,
    /// Each answered element's name, and the values chosen.
    pub elements: BTreeMap<String, Vec<String>>,
    pub item: String,
}

/// The most characters a free text field takes when its menu names no limit.
const FREE_TEXT_LIMIT: usize = 4000;

impl ReportMenu {
    /// Reads Discord's answer; says why when it can't be walked at all.
    pub fn parse(value: &Value) -> Result<Self, &'static str> {
        let nodes: BTreeMap<NodeId, ReportNode> = value["nodes"]
            .as_object()
            .ok_or("The report menu has no pages.")?
            .iter()
            .filter_map(|(id, node)| Some((id.parse().ok()?, parse_node(node))))
            .collect();
        let root = node_id(&value["root_node_id"])
            .filter(|root| nodes.contains_key(root))
            .ok_or("The report menu has no first page.")?;
        Ok(Self {
            name: string(&value["name"]).unwrap_or_else(|| "message".to_owned()),
            version: string(&value["version"]).ok_or("The report menu has no version.")?,
            variant: string(&value["variant"]).ok_or("The report menu has no variant.")?,
            language: string(&value["language"]).unwrap_or_else(|| "en".to_owned()),
            root,
            success: node_id(&value["success_node_id"]),
            fail: node_id(&value["fail_node_id"]),
            nodes,
        })
    }
}

fn node_id(value: &Value) -> Option<NodeId> {
    value.as_u64().and_then(|id| id.try_into().ok())
}

/// A string that says something.
fn string(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn parse_node(node: &Value) -> ReportNode {
    let button = match node["button"]["type"].as_str() {
        Some("next") => Some(ReportButton::Next(node_id(&node["button"]["target"]))),
        Some("submit") => Some(ReportButton::Submit),
        Some("done") => Some(ReportButton::Done),
        Some("cancel") => Some(ReportButton::Cancel),
        _ => None,
    };
    ReportNode {
        header: string(&node["header"]).unwrap_or_default(),
        subheader: string(&node["subheader"]),
        info: string(&node["info"]),
        children: list(&node["children"])
            .filter_map(|child| {
                Some(ReportChoice {
                    name: string(&child[0])?,
                    target: node_id(&child[1])?,
                })
            })
            .collect(),
        elements: list(&node["elements"]).filter_map(parse_element).collect(),
        button,
        multi_select_required: node["is_multi_select_required"] == true,
        auto_submit: node["is_auto_submit"] == true,
    }
}

fn parse_element(element: &Value) -> Option<ReportElement> {
    if element["skip_if_unlocalized"] == true && element["is_localized"] == false {
        return None;
    }
    let data = &element["data"];
    let kind = match element["type"].as_str()? {
        "checkbox" => ReportElementKind::Checkbox(
            list(data)
                .filter_map(|option| {
                    Some(ReportOption {
                        value: string(&option[0])?,
                        label: string(&option[1])?,
                        description: string(&option[2]),
                    })
                })
                .collect(),
        ),
        "dropdown" => ReportElementKind::Dropdown {
            title: string(&data["title"]).unwrap_or_default(),
            options: list(&data["options"])
                .filter_map(|option| {
                    Some(ReportOption {
                        value: string(&option["value"])?,
                        label: string(&option["label"])?,
                        description: None,
                    })
                })
                .collect(),
        },
        "free_text" => ReportElementKind::FreeText {
            title: string(&data["title"]),
            subtitle: string(&data["subtitle"]),
            placeholder: string(&data["placeholder"]),
            rows: data["rows"].as_u64().unwrap_or(3).clamp(1, 20) as u32,
            limit: data["character_limit"]
                .as_u64()
                .and_then(|limit| limit.try_into().ok())
                .unwrap_or(FREE_TEXT_LIMIT),
        },
        "text" => ReportElementKind::Text {
            header: string(&data["header"]).unwrap_or_default(),
            body: string(&data["body"]).unwrap_or_default(),
        },
        "external_link" => ReportElementKind::ExternalLink {
            url: string(&data["url"]).filter(|url| url.starts_with("https://"))?,
            text: string(&data["link_text"])?,
            description: string(&data["link_description"]),
        },
        "text_line_resource" => ReportElementKind::TextLine {
            title: string(&data["title"]).unwrap_or_default(),
            body: string(&data["body"]).unwrap_or_default(),
            sms: string(&data["sms"])?,
            sms_body: string(&data["sms_body"]),
        },
        "breadcrumbs" => ReportElementKind::Breadcrumbs,
        "message_preview" => ReportElementKind::MessagePreview,
        "guild_preview" => ReportElementKind::GuildPreview,
        "success" => ReportElementKind::Success,
        "fail" => ReportElementKind::Fail,
        "block_users" => ReportElementKind::BlockUsers,
        "mute_users" => ReportElementKind::MuteUsers,
        "delete_message" => ReportElementKind::DeleteMessage,
        "leave_guild" => ReportElementKind::LeaveGuild,
        _ => return None,
    };
    Some(ReportElement {
        name: string(&element["name"]).unwrap_or_default(),
        submit: element["should_submit_data"] == true,
        kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_nodes_and_leaves_out_what_it_does_not_know() {
        let menu = ReportMenu::parse(&json!({
            "name": "message", "version": "1.0", "variant": "4", "root_node_id": 1,
            "success_node_id": 2, "fail_node_id": 9,
            "nodes": {
                "1": {
                    "header": "Why?",
                    "children": [["Spam", 2], ["broken"], ["Gone", 77]],
                    "elements": [
                        {"name": "new", "type": "hologram", "data": {}},
                        {"name": "why", "type": "checkbox", "should_submit_data": true,
                         "data": [["ads", "Ads"], ["scam", "Scam", "Money"], [3]]},
                        {"name": "odd", "type": "external_link",
                         "data": {"url": "javascript:x", "link_text": "no"}},
                        {"name": "hidden", "type": "breadcrumbs",
                         "skip_if_unlocalized": true, "is_localized": false},
                    ],
                    "button": {"type": "next", "target": 2},
                    "is_multi_select_required": true,
                },
                "2": {"header": "Sent", "button": {"type": "done"}},
                "x": {},
            }
        }))
        .unwrap();
        assert_eq!(menu.language, "en");
        let root = &menu.nodes[&1];
        assert_eq!(
            root.children.len(),
            2,
            "a choice without a target is left out"
        );
        assert_eq!(root.button, Some(ReportButton::Next(Some(2))));
        assert!(root.multi_select_required && !root.auto_submit);
        let [only] = &root.elements[..] else {
            panic!("{:?}", root.elements)
        };
        let ReportElementKind::Checkbox(options) = &only.kind else {
            panic!("{only:?}")
        };
        assert_eq!(options.len(), 2);
        assert_eq!(options[1].description.as_deref(), Some("Money"));
    }

    #[test]
    fn a_menu_without_its_first_page_or_its_version_is_an_error() {
        let menu = |root: u32, version: &str| {
            ReportMenu::parse(&json!({
                "version": version, "variant": "1", "root_node_id": root,
                "nodes": {"1": {"header": "a"}},
            }))
        };
        assert!(menu(1, "1.0").is_ok());
        assert!(menu(2, "1.0").is_err());
        assert!(menu(1, "").is_err());
        assert!(ReportMenu::parse(&json!(null)).is_err());
    }
}
