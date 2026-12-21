//! Whether someone in a call can get this account's media key, and how long
//! keys get to arrive: both engines warn by these.
use super::*;

/// How often device trust is checked again while connected.
pub(super) const KEY_CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// Media keys normally arrive within a few seconds of someone joining.
pub(super) const KEY_GRACE: Duration = Duration::from_secs(10);

/// Icebreak's media-key policy shares keys only with cross-signed devices, and the
/// SDK reports withheld keys only in its log. Predict that outcome here so the
/// user learns why someone cannot hear them, instead of hearing silence.
pub(super) async fn device_problem(
    client: &Client,
    person: &matrix_rtc_media::Participant,
) -> Option<&'static str> {
    let Ok(user) = matrix_sdk::ruma::OwnedUserId::try_from(person.user_id.as_str()) else {
        return Some("Unrecognized account; audio keys can't be exchanged.");
    };
    // One verified user with a changed identity blocks every key we send.
    if let Ok(Some(identity)) = client.encryption().get_user_identity(&user).await
        && identity.has_verification_violation()
    {
        return Some(
            "Changed identity since you verified them. Nobody can receive your audio key until you verify them again in a Matrix client.",
        );
    }
    let Some(device) = person.device_id.as_deref() else {
        return Some("Unknown device; audio keys can't be exchanged.");
    };
    match client.encryption().get_device(&user, device.into()).await {
        Ok(Some(device)) if device.is_cross_signed_by_owner() => None,
        Ok(Some(_)) => Some(
            "Unverified device. It can't receive your audio key, and Icebreak refuses its key.",
        ),
        _ => Some("Unknown device; your audio key may not reach it."),
    }
}
