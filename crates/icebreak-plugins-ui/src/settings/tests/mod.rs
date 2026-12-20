use super::*;

use serde_json::json;

mod a_slider_in_whole_steps;

fn schema(json: Json) -> Result<Schema, String> {
    Schema::parse(&json)
}

fn refused(json: Json) -> String {
    schema(json).unwrap_err()
}

fn word_filter() -> Schema {
    schema(json!([
        { "key": "enabled_here", "type": "bool", "label": "Filter in DMs", "default": true },
        { "key": "mode", "type": "select", "label": "What to do", "default": "replace",
          "options": [{ "value": "hide", "label": "Hide the message" }, { "value": "replace", "label": "Replace the word" }] },
        { "key": "replacement", "type": "string", "label": "Replacement", "default": "***",
          "max_length": 8, "pattern": "[*#!]+", "pattern_message": "Use *, # or !.",
          "when": { "show": { "setting": "mode", "is": "replace" } } },
        { "key": "strength", "type": "slider", "label": "Blur", "min": 0, "max": 1, "step": 0.25, "default": 0.5 },
        { "key": "ratio", "type": "number", "label": "Ratio", "min": 0.5, "step": 0.5, "default": 1.5 },
        { "key": "shortest", "type": "integer", "label": "Shortest word", "min": 1, "max": 20, "default": 3,
          "when": { "enable": { "setting": "enabled_here", "is": true } } },
        { "key": "words", "type": "list", "label": "Words", "max_rows": 3,
          "fields": [
            { "key": "word", "type": "string", "label": "Word", "pattern": "\\S+" },
            { "key": "with", "type": "string", "label": "Replace with" },
            { "key": "whole", "type": "bool", "label": "Whole word", "default": true }
          ],
          "default": [{ "word": "heck", "with": "h*ck" }] },
        { "key": "preview", "type": "widget", "label": "Preview",
          "when": { "show": { "setting": "words", "empty": false } } }
    ]))
    .unwrap()
}

#[test]
fn the_new_kinds_read_check_and_write() {
    let schema = schema(json!([
        { "key": "look", "type": "heading", "label": "Look", "description": "How it shows." },
        { "key": "accent", "type": "color", "label": "Accent", "default": "#5865f2" },
        { "key": "server", "type": "server", "label": "Server" },
        { "key": "people", "type": "person", "label": "People", "multiple": true,
          "default": ["1", "2"] },
        { "key": "note", "type": "text", "label": "Note", "max_length": 100 },
        { "key": "token", "type": "string", "label": "Token", "secret": true },
        { "key": "old_mode", "type": "bool", "label": "Old mode", "hidden": true },
        { "key": "only_people", "type": "bool", "label": "Only them",
          "when": { "show": { "setting": "people", "empty": false } } }
    ]))
    .expect("a schema");
    let defaults = schema.defaults();
    assert_eq!(defaults.get("look"), None, "a heading holds nothing");
    assert_eq!(defaults.get("accent"), Some(&Value::Text("#5865f2".into())));
    assert_eq!(defaults.get("server"), Some(&Value::Text(String::new())));
    assert_eq!(
        defaults.get("people"),
        Some(&Value::Many(vec!["1".into(), "2".into()]))
    );
    assert!(
        schema
            .setting("old_mode")
            .is_some_and(|setting| setting.hidden)
    );
    assert!(matches!(&schema.setting("token").unwrap().kind, Kind::String(text) if text.secret));
    let mut form = Form::new(Arc::new(schema.clone()), defaults);
    for (key, typed, wanted) in [
        ("accent", "#abc", Some(Value::Text("#abc".into()))),
        ("accent", "blue", None),
        (
            "server",
            "discord:42",
            Some(Value::Text("discord:42".into())),
        ),
        (
            "people",
            "3\n3\n4",
            Some(Value::Many(vec!["3".into(), "4".into()])),
        ),
        ("note", "one\ntwo", Some(Value::Text("one\ntwo".into()))),
    ] {
        form.edit(Edit::Set {
            key: key.into(),
            value: Input::Text(typed.into()),
        });
        match wanted {
            Some(value) => assert_eq!(form.values.get(key), Some(&value), "{key} {typed}"),
            None => assert!(form.refused.contains_key(key), "{key} {typed} is refused"),
        }
    }
    // A one-line string still refuses two lines.
    form.edit(Edit::Set {
        key: "token".into(),
        value: Input::Text("a\nb".into()),
    });
    assert!(form.refused.contains_key("token"));
    assert_eq!(form.values.to_json()["people"], json!(["3", "4"]));
    let (read, dropped) = schema.read(&json!({ "people": ["9"], "accent": "nope" }));
    assert_eq!(read.get("people"), Some(&Value::Many(vec!["9".into()])));
    assert_eq!(dropped.len(), 1, "the colour that isn't one");
    assert!(
        refused(json!([{ "key": "h", "type": "heading", "label": "H", "hidden": true }]))
            .contains("heading")
    );
    assert!(
        refused(json!([{ "key": "c", "type": "color", "label": "C", "multiple": true }]))
            .contains("multiple")
    );
}

