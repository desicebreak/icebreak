use super::*;

impl TopBar {
    /// Whether a label asks for the time, so a clock runs.
    pub fn shows_time(&self) -> bool {
        self.centre.contains("{time}") || self.right.contains("{time}")
    }

    /// Whether a label asks for what's playing.
    pub fn shows_playing(&self) -> bool {
        self.centre.contains("{now_playing}") || self.right.contains("{now_playing}")
    }
}

/// The composer as a console's input line: no box, a hairline under it that
/// draws across in an accent while it has the keys, a prompt, a placeholder
/// that types itself and a coloured caret. Every button and function of the
/// composer stays.
#[derive(Clone, Debug, PartialEq)]
pub struct Console {
    /// The hairline at rest and while focused, ARGB; `line` and `accent`
    /// when not set.
    pub line: Option<u32>,
    pub focus: Option<u32>,
    /// Milliseconds the focused line takes to draw across (0–2000).
    pub draw: f32,
    /// The caret's colour, ARGB; the text's when not set.
    pub caret: Option<u32>,
    /// The placeholder types itself, once each time the empty composer
    /// takes the keys, at this many milliseconds a letter (0 for never).
    pub typing: f32,
}

impl Default for Console {
    fn default() -> Self {
        Self {
            line: None,
            focus: None,
            draw: 420.0,
            caret: None,
            typing: 38.0,
        }
    }
}

/// The theme's words and marks around the window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chrome {
    pub labels: BTreeMap<Label, String>,
    /// Marks before and after names, by place.
    pub prefix: BTreeMap<Place, String>,
    pub suffix: BTreeMap<Place, String>,
    /// What goes before and after a message's time, from a pattern such as
    /// `[HH:MM]`; the time itself follows the person's clock setting.
    pub time: Option<(String, String)>,
    pub hide: BTreeSet<Hide>,
    pub rail: Option<RailMode>,
    /// The id of the active slider that sets the text rail's width.
    pub rail_resize: Option<String>,
    /// Pixels of the rail in its text mode (96–320).
    pub rail_width: Option<f32>,
    /// The text rail's rows.
    pub rail_rows: RailRows,
    pub caret: Option<Caret>,
    /// Drawn before the composer's text, such as `$`.
    pub prompt: Option<String>,
    /// The member list's status column, by presence; `{n}` is the row's
    /// place in its group, from 0.
    pub status: BTreeMap<Presence, String>,
    /// The lists drawn as file trees.
    pub tree: BTreeSet<TreeList>,
    /// Their lines' colour: a theme colour by name, or ARGB.
    pub tree_ink: Option<TreeInk>,
    pub tree_colour: Option<u32>,
    /// Server folders in the text rail and channel categories as
    /// directories: the marks before an open and a closed one, and after
    /// the name, such as `▾`, `▸` and `/`.
    pub folders: Option<Folders>,
    /// The type role whose face the chrome's words take, such as `code`
    /// for monospaced labels.
    pub font: Option<Role>,
    /// A bar across the window's top.
    pub topbar: Option<TopBar>,
    /// The composer as a console's input line.
    pub console: Option<Console>,
    /// Marks before members' names by their group's place in the member
    /// list: the first group's, the second's, … the last repeating, such as
    /// `@` and `+`.
    pub member_by_role: Vec<String>,
    /// Marks before notices in the conversation, such as `-->` before a join.
    pub system: BTreeMap<SystemKind, String>,
    /// A line of text across the foot of the conversation, as a terminal's
    /// status bar.
    pub status_line: Option<StatusLine>,
    /// Panes framed with box-drawing characters.
    pub box_frame: Option<BoxFrame>,
    /// Counts after the names of tree rows.
    pub counts: Option<Counts>,
}

/// A line across the conversation's foot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusLine {
    /// Plain text with the placeholders of [`STATUS_PLACEHOLDERS`].
    pub text: String,
    /// Over the composer rather than under it.
    pub above: bool,
}

/// How a folder or category reads as a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    pub open: String,
    pub closed: String,
    pub suffix: String,
}

impl Default for Folders {
    fn default() -> Self {
        Self {
            open: "▾".into(),
            closed: "▸".into(),
            suffix: "/".into(),
        }
    }
}

