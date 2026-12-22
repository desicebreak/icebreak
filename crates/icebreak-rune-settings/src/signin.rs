//! The sign-in screen, drawn from the data each network gives of how it
//! adds an account (`SignInFlow`): its fields, its QR code, its pasted
//! token, and the local preview beside them (docs/client/people.md,
//! "Signing in"). Manage Accounts and a network's settings page draw the
//! same panel to add an account beside those signed in. The words are in
//! the catalogs under their English text.

mod challenge;
mod fields;
mod waiting;

use icebreak_app_state::{Action, SignInPhase, state::network_taps};
use icebreak_model::network::Network;
use icebreak_protocol::backend::{SignInAnswers, SignInFlow, SignInStep};
use icebreak_text::i18n::tr;
use rune::{Align, El, ScrollSpec, col, el, row, text, text_input};

use icebreak_rune_kit::mobile::TAP;
use icebreak_rune_kit::widgets::{Kind, button, button_with, line};
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

pub(super) use fields::{form_fields, show_code, submit_token, token_field};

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
    // Centred, and scrolled to where the window is shorter than the card.
    col()
        .w_full()
        .h_full()
        .items_center()
        .fill(look.rail)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(el().grow(1.0))
        .child(card)
        .child(el().grow(1.0))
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

/// `network`'s way in. Manage Accounts' dialog is only so tall, so there it
/// scrolls.
pub fn panel(w: &Window, network: Network) -> El {
    let panel = phase_panel(w, network);
    if w.client.state().manage_accounts.is_none() {
        return panel;
    }
    col()
        .key("signin/scroll")
        .w_full()
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(panel)
}

/// The way in, phase by phase.
fn phase_panel(w: &Window, network: Network) -> El {
    let look = &w.look;
    let state = w.client.state();
    let Some(flow) = flow(network) else {
        return el();
    };
    match state.account_on(network).sign_in.as_ref() {
        Some(SignInPhase::Challenge(asked)) => challenge::panel(w, network, asked),
        Some(SignInPhase::CheckingCode) => col()
            .w_full()
            .gap(8.0)
            .child(words(look, tr("Checking the code...")))
            .child(cancel(w)),
        Some(SignInPhase::NoKeyring) => waiting::no_keyring(w, network),
        None | Some(SignInPhase::Failed(_)) => start_panel(w, network, flow),
        // A form stays up while it's checked, its button busy.
        Some(SignInPhase::Checking) if has_form(flow) && w.areas.servers.sign_in.form_sent => col()
            .w_full()
            .gap(12.0)
            .child(start_panel(w, network, flow))
            .child(cancel(w)),
        Some(SignInPhase::Checking) => words(look, tr("Checking the token...")),
        Some(SignInPhase::Captcha(page)) => waiting::captcha(w, network, page),
        Some(SignInPhase::Starting | SignInPhase::Code(_)) => waiting::code(w, flow, None),
        Some(SignInPhase::Scanned(name)) => waiting::code(w, flow, Some(name)),
    }
}

fn has_form(flow: &SignInFlow) -> bool {
    flow.steps
        .iter()
        .any(|step| matches!(step, SignInStep::Form { .. }))
}

/// A button as tall as a finger needs, across a phone's column.
fn finger(w: &Window, button: El) -> El {
    if w.compact() {
        button.w_full().h(TAP)
    } else {
        button
    }
}

/// Stops the sign-in under way.
fn cancel(w: &Window) -> El {
    finger(
        w,
        button(
            &w.look,
            "signin/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(|w: &mut Window| w.dispatch(Action::CancelSignIn)),
        ),
    )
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
    let has_form = has_form(flow);
    let mut buttons = row().gap(8.0);
    let mut has_buttons = false;
    let mut lead_in = None;
    let mut after = Vec::new();
    for step in flow.steps {
        match step {
            SignInStep::Form {
                fields,
                submit,
                note,
                link,
            } => {
                panel = panel.child(form_fields(w, network, fields, submit, link.as_ref()));
                if let Some(note) = note {
                    panel = panel.child(small(look, tr(note)));
                }
            }
            SignInStep::Qr {
                lead,
                start,
                again,
                note,
                ..
            } => {
                lead_in = *lead;
                let retry = account.sign_in.is_some() && !token_open && !has_form;
                // A form's button leads where there is one.
                let kind = if token_open || has_form {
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
                    move |w| show_code(w, network),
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
        if has_form {
            panel = panel.child(line(look));
            if let Some(lead) = lead_in {
                panel = panel.child(words(look, tr(lead)));
            }
        }
        panel = panel.child(buttons);
    }
    for part in after {
        panel = panel.child(part);
    }
    panel
}

/// What a start panel shows above its ways in: why a login was kept,
/// the network's warning, that the login goes to a file, and why the last
/// try failed.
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
    if w.areas.servers.sign_in.in_file {
        above.push(words(
            look,
            tr("Icebreak will keep your login in a file that only your user can read. Enter your password again."),
        ));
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

pub(super) fn answer_of((key, answer): (&'static str, &str)) -> (&'static str, String) {
    (key, answer.to_owned())
}

pub(super) fn answer(w: &mut Window, network: Network, answers: Vec<(&'static str, String)>) {
    w.dispatch(Action::SignInAnswer(SignInAnswers { network, answers }));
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
