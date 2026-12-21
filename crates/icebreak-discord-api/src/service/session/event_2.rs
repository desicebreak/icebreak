use super::*;

impl Session<'_> {
    /// Takes in a dispatched event; an error ends the session.
    pub(super) async fn event(&mut self, mut dispatch: Dispatch) -> Result<()> {
        self.place_ephemeral(&mut dispatch);
        let (event, data) = (&dispatch.event, &dispatch.data);
        // A server update that no join or stream waits for moves one
        // under way.
        let awaited = match event {
            Event::VoiceServerUpdate => self.join.awaits(data),
            Event::StreamServerUpdate => self.streams.awaits(data),
            _ => true,
        };
        self.join.apply(&self.tracker, &dispatch);
        // Whether the tracker already took this event in, and changed.
        let mut applied = None;
        match event {
            Event::UserNoteUpdate => {
                if let Some(user) = data["id"].as_str() {
                    super::super::keep_note(
                        &self.shared.notes,
                        user,
                        data["note"].as_str().unwrap_or_default(),
                    );
                }
            }
            Event::ContentInventoryInboxStale => {
                let _ = self.shared.live.send(Live::ActivityFeedStale {
                    refresh_after_ms: data["refresh_after_ms"].as_u64(),
                });
            }
            Event::PresenceUpdate => self.shared.lists.presence(&self.tracker, data),
            Event::GuildMemberListUpdate => {
                if self.shared.lists.update(&self.tracker, data) {
                    self.publisher.changed();
                }
            }
            Event::GuildMembersChunk | Event::RateLimited => {
                applied = self.searches.answer(&mut self.tracker, &dispatch);
            }
            _ => {}
        }
        // Parsed once, for the timeline and for a notification.
        let message = matches!(event, Event::MessageCreate | Event::MessageUpdate)
            .then(|| message::parse(data))
            .flatten();
        let (me, session) = (&self.tracker.me, self.tracker.session.as_deref());
        for live in live_events(
            me,
            session,
            &self.shared.names,
            event,
            data,
            message.as_ref(),
        ) {
            let _ = self.shared.live.send(live);
        }
        // A message request shows its latest message.
        let previewed = match (event, &message) {
            (Event::MessageCreate | Event::MessageUpdate, Some(message)) => {
                self.tracker.preview(message)
            }
            (Event::MessageDelete, _) => self.tracker.unpreview(
                data["channel_id"].as_str().unwrap_or_default(),
                data["id"].as_str().unwrap_or_default(),
            ),
            _ => false,
        };
        if previewed {
            self.publisher.changed();
        }
        if *event == Event::MessageCreate
            && self.tracker.notifies(data)
            && let Some(message) = message
        {
            let guild = data["guild_id"].as_str().map(str::to_owned);
            let _ = self.shared.live.send(Live::Notify { guild, message });
        }
        if applied.unwrap_or_else(|| self.tracker.apply(event, data)) {
            self.publisher.changed();
            self.ask_previews();
        }
        // A server on screen, back from an outage or joined again, says
        // afresh when its busy voice channels' calls started.
        if *event == Event::GuildCreate
            && data["unavailable"].as_bool() != Some(true)
            && let Some(guild) = data["id"].as_str()
        {
            self.shared
                .lists
                .server_back(&mut self.gateway, guild)
                .await?;
        }
        // Names took the change in, so what shows the member follows; and
        // this account's messages its new display name and avatar.
        if matches!(event, Event::GuildMemberUpdate | Event::GuildMemberRemove) {
            self.shared.lists.member_changed(&self.tracker, data);
            let _ = self.shared.live.send(Live::Names);
        }
        if *event == Event::UserUpdate {
            self.shared.lists.user_changed(&self.tracker, data);
            let _ = self.shared.live.send(Live::Names);
        }
        if !awaited && let Some(moved) = self.tracker.moved(event, data) {
            let _ = self.shared.live.send(moved);
        }
        if *event == Event::UserGuildSettingsUpdate {
            self.mutes_changed();
        }
        if *event == Event::UserSettingsProtoUpdate {
            self.custom_status_changed();
            self.show_presence().await?;
        }
        if *event == Event::UserConnectionsUpdate {
            self.ask_connections();
        }
        self.shared.lists.group_event(&self.tracker, &dispatch);
        if self.streams.waiting() {
            if event.is_stream() {
                self.streams.apply(&self.tracker, &dispatch);
            } else if *event == Event::VoiceStateUpdate {
                // This account's voice session may be what a stream waited for.
                self.streams.voice_changed(&self.tracker);
            }
        }
        Ok(())
    }

    /// Sends the gateway this session's presence when it changed, and
    /// waits for the next time being away changes it.
    /// Asks Discord for the latest message of each message request that
    /// shows none, 25 at a time, as its requests list does.
    pub(super) fn ask_previews(&mut self) {
        let wanted = self.tracker.previews_wanted();
        if wanted.is_empty() {
            return;
        }
        let (api, found) = (self.shared.api.clone(), self.previews.0.clone());
        tokio::spawn(async move {
            for channels in wanted.chunks(25) {
                match api.request_previews(channels).await {
                    Ok(answer) => {
                        let _ = found.send(answer);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "could not load message requests' messages");
                    }
                }
            }
        });
    }

    pub(super) async fn show_presence(&mut self) -> Result<()> {
        let (away, next) = Away::after(
            self.shared.inactive.map(|(since, ..)| since),
            self.tracker.afk_timeout,
            self.shared
                .inactive
                .is_some_and(|(_, show_idle, _)| show_idle),
            self.shared
                .inactive
                .and_then(|(.., idle_after_ms)| idle_after_ms),
            now_ms(),
        );
        self.away_change = next;
        self.away_changes
            .as_mut()
            .reset(Instant::now() + until(next));
        let mut presence = self.tracker.own_presence(away);
        let activity = self.shared.activity.borrow_and_update().clone();
        let activity = activity.filter(|_| self.tracker.show_game);
        self.show_playing(activity.as_deref());
        // An invisible account shares no music, as in Discord's client.
        let music = self.shared.music.borrow_and_update().clone();
        let music = music.filter(|_| self.tracker.status != "invisible");
        crate::own_activity::merge(&mut presence, activity.as_deref(), music.as_deref());
        // A plugin's activity goes last, and not while invisible.
        add_plugin_activity(
            &mut presence,
            self.shared
                .plugin_activity
                .as_deref()
                .filter(|_| self.tracker.status != "invisible"),
        );
        crate::presence_filter::apply(self.shared.presence_filter.as_ref(), &mut presence).await;
        if self.tracker.shows_here(&presence["activities"]) {
            self.publisher.changed();
        }
        if presence != self.shared.presence {
            self.gateway.update_presence(presence.clone()).await?;
            self.shared
                .lists
                .own_presence(&self.tracker, Presence::parse(&presence));
            self.shared.presence = presence;
        }
        Ok(())
    }

    /// Runs or stops what finds the game as the settings say, and shows the
    /// game played.
    pub(super) fn show_playing(&mut self, activity: Option<&Value>) {
        let shown = self.tracker.show_game;
        self.shared.show_game.send_if_modified(|old| {
            let changed = *old != shown;
            *old = shown;
            changed
        });
        let playing = activity.and_then(crate::own_activity::Playing::of);
        if self.tracker.playing.as_deref() != playing.as_ref() {
            self.tracker.playing = playing.map(Arc::new);
            self.publisher.changed();
        }
    }

    /// Asks Discord for the account's linked services, which changed. Until
    /// it answers, or if it can't, the links known stay.
    pub(super) fn ask_connections(&self) {
        let (api, spotify) = (self.shared.api.clone(), self.shared.spotify.clone());
        let me = self.tracker.me.clone();
        tokio::spawn(async move {
            match api.connections().await {
                Ok(connections) => {
                    spotify.send_if_modified(|accounts| accounts.keep(&me, &connections));
                }
                Err(error) => tracing::warn!(%error, "could not load the account's connections"),
            }
        });
    }

    /// Waits for the custom status as it is now to end by itself.
    pub(super) fn custom_status_changed(&mut self) {
        self.status_ends
            .as_mut()
            .reset(Instant::now() + status_left(&self.tracker));
    }
}

