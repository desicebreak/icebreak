//! What a profile shows beyond the core's `Profile`: the friendship it
//! offers, the full profile's tabs, the mutual counts and the words of an
//! empty or waiting tab, as Discord's client words them.

use icebreak_app_state::{AppState, ProfileView, Relation};
use icebreak_model::chat::{Profile, Wishlist, WishlistItem};
use icebreak_text::i18n::{self, tr};

/// The full profile's tabs, in Discord's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    Board,
    Activity,
    Wishlist,
    Friends,
    Servers,
}

/// What a profile offers for a Discord friendship, as its button shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    None,
    Add,
    Sent,
    Accept,
    Friends,
}

impl Offer {
    /// The offer's button words; none with nothing to offer.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Offer::None => None,
            Offer::Friends => Some(tr("Friends")),
            Offer::Sent => Some(tr("Friend Request Sent")),
            Offer::Accept => Some(tr("Accept Friend Request")),
            Offer::Add => Some(tr("Add Friend")),
        }
    }
}

/// Matrix IDs start with `@`; Discord user ids are numbers.
pub fn discord(profile: &Profile) -> bool {
    !profile.id.is_empty() && !profile.id.starts_with('@')
}

/// Whether the profile is this account's own, which shares no mutual
/// friends or servers with anyone.
pub fn own(state: &AppState, profile: &Profile) -> bool {
    discord(profile) && state.relation(&profile.id) == Relation::Me
}

/// What this account may do about a friendship with them.
pub fn offer(state: &AppState, profile: &Profile) -> Offer {
    if !discord(profile) {
        return Offer::None;
    }
    match state.relation(&profile.id) {
        Relation::Friend => Offer::Friends,
        Relation::Stranger if state.is_blocked(&profile.id) => Offer::None,
        Relation::Stranger => Offer::Add,
        Relation::Outgoing => Offer::Sent,
        Relation::Incoming => Offer::Accept,
        Relation::Me | Relation::Bot => Offer::None,
    }
}

/// Whether Discord has said who's mutual, so an empty list means none: not
/// while it loads, nor when it failed.
pub fn mutuals_known(view: &ProfileView) -> bool {
    view.kept || (!view.loading && view.note.is_none())
}

/// The full profile's tabs for this profile.
pub fn tabs(state: &AppState, view: &ProfileView) -> Vec<Tab> {
    let profile = &view.profile;
    let discord = discord(profile);
    let relation = state.relation(&profile.id);
    let own = discord && relation == Relation::Me;
    let bot = relation == Relation::Bot;
    let mut tabs = Vec::new();
    if discord && (own || !profile.widgets.is_empty()) {
        tabs.push(Tab::Board);
    }
    tabs.push(Tab::Activity);
    let wishlist = discord
        && (own
            || (profile
                .wishlist_place
                .as_ref()
                .is_some_and(|place| !place.private)
                && (relation == Relation::Friend || !profile.servers.is_empty())));
    if wishlist {
        tabs.push(Tab::Wishlist);
    }
    if discord && !own && !bot {
        tabs.push(Tab::Friends);
    }
    if discord && !own {
        tabs.push(Tab::Servers);
    }
    tabs
}

/// A tab's name on the full profile: the mutual ones say how many.
pub fn tab_label(tab: Tab, profile: &Profile, known: bool) -> String {
    match tab {
        Tab::Board => tr("Board").to_owned(),
        Tab::Activity => tr("Activity").to_owned(),
        Tab::Wishlist => tr("Wishlist").to_owned(),
        Tab::Friends => mutual_label(known, profile.friends.len(), true),
        Tab::Servers => mutual_label(known, profile.servers.len(), false),
    }
}

/// "1 Mutual Friend" or "5 Mutual Servers", as the card's line says it.
pub fn mutual_count(count: usize, friends: bool) -> String {
    if friends {
        i18n::trn("{n} Mutual Friend", "{n} Mutual Friends", count)
    } else {
        i18n::trn("{n} Mutual Server", "{n} Mutual Servers", count)
    }
}

/// A mutual tab's name, as the client's: none till Discord has said, then
/// how many.
fn mutual_label(known: bool, count: usize, friends: bool) -> String {
    match (known, count, friends) {
        (false, _, true) => tr("Mutual Friends").to_owned(),
        (false, _, false) => tr("Mutual Servers").to_owned(),
        (true, 0, true) => tr("No Mutual Friends").to_owned(),
        (true, 0, false) => tr("No Mutual Servers").to_owned(),
        (true, count, friends) => mutual_count(count, friends),
    }
}

