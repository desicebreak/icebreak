//! The call's connection in detail: a click on the dock's signal or status
//! opens Connection (a graph of the last five minutes of pings, the
//! average and last ping, the voice server's name and packet loss),
//! Privacy (the voice privacy code, while the call is end-to-end encrypted
//! with someone else in it) and Stream (how this account's screen goes out,
//! while it's live), over a line saying so while the call is end-to-end
//! encrypted. What they show is copied out of the call only while they
//! show, again each second. A stream's own button on the stage opens Stream
//! at once.
use icebreak_model::capability::Capability;

use std::time::{Duration, Instant};

use icebreak_app_state::Action;
use icebreak_model::{
    call_details as words,
    chat::{ChatRoom, VoiceRegion},
    voice::{LinkStats, Phase},
};
use icebreak_text::i18n::{self, later, tr};
use rune::{El, ScrollSpec, Tx, WakeKey, col, row, text};

use super::{
    dock::signal,
    ping_graph,
    popups::{Popup, open_above},
    tile_view::glass_icon,
};
pub use icebreak_rune_kit::ui::call::Tab;
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    window::Window,
};

/// What of the window's height the Stream tab's rows can't have: the dock
/// below the card, and the card's tabs, button and security line.
const AROUND_ROWS: f32 = 336.0;
/// How long "Copied" shows after the code is copied.
const COPIED_FOR: Duration = Duration::from_secs(2);

const SECOND: WakeKey = WakeKey::new(0x6c69_6e6b_7365);

const PRIVACY_NOTE: &str = later(
    "A new code is generated when people join or leave this call. Compare it with the others in the call: everyone sees the same numbers.",
);
const PRIVATE_NOTE: &str = later(
    "Only you and the others in this call can hear you. Nobody else, not even Discord, can listen in.",
);

/// What the pings and the loss mean for the call, once either is bad enough
/// to hear.
fn connection_note(ping: Option<u32>, loss: Option<f32>) -> Option<String> {
    let robotic = if loss.is_some_and(|loss| loss > 10.0) {
        tr(" You may sound robotic if your packet loss rate is over 10%.")
    } else {
        ""
    };
    if ping.is_some_and(|ping| ping >= 250) {
        return Some(i18n::fill(
            tr(
                "You may notice delayed audio at 250 ms or higher. If the problem persists, disconnect and try again.{}",
            ),
            &[&robotic],
        ));
    }
    (!robotic.is_empty()).then(|| robotic.trim().to_owned())
}

/// The call measures its connection: it has a link to read.
pub fn measured(w: &Window) -> bool {
    let voice = &w.client.state().voice;
    voice.active() && voice.link.is_some() && super::ready(voice)
}

/// The button over a stream that opens the Stream tab beside itself: on this
/// account's own while it's live, and on the first one watched, the two the
/// call measures.
pub(super) fn stream_button(w: &Window, own: bool) -> El {
    let key = if own {
        "stage/own-stats"
    } else {
        "stage/stats"
    };
    w.tapped(glass_icon(
        &w.look,
        key.into(),
        &icons::CHART_BAR,
        tr("Stream stats"),
    ))
    .on_press(move |w: &mut Window| {
        open_above(w, Popup::Link, key);
        w.areas.calls.details.tab = Tab::Stream;
    })
}

const REFRESH_EVERY: Duration = Duration::from_secs(1);

