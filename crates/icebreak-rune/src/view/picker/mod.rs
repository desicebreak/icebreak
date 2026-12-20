//! Expression picker modal with Emoji (Unicode + server custom emoji), GIFs,
//! and Stickers tabs. Each tab keeps its search field and asks the core only
//! for the pictures currently needed while open.

mod emoji;
mod gifs;
mod stickers;

use icebreak_core::application::prelude::*;
use icebreak_core::{
    application::{Action, GifPicture},
    i18n::tr,
};
use rune::{El, ScrollSpec, TextEdit, col, el, row, text};

use super::kit::{Kind, line, small_button};
use crate::{
    look::{rgb, type_},
    window::Window,
};

const MODAL_W: f32 = 520.0;
const MODAL_H: f32 = 460.0;
const MAX_KEPT_EMOJI: usize = 120;
const MAX_SHOWN_GIFS: usize = 48;
const MAX_SHOWN_STICKERS: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PickerTab {
    #[default]
    Emoji,
    Gifs,
    Stickers,
}

/// What the picker gives an emoji to: the composer, a message to react to,
/// or the custom status.
#[allow(
    dead_code,
    reason = "the profile page opens it for the status emoji once it has one"
)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PickerTarget {
    #[default]
    Composer,
    React(String),
    Status,
}

/// Window-local state for the Expression Picker modal.
pub struct PickerUi {
    pub open: bool,
    pub target: PickerTarget,
    /// The emoji the picker gave the custom status.
    pub status_emoji: Option<String>,
    pub tab: PickerTab,
    pub emoji_query: TextEdit,
    pub gif_query: TextEdit,
    told_gif_query: String,
    pub sticker_query: TextEdit,
    told_sticker_query: String,
    kept_emoji: Vec<String>,
    shown_gifs: Vec<(String, u32, u32)>,
    shown_stickers: Vec<String>,
}

impl Default for PickerUi {
    fn default() -> Self {
        Self {
            open: false,
            target: PickerTarget::Composer,
            status_emoji: None,
            tab: PickerTab::Emoji,
            emoji_query: TextEdit::new(""),
            gif_query: TextEdit::new(""),
            told_gif_query: String::new(),
            sticker_query: TextEdit::new(""),
            told_sticker_query: String::new(),
            kept_emoji: Vec::new(),
            shown_gifs: Vec::new(),
            shown_stickers: Vec::new(),
        }
    }
}

impl Window {
    /// Open the expression picker on `tab`, requesting the tab's data from core.
    pub fn open_picker(&mut self, tab: PickerTab) {
        self.composer_tools.tools_open = false;
        if self.picker.open
            && self.picker.tab == tab
            && self.picker.target == PickerTarget::Composer
        {
            self.close_picker();
            return;
        }
        self.picker.target = PickerTarget::Composer;
        self.picker.open = true;
        self.switch_picker_tab(tab);
    }

    /// Switch the open picker to `tab`.
    pub fn switch_picker_tab(&mut self, tab: PickerTab) {
        self.picker.tab = tab;
        match tab {
            PickerTab::Emoji => {
                if self.client.state().gifs.open {
                    self.dispatch(Action::CloseGifs);
                }
                if self.client.state().stickers.open {
                    self.dispatch(Action::CloseStickers);
                }
            }
            PickerTab::Gifs => {
                if self.client.state().stickers.open {
                    self.dispatch(Action::CloseStickers);
                }
                if !self.client.state().gifs.open {
                    self.dispatch(Action::OpenGifs);
                    let q = self.client.state().gifs.query.clone();
                    self.picker.gif_query = TextEdit::new(q.clone());
                    self.picker.told_gif_query = q;
                }
            }
            PickerTab::Stickers => {
                if self.client.state().gifs.open {
                    self.dispatch(Action::CloseGifs);
                }
                if !self.client.state().stickers.open {
                    self.dispatch(Action::OpenStickers);
                    let q = self.client.state().stickers.query.clone();
                    self.picker.sticker_query = TextEdit::new(q.clone());
                    self.picker.told_sticker_query = q;
                }
            }
        }
        self.sync_picker();
    }

