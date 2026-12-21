use super::*;

/// `{ "colour": "#A991DD", "width": 2, "style": "dotted", "inset": 10 }`:
/// solid, dashed or dotted, 1 to 4 pixels.
pub(super) fn read_rule(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Rule, Error> {
    let mut rule = Rule {
        colour: 0xff00_0000,
        width: 1.0,
        style: RuleStyle::Solid,
        inset: 0.0,
    };
    let mut coloured = false;
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "colour" => {
                rule.colour = colour_at(value, &here)?;
                coloured = true;
            }
            "width" => rule.width = number(value, &here, (1.0, 4.0))?,
            "inset" => rule.inset = number(value, &here, (0.0, 32.0))?,
            "style" => {
                rule.style = match value.as_str() {
                    Some("solid") => RuleStyle::Solid,
                    Some("dashed") => RuleStyle::Dashed,
                    Some("dotted") => RuleStyle::Dotted,
                    _ => return Err(Error(format!("\"{here}\" is solid, dashed or dotted"))),
                }
            }
            _ => notes.push(format!("\"{here}\" isn't something a rule takes; ignored")),
        }
    }
    if !coloured {
        return Err(Error(format!("\"{place}\" needs a \"colour\"")));
    }
    Ok(rule)
}

/// A channel row's selected look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelSelected {
    pub frame: Option<TileArt>,
    pub prefix: String,
    /// A picture in place of the prefix's characters, such as a pixel
    /// triangle a font doesn't have.
    pub prefix_art: Option<TileArt>,
    pub prefix_colour: Option<u32>,
    pub blink_ms: f32,
    pub after: Option<TileArt>,
    pub underline: Option<Underline>,
}

/// A channel row's icon.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RowIcon {
    pub size: Option<f32>,
    /// Between the icon and the name.
    pub gap: Option<f32>,
    pub colour: Option<u32>,
    pub hover: Option<u32>,
    pub selected: Option<u32>,
    /// Takes the name's colour in every state.
    pub follow_ink: bool,
}

/// A list's mention count: its ground, its number's colour and its corner.
/// Destructive red stays Icebreak's own (`danger` can't be themed); a list's
/// count may take the theme's colours instead.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MentionBadge {
    pub ground: Option<u32>,
    pub ink: Option<u32>,
    pub radius: Option<f32>,
}

pub(super) fn read_badge(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<MentionBadge, Error> {
    let mut badge = MentionBadge::default();
    for (key, value) in object(value, place)? {
        let at = format!("{place}.{key}");
        match key.as_str() {
            "ground" => badge.ground = Some(colour_at(value, &at)?),
            "ink" => badge.ink = Some(colour_at(value, &at)?),
            "radius" => badge.radius = Some(number(value, &at, (0.0, 12.0))?),
            _ => notes.push(format!(
                "\"{at}\" isn't something a mention badge takes; ignored"
            )),
        }
    }
    Ok(badge)
}

/// A row list's right-hand words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelMeta {
    pub unread: Option<UnreadMark>,
    pub unread_glyph: Option<Glyph>,
    /// "voice · {n}": {n} is how many are in it.
    pub voice: String,
    pub font: Option<FontRole>,
    pub size: Option<f32>,
    pub colour: Option<u32>,
    /// Pixels between it and the row's right edge.
    pub inset: Option<f32>,
    pub badge: MentionBadge,
}

/// A list's headings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Headers {
    pub font: Option<FontRole>,
    pub size: Option<f32>,
    pub weight: Option<f32>,
    pub case: Option<Case>,
    /// With {name}, {n} (a category's place) or {role} and {n} (a group's
    /// count).
    pub text: String,
    pub style: HeaderStyle,
    pub height: Option<f32>,
    pub colour: Option<u32>,
    pub frame: Option<TileArt>,
    /// The frame spans the heading's width (inset 6 px), not just the words.
    pub fill: bool,
    /// Pixels before the words.
    pub inset: Option<f32>,
    /// `false` leaves out a category's collapse chevron.
    pub chevron: Option<bool>,
    /// A hard shadow under the words: colour, x, y.
    pub shadow: Option<(u32, f32, f32)>,
}

/// A colour and an offset: `{ "colour": "#FF48B0B0", "x": 2, "y": 1 }`.
pub(super) fn read_offset_shadow(value: &Value, place: &str) -> Result<(u32, f32, f32), Error> {
    let mut shadow = (0xff00_0000, 0.0, 1.0);
    for (key, value) in object(value, place)? {
        let at = format!("{place}.{key}");
        match key.as_str() {
            "colour" => shadow.0 = colour_at(value, &at)?,
            "x" => shadow.1 = number(value, &at, (-8.0, 8.0))?,
            "y" => shadow.2 = number(value, &at, (-8.0, 8.0))?,
            _ => return Err(Error(format!("\"{at}\" isn't something a shadow takes"))),
        }
    }
    Ok(shadow)
}

