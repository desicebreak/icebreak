//! The sign-in screen in the compact layout (docs/client/people.md, "Signing
//! in"): one column across the window under the safe area, scrolling, with
//! each button a finger's size. The QR code is for scanning from another
//! device, so on a phone, which can't scan its own screen, the token leads;
//! Discord's warning and the words around the token are the desktop's.

use icebreak_app_state::{Action, DiscordLink, SettingsAction};
use icebreak_text::i18n::tr;
use rune::{Align, El, ScrollSpec, col, text, text_input};

use icebreak_rune_kit::{look::type_, window::Window};
use icebreak_rune_kit::{
    mobile::TAP,
    widgets::{Kind, button, line},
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
        .pt(top + 24.0)
        .pr(right + 20.0)
        .pb(bottom + 24.0)
        .pl(left + 20.0)
        .child(form)
        .child(line(look))
        .child(preview);
    col()
        .w_full()
        .h_full()
        .fill(look.rail)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(body)
}

/// A button across the column, as tall as a finger needs.
pub fn tall(w: &Window, key: &str, label: &str, kind: Kind, press: Option<fn(&mut Window)>) -> El {
    button(&w.look, key, label, kind, press)
        .w_full()
        .h(TAP + 4.0)
}

/// Before linking, or after it failed: the warning, the token's field and
/// its Link button, then the code for another device.
pub fn start_panel(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let mut panel = col().gap(12.0).w_full();
    if state.discord().session_kept {
        panel = panel.child(super::signin::words(
            look,
            "Icebreak forgot your login on this computer. If you pasted a token, the app or browser you copied it from is still signed in.",
        ));
    }
    panel = panel.child(
        col()
            .w_full()
            .padding(12.0)
            .radius(8.0)
            .fill(look.danger.alpha(0.1))
            .child(super::signin::words(
                look,
                tr("Discord doesn't allow apps like Icebreak on personal accounts. Linking puts your account at some risk of being suspended."),
            )),
    );
    if let Some(DiscordLink::Failed(note)) = &state.discord().link {
        panel = panel.child(
            text(note.clone())
                .font(type_::BODY)
                .color(look.danger)
                .wrap()
                .w_full(),
        );
    }
    let token = text_input(&w.token, type_::BODY)
        .key("signin/token")
        .label(tr("Discord token"))
        .placeholder(tr("Discord token"), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(TAP + 4.0)
        .px(12.0)
        .radius(8.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.token)
        .on_submit(|w: &mut Window, _| super::signin::link_token(w));
    let again = state.discord().link.is_some();
    panel
        .child(text(tr("TOKEN")).font(type_::HEADING).color(look.muted))
        .child(token)
        .child(tall(
            w,
            "signin/link",
            tr("Link"),
            Kind::Primary,
            (!w.token.text.is_empty()).then_some(super::signin::link_token),
        ))
        .child(super::signin::words(
            look,
            tr("Anyone with your token can use your account. Paste it only here, and never share it."),
        ))
        .child(super::signin::words(
            look,
            "Pasting a token from another app can make Discord sign that app out. The QR code is the safe way to link.",
        ))
        .child(tall(
            w,
            "signin/code",
            if again {
                tr("Try again")
            } else {
                tr("Show the code")
            },
            Kind::Plain,
            Some(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::LinkDiscord))),
        ))
}
