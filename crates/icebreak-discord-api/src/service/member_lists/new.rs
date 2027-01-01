use super::*;

impl MemberLists {
    pub(in super::super) fn new(
        kept: Vec<Arc<MemberList>>,
        live: broadcast::Sender<Live>,
        names: Arc<RwLock<Names>>,
        own: Presence,
    ) -> Self {
        Self {
            live,
            names,
            viewing: HashSet::new(),
            asked: HashSet::new(),
            on_screen: None,
            listing: None,
            group: None,
            kept,
            shown: None,
            ranges: FIRST_RANGE.to_vec(),
            followed: HashSet::new(),
            subscribed: HashMap::new(),
            stale: Box::pin(tokio::time::sleep(LIST_FRESH)),
            dirty: false,
            published: Instant::now()
                .checked_sub(PUBLISH_GAP)
                .unwrap_or_else(Instant::now),
            flush_at: Box::pin(tokio::time::sleep(Duration::ZERO)),
            own,
        }
    }

    /// Whether a coalesced presence or member change is waiting to publish.
    #[cfg(test)]
    pub(in super::super) fn dirty(&self) -> bool {
        self.dirty
    }

    /// Whether either the coalesced flush timer or stale-list timer is armed.
    pub(in super::super) fn has_timer(&self) -> bool {
        self.dirty || self.unsent()
    }

    /// Waits for whichever armed member-list timer fires first.
    pub(in super::super) async fn next_timer(&mut self) -> ListTick {
        let dirty = self.dirty;
        let unsent = self.unsent();
        tokio::select! {
            () = self.flush_at.as_mut(), if dirty => ListTick::Flush,
            () = self.stale.as_mut(), if unsent => ListTick::Stale,
        }
    }

    /// Publishes any coalesced presence or member changes to the list on screen.
    pub(in super::super) fn flush(&mut self, tracker: &Tracker) {
        if self.dirty {
            self.publish(tracker);
        }
    }

    fn mark_dirty(&mut self) {
        if !self.dirty {
            self.dirty = true;
            self.flush_at
                .as_mut()
                .reset((self.published + PUBLISH_GAP).max(Instant::now()));
        }
    }

    /// Shows this account's row with the presence it just told Discord.
    pub(in super::super) fn own_presence(&mut self, tracker: &Tracker, presence: Presence) {
        if self.own != presence {
            self.own = presence;
            self.publish(tracker);
            self.publish_group(tracker);
        }
    }

    /// The channel whose member list is on screen, and how many people can
    /// read it, as [`Snapshot::listed`].
    pub(in super::super) fn listed(&self) -> Option<(String, u64)> {
        self.shown
            .as_ref()
            .and_then(|list| Some((list.channel().to_owned(), list.count()?)))
    }

    /// Picks up the list on screen in a new session, which has no
    /// subscriptions: those of servers on screen go again. The server whose
    /// channel is on screen is asked again when its voice channels' calls
    /// started; the others are as they're opened.
    pub(in super::super) async fn connect(
        &mut self,
        tracker: &Tracker,
        gateway: &mut Gateway,
    ) -> Result<()> {
        self.shown = self.listing.clone().map(|(guild, channel)| {
            let readers = tracker.readers(&guild, &channel);
            self.take(&guild, &channel, &readers)
        });
        self.subscribed.clear();
        for guild in &self.viewing {
            let mut channel = None;
            if let Some(list) = self.shown.as_ref().filter(|list| list.guild() == guild) {
                self.subscribed.insert(
                    guild.clone(),
                    (list.readers().to_owned(), self.ranges.clone()),
                );
                channel = Some((list.channel(), self.ranges.as_slice()));
            }
            gateway.subscribe(guild, channel).await?;
        }
        if let Some(guild) = self.on_screen.clone() {
            self.ask(gateway, &guild).await?;
        }
        self.stale.as_mut().reset(Instant::now() + LIST_FRESH);
        Ok(())
    }

    /// Drops what only a session had. The list on screen is kept with the
    /// others, so the next session, or the saved account while offline,
    /// shows it again at once.
    pub(in super::super) fn disconnected(&mut self) {
        if let Some(list) = self.shown.take() {
            self.keep(list);
        }
        self.subscribed.clear();
        self.followed.clear();
        self.asked.clear();
        self.dirty = false;
    }

