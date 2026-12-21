//! A plugin's commands, and plugins that run when the application starts.
use super::*;

/// Installs one fixture module as a plugin of its own.
pub(super) fn install_named(store: &mut Store, id: &str, fixture: &str) {
    let path = plugin_support::fixture(fixture);
    let module = std::fs::read(&path).expect("the fixture");
    let manifest = format!(
        r#"api = 1
id = "{id}"
name = "Trap"
version = "0.1.0"
entry = "plugin.luau"

[limits]
memory_pages = 64

[activation]
on = ["event:message_create", "decorate"]

[permissions]
capabilities = ["messages.read"]
network = []
"#
    );
    store
        .install(&Package {
            id: PluginId::parse(id).expect("a plugin id"),
            source: "https://example.org/ada/trap".to_owned(),
            path: String::new(),
            reference: "main".to_owned(),
            rev: "0".repeat(40),
            manifest,
            module,
            icon: None,
            assets: Vec::new(),
        })
        .expect("it installs");
}

/// The repository's own sample plugin, installed the way the file picker
/// installs one and run through the real helper: it declares `/ping`, the
/// helper loads it, and the composer would offer the command.
///
/// It is the smallest plugin that does something, so a break here is a break in
/// the path every plugin follows: manifest beside the module, store, helper,
/// guest, back to a command the person can type.
#[test]
fn the_sample_ping_plugin_loads_and_declares_its_command() {
    let _environment = helper();

    let directory = tempfile::tempdir().expect("a temporary directory");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/ping/plugin.luau");
    let fetched = installing::from_file(&sample).expect("the sample reads");
    assert_eq!(fetched.id.to_string(), "com.example.ping");
    assert_eq!(
        fetched.review().capabilities,
        Vec::<String>::new(),
        "it asks for nothing: a command's answer is a line, not a message"
    );

    let mut store = Store::open(directory.path()).expect("a store");
    store
        .install(&fetched.clone().into_package())
        .expect("it installs");
    let id = fetched.id;
    store.set_enabled(&id, true).expect("it is on");

    let wake: Arc<dyn Fn(state::Notice) + Send + Sync> = Arc::new(|_| {});
    let mut state = PluginState::open(directory.path(), "0.3.0", wake).expect("the plugin system");
    let started = Instant::now();
    state.set_enabled(&id, true).expect("it wakes");
    let running = || {
        state
            .statuses()
            .into_iter()
            .any(|(plugin, status)| plugin == id && is_active(&status))
    };
    while started.elapsed() < START && !running() {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        running(),
        "loaded and active in {:?}: {:?} {:?}",
        started.elapsed(),
        state.statuses(),
        state.off()
    );
    eprintln!(
        "ping loaded in {:?} (helper {:?})",
        started.elapsed(),
        state.helper()
    );

    // What the composer's `/` parser reads: the command its manifest declares.
    let commands = state.commands();
    assert!(
        commands.iter().any(|(_, command)| command.name == "ping"),
        "{commands:?}"
    );

    // And it stays running: the answer to its activation used to leave its
    // deadline behind, so thirty seconds after loading, a plugin that had been
    // working the whole time was faulted for "not answering" its activation.
    std::thread::sleep(std::time::Duration::from_secs(31));
    assert!(
        running(),
        "still active after its deadlines would have passed: {:?} {:?}",
        state.statuses(),
        state
            .page()
            .installed
            .first()
            .map(|plugin| plugin.log.clone())
    );

    state.set_enabled(&id, false).expect("it is off");
    let off = Instant::now();
    while off.elapsed() < END && !matches!(state.helper(), HelperState::Stopped) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(matches!(state.helper(), HelperState::Stopped));
    state.shutdown();
}

