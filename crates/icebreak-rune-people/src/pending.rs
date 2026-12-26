//! Pending on the Friends page: friend requests received and sent, and the
//! ones Discord takes for spam folded away.

use icebreak_app_state::{Action, AppState};
use icebreak_model::chat::FriendRequest;
use icebreak_text::i18n::tr;
use rune::El;

use crate::friends::contains_lower;
use crate::requests::{answer, line_of, page, section, words};
use icebreak_rune_kit::widgets::{Kind, small_button};
use icebreak_rune_kit::{icons, window::Window};

/// Friend requests waiting for an answer, spam left out.
pub fn incoming(state: &AppState) -> u64 {
    let requests = state.discord().friend_requests.iter();
    requests
        .filter(|request| request.incoming && !request.spam)
        .count() as u64
}

/// Pending, under the friends header.
pub(crate) fn view(w: &Window) -> El {
    let look = &w.look;
    let needle = w.friends.filter.text.trim().to_lowercase();
    let requests = &w.client.state().discord().friend_requests;
    let of = |which: fn(&FriendRequest) -> bool| -> Vec<&FriendRequest> {
        requests
            .iter()
            .filter(|request| which(request) && contains_lower(&request.name, &needle))
            .collect()
    };
    let received = of(|request| request.incoming && !request.spam);
    let sent = of(|request| !request.incoming && !request.spam);
    let spam = of(|request| request.spam);
    let mut rows = Vec::new();
    if received.is_empty() && sent.is_empty() && spam.is_empty() {
        rows.push(words(
            look,
            tr("No requests"),
            if needle.is_empty() {
                tr("There are no pending friend requests.")
            } else {
                tr("No request's name matches that.")
            },
        ));
    }
    for (label, requests) in [(tr("Received"), received), (tr("Sent"), sent)] {
        if !requests.is_empty() {
            rows.push(section(look, label, requests.len()));
            rows.extend(requests.into_iter().map(|request| person(w, request)));
        }
    }
    if !spam.is_empty() {
        rows.push(rune::row().w_full().px(10.).py(12.).child(small_button(
            look,
            "requests/spam-toggle",
            format!("{} \u{2013} {}", tr("Spam"), spam.len()),
            Kind::Plain,
            |w| w.friends.spam_open = !w.friends.spam_open,
        )));
        if w.friends.spam_open {
            rows.extend(spam.into_iter().map(|request| person(w, request)));
        }
    }
    page(w, "pending", rows)
}

fn person(w: &Window, request: &FriendRequest) -> El {
    let look = &w.look;
    let (about, ink) = if request.spam {
        (tr("Maybe spam"), look.danger)
    } else if request.incoming {
        (tr("Sent you a friend request"), look.secondary)
    } else {
        (tr("You sent a friend request"), look.secondary)
    };
    let id = request.id.as_str();
    let avatar = request.avatar.as_deref();
    let mut line = line_of(
        w,
        format!("request/{id}"),
        (&request.name, avatar),
        about,
        ink,
    );
    if request.incoming {
        let user = id.to_owned();
        let key = format!("request-accept/{id}");
        line = line.child(answer(look, key, &icons::CHECK, tr("Accept"), move |w| {
            w.dispatch(Action::Befriend(user.clone()));
        }));
    }
    let user = id.to_owned();
    let key = format!("request-remove/{id}");
    let label = if request.incoming {
        tr("Ignore")
    } else {
        tr("Cancel")
    };
    line.child(answer(look, key, &icons::X, label, move |w| {
        w.dispatch(Action::RemoveFriendRequest(user.clone()));
    }))
}
