use super::*;

pub(super) fn read_topbar(
    value: &Value,
    here: &str,
    bar: &mut TopBar,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, here)? {
        let at = format!("{here}.{key}");
        match key.as_str() {
            "workspaces" => {
                bar.workspaces = number(value, &at, (0.0, MAX_WORKSPACES as f32))? as u32;
            }
            "from" => bar.from = named(value, &at, Workspaces::ALL, Workspaces::name)?,
            "centre" | "center" | "right" => {
                let text = plain(value, &at, MAX_LABEL)?;
                placeholders(&text, &at, &TOPBAR_PLACEHOLDERS)?;
                if key == "right" {
                    bar.right = text;
                } else {
                    bar.centre = text;
                }
            }
            "height" => bar.height = number(value, &at, (18.0, 40.0))?,
            "size" => bar.size = number(value, &at, (9.0, 16.0))?,
            "ground" => bar.ground = Some(colour_at(value, &at)?),
            "colour" => bar.text = Some(colour_at(value, &at)?),
            "current" => bar.current = Some(colour_at(value, &at)?),
            "underline" => bar.underline = Some(colour_at(value, &at)?),
            "line" => bar.line = Some(colour_at(value, &at)?),
            "effect" => bar.effect = named(value, &at, BarEffect::ALL, BarEffect::name)?,
            "home" => bar.home = Some(plain(value, &at, 3)?),
            _ => notes.push(format!(
                "\"{at}\" isn't something the top bar takes; ignored"
            )),
        }
    }
    Ok(())
}

pub(in super::super) fn read_chrome(
    value: &Value,
    place: &str,
    chrome: &mut Chrome,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, place)? {
        let here = format!("{place}.{key}");
        match key.as_str() {
            "labels" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    let Some(label) = Label::named(key) else {
                        notes.push(format!("\"{at}\" isn't a label Icebreak shows; ignored"));
                        continue;
                    };
                    let text = plain(value, &at, MAX_LABEL)?;
                    placeholders(&text, &at, label.placeholders())?;
                    // A label that stands for people's words or a place's
                    // name has to show them, so it can't pass for Icebreak's.
                    if label.stands_for_data()
                        && !label
                            .placeholders()
                            .iter()
                            .any(|name| text.contains(&format!("{{{name}}}")))
                    {
                        return Err(Error(format!(
                            "\"{at}\" has to show {}",
                            label
                                .placeholders()
                                .iter()
                                .map(|name| format!("{{{name}}}"))
                                .collect::<Vec<_>>()
                                .join(" or ")
                        )));
                    }
                    chrome.labels.insert(label, text);
                }
            }
            "prefix" => marks(
                value,
                &here,
                &mut chrome.prefix,
                Some(&mut chrome.member_by_role),
                notes,
            )?,
            "suffix" => marks(value, &here, &mut chrome.suffix, None, notes)?,
            "system" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match SystemKind::named(key) {
                        Some(kind) => {
                            chrome.system.insert(kind, plain(value, &at, MAX_MARK)?);
                        }
                        None => notes.push(format!("\"{at}\" isn't a kind of notice; ignored")),
                    }
                }
            }
            "status" => {
                let mut line = StatusLine {
                    text: String::new(),
                    above: false,
                };
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "text" => {
                            line.text = plain(value, &at, MAX_STATUS_LINE)?;
                            placeholders(&line.text, &at, &STATUS_PLACEHOLDERS)?;
                        }
                        "position" => {
                            line.above = match value.as_str() {
                                Some("above") => true,
                                Some("below") => false,
                                _ => {
                                    return Err(Error(format!("\"{at}\" is above or below")));
                                }
                            }
                        }
                        _ => notes.push(format!(
                            "\"{at}\" isn't something the status line takes; ignored"
                        )),
                    }
                }
                if line.text.is_empty() {
                    return Err(Error(format!("\"{here}\" needs its \"text\"")));
                }
                chrome.status_line = Some(line);
            }
            "time" => {
                let pattern = plain(value, &here, 16)?;
                let Some((before, after)) = pattern.split_once("HH:MM") else {
                    return Err(Error(format!(
                        "\"{here}\" holds HH:MM where the time goes, such as \"[HH:MM]\""
                    )));
                };
                chrome.time = Some((before.to_owned(), after.to_owned()));
            }
            "hide" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| Error(format!("\"{here}\" is a list")))?;
                for (index, item) in items.iter().enumerate() {
                    let at = format!("{here}[{index}]");
                    match item.as_str().and_then(Hide::named) {
                        Some(hidden) => {
                            chrome.hide.insert(hidden);
                        }
                        None => notes.push(format!(
                            "\"{at}\" isn't something a theme can leave out; ignored"
                        )),
                    }
                }
            }
            "rail" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "mode" => {
                            chrome.rail = Some(named(value, &at, RailMode::ALL, RailMode::name)?);
                        }
                        "resize" => chrome.rail_resize = Some(plain(value, &at, 64)?),
                        "width" => chrome.rail_width = Some(number(value, &at, (96.0, 320.0))?),
                        "rows" => read_rail_rows(value, &at, &mut chrome.rail_rows, notes)?,
                        _ => {
                            notes.push(format!("\"{at}\" isn't something the rail takes; ignored"));
                        }
                    }
                }
            }
            "composer" => read_composer(value, &here, chrome, notes)?,
            "font" => chrome.font = Some(named(value, &here, &Role::ALL, Role::name)?),
            "topbar" => {
                let bar = chrome.topbar.get_or_insert_with(TopBar::default);
                read_topbar(value, &here, bar, notes)?;
            }
            "members" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    if key != "columns" {
                        notes.push(format!("\"{at}\" isn't something members takes; ignored"));
                        continue;
                    }
                    for (key, value) in object(value, &at)? {
                        let spot = format!("{at}.{key}");
                        let Some(presence) = Presence::named(key) else {
                            notes.push(format!("\"{spot}\" isn't a presence; ignored"));
                            continue;
                        };
                        let text = plain(value, &spot, MAX_STATUS)?;
                        placeholders(&text, &spot, &["n"])?;
                        chrome.status.insert(presence, text);
                    }
                }
            }
            "folders" => {
                let folders = chrome.folders.get_or_insert_with(Folders::default);
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "open" => folders.open = plain(value, &at, MAX_PROMPT)?,
                        "closed" => folders.closed = plain(value, &at, MAX_PROMPT)?,
                        "suffix" => folders.suffix = plain(value, &at, MAX_PROMPT)?,
                        _ => notes.push(format!("\"{at}\" isn't something folders takes; ignored")),
                    }
                }
            }
            "tree" => {
                for (key, value) in object(value, &here)? {
                    let at = format!("{here}.{key}");
                    match key.as_str() {
                        "lists" => {
                            let items = value
                                .as_array()
                                .ok_or_else(|| Error(format!("\"{at}\" is a list")))?;
                            for (index, item) in items.iter().enumerate() {
                                match item.as_str().and_then(TreeList::named) {
                                    Some(list) => {
                                        chrome.tree.insert(list);
                                    }
                                    None => notes.push(format!(
                                        "\"{at}[{index}]\" isn't a list Icebreak draws as a tree; ignored"
                                    )),
                                }
                            }
                        }
                        "colour" => match value.as_str().and_then(TreeInk::named) {
                            Some(ink) => {
                                chrome.tree_ink = Some(ink);
                                chrome.tree_colour = None;
                            }
                            None => {
                                chrome.tree_colour = Some(colour_at(value, &at)?);
                                chrome.tree_ink = None;
                            }
                        },
                        "counts" => {
                            let counts = chrome.counts.get_or_insert_with(Counts::default);
                            read_counts(value, &at, counts, notes)?;
                        }
                        _ => notes.push(format!("\"{at}\" isn't something tree takes; ignored")),
                    }
                }
            }
            "box" => {
                let frame = chrome.box_frame.get_or_insert_with(BoxFrame::default);
                read_box(value, &here, frame, notes)?;
            }
            _ => notes.push(format!("\"{here}\" isn't something chrome takes; ignored")),
        }
    }
    Ok(())
}

