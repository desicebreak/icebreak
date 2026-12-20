//! What someone is doing, from their presence's activities, as their
//! profile shows it: a game, music, a stream or a Hang status, with its
//! pictures and times. A custom status shows on its own line, as
//! [`crate::member_list::activity`] writes it, so it isn't one of these.

use std::{borrow::Cow, sync::Arc};

use serde_json::Value;

use crate::{client, ready};

mod activity_more;

pub use activity_more::*;

/// Someone's activities, shared from the gateway event to the profile card.
pub type Activities = Arc<[Activity]>;

/// The most activities kept for one person; Discord's profile shows a few.
const MOST: usize = 5;

/// The most Rich Presence buttons an activity has, as Discord shows them.
const BUTTONS: usize = 2;

/// What an application's icon's address starts with until Discord says
/// which picture it is; `icebreak_discord_api::service::Discord::download` asks.
const ICON: &str = "discord-app-icon:";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Playing,
    Streaming,
    Listening,
    Watching,
    Competing,
    /// A Hang status, which Discord shows while they're in voice.
    Hang,
}

/// One activity, its text trimmed and its pictures as addresses.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Activity {
    pub kind: Kind,
    /// The game, the app, or a Hang status's words.
    pub name: Box<str>,
    pub details: Option<Box<str>>,
    pub state: Option<Box<str>>,
    /// How many are in their party, and how many it holds.
    pub party: Option<(u64, u64)>,
    /// Their party's id, which those playing together share; Active Now
    /// gives them one card.
    pub party_id: Option<Box<str>>,
    pub application_id: Option<Box<str>>,
    /// When it started and when it ends, in Unix milliseconds.
    pub start: Option<u64>,
    pub end: Option<u64>,
    /// When Discord was told of it, in Unix milliseconds: a card with no
    /// start counts from here, as Discord's does.
    pub created: Option<u64>,
    /// The addresses of its large and small pictures, and what they name.
    pub large_image: Option<Box<str>>,
    pub large_text: Option<Box<str>>,
    pub small_image: Option<Box<str>>,
    pub small_text: Option<Box<str>>,
    /// A stream's address, such as its Twitch channel.
    pub url: Option<Box<str>>,
    /// What its title opens: a Spotify song's page.
    pub link: Option<Box<str>>,
    /// A Hang status's emoji: Unicode, or a custom one as `<:name:id>`.
    pub emoji: Option<Box<str>>,
    /// Which of its words the line under a name shows, as the activity's
    /// `status_display_type` says: its name, state or details; none when
    /// it doesn't say.
    pub display: Option<Display>,
    /// The console it's played on, which its card's heading names.
    pub console: Option<Console>,
    /// Its Rich Presence buttons, when it has any: apart, so an activity
    /// without them holds only a pointer's worth.
    pub buttons: Option<Box<RichButtons>>,
}

/// An activity's Rich Presence buttons, and what finding their addresses
/// needs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RichButtons {
    /// The buttons, one or two, in their order.
    pub list: Box<[ActivityButton]>,
    /// Its presence carried metadata, which Discord's client reads the
    /// buttons' addresses from rather than asking.
    pub metadata: bool,
    /// The gateway session the activity is from, by which Discord gives the
    /// buttons' addresses.
    pub session_id: Option<Box<str>>,
}

/// A Rich Presence button: its words, and where it goes when the presence's
/// metadata said. Presences, others' and this account's own, carry the
/// labels alone, and the addresses only sometimes; [`button_urls`] reads
/// those Discord gives when one is clicked.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ActivityButton {
    pub label: Box<str>,
    pub url: Option<Box<str>>,
}

/// Which words of an activity the line under a name shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Display {
    Name,
    State,
    Details,
}

/// A console Discord heads a game's card with: "Playing on Xbox".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Console {
    Xbox,
    PlayStation,
}

