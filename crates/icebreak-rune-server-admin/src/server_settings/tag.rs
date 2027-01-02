//! Server Tag: the tag's letters, every badge, every colour with a custom
//! one, and the tag as chat shows it, side by side where there's room.

use icebreak_app_state::{
    Action, BADGE_PACKS, BADGES, Badge, ServerSettings, SettingsAction, TAG_BOOSTS, TAG_COLORS,
    TAG_LIMIT, TagInput, TagPage,
};
use icebreak_protocol::chat::SettingsSection;
use icebreak_rune_kit::form;
use icebreak_rune_kit::icons;
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    sheet,
    widgets::{Kind, initials, small_button},
    window::Window,
};
use icebreak_text::i18n::{fill, tr, trn};
use rune::{Align, El, col, el, row, text};

use super::badges;

const ART: f32 = 32.0;
const GAP: f32 = 8.0;

/// A tile's side and the badge's in it: larger where all four parts have room.
#[derive(Clone, Copy)]
struct Size {
    tile: f32,
    art: f32,
}

const SMALL: Size = Size {
    tile: 60.0,
    art: ART,
};
const LARGE: Size = Size {
    tile: 76.0,
    art: 48.0,
};

impl Size {
    /// Five tiles across, as a pack has five badges.
    const fn five(self) -> f32 {
        5.0 * self.tile + 4.0 * GAP
    }
}
const BETWEEN: f32 = 48.0;
/// The room for all four parts side by side, and for two.
const FOUR: f32 = 1700.0;
/// And for that with large tiles.
const WIDE: f32 = 2600.0;
const TWO: f32 = 2.0 * SMALL.five() + BETWEEN;
const FIELDS: f32 = 340.0;
const CHAT: f32 = 380.0;

fn send(w: &mut Window, input: TagInput) {
    w.dispatch(Action::Settings(SettingsAction::Tag(input)));
}

pub fn tag(w: &Window, core: &ServerSettings, page: &TagPage) -> El {
    let ready = page.unlocked() && !core.saving;
    let room = sheet::wide_room(w);
    let size = if room >= WIDE { LARGE } else { SMALL };
    let part = |width: f32, part: El| el().w(width).min_w(0.0).child(part);
    if room >= FOUR {
        return row()
            .w_full()
            .gap(BETWEEN)
            .items_start()
            .child(part(FIELDS, fields(w, page, ready)))
            .child(
                el().grow(1.0)
                    .min_w(0.0)
                    .child(all_badges(w, page, ready, size)),
            )
            .child(part(size.five(), colors(w, page, ready, size)))
            .child(part(CHAT, chat(w, page)));
    }
    if room >= TWO {
        let side = ((room - BETWEEN) / 2.0).floor();
        let half = |first: El, second: El| {
            col()
                .w(side)
                .min_w(0.0)
                .gap(28.0)
                .child(first)
                .child(second)
        };
        return row()
            .w_full()
            .gap(BETWEEN)
            .items_start()
            .child(half(fields(w, page, ready), chat(w, page)).child(colors(w, page, ready, size)))
            .child(
                el().w(side)
                    .min_w(0.0)
                    .child(all_badges(w, page, ready, size)),
            );
    }
    col()
        .w_full()
        .gap(28.0)
        .child(fields(w, page, ready))
        .child(chat(w, page))
        .child(all_badges(w, page, ready, size))
        .child(colors(w, page, ready, size))
}

/// What a tag is, whether the server may have one, and its letters.
fn fields(w: &Window, page: &TagPage, ready: bool) -> El {
    let look = &w.look;
    let mut fields = col().w_full().gap(16.0).child(words(
        look,
        tr("Create a tag that your server members can display next to their name."),
    ));
    if !page.unlocked() {
        fields = fields.child(
            text(fill(
                tr("A Server Tag needs {0} boosts that the server's level doesn't use."),
                &[&TAG_BOOSTS],
            ))
            .key("server-settings/tag/needs")
            .font(type_::ROW)
            .color(look.text)
            .w_full()
            .wrap(),
        );
    }
    let mut name = form::field(
        look,
        &w.server_settings_ui.tag.edit,
        "server-settings/tag/name",
        tr("Tag"),
        "WUMP",
        |w| &mut w.server_settings_ui.tag.edit,
    )
    .focusable(ready);
    if !ready {
        name = text(if page.tag.is_empty() {
            tr("No tag").to_owned()
        } else {
            page.tag.clone()
        })
        .font(type_::ROW)
        .color(look.secondary)
        .h(40.0)
        .align_y(Align::Center);
    }
    fields = fields.child(form::group([
        form::heading(look, tr("Name")),
        row()
            .w_full()
            .gap(12.0)
            .items_center()
            .child(chosen(w, page, ART))
            .child(el().w(120.0).child(name)),
        words(
            look,
            &fill(
                tr("Up to {0} letters or numbers. Leave it empty to have no tag."),
                &[&TAG_LIMIT],
            ),
        ),
        words(
            look,
            tr(
                "Changing the letters takes the tag off every member until they put it on again. Changing only the badge or its colors doesn't.",
            ),
        ),
    ]));
    if page.original.private {
        fields = fields.child(
            col()
                .w_full()
                .gap(8.0)
                .child(words(
                    look,
                    tr("Your Server Profile is private. Users will not be able to see it from a Server Tag."),
                ))
                .child(row().child(small_button(
                    look,
                    "server-settings/tag/profile",
                    tr("Open Server Profile"),
                    Kind::Plain,
                    |w| {
                        w.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
                            SettingsSection::Profile,
                        )));
                    },
                ))),
        );
    }
    fields
}

