//! AutoMod: the rules by which Discord moderates a server's messages
//! (the behaviour is in the admin area; this file holds the types)

use icebreak_protocol::chat::{AutoModRule, AutoModTrigger, ServerSettingsChange};
use icebreak_text::i18n::{fill, tr};

/// How many rules of each kind a server may have.
pub const WORD_RULES: usize = 6;
/// How many words a rule takes, and their length; how many it lets through.
pub const WORDS_LIMIT: usize = 1000;
pub const WORD_LIMIT: usize = 60;
pub const ALLOWED_LIMIT: usize = 100;
/// How many patterns, and their length.
pub const PATTERNS_LIMIT: usize = 10;
pub const PATTERN_LIMIT: usize = 260;
pub const MENTIONS_LIMIT: u32 = 50;
pub const EXEMPT_ROLES_LIMIT: usize = 20;
pub const EXEMPT_CHANNELS_LIMIT: usize = 50;
/// How long a rule may time a member out, in seconds, as Discord's client
/// offers: 1, 5 and 10 minutes, 1 hour, 1 day and 1 week.
pub const RULE_TIMEOUTS: [u32; 6] = [60, 300, 600, 3600, 86_400, 604_800];

/// AutoMod, and the rule open in its form.
#[derive(Clone, Debug, Default)]
pub struct AutoModPage {
    pub rules: Vec<AutoModRule>,
    pub open: Option<RuleDraft>,
    /// The rule Delete asks about, by id.
    pub confirm: Option<String>,
    /// Discord is turning a rule on or off, or deleting it.
    pub busy: bool,
}

/// A rule as its form has it. Its words are kept as they're typed.
#[derive(Clone, Debug, Default)]
pub struct RuleDraft {
    /// What Discord has; none for a new one.
    pub original: Option<AutoModRule>,
    /// The rule, but for its words, patterns, allowed words and limit, which
    /// stay as Discord has them.
    pub rule: AutoModRule,
    pub words: String,
    pub patterns: String,
    pub allowed: String,
    pub mentions: String,
}

/// A text of the open rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleText {
    Name,
    Words,
    Patterns,
    Allowed,
    Mentions,
    BlockMessage,
}

/// Something done on AutoMod.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AutoModInput {
    /// Open a rule in the form, by id, or start one.
    Open(String),
    New(AutoModTrigger),
    /// Close the form.
    Close,
    /// Turn a rule on or off, at once.
    Enable(String, bool),
    /// Delete a rule: asks first.
    Delete(String),
    ConfirmDelete,
    Cancel,
    Write(RuleText, String),
    Preset(u8),
    MentionRaids(bool),
    Block(bool),
    /// Send alerts to a channel, by its Discord id, or don't.
    Alert(Option<String>),
    /// Time the member out for so many seconds, or don't.
    Timeout(Option<u32>),
    /// Exempt a role or channel, or no longer.
    Role(String),
    Channel(String),
}

/// Words as they're typed: split at commas and new lines.
pub fn split_words(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|word| !word.is_empty())
}

/// Patterns, which may hold commas: one a line.
pub fn split_patterns(text: &str) -> impl Iterator<Item = &str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty())
}

fn owned<'a>(words: impl Iterator<Item = &'a str>) -> Vec<String> {
    words.map(str::to_owned).collect()
}

impl RuleDraft {
    /// A new rule of a kind, named as Discord's client names it, blocking
    /// what it finds.
    pub fn new(trigger: AutoModTrigger) -> Self {
        let name = match trigger {
            AutoModTrigger::Mentions => tr("Block Mention Spam"),
            AutoModTrigger::Spam => tr("Block Suspected Spam Content"),
            AutoModTrigger::Flagged => tr("Block Commonly Flagged Words"),
            _ => tr("Block Custom Words"),
        };
        Self {
            rule: AutoModRule {
                name: name.to_owned(),
                trigger,
                enabled: true,
                block: true,
                presets: if trigger == AutoModTrigger::Flagged {
                    vec![1, 2, 3]
                } else {
                    vec![]
                },
                ..AutoModRule::default()
            },
            mentions: "20".into(),
            ..Self::default()
        }
    }

    pub fn of(rule: &AutoModRule) -> Self {
        Self {
            words: rule.words.join(", "),
            patterns: rule.patterns.join("\n"),
            allowed: rule.allowed.join(", "),
            mentions: rule.mention_limit.to_string(),
            rule: rule.clone(),
            original: Some(rule.clone()),
        }
    }

