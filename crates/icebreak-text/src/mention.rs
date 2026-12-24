//! Mentioning people, roles and channels from the composer: the `@` or `#` word
//! being typed, who or what it may mean, and the message text that mentions
//! them on its network.

use std::ops::Range;

/// Someone or something a message can mention.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// What follows the `@` in the composer.
    pub name: String,
    /// What else names them: a Discord username or a Matrix user id.
    pub username: Option<String>,
    /// How a message says it on its network, such as `<@20>` on Discord.
    pub mention: String,
    /// The address of their avatar; see `MediaCommand::Pictures`.
    pub avatar: Option<String>,
    /// The RGB colour of the name.
    pub color: Option<u32>,
    /// A role or a group such as @everyone, or a channel, rather than a person.
    pub group: bool,
    /// A channel, which `#` mentions rather than `@`.
    pub channel: bool,
    /// A voice channel.
    pub voice: bool,
}

impl Candidate {
    /// What the composer writes before the name: `#` for a channel, else `@`.
    pub fn sigil(&self) -> char {
        if self.channel { '#' } else { '@' }
    }
}

/// Someone or something a message mentions, as the message shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mentioned {
    /// The text in the message, such as `@Bob`.
    pub text: String,
    pub target: Target,
    /// The RGB colour of the role, or of the person's name.
    pub color: Option<u32>,
    /// Where the text starts in the message's body, a byte offset each time
    /// it mentions them.
    pub at: Vec<usize>,
}

/// Who a mention points at: a user, by Discord or Matrix id, a Discord role,
/// a channel, by room id, or everyone, as Discord's `@everyone` and `@here` do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    User(String),
    Role(String),
    Channel(String),
    Everyone,
}

const USER_LINK: &str = "icebreak:user/";
const ROLE_LINK: &str = "icebreak:role/";
const CHANNEL_LINK: &str = "icebreak:channel/";
const EVERYONE_LINK: &str = "icebreak:everyone";
const MATRIX_TO: &str = "https://matrix.to/#/";

/// The address a mention links to in a message; clicking it opens the person,
/// role or channel.
pub fn link(target: &Target) -> String {
    match target {
        Target::User(id) => format!("{USER_LINK}{id}"),
        Target::Role(id) => format!("{ROLE_LINK}{id}"),
        Target::Channel(room) => format!("{CHANNEL_LINK}{room}"),
        Target::Everyone => EVERYONE_LINK.to_owned(),
    }
}

/// Who a clicked link mentions: Icebreak's mention links, and Matrix's links to a user.
pub fn target(link: &str) -> Option<Target> {
    if let Some(id) = link.strip_prefix(USER_LINK) {
        return Some(Target::User(id.to_owned()));
    }
    if let Some(id) = link.strip_prefix(ROLE_LINK) {
        return Some(Target::Role(id.to_owned()));
    }
    if let Some(room) = link.strip_prefix(CHANNEL_LINK) {
        return Some(Target::Channel(room.to_owned()));
    }
    if link == EVERYONE_LINK {
        return Some(Target::Everyone);
    }
    let user = link.strip_prefix(MATRIX_TO)?;
    let user = user.split(['?', '/']).next()?;
    let user = user
        .replace("%40", "@")
        .replace("%3A", ":")
        .replace("%3a", ":");
    (user.starts_with('@') && user.contains(':')).then_some(Target::User(user))
}

/// Whether a name followed by `after` ends there, rather than going on into a
/// longer word.
fn ends_name(after: &str) -> bool {
    !after.starts_with(is_name_char)
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Names longer than this aren't looked up while typing.
const MAX_QUERY: usize = 32;

/// The `@` or `#` word ending at `cursor`, a byte offset into `text`: where its
/// sigil is, which one, and what follows it.
pub fn query(text: &str, cursor: usize) -> Option<(usize, char, &str)> {
    let before = text.get(..cursor)?;
    let at = before.rfind(['@', '#'])?;
    let sigil = if before[at..].starts_with('#') {
        '#'
    } else {
        '@'
    };
    let query = &before[at + 1..];
    let starts_word = before[..at]
        .chars()
        .next_back()
        .is_none_or(|previous| previous.is_whitespace() || "([{\"'".contains(previous));
    (starts_word && query.len() <= MAX_QUERY && !query.contains(char::is_whitespace))
        .then_some((at, sigil, query))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    Name,
    Username,
    LaterWord,
    WithinName,
    WithinUsername,
}

fn starts_with_ci(haystack: &str, needle_lower: &str) -> bool {
    if haystack.is_ascii() && needle_lower.is_ascii() {
        return haystack
            .get(..needle_lower.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(needle_lower));
    }
    let mut hay = haystack.chars().flat_map(char::to_lowercase);
    for want in needle_lower.chars() {
        if hay.next() != Some(want) {
            return false;
        }
    }
    true
}

fn find_ci(haystack: &str, needle_lower: &str) -> Option<usize> {
    if needle_lower.is_empty() {
        return Some(0);
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let needle = needle_lower.as_bytes();
        return haystack
            .as_bytes()
            .windows(needle.len())
            .position(|window| window.eq_ignore_ascii_case(needle));
    }
    haystack
        .char_indices()
        .find_map(|(at, _)| starts_with_ci(&haystack[at..], needle_lower).then_some(at))
}

fn lower_query(query: &str) -> std::borrow::Cow<'_, str> {
    if query.is_ascii() && query.bytes().all(|b| !b.is_ascii_uppercase()) {
        std::borrow::Cow::Borrowed(query)
    } else {
        std::borrow::Cow::Owned(query.to_lowercase())
    }
}

