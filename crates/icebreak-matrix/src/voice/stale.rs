//! Memberships a crash left behind, removed before joining again.
use super::*;

/// Leave memberships this device published but never removed, for example
/// before a crash. Peers otherwise list them for up to the five-minute sticky
/// lifetime, because the delayed leave does not replace a sticky membership.
pub(super) async fn leave_stale_memberships(client: &Client, room: &Room) -> usize {
    let (Some(user), Some(device)) = (client.user_id(), client.device_id()) else {
        return 0;
    };
    let stale: Vec<String> = room
        .sticky_events()
        .live()
        .into_iter()
        .filter(|entry| {
            let event_type = entry.key.event_type.to_string();
            (event_type == "m.rtc.member" || event_type == "org.matrix.msc4143.rtc.member")
                && entry
                    .raw()
                    .get_field::<String>("sender")
                    .ok()
                    .flatten()
                    .as_deref()
                    == Some(user.as_str())
                && entry
                    .encryption_info()
                    .and_then(|info| info.sender_device.as_deref())
                    == Some(device)
        })
        .filter_map(|entry| {
            let content = entry
                .raw()
                .get_field::<serde_json::Value>("content")
                .ok()
                .flatten()?;
            (content["slot_id"] == SLOT && content["member"]["membership"] == "join")
                .then(|| content["member"]["id"].as_str().map(str::to_owned))
                .flatten()
        })
        .collect();
    let mut left = 0;
    for member in stale {
        let membership = matrix_rtc_core::OwnMembershipMachine::new(
            std::sync::Arc::new(matrix_rtc_livekit::SdkCommandSender::new(client.clone())),
            room.room_id().to_string(),
            SLOT.into(),
            member,
            "m.call".into(),
            matrix_rtc_core::MembershipTimings {
                sticky_duration_ms: STICKY_DURATION_MS,
                ..Default::default()
            },
        );
        if matches!(
            tokio::time::timeout(Duration::from_secs(10), membership.leave(None)).await,
            Ok(Ok(()))
        ) {
            left += 1;
        }
    }
    if left > 0 {
        tracing::info!(left, "removed this device's stale voice memberships");
    }
    left
}
