//! A tile popped out of the stage into a window of its own, as Icebreak's
//! Pop Out Stream, Video and User do: a shared secondary window
//! (`Tx::open_shared_window`) that draws the same `Window` state as the main
//! one with its own view, so the picture follows the call's frames with no
//! copy. Its key says which tile it shows (`popout/own`, `popout/stream/{id}`,
//! `popout/person/{id}`); Stay On Top is the window's level, and Return to
//! Icebreak, or closing it, brings the tile back to the stage.

use icebreak_core::i18n::tr;
use rune::{Cx, El, SharedWindowSpec, Tx, col, el, row, text};

use super::{
    popout::{self, PICTURE},
    stage::Focus,
    tile_view::{glass_with, pill},
};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

/// The title line over the picture.
const TITLE: f32 = 32.0;

/// The key of the window showing `tile`.
pub fn key_of(tile: &Focus) -> String {
    match tile {
        Focus::OwnScreen => "popout/own".to_owned(),
        Focus::Stream(id) => format!("popout/stream/{id}"),
        Focus::Person(id) => format!("popout/person/{id}"),
    }
}

/// The tile a window's key says it shows.
pub fn tile_of(key: &str) -> Option<Focus> {
    let rest = key.strip_prefix("popout/")?;
    match rest.split_once('/') {
        None if rest == "own" => Some(Focus::OwnScreen),
        Some(("stream", id)) => Some(Focus::Stream(id.to_owned())),
        Some(("person", id)) => Some(Focus::Person(id.to_owned())),
        _ => None,
    }
}

/// Opens the window of `tile`, and remembers it to close with the call.
pub fn open(w: &mut Window, tx: &mut Tx, tile: &Focus) {
    let title = popout::source(w, tile, false)
        .map(|source| source.title)
        .unwrap_or_default();
    let spec = SharedWindowSpec::new(key_of(tile), title, (PICTURE.0, PICTURE.1 + TITLE), view)
        .min_size((160.0, 90.0 + TITLE))
        .on_close(Window::popout_closed);
    let handle = tx.open_shared_window(spec);
    w.areas.calls.windows.push((tile.clone(), handle));
}

/// The window's content: the title and the buttons over the picture.
fn view(w: &Window, cx: &mut Cx<Window>) -> El {
    let look = &w.look;
    let (width, height) = cx.window_size();
    let Some(tile) = cx.window_key().and_then(tile_of) else {
        return el();
    };
    let Some(source) = popout::source(w, &tile, false) else {
        return col()
            .key("voice/popout")
            .w_full()
            .h_full()
            .fill(look.raised)
            .center()
            .child(
                text(tr("Nothing to show."))
                    .font(type_::ROW)
                    .color(look.secondary),
            );
    };
    let mut bar = row()
        .w_full()
        .h(TITLE)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .child(
            text(&source.title)
                .font(type_::NAME)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        );
    if source.live {
        bar = bar.child(pill(tr("LIVE"), look.danger, look.on_danger));
    }
    if let Some(viewers) = &source.viewers {
        bar = bar.child(text(viewers).font(type_::SMALL).color(look.muted));
    }
    let on_top = w.areas.calls.on_top.contains(&tile);
    let pinned = tile.clone();
    bar = bar
        .child(glass_with(
            look,
            "voice/popout/top".to_owned(),
            if on_top {
                tr("Remove From Top")
            } else {
                tr("Stay On Top")
            },
            move |w: &mut Window, _: &mut Tx| w.popout_on_top(&pinned),
        ))
        .child(glass_with(
            look,
            "voice/popout/return".to_owned(),
            tr("Return to Icebreak"),
            |_: &mut Window, tx: &mut Tx| tx.close_window(),
        ));
    let picture_height = (height - TITLE).max(0.0);
    let mut picture = el()
        .size(width, picture_height)
        .fill(rgb(0x000000))
        .child(popout::picture(w, &source, width, picture_height));
    if let Some(user) = source.watch.clone() {
        picture = picture.child(
            col()
                .absolute(0.0, 0.0)
                .size(width, picture_height)
                .center()
                .child(
                    pill(tr("Watch Stream"), look.danger, look.on_danger)
                        .key("voice/popout/watch")
                        .role("button")
                        .label(tr("Watch Stream"))
                        .focusable(true)
                        .on_press(move |w: &mut Window| w.popout_watch(&user)),
                ),
        );
    } else if let Some((words, command)) = source.stop {
        picture = picture.child(row().absolute(0.0, 4.0).w(width - 8.0).justify_end().child(
            glass_with(
                look,
                "voice/popout/stop".to_owned(),
                words,
                move |w: &mut Window, _: &mut Tx| w.popout_command(command.clone()),
            ),
        ));
    }
    col()
        .key("voice/popout")
        .w_full()
        .h_full()
        .fill(look.raised)
        .child(bar)
        .child(picture)
}

pub(crate) trait WindowCallPopoutWindow {
    /// The window closed, by its button or the window's own: its tile goes
    /// back to the stage.
    fn popout_closed(&mut self, tx: &mut Tx);
    /// `tile` is back on the stage, its window gone or going.
    fn popout_returned(&mut self, tile: &Focus);
    /// Stay On Top: the window's level, flipped.
    fn popout_on_top(&mut self, tile: &Focus);
    fn popout_watch(&mut self, user: &str);
    fn popout_command(&mut self, command: icebreak_core::voice::Command);
    /// Closes the windows of the tiles once the call is over.
    fn sync_popouts(&mut self);
}

impl WindowCallPopoutWindow for Window {
    fn popout_closed(&mut self, tx: &mut Tx) {
        if let Some(tile) = tx.window_key().and_then(tile_of) {
            self.popout_returned(&tile);
        }
    }

    fn popout_returned(&mut self, tile: &Focus) {
        popout::bring_back(self, tile);
        let calls = &mut self.areas.calls;
        calls.on_top.retain(|kept| kept != tile);
        calls.windows.retain(|(shown, _)| shown != tile);
    }

    fn popout_on_top(&mut self, tile: &Focus) {
        let calls = &mut self.areas.calls;
        let on = if let Some(at) = calls.on_top.iter().position(|kept| kept == tile) {
            calls.on_top.remove(at);
            false
        } else {
            calls.on_top.push(tile.clone());
            true
        };
        if let Some((_, handle)) = calls.windows.iter().find(|(shown, _)| shown == tile) {
            handle.set_always_on_top(on);
        }
    }

    fn popout_watch(&mut self, user: &str) {
        self.dispatch(icebreak_core::application::Action::Voice(
            icebreak_core::voice::Command::Watch(user.to_owned()),
        ));
    }

    fn popout_command(&mut self, command: icebreak_core::voice::Command) {
        self.dispatch(icebreak_core::application::Action::Voice(command));
    }

    fn sync_popouts(&mut self) {
        if self.client.state().voice.active() || self.areas.calls.windows.is_empty() {
            return;
        }
        for (_, handle) in std::mem::take(&mut self.areas.calls.windows) {
            handle.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tiles_window_key_says_which_tile_it_shows() {
        for tile in [
            Focus::OwnScreen,
            Focus::Stream("discord:1".into()),
            Focus::Person("discord:2".into()),
        ] {
            assert_eq!(tile_of(&key_of(&tile)), Some(tile));
        }
        assert_eq!(tile_of("main"), None);
    }
}
