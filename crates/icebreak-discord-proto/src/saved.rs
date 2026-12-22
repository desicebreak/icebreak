//! Discord's saved messages, its bookmarks and reminders: "Saved Message
//! Structure" in <https://docs.discord.food/resources/user>, as the list,
//! saving one and SAVED_MESSAGE_CREATE give it.

use serde_json::Value;

use crate::message::{self, Message};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub channel_id: String,
    pub message_id: String,
    /// The server, none in a DM.
    pub guild_id: Option<String>,
    /// When it was saved, and when its reminder is due, in Unix
    /// milliseconds; a saved message without a `due_at` is a bookmark.
    pub saved_ms: u64,
    pub due_ms: Option<u64>,
    /// None once the message was deleted.
    pub message: Option<Message>,
}

fn millis(value: &Value) -> Option<u64> {
    let at = chrono::DateTime::parse_from_rfc3339(value.as_str()?).ok()?;
    u64::try_from(at.timestamp_millis()).ok()
}

/// A saved message object, `{message, save_data}`.
pub fn parse(value: &Value) -> Option<Saved> {
    let data = &value["save_data"];
    Some(Saved {
        channel_id: data["channel_id"].as_str()?.to_owned(),
        message_id: data["message_id"].as_str()?.to_owned(),
        guild_id: data["guild_id"].as_str().map(str::to_owned),
        saved_ms: millis(&data["saved_at"]).unwrap_or_default(),
        due_ms: millis(&data["due_at"]),
        message: message::parse(&value["message"]),
    })
}

/// A reminder's time as the API takes it, ISO 8601.
pub fn due_at(ms: u64) -> Option<String> {
    let at = chrono::DateTime::from_timestamp_millis(i64::try_from(ms).ok()?)?;
    Some(at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_reminder_and_a_deleted_bookmark_parse() {
        let saved = parse(&json!({
            "message": null,
            "save_data": {
                "channel_id": "10",
                "message_id": "20",
                "guild_id": "1",
                "saved_at": "2026-12-22T10:00:00+00:00",
                "due_at": "2026-12-22T11:00:00.500000+00:00",
            },
        }))
        .unwrap();
        assert_eq!(saved.message_id, "20");
        assert_eq!(saved.due_ms, Some(saved.saved_ms + 3_600_500));
        assert!(saved.message.is_none());
        assert_eq!(
            due_at(saved.saved_ms).as_deref(),
            Some("2026-12-22T10:00:00.000Z")
        );
        let bookmark = parse(&json!({
            "message": null,
            "save_data": {"channel_id": "10", "message_id": "21", "saved_at": null, "due_at": null},
        }))
        .unwrap();
        assert_eq!((bookmark.due_ms, bookmark.guild_id), (None, None));
    }
}
