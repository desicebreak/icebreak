use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_form_of_choices_checkboxes_and_files_submits_them_in_one_request() {
    let fixture =
        Fixture::start("a_form_of_choices_checkboxes_and_files_submits_them_in_one_request").await;
    let mut live = fixture.discord.live();
    assert!(
        fixture
            .discord
            .interact(&fixture.click("9100", 2, "survey"))
            .await
            .unwrap()
    );
    let form = live_where(&mut live, |live| match live {
        Live::InteractionModal(form) if form["nonce"] == "9100" => Some(form),
        _ => None,
    })
    .await;
    let kinds: Vec<_> = form["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["component"]["type"].as_u64().or(row["type"].as_u64()))
        .collect();
    assert_eq!(kinds, [Some(10), Some(21), Some(22), Some(19), Some(23)]);
    assert_eq!(form["components"][1]["description"], "How smooth was it?");
    let submit = Interaction::Modal {
        nonce: "9101".into(),
        guild: Some(fixture.guild.clone()),
        channel: form["channel_id"].as_str().unwrap().into(),
        application: form["application"]["id"].as_str().unwrap().into(),
        id: form["id"].as_str().unwrap().into(),
        custom_id: form["custom_id"].as_str().unwrap().into(),
        components: json!([
            {"type": 18, "component": {"type": 21, "custom_id": "rating", "value": "smooth"}},
            {"type": 18, "component": {"type": 22, "custom_id": "areas", "values": ["calls"]}},
            {"type": 18, "component": {"type": 19, "custom_id": "shots", "values": [0, 1]}},
            {"type": 18, "component": {"type": 23, "custom_id": "follow", "value": false}},
        ]),
        files: vec!["before.png".into(), "after.png".into()],
    };
    let folder = tempfile::tempdir().unwrap();
    let before = folder.path().join("first");
    let after = folder.path().join("second");
    std::fs::write(&before, [1; 10]).unwrap();
    std::fs::write(&after, [2; 20]).unwrap();
    // A file named but not supplied never goes.
    assert!(
        fixture
            .discord
            .submit_form(&submit, vec![before.clone()])
            .await
            .is_err()
    );
    assert_eq!(fixture.sent().len(), 1);
    assert!(
        fixture
            .discord
            .submit_form(&submit, vec![before, after])
            .await
            .unwrap()
    );
    let body = &fixture.sent()[1];
    assert_eq!(body["type"], 5);
    let names: Vec<_> = body["data"]["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| {
            (
                file["id"].clone(),
                file["filename"].clone(),
                file["uploaded_filename"].is_string(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            (json!("0"), json!("before.png"), true),
            (json!("1"), json!("after.png"), true)
        ],
        "uploaded first, as Discord's client does"
    );
    assert_eq!(
        body["files"],
        json!([
            {"index": "0", "name": "before.png", "size": 10},
            {"index": "1", "name": "after.png", "size": 20},
        ])
    );
    let reply = live_where(&mut live, |live| match live {
        Live::Created(message) if message.content.starts_with("Noted") => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(
        reply.content,
        "Noted: smooth; calls; before.png, after.png; false"
    );
}
