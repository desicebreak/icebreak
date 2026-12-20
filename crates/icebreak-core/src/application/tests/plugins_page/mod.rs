use super::*;
use icebreak_app_plugins::page::PluginsPageHelpers;
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::plugins::installing;
use icebreak_app_state::plugins::marketplace::{self};
use icebreak_app_state::plugins::page::{
    self, BulkRow, BulkState, Catalog, Find, Helper, Progress, Request,
};
use icebreak_app_state::state::plugins::page::{Ask, BulkRun};

/// A JSON value tree as TOML text, as a plugin's manifest is written.
fn value_to_toml(value: &serde_json::Value) -> String {
    let value = toml::Value::try_from(value).expect("TOML values serialise");
    toml::to_string_pretty(&value).expect("TOML values serialise")
}

/// A plugin whose manifest declares two settings, installed but off: the
/// form is the manifest's, so it exists without anything running.
fn settings_plugin() -> installing::Fetched {
    let manifest = "\
api = 1
id = \"local.settings\"
name = \"Settings\"
version = \"0.1.0\"
entry = \"plugin.luau\"

[limits]
memory_pages = 64

[permissions]
capabilities = []
network = []

[[settings]]
key = \"mode\"
type = \"select\"
label = \"When a word matches\"
default = \"replace\"
options = [\"hide\", \"replace\"]

[[settings]]
key = \"shortest\"
type = \"integer\"
label = \"Shortest word\"
min = 1
max = 20
default = 3
";
    let mut fetched = fetched_plugin("local.settings", "Settings", &[]);
    fetched.manifest = manifest.to_owned();
    fetched.source = "https://codeberg.org/ada/sample".into();
    fetched.reference.clear();
    fetched.path.clear();
    fetched
}

fn with_settings_plugin() -> (
    Application,
    (
        tempfile::TempDir,
        tokio::sync::mpsc::UnboundedReceiver<icebreak_app_state::chat::Event>,
    ),
) {
    let fetched = settings_plugin();
    let (mut app, held) = marketplace_with(&[(&fetched, "Settings", &[])]);
    app.state
        .plugins
        .as_mut()
        .unwrap()
        .install(&fetched.into_package())
        .unwrap();
    (app, held)
}

fn bring_item(id: &str, settings: serde_json::Value) -> page::BringItem {
    page::BringItem {
        id: id.into(),
        name: "Settings".into(),
        theirs: "TheirSettings".into(),
        settings: settings
            .as_object()
            .expect("an object")
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
        unknown: vec!["leftOver".into()],
    }
}

fn brought(app: &Application) -> Vec<page::Brought> {
    match &app.plugins_page().bring.run {
        page::BringRun::Done(done) => done.to_vec(),
        other => panic!("still {other:?}"),
    }
}

/// A plugin in a folder, as a fetch would hand it over, pinned to a commit
/// the registry below names.
fn fetched_plugin(id: &str, name: &str, capabilities: &[&str]) -> installing::Fetched {
    let source = tempfile::tempdir().expect("a folder");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/plugins/bad_answer.luau"),
        source.path().join("plugin.luau"),
    )
    .expect("a module");
    let capabilities = serde_json::json!(capabilities);
    std::fs::write(
        source.path().join("icebreak-plugin.toml"),
        value_to_toml(&serde_json::json!({
            "api": 1, "id": id, "name": name, "version": "1.0.0",
            "entry": "plugin.luau", "limits": { "memory_pages": 64 },
            "permissions": { "capabilities": capabilities, "network": [] }
        })),
    )
    .expect("its manifest");
    let mut fetched = installing::from_folder(source.path()).expect("a plugin");
    fetched.rev = "a".repeat(40);
    fetched
}

