use super::*;

const WORD_FILTER: &str = r#"
api = 1
id = "com.example.word-filter"
name = "Word Filter"
version = "1.4.0"
entry = "plugin.js"
limits = { memory_pages = 128 }
activation = { on = ["event:message_create", "command"] }

[permissions]
capabilities = ["messages.read", "storage"]
network = ["api.example.com", "*.cdn.example.com"]

[[commands]]
name = "filter"
description = "Add a word"
options = [
    { name = "word", type = "string", required = true },
    { name = "mode", type = "choice", choices = ["hide", "replace"] },
]

[[menus]]
target = "message"
label = "Filter this word"
action = "filter_selected"
when = { network = "discord", own = false }

[[settings]]
key = "replacement"
type = "string"
label = "Replacement text"
default = "***"
"#;

#[test]
fn reads_the_plan_s_example() {
    let manifest = PluginManifest::parse(WORD_FILTER).unwrap();
    assert_eq!(manifest.id.as_str(), "com.example.word-filter");
    assert_eq!(manifest.limits.memory_pages, 128);
    assert_eq!(manifest.commands[0].options[0].kind, OptionKind::String);
    assert!(
        !manifest.activates_at_startup(),
        "activation lists no startup and nothing intercepts"
    );
    assert_eq!(manifest.permissions.network.len(), 2);
    assert!(manifest.permissions.allows(Capability::Storage));
}

#[test]
fn a_name_that_hides_text_or_reads_as_icebreak_is_refused() {
    let named = |name: &str| {
        PluginManifest::parse(&WORD_FILTER.replace(
            "name = \"Word Filter\"",
            &format!("name = {}", serde_json::to_string(name).unwrap()),
        ))
    };
    assert!(named("Word Filter").is_ok());
    for name in [
        "Icebreak",
        "Icebreak Security",
        "Word\u{202E}retliF",
        "Word\u{200B}Filter",
        "",
        &"x".repeat(crate::text::NAME_CHARS + 1),
    ] {
        assert!(named(name).is_err(), "{name:?} is accepted");
    }
    let described = WORD_FILTER.replace(
        "name = \"Word Filter\"",
        "name = \"Word Filter\"\ndescription = \"safe\\u202Eevil\"",
    );
    assert!(PluginManifest::parse(&described).is_err());
}

#[test]
fn a_choice_option_names_what_it_admits() {
    let manifest = PluginManifest::parse(WORD_FILTER).unwrap();
    let mode = manifest.commands[0]
        .options
        .iter()
        .find(|option| option.name == "mode")
        .expect("the example declares a choice option");
    assert_eq!(mode.kind, OptionKind::Choice);
    assert_eq!(mode.choices, ["hide", "replace"]);
    assert!(
        manifest.commands[0].options[0].choices.is_empty(),
        "a string option admits anything"
    );
}

#[test]
fn an_intercepting_plugin_starts_with_the_app() {
    let text = WORD_FILTER.replace("\"storage\"", "\"messages.intercept\"");
    let manifest = PluginManifest::parse(&text).unwrap();
    assert!(manifest.activates_at_startup());
}

#[test]
fn refuses_a_newer_api() {
    let text = WORD_FILTER.replace("api = 1", "api = 2");
    assert!(matches!(
        PluginManifest::parse(&text),
        Err(ManifestError::UnsupportedApi { asked: 2, .. })
    ));
}

#[test]
fn an_entry_is_a_javascript_file() {
    let error = PluginManifest::parse(&WORD_FILTER.replace("plugin.js", "plugin.ts")).unwrap_err();
    assert!(matches!(error, ManifestError::EntryNotJavaScript));
}

