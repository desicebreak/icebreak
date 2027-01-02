//! Members, as Discord's server settings list them: the server's members,
//! a chunk at a time as the list comes near the end of those fetched.
//! (the behaviour is in the admin area; this file holds the types)

pub use icebreak_protocol::chat::MEMBERS_CHUNK;
use icebreak_protocol::chat::{
    GuildSettings, ListedMember, MembersFilter, MembersQuery, PruneQuery,
};
use std::collections::HashSet;
use std::ops::Range;

/// Discord's orders, after its own: by when members joined the server,
/// newest or oldest first, then by when they joined Discord.
pub const MEMBER_SORTS: [&str; 4] = [
    icebreak_text::i18n::later("Member Since (Newest first)"),
    icebreak_text::i18n::later("Member Since (Oldest first)"),
    icebreak_text::i18n::later("Joined Discord (Newest first)"),
    icebreak_text::i18n::later("Joined Discord (Oldest first)"),
];

/// The days without a visit Prune offers, as Discord's does.
pub const PRUNE_DAYS: [u8; 3] = [1, 7, 30];

/// How many members past the last one in view are fetched before they're
/// scrolled to: some ten screens, so the end never comes into view while
/// Discord answers.
const AHEAD: usize = 150;
/// How many members around those in view have their pictures ready.
const AROUND: usize = 24;
/// The most members Discord sends at once.
const MOST: usize = 1000;

/// Something done on Members.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemberInput {
    /// Search for this, as typed and settled.
    Search(String),
    /// One of [`MEMBER_SORTS`], from 1.
    Sort(u8),
    /// The column filters, as they now stand.
    Filter(MembersFilter),
    /// The rows now in view, which fetch those to come.
    View(Range<usize>),
    /// Ask again for what Discord didn't send.
    Retry,
    /// Tick or untick a member, or every one fetched.
    Select(String),
    SelectAll,
    SelectNone,
    ShowInChannels,
    /// Open Prune, Ban or Give Role over the page.
    AskPrune,
    AskBan,
    AskRole,
    PruneDays(u8),
    PruneRole(String),
    /// One of [`crate::state::BAN_HISTORY`].
    BanHistory(usize),
    PickRole(String),
    /// Do what's asked, with the reason typed.
    Confirm(String),
    Cancel,
}

/// What Members asks before it's done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MembersAsk {
    /// Prune, and how many it would kick once Discord counted them.
    Prune {
        query: PruneQuery,
        count: Option<u64>,
    },
    /// Ban the ticked members this account may, by id, and how much of
    /// what they wrote goes.
    Ban { users: Vec<String>, history: usize },
    /// Give the ticked members a role.
    Role(Option<String>),
}

/// A question over Members, and how answering it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MembersDialog {
    pub ask: MembersAsk,
    pub sending: bool,
    pub error: Option<String>,
}

/// Members, as fetched so far.
#[derive(Clone, Debug)]
pub struct MembersPage {
    /// Those fetched, in the order chosen.
    pub members: Vec<ListedMember>,
    /// How many match in all, as Discord counts them.
    pub total: Option<u64>,
    /// The last chunk was full: Discord may have more.
    pub more: bool,
    /// The last member of Discord's last chunk, in its order, by when they
    /// joined and their id: where the next chunk starts.
    pub after: Option<(u64, String)>,
    /// The search, order and filters asked for.
    pub text: String,
    pub sort: u8,
    pub filter: MembersFilter,
    /// The rows in view.
    pub view: Range<usize>,
    /// What Discord is asked for.
    pub asking: Option<MembersQuery>,
    /// Discord is indexing the server first.
    pub indexing: bool,
    /// What Discord didn't send, and why.
    pub failed: Option<(MembersQuery, String)>,
    /// The ticked members, by id.
    pub selected: HashSet<String>,
    pub dialog: Option<MembersDialog>,
    /// The server's settings, when Discord sent them, and the switch over
    /// the list while Discord takes it.
    pub settings: Option<Box<GuildSettings>>,
    pub switching: bool,
}

