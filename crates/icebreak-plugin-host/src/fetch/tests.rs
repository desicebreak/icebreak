use super::*;

#[test]
fn the_caps_are_the_ones_the_parent_refuses_at() {
    assert_eq!(MODULE_CAP.bytes, limits::MAX_MODULE_BYTES);
    assert_eq!(ICON_CAP.bytes, 64 << 10);
    assert_eq!(ICON_CAP.bytes, limits::MAX_ICON_BYTES);
    assert_eq!(
        ASSET_CAP.bytes,
        icebreak_plugin_api::assets::MAX_ASSET_BYTES
    );
}

#[test]
fn a_plugin_report_names_its_fields() {
    let report = Report::Plugin {
        source: "https://example.com/ada/word-filter".into(),
        path: String::new(),
        reference: "main".into(),
        rev: "051b765b".into(),
        manifest: "{}".into(),
        entry: Some("/tmp/x/plugin.luau".into()),
        icon: None,
        assets: Vec::new(),
    };
    let json: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&report).expect("a report")).expect("JSON");
    assert_eq!(json["kind"], "plugin");
    assert_eq!(json["path"], "");
    assert_eq!(json["reference"], "main");
    assert_eq!(json["icon"], serde_json::Value::Null);
    let mut fields: Vec<&str> = json
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    fields.sort_unstable();
    assert_eq!(
        fields,
        [
            "entry",
            "icon",
            "kind",
            "manifest",
            "path",
            "reference",
            "rev",
            "source",
        ]
    );
}

#[test]
fn an_index_report_is_a_list_of_folders() {
    let report = Report::Index {
        source: "https://example.com/ada/plugins".into(),
        paths: vec!["plugins/word-filter".into(), "plugins/quiet-hours".into()],
    };
    let json: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&report).expect("a report")).expect("JSON");
    assert_eq!(json["kind"], "index");
    assert_eq!(json["paths"][1], "plugins/quiet-hours");
}

#[test]
fn an_error_report_is_a_sentence() {
    let report = Report::Error {
        error: "That repository has no icebreak-plugin.toml.".into(),
    };
    let json: serde_json::Value =
        serde_json::from_str(&serde_json::to_string(&report).expect("a report")).expect("JSON");
    assert_eq!(json["kind"], "error");
    assert_eq!(
        json["error"],
        "That repository has no icebreak-plugin.toml."
    );
}

#[test]
fn one_url_and_no_flags() {
    assert_eq!(
        url(vec!["https://example.com/a/b".into()]).expect("a URL"),
        "https://example.com/a/b"
    );
    assert!(url(vec![]).is_err());
    assert!(url(vec!["a".into(), "b".into()]).is_err());
    assert!(url(vec!["--store".into()]).is_err());
}

#[test]
fn a_scratch_directory_goes_when_it_is_dropped() {
    let scratch = Scratch::new(".icebreak-test").expect("a scratch directory");
    let path = scratch.path().to_path_buf();
    assert!(path.is_dir());
    drop(scratch);
    assert!(!path.exists(), "nothing is left behind");
}
