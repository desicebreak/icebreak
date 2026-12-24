//! The lines a message shows besides its text, as Discord's client words
//! them: a collapsed blocked or ignored message, "Forwarded", the app answer
//! still to come, the command a reply tells of, how a message being sent is
//! doing, and the note on an answer only this account sees.

use icebreak_app_state::{Action, OverlayAction};
use icebreak_model::chat::Delivery;
use icebreak_model::chat::{ChatMessage, UsedCommand};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, tr};
use rune::{El, col, el, row, text};

use super::timeline::GUTTER;
use icebreak_rune_kit::widgets::{Kind, initials, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

/// Discord's flags on an app's answer only this account sees, and on one
/// still to come.
pub const EPHEMERAL: u64 = 1 << 6;
pub const LOADING: u64 = 1 << 7;
/// How long Discord's client waits for an answer still to come before it
/// says the app didn't respond: 15 minutes from the message's time.
const THINKING_SECS: u64 = 15 * 60;
const AVATAR: f32 = 40.0;

/// A collapsed message from a blocked or ignored account, until its
/// "Show" is pressed (`revealed` holds `key`).
pub fn hidden(w: &Window, message: &ChatMessage, key: String, joined: bool) -> El {
    let look = &w.look;
    let (author, words, show) = if message.blocked {
        (tr("Blocked user"), tr("Blocked message."), tr("Show it"))
    } else {
        (tr("Ignored user"), tr("Ignored message."), tr("Show"))
    };
    let mut body = col().grow(1.0).shrink().min_w(0.0).gap(2.0);
    if !joined {
        body = body.child(text(author).font(w.look.size.name()).color(look.text));
    }
    let reveal = key.clone();
    body = body.child(
        row()
            .gap(4.0)
            .items_center()
            .child(text(words).font(type_::ROW).color(look.secondary))
            .child(
                text(show)
                    .key(key)
                    .role("button")
                    .label(show)
                    .focusable(true)
                    .font(type_::ROW)
                    .color(look.accent)
                    .on_press(move |w: &mut Window| {
                        w.revealed.insert(reveal.clone());
                    }),
            ),
    );
    let lead = if joined {
        el().w(AVATAR)
    } else {
        initials(look, "?", AVATAR)
    };
    row()
        .w_full()
        .px(GUTTER)
        .pt(if joined { 2.0 } else { 16.0 })
        .pb(2.0)
        .gap(GUTTER)
        .child(lead)
        .child(body)
}

/// The mark over a forwarded message's text.
pub fn forwarded(w: &Window) -> El {
    row()
        .gap(4.0)
        .items_center()
        .child(rune::icon(&icons::FORWARD, 14.0).color(w.look.muted))
        .child(
            text(tr("Forwarded"))
                .font(w.look.size.small())
                .color(w.look.muted),
        )
}

/// An app's answer still to come: "{app} is thinking…", and once it has
/// waited too long, that it didn't respond.
pub fn thinking(w: &Window, message: &ChatMessage) -> El {
    let timed_out = message.timestamp != 0
        && icebreak_text::clock::now_ms() / 1000 >= message.timestamp + THINKING_SECS;
    if timed_out {
        text(tr("The application did not respond"))
            .font(w.look.size.body())
            .color(w.look.danger)
    } else {
        text(i18n::fill(tr("{} is thinking…"), &[&message.author]))
            .font(w.look.size.body())
            .color(w.look.muted)
    }
}

/// The line above an app's answer: "{user} used /{command}", and on whom.
pub fn used(w: &Window, used: &UsedCommand) -> El {
    let look = &w.look;
    let mut line = row()
        .gap(4.0)
        .items_center()
        .child(
            text(used.user.clone())
                .font(w.look.size.name())
                .color(look.text)
                .truncate(),
        )
        .child(text(tr("used")).font(w.look.size.small()).color(look.muted));
    line = line.child(
        match used.slash.as_deref().filter(|slash| !slash.is_empty()) {
            Some(slash) => {
                let slash = slash.to_owned();
                text(used.name.clone())
                    .key(format!("used/{slash}"))
                    .role("button")
                    .focusable(true)
                    .font(w.look.size.name())
                    .color(look.accent)
                    .on_press(move |w: &mut Window| {
                        w.composer.replace_text(format!("/{slash} "));
                    })
            }
            None => text(used.name.clone())
                .font(w.look.size.name())
                .color(look.accent),
        },
    );
    if let Some(target) = used.target.as_deref().filter(|target| !target.is_empty()) {
        line = line.child(
            text(i18n::fill(tr("on @{}"), &[&target]))
                .font(w.look.size.small())
                .color(look.muted),
        );
    }
    line
}

/// How a message being sent is doing: upload progress, a paused send, or
/// the buttons of a failed one.
pub fn delivery(w: &Window, message: &ChatMessage) -> Option<El> {
    let look = &w.look;
    let (words, retry, cancel): (String, bool, bool) = match message.delivery {
        Delivery::Sent => return None,
        Delivery::Sending if message.attachments.is_empty() => return None,
        Delivery::Sending => (tr("Sending...").into(), false, true),
        // Discord's client words a finished upload "Processing..." until
        // the message arrives.
        Delivery::Uploading(100) => (tr("Processing...").into(), false, false),
        Delivery::Uploading(percent) => (
            i18n::fill(tr("Uploading... {}%"), &[&percent]),
            false,
            false,
        ),
        Delivery::Waiting => (
            tr("Not sent yet. Icebreak sends it when the connection returns.").into(),
            false,
            true,
        ),
        // An app's command, whose row says why.
        Delivery::Failed if message.item.starts_with("c:") => (tr("Not sent.").into(), true, true),
        Delivery::Failed => (
            tr("Not sent. The server refused this message.").into(),
            true,
            true,
        ),
    };
    let failed = message.delivery == Delivery::Failed;
    let mut line = row().gap(8.0).items_center().child(
        text(words)
            .font(w.look.size.small())
            .color(if failed { look.danger } else { look.muted }),
    );
    if let Delivery::Uploading(percent) = message.delivery {
        line = line.child(
            el().w(96.0).h(4.0).radius(2.0).fill(look.raised).child(
                el().w(96.0 * f32::from(percent.min(100)) / 100.0)
                    .h(4.0)
                    .radius(2.0)
                    .fill(look.accent),
            ),
        );
    }
    let item = &message.item;
    if retry {
        let target = item.clone();
        line = line.child(small_button(
            look,
            format!("delivery/retry/{item}"),
            tr("Retry"),
            Kind::Plain,
            move |w| w.dispatch(Action::Retry(target.clone())),
        ));
    }
    if cancel {
        let target = item.clone();
        line = line.child(small_button(
            look,
            format!("delivery/cancel/{item}"),
            tr("Cancel"),
            Kind::Plain,
            move |w| w.dispatch(Action::CancelSend(target.clone())),
        ));
    }
    Some(line)
}

/// As Discord's client marks an answer only this account sees.
pub fn ephemeral(w: &Window, message: &ChatMessage) -> El {
    let look = &w.look;
    let preview = w.client.state().preview;
    let item = message.item.clone();
    let dismiss = text(tr("Dismiss message"))
        .key(format!("ephemeral/dismiss/{item}"))
        .font(w.look.size.small())
        .color(if preview { look.muted } else { look.accent });
    let dismiss = if preview {
        dismiss
    } else {
        dismiss
            .role("button")
            .focusable(true)
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Overlay(OverlayAction::DismissEphemeral(
                    item.clone(),
                )));
            })
    };
    row()
        .gap(4.0)
        .items_center()
        .child(rune::icon(&icons::EYE, 14.0).color(look.muted))
        .child(
            text(tr("Only you can see this ·"))
                .font(w.look.size.small())
                .color(look.muted),
        )
        .child(dismiss)
}

/// Who wrote the forum post the open thread is, whom Discord tags OP:
/// whoever wrote its first message, which has the thread's own id. None
/// outside a forum's post, or until that message is loaded.
pub fn post_author(w: &Window) -> Option<&str> {
    let state = w.client.state();
    post_author_in(state, state.selected_room())
}

pub(crate) fn post_author_in<'a>(
    state: &'a icebreak_app_state::AppState,
    room: Option<&'a icebreak_model::chat::ChatRoom>,
) -> Option<&'a str> {
    let room = room?;
    let parent = room.parent.as_deref()?;
    if !room
        .capabilities
        .contains(icebreak_model::capability::Capability::Forum)
        || !state
            .rooms
            .iter()
            .any(|found| found.id == parent && found.forum)
    {
        return None;
    }
    let item = format!("d:{}", room.id.rsplit(':').next()?);
    state
        .messages
        .iter()
        .find(|message| message.item == item)
        .map(|message| message.sender.as_str())
}
