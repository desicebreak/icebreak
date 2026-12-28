//! What went wrong, in a dialog over everything, one at a time; and the
//! banners over the conversation for news, and for a connection that stays
//! gone once its dialog is closed. Nothing shows in both.

use icebreak_app_state::{Action, DiscordStopped};
use icebreak_model::{network::Network, voice::translated};
use icebreak_protocol::backend::{QR, SignInAnswers};
use icebreak_rune_kit::{
    chrome::modal,
    icons,
    look::{Look, type_},
    widgets::{Kind, button, line, small_button},
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

/// An error the dialog shows, the most pressing first.
enum Problem<'a> {
    Voice(&'a str),
    Notice(&'a str),
    Discord(&'a DiscordStopped),
}

fn problem(w: &Window) -> Option<Problem<'_>> {
    let state = w.client.state();
    if let Some(error) = &state.voice.error {
        return Some(Problem::Voice(error));
    }
    if let Some(notice) = state.notice.as_ref().filter(|it| it.error && !it.seen) {
        return Some(Problem::Notice(notice));
    }
    let stopped = state.discord().stopped.as_ref();
    stopped
        .filter(|stopped| !stopped.seen)
        .map(Problem::Discord)
}

/// Whether [`dialog`] shows one.
pub fn stands(w: &Window) -> bool {
    problem(w).is_some()
}

/// Closes the dialog's error; the next, if any, takes its place. False when
/// there was none.
pub fn dismiss(w: &mut Window) -> bool {
    let action = match problem(w) {
        Some(Problem::Voice(_)) => Action::DismissVoiceError,
        Some(Problem::Notice(_)) => Action::DismissNotice,
        Some(Problem::Discord(_)) => Action::DismissDiscordStopped,
        None => return false,
    };
    w.dispatch(action);
    true
}

/// The dialog over everything else, while something went wrong.
pub fn dialog(w: &Window) -> Option<El> {
    let look = &w.look;
    let (words, relink) = match problem(w)? {
        Problem::Voice(error) => (translated(error), false),
        Problem::Notice(error) => (error, false),
        Problem::Discord(stopped) => (stopped.reason.as_str(), stopped.relink),
    };
    let close = |w: &mut Window| {
        dismiss(w);
    };
    let head = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(
            el().size(40.0, 40.0)
                .radius(20.0)
                .fill(look.danger.alpha(0.18))
                .center()
                .child(icons::draw(&icons::TRIANGLE_ALERT, 22.0, look.danger)),
        )
        .child(
            text(tr("Something went wrong"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .wrap(),
        );
    let card = col()
        .key("problem/dialog")
        .w(w.card_width(440.0))
        .padding(20.0)
        .gap(16.0)
        .radius(12.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(head);
    let mut card = w.scrolling(card, "problem/words", vec![modal::words(w, words)]);
    let kind = if relink { Kind::Plain } else { Kind::Primary };
    let mut foot = row().w_full().gap(8.0).child(el().grow(1.0)).child(button(
        look,
        "problem/close",
        tr("Okay"),
        kind,
        Some(close),
    ));
    if relink {
        foot = foot.child(button(
            look,
            "problem/relink",
            tr("Link Discord"),
            Kind::Primary,
            Some(|w: &mut Window| {
                dismiss(w);
                link_discord(w);
            }),
        ));
    }
    card = card.child(foot);
    Some(modal::backdrop("problem", w.clear(card), close))
}

fn link_discord(w: &mut Window) {
    w.dispatch(Action::SignInAnswer(SignInAnswers {
        network: Network::Discord,
        answers: vec![(QR.0, QR.1.to_owned())],
    }));
}

/// The banners over the conversation: a connection that's gone, once its
/// dialog was closed, and news.
pub fn banners(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let stopped = state.discord().stopped.as_ref();
    let stopped = stopped.filter(|stopped| stopped.seen).map(|stopped| {
        let words =
            banner(look, "banner/discord-stopped", &stopped.reason).fill(look.danger.alpha(0.2));
        if stopped.relink {
            words.child(small_button(
                look,
                "banner/relink",
                tr("Link Discord"),
                Kind::Primary,
                link_discord,
            ))
        } else {
            words
        }
    });
    let news = (state.notice.as_ref()).filter(|notice| !notice.error || notice.seen);
    let news = news.map(|notice| {
        let bar = banner(look, "banner/notice", notice);
        // Nothing dismisses what goes on.
        if notice.error {
            return bar.fill(look.danger.alpha(0.2));
        }
        bar.fill(look.accent.alpha(0.18)).child(small_button(
            look,
            "banner/notice-dismiss",
            tr("Dismiss"),
            Kind::Plain,
            |w| w.dispatch(Action::DismissNotice),
        ))
    });
    if stopped.is_none() && news.is_none() {
        return None;
    }
    let bars = stopped.into_iter().chain(news);
    Some(bars.fold(col().w_full(), |stack, bar| {
        stack.child(bar).child(line(look))
    }))
}

fn banner(look: &Look, key: &'static str, words: &str) -> El {
    row()
        .key(key)
        .w_full()
        .px(14.0)
        .py(8.0)
        .items_center()
        .gap(10.0)
        .child(
            text(words.to_owned())
                .font(type_::SMALL)
                .color(look.text)
                .grow(1.0)
                .wrap(),
        )
}
