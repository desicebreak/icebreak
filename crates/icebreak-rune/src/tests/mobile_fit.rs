//! Every dialog and full-page panel on a phone (390×844): it keeps to the
//! window, its controls can be reached (by scrolling where it must) and it
//! closes by something on screen, as iOS has no Back button.

use std::sync::Arc;

use rune::Runtime;

use super::{mobile_nav::phone, press, settled};
use crate::window::Window;

mod cards;
mod more;
mod networks;
mod pages;
mod saves;
mod videos;

const WIDE: f32 = 390.0;
const HIGH: f32 = 844.0;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..8 {
        runtime.frame(1.0 / 60.0);
    }
    super::at_rest(runtime);
}

fn rect(runtime: &Runtime<Window>, key: &str) -> Option<[f32; 4]> {
    runtime
        .elements()
        .iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some(key))
        .map(|e| e.rect)
}

fn inside([x, y, w, h]: [f32; 4]) -> bool {
    x >= -0.5 && y >= -0.5 && x + w <= WIDE + 0.5 && y + h <= HIGH + 0.5
}

/// What shows past a side of the window: named elements and words.
fn past_the_sides(runtime: &Runtime<Window>) -> Vec<String> {
    let mut found: Vec<String> = runtime
        .elements()
        .iter()
        .filter(|e| !e.exiting && e.opacity > 0.01 && (e.key.is_some() || e.text.is_some()))
        .filter(|e| {
            let [x, _, w, h] = e.rect;
            w > 0.0 && h > 0.0 && (x < -0.5 || x + w > WIDE + 0.5)
        })
        .map(|e| {
            let name = e.key.as_deref().or(e.text.as_deref()).unwrap_or_default();
            let [x, _, w, _] = e.rect;
            format!("`{name}` spans {x:.0}..{:.0}", x + w)
        })
        .collect();
    // The first few say what is wrong.
    found.truncate(6);
    found
}

/// Scrolls until `key` is all in the window, as a thumb would.
fn reach(runtime: &mut Runtime<Window>, key: &str) -> Result<(), String> {
    if runtime.find(key).is_none() {
        return Err(format!("no element `{key}`"));
    }
    settled(runtime, key);
    let mut last = rect(runtime, key);
    for _ in 0..60 {
        let Some(at) = last else { break };
        if inside(at) {
            return if at[2] >= 12.0 && at[3] >= 12.0 {
                Ok(())
            } else {
                Err(format!("`{key}` is squeezed to {:.0}×{:.0}", at[2], at[3]))
            };
        }
        let down = at[1] + at[3] > HIGH;
        runtime.wheel(WIDE / 2.0, HIGH / 2.0, if down { -120.0 } else { 120.0 });
        for _ in 0..20 {
            runtime.frame(1.0 / 60.0);
        }
        let now = rect(runtime, key);
        if now == last {
            break;
        }
        last = now;
    }
    Err(format!(
        "`{key}` can't be brought into the window: {last:?}"
    ))
}

/// What closes a dialog.
#[derive(Clone, Copy)]
enum Close {
    /// A control on screen.
    Key(&'static str),
    /// A press on the dimmed window above or below the card.
    Outside,
}

/// A dialog to open on a phone and look at.
struct Case {
    name: &'static str,
    /// The card's or page's key.
    card: &'static str,
    open: fn(&mut Runtime<Window>),
    /// Controls that must be within reach.
    controls: &'static [&'static str],
    close: Close,
}

fn press_outside(runtime: &mut Runtime<Window>, card: [f32; 4]) -> Result<(), String> {
    let [x, y, w, h] = card;
    let at = if y >= 24.0 {
        y - 12.0
    } else if y + h <= HIGH - 24.0 {
        y + h + 12.0
    } else {
        return Err("the card leaves nothing outside it to press".into());
    };
    let x = x + w / 2.0;
    runtime.pointer_move(x, at);
    runtime.pointer_down(x, at);
    runtime.pointer_up(x, at);
    Ok(())
}

/// Opens `case` on a fresh phone and lists what is wrong with it.
fn look(case: &Case) -> Vec<String> {
    let mut runtime = phone();
    (case.open)(&mut runtime);
    settle(&mut runtime);
    let mut wrong = Vec::new();
    let Some(card) = rect(&runtime, case.card) else {
        return vec![format!("`{}` didn't open", case.card)];
    };
    if !inside(card) {
        wrong.push(format!("`{}` is at {card:?}", case.card));
    }
    wrong.extend(past_the_sides(&runtime));
    for key in case.controls {
        wrong.extend(reach(&mut runtime, key).err());
    }
    let closed = match case.close {
        Close::Key(key) => reach(&mut runtime, key).map(|()| press(&mut runtime, key)),
        Close::Outside => press_outside(&mut runtime, card),
    };
    match closed {
        Ok(()) => {
            settle(&mut runtime);
            if rect(&runtime, case.card).is_some() {
                wrong.push(format!("`{}` doesn't close", case.card));
            }
        }
        Err(why) => wrong.push(why),
    }
    wrong
}

/// Looks at every case and fails with all that is wrong, not only the first.
fn check(cases: &[Case]) {
    let report: Vec<String> = cases
        .iter()
        .flat_map(|case| {
            look(case)
                .into_iter()
                .map(|wrong| format!("{}: {wrong}", case.name))
        })
        .collect();
    assert!(report.is_empty(), "\n{}", report.join("\n"));
}

/// The preview's open room.
fn room(runtime: &Runtime<Window>) -> String {
    runtime
        .state
        .client
        .state()
        .selected
        .clone()
        .expect("a room is open")
}

/// The preview as a signed-in Discord account.
fn signed_in(runtime: &mut Runtime<Window>) {
    let state = &mut runtime.state.client.app.state;
    state.preview = false;
    state.primary_mut().signed_in = Some("1".into());
    state.discord_mut().user = Some("1".into());
    state.discord_mut().linked = true;
}

/// Opens the first channel, so the conversation shows.
fn conversation(runtime: &mut Runtime<Window>) {
    press(runtime, "row");
    // Until the page has slid in: a card opened over it leaves it sliding.
    super::settled(runtime, "conversation");
}

/// The preview's newest message, made this account's own.
fn own_message(runtime: &mut Runtime<Window>) -> String {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("the preview has messages"));
    message.own = true;
    message.item.clone()
}
