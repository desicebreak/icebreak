//! What the full profile's tabs and the profile editor's show: the call
//! someone is in, their activities and what they did lately, their board's
//! widgets with its games, and their wishlist.

use crate::menu::activity::WindowMenuActivity;
use icebreak_rune_kit::icons;
use std::{collections::HashSet, sync::Arc};

use icebreak_app_state::{Action, ActivityButtonPress, Relation};
use icebreak_discord_proto::activity::{self, Activity};
use icebreak_model::chat::{Profile, ProfileGame, ProfileWidget, WishlistItem};
use icebreak_text::i18n::{self, tr};
use rune::{El, SurfaceFit, Tx, col, el, row, text};

pub use icebreak_rune_kit::profile_look::pictures;
use icebreak_rune_kit::profile_look::{game_tag, party_line, time_ago, timer, voice_spot};
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

/// What a widget's Show more reveals: the games it shows first.
type Toggle = fn(&mut Window, usize);

/// A line of words under a tab's heading.
pub fn note(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::SMALL)
        .color(look.secondary)
        .wrap()
}

fn tile(look: &Look) -> El {
    col()
        .w_full()
        .padding(12.0)
        .gap(6.0)
        .radius(10.0)
        .fill(look.raised)
}

/// A picture on the Board, Wishlist or Activity tab; what has none shows
/// its name's first letter.
pub(super) fn showcase(
    w: &Window,
    look: &Look,
    url: Option<&str>,
    name: &str,
    side: (f32, f32),
    initial: f32,
) -> El {
    let picture = url
        .and_then(|url| w.client.state().pictures.get(url))
        .and_then(|picture| icebreak_rune_kit::pictures::image_fit(picture, SurfaceFit::Fill));
    match picture {
        Some(picture) => picture.size(side.0, side.1).radius(8.0),
        None => el()
            .size(side.0, side.1)
            .radius(8.0)
            .fill(look.field)
            .center()
            .child(
                text(
                    name.chars()
                        .find(|c| c.is_alphanumeric())
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_default(),
                )
                .font(rune::TextStyle::new(initial, 700.0))
                .color(look.muted),
            ),
    }
}

/// The voice channel someone is in, as Discord's voice card shows it: "In
/// voice", the channel and its server, up to four of the faces there, and
/// Join, or Open once this account is in it ("Join Voice" and "Open Voice"
/// on the popout), with no button for a channel it may not join. None when
/// they're in no voice channel this account can see.
pub fn voice_card(w: &Window, look: &Look, person: &str, popout: bool) -> Option<El> {
    let state = w.client.state();
    let (room, channel, server) = voice_spot(state, person)?;
    let listed = state.rooms.iter().find(|listed| listed.id == room);
    let mut faces = row().gap(2.0);
    for face in listed
        .iter()
        .flat_map(|listed| listed.people.iter())
        .take(4)
    {
        faces = faces.child(
            w.icon(face.avatar.as_deref(), 24.0, 12.0)
                .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, &face.name, 24.0)),
        );
    }
    let here = state.voice.active() && state.voice.room.as_deref() == Some(room);
    let (label, id) = (
        match (here, popout) {
            (true, true) => tr("Open Voice"),
            (true, false) => tr("Open"),
            (false, true) => tr("Join Voice"),
            (false, false) => tr("Join"),
        },
        room.to_owned(),
    );
    let mut spot = row().w_full().gap(12.0).items_center().child(
        col()
            .grow(1.0)
            .min_w(0.0)
            .gap(2.0)
            .child(
                text(channel)
                    .font(type_::HEADING)
                    .color(look.text)
                    .truncate(),
            )
            .child(
                text(i18n::fill(tr("in {}"), &[&server]))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
            ),
    );
    if !listed.is_some_and(|listed| listed.join_locked) {
        spot = spot.child(
            icebreak_rune_kit::widgets::small_button(
                look,
                format!("profile/voice-go/{person}"),
                label,
                icebreak_rune_kit::widgets::Kind::Plain,
                move |w| {
                    if here {
                        w.dispatch(Action::SelectRoom(id.clone()));
                    } else {
                        w.dispatch(Action::RequestJoinVoice(id.clone()));
                    }
                },
            )
            // Its tile on the full profile is as light as a plain button.
            .fill(if popout { look.raised } else { look.active }),
        );
    }
    let there = listed.iter().flat_map(|listed| listed.people.iter());
    let faces_of = there.take(4).filter_map(|face| face.avatar.as_deref());
    Some(
        w.loading(
            col()
                .key(format!("profile/voice/{person}"))
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(
                            text(tr("In voice"))
                                .font(type_::SMALL)
                                .color(look.text)
                                .grow(1.0),
                        )
                        .child(faces),
                )
                .child(spot),
            faces_of,
        ),
    )
}

