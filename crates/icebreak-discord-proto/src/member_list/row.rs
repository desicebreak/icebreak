use super::*;

impl MemberList {
    pub fn new(guild: String, channel: String, readers: String) -> Self {
        Self {
            guild,
            channel,
            readers,
            heard: None,
            synced: false,
            rows: Vec::new(),
            counts: HashMap::new(),
            order: Vec::new(),
            count: None,
            people: HashMap::new(),
        }
    }

    pub fn guild(&self) -> &str {
        &self.guild
    }

    pub fn channel(&self) -> &str {
        &self.channel
    }

    /// Shows the list for another channel with the same readers.
    pub fn show_for(&mut self, channel: &str) {
        channel.clone_into(&mut self.channel);
    }

    pub fn readers(&self) -> &str {
        &self.readers
    }

    /// Whether Discord sent anything for it within `within`.
    pub fn heard_within(&self, within: std::time::Duration) -> bool {
        self.heard.is_some_and(|heard| heard.elapsed() < within)
    }

    /// When it stops being fresh after `within`.
    pub fn stale_at(&self, within: std::time::Duration) -> Option<Instant> {
        self.heard.map(|heard| heard + within)
    }

    /// How many people can read the channel, once Discord has said.
    pub fn count(&self) -> Option<u64> {
        self.count
    }

    /// Whether it lists `user`.
    pub fn lists(&self, user: &str) -> bool {
        self.people.contains_key(user)
    }

    /// Whether Discord has sent the list yet.
    pub fn synced(&self) -> bool {
        self.synced
    }

    /// How many rows the list has, headings included, sent or not.
    pub(super) fn total(&self) -> usize {
        if self.order.is_empty() {
            return self.rows.len();
        }
        self.order
            .iter()
            .map(|group| self.counts.get(group).map_or(0, |count| *count as usize) + 1)
            .sum()
    }

    /// Keeps only its first range of rows, as a list kept for a channel
    /// shown again has: Discord sends the rest only while it's on screen.
    pub fn first_range(&self) -> Self {
        let rows = self.rows[..self.rows.len().min(ROWS)].to_vec();
        let listed: HashSet<&str> = rows.iter().filter_map(Row::user).collect();
        Self {
            guild: self.guild.clone(),
            channel: self.channel.clone(),
            readers: self.readers.clone(),
            heard: self.heard,
            synced: self.synced,
            counts: self.counts.clone(),
            order: self.order.clone(),
            count: self.count,
            people: self
                .people
                .iter()
                .filter(|(user, _)| listed.contains(user.as_str()))
                .map(|(user, person)| (user.clone(), person.clone()))
                .collect(),
            rows,
        }
    }

