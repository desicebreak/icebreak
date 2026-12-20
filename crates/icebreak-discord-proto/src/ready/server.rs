use super::*;

impl Server {
    /// [`Self::server_permissions`] with a channel's or category's
    /// overwrites applied: @everyone's, the roles', then the member's.
    /// Channel Permissions asks it of a draft's overwrites too.
    pub fn overwritten(&self, overwrites: &[Overwrite], user: &str, roles: &[String]) -> u64 {
        let mut permissions = self.role_permissions(user, roles);
        if permissions == permission::ALL {
            return permissions;
        }
        let mut apply = |allow: u64, deny: u64| {
            permissions &= !deny;
            permissions |= allow;
        };
        if let Some(everyone) = overwrites
            .iter()
            .find(|overwrite| !overwrite.member && overwrite.id == self.id)
        {
            apply(everyone.allow, everyone.deny);
        }
        let (allow, deny) = overwrites
            .iter()
            .filter(|overwrite| !overwrite.member && roles.contains(&overwrite.id))
            .fold((0, 0), |(allow, deny), overwrite| {
                (allow | overwrite.allow, deny | overwrite.deny)
            });
        apply(allow, deny);
        if let Some(member) = overwrites
            .iter()
            .find(|overwrite| overwrite.member && overwrite.id == user)
        {
            apply(member.allow, member.deny);
        }
        self.timed_out(user, permissions)
    }

    /// `permissions` as a timeout of `user`'s leaves them: viewing channels
    /// and reading their history, unless the owner or an administrator,
    /// as Discord's client works it out after the overwrites.
    pub(super) fn timed_out(&self, user: &str, permissions: u64) -> u64 {
        match &self.my_timeout {
            Some(timeout) if timeout.user == user && permissions != permission::ALL => {
                permissions & (VIEW_CHANNEL | permission::READ_MESSAGE_HISTORY)
            }
            _ => permissions,
        }
    }

    /// The position of the highest of `roles`, which decides whom a member
    /// outranks; 0, @everyone's, with none.
    pub fn top_position(&self, roles: &[String]) -> i64 {
        roles
            .iter()
            .filter_map(|role| self.role_positions.get(role))
            .copied()
            .max()
            .unwrap_or_default()
    }

    /// Whether `me`, holding `my_roles`, outranks `target`, holding
    /// `target_roles`, as Discord requires before kicking, banning, timing
    /// out, renaming or changing the roles of someone: nobody outranks the
    /// owner, the owner outranks everyone else, and otherwise the highest
    /// role must be higher. Nobody outranks themselves; their own nickname
    /// takes [`permission::CHANGE_NICKNAME`] instead.
    pub fn outranks(
        &self,
        me: &str,
        my_roles: &[String],
        target: &str,
        target_roles: &[String],
    ) -> bool {
        let owner = self.owner_id.as_deref();
        if me == target || owner == Some(target) {
            return false;
        }
        owner == Some(me) || self.top_position(my_roles) > self.top_position(target_roles)
    }

    /// When its paused invites resume, in Unix seconds, while they're
    /// paused at `now`: by `INVITES_DISABLED`, which has no end
    /// ([`u64::MAX`]), or by its Security Actions until a time to come, as
    /// Discord's client asks (its module 347951).
    pub fn invites_paused(&self, now: u64) -> Option<u64> {
        if self.invites_disabled {
            return Some(u64::MAX);
        }
        self.invites_paused_until.filter(|&until| until > now)
    }

    /// Whether `me`, holding `my_roles`, may give `role` to someone or take
    /// it away: it takes [`permission::MANAGE_ROLES`] and a highest role
    /// above it, unless `me` owns the server. Nobody grants @everyone, a
    /// role an integration manages, or one the server doesn't have.
    pub fn may_grant(&self, me: &str, my_roles: &[String], role: &str) -> bool {
        let Some(position) = self.role_positions.get(role) else {
            return false;
        };
        if role == self.id || self.managed_roles.contains(role) {
            return false;
        }
        if self.owner_id.as_deref() == Some(me) {
            return true;
        }
        self.server_permissions(me, my_roles) & permission::MANAGE_ROLES != 0
            && self.top_position(my_roles) > *position
    }
}

