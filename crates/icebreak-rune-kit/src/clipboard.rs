//! What Ctrl+V in the composer finds on the clipboard, and a picture's copy,
//! through Rune's clipboard (data-control or the window's data device on
//! Wayland, X11 selections, the registered formats on Windows, the
//! pasteboard on macOS and iOS, `ClipboardManager` on Android): files copied
//! in a file manager, a picture copied from a browser or a screenshot tool,
//! or else text, which the composer pastes itself.
//!
//! A picture keeps the bytes it was copied as, PNG, GIF, WebP or JPEG, so a
//! GIF stays animated; a picture offered only as pixels (a Windows bitmap)
//! comes as the PNG Rune makes of it.

use icebreak_media::decoders::decode_picture;
use std::path::PathBuf;

use icebreak_text::paste_link;
use rune::{ClipboardContent, ClipboardImage, TextEdit, Tx};

use crate::{pump::Inbound, uploads::Place, window::Window};

/// Picture types Discord shows inline, best first, with their extensions.
const PICTURES: [(&str, &str); 4] = [
    ("image/png", "png"),
    ("image/gif", "gif"),
    ("image/webp", "webp"),
    ("image/jpeg", "jpg"),
];

/// The clipboard's lists of copied files.
const FILE_LISTS: [&str; 2] = ["text/uri-list", "x-special/gnome-copied-files"];

/// The largest picture Copy decodes, on a side.
const COPY_LIMIT: u32 = 8192;

/// Looks at what the clipboard offers and, when it isn't text alone,
/// reads it: the files or the picture go on to `place`'s composer.
pub fn read_paste(place: Place, tx: &mut Tx) {
    tx.clipboard_formats(move |_: &mut Window, formats: Vec<String>, tx: &mut Tx| {
        if worth_reading(&formats) {
            tx.read_clipboard(move |w: &mut Window, content, tx| {
                w.pasted(place, &formats, content, tx);
            });
        }
    });
}

impl Window {
    fn pasted(&self, place: Place, formats: &[String], content: &ClipboardContent, tx: &mut Tx) {
        let files = content.files();
        if !files.is_empty() {
            self.attach_files_found(place, files.to_vec());
            return;
        }
        if let Some(&(mime, extension)) = PICTURES.iter().find(|(mime, _)| {
            formats
                .iter()
                .any(|format| format.eq_ignore_ascii_case(mime))
        }) {
            tx.read_clipboard_format(mime, move |w: &mut Window, bytes, _| {
                if let Some(bytes) = bytes {
                    w.attach_bytes(place, extension, bytes);
                }
            });
        } else if let Some(image) = content.image() {
            self.attach_bytes(place, "png", Png(image.clone()));
        }
    }

    /// Files copied in a file manager: the ones that exist go on, checked off
    /// the window's thread, where a mounted file system may be slow.
    fn attach_files_found(&self, place: Place, files: Vec<PathBuf>) {
        let Some(send) = self.pump.sender() else {
            return;
        };
        self.client.runtime().handle().spawn_blocking(move || {
            let files: Vec<PathBuf> = files.into_iter().filter(|path| path.is_file()).collect();
            if !files.is_empty() {
                send(Inbound::Attached(place, files));
            }
        });
    }

    /// A picture's file contents, saved to a file of its own and attached.
    fn attach_bytes(
        &self,
        place: Place,
        extension: &str,
        bytes: impl AsRef<[u8]> + Send + 'static,
    ) {
        let Some(send) = self.pump.sender() else {
            return;
        };
        let staging = self.dialogs.staging.clone();
        let name = format!("image.{extension}");
        self.client.runtime().handle().spawn_blocking(move || {
            match staging.save(&name, bytes.as_ref()) {
                Ok(path) => send(Inbound::Attached(place, vec![path])),
                Err(error) => tracing::warn!(%error, "could not save a pasted picture"),
            }
        });
    }

    /// Puts a picture, as it was downloaded, on the clipboard: its first
    /// frame as a PNG, made off the window's thread.
    pub fn copy_picture(&self, file: Vec<u8>) {
        let Some(send) = self.pump.sender() else {
            return;
        };
        self.client
            .runtime()
            .handle()
            .spawn_blocking(move || match png_of(&file) {
                Some(image) => send(Inbound::CopyPicture(image)),
                None => tracing::warn!("could not copy a picture"),
            });
    }
}