fn rank_str(name: &str, username: Option<&str>, query: &str) -> Option<Rank> {
    if starts_with_ci(name, query) {
        return Some(Rank::Name);
    }
    let username_at = username.and_then(|username| find_ci(username, query));
    if username_at == Some(0) {
        return Some(Rank::Username);
    }
    if find_ci(name, query).is_some() {
        if name
            .split_whitespace()
            .skip(1)
            .any(|word| starts_with_ci(word, query))
        {
            return Some(Rank::LaterWord);
        }
        return Some(Rank::WithinName);
    }
    username_at.map(|_| Rank::WithinUsername)
}

fn rank(candidate: &Candidate, query: &str) -> Option<Rank> {
    rank_str(&candidate.name, candidate.username.as_deref(), query)
}

/// A full list of substring matches can still have room for better matches
/// from Discord's member search.
pub fn enough_member_prefixes(candidates: &[Candidate], query: &str, limit: usize) -> bool {
    let query = lower_query(query);
    candidates
        .iter()
        .filter(|candidate| !candidate.group)
        .filter(|candidate| rank(candidate, &query).is_some_and(|rank| rank <= Rank::LaterWord))
        .take(limit)
        .count()
        == limit
}

/// Match anywhere in a name or username, keeping prefixes first and the
/// original order within each rank, over lightweight or borrowed items so
/// callers only construct owned [`Candidate`]s for the winning `limit`.
pub fn match_by<T>(
    items: impl IntoIterator<Item = T>,
    query: &str,
    limit: usize,
    mut fields: impl FnMut(&T) -> (&str, Option<&str>),
) -> Vec<T> {
    if limit == 0 {
        return Vec::new();
    }
    if query.is_empty() {
        return items.into_iter().take(limit).collect();
    }
    let query = lower_query(query);
    // Keep only the best few, even when a single letter matches most members.
    let mut found: Vec<(Rank, T)> = Vec::with_capacity(limit);
    for item in items {
        let (name, username) = fields(&item);
        let Some(rank) = rank_str(name, username, &query) else {
            continue;
        };
        let at = found.partition_point(|(other, _)| *other <= rank);
        if at < limit {
            if found.len() == limit {
                found.pop();
            }
            found.insert(at, (rank, item));
        }
    }
    found.into_iter().map(|(_, item)| item).collect()
}

/// Match anywhere in a name or username, keeping prefixes first and the
/// original order within each rank.
pub fn matching<'a, C: std::borrow::Borrow<Candidate>>(
    candidates: &'a [C],
    query: &str,
    limit: usize,
) -> Vec<&'a Candidate> {
    match_by(
        candidates.iter().map(std::borrow::Borrow::borrow),
        query,
        limit,
        |candidate| (candidate.name.as_str(), candidate.username.as_deref()),
    )
}

/// `text` with each `@name` or `#channel` of a candidate, outside code, in its
/// network's form.
pub fn wire(text: &str, candidates: &[Candidate]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut end = 0;
    for (range, candidate) in found(text, candidates) {
        out.push_str(&text[end..range.start]);
        out.push_str(&candidate.mention);
        end = range.end;
    }
    out.push_str(&text[end..]);
    out
}

/// Where `text` mentions a candidate, as [`wire`] finds them, each with the
/// colour the message will draw it in: a role's own, and none for a person,
/// who takes the colour of mentions, so the composer shows them as the message
/// will.
pub fn marks(text: &str, candidates: &[Candidate]) -> Vec<(Range<usize>, Option<u32>)> {
    found(text, candidates)
        .into_iter()
        .map(|(range, candidate)| (range, candidate.color.filter(|_| candidate.group)))
        .collect()
}

