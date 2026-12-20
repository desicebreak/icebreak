//! Discord server onboarding questions and membership verification (rules
//! screening). When a user joins or opens a server whose onboarding prompts
//! are unfinished or whose member status is still `pending`, Icebreak opens
//! this flow natively in place of the conversation so they can answer the
//! questions, accept the rules, and start talking without leaving the app.

use crate::application::conversation::prelude::*;
use crate::application::state::onboarding::OnboardingScreen;
use crate::application::*;
use crate::chat::{
    OnboardingData, OnboardingPrompt, OnboardingSubmission, VerificationAnswer, VerificationForm,
    VerificationKind,
};
use std::collections::HashMap;

#[doc(hidden)]
pub trait OnboardingActions {
    /// Opens the onboarding/verification flow automatically when navigating to
    /// a server that needs it (unless the user already dismissed it this session).
    fn maybe_open_onboarding(&mut self, server: &str) -> Vec<Effect>;
    /// Opens the onboarding and/or membership verification flow for `server`.
    /// When `edit_prompts` is true, loads onboarding prompts even if already
    /// completed (e.g. from Browse Channels -> Customize).
    fn open_onboarding(&mut self, server: String, edit_prompts: bool) -> Vec<Effect>;
    /// Applies the loaded onboarding prompts and/or verification form.
    fn onboarding_loaded(&mut self, server: String, result: Result<OnboardingData, String>);
    /// Toggles an option in the current onboarding prompt.
    fn toggle_onboarding_option(&mut self, prompt_id: String, option_id: String);
    /// Advances to the next onboarding step, or submits on the last step.
    fn onboarding_next(&mut self) -> Vec<Effect>;
    /// Steps back to the previous onboarding question.
    fn onboarding_back(&mut self);
    /// Updates a `TERMS` checkbox on the verification step.
    fn set_verification_terms(&mut self, index: usize, agreed: bool);
    /// Updates a `TEXT_INPUT` or `PARAGRAPH` field on the verification step.
    fn set_verification_text(&mut self, index: usize, text: String);
    /// Updates a `MULTIPLE_CHOICE` field on the verification step.
    fn set_verification_choice(&mut self, index: usize, choice: usize);
    /// Submits all selected onboarding answers and/or the verification form.
    fn submit_onboarding(&mut self) -> Vec<Effect>;
    /// Handles the backend answer to submitting onboarding/verification.
    fn onboarding_submitted(&mut self, server: String, result: Result<(), String>);
    /// Closes the onboarding screen for now, keeping the banner available.
    fn dismiss_onboarding(&mut self);
}

impl OnboardingActions for Application {
    fn maybe_open_onboarding(&mut self, server: &str) -> Vec<Effect> {
        if !self.state.discord_online
            || self.state.onboarding.is_some()
            || self.dismissed_onboarding.contains(server)
        {
            return vec![];
        }
        let needs = self
            .state
            .servers
            .iter()
            .find(|known| known.id == server)
            .is_some_and(|known| known.onboarding_needed || known.pending_verification);
        if !needs {
            return vec![];
        }
        self.open_onboarding(server.to_owned(), false)
    }

