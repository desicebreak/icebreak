//! A server's privacy settings, and the question whether a channel moved
//! into a category takes its permissions.

use std::rc::Rc;

use icebreak_app_state::{Action, MoveSync, PlaceAction, ServerPrivacyDialog};
use icebreak_model::chat::ServerPrivacy;
use icebreak_text::i18n::{self, tr};
use rune::El;

use super::{WIDE, frame};
use icebreak_rune_kit::{
    form,
    widgets::{Kind, button},
    window::Window,
};

/// Per-server privacy settings: DMs, message requests, activity status and
/// activity joining, in Discord's client's words. Message requests show off
/// and can't change while DMs are off, as there.
pub fn privacy_modal(w: &Window, dialog: &ServerPrivacyDialog) -> El {
    let look = &w.look;
    let privacy = dialog.privacy;
    let ready = !dialog.saving;
    let toggle = |key: &str,
                  label: &str,
                  description: &str,
                  on: bool,
                  enabled: bool,
                  next: ServerPrivacy| {
        form::switch(
            look,
            key,
            label,
            Some(description),
            on,
            (ready && enabled).then(|| {
                Rc::new(move || Action::Place(PlaceAction::SetServerPrivacy(next))) as form::Press
            }),
        )
    };
    let mut body = vec![
        form::note(look, &dialog.name),
        toggle(
            "privacy/direct-messages",
            tr("Direct Messages"),
            tr("Allow DMs from other members in this server"),
            privacy.direct_messages,
            true,
            ServerPrivacy {
                direct_messages: !privacy.direct_messages,
                ..privacy
            },
        ),
        toggle(
            "privacy/message-requests",
            tr("Message requests"),
            tr("Filter messages from server members you may not know."),
            privacy.direct_messages && privacy.message_requests,
            privacy.direct_messages,
            ServerPrivacy {
                message_requests: !privacy.message_requests,
                ..privacy
            },
        ),
        form::switch(
            look,
            "privacy/activity-status",
            tr("Share my activity"),
            Some(tr(
                "Share activity information from games and connected apps I use, including when and how I engage.",
            )),
            privacy.activity_status,
            ready.then(|| {
                let next = ServerPrivacy {
                    activity_status: !privacy.activity_status,
                    ..privacy
                };
                Rc::new(move || Action::Place(PlaceAction::SetServerPrivacy(next))) as form::Press
            }),
        ),
        toggle(
            "privacy/activity-joining",
            tr("Activity joining"),
            tr("Allow users to join your activity in this server."),
            privacy.activity_joining,
            true,
            ServerPrivacy {
                activity_joining: !privacy.activity_joining,
                ..privacy
            },
        ),
    ];
    if let Some(error) = &dialog.error {
        body.push(form::error(look, error));
    }
    frame(
        w,
        "privacy/",
        WIDE,
        tr("Privacy settings"),
        |w| w.dispatch(Action::Place(PlaceAction::CloseServerPrivacy)),
        body,
        vec![button(
            look,
            "privacy/done",
            tr("Done"),
            Kind::Primary,
            Some(|w| w.dispatch(Action::Place(PlaceAction::CloseServerPrivacy))),
        )],
    )
}

/// Asks whether a channel dragged into a category takes its permissions, as
/// Discord's client does: Sync Permissions, or Keep Current Permissions;
/// closing it leaves the channel where it was.
pub fn move_sync_modal(w: &Window, asked: &MoveSync) -> El {
    let look = &w.look;
    frame(
        w,
        "move-sync/",
        WIDE,
        tr("Sync permissions?"),
        |w| w.dispatch(Action::Place(PlaceAction::AnswerMoveSync(None))),
        vec![form::note(
            look,
            &i18n::fill(
                tr("Would you like to sync {0} permissions with {1}?"),
                &[&asked.channel, &asked.category],
            ),
        )],
        vec![
            button(
                look,
                "move-sync/keep",
                tr("Keep Current Permissions"),
                Kind::Plain,
                Some(|w| w.dispatch(Action::Place(PlaceAction::AnswerMoveSync(Some(false))))),
            ),
            button(
                look,
                "move-sync/sync",
                tr("Sync Permissions"),
                Kind::Primary,
                Some(|w| w.dispatch(Action::Place(PlaceAction::AnswerMoveSync(Some(true))))),
            ),
        ],
    )
}
