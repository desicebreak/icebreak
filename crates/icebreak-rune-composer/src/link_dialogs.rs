//! The dialogs a clicked Discord link opens beside the invite's: a server's
//! scheduled event (with Interested), a gift (with Redeem Gift, or Open in
//! Browser) and an application's authorization (what it asks for, the
//! server it's added to, Authorize). What each says is the core's
//! (`AppState::event_prompt`, `gift_prompt`, `oauth_prompt`); the window
//! keeps only whether the server list is open and the address last copied
//! ([`LinkUi`]). Escape or a click outside closes each.

use icebreak_app_state::{Action, PlaceAction};
use icebreak_rune_kit::icons;
use icebreak_rune_kit::times::WindowTimes;
use icebreak_text::i18n::tr;
use rune::{El, Tx, col, row, text};

pub use icebreak_rune_kit::ui::link_dialogs::LinkUi;
use icebreak_rune_kit::{
    chrome::modal,
    widgets::{Kind, button, initials},
};
use icebreak_rune_kit::{look::type_, window::Window};

/// Whether one of these dialogs is open.
pub fn is_open(w: &Window) -> bool {
    let state = w.client.state();
    state.scheduled_event.is_some() || state.gift.is_some() || state.oauth.is_some()
}

/// The 12-hour clock, as Settings keeps it.
fn twelve(w: &Window) -> bool {
    w.twelve_hour()
}

pub trait WindowLinkDialogs {
    /// The open dialog's picture, to ask for; and the dialogs' own state
    /// reset once none is open.
    fn sync_link_dialogs(&mut self) -> bool;
}

impl WindowLinkDialogs for Window {
    fn sync_link_dialogs(&mut self) -> bool {
        if !is_open(self) {
            let ui = &mut self.areas.chrome.link;
            let changed = ui.guild_menu || ui.copied.is_some();
            *ui = LinkUi::default();
            return changed;
        }
        let icon = self
            .client
            .state()
            .oauth
            .as_ref()
            .and_then(|dialog| dialog.preview.as_ref())
            .and_then(|preview| preview.icon.clone());
        let wanted = self.missing(icon.as_deref().into_iter());
        self.load(wanted);
        false
    }
}

/// Escape closes the open one.
pub fn escape(w: &mut Window) -> bool {
    let state = w.client.state();
    let close = if state.oauth.is_some() {
        Action::Place(PlaceAction::CloseOAuth)
    } else if state.gift.is_some() {
        Action::Place(PlaceAction::CloseGift)
    } else if state.scheduled_event.is_some() {
        Action::Place(PlaceAction::CloseEvent)
    } else {
        return false;
    };
    w.dispatch(close);
    true
}

/// The open one of these dialogs, if any.
pub fn view(w: &Window) -> Option<El> {
    let state = w.client.state();
    if state.oauth.is_some() {
        return oauth(w);
    }
    if state.gift.is_some() {
        return gift(w);
    }
    event(w)
}

/// What a dialog found, on the sunken ground: a picture beside them when
/// given, its name in bold and the lines under it.
fn found_card(w: &Window, picture: Option<El>, name: &str, lines: &[&str]) -> El {
    let look = &w.look;
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(name.to_owned())
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    for line in lines.iter().filter(|line| !line.is_empty()) {
        words = words.child(
            text((*line).to_owned())
                .font(type_::SMALL)
                .color(look.muted)
                .wrap(),
        );
    }
    let mut card = row()
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(look.field);
    if let Some(picture) = picture {
        card = card.child(picture);
    }
    card.child(words)
}

fn note(w: &Window, words: &str, ink: rune::Color) -> El {
    let _ = w;
    text(words.to_owned())
        .font(type_::SMALL)
        .color(ink)
        .wrap()
        .w_full()
}

/// What a dialog's foot says and offers.
struct Foot<'a> {
    status: &'a str,
    error: &'a str,
    /// The main button's words; empty for none.
    confirm: &'static str,
    busy: bool,
}

/// The status, the error and the buttons every one of them ends with:
/// Close, or Cancel beside the main button while there is one.
fn parts(
    w: &Window,
    key: &str,
    close: fn(&mut Window),
    main: fn(&mut Window),
    foot: Foot<'_>,
) -> (Vec<El>, Vec<El>) {
    let Foot {
        status,
        error,
        confirm,
        busy,
    } = foot;
    let look = &w.look;
    let mut body = Vec::new();
    if !status.is_empty() {
        body.push(note(w, status, look.muted));
    }
    if !error.is_empty() {
        body.push(note(w, error, look.danger));
    }
    let mut buttons = vec![button(
        look,
        &format!("{key}/close"),
        if confirm.is_empty() {
            tr("Close")
        } else {
            tr("Cancel")
        },
        Kind::Plain,
        Some(close),
    )];
    if !confirm.is_empty() {
        buttons.push(button(
            look,
            &format!("{key}/confirm"),
            confirm,
            Kind::Primary,
            (!busy).then_some(main),
        ));
    }
    (body, buttons)
}

