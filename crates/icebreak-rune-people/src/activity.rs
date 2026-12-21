//! The member list's Activity panel: what the people of the open server
//! are playing, listening to or watching, as Discord's feed gives it. The
//! eye hides the cards; the first three show until the panel is opened.

use icebreak_app_state::{Action, AppState, Navigation};
use icebreak_discord_proto::activity_feed::Kind;
use icebreak_model::chat::{ActivityKind, ChatMember, FeedEntry, Presence};
use icebreak_model::ids::split_room;
use icebreak_rune_kit::icons;
use icebreak_text::{
    clock,
    i18n::{fill, tr},
};
use rune::{El, col, el, row, text};

use icebreak_rune_kit::widgets::{avatar, line};
use icebreak_rune_kit::{look::type_, window::Window};

/// How many cards show before the panel is opened.
const FIRST_CARDS: usize = 3;

/// A card of the panel, from Discord's feed.
struct Card {
    id: String,
    name: String,
    avatar: Option<String>,
    game: String,
    since: String,
    glyph: &'static rune::Icon,
    live: bool,
}

/// What the room's Activity panel shows: Discord's feed, in its order, of
/// those `state.activity_people` says it may show. Between two channels of
/// a server the last answer shows until this one's comes.
fn cards(state: &AppState, room: &str, members: &[ChatMember], now_ms: u64) -> Vec<Card> {
    let Some((asked, people)) = &state.activity_people else {
        return Vec::new();
    };
    let server = |room: &str| split_room(room).map(|(server, _)| server.to_owned());
    if server(asked) != server(room) {
        return Vec::new();
    }
    // What their presence says of it, which is more than the feed does.
    let doing = |member: &ChatMember, entry: &FeedEntry| {
        member
            .activities
            .iter()
            .find(|activity| match entry.kind {
                Kind::Game | Kind::Launched => {
                    activity.kind == ActivityKind::Playing && activity.name == entry.title
                }
                Kind::Listened => activity.kind == ActivityKind::Listening,
                Kind::Watched => activity.kind == ActivityKind::Watching,
                Kind::TopGame | Kind::TopArtist => false,
            })
            .cloned()
    };
    state
        .activity_feed
        .iter()
        .filter_map(|entry| {
            let person = people.iter().find(|person| person.id == entry.author)?;
            let live = entry.live_at(now_ms);
            let member = live
                .then(|| members.iter().find(|member| *member.id == *entry.author))
                .flatten();
            // Discord's client leaves out what someone offline "is" doing.
            if member.is_some_and(|member| member.presence == Some(Presence::Offline)) {
                return None;
            }
            let activity = member.and_then(|member| doing(member, entry));
            let since = match (entry.hours, entry.tracks) {
                (Some(hours), _) if entry.kind == Kind::TopGame => {
                    fill(tr("Most played: {}h"), &[&hours])
                }
                (_, Some(tracks)) if entry.kind == Kind::TopArtist => {
                    fill(tr("{} tracks this week"), &[&tracks])
                }
                _ if live => running_for(
                    activity
                        .as_ref()
                        .and_then(|activity| activity.start)
                        .unwrap_or(entry.at_ms),
                    now_ms,
                ),
                _ => finished_ago(entry.at_ms, now_ms),
            };
            Some(Card {
                id: person.id.to_string(),
                name: person.name.to_string(),
                avatar: (!person.avatar.is_empty()).then(|| person.avatar.to_string()),
                glyph: match entry.kind {
                    Kind::Game | Kind::Launched => &icons::GAMEPAD,
                    Kind::Listened => &icons::MUSIC,
                    Kind::Watched => &icons::TV,
                    Kind::TopGame | Kind::TopArtist => &icons::TROPHY,
                },
                live,
                game: entry.title.to_string(),
                since,
            })
        })
        .collect()
}

/// A running time as the panel words it: "for 12 min".
fn running_for(started_ms: u64, now_ms: u64) -> String {
    let minutes = now_ms.saturating_sub(started_ms) / 60_000;
    match minutes {
        0 => tr("just started").to_owned(),
        1..=59 => fill(tr("for {} min"), &[&minutes]),
        60..=1439 => fill(tr("for {} hr"), &[&(minutes / 60)]),
        _ => fill(tr("for {} d"), &[&(minutes / 1440)]),
    }
}