/// A stopped activity bridge must not spin the session loop.
pub(super) async fn activity_changed(activity: &mut watch::Receiver<Option<Arc<Value>>>) {
    if activity.changed().await.is_ok() {
        return;
    }
    std::future::pending::<()>().await;
}

impl Session<'_> {
    /// Waits for the soonest mute in force now to end. The wait is set
    /// again even for the same end, since one that elapsed would otherwise
    /// end at once each time it's polled.
    pub(super) fn mutes_changed(&mut self) {
        self.mute_end = self.tracker.unreads.next_mute_end();
        self.mutes_end
            .as_mut()
            .reset(Instant::now() + until(self.mute_end));
    }
}

impl Session<'_> {
    /// Waits for the next thread to go quiet or timeout to end, once a
    /// snapshot is out. The wait is set only when its end moves.
    pub(super) fn quiets_changed(&mut self) {
        let quiet = self.tracker.next_quiet(now_ms());
        if quiet != self.quiet {
            self.quiet = quiet;
            self.quiets.as_mut().reset(Instant::now() + until(quiet));
        }
    }
}

/// How long until `at`, in Unix milliseconds; long when there's no `at`.
pub(super) fn until(at: Option<u64>) -> Duration {
    at.map_or(Duration::from_secs(86_400 * 365), |at| {
        Duration::from_millis(at.saturating_sub(now_ms()))
    })
}

/// How long until the custom status ends by itself; long when it doesn't.
pub(super) fn status_left(tracker: &Tracker) -> Duration {
    tracker
        .custom_status
        .as_ref()
        .and_then(|custom| custom.expires_at_ms)
        .map_or(Duration::from_secs(86_400 * 365), |at| {
            Duration::from_millis(at.saturating_sub(now_ms()))
        })
}
