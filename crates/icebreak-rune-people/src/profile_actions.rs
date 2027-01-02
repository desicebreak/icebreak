//! The buttons of a profile, on one line: Edit Profile on one's own, Message, the friendship it offers,
//! Remove friend, Block, and More actions, which opens the person's menu. A
//! friend request has a line of its own over them.

use crate::profile::WindowProfile;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, MenuChoice, PlaceAction, ProfileView, SettingsAction};
use icebreak_model::chat::Profile;
use icebreak_protocol::chat::RelationshipChange;
use icebreak_text::i18n::{self, tr};
use rune::{El, TextEdit, col, row, text};

use crate::menu::person::{PROFILE, WindowMenuPerson, pressed_at};
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    window::Window,
};
use icebreak_rune_kit::{
    profile_look::{Offer, Tab, discord, mutual_count, mutuals_known, offer, own},
    widgets::{Kind, small_button},
};

pub(super) fn actions(w: &Window, look: &Look, profile: &Profile, more: Vec<El>) -> Option<El> {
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
    let id = &profile.id;
    let has = |choice| choices.contains(&choice);
    let mut lines = col().w_full().gap(8.0);
    let mut any = false;
    if let Some(asked) = request(w, profile, &choices) {
        lines = lines.child(asked);
        any = true;
    }
    // The main button takes the room the square ones leave; where they don't
    // fit beside it, they go on under it.
    let mut bar = row().w_full().gap(8.0).items_center().flex_wrap();
    let mut main = false;
    if own(w.client.state(), profile) && discord(profile) {
        bar = bar.child(wide(
            look,
            "profile/edit",
            Some(&icons::PENCIL),
            tr("Edit Profile"),
            Kind::Primary,
            |w| {
                w.save_profile_note();
                w.profile_confirm = None;
                w.dispatch(Action::CloseProfile);
                w.dispatch(Action::Place(PlaceAction::EditProfile));
            },
        ));
        main = true;
    }
    if has(MenuChoice::Message) {
        let user = id.clone();
        bar = bar.child(wide(
            look,
            "profile/message",
            Some(&icons::MESSAGE_CIRCLE),
            tr("Message"),
            Kind::Primary,
            move |w| {
                w.save_profile_note();
                w.profile_confirm = None;
                w.dispatch(Action::CloseProfile);
                w.dispatch(Action::MessagePerson(user.clone()));
            },
        ));
        main = true;
    }
    if has(MenuChoice::Unblock) {
        let user = id.clone();
        bar = bar.child(wide(
            look,
            "profile/unblock",
            None,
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
        main = true;
    }
    if has(MenuChoice::AddFriend) {
        let user = id.clone();
        let add = move |w: &mut Window| w.dispatch(Action::Befriend(user.clone()));
        let label = tr("Add Friend");
        bar = bar.child(if main {
            square(look, "profile/add-friend", &icons::USER_PLUS, label, add)
        } else {
            wide(
                look,
                "profile/add-friend",
                Some(&icons::USER_PLUS),
                label,
                Kind::Primary,
                add,
            )
        });
        main = true;
    }
    any |= main || !more.is_empty();
    bar = bar.children(more);
    for (choice, key, icon, label, change) in [
        (
            MenuChoice::Unfriend,
            "profile/unfriend",
            &icons::USER_MINUS,
            tr("Remove friend"),
            RelationshipChange::Unfriend,
        ),
        (
            MenuChoice::Block,
            "profile/block",
            &icons::BAN,
            tr("Block"),
            RelationshipChange::Block,
        ),
    ] {
        if has(choice) {
            let user = id.clone();
            bar = bar.child(square(look, key, icon, label, move |w| {
                w.profile_confirm = Some((user.clone(), change));
            }));
            any = true;
        }
    }
    if !choices.is_empty() {
        let user = id.clone();
        bar = bar.child(
            square(
                look,
                "profile/more",
                &icons::ELLIPSIS,
                tr("More actions"),
                |_| {},
            )
            .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                let at = pressed_at(w, tx);
                w.open_person_menu(&user, at, PROFILE);
            }),
        );
        any = true;
    }
    any.then(|| lines.child(bar))
}

