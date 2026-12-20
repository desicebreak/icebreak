use super::*;

/// A label as it can show: plain text on one line, 1 to [`LABEL_CHARS`]
/// characters.
pub(super) fn label(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("it's empty".into());
    }
    if text.chars().count() > LABEL_CHARS {
        return Err(format!("it's longer than {LABEL_CHARS} characters"));
    }
    icebreak_plugin_api::text::check(text)?;
    Ok(text.to_owned())
}

/// An action's or widget's id: letters, digits, `-`, `_`, `.`, `:` and `@`,
/// as it travels inside `plugin/<index>/<action>`, so an id may name what it
/// is about (`vote:d:123`, a DM's `discord:@me:123`).
pub(super) fn plain_id(id: &str) -> bool {
    (1..=LABEL_CHARS).contains(&id.len())
        && id.bytes().all(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'@')
        })
}

/// Checks a plugin's interface changes and menu rows against what Icebreak
/// lets a plugin name.
pub fn check(manifest: &Manifest) -> Checked {
    let mut checked = Checked {
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        ..Checked::default()
    };
    let mut refuse = |what: String, why: &str| {
        checked.refused.push(Refusal {
            what,
            why: why.to_owned(),
        });
    };
    let mut rows = Vec::new();
    for item in &manifest.menus {
        let what = format!("menu row “{}”", item.label);
        if rows.len() == CHANGES {
            refuse(what, "the plugin adds more than 64 menu rows");
            continue;
        }
        let text = match label(&item.label) {
            Ok(text) => text,
            Err(why) => {
                refuse(what, &format!("its label won't show: {why}"));
                continue;
            }
        };
        if !plain_id(&item.action) {
            refuse(what, "its action isn't a plain name");
            continue;
        }
        rows.push(AddedRow {
            target: item.target,
            label: text,
            action: item.action.clone(),
            when: item.when.clone(),
            icon: item
                .icon
                .as_deref()
                .and_then(|icon| ICONS.iter().copied().find(|name| *name == icon)),
        });
    }
    let mut changes: Vec<Change> = Vec::new();
    let ui = manifest.ui.clone().unwrap_or_default();
    let asks = !ui.menu.is_empty()
        || !ui.parts.hide.is_empty()
        || !ui.parts.replace.is_empty()
        || !ui.colors.is_empty()
        || !ui.sizes.is_empty();
    if asks && !manifest.has(MODIFY) {
        refuse(
            "its interface changes".into(),
            "it doesn't declare the ui.modify capability",
        );
    }
    let allowed = asks && manifest.has(MODIFY);
    let mut add = |change: Change, what: String, refuse: &mut dyn FnMut(String, &str)| {
        if changes.len() == CHANGES {
            refuse(what, "the plugin makes more than 64 changes");
        } else if changes.iter().any(|other| other.key() == change.key()) {
            refuse(what, "the plugin changes it twice");
        } else {
            changes.push(change);
        }
    };
    for edit in ui.menu.iter().filter(|_| allowed) {
        let what = format!("menu row {}", edit.row);
        if DANGER_ROWS.contains(&edit.row.as_str()) {
            refuse(what, "it's drawn in the danger tone, so it can't change");
            continue;
        }
        if !EDITABLE_ROWS.contains(&edit.row.as_str()) {
            refuse(what, "this row can't be changed, or no longer exists");
            continue;
        }
        let label = match edit.label.as_deref().map(label).transpose() {
            Ok(label) => label,
            Err(why) => {
                refuse(what, &format!("its label won't show: {why}"));
                continue;
            }
        };
        let place = match (&edit.before, &edit.after) {
            (Some(_), Some(_)) => {
                refuse(what, "it names both before and after");
                continue;
            }
            (Some(anchor), None) => Some(Place::Before(anchor.clone())),
            (None, Some(anchor)) => Some(Place::After(anchor.clone())),
            (None, None) => None,
        };
        if let Some(Place::Before(anchor) | Place::After(anchor)) = &place
            && !EDITABLE_ROWS.contains(&anchor.as_str())
        {
            refuse(what, "it would move beside a row that can't change");
            continue;
        }
        if !edit.hide && label.is_none() && place.is_none() {
            refuse(what, "it changes nothing");
            continue;
        }
        let change = Change::Row(RowChange {
            target: edit.target,
            row: edit.row.clone(),
            hide: edit.hide,
            label,
            place,
            when: edit.when.clone(),
        });
        add(change, what, &mut refuse);
    }
    let parts = ui.parts.hide.iter().map(|id| (id, false));
    let replaced = ui.parts.replace.iter().map(|id| (id, true));
    for (id, replace) in parts.chain(replaced).filter(|_| allowed) {
        let what = format!("part {id}");
        if protected_part(id) {
            refuse(what, "no plugin can change it");
            continue;
        }
        let Some(part) = Part::from_id(id) else {
            refuse(what, "this part no longer exists");
            continue;
        };
        let change = if replace {
            if !part.replaceable() {
                refuse(what, "this part can't be replaced");
                continue;
            }
            if manifest.entry.is_none() {
                refuse(
                    what,
                    "replacing a part needs the plugin's module to draw it",
                );
                continue;
            }
            Change::ReplacePart(part)
        } else {
            if !part.hideable() {
                refuse(what, "this part can't be hidden");
                continue;
            }
            Change::HidePart(part)
        };
        add(change, what, &mut refuse);
    }
    for (name, value) in ui.colors.iter().filter(|_| allowed) {
        let what = format!("colour {name}");
        if LOCKED_COLOURS.contains(&name.as_str()) {
            refuse(what, "Icebreak's warnings use it, so no plugin can set it");
            continue;
        }
        let Some(token) = COLOURS.into_iter().find(|token| token == name) else {
            refuse(what, "Icebreak has no colour by this name");
            continue;
        };
        let Some(colour) = parse_colour(value) else {
            refuse(what, "its value isn't #rgb, #rrggbb or #rrggbbaa");
            continue;
        };
        if TEXT_ON.iter().any(|(text, _)| *text == token) && colour >> 24 != 0xff {
            refuse(what, "a text colour must be opaque");
            continue;
        }
        add(Change::Colour(token, colour), what, &mut refuse);
    }
    for (name, &value) in ui.sizes.iter().filter(|_| allowed) {
        let what = format!("size {name}");
        let Some(size) = Size::from_id(name) else {
            refuse(what, "Icebreak has no size by this name");
            continue;
        };
        if !value.is_finite() {
            refuse(what, "it isn't a number of pixels");
            continue;
        }
        let (least, most) = size.range();
        add(
            Change::Size(size, (value as f32).clamp(least, most)),
            what,
            &mut refuse,
        );
    }
    checked.changes = changes;
    checked.rows = rows;
    // Buttons the manifest puts where Icebreak already draws rows of its own.
    // They need no capability: they are the plugin's own surface, as a slot is.
    fn buttons(items: &[Button], what: &str, refused: &mut Vec<Refusal>) -> Vec<Button> {
        let mut checked = Vec::new();
        for item in items {
            let name = format!("{what} “{}”", item.label);
            if checked.len() == CHANGES {
                refused.push(Refusal {
                    what: name,
                    why: format!("the plugin adds more than {CHANGES} of them"),
                });
                continue;
            }
            let label = match label(&item.label) {
                Ok(label) => label,
                Err(why) => {
                    refused.push(Refusal {
                        what: name,
                        why: format!("its label won't show: {why}"),
                    });
                    continue;
                }
            };
            if !plain_id(&item.action) {
                refused.push(Refusal {
                    what: name,
                    why: "its action isn't a plain name".to_owned(),
                });
                continue;
            }
            checked.push(Button {
                label,
                action: item.action.clone(),
                icon: item
                    .icon
                    .clone()
                    .filter(|icon| ICONS.contains(&icon.as_str())),
            });
        }
        checked
    }
    // A name for a slot this build doesn't have names nothing that can show.
    for part in &manifest.parts {
        if Slot::from_id(&part.slot).is_none() {
            checked.refused.push(Refusal {
                what: format!("part {}", part.name),
                why: format!("Icebreak has no slot called `{}`", part.slot),
            });
        }
    }
    checked.rail = buttons(&manifest.rail_items, "rail item", &mut checked.refused);
    checked.header = buttons(
        &manifest.header_buttons,
        "header button",
        &mut checked.refused,
    );
    checked
}