/// A server's scheduled event: its name, when and where, what it says, and
/// Interested or Remove interest.
fn event(w: &Window) -> Option<El> {
    let prompt = w.client.state().event_prompt(twelve(w))?;
    let mut body = Vec::new();
    if prompt.found {
        body.push(found_card(
            w,
            None,
            &prompt.name,
            &[&prompt.when, &prompt.detail],
        ));
    }
    if !prompt.description.is_empty() {
        body.push(
            text(prompt.description.clone())
                .font(type_::ROW)
                .color(w.look.text)
                .wrap()
                .w_full(),
        );
    }
    let (rest, buttons) = parts(
        w,
        "link/event",
        |w| {
            w.dispatch(Action::Place(PlaceAction::CloseEvent));
        },
        |w| {
            if let Some(prompt) = w.client.state().event_prompt(twelve(w))
                && !prompt.busy
                && !prompt.confirm.is_empty()
            {
                w.dispatch(Action::Place(PlaceAction::ToggleEventInterest));
            }
        },
        Foot {
            status: prompt.status,
            error: &prompt.error,
            confirm: prompt.confirm,
            busy: prompt.busy,
        },
    );
    body.extend(rest);
    let panel = modal::panel(w, "link/event", prompt.title, body, buttons);
    Some(modal::backdrop("link/event", w.clear(panel), |w| {
        w.dispatch(Action::Place(PlaceAction::CloseEvent));
    }))
}

/// A gift: what it grants and from whom, and Redeem Gift, or Open in
/// Browser for one only Discord redeems.
fn gift(w: &Window) -> Option<El> {
    let prompt = w.client.state().gift_prompt()?;
    let mut body = Vec::new();
    if prompt.found {
        body.push(found_card(w, None, &prompt.name, &[&prompt.detail]));
    }
    let (rest, buttons) = parts(
        w,
        "link/gift",
        |w| {
            w.dispatch(Action::Place(PlaceAction::CloseGift));
        },
        |w| match w.client.state().gift_prompt() {
            Some(prompt) if prompt.busy || prompt.confirm.is_empty() => {}
            Some(prompt) if prompt.browser => {
                w.dispatch(Action::Place(PlaceAction::OpenGiftInBrowser));
            }
            Some(_) => w.dispatch(Action::Place(PlaceAction::RedeemGift)),
            None => {}
        },
        Foot {
            status: prompt.status,
            error: &prompt.error,
            confirm: prompt.confirm,
            busy: prompt.busy,
        },
    );
    body.extend(rest);
    let panel = modal::panel(w, "link/gift", prompt.title, body, buttons);
    Some(modal::backdrop("link/gift", w.clear(panel), |w| {
        w.dispatch(Action::Place(PlaceAction::CloseGift));
    }))
}

/// An application's authorization: the application, what of it can take
/// over the account or a server in red, what it asks for, the server it's
/// added to, the address to copy, and Authorize.
fn oauth(w: &Window) -> Option<El> {
    let prompt = w.client.state().oauth_prompt()?;
    let look = &w.look;
    let mut body = Vec::new();
    if prompt.found {
        let picture = w
            .icon(prompt.icon.as_deref(), 48.0, 24.0)
            .unwrap_or_else(|| initials(look, &prompt.name, 48.0));
        body.push(found_card(
            w,
            Some(picture),
            &prompt.name,
            &[&prompt.detail],
        ));
    }
    if !prompt.warning.is_empty() {
        body.push(
            text(prompt.warning.clone())
                .font(type_::NAME)
                .color(look.danger)
                .wrap()
                .w_full(),
        );
    }
    if !prompt.wants.is_empty() {
        body.push(
            text(prompt.wants.clone())
                .font(type_::ROW)
                .color(look.text)
                .wrap()
                .w_full(),
        );
    }
    if prompt.guild_picker || !prompt.guild_name.is_empty() {
        body.push(
            text(tr("ADD TO SERVER"))
                .font(type_::HEADING)
                .color(look.secondary),
        );
    }
    if prompt.guild_picker {
        body.push(guilds(w, &prompt));
    } else if !prompt.guild_name.is_empty() {
        body.push(
            row()
                .w_full()
                .h(44.0)
                .px(12.0)
                .items_center()
                .radius(8.0)
                .fill(look.field)
                .child(
                    text(prompt.guild_name.clone())
                        .font(type_::ROW)
                        .color(look.text)
                        .truncate(),
                ),
        );
    }
    if !prompt.address.is_empty() {
        body.push(address(w, &prompt.address));
    }
    let (rest, buttons) = parts(
        w,
        "link/oauth",
        |w| {
            w.dispatch(Action::Place(PlaceAction::CloseOAuth));
        },
        |w| {
            if let Some(prompt) = w.client.state().oauth_prompt()
                && !prompt.busy
                && !prompt.confirm.is_empty()
            {
                w.dispatch(Action::Place(PlaceAction::AuthorizeOAuth));
            }
        },
        Foot {
            status: prompt.status,
            error: &prompt.error,
            confirm: prompt.confirm,
            busy: prompt.busy,
        },
    );
    body.extend(rest);
    let panel = modal::panel(w, "link/oauth", &prompt.title, body, buttons);
    Some(modal::backdrop("link/oauth", w.clear(panel), |w| {
        w.dispatch(Action::Place(PlaceAction::CloseOAuth));
    }))
}