impl Activity {
    /// An activity of `kind` named `name` and nothing more, which tests
    /// and the core's own cards fill in.
    pub fn new(kind: Kind, name: &str) -> Self {
        Self {
            kind,
            name: name.into(),
            details: None,
            state: None,
            party: None,
            party_id: None,
            application_id: None,
            start: None,
            end: None,
            created: None,
            large_image: None,
            large_text: None,
            small_image: None,
            small_text: None,
            url: None,
            link: None,
            emoji: None,
            display: None,
            console: None,
            buttons: None,
        }
    }

    /// The words Discord's client shows for it under a name, beside its
    /// icon: the game, the stream's title, a Spotify song's artists, or
    /// what its `status_display_type` picks. None for a Hang status.
    pub fn short(&self) -> Option<String> {
        if self.kind == Kind::Hang {
            return None;
        }
        let name = &*self.name;
        let mut words = match self.kind {
            Kind::Streaming => self.details.as_deref().unwrap_or(name),
            _ => name,
        };
        match self.display {
            Some(Display::Name) => words = name,
            Some(Display::State) => words = self.state.as_deref().unwrap_or(words),
            Some(Display::Details) => words = self.details.as_deref().unwrap_or(words),
            None => {}
        }
        if self.kind == Kind::Playing {
            return Some(words.to_owned());
        }
        if self.spotify()
            && let Some(state) = &self.state
        {
            return Some(artists(state));
        }
        Some(words.to_owned())
    }

    /// The line Discord shows for it, as the subline's tooltip says it
    /// and as a member with no custom status is summed up, such as
    /// "Playing Factorio"; none for a Hang status.
    pub fn line(&self) -> Option<String> {
        let words = self.short()?;
        Some(match self.kind {
            Kind::Playing => format!("Playing {words}"),
            Kind::Streaming => format!("Streaming {words}"),
            Kind::Listening => format!("Listening to {words}"),
            Kind::Watching => format!("Watching {words}"),
            Kind::Competing => format!("Competing in {words}"),
            Kind::Hang => return None,
        })
    }

    /// Spotify's song, as Discord's card shows it: titled by the song, then
    /// by whom.
    pub fn spotify(&self) -> bool {
        self.kind == Kind::Listening && &*self.name == "Spotify" && self.application_id.is_none()
    }

    /// What Discord heads its card with: "Playing", "Listening to Spotify",
    /// "Watching", or "Competing in" with the name once there are
    /// details. None for a Hang status, which has no card.
    pub fn heading(&self) -> Option<String> {
        let named = |verb: &str| match self.details {
            Some(_) => format!("{verb} {}", self.name),
            None => verb.to_owned(),
        };
        Some(match self.kind {
            Kind::Playing => match self.console {
                Some(Console::Xbox) => "Playing on Xbox".into(),
                Some(Console::PlayStation) => "Playing on PlayStation".into(),
                None => "Playing".into(),
            },
            Kind::Streaming => match &*self.name {
                "Twitch" | "YouTube" => format!("Streaming {}", self.name),
                _ => "Streaming".into(),
            },
            Kind::Listening => named("Listening to"),
            Kind::Watching => named("Watching"),
            Kind::Competing => named("Competing in"),
            Kind::Hang => return None,
        })
    }
}

/// A Spotify song's artists as Discord lists them: its state's "; "
/// between names becomes ", ".
pub fn artists(state: &str) -> String {
    state.split("; ").collect::<Vec<_>>().join(", ")
}

/// The activities Discord gives cards and counts on a subline: no Hang
/// status, and one of each application or name, the first.
pub fn shown(activities: &[Activity]) -> Vec<&Activity> {
    let mut shown: Vec<&Activity> = Vec::new();
    for activity in activities
        .iter()
        .filter(|activity| activity.kind != Kind::Hang)
    {
        let seen = shown.iter().any(|kept| {
            (kept.application_id.is_some() && kept.application_id == activity.application_id)
                || kept.name == activity.name
        });
        if !seen {
            shown.push(activity);
        }
    }
    shown
}