/// Discord sends permission bits as decimal strings.
pub(super) fn bits(value: &Value) -> u64 {
    value
        .as_str()
        .and_then(|bits| bits.parse().ok())
        .or_else(|| value.as_u64())
        .unwrap_or_default()
}

/// A role object as its id and permission bits.
pub fn role(role: &Value) -> Option<(String, u64)> {
    Some((role["id"].as_str()?.to_owned(), bits(&role["permissions"])))
}

impl Server {
    /// Adds or replaces a role from a role object.
    pub fn put_role(&mut self, value: &Value) {
        if let Some((id, permissions)) = role(value) {
            if let Some(name) = value["name"].as_str() {
                Arc::make_mut(&mut self.role_names).insert(id.clone(), name.to_owned());
            }
            if value["managed"].as_bool() == Some(true) {
                Arc::make_mut(&mut self.managed_roles).insert(id.clone());
            } else {
                Arc::make_mut(&mut self.managed_roles).remove(&id);
            }
            if value["mentionable"].as_bool() == Some(true) {
                Arc::make_mut(&mut self.mentionable_roles).insert(id.clone());
            } else {
                Arc::make_mut(&mut self.mentionable_roles).remove(&id);
            }
            match value["icon"].as_str().filter(|hash| !hash.is_empty()) {
                Some(hash) => {
                    Arc::make_mut(&mut self.role_icons)
                        .insert(id.clone(), role_icon(&id, hash).into());
                }
                None => {
                    Arc::make_mut(&mut self.role_icons).remove(&id);
                }
            }
            Arc::make_mut(&mut self.role_positions)
                .insert(id.clone(), value["position"].as_i64().unwrap_or_default());
            match value["color"].as_u64().filter(|color| *color != 0) {
                Some(color) => {
                    let position = value["position"].as_i64().unwrap_or_default();
                    Arc::make_mut(&mut self.role_colors)
                        .insert(id.clone(), (position, color as u32));
                }
                None => {
                    Arc::make_mut(&mut self.role_colors).remove(&id);
                }
            }
            match value["colors"]["secondary_color"].as_u64() {
                Some(color) => {
                    // A third colour makes it holographic, as Discord calls it.
                    let third = value["colors"]["tertiary_color"]
                        .as_u64()
                        .map(|third| third as u32);
                    Arc::make_mut(&mut self.role_gradients)
                        .insert(id.clone(), (color as u32, third));
                }
                None => {
                    Arc::make_mut(&mut self.role_gradients).remove(&id);
                }
            }
            Arc::make_mut(&mut self.roles).insert(id, permissions);
        }
    }

    /// Removes a deleted role.
    pub fn remove_role(&mut self, id: &str) {
        Arc::make_mut(&mut self.roles).remove(id);
        Arc::make_mut(&mut self.role_names).remove(id);
        Arc::make_mut(&mut self.role_colors).remove(id);
        Arc::make_mut(&mut self.role_gradients).remove(id);
        Arc::make_mut(&mut self.role_icons).remove(id);
        Arc::make_mut(&mut self.role_positions).remove(id);
        Arc::make_mut(&mut self.mentionable_roles).remove(id);
        Arc::make_mut(&mut self.managed_roles).remove(id);
    }

    /// Whether `user`, holding `roles`, may mention @everyone, @here and every role
    /// in `channel`.
    pub fn may_mention_everyone(&self, channel: &Channel, user: &str, roles: &[String]) -> bool {
        !self.roles.is_empty()
            && self.channel_permissions(channel, user, roles) & MENTION_EVERYONE != 0
    }

    /// The roles a message in a channel may mention, highest first, with their ids and
    /// colours: every named role with `everyone`, else those anyone may mention.
    pub fn mentionable(&self, everyone: bool) -> Vec<(String, String, Option<u32>)> {
        let mut roles: Vec<_> = self
            .role_names
            .iter()
            .filter(|(id, _)| **id != self.id && (everyone || self.mentionable_roles.contains(*id)))
            .map(|(id, name)| {
                let position = self.role_positions.get(id).copied().unwrap_or_default();
                let color = self.role_colors.get(id).map(|(_, color)| *color);
                (std::cmp::Reverse(position), id.clone(), name.clone(), color)
            })
            .collect();
        roles.sort();
        roles
            .into_iter()
            .map(|(_, id, name, color)| (id, name, color))
            .collect()
    }

