//! The account's life: connecting, starting sync, waiting for the SDK, the
//! room list and the open room's updates, and stopping.

use super::*;

impl Matrix {
    pub async fn connect(session: Session, events: &UnboundedSender<Event>) -> Self {
        let client = session.client.clone();
        let trusted = session.device_is_trusted().await.unwrap_or(false);
        // Signed in: the app leaves the sign-in screen before the rooms are
        // listed, which the next view brings.
        let user = client
            .user_id()
            .map(ToString::to_string)
            .unwrap_or_default();
        let mut view = AccountView::new(Network::Matrix);
        view.status = Connection::Online;
        view.user = Some(user.clone());
        view.signed_in = Some(SignedIn {
            user,
            trusted,
            storage: session.storage_notice(),
        });
        let view = Arc::new(view);
        let _ = events.send(Event::Account(
            Network::Matrix,
            AccountEvent::View(view.clone()),
        ));
        // Messages queued before Icebreak closed are sent again from the encrypted store.
        client.send_queue().set_enabled(true).await;
        client
            .send_queue()
            .respawn_tasks_for_rooms_with_unsent_requests()
            .await;
        let queue_errors = client.send_queue().subscribe_errors();
        let (rooms_changed, rooms_changes) = tokio::sync::mpsc::unbounded_channel();
        let rooms_client = client.clone();
        let rooms_task = tokio::spawn(async move {
            let (_, rooms) = rooms_client.rooms_stream();
            tokio::pin!(rooms);
            while rooms.next().await.is_some() && rooms_changed.send(()).is_ok() {}
        });
        // A missed update still changed something, so it refreshes too.
        let room_info = futures_util::stream::unfold(
            client.room_info_notable_update_receiver(),
            |mut receiver| async move {
                match receiver.recv().await {
                    Err(broadcast::error::RecvError::Closed) => None,
                    _ => Some(((), receiver)),
                }
            },
        );
        let (space_changed, space_changes) = tokio::sync::mpsc::unbounded_channel();
        let space_handler =
            client.add_event_handler(move |_: SyncStateEvent<SpaceChildEventContent>| {
                let changed = space_changed.clone();
                async move {
                    let _ = changed.send(());
                }
            });
        let (member_changed, member_changes) = tokio::sync::mpsc::unbounded_channel();
        let member_handler = client.add_event_handler(
            move |_: SyncStateEvent<RoomMemberEventContent>, room: Room| {
                let changed = member_changed.clone();
                async move {
                    let _ = changed.send(room.room_id().to_string());
                }
            },
        );
        // New messages the account's push rules say should notify. The first sync also
        // brings messages from before Icebreak started, which don't.
        let started = matrix_sdk::ruma::MilliSecondsSinceUnixEpoch::now();
        let notify = events.clone();
        client
            .register_notification_handler(move |notification, room: Room, client: Client| {
                let events = notify.clone();
                async move {
                    if let Some(notification) =
                        notification_of(notification, &room, &client, started).await
                    {
                        let _ = events.send(Event::Notify(notification));
                    }
                }
            })
            .await;
        let (media_sender, media) = tokio::sync::mpsc::unbounded_channel();
        let mut powers = Powers::watch(&client);
        let index = room_index(&client, &mut powers).await;
        let view = rooms_view(&view, index, events);
        Self {
            session,
            client,
            trusted,
            queue_errors,
            queue_retry: None,
            rooms_refresh_at: None,
            rooms_changes,
            _rooms_task: AbortOnDrop(rooms_task.abort_handle()),
            room_info: Box::pin(room_info),
            space_changes,
            member_changes,
            space_handler,
            member_handler,
            media_sender,
            media,
            sync: None,
            sync_states: Box::pin(futures_util::stream::pending()),
            open: None,
            updates: Box::pin(futures_util::stream::pending()),
            online: false,
            restart_sync: true,
            stale_voice_checked: false,
            powers,
            view,
        }
    }

    /// Starts sync, or restarts it after recovery or a retry.
    pub async fn restart_sync(&mut self, events: &UnboundedSender<Event>) {
        if !std::mem::take(&mut self.restart_sync) {
            return;
        }
        if let Some(previous) = self.sync.take() {
            previous.stop().await;
        }
        match self.session.start_sync().await {
            Ok(service) => {
                self.sync_states = Box::pin(service.states());
                self.sync = Some(service);
            }
            Err(_) => {
                let _ = events.send(Event::Account(Network::Matrix, AccountEvent::Sync(false)));
            }
        }
    }

    /// The device moved to another network: sync goes over it at once, not
    /// once the request waiting on the old one times out.
    pub async fn network_changed(&mut self) {
        match &self.sync {
            Some(sync) => sync.reconnect().await,
            None => self.restart_sync = true,
        }
    }

