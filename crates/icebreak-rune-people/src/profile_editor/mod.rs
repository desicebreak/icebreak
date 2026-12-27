//! The editor of this account's Discord profile, as Discord's client has
//! it in two places: the card over the window (Edit Profile), with what the
//! profile wears down its left, and Settings' Profiles page, a form with
//! the card it makes beside it. The core's `ProfileEditor` says what may be
//! changed and keeps what is written; this keeps the fields being typed in,
//! and what is open on the card. See "Editing one's profile" in
//! docs/discord/people.md.

mod actions;
mod card;
mod form;
mod pages;
mod servers;
mod styles;
mod tags;

use icebreak_app_state::{Action, PlaceAction, ProfileEditor, ProfileText};
use icebreak_protocol::chat::ProfilePicture;
use icebreak_text::i18n::{self, tr};
use rune::El;

pub use form::{PREVIEW, page};

pub use icebreak_rune_kit::ui::profile_editor::EditorUi;
pub use icebreak_rune_kit::ui::profile_editor::Pop;
pub use icebreak_rune_kit::ui::profile_editor::Tab;
use icebreak_rune_kit::{look::type_, window::Window};

/// The core's editor, if it has one open.
fn core(w: &Window) -> Option<&ProfileEditor> {
    w.client.state().profile_editor.as_ref()
}

/// The page's editor in the core, if it has one open.
pub fn page_editor(w: &Window) -> Option<&ProfileEditor> {
    core(w).filter(|core| core.page)
}

/// Whether leaving the page's editor would lose what was written, or what's
/// being saved.
pub fn unsaved(w: &Window) -> bool {
    page_editor(w).is_some_and(|core| core.change().is_some() || core.saving)
}

const FIELDS: [ProfileText; 6] = [
    ProfileText::Name,
    ProfileText::Pronouns,
    ProfileText::Bio,
    ProfileText::Colour,
    ProfileText::ThemeTop,
    ProfileText::ThemeBottom,
];

fn written(core: &ProfileEditor, field: ProfileText) -> &str {
    match field {
        ProfileText::Name => &core.name,
        ProfileText::Pronouns => &core.pronouns,
        ProfileText::Bio => &core.bio,
        ProfileText::Colour => &core.colour,
        ProfileText::ThemeTop => &core.theme_top,
        ProfileText::ThemeBottom => &core.theme_bottom,
    }
}

/// Keeps the typed fields and the core's editor in step, asks for the
/// pictures it shows, and follows Settings' page in and out. True when
/// something changed.
pub fn sync(w: &mut Window) -> bool {
    let mut changed = follow_page(w);
    changed |= crate::name_style::sync(w);
    let Some(core) = core(w) else {
        let ui = &mut w.areas.profile.editor;
        for field in FIELDS {
            ui.field(field).clear();
        }
        if ui.style.is_some() || ui.pop.is_some() || ui.colour_open {
            ui.style = None;
            ui.stop();
            changed = true;
        }
        ui.asked = (0, false);
        return changed;
    };
    // What the core holds, then what was typed.
    let held: Vec<(ProfileText, String)> = FIELDS
        .iter()
        .map(|&field| (field, written(core, field).to_owned()))
        .collect();
    let loaded = core.profile.is_some();
    let version = w.client.state().profile_editor_changes;
    let mut told = Vec::new();
    for (field, core_text) in held {
        let before = w.areas.profile.editor.field(field).edit.text.clone();
        if let Some(text) = w.areas.profile.editor.field(field).follow(&core_text) {
            told.push((field, text));
        } else if w.areas.profile.editor.field(field).edit.text != before {
            changed = true;
        }
    }
    for (field, text) in told {
        w.dispatch(Action::Place(PlaceAction::WriteProfile { field, text }));
        changed = true;
    }
    if w.areas.profile.editor.asked != (version, loaded) {
        w.areas.profile.editor.asked = (version, loaded);
        let wanted = pictures(w);
        let urls = w.missing(wanted.iter().map(String::as_str));
        w.load(urls);
    }
    changed
}

