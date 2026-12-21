use super::*;

mod added_rows_name_their;

fn manifest(text: &str) -> Manifest {
    Manifest::parse(text).unwrap()
}

/// A manifest-only plugin that declares `ui.modify`, with this `ui`.
fn with_ui(ui: &str) -> Manifest {
    manifest(&format!(
        "api = 1\nid = \"com.example.t\"\nname = \"T\"\npermissions = {{ capabilities = [\"ui.modify\"] }}\nui = {ui}\n"
    ))
}

fn refusals(checked: &Checked) -> Vec<&str> {
    checked
        .refused
        .iter()
        .map(|refusal| refusal.why.as_str())
        .collect()
}

#[test]
fn a_tree_is_the_part_its_manifest_names_for_its_slot() {
    let named = manifest(
        r#"
api = 1
id = "com.example.player"
name = "Player"
entry = "p.luau"
parts = [{ name = "now-playing", slot = "banner" }, { name = "lyrics", slot = "dialog" }, { name = "confirm", slot = "dialog" }]
"#,
    );
    let parts = &named.parts;
    let id = |slot, asked| part_id("com.example.player", parts, slot, asked);
    assert_eq!(
        id(Slot::Banner, None),
        Ok(Some("com.example.player/now-playing".into()))
    );
    assert_eq!(
        id(Slot::Dialog, None),
        Ok(Some("com.example.player/lyrics".into())),
        "a tree that names no part is the first its slot has"
    );
    assert_eq!(
        id(Slot::Dialog, Some("confirm")),
        Ok(Some("com.example.player/confirm".into()))
    );
    assert_eq!(id(Slot::Toast, None), Ok(None), "a slot without a name");
    assert_eq!(
        id(Slot::Toast, Some("now-playing")),
        Err("the manifest gives the part `now-playing` to the banner slot, not toast".into()),
        "one name is one slot's"
    );
    assert_eq!(
        id(Slot::Banner, Some("queue")),
        Err("the manifest names no part `queue`".into())
    );
    assert!(check(&named).refused.is_empty());
    // A slot this build doesn't have is refused on the plugin's page, and a
    // name a theme couldn't address refuses the manifest.
    let elsewhere = manifest(
        r#"
api = 1
id = "a.b"
name = "x"
entry = "p.luau"
parts = [{ name = "side", slot = "panel" }]
"#,
    );
    assert_eq!(
        refusals(&check(&elsewhere)),
        ["Icebreak has no slot called `panel`"]
    );
    assert!(
        Manifest::parse(
            r#"
api = 1
id = "a.b"
name = "x"
parts = [{ name = "Side", slot = "banner" }]
"#
        )
        .is_err()
    );
    assert!(
        Manifest::parse(
            r#"
api = 1
id = "a.b"
name = "x"
parts = [{ name = "a", slot = "banner" }, { name = "a", slot = "toast" }]
"#
        )
        .is_err()
    );
    assert!(
        Tree::parse(r#"{ "part": "com.example.other/now-playing", "rows": [] }"#).is_err(),
        "a tree can't name itself, only its manifest can"
    );
}

#[test]
fn the_ui_section_takes_no_field_it_doesnt_know() {
    let text = r#"
api = 1
id = "a.b"
name = "x"
ui = { colours = {  } }
"#;
    assert!(Manifest::parse(text).is_err());
    let text = r#"
api = 1
id = "a.b"
name = "x"
ui = { menu = [{ target = "user", row = "pin", hide = true, when = { ever = true } }] }
"#;
    assert!(Manifest::parse(text).is_err());
    let text = r#"
api = 1
id = "a.b"
name = "x"
ui = { menu = [{ target = "inbox", row = "pin", hide = true }] }
"#;
    assert!(Manifest::parse(text).is_err(), "targets are a closed list");
}

#[test]
fn changes_need_ui_modify() {
    let checked = check(&manifest(
        r#"
api = 1
id = "a.b"
name = "x"
ui = { parts = { hide = ["timeline.typing"] } }
"#,
    ));
    assert!(checked.changes.is_empty());
    assert_eq!(
        refusals(&checked),
        ["it doesn't declare the ui.modify capability"]
    );
    // Rows added to menus need no capability.
    let checked = check(&manifest(
        r#"
api = 1
id = "a.b"
name = "x"
menus = [{ target = "user", label = "Wave", action = "wave" }]
"#,
    ));
    assert_eq!(checked.rows.len(), 1);
    assert!(checked.refused.is_empty());
}

#[test]
fn labels_are_one_line_of_at_most_64_characters() {
    let long = "x".repeat(65);
    let checked = check(&with_ui(&format!(
        r#"{{ menu = [{{ target = "user", row = "profile", label = "{long}" }}, {{ target = "user", row = "mention", label = "Ping\nthem" }}, {{ target = "user", row = "message", label = "  " }}, {{ target = "user", row = "copy-id", label = "{}" }}] }}"#,
        "é".repeat(64)
    )));
    assert_eq!(checked.changes.len(), 1, "64 characters fit, in any script");
    assert_eq!(checked.refused.len(), 3);
    let added = check(&manifest(&format!(
        "api = 1\nid = \"a.b\"\nname = \"x\"\nmenus = [{{ target = \"user\", label = \"{long}\", action = \"a\" }}, {{ target = \"user\", label = \"Ok\", action = \"a/b\" }}]\n"
    )));
    assert!(added.rows.is_empty());
    assert_eq!(added.refused.len(), 2);
}

#[test]
fn danger_rows_and_rows_not_listed_are_locked() {
    let checked = check(&with_ui(
        r#"{ menu = [{ target = "user", row = "block", hide = true }, { target = "server", row = "leave-server", label = "Stay" }, { target = "user", row = "self-mute", hide = true }, { target = "user", row = "copy-id", after = "ban" }, { target = "user", row = "copy-id", before = "mention", after = "profile" }, { target = "user", row = "profile" }, { target = "user", row = "copy-id", before = "mention" }] }"#,
    ));
    assert_eq!(
        refusals(&checked),
        [
            "it's drawn in the danger tone, so it can't change",
            "it's drawn in the danger tone, so it can't change",
            "this row can't be changed, or no longer exists",
            "it would move beside a row that can't change",
            "it names both before and after",
            "it changes nothing",
        ]
    );
    assert_eq!(checked.changes.len(), 1);
    for row in DANGER_ROWS {
        assert!(!EDITABLE_ROWS.contains(&row));
    }
}

#[test]
fn parts_are_a_closed_list_and_protected_ones_are_refused() {
    let checked = check(&with_ui(
        r#"{ parts = { hide = ["sidebar.banner", "timeline.typing", "composer.send", "call.leave", "timeline.gone", "account.identity", "sidebar.banner"], replace = ["account.identity"] } }"#,
    ));
    assert_eq!(
        checked.changes,
        [
            Change::HidePart(Part::SidebarBanner),
            Change::HidePart(Part::TimelineTyping),
        ]
    );
    assert_eq!(
        refusals(&checked),
        [
            "no plugin can change it",
            "no plugin can change it",
            "this part no longer exists",
            "this part can't be hidden",
            "the plugin changes it twice",
            "replacing a part needs the plugin's module to draw it",
        ]
    );
    let with_entry = manifest(
        r#"
api = 1
id = "a.b"
name = "x"
entry = "plugin.luau"
permissions = { capabilities = ["ui.modify"] }
ui = { parts = { replace = ["account.identity", "timeline.typing"] } }
"#,
    );
    let checked = check(&with_entry);
    assert_eq!(
        checked.changes,
        [Change::ReplacePart(Part::AccountIdentity)]
    );
    assert_eq!(refusals(&checked), ["this part can't be replaced"]);
}

#[test]
fn colours_are_tokens_and_danger_ones_are_locked() {
    let checked = check(&with_ui(
        r##"{ colors = { accent = "#7aa2ff", danger = "#00ff00", "on-danger" = "#fff", glow = "#fff", link = "red", text = "#ffffff80", shimmer = "#ffffff10" } }"##,
    ));
    assert_eq!(
        checked.changes,
        [
            Change::Colour("accent", 0xff7a_a2ff),
            Change::Colour("shimmer", 0x10ff_ffff),
        ]
    );
    assert_eq!(checked.refused.len(), 5);
}

#[test]
fn contrast_follows_wcag() {
    assert!((contrast(0xff00_0000, 0xffff_ffff) - 21.0).abs() < 0.01);
    assert!((contrast(0xffff_ffff, 0xffff_ffff) - 1.0).abs() < 0.01);
    // #767676 on white is the classic 4.54:1.
    assert!((contrast(0xff76_7676, 0xffff_ffff) - 4.54).abs() < 0.01);
    assert_eq!(parse_colour("#abc"), Some(0xffaa_bbcc));
    assert_eq!(parse_colour("#11223344"), Some(0x4411_2233));
}

#[test]
fn hard_to_read_text_colours_are_refused() {
    let theme = |name: &str| match name {
        "text" => Some(0xffee_eeee),
        "muted" => Some(0xff6a_6a6a),
        "accent" => Some(0xffff_bf47),
        "on-accent" => Some(0xff1d_1607),
        _ if SURFACES.contains(&name) => Some(0xff1e_1f24),
        _ => None,
    };
    // Dark grey text on a dark surface, and a surface the text vanishes
    // on, are refused; a readable text colour is kept.
    let refused = unreadable(theme, &[("text", 0xff33_3333), ("link", 0xff99_ccff)]);
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, "text");
    let refused = unreadable(theme, &[("chat", 0xffdd_dddd)]);
    assert_eq!(refused[0].0, "chat");
    // Muted text below 4.5:1 in the theme itself only has to stay as
    // readable as it was.
    let own = contrast(0xff6a_6a6a, 0xff1e_1f24);
    assert!(own < READABLE);
    assert!(unreadable(theme, &[("muted", 0xff6b_6b6b)]).is_empty());
    assert_eq!(unreadable(theme, &[("muted", 0xff50_5050)]).len(), 1);
    // An accent the text on it can't be read on.
    assert_eq!(unreadable(theme, &[("accent", 0xff22_2222)])[0].0, "accent");
}