/// How the one line under a name shows an activity, as Discord's member
/// list, DM list and account panel do: the first activity's icon, its
/// words when there's no custom status, how many more there are, then a
/// bullet before the custom status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subline {
    /// 0 for none, then 1 a controller (playing or competing), 2 a music
    /// note (listening) and 3 a screen (watching or streaming), all in the
    /// online green as Discord draws them.
    pub icon: u8,
    /// A bullet follows the icon: the line is a custom status.
    pub bullet: bool,
    /// What replaces the line, the activity's own words; none keeps the
    /// line.
    pub name: Option<String>,
    /// How many activities there are past the first, shown as "+2".
    pub more: u8,
}

/// The [`Subline`] for someone's activities and the line
/// [`crate::member_list::activity`] wrote for them.
pub fn subline(activities: &[Activity], line: Option<&str>) -> Subline {
    let shown = shown(activities);
    let Some(first) = shown.first() else {
        return Subline::default();
    };
    let icon = match first.kind {
        Kind::Playing | Kind::Competing => 1,
        Kind::Listening => 2,
        Kind::Watching | Kind::Streaming => 3,
        Kind::Hang => 0,
    };
    let more = u8::try_from(shown.len() - 1).unwrap_or(u8::MAX);
    if line.is_none_or(|line| line.is_empty()) || line == first.line().as_deref() {
        Subline {
            icon,
            bullet: false,
            name: first.short(),
            more,
        }
    } else {
        Subline {
            icon,
            bullet: true,
            name: None,
            more,
        }
    }
}

/// The activities of a presence, but a custom status, in Discord's order.
pub fn activities(activities: &Value) -> Activities {
    activities
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(activity)
        .take(MOST)
        .collect()
}

/// What another of this account's sessions shows: the first active session
/// but `own` of the gateway's list, as READY's `sessions` and
/// SESSIONS_REPLACE give it.
pub fn elsewhere(sessions: &Value, own: Option<&str>) -> Vec<Value> {
    sessions
        .as_array()
        .into_iter()
        .flatten()
        .find(|session| session["active"] == true && session["session_id"].as_str() != own)
        .and_then(|session| session["activities"].as_array())
        .cloned()
        .unwrap_or_default()
}

/// This account's own activities as Discord's client shows them: what this
/// session sends and what another session does, each once, in the order
/// of anyone's, with one game at most.
pub fn own(here: &[Value], elsewhere: &[Value]) -> Activities {
    let rank = |activity: &Value| match activity["type"].as_u64() {
        Some(5) => 3,
        Some(1) => 2,
        Some(0) => 1,
        _ => 0,
    };
    let rich = |activity: &Value| {
        ["details", "party", "secrets", "state"]
            .iter()
            .any(|field| !activity[*field].is_null())
            || !activity["assets"]["large_image"].is_null()
            || !activity["assets"]["small_text"].is_null()
    };
    let mut all: Vec<&Value> = here
        .iter()
        .chain(elsewhere.iter())
        .filter(|activity| activity["type"] != 4)
        .collect();
    all.sort_by_key(|activity| {
        (
            std::cmp::Reverse(rank(activity)),
            std::cmp::Reverse(rich(activity)),
            std::cmp::Reverse(activity["created_at"].as_u64().unwrap_or(0)),
        )
    });
    let mut seen = Vec::new();
    all.retain(|activity| {
        let key = (
            &activity["type"],
            &activity["application_id"],
            &activity["name"],
        );
        let new = !seen.contains(&key);
        seen.push(key);
        new
    });
    let mut games = 0;
    all.retain(|activity| {
        games += usize::from(activity["type"] == 0);
        activity["type"] != 0 || games == 1
    });
    all.into_iter().filter_map(activity).take(MOST).collect()
}

#[cfg(test)]
mod tests;