/// The server to add the application to: the chosen one, opening the list
/// under it.
fn guilds(w: &Window, prompt: &icebreak_app_state::OAuthPrompt) -> El {
    let look = &w.look;
    let open = w.areas.chrome.link.guild_menu && !prompt.busy;
    let shown = prompt
        .guilds
        .get(prompt.guild_chosen)
        .map(|(_, name)| name.clone())
        .unwrap_or_default();
    let mut menu = col().w_full().gap(4.0).child(
        row()
            .key("link/oauth/guild")
            .role("button")
            .label(shown.as_str())
            .focusable(!prompt.busy)
            .w_full()
            .h(44.0)
            .px(12.0)
            .items_center()
            .radius(8.0)
            .fill(look.field)
            .hover(look.hover)
            .child(
                text(shown)
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0)
                    .truncate(),
            )
            .child(
                rune::icon(
                    if open {
                        &icons::CHEVRON_UP
                    } else {
                        &icons::CHEVRON_DOWN
                    },
                    16.0,
                )
                .color(look.muted),
            )
            .on_press(|w: &mut Window| {
                let ui = &mut w.areas.chrome.link;
                ui.guild_menu = !ui.guild_menu;
            }),
    );
    if open {
        let mut list = col()
            .w_full()
            .padding(4.0)
            .gap(2.0)
            .radius(6.0)
            .fill(look.chat);
        for (index, (id, name)) in prompt.guilds.iter().enumerate() {
            let id = id.clone();
            list = list.child(
                row()
                    .key(format!("link/oauth/guild/{index}"))
                    .role("option")
                    .label(name.as_str())
                    .focusable(true)
                    .w_full()
                    .h(34.0)
                    .px(10.0)
                    .items_center()
                    .radius(4.0)
                    .fill(if index == prompt.guild_chosen {
                        look.active
                    } else {
                        look.chat
                    })
                    .hover(look.hover)
                    .child(
                        text(name.clone())
                            .font(type_::ROW)
                            .color(look.text)
                            .truncate(),
                    )
                    .on_press(move |w: &mut Window| {
                        w.areas.chrome.link.guild_menu = false;
                        w.dispatch(Action::Place(PlaceAction::ChooseOAuthGuild(id.clone())));
                    }),
            );
        }
        menu = menu.child(list);
    }
    menu
}

/// The address Discord sends the person to next, with a button to copy it.
fn address(w: &Window, address: &str) -> El {
    let look = &w.look;
    let copied = w.areas.chrome.link.copied.as_deref() == Some(address);
    let target = address.to_owned();
    row()
        .w_full()
        .h(44.0)
        .pl(12.0)
        .pr(4.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(look.field)
        .child(
            text(address.to_owned())
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(
            row()
                .key("link/oauth/copy")
                .role("button")
                .label(if copied { tr("Copied") } else { tr("Copy") })
                .focusable(true)
                .h(34.0)
                .px(14.0)
                .center()
                .radius(6.0)
                .fill(if copied { look.raised } else { look.accent })
                .child(
                    text(if copied { tr("Copied") } else { tr("Copy") })
                        .font(type_::ROW)
                        .color(if copied { look.text } else { look.on_accent }),
                )
                .on_press(move |w: &mut Window, tx: &mut Tx| {
                    tx.copy(&target);
                    w.areas.chrome.link.copied = Some(target.clone());
                }),
        )
}
