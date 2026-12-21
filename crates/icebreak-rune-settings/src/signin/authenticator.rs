//! A second factor belongs to the existing sign-in, never a new password request.
use super::*;
use icebreak_protocol::backend::AUTHENTICATOR;

pub(super) fn panel(w: &Window, network: Network, error: Option<&str>) -> El {
    let look = &w.look;
    let Some(edit) = w.areas.servers.sign_in.get(network, AUTHENTICATOR) else {
        return el();
    };
    let mut panel = col().w_full().gap(10.0).child(words(
        look,
        tr("Enter the code from your authenticator app or a backup code."),
    ));
    if let Some(error) = error {
        panel = panel.child(text(error.to_owned()).color(look.danger).wrap().w_full());
    }
    panel
        .child(
            text_input(edit, type_::BODY)
                .key("signin/authenticator")
                .label(tr("Verification code"))
                .placeholder(tr("Verification code"), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(44.0)
                .px(12.0)
                .radius(8.0)
                .fill(look.field)
                .on_edit(move |w: &mut Window| w.areas.servers.sign_in.edit(network, AUTHENTICATOR))
                .on_submit(move |w: &mut Window, _| submit(w, network)),
        )
        .child(button_with(
            look,
            "signin/verify",
            tr("Verify"),
            Kind::Primary,
            !edit.text.trim().is_empty(),
            move |w| submit(w, network),
        ))
        .child(button(
            look,
            "signin/cancel-code",
            tr("Cancel"),
            Kind::Plain,
            Some(|w: &mut Window| w.dispatch(Action::CancelSignIn)),
        ))
}

fn submit(w: &mut Window, network: Network) {
    let code = w
        .areas
        .servers
        .sign_in
        .text(network, AUTHENTICATOR)
        .trim()
        .to_owned();
    if !code.is_empty() {
        w.areas.servers.sign_in.challenge(network, false);
        answer(w, network, vec![(AUTHENTICATOR, code)]);
    }
}