/// An activity as its card lays it out: its heading, a title, up to two
/// lines, the party, how long it has run, and its Rich Presence buttons
/// when it's someone else's.
fn activity_card(
    w: &Window,
    look: &Look,
    activity: &Activity,
    profile: &Profile,
    own: bool,
) -> Option<El> {
    let user = (!own).then_some(profile.id.as_str());
    let heading = activity.heading()?;
    let text_of = |words: &Option<Box<str>>| words.as_deref().map(str::to_owned);
    let spotify = activity.spotify();
    let playing = activity.kind == activity::Kind::Playing;
    let (details, state) = (text_of(&activity.details), text_of(&activity.state));
    let (title, mut lines) = if spotify {
        (
            details.unwrap_or_else(|| activity.name.to_string()),
            state
                .map(|state| activity::artists(&state))
                .into_iter()
                .collect::<Vec<_>>(),
        )
    } else if playing {
        let state = state.filter(|_| activity.party.is_none());
        (
            activity.name.to_string(),
            [details, state].into_iter().flatten().collect(),
        )
    } else {
        (
            details.unwrap_or_else(|| activity.name.to_string()),
            state.into_iter().collect(),
        )
    };
    if playing && let Some(party) = party_line(activity.state.as_deref(), activity.party) {
        lines.push(party);
    }
    let mut card = col()
        .w_full()
        .gap(3.0)
        .child(heading_row(w, look, heading, profile, own, playing))
        .child(text(title).font(type_::NAME).color(look.text).wrap());
    for line in lines {
        card = card.child(text(line).font(type_::SMALL).color(look.secondary).wrap());
    }
    // Streams have no timer; the rest count from their start, or from when
    // Discord heard of them.
    if activity.kind != activity::Kind::Streaming
        && let Some(since) = activity.start.or(activity.created).map(|ms| ms / 1000)
    {
        let ran = (icebreak_text::clock::now_ms() / 1000).saturating_sub(since);
        card = card.child(
            text(timer(ran))
                .font(type_::SMALL)
                .color(look.name(0x43b581, look.sidebar)),
        );
    }
    if activity.kind == activity::Kind::Streaming
        && let Some(url) = text_of(&activity.url)
    {
        card = card.child(icebreak_rune_kit::widgets::small_button(
            look,
            "profile/watch",
            tr("Watch"),
            icebreak_rune_kit::widgets::Kind::Plain,
            move |w| icebreak_rune_kit::link_tip::open(w, &url),
        ));
    }
    let rich = user.zip(activity.buttons.as_deref());
    if let Some((user, rich)) = rich {
        let mut buttons = row().gap(6.0).flex_wrap();
        for (index, button) in rich.list.iter().enumerate() {
            let press = Arc::new(ActivityButtonPress {
                user: user.to_owned(),
                session: text_of(&rich.session_id),
                application: text_of(&activity.application_id),
                index,
                metadata: rich.metadata,
                url: text_of(&button.url),
            });
            buttons = buttons.child(icebreak_rune_kit::widgets::small_button(
                look,
                format!("profile/activity-button/{user}/{index}"),
                button.label.to_string(),
                icebreak_rune_kit::widgets::Kind::Plain,
                move |w| w.dispatch(Action::OpenActivityButton((*press).clone())),
            ));
        }
        card = card.child(buttons);
    }
    Some(tile(look).child(card))
}

