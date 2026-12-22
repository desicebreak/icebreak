//! A message's report: fetching Discord's menu for it, and filing what the
//! person walked through. See "Reporting a message" in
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
        Command::Room(RoomCommand::ReportMenu { request, .. }) => {
            tokio::spawn(async move {
                let result = menu(discord).await;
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

async fn menu(discord: Result<Discord, String>) -> Result<Arc<ReportMenu>, String> {
    let answer = discord?.message_report_menu().await.map_err(|error| {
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
    let body = body(room, report).ok_or("That message can't be reported.")?;
    discord?.report_message(&body).await.map_err(|error| {
        tracing::warn!(error = format!("{error:#}"), "report refused");
        format!("Couldn't send the report: {error}")
    })
}

/// The report as Discord takes it, naming the message by its channel and id.
fn body(room: &str, report: &ReportSubmission) -> Option<Value> {
    let (_, channel) = discord::parse_room(room)?;
    let message = icebreak_model::ids::item_order(&report.item)?;
    Some(json!({
        "version": report.version,
        "variant": report.variant,
        "name": report.name,
        "language": report.language,
        "breadcrumbs": report.breadcrumbs,
        "elements": report.elements,
        "channel_id": channel,
        "message_id": message.to_string(),
    }))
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
    }
}