/// A Discord wishlist's line: why it doesn't show, or that it's private.
pub fn wishlist_note(profile: &Profile) -> &'static str {
    let private = profile
        .wishlist_place
        .as_ref()
        .is_some_and(|place| place.private);
    match &profile.wishlist {
        Wishlist::Unasked | Wishlist::Loading => tr("Loading the wishlist..."),
        Wishlist::Hidden => tr("This wishlist is private."),
        Wishlist::Failed => tr("Couldn't load the wishlist."),
        Wishlist::Loaded(items) if private && !items.is_empty() => {
            tr("Your wishlist is private: only you can see it.")
        }
        Wishlist::Loaded(_) => "",
    }
}

/// When they became friends, as a date; empty for one's own or a stranger.
pub fn friends_since(state: &AppState, profile: &Profile) -> String {
    if own(state, profile) {
        return String::new();
    }
    state
        .discord()
        .friends
        .iter()
        .find(|friend| friend.id == profile.id)
        .and_then(|friend| friend.since)
        .map(|ms| icebreak_text::clock::profile_day(ms / 1000))
        .unwrap_or_default()
}

/// How long ago a time in Unix milliseconds was, as the Activity tab says it.
pub fn time_ago(at: u64) -> String {
    let minutes = icebreak_text::clock::now_ms().saturating_sub(at) / 60_000;
    match minutes {
        0 => tr("Just now").to_owned(),
        1..60 => i18n::fill(tr("{}m ago"), &[&minutes]),
        60..1440 => i18n::fill(tr("{}h ago"), &[&(minutes / 60)]),
        _ => i18n::fill(tr("{}d ago"), &[&(minutes / 1440)]),
    }
}

/// How long an activity has run, as Discord's timer writes it: `4:05`, or
/// `1:04:05` past an hour.
pub fn timer(seconds: u64) -> String {
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

/// A game's party line as Discord writes it: its state, then "(2 of 4)",
/// or "(2)" with no most; none without a party.
pub fn party_line(state: Option<&str>, party: Option<(u64, u64)>) -> Option<String> {
    let (size, most) = party?;
    let count = match (size, most) {
        (size, most) if size > 0 && most > 0 => Some(i18n::fill(tr("{0} of {1}"), &[&size, &most])),
        (size, _) if size > 0 => Some(size.to_string()),
        _ => None,
    };
    match (state, count) {
        (Some(state), Some(count)) => Some(format!("{state} ({count})")),
        (state, count) => state.map(str::to_owned).or(count),
    }
}

/// A game's tag in sentence case, as Discord's pills: `looking_for_tips`
/// reads "Looking for tips".
pub fn game_tag(tag: &str) -> String {
    let words = tag.replace('_', " ");
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// Whether a mutual friend's name matches what's typed in the search, which
/// is already lower case.
pub fn friend_found(search: &str, name: &str) -> bool {
    search.is_empty() || name.to_lowercase().contains(search)
}

/// Where one person is in a voice channel of the account's servers: its
/// room, name and server.
pub fn voice_spot<'a>(state: &'a AppState, person: &str) -> Option<(&'a str, &'a str, &'a str)> {
    let rooms: Vec<_> = state
        .rooms
        .iter()
        .filter(|room| room.voice && room.people.iter().any(|listed| listed.id == person))
        .collect();
    if rooms.is_empty() {
        return None;
    }
    let mut spot = None;
    for server in &state.servers {
        for channel in &server.channels {
            if let Some(room) = rooms.iter().find(|room| room.id == *channel) {
                spot = Some((room.id.as_str(), room.name.as_str(), server.name.as_str()));
            }
        }
    }
    spot
}

/// The addresses of the pictures the tabs show: the board's games, the
/// wishlist's items and what was done lately.
pub fn pictures(profile: &Profile) -> impl Iterator<Item = &str> {
    let wishlist: &[WishlistItem] = match &profile.wishlist {
        icebreak_model::chat::Wishlist::Loaded(items) => items,
        _ => &[],
    };
    profile
        .widgets
        .iter()
        .flat_map(|widget| widget.games.iter().filter_map(|game| game.icon.as_deref()))
        .chain(
            profile
                .widgets
                .iter()
                .filter_map(|widget| widget.card.as_deref())
                .flat_map(|card| card.pictures()),
        )
        .chain(wishlist.iter().filter_map(|item| item.picture.as_deref()))
        .chain(
            profile
                .recent
                .iter()
                .filter_map(|entry| entry.picture.as_deref()),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_for_parties_tags_and_timers() {
        assert_eq!(game_tag("looking_for_tips"), "Looking for tips");
        assert_eq!(timer(65), "1:05");
        assert_eq!(timer(3725), "1:02:05");
        assert_eq!(
            party_line(Some("In a match"), Some((2, 4))).as_deref(),
            Some("In a match (2 of 4)")
        );
        assert_eq!(party_line(None, Some((3, 0))).as_deref(), Some("3"));
        assert!(friend_found("an", "Anna"));
        assert!(!friend_found("zz", "Anna"));
    }
}
