//! The member list's Activity panel: what the people of the open server
//! are playing, listening to or watching, as Discord's feed gives it. The
//! eye hides the cards; the first three show until the panel is opened.

use icebreak_app_state::{Action, AppState, Navigation};
use icebreak_model::activity_feed::Kind;
use icebreak_model::chat::{ActivityKind, ChatMember, FeedEntry, FeedPerson, Presence};
use icebreak_model::ids::split_room;
use icebreak_rune_kit::icons;
use icebreak_text::{
    clock,
    i18n::{fill, tr},
};
use rune::{El, GrowthSpec, ScrollSpec, col, el, row, text};
use std::rc::Rc;

use icebreak_rune_kit::widgets::avatar;
use icebreak_rune_kit::{look::type_, window::Window};

/// How many cards show before the panel is opened.
const FIRST_CARDS: usize = 3;

/// A card of the panel, from Discord's feed.
struct Card {
    id: String,
    name: String,
    avatar: Option<String>,
    picture: Option<String>,
    game: String,
    /// The colour of their name here, while the list has them.
    color: Option<u32>,
    /// How many days running they played it.
    streak: Option<u32>,
    since: String,
    glyph: &'static rune::Icon,
    live: bool,
}

/// The pictures the panel draws before it's opened.
pub(crate) fn first_pictures(
    state: &AppState,
    people: &[FeedPerson],
    members: &[ChatMember],
) -> impl Iterator<Item = String> {
    let limit = if state.activity_cards_hidden {
        0
    } else {
        FIRST_CARDS
    };
    let (_, cards) = cards(state, people, members, clock::now_ms(), limit);
    cards
        .into_iter()
        .flat_map(|card| [card.avatar, card.picture])
        .flatten()
}

/// What a room's Activity panel shows: Discord's feed, in its order, of
/// `people`, those it may show.
fn cards(
    state: &AppState,
    people: &[FeedPerson],
    members: &[ChatMember],
    now_ms: u64,
    limit: usize,
) -> (usize, Vec<Card>) {
    // What their presence says of it, which is more than the feed does.
    fn doing<'a>(
        member: &'a ChatMember,
        entry: &FeedEntry,
    ) -> Option<&'a icebreak_model::activity::Activity> {
        member.activities.iter().find(|activity| match entry.kind {
            Kind::Game | Kind::Launched => {
                activity.kind == ActivityKind::Playing && activity.name == entry.title
            }
            Kind::Listened => activity.kind == ActivityKind::Listening,
            Kind::Watched => activity.kind == ActivityKind::Watching,
            Kind::TopGame | Kind::TopArtist => false,
        })
    }
    let mut total = 0;
    let rows = state
        .activity_feed
        .iter()
        .filter_map(|entry| {
            let person = people.iter().find(|person| person.id == entry.author)?;
            let live = entry.live_at(now_ms);
            let listed = members.iter().find(|member| *member.id == *entry.author);
            let member = listed.filter(|_| live);
            // Discord's client leaves out what someone offline "is" doing.
            if member.is_some_and(|member| member.presence == Some(Presence::Offline)) {
                return None;
            }
            // The heading counts the full feed. Hidden cards need no
            // formatted strings, artwork URLs or per-row handlers.
            total += 1;
            if total > limit {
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
                        .and_then(|activity| activity.start)
                        .unwrap_or(entry.at_ms),
                    now_ms,
                ),
                _ => finished_ago(entry.at_ms, now_ms),
            };
            let picture = activity
                .and_then(|a| a.large_image.as_deref())
                .or(entry.picture.as_deref())
                .filter(|url| !url.is_empty())
                .map(|url| icebreak_discord_proto::activity::small_picture(url).into_owned());
            Some(Card {
                picture,
                id: person.id.to_string(),
                name: person.name.to_string(),
                avatar: (!person.avatar.is_empty()).then(|| person.avatar.to_string()),
                glyph: match entry.kind {
                    Kind::Game | Kind::Launched => &icons::GAMEPAD,
                    Kind::Listened => &icons::MUSIC,
                    Kind::Watched => &icons::TV,
                    Kind::TopGame | Kind::TopArtist => &icons::TROPHY,
                },
                color: listed.and_then(|member| member.color),
                streak: entry.streak,
                live,
                game: entry.title.to_string(),
                since,
            })
        })
        .collect();
    (total, rows)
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
    // Between two channels of a server the last answer shows until this
    // one's comes.
    let (asked, people) = state.activity_people.as_ref()?;
    if split_room(asked).map(|(id, _)| id) != split_room(room).map(|(id, _)| id) {
        return None;
    }
    let look = &w.look;
    let hidden = state.activity_cards_hidden;
    let open = w.areas.server_admin.activity_open;
    let limit = if hidden {
        0
    } else if open {
        usize::MAX
    } else {
        FIRST_CARDS
    };
    let (total, cards) = cards(state, people, members, clock::now_ms(), limit);
    if total == 0 {
        return None;
    }
    let opens = total > FIRST_CARDS && !hidden;
    let shown = cards.len();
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
        .items_center()
        .radius(4.0)
        .child(
            text(fill(tr("Activity \u{2014} {}"), &[&total]))
                .font(rune::TextStyle::new(14., 600.))
                .color(look.muted)
                .shrink()
                .truncate(),
        )
        .child(
            row()
                .key("activity/eye")
                .role("button")
                .label(eye)
                .focusable(true)
                .help(eye)
                .size(22.0, 24.0)
                .center()
                .radius(4.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.prefs.put("activity_cards_hidden", &!hidden);
                    w.dispatch(Action::ActivityCardsHidden(!hidden));
                })
                .child(
                    rune::icon(if hidden { &icons::EYE_OFF } else { &icons::EYE }, 14.0)
                        .color(look.secondary),
                ),
        );
    if opens {
        head = head
            .child(el().grow(1.0))
            .role("button")
            .label(tr("Activity"))
            .focusable(true)
            .hover(look.hover)
            .on_press(|w: &mut Window| {
                let ui = &mut w.areas.server_admin;
                ui.activity_open = !ui.activity_open;
            })
            .child(icebreak_rune_kit::motion::chevron(
                open && !hidden,
                14.0,
                look.muted,
            ));
    }
    let panel = col()
        .key("activity")
        .w_full()
        .px(8.)
        .pt(14.)
        .gap(4.)
        .child(head);
    if shown == 0 {
        return Some(panel);
    }
    // Leave room for members even with a long feed or a short window.
    const PITCH: f32 = 78.;
    // Cards sit 8 apart; the last has nothing under it.
    let height = (shown as f32 * PITCH - 8.).min((w.mobile.layout().height * 0.45).max(PITCH));
    let cards = Rc::new(cards);
    let keys = cards.clone();
    let rows = cards.clone();
    let list = col()
        .key("activity/cards")
        .w_full()
        .growth(GrowthSpec::default())
        .scroll_anchor_off_top()
        .virtual_rows(
            shown,
            PITCH,
            move |_: &Window, i| format!("activity/slot/{i}/{}", keys[i].id).into(),
            move |w: &Window, i| {
                let slot = if i + 1 == shown { PITCH - 8. } else { PITCH };
                col().w_full().h(slot).child(card_row(w, &rows[i]))
            },
        )
        .on_visible_rows(move |w: &mut Window, range| {
            let urls = w.missing(
                cards
                    .get(range)
                    .unwrap_or_default()
                    .iter()
                    .flat_map(|card| [card.avatar.as_deref(), card.picture.as_deref()])
                    .flatten(),
            );
            w.load(urls);
            false
        });
    Some(
        panel.child(
            col()
                .key("activity/scroll")
                .w_full()
                .h(height)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        ),
    )
}

