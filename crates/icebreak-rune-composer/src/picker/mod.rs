//! Expression picker modal with Emoji (Unicode + server custom emoji), GIFs,
//! and Stickers tabs. Each tab keeps its search field and asks the core only
//! for the pictures currently needed while open.

mod emoji;
mod emoji_cache;
mod gif_cache;
mod gifs;
mod grid;
mod masonry;
pub mod meter;
mod playing;
mod rows;
mod sticker_cache;
mod stickers;
mod tools;
mod width;

pub(crate) use width::MODAL_W;
use width::panel_width;

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, GifPicture, PickerAction};
use icebreak_model::chat::HOLDS_EXPRESSIONS;
use icebreak_rune_kit::{icons, motion};
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, TextEdit, col, el, row, text};

pub use icebreak_rune_kit::ui::picker::PickerTab;
pub use icebreak_rune_kit::ui::picker::PickerTarget;
use icebreak_rune_kit::widgets::Kind;
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

pub(crate) const MODAL_H: f32 = 486.0;
/// How many of the emoji and stickers it doesn't hold anyway the picker has
/// decoded before it lets go of those far from what it shows.
const MAX_KEPT: usize = if HOLDS_EXPRESSIONS { 2000 } else { 400 };

pub trait WindowPicker {
    /// Open the expression picker on `tab`, requesting the tab's data from core.
    fn open_picker(&mut self, tab: PickerTab);
    /// Switch the open picker to `tab`.
    fn switch_picker_tab(&mut self, tab: PickerTab);
    /// Close the expression picker and let go of fetched picker pictures.
    fn close_picker(&mut self);
    /// Insert `text` (a Unicode emoji or `:custom:` shortcode) into the composer.
    fn insert_emoji_text(&mut self, value: &str);
    /// Sync search inputs and ask the core for visible emoji, GIF, or sticker pictures.
    fn sync_picker(&mut self);
    /// Searches ahead for the GIFs of the card the pointer has rested on.
    fn sync_picker_ahead(&mut self, now: f64);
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
        self.forget_lists();
        self.picker.hovered = None;
        self.picker.tones_open = false;
        self.picker.seen_sections.clear();
        self.picker.row_section = None;
        self.picker.tab = tab;
        match tab {
            PickerTab::Emoji => {
                self.dispatch(Action::CacheEmojiPictures);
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
        self.forget_lists();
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
        if std::mem::take(&mut self.picker.loaded) > 0 {
            self.dispatch(Action::UnloadEmojiPictures);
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
        insert(&mut self.composer, value);
    }

    fn sync_picker(&mut self) {
        if !self.picker.open {
            return;
        }
        match self.picker.tab {
            PickerTab::Emoji => {
                let near = emoji::near(self);
                self.load_near(near);
            }
            PickerTab::Gifs => {
                if self.picker.gif_query.text != self.picker.told_gif_query {
                    let next = self.picker.gif_query.text.clone();
                    self.picker.told_gif_query.clone_from(&next);
                    self.client
                        .dispatch(Action::Picker(PickerAction::SearchGifs(next)));
                }
                if let Some((shown, near_end)) = gifs::near(self) {
                    self.client
                        .dispatch(Action::Picker(PickerAction::GifsShown { shown, near_end }));
                }
            }
            PickerTab::Stickers => {
                if self.picker.sticker_query.text != self.picker.told_sticker_query {
                    let next = self.picker.sticker_query.text.clone();
                    self.picker.told_sticker_query.clone_from(&next);
                    self.client
                        .dispatch(Action::Picker(PickerAction::SearchStickers(next)));
                }
                let near = stickers::near(self);
                self.load_near(near);
            }
        }
        playing::play(self);
    }

    fn sync_picker_ahead(&mut self, now: f64) {
        if let Some(query) = gifs::rested(self, now) {
            self.dispatch(Action::Picker(PickerAction::AheadGifs(query)));
        }
    }
}

trait PickerPictures {
    /// Asks for the emoji or stickers `near` what's shown, the ones on screen
    /// first, and lets go of the rest once there are many.
    fn load_near(&mut self, near: Option<Vec<String>>);
    /// The lists shown are another tab's, or none.
    fn forget_lists(&mut self);
}

impl PickerPictures for Window {
    fn load_near(&mut self, near: Option<Vec<String>>) {
        let Some(near) = near else {
            return;
        };
        // Those on their way are asked for again, to come before what the
        // last place asked for; one that can't be had isn't.
        let absent = &self.client.app.absent_pictures;
        let wanted = near.iter().filter(|url| !absent.contains(*url));
        let wanted: Vec<String> = wanted.cloned().collect();
        self.picker.loaded += self.missing(wanted.iter().map(String::as_str)).len();
        self.dispatch(Action::LoadPicturesFirst(wanted));
        if self.picker.loaded > MAX_KEPT {
            self.picker.loaded = near.len();
            self.dispatch(Action::KeepEmojiPictures(near));
        }
    }

    fn forget_lists(&mut self) {
        emoji_cache::clear();
        gif_cache::clear();
        sticker_cache::clear();
        self.picker.rows = 0..0;
        self.picker.asked = None;
        self.picker.resting = None;
    }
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
    let anchor = width::anchor(w);
    let anchored = anchor.is_some();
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
            // Each view, and each search, starts at its top.
            col()
                .key(gifs::list_key(w))
                .grow(1.)
                .min_h(0.)
                .w_full()
                .child(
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
                        .on_scroll_offset(|at| meter::scrolled(at.offset[1]))
                        .on_scroll_offset_state(|w: &mut Window, at, tx: &mut rune::Tx| {
                            playing::scrolled(w, at, tx);
                        })
                        .child(body.1),
                )
        } else {
            body.1
        })
        .children(width::edge(w));