fn words(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::CONTEXT)
        .color(look.secondary)
        .w_full()
        .wrap()
}

/// The badge as the draft has it: Discord's picture of it where Discord has
/// one, else as it's drawn here.
fn chosen(w: &Window, page: &TagPage, side: f32) -> El {
    let original = &page.original;
    page.picture()
        .and_then(|url| w.icon(Some(url), side, 2.0))
        .or_else(|| {
            let badge = BADGES.iter().find(|badge| badge.kind == page.badge)?;
            let colors = page
                .colors()
                .unwrap_or((original.primary, original.secondary));
            badges::draw(w, &original.packs, badge, colors, side)
        })
        .unwrap_or_else(|| el().size(side, side))
}

/// A badge or colour to choose.
fn choice(look: &Look, key: String, label: &str, on: bool, side: f32, shown: El) -> El {
    row()
        .key(key)
        .role("radio")
        .label(label)
        .help(label)
        .checked(on)
        .size(side, side)
        .center()
        .radius(8.0)
        .border(
            if on { 2.0 } else { 1.0 },
            if on { look.accent } else { look.line },
        )
        .fill(if on { look.active } else { look.raised })
        .child(shown)
}

/// `choice`, chosen by a press while it's `enabled`.
fn pressed(look: &Look, tile: El, enabled: bool, input: TagInput) -> El {
    if !enabled {
        return tile;
    }
    tile.focusable(true)
        .hover(look.hover)
        .on_press(move |w: &mut Window| send(w, input.clone()))
}

/// Every badge, under its pack's name; a pack the server hasn't says so.
fn all_badges(w: &Window, page: &TagPage, ready: bool, size: Size) -> El {
    let look = &w.look;
    let shown = |badge: &Badge, colors: (u32, u32)| {
        let art = badges::draw(w, &page.original.packs, badge, colors, size.art)
            .unwrap_or_else(|| el().size(size.art, size.art).radius(4.0).fill(look.field));
        let name = tr(badge.name);
        let tile = choice(
            look,
            format!("server-settings/tag/badge/{}", badge.kind),
            name,
            page.badge == badge.kind,
            size.tile,
            art,
        );
        let enabled = ready && page.offers(badge);
        pressed(look, tile, enabled, TagInput::Badge(badge.kind))
    };
    let colors = page
        .colors()
        .unwrap_or((page.original.primary, page.original.secondary));
    let group = |pack: Option<usize>, wide: f32| {
        let (name, has) = match pack {
            None => (tr("For every tag"), true),
            Some(pack) => (
                tr(BADGE_PACKS[pack].0),
                page.settings.has(BADGE_PACKS[pack].1),
            ),
        };
        let mut head = row().w_full().gap(8.0).items_center().child(
            text(name.to_owned())
                .font(type_::CONTEXT)
                .color(look.secondary),
        );
        if !has {
            head = head
                .child(icons::draw(&icons::LOCK, 13.0, look.secondary))
                .child(
                    text(trn(
                        "Needs {n} boost",
                        "Needs {n} boosts",
                        pack.map_or(0, |pack| BADGE_PACKS[pack].2 as usize),
                    ))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
                );
        }
        col().w(wide).max_w_full().gap(GAP).child(head).child(
            row().w_full().gap(GAP).flex_wrap().children(
                BADGES
                    .iter()
                    .filter(|badge| badge.pack.map(|(pack, _)| pack) == pack)
                    .map(|badge| shown(badge, colors)),
            ),
        )
    };
    form::group([
        form::heading(look, tr("Badge")),
        row()
            .w_full()
            .gap(24.0)
            .flex_wrap()
            .items_start()
            .child(group(None, 2.0 * size.five() + GAP))
            .children((0..BADGE_PACKS.len()).map(|pack| group(Some(pack), size.five()))),
    ])
}