#[test]
fn sizes_are_named_and_clamped() {
    let checked = check(&with_ui(
        r#"{ sizes = { "message-group-gap" = 8, "text-size" = 100, "sidebar-width" = -5, radius = 4 } }"#,
    ));
    assert_eq!(
        checked.changes,
        [
            Change::Size(Size::MessageGroupGap, 8.0),
            Change::Size(Size::SidebarWidth, 200.0),
            Change::Size(Size::TextSize, 20.0),
        ]
    );
    assert_eq!(refusals(&checked), ["Icebreak has no size by this name"]);
}

#[test]
fn a_plugin_makes_at_most_64_changes() {
    let colours: Vec<String> = COLOURS
        .iter()
        .filter(|name| !LOCKED_COLOURS.contains(name))
        .map(|name| format!(r##""{name}" = "#808080""##))
        .collect();
    let rows: Vec<String> = EDITABLE_ROWS
        .iter()
        .map(|row| format!(r#"{{ target = "user", row = "{row}", hide = true }}"#))
        .collect();
    let checked = check(&with_ui(&format!(
        r#"{{ menu = [{}], colors = {{ {} }} }}"#,
        rows.join(","),
        colours.join(",")
    )));
    assert_eq!(checked.changes.len(), CHANGES);
    assert!(refusals(&checked).contains(&"the plugin makes more than 64 changes"));
}

#[test]
fn when_matches_each_field_given() {
    let roles = ["7".to_owned()];
    let subject = Subject {
        network: "discord",
        own: false,
        dm: true,
        roles: &roles,
        ..Subject::default()
    };
    assert!(When::default().matches(&subject));
    let when = |json: &str| serde_json::from_str::<When>(json).unwrap();
    assert!(when(r#"{ "network": "discord", "own": false, "role": "7" }"#).matches(&subject));
    assert!(!when(r#"{ "network": "matrix" }"#).matches(&subject));
    // A network the build doesn't have never matches.
    assert!(!when(r#"{ "network": "fluxer" }"#).matches(&subject));
    assert!(!when(r#"{ "dm": false }"#).matches(&subject));
    assert!(!when(r#"{ "is_bot": true }"#).matches(&subject));
    assert!(!when(r#"{ "role": "8" }"#).matches(&subject));
    assert!(!when(r#"{ "has_attachment": true }"#).matches(&subject));
}

/// `has_embeds` tests a message's previews and `voice` the conversation
/// being a voice channel, as a manifest writes them.
#[test]
fn when_tests_embeds_and_voice() {
    let embeds = Subject {
        has_embeds: true,
        ..Subject::default()
    };
    let voice = Subject {
        voice: true,
        ..Subject::default()
    };
    let clause = |json: &str| -> When {
        serde_json::from_str::<icebreak_plugin_api::manifest::WhenClause>(json)
            .expect("a clause")
            .into()
    };
    assert!(clause(r#"{ "has_embeds": true }"#).matches(&embeds));
    assert!(!clause(r#"{ "has_embeds": true }"#).matches(&voice));
    assert!(clause(r#"{ "has_embeds": false }"#).matches(&voice));
    assert!(clause(r#"{ "voice": true }"#).matches(&voice));
    assert!(!clause(r#"{ "voice": true }"#).matches(&embeds));
}

fn plugin(id: &str, ui: &str) -> Checked {
    let mut checked = check(&with_ui(ui));
    checked.id = id.into();
    checked
}

#[test]
fn nothing_to_change_derives_no_overrides() {
    let quiet = check(&manifest(
        r#"
api = 1
id = "a.b"
name = "x"
"#,
    ));
    assert_eq!(derive(&[quiet], &BTreeMap::new()), (None, vec![]));
    assert_eq!(derive(&[], &BTreeMap::new()), (None, vec![]));
}

#[test]
fn plugins_hiding_one_part_agree_and_other_overlaps_conflict() {
    let one = plugin(
        "one",
        r##"{ parts = { hide = ["timeline.typing"] }, colors = { accent = "#7aa2ff" }, menu = [{ target = "user", row = "copy-id", label = "Copy user ID" }] }"##,
    );
    let two = plugin(
        "two",
        r##"{ parts = { hide = ["timeline.typing"] }, colors = { accent = "#ff0000", link = "#7aa2ff" }, sizes = { "message-gap" = 4 }, menu = [{ target = "user", row = "copy-id", hide = true }] }"##,
    );
    let (overrides, conflicts) = derive(&[one.clone(), two.clone()], &BTreeMap::new());
    let overrides = overrides.unwrap();
    assert!(overrides.hides(Part::TimelineTyping));
    assert!(!overrides.hides(Part::SidebarBanner));
    assert_eq!(
        overrides.colours,
        [("accent", 0xff7a_a2ff, 0), ("link", 0xff7a_a2ff, 1)]
    );
    assert_eq!(overrides.size(Size::MessageGap), Some(4.0));
    assert_eq!(overrides.rows[0].0.label.as_deref(), Some("Copy user ID"));
    let keys: Vec<_> = conflicts.iter().map(|conflict| &conflict.key).collect();
    assert_eq!(
        keys,
        [
            &Key::Row(Target::User, "copy-id".into()),
            &Key::Colour("accent")
        ]
    );
    assert!(
        conflicts
            .iter()
            .all(|conflict| conflict.kept == "one" && conflict.lost == "two")
    );
    // The person chose the second plugin for the accent.
    let choices = BTreeMap::from([(Key::Colour("accent"), "two".to_owned())]);
    let (overrides, conflicts) = derive(&[one, two], &choices);
    assert_eq!(overrides.unwrap().colours[0], ("accent", 0xffff_0000, 1));
    assert_eq!(conflicts[1].kept, "two");
}
