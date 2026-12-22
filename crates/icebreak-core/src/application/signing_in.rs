//! Adding an account, on any network, from the data its sign-in flow is:
//! the answers go to the network's session, which reports how it goes. On
//! the sign-in screen, with no account yet, they start the backend; beside
//! accounts already signed in, they go to the session that runs beside
//! them. Switching between and forgetting the accounts saved on this
//! device is here too.

use icebreak_app_state::prelude::*;
use icebreak_app_state::state::network_taps;
use icebreak_protocol::backend::{CODE, FieldKind, QR, SignInAnswers, SignInProgress, Which};

#[doc(hidden)]
pub trait SigningIn {
    /// Offers `network`'s sign-in; a sign-in that started the backend for
    /// another network stops.
    fn add_account(&mut self, network: Network) -> Vec<Effect>;
    /// Signs in with these answers.
    fn sign_in_answer(&mut self, answers: SignInAnswers) -> Vec<Effect>;
    /// Stops the sign-in under way.
    fn cancel_sign_in(&mut self) -> Vec<Effect>;
    /// How the sign-in on `network` goes, as its session says.
    fn sign_in_progress(&mut self, network: Network, progress: SignInProgress) -> Vec<Effect>;
    /// Whether an account of `network` can be added now: with none linked,
    /// or from Manage Accounts, which adds one to those linked.
    fn can_add(&self, network: Network) -> bool;
    fn switch_account(&mut self, network: Network, id: String) -> Vec<Effect>;
    fn remove_account(&mut self, network: Network, id: Option<String>) -> Vec<Effect>;
}

impl SigningIn for Application {
    fn add_account(&mut self, network: Network) -> Vec<Effect> {
        if !self.can_add(network) {
            return vec![];
        }
        let mut effects = vec![];
        if self.state.signing_in() != network && self.state.sign_in_backend {
            effects = self.cancel_sign_in();
        }
        self.state.sign_in_network = Some(network);
        effects
    }

    fn sign_in_answer(&mut self, mut answers: SignInAnswers) -> Vec<Effect> {
        let network = answers.network;
        if !self.can_add(network) {
            return vec![];
        }
        let Some(flow) = (network_taps().sign_in)(network) else {
            return vec![];
        };
        let challenge = answers.answers_challenge();
        let code = matches!(answers.answers.as_slice(), [(CODE, _)]);
        let phase = self.state.account_on(network).sign_in.as_ref();
        if matches!(phase, Some(SignInPhase::CheckingCode))
            || challenge != matches!(phase, Some(SignInPhase::Challenge(_)))
        {
            return vec![];
        }
        // What was typed, as it's sent: a password as it is.
        for (key, answer) in &mut answers.answers {
            if flow.kind(key) != Some(FieldKind::Password) {
                *answer = answer.trim().to_owned();
            }
        }
        if answers.answers.iter().any(|(_, answer)| answer.is_empty()) {
            if flow.kind(answers.answers[0].0).is_some() {
                self.state.notice = Some("Fill in every field to sign in.".into());
            }
            return vec![];
        }
        let running = self.state.sign_in_backend
            || self
                .state
                .accounts
                .iter()
                .any(|account| account.signed_in.is_some());
        let account = self.state.account_on_mut(network);
        account.session_kept = false;
        // Another way to confirm leaves the challenge up until the session
        // asks for it.
        if code {
            account.sign_in = Some(SignInPhase::CheckingCode);
        } else if answers.has(QR) {
            account.sign_in = Some(SignInPhase::Starting);
        } else if !challenge {
            account.sign_in = Some(SignInPhase::Checking);
        }
        if running {
            if !flow.beside {
                self.state.account_on_mut(network).sign_in = None;
                return vec![];
            }
            return vec![Effect::Backend(Command::Account(AccountCommand::SignIn(
                answers,
            )))];
        }
        if self.state.busy {
            return vec![];
        }
        self.state.sign_in_backend = true;
        self.start(Which::SignIn(answers))
    }

    fn cancel_sign_in(&mut self) -> Vec<Effect> {
        let mut effects = vec![];
        for account in self.state.accounts.iter_mut() {
            let Some(phase) = account.sign_in.take() else {
                continue;
            };
            let under_way = !matches!(phase, SignInPhase::Failed(_) | SignInPhase::NoKeyring);
            if under_way && !self.state.sign_in_backend {
                effects.push(Effect::Backend(Command::Account(
                    AccountCommand::CancelSignIn(account.network),
                )));
            }
        }
        if std::mem::take(&mut self.state.sign_in_backend) {
            self.state.busy = false;
            self.state.notice = None;
            effects = vec![Effect::Stop];
        }
        effects
    }

    fn sign_in_progress(&mut self, network: Network, progress: SignInProgress) -> Vec<Effect> {
        // A sign-in that was stopped says nothing more.
        if self.state.account_on(network).sign_in.is_none() {
            return vec![];
        }
        if self.state.sign_in_backend {
            // The screen shows the sign-in again, in place of connecting.
            self.state.busy = false;
            self.state.notice = None;
        }
        let account = self.state.account_on_mut(network);
        let phase = match progress {
            SignInProgress::Challenge(challenge) => SignInPhase::Challenge(challenge),
            SignInProgress::Code(address) => SignInPhase::Code(address),
            SignInProgress::Scanned(name) => SignInPhase::Scanned(name),
            // The browser shows the captcha; the screen says so and can
            // open it again.
            SignInProgress::Captcha(page) => {
                account.sign_in = Some(SignInPhase::Captcha(page.clone()));
                return vec![Effect::OpenPage(page)];
            }
            SignInProgress::NoKeyring => SignInPhase::NoKeyring,
            SignInProgress::Failed(error) => SignInPhase::Failed(error),
            // The session connects the account it signed in to.
            SignInProgress::Done => {
                account.sign_in = None;
                account.linked = true;
                self.state.sign_in_backend = false;
                return vec![];
            }
        };
        account.sign_in = Some(phase);
        vec![]
    }

    fn can_add(&self, network: Network) -> bool {
        let state = &self.state;
        icebreak_app_state::signs_in(network)
            && !state.preview
            && (!state.account_on(network).linked || state.manage_accounts.is_some())
    }

    fn switch_account(&mut self, network: Network, id: String) -> Vec<Effect> {
        if let Some(dialog) = &mut self.state.manage_accounts {
            dialog.menu = None;
        }
        let account = self.state.account_on(network);
        if id == account.active || !account.saved.iter().any(|saved| saved.id == id) {
            return vec![];
        }
        vec![Effect::Backend(Command::Account(
            AccountCommand::SwitchAccount(network, id),
        ))]
    }

    fn remove_account(&mut self, network: Network, id: Option<String>) -> Vec<Effect> {
        if let Some(dialog) = &mut self.state.manage_accounts {
            dialog.menu = None;
        }
        let account = self.state.account_on(network);
        let command = match id {
            Some(id) if account.saved.iter().any(|saved| saved.id == id) => {
                AccountCommand::RemoveAccount(network, id)
            }
            Some(_) => return vec![],
            // Only the active account, as logging out in Discord does.
            None if account.linked && self.state.primary().signed_in.is_some() => {
                if account.active.is_empty() {
                    AccountCommand::Unlink
                } else {
                    AccountCommand::RemoveAccount(network, account.active.clone())
                }
            }
            None => return vec![],
        };
        vec![Effect::Backend(Command::Account(command))]
    }
}
