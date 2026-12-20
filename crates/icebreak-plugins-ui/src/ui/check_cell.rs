use super::*;

pub(super) fn check_cell(cell: &mut Cell, depth: usize, most: usize) -> Result<(), String> {
    // A progress bar is shown when it has no id, and seeked when it has one.
    let seekable = cell.kind == Kind::Progress && !cell.id.is_empty();
    if (cell.kind.interactive() || cell.kind.keeps_state() || cell.pressable() || seekable)
        && !plain_id(&cell.id)
    {
        return Err(format!("a {:?} cell has no plain id", cell.kind));
    }
    // Words that hide themselves or turn a line around are taken out, not
    // refused: a tree is a plugin's drawing, not its name.
    cell.text = words(&cell.text);
    cell.description = words(&cell.description);
    cell.value = words(&cell.value);
    cell.tooltip = line(&cell.tooltip, TOOLTIP_CHARS);
    // Custom emoji the words name draw as their pictures, which the window
    // fetches with the cell's own; a few at most, as a message's emoji are.
    cell.emoji_pictures = if matches!(cell.kind, Kind::Text | Kind::Muted | Kind::Heading) {
        let mut urls: Vec<String> = emoji_markup(&cell.text)
            .into_iter()
            .map(|emoji| emoji.url)
            .collect();
        urls.sort();
        urls.dedup();
        urls.truncate(EMOJI_PICTURES);
        urls
    } else {
        Vec::new()
    };
    // A colour that isn't one is left out, as an icon that isn't is.
    if icebreak_plugin_api::text::colour(&cell.colour).is_none() {
        cell.colour.clear();
    }
    if !ICONS.contains(&cell.icon.as_str()) {
        cell.icon.clear();
    }
    if cell.options.len() > TREE_NODES {
        return Err("a select has more than 64 options".into());
    }
    for option in &mut cell.options {
        *option = line(option, LABEL_CHARS);
    }
    // A picture for each option at most, each one a picture's address or
    // none; only a drop-down draws them.
    if cell.kind == Kind::Dropdown {
        cell.icons.truncate(cell.options.len());
        for icon in &mut cell.icons {
            if source(icon).is_none() {
                icon.clear();
            }
        }
    } else {
        cell.icons.clear();
    }
    if !(cell.min.is_finite() && cell.max.is_finite() && cell.min < cell.max) {
        cell.min = 0.0;
        cell.max = 1.0;
    }
    if !cell.step.is_finite() || cell.step < 0.0 {
        cell.step = 0.0;
    }
    match cell.kind {
        // A colour the field can't read starts empty rather than refusing
        // the whole drawing.
        Kind::Color if parse_colour(&cell.value).is_none() => cell.value.clear(),
        Kind::Number if !cell.value.is_empty() && cell.value.trim().parse::<f64>().is_err() => {
            cell.value.clear();
        }
        Kind::Icon | Kind::Image | Kind::Tile | Kind::Item | Kind::Button
            if source(&cell.src).is_none() =>
        {
            cell.src.clear();
        }
        _ => {}
    }
    if !cell.hover_src.is_empty() && source(&cell.hover_src).is_none() {
        cell.hover_src.clear();
    }
    // A size out of range is the picture's own instead.
    for side in [&mut cell.width, &mut cell.height] {
        if side.is_some_and(|side| !side.is_finite() || !(8.0..=PICTURE_SIDE).contains(&side)) {
            *side = None;
        }
    }
    // Only a container holds anything, and only what its kind draws.
    if cell.kind != Kind::Section {
        cell.rows.clear();
    }
    if !cell.kind.holds_cells() {
        cell.cells.clear();
    }
    if cell.kind != Kind::Tabs {
        cell.tabs.clear();
    }
    if cell.kind != Kind::List {
        cell.items.clear();
    }
    if cell.kind != Kind::Table {
        cell.header.clear();
        cell.table.clear();
    }
    match cell.kind {
        Kind::Section => check_rows(&mut cell.rows, depth + 1, most)?,
        Kind::Setting | Kind::Item => {
            if depth + 1 > most {
                return Err(format!("its containers nest deeper than {most} levels"));
            }
            for inner in &mut cell.cells {
                check_cell(inner, depth + 1, most)?;
            }
        }
        Kind::Grid => {
            if depth + 1 > most {
                return Err(format!("its containers nest deeper than {most} levels"));
            }
            cell.columns = cell.columns.clamp(1, COLUMNS as u8);
            for inner in &mut cell.cells {
                check_cell(inner, depth + 1, most)?;
            }
        }
        Kind::Tabs => {
            if cell.tabs.is_empty() || cell.tabs.len() > TABS {
                return Err(format!(
                    "a tabs cell has {} tabs, not 1 to {TABS}",
                    cell.tabs.len()
                ));
            }
            for pane in &mut cell.tabs {
                pane.label = line(&pane.label, LABEL_CHARS);
                if pane.label.trim().is_empty() {
                    return Err("a tab has no label".into());
                }
                check_rows(&mut pane.rows, depth + 1, most)?;
            }
        }
        Kind::List => {
            for item in &mut cell.items {
                *item = words(item);
            }
        }
        Kind::Table => {
            if cell.header.len() > COLUMNS || cell.table.iter().any(|row| row.len() > COLUMNS) {
                return Err(format!("a table has more than {COLUMNS} columns"));
            }
            for name in &mut cell.header {
                *name = line(name, LABEL_CHARS);
            }
            for row in &mut cell.table {
                for item in row.iter_mut() {
                    *item = words(item);
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod setting_tests {
    use super::*;
    use serde_json::json;

    /// `when.permission` holds only where the account holds that permission.
    #[test]
    fn a_row_follows_a_permission_the_account_holds() {
        let kick = When {
            permission: Some("kick_members".into()),
            ..When::default()
        };
        let none = Subject::default();
        let granted = ["kick_members", "ban_members"];
        let moderator = Subject {
            granted: &granted,
            ..Subject::default()
        };
        assert!(!kick.matches(&none));
        assert!(kick.matches(&moderator));
        assert!(When::default().matches(&none));
    }

    fn when(test: serde_json::Value) -> When {
        serde_json::from_value(json!({ "setting": test })).expect("a when")
    }

    #[test]
    fn a_row_follows_the_plugins_setting() {
        let values = json!({ "place_avatars": true, "mode": "copy", "list": [] });
        assert!(When::default().setting_holds(&values));
        assert!(when(json!({ "setting": "place_avatars", "is": true })).setting_holds(&values));
        assert!(!when(json!({ "setting": "place_avatars", "is": false })).setting_holds(&values));
        assert!(when(json!({ "setting": "mode", "in": ["copy", "open"] })).setting_holds(&values));
        assert!(when(json!({ "setting": "mode", "not": "open" })).setting_holds(&values));
        assert!(when(json!({ "setting": "list", "empty": true })).setting_holds(&values));
        assert!(!when(json!({ "setting": "gone", "is": true })).setting_holds(&values));
    }
}
