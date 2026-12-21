//! The sign-in screen, drawn from the data each network gives of how it
//! adds an account (`SignInFlow`): its fields, its QR code, its pasted
//! token, and the local preview beside them (docs/client/people.md,
//! "Signing in"). Manage Accounts and a network's settings page draw the
//! same panel to add an account beside those signed in. The words are in
//! the catalogs under their English text.

mod authenticator;

use icebreak_app_state::{Action, SettingsAction, SignInPhase, state::network_taps};
use icebreak_model::network::Network;
use icebreak_protocol::backend::{IN_FILE, QR, SignInAnswers, SignInField, SignInFlow, SignInStep};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button, button_with, line};
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

/// How `network` adds an account, where this build has it.
pub fn flow(network: Network) -> Option<&'static SignInFlow> {
    (network_taps().sign_in)(network)
}

pub fn view(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let form = form(w);
    if w.compact() {
        return super::signin_compact::view(w, form);
    }
    let preview = col()
        .w(220.0)
        .gap(12.0)
        .items_center()
        .child(
            text(tr("Just looking?"))
                .font(type_::TITLE)
                .color(look.text),
        )
        .child(
            text(tr(
                "Try the layout with sample conversations. Nothing leaves this computer.",
            ))
            .font(type_::BODY)
            .color(look.secondary)
            .wrap()
            .w_full()
            .align(Align::Center),
        )
        .child(button(
            look,
            "signin/preview",
            tr("Explore local preview"),
            Kind::Plain,
            (!state.busy).then_some(|w: &mut Window| w.dispatch(Action::Preview)),
        ));
    let card = row()
        .key("signin/card")
        .w(760.0)
        .max_w_full()
        .padding(32.0)
        .gap(32.0)
        .radius(16.0)
        .fill(look.sidebar)
        .child(form)
        .child(el().w(1.0).self_stretch().fill(look.line))
        .child(preview);
    col().w_full().h_full().center().fill(look.rail).child(card)
}

/// The screen's side that signs in: the network to sign in to, where
/// there's a choice, and its way in.
fn form(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let network = state.signing_in();
    let mut form = col().grow(1.0).shrink().gap(12.0).child(
        text(tr("Sign in to Icebreak"))
            .font(type_::HERO)
            .color(look.text)
            .wrap()
            .w_full(),
    );
    if !state.busy
        && let Some(chooser) = chooser(w, network)
    {
        form = form.child(chooser);
    }
    let Some(flow) = flow(network) else {
        return form;
    };
    form = form.child(words(look, tr(flow.intro)));
    let phase = state.account_on(network).sign_in.as_ref();
    // Restoring a saved session shows only that it connects.
    if !state.busy || phase.is_some() {
        form = form.child(panel(w, network));
    }
    if let Some(notice) = &state.notice
        && (state.busy || phase.is_none())
    {
        let ink = if state.busy {
            look.secondary
        } else {
            look.danger
        };
        form = form.child(
            text(notice.clone())
                .font(type_::BODY)
                .color(ink)
                .wrap()
                .w_full(),
        );
    }
    if w.areas.servers.sign_in.restore_available && !state.busy {
        form = form.child(button(
            look,
            "signin/restore",
            tr("Retry saved session"),
            Kind::Plain,
            Some(|w: &mut Window| w.dispatch(Action::Restore)),
        ));
    }
    form
}

/// One button per network this build signs in to, where it has more than
/// one; the one shown is marked.
fn chooser(w: &Window, shown: Network) -> Option<El> {
    let networks = icebreak_app_state::networks();
    if networks.len() < 2 {
        return None;
    }
    let mut chooser = row().key("signin/networks").gap(8.0);
    for info in networks {
        let network = Network::of_info(info);
        let kind = if network == shown {
            Kind::Primary
        } else {
            Kind::Plain
        };
        chooser = chooser.child(button_with(
            &w.look,
            &format!("signin/network/{}", info.id),
            info.name,
            kind,
            true,
            move |w| w.dispatch(Action::AddAccount(network)),
        ));
    }
    Some(chooser)
}

