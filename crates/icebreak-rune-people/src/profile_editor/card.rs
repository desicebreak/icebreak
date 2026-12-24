//! Edit Profile: this account's card over the window, each part of it
//! edited in place as Discord's editors allow (the core's `ProfileEditor`
//! says which), what the main profile wears down its left, and Discord's
//! bar asking to save once something changed.

use crate::profile_editor::WindowProfileEditor;
use icebreak_app_state::{
    Action, PersonAsk, PlaceAction, ProfileEditor, ProfileText, SettingsAction,
};
use icebreak_protocol::chat::{ProfilePicture, service_name};
use icebreak_rune_kit::{icons, services};
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, col, el, row, text, text_input};

use super::{EditorUi, Pop, core, form, styles, tags::tag_picker, too_long};
use icebreak_rune_kit::{
    form as kit_form,
    look::{Look, rgb, type_},
    profile_kit::{self, modal},
    widgets::{Kind, small_button},
    window::Window,
};

/// Where Discord's client sends someone for what only its shop sets, and
/// for adding a connection.
pub(super) const SHOP: &str = "https://discord.com/shop";
const CONNECTIONS: &str = "https://discord.com/settings/connections";
const AVATAR: f32 = 104.0;
const BANNER: f32 = 108.0;
const WIDTH: f32 = 560.0;

/// A text that opens a page in the browser.
pub(super) fn link(look: &Look, key: &str, label: &str, url: &'static str) -> El {
    link_with(
        look,
        key,
        label,
        url,
        text(label.to_owned()).font(type_::ROW).color(look.accent),
    )
}

/// The same, its face `face` (an icon) under `label`.
pub(super) fn link_with(look: &Look, key: &str, label: &str, url: &'static str, face: El) -> El {
    row()
        .key(key.to_owned())
        .role("button")
        .label(label)
        .focusable(true)
        .px(6.0)
        .py(4.0)
        .radius(4.0)
        .hover(look.hover)
        .on_press(move |_: &mut Window, tx: &mut rune::Tx| {
            let _ = tx.open_url(url);
        })
        .child(face)
}

/// The line under or beside what this account can't use.
pub(super) fn needs_nitro(look: &Look, key: &str) -> El {
    kit_form::note(look, tr("Needs Nitro.")).key(key.to_owned())
}

/// How faint a control this account can't use is drawn.
pub(super) const LOCKED: f32 = 0.45;

fn heading(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::HEADING)
        .color(look.muted)
}

