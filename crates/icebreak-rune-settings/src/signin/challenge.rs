//! The code a sign-in waits on, two steps verification's or the one that
//! allows a new location. It belongs to the sign-in under way, which holds
//! the ticket: the password isn't asked or sent again.

use icebreak_protocol::backend::{CODE, FACTOR, Factor, SignInChallenge};
use icebreak_rune_kit::widgets::{Kind, button_with};
use icebreak_text::i18n::{self, tr};
use rune::{Autofill, El};

use super::*;

pub(super) fn panel(w: &Window, network: Network, challenge: &SignInChallenge) -> El {
    let look = &w.look;
    let Some(edit) = w.areas.servers.sign_in.get(network, CODE) else {
        return el();
    };
    let asked = match &challenge.factor {
        Factor::Authenticator => {
            tr("Enter the code from your authenticator app or a backup code.").to_owned()
        }
        Factor::Backup => {
            tr("Enter one of your 8-digit backup codes. Each works only once.").to_owned()
        }
        Factor::Sms(Some(phone)) => {
            i18n::fill(tr("Enter the 6-digit code Discord sent to {}."), &[phone])
        }
        Factor::Sms(None) => tr("Enter the code from your phone.").to_owned(),
        Factor::Location(phone) => i18n::fill(
            tr("You're signing in from a new place. Enter the code Discord texted to {}."),
            &[phone],
        ),
    };
    let mut panel = col().w_full().gap(10.0).child(words(look, &asked));
    if challenge.passkey {
        panel = panel.child(words(
            look,
            tr("Icebreak can't use security keys or passkeys. Confirm another way, or sign in with the QR code."),
        ));
    }
    if let Some(error) = &challenge.error {
        panel = panel.child(
            text(error.clone())
                .font(type_::BODY)
                .color(look.danger)
                .wrap()
                .w_full(),
        );
    }
    panel = panel
        .child(
            text_input(edit, type_::BODY)
                .key("signin/otp")
                .label(tr("Verification code"))
                .placeholder(tr("Verification code"), look.faint)
                .autofill(Autofill::OneTimeCode)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(TAP)
                .px(12.0)
                .radius(8.0)
                .fill(look.field)
                .on_edit(move |w: &mut Window| w.areas.servers.sign_in.edit(network, CODE))
                .on_submit(move |w: &mut Window, _| submit(w, network)),
        )
        .child(finger(
            w,
            button_with(
                look,
                "signin/verify",
                tr("Verify"),
                Kind::Primary,
                !edit.text.trim().is_empty(),
                move |w| submit(w, network),
            ),
        ));
    if matches!(challenge.factor, Factor::Sms(_) | Factor::Location(_)) {
        let again = challenge.factor.key();
        panel = panel.child(other(w, network, "signin/resend", tr("Resend Code"), again));
    }
    for way in &challenge.others {
        let label = match way {
            Factor::Authenticator => tr("Use your authenticator app"),
            Factor::Backup => tr("Use a backup code"),
            Factor::Sms(_) | Factor::Location(_) => tr("Use a code sent to your phone"),
        };
        let key = format!("signin/way/{}", way.key());
        panel = panel.child(other(w, network, &key, label, way.key()));
    }
    panel.child(cancel(w))
}

/// A button that switches to another way to confirm, or has its text sent
/// again.
fn other(w: &Window, network: Network, key: &str, label: &str, way: &'static str) -> El {
    finger(
        w,
        button_with(&w.look, key, label, Kind::Plain, true, move |w| {
            // What was typed for one way isn't the other's code.
            w.areas.servers.sign_in.challenge(network, false);
            answer(w, network, vec![(FACTOR, way.to_owned())]);
        }),
    )
}

fn submit(w: &mut Window, network: Network) {
    let code = w
        .areas
        .servers
        .sign_in
        .text(network, CODE)
        .trim()
        .to_owned();
    if !code.is_empty() {
        w.areas.servers.sign_in.challenge(network, false);
        answer(w, network, vec![(CODE, code)]);
    }
}