/// A plugin enabled before the app started is idle until something uses it, and
/// using it — `/ping` typed in the composer — is what loads and starts it. That
/// is the lazy activation the manifest declares; a plugin that only wakes when
/// it is switched off and on again in the page is not lazy, it is stuck.
#[test]
fn an_enabled_plugin_answers_its_command_after_a_start() {
    let _environment = helper();

    let directory = tempfile::tempdir().expect("a temporary directory");
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/ping/plugin.luau");
    let fetched = installing::from_file(&sample).expect("the sample reads");
    let id = fetched.id.clone();
    let mut store = Store::open(directory.path()).expect("a store");
    store.install(&fetched.into_package()).expect("it installs");
    store
        .set_enabled(&id, true)
        .expect("it is on before the app starts");
    drop(store);

    // What starting the app does: nothing is asked for yet, so nothing runs.
    let answers = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = Arc::clone(&answers);
    let wake: Arc<dyn Fn(state::Notice) + Send + Sync> = Arc::new(move |notice| {
        recorded.lock().unwrap().push(notice);
    });
    let mut state = PluginState::open(directory.path(), "0.3.0", wake).expect("the plugin system");
    state.start();
    assert!(
        matches!(state.helper(), HelperState::Stopped),
        "a lazy plugin starts no helper"
    );
    assert_eq!(
        state.statuses(),
        vec![(
            id.clone(),
            icebreak_plugin_api::message::PluginStatus::Enabled
        )],
        "enabled and idle, waiting for its trigger"
    );

    // The command the composer reads, and the command being run. It is offered
    // with its plugin's name, because a Discord app may declare `ping` too — and
    // the row is how the person says which one they meant.
    assert!(
        state
            .commands()
            .iter()
            .any(|(_, command)| command.name == "ping"),
        "{:?}",
        state.commands()
    );
    let named = state.commands_named();
    assert!(
        named
            .iter()
            .any(|(_, name, command)| name == "Ping" && command.name == "ping"),
        "the list names the plugin: {named:?}"
    );
    state
        .run_command(
            &id,
            icebreak_plugin_api::call::CommandInvocation {
                name: "ping".to_owned(),
                options: serde_json::Map::new(),
                room: None,
            },
        )
        .unwrap();

    let started = Instant::now();
    let answered =
        || {
            answers.lock().unwrap().iter().any(
                |notice| matches!(notice, state::Notice::Command { text, .. } if text == "pong"),
            )
        };
    while started.elapsed() < START && !answered() {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        answered(),
        "the command answered from idle in {:?}: {:?} {:?}",
        started.elapsed(),
        state.statuses(),
        state.off()
    );
    state.shutdown();
}

/// A plugin whose manifest asks to run at startup is running once the app has
/// started, without the person touching it.
#[test]
fn a_startup_plugin_runs_when_the_app_starts() {
    let _environment = helper();

    let directory = tempfile::tempdir().expect("a temporary directory");
    let mut store = Store::open(directory.path()).expect("a store");
    let id = PluginId::parse("dev.local.startup").expect("a plugin id");
    install_named(&mut store, "dev.local.startup", "bad_answer.luau");
    // Its manifest asks to run at startup, which is the one trigger nothing has
    // to use by hand.
    let entry = {
        let lock = store.lock().expect("a lock");
        lock.plugins[&id].clone()
    };
    let mut manifest: serde_json::Value =
        toml::from_str(&store.manifest_text(&entry).expect("its manifest")).expect("it is TOML");
    manifest["activation"] = serde_json::json!({ "on": ["startup"] });
    let value = toml::Value::try_from(&manifest).expect("toml value");
    let text = toml::to_string_pretty(&value).expect("it serializes");
    store.uninstall(&id, false).expect("it goes");
    store
        .install(&Package {
            id: id.clone(),
            source: "https://example.org/ada/startup".to_owned(),
            path: String::new(),
            reference: "main".to_owned(),
            rev: "0".repeat(40),
            manifest: text,
            module: std::fs::read(fixture("bad_answer.luau")).expect("the fixture"),
            icon: None,
            assets: Vec::new(),
        })
        .expect("it installs");
    store.set_enabled(&id, true).expect("it is on");
    drop(store);

    let wake: Arc<dyn Fn(state::Notice) + Send + Sync> = Arc::new(|_| {});
    let mut state = PluginState::open(directory.path(), "0.3.0", wake).expect("the plugin system");
    // What the application does when a session starts.
    state.start();

    let started = Instant::now();
    while started.elapsed() < START
        && !state
            .statuses()
            .into_iter()
            .any(|(plugin, status)| plugin == id && is_active(&status))
    {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        state
            .statuses()
            .into_iter()
            .any(|(plugin, status)| plugin == id && is_active(&status)),
        "a startup plugin is running: {:?} {:?}",
        state.statuses(),
        state.off()
    );
    state.shutdown();
}