/// A registry listing `plugins` as they were fetched, each asking for
/// `listed` capabilities, open on a page with a runtime.
fn marketplace_with(
    plugins: &[(&installing::Fetched, &str, &[&str])],
) -> (
    Application,
    (
        tempfile::TempDir,
        tokio::sync::mpsc::UnboundedReceiver<icebreak_app_state::chat::Event>,
    ),
) {
    let directory = tempfile::tempdir().expect("a data directory");
    let mut app = new_application();
    let (events, received) = tokio::sync::mpsc::unbounded_channel();
    // Nothing here reads what the runtime announces: the fetches the page
    // asks for are answered by the test itself, and the channel is kept
    // open for as long as the test holds the second part.
    app.open_plugins(directory.path(), "0.0.0", events);
    let mut entries = Vec::new();
    let mut ids = Vec::new();
    for (fetched, name, listed) in plugins {
        let id = fetched.id.to_string();
        let written = value_to_toml(&serde_json::json!({
            "api": 1, "id": id, "name": name, "version": "1.0.0",
            "repo": "https://codeberg.org/ada/sample", "path": "",
            "rev": fetched.rev,
            "sha256": icebreak_app_state::plugins::store::sha256(fetched.module.as_deref().unwrap_or_default()),
            "source": "https://codeberg.org/ada/sample", "license": "MIT",
            "permissions": { "capabilities": listed, "network": [] }
        }));
        entries.push((format!("plugins/{id}.toml"), written));
        ids.push(id);
    }
    let catalog = icebreak_app_state::plugins::marketplace::Catalog::read(
        marketplace::REGISTRY,
        &"a".repeat(40),
        &value_to_toml(&serde_json::json!({ "api": 1, "plugins": ids, "delisted": [] })),
        &entries,
        &[],
    )
    .expect("a registry");
    app.plugin_page.catalog = Catalog::Ready(std::sync::Arc::clone(&catalog.listings));
    app.plugin_page.registry = Some(std::sync::Arc::new(catalog));
    app.plugin_page.open = true;
    (app, (directory, received))
}

/// Asks as the marketplace row does, without the fetch: the answer is the
/// test's.
fn asked(app: &mut Application, fetched: &installing::Fetched, ask: Ask) -> String {
    let url = format!(
        "https://codeberg.org/ada/sample@{}#{}",
        fetched.rev, fetched.id
    );
    app.plugin_page
        .progress
        .insert(ask.id().to_owned(), Progress::Fetching);
    app.plugin_page.asks.insert(url.clone(), ask);
    url
}

/// A registry holding one plugin, for the page's own tests: the entries
/// and the icons a closed page has to let go of.
fn registry(icon: Option<Vec<u8>>) -> icebreak_app_state::plugins::marketplace::Catalog {
    let mut written = serde_json::json!({
        "api": 1,
        "id": "com.example.word-filter",
        "name": "Word Filter",
        "version": "1.4.0",
        "repo": "https://codeberg.org/ada/word-filter",
        "path": "",
        "rev": "a".repeat(40),
        "sha256": "0".repeat(64),
        "source": "https://codeberg.org/ada/word-filter",
        "license": "MIT"
    });
    let mut icons = Vec::new();
    if let Some(bytes) = icon {
        written["icon"] = serde_json::json!("icons/com.example.word-filter.webp");
        icons.push(("icons/com.example.word-filter.webp".to_owned(), bytes));
    }
    icebreak_app_state::plugins::marketplace::Catalog::read(
        marketplace::REGISTRY,
        &"a".repeat(40),
        "api = 1\nplugins = [\"com.example.word-filter\"]\ndelisted = []\n",
        &[(
            "plugins/com.example.word-filter.toml".to_owned(),
            value_to_toml(&written),
        )],
        &icons,
    )
    .expect("a registry")
}

/// A WebP header for a 128 by 128 picture, which is what a listing's icon
/// is measured by.
fn webp_fixture() -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&22u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBP");
    bytes.extend_from_slice(b"VP8X");
    bytes.extend_from_slice(&10u32.to_le_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&[0, 0, 0]);
    bytes.extend_from_slice(&[127, 0, 0]);
    bytes.extend_from_slice(&[127, 0, 0]);
    bytes
}
/// The registry as it stood when `rev` was the newest commit of `fetched`.
fn registry_at(
    fetched: &installing::Fetched,
    rev: &str,
) -> icebreak_app_state::plugins::marketplace::Catalog {
    let id = fetched.id.to_string();
    let written = value_to_toml(&serde_json::json!({
        "api": 1, "id": id, "name": "Alpha", "version": "1.0.0",
        "repo": "https://codeberg.org/ada/sample", "path": "",
        "rev": rev,
        "sha256": icebreak_app_state::plugins::store::sha256(fetched.module.as_deref().unwrap_or_default()),
        "source": "https://codeberg.org/ada/sample", "license": "MIT",
        "permissions": { "capabilities": ["storage"], "network": [] }
    }));
    icebreak_app_state::plugins::marketplace::Catalog::read(
        marketplace::REGISTRY,
        &"a".repeat(40),
        &value_to_toml(&serde_json::json!({ "api": 1, "plugins": [id], "delisted": [] })),
        &[(format!("plugins/{id}.toml"), written)],
        &[],
    )
    .expect("a registry")
}

/// The commits an update has asked for, as the addresses it fetches name them.
fn asked_revs(app: &Application) -> Vec<String> {
    app.plugin_page
        .asks
        .keys()
        .filter_map(|url| url.split('@').nth(1))
        .map(|rest| rest.chars().take(1).collect())
        .collect()
}

mod installs;
mod limits;
mod updates;
