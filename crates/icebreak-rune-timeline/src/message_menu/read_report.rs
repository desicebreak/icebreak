//! Speak Message and Report Message in a message's menu.

use icebreak_app_state::{Action, ReportAction, SpeechAction};
use icebreak_model::chat::ChatMessage;
use icebreak_rune_kit::window::Window;
use icebreak_text::i18n::tr;

use super::{Act, EPHEMERAL, LOADING, Row, row_of};

/// Read the message aloud, or stop while it's being read; not for one with
/// no words.
pub(super) fn speak(w: &Window, message: &ChatMessage) -> Option<Row> {
    let speaking = w.client.state().speaking.as_ref();
    let label = if speaking.is_some_and(|speaking| speaking.item == message.item) {
        tr("Stop Speaking")
    } else if message.body.trim().is_empty() {
        return None;
    } else {
        tr("Speak Message")
    };
    Some(row_of(Act::Speak, "speak", label, None))
}

/// Report the message, in a group of its own.
pub(super) fn report(w: &Window, message: &ChatMessage) -> Option<Row> {
    (message.flags & (EPHEMERAL | LOADING) == 0
        && icebreak_app_conversation::can_report(w.client.state(), message))
    .then(|| Row {
        danger: true,
        separated: true,
        ..row_of(Act::Report, "report", tr("Report Message"), None)
    })
}

/// Does what the row `act` of `item`'s menu says.
pub(super) fn run(w: &mut Window, act: Act, item: String) {
    let speaking = w
        .client
        .state()
        .speaking
        .as_ref()
        .is_some_and(|speaking| speaking.item == item);
    w.dispatch(match act {
        Act::Report => Action::Report(ReportAction::Open(item)),
        _ if speaking => Action::Speech(SpeechAction::Stop),
        _ => Action::Speech(SpeechAction::Speak(item)),
    });
}
