use super::*;

#[test]
fn a_gif_without_a_picture_isnt_listed() {
    use icebreak_model::chat::{FavoriteGif, Gif};
    let mut app = in_a_channel();
    let list = ["gone", "slow", "fine"].map(|name| {
        let gif = Gif {
            url: format!("https://klipy.com/gifs/{name}"),
            src: format!("{name}.webp"),
            ..Default::default()
        };
        FavoriteGif::of(&gif, &[])
    });
    let missing = |app: &mut Application, missing: &[&str]| {
        let missing = missing.iter().map(|src| (*src).to_owned()).collect();
        app.apply(Event::Expressions(ExpressionEvent::MissingFavoriteGifs(
            missing,
        )));
    };
    let ended = |app: &mut Application, src: &str, picture: Option<Picture>| {
        app.apply(Event::Expressions(ExpressionEvent::GifPicture {
            url: src.into(),
            picture: picture.map(Arc::new),
        }));
    };
    let shown = |app: &Application| {
        let mut shown: Vec<_> = app
            .state
            .shown_favorite_gifs()
            .iter()
            .map(|gif| gif.src.clone())
            .collect();
        shown.sort();
        shown
    };
    missing(&mut app, &["gone.webp"]);
    app.apply(Event::Expressions(ExpressionEvent::FavoriteGifs(Ok(
        list.to_vec()
    ))));
    app.dispatch(Action::Picker(PickerAction::OpenGifs));
    assert_eq!(shown(&app), ["fine.webp", "slow.webp"]);
    assert_eq!(app.state.favorites_cover().unwrap().src, "slow.webp");
    // They stay among the account's favourites.
    assert_eq!(app.state.favorite_gifs.as_ref().unwrap().len(), 3);

    // One that doesn't come goes, for as long as the picker is open.
    app.dispatch(Action::Picker(PickerAction::GifsShown {
        shown: vec![
            ("slow.webp".into(), 206, 141),
            ("fine.webp".into(), 206, 141),
        ],
        near_end: false,
    }));
    ended(&mut app, "fine.webp", Some(Picture::default()));
    ended(&mut app, "slow.webp", None);
    // A larger picture that doesn't come leaves the one shown.
    ended(&mut app, "fine.webp", None);
    assert_eq!(shown(&app), ["fine.webp"]);
    app.dispatch(Action::Picker(PickerAction::CloseGifs));
    app.dispatch(Action::Picker(PickerAction::OpenGifs));
    assert_eq!(shown(&app), ["fine.webp", "slow.webp"]);

    // One that can be had again is back.
    ended(&mut app, "gone.webp", Some(Picture::default()));
    assert_eq!(shown(&app).len(), 3);
    missing(&mut app, &["gone.webp", "slow.webp"]);
    assert_eq!(shown(&app), ["fine.webp"]);
}