    over_composer(w, "picker/backdrop", card, anchor, width, height)
}

/// How tall a panel over the window may be, of the `tall` it wants.
pub(crate) fn panel_height(w: &Window, tall: f32) -> f32 {
    let room = w.mobile.layout().height - w.areas.titlebar.height.get() - 16.0;
    w.card_height(tall).min(room.max(0.0))
}

/// `card`, `width` by `height`, over the right end of the composer at
/// `anchor`; without one, centred on the dimmed window, or on a phone at its
/// foot, as Discord's app has it.
pub(crate) fn over_composer(
    win: &Window,
    backdrop: &str,
    card: El,
    anchor: Option<[f32; 4]>,
    width: f32,
    height: f32,
) -> El {
    let bar = win.areas.titlebar.height.get();
    let layout = win.mobile.layout();
    motion::layer(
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
                let left = (x + w - width::INSET - width)
                    .clamp(8.0, (layout.width - width - 8.0).max(8.0));
                motion::popover(card, rune::Side::Top, rune::Align::End)
                    .absolute(left, (y - bar - height - 8.0).max(8.0))
            } else if win.compact() {
                let inset = layout.inset[2];
                col().w_full().h_full().justify_end().child(motion::sheet(
                    card.h(height + inset).pb(inset).border(0.0, win.look.line),
                ))
            } else {
                el().w_full().h_full().center().child(motion::dialog(card))
            }),
    )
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

/// The picture of a card on the GIFs' home, filling it.
pub(super) fn gif_pic(state: &icebreak_app_state::AppState, url: &str) -> Option<El> {
    use icebreak_rune_kit::pictures::{Kind, image_kind};
    match &state.gifs.pictures.get(url)?.picture {
        GifPicture::Shown(picture) => image_kind(picture, rune::SurfaceFit::Fill, Kind::Gif),
        _ => None,
    }
}

/// The mark over an emoji or sticker this account can't use here.
pub(super) fn locked(look: &icebreak_rune_kit::look::Look) -> El {
    el().size(16.0, 16.0)
        .radius(8.0)
        .center()
        .fill(look.sidebar)
        .child(icebreak_rune_kit::icons::draw(
            &icebreak_rune_kit::icons::LOCK,
            10.0,
            look.secondary,
        ))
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

/// Puts `value` in `field` where its cursor is, and the cursor after it.
fn insert(field: &mut TextEdit, value: &str) {
    let cursor = field.focus.min(field.text.len());
    let mut next = String::with_capacity(field.text.len() + value.len() + 1);
    next.push_str(&field.text[..cursor]);
    next.push_str(value);
    let caret = next.len();
    next.push_str(&field.text[cursor..]);
    field.replace_text(next);
    field.anchor = caret;
    field.focus = caret;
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
            PickerTarget::Aside => {
                let text = self.client.app.composer_text(key);
                insert(&mut self.threads_ui.aside_composer, &text);
                if !keep_open {
                    tx.focus_when_shown("aside/composer", false);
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
