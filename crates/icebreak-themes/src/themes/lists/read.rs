use super::*;

/// `layout.channel_rows`.
pub fn read_channel_rows(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<ChannelRows, Error> {
    let fields = object(value, place)?;
    let (hover, hover_amount, hover_ms) = read_hover(fields, place, 1.04)?;
    let mut rows = ChannelRows {
        hover,
        hover_amount,
        hover_ms,
        ..ChannelRows::default()
    };
    for (key, value) in fields {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "hover" | "hover_amount" | "hover_ms" => {}
            "height" => rows.height = Some(number(value, &here, (24.0, 56.0))?),
            "gap" => rows.gap = Some(number(value, &here, (0.0, 12.0))?),
            "font" => rows.font = Some(font(value, &here)?),
            "size" => rows.size = Some(number(value, &here, (9.0, 28.0))?),
            "weight" => rows.weight = Some(number(value, &here, (100.0, 900.0))?),
            "case" => rows.case = Some(case(value, &here)?),
            "inset" => rows.inset = Some(number(value, &here, (0.0, 24.0))?),
            "frame" => rows.frame = read_tile_art(value, &here, MOST_CHOICES, notes)?,
            "fit_text" => rows.fit_text = boolean(value, &here)?,
            "tilt" => rows.tilt = number(value, &here, (0.0, 4.0))?,
            "separator" => rows.separator = Some(read_separator(value, &here, notes)?),
            "hover_ground" => {
                rows.hover_ground = Some(match value {
                    Value::Bool(true) => HoverGround::Hover,
                    Value::Bool(false) => HoverGround::None,
                    other => named(other, &here, HoverGround::ALL, HoverGround::name)?,
                });
            }
            "hover_frame_opacity" => {
                rows.hover_frame_opacity = Some(number(value, &here, (0.0, 1.0))?);
            }
            "emboss" => rows.emboss = boolean(value, &here)?,
            "foot" => rows.foot = Some(one_art(value, &here, notes)?),
            "reserve" => rows.reserve = number(value, &here, (0.0, 400.0))?,
            "pill" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "colour" => rows.pill_colour = Some(colour_at(value, &at)?),
                        "rim" => rows.pill_rim = Some(colour_at(value, &at)?),
                        _ => notes.push(format!("\"{at}\" isn't something pill takes; ignored")),
                    }
                }
            }
            "icon" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "size" => rows.icon.size = Some(number(value, &at, (8.0, 24.0))?),
                        "gap" => rows.icon.gap = Some(number(value, &at, (0.0, 16.0))?),
                        "colour" if value.as_str() == Some("ink") => rows.icon.follow_ink = true,
                        "colour" => rows.icon.colour = Some(colour_at(value, &at)?),
                        "hover" => rows.icon.hover = Some(colour_at(value, &at)?),
                        "selected" => rows.icon.selected = Some(colour_at(value, &at)?),
                        _ => notes.push(format!("\"{at}\" isn't something icon takes; ignored")),
                    }
                }
            }
            "focus" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "outset" => rows.focus_outset = number(value, &at, (0.0, 6.0))?,
                        "radius" => rows.focus_radius = Some(number(value, &at, (0.0, 32.0))?),
                        _ => notes.push(format!("\"{at}\" isn't something focus takes; ignored")),
                    }
                }
            }
            "ink" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    let colour = colour_at(value, &at);
                    match key.as_str() {
                        "read" => rows.ink.read = Some(colour?),
                        "unread" => rows.ink.unread = Some(colour?),
                        "selected" => rows.ink.selected = Some(colour?),
                        "muted" => rows.ink.muted = Some(colour?),
                        "selected_shadow" => rows.ink.selected_shadow = Some(colour?),
                        "hover" => rows.ink.hover = Some(colour?),
                        "emboss" => rows.emboss = boolean(value, &at)?,
                        _ => notes.push(format!("\"{at}\" isn't something ink takes; ignored")),
                    }
                }
            }
            "selected" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "frame" => rows.selected.frame = Some(one_art(value, &at, notes)?),
                        "prefix" => match glyph(value, &at, notes)? {
                            Glyph::Text(words) => rows.selected.prefix = words,
                            Glyph::Art(art) => rows.selected.prefix_art = Some(art),
                        },
                        "prefix_colour" => {
                            rows.selected.prefix_colour = Some(colour_at(value, &at)?);
                        }
                        "blink_ms" => {
                            let ms = number(value, &at, (0.0, 1200.0))?;
                            if ms > 0.0 && ms < 300.0 {
                                return Err(Error(format!("\"{at}\" is 0, or 300 to 1200")));
                            }
                            rows.selected.blink_ms = ms;
                        }
                        "after" => rows.selected.after = Some(one_art(value, &at, notes)?),
                        "underline" => {
                            let mut underline = Underline {
                                colour: 0xff00_0000,
                                width: 2.0,
                                offset: 2.0,
                            };
                            for (key, value) in object(value, &at)? {
                                let line = format!("{at}.{key}");
                                match key.as_str() {
                                    "colour" => underline.colour = colour_at(value, &line)?,
                                    "width" => underline.width = number(value, &line, (1.0, 4.0))?,
                                    "offset" => {
                                        underline.offset = number(value, &line, (0.0, 8.0))?;
                                    }
                                    _ => notes.push(format!(
                                        "\"{line}\" isn't something underline takes; ignored"
                                    )),
                                }
                            }
                            rows.selected.underline = Some(underline);
                        }
                        _ => {
                            notes.push(format!("\"{at}\" isn't something selected takes; ignored"));
                        }
                    }
                }
            }
            "meta" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "unread" => {
                            rows.meta.unread =
                                Some(named(value, &at, UnreadMark::ALL, UnreadMark::name)?);
                        }
                        "unread_glyph" => rows.meta.unread_glyph = Some(glyph(value, &at, notes)?),
                        "voice" => rows.meta.voice = text(value, &at, 24)?,
                        "font" => rows.meta.font = Some(font(value, &at)?),
                        "size" => rows.meta.size = Some(number(value, &at, (9.0, 16.0))?),
                        "colour" => rows.meta.colour = Some(colour_at(value, &at)?),
                        "inset" => rows.meta.inset = Some(number(value, &at, (0.0, 32.0))?),
                        "badge" => rows.meta.badge = read_badge(value, &at, notes)?,
                        _ => notes.push(format!("\"{at}\" isn't something meta takes; ignored")),
                    }
                }
            }
            "headers" => rows.headers = read_headers(value, &here, notes)?,
            "server_rule" => rows.server_rule = Some(read_rule(value, &here, notes)?),
            _ => notes.push(format!(
                "\"{here}\" isn't something channel_rows takes; ignored"
            )),
        }
    }
    if rows.selected.blink_ms > 0.0
        && rows.selected.prefix.is_empty()
        && rows.selected.prefix_art.is_none()
    {
        notes.push(format!(
            "\"{place}.selected.blink_ms\" blinks nothing without a prefix"
        ));
    }
    Ok(rows)
}

