//! Bots' buttons, menus and forms used as Alice against
//! testing/fake_discord.ts, whose Status Bot answers them; see "Interactions"
//! at the top of the fake. `scripts/test-fake-discord interaction` runs them.

use std::{sync::Arc, time::Duration};

use icebreak_discord_api::{
    interactions::{self, Interaction},
    service::{Discord, Live, Snapshot, Status},
    token,
};
use icebreak_discord_proto::{
    client,
    message::{self, Message, Reply},
};

use serde_json::{Value, json};

use tokio::time::timeout;

#[path = "../support/mod.rs"]
mod support;

use support::{WAIT, control, live_where, snapshot_where};

mod a_deferred_answer_shows;
mod a_form_of_choices;

/// The fake, stopped when the test ends. Tests in one process take turns,
/// on the port the first one's fake took.
struct Fake {
    process: std::process::Child,
    _turn: tokio::sync::MutexGuard<'static, ()>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// A test's fake Discord and Alice's session on it, with Status Bot's
/// deploy message posted in #general.
struct Fixture {
    _fake: Fake,
    discord: Discord,
    server: &'static str,
    guild: String,
    deploy: Message,
}

impl Fixture {
    async fn start(name: &str) -> Fixture {
        static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        static PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
        let turn = TURN.lock().await;
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let log =
            std::fs::File::create(root.join(format!("target/fake-discord-{name}.log"))).unwrap();
        let port = PORT.get().copied().unwrap_or(0).to_string();
        let mut process = std::process::Command::new("bun")
            .args(["testing/fake_discord.ts", "--port", &port])
            .current_dir(&root)
            .stdout(log.try_clone().unwrap())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("could not start bun testing/fake_discord.ts");
        let said = process.stderr.take().unwrap();
        let (listening, address) = tokio::sync::oneshot::channel();
        std::thread::spawn(move || {
            use std::io::{BufRead, Write};
            let mut log = log;
            let mut listening = Some(listening);
            for line in std::io::BufReader::new(said).lines().map_while(Result::ok) {
                let found = line
                    .strip_prefix("fake Discord on ")
                    .and_then(|rest| rest.split_whitespace().next());
                if let (Some(found), Some(listening)) = (found, listening.take()) {
                    let _ = listening.send(found.to_owned());
                }
                let _ = writeln!(log, "{line}");
            }
        });
        let fake = Fake {
            process,
            _turn: turn,
        };
        let address = timeout(WAIT, address)
            .await
            .expect("the fake Discord didn't start")
            .unwrap_or_else(|_| {
                panic!("the fake Discord exited; see target/fake-discord-{name}.log")
            });
        if PORT.get().is_none() {
            PORT.set(address.rsplit(':').next().unwrap().parse().unwrap())
                .unwrap();
            // SAFETY: the first test of the process sets this, holding the
            // turn, before anything reads it.
            unsafe { std::env::set_var("ICEBREAK_DISCORD_TEST_SERVER", &address) };
        }
        let server = client::test_server().unwrap();
        assert_eq!(server, address);
        token::store(client::TEST_TOKEN).unwrap();
        let discord = Discord::start(token::load().unwrap()).unwrap();
        let snapshot = snapshot_where(&discord, |snapshot| snapshot.status == Status::Online).await;
        let guild = snapshot.servers[0].id.clone();
        let mut live = discord.live();
        control(server, "POST", "/_control/components", "");
        let deploy = live_where(&mut live, |live| match live {
            Live::Created(message) if message.content.starts_with("Deploy") => Some(message),
            _ => None,
        })
        .await;
        // The control posts Status Bot's release report right after it, in the
        // same channel. A test that marks the channel read before the report
        // came would find it unread again, so the fixture waits for it.
        live_where(&mut live, |live| match live {
            Live::Created(message)
                if message.channel_id == deploy.channel_id
                    && message.author_id == deploy.author_id
                    && message.id != deploy.id =>
            {
                Some(())
            }
            _ => None,
        })
        .await;
        Fixture {
            _fake: fake,
            discord,
            server,
            guild,
            deploy,
        }
    }

    /// A click on the deploy message's control `custom_id`, of `kind`.
    fn click(&self, nonce: &str, kind: u64, custom_id: &str) -> Interaction {
        Interaction::Component {
            nonce: nonce.into(),
            guild: Some(self.guild.clone()),
            channel: self.deploy.channel_id.clone(),
            message: self.deploy.id.clone(),
            message_flags: self.deploy.flags,
            // Discord leaves a bot's own message without one: its author's
            // id, which a bot's user shares with its app, stands for it.
            application: self.deploy.author_id.clone(),
            component_type: kind,
            custom_id: custom_id.into(),
            values: None,
        }
    }

