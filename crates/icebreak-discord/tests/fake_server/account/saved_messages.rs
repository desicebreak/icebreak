use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn saves_messages_for_later() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("saved_messages").await;
    assert!(discord.saved_messages().await.unwrap().is_empty());
    post_control(server, "/_control/mention", "");
    let message = discord
        .recent_mentions(true, true, None)
        .await
        .unwrap()
        .remove(0);
    let mut live = discord.live();

    // A bookmark, which the gateway tells of as the answer does.
    let saved = discord
        .save_message(&general, &message.id, None)
        .await
        .unwrap();
    assert_eq!(saved.guild_id.as_deref(), Some(guild.as_str()));
    assert_eq!(saved.due_ms, None);
    let told = live_where(&mut live, |event| match event {
        Live::SavedMessage(saved) => Some(*saved),
        _ => None,
    })
    .await;
    assert_eq!(told, saved);

    // A reminder is the same saved message with a time, and taking the time
    // off keeps it.
    let due = saved.saved_ms + 3_600_000;
    let reminder = discord
        .save_message(&general, &message.id, Some(due))
        .await
        .unwrap();
    assert_eq!(reminder.due_ms, Some(due));
    assert_eq!(reminder.saved_ms, saved.saved_ms);
    let listed = discord.saved_messages().await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].due_ms, Some(due));
    let shown = listed[0].message.as_ref().expect("its message");
    assert_eq!(shown.id, message.id);
    assert_eq!(shown.author, "Bob");

    discord.unsave_message(&general, &message.id).await.unwrap();
    let removed = live_where(&mut live, |event| match event {
        Live::SavedMessageDeleted { message } => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(removed, message.id);
    assert!(discord.saved_messages().await.unwrap().is_empty());

    let sent = control(server, "GET", "/_control/saved-messages", "");
    let sent: serde_json::Value = serde_json::from_str(&sent).unwrap();
    assert_eq!(sent[0]["due_at"], serde_json::Value::Null);
    assert!(sent[1]["due_at"].is_string());
    assert_eq!(sent[2]["method"], "DELETE");
}