    /// Waits for the SDK. Cancel safe: the chat actor handles what it returns.
    pub async fn wait(&mut self) -> Wake {
        loop {
            let retry_at = self.queue_retry;
            let rooms_at = self.rooms_refresh_at;
            tokio::select! {
                Some(_) = self.rooms_changes.recv() => {
                    self.rooms_refresh_at
                        .get_or_insert_with(|| Instant::now() + ROOMS_DEBOUNCE);
                }
                Some(_) = self.room_info.next() => {
                    self.rooms_refresh_at
                        .get_or_insert_with(|| Instant::now() + ROOMS_DEBOUNCE);
                }
                Some(_) = self.space_changes.recv() => {
                    self.rooms_refresh_at
                        .get_or_insert_with(|| Instant::now() + ROOMS_DEBOUNCE);
                }
                _ = tokio::time::sleep_until(rooms_at.unwrap_or_else(Instant::now)), if rooms_at.is_some() => {
                    self.rooms_refresh_at = None;
                    return Wake::Rooms;
                }
                Some(room) = self.member_changes.recv() => return Wake::Members(room),
                Some(_) = self.updates.next() => return Wake::Timeline,
                Some((room, key, picture)) = self.media.recv() => return Wake::Picture(room, key, picture),
                error = self.queue_errors.recv() => return Wake::QueueError(error),
                _ = tokio::time::sleep_until(retry_at.unwrap_or_else(Instant::now)), if retry_at.is_some() => return Wake::RetryQueue,
                Some(state) = self.sync_states.next() => return Wake::Sync(state),
                Some(room) = self.powers.changed() => return Wake::Powers(room),
                else => std::future::pending().await,
            }
        }
    }

    pub async fn handle(&mut self, wake: Wake, calls: &CallOffer, events: &UnboundedSender<Event>) {
        let client = &self.client;
        match wake {
            Wake::Rooms => {
                self.rooms_refresh_at = None;
                while self.rooms_changes.try_recv().is_ok() {}
                while self.space_changes.try_recv().is_ok() {}
                let index = room_index(client, &mut self.powers).await;
                self.view = rooms_view(&self.view, index, events);
            }
            Wake::Powers(room) => {
                self.powers.forget(&room);
                self.rooms_refresh_at
                    .get_or_insert_with(|| Instant::now() + ROOMS_DEBOUNCE);
            }
            Wake::Members(room) => {
                if let Some(active) = &mut self.open
                    && active.id() == room
                {
                    load_members(active, events);
                }
            }
            Wake::Timeline => {
                if let Some(active) = &mut self.open {
                    publish_timeline(active, client, &self.media_sender, events, false).await;
                }
            }
            Wake::Picture(room, key, picture) => {
                if let Some(active) = &mut self.open
                    && active.id() == room
                    && active.requested.contains(&key)
                {
                    active.pictures.insert(key, picture);
                    publish_timeline(active, client, &self.media_sender, events, false).await;
                }
            }
            Wake::QueueError(error) => match error {
                Ok(error) if error.is_recoverable => {
                    tracing::info!(room = %error.room_id, "send queue paused after a recoverable error");
                    self.queue_retry
                        .get_or_insert_with(|| Instant::now() + QUEUE_RETRY);
                }
                Ok(error) => {
                    tracing::warn!(room = %error.room_id, "the server refused a queued message");
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    self.queue_retry
                        .get_or_insert_with(|| Instant::now() + QUEUE_RETRY);
                }
                Err(broadcast::error::RecvError::Closed) => {
                    self.queue_errors = client.send_queue().subscribe_errors();
                }
            },
            Wake::RetryQueue => {
                self.queue_retry = None;
                if self.online {
                    client.send_queue().set_enabled(true).await;
                } else {
                    self.queue_retry = Some(Instant::now() + QUEUE_RETRY);
                }
            }
            Wake::Sync(state) => {
                self.online = matches!(state, State::Running);
                let _ = events.send(Event::Account(
                    Network::Matrix,
                    AccountEvent::Sync(self.online),
                ));
                if self.online {
                    // Sync is back, so messages paused by a connection problem can go out.
                    client.send_queue().set_enabled(true).await;
                }
                if self.online && !self.stale_voice_checked {
                    // Synced sticky memberships now show whether Icebreak was
                    // killed during a call; remove what this device left.
                    self.stale_voice_checked = true;
                    calls.voice().command(voice::Command::LeaveStale);
                }
                if self.online {
                    if let Some(user) = client.user_id() {
                        let _ = client.encryption().request_user_identity(user).await;
                    }
                    let refreshed = self.session.device_is_trusted().await.unwrap_or(false);
                    if refreshed != self.trusted {
                        if !refreshed {
                            calls.leave();
                        }
                        self.trusted = refreshed;
                        let _ = events.send(Event::Account(
                            Network::Matrix,
                            AccountEvent::Trust {
                                trusted: refreshed,
                                error: None,
                            },
                        ));
                    }
                }
            }
        }
    }

    pub async fn stop(mut self) {
        if let Some(service) = self.sync.take() {
            service.stop().await;
        }
        self.client.remove_event_handler(self.space_handler);
        self.client.remove_event_handler(self.member_handler);
        self.powers.stop(&self.client);
    }
}

/// The account's view with the rooms and spaces `index` lists, sharing
/// those that stayed the same with `before`; sent when they changed.
fn rooms_view(
    before: &Arc<AccountView>,
    index: RoomIndex,
    events: &UnboundedSender<Event>,
) -> Arc<AccountView> {
    let rooms = share_slice(&before.rooms, index.rooms);
    let servers = share_slice(&before.servers, index.servers);
    if Arc::ptr_eq(&rooms, &before.rooms) && Arc::ptr_eq(&servers, &before.servers) {
        return before.clone();
    }
    let view = Arc::new(AccountView {
        rooms,
        servers,
        changes: ViewChanges::default(),
        ..AccountView::clone(before)
    });
    let _ = events.send(Event::Account(
        Network::Matrix,
        AccountEvent::View(view.clone()),
    ));
    view
}