/// A channel row's text colours over its art.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ink {
    pub read: Option<u32>,
    pub unread: Option<u32>,
    pub selected: Option<u32>,
    pub muted: Option<u32>,
    /// A shadow a pixel under the selected row's name.
    pub selected_shadow: Option<u32>,
    /// A read row's name under the pointer.
    pub hover: Option<u32>,
}

/// `layout.channel_rows`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelRows {
    pub height: Option<f32>,
    pub gap: Option<f32>,
    pub font: Option<FontRole>,
    pub size: Option<f32>,
    pub weight: Option<f32>,
    pub case: Option<Case>,
    pub inset: Option<f32>,
    pub frame: Vec<TileArt>,
    pub fit_text: bool,
    pub tilt: f32,
    pub separator: Option<Separator>,
    pub selected: ChannelSelected,
    pub hover: Option<HoverKind>,
    pub hover_amount: Option<f32>,
    pub hover_ms: f32,
    /// The ground a row lights to under the pointer: none, the `hover`
    /// colour or `row-hover`; none by default when the row has art, else
    /// `hover` as stock.
    pub hover_ground: Option<HoverGround>,
    /// The frame's opacity under the pointer.
    pub hover_frame_opacity: Option<f32>,
    pub meta: ChannelMeta,
    pub headers: Headers,
    pub ink: Ink,
    pub emboss: bool,
    pub icon: RowIcon,
    /// The focus ring this far outside the row, in the focus-ring colour;
    /// 0 for the stock ring on the row's edge.
    pub focus_outset: f32,
    pub focus_radius: Option<f32>,
    /// The unread edge pill's colour and rim.
    pub pill_colour: Option<u32>,
    pub pill_rim: Option<u32>,
    /// Pixels left free at the list's foot, for the sidebar's art there,
    /// and art drawn in that room.
    pub reserve: f32,
    pub foot: Option<TileArt>,
    /// The line under the sidebar's header in place of the stock hairline.
    pub server_rule: Option<Rule>,
}

/// A member's avatar ring.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub colour: u32,
    pub width: f32,
    pub glow: f32,
    /// The presences that wear it.
    pub presences: Vec<String>,
}

/// A member row's avatar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Avatar {
    /// 0 for none.
    pub size: Option<f32>,
    pub frame: Vec<TileArt>,
    pub tilt: f32,
    pub ring: Option<Ring>,
    /// The presence dot's size, and how far it sits past the avatar's corner.
    pub dot: Option<f32>,
    pub dot_out: Option<f32>,
    /// Pixels between the avatar and the name.
    pub gap: Option<f32>,
    /// The presence dot's ring; the pane's colour when unset.
    pub dot_ring: Option<u32>,
}

/// A member row's right-hand words, by presence and activity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemberMeta {
    pub online: Option<String>,
    pub idle: Option<String>,
    pub dnd: Option<String>,
    pub offline: Option<String>,
    pub playing: Option<String>,
    pub listening: Option<String>,
    pub watching: Option<String>,
    pub streaming: Option<String>,
    pub font: Option<FontRole>,
    pub size: Option<f32>,
    pub colour: Option<u32>,
    pub max_width: f32,
}

impl MemberMeta {
    pub fn is_set(&self) -> bool {
        [
            &self.online,
            &self.idle,
            &self.dnd,
            &self.offline,
            &self.playing,
            &self.listening,
            &self.watching,
            &self.streaming,
        ]
        .iter()
        .any(|text| text.is_some())
    }
}

/// A badge on each online member, such as "P1".
#[derive(Clone, Debug, PartialEq)]
pub struct Badge {
    /// With {online}, the member's place among those online, from 1.
    pub text: String,
    pub ground: u32,
    pub ink: u32,
    pub font: FontRole,
    pub online_only: bool,
}

/// The member list's title line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Title {
    pub font: Option<FontRole>,
    pub size: Option<f32>,
    pub colour: Option<u32>,
    pub centre: bool,
    pub shadow: Option<(u32, f32, f32)>,
    /// A rule under it: colour, and dotted.
    pub rule: Option<(u32, bool)>,
    /// The " · {n}" part's own face, size and colour.
    pub count_font: Option<FontRole>,
    pub count_size: Option<f32>,
    pub count_colour: Option<u32>,
}

/// Presence glyphs, in Online, Idle, Do Not Disturb, Offline, Streaming
/// order.
pub const PRESENCES: [&str; 5] = ["online", "idle", "dnd", "offline", "streaming"];