pub(super) fn read_status_glyphs(
    value: &Value,
    place: &str,
    glyphs: &mut [Option<Glyph>; 5],
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, place)? {
        let at = format!("{place}.{key}");
        match PRESENCES.iter().position(|presence| presence == key) {
            Some(index) => glyphs[index] = Some(glyph(value, &at, notes)?),
            None => notes.push(format!("\"{at}\" isn't a presence; ignored")),
        }
    }
    Ok(())
}

/// `layout.member_rows`.
pub fn read_member_rows(
    value: &Value,
    place: &str,
    notes: &mut Vec<String>,
) -> Result<MemberRows, Error> {
    let mut rows = MemberRows {
        activity: true,
        meta: MemberMeta {
            max_width: 96.0,
            ..MemberMeta::default()
        },
        ..MemberRows::default()
    };
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "height" => rows.height = Some(number(value, &here, (32.0, 128.0))?),
            "gap" => rows.gap = Some(number(value, &here, (0.0, 12.0))?),
            "font" => rows.font = Some(font(value, &here)?),
            "size" => rows.size = Some(number(value, &here, (9.0, 28.0))?),
            "weight" => rows.weight = Some(number(value, &here, (100.0, 900.0))?),
            "case" => rows.case = Some(case(value, &here)?),
            "frame" => rows.frame = read_tile_art(value, &here, MOST_CHOICES, notes)?,
            "separator" => rows.separator = Some(read_separator(value, &here, notes)?),
            "status" => {
                rows.status = Some(named(value, &here, StatusStyle::ALL, StatusStyle::name)?);
            }
            "status_glyphs" => read_status_glyphs(value, &here, &mut rows.status_glyphs, notes)?,
            "sub" => rows.sub = Some(named(value, &here, SubLine::ALL, SubLine::name)?),
            "sub_text" => rows.sub_text = text(value, &here, 40)?,
            "hover_frame_opacity" => {
                rows.hover_frame_opacity = Some(number(value, &here, (0.0, 1.0))?);
            }
            "tile_outline" => rows.tile_outline = boolean(value, &here)?,
            "activity" => {
                rows.activity = match value.as_str() {
                    Some("shown") => true,
                    Some("hidden") => false,
                    _ => return Err(Error(format!("\"{here}\" is shown or hidden"))),
                }
            }
            "reserve" => rows.reserve = number(value, &here, (0.0, 400.0))?,
            "foot" => rows.foot = Some(one_art(value, &here, notes)?),
            "ink" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "name" => rows.name_ink = Some(colour_at(value, &at)?),
                        "crown" => rows.crown_ink = Some(colour_at(value, &at)?),
                        "glow" => rows.name_glow = Some(colour_at(value, &at)?),
                        _ => notes.push(format!("\"{at}\" isn't something ink takes; ignored")),
                    }
                }
            }
            "margin" => {
                let [left, right] = numbers::<2>(value, &here, (0.0, 32.0), "left, right")?;
                rows.margin = Some((left, right));
            }
            "inset" => {
                let [left, right] = numbers::<2>(value, &here, (0.0, 32.0), "left, right")?;
                rows.inset = Some((left, right));
            }
            "avatar" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "size" => {
                            let size = number(value, &at, (0.0, 64.0))?;
                            if size > 0.0 && size < 20.0 {
                                return Err(Error(format!("\"{at}\" is 0, or 20 to 64")));
                            }
                            rows.avatar.size = Some(size);
                        }
                        "frame" => {
                            rows.avatar.frame = read_tile_art(value, &at, MOST_CHOICES, notes)?;
                        }
                        "tilt" => rows.avatar.tilt = number(value, &at, (0.0, 8.0))?,
                        "dot" => rows.avatar.dot = Some(number(value, &at, (8.0, 20.0))?),
                        "dot_out" => rows.avatar.dot_out = Some(number(value, &at, (-4.0, 8.0))?),
                        "gap" => rows.avatar.gap = Some(number(value, &at, (0.0, 24.0))?),
                        "dot_ring" => rows.avatar.dot_ring = Some(colour_at(value, &at)?),
                        "ring" => {
                            let mut ring = Ring {
                                colour: 0xff00_0000,
                                width: 2.0,
                                glow: 0.0,
                                presences: vec!["online".into(), "mobile".into()],
                            };
                            for (key, value) in object(value, &at)? {
                                let ring_at = format!("{at}.{key}");
                                match key.as_str() {
                                    "colour" => ring.colour = colour_at(value, &ring_at)?,
                                    "width" => ring.width = number(value, &ring_at, (1.0, 4.0))?,
                                    "glow" => ring.glow = number(value, &ring_at, (0.0, 16.0))?,
                                    "presences" => {
                                        ring.presences = value
                                            .as_array()
                                            .ok_or_else(|| {
                                                Error(format!(
                                                    "\"{ring_at}\" is a list of presences"
                                                ))
                                            })?
                                            .iter()
                                            .map(|item| text(item, &ring_at, 10))
                                            .collect::<Result<_, _>>()?;
                                    }
                                    _ => notes.push(format!(
                                        "\"{ring_at}\" isn't something ring takes; ignored"
                                    )),
                                }
                            }
                            rows.avatar.ring = Some(ring);
                        }
                        _ => notes.push(format!("\"{at}\" isn't something avatar takes; ignored")),
                    }
                }
            }
            "meta" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    let words = || text(value, &at, 32);
                    match key.as_str() {
                        "online" => rows.meta.online = Some(words()?),
                        "idle" => rows.meta.idle = Some(words()?),
                        "dnd" => rows.meta.dnd = Some(words()?),
                        "offline" => rows.meta.offline = Some(words()?),
                        "playing" => rows.meta.playing = Some(words()?),
                        "listening" => rows.meta.listening = Some(words()?),
                        "watching" => rows.meta.watching = Some(words()?),
                        "streaming" => rows.meta.streaming = Some(words()?),
                        "font" => rows.meta.font = Some(font(value, &at)?),
                        "size" => rows.meta.size = Some(number(value, &at, (9.0, 16.0))?),
                        "colour" => rows.meta.colour = Some(colour_at(value, &at)?),
                        "max_width" => rows.meta.max_width = number(value, &at, (40.0, 140.0))?,
                        _ => notes.push(format!("\"{at}\" isn't something meta takes; ignored")),
                    }
                }
            }
            "badge" => {
                let mut badge = Badge {
                    text: "P{online}".into(),
                    ground: 0xffff_7eb6,
                    ink: 0xff34_1e4f,
                    font: FontRole::Labels,
                    online_only: true,
                };
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "text" => badge.text = text(value, &at, 12)?,
                        "ground" => badge.ground = colour_at(value, &at)?,
                        "ink" => badge.ink = colour_at(value, &at)?,
                        "font" => badge.font = font(value, &at)?,
                        "online_only" => badge.online_only = boolean(value, &at)?,
                        _ => notes.push(format!("\"{at}\" isn't something badge takes; ignored")),
                    }
                }
                rows.badge = Some(badge);
            }
            "headers" => rows.headers = read_headers(value, &here, notes)?,
            "selected" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "frame" => rows.selected_frame = Some(one_art(value, &at, notes)?),
                        "over" => rows.selected_over = Some(one_art(value, &at, notes)?),
                        _ => {
                            notes.push(format!("\"{at}\" isn't something selected takes; ignored"));
                        }
                    }
                }
            }
            "title" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "font" => rows.title.font = Some(font(value, &at)?),
                        "size" => rows.title.size = Some(number(value, &at, (9.0, 28.0))?),
                        "colour" => rows.title.colour = Some(colour_at(value, &at)?),
                        "align" => {
                            rows.title.centre = match value.as_str() {
                                Some("centre" | "center") => true,
                                Some("left") => false,
                                _ => return Err(Error(format!("\"{at}\" is left or centre"))),
                            }
                        }
                        "shadow" => rows.title.shadow = Some(read_offset_shadow(value, &at)?),
                        "rule" => {
                            let fields = object(value, &at)?;
                            let colour = fields.get("colour").map_or(Ok(0xff80_8080), |value| {
                                colour_at(value, &format!("{at}.colour"))
                            })?;
                            let dotted =
                                fields.get("style").and_then(Value::as_str) == Some("dotted");
                            rows.title.rule = Some((colour, dotted));
                        }
                        "count" => {
                            for (key, value) in object(value, &at)? {
                                let count = format!("{at}.{key}");
                                match key.as_str() {
                                    "font" => rows.title.count_font = Some(font(value, &count)?),
                                    "size" => {
                                        rows.title.count_size =
                                            Some(number(value, &count, (9.0, 28.0))?);
                                    }
                                    "colour" => {
                                        rows.title.count_colour = Some(colour_at(value, &count)?);
                                    }
                                    _ => notes.push(format!(
                                        "\"{count}\" isn't something count takes; ignored"
                                    )),
                                }
                            }
                        }
                        _ => notes.push(format!("\"{at}\" isn't something title takes; ignored")),
                    }
                }
            }
            _ => notes.push(format!(
                "\"{here}\" isn't something member_rows takes; ignored"
            )),
        }
    }
    Ok(rows)
}