impl MembersPage {
    pub fn new(members: Vec<ListedMember>, total: Option<u64>) -> Self {
        let mut page = Self {
            members: vec![],
            total: None,
            more: false,
            after: None,
            text: String::new(),
            sort: 0,
            filter: MembersFilter::default(),
            view: 0..0,
            asking: None,
            indexing: false,
            failed: None,
            selected: HashSet::new(),
            dialog: None,
            settings: None,
            switching: false,
        };
        page.take(&MembersQuery::default(), members, total);
        page
    }

    pub fn fetching(&self) -> bool {
        self.asking.is_some()
    }

    /// Whether a search, an order or a filter is chosen, which Discord's
    /// client heads "Search Results".
    pub fn searched(&self) -> bool {
        !self.text.is_empty() || self.sort != 0 || !self.filter.is_empty()
    }

    /// How many members match: Discord's count, or those fetched when it
    /// gives none, or fewer than a chunk.
    pub fn count(&self) -> u64 {
        let fetched = self.members.len() as u64;
        self.total
            .filter(|total| *total >= MEMBERS_CHUNK as u64 && *total >= fetched)
            .unwrap_or(fetched)
    }

    /// Whether the server lists Members over its channels; none for a
    /// Community server, which always does, or while it isn't known.
    pub fn in_channels(&self) -> Option<bool> {
        let settings = self.settings.as_ref()?;
        (!settings.has("COMMUNITY"))
            .then(|| settings.has("ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY"))
    }

    /// The members in view and a few either side, whose pictures show or
    /// are about to.
    pub fn around(&self) -> &[ListedMember] {
        let start = self
            .view
            .start
            .saturating_sub(AROUND)
            .min(self.members.len());
        let end = (self.view.end + AROUND).min(self.members.len());
        &self.members[start..end.max(start)]
    }

    /// Discord sent `members` for `query`: the first chunk, or the next.
    pub fn take(
        &mut self,
        query: &MembersQuery,
        mut members: Vec<ListedMember>,
        total: Option<u64>,
    ) {
        self.asking = None;
        self.indexing = false;
        self.failed = None;
        if total.is_some() {
            self.total = total;
        }
        let full = members.len() >= query.chunk();
        let last = members
            .last()
            .map(|last| (last.joined, last.person.id.clone()));
        let sort = self.sort;
        members.sort_by(|a, b| order(sort, a, b));
        if query.after.is_some() {
            // A member who rejoined meanwhile stays where they're listed.
            let known: HashSet<&str> = self
                .members
                .iter()
                .map(|member| member.person.id.as_str())
                .collect();
            members.retain(|member| !known.contains(member.person.id.as_str()));
            self.members.append(&mut members);
        } else if full && self.members.len() > members.len() {
            // The list again, as after a change: those fetched past this
            // chunk stay, and the list where it's scrolled to.
            if let Some(end) = members.last().cloned() {
                let known: HashSet<String> = members
                    .iter()
                    .map(|member| member.person.id.clone())
                    .collect();
                self.members.retain(|member| {
                    order(sort, member, &end).is_gt() && !known.contains(&member.person.id)
                });
                members.append(&mut self.members);
                self.members = members;
            }
            return;
        } else {
            self.members = members;
        }
        self.more = full;
        self.after = last.or_else(|| self.after.take());
        if query.after.is_none() {
            let listed: HashSet<&str> = self
                .members
                .iter()
                .map(|member| member.person.id.as_str())
                .collect();
            self.selected.retain(|user| listed.contains(user.as_str()));
        }
    }

    /// Takes members who were kicked or banned off the list.
    pub fn forget(&mut self, users: &[String]) {
        let gone: HashSet<&str> = users.iter().map(String::as_str).collect();
        let before = self.members.len();
        self.members
            .retain(|member| !gone.contains(member.person.id.as_str()));
        let went = (before - self.members.len()) as u64;
        self.total = self.total.map(|total| total.saturating_sub(went));
        self.selected.retain(|user| !gone.contains(user.as_str()));
    }