/// Whether a paste may hold files or a picture rather than text alone: a
/// file list or an image is offered, or no text is (a bitmap copied on
/// Windows names no format Rune lists). Plain text is left to the composer.
fn worth_reading(formats: &[String]) -> bool {
    let offers = |wanted: &str| {
        formats
            .iter()
            .any(|format| format.eq_ignore_ascii_case(wanted))
    };
    let text = formats.iter().any(|format| {
        let format = format.to_ascii_lowercase();
        format.starts_with("text/plain") || matches!(format.as_str(), "utf8_string" | "string")
    });
    FILE_LISTS.iter().any(|list| offers(list))
        || formats.iter().any(|format| {
            format
                .get(..6)
                .is_some_and(|start| start.eq_ignore_ascii_case("image/"))
        })
        || !text
}

/// A paste into a composer with words selected and one web address on the
/// clipboard: the words become `[words](address)`, as in Discord's own
/// composer. One edit, so one undo brings the plain selection back. Returns
/// whether it pasted; otherwise the field pastes as always.
pub fn mask_paste(edit: &mut TextEdit, content: &ClipboardContent) -> bool {
    let Some(masked) = paste_link::mask_selection(edit.selected(), content.text()) else {
        return false;
    };
    edit.paste(&masked);
    true
}

/// The picture as a PNG: as it is when it is one, else its first frame.
fn png_of(file: &[u8]) -> Option<ClipboardImage> {
    if let Some(png) = ClipboardImage::from_png(file) {
        return Some(png);
    }
    let picture = decode_picture(file, COPY_LIMIT, COPY_LIMIT)?;
    ClipboardImage::from_rgba(picture.width, picture.height, &picture.rgba.straight_rgba())
}

/// A clipboard picture's PNG, to save.
struct Png(ClipboardImage);

impl AsRef<[u8]> for Png {
    fn as_ref(&self) -> &[u8] {
        self.0.png()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formats(list: &[&str]) -> Vec<String> {
        list.iter().map(|format| (*format).to_owned()).collect()
    }

    #[test]
    fn plain_text_is_left_to_the_composer() {
        assert!(!worth_reading(&formats(&[
            "text/plain;charset=utf-8",
            "text/html"
        ])));
        assert!(!worth_reading(&formats(&["UTF8_STRING", "STRING"])));
    }

    #[test]
    fn files_pictures_and_bare_bitmaps_are_read() {
        assert!(worth_reading(&formats(&["text/uri-list", "text/plain"])));
        assert!(worth_reading(&formats(&["image/gif", "text/html"])));
        assert!(worth_reading(&formats(&["x-special/gnome-copied-files"])));
        // A Windows bitmap lists no format and no text.
        assert!(worth_reading(&formats(&[])));
    }

    fn pasting(text: &str, from: usize, to: usize, clipboard: &str) -> (TextEdit, bool) {
        let mut edit = TextEdit::new(text);
        edit.set_selection(from, to);
        let pasted = mask_paste(&mut edit, &ClipboardContent::new(clipboard));
        (edit, pasted)
    }

    #[test]
    fn an_address_pasted_over_words_masks_them_and_one_undo_unmasks() {
        let (mut edit, pasted) = pasting("see the docs now", 4, 12, "https://example.com/d");
        assert!(pasted);
        assert_eq!(edit.text, "see [the docs](https://example.com/d) now");
        edit.undo();
        assert_eq!(edit.text, "see the docs now");
    }

    #[test]
    fn other_pastes_are_left_to_the_field() {
        // Nothing selected, text selected but no address, or an address selected.
        for (text, from, to, clipboard) in [
            ("words", 5, 5, "https://example.com"),
            ("words", 0, 5, "more words"),
            ("https://a.example", 0, 17, "https://b.example"),
            ("one\ntwo", 0, 7, "https://example.com"),
        ] {
            let (edit, pasted) = pasting(text, from, to, clipboard);
            assert!(!pasted, "{text:?} over {clipboard:?}");
            assert_eq!(edit.text, text);
        }
    }
    #[test]
    fn a_png_is_copied_as_it_is_and_a_gif_as_its_first_frame() {
        let pixels = [255u8, 128, 0, 255, 0, 128, 255, 255];
        let png = ClipboardImage::from_rgba(2, 1, &pixels).unwrap();
        let again = png_of(png.png()).unwrap();
        assert_eq!(again.png(), png.png());

        // A one-pixel GIF.
        let gif = [
            0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00,
            0x00, 0x00, 0xff, 0xff, 0xff, 0x21, 0xf9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2c,
            0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00,
            0x3b,
        ];
        let first = png_of(&gif).unwrap();
        assert_eq!(first.size(), (1, 1));
    }
}