    /// Close the expression picker and let go of fetched picker pictures.
    pub fn close_picker(&mut self) {
        self.areas.servers.react_item = None;
        if !self.picker.open {
            return;
        }
        self.picker.open = false;
        self.picker.target = PickerTarget::Composer;
        if self.client.state().gifs.open {
            self.dispatch(Action::CloseGifs);
        }
        if self.client.state().stickers.open {
            self.dispatch(Action::CloseStickers);
        }
        if !self.picker.kept_emoji.is_empty() {
            self.picker.kept_emoji.clear();
            self.dispatch(Action::UnloadEmojiPictures);
        }
        self.picker.shown_gifs.clear();
        self.picker.shown_stickers.clear();
    }

    /// Insert `text` (a Unicode emoji or `:custom:` shortcode) into the composer.
    pub fn insert_emoji_text(&mut self, value: &str) {
        if let Some(item) = self.areas.servers.react_item.take()
            && !value.starts_with(':')
        {
            self.dispatch(Action::React {
                item,
                key: value.to_owned(),
            });
            self.close_picker();
            return;
        }
        let cursor = self.composer.focus.min(self.composer.text.len());
        let mut next = String::with_capacity(self.composer.text.len() + value.len() + 1);
        next.push_str(&self.composer.text[..cursor]);
        next.push_str(value);
        let caret = next.len();
        next.push_str(&self.composer.text[cursor..]);
        self.composer.replace_text(next);
        self.composer.anchor = caret;
        self.composer.focus = caret;
    }

    /// Sync search inputs and ask the core for visible emoji, GIF, or sticker pictures.
    pub(crate) fn sync_picker(&mut self) {
        if !self.picker.open {
            return;
        }
        match self.picker.tab {
            PickerTab::Emoji => {
                let query = self.picker.emoji_query.text.trim().to_ascii_lowercase();
                let sets = self.client.app.emoji_sets();
                let mut urls = Vec::new();
                for set in &sets {
                    for emoji in &set.emoji {
                        if !query.is_empty() && !emoji.text.to_ascii_lowercase().contains(&query) {
                            continue;
                        }
                        if !emoji.picture.is_empty() && !urls.contains(&emoji.picture) {
                            urls.push(emoji.picture.clone());
                            if urls.len() >= MAX_KEPT_EMOJI {
                                break;
                            }
                        }
                    }
                    if urls.len() >= MAX_KEPT_EMOJI {
                        break;
                    }
                }
                if urls != self.picker.kept_emoji {
                    self.picker.kept_emoji.clone_from(&urls);
                    self.client.dispatch(Action::KeepEmojiPictures(urls));
                }
            }
            PickerTab::Gifs => {
                if self.picker.gif_query.text != self.picker.told_gif_query {
                    let next = self.picker.gif_query.text.clone();
                    self.picker.told_gif_query.clone_from(&next);
                    self.client.dispatch(Action::SearchGifs(next));
                }
                let shown = gifs::wanted_pictures(self.client.state(), MAX_SHOWN_GIFS);
                if shown != self.picker.shown_gifs {
                    self.picker.shown_gifs.clone_from(&shown);
                    self.client.dispatch(Action::GifsShown {
                        shown,
                        near_end: false,
                    });
                }
            }
            PickerTab::Stickers => {
                if self.picker.sticker_query.text != self.picker.told_sticker_query {
                    let next = self.picker.sticker_query.text.clone();
                    self.picker.told_sticker_query.clone_from(&next);
                    self.client.dispatch(Action::SearchStickers(next));
                }
                let shown = stickers::wanted_pictures(
                    self.client.state(),
                    self.client.app.discord_nitro(),
                    MAX_SHOWN_STICKERS,
                );
                if shown != self.picker.shown_stickers {
                    self.picker.shown_stickers.clone_from(&shown);
                    self.client.dispatch(Action::StickersShown(shown));
                }
            }
        }
    }
}

