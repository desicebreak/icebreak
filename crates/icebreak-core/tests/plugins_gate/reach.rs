//! Who may reach what: the one loopback port, the event a plugin without
//! `messages.read` never sees, and the limits on requests.
use super::*;

#[test]
fn loopback_is_reachable_only_through_network_local_on_its_own_port() {
    let resolver = || Table::fixed("localhost", &["127.0.0.1"]);
    let declared = policy(&[Capability::NetworkLocal], &[], Some(8_080));
    let fixture = Fixture::open(declared, resolver());
    let answer = fixture.done("https://localhost:8080/status");
    assert_eq!(answer.response.status, 200);
    assert_eq!(
        fixture.recorder.plans()[0].addresses,
        vec!["127.0.0.1".parse::<IpAddr>().expect("an address")]
    );

    // Another port on the same computer is another program.
    let error = fixture
        .fetch("https://localhost:9090/status")
        .expect_err("only the port the manifest named");
    assert!(refusal(&error).contains("8080"), "{}", refusal(&error));
    assert_eq!(fixture.recorder.plans().len(), 1);

    // Without the capability, loopback is out of reach even on that port.
    let fixture = Fixture::open(policy(&[Capability::Network], &[], None), resolver());
    let error = fixture
        .fetch("https://localhost:8080/status")
        .expect_err("network.local is not declared");
    assert!(
        refusal(&error).contains("network.local"),
        "{}",
        refusal(&error)
    );
    assert!(fixture.recorder.plans().is_empty());

    // And a name that answers with this computer is not a way around it.
    let fixture = Fixture::open(
        policy(
            &[Capability::NetworkLocal, Capability::Network],
            &["*.example.com"],
            Some(8_080),
        ),
        Table::fixed("sneaky.example.com", &["127.0.0.1"]),
    );
    let error = fixture
        .fetch("https://sneaky.example.com:8080/x")
        .expect_err("a name that resolves to loopback is still loopback");
    assert!(refusal(&error).contains("loopback"), "{}", refusal(&error));
}

#[test]
fn a_plugin_without_messages_read_never_receives_a_message_event() {
    let event = EventEnvelope {
        kind: EventKind::MessageCreate,
        network: Network::new("discord"),
        at: 0,
        room: Some("room-1".to_owned()),
        author: Some("person-1".to_owned()),
        own: false,
        payload: serde_json::json!({ "body": "hello" }),
    };
    let filter = SubscriptionFilter::default();
    let quiet = policy(&[Capability::Storage, Capability::Network], &[], None);
    let denial = permissions::allows_event(&quiet, &filter, &event)
        .expect_err("no messages.read means no message events");
    assert!(
        denial.reason().contains("messages.read"),
        "{}",
        denial.reason()
    );

    let reader = policy(&[Capability::MessagesRead], &[], None);
    assert!(permissions::allows_event(&reader, &filter, &event).is_ok());
    let own_only = SubscriptionFilter {
        room: None,
        exclude_own: true,
    };
    let mine = EventEnvelope { own: true, ..event };
    assert!(
        permissions::allows_event(&reader, &own_only, &mine).is_err(),
        "the plugin's own filter is a second gate, not a substitute for the first"
    );
}

#[test]
fn a_send_needs_the_background_capability_when_no_gesture_asked_for_it() {
    let granted = policy(&[Capability::MessagesSend], &[], None);
    assert!(permissions::check_send(&granted, SendPath::Gesture).is_ok());
    let denial = permissions::check_send(&granted, SendPath::Background)
        .expect_err("a timer is not a person");
    assert!(denial.reason().contains("messages.send.background"));
}

#[test]
fn the_request_over_the_concurrency_limit_is_refused() {
    let fixture = Fixture::build(
        policy(&[Capability::Network], &["api.example.com"], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
        Recorder::holding(vec![Reply::ok(&[b"ok"])]),
    );
    let limit = limits::MAX_HTTP_IN_FLIGHT;
    let batch = (0..limit)
        .map(|_| {
            fixture.gate.fetch(
                &fixture.plugin,
                HttpRequest::get("https://api.example.com/x"),
                0,
            )
        })
        .map(Box::pin)
        .collect::<Vec<_>>();
    let over = async {
        while fixture.recorder.started() < limit {
            tokio::task::yield_now().await;
        }
        let outcome = fixture
            .gate
            .fetch(
                &fixture.plugin,
                HttpRequest::get("https://api.example.com/x"),
                0,
            )
            .await;
        fixture.recorder.release(limit + 1);
        outcome
    };
    let (outcomes, over) = runtime().block_on(async {
        futures_util::future::join(futures_util::future::join_all(batch), over).await
    });
    assert!(
        refusal(&over.expect_err("over the limit")).contains("in flight"),
        "the request over the limit is refused, not queued"
    );
    for outcome in outcomes {
        assert!(outcome.is_ok(), "the ones inside the limit still ran");
    }
    assert_eq!(
        fixture.recorder.started(),
        limit,
        "the refused request never reached the transport"
    );
}

#[test]
fn the_total_limit_stops_the_seventeenth_request_across_plugins() {
    let fixture = Fixture::build(
        policy(&[Capability::Network], &["api.example.com"], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
        Recorder::holding(vec![Reply::ok(&[b"ok"])]),
    );
    // Four plugins with four requests each is the total; the fifth plugin's
    // first request is the one that finds nothing left.
    let plugins: Vec<PluginId> = (0..4)
        .map(|index| {
            let id = PluginId::parse(&format!("com.example.p{index}")).expect("a test id");
            fixture.gate.declare(
                &id,
                policy(&[Capability::Network], &["api.example.com"], None),
            );
            id
        })
        .collect();
    let fifth = PluginId::parse("com.example.last").expect("a test id");
    fixture.gate.declare(
        &fifth,
        policy(&[Capability::Network], &["api.example.com"], None),
    );
    let limit = limits::MAX_HTTP_IN_FLIGHT;
    let mut batch = Vec::new();
    for plugin in &plugins {
        for _ in 0..limit {
            batch.push(Box::pin(fixture.gate.fetch(
                plugin,
                HttpRequest::get("https://api.example.com/x"),
                0,
            )));
        }
    }
    assert_eq!(batch.len(), limits::MAX_HTTP_IN_FLIGHT_TOTAL);
    let release = batch.len() + 1;
    let over = async {
        while fixture.recorder.started() < limits::MAX_HTTP_IN_FLIGHT_TOTAL {
            tokio::task::yield_now().await;
        }
        let outcome = fixture
            .gate
            .fetch(&fifth, HttpRequest::get("https://api.example.com/x"), 0)
            .await;
        fixture.recorder.release(release);
        outcome
    };
    let _ = runtime()
        .block_on(async {
            futures_util::future::join(futures_util::future::join_all(batch), over).await
        })
        .1
        .expect_err("the total is reached, so the next request waits for nothing");
}
