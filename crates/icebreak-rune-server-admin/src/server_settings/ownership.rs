//! Delete Server and Transfer Ownership, over the settings: deleting asks
//! for the server's name without two-factor authentication; giving it away
//! asks for the acknowledgement, then the code Discord emailed. Each waits
//! for Discord's answer and shows why not.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_state::{
    Action, DeleteAsk, Ownership, OwnershipInput, ServerSettings, SettingsAction, TransferAsk,
};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, later, tr};
use rune::{El, Span, col, el, rich, row, text};

use super::over;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    widgets::{Kind, avatar, small_button},
    window::Window,
};

fn answer(input: OwnershipInput) -> Action {
    Action::Settings(SettingsAction::Ownership(input))
}

/// A sentence with names in bold, at `{}` (the next name) or `{0}`, `{1}`.
fn sentence(look: &Look, words: &'static str, names: &[&str]) -> El {
    let mut whole = String::new();
    let mut spans = Vec::new();
    let mut rest = tr(words);
    let mut next = 0;
    while let Some(open) = rest.find('{')
        && let Some(width) = rest[open..].find('}')
    {
        let key = &rest[open + 1..open + width];
        let index = if key.is_empty() {
            next += 1;
            next - 1
        } else {
            key.parse().unwrap_or_default()
        };
        whole.push_str(&rest[..open]);
        if let Some(name) = names.get(index).filter(|name| !name.is_empty()) {
            spans.push(Span::new(whole.len(), whole.len() + name.len()).bold());
            whole.push_str(name);
        }
        rest = &rest[open + width + 1..];
    }
    whole.push_str(rest);
    rich(whole, spans)
        .font(type_::BODY)
        .color(look.secondary)
        .w_full()
        .wrap()
}

/// Delete Server's or Transfer Ownership's dialog.
pub fn dialog(w: &Window, core: &ServerSettings, ownership: &Ownership) -> El {
    let look = &w.look;
    let (title, body) = match ownership {
        Ownership::Delete(ask) => (i18n::fill(tr("Delete '{}'"), &[&ask.name]), delete(w, ask)),
        Ownership::Transfer(ask) => (
            tr("Transfer Ownership").to_owned(),
            transfer(w, &core.server, ask),
        ),
    };
    over(
        look,
        col()
            .key("server-settings/ownership")
            .w(w.card_width(460.0))
            .max_w_full()
            .padding(20.0)
            .gap(14.0)
            .radius(12.0)
            .fill(look.sidebar)
            .border(1.0, look.line)
            .child(
                text(title)
                    .font(type_::TITLE)
                    .color(look.text)
                    .w_full()
                    .wrap(),
            )
            .child(body),
    )
}

/// The typed name or code, which sends on Enter.
fn typed(w: &Window, heading: &str, sending: bool) -> El {
    let look = &w.look;
    let field = form::field(
        look,
        &w.server_settings_ui.ownership.edit,
        "server-settings/ownership-field",
        heading,
        "",
        |w| &mut w.server_settings_ui.ownership.edit,
    );
    form::group([
        form::heading(look, heading),
        if sending {
            field
        } else {
            field.on_submit(|w: &mut Window, _| {
                w.sync_server_settings();
                w.dispatch(answer(OwnershipInput::Confirm));
            })
        },
    ])
}

fn answers(look: &Look, sending: bool, confirm: &str, ready: bool) -> El {
    let mut buttons = row().w_full().gap(8.0).child(el().grow(1.0));
    if !sending {
        buttons = buttons.child(small_button(
            look,
            "server-settings/ownership-cancel",
            tr("Cancel"),
            Kind::Plain,
            |w| w.dispatch(answer(OwnershipInput::Cancel)),
        ));
    }
    let mut button = row()
        .key("server-settings/ownership-confirm")
        .role("button")
        .label(confirm)
        .focusable(ready)
        .h(30.0)
        .px(12.0)
        .center()
        .radius(6.0)
        .fill(rgb(0xda373c).alpha(if ready { 1.0 } else { 0.5 }))
        .child(
            text(confirm.to_owned())
                .font(type_::SMALL)
                .color(rgb(0xffffff)),
        );
    if ready {
        button = button.on_press(|w: &mut Window| {
            w.sync_server_settings();
            w.dispatch(answer(OwnershipInput::Confirm));
        });
    }
    buttons.child(button)
}