    /// Applies one GUILD_MEMBER_LIST_UPDATE, learning the members it carries.
    /// Returns whether this list changed. Updates to other lists, such as the
    /// one of a channel shown before, are left out. A list `on_screen` takes
    /// in every row Discord sends and lets go of those it stops sending, as
    /// Discord's client does; another keeps its first range as last sent.
    pub fn apply(&mut self, data: &Value, names: &mut Names, on_screen: bool) -> bool {
        if data["guild_id"] != self.guild.as_str() || data["id"] != self.readers.as_str() {
            return false;
        }
        let ops = data["ops"].as_array().map_or(&[][..], Vec::as_slice);
        // Operations on rows Icebreak doesn't have yet mean nothing.
        self.synced |= ops.iter().any(|op| op["op"] == "SYNC");
        if !self.synced {
            return false;
        }
        if let Some(count) = data["member_count"].as_u64() {
            self.count = Some(count);
        }
        if let Some(groups) = data["groups"].as_array() {
            let groups: Vec<(String, u64)> = groups
                .iter()
                .filter_map(|group| {
                    Some((group["id"].as_str()?.to_owned(), group["count"].as_u64()?))
                })
                .collect();
            self.order = groups.iter().map(|(id, _)| id.clone()).collect();
            self.counts = groups.into_iter().collect();
        }
        let mut may_remove = false;
        for op in ops {
            let index = op["index"].as_u64().map(|index| index as usize);
            let range = op["range"].as_array().and_then(|range| {
                Some((
                    range.first()?.as_u64()? as usize,
                    range.get(1)?.as_u64()? as usize,
                ))
            });
            match (op["op"].as_str(), index, range) {
                // Rows from `start` on, as Discord's client writes them.
                (Some("SYNC"), _, Some((start, _))) if on_screen || start < ROWS => {
                    let items: Vec<Row> = op["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|item| row(&self.guild, item, names, &mut self.people))
                        .collect();
                    let after = start + items.len();
                    if self.rows.len() < after {
                        self.rows.resize(after, Row::Unknown);
                    }
                    self.rows.splice(start..after, items);
                    may_remove = true;
                }
                (Some("INSERT"), Some(index), _) if on_screen || index <= self.rows.len() => {
                    let row = row(&self.guild, &op["item"], names, &mut self.people);
                    if self.rows.len() < index {
                        self.rows.resize(index, Row::Unknown);
                    }
                    self.rows.insert(index, row);
                }
                (Some("UPDATE"), Some(index), _) if index < self.rows.len() => {
                    let next = row(&self.guild, &op["item"], names, &mut self.people);
                    if self.rows[index]
                        .user()
                        .is_some_and(|was| next.user() != Some(was))
                    {
                        may_remove = true;
                    }
                    self.rows[index] = next;
                }
                (Some("DELETE"), Some(index), _) if index < self.rows.len() => {
                    if self.rows.remove(index).user().is_some() {
                        may_remove = true;
                    }
                }
                // Discord stops sending these rows, as the view scrolls away
                // from them: the list on screen lets them go. Another list's,
                // as when Icebreak subscribes to another channel's, stay as
                // last sent, shown when the channel is again, until a sync.
                (Some("INVALIDATE"), _, Some((start, end))) if on_screen => {
                    let end = (end + 1).min(self.rows.len());
                    if start < end {
                        if self.rows[start..end].iter().any(|row| row.user().is_some()) {
                            may_remove = true;
                        }
                        self.rows[start..end].fill(Row::Unknown);
                    }
                }
                _ => {}
            }
        }
        let len_before_truncate = self.rows.len();
        if !on_screen {
            self.rows.truncate(ROWS);
        }
        if !self.order.is_empty() {
            self.rows.truncate(self.total());
        }
        if self.rows.len() < len_before_truncate {
            may_remove = true;
        }
        while self.rows.last() == Some(&Row::Unknown) {
            self.rows.pop();
        }
        self.heard = Some(Instant::now());
        if may_remove {
            let listed: HashSet<&str> = self.rows.iter().filter_map(Row::user).collect();
            self.people.retain(|user, _| listed.contains(user.as_str()));
        }
        true
    }

    /// Applies a PRESENCE_UPDATE to a listed member; returns whether it changed.
    pub fn presence(&mut self, data: &Value) -> bool {
        if data["guild_id"] != self.guild.as_str() {
            return false;
        }
        let Some(person) = data["user"]["id"]
            .as_str()
            .and_then(|user| self.people.get_mut(user))
        else {
            return false;
        };
        let presence = Presence::parse(data);
        let (activity, activities) = parse_activities(&data["activities"]);
        let changed = person.presence != presence
            || person.activity != activity
            || person.activities != activities;
        person.presence = presence;
        person.activity = activity;
        person.activities = activities;
        changed
    }

    /// The members in the rows Icebreak has, in Discord's order.
    pub fn members(&self, server: Option<&Server>, names: &Names) -> Vec<ListedMember> {
        self.listing(server, names).0
    }

    /// The members in the rows Icebreak has, in Discord's order, and where
    /// they fall in the list sized to its full count, once Discord has said
    /// its groups.
    pub fn listing(
        &self,
        server: Option<&Server>,
        names: &Names,
    ) -> (Vec<ListedMember>, Option<Rows>) {
        // Each group's heading row, as Discord's client places them from
        // the groups' sizes.
        let mut headings = Vec::with_capacity(self.order.len());
        let mut at = 0;
        for id in &self.order {
            headings.push((at, id.as_str()));
            at += self.counts.get(id).map_or(0, |count| *count as usize) + 1;
        }
        let mut members = Vec::new();
        let mut places = Vec::new();
        let mut heading = 0;
        let mut group = None;
        for (index, row) in self.rows.iter().enumerate() {
            let mut is_heading = false;
            if headings.is_empty() {
                if let Row::Group(id) = row {
                    group = Some((
                        self.heading(id, server),
                        server.and_then(|server| server.group_role_icon(id)),
                    ));
                }
            } else {
                while heading < headings.len() && headings[heading].0 <= index {
                    let (at, id) = headings[heading];
                    group = Some((
                        self.heading(id, server),
                        server.and_then(|server| server.group_role_icon(id)),
                    ));
                    if at == index {
                        is_heading = true;
                    }
                    heading += 1;
                }
            }
            match row {
                Row::Group(_) => {}
                // A member where the groups' sizes put a heading is one the
                // groups don't count yet.
                Row::Member(_) if is_heading => {}
                Row::Member(user) => {
                    places.push(index);
                    let mut person = self.people.get(user).cloned().unwrap_or_default();
                    // GUILD_MEMBER_UPDATE changes them in Names, without
                    // a list operation for the row.
                    if let Some(roles) = names.shared_roles(&self.guild, user) {
                        person.roles = roles;
                    }
                    members.push(ListedMember {
                        user_id: user.clone(),
                        bot: names.is_bot(user),
                        name: names
                            .name(&self.guild, user)
                            .unwrap_or("Discord user")
                            .to_owned(),
                        username: names.username(user).map(str::to_owned),
                        avatar: names.avatar(Some(&self.guild), user),
                        decoration: names.decoration(Some(&self.guild), user),
                        nameplate: names.nameplate(Some(&self.guild), user),
                        style: names.style(Some(&self.guild), user),
                        group: group
                            .as_ref()
                            .map(|(heading, _)| heading.clone())
                            .unwrap_or_default(),
                        group_icon: group.as_ref().and_then(|(_, icon)| icon.clone()),
                        role_icon: server.and_then(|server| server.role_icon(&person.roles)),
                        tag: names.server_tag(user).cloned(),
                        presence: person.presence,
                        color: server.and_then(|server| server.color(&person.roles)),
                        color_end: server.and_then(|server| server.gradient(&person.roles)),
                        activity: person.activity,
                        activities: person.activities,
                        roles: person.roles,
                        timed_out_until: names.timed_out_until(&self.guild, user),
                        boosting_since: names.boosting_since(&self.guild, user),
                    });
                }
                Row::Unknown => {}
            }
        }
        let rows = (!headings.is_empty()).then(|| Rows {
            total: self.total(),
            headings: headings
                .iter()
                .map(|(at, id)| {
                    (
                        *at,
                        self.heading(id, server),
                        server.and_then(|server| server.group_role_icon(id)),
                    )
                })
                .collect(),
            members: places,
        });
        (members, rows)
    }

    pub(super) fn heading(&self, id: &str, server: Option<&Server>) -> String {
        let name = match id {
            "online" => "Online",
            "offline" => "Offline",
            role => server
                .and_then(|server| server.role_names.get(role))
                .map_or("Members", String::as_str),
        };
        match self.counts.get(id) {
            Some(count) => format!("{name} — {count}"),
            None => name.to_owned(),
        }
    }
}

/// One row from an item: a group heading, or a member, whose name, roles and
/// presence it learns.
pub(super) fn row(
    guild: &str,
    item: &Value,
    names: &mut Names,
    people: &mut HashMap<String, Person>,
) -> Row {
    if let Some(group) = item["group"]["id"].as_str() {
        return Row::Group(group.to_owned());
    }
    let member = &item["member"];
    let Some(user) = member["user"]["id"].as_str() else {
        return Row::Unknown;
    };
    names.learn_member(guild, member);
    let presence = &member["presence"];
    let (line, activities) = parse_activities(&presence["activities"]);
    people.insert(
        user.to_owned(),
        Person {
            roles: names.shared_roles(guild, user).unwrap_or_default(),
            presence: Presence::parse(presence),
            activity: line,
            activities,
        },
    );
    Row::Member(user.to_owned())
}

fn custom_status_line(custom: &Value) -> Option<String> {
    let emoji = &custom["emoji"];
    let emoji = match (emoji["name"].as_str(), emoji["id"].as_str()) {
        (name, Some(id)) => Some(format!(
            "<{}:{}:{id}>",
            if emoji["animated"] == true { "a" } else { "" },
            name.unwrap_or("emoji"),
        )),
        (Some(name), None) => Some(name.to_owned()),
        (None, None) => None,
    };
    match (
        emoji.as_deref().filter(|part| !part.is_empty()),
        custom["state"].as_str().filter(|part| !part.is_empty()),
    ) {
        (Some(emoji), Some(state)) => Some(format!("{emoji} {state}")),
        (Some(part), None) | (None, Some(part)) => Some(part.to_owned()),
        (None, None) => None,
    }
}

/// Parses both the summary status line and the full [`Activities`] list in a
/// single pass over a presence's `activities` JSON array.
pub fn parse_activities(raw: &Value) -> (Option<String>, Activities) {
    const CUSTOM: u64 = 4;
    let parsed = activities(raw);
    let custom = raw
        .as_array()
        .and_then(|list| list.iter().find(|activity| activity["type"] == CUSTOM))
        .and_then(custom_status_line);
    let line = custom.or_else(|| parsed.iter().find_map(crate::activity::Activity::line));
    (line, parsed)
}

/// What Discord shows under a member's name: their custom status, else what
/// they're playing, streaming, listening to, watching or competing in. A
/// custom emoji starts the status in Discord's markup, `<:name:id>`; see
/// [`status_emoji`].
pub fn activity(raw: &Value) -> Option<String> {
    const CUSTOM: u64 = 4;
    if let Some(custom) = raw
        .as_array()?
        .iter()
        .find(|activity| activity["type"] == CUSTOM)
        .and_then(custom_status_line)
    {
        return Some(custom);
    }
    activities(raw)
        .iter()
        .find_map(crate::activity::Activity::line)
}

/// The custom emoji an [`activity`] starts with, and the words after it.
pub fn status_emoji(activity: &str) -> Option<(CustomEmoji, &str)> {
    let end = activity.strip_prefix('<')?.find('>')? + 2;
    let emoji = message::custom_emoji(&activity[..end]).pop()?;
    Some((emoji, activity[end..].trim_start()))
}