fn card_row(w: &Window, card: &Card) -> El {
    let look = &w.look;
    let tone = if card.live {
        icebreak_rune_kit::look::rgb(if look.raised.luminance() < 0.18 {
            0x43b581
        } else {
            0x157347
        })
    } else {
        look.muted
    };
    let user = card.id.clone();
    let byline = row()
        .w_full()
        .mb(4.)
        .gap(5.)
        .items_center()
        .child(avatar(
            w,
            card.avatar.as_deref(),
            &card.name,
            16.,
            None,
            look.raised,
        ))
        .child(
            text(&card.name)
                .font(type_::SMALL)
                .color(match card.color {
                    Some(color) if w.prefs.flag("name_colours", true) => {
                        look.name(color, look.raised)
                    }
                    _ => look.secondary,
                })
                .truncate()
                .shrink(),
        );
    let details = col()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .child(byline)
        .child(
            text(&card.game)
                .font(rune::TextStyle::new(14., 600.))
                .color(look.text)
                .truncate(),
        )
        .child(
            row()
                .gap(4.)
                .items_center()
                .child(icons::draw(card.glyph, 14., tone))
                .child(text(&card.since).font(type_::SMALL).color(tone).truncate())
                .children(card.streak.map(|days| {
                    row()
                        .key("activity/streak")
                        .pl(6.)
                        .gap(3.)
                        .items_center()
                        .min_w(0.)
                        .shrink()
                        .help(fill(tr("Played {} days in a row"), &[&days]))
                        .child(icons::draw(&icons::BOLT, 12., look.secondary))
                        .child(
                            text(fill(tr("{}x Streak"), &[&days]))
                                .font(type_::SMALL)
                                .color(look.secondary)
                                .truncate(),
                        )
                })),
        );
    let art = w.icon(card.picture.as_deref(), 48., 8.).unwrap_or_else(|| {
        row()
            .size(48., 48.)
            .center()
            .radius(8.)
            .fill(look.active)
            .child(icons::draw(card.glyph, 24., look.secondary))
    });
    row()
        .key(format!("activity/card/{}", card.id))
        .role("button")
        .label(&card.name)
        .focusable(true)
        .w_full()
        .h(70.)
        .px(8.)
        .gap(8.)
        .items_center()
        .radius(8.)
        .fill(look.raised)
        .border(1., look.line)
        .hover(look.hover)
        .child(details)
        .child(art.key("activity/art"))
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::ShowProfile {
                user: user.clone(),
                large: false,
            });
        })
}