/// The colours on the badge chosen, what the server has now, and the two
/// fields of a custom one.
fn colors(w: &Window, page: &TagPage, ready: bool, size: Size) -> El {
    let look = &w.look;
    let original = &page.original;
    let badge = BADGES.iter().find(|badge| badge.kind == page.badge);
    let now = page.colors();
    let tile = |key: String, label: &str, colors: (u32, u32)| {
        // A pack's badge has one picture, so its colours show beside each
        // other until Discord has drawn it in them.
        let art = badge
            .filter(|badge| badge.pack.is_none())
            .and_then(|badge| badges::draw(w, &original.packs, badge, colors, size.art))
            .unwrap_or_else(|| pair(colors, size.art));
        let tile = choice(look, key, label, now == Some(colors), size.tile, art);
        pressed(look, tile, ready, TagInput::Colors(colors.0, colors.1))
    };
    let current = (original.primary, original.secondary);
    let mut all = row().w_full().gap(GAP).flex_wrap();
    for (at, &colors) in TAG_COLORS.iter().enumerate() {
        let label = format!("#{:06x}, #{:06x}", colors.0, colors.1);
        all = all.child(tile(
            format!("server-settings/tag/color/{at}"),
            &label,
            colors,
        ));
    }
    if !TAG_COLORS.contains(&current) {
        all = all.child(tile(
            "server-settings/tag/color/current".to_owned(),
            tr("The colors it has now"),
            current,
        ));
    }
    let mut parts = vec![form::heading(look, tr("Color")), all];
    if badge.is_some_and(|badge| badge.pack.is_some()) {
        parts.push(words(
            look,
            tr("Discord draws this badge in its colors once it's saved."),
        ));
    }
    if ready {
        parts.push(
            row()
                .w_full()
                .gap(12.0)
                .child(custom(
                    w,
                    tr("Custom color"),
                    "primary",
                    now.map(|now| now.0),
                    |w| &mut w.server_settings_ui.tag_primary.edit,
                    &w.server_settings_ui.tag_primary.edit,
                ))
                .child(custom(
                    w,
                    tr("Second custom color"),
                    "secondary",
                    now.map(|now| now.1),
                    |w| &mut w.server_settings_ui.tag_secondary.edit,
                    &w.server_settings_ui.tag_secondary.edit,
                )),
        );
    }
    form::group(parts)
}

/// Two colours as halves of a square.
fn pair((primary, secondary): (u32, u32), side: f32) -> El {
    row()
        .size(side, side)
        .radius(6.0)
        .clip_rounded(6.0)
        .child(el().grow(1.0).h_full().fill(rgb(primary)))
        .child(el().grow(1.0).h_full().fill(rgb(secondary)))
}

fn custom(
    w: &Window,
    label: &str,
    key: &str,
    color: Option<u32>,
    find: fn(&mut Window) -> &mut rune::TextEdit,
    edit: &rune::TextEdit,
) -> El {
    let look = &w.look;
    col()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .child(words(look, label))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    el().size(24.0, 24.0)
                        .radius(6.0)
                        .border(1.0, look.line)
                        .fill(color.map_or(look.field, rgb)),
                )
                .child(el().grow(1.0).min_w(0.0).child(form::field(
                    look,
                    edit,
                    &format!("server-settings/tag/{key}"),
                    label,
                    "#5865f2",
                    find,
                ))),
        )
}

/// The tag beside a name in chat, as the draft has it.
fn chat(w: &Window, page: &TagPage) -> El {
    let look = &w.look;
    let line = |name: &str, said: &str, tagged: bool| {
        let mut who = row().gap(6.0).items_center().child(
            text(name.to_owned()).font(type_::NAME).color(if tagged {
                look.text
            } else {
                look.secondary
            }),
        );
        if tagged && !page.tag.is_empty() {
            who = who.child(
                row()
                    .key("server-settings/tag/chip")
                    .h(18.0)
                    .px(5.0)
                    .gap(4.0)
                    .radius(4.0)
                    .items_center()
                    .fill(look.active)
                    .child(chosen(w, page, 14.0))
                    .child(text(page.tag.clone()).font(type_::SMALL).color(look.text)),
            );
        }
        row()
            .w_full()
            .gap(12.0)
            .child(initials(look, name, 36.0))
            .child(
                col().grow(1.0).min_w(0.0).gap(2.0).child(who).child(
                    text(said.to_owned())
                        .font(type_::BODY)
                        .color(if tagged { look.text } else { look.secondary })
                        .w_full()
                        .wrap(),
                ),
            )
    };
    form::group([
        form::heading(look, tr("Preview")),
        col()
            .key("server-settings/tag/preview")
            .w_full()
            .padding(16.0)
            .gap(16.0)
            .radius(8.0)
            .border(1.0, look.line)
            .child(line("Ada", tr("anyone up for a game?"), false))
            .child(line("Lily", tr("check out my tag!"), true))
            .child(line("Brian", tr("whoa, how did you get that?"), false))
            .child(line("Lily", tr("anyone here can wear it!"), true)),
    ])
}
