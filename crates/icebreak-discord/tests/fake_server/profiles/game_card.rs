use super::*;
use icebreak_discord_proto::widgets;
use icebreak_model::chat::GameCardUnder;
use serde_json::json;

/// A game's widget on a board, filled in with what the game keeps of them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn fills_in_a_games_card_on_a_board() {
    let fixture = Fixture::start("fills_in_a_games_card_on_a_board").await;
    let profile = json!({"widgets": [
        {"id": "1", "data": {"type": "application", "application_id": "1600000000000000200"}},
        {"id": "2", "data": {"type": "application", "application_id": "404"}},
    ]});
    let mut board = widgets::parse(&profile);
    fixture.discord.name_widgets(&fixture.bob, &mut board).await;
    assert_eq!(board[0].title, "Starfield Outpost");
    let card = board[0].card.as_ref().expect("the game's card");
    assert_eq!(card.title.as_deref(), Some("Bass Bob"));
    assert_eq!(card.subtitles, ["Server: Americas / Europe"]);
    assert!(card.icon.is_some() && card.picture.is_some());
    let GameCardUnder::Stats(stats) = &card.under else {
        panic!("{:?}", card.under);
    };
    let said: Vec<_> = stats.iter().map(|stat| stat.value.as_str()).collect();
    assert_eq!(said, ["56", "1,024", "55", "2026-01-22", "12", "212h 30m"]);
    // One whose app says nothing keeps its line.
    assert_eq!(
        (board[1].title.as_str(), &board[1].card),
        ("Application", &None)
    );
}
