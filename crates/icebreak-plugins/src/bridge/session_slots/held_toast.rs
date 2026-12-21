use super::*;

impl HeldToast {
    /// The toast as the chain is asked about it: the title and picture it
    /// would show, person and all.
    pub(in super::super) fn pending(&self) -> icebreak_plugin_api::hook::ToastPending {
        let person = self.person.as_ref();
        icebreak_plugin_api::hook::ToastPending {
            plugin: self.plugin.to_string(),
            kind: "toast".to_owned(),
            title: self
                .request
                .title
                .clone()
                .filter(|title| !title.trim().is_empty())
                .or_else(|| {
                    person.map(|person| {
                        person
                            .display_name
                            .clone()
                            .unwrap_or_else(|| person.name.clone())
                    })
                })
                .unwrap_or_default(),
            text: self.request.text.clone(),
            from: self.request.from.clone().unwrap_or_default(),
            avatar: self
                .request
                .avatar
                .clone()
                .filter(|avatar| !avatar.trim().is_empty())
                .or_else(|| person.and_then(|person| person.avatar.clone()))
                .unwrap_or_default(),
            icon: self.request.icon.clone().unwrap_or_default(),
            room: self.request.room.clone().unwrap_or_default(),
            message: self.request.message.clone().unwrap_or_default(),
            timeout_ms: self.request.timeout_ms,
            sticky: self.request.sticky,
            key: self.request.key.clone().unwrap_or_default(),
            show: true,
        }
    }

    /// Draws it as its plugin posted it, straight to the interface: the
    /// session's frame window has gone by while the chain answered.
    pub(in super::super) fn show(self, shared: &Shared, id: u64) {
        let Some(parts) = shared
            .registry()
            .entry(&self.plugin)
            .filter(|entry| entry.runs())
            .map(|entry| entry.manifest.parts.clone())
        else {
            return;
        };
        if let Ok(output) = toast_output(&self.plugin, &parts, self.request, self.person, || {
            format!("h:{id}")
        }) {
            shared.announce(Notice::Slot(output));
        }
    }

    /// Draws it as the chain answered, or not at all when its `show` is off.
    /// The answer's picture replaces the poster's, an empty one leaving the
    /// toast without.
    pub(in super::super) fn show_as(
        mut self,
        shared: &Shared,
        id: u64,
        answer: icebreak_plugin_api::hook::ToastPending,
    ) {
        if !answer.show {
            return;
        }
        let some = |text: String| (!text.trim().is_empty()).then_some(text);
        self.request.title = some(answer.title);
        self.request.text = answer.text;
        self.request.from = some(answer.from);
        self.request.icon = some(answer.icon);
        self.request.timeout_ms = answer.timeout_ms;
        self.request.sticky = answer.sticky;
        self.request.avatar = some(answer.avatar);
        if self.request.avatar.is_none() {
            // The person's picture would come back for an empty avatar.
            self.person = None;
        }
        self.show(shared, id);
    }
}

