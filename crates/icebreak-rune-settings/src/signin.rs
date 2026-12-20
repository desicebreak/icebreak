//! The sign-in screen: linking a Discord account by its QR code or a
//! pasted token, and the local preview beside it (docs/client/people.md,
//! "Signing in"). The words are in the catalogs under their
//! English text.

use icebreak_app_state::{Action, DiscordLink, SettingsAction};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button, line};
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

/// Whether this build signs in with Matrix; one without links Discord.
pub fn matrix() -> bool {
    icebreak_app_state::signs_in(icebreak_model::network::Network::Matrix)
}

pub fn view(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let form = if matrix() {
        super::signin_matrix::form(w)
    } else {
        discord_form(w)
    };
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

/// Discord's linking: the QR code or a pasted token.
fn discord_form(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let mut form = col()
        .grow(1.0)
        .shrink()
        .gap(12.0)
        .child(
            text(tr("Sign in to Icebreak"))
                .font(type_::HERO)
                .color(look.text)
                .wrap()
                .w_full(),
        )
        .child(
            text(tr("Link your Discord account with your phone."))
                .font(type_::BODY)
                .color(look.secondary)
                .wrap()
                .w_full(),
        );
    if !state.busy {
        form = form.child(link_panel(w));
    }
    if let Some(notice) = &state.notice
        && (state.busy || state.discord().link.is_none())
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
    form
}

/// Discord's linking, phase by phase.
pub fn link_panel(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    match state.discord().link.as_ref() {
        Some(DiscordLink::NoKeyring) => col()
            .gap(8.0)
            .child(heading(look, tr("No keyring is running")))
            .child(words(
                look,
                tr("Icebreak keeps your login in the system keyring, and none is running. It can keep it in a file that only your user can read instead."),
            ))
            .child(
                row()
                    .gap(8.0)
                    .child(button(
                        look,
                        "signin/file",
                        tr("Keep it in a file"),
                        Kind::Primary,
                        Some(keep_in_file),
                    ))
                    .child(button(
                        look,
                        "signin/keyring",
                        tr("Set up a keyring"),
                        Kind::Plain,
                        Some(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::OpenKeyringGuide))),
                    )),
            ),
        None | Some(DiscordLink::Failed(_)) => start_panel(w),
        Some(DiscordLink::Checking) => words(look, tr("Checking the token...")),
        Some(DiscordLink::Captcha(_)) => col()
            .gap(8.0)
            .child(heading(look, tr("Solve the captcha in your browser")))
            .child(words(
                look,
                tr("Discord wants to check you're a person before it links your account. Icebreak opened the check in your browser; linking finishes once it's solved."),
            ))
            .child(button(
                look,
                "signin/captcha",
                tr("Open it again"),
                Kind::Plain,
                Some(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::OpenDiscordCaptcha))),
            )),
        Some(DiscordLink::Starting | DiscordLink::Code(_)) => code_panel(w, None),
        Some(DiscordLink::Scanned(name)) => code_panel(w, Some(name)),
    }
}

/// Before linking, or after it failed: the warning, the buttons, and the
/// token's field.
fn start_panel(w: &Window) -> El {
    if w.compact() {
        return super::signin_compact::start_panel(w);
    }
    let look = &w.look;
    let state = w.client.state();
    let mut panel = col().gap(12.0).w_full();
    if state.discord().session_kept {
        panel = panel.child(words(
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
            .child(words(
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
    let token_open = w.areas.servers.token_open;
    let again = state.discord().link.is_some() && !token_open;
    let mut buttons = row().gap(8.0).child(button(
        look,
        "signin/code",
        if again {
            tr("Try again")
        } else {
            tr("Show the code")
        },
        if token_open {
            Kind::Plain
        } else {
            Kind::Primary
        },
        Some(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::LinkDiscord))),
    ));
    if !token_open {
        buttons = buttons.child(button(
            look,
            "signin/use-token",
            tr("Use a token"),
            Kind::Plain,
            Some(|w: &mut Window| w.areas.servers.token_open = true),
        ));
    }
    panel = panel.child(buttons).child(words(
        look,
        "Pasting a token from another app can make Discord sign that app out. The QR code is the safe way to link.",
    ));
    if !token_open {
        return panel;
    }
    let token = text_input(&w.token, type_::BODY)
        .key("signin/token")
        .label(tr("Discord token"))
        .placeholder(tr("Discord token"), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .grow(1.0)
        .h(36.0)
        .px(12.0)
        .radius(8.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.token)
        .on_submit(|w: &mut Window, _| link_token(w));
    panel
        .child(line(look))
        .child(text(tr("TOKEN")).font(type_::HEADING).color(look.muted))
        .child(
            row().w_full().gap(8.0).items_center().child(token).child(button(
                look,
                "signin/link",
                tr("Link"),
                Kind::Primary,
                (!w.token.text.is_empty()).then_some(link_token),
            )),
        )
        .child(words(
            look,
            tr("Anyone with your token can use your account. Paste it only here, and never share it."),
        ))
}

/// The code to scan, or word that it was scanned.
fn code_panel(w: &Window, scanned: Option<&str>) -> El {
    let look = &w.look;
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
            i18n::fill(tr("Linking {}. Tap Log in on your phone to finish."), &[&name]),
        ),
        None => (
            tr("Scan it with the Discord app"),
            tr("On your phone, open Discord, go to Settings, tap Scan QR Code, and point the camera here. A new code replaces this one after a couple of minutes.").to_owned(),
        ),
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

pub(super) fn link_token(w: &mut Window) {
    let token = w.token.text.trim().to_owned();
    if token.is_empty() {
        return;
    }
    w.dispatch(Action::Settings(SettingsAction::LinkDiscordToken(token)));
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

/// Linking goes on as it was started: with the token, if one was pasted.
fn keep_in_file(w: &mut Window) {
    let token =
        (w.areas.servers.token_open && !w.token.text.is_empty()).then(|| w.token.text.clone());
    w.dispatch(Action::Settings(SettingsAction::KeepDiscordLoginInFile(
        token,
    )));
}
