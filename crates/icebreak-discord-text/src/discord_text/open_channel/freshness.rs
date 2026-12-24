use super::*;

pub(super) type ThreadMap<'a> = HashMap<&'a str, &'a icebreak_discord_proto::ready::Channel>;

/// Builds a thread id map only when `server` has threads and at least one
/// checked message links to a thread, avoiding O(M * T) linear scans.
pub(super) fn thread_map<'a>(
    server: Option<&'a icebreak_discord_proto::ready::Server>,
    needed: bool,
) -> Option<ThreadMap<'a>> {
    let server = server.filter(|server| needed && !server.threads.is_empty())?;
    Some(
        server
            .threads
            .iter()
            .map(|thread| (thread.id.as_str(), thread))
            .collect(),
    )
}

/// Computes `(may_pin, may_forward, deletes, moderates)` for `channel` with a
/// single channel lookup and a single `channel_permissions` call.
pub(super) fn channel_rights(
    server: Option<&MarkedServer>,
    channel_id: &str,
    me: &str,
) -> (bool, bool, Deletes, bool) {
    use icebreak_discord_proto::ready::permission;
    let Some(server) = server else {
        return (true, true, Deletes::Own, false);
    };
    // In the server, not the channel, as Discord's client asks before it
    // marks a timed out author (canManageUser).
    let moderates =
        server.server_permissions(me, &server.marks.roles) & permission::MODERATE_MEMBERS != 0;
    let Some(channel) = server.server.channel(channel_id) else {
        return (false, false, Deletes::Own, moderates);
    };
    let perms = server.channel_permissions(channel, me, &server.marks.roles);
    let may_pin = perms & permission::PIN_MESSAGES != 0;
    let may_forward = !server.forwarding_disabled
        && (server.roles.is_empty() || perms & permission::READ_MESSAGE_HISTORY != 0);
    let reopens = permission::SEND_MESSAGES | permission::SEND_MESSAGES_IN_THREADS;
    let deletes = match &channel.thread {
        Some(thread)
            if thread.archived
                && (thread.locked || !server.roles.is_empty() && perms & reopens != reopens) =>
        {
            Deletes::None
        }
        _ if perms & permission::MANAGE_MESSAGES != 0 => Deletes::Any,
        _ => Deletes::Own,
    };
    (may_pin, may_forward, deletes, moderates)
}

struct AuthorMeta {
    name: Option<String>,
    avatar: String,
    decoration: Option<Arc<str>>,
    style: Option<Arc<icebreak_model::chat::NameStyle>>,
    color: Option<u32>,
    color_end: Option<(u32, Option<u32>)>,
    tag: Option<icebreak_model::chat::ServerTag>,
    joined_at: Option<u64>,
    timed_out_until: Option<u64>,
}

/// Per-publish cache of author fields that depend on [`Discord::names_version`],
/// so a global name/member update only invalidates rows that actually changed.
pub(super) struct AuthorCache<'a> {
    guild: &'a str,
    server: Option<&'a MarkedServer>,
    me: &'a str,
    moderates: bool,
    now: u64,
    server_old_enough: bool,
    by_id: HashMap<&'a str, AuthorMeta>,
}

impl<'a> AuthorCache<'a> {
    pub(super) fn new(
        guild: &'a str,
        server: Option<&'a MarkedServer>,
        me: &'a str,
        moderates: bool,
    ) -> Self {
        let now = icebreak_text::clock::now_ms();
        let server_old_enough = server.is_some()
            && now.saturating_sub(icebreak_discord_proto::message::snowflake_ms(guild))
                >= NEW_MEMBER_MS;
        Self {
            guild,
            server,
            me,
            moderates,
            now,
            server_old_enough,
            by_id: HashMap::new(),
        }
    }

    fn author(&mut self, names: &Names, id: &'a str) -> &AuthorMeta {
        let guild = self.guild;
        let guild_ref = guild_id(Some(guild));
        let server = self.server;
        let me = self.me;
        let moderates = self.moderates;
        self.by_id.entry(id).or_insert_with(|| {
            let roles = server.map(|server| names.roles(&server.id, id));
            let timed_out_until = if moderates && let Some((marked, roles)) = server.zip(roles) {
                names.timed_out_until(guild, id).and_then(|until| {
                    shown_timeout(
                        &marked.server,
                        (me, marked.marks.roles.as_slice()),
                        (id, roles),
                        until,
                    )
                })
            } else {
                None
            };
            AuthorMeta {
                name: names.name(guild, id).map(str::to_owned),
                avatar: names.avatar(guild_ref, id),
                decoration: names.decoration(guild_ref, id),
                style: names
                    .style(guild_ref, id)
                    .map(|style| Arc::new(style.into())),
                color: server
                    .zip(roles)
                    .and_then(|(server, roles)| server.color(roles)),
                color_end: server
                    .zip(roles)
                    .and_then(|(server, roles)| server.gradient(roles)),
                tag: discord::server_tag(names.server_tag(id).cloned()),
                joined_at: server.and_then(|_| names.joined_at(guild, id)),
                timed_out_until,
            }
        })
    }

    /// Returns whether `row` would still show the exact same name-dependent
    /// data after a `names_version` bump.
    pub(super) fn row_current(
        &mut self,
        names: &Names,
        message: &'a Message,
        row: &ChatMessage,
    ) -> bool {
        if message.system.is_some()
            || message.interaction.is_some()
            || !message.embeds.is_empty()
            || !message.components.is_empty()
            || row.notice.is_some()
            || row.used.is_some()
            || message.content.contains("<@")
        {
            return false;
        }
        let author_ok = {
            let server_old_enough = self.server_old_enough;
            let now = self.now;
            let meta = self.author(names, &message.author_id);
            let name_avatar_ok = if message.webhook.is_some() {
                true
            } else {
                row.author == meta.name.as_deref().unwrap_or(message.author.as_str())
                    && row.avatar.as_deref() == Some(meta.avatar.as_str())
            };
            let new_member = server_old_enough
                && !message.bot
                && meta
                    .joined_at
                    .is_some_and(|joined| now.saturating_sub(joined) < NEW_MEMBER_MS);
            name_avatar_ok
                && row.decoration == meta.decoration
                && row.style == meta.style
                && row.color == meta.color
                && row.color_end == meta.color_end
                && row.tag == meta.tag
                && row.new_member == new_member
                && row.author_timed_out_until == meta.timed_out_until
        };
        if !author_ok {
            return false;
        }
        match (&message.reply, &row.reply) {
            (None, None) => true,
            (Some(DiscordReply::Deleted), Some(_))
            | (Some(DiscordReply::Unknown { .. }), Some(_)) => true,
            (
                Some(DiscordReply::Message {
                    author_id,
                    author,
                    webhook,
                    content,
                    ..
                }),
                Some(reply_row),
            ) => {
                if content.contains("<@") {
                    return false;
                }
                let meta = self.author(names, author_id);
                let name_avatar_ok = if webhook.is_some() {
                    true
                } else {
                    reply_row.author == meta.name.as_deref().unwrap_or(author.as_str())
                        && reply_row.avatar.as_deref() == Some(meta.avatar.as_str())
                };
                name_avatar_ok && reply_row.color == meta.color && reply_row.tag == meta.tag
            }
            _ => false,
        }
    }
}
