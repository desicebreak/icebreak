use super::*;

/// Where the panes sit and how messages are laid out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub rail: Option<RailSide>,
    pub members: Option<MembersSide>,
    pub composer: Option<ComposerSide>,
    pub messages: Option<MessageStyle>,
    /// The widest the messages and composer grow, centred in the
    /// conversation (480–1600 pixels).
    pub chat_max_width: Option<f32>,
    /// `false` hides avatars beside messages.
    pub chat_avatars: Option<bool>,
    pub irc: Irc,
    pub bubbles: Bubbles,
    pub cards: Cards,
    /// Pixels of every hairline outline and rule the stock window draws at
    /// one pixel (0–4).
    pub outline_width: Option<f32>,
    pub borders: BTreeMap<BorderPlace, Border>,
    /// People's names as ransom notes.
    pub names: Option<Names>,
    /// The server rail's tiles, the channel list's rows and the member
    /// list's rows; see [`super::lists`].
    pub rail_tiles: Option<RailTiles>,
    pub channel_rows: Option<ChannelRows>,
    pub member_rows: Option<MemberRows>,
    /// The member list as rows or tiles.
    pub members_style: Option<MembersStyle>,
    pub grid: Grid,
    /// The tree with `rail: "tree"`.
    pub tree: Tree,
}

impl Layout {
    /// Whether it changes anything at all.
    #[cfg(test)]
    pub fn is_stock(&self) -> bool {
        *self == Self::default()
    }

    /// The pictures it names, once each.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = Vec::new();
        let lists = super::super::lists::files(
            self.rail_tiles.as_ref(),
            self.channel_rows.as_ref(),
            self.member_rows.as_ref(),
        );
        let layers = self
            .bubbles
            .own_art
            .iter()
            .chain(&self.bubbles.other_art)
            .chain(self.cards.art.iter().map(|art| &art.layer))
            .chain(lists.into_iter().map(|art| &art.layer));
        let paths = layers
            .filter_map(|layer| match &layer.source {
                Source::Image(path) => Some(path),
                Source::Texture(_) => None,
            })
            .chain(self.cards.art.iter().flat_map(|art| &art.choices));
        for path in paths {
            if !files.contains(path) {
                files.push(path.clone());
            }
        }
        files
    }
}

