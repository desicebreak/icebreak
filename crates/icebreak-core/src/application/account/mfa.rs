//! The prompt Discord's client shows when Discord holds a request back for
//! two-factor authentication: Discord offers its methods, the person
//! confirms with one, and the request goes again. Several requests held at
//! once each get a prompt, one after another. See "Two-factor
//! authentication" in docs/discord/server-settings.md.

use crate::application::account::prelude::*;
use crate::application::state::mfa::*;
use crate::application::*;
use crate::chat::MfaMethod;

/// What the window asks of this area.
pub trait MfaQueries {
    /// The prompt showing: the first of those waiting.
    fn mfa_prompt(&self) -> Option<&MfaPrompt>;
}

#[doc(hidden)]
pub trait MfaActions {
    /// Discord held a request back: a prompt opens, at the first method
    /// Icebreak can use. A text goes out as Discord's client sends one when
    /// it starts there.
    fn mfa_required(&mut self, id: u64, methods: Vec<MfaMethod>) -> Vec<Effect>;
    /// Uses another method, or with none lists them.
    fn choose_mfa(&mut self, method: Option<MfaMethod>) -> Vec<Effect>;
    fn write_mfa(&mut self, code: String);
    /// Has Discord text the code again.
    fn resend_mfa(&mut self) -> Vec<Effect>;
    /// Confirms with the code, or past the warning before a backup code.
    fn confirm_mfa(&mut self) -> Vec<Effect>;
    /// Closes the prompt; the request waiting on it fails, and the next
    /// prompt shows.
    fn cancel_mfa(&mut self) -> Vec<Effect>;
    fn mfa_finished(&mut self, id: u64, result: Result<(), String>) -> Vec<Effect>;
    fn mfa_texted(&mut self, id: u64, result: Result<String, String>);
}

trait MfaHelpers {
    /// The prompt that shows once another closed: a text goes out for it
    /// if it starts there.
    fn next_mfa(&self) -> Vec<Effect>;
}

impl MfaQueries for Application {
    fn mfa_prompt(&self) -> Option<&MfaPrompt> {
        self.state.mfa.first()
    }
}

impl MfaActions for Application {
    fn mfa_required(&mut self, id: u64, methods: Vec<MfaMethod>) -> Vec<Effect> {
        let mut prompt = MfaPrompt {
            id,
            methods,
            method: None,
            code: String::new(),
            phone: None,
            busy: false,
            error: None,
            warned: false,
        };
        let first = prompt.usable().next();
        prompt.method = first;
        let text = prompt.method == Some(MfaMethod::Sms);
        self.state.mfa.push(prompt);
        if text && self.state.mfa.len() == 1 {
            return vec![Effect::Backend(Command::Discord(DiscordCommand::TextMfa(
                id,
            )))];
        }
        vec![]
    }

    fn choose_mfa(&mut self, method: Option<MfaMethod>) -> Vec<Effect> {
        let Some(prompt) = self.state.mfa.first_mut().filter(|prompt| !prompt.busy) else {
            return vec![];
        };
        if method.is_some_and(|method| !prompt.usable().any(|usable| usable == method)) {
            return vec![];
        }
        prompt.method = method;
        prompt.code.clear();
        prompt.error = None;
        prompt.warned = false;
        if method == Some(MfaMethod::Sms) && prompt.phone.is_none() {
            return vec![Effect::Backend(Command::Discord(DiscordCommand::TextMfa(
                prompt.id,
            )))];
        }
        vec![]
    }

    fn write_mfa(&mut self, code: String) {
        if let Some(prompt) = self.state.mfa.first_mut() {
            prompt.code = code;
        }
    }

    fn resend_mfa(&mut self) -> Vec<Effect> {
        let Some(prompt) = self
            .state
            .mfa
            .first_mut()
            .filter(|prompt| prompt.method == Some(MfaMethod::Sms) && !prompt.busy)
        else {
            return vec![];
        };
        prompt.error = None;
        vec![Effect::Backend(Command::Discord(DiscordCommand::TextMfa(
            prompt.id,
        )))]
    }

    fn confirm_mfa(&mut self) -> Vec<Effect> {
        if let Some(prompt) = self
            .state
            .mfa
            .first_mut()
            .filter(|prompt| prompt.warning() && !prompt.busy)
        {
            prompt.warned = true;
            return vec![];
        }
        let Some(prompt) = self.state.mfa.first_mut().filter(|prompt| prompt.ready()) else {
            return vec![];
        };
        let Some(method) = prompt.method else {
            return vec![];
        };
        prompt.busy = true;
        prompt.error = None;
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::FinishMfa {
                id: prompt.id,
                method,
                code: prompt.answer(),
            },
        ))]
    }

    fn cancel_mfa(&mut self) -> Vec<Effect> {
        if self.state.mfa.is_empty() {
            return vec![];
        }
        let prompt = self.state.mfa.remove(0);
        let mut effects = vec![Effect::Backend(Command::Discord(
            DiscordCommand::CancelMfa(prompt.id),
        ))];
        effects.extend(self.next_mfa());
        effects
    }

    fn mfa_finished(&mut self, id: u64, result: Result<(), String>) -> Vec<Effect> {
        let Some(index) = self.state.mfa.iter().position(|prompt| prompt.id == id) else {
            return vec![];
        };
        match result {
            // The request goes again; another prompt comes if Discord
            // still holds it back.
            Ok(()) => {
                self.state.mfa.remove(index);
                if index == 0 {
                    return self.next_mfa();
                }
            }
            Err(error) => {
                let prompt = &mut self.state.mfa[index];
                prompt.busy = false;
                prompt.error = Some(error);
            }
        }
        vec![]
    }

    fn mfa_texted(&mut self, id: u64, result: Result<String, String>) {
        let Some(prompt) = self.state.mfa.iter_mut().find(|prompt| prompt.id == id) else {
            return;
        };
        match result {
            Ok(phone) => prompt.phone = Some(phone),
            Err(error) => prompt.error = Some(error),
        }
    }
}

impl MfaHelpers for Application {
    fn next_mfa(&self) -> Vec<Effect> {
        match self.state.mfa.first() {
            Some(prompt) if prompt.method == Some(MfaMethod::Sms) && prompt.phone.is_none() => {
                vec![Effect::Backend(Command::Discord(DiscordCommand::TextMfa(
                    prompt.id,
                )))]
            }
            _ => vec![],
        }
    }
}
