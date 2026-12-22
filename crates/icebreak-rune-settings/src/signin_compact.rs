//! The sign-in screen in the compact layout (docs/client/people.md, "Signing
//! in"): one column across the window under the safe area, scrolling, with
//! each button a finger's size. The QR code is for scanning from another
//! device, so on a phone, which can't scan its own screen, a form leads, then
//! a token; the network's warning and the words around them are the
//! desktop's.

use icebreak_app_state::Action;
use icebreak_model::network::Network;
use icebreak_protocol::backend::{SignInFlow, SignInStep};
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, text};

use super::signin;

use icebreak_rune_kit::{look::type_, window::Window};
use icebreak_rune_kit::{
    mobile::TAP,
    widgets::{Kind, button, button_with, line},
};

/// The whole screen: the sign-in form, then the local preview.
pub fn view(w: &Window, form: El) -> El {
    let look = &w.look;
    let state = w.client.state();
    let [top, right, bottom, left] = w.mobile.layout().inset;
    let preview = col()
        .w_full()
        .gap(12.0)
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
            .w_full(),
        )
        .child(tall(
            w,
            "signin/preview",
            tr("Explore local preview"),
            Kind::Plain,
            (!state.busy).then_some(|w: &mut Window| w.dispatch(Action::Preview)),
        ));
    let body = col()
        .key("signin/card")
        .w_full()
        .gap(24.0)
        .pt(24.0)
        .pr(right + 20.0)
        .pb(24.0)
        .pl(left + 20.0)
        .child(form)
        .child(line(look))
        .child(preview);
    // The safe area and the keyboard are outside what scrolls: nothing slides
    // under the status bar, and a focused field is brought above the keyboard,
    // whole.
    col()
        .w_full()
        .h_full()
        .pt(top)
        .pb(bottom)
        .fill(look.rail)
        .child(
            col()
                .key("signin/scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .scroll_margin(w.field_margin())
                .child(body),
        )
}

/// A button across the column, as tall as a finger needs.
pub fn tall(w: &Window, key: &str, label: &str, kind: Kind, press: Option<fn(&mut Window)>) -> El {
    button(&w.look, key, label, kind, press)
        .w_full()
        .h(TAP + 4.0)
}

/// Before signing in, or after it failed: what the network warns of, its
/// form, a token's field and its button, then the code for another device.
pub fn start_panel(w: &Window, network: Network, flow: &'static SignInFlow) -> El {
    let look = &w.look;
    let state = w.client.state();
    let mut panel = col().gap(12.0).w_full();
    for above in signin::above(w, network, flow) {
        panel = panel.child(above);
    }
    // A phone can't scan its own screen: what it can do on its own leads.
    let mut formed = false;
    for step in flow.steps {
        if let SignInStep::Form {
            fields,
            submit,
            note,
            link,
        } = step
        {
            formed = true;
            panel = panel.child(signin::form_fields(
                w,
                network,
                fields,
                submit,
                link.as_ref(),
            ));
            if let Some(note) = note {
                panel = panel.child(signin::words(look, tr(note)));
            }
        }
    }
    for step in flow.steps {
        if let SignInStep::PasteToken {
            key,
            label,
            submit,
            help,
            ..
        } = step
        {
            if formed {
                panel = panel.child(line(look));
            }
            panel = panel
                .child(text(tr("TOKEN")).font(type_::HEADING).color(look.muted))
                .child(
                    signin::token_field(w, network, key, label)
                        .w_full()
                        .h(TAP + 4.0),
                )
                .child(
                    signin::submit_token(w, network, key, submit)
                        .w_full()
                        .h(TAP + 4.0),
                )
                .child(signin::words(look, tr(help)));
        }
    }
    let again = state.account_on(network).sign_in.is_some() && !formed;
    for step in flow.steps {
        if let SignInStep::Qr {
            start,
            again: retry,
            note,
            ..
        } = step
        {
            if let Some(note) = note {
                panel = panel.child(signin::words(look, tr(note)));
            }
            panel = panel.child(
                button_with(
                    look,
                    "signin/code",
                    tr(if again { retry } else { start }),
                    Kind::Plain,
                    true,
                    move |w| signin::show_code(w, network),
                )
                .w_full()
                .h(TAP + 4.0),
            );
        }
    }
    panel
}