/// Discord's question, the server's name to type without two-factor
/// authentication, and Delete Server.
fn delete(w: &Window, ask: &DeleteAsk) -> El {
    let look = &w.look;
    let mut body = col().w_full().gap(14.0).child(sentence(
        look,
        later("Are you sure you want to delete {}? This action cannot be undone."),
        &[&ask.name],
    ));
    if ask.by_name {
        body = body.child(typed(w, tr("ENTER SERVER NAME"), ask.sending));
        if ask.wrong {
            body = body.child(form::error(
                look,
                tr("You didn't enter the server name correctly"),
            ));
        }
    }
    if let Some(error) = &ask.error {
        body = body.child(form::error(look, error));
    }
    body.child(answers(
        look,
        ask.sending,
        if ask.sending {
            tr("Deleting...")
        } else {
            tr("Delete Server")
        },
        !ask.sending,
    ))
}

/// Who gets the server, from whom, the warning a Verified or Partnered
/// server gets, and the acknowledgement; or, once Discord emailed it, the
/// code.
fn transfer(w: &Window, server: &str, ask: &TransferAsk) -> El {
    let look = &w.look;
    let state = w.client.state();
    // Discord's tag: the username.
    let tag = ask.to.username.as_deref().unwrap_or(&ask.to.name);
    let mut body = col().w_full().gap(14.0);
    if ask.code.is_some() {
        body = body
            .child(
                text(tr(
                    "Check your email: we sent you a verification code. Enter it here to verify you’re really you.",
                ))
                .font(type_::BODY)
                .color(look.secondary)
                .w_full()
                .wrap(),
            )
            .child(typed(w, tr("VERIFICATION CODE"), ask.sending));
        if let Some(error) = &ask.error {
            body = body.child(form::error(look, error));
        }
        body = body.child(if ask.resent {
            text(tr("Verification code sent."))
                .font(type_::SMALL)
                .color(rgb(0x23a55a))
        } else if ask.sending || ask.resending {
            el()
        } else {
            small_button(
                look,
                "server-settings/ownership-resend",
                tr("Didn’t receive a code or it expired? Resend it."),
                Kind::Plain,
                |w| w.dispatch(answer(OwnershipInput::Resend)),
            )
        });
    } else {
        let name = state
            .servers
            .iter()
            .find(|known| known.id == server)
            .map(|known| known.name.as_str())
            .unwrap_or_default();
        let me = state.discord().name.as_deref().unwrap_or_default();
        let to = Some(ask.to.avatar.as_str()).filter(|url| !url.is_empty());
        body = body
            .child(sentence(
                look,
                later("This will transfer ownership of {0} to {1}. This cannot be undone!"),
                &[name, tag],
            ))
            .child(
                row()
                    .w_full()
                    .gap(24.0)
                    .justify_center()
                    .items_center()
                    .child(avatar(
                        w,
                        state.discord().avatar.as_deref(),
                        me,
                        56.0,
                        None,
                        look.sidebar,
                    ))
                    .child(rune::icon(&icons::CHEVRON_RIGHT, 32.0).color(look.muted))
                    .child(avatar(w, to, &ask.to.name, 56.0, None, look.sidebar)),
            );
        if ask.verified {
            body = body.child(
                text(tr(
                    "Partnered or Verified servers must reach out to the Community team for ownership transfer requests. However, our Partner and Verified Server Programs are currently paused and not able to handle any requests.",
                ))
                .font(type_::SMALL)
                .color(look.text)
                .w_full()
                .wrap()
                .padding(10.0)
                .radius(6.0)
                .fill(look.danger.alpha(0.12)),
            );
        }
        let mut agree = row()
            .key("server-settings/ownership-agree")
            .role("checkbox")
            .label(tr("Transfer Ownership"))
            .focusable(!ask.verified && !ask.sending)
            .w_full()
            .gap(10.0)
            .child(
                el().size(18.0, 18.0)
                    .radius(4.0)
                    .fill(if ask.agreed { look.accent } else { look.field })
                    .center()
                    .children(ask.agreed.then(|| icons::draw(&icons::CHECK, 12.0, look.on_accent))),
            )
            .child(
                sentence(
                    look,
                    later(
                        "I acknowledge that by transferring ownership of this server to {}, it officially belongs to them.",
                    ),
                    &[tag],
                )
                .grow(1.0)
                .min_w(0.0),
            );
        if !ask.verified && !ask.sending {
            agree = agree.on_press(|w: &mut Window| w.dispatch(answer(OwnershipInput::Agree)));
        }
        body = body.child(agree);
        if let Some(error) = &ask.error {
            body = body.child(form::error(look, error));
        }
    }
    body.child(answers(
        look,
        ask.sending,
        if ask.sending {
            tr("Transferring...")
        } else {
            tr("Transfer Ownership")
        },
        ask.ready(),
    ))
}