    fn mention_limit(&self) -> Option<u32> {
        let limit = self.mentions.trim().parse().ok()?;
        (1..=MENTIONS_LIMIT).contains(&limit).then_some(limit)
    }

    /// Whether the form has something Discord doesn't.
    pub fn changed(&self) -> bool {
        let Some(original) = &self.original else {
            return true;
        };
        self.rule != *original
            || !split_words(&self.words).eq(original.words.iter().map(String::as_str))
            || !split_patterns(&self.patterns).eq(original.patterns.iter().map(String::as_str))
            || !split_words(&self.allowed).eq(original.allowed.iter().map(String::as_str))
            || (original.trigger == AutoModTrigger::Mentions
                && self.mention_limit() != Some(original.mention_limit))
    }

    /// The rule as it'd be saved.
    pub fn written(&self) -> AutoModRule {
        AutoModRule {
            words: owned(split_words(&self.words)),
            patterns: owned(split_patterns(&self.patterns)),
            allowed: owned(split_words(&self.allowed)),
            mention_limit: self.mention_limit().unwrap_or(self.rule.mention_limit),
            ..self.rule.clone()
        }
    }

    /// Why Discord would refuse the rule.
    pub fn problem(&self) -> Option<String> {
        let long = |count: usize, most: usize| count > most;
        let length = |word: &str| word.chars().count();
        if self.rule.name.trim().is_empty() {
            return Some(tr("Give the rule a name.").to_owned());
        }
        match self.rule.trigger {
            AutoModTrigger::Words => {
                let words = split_words(&self.words).count();
                let patterns = split_patterns(&self.patterns).count();
                if words + patterns == 0 {
                    return Some(tr("Write at least one word or pattern to block.").to_owned());
                }
                if long(words, WORDS_LIMIT) {
                    return Some(fill(tr("A rule takes up to {} words."), &[&WORDS_LIMIT]));
                }
                if long(patterns, PATTERNS_LIMIT) {
                    return Some(fill(
                        tr("A rule takes up to {} patterns."),
                        &[&PATTERNS_LIMIT],
                    ));
                }
                if split_patterns(&self.patterns).any(|pattern| length(pattern) > PATTERN_LIMIT) {
                    return Some(fill(
                        tr("A pattern may be up to {} characters."),
                        &[&PATTERN_LIMIT],
                    ));
                }
            }
            AutoModTrigger::Flagged if self.rule.presets.is_empty() => {
                return Some(tr("Choose at least one kind of words to block.").to_owned());
            }
            AutoModTrigger::Mentions if self.mention_limit().is_none() => {
                return Some(fill(
                    tr("The mention limit is a number from 1 to {}."),
                    &[&MENTIONS_LIMIT],
                ));
            }
            _ => {}
        }
        if split_words(&self.words)
            .chain(split_words(&self.allowed))
            .any(|word| length(word) > WORD_LIMIT)
        {
            return Some(fill(
                tr("A word or phrase may be up to {} characters."),
                &[&WORD_LIMIT],
            ));
        }
        let allowed = match self.rule.trigger {
            AutoModTrigger::Flagged => WORDS_LIMIT,
            _ => ALLOWED_LIMIT,
        };
        if long(split_words(&self.allowed).count(), allowed) {
            return Some(fill(tr("A rule allows up to {} words."), &[&allowed]));
        }
        if !self.rule.block && self.rule.alert.is_none() && self.rule.timeout.is_none() {
            return Some(tr("Choose at least one response.").to_owned());
        }
        None
    }
}

/// A rule of these kinds may time the member out.
pub fn times_out(trigger: AutoModTrigger) -> bool {
    matches!(trigger, AutoModTrigger::Words | AutoModTrigger::Mentions)
}

impl AutoModPage {
    pub fn new(rules: Vec<AutoModRule>) -> Self {
        Self {
            rules,
            ..Self::default()
        }
    }

    pub fn rule(&self, id: &str) -> Option<&AutoModRule> {
        self.rules.iter().find(|rule| rule.id == id)
    }

    /// Whether the server may have another rule of this kind.
    pub fn room_for(&self, trigger: AutoModTrigger) -> bool {
        let have = self.rules.iter().filter(|rule| rule.trigger == trigger);
        match trigger {
            AutoModTrigger::Words => have.count() < WORD_RULES,
            AutoModTrigger::Spam | AutoModTrigger::Flagged | AutoModTrigger::Mentions => {
                have.count() == 0
            }
            AutoModTrigger::Profile | AutoModTrigger::Other(_) => false,
        }
    }

