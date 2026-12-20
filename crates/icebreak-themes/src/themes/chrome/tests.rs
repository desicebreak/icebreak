use super::*;
use crate::themes::package::{Mode, Package};

fn theme(chrome: &str) -> Result<Package, Error> {
    Package::parse(&format!(
        "theme_api = 1\nid = \"com.example.chrome\"\nname = \"Chrome\"\nversion = \"1.0.0\"\n\n[chrome]\n{chrome}\n\n[variants.dark]\nbase = \"yap\"\n"
    ))
}

#[test]
fn reads_every_chrome_field() {
    let package = theme(
        r##"time = "[HH:MM]"
hide = ["member-avatars", "header-buttons", "reaction-chips"]

[chrome.labels]
members_title = "$ who"
members_group = "{role} ({n})"
composer = "$ {channel}"
new = "-- new --"
typing = "{name} typing ({n})"
rail_footer = "~ $ cd {server}"
reaction = "(+{n})"

[chrome.prefix]
channel = "./"
author = "<"

[chrome.suffix]
author = ">"
server = "/"

[chrome.rail]
mode = "text"
width = 150

[chrome.composer]
caret = "block"
prompt = "$"

[chrome.members.columns]
online = "pts/{n}"
idle = "idle"

[chrome.tree]
lists = ["channels", "members", "replies"]
colour = "faint"

[chrome.folders]
closed = ">"
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let chrome = package.resolve(Mode::Dark).unwrap().chrome;
    assert_eq!(chrome.labels[&Label::MembersTitle], "$ who");
    assert_eq!(chrome.prefix[&Place::Channel], "./");
    assert_eq!(chrome.suffix[&Place::Author], ">");
    assert_eq!(chrome.time, Some(("[".into(), "]".into())));
    assert!(chrome.hide.contains(&Hide::HeaderButtons));
    assert!(chrome.rail_text());
    assert_eq!(chrome.rail_width, Some(150.0));
    assert_eq!(chrome.caret, Some(Caret::Block));
    assert_eq!(chrome.prompt.as_deref(), Some("$"));
    assert_eq!(chrome.status[&Presence::Online], "pts/{n}");
    assert!(chrome.tree.contains(&TreeList::Replies) && !chrome.tree.contains(&TreeList::Rail));
    assert_eq!(chrome.tree_ink, Some(TreeInk::Faint));
    let folders = chrome.folders.clone().unwrap();
    assert_eq!(
        (
            folders.open.as_str(),
            folders.closed.as_str(),
            folders.suffix.as_str()
        ),
        ("▾", ">", "/")
    );
    assert!(!chrome.is_stock());
}

#[test]
fn a_theme_names_the_slider_its_text_rail_edge_drags() {
    let package = theme(r#"rail = { mode = "text", resize = "width" }"#).unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let chrome = package.resolve(Mode::Dark).unwrap().chrome;
    assert_eq!(chrome.rail_resize.as_deref(), Some("width"));
    let stock = theme(r#"rail = { mode = "text" }"#).unwrap();
    assert_eq!(stock.resolve(Mode::Dark).unwrap().chrome.rail_resize, None);
    assert!(theme(r#"rail = { resize = true }"#).is_err());
}

#[test]
fn refuses_unknown_placeholders_markup_breaks_and_long_text() {
    let error = theme(r#"labels = { new = "{n} new" }"#).unwrap_err();
    assert!(
        error.0.contains("chrome.labels.new") && error.0.contains("none"),
        "{error}"
    );
    let error = theme(r#"labels = { composer = "{server}" }"#).unwrap_err();
    assert!(error.0.contains("{channel}"), "{error}");
    assert!(theme(r#"labels = { new = "a\nb" }"#).is_err());
    assert!(theme("prefix = { author = \"\\u202e<\" }").is_err());
    assert!(theme(r#"prefix = { author = "123456789" }"#).is_err());
    assert!(theme(r#"time = "[HH]""#).is_err());
    assert!(theme(r#"rail = { width = 40 }"#).is_err());
    assert!(theme(r#"composer = { prompt = "user@host $" }"#).is_err());
    assert!(theme(r#"tree = { colour = "glow" }"#).is_err());
    let hex = theme(r##"tree = { lists = ["rail"], colour = "#2E7D45" }"##).unwrap();
    assert_eq!(
        hex.resolve(Mode::Dark).unwrap().chrome.tree_colour,
        Some(0xff2e7d45)
    );
}

#[test]
fn a_hybrid_rail_is_a_text_rail_with_icons() {
    let package = theme(r#"rail = { mode = "hybrid" }"#).unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let chrome = package.resolve(Mode::Dark).unwrap().chrome;
    assert!(chrome.rail_text() && chrome.rail_hybrid());
    assert!(chrome.summary().contains(&"hybrid rail".to_owned()));
    assert!(!chrome.summary().contains(&"text rail".to_owned()));
    let text = theme(r#"rail = { mode = "text" }"#).unwrap();
    let chrome = text.resolve(Mode::Dark).unwrap().chrome;
    assert!(chrome.rail_text() && !chrome.rail_hybrid());
}

#[test]
fn hiding_server_icons_keeps_text_rows_even_in_hybrid_mode() {
    let package = theme("hide = [\"server-icons\"]\nrail = { mode = \"hybrid\" }").unwrap();
    let chrome = package.resolve(Mode::Dark).unwrap().chrome;
    assert!(chrome.rail_text() && !chrome.rail_hybrid());
}

#[test]
fn rail_tiles_conflict_only_with_explicit_text_or_hybrid_modes() {
    let with_tiles = |mode: &str| {
        Package::parse(&format!(
            "theme_api = 1\nid = \"com.example.rail\"\nname = \"Rail\"\nversion = \"1.0.0\"\n\n[chrome]\nhide = [\"server-icons\"]\nrail = {{ mode = \"{mode}\" }}\n\n[layout.rail_tiles]\n\n[variants.dark]\nbase = \"yap\"\n"
        ))
    };
    with_tiles("icons").unwrap();
    assert!(with_tiles("text").is_err());
    assert!(with_tiles("hybrid").is_err());
}

#[test]
fn a_theme_sizes_the_text_rail_rows_within_range() {
    let package = theme(
        r#"[chrome.rail]
mode = "hybrid"

[chrome.rail.rows]
height = 34
radius = 17
gap = 4
padding = 9
spacing = 8
icon = 16
text = 14
selected = "neutral"
"#,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let rows = package.resolve(Mode::Dark).unwrap().chrome.rail_rows;
    assert_eq!(
        rows,
        RailRows {
            height: Some(34.0),
            radius: Some(17.0),
            gap: Some(4.0),
            padding: Some(9.0),
            spacing: Some(8.0),
            icon: Some(16.0),
            text: Some(14.0),
            selected: Some(RailSelected::Neutral),
        }
    );
    assert!(theme(r#"rail = { rows = { height = 60 } }"#).is_err());
    assert!(theme(r#"rail = { rows = { selected = "glow" } }"#).is_err());
    let noted = theme(r#"rail = { rows = { shadow = 2 } }"#).unwrap();
    assert_eq!(noted.notes.len(), 1, "{:?}", noted.notes);
}

#[test]
fn unknown_names_are_noted() {
    let package = theme(
        "labels = { footer = \"x\" }\nprefix = { emoji = \"x\" }\nhide = [\"everything\"]\nsparkle = 1",
    )
    .unwrap();
    assert_eq!(package.notes.len(), 4, "{:?}", package.notes);
    assert!(package.resolve(Mode::Dark).unwrap().chrome.is_stock());
}

#[test]
fn a_variant_adds_to_the_shared_chrome() {
    let package = Package::parse(
        r##"theme_api = 1
id = "com.example.chrome"
name = "Chrome"
version = "1.0.0"

[chrome.prefix]
channel = "#"

[chrome.labels]
new = "new"

[variants.dark]
base = "yap"

[variants.dark.chrome.prefix]
channel = "./"
"##,
    )
    .unwrap();
    let chrome = package.resolve(Mode::Dark).unwrap().chrome;
    assert_eq!(chrome.prefix[&Place::Channel], "./");
    assert_eq!(chrome.labels[&Label::New], "new");
}

#[test]
fn reads_the_top_bar_the_console_and_the_face() {
    let package = theme(
        r##"font = "code"

[chrome.topbar]
workspaces = 6
from = "folders"
centre = "{name}@{server}"
right = "{now_playing}  {time}"
height = 24
size = 11
underline = "#9e263b"
effect = "decrypt"

[chrome.composer]
style = "console"
prompt = "guest@hurt:~$"
caret = "block"
caret_colour = "#9e263b"
focus_line = "#9e263b"
draw = 300
typing = 40
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let chrome = package.resolve(Mode::Dark).unwrap().chrome;
    assert_eq!(chrome.font, Some(Role::Code));
    let bar = chrome.topbar.clone().unwrap();
    assert_eq!((bar.workspaces, bar.from), (6, Workspaces::Folders));
    assert_eq!(bar.centre, "{name}@{server}");
    assert!(bar.shows_time() && bar.shows_playing());
    assert_eq!(bar.underline, Some(0xff9e263b));
    assert_eq!(bar.effect, BarEffect::Decrypt);
    let console = chrome.console.clone().unwrap();
    assert_eq!(console.caret, Some(0xff9e263b));
    assert_eq!((console.draw, console.typing), (300.0, 40.0));
    assert_eq!(chrome.prompt.as_deref(), Some("guest@hurt:~$"));
    let summary = chrome.summary().join(", ");
    assert!(
        summary.contains("code face") && summary.contains("top bar (6 workspaces)"),
        "{summary}"
    );
    assert!(summary.contains("console composer"), "{summary}");
}

#[test]
fn refuses_a_long_prompt_without_the_console_and_bad_bars() {
    assert!(theme(r#"composer = { prompt = "guest@hurt:~$" }"#).is_err());
    assert!(theme(r##"composer = { focus_line = "#fff" }"##).is_err());
    assert!(theme(r#"composer = { style = "pill" }"#).is_err());
    assert!(theme(r#"topbar = { workspaces = 12 }"#).is_err());
    let error = theme(r#"topbar = { centre = "{topic}" }"#).unwrap_err();
    assert!(error.0.contains("{now_playing}"), "{error}");
    assert!(theme(r#"font = "fraktur""#).is_err());
}

#[test]
fn fills_placeholders() {
    assert_eq!(
        fill("{role} — {n}", &[("role", "Leads"), ("n", "2")]),
        "Leads — 2"
    );
    assert_eq!(fill("$ {channel}", &[("channel", "general")]), "$ general");
    assert_eq!(fill("{x} {", &[("n", "1")]), "{x} {");
    assert_eq!(fill("pts/{n}", &[]), "pts/");
    assert_eq!(split_group("Leads — 2"), ("Leads", "2"));
    assert_eq!(split_group("Online"), ("Online", ""));
    assert_eq!(split_typing("Sam is typing..."), ("Sam".into(), 1));
    assert_eq!(
        split_typing("Sam, Riley and Jo are typing..."),
        ("Sam, Riley and Jo".into(), 3)
    );
    assert_eq!(split_typing("Several people are typing...").1, 4);
}

#[test]
fn reads_box_frames_and_counts() {
    let package = theme(
        r##"[chrome.box]
chars = "++++-|"
title = "[ {name} ]"
titles = { members = "[ who: {n} ]" }
panes = ["chat", "members"]
colour = "#2E7D45"
size = 16

[chrome.tree]
lists = ["channels"]
counts = { mentions = "[{n}!]", unread = "(*)", colour = "loud" }
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let chrome = package.resolve(Mode::Dark).unwrap().chrome;
    let frame = chrome.box_frame.clone().unwrap();
    assert_eq!(frame.chars, ['+', '+', '+', '+', '-', '|']);
    assert_eq!(frame.title_for(Pane::Chat), "[ {name} ]");
    assert_eq!(frame.title_for(Pane::Members), "[ who: {n} ]");
    assert!(frame.panes.contains(&Pane::Chat) && !frame.panes.contains(&Pane::Sidebar));
    assert_eq!(frame.colour, Some(0xff2e7d45));
    assert_eq!(frame.size, 16.0);
    let counts = chrome.counts.clone().unwrap();
    assert_eq!(counts.mentions, "[{n}!]");
    assert_eq!(counts.unread, "(*)");
    assert_eq!(counts.ink, Some(CountInk::Loud));
    assert!(
        chrome
            .summary()
            .iter()
            .any(|part| part == "box frames (chat, members)")
    );
    assert!(chrome.summary().iter().any(|part| part == "row counts"));
    // Left out, every pane is framed in the stock characters.
    let plain = theme("box = {}").unwrap();
    let frame = plain.resolve(Mode::Dark).unwrap().chrome.box_frame.unwrap();
    assert_eq!(frame.chars, BOX_CHARS);
    assert_eq!(frame.panes.len(), 3);
    assert_eq!(
        fill(frame.title_for(Pane::Sidebar), &[("name", "Night Owls")]),
        "[ Night Owls ]"
    );
}

#[test]
fn refuses_bad_box_frames_and_counts() {
    assert!(theme(r#"box = { chars = "┌┐└┘─" }"#).is_err());
    assert!(theme(r#"box = { chars = "┌┐└┘ │" }"#).is_err());
    assert!(theme(r#"box = { title = "[ {channel} ]" }"#).is_err());
    assert!(theme(r#"box = { size = 40 }"#).is_err());
    assert!(theme(r#"box = { colour = "glow" }"#).is_err());
    assert!(theme(r#"tree = { counts = { mentions = "(!)" } }"#).is_err());
    assert!(theme(r#"tree = { counts = { unread = "{n} new" } }"#).is_err());
    assert!(theme(r#"tree = { counts = { mentions = "[{n} mentions here]" } }"#).is_err());
    assert!(theme(r#"tree = { counts = { colour = "pink" } }"#).is_err());
    let noted = theme(r#"box = { panes = ["rail"], glow = 1 }"#).unwrap();
    assert_eq!(noted.notes.len(), 2, "{:?}", noted.notes);
}

#[test]
fn the_template_reads_without_notes() {
    let package = Package::parse(include_str!(
        "../../../../../assets/themes/template/theme.toml"
    ))
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    assert!(!package.resolve(Mode::Dark).unwrap().chrome.is_stock());
}