#[test]
fn a_plugin_writes_a_list_whole_and_an_old_key_stays_saved() {
    let mut form = Form::new(Arc::new(word_filter()), word_filter().defaults());
    let changed = form
        .replace(
            "words",
            &json!([{ "word": "darn", "with": "d*rn", "whole": false }]),
        )
        .expect("rows its fields take");
    assert_eq!(changed, vec!["words".to_owned()]);
    assert_eq!(form.values.to_json()["words"][0]["word"], json!("darn"));
    assert!(
        form.replace("words", &json!([{ "word": "" , "nope": 1 }]))
            .is_err(),
        "a row with a field it doesn't have is refused whole"
    );
    assert!(
        form.replace("preview", &json!(1)).is_err(),
        "a widget holds nothing"
    );
    let folder = tempfile::tempdir().expect("a folder");
    let file = path(folder.path(), "com.example.word-filter");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "old_words = [\"heck\"]\nmode = \"hide\"\n").unwrap();
    write(folder.path(), "com.example.word-filter", &form.values).expect("written");
    let saved: Json = toml::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(
        saved["old_words"],
        json!(["heck"]),
        "kept though undeclared"
    );
    assert_eq!(
        saved["mode"],
        json!("replace"),
        "a declared key is written over"
    );
}

#[test]
fn every_type_reads_with_its_default() {
    let schema = word_filter();
    let defaults = schema.defaults();
    assert_eq!(defaults.get("enabled_here"), Some(&Value::Bool(true)));
    assert_eq!(defaults.get("mode"), Some(&Value::Text("replace".into())));
    assert_eq!(defaults.get("strength"), Some(&Value::Number(0.5)));
    assert_eq!(defaults.get("shortest"), Some(&Value::Integer(3)));
    let Some(Value::List(rows)) = defaults.get("words") else {
        panic!()
    };
    // A missing field takes its own default.
    assert_eq!(rows[0].get("whole"), Some(&Value::Bool(true)));
    assert_eq!(defaults.get("preview"), None);
    assert_eq!(defaults.to_json()["words"][0]["word"], "heck");
    // Without a default: the first option, the low end, false, nothing.
    let plain = schema_of(json!([
        { "key": "a", "type": "select", "label": "A", "options": ["x", "y"] },
        { "key": "b", "type": "slider", "label": "B", "min": 2, "max": 4 },
        { "key": "c", "type": "integer", "label": "C", "min": -5, "max": -1 },
        { "key": "d", "type": "number", "label": "D" }
    ]));
    let values = plain.defaults();
    assert_eq!(values.get("a"), Some(&Value::Text("x".into())));
    assert_eq!(values.get("b"), Some(&Value::Number(2.0)));
    assert_eq!(values.get("c"), Some(&Value::Integer(-1)));
    assert_eq!(values.get("d"), Some(&Value::Number(0.0)));
}

fn schema_of(json: Json) -> Schema {
    schema(json).unwrap()
}

/// A select as long as Discord's list of sounds: its list scrolls.
#[test]
fn a_select_holds_a_list_as_long_as_discords_sounds() {
    let options: Vec<String> = (0..120).map(|at| format!("sound_{at}")).collect();
    let long = schema(json!([{ "key": "a", "type": "select", "label": "A", "options": options }]));
    assert!(long.is_ok(), "{:?}", long.err());
    let options: Vec<String> = (0..=OPTIONS).map(|at| format!("sound_{at}")).collect();
    let over = schema(json!([{ "key": "a", "type": "select", "label": "A", "options": options }]));
    assert!(over.is_err());
}

