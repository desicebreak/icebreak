//! A watched stream's picture placed against its sound by the sender reports.

use icebreak_discord_voice_net::{
    av_timing::{LatePictures, StreamClocks},
    stream_connection::ReceivedSound,
};

use super::*;

/// How far, in milliseconds, each of the next `count` pictures is from the
/// sound, taking each sound frame as audible the moment it came.
fn skews(
    receiver: &StreamReceiver,
    sounds: &std::sync::mpsc::Receiver<ReceivedSound>,
    clocks: &StreamClocks,
    count: usize,
) -> Vec<i64> {
    let deadline = std::time::Instant::now() + WAIT;
    let mut skews = vec![];
    while skews.len() < count {
        assert!(
            std::time::Instant::now() < deadline,
            "only {skews:?} known: {:?}",
            receiver.link()
        );
        let frame = receiver.next(Duration::from_millis(100));
        for sound in sounds.try_iter() {
            // 20 ms of samples, heard up to its end.
            clocks.heard(sound.ssrc, sound.timestamp.wrapping_add(960), sound.arrived);
        }
        let skew = frame
            .and_then(|frame| clocks.skew(frame.ssrc, frame.timestamp, std::time::Instant::now()));
        skews.extend(skew.map(|skew| skew / 1000));
    }
    skews
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_watched_stream_that_lags_its_sound_is_seen_to() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        lounge,
        bob,
        ..
    } = Fixture::start("a_watched_stream_that_lags_its_sound_is_seen_to").await;
    let assigned = discord.join(&guild, &lounge).await.unwrap();
    let _call = timeout(
        WAIT,
        Call::connect(&assigned, &guild, &lounge, Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to voice")
    .unwrap();
    let watched = discord
        .watch(&stream::key(&guild, &lounge, &bob))
        .await
        .unwrap();
    let mut receiver = StreamReceiver::start(watched, vec![Codec::H264]).unwrap();
    let sounds = receiver.take_sounds().unwrap();
    let clocks = receiver.clocks();

    let in_step = skews(&receiver, &sounds, &clocks, 5);
    assert!(
        in_step.iter().all(|skew| skew.abs() < 300),
        "the fake's picture and sound are in step: {in_step:?}"
    );

    // Its reports now say the pictures were taken a second before the sound
    // they come with: the next report on, each is late enough to drop.
    post_control(server, "/_control/stream-lag?ms=1000", "");
    let deadline = std::time::Instant::now() + WAIT;
    let lagging = loop {
        let skew = skews(&receiver, &sounds, &clocks, 1)[0];
        if skew < -500 {
            break skew;
        }
        assert!(std::time::Instant::now() < deadline, "still {skew} ms");
    };
    assert!((-1_300..-700).contains(&lagging), "{lagging}");
    assert!(LatePictures::default().drops(Some(lagging * 1000), std::time::Instant::now()));
}