/// The addresses of the pictures the editor shows.
fn pictures(w: &Window) -> Vec<String> {
    let Some(core) = core(w) else {
        return Vec::new();
    };
    let Some(profile) = core.profile.as_ref() else {
        return Vec::new();
    };
    let own = &profile.fallback;
    [
        profile.avatar.as_deref(),
        profile.banner.as_deref(),
        own.avatar.as_deref(),
        own.banner.as_deref(),
        own.server_icon.as_deref(),
    ]
    .into_iter()
    .flatten()
    .map(str::to_owned)
    .chain(crate::profile_tabs::pictures(own).map(str::to_owned))
    .chain(own.badges.iter().map(|badge| badge.icon.clone()))
    .collect()
}

/// Entering Settings' Profiles opens the main profile's editor; leaving it
/// closes the editor it opened.
fn follow_page(w: &mut Window) -> bool {
    let here =
        w.settings.open && w.settings.section == icebreak_rune_kit::ui::settings::Section::Profiles;
    let ui = &mut w.areas.profile.editor;
    if here == ui.here {
        return false;
    }
    ui.here = here;
    ui.stop();
    if here {
        match page_editor(w) {
            Some(core) => {
                let tab = if core.main() { Tab::Main } else { Tab::Servers };
                w.areas.profile.editor.tab = tab;
            }
            None => {
                w.areas.profile.editor.tab = Tab::Main;
                w.dispatch(Action::Place(PlaceAction::EditProfileInSettings));
            }
        }
    } else {
        if page_editor(w).is_some() {
            w.dispatch(Action::Place(PlaceAction::CloseProfileEditor));
        }
        w.areas.profile.editor = EditorUi::default();
    }
    true
}

/// Escape ends what is open on the card, then the card.
pub fn escape(w: &mut Window) -> bool {
    if crate::name_style::escape(w) {
        return true;
    }
    let ui = &mut w.areas.profile.editor;
    if ui.pop.is_some() || ui.colour_open || ui.choosing {
        ui.stop();
        return true;
    }
    if core(w).is_some_and(|core| !core.page) {
        w.dispatch(Action::Place(PlaceAction::CloseProfileEditor));
        return true;
    }
    false
}

/// The card, and the name style's window over it.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    out.extend(card::view(w));
    out.extend(crate::name_style::window(w));
}

pub trait WindowProfileEditor {
    /// The system's file dialog for the avatar or banner; what's chosen
    /// goes to the editor through the pump.
    fn pick_profile_picture(&mut self, kind: ProfilePicture);
}

impl WindowProfileEditor for Window {
    fn pick_profile_picture(&mut self, kind: ProfilePicture) {
        self.ask(icebreak_rune_kit::dialogs::Ask::ProfilePicture(kind));
    }
}

/// The words that say a text is too long, if it is.
fn too_long(core: &ProfileEditor, field: ProfileText) -> Option<String> {
    use icebreak_app_state::{BIO_LIMIT, NAME_LIMIT, PRONOUNS_LIMIT};
    (core.too_long() == Some(field)).then(|| match field {
        ProfileText::Name if core.main() => i18n::fill(
            tr("A display name can be up to {} characters."),
            &[&NAME_LIMIT],
        ),
        ProfileText::Name => {
            i18n::fill(tr("A nickname can be up to {} characters."), &[&NAME_LIMIT])
        }
        ProfileText::Pronouns => i18n::fill(
            tr("Pronouns can be up to {} characters."),
            &[&PRONOUNS_LIMIT],
        ),
        _ => i18n::fill(tr("The bio can be up to {} characters."), &[&BIO_LIMIT]),
    })
}

/// The banner colours offered without typing.
const SWATCHES: [u32; 9] = [
    0x5865f2, 0x3ba55d, 0xfaa61a, 0xed4245, 0xeb459e, 0x1abc9c, 0x9b59b6, 0x607d8b, 0x2c2f33,
];

/// A banner colour's code as 0xRRGGBB, if it's one.
pub(super) fn parse_colour(code: &str) -> Option<u32> {
    icebreak_app_state::parse_colour(code).ok().flatten()
}

