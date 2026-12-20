use super::*;

#[test]
pub(super) fn a_slider_in_whole_steps_takes_whole_numbers_and_refuses_between() {
    let schema = Schema::parse(&json!([
        { "key": "avatars", "type": "slider", "label": "Avatars", "min": 1, "max": 10, "step": 1, "default": 5 }
    ]))
    .expect("schema");
    let mut form = Form::new(Arc::new(schema.clone()), schema.defaults());
    let set = |text: &str| Edit::Set {
        key: "avatars".into(),
        value: Input::Text(text.into()),
    };
    assert_eq!(form.edit(set("7")), ["avatars"]);
    assert_eq!(form.edit(set("7.0")), Vec::<String>::new(), "already 7");
    assert!(form.refused.is_empty());
    assert!(form.edit(set("10")).contains(&"avatars".to_owned()));
    assert!(form.refused.is_empty(), "a whole number is no error");
    assert!(form.edit(set("5.5")).is_empty());
    assert_eq!(form.refused["avatars"].message, "Use steps of 1.");
    assert_eq!(form.edit(set("5")), ["avatars"], "the error goes on a fix");
    assert!(form.refused.is_empty());
}

#[test]
pub(super) fn when_shows_and_enables_from_earlier_settings() {
    let schema = word_filter();
    let mut form = Form::new(Arc::new(schema.clone()), schema.defaults());
    let state = |form: &Form, key: &str| {
        let index = form
            .schema
            .settings
            .iter()
            .position(|setting| setting.key == key)
            .unwrap();
        form.schema.states(&form.values)[index]
    };
    assert_eq!(
        state(&form, "replacement"),
        State {
            shown: true,
            enabled: true
        }
    );
    assert_eq!(
        state(&form, "preview"),
        State {
            shown: true,
            enabled: true
        }
    );
    form.edit(Edit::Set {
        key: "mode".into(),
        value: Input::Text("hide".into()),
    });
    assert_eq!(
        state(&form, "replacement"),
        State {
            shown: false,
            enabled: false
        }
    );
    // A hidden setting can't change.
    assert!(
        form.edit(Edit::Set {
            key: "replacement".into(),
            value: Input::Text("#".into())
        })
        .is_empty()
    );

    form.edit(Edit::Set {
        key: "enabled_here".into(),
        value: Input::Bool(false),
    });
    assert_eq!(
        state(&form, "shortest"),
        State {
            shown: true,
            enabled: false
        }
    );
    assert!(
        form.edit(Edit::Set {
            key: "shortest".into(),
            value: Input::Text("4".into())
        })
        .is_empty()
    );

    form.edit(Edit::RemoveRow {
        key: "words".into(),
        row: 0,
    });
    assert!(!state(&form, "preview").shown);

    // A test on a hidden setting hides what depends on it, and `in`
    // and `not` test as they read.
    let chained = schema_of(json!([
        { "key": "a", "type": "bool", "label": "A" },
        { "key": "b", "type": "select", "label": "B", "options": ["x", "y", "z"], "when": { "show": { "setting": "a", "is": true } } },
        { "key": "c", "type": "bool", "label": "C", "when": { "show": [{ "setting": "b", "in": ["x", "y"] }, { "setting": "b", "not": "y" }] } }
    ]));
    let mut values = chained.defaults();
    assert!(!chained.states(&values)[2].shown);
    values.0.insert("a".into(), Value::Bool(true));
    assert!(chained.states(&values)[2].shown);
    values.0.insert("b".into(), Value::Text("y".into()));
    assert!(!chained.states(&values)[2].shown);
}

#[test]
pub(super) fn the_list_editor_adds_removes_and_reorders_within_its_cap() {
    let schema = word_filter();
    let mut form = Form::new(Arc::new(schema.clone()), schema.defaults());
    let words = |form: &Form| -> Vec<String> {
        let Some(Value::List(rows)) = form.values.get("words") else {
            panic!()
        };
        rows.iter()
            .map(|row| match row.get("word") {
                Some(Value::Text(word)) => word.clone(),
                _ => panic!(),
            })
            .collect()
    };
    let add = || Edit::AddRow {
        key: "words".into(),
    };
    let set = |row: usize, text: &str| Edit::SetField {
        key: "words".into(),
        row,
        field: "word".into(),
        value: Input::Text(text.into()),
    };
    assert_eq!(form.edit(add()), ["words"]);
    assert_eq!(form.edit(set(1, "darn")), ["words"]);
    assert!(form.edit(set(1, "two words")).is_empty());
    assert_eq!(
        form.refused["words/1/word"].message,
        "That isn't in the form this setting takes."
    );
    assert!(form.edit(set(9, "x")).is_empty(), "no such row");
    form.edit(add());
    assert!(form.edit(add()).is_empty(), "three rows at most");
    assert_eq!(words(&form), ["heck", "darn", ""]);
    assert_eq!(
        form.edit(Edit::MoveRow {
            key: "words".into(),
            row: 2,
            to: 0
        }),
        ["words"]
    );
    assert_eq!(words(&form), ["", "heck", "darn"]);
    assert!(form.refused.is_empty(), "a refusal goes once its row moves");
    assert_eq!(
        form.edit(Edit::RemoveRow {
            key: "words".into(),
            row: 0
        }),
        ["words"]
    );
    assert_eq!(words(&form), ["heck", "darn"]);
    assert!(
        form.edit(Edit::MoveRow {
            key: "words".into(),
            row: 0,
            to: 5
        })
        .is_empty()
    );

    assert_eq!(form.edit(Edit::Reset), ["words"]);
    assert_eq!(words(&form), ["heck"]);
    assert!(form.edit(Edit::Reset).is_empty());
}