/// `network`'s way in, phase by phase.
pub fn panel(w: &Window, network: Network) -> El {
    let look = &w.look;
    let state = w.client.state();
    let Some(flow) = flow(network) else {
        return el();
    };
    match state.account_on(network).sign_in.as_ref() {
        Some(SignInPhase::Authenticator(error)) => authenticator::panel(w, network, error.as_deref()),
        Some(SignInPhase::CheckingAuthenticator) => words(look, tr("Checking the code...")),
        Some(SignInPhase::NoKeyring) => col()
            .gap(8.0)
            .child(heading(look, tr("No keyring is running")))
            .child(words(
                look,
                tr("Icebreak keeps your login in the system keyring, and none is running. It can keep it in a file that only your user can read instead."),
            ))
            .child(
                row()
                    .gap(8.0)
                    .child(button_with(
                        look,
                        "signin/file",
                        tr("Keep it in a file"),
                        Kind::Primary,
                        true,
                        move |w| keep_in_file(w, network),
                    ))
                    .child(button(
                        look,
                        "signin/keyring",
                        tr("Set up a keyring"),
                        Kind::Plain,
                        Some(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::OpenKeyringGuide))),
                    )),
            ),
        None | Some(SignInPhase::Failed(_)) => start_panel(w, network, flow),
        Some(SignInPhase::Checking) if has_form(flow) => start_panel(w, network, flow),
        Some(SignInPhase::Checking) => words(look, tr("Checking the token...")),
        Some(SignInPhase::Captcha(page)) => {
            let page = page.clone();
            col()
                .gap(8.0)
                .child(heading(look, tr("Solve the captcha in your browser")))
                .child(words(
                    look,
                    &i18n::fill(
                        tr("{} wants to check you're a person before it signs you in. Icebreak opened the check in your browser; signing in finishes once it's solved."),
                        &[&network.info().name],
                    ),
                ))
                .child(button_with(
                    look,
                    "signin/captcha",
                    tr("Open it again"),
                    Kind::Plain,
                    true,
                    move |w| w.client.queue_open_url(page.clone()),
                ))
        }
        Some(SignInPhase::Starting | SignInPhase::Code(_)) => code_panel(w, flow, None),
        Some(SignInPhase::Scanned(name)) => code_panel(w, flow, Some(name)),
    }
}

fn has_form(flow: &SignInFlow) -> bool {
    flow.steps
        .iter()
        .any(|step| matches!(step, SignInStep::Form { .. }))
}

/// Before signing in, or after it failed: what the network warns of, and
/// its ways in.
fn start_panel(w: &Window, network: Network, flow: &'static SignInFlow) -> El {
    if w.compact() {
        return super::signin_compact::start_panel(w, network, flow);
    }
    let look = &w.look;
    let state = w.client.state();
    let account = state.account_on(network);
    let mut panel = col().gap(12.0).w_full();
    for above in above(w, network, flow) {
        panel = panel.child(above);
    }
    let token_open = w.areas.servers.sign_in.token_open;
    let mut buttons = row().gap(8.0);
    let mut has_buttons = false;
    let mut after = Vec::new();
    for step in flow.steps {
        match step {
            SignInStep::Form {
                fields,
                submit,
                note,
            } => {
                panel = panel.child(form_fields(w, network, fields, submit));
                after.extend(note.map(|note| small(look, tr(note))));
            }
            SignInStep::Qr {
                start, again, note, ..
            } => {
                let retry = account.sign_in.is_some() && !token_open;
                let kind = if token_open {
                    Kind::Plain
                } else {
                    Kind::Primary
                };
                has_buttons = true;
                buttons = buttons.child(button_with(
                    look,
                    "signin/code",
                    tr(if retry { again } else { start }),
                    kind,
                    true,
                    move |w| answer(w, network, vec![answer_of(QR)]),
                ));
                after.extend(note.map(|note| words(look, tr(note))));
            }
            SignInStep::PasteToken { open, .. } if !token_open => {
                has_buttons = true;
                buttons = buttons.child(button(
                    look,
                    "signin/use-token",
                    tr(open),
                    Kind::Plain,
                    Some(|w: &mut Window| w.areas.servers.sign_in.token_open = true),
                ));
            }
            SignInStep::PasteToken {
                key,
                label,
                submit,
                help,
                ..
            } => {
                after.push(line(look));
                after.push(text(tr("TOKEN")).font(type_::HEADING).color(look.muted));
                after.push(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(token_field(w, network, key, label).grow(1.0).h(36.0))
                        .child(submit_token(w, network, key, submit)),
                );
                after.push(words(look, tr(help)));
            }
        }
    }
    if has_buttons {
        panel = panel.child(buttons);
    }
    for part in after {
        panel = panel.child(part);
    }
    panel
}

