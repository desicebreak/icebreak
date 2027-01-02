use icebreak_model::report::{ReportButton, ReportMenu};
use serde_json::{Value, json};

use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn reports_a_message_through_its_menu() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("reports_a_message_through_its_menu").await;
    let menu = discord.report_menu("message").await.unwrap();
    let menu = ReportMenu::parse(&menu).unwrap();
    assert_eq!(menu.name, "message");
    assert_eq!(menu.nodes[&menu.root].children.len(), 4);
    assert_eq!(menu.nodes[&5].button, Some(ReportButton::Submit));

    let nonce = icebreak_discord_proto::message::nonce();
    let sent = discord
        .send(&guild, &general, "buy now", sending(&nonce, None), vec![])
        .await
        .unwrap();
    let report = json!({
        "version": menu.version, "variant": menu.variant, "name": menu.name,
        "language": menu.language, "breadcrumbs": [1, 2, 5],
        "elements": {"spam_kind": ["ads"]},
        "channel_id": general, "message_id": sent.id,
    });
    let filed = || -> Value {
        serde_json::from_str(&control(server, "GET", "/_control/reports", "")).unwrap()
    };
    post_control(server, "/_control/report-refuse?count=1", "");
    let refused = discord.report("message", &report).await.unwrap_err();
    assert!(
        refused.to_string().contains("Reports are unavailable"),
        "{refused}"
    );
    assert_eq!(filed(), json!([]));

    discord.report("message", &report).await.unwrap();
    assert_eq!(filed(), json!([report]));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn reports_a_server_through_its_menu() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        ..
    } = Fixture::start("reports_a_server_through_its_menu").await;
    let menu = ReportMenu::parse(&discord.report_menu("guild").await.unwrap()).unwrap();
    assert_eq!(menu.name, "guild");
    let report = json!({
        "version": menu.version, "variant": menu.variant, "name": menu.name,
        "language": menu.language, "breadcrumbs": [1, 5], "elements": {},
        "guild_id": guild,
    });
    discord.report("guild", &report).await.unwrap();
    let filed: Value =
        serde_json::from_str(&control(server, "GET", "/_control/reports", "")).unwrap();
    assert_eq!(filed, json!([report]));
}