    /// A member's named roles, highest first, each with its colour if it has one.
    /// [`Self::named_roles`] with each role's id first.
    pub fn named_roles_with_ids(&self, roles: &[String]) -> Vec<(String, String, Option<u32>)> {
        let mut named: Vec<_> = roles
            .iter()
            .filter(|role| **role != self.id)
            .filter_map(|role| {
                let name = self.role_names.get(role)?;
                let position = self.role_positions.get(role).copied().unwrap_or_default();
                let color = self.role_colors.get(role).map(|(_, color)| *color);
                Some((
                    std::cmp::Reverse(position),
                    name.clone(),
                    role.clone(),
                    color,
                ))
            })
            .collect();
        named.sort();
        named
            .into_iter()
            .map(|(_, name, id, color)| (id, name, color))
            .collect()
    }

    pub fn named_roles(&self, roles: &[String]) -> Vec<(String, Option<u32>)> {
        let mut named: Vec<_> = roles
            .iter()
            .filter(|role| **role != self.id)
            .filter_map(|role| {
                let name = self.role_names.get(role)?;
                let position = self.role_positions.get(role).copied().unwrap_or_default();
                let color = self.role_colors.get(role).map(|(_, color)| *color);
                // Two roles at one position rank by id, the older higher,
                // as Discord's client ranks them.
                let id = role.parse::<u64>().unwrap_or(u64::MAX);
                Some(((std::cmp::Reverse(position), id), name.clone(), color))
            })
            .collect();
        named.sort_by_key(|(rank, ..)| *rank);
        named
            .into_iter()
            .map(|(_, name, color)| (name, color))
            .collect()
    }

    /// The picture of a member's highest role that has one, as Discord draws
    /// it by their name.
    pub fn role_icon(&self, roles: &[String]) -> Option<Arc<str>> {
        if !self.role_icons_allowed {
            return None;
        }
        roles
            .iter()
            .filter(|role| self.role_icons.contains_key(*role))
            .max_by_key(|role| self.role_positions.get(*role).copied().unwrap_or_default())
            .and_then(|role| self.role_icons.get(role).cloned())
    }

    /// The picture beside a role's group in a member list, while the server
    /// may have role icons.
    pub fn group_role_icon(&self, role: &str) -> Option<Arc<str>> {
        self.role_icons_allowed
            .then(|| self.role_icons.get(role).cloned())
            .flatten()
    }

    /// The colour Discord gives a member's name: their highest coloured role's.
    pub fn color(&self, roles: &[String]) -> Option<u32> {
        roles
            .iter()
            .filter_map(|role| self.role_colors.get(role))
            .max_by_key(|(position, _)| *position)
            .map(|(_, color)| *color)
    }

    /// Where a member's name's gradient ends: the second colour of the
    /// highest coloured role they have, when that role's name is a
    /// gradient, as Discord's enhanced role colours draw it.
    pub fn gradient(&self, roles: &[String]) -> Option<(u32, Option<u32>)> {
        if !self.role_gradients_allowed {
            return None;
        }
        let top = roles
            .iter()
            .filter_map(|role| Some((role, self.role_colors.get(role)?)))
            .max_by_key(|(_, (position, _))| *position)?
            .0;
        self.role_gradients.get(top).copied()
    }
}

pub fn user_id(ready: &Value) -> Option<&str> {
    ready["user"]["id"].as_str()
}

/// Who the account READY came for is, as the account switcher lists it.
pub struct OwnAccount {
    pub username: String,
    pub name: String,
    pub avatar: String,
}

/// The account READY came for, or none if READY doesn't say.
pub fn own_account(ready: &Value) -> Option<OwnAccount> {
    let user = &ready["user"];
    let id = user["id"].as_str()?;
    let username = user["username"].as_str()?;
    Some(OwnAccount {
        username: username.to_owned(),
        name: display_name(user).unwrap_or(username).to_owned(),
        avatar: avatar(id, user["avatar"].as_str()),
    })
}

/// The login Discord refreshed this one to, which takes the place of the
/// one Icebreak identified with from now on. The web client's capabilities,
/// which Icebreak sends, ask for it.
pub fn auth_token(ready: &Value) -> Option<&str> {
    ready["auth_token"]
        .as_str()
        .filter(|token| !token.is_empty())
}

