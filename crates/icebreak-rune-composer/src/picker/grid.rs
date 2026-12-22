//! Collection shortcuts and the shared scrolling area for expressions.
use icebreak_rune_kit::ui::picker::PickerTab;
use icebreak_rune_kit::{icons, look::type_, window::Window};
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, Tx, col, row, text};

/// How large the rail draws a section's picture.
pub(super) const RAIL: f32 = 32.0;

pub(super) struct Grid {
    rail: El,
    groups: El,
    count: usize,
}

impl Grid {
    pub fn new(w: &Window) -> Self {
        Self {
            rail: col()
                .key("picker/rail")
                .w(48.0)
                .h_full()
                .items_center()
                .py(6.0)
                .gap(4.0)
                .fill(w.look.chat)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                }),
            groups: col().w_full().gap(12.0).px(8.0).pb(8.0),
            count: 0,
        }
    }

    /// A section and its button on the rail, which `face` draws at a size.
    pub fn add(mut self, w: &Window, title: &str, face: impl Fn(f32) -> El, body: El) -> Self {
        let key = format!("picker/section/{}", self.count);
        self.groups = self.groups.child(
            col()
                .w_full()
                .key(key.clone())
                .child(heading(w, title, face(16.0)))
                .children((!folded(w, title)).then_some(body)),
        );
        self.shortcut(w, title, face(RAIL), key)
    }

    pub fn append(mut self, body: El) -> Self {
        self.groups = self.groups.child(body);
        self
    }

    pub fn shortcut(mut self, w: &Window, title: &str, face: El, key: String) -> Self {
        let look = &w.look;
        self.rail = self.rail.child(
            row()
                .key(format!("picker/category/{}", self.count))
                .label(title)
                .help(title)
                .role("button")
                .focusable(true)
                .size(36.0, 36.0)
                .center()
                .radius(10.0)
                .hover(look.active)
                .child(face)
                .on_hover_change(describe(title.to_owned()))
                .on_press(move |_: &mut Window, tx: &mut Tx| tx.scroll_key_to(key.clone(), 0.0)),
        );
        self.count += 1;
        self
    }

    pub fn finish(self, w: &Window, footer: &str, preview: Option<El>) -> El {
        let look = &w.look;
        row().w_full().grow(1.0).min_h(0.0).child(self.rail).child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .h_full()
                .child(
                    col()
                        .key("picker/scroll")
                        .w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(self.groups),
                )
                .child(
                    row()
                        .key("picker/footer")
                        .w_full()
                        .h(48.0)
                        .px(12.0)
                        .items_center()
                        .fill(look.chat)
                        .child(preview.unwrap_or_else(|| {
                            text(footer)
                                .font(type_::MENU)
                                .color(look.secondary)
                                .truncate()
                        })),
                ),
        )
    }
}

/// Whether a section is folded away. A search looks in them all.
pub(super) fn folded(w: &Window, title: &str) -> bool {
    let query = match w.picker.tab {
        PickerTab::Emoji => &w.picker.emoji_query,
        PickerTab::Gifs => &w.picker.gif_query,
        PickerTab::Stickers => &w.picker.sticker_query,
    };
    query.text.trim().is_empty() && w.picker.folded.contains(title)
}

/// A section's head: its picture, its name and the chevron that folds it.
pub(super) fn heading(w: &Window, title: &str, face: El) -> El {
    let look = &w.look;
    let name = title.to_owned();
    row()
        .key(format!("picker/fold/{title}"))
        .role("button")
        .label(title)
        .focusable(true)
        .w_full()
        .h(36.0)
        .gap(4.0)
        .items_center()
        .child(face)
        .child(
            text(title)
                .font(type_::MENU)
                .color(look.secondary)
                .shrink()
                .min_w(0.0)
                .truncate(),
        )
        .child(icons::draw(
            if folded(w, title) {
                &icons::CHEVRON_RIGHT
            } else {
                &icons::CHEVRON_DOWN
            },
            14.0,
            look.secondary,
        ))
        .on_press(move |w: &mut Window| {
            if !w.picker.folded.remove(&name) {
                w.picker.folded.insert(name.clone());
            }
        })
}

pub(super) fn favorite(
    w: &icebreak_rune_kit::look::Look,
    key: String,
    active: bool,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let label = if active {
        tr("Remove from Favorites")
    } else {
        tr("Add to Favorites")
    };
    row()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(18.0, 18.0)
        .center()
        .radius(5.0)
        .fill(w.panel)
        .hover(w.active)
        .group_opacity(if active { 1.0 } else { 0.0 }, 1.0)
        .child(icons::draw(
            if active {
                &icons::STAR_FILLED
            } else {
                &icons::STAR
            },
            14.0,
            if active { w.accent } else { w.text },
        ))
        .on_press(press)
}

pub fn describe(name: String) -> impl Fn(&mut Window, bool, &mut Tx) {
    move |w, inside, _| {
        if inside {
            w.picker.hovered = Some(name.clone());
        } else if w.picker.hovered.as_ref() == Some(&name) {
            w.picker.hovered = None;
        }
    }
}

pub(super) fn preview(w: &Window, image: Option<El>, name: &str, origin: Option<&str>) -> El {
    let mut words = col()
        .grow(1.)
        .min_w(0.)
        .child(text(name).font(type_::NAME).color(w.look.text).truncate());
    if let Some(origin) = origin {
        words = words.child(
            text(icebreak_text::i18n::fill(tr("from {}"), &[&origin]))
                .font(type_::SMALL)
                .color(w.look.secondary)
                .truncate(),
        );
    }
    row()
        .key("picker/preview")
        .w_full()
        .gap(8.)
        .items_center()
        .children(image.map(|img| img.size(32., 32.).radius(4.)))
        .child(words)
}
