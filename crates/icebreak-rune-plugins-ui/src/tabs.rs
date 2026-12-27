//! A plugin's tab strip over (or under) the conversation (`ui.set_tabs`,
//! `Slot::Tabs`): a browser's tabs in Icebreak's own look. The plugin lists
//! the tabs; the window draws them, scrolls them sideways, lights the open
//! one, closes on the X or a middle click, reorders by Rune's payload drag,
//! numbers them for keybinds and tells the plugin what the person did
//! (`tab_select`, `tab_close`, `tab_reorder`, `tab_add`). A right click
//! opens the plugin's rows on the `tab` menu target.

use crate::look::surfaces::WindowPluginsLookSurfaces;
use icebreak_app_state::{Action, OverlayAction};
use icebreak_model::chat::ChatRoom;
use icebreak_plugins_ui::{
    Input, TabAct,
    prefs::{Numbers, StripPlace, Tab, TabStrip},
    ui::{self, PluginName},
};
#[cfg(feature = "plugins")]
use icebreak_text::i18n::tr;
use rune::{DragPayload, El, PayloadHover, PointerEvent, Tx, el, row, text};

use super::{kit_icons::kit_icon, look::Surface};
use icebreak_rune_kit::{
    look::type_,
    widgets::{count_pill, initials},
    window::Window,
};

/// The strip's height, as the original's 32 px strip with its tabs; the
/// bookmarks row under it is lower.
const HEIGHT: f32 = 32.0;
const TAB_HEIGHT: f32 = 26.0;
const BOOKMARKS_HEIGHT: f32 = 28.0;
const PILL_HEIGHT: f32 = 22.0;
/// The most a tab grows to at 100 percent: a long name is cut with an
/// ellipsis at this width.
const TAB_MAX: f32 = 200.0;
const GAP: f32 = 4.0;
const PAD: f32 = 8.0;
const ICON: f32 = 18.0;
const CLOSE: f32 = 20.0;
const DOT: f32 = 8.0;

/// What is being dragged: a tab's id and where it was.
#[derive(Clone)]
struct Dragged {
    id: String,
    from: usize,
}

/// The strip the window shows, with its plugin, when a plugin set one.
fn strip(w: &Window) -> Option<(&PluginName, &TabStrip)> {
    w.client
        .state()
        .plugin_slots
        .as_deref()?
        .tabs()
        .filter(|(_, strip)| !strip.is_empty())
}

/// The most one tab grows to: the strip's percent of [`TAB_MAX`].
fn tab_max(strip: &TabStrip) -> f32 {
    TAB_MAX * f32::from(strip.width_percent) / 100.0
}

/// The room a tab stands for, when the window lists it.
fn room<'a>(w: &'a Window, tab: &Tab) -> Option<&'a ChatRoom> {
    let room = tab.room.as_deref()?;
    w.client
        .state()
        .rooms
        .iter()
        .find(|held| held.id == room)
        .map(|room| &**room)
}

/// A tab's unread dot and mention count: the plugin's say, else the room's.
fn marks(w: &Window, tab: &Tab) -> (bool, u64) {
    let room = room(w, tab);
    let unread = tab
        .unread
        .unwrap_or_else(|| room.is_some_and(|room| room.unread > 0 && !room.muted));
    let mentions = tab
        .mentions
        .map_or_else(|| room.map_or(0, |room| room.mentions), u64::from);
    (unread, mentions)
}

/// A tab's face: its own kit icon or Discord picture when the plugin gave
/// one, else the room's (a DM's avatar, a voice channel's speaker, a
/// channel's hash).
fn face(w: &Window, tab: &Tab, ink: rune::Color) -> El {
    let look = &w.look;
    let glyph = |name: &str| match kit_icon(name) {
        Some(icon) => rune::icon(icon, ICON - 2.0).color(ink),
        None => el().size(ICON, ICON),
    };
    if let Some(icon) = tab.icon.as_deref() {
        if icon.starts_with("https://") {
            if let Some(picture) = w.icon(Some(icon), ICON, ICON / 2.0) {
                return picture;
            }
        } else if kit_icon(icon).is_some() {
            return glyph(icon);
        }
    }
    let Some(room) = room(w, tab) else {
        return glyph("hash");
    };
    if room.direct {
        return w
            .icon(room.avatar.as_deref(), ICON, ICON / 2.0)
            .unwrap_or_else(|| initials(look, &room.name, ICON));
    }
    glyph(if room.voice {
        "volume"
    } else if room.locked {
        "lock"
    } else {
        "hash"
    })
}