/// An activity's heading, with Discord's More menu at its end on anyone's
/// but a bot's; on one's own game it offers its privacy too.
fn heading_row(
    w: &Window,
    look: &Look,
    heading: String,
    profile: &Profile,
    own: bool,
    game: bool,
) -> El {
    let words = text(heading)
        .font(type_::SMALL)
        .color(look.muted)
        .truncate();
    let bot = w.client.state().relation(&profile.id) == Relation::Bot;
    if bot || profile.id.is_empty() {
        return words;
    }
    let (id, privacy) = (profile.id.clone(), own && game);
    row()
        .w_full()
        .gap(4.0)
        .items_center()
        .child(el().grow(1.0).min_w(0.0).child(words))
        .child(
            row()
                .key(format!("profile/activity-more/{}", profile.id))
                .role("button")
                .label(tr("More"))
                .focusable(true)
                .size(20.0, 16.0)
                .center()
                .radius(4.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut Tx| {
                    let at = tx.press_point().map_or((0.0, 0.0), |at| (at.x, at.y));
                    w.open_activity_menu(&id, privacy, at);
                })
                .child(rune::icon(&icons::ELLIPSIS, 14.0).color(look.secondary)),
        )
}

/// The first activity as the panel's card shows it.
pub fn first_activity_card(w: &Window, look: &Look, profile: &Profile) -> Option<El> {
    let own = w.client.state().discord().user.as_deref() == Some(profile.id.as_str());
    let activities = if profile.activities.is_empty() && own {
        &w.client.state().discord().activities
    } else {
        &profile.activities
    };
    activity::shown(activities)
        .into_iter()
        .find_map(|activity| activity_card(w, look, activity, profile, own))
}

/// Someone's activities, as their cards, the call they're in first.
pub fn activity_cards(w: &Window, look: &Look, profile: &Profile, popout: bool) -> Vec<El> {
    let state = w.client.state();
    let own = state.discord().user.as_deref() == Some(profile.id.as_str());
    let activities = if profile.activities.is_empty() && own {
        &state.discord().activities
    } else {
        &profile.activities
    };
    let mut cards = Vec::new();
    if let Some(card) = voice_card(w, look, &profile.id, popout) {
        cards.push(tile(look).child(card));
    }
    cards.extend(
        activity::shown(activities)
            .into_iter()
            .filter_map(|activity| activity_card(w, look, activity, profile, own)),
    );
    cards
}

/// What they did lately from Discord's outbox, under its heading.
pub fn recent(w: &Window, look: &Look, profile: &Profile) -> Vec<El> {
    let mut list = Vec::new();
    if !profile.recent.is_empty() {
        list.push(
            text(tr("Recent activity"))
                .font(type_::HEADING)
                .color(look.secondary),
        );
    }
    for entry in &profile.recent {
        let mut lines = col().grow(1.0).min_w(0.0).gap(2.0).child(
            text(&entry.title)
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        );
        if !entry.subtitle.is_empty() {
            lines = lines.child(
                text(&entry.subtitle)
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
            );
        }
        if let Some(at) = entry.at {
            let music = if entry.music { "\u{266b} " } else { "" };
            let mut when = format!("{music}{}", time_ago(at));
            if let Some(days) = entry.streak {
                when = format!("{when}  \u{26a1} {days}x Streak");
            }
            lines = lines.child(text(when).font(type_::SMALL).color(look.muted));
        }
        list.push(
            row()
                .w_full()
                .padding(12.0)
                .gap(12.0)
                .items_center()
                .radius(10.0)
                .fill(look.raised)
                .child(showcase(
                    w,
                    look,
                    entry.picture.as_deref(),
                    &entry.title,
                    (60.0, 60.0),
                    22.0,
                ))
                .child(lines),
        );
    }
    list
}

/// How Discord's client lays out a widget of games: Favorite Game and
/// Games in Rotation as cards, with what was said and the tags beside the
/// cover, Want to Play and Games I Like as a grid of covers. Each shows its
/// first `preview` games until expanded, and holds at most `most`.
struct Layout {
    details: bool,
    preview: usize,
    most: usize,
}

fn layout(widget: &ProfileWidget) -> Layout {
    let (details, preview, most) = match widget.title.as_str() {
        "Favorite Game" => (true, 1, 1),
        "Games in Rotation" => (true, 2, 5),
        _ => (false, 8, 20),
    };
    Layout {
        details,
        preview,
        most,
    }
}

/// How many of a widget's games show before it's expanded: on a card `wide`
/// points wide, two lines of covers when that's more than Discord shows.
fn preview(widget: &ProfileWidget, wide: Option<f32>) -> usize {
    let layout = layout(widget);
    let Some(wide) = wide.filter(|_| !layout.details) else {
        return layout.preview;
    };
    let across = ((wide - 2.0 * CARD_PAD + COVER_GAP) / (COVER.0 + COVER_GAP)) as usize;
    layout.preview.max(2 * across)
}

