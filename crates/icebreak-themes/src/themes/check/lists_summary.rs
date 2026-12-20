use super::*;
use crate::themes::package::{Mode, Package};

#[test]
fn the_summary_names_the_lists() {
    let package = Package::parse(
        r##"theme_api = 1
id = "dev.example.lists"
name = "Lists"
version = "1.0.0"

[layout]
rail_tiles = { shape = "card", label = "inside", selected = { offset = [6, 0] } }
channel_rows = { height = 40, meta = { voice = "voice · {n}" } }
member_rows = { avatar = { size = 0 }, meta = { online = "online" } }

[variants.dark]
base = "yap"
"##,
    )
    .unwrap();
    let lines = looks(&package.resolve(Mode::Dark).unwrap());
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("rail tiles: card 44×52, label inside")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line == "channel rows: 40 px, custom voice counts"),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line == "member rows: no avatar, meta words"),
        "{lines:?}"
    );
}