/// A picture of the card as it would be saved: a new one's preview, what
/// Discord has, or what goes by where there is neither.
fn picture(
    w: &Window,
    core: &ProfileEditor,
    kind: ProfilePicture,
    side: (f32, f32),
    radius: f32,
) -> Option<El> {
    let (kept, new) = core.picture(kind);
    if let Some(new) = new {
        let fill = icebreak_rune_kit::pictures::image_fit(new, rune::SurfaceFit::Fill)?;
        return Some(fill.size(side.0, side.1).radius(radius));
    }
    let own = core.profile.as_ref().map(|profile| &profile.fallback);
    let address = kept.or_else(|| {
        // Reset goes by the fallback's, as the card would.
        own.and_then(|own| match kind {
            ProfilePicture::Avatar => own.avatar.as_deref(),
            ProfilePicture::Banner => own.banner.as_deref(),
        })
    })?;
    let picture = w.client.state().pictures.get(address)?;
    let fill = icebreak_rune_kit::pictures::image_fit(picture, rune::SurfaceFit::Fill)?;
    Some(fill.size(side.0, side.1).radius(radius))
}

/// The card the profile would have once saved, in short: the banner with
/// the avatar over it, the name, the pronouns and the bio. It takes no
/// presses.
pub(super) fn preview(w: &Window, core: &ProfileEditor, width: f32) -> El {
    use rune::{col, el, text};
    let look = &w.look;
    let own = core.profile.as_ref().map(|profile| &profile.fallback);
    let said = |written: &str, fallback: Option<&String>| {
        let written = written.trim();
        if written.is_empty() {
            fallback.cloned().unwrap_or_default()
        } else {
            written.to_owned()
        }
    };
    let name = said(&core.name, own.map(|own| &own.name));
    let pronouns = said(&core.pronouns, own.map(|own| &own.pronouns));
    let bio = said(&core.bio, own.map(|own| &own.bio));
    let accent = core
        .accent()
        .ok()
        .flatten()
        .or_else(|| core.profile.as_ref().and_then(|profile| profile.accent))
        .or_else(|| own.and_then(|own| own.accent));
    let avatar = core
        .profile
        .as_ref()
        .and_then(|profile| profile.avatar.as_deref())
        .or_else(|| own.and_then(|own| own.avatar.as_deref()));
    let ground = w.banner_ground(core.theme().ok().flatten(), accent, avatar);
    let banner = picture(w, core, ProfilePicture::Banner, (width, 84.0), 0.0)
        .unwrap_or_else(|| el().w_full().h(84.0).fill(ground));
    let avatar = picture(w, core, ProfilePicture::Avatar, (72.0, 72.0), 36.0)
        .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, &name, 72.0));
    let styled = core.name_style();
    let font = styled.map_or(11, |style| style.font);
    let name_ink = styled
        .and_then(|style| style.colors().first().copied())
        .map_or(look.text, |color| look.name(color, look.sidebar));
    let mut details = col().w_full().padding(16.0).pt(44.0).gap(6.0).child(
        icebreak_rune_kit::fonts::name_text(font, &name, type_::TITLE)
            .color(name_ink)
            .wrap(),
    );
    if let Some(handle) = own.map(|own| own.handle.as_str()).filter(|h| !h.is_empty()) {
        details = details.child(
            text(handle.to_owned())
                .font(type_::SMALL)
                .color(look.secondary),
        );
    }
    if !pronouns.is_empty() {
        details = details.child(text(pronouns).font(type_::SMALL).color(look.secondary));
    }
    if !bio.is_empty() {
        details = details.child(
            text(crate::timestamps::render_timestamps(&bio))
                .font(type_::ROW)
                .color(look.text)
                .wrap(),
        );
    }
    col()
        .key("profile-editor/preview")
        .w(width)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(
            el().w_full()
                .child(banner)
                .child(el().absolute(16.0, 48.0).child(avatar)),
        )
        .child(details)
}

/// A server's Discord id, from Icebreak's id for it.
fn server_id(id: &str) -> &str {
    id.rsplit(':').next().unwrap_or(id)
}
