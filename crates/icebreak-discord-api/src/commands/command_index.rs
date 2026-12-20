use super::*;

impl CommandIndex {
    /// An index as `GET .../application-command-index` gives it, with
    /// `user_installed` for `/users/@me`'s. A command or app Icebreak can't
    /// read is left out.
    pub fn parse(value: &Value, user_installed: bool) -> Self {
        let each = |key: &str| value[key].as_array().into_iter().flatten();
        let applications: Vec<Arc<CommandApp>> = each("applications")
            .filter_map(|app| {
                CommandApp::deserialize(app)
                    .inspect_err(
                        |error| tracing::debug!(%error, "unreadable app in a command index"),
                    )
                    .ok()
            })
            .map(Arc::new)
            .collect();
        let commands = each("application_commands")
            .filter_map(|raw| {
                Command::deserialize(raw)
                    .inspect_err(|error| tracing::debug!(%error, "unreadable command in an index"))
                    .ok()
                    .map(|command| (command, raw))
            })
            .map(|(mut command, raw)| {
                command.user_installed = user_installed;
                command.raw = raw.to_string().into_boxed_str();
                Arc::new(command)
            })
            .collect();
        let installed_here = if user_installed {
            vec![]
        } else {
            applications.iter().map(|app| app.id.clone()).collect()
        };
        Self {
            applications,
            commands,
            version: value["version"].as_str().unwrap_or_default().to_owned(),
            installed_here,
        }
    }

    /// This account's own index, `self`, with a place's, in the place's
    /// order and then the account's: Discord's client takes a command in
    /// both from the account's, and its app from the place's, which says
    /// who may use it there. Each is shared.
    pub fn merged(&self, place: &CommandIndex) -> CommandIndex {
        let mut merged = CommandIndex {
            applications: place.applications.clone(),
            commands: place
                .commands
                .iter()
                .map(|command| self.command(&command.id).unwrap_or(command).clone())
                .collect(),
            version: place.version.clone(),
            installed_here: place.installed_here.clone(),
        };
        for app in &self.applications {
            if !merged.applications.iter().any(|kept| kept.id == app.id) {
                merged.applications.push(app.clone());
            }
        }
        for command in &self.commands {
            if !merged.commands.iter().any(|kept| kept.id == command.id) {
                merged.commands.push(command.clone());
            }
        }
        merged
    }

    pub fn app(&self, id: &str) -> Option<&CommandApp> {
        self.applications
            .iter()
            .find(|app| app.id == id)
            .map(|app| &**app)
    }

    pub fn command(&self, id: &str) -> Option<&Arc<Command>> {
        self.commands.iter().find(|command| command.id == id)
    }

    /// The commands this account may use at `place`, in the index's
    /// order, as Discord's client decides; see [`Self::may_use`].
    pub fn usable<'a>(&'a self, place: &'a Place<'a>) -> impl Iterator<Item = &'a Arc<Command>> {
        self.commands
            .iter()
            .filter(move |command| self.may_use(command, place))
    }

    /// Whether this account may use `command` at `place`, step by step as
    /// Discord's client: where it may be used, whether it's age-restricted,
    /// then in a server, unless an administrator or it's installed for the
    /// account, the permissions to use commands and send there, the
    /// command's and then its app's overrides for the channel, the
    /// command's for the member, its app's for the member, which can only
    /// refuse, then `default_member_permissions`.
    pub fn may_use(&self, command: &Command, place: &Place<'_>) -> bool {
        let app = self.app(&command.application_id);
        let context = match (place.guild, place.recipient) {
            (Some(_), _) => Context::Guild,
            (None, Some(person)) if app.and_then(|app| app.bot_id.as_deref()) == Some(person) => {
                Context::BotDm
            }
            (None, _) => Context::PrivateChannel,
        };
        let allowed_here = match &command.contexts {
            Some(contexts) => contexts.contains(&(context as u8)),
            None => match context {
                Context::Guild => true,
                Context::BotDm => command.dm_permission != Some(false),
                Context::PrivateChannel => false,
            },
        };
        if !allowed_here || (command.nsfw && !place.nsfw) {
            return false;
        }
        let Some(guild) = place.guild else {
            return true;
        };
        if command.guild_id.as_deref().is_some_and(|its| its != guild) {
            return false;
        }
        let installs = command.integration_types.as_deref();
        if place.permissions == permission::ALL
            || place.permissions & permission::ADMINISTRATOR != 0
            || (command.user_installed
                && installs.is_some_and(|types| types.contains(&USER_INSTALL)))
        {
            return true;
        }
        let send = if place.parent.is_some() {
            permission::SEND_MESSAGES_IN_THREADS
        } else {
            permission::SEND_MESSAGES
        };
        let base = permission::VIEW_CHANNEL | USE_APPLICATION_COMMANDS | send;
        let installed = self.installed_here.contains(&command.application_id);
        if place.permissions & base != base
            && installed
            && installs.is_none_or(|types| types.contains(&GUILD_INSTALL))
        {
            return false;
        }
        let app = app.and_then(|app| app.permissions.as_ref());
        let own = command.permissions.as_ref();
        let channel = own.and_then(|own| channel_rule(own, guild, place));
        let app_channel = app.and_then(|app| channel_rule(app, guild, place));
        if channel == Some(false) || (channel.is_none() && app_channel == Some(false)) {
            return false;
        }
        if let Some(allowed) = own.and_then(|own| member_rule(own, guild, place)) {
            return allowed;
        }
        if app.and_then(|app| member_rule(app, guild, place)) == Some(false) {
            return false;
        }
        match &command.default_member_permissions {
            None => true,
            Some(needed) => needed
                .parse::<u64>()
                .is_ok_and(|needed| needed != 0 && place.permissions & needed == needed),
        }
    }
}