impl Chrome {
    /// Whether it changes anything at all.
    #[cfg(test)]
    pub fn is_stock(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the rail lists servers as text.
    pub fn rail_text(&self) -> bool {
        matches!(self.rail, Some(RailMode::Text) | Some(RailMode::Hybrid))
            || self.hide.contains(&Hide::ServerIcons)
    }

    /// Whether the text rail shows each row's icon before its name.
    pub fn rail_hybrid(&self) -> bool {
        self.rail == Some(RailMode::Hybrid) && !self.hide.contains(&Hide::ServerIcons)
    }

    /// What it changes, in a few words each, for `icebreak theme check`.
    pub fn summary(&self) -> Vec<String> {
        let mut parts = Vec::new();
        if !self.labels.is_empty() {
            parts.push(format!("{} labels", self.labels.len()));
        }
        let marks = self.prefix.len() + self.suffix.len() + usize::from(self.time.is_some());
        if marks > 0 {
            parts.push(format!("{marks} marks"));
        }
        for hidden in &self.hide {
            parts.push(format!("no {}", hidden.name()));
        }
        if self.rail_hybrid() {
            parts.push("hybrid rail".into());
        } else if self.rail_text() {
            parts.push("text rail".into());
        }
        if self.caret == Some(Caret::Block) {
            parts.push("block caret".into());
        }
        if self.prompt.is_some() {
            parts.push("prompt".into());
        }
        if !self.status.is_empty() {
            parts.push("status column".into());
        }
        if self.folders.is_some() {
            parts.push("folders".into());
        }
        if let Some(font) = self.font {
            parts.push(format!("{} face", font.name()));
        }
        if let Some(bar) = &self.topbar {
            parts.push(format!("top bar ({} workspaces)", bar.workspaces));
        }
        if self.console.is_some() {
            parts.push("console composer".into());
        }
        if !self.tree.is_empty() {
            let lists: Vec<&str> = self.tree.iter().map(|list| list.name()).collect();
            parts.push(format!("trees ({})", lists.join(", ")));
        }
        if !self.member_by_role.is_empty() {
            parts.push("marks by role".into());
        }
        if !self.system.is_empty() {
            parts.push("notice marks".into());
        }
        if self.status_line.is_some() {
            parts.push("status line".into());
        }
        if let Some(frame) = self
            .box_frame
            .as_ref()
            .filter(|frame| !frame.panes.is_empty())
        {
            let panes: Vec<&str> = frame.panes.iter().map(|pane| pane.name()).collect();
            parts.push(format!("box frames ({})", panes.join(", ")));
        }
        if self
            .counts
            .as_ref()
            .is_some_and(|counts| !counts.mentions.is_empty() || !counts.unread.is_empty())
        {
            parts.push("row counts".into());
        }
        parts
    }
}

/// Every placeholder a label may use.
pub const PLACEHOLDERS: [&str; 10] = [
    "channel",
    "server",
    "n",
    "role",
    "name",
    "topic",
    "date",
    "time",
    "typing",
    "unread_channels",
];

/// Fills a label's placeholders. A placeholder without a value stays empty.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) => {
                let key = &after[..close];
                if let Some((_, value)) = values.iter().find(|(name, _)| *name == key) {
                    out.push_str(value);
                } else if !PLACEHOLDERS.contains(&key) {
                    // Not a placeholder at all: left as written.
                    out.push('{');
                    out.push_str(key);
                    out.push('}');
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// A member list group's heading, `Leads — 2` or `MEMBERS — 3`, split into
/// its name and count.
pub fn split_group(heading: &str) -> (&str, &str) {
    match heading.rsplit_once(" — ") {
        Some((role, count)) if count.chars().all(|c| c.is_ascii_digit()) && !count.is_empty() => {
            (role, count)
        }
        _ => (heading, ""),
    }
}

/// Who is typing, from the stock line, as names and how many.
pub fn split_typing(line: &str) -> (String, usize) {
    if line.starts_with("Several people") {
        return ("several people".into(), 4);
    }
    let names = line
        .strip_suffix(" is typing...")
        .or_else(|| line.strip_suffix(" are typing..."))
        .unwrap_or(line);
    let count = 1 + names.matches(", ").count() + names.matches(" and ").count();
    (names.to_owned(), count)
}

/// Plain text on one line: no control characters, and none of the marks that
/// turn text around, which would let a label reorder what's beside it.
pub(super) fn plain(value: &Value, place: &str, most: usize) -> Result<String, Error> {
    let text = value
        .as_str()
        .ok_or_else(|| Error(format!("\"{place}\" has to be text")))?;
    if text.chars().count() > most || text.chars().any(super::super::refused_char) {
        return Err(Error(format!(
            "\"{place}\" is plain text, at most {most} characters, on one line"
        )));
    }
    Ok(text.to_owned())
}

/// Refuses a `{word}` the label doesn't take.
pub(super) fn placeholders(text: &str, place: &str, allowed: &[&str]) -> Result<(), Error> {
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        let key = &after[..close];
        if !allowed.contains(&key) {
            let takes = if allowed.is_empty() {
                "none".to_owned()
            } else {
                allowed
                    .iter()
                    .map(|name| format!("{{{name}}}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return Err(Error(format!(
                "\"{place}\" can't use {{{key}}}; it takes {takes}"
            )));
        }
        rest = &after[close + 1..];
    }
    Ok(())
}

pub(super) fn marks(
    value: &Value,
    place: &str,
    into: &mut BTreeMap<Place, String>,
    by_role: Option<&mut Vec<String>>,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let mut by_role = by_role;
    for (key, value) in object(value, place)? {
        let at = format!("{place}.{key}");
        if key == "member_by_role"
            && let Some(by_role) = by_role.as_deref_mut()
        {
            let items = value
                .as_array()
                .filter(|items| !items.is_empty() && items.len() <= MAX_ROLE_MARKS)
                .ok_or_else(|| {
                    Error(format!(
                        "\"{at}\" is a list of 1 to {MAX_ROLE_MARKS} marks, the first group's first"
                    ))
                })?;
            *by_role = items
                .iter()
                .enumerate()
                .map(|(index, item)| plain(item, &format!("{at}[{index}]"), MAX_MARK))
                .collect::<Result<_, _>>()?;
            continue;
        }
        match Place::named(key) {
            Some(spot) => {
                into.insert(spot, plain(value, &at, MAX_MARK)?);
            }
            None => notes.push(format!("\"{at}\" isn't a place for a mark; ignored")),
        }
    }
    Ok(())
}

/// Reads `chrome.rail.rows`: the text rail's row sizes and its selected
/// row's ground.
pub(super) fn read_rail_rows(
    value: &Value,
    here: &str,
    rows: &mut RailRows,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    for (key, value) in object(value, here)? {
        let at = format!("{here}.{key}");
        match key.as_str() {
            "height" => rows.height = Some(number(value, &at, (16.0, 48.0))?),
            "radius" => rows.radius = Some(number(value, &at, (0.0, 24.0))?),
            "gap" => rows.gap = Some(number(value, &at, (0.0, 12.0))?),
            "padding" => rows.padding = Some(number(value, &at, (0.0, 16.0))?),
            "spacing" => rows.spacing = Some(number(value, &at, (0.0, 16.0))?),
            "icon" => rows.icon = Some(number(value, &at, (12.0, 24.0))?),
            "text" => rows.text = Some(number(value, &at, (11.0, 18.0))?),
            "selected" => {
                rows.selected = Some(named(value, &at, RailSelected::ALL, RailSelected::name)?);
            }
            _ => notes.push(format!(
                "\"{at}\" isn't something a rail row takes; ignored"
            )),
        }
    }
    Ok(())
}

pub(super) fn read_composer(
    value: &Value,
    here: &str,
    chrome: &mut Chrome,
    notes: &mut Vec<String>,
) -> Result<(), Error> {
    let fields = object(value, here)?;
    // The style first: a console's prompt may be longer.
    if let Some(style) = fields.get("style") {
        match style.as_str() {
            Some("console") => {
                chrome.console.get_or_insert_with(Console::default);
            }
            Some("box") => chrome.console = None,
            _ => {
                return Err(Error(format!("\"{here}.style\" is \"box\" or \"console\"")));
            }
        }
    }
    for (key, value) in fields {
        let at = format!("{here}.{key}");
        let console = |chrome: &mut Chrome| -> Result<(), Error> {
            if chrome.console.is_none() {
                return Err(Error(format!(
                    "\"{at}\" is for the console composer: set \"style\": \"console\""
                )));
            }
            Ok(())
        };
        match key.as_str() {
            "style" => {}
            "caret" => chrome.caret = Some(named(value, &at, Caret::ALL, Caret::name)?),
            "prompt" => {
                let most = if chrome.console.is_some() {
                    MAX_CONSOLE_PROMPT
                } else {
                    MAX_PROMPT
                };
                chrome.prompt = Some(plain(value, &at, most)?);
            }
            "line" | "focus_line" | "caret_colour" => {
                console(chrome)?;
                let colour = colour_at(value, &at)?;
                let shown = chrome.console.as_mut().expect("checked");
                match key.as_str() {
                    "line" => shown.line = Some(colour),
                    "focus_line" => shown.focus = Some(colour),
                    _ => shown.caret = Some(colour),
                }
            }
            "draw" => {
                console(chrome)?;
                chrome.console.as_mut().expect("checked").draw = number(value, &at, (0.0, 2000.0))?;
            }
            "typing" => {
                console(chrome)?;
                chrome.console.as_mut().expect("checked").typing =
                    number(value, &at, (0.0, 400.0))?;
            }
            _ => notes.push(format!(
                "\"{at}\" isn't something the composer takes; ignored"
            )),
        }
    }
    Ok(())
}
