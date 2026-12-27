//! The cards of Active Now, made from the friends' presence as Discord's
//! `NowPlayingViewStore` makes them.

use std::{cmp::Reverse, collections::HashMap};

use icebreak_app_state::AppState;
use icebreak_model::chat::{Activity, ActivityKind, ChatRoom, Friend, Presence};
use icebreak_text::i18n::{self, tr};

/// The most faces a row shows before "+N".
const FACES: usize = 3;
/// Xbox's application, whose games Discord tells apart by name.
const XBOX: &str = "438122941302046720";

pub(super) struct Someone {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) avatar: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RowKind {
    /// The voice channel they're in: its server, the channel, who's there.
    Voice,
    /// A game several friends play: the game, how many.
    Game,
    /// What one of them is doing in full, and how long since it started.
    Detail,
}

pub(super) struct CardRow {
    pub(super) kind: RowKind,
    pub(super) title: String,
    pub(super) detail: String,
    pub(super) icon: Option<String>,
    pub(super) named: String,
    pub(super) start: Option<u64>,
    pub(super) faces: Vec<Someone>,
    pub(super) more: usize,
    /// A voice channel's room, which a click opens.
    pub(super) room: Option<String>,
}

pub(super) struct Card {
    pub(super) title: String,
    pub(super) doing: String,
    pub(super) start: Option<u64>,
    pub(super) face: Someone,
    pub(super) icon: Option<Box<str>>,
    pub(super) decoration: Option<std::sync::Arc<str>>,
    pub(super) presence: Option<Presence>,
    pub(super) rows: Vec<CardRow>,
}

/// "13m", "1h", "2d", as Discord's Active Now times a game.
pub(super) fn since(seconds: u64) -> String {
    match seconds {
        seconds if seconds < 3600 => format!("{}m", (seconds / 60).max(1)),
        seconds if seconds < 86400 => format!("{}h", seconds / 3600),
        seconds => format!("{}d", seconds / 86400),
    }
}

/// "01:19:45 elapsed".
pub(super) fn elapsed(seconds: u64) -> String {
    i18n::fill(
        tr("{0}:{1}:{2} elapsed"),
        &[
            &format!("{:02}", seconds / 3600),
            &format!("{:02}", seconds / 60 % 60),
            &format!("{:02}", seconds % 60),
        ],
    )
}

