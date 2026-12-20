//! keep-yapfast-file
//!
//! A plugin installed under the old name keeps its manifest file name, and
//! still loads (`icebreak_plugin_api::legacy`, docs/legacy.md).

use icebreak_plugins::{MANIFEST, load_folder};

#[test]
fn a_plugin_with_the_old_manifest_name_loads_beside_a_new_one() {
    let root = tempfile::tempdir().unwrap();
    let write = |folder: &str, file: &str, text: &str| {
        std::fs::create_dir_all(root.path().join(folder)).unwrap();
        std::fs::write(root.path().join(folder).join(file), text).unwrap();
    };
    write(
        "old",
        "yapfast-plugin.json",
        r#"{ "api": 1, "id": "com.example.old", "name": "Old" }"#,
    );
    write(
        "new",
        MANIFEST,
        r#"{ "api": 1, "id": "com.example.new", "name": "New" }"#,
    );
    // With both, the new name's file is the manifest.
    write(
        "both",
        "yapfast-plugin.json",
        r#"{ "api": 1, "id": "com.example.old2", "name": "Stale" }"#,
    );
    write(
        "both",
        MANIFEST,
        r#"{ "api": 1, "id": "com.example.both", "name": "Both" }"#,
    );
    let names: Vec<_> = load_folder(root.path())
        .into_iter()
        .map(|found| found.manifest.name)
        .collect();
    assert_eq!(names, ["Both", "New", "Old"]);
}
