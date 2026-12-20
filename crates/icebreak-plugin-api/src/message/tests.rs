use super::*;
use crate::hook::HookKind;

#[test]
fn a_hello_round_trips() {
    let hello = ToHelper::Hello {
        api: crate::API_VERSION,
    };
    let text = serde_json::to_string(&hello).unwrap();
    assert_eq!(text, "{\"t\":\"hello\",\"api\":1}");
    assert_eq!(serde_json::from_str::<ToHelper>(&text).unwrap(), hello);
}

#[test]
fn a_limits_frame_round_trips() {
    let limits = ToHelper::Limits {
        memory_mib: 128,
        idle_minutes: 1,
    };
    let text = serde_json::to_string(&limits).unwrap();
    assert_eq!(
        text,
        "{\"t\":\"limits\",\"memory_mib\":128,\"idle_minutes\":1}"
    );
    assert_eq!(serde_json::from_str::<ToHelper>(&text).unwrap(), limits);
}

#[test]
fn a_fault_carries_a_kind_and_a_sentence() {
    let fault = Fault {
        kind: FaultKind::OutOfMemory,
        reason: "ran out of its 16 MiB".into(),
    };
    let report = FromHelper::Fault {
        plugin: PluginId::parse("com.example.word-filter").unwrap(),
        fault,
    };
    let text = serde_json::to_string(&report).unwrap();
    assert!(text.contains("out_of_memory"));
    assert_eq!(serde_json::from_str::<FromHelper>(&text).unwrap(), report);
}

#[test]
fn a_hook_request_names_its_hook_and_plugin() {
    let request = ToHelper::Hook {
        blockers: vec![],
        chain: vec![PluginId::parse("com.example.word-filter").unwrap()],
        request: HookRequest {
            hook: HookKind::MessagePreSend,
            subject: crate::hook::HookSubject::Draft(crate::hook::Draft {
                room: "room-1".into(),
                body: "hi".into(),
                reply_to: None,
                attachments: Vec::new(),
                reply_ping: None,
                ..Default::default()
            }),
        },
    };
    let text = serde_json::to_string(&request).unwrap();
    assert!(text.contains("\"message_pre_send\""));
    assert_eq!(serde_json::from_str::<ToHelper>(&text).unwrap(), request);
}