/// `layout.member_rows`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemberRows {
    pub height: Option<f32>,
    pub gap: Option<f32>,
    pub font: Option<FontRole>,
    pub size: Option<f32>,
    pub weight: Option<f32>,
    pub case: Option<Case>,
    pub avatar: Avatar,
    pub frame: Vec<TileArt>,
    pub separator: Option<Separator>,
    pub status: Option<StatusStyle>,
    /// By [`PRESENCES`].
    pub status_glyphs: [Option<Glyph>; 5],
    pub meta: MemberMeta,
    pub sub: Option<SubLine>,
    /// "{role} · {activity}".
    pub sub_text: String,
    pub badge: Option<Badge>,
    pub headers: Headers,
    pub selected_frame: Option<TileArt>,
    pub selected_over: Option<TileArt>,
    pub title: Title,
    pub hover_frame_opacity: Option<f32>,
    /// Pixels between the list's edges and a row, left and right.
    pub margin: Option<(f32, f32)>,
    /// Pixels inside a row before its avatar and after its meta.
    pub inset: Option<(f32, f32)>,
    /// A tile takes the theme's `tile` shape (border, corner, shadow).
    pub tile_outline: bool,
    /// Names in one colour over role colours, and the owner's crown's.
    pub name_ink: Option<u32>,
    pub crown_ink: Option<u32>,
    /// A soft halo around a grid tile's name.
    pub name_glow: Option<u32>,
    /// `false` leaves out the Activity cards over the list.
    pub activity: bool,
    /// Pixels left free at the list's foot, for the pane's art there.
    pub reserve: f32,
    /// Art after the last row, which scrolls with the list, so the
    /// list's last rows are never cut by art over the pane's foot.
    pub foot: Option<TileArt>,
}

pub(super) fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

pub(super) fn boolean(value: &Value, place: &str) -> Result<bool, Error> {
    value
        .as_bool()
        .ok_or_else(|| Error(format!("\"{place}\" is true or false")))
}

pub(super) fn text(value: &Value, place: &str, most: usize) -> Result<String, Error> {
    let text = value
        .as_str()
        .ok_or_else(|| Error(format!("\"{place}\" is text")))?;
    if text.chars().count() > most || text.chars().any(super::super::refused_char) {
        return Err(Error(format!(
            "\"{place}\" is plain text, at most {most} characters, on one line"
        )));
    }
    Ok(text.to_owned())
}

pub(super) fn numbers<const N: usize>(
    value: &Value,
    place: &str,
    range: (f32, f32),
    what: &str,
) -> Result<[f32; N], Error> {
    let items = value
        .as_array()
        .filter(|items| items.len() == N)
        .ok_or_else(|| Error(format!("\"{place}\" is [{what}]")))?;
    let mut read = [0.0; N];
    for (index, item) in items.iter().enumerate() {
        read[index] = number(item, &format!("{place}[{index}]"), range)?;
    }
    Ok(read)
}

/// One picture of an art slot.
pub(super) fn read_one(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<TileArt, Error> {
    let fields = object(value, place)?;
    let picture: serde_json::Map<String, Value> = fields
        .iter()
        .filter(|(key, _)| !TILE_ART_KEYS.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let mut layer = read_layer(&Value::Object(picture), place, notes)?;
    if layer.drift != (0.0, 0.0) {
        return Err(Error(format!("\"{place}\" stays in its place: no drift")));
    }
    // A slot's picture fills the box it's given unless the theme says how.
    if !fields.contains_key("fit") && matches!(layer.source, Source::Image(_)) {
        layer.fit = Fit::Stretch;
    }
    let mut art = TileArt {
        layer,
        size: None,
        offset: (0.0, 0.0),
        rotation: 0.0,
        slice: None,
        window: None,
        density: 2.0,
        pixelated: false,
        window_radius: 0.0,
    };
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "size" => {
                if value.as_str() != Some("full") {
                    let [width, height] =
                        numbers::<2>(value, &here, (0.0, 400.0), "width, height")?;
                    art.size = Some((width, height));
                }
            }
            "offset" => {
                let [x, y] = numbers::<2>(value, &here, (-32.0, 32.0), "x, y")?;
                art.offset = (x, y);
            }
            "rotation" => art.rotation = number(value, &here, (-45.0, 45.0))?,
            "slice" => {
                let edges = if value.is_number() {
                    let edge = number(value, &here, (0.0, 128.0))?;
                    [edge; 4]
                } else {
                    numbers::<4>(value, &here, (0.0, 128.0), "top, right, bottom, left")?
                };
                art.slice = Some(edges);
            }
            "window" => {
                let mut items = value.clone();
                if let Some(list) = items.as_array_mut()
                    && list.len() == 5
                {
                    art.window_radius = number(&list[4], &format!("{here}[4]"), (0.0, 32.0))?;
                    list.pop();
                }
                art.window = Some(numbers::<4>(
                    &items,
                    &here,
                    (0.0, 400.0),
                    "x, y, width, height(, radius)",
                )?);
            }
            "density" => art.density = number(value, &here, (1.0, 4.0))?,
            "pixelated" => art.pixelated = boolean(value, &here)?,
            _ => {}
        }
    }
    if let (Some([x, y, width, height]), Some((frame_w, frame_h))) = (art.window, art.size)
        && (x + width > frame_w + 0.5 || y + height > frame_h + 0.5)
    {
        return Err(Error(format!(
            "\"{place}.window\" reaches past the frame's size"
        )));
    }
    Ok(art)
}