/// A mention count or the unread dot, as the tab shows.
fn mark(w: &Window, tab: &Tab, ink: rune::Color, dot: bool) -> Option<El> {
    let (unread, mentions) = marks(w, tab);
    if mentions > 0 {
        Some(count_pill(&w.look, mentions))
    } else if unread && dot {
        Some(el().size(DOT, DOT).radius(DOT / 2.0).fill(ink))
    } else {
        None
    }
}

fn number_badge(w: &Window, number: usize) -> El {
    let look = &w.look;
    el().size(18.0, 18.0)
        .radius(4.0)
        .fill(look.raised)
        .center()
        .child(
            text(number.to_string())
                .font(type_::SMALL)
                .color(look.secondary),
        )
}

/// Hands the plugin what the person did on its strip.
fn tell(w: &mut Window, act: TabAct) {
    let Some(plugin) = strip(w).map(|(plugin, _)| plugin.id.clone()) else {
        return;
    };
    send_input(w, Input::Tab { plugin, act });
}

/// Hands the plugin runtime what the person did; the tests read it back.
pub fn send_input(w: &mut Window, input: Input) {
    #[cfg(any(test, feature = "testing"))]
    w.plugins_ui.strip.told.push(input.clone());
    w.dispatch(Action::Overlay(OverlayAction::PluginInput(input)));
}

/// A tab or bookmark was chosen: the room opens at once, as the strip said,
/// so the switch is as quick as the sidebar's; the plugin hears of it too.
fn select(w: &mut Window, id: &str, bookmark: bool) {
    let opens = strip(w).and_then(|(_, strip)| {
        strip
            .opens_rooms
            .then(|| strip.tab(id).and_then(|tab| tab.room.clone()))
            .flatten()
    });
    if let Some(room) = opens
        && w.client.state().selected.as_deref() != Some(room.as_str())
    {
        w.dispatch(Action::Open(room));
    }
    tell(
        w,
        TabAct::Select {
            id: id.to_owned(),
            bookmark,
        },
    );
}

/// The slot a drag in progress would drop into: before the tab at the index.
fn drop_slot(w: &Window) -> Option<usize> {
    w.plugins_ui.strip.over_slot()
}

