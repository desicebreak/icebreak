//! The call as the window draws it: a voice channel's Join, the line over
//! the stage, the stage's tiles, and the controls under them.

use icebreak_app_state::Action;
use icebreak_model::chat::ChatRoom;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, el, row, text};

use super::{
    control, pressing,
    stage::{
        self, CALL_HINT, MEMBERS, MEMBERS_BAND, Size, VOICE_HINT, call_stage, focus_tile,
        full_shown, members_hidden, tiles, voice_here,
    },
    tile_view::tile,
};
use icebreak_rune_kit::{look::type_, widgets::line, window::Window};

/// A voice channel's view: its call's stage with the controls, or its Join
/// while this account is elsewhere.
pub fn view(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let body = if voice_here(w) {
        panel(w)
    } else {
        join_view(w, room)
    };
    col()
        .key("voice/stage")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(look.chat)
        .child(body)
}

/// The large tile over the whole window, while it's full screen: the stage
/// drawn alone, which its Exit full screen button leaves.
pub fn full_overlay(w: &Window) -> Option<El> {
    full_shown(w).then(|| {
        col()
            .key("voice/full")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(icebreak_rune_kit::look::rgb(0x000000))
            .child(stage_el(w))
    })
}

/// The call this account is in: the line over the stage, the stage (unless
/// it's full screen, when [`full_overlay`] draws it), and the controls.
pub fn panel(w: &Window) -> El {
    let look = &w.look;
    let compact = w.compact();
    let description = stage::description(w);
    let hint = [tr(CALL_HINT), tr(VOICE_HINT)].contains(&description.as_str());
    let mut words = row()
        .w_full()
        .gap(4.0)
        .justify_center()
        .items_center()
        .pt(12.0)
        .px(16.0);
    if !(hint && w.prefs.value::<bool>("hide_voice_hint").unwrap_or(false)) {
        let mut said = text(description).font(type_::ROW).color(look.muted).wrap();
        // On a phone it's wider than the window unless it may give way.
        if compact {
            said = said.shrink().min_w(0.0);
        }
        words = words.child(said);
        if hint {
            words = words.child(
                row()
                    .key("voice/hide-hint")
                    .role("button")
                    .label(tr("Don't show again"))
                    .focusable(true)
                    .size(w.tap(20.0), w.tap(20.0))
                    .center()
                    .radius(4.0)
                    .hover(look.hover)
                    .on_press(|w: &mut Window| w.prefs.set_value("hide_voice_hint", &true))
                    .child(rune::icon(&icons::X, 16.0).color(look.muted)),
            );
        }
    }
    let stage = if full_shown(w) {
        el().grow(1.0)
    } else {
        stage_el(w)
    };
    let mut middle = el().w_full().grow(1.0).min_h(0.0).child(stage);
    if has_strip(w) && members_hidden(w) {
        middle = middle.child(
            col()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .justify_end()
                .items_center()
                .pb(6.0)
                .child(members_toggle(w)),
        );
    }
    col()
        .key("voice/participants")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .children(compact.then(|| super::stage_compact::status(w)))
        .child(words)
        .child(middle)
        .child(line(look))
        .child(if compact {
            super::stage_compact::controls(w)
        } else {
            super::stage_controls::controls(w)
        })
}

/// A voice channel this account isn't in: what it is, and a way to join.
fn join_view(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let state = w.client.state();
    let mut panel = col()
        .key("voice/join")
        .items_center()
        .gap(14.0)
        .padding(32.0)
        .child(
            el().size(80.0, 80.0)
                .radius(40.0)
                .fill(look.raised)
                .center()
                .child(rune::icon(&icons::VOICE, 32.0).color(look.muted)),
        )
        .child(
            text(&room.name)
                .font(type_::HERO)
                .color(look.text)
                .truncate(),
        )
        .child(
            text(stage::description(w))
                .font(type_::ROW)
                .color(look.secondary)
                .wrap(),
        );
    if !(state.preview || room.call_encrypted()) {
        panel = panel.child(
            text(tr(
                "This channel is unencrypted. Icebreak only joins encrypted voice channels.",
            ))
            .font(type_::ROW)
            .color(look.accent)
            .wrap(),
        );
    }
    let label = if state.voice.active() {
        tr("Switch voice channel")
    } else {
        tr("Join voice")
    };
    let id = room.id.clone();
    let can_join = state.can_join_voice(&room.id);
    panel = panel.child(
        control(
            look,
            "stage/join",
            label,
            true,
            can_join
                .then(|| pressing(move |w| w.dispatch(Action::RequestJoinVoice(id.clone()))))
                .flatten(),
        )
        .h(w.tap(36.0))
        .px(16.0),
    );
    col().w_full().grow(1.0).min_h(0.0).center().child(panel)
}