thread_local! {
    static LAST_READ: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// The details read again from the call, while they show.
pub fn read_link(w: &mut Window) {
    let shown = w.areas.calls.popup == Some(Popup::Link);
    w.areas.calls.details.stats = shown
        .then(|| w.client.state().voice.link.as_ref().map(|link| link.read()))
        .flatten();
    LAST_READ.with(|last| last.set(shown.then(Instant::now)));
}

/// Each frame: the details read again each second while they show, and
/// "Copied" going.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let mut changed = false;
    if w.areas.calls.popup == Some(Popup::Link) {
        if measured(w) {
            let now = Instant::now();
            let last = LAST_READ.with(|cell| cell.get());
            let due = w.areas.calls.details.stats.is_none()
                || last.is_none_or(|at| now.saturating_duration_since(at) >= REFRESH_EVERY);
            if due {
                let next = w.client.state().voice.link.as_ref().map(|link| link.read());
                if next != w.areas.calls.details.stats {
                    w.areas.calls.details.stats = next;
                    changed = true;
                }
                LAST_READ.with(|cell| cell.set(Some(now)));
                tx.wake_after_key(SECOND, REFRESH_EVERY);
            } else if let Some(at) = last {
                let remaining = REFRESH_EVERY.saturating_sub(now.saturating_duration_since(at));
                tx.wake_after_key(SECOND, remaining);
            }
        } else {
            super::popups::close(w);
            LAST_READ.with(|cell| cell.set(None));
            changed = true;
        }
    } else if LAST_READ.with(|cell| cell.get().is_some()) {
        LAST_READ.with(|cell| cell.set(None));
    }
    let details = &mut w.areas.calls.details;
    if let Some(at) = details.copied {
        let elapsed = at.elapsed();
        if elapsed >= COPIED_FOR {
            details.copied = None;
            changed = true;
        } else {
            tx.wake_after_key(SECOND, COPIED_FOR.saturating_sub(elapsed));
        }
    }
    changed
}

/// The privacy code's groups, only while others are in the call to
/// compare it with, as Discord's client shows it.
fn privacy_code(w: &Window) -> Option<Vec<String>> {
    let others = w.client.state().voice.participants.len() > 1;
    let code = w
        .areas
        .calls
        .details
        .stats
        .as_ref()?
        .privacy_code
        .as_deref()?;
    (others && !code.is_empty()).then(|| words::groups(code))
}

fn copy_button(
    look: &Look,
    key: &str,
    label: &str,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(28.0)
        .px(12.0)
        .center()
        .radius(6.0)
        .fill(look.hover)
        .hover(look.active)
        .on_press(press)
        .child(text(label).font(type_::SMALL).color(look.text))
}

/// The card, as wide as [`WIDTH`].
pub fn card(w: &Window) -> El {
    let look = &w.look;
    let details = &w.areas.calls.details;
    let empty = LinkStats::default();
    let stats = details.stats.as_ref().unwrap_or(&empty);
    let code = privacy_code(w);
    let streaming = stats.stream.is_some() || stats.watching.is_some();
    // Connection shows while the one picked isn't there.
    let shown = match details.tab {
        Tab::Privacy if code.is_some() => Tab::Privacy,
        Tab::Stream if streaming => Tab::Stream,
        _ => Tab::Connection,
    };
    let mut card = col().w_full().padding(16.0).gap(10.0);
    if code.is_some() || streaming {
        let tab = |key: &str, label: &str, tab: Tab| {
            row()
                .key(key)
                .role("button")
                .label(label)
                .focusable(true)
                .h(w.tap(26.0))
                .items_center()
                .on_press(move |w: &mut Window| w.areas.calls.details.tab = tab)
                .child(text(label).font(type_::NAME).color(if shown == tab {
                    look.text
                } else {
                    look.muted
                }))
        };
        let mut tabs = row().gap(16.0).child(tab(
            "call/link-connection",
            tr("Connection"),
            Tab::Connection,
        ));
        if code.is_some() {
            tabs = tabs.child(tab("call/link-privacy", tr("Privacy"), Tab::Privacy));
        }
        if streaming {
            tabs = tabs.child(tab("call/link-stream", tr("Stream"), Tab::Stream));
        }
        card = card.child(tabs);
    }
    card = card.child(match (shown, code) {
        (Tab::Privacy, Some(code)) => privacy_page(w, code),
        (Tab::Stream, _) => stream_page(w, stats),
        _ => connection_page(w, stats),
    });
    // Every call is encrypted on its way; only this one's end to end is news.
    let live = icebreak_rune_kit::look::rgb(0x43b581);
    card.children(w.client.state().voice.end_to_end.then(|| {
        row()
            .w_full()
            .padding(8.0)
            .radius(6.0)
            .fill(live.alpha(0.12))
            .child(
                text(tr("End-to-end encrypted"))
                    .font(type_::NAME)
                    .color(live),
            )
    }))
}

