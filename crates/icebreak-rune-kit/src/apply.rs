//! Settings' choices that the window applies to Rune or the desktop: the text
//! size in chat, the font files and how glyphs are smoothed, how animated
//! pictures play, the icons, and whether typing is shared. `layout.toml`
//! holds them under the keys the iced window reads (`prefs/applied.rs`).
//!
//! Each is applied when the file's revision moves (a setting changed), once
//! each, and again only for what differs from what was last applied, never
//! per frame: `Window::poll` runs [`Window::sync_prefs`], which is one
//! comparison while nothing changed. The start (`lib.rs`) applies the ones
//! Rune only takes when the app is made (the smoothing, the wheel's line).

use std::sync::Arc;

use icebreak_protocol::desktop::{IconChoice, IconTarget};
use rune::{FontSmoothing, Tx};

use crate::{
    look::{Chat, Look},
    pictures::Moving,
    prefs::{Prefs, applied::Animate},
    pump::Inbound,
    window::Window,
};

/// Rune's sans family, which the font slot goes back to when no file is
/// chosen and falls through to for the glyphs a file lacks; and its mono.
const SANS: &str = crate::fonts::SANS;
const MONO: &str = "ui-monospace";
/// The most font files loaded at once, as the iced window's.
const MOST_FONTS: usize = 64;
/// Rune takes no blob over this size.
const LARGEST_FONT: u64 = 64 << 20;
/// Points one wheel notch scrolls where the desktop says nothing: Rune's own
/// default on Linux and macOS. Windows asks the system, which isn't known
/// here, so a speed other than 100% starts from this there.
const WHEEL_LINE: f32 = if cfg!(target_os = "linux") {
    120.0
} else {
    40.0
};

/// What the window last told Rune and the desktop.
pub struct Applied {
    /// The prefs revision looked at; none until the first look.
    revision: Option<u64>,
    chat: Chat,
    /// The font files asked for, and which load the answer is for.
    fonts: Option<Vec<String>>,
    font_load: u64,
    /// The sans family list the font slot holds: Rune's own until files load.
    sans: String,
    smoothing: FontSmoothing,
    app_icon: IconChoice,
    tray: (IconTarget, IconChoice),
    /// Whether pictures were last asked to hold still.
    still: Option<bool>,
    /// What Settings says of motion, read once per change: the person's
    /// choice, and whether the desktop's decides.
    reduce_motion: bool,
    sync_motion: bool,
    animate: Animate,
}

impl Applied {
    /// What the start has applied already, from `prefs`.
    pub fn at_start(prefs: &Prefs) -> Self {
        let (target, tray) = prefs.tray_artwork();
        Self {
            revision: None,
            chat: Chat::new(prefs.chat_text_px()),
            fonts: None,
            font_load: 0,
            sans: SANS.to_owned(),
            smoothing: prefs.font_smoothing(),
            app_icon: prefs.application_icon.clone(),
            tray: (target, tray.clone()),
            still: None,
            reduce_motion: false,
            sync_motion: false,
            animate: Animate::default(),
        }
    }

    pub fn chat(&self) -> Chat {
        self.chat
    }
}

/// How a start asks Rune to scroll: the line the wheel moves, if the speed
/// isn't the desktop's own. `wheel_line` has no `Tx` form, so a change shows
/// from the next start.
pub fn wheel_line(prefs: &Prefs) -> Option<f32> {
    let speed = prefs.scroll_speed();
    (speed != 100).then(|| WHEEL_LINE * f32::from(speed) / 100.0)
}

/// A font file read off the window's thread: its path, and its bytes or why
/// not.
pub type FontFile = (String, Result<Arc<[u8]>, String>);