#[test]
fn a_powerful_field_goes_with_its_capability_and_says_something_agreeable() {
    let with = |permissions: &str| {
        PluginManifest::parse(&format!(
            "api = 1\nid = \"com.example.p\"\nname = \"P\"\nversion = \"1.0.0\"\nentry = \"p.js\"\n[permissions]\n{permissions}\n"
        ))
    };
    assert!(matches!(
        with("capabilities = []\nfiles = { write = true }"),
        Err(ManifestError::Unpaired { .. })
    ));
    assert!(matches!(
        with("capabilities = []\nlisten-port = 8123"),
        Err(ManifestError::Unpaired { .. })
    ));
    assert!(
        with("capabilities = [\"net.listen\"]\nlisten-port = 80").is_err(),
        "a privileged port"
    );
    assert!(matches!(
        with("capabilities = [\"messages.attach\"]"),
        Err(ManifestError::Unpaired { .. })
    ));
    assert!(with("capabilities = [\"messages.send.agent\"]\nagent-per-minute = 50").is_err());
    let fine = with(
        "capabilities = [\"fs.full\", \"net.listen\", \"messages.send.agent\"]\n\
             files = { write = true, scope = \"home\" }\nlisten-port = 8123\nagent-per-minute = 4",
    )
    .expect("a powerful manifest");
    let permissions = &fine.permissions;
    assert_eq!(
        permissions.powerful(),
        [
            Capability::MessagesSendAgent,
            Capability::FsFull,
            Capability::NetListen
        ]
    );
    assert!(
        permissions
            .powerful_sentence(Capability::FsFull)
            .contains("change and delete every file in your home folder")
    );
    assert!(
        permissions
            .powerful_sentence(Capability::MessagesSendAgent)
            .contains("up to 4 a minute")
    );
    assert!(
        Capability::FsFull.is_dangerous() && Capability::NetAny.is_dangerous(),
        "the install dialog shows the tier in red"
    );
    assert!(
        with("capabilities = []\nsocket-local = true").is_err(),
        "loopback sockets without net.socket"
    );
    let sockets = with("capabilities = [\"net.socket\"]\nsocket-local = true")
        .expect("a socket plugin that reaches this computer");
    assert!(
        sockets
            .permissions
            .powerful_sentence(Capability::NetSocket)
            .contains("apps on this computer"),
        "the red box says loopback is in reach"
    );
}

#[test]
fn an_offer_names_its_link_hosts_and_schemes_and_web_pictures_their_hosts() {
    let with = |permissions: &str| {
        PluginManifest::parse(&format!(
            "api = 1\nid = \"com.example.p\"\nname = \"P\"\nversion = \"1.0.0\"\nentry = \"p.js\"\n[permissions]\n{permissions}\n"
        ))
    };
    assert!(matches!(
        with("capabilities = []\nlink-hosts = [\"open.spotify.com\"]"),
        Err(ManifestError::Unpaired { .. })
    ));
    assert!(
        with("capabilities = [\"links.offer\"]\nschemes = [\"spotify\"]").is_err(),
        "no link hosts"
    );
    assert!(
        with("capabilities = [\"links.offer\"]\nlink-hosts = [\"open.spotify.com\"]").is_err(),
        "no scheme to open them in"
    );
    let offers = with(
        "capabilities = [\"links.offer\"]\nlink-hosts = [\"open.spotify.com\"]\nschemes = [\"spotify\"]",
    )
    .expect("an app link plugin");
    assert!(offers.permissions.link_hosts[0].matches("open.spotify.com"));
    assert!(
        with("capabilities = [\"images.web\"]").is_err(),
        "web pictures with no host"
    );
    assert!(with("capabilities = [\"images.web\"]\nnetwork = [\"i.example.com\"]").is_ok());
}

#[test]
fn the_example_plugins_manifests_are_ones_icebreak_reads() {
    for text in [
        include_str!("../../../../examples/mcp-bridge/icebreak-plugin.toml"),
        include_str!("../../../../examples/media-picker/icebreak-plugin.toml"),
    ] {
        let manifest = PluginManifest::parse(text).expect("an example manifest");
        assert!(!manifest.permissions.powerful().is_empty());
    }
}

#[test]
fn refuses_a_path_out_of_the_plugin() {
    for entry in ["../plugin.js", "/plugin.js", "a/../../plugin.js"] {
        let text = WORD_FILTER.replace("\"plugin.js\"", &format!("\"{entry}\""));
        assert!(
            matches!(
                PluginManifest::parse(&text),
                Err(ManifestError::Path { field: "entry" })
            ),
            "{entry} should be refused"
        );
    }
}