/// The banner with the avatar hanging over its lower edge, the status's
/// thought beside it, and on a server's what it edits and its close.
fn top(w: &Window, core: &ProfileEditor) -> El {
    let look = &w.look;
    let main = core.main();
    let ready = !core.loading() && !core.saving && core.reading.is_none();
    let own = core.profile.as_ref().map(|profile| &profile.fallback);
    let accent = core
        .accent()
        .ok()
        .flatten()
        .or_else(|| core.profile.as_ref().and_then(|profile| profile.accent))
        .or_else(|| own.and_then(|own| own.accent));
    let ground = core
        .theme()
        .ok()
        .flatten()
        .map(|theme| theme[0])
        .or(accent)
        .map_or(look.active, rgb);
    let banner = super::picture(
        w,
        core,
        ProfilePicture::Banner,
        (w.side(WIDTH), BANNER),
        0.0,
    )
    .unwrap_or_else(|| el().w_full().h(BANNER).fill(ground));
    let may_banner = core.may_picture(ProfilePicture::Banner);
    // Without Nitro the main banner is a colour, which a press opens; a
    // server's banner is Nitro's alone.
    let usable = may_banner || main;
    let mut banner = row()
        .key("profile-editor/banner")
        .role("button")
        .label(tr("Change Banner"))
        .focusable(usable)
        .w_full()
        .h(BANNER)
        .child(banner);
    if usable {
        banner = banner.on_press(move |w: &mut Window| {
            if !may_banner {
                w.areas.profile.editor.colour_open = !w.areas.profile.editor.colour_open;
            } else if ready {
                w.pick_profile_picture(ProfilePicture::Banner);
            }
        });
    } else {
        banner = banner.disabled(true).dim(LOCKED);
    }
    let name = if core.name.trim().is_empty() {
        own.map(|own| own.name.clone()).unwrap_or_default()
    } else {
        core.name.clone()
    };
    let face = super::picture(
        w,
        core,
        ProfilePicture::Avatar,
        (AVATAR, AVATAR),
        AVATAR / 2.0,
    )
    .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, &name, AVATAR));
    let may_avatar = core.may_picture(ProfilePicture::Avatar);
    let mut avatar = row()
        .key("profile-editor/avatar")
        .role("button")
        .label(tr("Change Avatar"))
        .focusable(may_avatar)
        .size(AVATAR + 12.0, AVATAR + 12.0)
        .center()
        .radius((AVATAR + 12.0) / 2.0)
        .fill(look.chat)
        .disabled(!may_avatar)
        .child(if may_avatar { face } else { face.dim(LOCKED) });
    if may_avatar {
        avatar = avatar.on_press(move |w: &mut Window| {
            if ready {
                w.pick_profile_picture(ProfilePicture::Avatar);
            }
        });
    }
    if core.reading.is_some() {
        avatar = avatar.child(text(tr("Reading...")).font(type_::SMALL).color(look.text));
    }
    let mut top = col().w_full().child(banner);
    let mut beside = row().w_full().px(18.0).gap(12.0).items_end().child(avatar);
    if main {
        beside = beside.child(
            row()
                .key("profile-editor/status")
                .role("button")
                .label(tr("Set a custom status"))
                .focusable(true)
                .px(12.0)
                .py(6.0)
                .mb(10.0)
                .radius(12.0)
                .fill(look.raised)
                .hover(look.hover)
                .on_press(|w: &mut Window| {
                    w.dispatch(Action::Settings(SettingsAction::OpenStatusEditor));
                })
                .child(
                    text(tr("Set a custom status"))
                        .font(type_::ROW)
                        .color(look.secondary),
                ),
        );
    } else {
        beside = beside.child(
            text(i18n::fill(tr("Your profile in {}"), &[&core.server_name]))
                .font(type_::NAME)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        );
        // A phone's Close stands over the card instead (`phone`).
        if !w.compact() {
            beside = beside.child(close_button(look));
        }
    }
    top = top.child(
        el().h(0.0)
            .child(el().absolute(0.0, -(AVATAR / 2.0)).w_full().child(beside)),
    );
    top.child(el().h(AVATAR / 2.0 + 8.0))
}

/// The display name and pronouns, in their fields.
fn names(w: &Window, core: &ProfileEditor, ui: &EditorUi) -> El {
    let look = &w.look;
    let main = core.main();
    let ready = !core.loading() && !core.saving;
    let own = core.profile.as_ref().map(|profile| &profile.fallback);
    let hint = if main {
        own.map_or("", |own| own.handle.as_str())
    } else {
        own.map_or("", |own| own.name.as_str())
    };
    let mut names = col().w_full().gap(8.0);
    if core.loading() {
        names = names.child(text(tr("Loading...")).font(type_::SMALL).color(look.muted));
    }
    names = names.child(form::text_field(
        look,
        &ui.name.edit,
        "profile-editor/name",
        if main {
            tr("Display name")
        } else {
            tr("Server nickname")
        },
        hint,
        |w| &mut w.areas.profile.editor.name.edit,
        ready && core.may_write(ProfileText::Name),
    ));
    let pronouns = own
        .map(|own| own.pronouns.as_str())
        .filter(|pronouns| !pronouns.is_empty())
        .unwrap_or(if main {
            tr("Add your pronouns")
        } else {
            tr("Add pronouns")
        });
    names = names.child(form::text_field(
        look,
        &ui.pronouns.edit,
        "profile-editor/pronouns",
        tr("Pronouns"),
        pronouns,
        |w| &mut w.areas.profile.editor.pronouns.edit,
        ready,
    ));
    for field in [ProfileText::Name, ProfileText::Pronouns] {
        if let Some(words) = too_long(core, field) {
            names = names.child(kit_form::error(look, &words));
        }
    }
    if main {
        names = names.child(tag_picker(w, core, ui));
    }
    names
}

