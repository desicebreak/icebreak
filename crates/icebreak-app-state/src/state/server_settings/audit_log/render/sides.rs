//! What a changed field was and what it is now, for the entry's details.

use super::*;
use icebreak_text::i18n::tr;

impl Render<'_> {
    /// A change's two values in words; none where Discord sent no value
    /// from before, or one that reads as nothing, such as a picture's hash.
    pub fn sides(&self, key: &str, change: &AuditChange) -> Option<Box<AuditSides>> {
        if change.old.is_null() {
            return None;
        }
        let was = self.side(key, &change.old)?;
        let now = if change.new.is_null() {
            tr("None").to_owned()
        } else {
            self.side(key, &change.new)?
        };
        Some(Box::new(AuditSides { was, now }))
    }

    fn side(&self, key: &str, value: &Value) -> Option<String> {
        let named = |names: &[&str]| {
            let at = usize::try_from(number(value)?).ok()?;
            names.get(at).map(|name| (*name).to_owned())
        };
        let counted = |one: &str, other: &str| Some(plural(number(value)?, one, other));
        match (key, value) {
            _ if key.ends_with("_hash") || key.ends_with("_until") || key.ends_with("_time") => {
                None
            }
            (_, Value::Bool(on)) => Some(tr(if *on { "On" } else { "Off" }).to_owned()),
            (_, Value::Array(_) | Value::Object(_)) => None,
            (_, Value::String(text)) if text.is_empty() => Some(tr("None").to_owned()),
            ("mfa_level", _) => named(&["Off", "On"]),
            ("verification_level", _) => named(&["None", "Low", "Medium", "High", "Very High"]),
            ("default_message_notifications", _) => named(&["All Messages", "Only Mentions"]),
            ("explicit_content_filter", _) => {
                named(&["Off", "Members without a role", "All members"])
            }
            ("afk_timeout", _) => Some(plural(number(value)? / 60, "# minute", "# minutes")),
            ("auto_archive_duration" | "default_auto_archive_duration", _) => {
                counted("# minute", "# minutes")
            }
            ("rate_limit_per_user" | "default_thread_rate_limit_per_user", _) => {
                counted("# second", "# seconds")
            }
            ("bitrate", _) => Some(format!("{} kbps", number(value)? / 1000)),
            // Numbers that stand for something the sentence words.
            (
                "privacy_level" | "status" | "entity_type" | "expire_behavior" | "trigger_type"
                | "event_type" | "mode" | "visibility" | "flags",
                Value::Number(_),
            ) => None,
            _ => self.value(key, value),
        }
    }
}
