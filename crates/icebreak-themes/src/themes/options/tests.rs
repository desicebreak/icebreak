use super::*;
use serde_json::json;

const LAYERS: [&str; 4] = ["art", "layout", "type", "colours"];

fn options(value: Value) -> Result<Vec<ThemeOption>, Error> {
    read_options(value.get("options"), value.get("sets"), &LAYERS)
}

#[test]
fn option_and_choice_labels_refuse_turned_or_hidden_text() {
    let toggle = |label: &str, description: &str| {
        options(json!({ "options": [
            { "id": "grain", "label": label, "description": description, "kind": "toggle",
              "off": { "art.overlays.grain": null } }
        ]}))
    };
    assert!(toggle("Film grain", "Speckles.").is_ok());
    let error = toggle("Film\u{202e}grain", "").unwrap_err();
    assert!(error.0.contains("options.grain.label"), "{error}");
    let error = toggle("Film grain", "Two\nlines").unwrap_err();
    assert!(error.0.contains("options.grain.description"), "{error}");
    let error = options(json!({ "options": [
        { "id": "tone", "label": "Tone", "kind": "choice", "choices": [
            { "value": "warm", "label": "Warm", "set": { "colours.chat": "#201010" } },
            { "value": "cold", "label": "Co\u{200b}ld", "set": { "colours.chat": "#101020" } }
        ]}
    ]}))
    .unwrap_err();
    assert!(error.0.contains("choices[1].label"), "{error}");
}

#[test]
fn a_toggle_takes_an_overlay_away_by_its_kind() {
    let read = options(json!({ "options": [
        { "id": "grain", "label": "Film grain", "kind": "toggle", "default": true,
          "off": { "art.overlays.grain": null } }
    ]}))
    .unwrap();
    let mut shared = json!({ "art": { "overlays": [
        { "kind": "vignette" }, { "kind": "grain", "opacity": 0.1 }
    ]}});
    let mut choices = Choices::new();
    apply(&overrides(&read, &choices), &mut shared, &mut []).unwrap();
    assert_eq!(shared["art"]["overlays"].as_array().unwrap().len(), 2);
    choices.insert("grain".into(), Value::Bool(false));
    apply(&overrides(&read, &choices), &mut shared, &mut []).unwrap();
    assert_eq!(shared["art"]["overlays"], json!([{ "kind": "vignette" }]));
}

#[test]
fn a_choice_uses_named_sets_and_sets_where_the_parent_is() {
    let read = options(json!({
        "sets": { "cards": { "layout.messages": "cards" } },
        "options": [{ "id": "messages", "label": "Messages", "kind": "choice",
            "default": "bubbles",
            "choices": [{ "value": "bubbles", "label": "Bubbles" },
                        { "value": "cards", "label": "Cards", "set": "cards" }] }]
    }))
    .unwrap();
    let mut shared = json!({ "colours": {} });
    let mut dark = json!({ "base": "yap", "layout": { "rail": "left" } });
    let mut choices = Choices::new();
    choices.insert("messages".into(), json!("cards"));
    apply(
        &overrides(&read, &choices),
        &mut shared,
        &mut [("dark", Some(&mut dark)), ("light", None)],
    )
    .unwrap();
    // The dark variant has a layout, so it changes there, not at the top.
    assert_eq!(dark["layout"]["messages"], "cards");
    assert!(shared.get("layout").is_none());
}

#[test]
fn a_field_neither_has_is_made_at_the_top_level() {
    let mut shared = json!({});
    apply(
        &vec![("layout.rail".to_owned(), json!("right"))],
        &mut shared,
        &mut [],
    )
    .unwrap();
    assert_eq!(shared, json!({ "layout": { "rail": "right" } }));
}

#[test]
fn taking_away_what_isnt_there_fails() {
    let mut shared = json!({ "art": {} });
    let error = apply(
        &vec![("art.overlays.grain".to_owned(), Value::Null)],
        &mut shared,
        &mut [],
    )
    .unwrap_err();
    assert!(error.0.contains("art.overlays.grain"), "{error}");
}

#[test]
fn a_slider_writes_its_number_into_a_listed_item_on_its_steps() {
    let read = options(json!({ "options": [
        { "id": "grain", "label": "Grain", "kind": "slider", "min": 0, "max": 0.2,
          "step": 0.01, "default": 0.08, "paths": ["art.overlays.grain.opacity"] }
    ]}))
    .unwrap();
    let mut choices = Choices::new();
    choices.insert("grain".into(), json!(0.123));
    assert_eq!(read[0].value(&choices), json!(0.12));
    let mut shared = json!({ "art": { "overlays": [{ "kind": "grain", "opacity": 0.08 }] } });
    apply(&overrides(&read, &choices), &mut shared, &mut []).unwrap();
    assert_eq!(shared["art"]["overlays"][0]["opacity"], json!(0.12));
}

#[test]
fn a_dotted_key_is_found_as_written() {
    let mut shared = json!({ "effects": { "channel.name": "decrypt" } });
    apply(
        &vec![("effects.channel.name".to_owned(), Value::Null)],
        &mut shared,
        &mut [],
    )
    .unwrap();
    assert_eq!(shared, json!({ "effects": {} }));
}