/// A friend request between the two: Accept and Ignore for theirs, that it
/// was sent and Cancel for one's own.
pub(super) fn request(w: &Window, profile: &Profile, choices: &[MenuChoice]) -> Option<El> {
    let look = &w.look;
    let line = row().w_full().gap(8.0).items_center();
    if choices.contains(&MenuChoice::AcceptFriend) {
        let accept = profile.id.clone();
        let ignore = profile.id.clone();
        return Some(
            line.child(wide(
                look,
                "profile/accept-friend",
                Some(&icons::USER_CHECK),
                tr("Accept Friend Request"),
                Kind::Primary,
                move |w| w.dispatch(Action::Befriend(accept.clone())),
            ))
            .child(square(
                look,
                "profile/ignore-friend",
                &icons::X,
                tr("Ignore"),
                move |w| w.dispatch(Action::RemoveFriendRequest(ignore.clone())),
            )),
        );
    }
    if !choices.contains(&MenuChoice::CancelFriendRequest) {
        return None;
    }
    let user = profile.id.clone();
    let sent = (offer(w.client.state(), profile) == Offer::Sent)
        .then(|| Offer::Sent.label())
        .flatten()?;
    Some(
        line.child(
            row()
                .key("profile/request-sent")
                .grow(1.0)
                .min_w(0.0)
                .h(BUTTON)
                .px(10.0)
                .center()
                .radius(8.0)
                .fill(look.raised.alpha(0.5))
                .child(
                    text(sent)
                        .font(type_::MENU)
                        .color(look.muted)
                        .truncate()
                        .min_w(0.0),
                ),
        )
        .child(square(
            look,
            "profile/cancel-friend",
            &icons::X,
            tr("Cancel"),
            move |w| w.dispatch(Action::RemoveFriendRequest(user.clone())),
        )),
    )
}

const BUTTON: f32 = 32.0;
/// The least room for a button with its words.
const MAIN: f32 = 110.0;

/// A button with its words, over the room its line has left.
fn wide(
    look: &Look,
    key: &str,
    icon: Option<&'static rune::Icon>,
    label: &str,
    kind: Kind,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let (ground, ink) = match kind {
        Kind::Primary => (look.accent, look.on_accent),
        Kind::Plain => (look.button(), look.text),
        Kind::Danger => (look.danger, look.on_danger),
    };
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .grow(1.0)
        .min_w(MAIN)
        .h(BUTTON)
        .px(10.0)
        .gap(6.0)
        .center()
        .radius(8.0)
        .fill(ground)
        .hover(look.lift(ground))
        .children(icon.map(|icon| icons::draw(icon, 16.0, ink)))
        .child(
            text(label)
                .font(type_::MENU)
                .color(ink)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .on_press(press)
}

/// A square button drawn as its icon, whose tip says what it does.
pub(super) fn square(
    look: &Look,
    key: &str,
    icon: &'static rune::Icon,
    label: &str,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    icons::icon_button(look, key, icon, label, Kind::Plain, press)
        .size(BUTTON, BUTTON)
        .radius(8.0)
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
    let state = w.client.state();
    match &state.profile {
        Some(view) if view.large => {}
        Some(_) => w.dispatch(Action::EnlargeProfile),
        // From the panel beside the DM.
        None => {
            if let Some(dm) = state.one_to_one().map(|room| room.id.clone()) {
                w.dispatch(Action::ShowDmProfile(dm));
            }
        }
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
    .w_full()
}

/// About how many characters of a bio a card has room for on a line.
const LINE: usize = 50;

/// The bio: its first `lines` and "View full bio" under them if there's
/// more, or whole without.
pub(super) fn bio(w: &Window, look: &Look, profile: &Profile, lines: Option<usize>) -> El {
    let whole =
        || icebreak_rune_kit::markdown::field(w, format!("bio/{}", profile.id), &profile.bio);
    let Some(first) = lines.and_then(|lines| first_lines(&profile.bio, lines)) else {
        return whole();
    };
    let most = look.size.body().line_height * lines.unwrap_or_default() as f32;
    let first = icebreak_rune_kit::markdown::field(w, format!("bio-first/{}", profile.id), first);
    col()
        .w_full()
        .gap(4.0)
        // A single line longer than that is cut.
        .child(col().w_full().max_h(most).clip_rounded(0.0).child(first))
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

/// The whole lines of a bio that fit in about `most` of a card's, at least
/// one; none when all of it does.
fn first_lines(bio: &str, most: usize) -> Option<&str> {
    let mut taken = 0;
    let mut end = 0;
    for line in bio.split_inclusive('\n') {
        taken += line.trim_end().chars().count().div_ceil(LINE).max(1);
        if taken > most {
            let end = if end == 0 { line.len() } else { end };
            return Some(bio[..end].trim_end());
        }
        end += line.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_bio_is_cut_between_its_lines() {
        assert_eq!(first_lines("one\ntwo", 2), None);
        assert_eq!(first_lines("one\n\ntwo\nthree", 3), Some("one\n\ntwo"));
        let long = "x".repeat(LINE * 3);
        assert_eq!(first_lines(&long, 2), Some(long.as_str()));
        assert_eq!(first_lines(&format!("é\n{long}"), 2), Some("é"));
    }
}