/// `layout.cards.art`: one picture or a list of up to two.
pub(super) fn read_card_art(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Vec<CardArt>, Error> {
    let items: Vec<&Value> = match value {
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    if items.len() > MAX_CARD_ART {
        return Err(Error(format!(
            "\"{place}\" puts at most {MAX_CARD_ART} pictures on a card"
        )));
    }
    let mut read = Vec::new();
    for (index, item) in items.into_iter().enumerate() {
        let at = format!("{place}[{index}]");
        let fields = object(item, &at)?;
        let mut picture: serde_json::Map<String, Value> = fields
            .iter()
            .filter(|(key, _)| !CARD_ART_KEYS.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        // `"image": ["a.png", "b.png"]`: each card picks one by its group.
        let mut choices = Vec::new();
        if let Some(Value::Array(images)) = fields.get("image") {
            if images.is_empty() || images.len() > MAX_CARD_CHOICES {
                return Err(Error(format!(
                    "\"{at}.image\" lists 1 to {MAX_CARD_CHOICES} pictures to pick from"
                )));
            }
            for (number, image) in images.iter().enumerate() {
                let here = format!("{at}.image[{number}]");
                let text = image
                    .as_str()
                    .ok_or_else(|| Error(format!("\"{here}\" is a file name")))?;
                choices.push(relative(text, &here)?);
            }
            picture.insert("image".to_owned(), images[0].clone());
            choices.remove(0);
        }
        let layer = read_layer(&Value::Object(picture), &at, notes)?;
        if layer.moves() {
            return Err(Error(format!(
                "\"{at}\" stays still on its card: no drift or frames"
            )));
        }
        let mut art = CardArt {
            across: layer.position.0,
            bottom: layer.position.1 > 0.5,
            layer,
            choices,
            full: false,
            size: None,
            offset: (0.0, 0.0),
            rotation: 0.0,
        };
        for (key, value) in fields {
            let here = format!("{at}.{key}");
            match key.as_str() {
                "size" => {
                    let pair = value
                        .as_array()
                        .filter(|items| items.len() == 2)
                        .ok_or_else(|| Error(format!("\"{here}\" is [width, height]")))?;
                    art.full = pair[0].as_str() == Some("full");
                    let width = if art.full {
                        MAX_CARD_ART_WIDTH
                    } else {
                        number(&pair[0], &format!("{here}[0]"), (4.0, MAX_CARD_ART_WIDTH))?
                    };
                    art.size = Some((
                        width,
                        number(&pair[1], &format!("{here}[1]"), (4.0, 240.0))?,
                    ));
                }
                "offset" => {
                    let pair = value
                        .as_array()
                        .filter(|items| items.len() == 2)
                        .ok_or_else(|| Error(format!("\"{here}\" is [x, y]")))?;
                    art.offset = (
                        number(&pair[0], &format!("{here}[0]"), (-64.0, 64.0))?,
                        number(&pair[1], &format!("{here}[1]"), (-64.0, 64.0))?,
                    );
                }
                "rotation" => art.rotation = number(value, &here, (-45.0, 45.0))?,
                _ => {}
            }
        }
        read.push(art);
    }
    Ok(read)
}

pub(in super::super) fn read_layout(
    value: &Value,
    place: &str,
    layout: &mut Layout,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "rail" => layout.rail = Some(named(value, &here, RailSide::ALL, RailSide::name)?),
            "members" => {
                layout.members = Some(named(value, &here, MembersSide::ALL, MembersSide::name)?);
            }
            "composer" => {
                layout.composer = Some(named(value, &here, ComposerSide::ALL, ComposerSide::name)?);
            }
            "messages" => {
                layout.messages = Some(named(value, &here, MessageStyle::ALL, MessageStyle::name)?);
            }
            "chat_max_width" => {
                layout.chat_max_width = Some(number(value, &here, (480.0, 1600.0))?);
            }
            "chat_avatars" => layout.chat_avatars = Some(boolean(value, &here)?),
            "rail_tiles" => {
                layout.rail_tiles =
                    Some(super::super::lists::read_rail_tiles(value, &here, notes)?);
            }
            "channel_rows" => {
                layout.channel_rows =
                    Some(super::super::lists::read_channel_rows(value, &here, notes)?);
            }
            "member_rows" => {
                layout.member_rows =
                    Some(super::super::lists::read_member_rows(value, &here, notes)?);
            }
            "irc" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "time_width" => {
                            layout.irc.time_width = Some(number(value, &at, (0.0, 120.0))?);
                        }
                        "nick_width" => {
                            layout.irc.nick_width = Some(number(value, &at, (48.0, 240.0))?);
                        }
                        "separator" => layout.irc.separator = Some(short(value, &at, 3)?),
                        "rule" => layout.irc.rule = Some(boolean(value, &at)?),
                        _ => notes.push(format!("\"{at}\" isn't something irc takes; ignored")),
                    }
                }
            }
            "bubbles" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "max_width" => {
                            layout.bubbles.max_width = Some(number(value, &at, (40.0, 95.0))?);
                        }
                        "own" => {
                            let (ground, art, gel) = read_bubble(value, &at, notes)?;
                            layout.bubbles.own = ground.or(layout.bubbles.own.take());
                            layout.bubbles.own_art = art;
                            layout.bubbles.own_gel = gel;
                        }
                        "other" => {
                            let (ground, art, gel) = read_bubble(value, &at, notes)?;
                            layout.bubbles.other = ground.or(layout.bubbles.other.take());
                            layout.bubbles.other_art = art;
                            layout.bubbles.other_gel = gel;
                        }
                        "padding" => layout.bubbles.padding = Some(pair(value, &at, (4.0, 24.0))?),
                        "own_text" => layout.bubbles.own_text = Some(colour_at(value, &at)?),
                        "radius" => layout.bubbles.radius = Some(number(value, &at, (0.0, 999.0))?),
                        _ => notes.push(format!("\"{at}\" isn't something bubbles takes; ignored")),
                    }
                }
            }
            "cards" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "tilt" => layout.cards.tilt = Some(number(value, &at, (0.0, 4.0))?),
                        "gap" => layout.cards.gap = Some(number(value, &at, (0.0, 24.0))?),
                        "padding" => layout.cards.padding = Some(number(value, &at, (0.0, 24.0))?),
                        "ground" => layout.cards.ground = Some(colour_at(value, &at)?),
                        "shadow" => {
                            layout.cards.shadow = if value.as_str() == Some("none") {
                                None
                            } else {
                                Some(read_shadow(value, &at)?)
                            }
                        }
                        "art" => layout.cards.art = read_card_art(value, &at, notes)?,
                        "tab" => layout.cards.tab = Some(read_tab(value, &at, notes)?),
                        "stagger" => layout.cards.stagger = Some(number(value, &at, (0.0, 48.0))?),
                        "tint_art" => layout.cards.tint_art = boolean(value, &at)?,
                        _ => notes.push(format!("\"{at}\" isn't something cards takes; ignored")),
                    }
                }
            }
            "members_style" => {
                layout.members_style =
                    Some(named(value, &here, MembersStyle::ALL, MembersStyle::name)?);
            }
            "grid" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "columns" => {
                            layout.grid.columns = number(value, &at, (2.0, 6.0))?.round() as u32;
                        }
                        "size" => layout.grid.size = number(value, &at, (32.0, 96.0))?,
                        _ => notes.push(format!("\"{at}\" isn't something grid takes; ignored")),
                    }
                }
            }
            "tree" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "expand" => {
                            layout.tree.expand_many = match value.as_str() {
                                Some("one") => false,
                                Some("many") => true,
                                _ => return Err(Error(format!("\"{at}\" is one or many"))),
                            }
                        }
                        "root" => layout.tree.root = short(value, &at, 24)?,
                        "dms" => layout.tree.dms = short(value, &at, 24)?,
                        _ => notes.push(format!("\"{at}\" isn't something tree takes; ignored")),
                    }
                }
            }
            _ => notes.push(format!("\"{here}\" isn't something layout takes; ignored")),
        }
    }
    Ok(())
}

