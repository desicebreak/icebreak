//! Two-factor authentication (MFA) verification modal and global status banners
//! (Discord disconnected, dismissible notices, voice errors).

use icebreak_app_state::{Action, MfaPrompt, SettingsAction};
use icebreak_model::network::Network;
use icebreak_protocol::{
    backend::{QR, SignInAnswers},
    chat::MfaMethod,
};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, tr};
use rune::{Align, El, TextEdit, col, el, row, text, text_input};

use icebreak_rune_kit::{
    form::gated,
    widgets::{Kind, button, line, small_button},
};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

pub trait WindowMfa {
    fn sync_mfa(&mut self);
}

impl WindowMfa for Window {
    fn sync_mfa(&mut self) {
        let active = self
            .client
            .state()
            .mfa
            .first()
            .map(|p| (p.id, p.method, p.code.clone()));
        match active {
            None => {
                if self.mfa_ui.prompt_id.is_some() {
                    self.mfa_ui.prompt_id = None;
                    self.mfa_ui.method = None;
                    self.mfa_ui.code = TextEdit::new("");
                    self.mfa_ui.told_code.clear();
                }
            }
            Some((id, method, code)) => {
                if self.mfa_ui.prompt_id != Some(id) || self.mfa_ui.method != method {
                    self.mfa_ui.prompt_id = Some(id);
                    self.mfa_ui.method = method;
                    let edit = if method == Some(MfaMethod::Password) {
                        TextEdit::new(&code).secure()
                    } else {
                        TextEdit::new(&code)
                    };
                    self.mfa_ui.code = edit;
                    self.mfa_ui.told_code = code;
                } else if self.mfa_ui.code.text != self.mfa_ui.told_code {
                    let next = self.mfa_ui.code.text.clone();
                    self.mfa_ui.told_code.clone_from(&next);
                    self.client
                        .dispatch(Action::Settings(SettingsAction::WriteMfa(next)));
                } else if code != self.mfa_ui.told_code {
                    self.mfa_ui.code.replace_text(code.clone());
                    self.mfa_ui.told_code = code;
                }
            }
        }
    }
}

/// Global status banners rendered at the top of the conversation area when
/// Discord stopped reconnecting, a notice is active, or a voice error occurred.
pub fn global_banners(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let has_any =
        state.discord().stopped.is_some() || state.notice.is_some() || state.voice.error.is_some();
    if !has_any {
        return None;
    }
    let mut stack = col().w_full();
    if let Some(stopped) = &state.discord().stopped {
        let mut bar = row()
            .key("banner/discord-stopped")
            .w_full()
            .px(14.0)
            .py(8.0)
            .items_center()
            .gap(10.0)
            .fill(look.danger.alpha(0.2))
            .child(
                text(stopped.reason.clone())
                    .font(type_::SMALL)
                    .color(look.text)
                    .grow(1.0)
                    .wrap(),
            );
        if stopped.relink {
            bar = bar.child(small_button(
                look,
                "banner/relink",
                "Link Discord",
                Kind::Primary,
                |w| {
                    w.dispatch(Action::SignInAnswer(SignInAnswers {
                        network: Network::Discord,
                        answers: vec![(QR.0, QR.1.to_owned())],
                    }));
                },
            ));
        }
        stack = stack.child(bar).child(line(look));
    }
    if let Some(notice) = &state.notice {
        stack = stack
            .child(
                row()
                    .key("banner/notice")
                    .w_full()
                    .px(14.0)
                    .py(8.0)
                    .items_center()
                    .gap(10.0)
                    .fill(look.accent.alpha(0.18))
                    .child(
                        text(notice.clone())
                            .font(type_::SMALL)
                            .color(look.text)
                            .grow(1.0)
                            .wrap(),
                    )
                    .child(small_button(
                        look,
                        "banner/notice-dismiss",
                        tr("Dismiss"),
                        Kind::Plain,
                        |w| {
                            w.dispatch(Action::DismissNotice);
                        },
                    )),
            )
            .child(line(look));
    }
    if let Some(err) = &state.voice.error {
        stack = stack
            .child(
                row()
                    .key("banner/voice-error")
                    .w_full()
                    .px(14.0)
                    .py(8.0)
                    .items_center()
                    .gap(10.0)
                    .fill(look.danger.alpha(0.2))
                    .child(
                        text(err.clone())
                            .font(type_::SMALL)
                            .color(look.text)
                            .grow(1.0)
                            .wrap(),
                    )
                    .child(icons::icon_button(
                        look,
                        "banner/voice-dismiss",
                        &icons::X,
                        tr("Close"),
                        Kind::Plain,
                        |w| {
                            w.dispatch(Action::DismissVoiceError);
                        },
                    )),
            )
            .child(line(look));
    }
    Some(stack)
}

