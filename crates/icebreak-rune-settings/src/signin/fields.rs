//! What a sign-in flow has the person type: a form's fields and a pasted
//! token's, and how they're sent. The fields say what they are to password
//! managers and screen readers; a password's and a token's are masked.

use icebreak_protocol::backend::{FieldKind, IN_FILE, QR, SignInField, SignInLink, SignInStep};
use icebreak_rune_kit::widgets::{Kind, button_with};
use icebreak_text::i18n::tr;
use rune::{Autocapitalize, Autofill, El, EnterKeyHint};

use super::*;

/// A form's fields, each under its label, its button, and its link.
pub(crate) fn form_fields(
    w: &Window,
    network: Network,
    fields: &'static [SignInField],
    submit: &'static str,
    link: Option<&'static SignInLink>,
) -> El {
    let look = &w.look;
    let state = w.client.state();
    let busy = state.busy
        || matches!(
            state.account_on(network).sign_in,
            Some(SignInPhase::Checking)
        );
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
            .h(TAP)
            .px(12.0)
            .radius(8.0)
            .fill(look.field)
            .on_edit(move |w: &mut Window| w.areas.servers.sign_in.edit(network, key));
        input = match field.kind {
            FieldKind::Login => input
                .autofill(Autofill::Username)
                .autocapitalize(Autocapitalize::None)
                .autocorrect(false),
            FieldKind::Password => input.autofill(Autofill::CurrentPassword),
            // An address: a phone's keyboard leaves it as typed.
            FieldKind::Url => input
                .autocapitalize(Autocapitalize::None)
                .autocorrect(false),
            FieldKind::Text => input,
        };
        match fields.get(at + 1) {
            None => input = input.on_submit(move |w: &mut Window, _| submit_form(w, network)),
            // A phone's keyboard says Next, which goes to the next field.
            Some(next) if w.compact() => {
                let next = next.key;
                input = input.on_submit(move |_: &mut Window, tx| {
                    tx.focus(format!("signin/{next}"), false);
                });
            }
            Some(_) => {}
        }
        if w.compact() {
            input = keyboard_key(input, at + 1 == fields.len());
        }
        form = form
            .child(
                text(tr(field.label))
                    .font(type_::HEADING)
                    .color(look.secondary),
            )
            .child(input);
    }
    form = form.child(finger(
        w,
        button_with(
            look,
            "signin/login",
            if busy {
                tr("Connecting...")
            } else {
                tr(submit)
            },
            Kind::Primary,
            !busy,
            move |w| submit_form(w, network),
        ),
    ));
    if let Some(link) = link {
        let url = link.url;
        form = form.child(finger(
            w,
            button_with(
                look,
                "signin/forgot",
                tr(link.label),
                Kind::Plain,
                true,
                move |w| w.client.queue_open_url(url),
            ),
        ));
    }
    form
}

/// The field a token is pasted into.
pub(crate) fn token_field(
    w: &Window,
    network: Network,
    key: &'static str,
    label: &'static str,
) -> El {
    let look = &w.look;
    let Some(edit) = w.areas.servers.sign_in.get(network, key) else {
        return el();
    };
    let input = text_input(edit, type_::BODY)
        .key("signin/token")
        .label(tr(label))
        .placeholder(tr(label), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .px(12.0)
        .radius(8.0)
        .fill(look.field)
        .on_edit(move |w: &mut Window| w.areas.servers.sign_in.edit(network, key))
        .on_submit(move |w: &mut Window, _| send_token(w, network, key));
    if w.compact() {
        keyboard_key(input, true)
    } else {
        input
    }
}

/// On a phone a sign-in field is one line, so the keyboard's key moves on to
/// the next field or sends the form rather than adding a line.
fn keyboard_key(input: El, last: bool) -> El {
    input.single_line().enter_key_hint(if last {
        EnterKeyHint::Go
    } else {
        EnterKeyHint::Next
    })
}

/// The token's button, which sends it once something is pasted.
pub(crate) fn submit_token(
    w: &Window,
    network: Network,
    key: &'static str,
    submit: &'static str,
) -> El {
    let checking = matches!(
        w.client.state().account_on(network).sign_in,
        Some(SignInPhase::Checking)
    );
    button_with(
        &w.look,
        "signin/link",
        tr(submit),
        Kind::Primary,
        !checking && !w.areas.servers.sign_in.text(network, key).is_empty(),
        move |w| send_token(w, network, key),
    )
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
    let mut answers = form_answers(w, network);
    if w.areas.servers.sign_in.in_file {
        answers.push(answer_of(IN_FILE));
    }
    w.areas.servers.sign_in.form_sent = true;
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

fn send_token(w: &mut Window, network: Network, key: &'static str) {
    let token = w.areas.servers.sign_in.text(network, key).trim().to_owned();
    if !token.is_empty() {
        w.areas.servers.sign_in.form_sent = false;
        answer(w, network, vec![(key, token)]);
    }
}

/// Asks for a code to scan.
pub(crate) fn show_code(w: &mut Window, network: Network) {
    w.areas.servers.sign_in.form_sent = false;
    answer(w, network, vec![answer_of(QR)]);
}

/// The login is kept in a file from now on. A token or a code goes on as it
/// was started; a password is gone by now, so the form asks for it again.
pub(super) fn keep_in_file(w: &mut Window, network: Network) {
    if w.areas.servers.sign_in.form_sent {
        w.areas.servers.sign_in.in_file = true;
        w.dispatch(Action::CancelSignIn);
        return;
    }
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
    let answers = vec![token.unwrap_or_else(|| answer_of(QR)), answer_of(IN_FILE)];
    answer(w, network, answers);
}