/// A board card's padding, and its covers' size and the gap between them.
const CARD_PAD: f32 = 14.0;
const COVER: (f32, f32) = (82.0, 110.0);
const COVER_GAP: f32 = 10.0;
/// About how wide a card is in the editor.
const EDITOR: f32 = 440.0;

fn cover(w: &Window, game: &ProfileGame) -> El {
    showcase(w, &w.look, game.icon.as_deref(), &game.name, COVER, 22.0).label(&game.name)
}

/// The board's widgets, each with its games. `prefix` keys the cards;
/// `wide` is how wide each is, and none in the editor, whose cards say how
/// many games they take.
pub fn board_cards(
    w: &Window,
    profile: &Profile,
    expanded: &HashSet<usize>,
    prefix: &str,
    wide: Option<f32>,
    toggle: Toggle,
) -> Vec<El> {
    let look = &w.look;
    let mut list = Vec::new();
    for (index, widget) in profile.widgets.iter().enumerate() {
        if let Some(shown) = &widget.card {
            list.push(super::profile_game_card::view(
                w,
                widget,
                shown,
                wide.unwrap_or(EDITOR),
            ));
            continue;
        }
        let open = expanded.contains(&index);
        let first = preview(widget, wide).min(widget.games.len());
        let visible = if open {
            &widget.games[..]
        } else {
            &widget.games[..first]
        };
        let layout = layout(widget);
        let mut card = col().w_full().gap(10.0).child(
            text(&widget.title)
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        );
        if wide.is_none() && widget.lists_games && !widget.games.is_empty() {
            card = card.child(
                text(if layout.most == 1 {
                    tr("Choose 1 game").to_owned()
                } else {
                    i18n::fill(tr("Add up to {} games"), &[&layout.most])
                })
                .font(type_::SMALL)
                .color(look.secondary),
            );
        }
        if widget.lists_games && !layout.details {
            let mut grid = row().w_full().gap(COVER_GAP).flex_wrap();
            for game in visible {
                grid = grid.child(cover(w, game));
            }
            card = card.child(grid);
        }
        for game in visible.iter().filter(|_| layout.details) {
            let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(
                text(&game.name)
                    .font(type_::ROW)
                    .color(look.text)
                    .truncate(),
            );
            if let Some(comment) = &game.comment {
                words = words.child(
                    text(comment)
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .wrap(),
                );
            }
            if !game.tags.is_empty() {
                let mut tags = row().gap(4.0).flex_wrap();
                for tag in &game.tags {
                    tags =
                        tags.child(
                            row().px(6.0).py(2.0).radius(8.0).fill(look.field).child(
                                text(game_tag(tag)).font(type_::SMALL).color(look.secondary),
                            ),
                        );
                }
                words = words.child(tags);
            }
            card = card.child(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(cover(w, game))
                    .child(words),
            );
        }
        if first < widget.games.len() {
            card = card.child(icebreak_rune_kit::widgets::small_button(
                look,
                format!("{prefix}/widget/{index}"),
                if open {
                    tr("Show less")
                } else {
                    tr("Show more")
                },
                icebreak_rune_kit::widgets::Kind::Plain,
                move |w| toggle(w, index),
            ));
        }
        if !widget.lists_games {
            card = card.child(
                text(tr("This one only shows in Discord for now."))
                    .font(type_::SMALL)
                    .color(look.muted),
            );
        }
        list.push(tile(look).padding(CARD_PAD).child(card));
    }
    list
}

/// The wishlist's items, three to a row.
pub fn wishlist_cards(w: &Window, items: &[WishlistItem]) -> El {
    let look = &w.look;
    let mut cards = row().w_full().gap(12.0).flex_wrap();
    for item in items {
        cards = cards.child(
            col()
                .w(168.0)
                .padding(10.0)
                .gap(8.0)
                .radius(12.0)
                .fill(look.raised)
                .child(showcase(
                    w,
                    look,
                    item.picture.as_deref(),
                    &item.name,
                    (148.0, 148.0),
                    40.0,
                ))
                .child(
                    text(&item.name)
                        .font(type_::ROW)
                        .color(look.text)
                        .truncate(),
                ),
        );
    }
    cards
}
