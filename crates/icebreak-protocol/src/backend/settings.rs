//! What a network lets the person set, as data: a [`SettingSpec`] each,
//! which the window draws under Settings → Networks and keeps as
//! `networks.<id>.<key>` in its preferences. The network applies a value as
//! Icebreak starts and as the person changes it. The texts are English,
//! marked with `later` for the window to translate as it draws.

/// One setting of a network.
#[derive(Debug)]
pub struct SettingSpec {
    /// What the preferences keep it under, within the network's table.
    pub key: &'static str,
    pub label: &'static str,
    /// A line saying what it does, under the label.
    pub help: &'static str,
    pub kind: SettingKind,
    /// Whether a change takes effect only when Icebreak starts again; the
    /// window then offers a restart.
    pub restart: bool,
}

/// How a setting is drawn and what values it takes.
#[derive(Debug)]
pub enum SettingKind {
    /// A switch.
    Toggle { default: bool },
    /// A line of text; empty is the network's own default.
    Text { placeholder: &'static str },
    /// One of the `options`, by place.
    Choice {
        options: &'static [&'static str],
        default: usize,
    },
}

/// A setting's value, of the kind its spec has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SettingValue {
    Toggle(bool),
    Text(String),
    Choice(usize),
}

impl SettingKind {
    /// What the setting is until the person sets it.
    pub fn default_value(&self) -> SettingValue {
        match *self {
            Self::Toggle { default } => SettingValue::Toggle(default),
            Self::Text { .. } => SettingValue::Text(String::new()),
            Self::Choice { default, .. } => SettingValue::Choice(default),
        }
    }

    /// Whether `value` is of this kind and, for a choice, one of its
    /// options.
    pub fn accepts(&self, value: &SettingValue) -> bool {
        match (self, value) {
            (Self::Toggle { .. }, SettingValue::Toggle(_))
            | (Self::Text { .. }, SettingValue::Text(_)) => true,
            (Self::Choice { options, .. }, SettingValue::Choice(at)) => *at < options.len(),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_accepted_only_by_its_own_kind() {
        let toggle = SettingKind::Toggle { default: true };
        let choice = SettingKind::Choice {
            options: &["a", "b"],
            default: 1,
        };
        assert_eq!(toggle.default_value(), SettingValue::Toggle(true));
        assert_eq!(choice.default_value(), SettingValue::Choice(1));
        assert!(toggle.accepts(&SettingValue::Toggle(false)));
        assert!(!toggle.accepts(&SettingValue::Text(String::new())));
        assert!(choice.accepts(&SettingValue::Choice(1)));
        assert!(!choice.accepts(&SettingValue::Choice(2)));
    }
}
