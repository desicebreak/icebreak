//! State the window keeps between frames for the sign-in screen
//! (`icebreak-rune-settings`' `signin`): what's typed into each network's
//! sign-in, by the keys its answers go under.

use icebreak_model::network::Network;
use icebreak_protocol::backend::{FieldKind, SignInFlow, SignInStep};
use rune::TextEdit;

/// One answer's editor.
struct Answer {
    network: Network,
    key: &'static str,
    /// A password or a token: hidden as it's typed, and dropped once used.
    secret: bool,
    edit: TextEdit,
}

/// What the sign-in screen holds as it's filled in.
pub struct Fields {
    answers: Vec<Answer>,
    /// A token step's field is open.
    pub token_open: bool,
    /// The last sign-in sent was a form's, not a token or a code.
    pub form_sent: bool,
    /// The person chose to keep the login in a file: the form's next send
    /// says so.
    pub in_file: bool,
    /// A Matrix recovery key, in the verify banner.
    pub recovery: TextEdit,
    /// A saved session can be tried again.
    pub restore_available: bool,
    /// Network whose saved-session presence was last checked on disk.
    pub restore_checked_for: Option<Network>,
    /// What the window last saw of the accounts, to drop what was typed
    /// once it's been used: the preview, how many accounts were linked or
    /// signed in, and Manage Accounts being open.
    pub seen: (bool, usize, bool),
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            answers: Vec::new(),
            token_open: false,
            form_sent: false,
            in_file: false,
            recovery: TextEdit::new("").secure(),
            restore_available: false,
            restore_checked_for: None,
            seen: (false, 0, false),
        }
    }
}

impl Fields {
    /// Makes an editor for each answer `network`'s flow asks that has none
    /// yet, holding the field's first value.
    pub fn follow(&mut self, network: Network, flow: &SignInFlow) {
        for step in flow.steps {
            match step {
                SignInStep::Form { fields, .. } => {
                    for field in *fields {
                        let secret = field.kind == FieldKind::Password;
                        self.add(network, field.key, secret, field.initial);
                    }
                }
                SignInStep::PasteToken { key, .. } => self.add(network, key, true, ""),
                SignInStep::Qr { .. } => {}
            }
        }
    }

    /// Keep a masked editor only while this network is waiting for a code.
    pub fn challenge(&mut self, network: Network, waiting: bool) {
        use icebreak_protocol::backend::CODE;
        if waiting {
            self.add(network, CODE, true, "");
        } else if let Some(at) = self.find(network, CODE) {
            self.answers.swap_remove(at);
        }
    }

    fn add(&mut self, network: Network, key: &'static str, secret: bool, initial: &str) {
        if self.find(network, key).is_some() {
            return;
        }
        let edit = TextEdit::new(initial);
        self.answers.push(Answer {
            network,
            key,
            secret,
            edit: if secret { edit.secure() } else { edit },
        });
    }

    fn find(&self, network: Network, key: &str) -> Option<usize> {
        self.answers
            .iter()
            .position(|answer| answer.network == network && answer.key == key)
    }

    /// The editor of `network`'s answer `key`, once [`Fields::follow`]
    /// made it.
    pub fn get(&self, network: Network, key: &str) -> Option<&TextEdit> {
        self.find(network, key).map(|at| &self.answers[at].edit)
    }

    /// What's typed for `network`'s answer `key`.
    pub fn text(&self, network: Network, key: &str) -> &str {
        self.get(network, key).map_or("", |edit| edit.text.as_str())
    }

    pub fn edit(&mut self, network: Network, key: &'static str) -> &mut TextEdit {
        let at = match self.find(network, key) {
            Some(at) => at,
            None => {
                self.add(network, key, false, "");
                self.answers.len() - 1
            }
        };
        &mut self.answers[at].edit
    }

    /// Drops the passwords and tokens typed, with their undo history, and
    /// closes the token's field.
    pub fn drop_secrets(&mut self) {
        self.token_open = false;
        self.in_file = false;
        for answer in &mut self.answers {
            if answer.secret && !answer.edit.text.is_empty() {
                answer.edit = TextEdit::new("").secure();
            }
        }
    }
}