impl Window {
    /// Applies what changed in Settings since it was last looked at, and
    /// notes the text size onto the look (which a theme's own colours
    /// replace). True when the view has something new to show.
    pub fn sync_prefs(&mut self, tx: &mut Tx) -> bool {
        let mut changed = false;
        let chat = self.shown_chat(self.applied.chat);
        if self.look.size != chat {
            self.look.size = chat;
            changed = true;
        }
        let revision = self.prefs.revision();
        if self.applied.revision == Some(revision) {
            return changed;
        }
        self.prefs.refresh();
        let chat = Chat::new(self.prefs.chat_text_px());
        if chat != self.applied.chat {
            self.applied.chat = chat;
            self.look.size = self.shown_chat(chat);
            changed = true;
        }
        self.client.share_typing = self.prefs.flag("share_typing", true);
        crate::pictures::set_playing(&self.prefs);
        self.apply_motion(tx);
        // Turned on, it takes the theme's own colours again from the start.
        if crate::contrast::set(self.prefs.flag(crate::contrast::KEY, true)) {
            self.look = Look {
                size: self.look.size,
                ..crate::ui::settings::theme_look(&self.prefs, self.client.root())
            };
            changed = true;
        }
        self.client.app.finds_invites = self
            .prefs
            .link_previews
            .then_some(crate::discord::invite_codes);
        self.apply_smoothing(tx);
        self.apply_icons();
        if !self.apply_fonts(tx) {
            // Not ready to load files yet: look again next time.
            return changed;
        }
        self.applied.revision = Some(revision);
        changed
    }

    /// Whether motion is reduced: the desktop's wish while Settings follows
    /// it, the person's choice otherwise.
    pub fn motion_reduced(&self) -> bool {
        if self.applied.sync_motion {
            self.around.reduced_motion()
        } else {
            self.applied.reduce_motion
        }
    }

    /// Whether animated pictures hold their first frame at rest: motion is
    /// reduced, they were turned off, or only the one under the pointer moves.
    pub fn pictures_still(&self) -> bool {
        self.motion_reduced() || matches!(self.applied.animate, Animate::Never | Animate::Hover)
    }

    /// Whether the window has its animated pictures held just now.
    pub fn pictures_held(&self) -> bool {
        self.applied.still == Some(true)
    }

    fn apply_motion(&mut self, tx: &mut Tx) {
        self.applied.reduce_motion = self.prefs.flag("reduce_motion", false);
        // A phone's or tablet's own setting is followed until turned off.
        self.applied.sync_motion = self.prefs.flag("sync_reduced_motion", self.touch());
        self.applied.animate = self.prefs.animate();
        self.sync_images(tx);
    }

    /// Holds the animated pictures, or lets them play: still while motion is
    /// reduced or they're off, and under "while Icebreak is focused" only
    /// with the focus. Called as the window gains or loses it too.
    pub fn sync_images(&mut self, tx: &mut Tx) {
        let unfocused = self.applied.animate == Animate::Focused && !self.around.focused;
        let hold = self.pictures_still() || unfocused;
        let hovered = !self.motion_reduced() && self.applied.animate == Animate::Hover;
        crate::pictures::set_moving(match (hovered, hold) {
            (true, _) => Moving::Hovered,
            (false, true) => Moving::None,
            (false, false) => Moving::All,
        });
        if crate::pictures::ticks() {
            crate::pictures::wake(tx);
        }
        if self.applied.still != Some(hold) {
            self.applied.still = Some(hold);
            tx.set_animated_images_paused(hold);
        }
    }

    fn apply_smoothing(&mut self, tx: &mut Tx) {
        let mode = self.prefs.font_smoothing();
        if mode != self.applied.smoothing {
            self.applied.smoothing = mode;
            tx.set_font_smoothing(mode);
        }
    }

    fn apply_icons(&mut self) {
        let icon = &self.prefs.application_icon;
        if *icon != self.applied.app_icon {
            self.applied.app_icon = icon.clone();
            // Rune puts it on the windows opened after this one.
            if let Some(png) = self
                .around
                .desktop()
                .window_icon_png(self.client.root(), icon)
                && let Err(error) = rune::set_app_icon(png)
            {
                tracing::debug!(%error, "could not set the application icon");
            }
        }
        let (target, choice) = self.prefs.tray_artwork();
        if (target, choice) != (self.applied.tray.0, &self.applied.tray.1) {
            self.applied.tray = (target, choice.clone());
            self.around
                .set_tray_icon(self.client.root(), target, choice);
        }
    }

