use super::*;

fn art(json: &str) -> Result<Art, Error> {
    let mut art = Art::default();
    let mut notes = Vec::new();
    read_art(
        &serde_json::from_str(json).unwrap(),
        "art",
        &mut art,
        &mut notes,
    )?;
    Ok(art)
}

#[test]
fn a_keys_pictures_are_kept_at_twice_its_size_and_no_bigger_than_the_largest_key() {
    assert_eq!(key_picture(Some((38.0, 40.5))), (76, 81));
    assert_eq!(key_picture(None), (192, 192));
    assert!(art(r#"{ "keys": { "gif": { "image": "a.png", "size": [97, 40] } } }"#).is_err());
}

#[test]
fn composer_keys_name_their_buttons_and_pictures() {
    let read = art(
        r#"{ "keys": {
                "gif": { "image": "art/key-orange.webp", "pressed": "art/key-orange-down.webp", "travel": 3 },
                "emoji": { "image": "art/key-pink.webp", "size": [38, 40] }
            } }"#,
    )
    .unwrap();
    let gif = &read.keys[&KeySlot::Gif];
    assert_eq!(gif.pressed, Some(PathBuf::from("art/key-orange-down.webp")));
    assert_eq!(gif.travel, 3.0);
    let emoji = &read.keys[&KeySlot::Emoji];
    assert_eq!(
        (emoji.pressed.clone(), emoji.size, emoji.travel),
        (None, Some((38.0, 40.0)), 2.0)
    );
    assert!(
        read.files()
            .contains(&PathBuf::from("art/key-orange-down.webp"))
    );
    assert!(art(r#"{ "keys": { "gif": { "pressed": "art/a.webp" } } }"#).is_err());
    assert!(art(r#"{ "keys": { "gif": { "image": "art/a.webp", "travel": 9 } } }"#).is_err());
    assert!(
        art(r#"{ "keys": { "send": { "image": "art/a.webp" } } }"#)
            .unwrap()
            .keys
            .is_empty()
    );
}

#[test]
fn surfaces_take_one_layer_or_a_list() {
    let art = art(
        r##"{ "surfaces": {
                "window": [{ "image": "art/sky.jpg" }, { "image": "art/clouds.png", "fit": "tile", "drift": [12, 0] }],
                "chat": { "texture": "paper", "opacity": 0.3, "blend": "multiply", "colour": "#8a6" }
            } }"##,
    )
    .unwrap();
    assert_eq!(art.surfaces[&ArtSurface::Window].len(), 2);
    assert!(art.surfaces[&ArtSurface::Window][1].moves());
    let chat = &art.surfaces[&ArtSurface::Chat][0];
    assert_eq!(chat.fit, Fit::Tile);
    assert_eq!(chat.blend, Blend::Multiply);
    assert_eq!(
        art.files(),
        vec![
            PathBuf::from("art/sky.jpg"),
            PathBuf::from("art/clouds.png")
        ]
    );
    assert_eq!(art.moving(), (1, 0));
}

#[test]
fn the_account_panel_is_still_read_by_its_first_name() {
    let art = art(
        r#"{ "surfaces": { "panel": { "texture": "grain" } }, "glass": { "surfaces": ["panel", "chat"] } }"#,
    )
    .unwrap();
    assert!(art.surfaces.contains_key(&ArtSurface::Account));
    assert_eq!(
        art.glass.unwrap().surfaces,
        vec![ArtSurface::Account, ArtSurface::Chat]
    );
    assert_eq!(ArtSurface::Account.ground(), "account");
}

#[test]
fn urls_and_bad_values_are_refused() {
    assert!(art(r#"{ "surfaces": { "chat": { "image": "https://x.test/a.png" } } }"#).is_err());
    assert!(art(r#"{ "surfaces": { "chat": { "image": "a.png", "opacity": 2 } } }"#).is_err());
    assert!(
        art(r#"{ "surfaces": { "chat": { "image": "a.png", "texture": "paper" } } }"#).is_err()
    );
    assert!(art(r#"{ "glass": { "surfaces": ["window"] } }"#).is_err());
    assert!(art(r#"{ "events": { "click": "stamp" } }"#).is_err());
}

#[test]
fn moving_overlays_and_ambient_particles_are_heavy() {
    let art = art(
        r#"{ "overlays": [{ "kind": "scanlines" }, { "kind": "band" }, { "kind": "grain", "period": 120, "heavy": false }],
                 "particles": [{ "preset": "dust" }, { "preset": "bubbles", "on": "message.sent" }] }"#,
    )
    .unwrap();
    assert!(!art.overlays[0].heavy && art.overlays[1].heavy && !art.overlays[2].heavy);
    assert_eq!(art.moving(), (3, 2));
    assert_eq!(art.particles[1].on, Trigger::MessageSent);
}

#[test]
fn the_surfaces_settings_embeds_code_rows_and_over_a_card() {
    let art = art(r##"{ "surfaces": {
                    "settings": { "texture": "noise" }, "embed": { "texture": "grain" },
                    "code": { "texture": "paper" }, "row-selected": { "texture": "kraft" },
                    "card_over": { "image": "art/gloss.png", "opacity": 0.4 } },
                 "glass": { "surfaces": ["settings", "embed", "code", "row-selected"],
                            "rim": { "colour": "#0E4C8A", "width": 1.5 } } }"##)
    .unwrap();
    assert_eq!(art.surfaces.len(), 5);
    assert!(ArtSurface::CardOver.over() && !ArtSurface::Settings.over());
    assert_eq!(ArtSurface::RowSelected.ground(), "row-selected");
    let glass = art.glass.unwrap();
    assert_eq!(glass.surfaces.len(), 4);
    assert_eq!(glass.rim, Some((0xff0e_4c8a, 1.5)));
    // Over the card's content, it can't be glass.
    assert!(art_err(r#"{ "glass": { "surfaces": ["card_over"] } }"#));
    assert!(art_err(r##"{ "glass": { "rim": { "width": 1 } } }"##));
}

#[test]
fn particles_say_where_they_start_and_which_side_they_fly() {
    let art = art(r#"{ "particles": [
                { "preset": "bubbles", "on": "message.sent", "z": "under" },
                { "preset": "sparkles", "on": "theme.applied", "from": "apply-button" },
                { "preset": "dust" } ] }"#)
    .unwrap();
    assert_eq!(art.particles[0].from, Emitter::Composer);
    assert_eq!(art.particles[0].z, Depth::Under);
    assert_eq!(art.particles[1].from, Emitter::ApplyButton);
    assert_eq!(art.particles[1].z, Depth::Over);
    assert_eq!(art.particles[2].from, Emitter::Window);
    assert!(art_err(
        r#"{ "particles": [{ "preset": "dust", "from": "sky" }] }"#
    ));
    assert!(art_err(
        r#"{ "particles": [{ "preset": "dust", "z": "middle" }] }"#
    ));
}

fn art_err(json: &str) -> bool {
    art(json).is_err()
}

#[test]
fn events_and_text() {
    let art = art(
        r##"{ "events": { "click": "ripple", "select": { "effect": "highlighter", "colour": "#ff0" }, "hover": "none" },
                 "text": { "names": { "outline": { "width": 1, "colour": "#000" }, "glow": { "colour": "#f0f" } } } }"##,
    )
    .unwrap();
    assert_eq!(art.events.len(), 2);
    assert_eq!(art.events[&EventSlot::Select].colour, 0xffff_ff00);
    let names = &art.text[&TextRole::Names];
    assert_eq!(names.outline, Some((1.0, 0xff00_0000)));
    assert_eq!(names.glow.map(|glow| glow.1), Some(4.0));
}

#[test]
fn a_name_under_the_pointer_decrypts() {
    let hover =
        art(r#"{ "events": { "name_hover": { "effect": "decrypt", "duration": 600 } } }"#).unwrap();
    assert_eq!(hover.events[&EventSlot::NameHover].duration, 600.0);
    assert!(art(r#"{ "events": { "name_hover": "ripple" } }"#).is_err());
    assert!(art(r#"{ "events": { "click": "decrypt" } }"#).is_err());
}
