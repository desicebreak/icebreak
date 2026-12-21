//! Settings' Profiles: the editor of this account's profile as a form, the
//! main profile's or one server's, with the card it makes beside it. Each
//! text and picture sits under its heading, a locked one with Nitro's
//! offer, as Discord's own Profiles page has them.

use crate::profile_editor::WindowProfileEditor;
use icebreak_app_state::{Action, BIO_LIMIT, PlaceAction, ProfileEditor, ProfileText};
use icebreak_protocol::chat::ProfilePicture;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, row, text, text_input};

use super::{
    EditorUi, SWATCHES, Tab, core, page_editor, parse_colour, preview,
    servers::{server_choice, shown, tab_head},
    too_long,
};
use icebreak_rune_kit::{
    form,
    look::{Look, rgb, type_},
    profile_kit::unsaved_bar,
    widgets::{Kind, small_button},
    window::Window,
};

/// The width the preview card has beside the form.
pub(super) const PREVIEW: f32 = 300.0;

/// A heading over its parts.
fn section(look: &Look, heading: &str, locked: bool, parts: Vec<El>) -> El {
    let mut head = row()
        .gap(6.0)
        .items_center()
        .child(form::heading(look, &heading.to_uppercase()));
    if locked {
        head = head.child(rune::icon(&icons::LOCK, 14.0).color(look.muted));
    }
    parts
        .into_iter()
        .fold(col().w_full().gap(8.0).child(head), |group, part| {
            group.child(part)
        })
}

/// A picture's buttons: Change, which a locked one makes an offer of
/// Nitro, and Reset where there is one to go back from.
pub(super) fn picture_buttons(
    w: &Window,
    core: &ProfileEditor,
    kind: ProfilePicture,
    ready: bool,
) -> El {
    let look = &w.look;
    let may = core.may_picture(kind);
    let reading = core.reading.as_ref().is_some_and(|(read, _)| *read == kind);
    let (name, change) = match kind {
        ProfilePicture::Avatar => ("avatar", tr("Change Avatar")),
        ProfilePicture::Banner => ("banner", tr("Change Banner")),
    };
    // A server's goes back to the main profile's, the main one's goes.
    let reset = match (kind, core.main()) {
        (ProfilePicture::Avatar, true) => tr("Remove Avatar"),
        (ProfilePicture::Banner, true) => tr("Remove Banner"),
        (ProfilePicture::Avatar, false) => tr("Reset Avatar"),
        (ProfilePicture::Banner, false) => tr("Reset Banner"),
    };
    let mut buttons = row().gap(8.0).items_center();
    let enabled = if may {
        ready && core.reading.is_none()
    } else {
        true
    };
    let mut change = row()
        .key(format!("profile-editor/{name}-change"))
        .role("button")
        .label(change)
        .focusable(enabled)
        .h(32.0)
        .px(14.0)
        .center()
        .radius(6.0)
        .fill(look.accent.alpha(if enabled { 1.0 } else { 0.5 }))
        .child(
            text(if may {
                change.to_owned()
            } else {
                format!("🔒 {change}")
            })
            .font(type_::ROW)
            .color(look.on_accent),
        );
    if enabled {
        change = change.on_press(move |w: &mut Window| {
            if may {
                w.pick_profile_picture(kind);
            } else {
                w.dispatch(Action::Place(PlaceAction::UnlockNitro));
            }
        });
    }
    buttons = buttons.child(change);
    if may && core.resettable(kind) {
        let mut reset_button = small_button(
            look,
            format!("profile-editor/{name}-reset"),
            reset,
            Kind::Plain,
            move |w| {
                if ready {
                    w.dispatch(Action::Place(PlaceAction::ResetProfilePicture(kind)));
                }
            },
        );
        if !ready {
            reset_button = reset_button.focusable(false);
        }
        buttons = buttons.child(reset_button);
    }
    let mut parts = col().w_full().gap(6.0).child(buttons);
    if reading {
        parts = parts.child(form::note(look, tr("Reading the picture...")));
    }
    parts
}