/// The card's own actions: Message (which isn't on one's own card), the
/// shop and More.
fn own_actions(w: &Window, ui: &EditorUi) -> El {
    let look = &w.look;
    let id = w.client.state().discord().user.clone().unwrap_or_default();
    let mut more = col().gap(4.0).child(small_button(
        look,
        "profile-editor/more",
        "…",
        Kind::Plain,
        |w| {
            let ui = &mut w.areas.profile.editor;
            ui.pop = (ui.pop != Some(Pop::More)).then_some(Pop::More);
        },
    ));
    if ui.pop == Some(Pop::More) {
        more = more.child(
            row()
                .key("profile-editor/copy-id")
                .role("button")
                .label(tr("Copy User ID"))
                .focusable(true)
                .w(170.0)
                .h(34.0)
                .px(10.0)
                .items_center()
                .radius(6.0)
                .fill(look.sidebar)
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                    w.areas.profile.editor.pop = None;
                    tx.copy(&id);
                })
                .child(text(tr("Copy User ID")).font(type_::ROW).color(look.text)),
        );
    }
    row()
        .gap(8.0)
        .items_start()
        .child(
            row()
                .key("profile-editor/message")
                .h(30.0)
                .px(10.0)
                .center()
                .radius(6.0)
                .fill(look.raised.alpha(0.5))
                .child(text(tr("Message")).font(type_::SMALL).color(look.muted)),
        )
        .child(link_with(
            look,
            "profile-editor/shop",
            tr("Shop"),
            SHOP,
            icons::draw(&icons::SHOP, 18.0, look.accent),
        ))
        .child(more)
}

/// The bio in its field, with what's left of Discord's limit.
fn bio(w: &Window, core: &ProfileEditor, ui: &EditorUi) -> El {
    let look = &w.look;
    let main = core.main();
    let enabled = core.may_write(ProfileText::Bio) && !core.loading() && !core.saving;
    let left = core.bio_left();
    let hint = if main {
        tr("Tell everyone a bit about yourself")
    } else {
        tr("Tell this server a bit about yourself")
    };
    let count = if left < 0 {
        text(i18n::fill(tr("Too long by {}"), &[&(-left)]))
            .font(type_::SMALL)
            .color(look.danger)
    } else {
        text(i18n::fill(tr("{} left"), &[&left]))
            .font(type_::SMALL)
            .color(look.muted)
    };
    let mut field = text_input(&ui.bio.edit, type_::ROW)
        .key("profile-editor/bio")
        .label(tr("About me"))
        .placeholder(hint, look.faint)
        .color(look.text)
        .w_full()
        .min_h(96.0)
        .padding(10.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.areas.profile.editor.bio.edit);
    if !enabled {
        field = field.focusable(false);
    }
    if !core.may_write(ProfileText::Bio) {
        field = field.dim(LOCKED);
    }
    col()
        .w_full()
        .gap(6.0)
        .child(heading(
            look,
            &if main {
                tr("Bio").to_owned()
            } else {
                tr("ABOUT ME").to_owned()
            },
        ))
        .child(field)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(
                    text(tr("You can use markdown and links if you'd like."))
                        .font(type_::SMALL)
                        .color(look.muted)
                        .grow(1.0)
                        .wrap(),
                )
                .child(count),
        )
}

