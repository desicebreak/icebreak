//! Declarative renderer turning `icebreak_plugins_ui::ui::Tree` into Rune
//! elements and dispatching `Input::Widget` events back to `icebreak-core`.

use icebreak_app_state::{Action, OverlayAction};
use icebreak_plugins_ui::{
    Input,
    slots::Slot,
    ui::{Cell, Kind, Row, Tone, Tree, Variant},
};
use rune::{Color, El, col, el, row, text};

use icebreak_rune_kit::{
    look::{Look, type_},
    widgets as kit,
    widgets::small_button,
    window::Window,
};

pub fn render(w: &Window, plugin: &str, slot: Slot, tree: &Tree) -> El {
    let subject = tree.subject.as_deref().unwrap_or("");
    render_rows(w, plugin, slot, subject, &tree.rows, 0)
}

fn render_rows(
    w: &Window,
    plugin: &str,
    slot: Slot,
    subject: &str,
    rows: &[Row],
    depth: usize,
) -> El {
    let mut out = col().w_full().gap(6.0);
    for (index, r) in rows.iter().enumerate() {
        out = out.child(render_row(w, plugin, slot, subject, r, index, depth));
    }
    out
}

fn render_row(
    w: &Window,
    plugin: &str,
    slot: Slot,
    subject: &str,
    r: &Row,
    index: usize,
    depth: usize,
) -> El {
    let look = &w.look;
    let mut start = row().gap(8.0).items_center().grow(1.0);
    let mut end = row().gap(6.0).items_center();
    let mut has_end = false;
    for (ci, cell) in r.cells.iter().enumerate() {
        let key = format!("pt/{plugin}/{slot:?}/{depth}/{index}/{ci}");
        let node = render_cell(w, plugin, slot, subject, cell, &key, depth);
        if cell.end {
            has_end = true;
            end = end.child(node);
        } else {
            start = start.child(node);
        }
    }
    if r.center {
        start = start.justify_center();
    }
    let mut line = row().w_full().gap(8.0).items_center().child(start);
    if has_end {
        line = line.child(end);
    }
    if r.indent > 0 {
        line = line.pl((r.indent.min(3) as f32) * 14.0);
    }
    if r.framed {
        let mut frame = el()
            .w_full()
            .padding(10.0)
            .radius(8.0)
            .fill(look.chat)
            .border(1.0, look.line)
            .child(line);
        if let Some(accent) = parse_hex(&r.colour) {
            frame = row()
                .w_full()
                .radius(8.0)
                .fill(look.chat)
                .border(1.0, look.line)
                .child(el().w(3.0).fill(accent))
                .child(
                    el().grow(1.0)
                        .padding(10.0)
                        .child(frame_inner(w, plugin, slot, subject, r, index, depth)),
                );
        }
        return frame;
    }
    line
}

fn frame_inner(
    w: &Window,
    plugin: &str,
    slot: Slot,
    subject: &str,
    r: &Row,
    index: usize,
    depth: usize,
) -> El {
    let mut line = row().w_full().gap(8.0).items_center();
    for (ci, cell) in r.cells.iter().enumerate() {
        let key = format!("ptf/{plugin}/{slot:?}/{depth}/{index}/{ci}");
        line = line.child(render_cell(w, plugin, slot, subject, cell, &key, depth));
    }
    line
}

fn emit(w: &mut Window, plugin: &str, slot: Slot, subject: &str, id: &str, value: String) {
    if id.is_empty() {
        return;
    }
    w.dispatch(Action::Overlay(OverlayAction::PluginInput(Input::Widget {
        plugin: plugin.to_owned(),
        slot,
        id: id.to_owned(),
        value,
        subject: subject.to_owned(),
    })));
}

fn tone_color(look: &Look, tone: Tone, hex_override: &str) -> Color {
    if let Some(color) = parse_hex(hex_override) {
        return color;
    }
    match tone {
        Tone::Normal => look.text,
        Tone::Muted => look.muted,
        Tone::Accent | Tone::Link => look.accent,
        Tone::Success | Tone::StatusOnline => icebreak_rune_kit::look::rgb(0x43b581),
        Tone::Warning | Tone::StatusIdle => icebreak_rune_kit::look::rgb(0xfaa61a),
        Tone::Danger | Tone::StatusDnd => look.danger,
    }
}