/// The banner colour: its swatch, its code, Default, and a few to pick
/// from.
pub(super) fn banner_colour(w: &Window, core: &ProfileEditor, ui: &EditorUi) -> El {
    let look = &w.look;
    let value = core.accent();
    let wrong = value.is_err();
    let fill = value.ok().flatten().map_or(look.raised, rgb);
    let mut controls = row().w_full().gap(8.0).items_center().child(
        rune::el()
            .size(28.0, 28.0)
            .radius(6.0)
            .border(1.0, look.line)
            .fill(fill),
    );
    controls = controls.child(
        text_input(&ui.colour.edit, type_::ROW)
            .key("profile-editor/colour")
            .label(tr("Banner color"))
            .placeholder(tr("Default"), look.faint)
            .color(look.text)
            .grow(1.0)
            .h(36.0)
            .px(10.0)
            .radius(6.0)
            .fill(if wrong {
                look.danger.alpha(0.16)
            } else {
                look.raised
            })
            .on_edit(|w: &mut Window| &mut w.areas.profile.editor.colour.edit),
    );
    if !core.colour.is_empty() {
        controls = controls.child(small_button(
            look,
            "profile-editor/colour-default",
            tr("Default"),
            Kind::Plain,
            |w| {
                w.areas
                    .profile
                    .editor
                    .colour
                    .edit
                    .replace_text(String::new());
            },
        ));
    }
    let mut swatches = row().w_full().gap(6.0).flex_wrap();
    for swatch in SWATCHES {
        let code = format!("#{swatch:06x}");
        let chosen = core.colour == code;
        swatches = swatches.child(
            rune::el()
                .key(format!("profile-editor/swatch/{swatch:06x}"))
                .role("button")
                .label(code.as_str())
                .focusable(true)
                .size(26.0, 26.0)
                .radius(6.0)
                .fill(rgb(swatch))
                .border(if chosen { 2.0 } else { 0.0 }, look.text)
                .on_press(move |w: &mut Window| {
                    w.areas
                        .profile
                        .editor
                        .colour
                        .edit
                        .replace_text(code.clone());
                }),
        );
    }
    let mut content = col()
        .w_full()
        .padding(10.0)
        .gap(8.0)
        .radius(8.0)
        .fill(look.sidebar)
        .child(text(tr("Banner color")).font(type_::NAME).color(look.text))
        .child(controls);
    if wrong {
        content = content.child(
            text(tr("Not a colour"))
                .font(type_::SMALL)
                .color(look.danger),
        );
    }
    content.child(swatches)
}