    /// What to ask for to search for `text`, from the start.
    pub fn search(&mut self, text: String) -> Option<MembersQuery> {
        let text = text.trim().to_owned();
        if text == self.text {
            return None;
        }
        self.text = text;
        Some(self.restart())
    }

    pub fn sort_by(&mut self, sort: u8) -> Option<MembersQuery> {
        if sort == self.sort || usize::from(sort) > MEMBER_SORTS.len() {
            return None;
        }
        self.sort = sort;
        Some(self.restart())
    }

    pub fn filter_by(&mut self, filter: MembersFilter) -> Option<MembersQuery> {
        if filter == self.filter {
            return None;
        }
        self.filter = filter;
        Some(self.restart())
    }

    /// A new search: the list empties until Discord answers.
    pub fn restart(&mut self) -> MembersQuery {
        self.members.clear();
        self.selected.clear();
        self.total = None;
        self.more = false;
        self.after = None;
        self.view = 0..0;
        self.ask(None, MEMBERS_CHUNK)
    }

    /// The same search again, as after a member's change, for as many as
    /// are fetched, as far as Discord sends at once.
    pub fn again(&mut self) -> MembersQuery {
        let limit = self.members.len().next_multiple_of(MEMBERS_CHUNK);
        self.ask(None, limit.clamp(MEMBERS_CHUNK, MOST))
    }

    /// The rows in view are now these: what to ask for when few of those
    /// fetched are left past them.
    pub fn look(&mut self, view: Range<usize>) -> Option<MembersQuery> {
        self.view = view;
        self.ahead()
    }

    /// Asks for the next chunk when the rows in view are near the end of
    /// those fetched.
    pub fn ahead(&mut self) -> Option<MembersQuery> {
        if self.view.end + AHEAD < self.members.len()
            || !self.more
            || self.fetching()
            || self.failed.is_some()
        {
            return None;
        }
        let after = self.after.clone()?;
        Some(self.ask(Some(after), MEMBERS_CHUNK))
    }

    /// Asks again for what Discord didn't send.
    pub fn retry(&mut self) -> Option<MembersQuery> {
        let (query, _) = self.failed.take()?;
        self.asking = Some(query.clone());
        Some(query)
    }

    fn ask(&mut self, after: Option<(u64, String)>, limit: usize) -> MembersQuery {
        let query = MembersQuery {
            text: self.text.clone(),
            sort: self.sort,
            filter: Box::new(self.filter.clone()),
            after,
            limit,
        };
        self.failed = None;
        self.asking = Some(query.clone());
        query
    }

    /// Ticks or unticks a member, or with all of them ticked, none.
    pub fn select(&mut self, user: String) {
        if !self.selected.remove(&user)
            && self.members.iter().any(|member| member.person.id == user)
        {
            self.selected.insert(user);
        }
    }

    pub fn all_selected(&self) -> bool {
        !self.members.is_empty() && self.selected.len() == self.members.len()
    }

    pub fn select_all(&mut self) {
        if self.all_selected() {
            self.selected.clear();
        } else {
            self.selected = self
                .members
                .iter()
                .map(|member| member.person.id.clone())
                .collect();
        }
    }
}

/// Discord's order `sort` of two members, ties by id.
fn order(sort: u8, a: &ListedMember, b: &ListedMember) -> std::cmp::Ordering {
    let id = |member: &ListedMember| member.person.id.parse::<u64>().unwrap_or_default();
    let joined = |a: &ListedMember, b: &ListedMember| {
        a.joined.cmp(&b.joined).then_with(|| id(a).cmp(&id(b)))
    };
    match sort {
        2 => joined(a, b),
        3 => id(b).cmp(&id(a)),
        4 => id(a).cmp(&id(b)),
        _ => joined(b, a),
    }
}