    /// Reads the font files chosen when they differ from the ones loaded.
    /// False when the window can't start a load yet.
    fn apply_fonts(&mut self, tx: &mut Tx) -> bool {
        let files = self.prefs.font_files();
        if self.applied.fonts.as_ref() == Some(&files) {
            return true;
        }
        if files.is_empty() {
            self.applied.fonts = Some(files);
            self.applied.font_load += 1;
            self.use_sans(SANS.to_owned(), tx);
            return true;
        }
        let Some(send) = self.pump.sender() else {
            return false;
        };
        self.applied.fonts = Some(files.clone());
        self.applied.font_load += 1;
        let load = self.applied.font_load;
        let spawned = std::thread::Builder::new()
            .name("fonts".into())
            .spawn(move || send(Inbound::Fonts(load, read_fonts(files))));
        if let Err(error) = spawned {
            tracing::warn!(%error, "could not start loading the font files");
        }
        true
    }

    /// The files read: registers them with Rune's text system and puts them
    /// in front of its sans family, or notes which weren't fonts. An answer
    /// to an older choice is dropped.
    pub fn fonts_loaded(&mut self, load: u64, files: Vec<FontFile>, tx: &mut Tx) {
        if load != self.applied.font_load {
            return;
        }
        let mut families: Vec<String> = Vec::new();
        let mut failed = Vec::new();
        for (path, bytes) in files {
            let name = std::path::Path::new(&path)
                .file_name()
                .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned());
            match bytes {
                Err(error) => failed.push(format!("{name}: {error}")),
                Ok(bytes) => {
                    let added = tx.add_font(bytes);
                    if added.is_empty() {
                        failed.push(format!("{name}: not a font Icebreak can use."));
                    }
                    for family in added {
                        if !families.contains(&family) {
                            families.push(family);
                        }
                    }
                }
            }
        }
        let note = match failed.as_slice() {
            [] => None,
            [one] => Some(one.clone()),
            [first, rest @ ..] => Some(format!("{first} And {} more weren't loaded.", rest.len())),
        };
        if let Some(note) = note {
            self.areas.themes.note = Some((note, true));
        }
        self.use_sans(sans_list(&families), tx);
    }

    /// Puts `sans` behind Rune's sans slot, if it isn't there.
    fn use_sans(&mut self, sans: String, tx: &mut Tx) {
        if self.applied.sans != sans {
            tx.set_font_families(sans.as_str(), MONO);
            self.applied.sans = sans;
        }
    }

    /// The smoothing last asked of Rune.
    pub fn smoothing(&self) -> FontSmoothing {
        self.applied.smoothing
    }

    /// The family list the sans slot holds.
    pub fn sans_slot(&self) -> &str {
        &self.applied.sans
    }
}

/// The sans family list for `families`: each quoted, then Rune's own for the
/// glyphs they lack.
fn sans_list(families: &[String]) -> String {
    let mut list = String::new();
    for family in families {
        list.push('"');
        list.extend(family.chars().filter(|c| *c != '"'));
        list.push_str("\", ");
    }
    list.push_str(SANS);
    list
}

/// Reads `files` (at most [`MOST_FONTS`]) on the thread it runs on.
fn read_fonts(files: Vec<String>) -> Vec<FontFile> {
    files
        .into_iter()
        .take(MOST_FONTS)
        .map(|path| {
            let read = std::fs::metadata(&path)
                .map_err(|error| error.to_string())
                .and_then(|meta| {
                    if meta.len() > LARGEST_FONT {
                        Err("larger than 64 MiB.".to_owned())
                    } else {
                        std::fs::read(&path).map_err(|error| error.to_string())
                    }
                })
                .map(Arc::<[u8]>::from);
            (path, read)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sans_list_quotes_each_family_and_ends_in_runes_own() {
        assert_eq!(sans_list(&[]), "DM Sans");
        assert_eq!(
            sans_list(&["Fira Sans".into(), "Fi\"ra".into()]),
            "\"Fira Sans\", \"Fira\", DM Sans"
        );
    }

    #[test]
    fn a_speed_of_100_leaves_the_wheel_to_the_desktop() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = Prefs::load(dir.path());
        assert_eq!(wheel_line(&prefs), None);
    }

    #[test]
    fn an_unreadable_file_says_why() {
        let read = read_fonts(vec!["/no/such/font.ttf".into()]);
        assert!(read[0].1.is_err());
    }
}