/// How long ago something finished as the panel words it, in Discord's
/// steps: "3h ago", "2d ago".
fn finished_ago(at_ms: u64, now_ms: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    let seconds = now_ms.saturating_sub(at_ms) / 1000;
    match seconds {
        0..MINUTE => fill(tr("{}s ago"), &[&seconds]),
        MINUTE..HOUR => fill(tr("{}m ago"), &[&(seconds / MINUTE)]),
        _ if seconds < 12 * HOUR => fill(tr("{}h ago"), &[&(seconds / HOUR)]),
        _ if seconds < 9 * DAY => fill(tr("{}d ago"), &[&(seconds / DAY).max(1)]),
        _ if seconds < 28 * DAY => fill(tr("{}w ago"), &[&(seconds / (7 * DAY))]),
        _ => fill(tr("{}mo ago"), &[&(seconds / (30 * DAY)).max(1)]),
    }
}

/// The Activity panel over the list: "Activity — N" with its eye and
/// chevron, then the first three cards (all of them once it's opened).
pub fn panel(w: &Window) -> Option<El> {
    let state = w.client.state();
    if !matches!(state.navigation, Navigation::Server(_)) {
        return None;
    }
    let room = state.selected.as_deref()?;
    let members = state.members.as_ref()?.as_ref().ok()?;
    let cards = cards(state, room, members, clock::now_ms());
    if cards.is_empty() {
        return None;
    }
    let look = &w.look;
    let hidden = state.activity_cards_hidden;
    let open = w.areas.server_admin.activity_open;
    let opens = cards.len() > FIRST_CARDS || hidden;
    let shown = if hidden {
        0
    } else if open {
        cards.len()
    } else {
        cards.len().min(FIRST_CARDS)
    };
    let eye = if hidden {
        tr("Show Activity Cards")
    } else {
        tr("Hide Activity Cards")
    };
    let mut head = row()
        .key("activity/head")
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(4.0)
        .items_center()
        .radius(4.0)
        .child(
            text(fill(tr("Activity \u{2014} {}"), &[&cards.len()]))
                .font(type_::NAME)
                .color(look.muted)
                .grow(1.0)
                .truncate(),
        )
        .child(
            row()
                .key("activity/eye")
                .role("button")
                .label(eye)
                .focusable(true)
                .help(eye)
                .size(24.0, 24.0)
                .center()
                .radius(4.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::ActivityCardsHidden(!hidden));
                })
                .child(
                    rune::icon(if hidden { &icons::EYE_OFF } else { &icons::EYE }, 14.0)
                        .color(look.secondary),
                ),
        );
    if opens {
        head = head
            .role("button")
            .label(eye)
            .focusable(true)
            .hover(look.hover)
            .on_press(|w: &mut Window| {
                let ui = &mut w.areas.server_admin;
                ui.activity_open = !ui.activity_open;
            })
            .child(
                rune::icon(
                    if open && !hidden {
                        &icons::CHEVRON_DOWN
                    } else {
                        &icons::CHEVRON_RIGHT
                    },
                    14.0,
                )
                .color(look.muted),
            );
    }
    let mut panel = col()
        .key("activity")
        .w_full()
        .px(8.0)
        .pt(8.0)
        .pb(8.0)
        .gap(6.0)
        .child(head);
    for card in cards.iter().take(shown) {
        panel = panel.child(card_row(w, card));
    }
    Some(col().w_full().child(panel).child(line(look)))
}

fn card_row(w: &Window, card: &Card) -> El {
    let look = &w.look;
    let tone = if card.live { look.accent } else { look.muted };
    row()
        .key(format!("activity/card/{}", card.id))
        .w_full()
        .padding(8.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .border(1.0, look.line)
        .child(avatar(
            w,
            card.avatar.as_deref(),
            &card.name,
            32.0,
            None,
            look.sidebar,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(1.0)
                .child(
                    text(card.name.clone())
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate(),
                )
                .child(
                    text(card.game.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    row()
                        .gap(4.0)
                        .child(icons::draw(card.glyph, 14.0, tone))
                        .child(text(card.since.clone()).font(type_::SMALL).color(tone)),
                ),
        )
        .child(el().w(0.0))
}