/// Version state from the last READY, sent in IDENTIFY's `client_state` so
/// Discord omits unchanged servers, read states and notification settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClientState {
    #[serde(default)]
    pub guild_versions: HashMap<String, u64>,
    #[serde(default)]
    pub highest_last_message_id: u64,
    #[serde(default)]
    pub read_state_version: i64,
    #[serde(default)]
    pub user_guild_settings_version: i64,
    #[serde(default)]
    pub api_code_version: u64,
}

impl ClientState {
    /// The `client_state` object for IDENTIFY. Without cached versions, sends
    /// an empty `guild_versions` so Discord answers with a full READY.
    pub fn identify_json(&self) -> Value {
        if self.guild_versions.is_empty()
            && self.read_state_version == 0
            && self.user_guild_settings_version == 0
        {
            return serde_json::json!({ "guild_versions": {} });
        }
        serde_json::json!({
            "guild_versions": self.guild_versions,
            "highest_last_message_id": self.highest_last_message_id.to_string(),
            "read_state_version": self.read_state_version,
            "user_guild_settings_version": self.user_guild_settings_version,
            "user_settings_version": -1,
            "private_channels_version": "0",
            "api_code_version": self.api_code_version,
        })
    }

    /// Reads the versions from `ready`, keeping only servers currently held
    /// and available in `servers`.
    pub fn from_ready(
        ready: &Value,
        prev: &Self,
        highest_last_message_id: u64,
        servers: &[Arc<Server>],
    ) -> Self {
        let available: HashSet<&str> = servers
            .iter()
            .filter(|server| !server.unavailable)
            .map(|server| server.id.as_str())
            .collect();
        let mut guild_versions = HashMap::new();
        for guild in ready["guilds"].as_array().into_iter().flatten() {
            let Some(id) = guild["id"].as_str() else {
                continue;
            };
            // Discord couldn't say what was deleted since the version sent:
            // without its version, the next READY brings it in full.
            if !available.contains(id) || guild["unable_to_sync_deletes"].as_bool() == Some(true) {
                continue;
            }
            if let Some(version) = guild["version"]
                .as_u64()
                .or_else(|| prev.guild_versions.get(id).copied())
            {
                guild_versions.insert(id.to_owned(), version);
            }
        }
        Self {
            guild_versions,
            highest_last_message_id,
            read_state_version: ready["read_state"]["version"]
                .as_i64()
                .unwrap_or(prev.read_state_version),
            user_guild_settings_version: ready["user_guild_settings"]["version"]
                .as_i64()
                .unwrap_or(prev.user_guild_settings_version),
            api_code_version: ready["api_code_version"]
                .as_u64()
                .unwrap_or(prev.api_code_version),
        }
    }

    /// Drops versions for servers no longer held or currently unavailable, and
    /// updates `highest_last_message_id`.
    pub fn retain_servers(&mut self, servers: &[Arc<Server>], highest_last_message_id: u64) {
        let available: HashSet<&str> = servers
            .iter()
            .filter(|server| !server.unavailable)
            .map(|server| server.id.as_str())
            .collect();
        self.guild_versions
            .retain(|id, _| available.contains(id.as_str()));
        self.highest_last_message_id = highest_last_message_id;
    }
}

/// Servers from READY's guilds, in READY's order; the service orders them as
/// the account's settings say.
pub fn servers(ready: &Value) -> Vec<Server> {
    servers_with_cache(ready, &[])
}

/// Servers from READY's guilds, filling in unchanged data for `data_mode:
/// "partial"` guilds from `cached`.
pub fn servers_with_cache(ready: &Value, cached: &[crate::marked::MarkedServer]) -> Vec<Server> {
    ready["guilds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|guild| server_from_ready(guild, cached))
        .collect()
}

pub(super) fn server_from_ready(
    guild: &Value,
    cached: &[crate::marked::MarkedServer],
) -> Option<Server> {
    if guild["data_mode"].as_str() == Some("partial")
        && let Some(id) = guild["id"].as_str()
        && let Some(known) = cached
            .iter()
            .find(|known| known.id == id && !known.unavailable)
    {
        return Some(apply_partial_server(&known.server, guild));
    }
    server(guild)
}
