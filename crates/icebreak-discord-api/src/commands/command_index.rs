use super::*;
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