#[test]
fn a_variant_path_changes_only_that_variant() {
    let mut shared = json!({ "colours": { "chat": "#000000" } });
    let mut dark = json!({ "base": "yap" });
    apply(
        &vec![("variants.dark.colours.chat".to_owned(), json!("#111111"))],
        &mut shared,
        &mut [("dark", Some(&mut dark))],
    )
    .unwrap();
    assert_eq!(dark["colours"]["chat"], "#111111");
    assert_eq!(shared["colours"]["chat"], "#000000");
}

#[test]
fn bad_options_are_refused_naming_the_place() {
    for (value, says) in [
        (
            json!({ "options": [{ "id": "Grain", "label": "x", "kind": "toggle", "off": {} }] }),
            "id",
        ),
        (
            json!({ "options": [{ "id": "a", "label": "x", "kind": "toggle" }] }),
            "changes nothing",
        ),
        (
            json!({ "options": [{ "id": "a", "label": "x", "kind": "toggle", "off": { "secret.x": 1 } }] }),
            "layers",
        ),
        (
            json!({ "options": [{ "id": "a", "label": "x", "kind": "choice", "choices": [{ "value": "b", "label": "B" }] }] }),
            "2 to",
        ),
        (
            json!({ "options": [{ "id": "a", "label": "x", "kind": "toggle", "off": "nope" }] }),
            "set \"nope\"",
        ),
        (
            json!({ "options": [{ "id": "a", "label": "x", "kind": "slider", "min": 1, "max": 0, "paths": ["art.x"] }] }),
            "min",
        ),
        (
            json!({ "options": [{ "id": "a", "label": "x", "kind": "dial" }] }),
            "kind",
        ),
    ] {
        let error = options(value).unwrap_err();
        assert!(error.0.contains(says), "{error} should say {says}");
    }
}

#[test]
fn a_hue_keeps_lightness_and_applies_only_when_its_preset_is_chosen() {
    let read = options(json!({ "options": [
        { "id": "phosphor", "label": "Phosphor", "kind": "choice", "default": "p1",
          "choices": [{ "value": "p1", "label": "P1", "set": { "colours.accent": "#33ff66" } },
                      { "value": "custom", "label": "Custom" }] },
        { "id": "hue", "label": "Hue", "kind": "hue", "default": 200,
          "when": { "phosphor": "custom" },
          "colours": { "accent": { "l": 0.8, "c": 0.15 },
                       "art.glow.colour": { "l": 0.7, "c": 0.3, "alpha": 0.5 } } }
    ]}))
    .unwrap();
    let mut choices = Choices::new();
    assert!(!read[1].active(&read, &choices));
    assert_eq!(overrides(&read, &choices).len(), 1, "only P1's set");
    choices.insert("phosphor".into(), json!("custom"));
    let made = overrides(&read, &choices);
    assert_eq!(made[0].0, "colours.accent");
    assert_eq!(made[1].0, "art.glow.colour");
    assert!(made[1].1.as_str().unwrap().ends_with("80"), "{:?}", made[1]);
    // OKLCH white and black, and a colour turned around the wheel
    // keeping about the same luminance.
    assert_eq!(oklch(1.0, 0.0, 0.0), [255, 255, 255]);
    assert_eq!(oklch(0.0, 0.0, 0.0), [0, 0, 0]);
    let luminance = |[r, g, b]: [u8; 3]| {
        let linear = |channel: u8| (f64::from(channel) / 255.0).powf(2.2);
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    };
    let (red, blue) = (oklch(0.8, 0.12, 30.0), oklch(0.8, 0.12, 250.0));
    assert!(
        (luminance(red) - luminance(blue)).abs() < 0.05,
        "{red:?} {blue:?}"
    );
    // Checked every 30 degrees, with its preset chosen.
    let tried: Vec<String> = combinations(&read)
        .into_iter()
        .map(|(phrase, _)| phrase)
        .collect();
    assert!(
        tried.contains(&"with \"Hue\" 90° and \"Phosphor\" Custom".to_owned()),
        "{tried:?}"
    );
    // The defaults, Custom, then the hue at its default and 12 more.
    assert_eq!(tried.len(), 1 + 1 + 13);
}

#[test]
fn icebreaks_own_options_change_no_field_and_arent_tried() {
    assert!(combinations(&[sounds_option(), mode_option()]).len() == 1);
    let sounds = sounds_option();
    assert_eq!(sounds.default_value(), json!(100.0));
    let mut choices = Choices::new();
    choices.insert(SOUNDS.into(), json!(42));
    assert_eq!(sounds.value(&choices), json!(40.0), "on its 5% steps");
}

#[test]
fn combinations_flip_one_option_at_a_time() {
    let read = options(json!({ "options": [
        { "id": "grain", "label": "Grain", "kind": "toggle", "off": { "art.x": null } },
        { "id": "side", "label": "Side", "kind": "choice", "choices": [
            { "value": "left", "label": "Left" }, { "value": "right", "label": "Right", "set": { "layout.rail": "right" } },
            { "value": "top", "label": "Top", "set": { "layout.rail": "top" } }] }
    ]}))
    .unwrap();
    let phrases: Vec<String> = combinations(&read)
        .into_iter()
        .map(|(phrase, _)| phrase)
        .collect();
    assert_eq!(
        phrases,
        [
            "",
            "with \"Grain\" off",
            "with \"Side\" Right",
            "with \"Side\" Top"
        ]
    );
}
