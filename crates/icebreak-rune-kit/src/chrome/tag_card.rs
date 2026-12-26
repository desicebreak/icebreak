//! A server tag's card, as Discord's: a click on a tag beside a name in a
//! message opens the card of the server the tag is from. It shows the tag,
//! and the server's name and icon when this account is in it, while
//! Discord's answer loads; then the server's profile. A server that shows
//! its profile only to its members says so, one that failed to load offers
//! to try again, and Go to Server shows for a server this account is in.

use crate::discord;
use icebreak_app_state::{Action, AppState, Navigation, OverlayAction};
use icebreak_model::chat::ServerTag;
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{El, col, el, row, text};

use super::modal;
pub use crate::ui::chrome::Shown;
use crate::{
    look::type_,
    widgets::{Kind, button, small_button},
    window::Window,
};

/// What the card says, from the core's state.
struct Card {
    name: String,
    icon: Option<String>,
    online: Option<String>,
    members: Option<String>,
    established: Option<String>,
    description: String,
    note: &'static str,
    loading: bool,
    failed: bool,
    joined: bool,
}

fn card(shown: &Shown, state: &AppState) -> Card {
    let joined = state
        .servers
        .iter()
        .find(|server| server.id == shown.server && !server.unavailable);
    let answer = state
        .tag_server
        .as_ref()
        .filter(|(server, _)| *server == shown.server)
        .map(|(_, answer)| answer);
    let profile = answer.and_then(|answer| answer.as_ref().ok()?.as_ref());
    let (limited, failed) = (
        matches!(answer, Some(Ok(None))),
        matches!(answer, Some(Err(_))),
    );
    let known = joined.map(|server| server.name.as_str());
    let name = match (profile, limited, failed) {
        (Some(profile), ..) => profile.name.as_str(),
        (None, true, _) => known.unwrap_or(tr("Private Server")),
        (None, _, true) => known.unwrap_or(tr("Unknown Server")),
        _ => known.unwrap_or_default(),
    };
    let count = |count: Option<u64>, one: &str, many: &str| {
        count.map(|count| {
            let words = if count == 1 { one } else { many };
            format!(
                "{} {words}",
                icebreak_app_conversation::emoji_card::grouped(count)
            )
        })
    };
    Card {
        name: name.to_owned(),
        icon: profile
            .and_then(|profile| profile.icon.clone())
            .or_else(|| joined.and_then(|server| server.icon.clone())),
        online: count(
            profile.and_then(|profile| profile.online),
            tr("Online"),
            tr("Online"),
        ),
        members: count(
            profile.and_then(|profile| profile.members),
            tr("Member"),
            tr("Members"),
        ),
        established: profile
            .map(|profile| clock::month(profile.created_ms / 1000))
            .filter(|month| !month.is_empty())
            .map(|month| i18n::fill(tr("Est. {}"), &[&month])),
        description: profile.map_or_else(String::new, |profile| profile.description.clone()),
        note: match (limited, failed) {
            (true, _) => tr("The server has limited who can see this profile."),
            (_, true) => tr("Unable to load server profile"),
            _ => "",
        },
        loading: answer.is_none(),
        failed,
        joined: joined.is_some(),
    }
}

/// A tag's chip, which opens its server's card when Discord said which
/// server it's from.
pub fn chip(w: &Window, item: &str, tag: &ServerTag) -> El {
    let look = &w.look;
    let chip = row()
        .px(5.0)
        .h(18.0)
        .gap(3.0)
        .items_center()
        .radius(4.0)
        .fill(look.chip())
        .children(w.icon(tag.badge.as_deref(), 13.0, 2.0))
        .child(
            text(tag.text.to_string())
                .font(type_::SMALL)
                .color(look.secondary),
        );
    let Some(guild) = tag.guild else {
        return chip;
    };
    let server = discord::server_id(&guild.to_string());
    let letters = tag.text.to_string();
    chip.key(format!("tag/{item}"))
        .role("button")
        .label(&letters)
        .focusable(true)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::OpenServerTag(server.clone()));
            w.areas.chrome.tag = Some(Shown {
                server: server.clone(),
                text: letters.clone(),
            });
        })
}

pub fn overlay(w: &Window, shown: &Shown) -> El {
    let look = &w.look;
    let card = card(shown, w.client.state());
    let mut body = col()
        .key("tag-card")
        .w(300.0)
        .padding(16.0)
        .gap(8.0)
        .radius(12.0)
        .fill(look.raised);
    let mut head = row().w_full().gap(12.0).items_center();
    head = head.child(
        card.icon
            .as_deref()
            .and_then(|url| w.icon(Some(url), 64.0, 18.0))
            .unwrap_or_else(|| crate::widgets::initials(look, &card.name, 64.0)),
    );
    let mut names = col().grow(1.0).min_w(0.0).gap(4.0);
    if !card.name.is_empty() {
        names = names.child(
            text(card.name.clone())
                .font(type_::TITLE)
                .color(look.text)
                .truncate(),
        );
    } else if card.loading {
        names = names.child(el().w(140.0).h(16.0).radius(4.0).fill(look.hover));
    }
    names = names.child(
        row()
            .px(5.0)
            .h(18.0)
            .items_center()
            .radius(4.0)
            .fill(look.hover)
            .child(text(shown.text.clone()).font(type_::SMALL).color(look.text)),
    );
    body = body.child(head.child(names));
    if !card.note.is_empty() {
        body = body.child(
            text(card.note)
                .key("tag-card/note")
                .font(type_::ROW)
                .color(look.secondary)
                .wrap(),
        );
        if card.failed {
            let server = shown.server.clone();
            body = body.child(small_button(
                look,
                "tag-card/retry",
                tr("Unable to load server profile"),
                Kind::Plain,
                move |w| w.dispatch(Action::OpenServerTag(server.clone())),
            ));
        }
    }
    let mut counts = row().gap(12.0);
    for words in [&card.online, &card.members, &card.established]
        .into_iter()
        .flatten()
    {
        counts = counts.child(text(words.clone()).font(type_::SMALL).color(look.secondary));
    }
    body = body.child(counts);
    if !card.description.is_empty() {
        body = body.child(
            text(card.description.clone())
                .font(type_::ROW)
                .color(look.text)
                .wrap(),
        );
    }
    if card.joined {
        let server = shown.server.clone();
        body = body.child(
            button(look, "tag-card/go", tr("Go to Server"), Kind::Primary, None).on_press(
                move |w: &mut Window| {
                    w.dispatch(Action::CloseProfile);
                    w.dispatch(Action::Overlay(OverlayAction::Navigate(
                        Navigation::Server(server.clone()),
                    )));
                    w.areas.chrome.tag = None;
                },
            ),
        );
    }
    // A finger has no Escape, and an iPhone no Back.
    if w.fingers() {
        body = body.child(small_button(
            look,
            "tag-card/close",
            tr("Close"),
            Kind::Plain,
            |w| w.areas.chrome.tag = None,
        ));
    }
    modal::backdrop("tag-card", body, |w| w.areas.chrome.tag = None)
}