/// Modal prompt for Discord's Multi-Factor Authentication
/// (`AppState::mfa`): for a request Discord holds back until this account
/// confirms, with a code from an authenticator app or a text, the
/// password, or a backup code.
pub fn modal(w: &Window, prompt: &MfaPrompt) -> El {
    let look = &w.look;
    let choices: Vec<MfaMethod> = prompt.usable().collect();
    let listing = prompt.method.is_none() && !choices.is_empty();
    let warning = prompt.warning();
    let (words, placeholder) = match prompt.method {
        Some(MfaMethod::App) => (
            tr("Enter the 6-digit code from your authenticator app.").to_owned(),
            tr("6-digit code"),
        ),
        Some(MfaMethod::Sms) => (
            match &prompt.phone {
                Some(phone) => fill(tr("Enter the 6-digit code Discord sent to {}."), &[&phone]),
                None => tr("Discord is sending a code to your phone.").to_owned(),
            },
            tr("6-digit code"),
        ),
        Some(MfaMethod::Password) => (tr("Enter your password.").to_owned(), tr("Password")),
        Some(MfaMethod::Backup) => (
            tr("Enter one of your 8-digit backup codes. Each works only once.").to_owned(),
            tr("Backup code"),
        ),
        Some(MfaMethod::Passkey) | None => (
            tr(
                "Discord asks for a passkey or security key, which Icebreak can't use. Confirm in Discord's app, then try again.",
            )
            .to_owned(),
            "",
        ),
    };
    let note = |words: String| {
        text(words)
            .font(type_::SMALL)
            .color(look.muted)
            .w_full()
            .wrap()
    };
    let mut card = col()
        .key("mfa/modal")
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(12.0)
        .radius(12.0)
        .fill(look.sidebar)
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    text(tr("Multi-Factor Authentication"))
                        .font(type_::TITLE)
                        .color(look.text)
                        .grow(1.0),
                )
                .child(icons::icon_button(
                    look,
                    "mfa/close",
                    &icons::X,
                    tr("Close"),
                    Kind::Plain,
                    |w| {
                        w.dispatch(Action::Settings(SettingsAction::CancelMfa));
                    },
                )),
        );

    if listing {
        let mut list = col()
            .w_full()
            .gap(2.0)
            .child(note(tr("Choose how to confirm it's you.").to_owned()));
        for method in &choices {
            let method = *method;
            let label = match method {
                MfaMethod::App => tr("Use your authenticator app"),
                MfaMethod::Sms => tr("Use a code sent to your phone"),
                MfaMethod::Password => tr("Use your password"),
                MfaMethod::Backup => tr("Use a backup code"),
                MfaMethod::Passkey => tr("Use a passkey or security key"),
            };
            list = list.child(
                row()
                    .key(format!("mfa/method/{}", method_key(method)))
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .w_full()
                    .padding(10.0)
                    .radius(6.0)
                    .hover(look.hover)
                    .child(text(label).font(type_::ROW).color(look.text))
                    .on_press(move |w: &mut Window| {
                        w.dispatch(Action::Settings(SettingsAction::ChooseMfa(Some(method))));
                    }),
            );
        }
        card = card.child(list);
    }
    if warning {
        let left = w.areas.server_admin.mfa_left;
        card = card
            .child(
                text(tr("Slow down! Are you sure?"))
                    .font(type_::NAME)
                    .color(look.text),
            )
            .child(note(
                tr(
                    "Backup codes can only be used one time each and are for emergency access to your account!",
                )
                .to_owned(),
            ));
        if choices.len() > 1 {
            card = card.child(note(
                tr(
                    "If you have access to any of your other methods, select ‘Verify with something else’ to go back.",
                )
                .to_owned(),
            ));
        }
        card = card
            .child(note(if left > 0 {
                fill(
                    tr(
                        "If you do not have access to any other methods, the button below will activate in {} seconds.",
                    ),
                    &[&left],
                )
            } else {
                tr(
                    "If you do not have access to any other methods, use the other button below to proceed.",
                )
                .to_owned()
            }))
            .child(button(
                look,
                "mfa/confirm-warning",
                tr("I’m sure, use a backup code"),
                Kind::Primary,
                (left == 0).then_some(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::ConfirmMfa))),
            ));
    }
    let asks = !listing && !warning;
    if asks {
        card = card.child(note(words));
        if !placeholder.is_empty() {
            let mut code = text_input(&w.mfa_ui.code, type_::ROW)
                .key("mfa/code")
                .label(placeholder)
                .placeholder(placeholder, look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(36.0)
                .px(10.0)
                .radius(6.0)
                .fill(look.field);
            if !prompt.busy {
                code = code.on_edit(|w: &mut Window| &mut w.mfa_ui.code);
                if prompt.ready() {
                    code = code.on_submit(|w: &mut Window, _| {
                        w.dispatch(Action::Settings(SettingsAction::ConfirmMfa));
                    });
                }
            }
            card = card.child(code);
        }
    }
    if let Some(err) = &prompt.error {
        card = card.child(form_error(look, err));
    }
    let open = !prompt.busy;
    let mut footer = row().w_full().items_center().gap(8.0);
    if !listing && choices.len() > 1 {
        let key = if warning {
            "mfa/other"
        } else {
            "mfa/choose-other"
        };
        footer = footer.child(gated(
            open,
            look,
            key,
            tr("Verify with something else"),
            Kind::Plain,
            |w| w.dispatch(Action::Settings(SettingsAction::ChooseMfa(None))),
        ));
    }
    if !listing && prompt.method == Some(MfaMethod::Sms) && prompt.phone.is_some() {
        footer = footer.child(gated(
            open,
            look,
            "mfa/resend",
            tr("Resend Code"),
            Kind::Plain,
            |w| w.dispatch(Action::Settings(SettingsAction::ResendMfa)),
        ));
    }
    footer = footer.child(el().grow(1.0)).child(button(
        look,
        "mfa/cancel",
        tr("Cancel"),
        Kind::Plain,
        Some(|w| w.dispatch(Action::Settings(SettingsAction::CancelMfa))),
    ));
    if asks && !placeholder.is_empty() {
        footer = footer.child(button(
            look,
            "mfa/confirm",
            if prompt.busy {
                tr("Confirming...")
            } else {
                tr("Confirm")
            },
            Kind::Primary,
            prompt.ready().then_some(|w: &mut Window| {
                w.dispatch(Action::Settings(SettingsAction::ConfirmMfa));
            }),
        ));
    }
    card = card.child(footer);

    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(
            el().key("mfa/backdrop")
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .fill(rgb(0x000000).alpha(0.55))
                .on_press(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::CancelMfa))),
        )
        .child(el().w_full().h_full().center().child(card))
}

fn form_error(look: &icebreak_rune_kit::look::Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::SMALL)
        .color(look.danger)
        .w_full()
        .wrap()
}

fn method_key(method: MfaMethod) -> &'static str {
    match method {
        MfaMethod::App => "app",
        MfaMethod::Sms => "sms",
        MfaMethod::Password => "password",
        MfaMethod::Backup => "backup",
        MfaMethod::Passkey => "passkey",
    }
}