    /// Subscribes to a server for a channel loaded ahead there, unless it
    /// is already: a large one sends its messages only to subscribers, and
    /// a page that missed some must never show as the latest.
    pub(in super::super) async fn follow(
        &mut self,
        gateway: &mut Gateway,
        guild: String,
    ) -> Result<()> {
        if self.viewing.contains(&guild) || self.followed.contains(&guild) {
            return Ok(());
        }
        gateway.subscribe(&guild, None).await?;
        self.followed.insert(guild);
        Ok(())
    }

    /// Asks when `guild`'s busy voice channels' calls started, once a
    /// session: Discord says when one starts or ends after that.
    pub(super) async fn ask(&mut self, gateway: &mut Gateway, guild: &str) -> Result<()> {
        if self.asked.insert(guild.to_owned()) {
            gateway.request_channel_info(guild).await?;
        }
        Ok(())
    }

    /// Asks again when the calls of a server asked this session, or on
    /// screen, started, as it comes back from an outage or is joined again,
    /// having lost its times when it went.
    pub(in super::super) async fn server_back(
        &mut self,
        gateway: &mut Gateway,
        guild: &str,
    ) -> Result<()> {
        if self.asked.contains(guild) || self.on_screen.as_deref() == Some(guild) {
            self.asked.remove(guild);
            self.ask(gateway, guild).await?;
        }
        Ok(())
    }

    /// Notes a channel on screen while Discord can't be told, and shows the
    /// member list kept for it. With [`PRIVATE`] as the server, notes the
    /// group DM on screen.
    pub(in super::super) fn view_offline(
        &mut self,
        snapshots: &watch::Sender<Arc<Snapshot>>,
        guild: String,
        channel: Option<String>,
    ) {
        if guild == PRIVATE {
            self.group = channel;
            self.on_screen = None;
            return;
        }
        self.on_screen = Some(guild.clone());
        if let Some(channel) = channel {
            self.show_kept(snapshots, &guild, &channel);
            self.listing = Some((guild.clone(), channel));
        }
        self.group = None;
        self.viewing.insert(guild);
    }

    /// Tells Discord a server's channel is on screen, and shows its member
    /// list, at once when one is kept for it. With [`PRIVATE`] as the
    /// server, shows the group DM's members. Returns whether the list on
    /// screen changed, and with it the count [`Self::listed`] gives.
    pub(in super::super) async fn view(
        &mut self,
        tracker: &Tracker,
        gateway: &mut Gateway,
        guild: String,
        channel: Option<String>,
    ) -> Result<bool> {
        if guild == PRIVATE {
            self.group = channel;
            self.on_screen = None;
            self.publish_group(tracker);
            return Ok(false);
        }
        self.on_screen = Some(guild.clone());
        self.group = None;
        let new = self.viewing.insert(guild.clone());
        // When its busy voice channels' calls started, which their rows show.
        self.ask(gateway, &guild).await?;
        let Some(channel) = channel else {
            if new {
                gateway.subscribe(&guild, None).await?;
            }
            return Ok(false);
        };
        self.listing = Some((guild.clone(), channel.clone()));
        let readers = tracker.readers(&guild, &channel);
        match self.shown.as_mut() {
            // Channels with the same readers share a list.
            Some(list) if list.guild() == guild && list.readers() == readers => {
                list.show_for(&channel);
            }
            _ => {
                let list = self.take(&guild, &channel, &readers);
                if let Some(previous) = self.shown.replace(list) {
                    self.keep(previous);
                }
                // Its first range, until its rows in view say otherwise.
                self.ranges = FIRST_RANGE.to_vec();
            }
        }
        // Shown at once from the cache, until Discord's sync.
        if self.shown.as_ref().is_some_and(MemberList::synced) {
            self.publish(tracker);
        }
        let sent = self.refresh(gateway).await;
        if new && !self.subscribed.contains_key(&guild) {
            gateway.subscribe(&guild, None).await?;
        }
        sent.map(|()| true)
    }

    /// Whether the list on screen is one Discord doesn't send, so it goes
    /// stale.
    pub(in super::super) fn unsent(&self) -> bool {
        self.shown.as_ref().is_some_and(|list| {
            self.subscribed
                .get(list.guild())
                .is_none_or(|(readers, _)| readers != list.readers())
        })
    }

