use super::*;

impl Tracker {
    pub(super) fn apply_account(&mut self, event: &Event, data: &Value) -> bool {
        match event {
            Event::SessionsReplace => self.sessions(data),
            Event::UserConnectionsUpdate => {
                self.connections_changed += 1;
                true
            }
            Event::ReadySupplemental => {
                // The DMs left out of READY to make it smaller.
                for channel in data["lazy_private_channels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    self.unreads.learn_private_channel(channel);
                    self.put_private(channel);
                }
                for presence in data["merged_presences"]["friends"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    self.presence(presence["user_id"].as_str(), presence);
                }
                // Servers' presences, for the people of DMs who aren't
                // friends but share a server, as Discord's DM list shows them.
                for presence in data["merged_presences"]["guilds"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_array)
                    .flatten()
                {
                    let user = presence["user_id"].as_str();
                    if user.is_some_and(|user| self.in_private(user)) {
                        self.presence(user, presence);
                    }
                }
                self.guild_voice_states(event, &data["guilds"]);
                self.learn_members(&data["guilds"], &data["merged_members"]);
                true
            }
            Event::RelationshipAdd | Event::RelationshipUpdate => {
                self.relationship(data);
                true
            }
            Event::RelationshipRemove => {
                let id = data["id"].as_str().or_else(|| data["user_id"].as_str());
                self.friends.retain(|friend| Some(friend.as_str()) != id);
                self.blocked.retain(|blocked| Some(blocked.as_str()) != id);
                self.ignored.retain(|ignored| Some(ignored.as_str()) != id);
                if let Some(id) = id {
                    self.friend_set.remove(id);
                    self.requests.remove(id);
                    self.nicknames.remove(id);
                    self.friends_since.remove(id);
                }
                true
            }
            // The settings of type 1 hold the status.
            Event::UserSettingsProtoUpdate if data["settings"]["type"] == 1 => {
                let Some(encoded) = data["settings"]["proto"].as_str() else {
                    return false;
                };
                self.settings(encoded);
                true
            }
            // This account's Nitro, name and avatar can change while
            // connected, the last two from its profile editor.
            Event::UserUpdate if data["id"].as_str() == Some(self.me.as_str()) => {
                let premium = premium_type(data);
                let shown = |tracker: &Self| {
                    let names = tracker.read_names();
                    (
                        names.user_name(&tracker.me).map(str::to_owned),
                        names.username(&tracker.me).map(str::to_owned),
                        names.avatar(None, &tracker.me),
                        names.decoration(None, &tracker.me),
                        names.nameplate(None, &tracker.me),
                    )
                };
                let before = shown(self);
                self.learn_user(data);
                let mfa = data["mfa_enabled"].as_bool().unwrap_or(self.mfa);
                // Only this account's own USER_UPDATE has `email`, null
                // for none.
                let email = data.get("email").map_or(self.email, Value::is_string);
                let nsfw = data["nsfw_allowed"].as_bool().unwrap_or(self.nsfw_allowed);
                let changed = premium != self.premium
                    || mfa != self.mfa
                    || email != self.email
                    || nsfw != self.nsfw_allowed
                    || shown(self) != before;
                self.premium = premium;
                self.mfa = mfa;
                self.email = email;
                self.nsfw_allowed = nsfw;
                changed
            }
            // Friends' presences, and a server's for the people of DMs; the
            // member list takes servers' presences too.
            Event::PresenceUpdate => {
                let user = data["user"]["id"].as_str();
                if !data["guild_id"].is_null() && !user.is_some_and(|user| self.in_private(user)) {
                    if let Some(user) = user {
                        self.platforms(user, data);
                    }
                    return false;
                }
                self.presence(user, data) && self.shows_presence(user)
            }
            _ => false,
        }
    }
}
