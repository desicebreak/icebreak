//! Channels loaded ahead of a click: how many at once, and what they may
//! take the place of.

use super::*;
use crate::discord_text::{
    channels::Channels,
    guesses::{GUESSES, Guess},
    in_view::IN_VIEW,
};
use icebreak_model::chat::KEPT_CHANNELS;

fn room(channel: u64) -> String {
    format!("discord:10:{channel}")
}

fn at(channel: u64) -> Guess {
    Guess {
        room: room(channel),
        read: None,
    }
}

#[test]
fn guesses_take_no_place_of_a_channel_visited() {
    let mut channels = Channels::default();
    let visited = KEPT_CHANNELS as u64;
    for channel in 0..visited {
        channels.open = OpenChannel::new(&room(channel));
        channels.close();
    }
    let places = (GUESSES + IN_VIEW) as u64;
    for channel in 100..=100 + places {
        let mut guessed = OpenChannel::new(&room(channel)).unwrap();
        guessed.prefetched = true;
        channels.keep(Some(guessed));
    }
    assert!((0..visited).all(|channel| channels.get_mut(&room(channel)).is_some()));
    assert_eq!(channels.recent.len(), KEPT_CHANNELS + GUESSES + IN_VIEW);
    assert!(channels.get_mut(&room(101)).is_some(), "the latest stay");
    assert!(channels.get_mut(&room(100)).is_none());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn few_guesses_load_at_once_and_a_press_waits_for_none() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let asked = |channels: &mut Channels, channel: u64| {
        channels
            .get_mut(&room(channel))
            .is_some_and(|channel| channel.asked())
    };
    for channel in 1..=4 {
        channels.guess(at(channel), false, &discord, &done);
    }
    assert!(asked(&mut channels, 1) && asked(&mut channels, 2));
    assert!(!asked(&mut channels, 3) && !asked(&mut channels, 4));
    channels.guess(at(5), true, &discord, &done);
    assert!(asked(&mut channels, 5), "pressed, it waits for nothing");

    // The latest pointed at goes next, and those passed on the way never.
    channels.guess(at(6), false, &discord, &done);
    channels.guess(at(7), false, &discord, &done);
    let (events, _received) = tokio::sync::mpsc::unbounded_channel();
    while asked(&mut channels, 1) && asked(&mut channels, 2) {
        let came = finished.recv().await.unwrap();
        super::finished(came, Some(&discord), &mut channels, &done, &events);
        channels.next_guess(&discord, &done);
    }
    assert!(asked(&mut channels, 7));
    assert!(!asked(&mut channels, 6));
}

/// The servers the last session to connect subscribed to.
async fn subscribed() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let server = icebreak_discord_proto::client::test_server().unwrap();
    let address = server.trim_start_matches("http://").trim_end_matches('/');
    let mut control = tokio::net::TcpStream::connect(address).await.unwrap();
    let request = format!(
        "GET /_control/subscribed HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n"
    );
    control.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    control.read_to_string(&mut answer).await.unwrap();
    answer
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_channel_loaded_ahead_has_its_server_send_what_comes_after() {
    let discord = fake_discord().await;
    let (done, _finished) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    assert!(!subscribed().await.contains(FAKE_GUILD));
    let general = Guess {
        room: discord::room_id(FAKE_GUILD, FAKE_GENERAL),
        read: None,
    };
    channels.guess(general, false, &discord, &done);
    tokio::time::timeout(Duration::from_secs(5), async {
        while !subscribed().await.contains(FAKE_GUILD) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("Discord is asked for the server's messages");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn what_is_in_view_loads_one_at_a_time_once_the_list_settles() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, _received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let asked = |channels: &mut Channels, channel: u64| {
        channels
            .get_mut(&room(channel))
            .is_some_and(|channel| channel.asked())
    };
    channels.see(vec![at(1), at(2)]);
    channels.next_guess(&discord, &done);
    assert!(!asked(&mut channels, 1), "it may still be scrolling");
    // Scrolled on: what went by never loads.
    channels.see(vec![at(3), at(4)]);
    channels.in_view.wait().await;
    channels.next_guess(&discord, &done);
    assert!(asked(&mut channels, 3));
    assert!(!asked(&mut channels, 4));
    // It leaves the places of what's pointed at.
    channels.guess(at(5), false, &discord, &done);
    channels.guess(at(6), false, &discord, &done);
    assert!(asked(&mut channels, 5) && asked(&mut channels, 6));
    while !asked(&mut channels, 4) {
        let came = finished.recv().await.unwrap();
        super::finished(came, Some(&discord), &mut channels, &done, &events);
        channels.next_guess(&discord, &done);
    }
    assert!(!asked(&mut channels, 5) && !asked(&mut channels, 6));
    assert!(!asked(&mut channels, 1) && !asked(&mut channels, 2));
}