    /// Asks Discord for the member list on screen, its ranges in view,
    /// unless Discord already sends them, or sent the list within
    /// [`LIST_FRESH`] and only its first range is in view; then it's asked
    /// for when it's due.
    pub(in super::super) async fn refresh(&mut self, gateway: &mut Gateway) -> Result<()> {
        let Some(list) = self.shown.as_mut() else {
            return Ok(());
        };
        let sent = self
            .subscribed
            .get(list.guild())
            .filter(|(readers, _)| readers == list.readers());
        if sent.is_some_and(|(_, ranges)| *ranges == self.ranges) {
            return Ok(());
        }
        if sent.is_none()
            && self.ranges == FIRST_RANGE
            && list.heard_within(LIST_FRESH)
            && let Some(at) = list.stale_at(LIST_FRESH)
        {
            self.stale.as_mut().reset(at.into());
            return Ok(());
        }
        self.subscribed.insert(
            list.guild().to_owned(),
            (list.readers().to_owned(), self.ranges.clone()),
        );
        gateway
            .subscribe(list.guild(), Some((list.channel(), &self.ranges)))
            .await
    }

    /// Notes the rows of the list on screen in view, `first` to `last`, and
    /// asks Discord for the ranges they need, as Discord's client does as
    /// its list scrolls.
    pub(in super::super) async fn rows_in_view(
        &mut self,
        gateway: &mut Gateway,
        target: (&str, &str),
        first: usize,
        last: usize,
    ) -> Result<()> {
        if self.wants(target, first, last) {
            self.refresh(gateway).await?;
        }
        Ok(())
    }

    /// Notes the rows of the list on screen in view, for the ranges asked
    /// for next; returns whether they changed. Rows of another list, one
    /// no longer on screen, are left out.
    pub(in super::super) fn wants(
        &mut self,
        target: (&str, &str),
        first: usize,
        last: usize,
    ) -> bool {
        let (guild, channel) = target;
        if self
            .listing
            .as_ref()
            .is_none_or(|(on, shown)| on != guild || shown != channel)
        {
            return false;
        }
        let ranges = member_list::ranges(first, last);
        if ranges == self.ranges {
            return false;
        }
        self.ranges = ranges;
        true
    }

    /// Takes in a member list update, for the list on screen or one kept;
    /// returns whether the count on screen changed.
    pub(in super::super) fn update(&mut self, tracker: &Tracker, data: &Value) -> bool {
        let mut names = self
            .names
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (mut changed, mut counted) = (false, false);
        if let Some(list) = self.shown.as_mut() {
            let count = list.count();
            changed = list.apply(data, &mut names, true);
            counted = list.count() != count;
        }
        // Or a list kept from before, which Discord still sends.
        if !changed {
            let guild = data["guild_id"].as_str();
            let readers = data["id"].as_str();
            for kept in &mut self.kept {
                if guild == Some(kept.guild())
                    && readers == Some(kept.readers())
                    && Arc::make_mut(kept).apply(data, &mut names, false)
                {
                    break;
                }
            }
        }
        drop(names);
        if changed {
            // A list Discord just sent is saved for the next start, unless the
            // sync only refreshed rows beyond the first range kept on disk.
            let sent = data["ops"].as_array().is_some_and(|ops| {
                ops.iter().any(|op| {
                    op["op"] == "SYNC"
                        && op["range"][0]
                            .as_u64()
                            .is_none_or(|start| start < member_list::ROWS as u64)
                })
            });
            if sent {
                cache::keep_lists(
                    self.kept
                        .iter()
                        .cloned()
                        .chain(self.shown.as_ref().map(|list| Arc::new(list.first_range())))
                        .collect(),
                );
            }
            self.publish(tracker);
        }
        counted
    }

    /// Takes in a presence for the list on screen.
    pub(in super::super) fn presence(&mut self, data: &Value) {
        if self.shown.as_mut().is_some_and(|list| list.presence(data)) {
            self.mark_dirty();
        }
    }

    /// Shows the list on screen again after a change to someone it lists
    /// that came without a list operation, as GUILD_MEMBER_UPDATE's roles,
    /// nickname or timeout may.
    pub(in super::super) fn member_changed(&mut self, data: &Value) {
        if let Some(guild) = data["guild_id"].as_str() {
            let user = data["user"]["id"]
                .as_str()
                .or_else(|| data["user_id"].as_str());
            self.members_changed(guild, user.into_iter());
        }
    }

