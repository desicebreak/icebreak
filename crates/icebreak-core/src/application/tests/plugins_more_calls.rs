use super::*;
use icebreak_app_plugins::*;
use icebreak_app_state::Compose;
use icebreak_app_state::plugins::bridge::more_calls::MoreCall;
use icebreak_app_state::plugins::state::AppCall;
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::HostReturn;
use icebreak_plugin_api::hook::Draft;
use serde_json::Value;

/// A plugin sets how loud someone sounds on the slider's own scale, and
/// reads it back as the slider shows it.
#[test]
fn a_plugin_sets_and_reads_a_persons_volume() {
    let mut app = new_application();
    let plugin = PluginId::parse("dev.local.volume").expect("an id");
    let (_, answer) = app.plugins_call(
        &plugin,
        AppCall::More(MoreCall::SetPersonVolume {
            person: "discord:r14b-volume".into(),
            stream: false,
            percent: 250,
        }),
    );
    assert_eq!(answer, HostReturn::Ok(Value::Bool(true)));
    let (_, answer) = app.plugins_call(
        &plugin,
        AppCall::More(MoreCall::PersonVolume {
            person: "r14b-volume".into(),
            stream: false,
        }),
    );
    assert_eq!(
        answer,
        HostReturn::Ok(serde_json::json!({ "percent": 250, "muted": false }))
    );
    icebreak_app_state::volume::set(icebreak_app_state::volume::Kind::Voice, "r14b-volume", 1.0);
}

/// `composer.reply_ping` sets the reply bar's @ of the reply being
/// written in a room, and says so; with no reply there, it says not.
#[test]
fn a_plugin_sets_the_reply_bars_at() {
    let mut app = new_application();
    let plugin = PluginId::parse("dev.local.replies").expect("an id");
    let ask = |app: &mut Application, ping: bool| {
        app.plugins_call(
            &plugin,
            AppCall::More(MoreCall::ComposerReplyPing(
                icebreak_plugin_api::call::ComposerReplyPing {
                    room: "room".into(),
                    ping,
                },
            )),
        )
        .1
    };
    assert_eq!(ask(&mut app, false), HostReturn::Ok(Value::Bool(false)));
    app.state.compose.insert(
        "room".into(),
        Compose::Reply {
            item: "d:1".into(),
            author: "Ann".into(),
            body: "hi".into(),
            has_image: false,
            emoji: Vec::new(),
            ping: true,
        },
    );
    assert_eq!(ask(&mut app, false), HostReturn::Ok(Value::Bool(true)));
    assert!(matches!(
        app.state.compose.get("room"),
        Some(Compose::Reply { ping: false, .. })
    ));
}

/// A reply's draft says whether it pings, and the chain's answer turns
/// the reply bar's switch the way it says.
#[test]
fn a_chain_decides_whether_a_reply_pings() {
    let mut app = new_application();
    app.state.compose.insert(
        "room".into(),
        Compose::Reply {
            item: "d:1".into(),
            author: "Ann".into(),
            body: "hi".into(),
            has_image: false,
            emoji: Vec::new(),
            ping: true,
        },
    );
    let draft = app.plugins_draft("room");
    assert_eq!(draft.reply_ping, Some(true));
    let quiet = Draft {
        reply_ping: Some(false),
        ..draft
    };
    app.plugins_reply_ping("room", &quiet);
    assert!(matches!(
        app.state.compose.get("room"),
        Some(Compose::Reply { ping: false, .. })
    ));
}

/// The camera and the screen share are the call's: out of one, a plugin
/// is told so and nothing turns on.
#[test]
fn the_camera_and_a_share_need_a_call() {
    let mut app = new_application();
    let plugin = PluginId::parse("dev.local.camera").expect("an id");
    for call in [
        MoreCall::Camera { on: true },
        MoreCall::GoLive {
            resolution: Some("720".into()),
            fps: Some(120),
            source: None,
            audio: None,
        },
    ] {
        let (effects, answer) = app.plugins_call(&plugin, AppCall::More(call));
        assert!(effects.is_empty());
        assert!(matches!(answer, HostReturn::Error { .. }), "{answer:?}");
    }
}

/// A share of a source that isn't there starts nothing and says so,
/// and changes no sound: what to share is found first.
#[test]
fn a_share_of_a_source_that_isnt_there_starts_nothing() {
    let mut app = new_application();
    app.state.voice.phase = icebreak_app_state::voice::Phase::Connected;
    app.state.voice.room = Some("discord:1:2".into());
    assert!(app.state.voice.active());
    let plugin = PluginId::parse("dev.local.camera").expect("an id");
    let call = MoreCall::GoLive {
        resolution: None,
        fps: None,
        source: Some(icebreak_plugin_api::call::ShareSource {
            kind: "camera".into(),
            id: None,
            name: Some("no camera is ever called this".into()),
        }),
        audio: Some("off".into()),
    };
    let (effects, answer) = app.plugins_call(&plugin, AppCall::More(call));
    assert!(effects.is_empty());
    assert!(
        matches!(&answer, HostReturn::Error { message } if message.contains("camera")),
        "{answer:?}"
    );
}