/// Each `@name` or `#channel` of a candidate in `text`, outside code, and whom
/// it names. The longest name that fits wins, so `@Ann Lee` isn't taken for
/// `@Ann`, and of names that differ only in case the one written so, as a pick
/// writes it, so `#General` isn't taken for `#general`. Two names written alike
/// can't be told apart: the first listed wins.
fn found<'a>(text: &str, candidates: &'a [Candidate]) -> Vec<(Range<usize>, &'a Candidate)> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let has_at = text.contains('@');
    let has_hash = text.contains('#');
    if !has_at && !has_hash {
        return Vec::new();
    }
    let mut sorted: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| {
            !candidate.name.is_empty() && if candidate.channel { has_hash } else { has_at }
        })
        .collect();
    if sorted.is_empty() {
        return Vec::new();
    }
    sorted.sort_by_key(|candidate| std::cmp::Reverse(candidate.name.len()));
    let mut found = Vec::new();
    let mut code = false;
    let mut at = 0;
    let mut previous: Option<char> = None;
    while let Some(next) = text[at..].chars().next() {
        if next == '`' {
            code = !code;
        }
        let starts_word = previous.is_none_or(|previous| !previous.is_alphanumeric());
        if (next == '@' || next == '#') && !code && starts_word {
            let after = &text[at + 1..];
            let mut fits = sorted.iter().copied().filter(|candidate| {
                let name = &candidate.name;
                candidate.sigil() == next
                    && after
                        .get(..name.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(name))
                    && ends_name(&after[name.len()..])
            });
            let longest = fits.next();
            let candidate = longest.map(|longest| {
                std::iter::once(longest)
                    .chain(fits.take_while(|other| other.name.len() == longest.name.len()))
                    .find(|candidate| after.starts_with(&candidate.name))
                    .unwrap_or(longest)
            });
            if let Some(candidate) = candidate {
                let end = at + 1 + candidate.name.len();
                found.push((at..end, candidate));
                previous = candidate.name.chars().next_back();
                at = end;
                continue;
            }
        }
        at += next.len_utf8();
        previous = Some(next);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, mention: &str) -> Candidate {
        Candidate {
            name: name.into(),
            username: None,
            mention: mention.into(),
            avatar: None,
            color: None,
            group: false,
            channel: false,
            voice: false,
        }
    }

    fn channel(name: &str, mention: &str) -> Candidate {
        Candidate {
            group: true,
            channel: true,
            ..person(name, mention)
        }
    }

    #[test]
    fn mentions_are_read_from_their_links() {
        assert_eq!(target("icebreak:user/2"), Some(Target::User("2".into())));
        assert_eq!(target("icebreak:role/30"), Some(Target::Role("30".into())));
        assert_eq!(target(&link(&Target::Everyone)), Some(Target::Everyone));
        assert_eq!(
            target("https://matrix.to/#/@sam:test?via=test"),
            Some(Target::User("@sam:test".into()))
        );
        assert_eq!(
            target("https://matrix.to/#/%40sam%3Atest"),
            Some(Target::User("@sam:test".into()))
        );
        assert_eq!(target("https://matrix.to/#/#games:test"), None);
        assert_eq!(target("https://example.com"), None);
    }
    #[test]
    fn finds_the_word_being_typed() {
        assert_eq!(query("hi @bo", 6), Some((3, '@', "bo")));
        assert_eq!(query("@", 1), Some((0, '@', "")));
        assert_eq!(query("(@carol", 7), Some((1, '@', "carol")));
        assert_eq!(query("mail me@home", 12), None, "not after a letter");
        assert_eq!(query("@bob is here", 12), None, "a space ends it");
        assert_eq!(
            query("hi @bo and", 6),
            Some((3, '@', "bo")),
            "the cursor ends it"
        );
        assert_eq!(query("see #gen", 8), Some((4, '#', "gen")));
        assert_eq!(query("#", 1), Some((0, '#', "")));
        assert_eq!(query("C#", 2), None, "not after a letter");
        assert_eq!(query("# Title", 7), None, "a heading's space ends it");
    }

    #[test]
    fn matches_names_and_later_words() {
        let candidates = [
            person("Bob", "<@2>"),
            person("Status Bot", "<@7>"),
            person("Carol", "<@3>"),
            person("bobby", "<@9>"),
            Candidate {
                username: Some("bob_the_builder".into()),
                ..person("Robert", "<@11>")
            },
        ];
        let names = |query| -> Vec<&str> {
            matching(&candidates, query, 8)
                .iter()
                .map(|candidate| candidate.name.as_str())
                .collect()
        };
        assert_eq!(names("bo"), ["Bob", "bobby", "Robert", "Status Bot"]);
        assert_eq!(names(""), ["Bob", "Status Bot", "Carol", "bobby", "Robert"]);
        assert!(names("x").is_empty());
        assert_eq!(matching(&candidates, "", 2).len(), 2);
    }

    #[test]
    fn matches_inside_names_and_usernames_after_prefixes() {
        let candidates = [
            Candidate {
                username: Some("robot_42".into()),
                ..person("Sam", "<@1>")
            },
            person("Rainbow", "<@2>"),
            person("Status Bot", "<@3>"),
            Candidate {
                username: Some("bob".into()),
                ..person("Robert", "<@4>")
            },
            person("Bonnie", "<@5>"),
        ];
        let names = |limit| -> Vec<&str> {
            matching(&candidates, "bO", limit)
                .into_iter()
                .map(|candidate| candidate.name.as_str())
                .collect()
        };
        assert_eq!(
            names(5),
            ["Bonnie", "Robert", "Status Bot", "Rainbow", "Sam"]
        );
        assert_eq!(names(2), ["Bonnie", "Robert"]);
        assert_eq!(matching(&candidates, "NIE", 1), [&candidates[4]]);
        assert_eq!(matching(&candidates, "_42", 1), [&candidates[0]]);
        assert_eq!(wire("@bO", &candidates), "@bO");
    }

    #[test]
    fn mentions_go_out_in_the_network_form() {
        let candidates = [
            person("Ann", "<@1>"),
            person("Ann Lee", "<@2>"),
            person("everyone", "@everyone"),
            Candidate {
                group: true,
                ..person("Mods", "<@&20>")
            },
        ];
        assert_eq!(
            wire("@Ann Lee and @ann, ask @Mods!", &candidates),
            "<@2> and <@1>, ask <@&20>!"
        );
        assert_eq!(wire("@everyone look", &candidates), "@everyone look");
        assert_eq!(wire("@Annie stays", &candidates), "@Annie stays");
        assert_eq!(wire("me@Ann.com", &candidates), "me@Ann.com");
        assert_eq!(wire("`@Ann` but @Ann", &candidates), "`@Ann` but <@1>");
        assert_eq!(wire("café @Ann", &candidates), "café <@1>");
    }

    #[test]
    fn channels_go_out_with_hash() {
        let candidates = [
            channel("general", "<#11>"),
            channel("off-topic", "<#12>"),
            person("general", "<@3>"),
        ];
        assert_eq!(
            wire("see #general and #off-topic, ask @general", &candidates),
            "see <#11> and <#12>, ask <@3>"
        );
        assert_eq!(
            wire("C#general and #generalist", &candidates),
            "C#general and #generalist"
        );
        assert_eq!(wire("`#general`", &candidates), "`#general`");
    }

    #[test]
    fn a_name_written_alike_wins_over_one_in_another_case() {
        let text = channel("general", "<#1>");
        let voice = channel("General", "<#2>");
        assert_eq!(
            wire(
                "#General, #general, #GENERAL",
                &[text.clone(), voice.clone()]
            ),
            "<#2>, <#1>, <#1>"
        );
        assert_eq!(wire("#General", &[voice, text]), "<#2>");
        // The longest still wins first.
        let candidates = [person("Ann", "<@1>"), person("ann lee", "<@2>")];
        assert_eq!(wire("@Ann Lee", &candidates), "<@2>");
    }
    #[test]
    fn marks_what_goes_out_as_a_mention() {
        let candidates = [
            person("Ann", "<@1>"),
            Candidate {
                color: Some(0x3498db),
                group: true,
                ..person("Mods", "<@&20>")
            },
        ];
        assert_eq!(
            marks("café @ann, ask @Mods but `@Ann` or @Annie", &candidates),
            [(6..10, None), (16..21, Some(0x3498db))]
        );
        assert!(marks("no one", &candidates).is_empty());
    }

    #[test]
    fn a_person_is_marked_in_the_colour_of_mentions_whatever_their_role() {
        // Ann's name is in her role's colour in the suggestions, as in
        // Discord's client, but her mention isn't.
        let candidates = [Candidate {
            color: Some(0xe91e63),
            ..person("Ann", "<@1>")
        }];
        assert_eq!(marks("hi @Ann", &candidates), [(3..7, None)]);
    }
}
