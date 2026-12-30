//! The star on a GIF in a message.

use std::sync::Arc;

use icebreak_model::chat::{Attachment, ChatMessage, Gif, Placement};
use rune::Runtime;

use super::{press, preview_on_discord};
use crate::window::Window;

fn last(runtime: &mut Runtime<Window>) -> &mut ChatMessage {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.last_mut().expect("preview has messages"))
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn picture(name: &str, placement: Placement) -> Attachment {
    Attachment {
        name: name.into(),
        size: Some(10),
        image: true,
        dimensions: Some((400, 300)),
        preview: None,
        preview_failed: false,
        placement,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: Some(Arc::from("https://example.invalid/picture.png")),
        description: None,
    }
}

#[test]
fn a_gif_has_a_star_that_keeps_it() {
    let mut runtime = preview_on_discord();
    let url = "https://example.invalid/view/cat";
    runtime.state.client.app.state.favorite_gifs = Some(Vec::new());
    let message = last(&mut runtime);
    let mut still = picture("still.png", Placement::Message);
    still.gif = None;
    let mut gif = picture("cat.gif", Placement::Message);
    gif.gif = Some(Gif {
        url: url.into(),
        src: "https://example.invalid/cat.gif".into(),
        gif_src: "https://example.invalid/cat.gif".into(),
        width: 400,
        height: 300,
        ..Gif::default()
    });
    message.attachments = vec![still, gif];
    let item = message.item.clone();
    settle(&mut runtime);
    assert!(runtime.find(&format!("gif-star/{item}/0")).is_none());
    let star = format!("gif-star/{item}/1");
    press(&mut runtime, &star);
    assert!(runtime.state.client.state().is_favorite_gif(url));
    press(&mut runtime, &star);
    assert!(!runtime.state.client.state().is_favorite_gif(url));
}