/// The form of the profile being edited: its display name or server
/// nickname, pronouns, avatar, banner, theme and About Me.
fn fields(w: &Window, core: &ProfileEditor) -> El {
    let look = &w.look;
    let ui = &w.areas.profile.editor;
    let main = core.main();
    let ready = !core.loading() && !core.saving;
    let mut parts: Vec<El> = Vec::new();
    if core.loading() {
        parts.push(form::note(
            look,
            if main {
                tr("Loading your profile...")
            } else {
                tr("Loading your profile in this server...")
            },
        ));
    }
    if !main && !core.nitro() {
        parts.push(super::card::nitro_offer(w, core));
    }
    // The main profile's name is a display name, a server's a nickname that
    // goes by the display name while empty.
    let own = core.profile.as_ref().map(|profile| &profile.fallback);
    let (name_head, name_hint) = if main {
        (
            tr("Display name"),
            own.map_or("", |own| own.handle.as_str()),
        )
    } else {
        (
            tr("Server nickname"),
            own.map_or("", |own| own.name.as_str()),
        )
    };
    let may_name = core.may_write(ProfileText::Name);
    let mut name = vec![text_field(
        look,
        &ui.name.edit,
        "profile-editor/name",
        name_head,
        name_hint,
        |w| &mut w.areas.profile.editor.name.edit,
        ready && may_name,
    )];
    if !may_name && !core.loading() {
        name.push(form::note(
            look,
            tr("You can't change your nickname in this server."),
        ));
    }
    name.extend(too_long(core, ProfileText::Name).map(|words| form::error(look, &words)));
    parts.push(section(look, name_head, false, name));
    let pronoun_hint = own
        .map(|own| own.pronouns.as_str())
        .filter(|pronouns| !pronouns.is_empty())
        .unwrap_or(tr("Add your pronouns"));
    let mut pronouns = vec![text_field(
        look,
        &ui.pronouns.edit,
        "profile-editor/pronouns",
        tr("Pronouns"),
        pronoun_hint,
        |w| &mut w.areas.profile.editor.pronouns.edit,
        ready,
    )];
    pronouns.extend(too_long(core, ProfileText::Pronouns).map(|words| form::error(look, &words)));
    parts.push(section(look, tr("Pronouns"), false, pronouns));
    parts.push(section(
        look,
        if main {
            tr("Avatar")
        } else {
            tr("Server avatar")
        },
        !core.may_picture(ProfilePicture::Avatar) && !core.loading(),
        vec![picture_buttons(w, core, ProfilePicture::Avatar, ready)],
    ));
    // Without Nitro the main profile's banner is a colour; the picture is
    // Nitro's, offered below it.
    let mut banner = Vec::new();
    if core.may_write(ProfileText::Colour) {
        banner.push(banner_colour(w, core, ui));
    }
    banner.push(picture_buttons(w, core, ProfilePicture::Banner, ready));
    parts.push(section(
        look,
        if main {
            tr("Banner")
        } else {
            tr("Server banner")
        },
        !core.may_picture(ProfilePicture::Banner) && !core.loading(),
        banner,
    ));
    if main {
        parts.push(theme_section(w, core, ui));
    }
    let may_bio = core.may_write(ProfileText::Bio);
    parts.push(section(
        look,
        tr("About me"),
        !may_bio && !core.loading(),
        vec![bio_field(w, core, ready && may_bio)],
    ));
    if main {
        parts.push(form::note(
            look,
            tr("Your display name style, server tag, profile effect and avatar decoration are on your profile card, under Edit Profile."),
        ));
    }
    if let Some(error) = &core.error {
        parts.push(form::error(look, error));
    }
    parts
        .into_iter()
        .fold(col().w_full().gap(16.0), |page, part| page.child(part))
}

/// The theme's two colours, as codes, or Nitro's offer where it's locked.
fn theme_section(w: &Window, core: &ProfileEditor, ui: &EditorUi) -> El {
    let look = &w.look;
    let locked = !core.may_write(ProfileText::ThemeTop) && !core.loading();
    let body = if locked {
        let label = if core.upgrade() {
            tr("Upgrade Nitro")
        } else {
            tr("Unlock with Nitro")
        };
        small_button(
            look,
            "profile-editor/theme-nitro",
            label,
            Kind::Primary,
            |w| w.dispatch(Action::Place(PlaceAction::UnlockNitro)),
        )
    } else {
        let handle = |edit: &rune::TextEdit,
                      key: &'static str,
                      label: &str,
                      find: fn(&mut Window) -> &mut rune::TextEdit| {
            let swatch = parse_colour(&edit.text).map_or(look.raised, rgb);
            col()
                .gap(6.0)
                .child(text(label).font(type_::SMALL).color(look.muted))
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .child(
                            rune::el()
                                .size(24.0, 24.0)
                                .radius(7.0)
                                .border(2.0, rgb(0xffffff))
                                .fill(swatch),
                        )
                        .child(form::field(look, edit, key, label, "#rrggbb", find).w(120.0)),
                )
        };
        row()
            .gap(24.0)
            .child(handle(
                &ui.top.edit,
                "profile-editor/theme-top",
                tr("Primary"),
                |w| &mut w.areas.profile.editor.top.edit,
            ))
            .child(handle(
                &ui.bottom.edit,
                "profile-editor/theme-bottom",
                tr("Accent"),
                |w| &mut w.areas.profile.editor.bottom.edit,
            ))
    };
    section(look, tr("Profile theme"), locked, vec![body])
}

