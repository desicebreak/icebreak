//! Expression picker modal with Emoji (Unicode + server custom emoji), GIFs,
//! and Stickers tabs. Each tab keeps its search field and asks the core only
//! for the pictures currently needed while open.

mod emoji;
mod emoji_cache;
mod gifs;
mod grid;
mod sticker_cache;
mod stickers;
mod tools;

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, GifPicture, PickerAction};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, TextEdit, col, el, row, text};

pub use icebreak_rune_kit::ui::picker::PickerTab;
pub use icebreak_rune_kit::ui::picker::PickerTarget;
use icebreak_rune_kit::widgets::Kind;
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

pub(crate) const MODAL_W: f32 = 498.0;
pub(crate) const MODAL_H: f32 = 486.0;
const MAX_KEPT_EMOJI: usize = 120;
const MAX_SHOWN_GIFS: usize = 48;
const MAX_SHOWN_STICKERS: usize = 60;

pub trait WindowPicker {
    /// Open the expression picker on `tab`, requesting the tab's data from core.
    fn open_picker(&mut self, tab: PickerTab);
    /// Switch the open picker to `tab`.
    fn switch_picker_tab(&mut self, tab: PickerTab);
    /// Close the expression picker and let go of fetched picker pictures.
    fn close_picker(&mut self);
    /// A custom emoji's tile came on screen, which asks for its picture, or
    /// left it. Past `MAX_KEPT_EMOJI`, the pictures out of sight go.
    fn emoji_seen(&mut self, picture: &str, shown: bool);
    /// Insert `text` (a Unicode emoji or `:custom:` shortcode) into the composer.
    fn insert_emoji_text(&mut self, value: &str);
    /// Sync search inputs and ask the core for visible emoji, GIF, or sticker pictures.
    fn sync_picker(&mut self);
}

