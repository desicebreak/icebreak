use super::*;

impl Names {
    /// These names as [`SavedNames`], serialized straight from the maps
    /// rather than from a copy of them: 20,000 people take 17 MiB.
    pub fn saving(&self) -> SavingNames<'_> {
        SavingNames(self)
    }

    pub fn restore(saved: SavedNames) -> Self {
        let keyed = |list: Vec<(String, String, String)>| {
            list.into_iter()
                .filter_map(|(guild, user, value)| Some((member_key(&guild, &user)?, value)))
                .collect()
        };
        let by_user = |list: Vec<(String, String)>| {
            list.into_iter()
                .filter_map(|(user, value)| Some((id(&user)?, value)))
                .collect()
        };
        let mut names = Self {
            users: by_user(saved.users),
            nicknames: keyed(saved.nicknames),
            members: saved
                .members
                .iter()
                .filter_map(|(guild, user)| member_key(guild, user))
                .collect(),
            avatars: by_user(saved.avatars),
            member_avatars: keyed(saved.member_avatars),
            roles: saved
                .roles
                .into_iter()
                .filter_map(|(guild, user, roles)| Some((member_key(&guild, &user)?, roles.into())))
                .collect(),
            usernames: by_user(saved.usernames),
            bots: saved.bots.iter().filter_map(|user| id(user)).collect(),
            tags: saved
                .tags
                .into_iter()
                .map(|(user, text, badge)| (user, None, text, badge))
                .chain(saved.server_tags)
                .filter_map(|(user, guild, text, badge)| {
                    let guild = guild.and_then(|guild| guild.parse().ok());
                    Some((id(&user)?, Tag { text, badge, guild }))
                })
                .collect(),
            decorations: saved
                .decorations
                .iter()
                .filter_map(|(user, sku)| Some((id(user)?, id(sku)?)))
                .collect(),
            nameplates: saved
                .nameplates
                .iter()
                .filter_map(|(user, sku, palette)| {
                    Some((id(user)?, Plate::restore(id(sku)?, palette)))
                })
                .collect(),
            member_decorations: saved
                .member_decorations
                .iter()
                .filter_map(|(guild, user, sku)| Some((member_key(guild, user)?, id(sku)?)))
                .collect(),
            member_nameplates: saved
                .member_nameplates
                .iter()
                .filter_map(|(guild, user, sku, palette)| {
                    Some((member_key(guild, user)?, Plate::restore(id(sku)?, palette)))
                })
                .collect(),
            styles: saved
                .styles
                .into_iter()
                .filter_map(|(user, style)| Some((id(&user)?, style)))
                .collect(),
            member_styles: saved
                .member_styles
                .into_iter()
                .filter_map(|(guild, user, style)| Some((member_key(&guild, &user)?, style)))
                .collect(),
            ..Self::default()
        };
        // Those kept from before go before anyone learned since.
        let people: HashSet<Id> = names
            .users
            .keys()
            .chain(names.avatars.keys())
            .chain(names.usernames.keys())
            .chain(names.members.iter().map(|(_, user)| user))
            .copied()
            .collect();
        names.seen = people
            .into_iter()
            .zip(1..)
            .map(|(user, at)| (user, AtomicU64::new(at)))
            .collect();
        names.ticks = AtomicU64::new(names.seen.len() as u64);
        if names.seen.len() > KEPT_PEOPLE {
            names.forget();
        }
        names
    }

    /// Notes that `user` was looked up just now; whether they were known.
    pub(super) fn touch(&self, user: Id) -> bool {
        let Some(at) = self.seen.get(&user) else {
            return false;
        };
        let current = self.ticks.load(Relaxed);
        if current.saturating_sub(at.load(Relaxed)) >= TOUCH_STEP {
            at.store(current, Relaxed);
        }
        true
    }

    /// Notes that `user` was learned just now, and forgets the quarter of
    /// people not seen for longest once there are too many; whether they
    /// were known before.
    pub(super) fn saw(&mut self, user: Id) -> bool {
        if self.touch(user) {
            return true;
        }
        let now = self.ticks.fetch_add(1, Relaxed) + 1;
        self.seen.insert(user, AtomicU64::new(now));
        if self.seen.len() > KEPT_PEOPLE {
            self.forget();
        }
        false
    }

    /// Forgets the quarter of people not seen for longest. What was shown
    /// with them stays as it was, so the version stays.
    pub(super) fn forget(&mut self) {
        let mut times: Vec<u64> = self.seen.values().map(|at| at.load(Relaxed)).collect();
        let quarter = times.len() / 4;
        let (_, &mut until, _) = times.select_nth_unstable(quarter);
        self.seen.retain(|_, at| *at.get_mut() > until);
        let seen = &self.seen;
        self.users.retain(|user, _| seen.contains_key(user));
        self.usernames.retain(|user, _| seen.contains_key(user));
        self.bots.retain(|user| seen.contains_key(user));
        self.officials.retain(|user| seen.contains_key(user));
        self.avatars.retain(|user, _| seen.contains_key(user));
        self.tags.retain(|user, _| seen.contains_key(user));
        self.decorations.retain(|user, _| seen.contains_key(user));
        self.nameplates.retain(|user, _| seen.contains_key(user));
        self.styles.retain(|user, _| seen.contains_key(user));
        self.member_decorations
            .retain(|(_, user), _| seen.contains_key(user));
        self.member_nameplates
            .retain(|(_, user), _| seen.contains_key(user));
        self.member_styles
            .retain(|(_, user), _| seen.contains_key(user));
        self.nicknames
            .retain(|(_, user), _| seen.contains_key(user));
        self.members.retain(|(_, user)| seen.contains_key(user));
        self.member_avatars
            .retain(|(_, user), _| seen.contains_key(user));
        self.roles.retain(|(_, user), _| seen.contains_key(user));
        self.timeouts.retain(|(_, user), _| seen.contains_key(user));
        self.boosts.retain(|(_, user), _| seen.contains_key(user));
        self.joins.retain(|(_, user), _| seen.contains_key(user));
        self.platforms.retain(|user, _| seen.contains_key(user));
        self.save_version += 1;
    }

    /// Learns where `user` is signed in from a presence's `client_status`:
    /// `{ "desktop": "online", "mobile": "idle" }`. An empty one, or a
    /// presence without it, says they are on none.
    pub fn learn_platforms(&mut self, user: &str, client_status: &Value) {
        let Some(id) = id(user) else {
            return;
        };
        self.saw(id);
        let platforms = Platforms::parse(client_status);
        if platforms == Platforms::default() {
            self.platforms.remove(&id);
        } else {
            self.platforms.insert(id, platforms);
        }
    }

    /// Where `user` is signed in, as the last presence Discord sent about
    /// them said; none when no presence said.
    pub fn platforms(&self, user: &str) -> Option<Platforms> {
        let id = id(user)?;
        self.touch(id);
        self.platforms.get(&id).copied()
    }

    /// Changes whenever what [`Names::name`], [`Names::avatar`],
    /// [`Names::roles`] or [`Names::render`] give may have.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Changes whenever anything persisted by [`Names::saving`] changes.
    pub fn save_version(&self) -> u64 {
        self.save_version
    }

    pub fn learn_user(&mut self, user: &Value) {
        let Some(id) = user["id"].as_str().and_then(id) else {
            return;
        };
        let known = self.saw(id);
        let mut learned = false;
        let mut saved_changed = false;
        if let Some(name) = ready::display_name(user) {
            learned |= changed_str(&mut self.users, id, Some(name));
        }
        if let Some(username) = user["username"].as_str()
            && self.usernames.get(&id).map(String::as_str) != Some(username)
        {
            self.usernames.insert(id, username.to_owned());
            saved_changed = true;
        }
        // Partial user objects leave both out.
        if user.get("system").is_some() || user.get("public_flags").is_some() {
            if is_official(user) {
                self.officials.insert(id);
            } else {
                self.officials.remove(&id);
            }
        }
        // Partial user objects leave it out.
        match user["bot"].as_bool() {
            Some(true) => {
                saved_changed |= self.bots.insert(id);
            }
            Some(false) => {
                saved_changed |= self.bots.remove(&id);
            }
            None => {}
        }
        // Partial user objects leave the avatar out; null removes it.
        match user.get("avatar") {
            Some(Value::String(hash)) => {
                learned |= changed_str(&mut self.avatars, id, Some(hash.as_str()));
            }
            Some(Value::Null) => learned |= changed_str(&mut self.avatars, id, None),
            _ => {}
        }
        // Partial user objects leave the tag out; null takes it away, and
        // so does turning it off.
        match user.get("primary_guild") {
            Some(primary @ Value::Object(_)) => {
                learned |= changed(&mut self.tags, id, Tag::parse(primary));
            }
            Some(Value::Null) => learned |= changed(&mut self.tags, id, None),
            _ => {}
        }
        // Partial user objects leave both out; null, or nothing equipped,
        // removes them.
        if let Some(data) = user.get("avatar_decoration_data") {
            learned |= changed(
                &mut self.decorations,
                id,
                collectibles::decoration_sku(data),
            );
        }
        if let Some(equipped) = user.get("collectibles") {
            let plate = Plate::parse(&equipped["nameplate"]);
            learned |= changed(&mut self.nameplates, id, plate);
        }
        if let Some(style) = user.get("display_name_styles") {
            learned |= changed(&mut self.styles, id, Style::parse(style));
        }
        self.version += u64::from(known && learned);
        self.save_version += u64::from(learned || saved_changed);
    }

    /// Learns a member object; its user id is in `user` or `user_id`.
    pub fn learn_member(&mut self, guild: &str, member: &Value) {
        self.learn_member_with_user(guild, &member["user"], member);
    }

    fn learn_member_with_user(&mut self, guild: &str, user_value: &Value, member: &Value) {
        let user = member["user_id"]
            .as_str()
            .or_else(|| user_value["id"].as_str())
            .and_then(id);
        let known = user.is_some_and(|user| self.seen.contains_key(&user));
        self.learn_user(user_value);
        let (Some(user), Some(guild)) = (user, id(guild)) else {
            return;
        };
        self.saw(user);
        let key = (guild, user);
        let mut learned = changed_str(&mut self.nicknames, key, member["nick"].as_str());
        learned |= changed_str(&mut self.member_avatars, key, member["avatar"].as_str());
        // Some member objects leave the roles out.
        if let Some(roles) = member["roles"].as_array() {
            let same = self.roles.get(&key).is_some_and(|held| {
                let mut iter = roles.iter().filter_map(Value::as_str);
                held.iter().all(|old| iter.next() == Some(old.as_str())) && iter.next().is_none()
            });
            if !same {
                let roles: Arc<[String]> = roles
                    .iter()
                    .filter_map(|role| role.as_str().map(str::to_owned))
                    .collect();
                self.roles.insert(key, roles);
                learned = true;
            }
        }
        // What they equip for this server alone, which is there when they do
        // and null when they don't; a member object that leaves them out says
        // nothing.
        if let Some(data) = member.get("avatar_decoration_data") {
            learned |= changed(
                &mut self.member_decorations,
                key,
                collectibles::decoration_sku(data),
            );
        }
        if let Some(equipped) = member.get("collectibles") {
            let plate = Plate::parse(&equipped["nameplate"]);
            learned |= changed(&mut self.member_nameplates, key, plate);
        }
        if let Some(style) = member.get("display_name_styles") {
            learned |= changed(&mut self.member_styles, key, Style::parse(style));
        }
        let mut saved_changed = learned;
        // Present when known, null when they aren't timed out; a time past
        // is a timeout that ended. A moderator's messages show it.
        if let Some(until) = member.get("communication_disabled_until") {
            let until = until.as_str().and_then(iso_ms);
            learned |= changed(&mut self.timeouts, key, until);
        }
        // Present when known, null when they don't boost it.
        if let Some(since) = member.get("premium_since") {
            let since = since.as_str().and_then(iso_ms);
            changed(&mut self.boosts, key, since);
        }
        // One who left and came back (flag DID_REJOIN) isn't new, as
        // Discord's client marks them.
        if let Some(joined) = member.get("joined_at") {
            let rejoined = member["flags"].as_u64().is_some_and(|flags| flags & 1 != 0);
            let joined = joined.as_str().and_then(iso_ms).filter(|_| !rejoined);
            changed(&mut self.joins, key, joined);
        }
        saved_changed |= self.members.insert(key);
        self.version += u64::from(known && learned);
        self.save_version += u64::from(saved_changed);
    }

    /// Applies a confirmed role change to a member whose roles are known.
    pub fn change_member_role(&mut self, guild: &str, user: &str, role: &str, add: bool) -> bool {
        let Some(held) = member_key(guild, user).and_then(|key| self.roles.get_mut(&key)) else {
            return false;
        };
        if held.iter().any(|known| known == role) == add {
            return false;
        }
        *held = held
            .iter()
            .filter(|known| known.as_str() != role)
            .cloned()
            .chain(add.then(|| role.to_owned()))
            .collect();
        self.version += 1;
        self.save_version += 1;
        true
    }

    /// Forgets what's known of someone as a member of a server they left,
    /// were kicked from or banned from.
    pub fn forget_member(&mut self, guild: &str, user: &str) {
        let Some(key) = member_key(guild, user) else {
            return;
        };
        let learned = self.nicknames.remove(&key).is_some()
            | self.member_avatars.remove(&key).is_some()
            | self.roles.remove(&key).is_some()
            | self.member_decorations.remove(&key).is_some()
            | self.member_nameplates.remove(&key).is_some()
            | self.member_styles.remove(&key).is_some();
        self.timeouts.remove(&key);
        self.boosts.remove(&key);
        self.joins.remove(&key);
        let removed_member = self.members.remove(&key);
        self.version += u64::from(learned);
        self.save_version += u64::from(learned || removed_member);
    }

    /// When a member's timeout ends, in Unix milliseconds, if they're timed
    /// out as far as Icebreak knows; it may have ended already.
    pub fn timed_out_until(&self, guild: &str, user: &str) -> Option<u64> {
        self.timeouts.get(&member_key(guild, user)?).copied()
    }

    /// Since when a member has boosted their server, in Unix milliseconds,
    /// if they do as far as Icebreak knows.
    pub fn boosting_since(&self, guild: &str, user: &str) -> Option<u64> {
        self.boosts.get(&member_key(guild, user)?).copied()
    }

    /// When a member joined their server, in Unix milliseconds, if Discord
    /// has said.
    pub fn joined_at(&self, guild: &str, user: &str) -> Option<u64> {
        self.joins.get(&member_key(guild, user)?).copied()
    }

    /// The members known to hold `role` in a server, by user id.
    pub fn members_with_role(&self, guild: &str, role: &str) -> Vec<String> {
        let Some(guild) = id(guild) else {
            return Vec::new();
        };
        let mut members: Vec<String> = self
            .roles
            .iter()
            .filter(|((server, _), roles)| {
                *server == guild && roles.iter().any(|held| held == role)
            })
            .map(|((_, user), _)| user.to_string())
            .collect();
        members.sort();
        members
    }

    /// A member's roles in a server, as far as they're known.
    pub fn roles(&self, guild: &str, user: &str) -> &[String] {
        self.shared(guild, user).map_or(&[], |roles| roles)
    }

    /// A member's roles in a server, as far as they're known, shared rather
    /// than copied; none when they aren't known.
    pub fn shared_roles(&self, guild: &str, user: &str) -> Option<Arc<[String]>> {
        self.shared(guild, user).cloned()
    }

    pub(super) fn shared(&self, guild: &str, user: &str) -> Option<&Arc<[String]>> {
        let key = member_key(guild, user)?;
        self.touch(key.1);
        self.roles.get(&key)
    }

    /// Learns the author and the mentioned users of a message object, and
    /// those of the message it replies to.
    ///
    /// A user and their member object are learned together, so someone seen
    /// for the first time doesn't change [`Names::version`]: nothing shown
    /// yet named them.
    pub fn learn_message(&mut self, guild: Option<&str>, message: &Value) {
        // The next post by this webhook may speak for someone else.
        if !message["webhook_id"].is_string() {
            self.learn_with_member(guild, &message["author"], &message["member"]);
        }
        // Discord doesn't nest a reply's original inside the original.
        if message["referenced_message"].is_object() {
            self.learn_message(guild, &message["referenced_message"]);
        }
        for user in message["mentions"].as_array().into_iter().flatten() {
            self.learn_with_member(guild, user, &user["member"]);
        }
    }

    /// Learns a user, and their member object in `guild` when there is one.
    pub(super) fn learn_with_member(&mut self, guild: Option<&str>, user: &Value, member: &Value) {
        match (guild, member) {
            (Some(guild), Value::Object(_)) => self.learn_member_with_user(guild, user, member),
            _ => self.learn_user(user),
        }
    }

    /// Whether a user is a bot or an app, as far as it's known.
    pub fn is_bot(&self, user: &str) -> bool {
        id(user).is_some_and(|user| self.bots.contains(&user))
    }

    pub fn knows_member(&self, guild: &str, user: &str) -> bool {
        member_key(guild, user).is_some_and(|key| self.members.contains(&key))
    }
}