/// A plugin as the interface names it: in an added row's id, by its
/// index, and beside what it draws, by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginName {
    pub id: String,
    pub name: String,
}

/// Every change the enabled plugins make to the interface, which
/// [`derive`] builds from their checked manifests. Each change carries the
/// index of its plugin in `plugins`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiOverrides {
    pub plugins: Vec<PluginName>,
    /// One bit per [`Part`] hidden.
    pub(super) hidden: u16,
    pub replaced: Vec<(Part, usize)>,
    pub rows: Vec<(RowChange, usize)>,
    pub added: Vec<(AddedRow, usize)>,
    /// Buttons at the bottom of the server rail, and in a conversation's
    /// header, each with its plugin's index.
    pub rail: Vec<(Button, usize)>,
    pub header: Vec<(Button, usize)>,
    pub colours: Vec<(&'static str, u32, usize)>,
    pub sizes: Vec<(Size, f32, usize)>,
}

impl UiOverrides {
    pub fn hides(&self, part: Part) -> bool {
        self.hidden & part.bit() != 0
    }

    /// Hides `part` too, as a plugin's `ui.hide_parts` asks while it runs.
    pub fn hide(&mut self, part: Part) {
        self.hidden |= part.bit();
    }

    pub fn size(&self, size: Size) -> Option<f32> {
        self.sizes
            .iter()
            .find(|(each, _, _)| *each == size)
            .map(|&(_, value, _)| value)
    }