#[test]
fn a_part_is_named_once_in_lowercase_letters_digits_and_dashes() {
    let with = |parts: &str| PluginManifest::parse(&format!("parts = {parts}\n{WORD_FILTER}"));
    let manifest = with(
        r#"[{ name = "now-playing", slot = "banner" }, { name = "queue2", slot = "dialog" }]"#,
    )
    .unwrap();
    assert_eq!(manifest.parts.len(), 2);
    assert_eq!(
        part_id(manifest.id.as_str(), &manifest.parts[0].name),
        "com.example.word-filter/now-playing"
    );
    let longest = "a".repeat(PART_NAME_CHARS);
    assert!(with(&format!(r#"[{{ name = "{longest}", slot = "banner" }}]"#)).is_ok());
    for name in [
        "",
        "Now",
        "2nd",
        "-a",
        "now_playing",
        "now.playing",
        "now playing",
        "é",
        &format!("{longest}a"),
    ] {
        assert!(
            matches!(
                with(&format!(r#"[{{ name = "{name}", slot = "banner" }}]"#)),
                Err(ManifestError::PartName)
            ),
            "{name:?} should be refused"
        );
    }
    assert!(matches!(
        with(r#"[{ name = "a", slot = "banner" }, { name = "a", slot = "dialog" }]"#),
        Err(ManifestError::DuplicatePart)
    ));
    assert!(matches!(
        with(r#"[{ name = "a", slot = "side panel" }]"#),
        Err(ManifestError::Name {
            field: "a part's slot"
        })
    ));
    assert!(
        with(r#"[{ name = "a", slot = "banner", style = "x" }]"#).is_err(),
        "a part takes no field it doesn't know"
    );
    let many: Vec<String> = (0..=CHANGES)
        .map(|index| format!(r#"{{ name = "p{index}", slot = "banner" }}"#))
        .collect();
    assert!(matches!(
        with(&format!("[{}]", many.join(","))),
        Err(ManifestError::TooMany {
            field: "named parts"
        })
    ));
}

#[test]
fn a_host_needs_no_separate_capability() {
    let manifest = PluginManifest::parse(WORD_FILTER).unwrap();
    assert!(manifest.permissions.reaches_network());
    assert!(!manifest.permissions.allows(Capability::Network));
}

#[test]
fn the_sections_the_interface_draws_are_part_of_the_manifest() {
    let text = format!(
        r##"{WORD_FILTER}
[[rail_items]]
label = "Notes"
action = "notes"

[[header_buttons]]
label = "Summarise"
action = "summarise"

[ui]
menu = [{{ target = "user", row = "copy-id", label = "Copy user ID" }}]
parts = {{ hide = ["timeline.typing"] }}
colors = {{ accent = "#7aa2ff" }}
sizes = {{ message-group-gap = 8 }}
"##
    );
    let manifest = PluginManifest::parse(&text).unwrap();
    let ui = manifest.ui.as_ref().expect("its ui section");
    assert_eq!(ui.changes(), 4, "one row, one part, one colour, one size");
    assert_eq!(ui.menu[0].target, MenuTarget::User);
    assert_eq!(manifest.rail_items[0].action, "notes");
    assert_eq!(manifest.header_buttons[0].label, "Summarise");
}

#[test]
fn a_plugin_that_only_changes_the_interface_does_something() {
    let text = r##"
api = 1
id = "com.example.accent"
name = "Accent"
version = "1.0.0"
permissions = { capabilities = ["ui.modify"] }
ui = { colors = { accent = "#7aa2ff" } }
rail_items = [{ label = "Notes", action = "notes" }]
"##;
    let manifest = PluginManifest::parse(text).unwrap();
    assert_eq!(
        manifest.ui.as_ref().expect("its ui section").colors.len(),
        1
    );
    assert_eq!(manifest.rail_items.len(), 1);
}

#[test]
fn a_menu_row_takes_the_conditions_the_interface_tests() {
    let with_role = WORD_FILTER.replace("own = false", "own = false, role = \"30\"");
    let manifest = PluginManifest::parse(&with_role).unwrap();
    let when = manifest.menus[0].when.as_ref().expect("a condition");
    assert_eq!(when.role.as_deref(), Some("30"));

    let with_link = WORD_FILTER.replace("own = false", "has_link = true");
    assert!(matches!(
        PluginManifest::parse(&with_link),
        Err(ManifestError::Toml(_))
    ));
}

#[test]
fn blocking_on_failure_needs_the_intercept_capability() {
    let refusing = format!("on_failure = \"block\"\n{WORD_FILTER}");
    assert!(matches!(
        PluginManifest::parse(&refusing),
        Err(ManifestError::BlockWithoutCapability)
    ));

    let allowed = refusing.replace("\"storage\"", "\"storage\", \"messages.intercept\"");
    let manifest = PluginManifest::parse(&allowed).unwrap();
    assert!(manifest.on_failure.blocks());
    assert!(
        manifest.activates_at_startup(),
        "a hook is ready before the first send"
    );

    let manifest = PluginManifest::parse(WORD_FILTER).unwrap();
    assert!(manifest.on_failure.is_fail_open());
    assert_eq!(manifest.on_failure, OnFailure::FailOpen);
    let text = toml::to_string(&manifest).unwrap();
    assert!(!text.contains("on_failure"), "{text}");
}

#[test]
fn refuses_memory_outside_the_range() {
    for pages in [16, 1025] {
        let text = WORD_FILTER.replace("memory_pages = 128", &format!("memory_pages = {pages}"));
        assert!(matches!(
            PluginManifest::parse(&text),
            Err(ManifestError::MemoryPages { .. })
        ));
    }
}

#[test]
fn reads_a_manifest_only_plugin() {
    let text = r#"
api = 1
id = "com.example.no-mosaic"
name = "No Mosaic"
version = "1.0.0"

[tweaks]
"messages.attachments.mosaic" = false
"#;
    let manifest = PluginManifest::parse(text).unwrap();
    assert!(manifest.entry.is_none());
    assert_eq!(manifest.limits.memory_pages, limits::DEFAULT_MEMORY_PAGES);
}

#[test]
fn versions_compare_as_numbers() {
    assert!("1.4.0".parse::<Version>().unwrap() < "1.10.0".parse().unwrap());
    assert_eq!("1.4".parse::<Version>().unwrap(), Version::new(1, 4, 0));
    assert!("1.4.0-beta.2".parse::<Version>().is_ok());
}

#[test]
fn requirements_admit_what_they_should() {
    let caret: VersionReq = "^1.2".parse().unwrap();
    assert!(caret.matches(Version::new(1, 2, 0)));
    assert!(caret.matches(Version::new(1, 9, 3)));
    assert!(!caret.matches(Version::new(2, 0, 0)));
    assert!(!caret.matches(Version::new(1, 1, 9)));

    let patch: VersionReq = "~1.4.0".parse().unwrap();
    assert!(patch.matches(Version::new(1, 4, 7)));
    assert!(!patch.matches(Version::new(1, 5, 0)));

    let exact: VersionReq = "=1.4.0".parse().unwrap();
    assert!(exact.matches(Version::new(1, 4, 0)));
    assert!(!exact.matches(Version::new(1, 4, 1)));

    let zero: VersionReq = "^0.2".parse().unwrap();
    assert!(zero.matches(Version::new(0, 2, 5)));
    assert!(!zero.matches(Version::new(0, 3, 0)));

    assert!(
        "*".parse::<VersionReq>()
            .unwrap()
            .matches(Version::new(9, 9, 9))
    );
}

#[test]
fn an_oauth_service_needs_its_capability_and_addresses_icebreak_can_use() {
    let with = |capabilities: &str, oauth: &str| {
        PluginManifest::parse(&format!(
            "api = 1\nid = \"com.example.o\"\nname = \"O\"\nversion = \"1.0.0\"\nentry = \"o.js\"\n\
                 permissions = {{ capabilities = [{capabilities}] }}\noauth = {oauth}\n"
        ))
    };
    let spotify = r#"[{ provider = "spotify", client_id = "abc123", scopes = ["user-read-playback-state"] }]"#;
    assert!(matches!(
        with("", spotify),
        Err(ManifestError::Unpaired { .. })
    ));
    let fine = with(r#""oauth.login""#, spotify).expect("Spotify");
    assert_eq!(
        fine.oauth[0].endpoints(),
        (
            crate::account::SPOTIFY_AUTHORIZE,
            crate::account::SPOTIFY_TOKEN
        )
    );
    for wrong in [
        r#"[{ provider = "spotify", client_id = "has space" }]"#,
        r#"[{ provider = "spotify", client_id = "a", token = "https://evil.example/t" }]"#,
        r#"[{ provider = "own", client_id = "a", authorize = "http://a.example", token = "https://a.example/t" }]"#,
        r#"[{ provider = "spotify", client_id = "a" }, { provider = "spotify", client_id = "b" }]"#,
    ] {
        assert!(with(r#""oauth.login""#, wrong).is_err(), "{wrong}");
    }
    assert!(
        with(
            r#""oauth.login""#,
            r#"[{ provider = "own", client_id = "a", authorize = "https://a.example/auth", token = "https://a.example/token" }]"#
        )
        .is_ok()
    );
    let server = with(
        r#""oauth.login""#,
        r#"[{ provider = "reviewdb", client_id = "915703782174752809", scopes = ["identify"],
                authorize = "https://discord.com/oauth2/authorize",
                redirect = "https://manti.vendicated.dev/api/reviewdb/auth" }]"#,
    )
    .expect("ReviewDB");
    assert!(server.oauth[0].redirect.is_some());
    for wrong in [
        r#"[{ provider = "own", client_id = "a", authorize = "https://a.example/auth", redirect = "http://a.example/r" }]"#,
        r#"[{ provider = "own", client_id = "a", authorize = "https://a.example/auth", redirect = "https://a.example/r", token = "https://a.example/t" }]"#,
        r#"[{ provider = "spotify", client_id = "a", redirect = "https://a.example/r" }]"#,
        r#"[{ provider = "spotify", client_id_setting = "nothing" }]"#,
    ] {
        assert!(with(r#""oauth.login""#, wrong).is_err(), "{wrong}");
    }
    let own = PluginManifest::parse(
        r#"
api = 1
id = "com.example.o"
name = "O"
version = "1.0.0"
entry = "o.js"
permissions = { capabilities = ["oauth.login"] }
settings = [{ key = "app", type = "string", label = "Your Spotify app's client id" }]
oauth = [{ provider = "spotify", client_id_setting = "app" }]
"#,
    )
    .expect("a client id from a setting");
    assert_eq!(own.oauth[0].client_id_setting.as_deref(), Some("app"));
}

#[test]
fn keybinds_and_sounds_need_their_capability_and_their_names() {
    let with = |permissions: &str, rest: &str| {
        PluginManifest::parse(&format!(
            "api = 1\nid = \"com.example.k\"\nname = \"K\"\nversion = \"1.0.0\"\nentry = \"k.js\"\n\
                 assets = {{ ding = \"ding.wav\" }}\npermissions = {permissions}\n{rest}\n"
        ))
    };
    let keybinds = r#"keybinds = [{ action = "next", label = "Next song" }]"#;
    assert!(matches!(
        with("{ capabilities = [] }", keybinds),
        Err(ManifestError::Unpaired { .. })
    ));
    let fine = with(r#"{ capabilities = ["keybinds"] }"#, keybinds).expect("a keybind");
    assert_eq!(fine.keybinds[0].action, "next");
    assert!(
        with(
            r#"{ capabilities = ["keybinds"] }"#,
            r#"keybinds = [{ action = "a", label = "A" }, { action = "a", label = "B" }]"#
        )
        .is_err(),
        "two actions with one name"
    );
    let suggested = with(
        r#"{ capabilities = ["keybinds"] }"#,
        r#"keybinds = [{ action = "up", label = "Reply up", default = "Ctrl+Up" }]"#,
    )
    .expect("a keybind with keys suggested");
    assert_eq!(suggested.keybinds[0].default.as_deref(), Some("Ctrl+Up"));
    assert!(
        matches!(
            with(
                r#"{ capabilities = ["keybinds"] }"#,
                r#"keybinds = [{ action = "x", label = "X", default = "X" }]"#
            ),
            Err(ManifestError::Text { .. })
        ),
        "a key that types, alone"
    );
    let sounds = r#"sounds = { message = "ding" }"#;
    assert!(matches!(
        with("{ capabilities = [] }", sounds),
        Err(ManifestError::Unpaired { .. })
    ));
    assert!(with(r#"{ capabilities = ["sounds.replace"] }"#, sounds).is_ok());
    assert!(
        with(
            r#"{ capabilities = ["sounds.replace"] }"#,
            r#"sounds = { message = "missing" }"#
        )
        .is_err(),
        "a sound that isn't an asset"
    );
    assert!(
        with(
            r#"{ capabilities = ["sounds.replace"] }"#,
            r#"sounds = { login = "ding" }"#
        )
        .is_err(),
        "an event Icebreak has no sound for"
    );
    assert!(
        with(
            r#"{ capabilities = ["messages.attach", "messages.send"] }"#,
            "tweaks = {}"
        )
        .is_ok(),
        "attaching needs sending, and no folder"
    );
}

#[test]
fn supported_networks_are_optional_and_unique() {
    let parse = |ids: &str| PluginManifest::parse(&format!("networks = {ids}\n{WORD_FILTER}"));
    assert!(
        PluginManifest::parse(WORD_FILTER)
            .unwrap()
            .works_on("future")
    );
    let plugin = parse(r#"["matrix", "fluxer"]"#).unwrap();
    assert!(plugin.works_on("fluxer"));
    assert!(!plugin.works_on("discord"));
    for invalid in ["[]", r#"[""]"#, r#"["Discord"]"#, r#"["matrix","matrix"]"#] {
        assert!(parse(invalid).is_err(), "{invalid}");
    }
}
