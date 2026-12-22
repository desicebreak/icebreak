//! Collection shortcuts and the shared scrolling area for expressions.
use icebreak_rune_kit::ui::picker::PickerTab;
use icebreak_rune_kit::{icons, look::type_, window::Window};
use icebreak_text::i18n::tr;
use rune::{Color, El, Icon, ScrollSpec, TextStyle, Tx, col, el, row, text};

/// How large the rail draws a server's picture.
pub(super) const RAIL: f32 = 32.0;
/// How large an icon is drawn on the rail, and in a section's head.
pub(super) const ICON: f32 = 24.0;
const HEAD: f32 = 14.0;

/// The preview's name, and the name of where it's from.
const NAME: TextStyle = TextStyle::new(13.0, 600.0);
const ORIGIN: TextStyle = TextStyle::new(12.0, 600.0);

pub(super) struct Grid {
    rail: El,
    groups: El,
    count: usize,
    /// The section the rail marks.
    current: usize,
}

impl Grid {
    pub fn new(w: &Window) -> Self {
        Self {
            rail: col()
                .key("picker/rail")
                .w(48.0)
                .h_full()
                .items_center()
                .py(4.0)
                .gap(4.0)
                .fill(w.look.chat)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                }),
            groups: col().w_full().gap(12.0).px(8.0).pb(8.0),
            count: 0,
            current: w.picker.current_section(),
        }
    }

    /// How many sections are on the rail: the next one's place on it.
    pub fn sections(&self) -> usize {
        self.count
    }

    /// A section and its button on the rail, which `face` draws at a size
    /// and, for an icon, in a colour.
    pub fn add(
        mut self,
        w: &Window,
        title: &str,
        face: impl Fn(f32, Color) -> El,
        body: El,
    ) -> Self {
        let at = self.count;
        let key = format!("picker/section/{at}");
        self.groups = self.groups.child(
            col()
                .w_full()
                .key(key.clone())
                .on_visible(move |w: &mut Window, shown, _| w.picker.see_section(at, shown))
                .child(heading(w, title, face(HEAD, w.look.text)))
                .children((!folded(w, title)).then_some(body)),
        );
        let ink = self.ink(w);
        self.shortcut(w, title, face(RAIL, ink), key)
    }

    pub fn append(mut self, body: El) -> Self {
        self.groups = self.groups.child(body);
        self
    }

    /// The colour of the next rail button's icon.
    pub fn ink(&self, w: &Window) -> Color {
        if self.count == self.current {
            w.look.text
        } else {
            w.look.secondary
        }
    }

    pub fn shortcut(mut self, w: &Window, title: &str, face: El, key: String) -> Self {
        let look = &w.look;
        let mut button = row()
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
            .on_press(move |_: &mut Window, tx: &mut Tx| tx.scroll_key_to(key.clone(), 0.0));
        if self.count == self.current {
            // The pill at the rail's edge.
            button = button.child(
                el().key("picker/rail/current")
                    .size(4.0, 24.0)
                    .radius(2.0)
                    .fill(look.text)
                    .absolute(-6.0, 6.0),
            );
        }
        self.rail = self.rail.child(button);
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
                        .pl(15.0)
                        .pr(16.0)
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

/// The picture of the `at`th group of Unicode emoji, in the catalogue's order.
pub(super) fn category_icon(at: usize) -> &'static Icon {
    // People, Nature, Food, Activities, Travel, Objects, Symbols, Flags.
    const ICONS: [&Icon; 8] = [
        &icons::SMILE,
        &icons::LEAF,
        &icons::CUP,
        &icons::GAMEPAD,
        &icons::PLANE,
        &icons::BULB,
        &icons::HEART,
        &icons::FLAG,
    ];
    ICONS.get(at).copied().unwrap_or(&icons::SMILE)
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
        .h(32.0)
        .gap(6.0)
        .items_center()
        .child(face)
        .child(
            text(title)
                .font(type_::CONTEXT)
                .color(look.text)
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
            look.text,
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

/// The footer's look at one expression: its picture, its name, where it's
/// from, and that server's picture at the far end.
pub(super) fn preview(
    w: &Window,
    image: Option<El>,
    name: &str,
    origin: Option<&str>,
    badge: Option<El>,
) -> El {
    let look = &w.look;
    let mut words = col()
        .grow(1.)
        .min_w(0.)
        .child(text(name).font(NAME).color(look.text).truncate());
    if let Some(origin) = origin {
        // The server's name stands out from the words around it.
        let from = tr("from {}");
        let (before, after) = from.split_once("{}").unwrap_or((from, ""));
        let plain = |words: &str| {
            (!words.trim().is_empty()).then(|| {
                text(words.trim().to_owned())
                    .font(type_::SMALL)
                    .color(look.muted)
            })
        };
        words = words.child(
            row()
                .w_full()
                .gap(3.0)
                .label(icebreak_text::i18n::fill(from, &[&origin]))
                .children(plain(before))
                .child(
                    text(origin)
                        .font(ORIGIN)
                        .color(look.secondary)
                        .min_w(0.0)
                        .truncate(),
                )
                .children(plain(after)),
        );
    }
    row()
        .key("picker/preview")
        .w_full()
        .gap(8.)
        .items_center()
        .children(image.map(|img| img.size(28., 28.).radius(4.)))
        .child(words)
        .children(badge)
}
