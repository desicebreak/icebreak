//! The right-click menu of a message's picture or video: keep a GIF among
//! the favourites, copy the picture, save the file, copy or open its link.

use icebreak_app_state::Action;
use icebreak_model::chat::Attachment;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces2;
use icebreak_text::i18n::tr;
use rune::{Align, El, Side, Tx, col, el, row, text};

pub use icebreak_rune_kit::ui::media_menu::Menu;
use icebreak_rune_kit::{
    look::type_,
    mobile,
    widgets::{menu_panel, menu_width},
    window::Window,
};

/// How wide the menu is at least.
const WIDTH: f32 = 200.0;

/// `picture` with the menu opening on a right-click.
pub fn attach(picture: El, item: &str, index: usize, file: &Attachment) -> El {
    let (item, video, gif) = (item.to_owned(), file.video, file.gif.is_some());
    picture.on_secondary_press(move |w: &mut Window, press, tx: &mut Tx| {
        w.felt(tx);
        if gif {
            super::gif_star::want(w);
        }
        w.areas.messages.media = Some(Menu {
            item: item.clone(),
            index,
            at: (press.x, press.y),
            video,
        });
    })
}

/// A file's or a sound's card with the menu, where the platform has a share
/// sheet to offer in it; a desktop's right click there stays the message's.
pub fn attach_where_shared(
    w: &Window,
    card: El,
    item: &str,
    index: usize,
    file: &Attachment,
) -> El {
    if w.can_share() {
        attach(card, item, index, file)
    } else {
        card
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Act {
    Favorite,
    CopyImage,
    Save,
    Share,
    CopyLink,
    OpenLink,
}

fn file<'a>(w: &'a Window, menu: &Menu) -> Option<&'a Attachment> {
    w.client
        .state()
        .message(&menu.item)?
        .attachments
        .get(menu.index)
}

fn rows(w: &Window, menu: &Menu, file: &Attachment) -> Vec<(Act, &'static str, &'static str)> {
    let link = file.url.is_some();
    let mut rows = Vec::new();
    if let Some(gif) = &file.gif {
        rows.push((
            Act::Favorite,
            "favorite",
            super::gif_star::label(w, &gif.url),
        ));
    }
    if link && !menu.video && file.image {
        rows.push((Act::CopyImage, "copy-image", tr("Copy Image")));
    }
    rows.push((
        Act::Save,
        "save",
        if menu.video {
            tr("Save Video")
        } else if file.image {
            tr("Save Image")
        } else {
            tr("Save")
        },
    ));
    if w.can_share() {
        rows.push((Act::Share, "share", tr("Share")));
    }
    if link {
        rows.push((Act::CopyLink, "copy-link", tr("Copy Link")));
        rows.push((Act::OpenLink, "open-link", tr("Open Link")));
    }
    rows
}

/// Does `act` to the file `menu` is about, as its row does.
pub(crate) fn run(w: &mut Window, tx: &mut Tx, act: Act, menu: &Menu) {
    w.areas.messages.media = None;
    let Some(file) = file(w, menu) else {
        return;
    };
    let (name, link) = (file.name.clone(), file.url.clone());
    match act {
        Act::Favorite => super::gif_star::toggle(w, &menu.item, menu.index),
        Act::CopyImage => w.dispatch(Action::CopyAttachment {
            item: menu.item.clone(),
            index: menu.index,
        }),
        Act::Save => w.save_attachment(menu.item.clone(), menu.index, name),
        Act::Share => w.share_attachment(menu.item.clone(), menu.index, name),
        Act::CopyLink => {
            if let Some(link) = link {
                tx.copy(link.to_string());
            }
        }
        Act::OpenLink => {
            if let Some(link) = link {
                icebreak_rune_kit::link_tip::open(w, &link);
            }
        }
    }
}

pub fn view(w: &Window, menu: &Menu) -> El {
    let look = &w.look;
    let font = if w.compact() {
        type_::MENU
    } else {
        type_::CONTEXT
    };
    let Some(file) = file(w, menu) else {
        return el();
    };
    let rows = rows(w, menu, file);
    let added = w.plugin_media_rows(&menu.item, menu.index);
    let width = menu_width(
        WIDTH,
        rows.iter()
            .map(|(_, _, label)| (*label, 0.0))
            .chain(added.iter().map(|row| (row.label.as_ref(), 28.0))),
    );
    let mut list = col().w_full();
    for (act, key, label) in rows {
        let menu = menu.clone();
        list = list.child(
            row()
                .key(format!("media-menu/{key}"))
                .role("menuitem")
                .label(label)
                .focusable(true)
                .w_full()
                .h(w.tap(36.0))
                .px(8.0)
                .items_center()
                .radius(8.0)
                .hover(look.active)
                .child(text(label).font(font).color(look.text).truncate())
                .on_press(move |w: &mut Window, tx: &mut Tx| run(w, tx, act, &menu)),
        );
    }
    // What plugins add: a picture's, or a sticker's, under a line.
    for (at, added) in added.into_iter().enumerate() {
        if at == 0 {
            list = list.child(el().w_full().h(1.0).my(8.0).fill(look.line));
        }
        let key = added.key.clone();
        list = list.child(
            row()
                .key(format!("media-menu/plugin/{at}"))
                .role("menuitem")
                .label(added.label.as_ref())
                .focusable(true)
                .w_full()
                .min_h(w.tap(36.0))
                .px(8.0)
                .py(4.0)
                .items_center()
                .radius(8.0)
                .hover(look.active)
                .gap(8.0)
                .children(
                    added
                        .icon
                        .map(|icon| rune::icon(icon, 16.0).color(look.text)),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(added.label.to_string())
                                .font(font)
                                .color(look.text)
                                .truncate(),
                        )
                        .children(added.subtitle.map(|credit| {
                            text(credit).font(type_::SMALL).color(look.muted).truncate()
                        })),
                )
                .on_press(move |w: &mut Window| {
                    w.areas.messages.media = None;
                    w.plugin_menu_row(&key);
                }),
        );
    }
    if w.compact() {
        let list = list.key("media-menu").padding(8.0);
        return mobile::bottom_sheet(w, "media-menu/sheet", list, |w| {
            w.areas.messages.media = None;
        });
    }
    let list = menu_panel(look, "media-menu", width, list);
    let at = menu.at;
    icebreak_rune_kit::motion::layer(
        el().w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key("media-menu/backdrop")
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .on_press(|w: &mut Window| w.areas.messages.media = None)
                    .on_secondary_press(|w: &mut Window, _, _| w.areas.messages.media = None),
            )
            .child(list.anchored_rect_fit([at.0, at.1, 1.0, 1.0], Side::Right, Align::Start, 0.0)),
    )
}