    /// The bodies Alice sent to POST /interactions, oldest first.
    fn sent(&self) -> Vec<Value> {
        serde_json::from_str(&control(self.server, "GET", "/_control/interactions", "")).unwrap()
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn a_button_click_posts_discords_body_and_succeeds() {
    let fixture = Fixture::start("a_button_click_posts_discords_body_and_succeeds").await;
    let mut live = fixture.discord.live();
    let click = fixture.click("1000", 2, "ok");
    assert!(fixture.discord.interact(&click).await.unwrap());
    let sent = fixture.sent();
    assert_eq!(sent.len(), 1);
    let body = &sent[0];
    assert_eq!(body["type"], 3);
    assert_eq!(body["nonce"], "1000");
    assert_eq!(body["guild_id"], fixture.guild.as_str());
    assert_eq!(body["channel_id"], fixture.deploy.channel_id.as_str());
    assert_eq!(body["message_id"], fixture.deploy.id.as_str());
    assert_eq!(body["message_flags"], 0);
    // A bot message without application_id is its bot's application's.
    assert_eq!(body["application_id"], fixture.deploy.author_id.as_str());
    assert!(body["session_id"].as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(
        body["data"],
        json!({"component_type": 2, "custom_id": "ok"})
    );
    // Discord said it took it and the app answered, then the app changed
    // its message.
    let created = live_where(&mut live, |live| match live {
        Live::InteractionCreated { nonce, id } if nonce == "1000" => Some(id),
        _ => None,
    })
    .await;
    assert!(!created.is_empty());
    let updated = live_where(&mut live, |live| match live {
        Live::Updated(message) if message.id == fixture.deploy.id => Some(message),
        _ => None,
    })
    .await;
    assert!(
        updated.content.contains("Approved by Alice"),
        "{}",
        updated.content
    );

    // A pick in its menu sends the values picked.
    let mut pick = fixture.click("1001", 3, "environment");
    if let Interaction::Component { values, .. } = &mut pick {
        *values = Some(vec!["production".into()]);
    }
    assert!(fixture.discord.interact(&pick).await.unwrap());
    assert_eq!(
        fixture.sent()[1]["data"],
        json!({"component_type": 3, "custom_id": "environment", "type": 3, "values": ["production"]})
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn a_modal_opens_and_submits_its_values() {
    let fixture = Fixture::start("a_modal_opens_and_submits_its_values").await;
    let mut live = fixture.discord.live();
    assert!(
        fixture
            .discord
            .interact(&fixture.click("2000", 2, "form"))
            .await
            .unwrap()
    );
    let form = live_where(&mut live, |live| match live {
        Live::InteractionModal(form) if form["nonce"] == "2000" => Some(form),
        _ => None,
    })
    .await;
    assert_eq!(form["title"], "Deploy notes");
    assert_eq!(form["components"][0]["type"], 10);
    let submit = Interaction::Modal {
        nonce: "2001".into(),
        guild: Some(fixture.guild.clone()),
        channel: form["channel_id"].as_str().unwrap().into(),
        application: form["application"]["id"].as_str().unwrap().into(),
        id: form["id"].as_str().unwrap().into(),
        custom_id: form["custom_id"].as_str().unwrap().into(),
        components: json!([
            {"type": 18, "component": {"type": 4, "custom_id": "summary", "value": "Faster start"}},
            {"type": 18, "component": {"type": 3, "custom_id": "environment", "values": ["production"]}},
        ]),
        files: Vec::new(),
    };
    assert!(fixture.discord.interact(&submit).await.unwrap());
    let body = &fixture.sent()[1];
    assert_eq!(body["type"], 5);
    assert_eq!(body["data"]["id"], form["id"]);
    assert_eq!(body["data"]["custom_id"], "deploy-notes");
    assert!(body.get("message_id").is_none());
    // The app's answer only Alice sees.
    let reply = live_where(&mut live, |live| match live {
        Live::Created(message) if message.content.starts_with("Noted") => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(reply.content, "Noted: Faster start; production");
    assert_eq!(reply.flags & (1 << 6), 1 << 6);

    // A form Discord didn't open is refused, and never sent again.
    let stale = Interaction::Modal {
        nonce: "2002".into(),
        guild: None,
        channel: fixture.deploy.channel_id.clone(),
        application: fixture.deploy.author_id.clone(),
        id: "1".into(),
        custom_id: "deploy-notes".into(),
        components: json!([]),
        files: Vec::new(),
    };
    assert!(fixture.discord.interact(&stale).await.is_err());
    assert_eq!(fixture.sent().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn a_failed_interaction_says_why() {
    let fixture = Fixture::start("a_failed_interaction_says_why").await;
    let mut live = fixture.discord.live();
    assert!(
        fixture
            .discord
            .interact(&fixture.click("3000", 2, "fail"))
            .await
            .unwrap()
    );
    let reason = live_where(&mut live, |live| match live {
        Live::InteractionFailure { nonce, reason } if nonce == "3000" => Some(reason),
        _ => None,
    })
    .await;
    assert_eq!(
        interactions::failure_reason(reason),
        "This interaction failed"
    );
    // An app Discord doesn't know refuses the request itself, with
    // Discord's words.
    let mut unknown = fixture.click("3001", 2, "ok");
    if let Interaction::Component { application, .. } = &mut unknown {
        *application = "1".into();
    }
    let error = fixture.discord.interact(&unknown).await.unwrap_err();
    assert_eq!(error.to_string(), "Discord doesn't know that application.");
    assert_eq!(fixture.sent().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn a_slow_bot_holds_up_only_its_own_interaction() {
    let fixture = Arc::new(Fixture::start("a_slow_bot_holds_up_only_its_own_interaction").await);
    let slow = {
        let fixture = fixture.clone();
        tokio::spawn(async move {
            fixture
                .discord
                .interact(&fixture.click("4000", 2, "slow"))
                .await
        })
    };
    // The fake took the slow one before the next goes.
    timeout(WAIT, async {
        while fixture.sent().is_empty() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        timeout(
            WAIT,
            fixture.discord.interact(&fixture.click("4001", 2, "ok"))
        )
        .await
        .expect("a slow bot held up another interaction")
        .unwrap()
    );
    assert!(
        !slow.is_finished(),
        "the slow one still waits for its answer"
    );
    slow.abort();
    // Each was sent once.
    let nonces: Vec<_> = fixture
        .sent()
        .iter()
        .map(|body| body["nonce"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(nonces, ["4000", "4001"]);
}

/// Status Bot's command `name` as its command index gives it, in short.
fn command(name: &str) -> Arc<Value> {
    Arc::new(json!({
        "id": format!("1400000000000000{}", 700 + name.len()),
        "application_id": "1400000000000000007",
        "version": "1400000000000000799",
        "type": 1,
        "name": name,
        "description": "",
    }))
}

impl Fixture {
    /// Status Bot's command `name` with `options`, in #general.
    fn run(&self, nonce: &str, name: &str, options: Value) -> interactions::CommandUse {
        interactions::CommandUse {
            nonce: nonce.into(),
            guild: Some(self.guild.clone()),
            channel: self.deploy.channel_id.clone(),
            application: self.deploy.author_id.clone(),
            command: command(name),
            options,
            target: None,
            files: vec![],
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn a_slash_command_posts_its_options_and_its_answer_arrives() {
    let fixture = Fixture::start("a_slash_command_posts_its_options_and_its_answer_arrives").await;
    let mut live = fixture.discord.live();
    let options = json!([{"type": 1, "name": "set", "options": [
        {"type": 3, "name": "key", "value": "region"},
    ]}]);
    let run = fixture.run("5000", "config", options.clone());
    assert!(fixture.discord.run_command(run, vec![]).await.unwrap());
    let sent = fixture.sent();
    assert_eq!(sent.len(), 1);
    let body = &sent[0];
    assert_eq!(body["type"], 2);
    assert_eq!(body["nonce"], "5000");
    assert_eq!(body["guild_id"], fixture.guild.as_str());
    assert_eq!(body["application_id"], fixture.deploy.author_id.as_str());
    assert_eq!(body["analytics_location"], "slash_ui");
    assert!(body["session_id"].as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(body["data"]["name"], "config");
    assert_eq!(body["data"]["version"], "1400000000000000799");
    assert_eq!(body["data"]["application_command"], *command("config"));
    assert_eq!(body["data"]["options"], options);
    // Discord passed it on, then the app's answer came as a message.
    let created = live_where(&mut live, |live| match live {
        Live::InteractionCreated { nonce, id } if nonce == "5000" => Some(id),
        _ => None,
    })
    .await;
    assert!(!created.is_empty());
    let answer = live_where(&mut live, |live| match live {
        // A command's answer, not one of the components control's posts.
        Live::Created(message)
            if message.author_id == fixture.deploy.author_id && message.interaction.is_some() =>
        {
            Some(message)
        }
        _ => None,
    })
    .await;
    assert_eq!(answer.content, "Ran /config.");
    let interaction = answer.interaction.clone().unwrap();
    assert_eq!(interaction.id, created);
    // Its line says who used which command, subcommand and all.
    assert_eq!(
        (interaction.user.as_str(), interaction.name.as_deref()),
        ("Alice", Some("config set"))
    );
    assert_eq!(interaction.command_type, Some(message::CHAT_INPUT));
    assert_eq!(
        answer.application_id.as_deref(),
        Some(fixture.deploy.author_id.as_str())
    );

    // One the app answers only Alice: her own, never in the channel.
    let run = fixture.run("5001", "secret", json!([]));
    assert!(fixture.discord.run_command(run, vec![]).await.unwrap());
    let secret = live_where(&mut live, |live| match live {
        Live::Created(message) if message.content.starts_with("Only you") => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(secret.flags & (1 << 6), 1 << 6);
    assert_eq!(fixture.sent().len(), 2);
}
