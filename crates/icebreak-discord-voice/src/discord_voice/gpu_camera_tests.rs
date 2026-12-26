//! Bob's camera in a call decoded on the GPU, against the fake Discord, with
//! the camera worker the real binary runs as. Needs `ICEBREAK_STREAM_WORKER`
//! naming the `icebreak` binary and, as scripts/test-fake-discord gives it
//! once for each GPU, `ICEBREAK_TEST_GPU` naming a render node and
//! `LIBVA_DRIVER_NAME` its driver.

use super::{
    tests::{CALLS, control, request},
    *,
};
use icebreak_discord_voice_net::rtp::Codec;
use icebreak_model::picture::Feed;

const GUILD: &str = "1400000000000000100";
const LOUNGE: &str = "1400000000000000103";

/// Bob's feed in the call, once the call has one.
async fn bobs_feed(states: &mut watch::Receiver<State>) -> Feed {
    let found = tokio::time::timeout(
        Duration::from_secs(10),
        states.wait_for(|state| {
            state
                .participants
                .iter()
                .any(|person| !person.local && person.video.is_some())
        }),
    )
    .await
    .expect("the call hears of Bob's camera")
    .unwrap()
    .participants
    .iter()
    .find_map(|person| person.video.clone());
    found.expect("a camera")
}

/// Turns Bob's camera off, and waits for the call to hear of it: the feed it
/// had would pass for the next camera's.
async fn camera_off(states: &mut watch::Receiver<State>) {
    assert!(control("/_control/camera?off").await.contains("off"));
    tokio::time::timeout(
        Duration::from_secs(10),
        states.wait_for(|state| {
            state
                .participants
                .iter()
                .all(|person| person.local || person.video.is_none())
        }),
    )
    .await
    .expect("the call hears Bob's camera went off")
    .unwrap();
}

/// The camera's newest picture from the GPU, if one came.
fn gpu_picture(feed: &Feed) -> bool {
    feed.gpu_frames()
        .is_some_and(|frames| frames.take_gpu().is_some())
}

