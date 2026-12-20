use super::emoji_topics::reply_snippet_with;
use super::*;

/// Discord serves an animated emoji as a GIF and a still one as a PNG, so
/// the address is what gives Icebreak an animation to draw at all.
#[test]
fn an_animated_emoji_is_asked_for_as_a_gif() {
    let moving = emoji_in("hi <a:party:7>");
    assert!(moving[0].animated);
    assert!(
        moving[0].picture.contains("/emojis/7.gif"),
        "{}",
        moving[0].picture
    );
    let still = emoji_in("hi <:talk:8>");
    assert!(!still[0].animated);
    assert!(
        still[0].picture.contains("/emojis/8.png"),
        "{}",
        still[0].picture
    );
}

#[test]
fn reply_snippets_keep_static_and_animated_custom_emoji_for_the_first_line() {
    let names = icebreak_discord_proto::message::Names::default();
    let (body, emoji) = reply_snippet_with(
        |text| names.render(None, text),
        "**hi** <:AMkiss:123> <a:party:7> `<:code:5>` ||<:secret:9>||\n<:line2:8>",
    );
    // One in code shows its name, as the message's text does.
    assert_eq!(body, "hi :AMkiss: :party: :code: (spoiler)");
    assert_eq!(emoji.len(), 2);
    assert_eq!(emoji[0].text, ":AMkiss:");
    assert_eq!(emoji[0].id, "123");
    assert!(!emoji[0].animated);
    assert!(emoji[0].picture.contains("/emojis/123.png"));
    assert_eq!(emoji[1].text, ":party:");
    assert_eq!(emoji[1].id, "7");
    assert!(emoji[1].animated);
    assert!(emoji[1].picture.contains("/emojis/7.gif"));
}