/// The stage: the tiles where they go, scrolled when they're taller than
/// it, with the Hide/Show Members toggle when a tile is focused beside
/// others.
fn stage_el(w: &Window) -> El {
    let calls = &w.areas.calls;
    let size = calls.stage_seen.unwrap_or(Size::new(900.0, 420.0));
    let full = full_shown(w);
    let stage = call_stage(w);
    let slots = stage.slots();
    let focused = calls.focus.as_ref().and_then(|focus| stage.slot(focus));
    let (rects, content) = tiles(slots.len(), focused, size, full, !full && members_hidden(w));
    let look = &w.look;
    let measured = |el: El| {
        el.on_layout(|w: &mut Window, [_, _, width, height]: [f32; 4]| {
            let seen = Size::new(width, height);
            if w.areas.calls.stage_seen != Some(seen) {
                w.areas.calls.stage_seen = Some(seen);
            }
        })
    };
    // Every tile in a window of its own leaves the stage saying so, as
    // Discord's client does.
    if slots.is_empty() && !calls.popped.is_empty() && !stage.slots().is_empty() {
        return measured(
            col().key("voice/media").w_full().h_full().center().child(
                text(tr("All Participants Are Popped Out"))
                    .font(type_::TITLE)
                    .color(look.text),
            ),
        );
    }
    let mut layer = el().w(size.width).h(content);
    // A click beside the large tile shows the grid again.
    if focused.is_some() && !full {
        layer = layer.on_press(|w: &mut Window| focus_tile(w, None));
    }
    for (place, (slot, bounds)) in slots.iter().zip(&rects).enumerate() {
        if bounds.width <= 0.0 || (full && focused != Some(place)) {
            continue;
        }
        layer = layer.child(
            tile(w, place, *slot, *bounds, focused == Some(place), full)
                .absolute(bounds.x, bounds.y),
        );
    }
    if has_strip(w)
        && !members_hidden(w)
        && let Some(top) = rects
            .iter()
            .enumerate()
            .find(|&(place, _)| focused != Some(place))
            .map(|(_, bounds)| bounds.y)
    {
        // In the band between the large tile and the strip.
        let y = (top - (MEMBERS_BAND + w.tap(MEMBERS.1)) / 2.0).max(0.0);
        layer =
            layer.child(members_toggle(w).absolute(((size.width - MEMBERS.0) / 2.0).max(0.0), y));
    }
    let area = measured(col().key("voice/media").w_full().grow(1.0).min_h(0.0));
    if content <= size.height + 0.5 {
        area.child(layer)
    } else {
        area.scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(layer)
    }
}

/// Whether the Hide/Show Members pill shows: a tile is large beside
/// others, not full screen.
fn has_strip(w: &Window) -> bool {
    let stage = call_stage(w);
    let count = stage.slots().len();
    w.areas
        .calls
        .focus
        .as_ref()
        .is_some_and(|focus| stage.slot(focus).is_some())
        && !full_shown(w)
        && count > 1
}

/// The pill toggling the bottom participant strip under a large tile.
fn members_toggle(w: &Window) -> El {
    let look = &w.look;
    let label = if members_hidden(w) {
        tr("Show Members")
    } else {
        tr("Hide Members")
    };
    row()
        .key("voice/members-toggle")
        .role("button")
        .label(label)
        .focusable(true)
        .size(MEMBERS.0, w.tap(MEMBERS.1))
        .center()
        .radius(MEMBERS.1 / 2.0)
        .fill(look.hover)
        .hover(look.active)
        .on_press(|w: &mut Window| {
            if let Some(room) = w.client.state().voice.room.clone()
                && !w.areas.calls.members_hidden.remove(&room)
            {
                w.areas.calls.members_hidden.insert(room);
            }
        })
        .child(text(label).font(type_::SMALL).color(look.text))
}