impl WindowPicker for Window {
    fn open_picker(&mut self, tab: PickerTab) {
        self.composer_tools.tools_open = false;
        self.composer_tools.apps_open = false;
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

    fn switch_picker_tab(&mut self, tab: PickerTab) {
        emoji_cache::clear();
        sticker_cache::clear();
        self.picker.near_emoji.clear();
        self.picker.hovered = None;
        self.picker.tones_open = false;
        self.picker.seen_sections.clear();
        self.picker.row_section = None;
        self.picker.tab = tab;
        match tab {
            PickerTab::Emoji => {
                if self.picker.target != PickerTarget::Status {
                    self.dispatch(Action::Picker(PickerAction::AskTopEmojis));
                }
                if self.client.state().gifs.open {
                    self.dispatch(Action::Picker(PickerAction::CloseGifs));
                }
                if self.client.state().stickers.open {
                    self.dispatch(Action::Picker(PickerAction::CloseStickers));
                }
            }
            PickerTab::Gifs => {
                if self.client.state().stickers.open {
                    self.dispatch(Action::Picker(PickerAction::CloseStickers));
                }
                if !self.client.state().gifs.open {
                    self.dispatch(Action::Picker(PickerAction::OpenGifs));
                    let q = self.client.state().gifs.query.clone();
                    self.picker.gif_query = TextEdit::new(q.clone());
                    self.picker.told_gif_query = q;
                }
            }
            PickerTab::Stickers => {
                if self.client.state().gifs.open {
                    self.dispatch(Action::Picker(PickerAction::CloseGifs));
                }
                if !self.client.state().stickers.open {
                    self.dispatch(Action::Picker(PickerAction::OpenStickers));
                    let q = self.client.state().stickers.query.clone();
                    self.picker.sticker_query = TextEdit::new(q.clone());
                    self.picker.told_sticker_query = q;
                }
            }
        }
        self.sync_picker();
    }

    fn close_picker(&mut self) {
        emoji_cache::clear();
        sticker_cache::clear();
        self.areas.servers.react_item = None;
        if !self.picker.open {
            return;
        }
        self.picker.open = false;
        self.picker.hovered = None;
        self.picker.tones_open = false;
        self.picker.emoji_query = TextEdit::new("");
        self.picker.target = PickerTarget::Composer;
        if self.client.state().gifs.open {
            self.dispatch(Action::Picker(PickerAction::CloseGifs));
        }
        if self.client.state().stickers.open {
            self.dispatch(Action::Picker(PickerAction::CloseStickers));
        }
        self.picker.near_emoji.clear();
        if self.picker.loaded_emoji > 0 {
            self.picker.loaded_emoji = 0;
            self.dispatch(Action::UnloadEmojiPictures);
        }
        self.picker.shown_gifs.clear();
        self.picker.shown_stickers.clear();
    }

    fn emoji_seen(&mut self, picture: &str, shown: bool) {
        let near = &mut self.picker.near_emoji;
        if !shown {
            if let Some(at) = near.iter().position(|url| url == picture) {
                near.swap_remove(at);
            }
            return;
        }
        if !near.iter().any(|url| url == picture) {
            near.push(picture.to_owned());
        }
        let urls = self.missing(std::iter::once(picture));
        self.picker.loaded_emoji += urls.len();
        self.load(urls);
        if self.picker.loaded_emoji > MAX_KEPT_EMOJI {
            let near = self.picker.near_emoji.clone();
            self.picker.loaded_emoji = near.len();
            self.dispatch(Action::KeepEmojiPictures(near));
        }
    }

    fn insert_emoji_text(&mut self, value: &str) {
        if let Some(item) = self.areas.servers.react_item.take()
            && !value.starts_with(':')
        {
            self.areas.messages.quick_cache = None;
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

    fn sync_picker(&mut self) {
        if !self.picker.open {
            return;
        }
        match self.picker.tab {
            // Its tiles ask for their own pictures as they show.
            PickerTab::Emoji => {}
            PickerTab::Gifs => {
                if self.picker.gif_query.text != self.picker.told_gif_query {
                    let next = self.picker.gif_query.text.clone();
                    self.picker.told_gif_query.clone_from(&next);
                    self.client
                        .dispatch(Action::Picker(PickerAction::SearchGifs(next)));
                }
                if !gifs::matches_shown(
                    self.client.state(),
                    MAX_SHOWN_GIFS,
                    &self.picker.shown_gifs,
                ) {
                    let shown = gifs::wanted_pictures(self.client.state(), MAX_SHOWN_GIFS);
                    self.picker.shown_gifs.clone_from(&shown);
                    self.client
                        .dispatch(Action::Picker(PickerAction::GifsShown {
                            shown,
                            near_end: false,
                        }));
                }
            }
            PickerTab::Stickers => {
                if self.picker.sticker_query.text != self.picker.told_sticker_query {
                    let next = self.picker.sticker_query.text.clone();
                    self.picker.told_sticker_query.clone_from(&next);
                    self.client
                        .dispatch(Action::Picker(PickerAction::SearchStickers(next)));
                }
                let nitro = self.client.app.discord_nitro();
                if !stickers::matches_shown(
                    self.client.state(),
                    nitro,
                    MAX_SHOWN_STICKERS,
                    &self.picker.shown_stickers,
                ) {
                    let shown =
                        stickers::wanted_pictures(self.client.state(), nitro, MAX_SHOWN_STICKERS);
                    self.picker.shown_stickers.clone_from(&shown);
                    self.client
                        .dispatch(Action::Picker(PickerAction::StickersShown(shown)));
                }
            }
        }
    }
}

fn panel_width(w: &Window) -> f32 {
    let max = if w.picker.target == PickerTarget::Composer {
        MODAL_W
    } else {
        408.
    };
    w.card_width(max)
        .min((w.mobile.layout().width - 16.).max(0.))
}

/// Modal dialog hosting the Emoji, GIFs, and Stickers tabs.
pub fn modal(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let tab = w.picker.tab;
    let composer = w.picker.target == PickerTarget::Composer;
    let mut tabs = row().gap(8.0).items_center().grow(1.0);
    if composer && (state.can_pick_gifs() || state.gifs.open) {
        tabs = tabs.child(tab_button(
            w,
            "picker/tab/gifs",
            tr("GIFs"),
            tab == PickerTab::Gifs,
            PickerTab::Gifs,
        ));
    }
    if composer && (state.can_pick_stickers() || state.stickers.open) {
        tabs = tabs.child(tab_button(
            w,
            "picker/tab/stickers",
            tr("Stickers"),
            tab == PickerTab::Stickers,
            PickerTab::Stickers,
        ));
    }

    tabs = tabs.child(tab_button(
        w,
        "picker/tab/emoji",
        tr("Emoji"),
        tab == PickerTab::Emoji,
        PickerTab::Emoji,
    ));
    let anchored = composer && !w.compact() && w.picker.composer_bounds.is_some();
    let mut header = row()
        .w_full()
        .h(if anchored { 59. } else { 56. })
        .pt(if anchored { 5. } else { 0. })
        .px(16.0)
        .gap(8.0)
        .items_center()
        .child(tabs);
    if !anchored {
        header = header.child(icons::icon_button(
            look,
            "picker/close",
            &icons::X,
            tr("Close"),
            Kind::Plain,
            |w| {
                w.close_picker();
            },
        ));
    }
    let body = match tab {
        PickerTab::Emoji => emoji::view(w),
        PickerTab::Gifs => gifs::view(w),
        PickerTab::Stickers => stickers::view(w),
    };

    let anchor = w
        .picker
        .composer_bounds
        .filter(|_| !w.compact() && w.picker.target == PickerTarget::Composer);
    let width = panel_width(w);
    let height = panel_height(w, if composer { MODAL_H } else { 432. });
    let card = col()
        .key("picker/modal")
        .modal(true, |w: &mut Window| w.close_picker())
        .w(width)
        .h(height)
        .border(1.0, look.line)
        .radius(8.0)
        .clip_rounded(8.0)
        .fill(look.raised)
        .child(header)
        .child(
            row()
                .w_full()
                .px(if anchored { 17. } else { 12. })
                .pb(if anchored { 14. } else { 12. })
                .child(body.0),
        )
        .child(if tab == PickerTab::Gifs {
            col()
                .key("picker/gif/scroll")
                .grow(1.)
                .min_h(0.)
                .w_full()
                .px(12.)
                .pt(11.)
                .fill(look.chat)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body.1)
        } else {
            body.1
        });

    over_composer(w, "picker/backdrop", card, anchor, width, height)
}

/// How tall a panel over the window may be, of the `tall` it wants.
pub(crate) fn panel_height(w: &Window, tall: f32) -> f32 {
    let room = w.mobile.layout().height - w.areas.titlebar.height.get() - 16.0;
    w.card_height(tall).min(room.max(0.0))
}

/// `card`, `width` by `height`, over the right end of the composer at
/// `anchor`; without one, centred on the dimmed window.
pub(crate) fn over_composer(
    w: &Window,
    backdrop: &str,
    card: El,
    anchor: Option<[f32; 4]>,
    width: f32,
    height: f32,
) -> El {
    let bar = w.areas.titlebar.height.get();
    let layout = w.mobile.layout();
    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(
            el().key(backdrop.to_owned())
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .fill(rgb(0x000000).alpha(if anchor.is_some() { 0.0 } else { 0.45 })),
        )
        .child(if let Some([x, y, w, _]) = anchor {
            let left = (x + w - 24.0 - width).clamp(8.0, (layout.width - width - 8.0).max(8.0));
            card.absolute(left, (y - bar - height - 8.0).max(8.0))
        } else {
            el().w_full().h_full().center().child(card)
        })
}

fn tab_button(w: &Window, key: &str, label: &str, active: bool, tab: PickerTab) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .h(32.)
        .px(11.)
        .center()
        .radius(8.)
        .fill(if active { look.active } else { look.raised })
        .hover(look.active)
        .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
            w.switch_picker_tab(tab);
            if !w.compact() && w.picker.target == PickerTarget::Composer {
                tx.focus_when_shown(
                    match tab {
                        PickerTab::Emoji => "picker/emoji/search",
                        PickerTab::Gifs => "picker/gif/search",
                        PickerTab::Stickers => "picker/sticker/search",
                    },
                    false,
                );
            }
        })
        .child(text(label).font(type_::MENU).color(look.text))
}

