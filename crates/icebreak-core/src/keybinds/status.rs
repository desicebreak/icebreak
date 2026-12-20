//! Where keybinds work, and the notes settings show about it: the [`Reach`]
//! of the watcher, and the [`Status`] it reports with what the desktop gave
//! each keybind.

use std::collections::HashMap;

use super::TALK_SHORTCUT;

/// Where keybinds work.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    /// Asking the desktop for them.
    #[default]
    Asking,
    /// In every app, as Icebreak hears every key.
    Everywhere,
    /// In every app, as the desktop runs them: it may give them other keys,
    /// or none until it's asked to allow them; see [`Status::given`].
    Desktop,
    /// Only while Icebreak's window has the focus, for this reason, which
    /// the note goes on from.
    Focused(&'static str),
}

/// Where keybinds work, and what the desktop gave each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub reach: Reach,
    /// Each keybind's shortcut in the desktop's words, by its id, while the
    /// desktop runs them; empty for one it hasn't allowed yet.
    pub given: HashMap<String, String>,
}

impl Status {
    /// What the Voice page says under the push-to-talk key.
    pub fn talk_note(&self) -> String {
        match &self.reach {
            Reach::Asking => {
                "Asking your desktop to let Icebreak use the key in every app...".into()
            }
            Reach::Everywhere => "Hold the key in any app to talk.".into(),
            Reach::Desktop => match self.given.get(TALK_SHORTCUT) {
                Some(shortcut) if !shortcut.is_empty() => format!(
                    "Your desktop gave push to talk the shortcut {shortcut}. Hold it in any app to talk; change it in your system's global shortcuts settings."
                ),
                _ => "Your desktop hasn't allowed this shortcut yet. Approve it in your system's global shortcuts settings.".into(),
            },
            Reach::Focused(why) => format!(
                "{why}, so push to talk works only while Icebreak's window is in front."
            ),
        }
    }

    /// What the Keybinds page says above the keybinds.
    pub fn page_note(&self) -> String {
        match &self.reach {
            Reach::Asking => {
                "Asking your desktop to let Icebreak use these keybinds in every app...".into()
            }
            Reach::Everywhere => "Keybinds work in any app.".into(),
            Reach::Desktop => "Your desktop runs these keybinds in every app: it may ask you to allow each, or give one other keys. Change them in your system's global shortcuts settings.".into(),
            Reach::Focused(why) => {
                format!("{why}, so keybinds work only while Icebreak's window is in front.")
            }
        }
    }

    /// What the desktop did with keybind `id`, while it runs them.
    pub fn given_note(&self, id: &str) -> Option<String> {
        if self.reach != Reach::Desktop {
            return None;
        }
        Some(match self.given.get(id) {
            Some(shortcut) if !shortcut.is_empty() => {
                format!("Your desktop gave it the shortcut {shortcut}.")
            }
            _ => "Your desktop hasn't allowed it yet.".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_say_where_keybinds_work() {
        let mut status = Status {
            reach: Reach::Desktop,
            given: HashMap::from([
                (TALK_SHORTCUT.to_owned(), "Ctrl+V".to_owned()),
                ("keybind-2".to_owned(), String::new()),
            ]),
        };
        assert!(status.talk_note().contains("the shortcut Ctrl+V."));
        assert_eq!(
            status.given_note("keybind-2").as_deref(),
            Some("Your desktop hasn't allowed it yet.")
        );
        status.reach = Reach::Focused("Your desktop doesn't offer Icebreak global shortcuts");
        assert_eq!(status.given_note("keybind-2"), None);
        assert_eq!(
            status.page_note(),
            "Your desktop doesn't offer Icebreak global shortcuts, so keybinds work only while Icebreak's window is in front."
        );
    }
}