/// A single-line text field, locked while it can't be changed.
pub(super) fn text_field(
    look: &Look,
    edit: &rune::TextEdit,
    key: &str,
    label: &str,
    hint: &str,
    find: fn(&mut Window) -> &mut rune::TextEdit,
    enabled: bool,
) -> El {
    let field = form::field(look, edit, key, label, hint, find);
    if enabled {
        field
    } else {
        field.focusable(false)
    }
}

/// About Me's box, with how many characters are left.
pub(super) fn bio_field(w: &Window, core: &ProfileEditor, enabled: bool) -> El {
    let look = &w.look;
    let ui = &w.areas.profile.editor;
    let main = core.main();
    let left = BIO_LIMIT as i64 - core.bio.chars().count() as i64;
    let hint = if main {
        tr("Tell everyone a bit about yourself")
    } else {
        tr("Tell this server a bit about yourself")
    };
    let mut field = text_input(&ui.bio.edit, type_::BODY)
        .key("profile-editor/bio")
        .label(tr("About me"))
        .placeholder(hint, look.faint)
        .color(look.text)
        .w_full()
        .min_h(96.0)
        .padding(12.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.areas.profile.editor.bio.edit);
    if !enabled {
        field = field.focusable(false);
    }
    col()
        .w_full()
        .gap(4.0)
        .child(field)
        .child(
            text(left.to_string())
                .font(type_::SMALL)
                .color(if left < 0 { look.danger } else { look.muted }),
        )
        .child(
            super::too_long(core, ProfileText::Bio)
                .map_or_else(|| rune::el().h(0.0), |words| form::error(look, &words)),
        )
}

fn undo(w: &mut Window) {
    w.dispatch(Action::Place(PlaceAction::UndoProfileEdits));
}

fn save(w: &mut Window) {
    w.dispatch(Action::Place(PlaceAction::SaveProfile));
}

/// The bar that asks to save, once something changed.
pub(super) fn bar(w: &Window, key: &str) -> Option<El> {
    let core = core(w)?;
    if core.change().is_none() && !core.saving {
        return None;
    }
    let ready = !core.loading() && !core.saving;
    let may_save =
        ready && core.reading.is_none() && core.too_long().is_none() && core.accent().is_ok();
    Some(unsaved_bar(
        &w.look,
        key,
        core.saving,
        ready,
        may_save,
        undo,
        save,
    ))
}

/// Settings' Profiles page: the tabs, over the form and its preview.
pub fn page(w: &Window) -> El {
    let look = &w.look;
    let tab = shown(w);
    let tabs = row()
        .gap(24.0)
        .child(tab_head(w, tr("Main Profile"), Tab::Main, tab))
        .child(tab_head(w, tr("Per-server Profiles"), Tab::Servers, tab));
    let mut page = col()
        .w_full()
        .gap(16.0)
        .child(tabs)
        .child(icebreak_rune_kit::widgets::line(look));
    if tab == Tab::Servers {
        page = page.child(server_choice(w));
    }
    match page_editor(w) {
        Some(core) => {
            let preview = col()
                .gap(8.0)
                .child(form::heading(look, tr("PREVIEW")))
                .child(preview(w, core, PREVIEW));
            page = page.child(
                row()
                    .w_full()
                    .gap(32.0)
                    .items_start()
                    .child(col().grow(1.0).min_w(0.0).child(fields(w, core)))
                    .child(preview),
            );
            if let Some(bar) = bar(w, "profiles/bar") {
                page = page.child(bar);
            }
        }
        None if tab == Tab::Servers => {
            page = page.child(form::note(
                look,
                tr("Choose a server to change your nickname, avatar, banner and About Me there. What you leave alone stays as your main profile has it."),
            ));
        }
        None => page = page.child(form::note(look, tr("Loading your profile..."))),
    }
    page
}