/// `layout.cards.tab`: `{ "text": "{name}", "font": "labels", "size": 12,
/// "weight": 800, "colour": "#0c0a0e", "uppercase": false, "ground": … }`.
pub(super) fn read_tab(value: &Value, at: &str, notes: &mut Vec<String>) -> Result<CardTab, Error> {
    use super::super::package::Role;
    let fields = object(value, at)?;
    let mut tab = CardTab {
        text: "{name}".into(),
        role: None,
        size: None,
        weight: None,
        colour: None,
        uppercase: false,
        ground: None,
    };
    for (key, value) in fields {
        let here = format!("{at}.{key}");
        match key.as_str() {
            "text" => {
                let text = short(value, &here, 48)?;
                let mut rest = text.as_str();
                while let Some(open) = rest.find('{') {
                    let after = &rest[open + 1..];
                    let Some(close) = after.find('}') else { break };
                    let word = &after[..close];
                    if word != "name" && word != "time" {
                        return Err(Error(format!(
                            "\"{here}\" can't use {{{word}}}; it takes {{name}} and {{time}}"
                        )));
                    }
                    rest = &after[close + 1..];
                }
                tab.text = text;
            }
            "font" => {
                tab.role = Some(value.as_str().and_then(Role::named).ok_or_else(|| {
                    Error(format!("\"{here}\" names a type role, such as labels"))
                })?);
            }
            "size" => tab.size = Some(number(value, &here, (8.0, 24.0))?),
            "weight" => tab.weight = Some(number(value, &here, (100.0, 900.0))?.round() as i32),
            "colour" => tab.colour = Some(colour_at(value, &here)?),
            "ground" => tab.ground = Some(colour_at(value, &here)?),
            "uppercase" => tab.uppercase = boolean(value, &here)?,
            _ => notes.push(format!(
                "\"{here}\" isn't something a card's tab takes; ignored"
            )),
        }
    }
    Ok(tab)
}

/// A number, or `[across, down]`, each within `range`.
pub(super) fn pair(value: &Value, place: &str, range: (f32, f32)) -> Result<(f32, f32), Error> {
    match value {
        Value::Array(items) if items.len() == 2 => Ok((
            number(&items[0], place, range)?,
            number(&items[1], place, range)?,
        )),
        Value::Array(_) => Err(Error(format!("\"{place}\" is a number or [across, down]"))),
        _ => {
            let both = number(value, place, range)?;
            Ok((both, both))
        }
    }
}

/// `{ "colour", "from", "to", "height", "max", "inset", "radius" }`.
pub(super) fn read_gloss(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Gloss, Error> {
    let mut gloss = Gloss {
        colour: 0xffff_ffff,
        from: 0.6,
        to: 0.1,
        height: 0.5,
        max: 24.0,
        inset: (2.0, 1.0),
        radius: None,
    };
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "colour" => gloss.colour = colour_at(value, &here)?,
            "from" => gloss.from = number(value, &here, (0.0, 1.0))?,
            "to" => gloss.to = number(value, &here, (0.0, 1.0))?,
            "height" => gloss.height = number(value, &here, (0.1, 0.8))?,
            "max" => gloss.max = number(value, &here, (4.0, 96.0))?,
            "inset" => gloss.inset = pair(value, &here, (0.0, 16.0))?,
            "radius" => gloss.radius = Some(number(value, &here, (0.0, 999.0))?),
            _ => notes.push(format!("\"{here}\" isn't something a gloss takes; ignored")),
        }
    }
    Ok(gloss)
}

/// `{ "colour", "height" }`.
pub(super) fn read_glow(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<Glow, Error> {
    let mut glow = Glow {
        colour: 0x66ff_ffff,
        height: 12.0,
    };
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "colour" => glow.colour = colour_at(value, &here)?,
            "height" => glow.height = number(value, &here, (2.0, 48.0))?,
            _ => notes.push(format!("\"{here}\" isn't something a glow takes; ignored")),
        }
    }
    Ok(glow)
}