/// What a command's or app's permissions say of `place`'s channel: its own
/// (a thread its channel's), else all channels'.
pub(super) fn channel_rule(
    permissions: &Permissions,
    guild: &str,
    place: &Place<'_>,
) -> Option<bool> {
    let channel = place.parent.unwrap_or(place.channel);
    permissions.channels.get(channel).copied().or_else(|| {
        let all = guild.parse::<u64>().ok()?.checked_sub(1)?.to_string();
        permissions.channels.get(&all).copied()
    })
}

/// What a command's or app's permissions say of this account: its own
/// override, else any of its roles allowed, else any denied, else
/// @everyone's.
pub(super) fn member_rule(
    permissions: &Permissions,
    guild: &str,
    place: &Place<'_>,
) -> Option<bool> {
    if let Some(user) = permissions.user {
        return Some(user);
    }
    let mut roles = place
        .roles
        .iter()
        .filter_map(|role| permissions.roles.get(role).copied())
        .peekable();
    if roles.peek().is_some() {
        return Some(roles.any(|allowed| allowed));
    }
    permissions.roles.get(guild).copied()
}

/// Whose index: a server's, a DM's or group DM's, or this account's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    Guild(String),
    Channel(String),
    User,
}

impl Owner {
    /// The resource the index is under, as `GET /{this}/application-command-index`
    /// takes it.
    pub fn resource(&self) -> String {
        match self {
            Owner::Guild(guild) => format!("guilds/{guild}"),
            Owner::Channel(channel) => format!("channels/{channel}"),
            Owner::User => "users/@me".to_owned(),
        }
    }
}

/// Which kept indexes are out of date, as Discord's client counts them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stale {
    /// A new gateway session (READY): every one.
    All,
    /// GUILD_APPLICATION_COMMAND_INDEX_UPDATE: a server's, now at
    /// `version`, and the DMs with its apps' bots.
    Guild {
        guild: String,
        version: Option<String>,
    },
    /// USER_APPLICATION_UPDATE or USER_APPLICATION_REMOVE: this account's own.
    User,
}

/// The indexes fetched, until Discord's client would count them out of
/// date. Shared by the clones of [`crate::service::Discord`].
#[derive(Clone, Default)]
pub struct Kept(pub(super) Arc<std::sync::Mutex<Vec<Slot>>>);

/// An index kept, or being fetched, and what's known of it.
pub(super) struct Slot {
    pub(super) owner: Owner,
    /// For a DM's, the bot it's with.
    pub(super) bot: Option<String>,
    /// For a server's, its apps' bots, whose DMs' indexes go out of date
    /// with it.
    pub(super) bots: Vec<String>,
    /// The kept index's version.
    pub(super) version: String,
    pub(super) stale: bool,
    /// When it last couldn't be had.
    pub(super) failed: Option<Instant>,
    /// The index, locked while it's fetched, so one index is fetched once
    /// however many ask, while others' go on.
    pub(super) index: Arc<Mutex<Option<Arc<CommandIndex>>>>,
}