fn connection_page(w: &Window, stats: &LinkStats) -> El {
    let look = &w.look;
    let average = words::average(&stats.pings);
    let (_, ink) = signal(look, w.client.state().voice.link_quality);
    let mut page = col()
        .w_full()
        .gap(8.0)
        .child(ping_graph::view(look, &stats.pings, ink));
    if let Some(host) = w.client.state().voice.server_host.as_deref() {
        page = page.child(detail_row(look, tr("Voice server:"), host.to_owned()));
    }
    page = page.child(detail_row(
        look,
        tr("Average ping:"),
        average.map_or_else(|| tr("Unknown").to_owned(), words::milliseconds),
    ));
    if let Some(ping) = words::last_ping(stats) {
        page = page.child(detail_row(look, tr("Last ping:"), ping));
    }
    let loss = words::loss(stats);
    if let Some(loss) = loss {
        page = page.child(detail_row(look, tr("Outbound packet loss rate:"), loss));
    }
    page.children(connection_note(average, stats.loss).map(|words| note(look, words, look.muted)))
}

/// The Stream tab: how the screen this account shares goes out, how the
/// stream it watches comes in, each under its name when there are both, and
/// a button that copies it all for a bug report.
fn stream_page(w: &Window, stats: &LinkStats) -> El {
    let look = &w.look;
    let both = stats.stream.is_some() && stats.watching.is_some();
    let sections = [
        (
            tr("Sharing"),
            stats
                .stream
                .as_ref()
                .map(|stream| words::sharing_rows(stream, tr)),
        ),
        (
            tr("Watching"),
            stats
                .watching
                .as_ref()
                .map(|watching| words::watching_rows(watching, tr)),
        ),
    ];
    // In a short window the rows scroll, the tabs and the copy button
    // staying.
    let tallest = (w.mobile.layout().height - AROUND_ROWS).max(160.0);
    let mut list = col()
        .key("call/link-rows")
        .w_full()
        .max_h(tallest)
        .gap(8.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    for (title, rows) in sections {
        let Some(rows) = rows else { continue };
        if both {
            list = list.child(text(title).font(type_::NAME).color(look.text));
        }
        for (label, value) in rows {
            list = list.child(detail_row(look, label, value));
        }
    }
    // Only once memory has been short: until then it says nothing new.
    let memory = icebreak_memory::status();
    if memory.times > 0 {
        for (label, value) in icebreak_memory::rows(&memory, tr) {
            list = list.child(detail_row(look, label, value));
        }
    }
    let copied = w.areas.calls.details.copied.is_some();
    let page = col().w_full().gap(8.0).child(list);
    page.child(w.tapped(copy_button(
        look,
        "call/link-diagnostics",
        if copied {
            tr("Copied")
        } else {
            tr("Copy diagnostics")
        },
        |w, tx| {
            // Read from the call as it is now, not the copy the tab shows.
            let Some(stats) = w.client.state().voice.link.as_ref().map(|link| link.read()) else {
                return;
            };
            let region = region_room(w).map(|room| region_name(w, room));
            tx.copy(words::diagnostics(
                &w.updates.build.summary,
                &stats,
                region.as_deref(),
                &icebreak_memory::rows(&icebreak_memory::status(), words::english),
            ));
            w.areas.calls.details.copied = Some(Instant::now());
        },
    )))
}

fn privacy_page(w: &Window, code: Vec<String>) -> El {
    let look = &w.look;
    let mut rows = col()
        .w_full()
        .padding(10.0)
        .gap(6.0)
        .radius(6.0)
        .fill(look.field);
    for groups in code.chunks(3) {
        let mut line = row().w_full().justify_around();
        for group in groups {
            line = line.child(text(group).font(type_::TITLE).color(look.text));
        }
        rows = rows.child(line);
    }
    let copied = w.areas.calls.details.copied.is_some();
    let joined = code.join(" ");
    col()
        .w_full()
        .gap(10.0)
        .child(
            text(tr("Voice Privacy Code"))
                .font(type_::NAME)
                .color(look.text),
        )
        .child(note(look, tr(PRIVACY_NOTE).to_owned(), look.secondary))
        .child(rows)
        .child(w.tapped(copy_button(
            look,
            "call/link-copy",
            if copied { tr("Copied") } else { tr("Copy") },
            move |w, tx| {
                tx.copy(&joined);
                w.areas.calls.details.copied = Some(Instant::now());
            },
        )))
        .child(icebreak_rune_kit::widgets::line(look))
        .child(note(look, tr(PRIVATE_NOTE).to_owned(), look.secondary))
}

/// A label, and its value in bold at the card's other side.
fn detail_row(look: &Look, label: &str, value: String) -> El {
    row()
        .w_full()
        .gap(12.0)
        .child(text(label).font(type_::ROW).color(look.secondary))
        // A GPU's name is wider than the card.
        .child(
            text(value)
                .font(type_::NAME)
                .color(look.text)
                .align(rune::Align::End)
                .grow(1.0)
                .min_w(0.0)
                .wrap(),
        )
}

fn note(look: &Look, words: String, ink: rune::Color) -> El {
    let _ = look;
    text(words).font(type_::SMALL).color(ink).w_full().wrap()
}

/// The Discord DM or group DM whose call this account is in: its region is
/// the call's, and anyone in it can change it.
pub fn region_room(w: &Window) -> Option<&ChatRoom> {
    let state = w.client.state();
    let id = state.voice.room.as_ref()?;
    state.discord().online.then_some(())?;
    state.rooms.iter().map(std::sync::Arc::as_ref).find(|room| {
        &room.id == id && room.direct && room.capabilities.contains(Capability::DmCalls)
    })
}

fn call_regions(w: &Window) -> &[VoiceRegion] {
    w.client
        .state()
        .call_regions
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map_or(&[][..], Vec::as_slice)
}

/// The call's region by its name, else its id, else Automatic until
/// someone in the call picks one.
fn region_name(w: &Window, room: &ChatRoom) -> String {
    let Some(region) = room.call_region.as_deref() else {
        return tr("Automatic").to_owned();
    };
    call_regions(w)
        .iter()
        .find(|known| known.id == region)
        .map_or_else(|| region.to_owned(), |known| known.name.clone())
}

/// The call's region, and a list of Discord's regions that changes it for
/// everyone in the call; its regions load as it first opens.
pub fn region_picker(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let state = w.client.state();
    let open = w.areas.calls.region_picker.as_ref() == Some(&room.id);
    let regions = call_regions(w);
    let id = room.id.clone();
    let enabled = state.voice.phase == Phase::Connected;
    let mut picker = row()
        .key("call/region")
        .role("button")
        .label(region_name(w, room))
        .focusable(enabled)
        .w_full()
        .h(w.tap(32.0))
        .px(10.0)
        .items_center()
        .radius(6.0)
        .fill(look.hover)
        .child(
            text(region_name(w, room))
                .font(type_::ROW)
                .color(look.text)
                .truncate(),
        );
    if enabled {
        picker = picker.on_press(move |w: &mut Window| {
            if w.areas.calls.region_picker.as_ref() == Some(&id) {
                w.areas.calls.region_picker = None;
            } else {
                w.areas.calls.region_picker = Some(id.clone());
                w.dispatch(Action::LoadCallRegions);
            }
        });
    }
    let mut section = col().w_full().padding(8.0).gap(4.0).child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(text(tr("Region:")).font(type_::ROW).color(look.secondary))
            .child(picker),
    );
    if open && regions.is_empty() {
        let status = match &state.call_regions {
            None => tr("Loading…"),
            Some(Ok(_)) => tr("No regions available"),
            Some(Err(_)) => tr("Couldn’t load regions"),
        };
        section = section.child(text(status).font(type_::SMALL).color(look.secondary));
    } else if open {
        for known in regions {
            let (room_id, region) = (room.id.clone(), known.id.clone());
            section = section.child(
                row()
                    .key(format!("call/region/{}", known.id))
                    .role("button")
                    .label(&known.name)
                    .focusable(true)
                    .w_full()
                    .h(w.tap(28.0))
                    .px(10.0)
                    .items_center()
                    .radius(6.0)
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| {
                        w.areas.calls.region_picker = None;
                        w.dispatch(Action::SetCallRegion {
                            room: room_id.clone(),
                            region: region.clone(),
                        });
                    })
                    .child(text(&known.name).font(type_::SMALL).color(look.text)),
            );
        }
    }
    section
}
