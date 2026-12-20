//! keep-yapfast-file
//!
//! The `Run` value Yapfast's Windows install started at sign-in with, which
//! shows in Settings as the setting until Icebreak's own replaces it
//! (`autostart.rs`), as the XDG autostart entry does on Linux.

/// The `Run` value's name: what the old name's installer and window wrote.
pub(super) const NAME: &str = "Yapfast";

/// The current user's `Run` key and Task Manager's note on it.
pub(super) trait Run {
    /// The command of the `Run` value `name`.
    fn value(&self, name: &str) -> Option<String>;
    /// Task Manager's note on `name` (`StartupApproved\Run`).
    fn approval(&self, name: &str) -> Option<Vec<u8>>;
    /// Deletes `name` from the `Run` key and Task Manager's note on it.
    fn remove(&self, name: &str);
}

/// Whether Task Manager's note says the entry is off: the note's first byte
/// is odd, as Rune reads it (`Disabled`); even is on.
fn turned_off(approval: &[u8]) -> bool {
    approval.first().is_some_and(|first| first % 2 == 1)
}

/// Whether the old entry is there and on, which is the setting until
/// Icebreak's replaces it. One Task Manager turned off shows as off, so it
/// isn't the setting.
pub(super) fn exists(run: &impl Run) -> bool {
    run.value(NAME).is_some() && !run.approval(NAME).is_some_and(|note| turned_off(&note))
}

/// Takes the old entry away, with Task Manager's note on it.
pub(super) fn remove(run: &impl Run) {
    run.remove(NAME);
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[derive(Default)]
    struct Fake {
        value: RefCell<Option<String>>,
        approval: RefCell<Option<Vec<u8>>>,
    }

    impl Run for Fake {
        fn value(&self, name: &str) -> Option<String> {
            assert_eq!(name, "Yapfast");
            self.value.borrow().clone()
        }
        fn approval(&self, name: &str) -> Option<Vec<u8>> {
            assert_eq!(name, "Yapfast");
            self.approval.borrow().clone()
        }
        fn remove(&self, name: &str) {
            assert_eq!(name, "Yapfast");
            self.value.borrow_mut().take();
            self.approval.borrow_mut().take();
        }
    }

    #[test]
    fn the_old_entry_is_the_setting_while_it_is_there_and_on() {
        let run = Fake::default();
        assert!(!exists(&run), "no value, no setting");
        *run.value.borrow_mut() = Some(r#""C:\y\yapfast.exe" --background"#.into());
        assert!(exists(&run));
        // Task Manager's even first byte is on, an odd one is off.
        *run.approval.borrow_mut() = Some(vec![2, 0, 0, 0]);
        assert!(exists(&run));
        *run.approval.borrow_mut() = Some(vec![3, 0, 0, 0]);
        assert!(!exists(&run), "turned off in Task Manager");
    }

    #[test]
    fn removing_it_takes_the_value_and_task_managers_note() {
        let run = Fake::default();
        *run.value.borrow_mut() = Some("x".into());
        *run.approval.borrow_mut() = Some(vec![2]);
        remove(&run);
        assert!(run.value.borrow().is_none() && run.approval.borrow().is_none());
    }
}