    fn open_onboarding(&mut self, server: String, edit_prompts: bool) -> Vec<Effect> {
        if !self.state.discord_online {
            return vec![];
        }
        let Some(known) = self
            .state
            .servers
            .iter()
            .find(|known| known.id == server)
            .cloned()
        else {
            return vec![];
        };
        let prompts = known.onboarding_needed || (edit_prompts && known.onboarding);
        let verification = known.pending_verification;
        if !prompts && !verification {
            return vec![];
        }
        let editing = !known.onboarding_needed && !known.pending_verification;
        self.dismissed_onboarding.remove(&server);
        self.state.browse = None;
        self.state.onboarding = Some(OnboardingScreen {
            server: server.clone(),
            server_name: known.name.clone(),
            loading: true,
            editing,
            ..OnboardingScreen::default()
        });
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::LoadOnboarding {
                server,
                prompts,
                verification,
            },
        ))]
    }

    fn onboarding_loaded(&mut self, server: String, result: Result<OnboardingData, String>) {
        let Some(screen) = self
            .state
            .onboarding
            .as_mut()
            .filter(|screen| screen.server == server)
        else {
            return;
        };
        screen.loading = false;
        match result {
            Ok(data) => {
                screen.error = None;
                let prompts: Vec<OnboardingPrompt> = data
                    .prompts
                    .into_iter()
                    .filter(|prompt| {
                        !prompt.options.is_empty() && (screen.editing || prompt.in_onboarding)
                    })
                    .collect();
                let mut selected: HashMap<String, Vec<String>> = HashMap::new();
                for prompt in &prompts {
                    let chosen: Vec<String> = prompt
                        .options
                        .iter()
                        .filter(|option| data.responses.contains(&option.id))
                        .map(|option| option.id.clone())
                        .collect();
                    if !chosen.is_empty() {
                        selected.insert(prompt.id.clone(), chosen);
                    }
                }
                screen.prompts = prompts;
                screen.selected = selected;
                screen.verification = data.verification.filter(|form| !form.fields.is_empty());
                screen.step = 0;
                if screen.total_steps() == 0 {
                    // Nothing to ask: the next snapshot would open and load
                    // it again, and again, while the server's marks stay.
                    self.dismissed_onboarding.insert(server);
                    self.state.onboarding = None;
                    return;
                }
                screen.record_seen(crate::clock::now_ms());
            }
            Err(error) => {
                screen.error = Some(error);
            }
        }
    }

    fn toggle_onboarding_option(&mut self, prompt_id: String, option_id: String) {
        let Some(screen) = self.state.onboarding.as_mut().filter(|s| !s.submitting) else {
            return;
        };
        let Some(prompt) = screen.prompts.iter().find(|p| p.id == prompt_id) else {
            return;
        };
        if !prompt.options.iter().any(|o| o.id == option_id) {
            return;
        }
        let single = prompt.single_select;
        let required = prompt.required;
        let chosen = screen.selected.entry(prompt_id).or_default();
        if single {
            if chosen.len() == 1 && chosen[0] == option_id {
                if !required {
                    chosen.clear();
                }
            } else {
                chosen.clear();
                chosen.push(option_id);
            }
        } else if let Some(at) = chosen.iter().position(|id| *id == option_id) {
            chosen.remove(at);
        } else {
            chosen.push(option_id);
        }
        screen.error = None;
    }

    fn onboarding_next(&mut self) -> Vec<Effect> {
        let Some(screen) = self.state.onboarding.as_mut() else {
            return vec![];
        };
        if !screen.can_advance() {
            return vec![];
        }
        if screen.is_last_step() {
            return self.submit_onboarding();
        }
        screen.step += 1;
        screen.error = None;
        screen.record_seen(crate::clock::now_ms());
        vec![]
    }

    fn onboarding_back(&mut self) {
        if let Some(screen) = self.state.onboarding.as_mut()
            && !screen.submitting
            && screen.step > 0
        {
            screen.step -= 1;
            screen.error = None;
        }
    }

    fn set_verification_terms(&mut self, index: usize, agreed: bool) {
        if let Some(field) = self
            .state
            .onboarding
            .as_mut()
            .filter(|screen| !screen.submitting)
            .and_then(|screen| screen.verification.as_mut())
            .and_then(|form| form.fields.get_mut(index))
            && field.kind == VerificationKind::Terms
        {
            field.answer = Some(VerificationAnswer::Terms(agreed));
        }
    }

    fn set_verification_text(&mut self, index: usize, text: String) {
        if let Some(field) = self
            .state
            .onboarding
            .as_mut()
            .filter(|screen| !screen.submitting)
            .and_then(|screen| screen.verification.as_mut())
            .and_then(|form| form.fields.get_mut(index))
            && matches!(
                field.kind,
                VerificationKind::TextInput | VerificationKind::Paragraph
            )
        {
            field.answer = Some(VerificationAnswer::Text(text));
        }
    }

    fn set_verification_choice(&mut self, index: usize, choice: usize) {
        if let Some(field) = self
            .state
            .onboarding
            .as_mut()
            .filter(|screen| !screen.submitting)
            .and_then(|screen| screen.verification.as_mut())
            .and_then(|form| form.fields.get_mut(index))
            && field.kind == VerificationKind::MultipleChoice
            && choice < field.choices.len()
        {
            field.answer = Some(VerificationAnswer::Choice(choice));
        }
    }

    fn submit_onboarding(&mut self) -> Vec<Effect> {
        let Some(screen) = self.state.onboarding.as_mut() else {
            return vec![];
        };
        if !screen.can_advance() {
            return vec![];
        }
        let now = crate::clock::now_ms();
        for prompt in &screen.prompts {
            screen.prompts_seen.entry(prompt.id.clone()).or_insert(now);
            for option in &prompt.options {
                screen
                    .responses_seen
                    .entry(option.id.clone())
                    .or_insert(now);
            }
        }
        let onboarding = (!screen.prompts.is_empty()).then(|| {
            let responses = screen
                .prompts
                .iter()
                .flat_map(|prompt| {
                    screen
                        .selected
                        .get(&prompt.id)
                        .into_iter()
                        .flatten()
                        .cloned()
                })
                .collect();
            Box::new(OnboardingSubmission {
                responses,
                prompts_seen: screen
                    .prompts_seen
                    .iter()
                    .map(|(k, v)| (k.clone(), *v))
                    .collect(),
                responses_seen: screen
                    .responses_seen
                    .iter()
                    .map(|(k, v)| (k.clone(), *v))
                    .collect(),
                update: screen.editing,
            })
        });
        let verification = screen.verification.clone().map(Box::new);
        if onboarding.is_none() && verification.is_none() {
            self.state.onboarding = None;
            return vec![];
        }
        let server = screen.server.clone();
        screen.submitting = true;
        screen.error = None;
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SubmitOnboarding {
                server,
                onboarding,
                verification,
            },
        ))]
    }

    fn onboarding_submitted(&mut self, server: String, result: Result<(), String>) {
        let Some(screen) = self
            .state
            .onboarding
            .as_mut()
            .filter(|screen| screen.server == server)
        else {
            return;
        };
        screen.submitting = false;
        match result {
            Ok(()) => {
                // Keep it closed until Discord's GUILD_MEMBER_UPDATE clears
                // the server's flags in the snapshot.
                self.dismissed_onboarding.insert(server.clone());
                if let Some(known) = self
                    .state
                    .servers
                    .iter_mut()
                    .find(|known| known.id == server)
                {
                    let known = Arc::make_mut(known);
                    known.onboarding_needed = false;
                    known.pending_verification = false;
                }
                self.state.onboarding = None;
            }
            Err(error) => {
                screen.error = Some(error);
            }
        }
    }

    fn dismiss_onboarding(&mut self) {
        if let Some(screen) = self.state.onboarding.take() {
            self.dismissed_onboarding.insert(screen.server);
        }
    }
}
