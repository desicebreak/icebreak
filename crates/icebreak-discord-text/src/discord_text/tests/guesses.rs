//! Channels loaded ahead of a click: how many at once, and what they may
//! take the place of.

use super::*;
use crate::discord_text::{
    channels::Channels,
    guesses::{GUESSES, Guess},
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
    for channel in 100..104 {
        let mut guessed = OpenChannel::new(&room(channel)).unwrap();
        guessed.prefetched = true;
        channels.keep(Some(guessed));
    }
    assert!((0..visited).all(|channel| channels.get_mut(&room(channel)).is_some()));
    assert_eq!(channels.recent.len(), KEPT_CHANNELS + GUESSES);
    assert!(channels.get_mut(&room(103)).is_some(), "the latest stay");
    assert!(channels.get_mut(&room(101)).is_none());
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