#[test]
pub(super) fn stored_values_keep_what_the_schema_takes_and_drop_the_rest() {
    let schema = word_filter();
    let (values, dropped) = schema.read(&json!({
        "mode": "hide",
        "shortest": 99,
        "gone": true,
        "preview": 1,
        "strength": 0.3,
        "words": [{ "word": "drat", "extra": 1 }, 7, { "word": "a b" }, { "word": "x" }, { "word": "y" }]
    }));
    assert_eq!(values.get("mode"), Some(&Value::Text("hide".into())));
    assert_eq!(values.get("shortest"), Some(&Value::Integer(3)));
    assert_eq!(
        values.get("strength"),
        Some(&Value::Number(0.5)),
        "off its steps"
    );
    assert_eq!(
        values.get("enabled_here"),
        Some(&Value::Bool(true)),
        "missing: its default"
    );
    let Some(Value::List(rows)) = values.get("words") else {
        panic!()
    };
    let words: Vec<_> = rows.iter().map(|row| row["word"].clone()).collect();
    assert_eq!(
        words,
        [
            Value::Text("drat".into()),
            Value::Text(String::new()),
            Value::Text("x".into())
        ]
    );
    let all = dropped.join("\n");
    for why in [
        "\"shortest\"",
        "\"gone\"",
        "\"preview\"",
        "\"strength\"",
        "\"extra\"",
        "isn't an object",
        "over 3 rows",
        "\"word\"",
    ] {
        assert!(all.contains(why), "{why} in {all}");
    }
    let (values, dropped) = schema.read(&json!([1, 2]));
    assert_eq!(values, schema.defaults());
    assert_eq!(dropped.len(), 1);
}

#[test]
pub(super) fn values_round_trip_through_the_store_and_a_corrupt_file_gives_defaults() {
    let folder = tempfile::tempdir().unwrap();
    let schema = word_filter();
    let plugin = "com.example.word-filter";
    assert_eq!(load(folder.path(), plugin, &schema), schema.defaults());

    let mut form = Form::new(Arc::new(schema.clone()), schema.defaults());
    form.edit(Edit::Set {
        key: "mode".into(),
        value: Input::Text("hide".into()),
    });
    form.edit(Edit::AddRow {
        key: "words".into(),
    });
    form.edit(Edit::Set {
        key: "ratio".into(),
        value: Input::Text("3".into()),
    });
    let store = Store::new(folder.path().to_owned());
    store.save(plugin, &schema.defaults());
    store.save(plugin, &form.values);
    store.flush();
    let file = path(folder.path(), plugin);
    assert!(file.ends_with("data/com.example.word-filter/settings.toml"));
    assert_eq!(load(folder.path(), plugin, &schema), form.values);
    // Nothing left behind but the file itself.
    let entries = std::fs::read_dir(file.parent().unwrap()).unwrap().count();
    assert_eq!(entries, 1);

    // Writing the same values leaves the file alone.
    let modified = std::fs::metadata(&file).unwrap().modified().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    write(folder.path(), plugin, &form.values).unwrap();
    assert_eq!(
        std::fs::metadata(&file).unwrap().modified().unwrap(),
        modified
    );

    // A change waits for the debounce, then lands without a flush.
    form.edit(Edit::Reset);
    store.save(plugin, &form.values);
    assert_ne!(load(folder.path(), plugin, &schema), form.values);
    std::thread::sleep(DEBOUNCE + Duration::from_millis(400));
    assert_eq!(load(folder.path(), plugin, &schema), form.values);

    std::fs::write(&file, b"mode = [").unwrap();
    assert_eq!(load(folder.path(), plugin, &schema), schema.defaults());
    drop(store);
}

#[test]
pub(super) fn dropping_the_store_writes_what_waits() {
    let folder = tempfile::tempdir().unwrap();
    let schema = word_filter();
    let mut values = schema.defaults();
    values.0.insert("shortest".into(), Value::Integer(9));
    let store = Store::new(folder.path().to_owned());
    store.save("com.example.a", &values);
    drop(store);
    assert_eq!(load(folder.path(), "com.example.a", &schema), values);
}
