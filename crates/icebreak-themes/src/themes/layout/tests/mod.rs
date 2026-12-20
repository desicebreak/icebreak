use super::*;

use crate::themes::package::{Mode, Package};

mod a_gel_is_read_carefully;

fn theme(layers: &str) -> Result<Package, Error> {
    Package::parse(&format!(
        "theme_api = 1\nid = \"com.example.lay\"\nname = \"Lay\"\nversion = \"1.0.0\"\n\n{layers}\n\n[variants.dark]\nbase = \"yap\"\n"
    ))
}

#[test]
fn reads_the_trim_fields() {
    use crate::themes::chrome::{Label, SystemKind};
    use crate::themes::content::NameColours;
    use crate::themes::package::art::{ArtSurface, TextRole};
    use crate::themes::package::{Role, Surface};
    let package = theme(
        r##"[colours]
mention-chip = "#5cff85"

[shape]
label = { ground = "linear(90deg, #ff4fa8, #e0458f)", text = "#0c0a0e", radius = 4, case = "lower" }
header = { ground = "#131016", text = "#f6eef3", border = 2, border_colour = "#ff4fa8" }
card_section = { ground = "#1b161e", bar = "#a3175f", bar_text = "#ffffff" }
row = { stripe = { colour = "#241521", lists = ["channels", "members"] } }

[type]
small = { size = 12 }
time = { size = 11, weight = 600 }

[art]
surfaces = { header = { texture = "grain" }, label = { texture = "paper" }, footer = { texture = "halftone", fit = "contain" } }
footer_height = 80
text = { body = { glow = { colour = "#5cff85", size = 2 } } }

[layout]
messages = "cards"
rail = "tree"
tree = { expand = "many" }
members_style = "grid"
grid = { columns = 3, size = 50 }
cards = { tab = { text = "{name}", font = "labels", colour = "#0c0a0e" } }

[content]
names = { palette = ["#5cff85", "#c8ff4a", "#7affc0"] }

[chrome]
prefix = { member_by_role = ["@", "+"] }
labels = { topic = "[{topic}]", member_count = "{n} users", day = "-- Day changed to {date} --" }
system = { join = "-->", leave = "<--", notice = "-!-" }
status = { text = "[{time}] [{name}] [{server}/{channel}] {typing}", position = "below" }
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let resolved = package.resolve(Mode::Dark).unwrap();
    let label = &resolved.shapes[&Surface::Label];
    assert!(label.ground.is_some() && label.text == Some(0xff0c_0a0e) && label.case == Some(1));
    assert_eq!(
        resolved.shapes[&Surface::CardSection].bar_text,
        Some(0xffff_ffff)
    );
    let stripe = resolved.shapes[&Surface::Row].stripe.unwrap();
    assert!(stripe.channels && stripe.members && !stripe.messages);
    assert_eq!(resolved.types[&Role::Time].weight, Some(600));
    assert!(resolved.art.surfaces.contains_key(&ArtSurface::Footer));
    assert_eq!(resolved.art.footer_height, Some(80.0));
    assert!(resolved.art.text.contains_key(&TextRole::Body));
    let layout = &resolved.layout;
    assert_eq!(layout.rail, Some(RailSide::Tree));
    assert!(layout.tree.expand_many);
    assert_eq!(layout.members_style, Some(MembersStyle::Grid));
    assert_eq!((layout.grid.columns, layout.grid.size), (3, 50.0));
    assert_eq!(layout.cards.tab.as_ref().unwrap().text, "{name}");
    assert_eq!(resolved.content.names.colours, NameColours::Palette);
    assert_eq!(resolved.content.names.palette().len(), 3);
    let chrome = &resolved.chrome;
    assert_eq!(chrome.member_by_role, ["@", "+"]);
    assert_eq!(chrome.labels[&Label::MemberCount], "{n} users");
    assert_eq!(chrome.system[&SystemKind::Join], "-->");
    assert!(!chrome.status_line.as_ref().unwrap().above);
    assert!(resolved.paint("mention-chip").is_some());
    // The same person always gets the same colour.
    let names = &resolved.content.names;
    assert_eq!(names.palette_colour("123"), names.palette_colour("123"));
}

#[test]
fn refuses_trim_out_of_its_lists() {
    for layers in [
        r#"layout = { grid = { columns = 9 } }"#,
        r#"layout = { tree = { expand = "all" } }"#,
        r#"layout = { cards = { tab = { text = "{server}" } } }"#,
        r#"chrome = { status = { text = "{weather}" } }"#,
        r#"chrome = { status = { position = "middle", text = "x" } }"#,
        r#"chrome = { prefix = { member_by_role = [] } }"#,
        r##"shape = { row = { stripe = { colour = "#000", lists = ["dms"] } } }"##,
        r#"shape = { label = { case = "title" } }"#,
        r##"content = { names = { palette = ["#fff"] } }"##,
    ] {
        assert!(theme(layers).is_err(), "{layers}");
    }
}

#[test]
fn reads_every_layout_field() {
    let package = theme(
        r##"[layout]
rail = "top"
members = "left"
composer = "top"
messages = "irc"
chat_max_width = 900
chat_avatars = false
irc = { time_width = 56, nick_width = 120, separator = "│", rule = true }
bubbles = { max_width = 70, own = "#ff71ce", other = "#202020", own_text = "#000000", radius = 18 }
cards = { tilt = 1.5, gap = 8, padding = 12, ground = "#202020" }

[shape]
outline_width = 2
toggle = { radius = 0 }
borders = { card = "dashed", divider = { style = "dotted", gap = 3, width = 2, colour = "#141414" } }

[type]
names = { size = 15, style = "ransom", fonts = ["a.ttf", "b.otf"], papers = [["#ffffff", "#000000"], ["#ff71ce", "#141414"]] }
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let resolved = package.resolve(Mode::Dark).unwrap();
    let layout = &resolved.layout;
    assert_eq!(layout.rail, Some(RailSide::Top));
    assert_eq!(layout.members, Some(MembersSide::Left));
    assert_eq!(layout.composer, Some(ComposerSide::Top));
    assert_eq!(layout.messages, Some(MessageStyle::Irc));
    assert_eq!(layout.chat_max_width, Some(900.0));
    assert_eq!(layout.chat_avatars, Some(false));
    assert_eq!(layout.outline_width, Some(2.0));
    assert_eq!(layout.irc.time_width, Some(56.0));
    assert_eq!(layout.irc.nick_width, Some(120.0));
    assert_eq!(layout.irc.separator.as_deref(), Some("│"));
    assert_eq!(layout.irc.rule, Some(true));
    assert_eq!(layout.bubbles.max_width, Some(70.0));
    assert_eq!(layout.bubbles.own, Some(Paint::Colour(0xffff_71ce)));
    assert_eq!(layout.bubbles.other, Some(Paint::Colour(0xff20_2020)));
    assert_eq!(layout.bubbles.own_text, Some(0xff00_0000));
    assert_eq!(layout.bubbles.radius, Some(18.0));
    assert_eq!(layout.cards.tilt, Some(1.5));
    assert_eq!(layout.cards.gap, Some(8.0));
    assert_eq!(layout.cards.padding, Some(12.0));
    assert_eq!(layout.cards.ground, Some(0xff20_2020));
    let card = layout.borders[&BorderPlace::Card];
    assert_eq!(
        (card.stroke, card.dash, card.gap, card.width),
        (Stroke::Dashed, 6.0, 4.0, None)
    );
    let divider = layout.borders[&BorderPlace::Divider];
    assert_eq!(divider.stroke, Stroke::Dotted);
    assert_eq!(divider.gap, 3.0);
    assert_eq!(divider.width, Some(2.0));
    assert_eq!(divider.colour, Some(0xff14_1414));
    let names = layout.names.as_ref().unwrap();
    assert_eq!(
        names.papers,
        vec![(0xffff_ffff, 0xff00_0000), (0xffff_71ce, 0xff14_1414)]
    );
    assert!(!layout.is_stock());
    // Ransom fonts are the theme's fonts, which an install copies and
    // the check parses.
    let fonts: Vec<_> = resolved
        .fonts()
        .into_iter()
        .map(|font| font.to_owned())
        .collect();
    assert_eq!(fonts, vec![PathBuf::from("a.ttf"), PathBuf::from("b.otf")]);
    let files = package.files();
    assert!(files.contains(&PathBuf::from("a.ttf")) && files.contains(&PathBuf::from("b.otf")));
    let stock = theme("").unwrap().resolve(Mode::Dark).unwrap();
    assert!(stock.layout.is_stock());
}

#[test]
fn reads_the_hover_bar_rows_and_card_extras() {
    let package = theme(
        r##"[colours]
actions = "#202020"
actions-hover = "#ff71ce33"

[shape]
actions = { radius = 0, border = 2, border_colour = "#141414", shadow = { blur = 0, x = 4, y = 4, colour = "#ff48b0" } }
row = { radius = 6, inset = [8, 2] }
borders = { actions = "dashed" }

[art]
surfaces = { actions = { texture = "paper", opacity = 0.3 } }
glass = { surfaces = ["actions"] }
events = { row = { effect = "highlighter", colour = "#f3e37a" } }

[layout]
messages = "cards"

[layout.cards]
shadow = { blur = 0, x = 5, y = 6, colour = "#14141440" }
art = [
    { image = "art/tape.png", position = "bottom right", size = [84, 22], offset = [-12, 3], rotation = -5 },
    { texture = "kraft" }
]
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let resolved = package.resolve(Mode::Dark).unwrap();
    use crate::themes::package::Surface;
    use crate::themes::package::art::{ArtSurface, EventSlot};
    let actions = &resolved.shapes[&Surface::Actions];
    assert_eq!(actions.border, Some(2.0));
    assert_eq!(
        actions.shadow.map(|shadow| (shadow.x, shadow.blur)),
        Some((4.0, 0.0))
    );
    assert_eq!(resolved.shapes[&Surface::Row].inset, Some((8.0, 2.0)));
    assert!(resolved.paint("actions-hover").is_some());
    assert!(resolved.layout.borders.contains_key(&BorderPlace::Actions));
    assert!(resolved.art.surfaces.contains_key(&ArtSurface::Actions));
    assert!(resolved.art.events.contains_key(&EventSlot::Row));
    let cards = &resolved.layout.cards;
    assert_eq!(cards.shadow.map(|shadow| shadow.y), Some(6.0));
    assert_eq!(cards.art.len(), 2);
    let tape = &cards.art[0];
    assert!(tape.bottom);
    assert_eq!(tape.across, 1.0);
    assert_eq!(tape.size, Some((84.0, 22.0)));
    assert_eq!(tape.offset, (-12.0, 3.0));
    assert_eq!(tape.rotation, -5.0);
    assert!(!cards.art[1].bottom);
    assert_eq!(resolved.layout.files(), vec![PathBuf::from("art/tape.png")]);
    assert!(package.files().contains(&PathBuf::from("art/tape.png")));

    // A row's inset alone, and an inset on any other surface is noted.
    let package = theme("shape = { row = { inset = 4 }, card = { inset = 4 } }").unwrap();
    let resolved = package.resolve(Mode::Dark).unwrap();
    assert_eq!(resolved.shapes[&Surface::Row].inset, Some((4.0, 0.0)));
    assert!(
        package
            .notes
            .iter()
            .any(|note| note.contains("shape.card.inset")),
        "{:?}",
        package.notes
    );
}

#[test]
fn reads_gel_bubbles_card_choices_and_the_collapsed_list() {
    let package = theme(
        r##"[layout]
messages = "bubbles"
members = "collapsed"

[layout.bubbles]
other = "linear(#ffffff, #e8eef8 80%)"

[layout.bubbles.own]
ground = "linear(180deg, #7fd4ff, #2a7fff)"
art = [
    { image = "art/gloss.png", fit = "stretch", opacity = 0.6 },
    { texture = "grain", size = [40, 12], position = "top right" }
]

[layout.cards]
stagger = 18
tint_art = true
art = [
    { image = ["art/tape-a.png", "art/tape-b.png", "art/tape-c.png"], position = "top", size = [72, 20] },
    { texture = "paper", position = "bottom", size = ["full", 10] },
    { texture = "kraft" },
    { texture = "grain" }
]

[art]
glass = { gap = 48 }
surfaces = { profile-pane = { image = "art/pad.png", size = [96, 96], position = [0.5, 0.9] } }
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let resolved = package.resolve(Mode::Dark).unwrap();
    let layout = &resolved.layout;
    assert_eq!(layout.members, Some(MembersSide::Collapsed));
    assert_eq!(MembersSide::Collapsed.index(), 3);
    assert!(matches!(layout.bubbles.own, Some(Paint::Linear { .. })));
    assert_eq!(
        layout.bubbles.other.as_ref().map(Paint::colours),
        Some(vec![0xffff_ffff, 0xffe8_eef8])
    );
    assert_eq!(layout.bubbles.own_art.len(), 2);
    assert_eq!(layout.bubbles.own_art[1].size, Some((40.0, 12.0)));
    assert!(layout.bubbles.other_art.is_empty());
    let cards = &layout.cards;
    assert_eq!(cards.stagger, Some(18.0));
    assert!(cards.tint_art);
    assert_eq!(cards.art.len(), MAX_CARD_ART);
    assert_eq!(
        cards.art[0].choices,
        vec![
            PathBuf::from("art/tape-b.png"),
            PathBuf::from("art/tape-c.png")
        ]
    );
    assert!(cards.art[1].full && cards.art[1].bottom);
    let files = layout.files();
    for file in [
        "art/gloss.png",
        "art/tape-a.png",
        "art/tape-b.png",
        "art/tape-c.png",
    ] {
        assert!(files.contains(&PathBuf::from(file)), "{file} in {files:?}");
        assert!(package.files().contains(&PathBuf::from(file)), "{file}");
    }
    use crate::themes::package::art::ArtSurface;
    assert_eq!(
        resolved.art.glass.as_ref().map(|glass| glass.gap),
        Some(48.0)
    );
    let pane = &resolved.art.surfaces[&ArtSurface::ProfilePane][0];
    assert_eq!(pane.size, Some((96.0, 96.0)));
    assert_eq!(pane.position, (0.5, 0.9));
}

#[test]
fn reads_a_drawn_gel_on_bubbles() {
    let package = theme(
        r##"[layout]
messages = "bubbles"

[layout.bubbles]
padding = [14, 9]
other = { ground = "#ffffff", gloss = {} }

[layout.bubbles.own]
ground = "linear(180deg, #2a7fff, #0b4fb8)"
gloss = { from = 0.5, to = 0.05, height = 0.45, max = 20, inset = [3, 1], radius = 8 }
glow = { colour = "#8fd8ff80", height = 10 }
rim = { light = "#ffffffaa", dark = "#06307a" }
shadow = { blur = 6, y = 2, colour = "#0b3a8040" }
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let resolved = package.resolve(Mode::Dark).unwrap();
    let bubbles = &resolved.layout.bubbles;
    assert_eq!(bubbles.padding, Some((14.0, 9.0)));
    let gel = &bubbles.own_gel;
    let gloss = gel.gloss.unwrap();
    assert_eq!(
        (gloss.from, gloss.to, gloss.height, gloss.max),
        (0.5, 0.05, 0.45, 20.0)
    );
    assert_eq!((gloss.inset, gloss.radius), ((3.0, 1.0), Some(8.0)));
    assert_eq!(
        gel.glow,
        Some(Glow {
            colour: 0x808f_d8ff,
            height: 10.0
        })
    );
    assert_eq!(
        (gel.rim_light, gel.rim_dark),
        (Some(0xaaff_ffff), Some(0xff06_307a))
    );
    assert_eq!(gel.shadow.map(|shadow| shadow.blur), Some(6.0));
    // A gloss's own defaults.
    let plain = bubbles.other_gel.gloss.unwrap();
    assert_eq!((plain.from, plain.to, plain.max), (0.6, 0.1, 24.0));
    assert!(bubbles.other_gel.glow.is_none());
    // Unset, nothing is drawn.
    let stock = theme("layout = { messages = \"bubbles\" }").unwrap();
    let stock = stock.resolve(Mode::Dark).unwrap();
    assert!(stock.layout.bubbles.own_gel.is_empty() && stock.layout.bubbles.other_gel.is_empty());
    assert_eq!(stock.layout.bubbles.padding, None);
}

#[test]
fn a_gloss_and_a_glow_say_how_much_they_lay_where_text_is() {
    let gloss = Gloss {
        colour: 0xffff_ffff,
        from: 0.6,
        to: 0.0,
        height: 0.5,
        max: 20.0,
        inset: (2.0, 2.0),
        radius: None,
    };
    // Above its top, the whole of `from`; halfway down, half.
    assert!((gloss.alpha_below(0.0) - 0.6).abs() < 1e-6);
    assert!((gloss.alpha_below(12.0) - 0.3).abs() < 1e-6);
    assert_eq!(gloss.alpha_below(22.0), 0.0);
    // A gloss that brightens downward is at its brightest at its edge.
    let rising = Gloss {
        from: 0.1,
        to: 0.4,
        ..gloss
    };
    assert!((rising.alpha_below(15.0) - 0.4).abs() < 1e-6);
    // A translucent colour lays less.
    let faint = Gloss {
        colour: 0x80ff_ffff,
        ..gloss
    };
    assert!((faint.alpha_below(0.0) - 0.6 * 128.0 / 255.0).abs() < 1e-6);
    let glow = Glow {
        colour: 0xffff_ffff,
        height: 10.0,
    };
    assert!((glow.alpha_above(6.0) - 0.4).abs() < 1e-6);
    assert_eq!(glow.alpha_above(12.0), 0.0);
}