impl Kept {
    /// Keeps indexes, marking them out of date as the gateway says.
    pub fn watching(mut live: broadcast::Receiver<Live>) -> Self {
        let kept = Self::default();
        let watched = kept.clone();
        tokio::spawn(async move {
            loop {
                let stale = match live.recv().await {
                    Ok(Live::CommandIndexStale(stale)) => stale,
                    Ok(_) => continue,
                    // A change may have gone by unseen.
                    Err(broadcast::error::RecvError::Lagged(_)) => Stale::All,
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                watched.mark(&stale);
            }
        });
        kept
    }

    pub(super) fn slots(&self) -> std::sync::MutexGuard<'_, Vec<Slot>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Marks the indexes `stale` names out of date, for the next use to
    /// fetch again.
    pub fn mark(&self, stale: &Stale) {
        let mut slots = self.slots();
        let bots: Vec<String> = match stale {
            Stale::Guild { guild, version } => slots
                .iter_mut()
                .filter(|slot| matches!(&slot.owner, Owner::Guild(id) if id == guild))
                .filter(|slot| version.as_ref() != Some(&slot.version))
                .flat_map(|slot| {
                    slot.stale = true;
                    slot.bots.clone()
                })
                .collect(),
            _ => vec![],
        };
        for slot in slots.iter_mut() {
            let out = match stale {
                Stale::All => true,
                Stale::User => slot.owner == Owner::User,
                Stale::Guild { .. } => slot.bot.as_ref().is_some_and(|bot| bots.contains(bot)),
            };
            slot.stale |= out;
        }
    }

    /// `owner`'s index, kept or fetched with `fetch`, given its
    /// [`Owner::resource`], which gives None while Discord is still building
    /// it. `bot` is the bot a DM's is with. One out of date that can't be
    /// fetched again is still given.
    pub async fn get<F, Fetched>(
        &self,
        owner: Owner,
        bot: Option<&str>,
        mut fetch: F,
    ) -> anyhow::Result<Arc<CommandIndex>>
    where
        F: FnMut(String) -> Fetched,
        Fetched: std::future::Future<Output = anyhow::Result<Option<Value>>>,
    {
        let index = self.slot(&owner, bot);
        let mut index = index.lock().await;
        let (stale, failed) = self
            .slots()
            .iter()
            .find(|slot| slot.owner == owner)
            .map_or((false, None), |slot| (slot.stale, slot.failed));
        if let Some(kept) = index.as_ref()
            && !stale
        {
            return Ok(kept.clone());
        }
        if failed.is_some_and(|at| at.elapsed() < RETRY_AFTER) {
            return index.clone().ok_or_else(|| {
                anyhow!("Discord didn't list the commands. Try again in a moment.")
            });
        }
        let mut fetched = Ok(None);
        for tries in 0..BUILDING_TRIES {
            if tries > 0 {
                tokio::time::sleep(BUILDING_WAIT).await;
            }
            fetched = fetch(owner.resource()).await;
            if !matches!(fetched, Ok(None)) {
                break;
            }
        }
        let fetched = fetched.and_then(|value| {
            value.ok_or_else(|| anyhow!("Discord is still listing the commands. Try again soon."))
        });
        let mut slots = self.slots();
        let slot = slots.iter_mut().find(|slot| slot.owner == owner);
        match fetched {
            Ok(value) => {
                let fresh = Arc::new(CommandIndex::parse(&value, owner == Owner::User));
                if let Some(slot) = slot {
                    slot.version.clone_from(&fresh.version);
                    slot.bots = fresh
                        .applications
                        .iter()
                        .filter_map(|app| app.bot_id.clone())
                        .collect();
                    slot.stale = false;
                    slot.failed = None;
                }
                *index = Some(fresh.clone());
                Ok(fresh)
            }
            Err(error) => {
                if let Some(slot) = slot {
                    slot.failed = Some(Instant::now());
                }
                index.clone().ok_or(error)
            }
        }
    }

    /// The slot of `owner`'s index, made if there's none, and now the one
    /// used last.
    pub(super) fn slot(
        &self,
        owner: &Owner,
        bot: Option<&str>,
    ) -> Arc<Mutex<Option<Arc<CommandIndex>>>> {
        let mut slots = self.slots();
        let slot = match slots.iter().position(|slot| slot.owner == *owner) {
            Some(at) => slots.remove(at),
            None => {
                if slots.len() >= KEPT
                    && let Some(at) = slots.iter().position(|slot| slot.owner != Owner::User)
                {
                    slots.remove(at);
                }
                Slot {
                    owner: owner.clone(),
                    bot: bot.map(str::to_owned),
                    bots: vec![],
                    version: String::new(),
                    stale: false,
                    failed: None,
                    index: Arc::default(),
                }
            }
        };
        let index = slot.index.clone();
        slots.push(slot);
        index
    }
}
