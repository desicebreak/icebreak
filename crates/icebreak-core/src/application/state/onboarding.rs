//! Discord server onboarding questions and membership verification (rules
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;
use crate::chat::{
    OnboardingData, OnboardingPrompt, OnboardingSubmission, VerificationAnswer, VerificationForm,
    VerificationKind,
};
use std::collections::HashMap;

/// The onboarding / membership verification flow on screen for a server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OnboardingScreen {
    /// Server id (`discord:<guild>`).
    pub server: String,
    pub server_name: String,
    pub loading: bool,
    pub submitting: bool,
    pub error: Option<String>,
    /// True when re-editing existing answers after onboarding is complete.
    pub editing: bool,
    /// Prompts shown in this flow (`in_onboarding` on first join, all when editing).
    pub prompts: Vec<OnboardingPrompt>,
    /// Current step index: `0..prompts.len()` for questions, `prompts.len()`
    /// for the membership verification form when present.
    pub step: usize,
    /// Selected option ids per prompt id.
    pub selected: HashMap<String, Vec<String>>,
    /// Unix ms timestamps when each prompt/option was shown.
    pub prompts_seen: HashMap<String, u64>,
    pub responses_seen: HashMap<String, u64>,
    /// Membership verification (rules screening) form, when required.
    pub verification: Option<VerificationForm>,
}

impl OnboardingScreen {
    /// Total number of steps across onboarding prompts and verification.
    pub fn total_steps(&self) -> usize {
        self.prompts.len() + usize::from(self.verification.is_some())
    }

    /// The prompt shown on the current step, if not on the verification step.
    pub fn current_prompt(&self) -> Option<&OnboardingPrompt> {
        self.prompts.get(self.step)
    }

    /// Whether the current step is the membership verification form.
    pub fn on_verification(&self) -> bool {
        self.verification.is_some() && self.step == self.prompts.len()
    }

    /// Whether the user is on the final step of the flow.
    pub fn is_last_step(&self) -> bool {
        self.total_steps() == 0 || self.step + 1 >= self.total_steps()
    }

    /// Selected option ids for `prompt_id`.
    pub fn selected_for(&self, prompt_id: &str) -> &[String] {
        self.selected.get(prompt_id).map_or(&[], Vec::as_slice)
    }

    /// Whether the user may advance from (or submit) the current step.
    pub fn can_advance(&self) -> bool {
        if self.loading || self.submitting {
            return false;
        }
        if let Some(prompt) = self.current_prompt() {
            return !prompt.required || !self.selected_for(&prompt.id).is_empty();
        }
        if let Some(form) = &self.verification {
            return form.fields.iter().all(|field| {
                if !field.required {
                    return true;
                }
                match &field.kind {
                    VerificationKind::Terms => {
                        matches!(field.answer, Some(VerificationAnswer::Terms(true)))
                    }
                    VerificationKind::TextInput | VerificationKind::Paragraph => {
                        matches!(
                            &field.answer,
                            Some(VerificationAnswer::Text(text)) if !text.trim().is_empty()
                        )
                    }
                    VerificationKind::MultipleChoice => {
                        matches!(
                            field.answer,
                            Some(VerificationAnswer::Choice(index)) if index < field.choices.len()
                        )
                    }
                    VerificationKind::Other(_) => true,
                }
            });
        }
        true
    }

    pub fn record_seen(&mut self, now_ms: u64) {
        if let Some(prompt) = self.prompts.get(self.step) {
            self.prompts_seen.entry(prompt.id.clone()).or_insert(now_ms);
            for option in &prompt.options {
                self.responses_seen
                    .entry(option.id.clone())
                    .or_insert(now_ms);
            }
        }
    }
}

impl AppState {
    /// The onboarding / verification screen, when open for the current server.
    pub fn onboarding(&self) -> Option<&OnboardingScreen> {
        let Navigation::Server(server) = &self.navigation else {
            return None;
        };
        self.onboarding
            .as_ref()
            .filter(|screen| &screen.server == server)
    }

    /// The current Discord server if it still needs onboarding or verification
    /// and the flow isn't already open on screen.
    pub fn pending_server_onboarding(&self) -> Option<&ChatServer> {
        if self.onboarding().is_some() || !self.discord_online {
            return None;
        }
        let Navigation::Server(server) = &self.navigation else {
            return None;
        };
        self.servers.iter().map(Arc::as_ref).find(|known| {
            known.id == *server && (known.pending_verification || known.onboarding_needed)
        })
    }
}