/// A toast's drawing (`ui.toast`): its words as the tree's one text cell,
/// its picture an image cell before it (so the window fetches it as it
/// fetches any plugin picture), and the rest of what the plugin gave as the
/// tree's [`ToastCard`](icebreak_plugins_ui::ui::ToastCard). It is the plugin's drawing in
/// the toast slot named by its `key`, or by the name `fresh` gives, so it
/// joins the plugin's other toasts rather than replacing them. What can't be
/// drawn is the answer the caller gets.
pub(super) fn toast_output(
    plugin: &PluginId,
    parts: &[PartDecl],
    request: Line,
    person: Option<icebreak_plugin_api::event::PersonView>,
    fresh: impl FnOnce() -> String,
) -> Result<slots::Output, HostReturn> {
    // Words the person reads in one glance: a toast shows its first lines.
    fn clipped(text: &str, most: usize) -> String {
        let text = text.trim();
        match text.char_indices().nth(most) {
            Some((cut, _)) => format!("{}\u{2026}", text[..cut].trim_end()),
            None => text.to_owned(),
        }
    }
    let title = request
        .title
        .filter(|title| !title.trim().is_empty())
        .or_else(|| {
            person.as_ref().map(|person| {
                person
                    .display_name
                    .clone()
                    .unwrap_or_else(|| person.name.clone())
            })
        })
        .map(|title| clipped(&title, 120))
        .unwrap_or_default();
    if request.text.trim().is_empty() && title.is_empty() {
        return Err(HostReturn::Error {
            message: "the toast says nothing: give it text or a title".to_owned(),
        });
    }
    let avatar = request
        .avatar
        .filter(|avatar| !avatar.trim().is_empty() && avatar.len() <= 2048)
        .or_else(|| person.and_then(|person| person.avatar))
        .unwrap_or_default();
    {
        let mut rows = Vec::new();
        if !avatar.is_empty() {
            rows.push(
                serde_json::json!({ "cells": [{ "kind": "image", "src": avatar, "text": title }] }),
            );
        }
        // The words, one paragraph: a toast's lines run on.
        let words = clipped(
            &request
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            600,
        );
        if !words.is_empty() {
            rows.push(serde_json::json!({ "cells": [{ "kind": "text", "text": words }] }));
        }
        let mut tree = match icebreak_plugins_ui::ui::Tree::parse_within(
            &serde_json::json!({ "rows": rows }).to_string(),
            Slot::Toast.limits(),
        ) {
            Ok(tree) => tree,
            Err(reason) => {
                return Err(HostReturn::Denied {
                    reason: format!("the toast can't be drawn: {reason}"),
                });
            }
        };
        tree.part = icebreak_plugins_ui::ui::part_id(plugin.as_str(), parts, Slot::Toast, None)
            .unwrap_or_default();
        let message = request.message.filter(|message| !message.is_empty());
        tree.click =
            icebreak_plugins_ui::ui::Click::asked(request.room, request.id).map(|mut click| {
                click.message = message.filter(|_| click.room.is_some());
                Box::new(click)
            });
        tree.toast = Some(Box::new(icebreak_plugins_ui::ui::ToastCard {
            title,
            from: request
                .from
                .map(|from| clipped(&from, 160))
                .unwrap_or_default(),
            avatar,
            icon: request.icon.unwrap_or_default(),
            timeout_ms: if request.sticky {
                Some(0)
            } else {
                request.timeout_ms.map(|ms| ms.clamp(1, Line::LONGEST_MS))
            },
        }));
        tree.subject = Some(
            match request
                .key
                .filter(|key| !key.is_empty() && key.len() <= 128)
            {
                Some(key) => format!("key:{key}"),
                None => fresh(),
            },
        );
        Ok(slots::Output::SetSlot {
            plugin: plugin.to_string(),
            slot: Slot::Toast,
            tree,
        })
    }
}

impl Session {
    /// A line for the person under the plugin's name, in the banner slot or the
    /// toast's.
    pub(in super::super) fn paint_line(
        &mut self,
        plugin: &PluginId,
        parts: &[PartDecl],
        slot: Slot,
        text: &str,
        icon: &str,
        click: Option<Box<icebreak_plugins_ui::ui::Click>>,
    ) -> HostReturn {
        if text.trim().is_empty() {
            return HostReturn::Error {
                message: "the line to show is empty".to_owned(),
            };
        }
        let tree = serde_json::json!({
            "rows": [{ "cells": [{ "kind": "text", "text": text, "icon": icon }] }]
        });
        let mut tree = match icebreak_plugins_ui::ui::Tree::parse(&tree.to_string()) {
            Ok(tree) => tree,
            Err(reason) => {
                return HostReturn::Denied {
                    reason: format!("the line can't be drawn: {reason}"),
                };
            }
        };
        // A line names no part, so it is the first its slot has, if any.
        tree.part = icebreak_plugins_ui::ui::part_id(plugin.as_str(), parts, slot, None)
            .unwrap_or_default();
        tree.click = click;
        self.painting.queue(
            Instant::now(),
            slots::Output::SetSlot {
                plugin: plugin.to_string(),
                slot,
                tree,
            },
        );
        answered(SlotDrawn::yes())
    }

    /// Checks a plugin's mark for a row of the channel list and queues it for
    /// the interface, coalesced as a slot's drawing is.
    pub(in super::super) fn mark_row(
        &mut self,
        plugin: &PluginId,
        request: call::MarkRow,
    ) -> HostReturn {
        match row_mark(&request) {
            Ok(mark) => {
                self.painting.queue(
                    Instant::now(),
                    slots::Output::MarkRow {
                        plugin: plugin.to_string(),
                        room: request.room,
                        person: request.person,
                        mark: (!mark.is_empty()).then_some(mark),
                    },
                );
                answered(SlotDrawn::yes())
            }
            Err(reason) => HostReturn::Error {
                message: format!("the row can't be marked: {reason}"),
            },
        }
    }

    /// Queues taking back what a plugin marked, on one room's rows or all.
    pub(in super::super) fn clear_rows(
        &mut self,
        plugin: &PluginId,
        room: Option<String>,
    ) -> HostReturn {
        let room = room.filter(|room| !room.is_empty());
        // A mark still waiting for the interface goes before the clear does,
        // so the order the plugin called in is the order drawn.
        self.painting.drawn.retain(|queued| {
            !matches!(queued, slots::Output::MarkRow { plugin: by, room: on, .. }
                if by == plugin.as_str() && room.as_ref().is_none_or(|room| room == on))
        });
        self.painting.queue(
            Instant::now(),
            slots::Output::ClearRows {
                plugin: plugin.to_string(),
                room,
            },
        );
        answered(SlotDrawn::yes())
    }
}