pub(crate) fn search(w: &Window, field: El) -> El {
    let look = &w.look;
    let field = if !w.compact() && w.picker.target == PickerTarget::Composer {
        field.autofocus()
    } else {
        field
    };
    row()
        .grow(1.)
        .min_w(0.)
        .key("picker/search-box")
        .h(40.)
        .focus_within_ring(2., -2., look.accent)
        .border(1., look.line)
        .fill(look.field)
        .radius(8.)
        .items_center()
        .gap(8.)
        .px(10.)
        .child(icons::draw(&icons::SEARCH, 18., look.secondary))
        .child(field.grow(1.).min_w(0.).h(38.))
}

pub(super) fn gif_pic(state: &icebreak_app_state::AppState, url: &str) -> Option<El> {
    match state.gifs.pictures.get(url).map(|p| &p.picture) {
        Some(GifPicture::Shown(picture)) => {
            let fit = if state.gifs.view == icebreak_app_state::GifView::Home {
                rune::SurfaceFit::Fill
            } else {
                rune::SurfaceFit::Fit
            };
            icebreak_rune_kit::pictures::image_kind(
                picture,
                fit,
                icebreak_rune_kit::pictures::Kind::Gif,
            )
        }
        _ => None,
    }
}

pub(super) fn placeholder_box(
    look: &icebreak_rune_kit::look::Look,
    label: &str,
    w: f32,
    h: f32,
) -> El {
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

pub trait WindowPicker2 {
    /// Opens the emoji tab to pick the emoji a message is reacted to with,
    /// or the custom status's.
    fn open_emoji_picker_for(&mut self, target: PickerTarget);
    /// An emoji was picked, by its key (the emoji itself, or a custom one's
    /// `name:id`): it goes to what the picker was opened for.
    fn pick_emoji(&mut self, key: &str, tx: &mut rune::Tx);
}

impl WindowPicker2 for Window {
    fn open_emoji_picker_for(&mut self, target: PickerTarget) {
        self.composer_tools.tools_open = false;
        self.composer_tools.apps_open = false;
        self.picker.target = target;
        self.picker.open = true;
        self.switch_picker_tab(PickerTab::Emoji);
    }

    fn pick_emoji(&mut self, key: &str, tx: &mut rune::Tx) {
        let keep_open = tx.mods().shift && self.picker.target != PickerTarget::Status;
        let target = if keep_open {
            self.picker.target.clone()
        } else {
            std::mem::take(&mut self.picker.target)
        };
        match target {
            PickerTarget::Composer => {
                self.insert_emoji_text(&self.client.app.composer_text(key));
                if !keep_open {
                    tx.focus_when_shown("composer", false);
                }
            }
            PickerTarget::React(item) => {
                self.areas.messages.quick_cache = None;
                self.dispatch(Action::React {
                    item,
                    key: key.to_owned(),
                });
            }
            PickerTarget::Status => self.picker.status_emoji = Some(key.to_owned()),
        }
        if !keep_open {
            self.close_picker();
        }
    }
}
