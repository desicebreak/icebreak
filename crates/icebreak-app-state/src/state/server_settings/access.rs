//! Access: how people join a Discord server, its age restriction and the
//! rules members agree to
//! (the behaviour is in the admin area; this file holds the types)

use icebreak_protocol::chat::{AccessChange, JoinWay, ServerAccess, ServerSettingsChange};
use icebreak_text::i18n::tr;

/// As many rules as Discord's form takes, and a rule's length.
pub const RULES_LIMIT: usize = 16;
pub const RULE_LIMIT: usize = 300;

/// Access, and the draft.
#[derive(Clone, Debug, Default)]
pub struct AccessPage {
    /// What Discord has.
    pub original: ServerAccess,
    pub join: JoinWay,
    pub age_restricted: bool,
    pub rules_on: bool,
    /// One may be empty while it's written.
    pub rules: Vec<String>,
}

/// Something done on Access.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessInput {
    Join(JoinWay),
    AgeRestricted(bool),
    Rules(bool),
    /// Add a rule at the end: empty, or one of the examples.
    AddRule(String),
    /// A rule by its place in the list.
    WriteRule(usize, String),
    RemoveRule(usize),
    /// Move a rule one place up, or down.
    MoveRule(usize, bool),
}

/// Why people can't be let join in some way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinLock {
    NeedsCommunity,
    NeedsAdministrator,
    /// Server Discovery asks for more; [`ServerAccess::unmet`] says what.
    NotReady,
}

impl AccessPage {
    pub fn new(access: ServerAccess) -> Self {
        Self {
            join: access.join,
            age_restricted: access.age_restricted,
            rules_on: access.rules_on,
            rules: access.rules.clone(),
            original: access,
        }
    }

    /// Why `way` can't be chosen, if it can't; leaving Server Discovery
    /// takes Administrator as joining it does.
    pub fn lock(&self, way: JoinWay, administrator: bool) -> Option<JoinLock> {
        let listed = self.original.join == JoinWay::Discoverable;
        if way == self.original.join {
            return None;
        }
        if listed || way == JoinWay::Discoverable {
            if way == JoinWay::Discoverable && !self.original.community {
                return Some(JoinLock::NeedsCommunity);
            }
            if !administrator {
                return Some(JoinLock::NeedsAdministrator);
            }
            if way == JoinWay::Discoverable
                && self
                    .original
                    .unmet
                    .as_ref()
                    .is_none_or(|needs| !needs.is_empty())
            {
                return Some(JoinLock::NotReady);
            }
        }
        None
    }

    /// The rules as they'd be sent: without empty ones.
    fn written(&self) -> impl Iterator<Item = &str> {
        self.rules
            .iter()
            .map(|rule| rule.trim())
            .filter(|rule| !rule.is_empty())
    }

    pub fn change(&self) -> Option<ServerSettingsChange> {
        let original = &self.original;
        let rules = self.rules_on != original.rules_on
            || !self.written().eq(original.rules.iter().map(String::as_str));
        let change = AccessChange {
            join: (self.join != original.join).then_some((original.join, self.join)),
            age_restricted: (self.age_restricted != original.age_restricted)
                .then_some(self.age_restricted),
            rules: rules.then(|| (self.rules_on, self.written().map(str::to_owned).collect())),
        };
        (change != AccessChange::default()).then_some(ServerSettingsChange::Access(change))
    }

    pub fn problem(&self) -> Option<String> {
        (self.rules_on && self.written().next().is_none())
            .then(|| tr("Write at least one rule for members to agree to.").to_owned())
    }

    /// Changes the draft of the rules.
    pub fn edit_rules(&mut self, input: AccessInput) {
        match input {
            AccessInput::AddRule(rule) => {
                // An example takes the place of a rule not written yet.
                if let Some(last) = self.rules.last_mut().filter(|last| last.trim().is_empty()) {
                    *last = rule;
                } else if self.rules.len() < RULES_LIMIT {
                    self.rules.push(rule);
                }
            }
            AccessInput::WriteRule(at, text) => {
                if let Some(rule) = self.rules.get_mut(at) {
                    *rule = text.chars().take(RULE_LIMIT).collect();
                }
            }
            AccessInput::RemoveRule(at) if at < self.rules.len() => {
                self.rules.remove(at);
            }
            AccessInput::MoveRule(at, up) => {
                let to = if up { at.checked_sub(1) } else { Some(at + 1) };
                if let Some(to) = to.filter(|to| (*to).max(at) < self.rules.len()) {
                    self.rules.swap(at, to);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> AccessPage {
        AccessPage::new(ServerAccess {
            rules: vec!["Be kind".into(), "No spam".into()],
            ..ServerAccess::default()
        })
    }

    fn sent(page: &AccessPage) -> AccessChange {
        match page.change() {
            Some(ServerSettingsChange::Access(change)) => change,
            other => panic!("Access's change, not {other:?}"),
        }
    }

    #[test]
    fn rules_are_written_moved_and_removed() {
        let mut page = page();
        page.edit_rules(AccessInput::AddRule(String::new()));
        assert!(page.change().is_none(), "an empty rule isn't one");
        page.edit_rules(AccessInput::AddRule("Keep it safe".into()));
        assert_eq!(page.rules.len(), 3, "the example fills the empty one");
        page.edit_rules(AccessInput::MoveRule(2, true));
        page.edit_rules(AccessInput::MoveRule(0, true));
        page.edit_rules(AccessInput::RemoveRule(0));
        let change = sent(&page);
        assert_eq!(
            change.rules,
            Some((false, vec!["Keep it safe".into(), "No spam".into()]))
        );
        assert!(change.join.is_none() && change.age_restricted.is_none());
    }

    #[test]
    fn rules_turned_on_need_one() {
        let mut page = AccessPage {
            rules_on: true,
            ..AccessPage::default()
        };
        assert!(page.problem().is_some());
        page.edit_rules(AccessInput::AddRule("Be kind".into()));
        assert!(page.problem().is_none());
    }

    #[test]
    fn server_discovery_takes_a_community_that_has_what_it_asks() {
        let way = JoinWay::Discoverable;
        let mut page = page();
        assert_eq!(page.lock(way, true), Some(JoinLock::NeedsCommunity));
        page.original.community = true;
        assert_eq!(page.lock(way, false), Some(JoinLock::NeedsAdministrator));
        assert_eq!(page.lock(way, true), Some(JoinLock::NotReady));
        page.original.unmet = Some(vec![]);
        assert_eq!(page.lock(way, true), None);
        assert_eq!(page.lock(JoinWay::Apply, false), None);
        page.original.join = way;
        assert_eq!(
            page.lock(JoinWay::Invite, false),
            Some(JoinLock::NeedsAdministrator)
        );
    }
}