/// One tab: the number badge, the face, the words, the dot or mention
/// count, the close button; lit while open, washed under the pointer.
fn tab_view(w: &Window, plugin: &PluginName, strip: &TabStrip, index: usize, tab: &Tab) -> El {
    let look = &w.look;
    let (unread, mentions) = marks(w, tab);
    let ink = if tab.active || unread || mentions > 0 {
        look.text
    } else {
        look.secondary
    };
    let ink = tab.colour.map_or(ink, rune::Color::srgb);
    let numbered =
        |side: Numbers| (strip.numbers == side && index < 9).then(|| number_badge(w, index + 1));
    let mut inner = row()
        .gap(6.0)
        .items_center()
        .children(numbered(Numbers::Left));
    inner = inner.child(face(w, tab, ink));
    if tab.compact {
        inner = inner.children(mark(w, tab, ink, !tab.active));
    } else {
        inner = inner
            .child(
                text(tab.label.clone())
                    .font(type_::ROW)
                    .color(ink)
                    .truncate(),
            )
            .children(mark(w, tab, ink, !tab.active))
            .children(numbered(Numbers::Right));
        // The X on every tab, as the original's, so a tab doesn't change
        // width as the pointer passes.
        if strip.close_buttons && tab.closable {
            let id = tab.id.clone();
            let label = icebreak_text::i18n::fill(tr("Close tab · {}"), &[&plugin.name]);
            inner = inner.child(
                row()
                    .key(format!("plugin-tab/{}/close", tab.id))
                    .role("button")
                    .label(label.clone())
                    .help(label)
                    .size(CLOSE, CLOSE)
                    .center()
                    .radius(4.0)
                    .hover(look.hover)
                    .child(rune::icon(kit_icon("close").expect("kit has close"), 12.0).color(ink))
                    .on_press(move |w: &mut Window| tell(w, TabAct::Close { id: id.clone() })),
            );
        }
    }
    let radius = 6.0;
    let mut shell = row()
        .key(format!("plugin-tab/{}", tab.id))
        .role("button")
        .label(tab.label.clone())
        .help(tab.tooltip.clone().unwrap_or_else(|| tab.label.clone()))
        .focusable(true)
        .h(TAB_HEIGHT)
        .max_w(tab_max(strip))
        .shrink()
        .pl(PAD)
        .pr(if tab.compact { PAD } else { 4.0 })
        .items_center()
        .radius(radius)
        .hover(look.hover)
        .child(inner);
    if tab.active {
        shell = shell.fill(look.raised).border(1.0, look.accent);
    }
    let id = tab.id.clone();
    let closing = tab.id.clone();
    let menu = tab.id.clone();
    let dragged = Dragged {
        id: tab.id.clone(),
        from: index,
    };
    shell = shell
        .on_press(move |w: &mut Window| select(w, &id, false))
        .on_middle_press(move |w: &mut Window| {
            tell(
                w,
                TabAct::Close {
                    id: closing.clone(),
                },
            );
        })
        .on_secondary_press(move |w: &mut Window, at, _| {
            w.open_plugin_rows(Surface::Tab, &menu, (at.x, at.y));
        })
        .drag_payload(dragged)
        .accepts_payload(|_: &Window, payload: &DragPayload| payload.is::<Dragged>())
        .on_payload_hover(move |w: &mut Window, hover: &PayloadHover, _tx: &mut Tx| {
            let now = match hover.point() {
                Some(at) if hover.over() && hover.downcast_ref::<Dragged>().is_some() => {
                    Some((index, at.x >= at.w / 2.0))
                }
                _ => w.plugins_ui.strip.over.filter(|(over, _)| *over != index),
            };
            if w.plugins_ui.strip.over != now {
                w.plugins_ui.strip.over = now;
            }
        })
        .on_payload_drop(
            move |w: &mut Window, payload: &DragPayload, at: PointerEvent, _tx: &mut Tx| {
                w.plugins_ui.strip.over = None;
                let Some(dragged) = payload.downcast_ref::<Dragged>() else {
                    return;
                };
                let slot = index + usize::from(at.x >= at.w / 2.0);
                // Dropped past itself: the slot after the tab's own counts
                // the tab's leaving.
                let to = if slot > dragged.from { slot - 1 } else { slot };
                if to != dragged.from {
                    tell(
                        w,
                        TabAct::Reorder {
                            id: dragged.id.clone(),
                            to,
                        },
                    );
                }
            },
        );
    // The drop's mark: a bar in the accent where the tab would land.
    if drop_slot(w) == Some(index) {
        shell = shell.child(
            el().absolute(-3.0, 3.0)
                .size(2.0, TAB_HEIGHT - 6.0)
                .radius(1.0)
                .fill(look.accent),
        );
    }
    shell
}

/// One bookmark: a low pill with the face, the words and the unread dot.
fn bookmark_view(w: &Window, bookmark: &Tab) -> El {
    let look = &w.look;
    let ink = bookmark.colour.map_or(look.secondary, rune::Color::srgb);
    let mut inner = row().gap(5.0).items_center().child(face(w, bookmark, ink));
    if !bookmark.compact && !bookmark.label.is_empty() {
        inner = inner.child(
            text(bookmark.label.clone())
                .font(type_::SMALL)
                .color(ink)
                .truncate(),
        );
    }
    inner = inner.children(mark(w, bookmark, look.text, true));
    let id = bookmark.id.clone();
    let menu = bookmark.id.clone();
    row()
        .key(format!("plugin-bookmark/{}", bookmark.id))
        .role("button")
        .label(bookmark.label.clone())
        .help(
            bookmark
                .tooltip
                .clone()
                .unwrap_or_else(|| bookmark.label.clone()),
        )
        .focusable(true)
        .h(PILL_HEIGHT)
        .px(PAD)
        .items_center()
        .radius(PILL_HEIGHT / 2.0)
        .fill(look.raised)
        .hover(look.hover)
        .child(inner)
        .on_press(move |w: &mut Window| select(w, &id, true))
        .on_secondary_press(move |w: &mut Window, at, _| {
            w.open_plugin_rows(Surface::Tab, &menu, (at.x, at.y));
        })
}