/// Modal dialog hosting the Emoji, GIFs, and Stickers tabs.
pub fn modal(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let tab = w.picker.tab;
    let mut tabs = row().gap(6.0).items_center().grow(1.0).child(tab_button(
        w,
        "picker/tab/emoji",
        tr("Emoji"),
        tab == PickerTab::Emoji,
        PickerTab::Emoji,
    ));
    if state.can_pick_gifs() || state.gifs.open {
        tabs = tabs.child(tab_button(
            w,
            "picker/tab/gifs",
            tr("GIFs"),
            tab == PickerTab::Gifs,
            PickerTab::Gifs,
        ));
    }
    if state.can_pick_stickers() || state.stickers.open {
        tabs = tabs.child(tab_button(
            w,
            "picker/tab/stickers",
            tr("Stickers"),
            tab == PickerTab::Stickers,
            PickerTab::Stickers,
        ));
    }

    let header = row()
        .w_full()
        .h(44.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .child(tabs)
        .child(small_button(look, "picker/close", "×", Kind::Plain, |w| {
            w.close_picker();
        }));

    let body = match tab {
        PickerTab::Emoji => emoji::view(w),
        PickerTab::Gifs => gifs::view(w),
        PickerTab::Stickers => stickers::view(w),
    };

    let card = col()
        .key("picker/modal")
        .w(w.card_width(MODAL_W))
        .h(w.card_height(MODAL_H))
        .radius(12.0)
        .fill(look.sidebar)
        .child(header)
        .child(line(look))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(12.0)
                .gap(10.0)
                .child(body.0)
                .child(
                    col()
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(body.1),
                ),
        );

    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(
            el().key("picker/backdrop")
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .fill(rgb(0x000000).alpha(0.45))
                .on_press(|w: &mut Window| w.close_picker()),
        )
        .child(el().w_full().h_full().center().child(card))
}

fn tab_button(w: &Window, key: &str, label: &str, active: bool, tab: PickerTab) -> El {
    let look = &w.look;
    small_button(
        look,
        key,
        label,
        if active { Kind::Primary } else { Kind::Plain },
        move |w| w.switch_picker_tab(tab),
    )
}

pub(super) fn gif_pic(state: &icebreak_core::application::AppState, url: &str) -> Option<El> {
    match state.gifs.pictures.get(url).map(|p| &p.picture) {
        Some(GifPicture::Shown(picture)) => {
            crate::pictures::image_as(picture, crate::pictures::Kind::Gif)
        }
        _ => None,
    }
}

pub(super) fn placeholder_box(look: &crate::look::Look, label: &str, w: f32, h: f32) -> El {
    col()
        .w(w)
        .h(h)
        .center()
        .radius(6.0)
        .fill(look.raised)
        .px(6.0)
        .child(
            text(label.to_owned())
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        )
}

impl Window {
    /// Opens the emoji tab to pick the emoji a message is reacted to with,
    /// or the custom status's.
    pub fn open_emoji_picker_for(&mut self, target: PickerTarget) {
        self.composer_tools.tools_open = false;
        self.picker.target = target;
        self.picker.open = true;
        self.switch_picker_tab(PickerTab::Emoji);
    }

    /// An emoji was picked, by its key (the emoji itself, or a custom one's
    /// `name:id`): it goes to what the picker was opened for.
    pub fn pick_emoji(&mut self, key: &str, tx: &mut rune::Tx) {
        match std::mem::take(&mut self.picker.target) {
            PickerTarget::Composer => {
                self.insert_emoji_text(&icebreak_core::emoji::composer_text(key));
                tx.focus_when_shown("composer", false);
            }
            PickerTarget::React(item) => self.dispatch(Action::React {
                item,
                key: key.to_owned(),
            }),
            PickerTarget::Status => self.picker.status_emoji = Some(key.to_owned()),
        }
        self.close_picker();
    }
}