/// What a start panel shows above its ways in: why a login was kept,
/// the network's warning, and why the last try failed.
pub(super) fn above(w: &Window, network: Network, flow: &SignInFlow) -> Vec<El> {
    let look = &w.look;
    let account = w.client.state().account_on(network);
    let mut above = Vec::new();
    if account.session_kept
        && let Some(kept) = flow.kept
    {
        above.push(words(look, tr(kept)));
    }
    if let Some(warning) = flow.warning {
        above.push(
            col()
                .w_full()
                .padding(12.0)
                .radius(8.0)
                .fill(look.danger.alpha(0.1))
                .child(words(look, tr(warning))),
        );
    }
    if let Some(SignInPhase::Failed(note)) = &account.sign_in {
        above.push(
            text(note.clone())
                .font(type_::BODY)
                .color(look.danger)
                .wrap()
                .w_full(),
        );
    }
    above
}

/// A form's fields, each under its label, and its button.
pub(super) fn form_fields(
    w: &Window,
    network: Network,
    fields: &'static [SignInField],
    submit: &'static str,
) -> El {
    let look = &w.look;
    let state = w.client.state();
    let mut form = col().gap(8.0).w_full();
    for (at, field) in fields.iter().enumerate() {
        let Some(edit) = w.areas.servers.sign_in.get(network, field.key) else {
            continue;
        };
        let key = field.key;
        let mut input = text_input(edit, type_::BODY)
            .key(format!("signin/{key}"))
            .label(tr(field.label))
            .placeholder(tr(field.placeholder), look.faint)
            .align_y(Align::Center)
            .color(look.text)
            .w_full()
            .h(40.0)
            .px(12.0)
            .radius(8.0)
            .fill(look.field)
            .on_edit(move |w: &mut Window| w.areas.servers.sign_in.edit(network, key));
        if at + 1 == fields.len() {
            input = input.on_submit(move |w: &mut Window, _| submit_form(w, network));
        }
        form = form
            .child(
                text(tr(field.label))
                    .font(type_::HEADING)
                    .color(look.secondary),
            )
            .child(input);
    }
    form.child(button_with(
        look,
        "signin/login",
        if state.busy {
            tr("Connecting...")
        } else {
            tr(submit)
        },
        Kind::Primary,
        !state.busy,
        move |w| submit_form(w, network),
    ))
}