#[test]
fn a_schema_is_strict_and_says_why() {
    let cases = [
        (
            json!([{ "key": "a", "type": "date", "label": "A" }]),
            "isn't bool",
        ),
        (
            json!([{ "key": "a", "type": "bool", "label": "A", "colour": 1 }]),
            "unknown field",
        ),
        (
            json!([{ "key": "a", "type": "bool", "label": "A", "options": ["x"] }]),
            "options doesn't apply",
        ),
        (
            json!([{ "key": "A", "type": "bool", "label": "A" }]),
            "lowercase",
        ),
        (
            json!([{ "key": "a", "type": "bool", "label": "" }]),
            "label",
        ),
        (
            json!([{ "key": "a", "type": "bool", "label": "A" }, { "key": "a", "type": "bool", "label": "B" }]),
            "another setting",
        ),
        (
            json!([{ "key": "a", "type": "bool", "label": "A", "default": "yes" }]),
            "default can't be used",
        ),
        (
            json!([{ "key": "a", "type": "select", "label": "A" }]),
            "needs options",
        ),
        (
            json!([{ "key": "a", "type": "select", "label": "A", "options": ["x", "x"] }]),
            "twice",
        ),
        (
            json!([{ "key": "a", "type": "select", "label": "A", "options": ["x"], "default": "y" }]),
            "Choose one",
        ),
        (
            json!([{ "key": "a", "type": "slider", "label": "A", "min": 0 }]),
            "needs min and max",
        ),
        (
            json!([{ "key": "a", "type": "slider", "label": "A", "min": 0, "max": 1, "step": 0.0001 }]),
            "steps",
        ),
        (
            json!([{ "key": "a", "type": "number", "label": "A", "min": 2, "max": 1 }]),
            "below max",
        ),
        (
            json!([{ "key": "a", "type": "number", "label": "A", "step": -1 }]),
            "above 0",
        ),
        (
            json!([{ "key": "a", "type": "number", "label": "A", "max": 3, "default": 4 }]),
            "3 or less",
        ),
        (
            json!([{ "key": "a", "type": "integer", "label": "A", "min": 0.5 }]),
            "whole number",
        ),
        (
            json!([{ "key": "a", "type": "integer", "label": "A", "step": 2, "default": 3 }]),
            "steps of 2",
        ),
        (
            json!([{ "key": "a", "type": "string", "label": "A", "pattern": "(" }]),
            "regular expression",
        ),
        (
            json!([{ "key": "a", "type": "string", "label": "A", "max_length": 5000 }]),
            "max_length",
        ),
        (
            json!([{ "key": "a", "type": "string", "label": "A", "pattern": "a+", "default": "b" }]),
            "form this setting takes",
        ),
        (
            json!([{ "key": "a", "type": "list", "label": "A" }]),
            "needs fields",
        ),
        (
            json!([{ "key": "a", "type": "list", "label": "A", "fields": [{ "key": "b", "type": "list", "label": "B", "fields": [] }] }]),
            "can't be a list",
        ),
        (
            json!([{ "key": "a", "type": "list", "label": "A", "fields": [{ "key": "b", "type": "slider", "label": "B", "min": 0, "max": 1 }] }]),
            "can't be a slider",
        ),
        (
            json!([{ "key": "a", "type": "list", "label": "A", "max_rows": 1, "fields": [{ "key": "b", "type": "bool", "label": "B" }], "default": [{}, {}] }]),
            "over 1 rows",
        ),
        (
            json!([{ "key": "a", "type": "list", "label": "A", "fields": [{ "key": "b", "type": "bool", "label": "B" }], "default": [{ "c": true }] }]),
            "isn't one of its fields",
        ),
        (
            json!([{ "key": "a", "type": "widget", "label": "A", "default": 1 }]),
            "no default",
        ),
        (
            json!([{ "key": "a", "type": "bool", "label": "A", "when": { "show": { "setting": "b", "is": true } } }]),
            "declared before",
        ),
        (
            json!([{ "key": "b", "type": "bool", "label": "B" }, { "key": "a", "type": "bool", "label": "A", "when": { "show": { "setting": "b", "is": 1 } } }]),
            "can't hold",
        ),
        (
            json!([{ "key": "b", "type": "bool", "label": "B" }, { "key": "a", "type": "bool", "label": "A", "when": { "show": { "setting": "b", "is": true, "not": false } } }]),
            "exactly one",
        ),
        (
            json!([{ "key": "b", "type": "bool", "label": "B" }, { "key": "a", "type": "bool", "label": "A", "when": { "show": { "setting": "b", "empty": true } } }]),
            "neither",
        ),
        (
            json!([{ "key": "b", "type": "bool", "label": "B" }, { "key": "a", "type": "bool", "label": "A", "when": { "hide": { "setting": "b", "is": true } } }]),
            "unknown field",
        ),
    ];
    for (json, why) in cases {
        let error = refused(json.clone());
        assert!(error.contains(why), "{json} gave {error:?}, not {why:?}");
    }
    let many: Vec<Json> = (0..=SETTINGS)
        .map(|index| json!({ "key": format!("s{index}"), "type": "bool", "label": "S" }))
        .collect();
    assert!(refused(Json::Array(many)).contains("at most 64"));
}

