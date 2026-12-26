//! The friends an invite can go to, in its dialog: a search over the list,
//! each friend with Invite, which sends them the dialog's link in their DM.

use std::rc::Rc;

use icebreak_app_state::{Action, InviteDialog, PlaceAction};
use icebreak_model::chat::Friend;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, avatar, small_button, typed_first},
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{Align, El, GrowthSpec, ScrollSpec, col, row, text, text_input};

const ROW: f32 = 44.0;
/// The most of the list that shows at once.
const LIST: f32 = ROW * 4.5;

/// The search and the friends it finds; none without friends, whose dialog
/// is its link alone.
pub fn list(w: &Window, dialog: &InviteDialog) -> Vec<El> {
    let look = &w.look;
    let friends = w.client.state().discord().friends.clone();
    if friends.is_empty() {
        return Vec::new();
    }
    let query = w.areas.servers.invite_query.text.trim().to_lowercase();
    let found: Rc<[usize]> = friends
        .iter()
        .enumerate()
        .filter(|(_, friend)| friend.name.to_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect();
    let search = typed_first(
        w,
        text_input(&w.areas.servers.invite_query, type_::ROW)
            .key("invite/query")
            .label(tr("Search for friends"))
            .placeholder(tr("Search for friends"), look.faint)
            .align_y(Align::Center)
            .color(look.text)
            .w_full()
            .h(36.0)
            .px(10.0)
            .radius(6.0)
            .fill(look.field)
            .on_edit(|w: &mut Window| &mut w.areas.servers.invite_query),
    );
    if found.is_empty() {
        let none = text(tr("No one found.")).font(type_::ROW).color(look.muted);
        return vec![search, none];
    }
    let (keyed, keys) = (friends.clone(), found.clone());
    let (seen, shown) = (friends.clone(), found.clone());
    let ready = dialog.link.is_some() && !dialog.making;
    let invited = dialog.invited.clone();
    let count = found.len();
    let list = col()
        .key("invite/friends")
        .w_full()
        .h((count as f32 * ROW).min(LIST))
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    count,
                    ROW,
                    move |_: &Window, at| keyed[keys[at]].id.clone().into(),
                    move |w: &Window, at| {
                        let friend = &friends[found[at]];
                        let sent = invited.iter().find(|(id, _)| *id == friend.id);
                        person(w, friend, ready, sent.map(|(_, sent)| *sent))
                    },
                )
                .on_visible_rows(move |w: &mut Window, range| {
                    if !w.client.state().preview {
                        let urls = w.missing(
                            shown
                                .get(range.start..range.end.min(shown.len()))
                                .unwrap_or_default()
                                .iter()
                                .filter_map(|&at| seen[at].avatar.as_deref()),
                        );
                        w.load(urls);
                    }
                    false
                }),
        );
    vec![search, list]
}

/// A friend, with Invite, or that it's on its way or sent.
fn person(w: &Window, friend: &Friend, ready: bool, sent: Option<bool>) -> El {
    let look = &w.look;
    let line = row()
        .w_full()
        .h(ROW)
        .px(4.0)
        .gap(10.0)
        .items_center()
        .child(avatar(
            w,
            friend.avatar.as_deref(),
            &friend.name,
            32.0,
            None,
            look.sidebar,
        ))
        .child(
            text(friend.name.clone())
                .font(type_::NAME)
                .color(look.text)
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .truncate(),
        );
    if let Some(sent) = sent {
        return line.child(
            text(if sent { tr("Sent") } else { tr("Sending...") })
                .font(type_::SMALL)
                .color(look.muted)
                .mr(12.0),
        );
    }
    let user = friend.id.clone();
    let invite = small_button(
        look,
        format!("invite/friend/{user}"),
        tr("Invite"),
        Kind::Plain,
        move |w| w.dispatch(Action::Place(PlaceAction::InviteFriend(user.clone()))),
    );
    // Greyed until there's a link to send.
    line.child(if ready { invite } else { invite.opacity(0.5) })
}