    /// The id an added row reports when chosen.
    pub fn row_id(plugin: usize, action: &str) -> String {
        format!("{ROW_PREFIX}{plugin}/{action}")
    }

    /// The plugin and action an added row's id names.
    pub fn chosen<'a>(&self, id: &'a str) -> Option<(&PluginName, &'a str)> {
        let (plugin, action) = id.strip_prefix(ROW_PREFIX)?.split_once('/')?;
        let plugin = self.plugins.get(plugin.parse::<usize>().ok()?)?;
        Some((plugin, action))
    }
}

/// What an added menu row's id starts with.
pub const ROW_PREFIX: &str = "plugin/";

/// Two plugins changing one thing differently: the one that keeps the
/// change, and the one that stays enabled without it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub key: Key,
    pub kept: String,
    pub lost: String,
}

/// The overrides of the plugins given, in order, and where they collide.
/// The first plugin keeps a change both make, unless `choices` names the
/// plugin the person chose for it. `None` when no plugin changes anything.
pub fn derive(
    plugins: &[Checked],
    choices: &BTreeMap<Key, String>,
) -> (Option<Arc<UiOverrides>>, Vec<Conflict>) {
    let mut overrides = UiOverrides::default();
    let mut conflicts = Vec::new();
    // Each key's change, and the plugin making it.
    let mut taken: BTreeMap<Key, (usize, &Change)> = BTreeMap::new();
    for (index, plugin) in plugins.iter().enumerate() {
        for change in &plugin.changes {
            let key = change.key();
            match taken.get(&key) {
                Some((_, other)) if other.agrees(change) => {}
                Some(&(holder, _)) => {
                    let chosen = choices.get(&key);
                    let wins = chosen == Some(&plugin.id);
                    let (kept, lost) = if wins {
                        taken.insert(key.clone(), (index, change));
                        (index, holder)
                    } else {
                        (holder, index)
                    };
                    conflicts.push(Conflict {
                        key,
                        kept: plugins[kept].id.clone(),
                        lost: plugins[lost].id.clone(),
                    });
                }
                None => {
                    taken.insert(key, (index, change));
                }
            }
        }
    }
    for (_, (index, change)) in taken {
        match change {
            Change::Row(row) => overrides.rows.push((row.clone(), index)),
            Change::HidePart(part) => overrides.hidden |= part.bit(),
            Change::ReplacePart(part) => overrides.replaced.push((*part, index)),
            Change::Colour(token, colour) => overrides.colours.push((token, *colour, index)),
            Change::Size(size, value) => overrides.sizes.push((*size, *value, index)),
        }
    }
    for (index, plugin) in plugins.iter().enumerate() {
        overrides
            .added
            .extend(plugin.rows.iter().map(|row| (row.clone(), index)));
        overrides
            .rail
            .extend(plugin.rail.iter().map(|row| (row.clone(), index)));
        overrides
            .header
            .extend(plugin.header.iter().map(|row| (row.clone(), index)));
    }
    let unused = overrides.hidden == 0
        && overrides.replaced.is_empty()
        && overrides.rows.is_empty()
        && overrides.added.is_empty()
        && overrides.rail.is_empty()
        && overrides.header.is_empty()
        && overrides.colours.is_empty()
        && overrides.sizes.is_empty();
    if unused {
        return (None, conflicts);
    }
    overrides.plugins = plugins
        .iter()
        .map(|plugin| PluginName {
            id: plugin.id.clone(),
            name: plugin.name.clone(),
        })
        .collect();
    (Some(Arc::new(overrides)), conflicts)
}
