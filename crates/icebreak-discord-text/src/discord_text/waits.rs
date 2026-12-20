use super::*;

pub(super) async fn wait_for_typing_expiry(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
        None => std::future::pending().await,
    }
}

/// What the playing video next does, or never without one.
pub(super) async fn next_video(
    video: &mut Option<icebreak_media::playback::Playback>,
) -> icebreak_media::playback::Wake {
    match video {
        Some(playback) => playback.wait().await,
        None => std::future::pending().await,
    }
}

/// What the voice message playing next tells, or never without one.
pub(super) async fn next_voice_message(
    player: &mut Option<icebreak_discord_voice::voice_message::Player>,
) -> Option<icebreak_discord_voice::voice_message::Report> {
    match player {
        Some(player) => player.wait().await,
        None => std::future::pending().await,
    }
}

/// The next song the session shares, or never after it is gone.
pub(super) async fn next_song(
    music: &mut Option<watch::Receiver<Option<Arc<serde_json::Value>>>>,
) -> Option<Option<Arc<serde_json::Value>>> {
    let Some(receiver) = music else {
        return std::future::pending().await;
    };
    if receiver.changed().await.is_err() {
        *music = None;
        return None;
    }
    Some(receiver.borrow_and_update().clone())
}

/// The next snapshot, or never after the connection is gone.
pub(super) async fn changed(
    states: &mut Option<watch::Receiver<Arc<Snapshot>>>,
) -> Option<Arc<Snapshot>> {
    let Some(receiver) = states else {
        return std::future::pending().await;
    };
    if receiver.changed().await.is_err() {
        *states = None;
        return None;
    }
    Some(receiver.borrow_and_update().clone())
}

/// The next message event, or never after the connection is gone.
pub(super) async fn next_live(
    live: &mut Option<broadcast::Receiver<Live>>,
) -> Option<Result<Live, RecvError>> {
    let Some(receiver) = live else {
        return std::future::pending().await;
    };
    match receiver.recv().await {
        Err(RecvError::Closed) => {
            *live = None;
            None
        }
        event => Some(event),
    }
}
