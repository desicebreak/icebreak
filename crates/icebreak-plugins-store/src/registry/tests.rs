use super::*;
use icebreak_plugin_api::event::Network;

fn id(text: &str) -> PluginId {
    PluginId::parse(text).expect("a plugin id")
}

/// An entry as the registry holds one, with a module that only exists as a
/// shape: what a plugin's subscriptions and capabilities are about.
fn entry(manifest: &str) -> Entry {
    let manifest = PluginManifest::parse(manifest).expect("a manifest");
    Entry {
        subscriptions: Subscriptions::of(&manifest),
        enabled: true,
        status: PluginStatus::Enabled,
        module: Some(Module::stub()),
        manifest,
        topics: BTreeSet::new(),
        log: VecDeque::new(),
    }
}

fn registry(entries: &[&str]) -> Registry {
    let mut registry = Registry::default();
    for text in entries {
        let one = entry(text);
        registry.entries.insert(one.manifest.id.clone(), one);
    }
    registry.recompute();
    registry
}

fn event(kind: EventKind, room: Option<&str>, own: bool) -> EventEnvelope {
    EventEnvelope {
        kind,
        network: Network::new("discord"),
        at: 0,
        room: room.map(str::to_owned),
        author: None,
        own,
        payload: serde_json::Value::Null,
    }
}

#[test]
fn every_kind_has_its_own_bit() {
    let mut seen = 0u64;
    for kind in EventKind::ALL {
        let bit = Subscriptions::bit(kind);
        assert_eq!(bit & seen, 0, "{kind} shares a bit with another kind");
        seen |= bit;
    }
    assert_eq!(seen.count_ones(), EventKind::ALL.len() as u32);
}

#[test]
fn a_manifest_subscribes_through_its_event_triggers() {
    let one = entry(
        r#"
api = 1
id = "com.example.events"
name = "E"
version = "1.0.0"
entry = "plugin.luau"
activation = { on = ["event:message_create", "event:typing", "command"] }
"#,
    );
    assert!(one.subscriptions.wants(EventKind::MessageCreate));
    assert!(one.subscriptions.wants(EventKind::Typing));
    assert!(!one.subscriptions.wants(EventKind::Presence));
}