/// "A", "A and B", "A, B, and 1 other", "A, B, and 4 others".
pub(super) fn names(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [one, two] => i18n::fill(tr("{0} and {1}"), &[one, two]),
        [one, two, rest @ ..] => {
            let others = i18n::trn("{n} other", "{n} others", rest.len());
            i18n::fill(tr("{0}, {1}, and {2}"), &[one, two, &others])
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Group<'a> {
    Voice(&'a str),
    Party(&'a str),
    Person(&'a str),
}

/// Discord's order: cards of more than one person first, then those in
/// voice, then those doing something, Spotify's after the rest, then by name.
type Order = (Reverse<bool>, Reverse<bool>, Reverse<bool>, bool);

struct Doing<'a> {
    activity: &'a Activity,
    friends: Vec<&'a Friend>,
}

/// The voice channel someone's in: its room and its server's metadata.
#[derive(Clone, Copy)]
struct Spot<'a> {
    room: &'a ChatRoom,
    server_name: &'a str,
    server_icon: Option<&'a str>,
}

fn cmp_friends_lower(a: &[&Friend], b: &[&Friend]) -> std::cmp::Ordering {
    let ia = a.iter().enumerate().flat_map(|(i, f)| {
        (i > 0)
            .then_some(' ')
            .into_iter()
            .chain(f.name.chars().flat_map(char::to_lowercase))
    });
    let ib = b.iter().enumerate().flat_map(|(i, f)| {
        (i > 0)
            .then_some(' ')
            .into_iter()
            .chain(f.name.chars().flat_map(char::to_lowercase))
    });
    ia.cmp(ib)
}

fn voice_spots(state: &AppState) -> HashMap<&str, Spot<'_>> {
    let rooms: HashMap<&str, &ChatRoom> = state
        .rooms
        .iter()
        .filter(|room| room.voice && !room.people.is_empty())
        .map(|room| (room.id.as_str(), &**room))
        .collect();
    let mut spots = HashMap::new();
    if rooms.is_empty() {
        return spots;
    }
    for server in &state.servers {
        for channel in &server.channels {
            let Some(&room) = rooms.get(channel.as_str()) else {
                continue;
            };
            let spot = Spot {
                room,
                server_name: server.name.as_str(),
                server_icon: server.icon.as_deref(),
            };
            for person in &room.people {
                spots.insert(person.id.as_str(), spot);
            }
        }
    }
    spots
}

/// The cards: friends in one voice channel share a card, then those in one
/// game party, and everyone else has their own.
pub(super) fn cards(state: &AppState) -> Vec<Card> {
    let spots = voice_spots(state);
    let mut groups: Vec<Vec<&Friend>> = Vec::new();
    let mut index: HashMap<Group<'_>, usize> = HashMap::new();
    for friend in state.discord().friends.iter() {
        let group = match spots.get(friend.id.as_str()) {
            Some(spot) => Group::Voice(spot.room.id.as_str()),
            None => match friend
                .activities
                .first()
                .and_then(|activity| activity.party_id.as_deref())
            {
                Some(party) => Group::Party(party),
                None => Group::Person(&friend.id),
            },
        };
        match index.get(&group) {
            Some(&at) => groups[at].push(friend),
            None => {
                index.insert(group, groups.len());
                groups.push(vec![friend]);
            }
        }
    }
    let mut cards: Vec<(Order, &[&Friend], Card)> = groups
        .iter()
        .filter_map(|friends| {
            let spot = spots.get(friends[0].id.as_str()).copied();
            let (order, card) = group_card(spot, friends)?;
            Some((order, friends.as_slice(), card))
        })
        .collect();
    cards.sort_by(|(one, one_f, _), (other, other_f, _)| {
        one.cmp(other)
            .then_with(|| cmp_friends_lower(one_f, other_f))
    });
    cards.into_iter().map(|(_, _, card)| card).collect()
}

fn group_card(spot: Option<Spot<'_>>, friends: &[&Friend]) -> Option<(Order, Card)> {
    let mut doing: Vec<(AppKey<'_>, Doing<'_>)> = Vec::new();
    let mut spotify = false;
    for &friend in friends {
        let Some(activity) = friend.activities.first() else {
            continue;
        };
        let Some(application) = application(activity) else {
            continue;
        };
        spotify = activity.spotify();
        match doing.iter_mut().find(|(each, _)| *each == application) {
            Some((_, at)) => at.friends.push(friend),
            None => doing.push((
                application,
                Doing {
                    activity,
                    friends: vec![friend],
                },
            )),
        }
    }
    if spot.is_none() && doing.is_empty() {
        return None;
    }
    let mut doing: Vec<Doing<'_>> = doing.into_iter().map(|(_, doing)| doing).collect();
    doing.sort_by(|one, other| {
        other
            .activity
            .start
            .unwrap_or_default()
            .cmp(&one.activity.start.unwrap_or_default())
            .then_with(|| one.activity.name.cmp(&other.activity.name))
    });
    let people = spot.map_or(friends.len(), |s| s.room.people.len().max(friends.len()));
    let order = (
        Reverse(people > 1),
        Reverse(spot.is_some()),
        Reverse(!doing.is_empty()),
        spotify,
    );
    let card = match spot {
        Some(spot) => voice_card(spot, friends, doing.first()),
        None => doing_card(friends, &doing),
    };
    Some((order, card))
}

#[derive(PartialEq, Eq)]
enum AppKey<'a> {
    Spotify,
    Url(&'a str),
    XboxName(&'a str),
    Id(&'a str),
}

/// What Discord's Active Now tells an activity by: Spotify, a Twitch or
/// YouTube stream, its application, or an Xbox game's name.
fn application(activity: &Activity) -> Option<AppKey<'_>> {
    if activity.spotify() {
        return Some(AppKey::Spotify);
    }
    if activity.kind == ActivityKind::Streaming
        && let Some(url) = activity.url.as_deref().filter(|url| stream_link(url))
    {
        return Some(AppKey::Url(url));
    }
    match activity.application_id.as_deref()? {
        XBOX => Some(AppKey::XboxName(&activity.name)),
        id => Some(AppKey::Id(id)),
    }
}

/// A Twitch channel or a YouTube video.
fn stream_link(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.strip_prefix("twitch.tv/")
        .is_some_and(|name| !name.is_empty())
        || rest.starts_with("youtube.com/watch?v=")
}

fn voice_card(spot: Spot<'_>, friends: &[&Friend], doing: Option<&Doing<'_>>) -> Card {
    let (faces, more) = faces(spot.room.people.iter().map(|person| Someone {
        id: person.id.clone(),
        name: person.name.clone(),
        avatar: person.avatar.clone(),
    }));
    let mut rows = vec![CardRow {
        kind: RowKind::Voice,
        title: spot.server_name.to_owned(),
        detail: spot.room.name.clone(),
        icon: spot.server_icon.map(str::to_owned),
        named: spot.server_name.to_owned(),
        start: None,
        faces,
        more,
        room: Some(spot.room.id.clone()),
    }];
    let activity = doing.map(|doing| doing.activity);
    rows.extend(
        activity
            .filter(|activity| has_details(activity))
            .map(detail_row),
    );
    card(
        friends,
        activity.map_or(tr("In a Voice Channel").to_owned(), self::doing),
        activity,
        rows,
    )
}

fn doing_card(friends: &[&Friend], doing: &[Doing<'_>]) -> Card {
    let first = &doing[0];
    let activity = first.activity;
    let what = self::doing(activity);
    let mut rows: Vec<CardRow> = doing
        .iter()
        .map(|doing| doing.activity)
        .filter(|activity| has_details(activity))
        .take(2)
        .map(detail_row)
        .collect();
    if first.friends.len() > 1 {
        let (faces, more) = faces(first.friends.iter().map(|friend| Someone {
            id: friend.id.clone(),
            name: friend.name.clone(),
            avatar: friend.avatar.clone(),
        }));
        rows.push(CardRow {
            kind: RowKind::Game,
            title: what.clone(),
            detail: i18n::fill(tr("{} People"), &[&first.friends.len()]),
            icon: activity.large_image.as_deref().map(str::to_owned),
            named: what.clone(),
            start: None,
            faces,
            more,
            room: None,
        });
    }
    card(friends, what, Some(activity), rows)
}

fn card(
    friends: &[&Friend],
    doing: String,
    activity: Option<&Activity>,
    rows: Vec<CardRow>,
) -> Card {
    let first = friends[0];
    let all: Vec<&str> = friends.iter().map(|friend| friend.name.as_str()).collect();
    Card {
        title: names(&all),
        doing,
        start: activity
            .and_then(|activity| activity.start)
            .map(|ms| ms / 1000),
        icon: activity.and_then(mark).map(Into::into),
        decoration: first.decoration.clone(),
        face: Someone {
            id: first.id.clone(),
            name: first.name.clone(),
            avatar: first.avatar.clone(),
        },
        presence: first.presence,
        rows,
    }
}

/// The picture that says which app it is: a game's own. For music and shows
/// that's the cover, so theirs is the service's small mark.
fn mark(activity: &Activity) -> Option<&str> {
    let (small, large) = (
        activity.small_image.as_deref(),
        activity.large_image.as_deref(),
    );
    match activity.kind {
        ActivityKind::Listening | ActivityKind::Watching => small.or(large),
        _ => large.or(small),
    }
}

/// How a card says it: "Dota 2", "Listening to Spotify".
fn doing(activity: &Activity) -> String {
    match activity.kind {
        ActivityKind::Playing | ActivityKind::Hang => activity.name.to_string(),
        ActivityKind::Streaming => i18n::fill(
            tr("Streaming {}"),
            &[&activity.details.as_deref().unwrap_or(&activity.name)],
        ),
        ActivityKind::Listening => i18n::fill(tr("Listening to {}"), &[&activity.name]),
        ActivityKind::Watching => i18n::fill(tr("Watching {}"), &[&activity.name]),
        ActivityKind::Competing => i18n::fill(tr("Competing in {}"), &[&activity.name]),
    }
}

fn has_details(activity: &Activity) -> bool {
    activity.details.is_some() || activity.state.is_some()
}

fn detail_row(activity: &Activity) -> CardRow {
    let title = activity.details.as_deref().unwrap_or(&activity.name);
    CardRow {
        kind: RowKind::Detail,
        title: title.to_owned(),
        detail: activity.state.as_deref().map_or_else(
            || i18n::fill(tr("with {}"), &[&activity.name]),
            str::to_owned,
        ),
        icon: activity
            .large_image
            .as_deref()
            .or(activity.small_image.as_deref())
            .map(str::to_owned),
        named: activity.name.to_string(),
        start: activity.start.map(|ms| ms / 1000),
        faces: Vec::new(),
        more: 0,
        room: None,
    }
}

fn faces(people: impl Iterator<Item = Someone>) -> (Vec<Someone>, usize) {
    let mut all: Vec<_> = people.collect();
    let more = all.len().saturating_sub(FACES);
    all.truncate(FACES);
    (all, more)
}
