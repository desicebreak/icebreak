//! The dialog that reports a message, walking Discord's report menu: where
//! the person is in it, what they answered, and whether it's been sent.

use std::{collections::BTreeMap, sync::Arc};

use icebreak_model::report::{
    NodeId, ReportButton, ReportElementKind, ReportMenu, ReportNode, ReportSubmission,
};
use icebreak_text::i18n::tr;

/// An open report of one message, or of a server, which has no `item`.
pub struct ReportDialog {
    /// Which of the commands sent its answers belong to.
    pub request: u64,
    /// The message's room, or the server.
    pub room: String,
    pub item: String,
    /// Who wrote the message, as the timeline names them, or the server's name.
    pub author: String,
    /// Their id on the network, for what may be done about them.
    pub user: Option<String>,
    /// What the message says, in plain words.
    pub excerpt: String,
    pub stage: ReportStage,
}

impl ReportDialog {
    /// Whether it reports a server rather than a message.
    pub fn about_server(&self) -> bool {
        self.item.is_empty()
    }
}

pub enum ReportStage {
    Loading,
    /// The menu didn't come, and why.
    Failed(String),
    Walking(Box<ReportFlow>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReportSending {
    No,
    Sending,
    /// Discord didn't take it, and why.
    Failed(String),
    Sent,
}

/// The walk through a report menu. Nothing leaves it until the person
/// submits, and what they answered stays as they go back and forth.
pub struct ReportFlow {
    pub menu: Arc<ReportMenu>,
    /// The nodes walked through, the first one first; never empty.
    path: Vec<NodeId>,
    /// The words of each step taken: one fewer than `path`.
    chosen: Vec<String>,
    /// What was answered, by node and element name.
    answers: BTreeMap<(NodeId, String), Vec<String>>,
    pub sending: ReportSending,
    /// Why the last step went nowhere.
    pub error: Option<String>,
}

impl ReportFlow {
    pub fn new(menu: Arc<ReportMenu>) -> Self {
        Self {
            path: vec![menu.root],
            chosen: Vec::new(),
            answers: BTreeMap::new(),
            sending: ReportSending::No,
            error: None,
            menu,
        }
    }

    /// The node the person is at, or submitted from.
    pub fn at(&self) -> NodeId {
        *self.path.last().unwrap_or(&self.menu.root)
    }

    /// The page to show: once sent or refused, the menu's page for that;
    /// none when it has no such page.
    pub fn page(&self) -> Option<&ReportNode> {
        let id = match self.sending {
            ReportSending::Sent => self.menu.success?,
            ReportSending::Failed(_) => self.menu.fail?,
            ReportSending::No | ReportSending::Sending => self.at(),
        };
        self.menu.nodes.get(&id)
    }

    /// The words of the choices taken so far.
    pub fn breadcrumbs(&self) -> &[String] {
        &self.chosen
    }

    /// What's answered for the current page's element `name`.
    pub fn answer(&self, name: &str) -> &[String] {
        self.answers
            .get(&(self.at(), name.to_owned()))
            .map_or(&[], Vec::as_slice)
    }

    /// Whether the page's button waits for a box to be ticked.
    pub fn blocked(&self) -> bool {
        self.menu.nodes.get(&self.at()).is_some_and(|node| {
            node.multi_select_required
                && node.elements.iter().any(|element| {
                    matches!(element.kind, ReportElementKind::Checkbox(_))
                        && self.answer(&element.name).is_empty()
                })
        })
    }

    pub fn can_go_back(&self) -> bool {
        match self.sending {
            ReportSending::No => self.path.len() > 1,
            ReportSending::Failed(_) => true,
            ReportSending::Sending | ReportSending::Sent => false,
        }
    }

    /// Back a step, or from a refusal to the page that was submitted.
    pub fn back(&mut self) {
        if !self.can_go_back() {
            return;
        }
        self.error = None;
        if matches!(self.sending, ReportSending::Failed(_)) {
            self.sending = ReportSending::No;
        } else {
            self.path.pop();
            self.chosen.pop();
        }
    }

    /// Takes the page's choice `index`. True when the page it leads to
    /// submits by itself.
    pub fn choose(&mut self, index: usize) -> bool {
        let choice = (self.sending == ReportSending::No)
            .then(|| self.menu.nodes.get(&self.at())?.children.get(index))
            .flatten()
            .cloned();
        match choice {
            Some(choice) => self.go(Some(choice.target), choice.name),
            None => false,
        }
    }

    /// The page's "Next". True when the page it leads to submits by itself.
    pub fn advance(&mut self) -> bool {
        let node = self.menu.nodes.get(&self.at());
        let Some(ReportButton::Next(target)) = node.and_then(|node| node.button) else {
            return false;
        };
        if self.sending != ReportSending::No || self.blocked() {
            return false;
        }
        let header = node.map(|node| node.header.clone()).unwrap_or_default();
        self.go(target, header)
    }

    fn go(&mut self, target: Option<NodeId>, words: String) -> bool {
        // A page already walked through would go round for ever.
        let Some((id, node)) = target
            .filter(|id| !self.path.contains(id))
            .and_then(|id| Some((id, self.menu.nodes.get(&id)?)))
        else {
            self.error = Some(tr("This part of the report menu is broken.").to_owned());
            return false;
        };
        self.error = None;
        self.path.push(id);
        self.chosen.push(words);
        node.auto_submit
    }

    /// Ticks or unticks a checkbox element's box.
    pub fn toggle(&mut self, name: &str, value: &str) {
        let offered = self.element(name).is_some_and(|kind| {
            matches!(kind, ReportElementKind::Checkbox(options)
                if options.iter().any(|option| option.value == value))
        });
        if !offered {
            return;
        }
        let values = self
            .answers
            .entry((self.at(), name.to_owned()))
            .or_default();
        match values.iter().position(|ticked| ticked == value) {
            Some(at) => {
                values.remove(at);
            }
            None => values.push(value.to_owned()),
        }
    }

    /// A dropdown's choice, or what's written in a free text element, held
    /// to its limit.
    pub fn set(&mut self, name: &str, value: &str) {
        let value = match self.element(name) {
            Some(ReportElementKind::Dropdown { options, .. })
                if options.iter().any(|option| option.value == value) =>
            {
                value.to_owned()
            }
            Some(ReportElementKind::FreeText { limit, .. }) => value.chars().take(*limit).collect(),
            _ => return,
        };
        let key = (self.at(), name.to_owned());
        if value.is_empty() {
            self.answers.remove(&key);
        } else {
            self.answers.insert(key, vec![value]);
        }
    }

    /// The current page's element `name`, while it can be answered.
    fn element(&self, name: &str) -> Option<&ReportElementKind> {
        if self.sending != ReportSending::No {
            return None;
        }
        self.menu
            .nodes
            .get(&self.at())?
            .elements
            .iter()
            .find(|element| element.name == name)
            .map(|element| &element.kind)
    }

    /// The report to send of the message `item`, from here; none while one
    /// is on its way or has gone.
    pub fn submit(&mut self, item: &str) -> Option<ReportSubmission> {
        if matches!(self.sending, ReportSending::Sending | ReportSending::Sent) || self.blocked() {
            return None;
        }
        self.sending = ReportSending::Sending;
        self.error = None;
        let mut elements: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for id in &self.path {
            let Some(node) = self.menu.nodes.get(id) else {
                continue;
            };
            for element in node.elements.iter().filter(|element| element.submit) {
                if let Some(values) = self.answers.get(&(*id, element.name.clone()))
                    && !values.is_empty()
                {
                    elements
                        .entry(element.name.clone())
                        .or_default()
                        .extend(values.iter().cloned());
                }
            }
        }
        Some(ReportSubmission {
            name: self.menu.name.clone(),
            version: self.menu.version.clone(),
            variant: self.menu.variant.clone(),
            language: self.menu.language.clone(),
            breadcrumbs: self.path.clone(),
            elements,
            item: item.to_owned(),
        })
    }
}
