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
type Order = (Reverse<bool>, Reverse<bool>, Reverse<bool>, bool, String);

struct Doing<'a> {
    activity: &'a Activity,
    friends: Vec<&'a Friend>,
}

/// The voice channel someone's in: its room, its name and its server's.
type Spot<'a> = (&'a str, &'a str, &'a str);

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
            let Some(room) = rooms.get(channel.as_str()) else {
                continue;
            };
            for person in &room.people {
                spots.insert(
                    person.id.as_str(),
                    (room.id.as_str(), room.name.as_str(), server.name.as_str()),
                );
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
            Some(spot) => Group::Voice(spot.0),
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
    let mut cards: Vec<(Order, Card)> = groups
        .iter()
        .filter_map(|friends| {
            let room = spots.get(friends[0].id.as_str()).and_then(|spot| {
                let room = state.rooms.iter().find(|room| room.id == spot.0)?;
                Some((*spot, &**room))
            });
            group_card(state, room, friends)
        })
        .collect();
    cards.sort_by(|(one, _), (other, _)| one.cmp(other));
    cards.into_iter().map(|(_, card)| card).collect()
}

fn group_card(
    state: &AppState,
    room: Option<(Spot<'_>, &ChatRoom)>,
    friends: &[&Friend],
) -> Option<(Order, Card)> {
    let mut doing: Vec<(String, Doing<'_>)> = Vec::new();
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
    if room.is_none() && doing.is_empty() {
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
    let people = room.map_or(friends.len(), |(_, room)| {
        room.people.len().max(friends.len())
    });
    let order = (
        Reverse(people > 1),
        Reverse(room.is_some()),
        Reverse(!doing.is_empty()),
        spotify,
        friends
            .iter()
            .map(|friend| friend.name.to_lowercase())
            .collect::<Vec<_>>()
            .join(" "),
    );
    let card = match room {
        Some((spot, room)) => voice_card(state, spot, room, friends, doing.first()),
        None => doing_card(friends, &doing),
    };
    Some((order, card))
}

/// What Discord's Active Now tells an activity by: Spotify, a Twitch or
/// YouTube stream, its application, or an Xbox game's name.
fn application(activity: &Activity) -> Option<String> {
    if activity.spotify() {
        return Some("spotify".to_owned());
    }
    if activity.kind == ActivityKind::Streaming
        && let Some(url) = activity.url.as_deref().filter(|url| stream_link(url))
    {
        return Some(format!("url:{url}"));
    }
    match activity.application_id.as_deref()? {
        XBOX => Some(format!("name:{}", activity.name)),
        id => Some(id.to_owned()),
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

fn voice_card(
    state: &AppState,
    (room_id, channel, server_name): Spot<'_>,
    room: &ChatRoom,
    friends: &[&Friend],
    doing: Option<&Doing<'_>>,
) -> Card {
    let server = state
        .servers
        .iter()
        .find(|server| server.channels.iter().any(|each| each == room_id));
    let (faces, more) = faces(room.people.iter().map(|person| Someone {
        id: person.id.clone(),
        name: person.name.clone(),
        avatar: person.avatar.clone(),
    }));
    let mut rows = vec![CardRow {
        kind: RowKind::Voice,
        title: server_name.to_owned(),
        detail: channel.to_owned(),
        icon: server.and_then(|server| server.icon.clone()),
        named: server_name.to_owned(),
        start: None,
        faces,
        more,
        room: Some(room_id.to_owned()),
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
        icon: activity
            .and_then(|a| a.small_image.as_ref().or(a.large_image.as_ref()))
            .cloned(),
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

/// How a card says it: "Dota 2", "Listening to Spotify".
fn doing(activity: &Activity) -> String {
    match activity.kind {
        ActivityKind::Playing | ActivityKind::Hang => activity.name.to_string(),
        ActivityKind::Streaming => format!(
            "Streaming {}",
            activity.details.as_deref().unwrap_or(&activity.name)
        ),
        ActivityKind::Listening => format!("Listening to {}", activity.name),
        ActivityKind::Watching => format!("Watching {}", activity.name),
        ActivityKind::Competing => format!("Competing in {}", activity.name),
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
            .small_image
            .as_deref()
            .or(activity.large_image.as_deref())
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