    pub fn changed(&self) -> bool {
        self.open.as_ref().is_some_and(RuleDraft::changed)
    }

    pub fn change(&self) -> Option<ServerSettingsChange> {
        let draft = self.open.as_ref().filter(|draft| draft.changed())?;
        Some(ServerSettingsChange::AutoMod(Box::new(draft.written())))
    }

    /// Puts the open rule back as Discord has it; a new one goes.
    pub fn undo(&mut self) {
        self.open = self
            .open
            .take()
            .and_then(|draft| draft.original)
            .map(|rule| RuleDraft::of(&rule));
    }

    fn take(&mut self, rule: &AutoModRule) {
        match self.rules.iter_mut().find(|known| known.id == rule.id) {
            Some(known) => known.clone_from(rule),
            None => self.rules.push(rule.clone()),
        }
    }

    /// Discord took the open rule.
    pub fn saved(&mut self, rule: &AutoModRule) {
        self.take(rule);
        self.open = Some(RuleDraft::of(rule));
    }

    /// Discord turned a rule on or off: the form, if it's open there, keeps
    /// what's written in it.
    pub fn switched(&mut self, rule: &AutoModRule) {
        self.take(rule);
        if let Some(draft) = self.open.as_mut().filter(|draft| draft.rule.id == rule.id) {
            draft.rule.enabled = rule.enabled;
            draft.original = Some(rule.clone());
        }
    }

    pub fn deleted(&mut self, id: &str) {
        self.rules.retain(|rule| rule.id != id);
        if self.open.as_ref().is_some_and(|draft| draft.rule.id == id) {
            self.open = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rules_words_split_at_commas_and_lines() {
        let mut draft = RuleDraft::new(AutoModTrigger::Words);
        assert!(draft.problem().is_some(), "nothing to block yet");
        draft.words = "bad*, two words\nworse,,".into();
        draft.patterns = "a{1,2}\n\nb+".into();
        let rule = draft.written();
        assert_eq!(rule.words, ["bad*", "two words", "worse"]);
        assert_eq!(rule.patterns, ["a{1,2}", "b+"]);
        assert!(draft.problem().is_none());
        draft.words = "x".repeat(WORD_LIMIT + 1);
        assert!(draft.problem().is_some());
    }

    #[test]
    fn a_draft_changes_only_with_its_rule() {
        let rule = AutoModRule {
            id: "5".into(),
            name: "Words".into(),
            words: vec!["bad".into(), "worse".into()],
            block: true,
            ..AutoModRule::default()
        };
        let mut page = AutoModPage::new(vec![rule.clone()]);
        page.open = Some(RuleDraft::of(&rule));
        assert!(!page.changed());
        let open = page.open.as_mut().unwrap();
        open.words = "bad\nworse".into();
        assert!(!page.changed(), "the same words, split otherwise");
        page.open.as_mut().unwrap().words = "bad".into();
        assert!(page.changed());
        // Turned off meanwhile: what's written stays.
        page.switched(&AutoModRule {
            enabled: true,
            ..rule
        });
        assert_eq!(page.open.as_ref().unwrap().words, "bad");
        assert!(page.change().is_some());
        page.undo();
        assert!(!page.changed());
        page.deleted("5");
        assert!(page.open.is_none() && page.rules.is_empty());
    }

    #[test]
    fn a_rule_needs_a_response_and_a_sane_limit() {
        let mut draft = RuleDraft::new(AutoModTrigger::Mentions);
        assert!(draft.problem().is_none());
        draft.mentions = "51".into();
        assert!(draft.problem().is_some());
        draft.mentions = "5".into();
        draft.rule.block = false;
        assert!(draft.problem().is_some());
        draft.rule.timeout = Some(60);
        assert!(draft.problem().is_none());
    }

    #[test]
    fn a_server_has_one_rule_of_a_kind_and_six_of_words() {
        let of = |trigger| AutoModRule {
            trigger,
            ..AutoModRule::default()
        };
        let mut page = AutoModPage::new(vec![of(AutoModTrigger::Spam)]);
        assert!(!page.room_for(AutoModTrigger::Spam) && page.room_for(AutoModTrigger::Words));
        page.rules = vec![of(AutoModTrigger::Words); WORD_RULES];
        assert!(!page.room_for(AutoModTrigger::Words));
    }
}