/// Member Since, the connections and the note.
fn about(w: &Window, core: &ProfileEditor) -> El {
    let look = &w.look;
    let own = core.profile.as_ref().map(|profile| &profile.fallback);
    let mut about = col().w_full().gap(14.0);
    if let Some(own) = own
        && (own.created.is_some() || own.joined.is_some())
    {
        let mut since = col()
            .w_full()
            .gap(4.0)
            .child(heading(look, tr("Member Since")));
        if let Some(created) = &own.created {
            since = since.child(text(created.clone()).font(type_::ROW).color(look.text));
        }
        if let Some(joined) = &own.joined {
            since = since.child(
                text(if own.server_name.is_empty() {
                    joined.clone()
                } else {
                    format!("{} — {joined}", own.server_name)
                })
                .font(type_::SMALL)
                .color(look.secondary)
                .wrap(),
            );
        }
        about = about.child(since);
    }
    if core.main() {
        let mut connections = col()
            .w_full()
            .gap(6.0)
            .child(heading(look, tr("Connections")));
        for connection in own
            .map(|own| own.connections.as_slice())
            .unwrap_or_default()
        {
            connections = connections.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .help(service_name(&connection.kind))
                    .child(services::tile(&connection.kind, 24.0))
                    .child(
                        text(&connection.name)
                            .font(type_::SMALL)
                            .color(look.text)
                            .truncate()
                            .shrink()
                            .min_w(0.),
                    ),
            );
        }
        about = about.child(connections.child(link(
            look,
            "profile-editor/add-connection",
            tr("+  Add Connection"),
            CONNECTIONS,
        )));
        about = about.child(
            col()
                .w_full()
                .gap(6.0)
                .child(heading(look, tr("Note (only visible to you)")))
                .child(
                    row()
                        .key("profile-editor/note")
                        .role("button")
                        .label(tr("Click to add a note"))
                        .focusable(true)
                        .px(6.0)
                        .py(4.0)
                        .radius(4.0)
                        .hover(look.hover)
                        .on_press(|w: &mut Window| {
                            if let Some(user) = w.client.state().discord().user.clone() {
                                w.dispatch(Action::Settings(SettingsAction::AskPerson {
                                    user,
                                    ask: PersonAsk::Note,
                                    location: "ContextMenu",
                                }));
                            }
                        })
                        .child(
                            text(tr("Click to add a note"))
                                .font(type_::ROW)
                                .color(look.muted),
                        ),
                ),
        );
    }
    about
}

fn close_button(look: &Look) -> El {
    small_button(
        look,
        "profile-editor/close",
        tr("Close"),
        Kind::Plain,
        |w| w.dispatch(Action::Place(PlaceAction::CloseProfileEditor)),
    )
}

/// The editor on a phone: Close over one column that scrolls, the card
/// then what it wears, and the bar asking to save at the foot.
fn phone(w: &Window, core: &ProfileEditor, body: El) -> El {
    let look = &w.look;
    let mut column = col().w_full().child(top(w, core)).child(body);
    if core.main() {
        column = column.child(styles::column(w, core));
    }
    let head = row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .justify_end()
        .child(close_button(look));
    let scroll = col()
        .key("profile-editor/scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(column);
    let mut card = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(look.chat)
        .child(head)
        .child(scroll);
    if let Some(bar) = form::bar(w, "profile-editor/bar") {
        card = card.child(bar);
    }
    profile_kit::page(w, "profile-editor", card)
}

/// The card over the dimmed window, while the core's editor is the card's.
pub(super) fn view(w: &Window) -> Option<El> {
    let core = core(w).filter(|core| !core.page)?;
    let look = &w.look;
    let ui = &w.areas.profile.editor;
    let main = core.main();
    let mut body = col()
        .w_full()
        .padding(18.0)
        .pt(0.0)
        .gap(18.0)
        .child(names(w, core, ui));
    if ui.colour_open && core.may_write(ProfileText::Colour) {
        body = body.child(form::banner_colour(w, core, ui));
    }
    if main {
        body = body.child(own_actions(w, ui));
    }
    if !main && !core.nitro() {
        // The avatar, banner and About Me in a server, greyed above and below.
        body = body.child(needs_nitro(look, "profile-editor/needs-nitro"));
    }
    body = body.child(bio(w, core, ui)).child(about(w, core));
    if main {
        body = body.child(super::pages::tabs(w, core, ui));
    }
    if let Some(error) = &core.error {
        body = body.child(kit_form::error(look, error));
    }
    if w.compact() {
        return Some(phone(w, core, body));
    }
    let scroll = col()
        .key("profile-editor/scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(top(w, core))
        .child(body);
    let mut middle = col().w(WIDTH).h_full().min_h(0.0).child(scroll);
    if let Some(bar) = form::bar(w, "profile-editor/bar") {
        middle = middle.child(bar);
    }
    let mut card = row().w_full().h(640.0).radius(16.0).fill(look.chat);
    if main && ui.side {
        card = card.child(styles::column(w, core));
    }
    card = card.child(middle);
    if main && !ui.side {
        card = card.child(styles::show(w));
    }
    Some(modal(
        w,
        "profile-editor",
        if main && ui.side {
            WIDTH + styles::SIDE
        } else {
            WIDTH + 36.0
        },
        card,
        |w| w.dispatch(Action::Place(PlaceAction::CloseProfileEditor)),
    ))
}