#[test]
fn a_manifest_carries_its_settings() {
    let manifest = super::super::Manifest::parse(
        r#"
api = 1
id = "com.example.a"
name = "A"
settings = [{ key = "on", type = "bool", label = "On" }]
"#,
    )
    .unwrap();
    assert_eq!(manifest.settings.settings.len(), 1);
    let error = super::super::Manifest::parse(
        r#"
api = 1
id = "com.example.a"
name = "A"
settings = [{ key = "on", type = "switch", label = "On" }]
"#,
    )
    .unwrap_err();
    assert!(error.contains("isn't bool"), "{error}");
}

#[test]
fn the_form_parses_what_was_typed_and_refuses_in_plain_words() {
    let mut form = Form::new(Arc::new(word_filter()), word_filter().defaults());
    let set = |key: &str, text: &str| Edit::Set {
        key: key.into(),
        value: Input::Text(text.into()),
    };
    assert_eq!(form.edit(set("shortest", "5")), ["shortest"]);
    assert!(
        form.edit(set("shortest", "5")).is_empty(),
        "the same value changes nothing"
    );
    assert!(form.edit(set("shortest", "five")).is_empty());
    assert_eq!(
        form.refused["shortest"],
        Refused {
            message: "Enter a whole number from 1 to 20.".into(),
            input: "five".into()
        }
    );
    assert!(form.edit(set("shortest", "21")).is_empty());
    assert_eq!(
        form.refused["shortest"].message,
        "Enter a whole number from 1 to 20."
    );
    assert_eq!(form.edit(set("shortest", " 7 ")), ["shortest"]);
    assert!(!form.refused.contains_key("shortest"));

    assert!(form.edit(set("replacement", "abc")).is_empty());
    assert_eq!(form.refused["replacement"].message, "Use *, # or !.");
    assert!(form.edit(set("replacement", "*********")).is_empty());
    assert_eq!(
        form.refused["replacement"].message,
        "Keep it to 8 characters."
    );
    assert!(form.edit(set("replacement", "a\nb")).is_empty());
    assert_eq!(
        form.edit(set("replacement", "")),
        ["replacement"],
        "empty always may be"
    );

    assert!(form.edit(set("ratio", "1.2")).is_empty());
    assert_eq!(form.refused["ratio"].message, "Use steps of 0.5.");
    assert!(form.edit(set("ratio", "0")).is_empty());
    assert_eq!(
        form.refused["ratio"].message,
        "Enter a number of 0.5 or more."
    );
    assert_eq!(form.edit(set("ratio", "2.5")), ["ratio"]);
    assert_eq!(form.edit(set("strength", "0.75")), ["strength"]);

    assert!(form.edit(set("mode", "blur")).is_empty());
    assert_eq!(form.refused["mode"].message, "Choose one of the options.");
    assert_eq!(
        form.edit(Edit::Set {
            key: "enabled_here".into(),
            value: Input::Bool(false)
        }),
        ["enabled_here"]
    );
    assert!(form.edit(set("nothing", "1")).is_empty());
}
