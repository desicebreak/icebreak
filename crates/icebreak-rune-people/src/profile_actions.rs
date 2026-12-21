//! The buttons of a profile: Message, the friendship it offers, Remove
//! friend, Block, and More actions.

use crate::profile::WindowProfile;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, MenuChoice, ProfileView, SettingsAction};
use icebreak_model::chat::Profile;
use icebreak_protocol::chat::RelationshipChange;
use icebreak_text::i18n::{self, tr};
use rune::{El, TextEdit, col, row, text};

use icebreak_rune_kit::{look::type_, window::Window};
use icebreak_rune_kit::{
    profile_look::{Offer, Tab, discord, mutual_count, mutuals_known, offer, own},
    widgets::{Kind, small_button},
};

pub(super) fn actions(w: &Window, profile: &Profile) -> Option<El> {
    let look = &w.look;
    if let Some((target, change)) = &w.profile_confirm
        && target == &profile.id
    {
        let (prompt, label) = match change {
            RelationshipChange::Unfriend => (
                i18n::fill(tr("Remove {} as a friend?"), &[&profile.name]),
                tr("Remove friend"),
            ),
            RelationshipChange::Block => {
                (i18n::fill(tr("Block {}?"), &[&profile.name]), tr("Block"))
            }
            _ => return None,
        };
        let user = profile.id.clone();
        let change = *change;
        return Some(
            col()
                .w_full()
                .gap(6.0)
                .padding(8.0)
                .radius(6.0)
                .fill(look.raised)
                .child(text(prompt).font(type_::SMALL).color(look.text).wrap())
                .child(
                    row()
                        .gap(6.0)
                        .child(small_button(
                            look,
                            "profile/confirm-cancel",
                            tr("Cancel"),
                            Kind::Plain,
                            |w| w.profile_confirm = None,
                        ))
                        .child(
                            small_button(
                                look,
                                "profile/confirm-yes",
                                label,
                                Kind::Plain,
                                move |w| {
                                    w.profile_confirm = None;
                                    w.dispatch(Action::Settings(
                                        SettingsAction::ChangeRelationship {
                                            user: user.clone(),
                                            change,
                                            location: "Profile",
                                        },
                                    ));
                                },
                            )
                            .fill(look.danger),
                        ),
                ),
        );
    }
    let choices = w.client.app.person_choices(&profile.id);
    let mut bar = row().w_full().gap(6.0).flex_wrap();
    let mut any = false;
    let id = &profile.id;
    if choices.contains(&MenuChoice::Message) {
        let user = id.clone();
        bar = bar.child(small_button(
            look,
            "profile/message",
            tr("Message"),
            Kind::Primary,
            move |w| {
                w.save_profile_note();
                w.profile_confirm = None;
                w.dispatch(Action::CloseProfile);
                w.dispatch(Action::MessagePerson(user.clone()));
            },
        ));
        any = true;
    }
    if choices.contains(&MenuChoice::AddFriend) {
        let user = id.clone();
        bar = bar.child(small_button(
            look,
            "profile/add-friend",
            tr("Add Friend"),
            Kind::Plain,
            move |w| w.dispatch(Action::Befriend(user.clone())),
        ));
        any = true;
    } else if choices.contains(&MenuChoice::AcceptFriend) {
        let accept = id.clone();
        let ignore = id.clone();
        bar = bar
            .child(small_button(
                look,
                "profile/accept-friend",
                tr("Accept Friend Request"),
                Kind::Primary,
                move |w| w.dispatch(Action::Befriend(accept.clone())),
            ))
            .child(small_button(
                look,
                "profile/ignore-friend",
                tr("Ignore"),
                Kind::Plain,
                move |w| w.dispatch(Action::RemoveFriendRequest(ignore.clone())),
            ));
        any = true;
    } else if choices.contains(&MenuChoice::CancelFriendRequest) {
        let user = id.clone();
        if let Some(sent) = (offer(w.client.state(), profile) == Offer::Sent)
            .then(|| Offer::Sent.label())
            .flatten()
        {
            bar = bar.child(
                row()
                    .key("profile/request-sent")
                    .h(30.0)
                    .px(10.0)
                    .center()
                    .radius(6.0)
                    .fill(look.raised.alpha(0.5))
                    .child(text(sent).font(type_::SMALL).color(look.muted)),
            );
        }
        bar = bar.child(small_button(
            look,
            "profile/cancel-friend",
            tr("Cancel"),
            Kind::Plain,
            move |w| w.dispatch(Action::RemoveFriendRequest(user.clone())),
        ));
        any = true;
    }
    if choices.contains(&MenuChoice::Unfriend) {
        let user = id.clone();
        bar = bar.child(small_button(
            look,
            "profile/unfriend",
            tr("Remove friend"),
            Kind::Plain,
            move |w| w.profile_confirm = Some((user.clone(), RelationshipChange::Unfriend)),
        ));
        any = true;
    }
    if choices.contains(&MenuChoice::Block) {
        let user = id.clone();
        bar = bar.child(small_button(
            look,
            "profile/block",
            tr("Block"),
            Kind::Plain,
            move |w| w.profile_confirm = Some((user.clone(), RelationshipChange::Block)),
        ));
        any = true;
    } else if choices.contains(&MenuChoice::Unblock) {
        let user = id.clone();
        bar = bar.child(small_button(
            look,
            "profile/unblock",
            tr("Unblock"),
            Kind::Plain,
            move |w| {
                w.dispatch(Action::Settings(SettingsAction::ChangeRelationship {
                    user: user.clone(),
                    change: RelationshipChange::Unblock,
                    location: "Profile",
                }));
            },
        ));
        any = true;
    }
    if !id.is_empty() {
        bar = bar.child(small_button(
            look,
            "profile/more",
            tr("More actions"),
            Kind::Plain,
            |w| {
                let more = &mut w.areas.profile.full.more;
                *more = !*more;
            },
        ));
        any = true;
        if w.areas.profile.full.more {
            let copy = id.clone();
            bar = bar.child(
                small_button(
                    look,
                    "profile/copy-id",
                    tr("Copy User ID"),
                    Kind::Plain,
                    |_| {},
                )
                .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                    w.areas.profile.full.more = false;
                    tx.copy(&copy);
                }),
            );
        }
    }
    any.then_some(bar)
}