    pub(in super::super) fn members_changed<'a>(
        &mut self,
        guild: &str,
        mut users: impl Iterator<Item = &'a str>,
    ) {
        if self
            .shown
            .as_ref()
            .is_some_and(|list| guild == list.guild() && users.any(|user| list.lists(user)))
        {
            self.mark_dirty();
        }
    }

    /// Shows the list on screen again after USER_UPDATE changed this
    /// account's display name or avatar, if it lists it.
    pub(in super::super) fn user_changed(&mut self, data: &Value) {
        let user = data["id"].as_str();
        if self
            .shown
            .as_ref()
            .is_some_and(|list| user.is_some_and(|user| list.lists(user)))
        {
            self.mark_dirty();
        }
    }

    /// Shows the group DM's members again after an event that may change
    /// them. Server events, such as presences in a server, don't.
    pub(in super::super) fn group_event(&self, tracker: &Tracker, event: &Dispatch) {
        if self.group.is_some()
            && event.data["guild_id"].is_null()
            && matches!(
                event.event,
                Event::ReadySupplemental
                    | Event::PresenceUpdate
                    | Event::UserUpdate
                    | Event::ChannelUpdate
                    | Event::ChannelRecipientAdd
                    | Event::ChannelRecipientRemove
            )
        {
            self.publish_group(tracker);
        }
    }

    /// The members of the group DM on screen.
    pub(in super::super) fn publish_group(&self, tracker: &Tracker) {
        let Some(channel) = &self.group else {
            return;
        };
        if let Some(mut members) = tracker.group_members(channel) {
            self.show_own(&mut members, &tracker.me);
            let _ = self.live.send(Live::Members {
                channel: channel.clone(),
                members,
                rows: None,
            });
        }
    }

    pub(super) fn publish(&mut self, tracker: &Tracker) {
        self.dirty = false;
        self.published = Instant::now();
        let Some(list) = &self.shown else {
            return;
        };
        let server = tracker
            .servers
            .iter()
            .find(|server| server.id == list.guild())
            .map(Arc::as_ref);
        let names = self
            .names
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let (mut members, rows) = list.listing(server, &names);
        self.show_own(&mut members, &tracker.me);
        let _ = self.live.send(Live::Members {
            channel: list.channel().to_owned(),
            members,
            rows,
        });
    }

    /// Gives this account's row its own presence, as Discord's apps do.
    pub(super) fn show_own(&self, members: &mut [ListedMember], me: &str) {
        if let Some(member) = members.iter_mut().find(|member| member.user_id == me) {
            member.presence = self.own;
        }
    }

    /// Shows the member list kept for a channel while Discord can't send it,
    /// as when starting from the saved account.
    pub(super) fn show_kept(
        &self,
        snapshots: &watch::Sender<Arc<Snapshot>>,
        guild: &str,
        channel: &str,
    ) {
        let snapshot = snapshots.borrow().clone();
        let Some(server) = snapshot.servers.iter().find(|server| server.id == guild) else {
            return;
        };
        let readers = server.readers(channel);
        let Some(list) = self
            .kept
            .iter()
            .find(|list| list.guild() == guild && list.readers() == readers && list.synced())
        else {
            return;
        };
        let (mut members, rows) = {
            let names = self
                .names
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            list.listing(Some(server), &names)
        };
        if let Some(me) = &snapshot.user_id {
            self.show_own(&mut members, me);
        }
        let _ = self.live.send(Live::Members {
            channel: channel.to_owned(),
            members,
            rows,
        });
        if let Some(count) = list.count() {
            snapshots.send_modify(|snapshot| {
                Arc::make_mut(snapshot).listed = Some((channel.to_owned(), count));
            });
        }
    }

    /// Keeps a member list Discord sent, for when a channel with the same
    /// readers is shown again: its first range, which shows at the top.
    pub(super) fn keep(&mut self, list: MemberList) {
        if !list.synced() {
            return;
        }
        let list = Arc::new(list.first_range());
        self.kept
            .retain(|kept| kept.guild() != list.guild() || kept.readers() != list.readers());
        self.kept.push(list);
        if self.kept.len() > LISTS {
            self.kept.remove(0);
        }
        cache::keep_lists(self.kept.clone());
    }
}

impl MemberLists {
    /// The member list kept for channels with these readers, shown for
    /// `channel`, or an empty one.
    pub(super) fn take(&mut self, guild: &str, channel: &str, readers: &str) -> MemberList {
        match self
            .kept
            .iter()
            .position(|list| list.guild() == guild && list.readers() == readers)
        {
            Some(index) => {
                let mut list = Arc::unwrap_or_clone(self.kept.remove(index));
                list.show_for(channel);
                list
            }
            None => MemberList::new(guild.to_owned(), channel.to_owned(), readers.to_owned()),
        }
    }
}