/// A `ui.mark_row` request, checked: the room and person are ids, the badges
/// are member badges, the words are a line each, the buttons have ids and an
/// icon or words. Refused whole with the reason, never cut.
pub(in super::super) fn row_mark(request: &call::MarkRow) -> Result<slots::RowMark, String> {
    let id = |what: &str, value: &str| {
        if value.is_empty() || value.len() > 512 || value.chars().any(char::is_control) {
            Err(format!("its {what} isn't an id"))
        } else {
            Ok(())
        }
    };
    id("room", &request.room)?;
    if let Some(person) = &request.person {
        id("person", person)?;
    }
    if request.badges.len() > call::MarkRow::BADGES {
        return Err(format!(
            "a row takes at most {} badges from one plugin",
            call::MarkRow::BADGES
        ));
    }
    let badges = request
        .badges
        .iter()
        .map(|badge| slots::Badge::parse(badge).map_err(|why| format!("a badge: {why}")))
        .collect::<Result<Vec<_>, _>>()?;
    // A tooltip may run to a few lines, as a voice channel's card does; what
    // a line of words can't hold is left out rather than refused.
    let tooltip = icebreak_plugin_api::text::strip(request.tooltip.as_deref().unwrap_or_default());
    let tooltip = tooltip.trim();
    if tooltip.chars().count() > call::MarkRow::TOOLTIP_CHARS {
        return Err(format!(
            "its tooltip is longer than {} characters",
            call::MarkRow::TOOLTIP_CHARS
        ));
    }
    if tooltip.lines().count() > call::MarkRow::TOOLTIP_LINES {
        return Err(format!(
            "its tooltip is more than {} lines",
            call::MarkRow::TOOLTIP_LINES
        ));
    }
    if request.buttons.len() > call::MarkRow::BUTTONS {
        return Err(format!(
            "a row takes at most {} buttons from one plugin",
            call::MarkRow::BUTTONS
        ));
    }
    let mut buttons = Vec::with_capacity(request.buttons.len());
    for button in &request.buttons {
        if button.id.is_empty() || button.id.len() > call::MarkRow::ID_BYTES {
            return Err(format!(
                "a button's id is 1 to {} bytes",
                call::MarkRow::ID_BYTES
            ));
        }
        let icon = if button.icon.is_empty() {
            String::new()
        } else if icebreak_plugins_ui::ui::ICONS.contains(&button.icon.as_str()) {
            button.icon.clone()
        } else {
            return Err(format!("the icon `{}` isn't one of the kit's", button.icon));
        };
        let label = button.label.trim();
        if label.chars().count() > call::MarkRow::LABEL_CHARS {
            return Err(format!(
                "a button's label is longer than {} characters",
                call::MarkRow::LABEL_CHARS
            ));
        }
        if icon.is_empty() && label.is_empty() {
            return Err("a button needs an icon or a label".to_owned());
        }
        if !label.is_empty() {
            icebreak_plugin_api::text::check(label)
                .map_err(|why| format!("a button's label: {why}"))?;
        }
        buttons.push(slots::RowButton {
            id: button.id.clone(),
            icon,
            label: label.to_owned(),
        });
    }
    Ok(slots::RowMark {
        badges,
        tooltip: tooltip.to_owned(),
        hidden: request.hidden,
        buttons,
        order: request.order,
        name: words(request.name.as_deref(), "name", call::MarkRow::NAME_CHARS)?,
        line: words(request.line.as_deref(), "line", call::MarkRow::LINE_CHARS)?,
        colour: match request.colour.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(code) => Some(
                icebreak_plugin_api::text::colour(code)
                    .ok_or_else(|| format!("its colour `{code}` isn't `#rrggbb`"))?,
            ),
        },
        muted: request.muted,
        section: words(
            request.section.as_deref(),
            "section",
            call::MarkRow::SECTION_CHARS,
        )?,
        section_colour: match request.section_colour.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(code) => Some(
                icebreak_plugin_api::text::colour(code)
                    .ok_or_else(|| format!("its section_colour `{code}` isn't `#rrggbb`"))?,
            ),
        },
    })
}

/// A row's name or line: one line of words, trimmed, refused past `most`
/// characters or with a character that hides or turns text around; empty is
/// none.
pub(super) fn words(text: Option<&str>, what: &str, most: usize) -> Result<Option<String>, String> {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    if text.chars().count() > most {
        return Err(format!("its {what} is longer than {most} characters"));
    }
    if text.contains('\n') {
        return Err(format!("its {what} is one line"));
    }
    icebreak_plugin_api::text::check(text).map_err(|why| format!("its {what}: {why}"))?;
    Ok(Some(text.to_owned()))
}