/// The mutual friends and servers, as links to the full profile's tabs
/// that list them.
pub(super) fn mutual_line(w: &Window, view: &ProfileView) -> Option<El> {
    let state = w.client.state();
    let profile = &view.profile;
    if !discord(profile) || own(state, profile) || !mutuals_known(view) {
        return None;
    }
    let look = &w.look;
    let mut line = row().w_full().gap(10.0).flex_wrap();
    for (key, words, tab) in [
        (
            "profile/mutual-friends",
            (!profile.friends.is_empty()).then(|| mutual_count(profile.friends.len(), true)),
            Tab::Friends,
        ),
        (
            "profile/mutual-servers",
            (!profile.servers.is_empty()).then(|| mutual_count(profile.servers.len(), false)),
            Tab::Servers,
        ),
    ] {
        let Some(words) = words else {
            continue;
        };
        line = line.child(
            row()
                .key(key)
                .role("button")
                .label(words.as_str())
                .focusable(true)
                .hover(look.hover)
                .radius(4.0)
                .on_press(move |w: &mut Window| enlarge(w, Some(tab)))
                .child(text(words).font(type_::SMALL).color(look.secondary)),
        );
    }
    Some(line)
}

/// Opens the full profile, on `tab` when there is one.
pub(super) fn enlarge(w: &mut Window, tab: Option<Tab>) {
    w.save_profile_note();
    let full = &mut w.areas.profile.full;
    full.tab = tab;
    full.search = TextEdit::default();
    if !w
        .client
        .state()
        .profile
        .as_ref()
        .is_some_and(|view| view.large)
    {
        w.dispatch(Action::EnlargeProfile);
    }
}

/// View Full Profile, under the card's actions.
pub(super) fn enlarge_button(w: &Window) -> El {
    small_button(
        &w.look,
        "profile/enlarge",
        tr("View Full Profile"),
        Kind::Plain,
        |w| enlarge(w, None),
    )
}

/// The bio: three lines and "View full bio" on the card, whole elsewhere.
pub(super) fn bio(w: &Window, profile: &Profile, large: bool) -> El {
    let look = &w.look;
    let field = icebreak_rune_kit::markdown::field(w, format!("bio/{}", profile.id), &profile.bio);
    let long = profile.bio.lines().count() > 3 || profile.bio.chars().count() > 150;
    if large || !long {
        return field;
    }
    col()
        .w_full()
        .gap(4.0)
        .child(col().w_full().max_h(54.0).clip_rounded(0.0).child(field))
        .child(
            row()
                .key("profile/view-bio")
                .role("button")
                .label(tr("View full bio"))
                .focusable(true)
                .on_press(|w: &mut Window| enlarge(w, None))
                .child(
                    text(tr("View full bio"))
                        .font(type_::HEADING)
                        .color(look.text),
                ),
        )
}
