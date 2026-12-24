use super::*;

/// Applies background work that finished.
pub fn finished(
    finished: Done,
    discord: Option<&Discord>,
    channels: &mut Channels,
    done: &UnboundedSender<Done>,
    events: &UnboundedSender<Event>,
) {
    let room = match &finished {
        Done::History { room, .. }
        | Done::Ahead { room, .. }
        | Done::Original { room, .. }
        | Done::UploadProgress { room, .. }
        | Done::Sent { room, .. }
        | Done::Edited { room, .. }
        | Done::Deleted { room, .. }
        | Done::Pinned { room, .. }
        | Done::EmbedsSuppressed { room, .. }
        | Done::Picture { room, .. }
        | Done::Image { room, .. }
        | Done::Saved { room, .. }
        | Done::Copied { room, .. }
        | Done::Failed { room, .. } => room.clone(),
        // The application keeps a list that came; otherwise this says why there's none.
        Done::MembersLate { room } => {
            if channels.is_open(room) {
                let _ = events.send(Event::People(PeopleEvent::Members {
                    room: room.clone(),
                    members: Err("Discord didn't send this channel's member list."),
                }));
            }
            return;
        }
    };
    // The channel on screen it's for: the open one or the thread beside it.
    let shown = channels.is_open(&room).then(|| room.clone());
    // Closed channels kept lately take what finished too.
    let channel = channels.get_mut(&room);
    let mut changed = false;
    let mut history_loaded = None;
    match (finished, channel) {
        (Done::Edited { item, result, .. }, channel) => {
            let result = match result {
                Ok(message) => {
                    if let Some(channel) = channel {
                        channel.edited(message);
                        changed = true;
                    }
                    Ok(())
                }
                Err(error) => Err(error),
            };
            let _ = events.send(Event::Room(RoomEvent::EditResult { room, item, result }));
        }
        (Done::Saved { name, result, .. }, _) => {
            let _ = events.send(Event::Media(MediaEvent::Saved { room, name, result }));
        }
        (Done::Copied { picture, .. }, _) => {
            let _ = events.send(Event::Media(MediaEvent::Copied(picture)));
        }
        (
            Done::Image {
                request,
                item,
                index,
                picture,
                ..
            },
            _,
        ) => {
            let _ = events.send(Event::Media(MediaEvent::Image {
                request,
                room,
                item,
                index,
                picture,
            }));
        }
        (
            Done::History {
                load,
                generation,
                result,
                ..
            },
            mut channel,
        ) => {
            if load == Load::Latest {
                let Some(current) = channel.as_deref_mut() else {
                    return;
                };
                if current.latest_request != Some(generation) {
                    return;
                }
                current.latest_request = None;
                if shown.is_none() && result.is_err() {
                    return;
                }
            }
            let mut direction = match load {
                Load::Latest => Direction::Latest,
                Load::Earlier => Direction::Earlier,
                Load::Later => Direction::Later,
                Load::Around(_) => Direction::Around,
            };
            let history = match (result, channel) {
                // Asked for before what shows was replaced; it's dropped.
                (_, Some(channel)) if load != Load::Latest && generation != channel.generation => {
                    None
                }
                (Ok(page), Some(channel)) => {
                    let detached = channel.detached();
                    channel.loaded(load, page);
                    changed = true;
                    // The latest page reached the window, which shows with
                    // the newest messages now, as when a later page does.
                    if detached && !channel.detached() && load == Load::Latest {
                        direction = Direction::Later;
                    }
                    Some(channel.history())
                }
                (Ok(_), None) => Some(History::Failed),
                (Err(error), channel) => {
                    if let Some(channel) = channel {
                        match load {
                            Load::Latest => {}
                            Load::Earlier => channel.loading_earlier = false,
                            Load::Later => channel.loading_later = false,
                            // What showed shows on.
                            Load::Around(_) => {
                                channel.focusing = false;
                                changed = true;
                            }
                        }
                    }
                    let _ = events.send(Event::Room(RoomEvent::RoomError {
                        room: room.clone(),
                        message: error,
                    }));
                    Some(History::Failed)
                }
            };
            if shown.is_none() {
                return;
            }
            history_loaded = history.map(|history| (room, direction, history));
        }
        (_, None) => {}
        (Done::Ahead { order, result, .. }, Some(channel)) => {
            channel.ahead_came(done, order, result);
            return;
        }
        (Done::UploadProgress { nonce, percent, .. }, Some(channel)) => {
            if let Some(pending) = channel.pending.iter_mut().find(|pending| {
                pending.nonce == nonce && !pending.failed && pending.upload_percent < percent
            }) {
                pending.upload_percent = percent;
                changed = true;
            }
        }
        (Done::Sent { nonce, result, .. }, Some(channel)) => {
            if let Some(error) = channel.sent(&nonce, result) {
                let _ = events.send(Event::Room(RoomEvent::RoomError {
                    room,
                    message: error,
                }));
            }
            changed = true;
        }
        (Done::Deleted { id, result, .. }, Some(channel)) => match result {
            Ok(()) => {
                channel.deleted(&id);
                changed = true;
            }
            Err(error) => {
                let _ = events.send(Event::Room(RoomEvent::RoomError {
                    room,
                    message: error,
                }));
            }
        },
        (
            Done::Pinned {
                id, pinned, result, ..
            },
            Some(channel),
        ) => match result {
            Ok(()) => {
                channel.pinned(&id, pinned);
                changed = true;
            }
            Err(error) => {
                let _ = events.send(Event::Room(RoomEvent::RoomError {
                    room,
                    message: error,
                }));
            }
        },
        (Done::EmbedsSuppressed { result, .. }, Some(channel)) => match result {
            Ok(message) => {
                channel.edited(message);
                changed = true;
            }
            Err(error) => {
                let _ = events.send(Event::Room(RoomEvent::RoomError {
                    room,
                    message: error,
                }));
            }
        },
        (Done::Original { id, result, .. }, Some(channel)) => {
            channel.original(&id, result);
            changed = true;
        }
        (Done::Picture { url, picture, .. }, Some(channel)) => {
            changed = channel.apply_picture(url, picture);
        }
        (Done::Failed { message, .. }, Some(_)) => {
            let _ = events.send(Event::Room(RoomEvent::RoomError { room, message }));
        }
        // Handled above.
        (Done::MembersLate { .. }, Some(_)) => {}
    }
    // A page is said to have come once it's published, so the timeline has
    // it, but a window before it: until then the timeline stays as it was.
    let say = |(room, direction, history)| {
        let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
            room,
            direction,
            history,
        }));
    };
    let (window, page) = match history_loaded {
        Some(loaded @ (_, Direction::Around, _)) => (Some(loaded), None),
        loaded => (None, loaded),
    };
    window.map(say);
    if changed
        && let Some(shown) = shown
        && let (Some(discord), Some(channel)) = (discord, channels.shown_mut(&shown))
    {
        publish(channel, discord, done, events);
    }
    page.map(say);
}