#[test]
fn the_summary_says_whether_an_event_has_any_subscriber() {
    let registry = registry(&[r#"
api = 1
id = "com.example.a"
name = "A"
version = "1.0.0"
entry = "plugin.luau"
permissions = { capabilities = ["messages.read"] }
activation = { on = ["event:message_create"] }
"#]);
    assert!(registry.summary().enabled);
    assert_ne!(
        registry.summary().wanted & Subscriptions::bit(EventKind::MessageCreate),
        0
    );
    assert_eq!(
        registry.summary().wanted & Subscriptions::bit(EventKind::AppFocus),
        0
    );
    assert!(!registry.summary().intercepts);
}

#[test]
fn a_plugin_off_in_a_server_hears_nothing_from_it_and_holds_no_send_there() {
    let mut registry = registry(&[r#"
api = 1
id = "com.example.a"
name = "A"
version = "1.0.0"
entry = "plugin.luau"
permissions = { capabilities = ["messages.read", "messages.intercept"] }
activation = { on = ["event:message_create"] }
"#]);
    let a = id("com.example.a");
    let mut scope = crate::scopes::Scope::default();
    scope.set(&crate::scopes::Place::Server("discord:1".into()), false);
    assert!(registry.set_scope(&a, scope));
    let there = event(EventKind::MessageCreate, Some("discord:1:10"), false);
    let elsewhere = event(EventKind::MessageCreate, Some("discord:2:20"), false);
    assert!(registry.subscribers(&there).is_empty());
    assert_eq!(registry.subscribers(&elsewhere), vec![a.clone()]);
    assert!(
        registry
            .chain_in(HookKind::MessagePreSend, "discord:1:10")
            .is_empty()
    );
    assert_eq!(
        registry.chain_in(HookKind::MessagePreSend, "discord:@me:5"),
        vec![a.clone()]
    );
    assert_eq!(
        registry.listed()[0].scope.summary().as_deref(),
        Some("Off in 1 server")
    );
}

#[test]
fn a_subscription_without_the_capability_is_wanted_by_nobody() {
    // Reading what people say is `messages.read`; a plugin that subscribed
    // without it must not make the parent serialize a single message.
    let registry = registry(&[r#"
api = 1
id = "com.example.blind"
name = "B"
version = "1.0.0"
entry = "plugin.luau"
activation = { on = ["event:message_create"] }
"#]);
    assert_eq!(
        registry.summary().wanted & Subscriptions::bit(EventKind::MessageCreate),
        0
    );
    assert!(
        registry
            .subscribers(&event(EventKind::MessageCreate, None, false))
            .is_empty()
    );
}

#[test]
fn only_a_plugin_that_may_read_people_is_asked_how_they_look() {
    let faces = registry(&[
        r#"
api = 1
id = "com.example.faces"
name = "F"
version = "1.0.0"
entry = "plugin.luau"
activation = { on = ["identity"] }
permissions = { capabilities = ["people.read"] }
"#,
        // The trigger without the capability: a plugin that says how people
        // look reads profiles, so it is not asked at all.
        r#"
api = 1
id = "com.example.blind"
name = "B"
version = "1.0.0"
entry = "plugin.luau"
activation = { on = ["identity"] }
"#,
    ]);
    assert_eq!(faces.identities(), vec![id("com.example.faces")]);
    assert!(faces.summary().identifies);

    let asked_nobody = registry(&[r#"
api = 1
id = "com.example.blind"
name = "B"
version = "1.0.0"
entry = "plugin.luau"
activation = { on = ["identity"] }
"#]);
    assert!(asked_nobody.identities().is_empty());
    assert!(!asked_nobody.summary().identifies);
}

#[test]
fn a_chain_runs_dependencies_first_and_only_interceptors() {
    let plugged = registry(&[
        r#"
api = 1
id = "com.example.top"
name = "T"
version = "1.0.0"
entry = "plugin.luau"
permissions = { capabilities = ["messages.intercept"] }
dependencies = { "com.example.base" = "^1" }
"#,
        r#"
api = 1
id = "com.example.base"
name = "B"
version = "1.2.0"
entry = "plugin.luau"
permissions = { capabilities = ["messages.intercept"] }
"#,
        r#"
api = 1
id = "com.example.quiet"
name = "Q"
version = "1.0.0"
entry = "plugin.luau"
activation = { on = ["event:message_create"] }
"#,
    ]);
    assert_eq!(
        plugged.chain(HookKind::MessagePreSend),
        vec![id("com.example.base"), id("com.example.top")]
    );
    assert!(plugged.summary().intercepts);

    // Dependency order comes before id order: `aardvark` sorts first and
    // still runs after `zed`, which it depends on. Within a layer the chain
    // is by id, so `mid` sits between them.
    let ordered = registry(&[
        r#"
api = 1
id = "com.example.aardvark"
name = "A"
version = "1.0.0"
entry = "plugin.luau"
permissions = { capabilities = ["messages.intercept"] }
dependencies = { "com.example.zed" = "^1" }
"#,
        r#"
api = 1
id = "com.example.zed"
name = "Z"
version = "1.2.0"
entry = "plugin.luau"
permissions = { capabilities = ["messages.intercept"] }
"#,
        r#"
api = 1
id = "com.example.mid"
name = "M"
version = "1.0.0"
entry = "plugin.luau"
permissions = { capabilities = ["messages.intercept"] }
"#,
    ]);
    assert_eq!(
        ordered.chain(HookKind::MessagePreSend),
        vec![
            id("com.example.mid"),
            id("com.example.zed"),
            id("com.example.aardvark")
        ],
        "dependencies first, then by id"
    );
}

#[test]
fn only_subscribers_of_a_wanted_kind_are_woken() {
    let registry = registry(&[r#"
api = 1
id = "com.example.typing"
name = "T"
version = "1.0.0"
entry = "plugin.luau"
permissions = { capabilities = ["messages.read"] }
activation = { on = ["event:typing"] }
"#]);
    assert_eq!(
        registry.subscribers(&event(EventKind::Typing, Some("room-1"), false)),
        vec![id("com.example.typing")]
    );
    assert!(
        registry
            .subscribers(&event(EventKind::MessageCreate, Some("room-1"), false))
            .is_empty()
    );
}

#[test]
fn a_disabled_plugin_is_woken_by_nothing() {
    let mut registry = registry(&[r#"
api = 1
id = "com.example.off"
name = "O"
version = "1.0.0"
entry = "plugin.luau"
activation = { on = ["event:message_create"] }
permissions = { capabilities = ["messages.intercept"] }
"#]);
    let plugin = id("com.example.off");
    registry
        .entries
        .get_mut(&plugin)
        .expect("the entry")
        .enabled = false;
    registry.recompute();
    assert!(!registry.summary().enabled);
    assert!(registry.chain(HookKind::MessagePreSend).is_empty());
    assert!(
        registry
            .subscribers(&event(EventKind::MessageCreate, None, false))
            .is_empty()
    );
}

#[test]
fn the_log_ring_forgets_the_oldest_line() {
    let mut registry = registry(&[r#"
api = 1
id = "com.example.log"
name = "L"
version = "1.0.0"
entry = "plugin.luau"
"#]);
    let plugin = id("com.example.log");
    for index in 0..(LOG_RING + 5) {
        registry.note_log(
            &plugin,
            LogRecord {
                level: icebreak_plugin_api::message::LogLevel::Info,
                target: "plugin".to_owned(),
                message: index.to_string(),
                at: 0,
            },
        );
    }
    let entry = registry.entry(&plugin).expect("the entry");
    assert_eq!(entry.log.len(), LOG_RING);
    assert_eq!(
        entry.log.front().map(|line| line.message.as_str()),
        Some("5")
    );
}

/// A registry whose plugins are ordered by their dependencies, as a real
/// one is after `load`.
fn ordered(manifests: &[&str]) -> Registry {
    registry(manifests)
}

#[test]
fn dependents_come_outermost_first_and_the_reverse_starts_them() {
    let registry = ordered(&[
        r#"
api = 1
id = "b.base"
name = "B"
version = "1.0.0"
entry = "plugin.luau"
"#,
        r#"
api = 1
id = "c.mid"
name = "C"
version = "1.0.0"
entry = "plugin.luau"
dependencies = { "b.base" = "^1" }
"#,
        r#"
api = 1
id = "z.top"
name = "Z"
version = "1.0.0"
entry = "plugin.luau"
dependencies = { "c.mid" = "^1" }
"#,
        r#"
api = 1
id = "d.other"
name = "D"
version = "1.0.0"
entry = "plugin.luau"
"#,
    ]);
    assert_eq!(
        registry.dependents(&id("b.base")),
        vec![id("z.top"), id("c.mid")],
        "the one furthest from it is stopped first, and started last"
    );
    assert!(registry.dependents(&id("d.other")).is_empty());
}

#[test]
fn a_plugin_declares_its_dependencies_and_only_those() {
    let registry = ordered(&[
        r#"
api = 1
id = "b.base"
name = "B"
version = "1.0.0"
entry = "plugin.luau"
"#,
        r#"
api = 1
id = "c.mid"
name = "C"
version = "1.0.0"
entry = "plugin.luau"
optional_dependencies = { "b.base" = "^1" }
"#,
    ]);
    assert!(registry.declares(&id("c.mid"), &id("b.base")));
    assert!(registry.callable(&id("b.base")));
    assert!(
        !registry.declares(&id("b.base"), &id("c.mid")),
        "an edge is declared by the plugin that calls along it"
    );
}

#[test]
fn a_topic_reaches_whoever_asked_for_it_and_not_the_publisher() {
    let mut registry = ordered(&[
        r#"
api = 1
id = "b.base"
name = "B"
version = "1.0.0"
entry = "plugin.luau"
"#,
        r#"
api = 1
id = "c.mid"
name = "C"
version = "1.0.0"
entry = "plugin.luau"
"#,
    ]);
    registry
        .subscribe(&id("b.base"), "notes", true)
        .expect("a topic");
    assert_eq!(
        registry.subscribers_to("notes", &id("c.mid")),
        vec![id("b.base")]
    );
    assert!(
        registry.subscribers_to("notes", &id("b.base")).is_empty(),
        "a plugin doesn't hear its own topic"
    );
    registry
        .subscribe(&id("b.base"), "notes", false)
        .expect("a topic");
    assert!(registry.subscribers_to("notes", &id("c.mid")).is_empty());
}

#[test]
fn a_topic_costs_a_name_of_its_own_shape() {
    let mut registry = ordered(&[r#"
api = 1
id = "b.base"
name = "B"
version = "1.0.0"
entry = "plugin.luau"
"#]);
    assert!(registry.subscribe(&id("b.base"), "", true).is_err());
    assert!(
        registry
            .subscribe(
                &id("b.base"),
                &"x".repeat(limits::MAX_TOPIC_NAME_BYTES + 1),
                true
            )
            .is_err()
    );
}

#[test]
fn network_selection_applies_to_events_and_hooks() {
    let registry = registry(&[r#"
api = 1
id = "com.example.a"
name = "A"
version = "1.0.0"
entry = "plugin.luau"
networks = ["matrix", "fluxer"]
permissions = { capabilities = ["messages.read", "messages.intercept"] }
activation = { on = ["event:message_create"] }
"#]);
    let mut message = event(EventKind::MessageCreate, Some("discord:1:2"), false);
    assert!(registry.subscribers(&message).is_empty());
    assert!(
        registry
            .chain_in(HookKind::MessagePreSend, "discord:1:2")
            .is_empty()
    );
    message.network = Network::new("matrix");
    message.room = Some("!r:example.org".into());
    assert_eq!(registry.subscribers(&message), vec![id("com.example.a")]);
    assert_eq!(
        registry.chain_in(HookKind::MessagePreSend, "!r:example.org"),
        vec![id("com.example.a")]
    );
}
