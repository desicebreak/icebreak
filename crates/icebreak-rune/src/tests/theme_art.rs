//! The pictures an installed theme package puts on the window's panes.

use icebreak_core::themes::{
    install::{Fetched, Themes},
    package::art::ArtSurface,
};

use super::preview;
use crate::window::Window;

fn rect(runtime: &rune::Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

const PIXEL: &[u8] = include_bytes!("art_pixel.png");

/// Installs a theme with a picture on the sidebar and the chat, and
/// chooses it.
fn dressed(runtime: &mut rune::Runtime<Window>) {
    let root = runtime.state.client.root().to_owned();
    let source = root.join("art-source");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("pixel.png"), PIXEL).unwrap();
    std::fs::write(
        source.join("theme.json"),
        r##"{ "theme_api": 1, "id": "com.example.art", "name": "Art", "version": "1.0.0",
          "variants": { "dark": { "base": "yap", "art": { "surfaces": {
            "sidebar": [ { "image": "pixel.png", "fit": "cover", "opacity": 0.5, "dim": 0.2 } ],
            "chat": [ { "image": "pixel.png", "fit": "contain" } ]
          } } } } }"##,
    )
    .unwrap();
    Themes::open(&root)
        .install(&Fetched::local(&source).unwrap())
        .unwrap();
    runtime.state.prefs.set_theme("com.example.art");
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn an_installed_themes_pictures_sit_under_the_panes_content() {
    let mut runtime = preview();
    assert!(runtime.state.art.surfaces().is_empty(), "no theme, no art");
    assert!(runtime.find("art/sidebar").is_none());
    dressed(&mut runtime);
    assert_eq!(
        runtime.state.art.surfaces(),
        [ArtSurface::Sidebar, ArtSurface::Chat]
    );
    assert_eq!(
        rect(&runtime, "art/sidebar"),
        rect(&runtime, "sidebar"),
        "it fills its pane"
    );
    assert!(runtime.find("art/chat").is_some());
    assert!(
        runtime.find("art/rail").is_none(),
        "only what the theme gave"
    );
    assert!(runtime.find("row").is_some(), "the content is still drawn");
}

#[test]
fn choosing_another_theme_takes_the_pictures_away() {
    let mut runtime = preview();
    dressed(&mut runtime);
    runtime.state.prefs.set_theme("yap");
    runtime.invalidate();
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(runtime.state.art.surfaces().is_empty());
    assert!(runtime.find("art/sidebar").is_none());
}
