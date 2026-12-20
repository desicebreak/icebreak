//! Discord threads: message thread link cards, the channel's thread list panel,
//! the beside thread timeline/composer (`Aside`), and the "New Thread" form.

use icebreak_app_state::{Action, PickerAction};
use rune::TextEdit;

use crate::window::Window;

pub trait WindowThreads {
    fn sync_threads(&mut self);
    fn send_aside(&mut self);
}

impl WindowThreads for Window {
    fn sync_threads(&mut self) {
        let state = self.client.state();
        let aside_room = state.aside.as_ref().map(|a| a.room.clone());
        if aside_room != self.threads_ui.aside_room {
            self.threads_ui.aside_room = aside_room;
            let draft = state.aside_draft().to_owned();
            self.threads_ui.aside_composer = TextEdit::new(draft.clone());
            self.threads_ui.told_aside_draft = draft;
        } else if self.threads_ui.aside_room.is_some() {
            if self.threads_ui.aside_composer.text != self.threads_ui.told_aside_draft {
                self.threads_ui
                    .told_aside_draft
                    .clone_from(&self.threads_ui.aside_composer.text);
                let text = self.threads_ui.told_aside_draft.clone();
                self.client.dispatch(Action::SetAsideDraft(text));
            } else {
                let draft = self.client.state().aside_draft();
                if draft != self.threads_ui.told_aside_draft {
                    self.threads_ui
                        .aside_composer
                        .replace_text(draft.to_owned());
                    self.threads_ui
                        .told_aside_draft
                        .clone_from(&self.threads_ui.aside_composer.text);
                }
            }
        }

        let new_form = self
            .client
            .state()
            .new_thread()
            .map(|f| (f.room.clone(), f.name.clone(), f.body.clone()));
        match new_form {
            None => {
                if self.threads_ui.new_room.take().is_some() {
                    self.threads_ui.new_name = TextEdit::new("");
                    self.threads_ui.new_body = TextEdit::new("");
                    self.threads_ui.told_new_name.clear();
                    self.threads_ui.told_new_body.clear();
                }
            }
            Some((room, name, body)) => {
                if self.threads_ui.new_room.as_deref() != Some(room.as_str()) {
                    self.threads_ui.new_room = Some(room);
                    self.threads_ui.new_name = TextEdit::new(name.clone());
                    self.threads_ui.new_body = TextEdit::new(body.clone());
                    self.threads_ui.told_new_name = name;
                    self.threads_ui.told_new_body = body;
                } else {
                    let name_changed =
                        self.threads_ui.new_name.text != self.threads_ui.told_new_name;
                    let body_changed =
                        self.threads_ui.new_body.text != self.threads_ui.told_new_body;
                    if name_changed || body_changed {
                        let next_name = name_changed.then(|| {
                            self.threads_ui
                                .told_new_name
                                .clone_from(&self.threads_ui.new_name.text);
                            self.threads_ui.told_new_name.clone()
                        });
                        let next_body = body_changed.then(|| {
                            self.threads_ui
                                .told_new_body
                                .clone_from(&self.threads_ui.new_body.text);
                            self.threads_ui.told_new_body.clone()
                        });
                        self.client
                            .dispatch(Action::Picker(PickerAction::WriteNewThread {
                                name: next_name,
                                body: next_body,
                            }));
                    }
                }
            }
        }
    }

    fn send_aside(&mut self) {
        self.sync_threads();
        self.dispatch(Action::SendAside);
        let draft = self.client.state().aside_draft().to_owned();
        self.threads_ui.aside_composer.replace_text(draft.clone());
        self.threads_ui.told_aside_draft = draft;
    }
}