pub trait WindowPluginsTabs {
    /// The strip at the top (or the bottom) of the conversation, or
    /// nothing: the tabs' row, scrolling sideways when they outgrow the
    /// window, with the plus button after them, and the bookmarks' row under
    /// it, on the chat's ground with the header's line between it and the
    /// conversation.
    fn plugin_strip(&self, bottom: bool) -> Option<El>;
    /// Asks for the pictures from Discord's CDN the strip names (a plugin's
    /// tab icon), which the picture store keeps while the strip shows them.
    fn load_strip_pictures(&mut self);
}

impl WindowPluginsTabs for Window {
    fn plugin_strip(&self, bottom: bool) -> Option<El> {
        let (plugin, strip) = strip(self)?;
        if (strip.place == StripPlace::Bottom) != bottom {
            return None;
        }
        let look = &self.look;
        let mut tabs = row().h(HEIGHT).px(PAD).gap(GAP).items_center();
        for (index, tab) in strip.tabs.iter().enumerate() {
            tabs = tabs.child(tab_view(self, plugin, strip, index, tab));
        }
        if drop_slot(self) == Some(strip.tabs.len()) {
            tabs = tabs.child(
                el().w(2.0)
                    .h(TAB_HEIGHT - 6.0)
                    .radius(1.0)
                    .fill(look.accent),
            );
        }
        if strip.add_button {
            let label = icebreak_text::i18n::fill(tr("New tab · {}"), &[&plugin.name]);
            tabs = tabs.child(
                row()
                    .key("plugin-tabs/add")
                    .role("button")
                    .label(label.clone())
                    .help(label)
                    .size(CLOSE + 6.0, CLOSE + 6.0)
                    .center()
                    .radius(6.0)
                    .hover(look.hover)
                    .child(
                        rune::icon(kit_icon("plus").expect("kit has plus"), ICON - 2.0)
                            .color(look.secondary),
                    )
                    .on_press(|w: &mut Window| tell(w, TabAct::Add)),
            );
        }
        let mut body = rune::col()
            .key("plugin-tabs")
            .w_full()
            .fill(look.chat)
            .child(
                el().key("plugin-tabs/row")
                    .w_full()
                    .h(HEIGHT)
                    .scroll_x()
                    .child(tabs),
            );
        if !strip.bookmarks.is_empty() {
            let mut pills = row().h(BOOKMARKS_HEIGHT).px(PAD).gap(GAP).items_center();
            for bookmark in &strip.bookmarks {
                pills = pills.child(bookmark_view(self, bookmark));
            }
            body = body.child(
                el().key("plugin-tabs/bookmarks")
                    .w_full()
                    .h(BOOKMARKS_HEIGHT)
                    .scroll_x()
                    .child(pills),
            );
        }
        let line = el().w_full().h(1.0).fill(look.line);
        Some(if bottom {
            rune::col().w_full().child(line).child(body)
        } else {
            rune::col().w_full().child(body).child(line)
        })
    }

    fn load_strip_pictures(&mut self) {
        let Some(key) = self
            .client
            .state()
            .plugin_slots
            .as_deref()
            .map(|slots| (slots as *const _ as usize, slots.pref_changes()))
        else {
            self.plugins_ui.strip.pictures_slots = None;
            return;
        };
        if self.plugins_ui.strip.pictures_slots == Some(key) {
            return;
        }
        self.plugins_ui.strip.pictures_slots = Some(key);
        let Some(slots) = self.client.state().plugin_slots.as_deref() else {
            return;
        };
        let wanted = slots
            .surface_pictures()
            .map(|(_, src)| src)
            .filter(|src| ui::source(src).is_some_and(|source| source.discord_cdn()));
        let urls = self.missing(wanted);
        self.load(urls);
    }
}