/// What the fake is sending the call's connection of Bob's camera: the codec.
async fn sent_codecs() -> Vec<String> {
    let answer = request("GET", "/_control/call-video").await;
    let body = answer.split("\r\n\r\n").nth(1).unwrap_or_default();
    let found = serde_json::from_str::<serde_json::Value>(body).unwrap();
    found["watchers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|watcher| watcher["sending"].as_bool().unwrap_or(false))
        .filter_map(|watcher| watcher["codec"].as_str().map(str::to_owned))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts, ICEBREAK_DISCORD_TEST_SERVER, ICEBREAK_STREAM_WORKER and a GPU"]
async fn a_camera_in_a_call_decodes_on_the_gpu() {
    assert!(
        icebreak_discord_proto::client::test_server().is_some(),
        "set ICEBREAK_DISCORD_TEST_SERVER to the fake Discord"
    );
    // The GPU each pass runs on; without one named, the first with a driver
    // `LIBVA_DRIVER_NAME` names, or nothing to test.
    let required = std::env::var_os("ICEBREAK_TEST_GPU").map(std::path::PathBuf::from);
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    let node = required.clone().or_else(|| {
        icebreak_media_hw::linux::render_nodes()
            .into_iter()
            .find(|node| node.va_driver().is_some() && node.va_driver() == named.as_deref())
            .map(|node| node.path)
    });
    let Some(node) = node else {
        eprintln!("no GPU to decode on; not tested");
        return;
    };
    assert!(
        std::env::var_os("ICEBREAK_STREAM_WORKER").is_some(),
        "set ICEBREAK_STREAM_WORKER to the icebreak binary"
    );
    let _alone = CALLS.lock().await;
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // The window draws on this GPU, and imports any picture it decodes.
    icebreak_media_hw::display::set(icebreak_media_hw::display::Display {
        gpu: true,
        render_node: Some(node.display().to_string()),
        formats: vec![],
    });
    let asked = std::time::Instant::now();
    let decodes = icebreak_media::stream_worker::camera_decodes().await;
    eprintln!(
        "{} decodes {decodes:?}, answered in {:?}",
        node.display(),
        asked.elapsed()
    );
    if !decodes.contains(&Codec::H264) {
        assert!(required.is_none(), "{} decodes no H264", node.display());
        return;
    }
    // The CPU decodes VP8 where the GPU hasn't, and it comes last.
    assert_eq!(decodes.last(), Some(&Codec::Vp8));

    let discord = Discord::start(icebreak_discord_api::token::load().unwrap()).unwrap();
    let mut online = discord.snapshots();
    tokio::time::timeout(
        Duration::from_secs(10),
        online.wait_for(|snapshot| snapshot.status == Status::Online),
    )
    .await
    .expect("the fake Discord answers")
    .unwrap();
    let (commands, mut received) = mpsc::unbounded_channel();
    let (snapshots, mut states) = watch::channel(State::default());
    let mut state = State::default();
    let call = call(
        &discord,
        GUILD,
        LOUNGE,
        &mut state,
        &mut received,
        &snapshots,
        None,
    );
    let steps = async {
        tokio::time::timeout(
            Duration::from_secs(20),
            states.wait_for(|state| state.phase == Phase::Connected),
        )
        .await
        .expect("the call connects")
        .unwrap();
        assert!(control("/_control/camera").await.contains("on"));
        let feed = bobs_feed(&mut states).await;
        // A 320 by 180 tile, which the call asks Bob's camera for.
        feed.show_at(Some((320, 180)));
        let picture = async {
            while !gpu_picture(&feed) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), picture)
            .await
            .expect("Bob's camera reaches the window as a DMA-BUF");
        let first = format!("{:?}", decodes[0]).to_lowercase();
        assert_eq!(
            sent_codecs().await,
            [first],
            "Discord sent the codec the GPU decodes most wanted"
        );
        assert!(!feed.undecodable());

        // A sender that insists on H264 is decoded on the GPU as well.
        camera_off(&mut states).await;
        assert!(control("/_control/camera?codec=h264").await.contains("on"));
        let feed = bobs_feed(&mut states).await;
        feed.show_at(Some((320, 180)));
        let picture = async {
            while !gpu_picture(&feed) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), picture)
            .await
            .expect("an H264 camera reaches the window as a DMA-BUF");
        assert_eq!(sent_codecs().await, ["h264"]);

        // A sender that insists on VP8: the GPU decodes it where it has a
        // decoder (NVIDIA's), the CPU where it hasn't, and the camera shows
        // either way.
        camera_off(&mut states).await;
        assert!(control("/_control/camera?codec=vp8").await.contains("on"));
        let feed = bobs_feed(&mut states).await;
        feed.show_at(Some((320, 180)));
        let on_gpu = icebreak_media::stream_worker::known_gpu_decodes()
            .is_some_and(|known| known.contains(&Codec::Vp8));
        let picture = async {
            loop {
                if on_gpu && gpu_picture(&feed) {
                    return "the GPU";
                }
                if feed
                    .take(|frame| frame.size())
                    .is_some_and(|size| size == (320, 180))
                {
                    return "the CPU";
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let decoder = tokio::time::timeout(Duration::from_secs(20), picture)
            .await
            .expect("a VP8 camera shows");
        eprintln!("VP8 decoded on {decoder}");
        assert_eq!(decoder, if on_gpu { "the GPU" } else { "the CPU" });
        assert_eq!(sent_codecs().await, ["vp8"]);
        assert!(!feed.undecodable());

        // A codec nothing here decodes, VP9 on a GPU without it: the
        // camera's tile says so.
        let vp9 = icebreak_media::stream_worker::known_gpu_decodes()
            .is_some_and(|known| known.contains(&Codec::Vp9));
        if !vp9 {
            camera_off(&mut states).await;
            assert!(control("/_control/camera?codec=vp9").await.contains("on"));
            let feed = bobs_feed(&mut states).await;
            feed.show_at(Some((320, 180)));
            tokio::time::timeout(Duration::from_secs(20), async {
                while !feed.undecodable() {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            })
            .await
            .expect("a VP9 camera is marked undecodable");
        }
        control("/_control/camera?off&codec=").await;
        commands.send(Command::Leave).unwrap();
    };
    tokio::pin!(call);
    tokio::select! {
        ended = &mut call => panic!("the call ended: {ended:?}"),
        () = steps => {}
    }
    call.await.unwrap();
}
