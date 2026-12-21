//! Tests of the chat module.

use icebreak_model::chat::*;
use icebreak_protocol::chat::*;

#[test]
fn room_changes_reach_every_network_and_the_rest_their_own() {
    let (matrix, discord) = ("!room:test".to_owned(), "discord:10:21".to_owned());
    let send = |room: &String| Command::Send {
        room: room.clone(),
        body: "hi".into(),
        reply: None,
        options: Default::default(),
        files: vec![],
    };
    let forward = |room: &String, target: &String| Command::Forward {
        request: 1,
        room: room.clone(),
        item: "1".into(),
        target: target.clone(),
        note: None,
        silent: false,
    };
    for (command, route) in [
        (Command::Open(matrix.clone()), Route::Every),
        (Command::Open(discord.clone()), Route::Every),
        (Command::CloseRoom, Route::Every),
        (send(&matrix), Route::Matrix),
        (send(&discord), Route::Discord),
        (Command::Earlier(discord.clone()), Route::Discord),
        (Command::Later(matrix.clone()), Route::Matrix),
        (
            Command::Around {
                room: discord.clone(),
                item: "d:1".into(),
            },
            Route::Discord,
        ),
        (Command::Present(matrix.clone()), Route::Matrix),
        (
            Command::VisibleMessages {
                room: matrix.clone(),
                items: vec![],
                at_end: false,
            },
            Route::Matrix,
        ),
        (
            Command::VisibleMessages {
                room: discord.clone(),
                items: vec![],
                at_end: false,
            },
            Route::Discord,
        ),
        (forward(&matrix, &matrix), Route::Matrix),
        (forward(&matrix, &discord), Route::Discord),
        (forward(&discord, &matrix), Route::Discord),
        (
            Command::MarkRead {
                room: discord.clone(),
                sync: true,
            },
            Route::Discord,
        ),
        (
            Command::MarkRead {
                room: matrix.clone(),
                sync: true,
            },
            Route::Matrix,
        ),
        (
            Command::Voice(icebreak_model::voice::Command::Leave),
            Route::Voice,
        ),
        (Command::Logout, Route::Matrix),
    ] {
        assert_eq!(command.route(), route);
    }
}

#[test]
fn sends_custom_emoji_in_discords_form() {
    let emoji = |name: &str, id: &str, animated| CustomEmoji {
        usable: true,
        text: format!(":{name}:"),
        id: id.into(),
        animated,
        picture: String::new(),
    };
    let usable = [
        emoji("pog", "5", false),
        emoji("party", "6", true),
        emoji("pog", "7", false),
    ];
    assert_eq!(
        wire_emoji(
            "gg :pog: :party::pog: `:pog:` <:pog:5> :nope: 10:30:45",
            &usable
        ),
        "gg <:pog:5> <a:party:6><:pog:5> `:pog:` <:pog:5> :nope: 10:30:45"
    );
}

#[test]
fn notification_text_keeps_lines_and_cuts_long_messages() {
    assert_eq!(
        notification_text("**Bold** start\n\n- one\n- `two`"),
        "Bold start\none\ntwo"
    );
    let long = "word ".repeat(100);
    let text = notification_text(&long);
    assert!(text.ends_with('…') && text.chars().count() <= 301);
}

#[test]
fn reply_snippets_are_the_first_line_without_markdown() {
    assert_eq!(
        plain_snippet(
            "Welcome to **Icebreak**, with `code` and a [link](https://matrix.org)\nsecond line"
        ),
        "Welcome to Icebreak, with code and a link"
    );
    assert_eq!(plain_snippet("plain"), "plain");
    assert_eq!(plain_snippet(""), "");
}