pub(super) fn read_counts(
    value: &Value,
    here: &str,
    counts: &mut Counts,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, here)? {
        let at = format!("{here}.{key}");
        match key.as_str() {
            "mentions" => {
                let text = plain(value, &at, MAX_COUNT)?;
                placeholders(&text, &at, &["n"])?;
                if !text.is_empty() && !text.contains("{n}") {
                    return Err(Error(format!("\"{at}\" holds {{n}} where the count goes")));
                }
                counts.mentions = text;
            }
            "unread" => {
                let text = plain(value, &at, MAX_COUNT)?;
                placeholders(&text, &at, &[])?;
                counts.unread = text;
            }
            "colour" => counts.ink = Some(named(value, &at, CountInk::ALL, CountInk::name)?),
            _ => notes.push(format!("\"{at}\" isn't something counts takes; ignored")),
        }
    }
    Ok(())
}

pub(super) fn read_box(
    value: &Value,
    here: &str,
    frame: &mut BoxFrame,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let title = |value: &Value, at: &str| -> Result<String, Error> {
        let text = plain(value, at, MAX_LABEL)?;
        placeholders(&text, at, &BOX_PLACEHOLDERS)?;
        Ok(text)
    };
    for (key, value) in object(value, here)? {
        let at = format!("{here}.{key}");
        match key.as_str() {
            "chars" => {
                let text = plain(value, &at, 6)?;
                let chars: Vec<char> = text.chars().collect();
                frame.chars = chars
                    .try_into()
                    .ok()
                    .filter(|chars: &[char; 6]| chars.iter().all(|c| !c.is_whitespace()))
                    .ok_or_else(|| {
                        Error(format!(
                            "\"{at}\" is six characters: the corners top left, top right, bottom left and bottom right, then the across and down lines, such as \"┌┐└┘─│\""
                        ))
                    })?;
            }
            "title" => frame.title = title(value, &at)?,
            "titles" => {
                for (key, value) in object(value, &at)? {
                    let spot = format!("{at}.{key}");
                    match Pane::named(key) {
                        Some(pane) => {
                            frame.titles.insert(pane, title(value, &spot)?);
                        }
                        None => notes.push(format!("\"{spot}\" isn't a pane; ignored")),
                    }
                }
            }
            "panes" => {
                let items = value
                    .as_array()
                    .ok_or_else(|| Error(format!("\"{at}\" is a list of panes")))?;
                frame.panes.clear();
                for (index, item) in items.iter().enumerate() {
                    match item.as_str().and_then(Pane::named) {
                        Some(pane) => {
                            frame.panes.insert(pane);
                        }
                        None => notes.push(format!("\"{at}[{index}]\" isn't a pane; ignored")),
                    }
                }
            }
            "colour" => match value.as_str().and_then(TreeInk::named) {
                Some(ink) => {
                    frame.ink = Some(ink);
                    frame.colour = None;
                }
                None => {
                    frame.colour = Some(colour_at(value, &at)?);
                    frame.ink = None;
                }
            },
            "size" => frame.size = number(value, &at, (10.0, 24.0))?,
            _ => notes.push(format!("\"{at}\" isn't something box takes; ignored")),
        }
    }
    Ok(())
}
