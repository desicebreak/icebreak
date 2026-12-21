//! Sample conversation content for UI checks.
use super::*;

/// Post sample conversation content as the voice demo's Bob, for UI checks.
#[test]
#[ignore = "UI fixture helper; needs ICEBREAK_TEST_VOICE_ROOT from --voice-demo"]
fn fixture_conversation() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let root = PathBuf::from(std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("fixture root"));
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
    let room = manifest["text"].as_str().unwrap().to_owned();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let (commands, mut events, actor) = start(&root.join("bob")).await;
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::Sync(true)) => Some(()),
            _ => None,
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Open(room.clone())))
            .unwrap();
        timeline_where(&mut events, |_| true).await;
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: "Welcome to **Icebreak**, with `code` and a [link](https://matrix.org)"
                    .into(),
                reply: None,
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        let messages = timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.formatted && m.item.starts_with("e:"))
        })
        .await;
        let welcome = messages.iter().find(|m| m.formatted).unwrap().item.clone();
        let picture = root.join("sunset.png");
        image::RgbaImage::from_fn(800, 500, |x, y| {
            image::Rgba([(x / 4) as u8, (y / 3) as u8, 160, 255])
        })
        .save(&picture)
        .unwrap();
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: String::new(),
                reply: None,
                options: Default::default(),
                files: vec![picture.into()],
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.delivery == Delivery::Sent && m.attachments.first().is_some_and(|a| a.image)
            })
        })
        .await;
        let notes = root.join("trip-notes.txt");
        std::fs::write(&notes, "Bring snacks.").unwrap();
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: String::new(),
                reply: None,
                options: Default::default(),
                files: vec![notes.into()],
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.delivery == Delivery::Sent && m.attachments.first().is_some_and(|a| !a.image)
            })
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: "The welcome has the plan".into(),
                reply: Some(welcome),
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.reply.is_some() && m.delivery == Delivery::Sent)
        })
        .await;
        // ICEBREAK_TEST_EXTRA_MESSAGES adds a long history, for scrolling tests.
        let extra = std::env::var("ICEBREAK_TEST_EXTRA_MESSAGES")
            .ok()
            .and_then(|count| count.parse::<usize>().ok())
            .unwrap_or(0);
        for index in 0..extra {
            let body = match index % 4 {
                0 => format!("Message {index}: short one"),
                1 => format!(
                    "Message {index}: a longer line about the plan for the weekend, so it \
                     wraps across the timeline at ordinary window widths"
                ),
                2 => format!("Message {index} with **bold**, `code` and a list:\n- one\n- two"),
                _ => format!("Message {index}: 👍 sounds good"),
            };
            commands
                .send(Command::Room(RoomCommand::Send {
                    room: room.clone(),
                    body,
                    reply: None,
                    options: Default::default(),
                    files: vec![],
                }))
                .unwrap();
            // Each wait has its own deadline, so wait for every twentieth message.
            if index % 20 == 19 {
                let prefixes = [format!("Message {index}:"), format!("Message {index} ")];
                timeline_where(&mut events, |messages| {
                    messages.iter().any(|m| {
                        m.delivery == Delivery::Sent
                            && prefixes.iter().any(|prefix| m.body.starts_with(prefix))
                    })
                })
                .await;
            }
        }
        commands
            .send(Command::Room(RoomCommand::Send {
                room: room.clone(),
                body: "Last message from **Bob** with `code`".into(),
                reply: None,
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.body.starts_with("Last message") && m.delivery == Delivery::Sent)
        })
        .await;
        drop(commands);
        tokio::time::timeout(Duration::from_secs(10), actor)
            .await
            .unwrap()
            .unwrap();
    });
}
