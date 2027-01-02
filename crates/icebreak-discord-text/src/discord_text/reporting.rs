//! A message's or a server's report: fetching Discord's menu for it, and
//! filing what the person walked through. See "Reporting a message" in
//! docs/discord/messages.md.

use icebreak_model::report::{ReportMenu, ReportSubmission};
use serde_json::{Value, json};

use super::*;

/// Carries out a report command, or gives back any other.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let events = events.clone();
    let discord = discord.cloned().map_err(str::to_owned);
    match command {
        Command::Room(RoomCommand::ReportMenu { request, room }) => {
            tokio::spawn(async move {
                let result = menu(discord, kind(&room)).await;
                let _ = events.send(Event::Room(RoomEvent::ReportMenu { request, result }));
            });
        }
        Command::Room(RoomCommand::Report {
            request,
            room,
            report,
        }) => {
            tokio::spawn(async move {
                let result = submit(discord, &room, &report).await;
                let _ = events.send(Event::Room(RoomEvent::Reported { request, result }));
            });
        }
        other => return Some(other),
    }
    None
}

/// What Discord calls what `place` names: a server's id, or a message's room.
fn kind(place: &str) -> &'static str {
    if discord::parse_server(place).is_some() {
        "guild"
    } else {
        "message"
    }
}

async fn menu(discord: Result<Discord, String>, kind: &str) -> Result<Arc<ReportMenu>, String> {
    let answer = discord?.report_menu(kind).await.map_err(|error| {
        tracing::warn!(error = format!("{error:#}"), "no report menu");
        format!("Couldn't load the report menu: {error}")
    })?;
    Ok(Arc::new(ReportMenu::parse(&answer)?))
}

async fn submit(
    discord: Result<Discord, String>,
    room: &str,
    report: &ReportSubmission,
) -> Result<(), String> {
    let body = body(room, report).ok_or("That can't be reported.")?;
    discord?.report(kind(room), &body).await.map_err(|error| {
        tracing::warn!(error = format!("{error:#}"), "report refused");
        format!("Couldn't send the report: {error}")
    })
}

/// The report as Discord takes it, naming the message by its channel and
/// id, or the server by its own.
fn body(place: &str, report: &ReportSubmission) -> Option<Value> {
    let mut body = json!({
        "version": report.version,
        "variant": report.variant,
        "name": report.name,
        "language": report.language,
        "breadcrumbs": report.breadcrumbs,
        "elements": report.elements,
    });
    if let Some(guild) = discord::parse_server(place) {
        body["guild_id"] = guild.into();
    } else {
        let (_, channel) = discord::parse_room(place)?;
        let message = icebreak_model::ids::item_order(&report.item)?;
        body["channel_id"] = channel.into();
        body["message_id"] = message.to_string().into();
    }
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_names_the_message_by_channel_and_id() {
        let report = ReportSubmission {
            name: "message".into(),
            version: "1.0".into(),
            variant: "7".into(),
            language: "en".into(),
            breadcrumbs: vec![3, 9],
            elements: [("why".to_owned(), vec!["ads".to_owned()])].into(),
            item: "d:42".into(),
        };
        let body = body("discord:1:2", &report).unwrap();
        assert_eq!(
            body,
            json!({"version": "1.0", "variant": "7", "name": "message", "language": "en",
                   "breadcrumbs": [3, 9], "elements": {"why": ["ads"]},
                   "channel_id": "2", "message_id": "42"})
        );
        assert!(super::body("!room:example.org", &report).is_none());
        let server = super::body("discord:1", &report).unwrap();
        assert_eq!(server["guild_id"], "1");
        assert!(server.get("channel_id").is_none() && server.get("message_id").is_none());
    }
}