fn parse_hex(raw: &str) -> Option<Color> {
    let hex = raw.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color::srgba_u8(r, g, b, 255))
}

fn button_kind(variant: Variant) -> kit::Kind {
    match variant {
        Variant::Primary | Variant::Success => kit::Kind::Primary,
        Variant::Danger => kit::Kind::Danger,
        Variant::Secondary | Variant::Ghost | Variant::Link => kit::Kind::Plain,
    }
}

fn render_cell(
    w: &Window,
    plugin: &str,
    slot: Slot,
    subject: &str,
    cell: &Cell,
    key: &str,
    depth: usize,
) -> El {
    let look = &w.look;
    let color = tone_color(look, cell.tone, &cell.colour);
    match cell.kind {
        Kind::Text => text(&cell.text).font(type_::ROW).color(color).wrap(),
        Kind::Heading => text(&cell.text).font(type_::HEADING).color(color).wrap(),
        Kind::Caption => text(cell.text.to_uppercase())
            .font(type_::SMALL)
            .color(look.muted)
            .wrap(),
        Kind::Title => text(&cell.text).font(type_::TITLE).color(color).wrap(),
        Kind::Muted => text(&cell.text).font(type_::SMALL).color(look.muted).wrap(),
        Kind::Code => el()
            .px(6.0)
            .py(3.0)
            .radius(4.0)
            .fill(look.chat)
            .child(text(&cell.text).font(type_::SMALL).color(color).wrap()),
        Kind::Badge => el()
            .px(6.0)
            .py(2.0)
            .radius(10.0)
            .fill(look.raised)
            .border(1.0, look.line)
            .child(text(&cell.text).font(type_::SMALL).color(color)),
        Kind::Swatch => row()
            .gap(6.0)
            .items_center()
            .child(
                el().w(12.0)
                    .h(12.0)
                    .radius(3.0)
                    .fill(parse_hex(&cell.colour).unwrap_or(look.accent)),
            )
            .child(text(&cell.text).font(type_::SMALL).color(look.text)),
        Kind::Icon => match super::kit_icons::kit_icon(&cell.icon) {
            Some(icon) => rune::icon(icon, 16.0).color(color),
            None => text(if cell.text.is_empty() {
                &cell.icon
            } else {
                &cell.text
            })
            .font(type_::ROW)
            .color(color),
        },
        Kind::Image => el().px(8.0).py(4.0).radius(6.0).fill(look.raised).child(
            text(if cell.text.is_empty() {
                "🖼"
            } else {
                &cell.text
            })
            .font(type_::SMALL)
            .color(look.muted),
        ),
        Kind::Spinner => text(format!("◌ {}", cell.text))
            .font(type_::SMALL)
            .color(look.secondary),
        Kind::Divider => el().w_full().h(1.0).fill(look.line),
        Kind::Spacer => el().grow(1.0),
        Kind::Button | Kind::Link => {
            let label = if cell.text.is_empty() {
                cell.icon.as_str()
            } else {
                cell.text.as_str()
            };
            let p = plugin.to_owned();
            let s = subject.to_owned();
            let id = cell.id.clone();
            let val = cell.value.clone();
            let enabled = cell.enabled;
            let press = move |w: &mut Window| {
                if enabled {
                    emit(w, &p, slot, &s, &id, val.clone());
                }
            };
            // A button that names one of the kit's icons draws it, its text
            // then what the tip says.
            let btn = match super::kit_icons::kit_icon(&cell.icon) {
                Some(icon) => icebreak_rune_kit::icons::icon_button(
                    look,
                    key.to_owned(),
                    icon,
                    label,
                    button_kind(cell.variant),
                    press,
                ),
                None => small_button(
                    look,
                    key.to_owned(),
                    label,
                    button_kind(cell.variant),
                    press,
                ),
            };
            if cell.tooltip.is_empty() {
                btn
            } else {
                btn.label(&cell.tooltip)
            }
        }
        Kind::Toggle => {
            let label = if cell.checked {
                format!("✓ {}", cell.text)
            } else {
                format!("○ {}", cell.text)
            };
            let p = plugin.to_owned();
            let s = subject.to_owned();
            let id = cell.id.clone();
            let next = !cell.checked;
            small_button(
                look,
                key.to_owned(),
                label,
                if cell.checked {
                    kit::Kind::Primary
                } else {
                    kit::Kind::Plain
                },
                move |w| emit(w, &p, slot, &s, &id, next.to_string()),
            )
        }
        Kind::Select | Kind::Segmented | Kind::Dropdown => {
            let mut group = row().gap(4.0).items_center();
            for (oi, opt) in cell.options.iter().enumerate() {
                let active = cell.value == *opt;
                let p = plugin.to_owned();
                let s = subject.to_owned();
                let id = cell.id.clone();
                let val = opt.clone();
                group = group.child(small_button(
                    look,
                    format!("{key}/o/{oi}"),
                    opt,
                    if active {
                        kit::Kind::Primary
                    } else {
                        kit::Kind::Plain
                    },
                    move |w| emit(w, &p, slot, &s, &id, val.clone()),
                ));
            }
            group
        }
        Kind::Input | Kind::Textarea | Kind::Number | Kind::Color => el()
            .px(8.0)
            .py(5.0)
            .radius(6.0)
            .fill(look.chat)
            .border(1.0, look.line)
            .child(
                text(if cell.value.is_empty() {
                    &cell.text
                } else {
                    &cell.value
                })
                .font(type_::SMALL)
                .color(if cell.value.is_empty() {
                    look.muted
                } else {
                    look.text
                }),
            ),
        Kind::Slider => {
            let current = cell.value.parse::<f32>().unwrap_or(cell.min);
            let step = if cell.step > 0.0 {
                cell.step
            } else {
                ((cell.max - cell.min) / 10.0).max(0.1)
            };
            let down = (current - step).max(cell.min);
            let up = (current + step).min(cell.max);
            let p1 = plugin.to_owned();
            let s1 = subject.to_owned();
            let id1 = cell.id.clone();
            let p2 = plugin.to_owned();
            let s2 = subject.to_owned();
            let id2 = cell.id.clone();
            row()
                .gap(6.0)
                .items_center()
                .child(small_button(
                    look,
                    format!("{key}/-"),
                    "−",
                    kit::Kind::Plain,
                    move |w| {
                        emit(w, &p1, slot, &s1, &id1, format!("{down:.2}"));
                    },
                ))
                .child(
                    text(format!("{current:.0}"))
                        .font(type_::SMALL)
                        .color(look.secondary),
                )
                .child(small_button(
                    look,
                    format!("{key}/+"),
                    "+",
                    kit::Kind::Plain,
                    move |w| {
                        emit(w, &p2, slot, &s2, &id2, format!("{up:.2}"));
                    },
                ))
        }
        Kind::Progress => {
            let value = cell.value.parse::<f32>().unwrap_or(cell.min);
            let span = (cell.max - cell.min).max(f32::EPSILON);
            let pct = ((value - cell.min) / span).clamp(0.0, 1.0);
            let mut bar = el()
                .w(if cell.fill { 200.0 } else { 120.0 })
                .h(if cell.small { 4.0 } else { 8.0 })
                .radius(4.0)
                .fill(look.chat);
            bar = bar.child(
                el().w(pct * if cell.fill { 200.0 } else { 120.0 })
                    .h(if cell.small { 4.0 } else { 8.0 })
                    .radius(4.0)
                    .fill(color),
            );
            bar
        }
        Kind::Item | Kind::Setting => {
            let mut info = col()
                .gap(2.0)
                .grow(1.0)
                .child(text(&cell.text).font(type_::ROW).color(look.text).wrap());
            if !cell.description.is_empty() {
                info = info.child(
                    text(&cell.description)
                        .font(type_::SMALL)
                        .color(look.muted)
                        .wrap(),
                );
            }
            let mut r = row().w_full().gap(8.0).items_center().child(info);
            for (ci, child) in cell.cells.iter().enumerate() {
                r = r.child(render_cell(
                    w,
                    plugin,
                    slot,
                    subject,
                    child,
                    &format!("{key}/c/{ci}"),
                    depth + 1,
                ));
            }
            if !cell.id.is_empty() && cell.kind == Kind::Item {
                let p = plugin.to_owned();
                let s = subject.to_owned();
                let id = cell.id.clone();
                let val = cell.value.clone();
                r = r.on_press(move |w: &mut Window| {
                    emit(w, &p, slot, &s, &id, val.clone());
                });
            }
            r
        }
        Kind::Empty => col()
            .w_full()
            .gap(4.0)
            .items_center()
            .child(text(&cell.text).font(type_::HEADING).color(look.secondary))
            .child(text(&cell.description).font(type_::SMALL).color(look.muted)),
        Kind::List => {
            let mut list = col().w_full().gap(4.0);
            for (i, item) in cell.items.iter().enumerate() {
                let bullet = if cell.ordered {
                    format!("{}. {item}", i + 1)
                } else {
                    format!("• {item}")
                };
                list = list.child(text(bullet).font(type_::ROW).color(look.text).wrap());
            }
            list
        }
        Kind::Table => {
            let mut table = col().w_full().gap(4.0);
            if !cell.header.is_empty() {
                let mut hdr = row().w_full().gap(8.0);
                for h in &cell.header {
                    hdr = hdr.child(text(h).font(type_::SMALL).color(look.muted).grow(1.0));
                }
                table = table.child(hdr);
            }
            for tr_row in &cell.table {
                let mut line = row().w_full().gap(8.0);
                for td in tr_row {
                    line = line.child(text(td).font(type_::ROW).color(look.text).grow(1.0).wrap());
                }
                table = table.child(line);
            }
            table
        }
        Kind::Tabs => {
            let active = w.plugins_ui.tabs.get(key).copied().unwrap_or(0);
            let mut bar = row().w_full().gap(4.0);
            for (ti, pane) in cell.tabs.iter().enumerate() {
                let tab_key = key.to_owned();
                bar = bar.child(small_button(
                    look,
                    format!("{key}/t/{ti}"),
                    &pane.label,
                    if ti == active {
                        kit::Kind::Primary
                    } else {
                        kit::Kind::Plain
                    },
                    move |w| {
                        w.plugins_ui.tabs.insert(tab_key.clone(), ti);
                    },
                ));
            }
            let mut wrap = col().w_full().gap(8.0).child(bar);
            if let Some(pane) = cell.tabs.get(active) {
                wrap = wrap.child(render_rows(w, plugin, slot, subject, &pane.rows, depth + 1));
            }
            wrap
        }
        Kind::Section => {
            let collapsed = w
                .plugins_ui
                .collapsed
                .get(key)
                .copied()
                .unwrap_or(cell.collapsed);
            let sec_key = key.to_owned();
            let marker = if collapsed { "▸" } else { "▾" };
            let mut wrap = col().w_full().gap(6.0).child(small_button(
                look,
                format!("{key}/toggle"),
                format!("{marker} {}", cell.text),
                kit::Kind::Plain,
                move |w| {
                    let next = !collapsed;
                    w.plugins_ui.collapsed.insert(sec_key.clone(), next);
                },
            ));
            if !collapsed {
                wrap = wrap.child(render_rows(w, plugin, slot, subject, &cell.rows, depth + 1));
            }
            wrap
        }
        Kind::Grid => {
            let cols = usize::from(cell.columns.max(1));
            let mut grid = col().w_full().gap(6.0);
            for (ri, chunk) in cell.cells.chunks(cols).enumerate() {
                let mut line = row().w_full().gap(6.0);
                for (ci, child) in chunk.iter().enumerate() {
                    line = line.child(el().grow(1.0).child(render_cell(
                        w,
                        plugin,
                        slot,
                        subject,
                        child,
                        &format!("{key}/g/{ri}/{ci}"),
                        depth + 1,
                    )));
                }
                grid = grid.child(line);
            }
            grid
        }
        Kind::Tile => {
            let mut tile = col()
                .padding(8.0)
                .gap(4.0)
                .items_center()
                .radius(8.0)
                .fill(look.raised)
                .border(1.0, look.line)
                .child(text(&cell.text).font(type_::SMALL).color(look.text).wrap());
            if !cell.id.is_empty() {
                let p = plugin.to_owned();
                let s = subject.to_owned();
                let id = cell.id.clone();
                let val = cell.value.clone();
                tile = tile.on_press(move |w: &mut Window| {
                    emit(w, &p, slot, &s, &id, val.clone());
                });
            }
            tile
        }
        Kind::SettingsForm => text(tr_settings_hint())
            .font(type_::SMALL)
            .color(look.muted),
    }
}

fn tr_settings_hint() -> &'static str {
    "Configure this plugin in Settings → Plugins."
}