/// The field a token is pasted into.
pub(super) fn token_field(
    w: &Window,
    network: Network,
    key: &'static str,
    label: &'static str,
) -> El {
    let look = &w.look;
    let Some(edit) = w.areas.servers.sign_in.get(network, key) else {
        return el();
    };
    text_input(edit, type_::BODY)
        .key("signin/token")
        .label(tr(label))
        .placeholder(tr(label), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .px(12.0)
        .radius(8.0)
        .fill(look.field)
        .on_edit(move |w: &mut Window| w.areas.servers.sign_in.edit(network, key))
        .on_submit(move |w: &mut Window, _| send_token(w, network, key))
}

/// The token's button, which sends it once something is pasted.
pub(super) fn submit_token(
    w: &Window,
    network: Network,
    key: &'static str,
    submit: &'static str,
) -> El {
    button_with(
        &w.look,
        "signin/link",
        tr(submit),
        Kind::Primary,
        !w.areas.servers.sign_in.text(network, key).is_empty(),
        move |w| send_token(w, network, key),
    )
}

/// The code to scan, or word that it was scanned.
fn code_panel(w: &Window, flow: &SignInFlow, scanned: Option<&str>) -> El {
    let look = &w.look;
    let Some(SignInStep::Qr {
        title,
        hint,
        confirm,
        ..
    }) = flow
        .steps
        .iter()
        .find(|step| matches!(step, SignInStep::Qr { .. }))
    else {
        return el();
    };
    let square = match scanned {
        Some(_) => el()
            .size(184.0, 184.0)
            .radius(12.0)
            .fill(look.raised)
            .center()
            .child(text(tr("Scanned")).font(type_::TITLE).color(look.text)),
        None if w.qr.shown() => w.qr.view(184.0),
        None => el()
            .size(184.0, 184.0)
            .radius(12.0)
            .fill(look.raised)
            .center()
            .child(
                text(tr("Getting a code..."))
                    .font(type_::BODY)
                    .color(look.muted),
            ),
    };
    let (title, hint) = match scanned {
        Some(name) => (
            tr("Confirm on your phone"),
            i18n::fill(tr(confirm), &[&name]),
        ),
        None => (tr(title), tr(hint).to_owned()),
    };
    let caption = col()
        .grow(1.0)
        .shrink()
        .gap(8.0)
        .child(heading(look, title))
        .child(words(look, &hint));
    // The code is for another device's camera: above its words on a phone.
    if w.compact() {
        col().gap(16.0).items_center().child(square).child(caption)
    } else {
        row().gap(16.0).items_center().child(square).child(caption)
    }
}

pub(super) fn answer_of((key, answer): (&'static str, &str)) -> (&'static str, String) {
    (key, answer.to_owned())
}

pub(super) fn answer(w: &mut Window, network: Network, answers: Vec<(&'static str, String)>) {
    w.dispatch(Action::SignInAnswer(SignInAnswers { network, answers }));
}

/// The answers a form asks for, as typed.
fn form_answers(w: &Window, network: Network) -> Vec<(&'static str, String)> {
    let typed = &w.areas.servers.sign_in;
    let Some(flow) = flow(network) else {
        return Vec::new();
    };
    flow.steps
        .iter()
        .flat_map(|step| match step {
            SignInStep::Form { fields, .. } => *fields,
            _ => &[],
        })
        .map(|field| (field.key, typed.text(network, field.key).to_owned()))
        .collect()
}

/// Signs in with what the form holds; the password goes once it's on its
/// way.
fn submit_form(w: &mut Window, network: Network) {
    let answers = form_answers(w, network);
    let busy = w.client.state().busy;
    answer(w, network, answers);
    if !busy
        && (w.client.state().busy
            || matches!(
                w.client.state().account_on(network).sign_in,
                Some(SignInPhase::Checking)
            ))
    {
        w.areas.servers.sign_in.drop_secrets();
    }
}

pub(super) fn send_token(w: &mut Window, network: Network, key: &'static str) {
    let token = w.areas.servers.sign_in.text(network, key).trim().to_owned();
    if !token.is_empty() {
        answer(w, network, vec![(key, token)]);
    }
}

/// The sign-in goes on as it was started, its login kept in a file: with
/// the form's answers, or the token if one was pasted, else the code.
fn keep_in_file(w: &mut Window, network: Network) {
    let Some(flow) = flow(network) else {
        return;
    };
    let typed = &w.areas.servers.sign_in;
    let token = flow.steps.iter().find_map(|step| match step {
        SignInStep::PasteToken { key, .. } if typed.token_open || w.compact() => {
            let token = typed.text(network, key).trim();
            (!token.is_empty()).then(|| (*key, token.to_owned()))
        }
        _ => None,
    });
    let mut answers = if has_form(flow) {
        form_answers(w, network)
    } else {
        vec![token.unwrap_or_else(|| answer_of(QR))]
    };
    answers.push(answer_of(IN_FILE));
    answer(w, network, answers);
}

fn heading(look: &Look, words: &str) -> El {
    text(words.to_owned()).font(type_::TITLE).color(look.text)
}

pub(super) fn words(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::BODY)
        .color(look.secondary)
        .wrap()
        .w_full()
}

fn small(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::SMALL)
        .color(look.muted)
        .wrap()
        .w_full()
}
