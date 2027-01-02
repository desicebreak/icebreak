//! The files that wait over a composer, as cards across its width: each
//! picture at its own shape beside its name, size, controls and alt text.
//! A card with the room names its controls and has a tall field for the
//! text; where several share the row they are columns of smaller ones.

use std::{collections::HashMap, path::PathBuf};

use icebreak_app_state::{
    Action, PickerAction,
    action::{StagedEdit, StagedIn},
};
use icebreak_model::chat::{MAX_DESCRIPTION, Staged, file_size};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, Icon, ScrollSpec, Tx, col, el, row, text, text_input};

use super::{Place, shown::Shown};
use crate::{icons, look::type_, pictures, ui::server_settings::Typed, window::Window};

/// The side previews are decoded to fit.
pub(super) const DECODED: u32 = 240;
/// A card is at least this wide, unless its composer is narrower.
const LEAST: f32 = 340.0;
/// From this width a card names its controls.
const ROOMY: f32 = 760.0;
/// The name and named controls of a roomy card.
const ABOUT: f32 = 380.0;
/// Past this a lone card's text would run in lines too long to read.
const WIDEST: f32 = 1500.0;
const GAP: f32 = 8.0;
/// What shows of the cards before they scroll: two rows and a little of the
/// next, so the messages above keep their room.
const TALLEST: f32 = 216.0;

/// What the cards keep between frames.
#[derive(Default)]
pub struct Tray {
    fields: HashMap<(Place, usize), Fields>,
    /// The file whose name is being written.
    pub renaming: Option<(Place, usize)>,
    /// The picture Preview has open.
    pub shown: Option<Shown>,
    /// How wide each composer's cards were last laid out.
    widths: HashMap<Place, f32>,
}

/// A staged file's fields.
struct Fields {
    path: PathBuf,
    name: Typed,
    description: Typed,
}

impl Place {
    fn within(self) -> StagedIn {
        match self {
            Place::Channel => StagedIn::Channel,
            Place::Aside => StagedIn::Aside,
            Place::First => StagedIn::First,
        }
    }

    /// The message field of its composer.
    fn composer(self) -> &'static str {
        match self {
            Place::Channel => "composer",
            Place::Aside => "aside/composer",
            Place::First => "new-thread/body",
        }
    }
}

impl Window {
    fn staged_at(&self, place: Place) -> &[Staged] {
        let state = self.client.state();
        match place {
            Place::Channel => state.staged(),
            Place::Aside => state.aside_staged(),
            Place::First => state.new_thread().map_or(&[], |form| &form.files),
        }
    }

    /// Tells the core what was typed on the staged files, and shows in their
    /// fields what it has otherwise.
    pub(super) fn sync_staged_fields(&mut self) {
        let mut edits = Vec::new();
        let mut tray = std::mem::take(&mut self.uploads.tray);
        for place in [Place::Channel, Place::Aside, Place::First] {
            let files = self.staged_at(place);
            if tray.fields.is_empty() && files.is_empty() {
                continue;
            }
            tray.fields
                .retain(|(of, index), _| *of != place || *index < files.len());
            for (index, file) in files.iter().enumerate() {
                let key = (place, index);
                // Another file in its place begins with fields of its own.
                if tray.fields.get(&key).is_none_or(|f| f.path != file.path) {
                    tray.fields.insert(
                        key,
                        Fields {
                            path: file.path.clone(),
                            name: Typed::new(&file.name),
                            description: Typed::new(&file.description),
                        },
                    );
                    if tray.renaming == Some(key) {
                        tray.renaming = None;
                    }
                    continue;
                }
                let Some(fields) = tray.fields.get_mut(&key) else {
                    continue;
                };
                if let Some(name) = fields.name.follow(&file.name) {
                    edits.push((place, index, StagedEdit::Name(name)));
                }
                if let Some(words) = fields.description.follow(&file.description) {
                    edits.push((place, index, StagedEdit::Description(words)));
                }
            }
        }
        if tray
            .renaming
            .is_some_and(|key| !tray.fields.contains_key(&key))
        {
            tray.renaming = None;
        }
        self.uploads.tray = tray;
        for (place, index, edit) in edits {
            self.dispatch(Action::EditStaged {
                within: place.within(),
                index,
                edit,
            });
        }
    }

    fn rename_staged(&mut self, place: Place, index: usize, tx: &mut Tx) {
        let key = (place, index);
        if self.uploads.tray.renaming == Some(key) {
            self.renamed_staged(tx);
            return;
        }
        self.uploads.tray.renaming = Some(key);
        tx.focus_when_shown(name_key(place, index), false);
    }

    /// Ends renaming, with the keys back in the composer.
    fn renamed_staged(&mut self, tx: &mut Tx) {
        if let Some((place, _)) = self.uploads.tray.renaming.take() {
            tx.focus_when_shown(place.composer(), false);
        }
    }
}

fn name_key(place: Place, index: usize) -> String {
    format!("upload/{}/name/{index}", place.key())
}

/// Files staged for the channel composer (or a forum's new post form).
pub fn tray(w: &Window) -> Option<El> {
    tray_of(w, w.client.state().can_mark_spoilers(), Place::Channel)
}

/// Files staged for the thread beside the channel.
pub fn aside_tray(w: &Window) -> Option<El> {
    tray_of(w, w.client.state().aside_can_mark_spoilers(), Place::Aside)
}

/// Files staged for the New Thread form's first message.
pub fn first_tray(w: &Window) -> Option<El> {
    tray_of(w, w.client.state().can_mark_first_spoilers(), Place::First)
}

/// How many cards share a row `room` wide.
fn columns(room: f32, files: usize) -> usize {
    (((room + GAP) / (LEAST + GAP)) as usize).clamp(1, files.max(1))
}

/// `marks`: the network keeps spoilers and alt text, which Discord alone does.
fn tray_of(w: &Window, marks: bool, place: Place) -> Option<El> {
    let files = w.staged_at(place);
    if files.is_empty() {
        return None;
    }
    let room = w
        .uploads
        .tray
        .widths
        .get(&place)
        .copied()
        .unwrap_or_default();
    let columns = columns(room, files.len());
    let wide = (room + GAP) / columns as f32 - GAP;
    let mut list = col()
        .key(format!("upload/{}/tray", place.key()))
        .w_full()
        .gap(GAP)
        .on_layout(move |w: &mut Window, [_, _, width, _]: [f32; 4]| {
            w.uploads.tray.widths.insert(place, width);
        });
    // The same share of the row with a card in it or without.
    let cell = || el().grow(1.0).flex_basis(0.0).min_w(0.0);
    for (line, files) in files.chunks(columns).enumerate() {
        let mut cards = row().w_full().gap(GAP);
        for (at, file) in files.iter().enumerate() {
            let index = line * columns + at;
            cards = cards.child(
                cell().child(
                    Card {
                        w,
                        place,
                        index,
                        file,
                        marks,
                    }
                    .view(wide),
                ),
            );
        }
        // The last row's cards keep the others' width.
        for _ in files.len()..columns {
            cards = cards.child(cell());
        }
        list = list.child(cards);
    }
    Some(
        col().w_full().px(16.0).pb(8.0).child(
            col()
                .key(format!("upload/{}/scroll", place.key()))
                .w_full()
                .max_h(TALLEST)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        ),
    )
}

/// One staged file, as it's drawn.
struct Card<'a> {
    w: &'a Window,
    place: Place,
    index: usize,
    file: &'a Staged,
    marks: bool,
}

impl Card<'_> {
    fn view(&self, wide: f32) -> El {
        let look = &self.w.look;
        let roomy = wide >= ROOMY;
        if self.w.fingers() && !roomy {
            return self.touched();
        }
        let picture = self.picture(if roomy { (88.0, 220.0) } else { (76.0, 120.0) });
        let card = row()
            .key(self.key("tile"))
            .w_full()
            .padding(8.0)
            .gap(12.0)
            .radius(8.0)
            .fill(look.raised)
            .child(picture);
        let words = col().min_w(0.0).gap(4.0);
        if roomy {
            let about = words
                .w(ABOUT)
                .justify_center()
                .child(self.name())
                .child(self.facts())
                .child(self.controls(true));
            let description = self
                .marks
                .then(|| self.description(88.0).grow(1.0).flex_basis(0.0));
            return card.max_w(WIDEST).child(about).children(description);
        }
        card.child(
            words
                .grow(1.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_center()
                        .child(col().grow(1.0).min_w(0.0).child(self.name()))
                        .child(self.controls(false)),
                )
                .child(self.facts())
                .children(self.marks.then(|| self.description(30.0).w_full())),
        )
    }

    /// A narrow card under a finger, whose controls are too wide to share a
    /// line with the name.
    fn touched(&self) -> El {
        col()
            .key(self.key("tile"))
            .w_full()
            .padding(8.0)
            .gap(6.0)
            .radius(8.0)
            .fill(self.w.look.raised)
            .child(
                row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(self.picture((44.0, 80.0)))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(self.name())
                            .child(self.facts()),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .justify_end()
                    .items_center()
                    .children(self.marks.then(|| self.description(30.0).grow(1.0)))
                    .child(self.controls(false)),
            )
    }

    fn key(&self, part: &str) -> String {
        format!("upload/{}/{part}/{}", self.place.key(), self.index)
    }

    fn decoded(&self) -> Option<&super::Decoded> {
        self.w.uploads.thumbnails.get(&self.file.path)?.as_ref()
    }

    /// The picture, as wide as its shape makes it in the height there is.
    fn picture(&self, (height, widest): (f32, f32)) -> El {
        let look = &self.w.look;
        let decoded = self.decoded();
        let width = decoded.map_or(height, |decoded| {
            let (w, h) = (decoded.size.0 as f32, decoded.size.1 as f32);
            (height * w / h.max(1.0)).clamp(height * 0.6, widest)
        });
        let cover = |ground, inside: El| {
            el().size(width, height)
                .center()
                .radius(6.0)
                .fill(ground)
                .child(inside)
        };
        if self.file.spoiler {
            return cover(
                look.active,
                text(tr("Spoiler")).font(type_::SMALL).color(look.text),
            );
        }
        match decoded.and_then(|decoded| pictures::image(&decoded.picture)) {
            Some(image) => image.size(width, height).radius(6.0).label(&self.file.name),
            None => {
                let icon = if self.file.image {
                    &icons::IMAGE
                } else {
                    &icons::FILE
                };
                cover(look.sidebar, icons::draw(icon, 28.0, look.muted))
            }
        }
    }

    fn name(&self) -> El {
        let look = &self.w.look;
        let (place, index) = (self.place, self.index);
        let fields = self.w.uploads.tray.fields.get(&(place, index));
        if self.w.uploads.tray.renaming == Some((place, index))
            && let Some(fields) = fields
        {
            return text_input(&fields.name.edit, type_::ROW)
                .key(name_key(place, index))
                .label(tr("File name"))
                .placeholder(tr("File name"), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(self.w.tap(30.0))
                .px(8.0)
                .radius(6.0)
                .fill(look.field)
                .border(1.0, look.line)
                .on_edit(move |w: &mut Window| field(w, place, index, |f| &mut f.name))
                .on_input_key(|w: &mut Window, event, tx| {
                    let ends = event.key == rune::Key::Escape;
                    if ends {
                        w.renamed_staged(tx);
                    }
                    ends
                })
                .on_submit(|w: &mut Window, tx| w.renamed_staged(tx));
        }
        let name = match self.file.name.trim() {
            "" => self
                .file
                .path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            name => name.to_owned(),
        };
        text(name).font(type_::NAME).color(look.text).truncate()
    }

    /// Its type, its size across and its size on disk.
    fn facts(&self) -> El {
        let size = self.decoded().map(|decoded| decoded.size);
        text(facts(&self.file.name, size, Some(self.file.size)))
            .font(type_::SMALL)
            .color(self.w.look.secondary)
            .truncate()
    }

    fn description(&self, height: f32) -> El {
        let look = &self.w.look;
        let (place, index) = (self.place, self.index);
        let Some(fields) = self.w.uploads.tray.fields.get(&(place, index)) else {
            return el();
        };
        text_input(&fields.description.edit, type_::ROW)
            .key(self.key("description"))
            .label(i18n::fill(tr("Description of {}"), &[&self.file.name]))
            .placeholder(
                if self.w.fingers() {
                    tr("Alt text")
                } else {
                    tr("Add a description (alt text)")
                },
                look.faint,
            )
            .max_len(MAX_DESCRIPTION)
            .color(look.text)
            .min_w(0.0)
            .h(self.w.tap(height))
            .px(8.0)
            .py(5.0)
            .radius(6.0)
            .fill(look.field)
            .border(1.0, look.line)
            .on_edit(move |w: &mut Window| field(w, place, index, |f| &mut f.description))
            .on_submit(move |_: &mut Window, tx| tx.focus_when_shown(place.composer(), false))
    }

    /// Preview, Spoiler, Rename and Remove, each with its name where `named`
    /// and in a tooltip otherwise.
    fn controls(&self, named: bool) -> El {
        let (place, index) = (self.place, self.index);
        let name = &self.file.name;
        let mut line = row().gap(if named { 6.0 } else { 2.0 }).items_center();
        if self.decoded().is_some() {
            let (path, name) = (self.file.path.clone(), name.clone());
            let label = i18n::fill(tr("Preview {}"), &[&name]);
            line = line.child(
                self.control("preview", &icons::MAXIMIZE, tr("Preview"), &label, named)
                    .on_press(move |w: &mut Window| w.show_staged(path.clone(), name.clone())),
            );
        }
        if self.marks {
            let (icon, label) = if self.file.spoiler {
                (&icons::EYE, i18n::fill(tr("Stop covering {}"), &[name]))
            } else {
                let label = i18n::fill(tr("Mark {} as a spoiler"), &[name]);
                (&icons::EYE_OFF, label)
            };
            let word = if self.file.spoiler {
                tr("Uncover")
            } else {
                tr("Spoiler")
            };
            line = line.child(self.control("spoiler", icon, word, &label, named).on_press(
                move |w: &mut Window| {
                    w.dispatch(match place {
                        Place::Channel => Action::ToggleSpoiler(index),
                        Place::Aside => Action::ToggleAsideSpoiler(index),
                        Place::First => Action::Picker(PickerAction::ToggleFirstSpoiler(index)),
                    });
                },
            ));
        }
        let rename = i18n::fill(tr("Rename {}"), &[name]);
        let remove = i18n::fill(tr("Remove {}"), &[name]);
        line.child(
            self.control("rename", &icons::PENCIL, tr("Rename"), &rename, named)
                .on_press(move |w: &mut Window, tx: &mut Tx| w.rename_staged(place, index, tx)),
        )
        .child(
            self.control("remove", &icons::TRASH, tr("Remove"), &remove, named)
                .on_press(move |w: &mut Window| {
                    w.dispatch(match place {
                        Place::Channel => Action::Unstage(index),
                        Place::Aside => Action::UnstageAside(index),
                        Place::First => Action::Picker(PickerAction::UnstageFirst(index)),
                    });
                }),
        )
    }

    fn control(&self, part: &str, icon: &'static Icon, word: &str, label: &str, named: bool) -> El {
        let look = &self.w.look;
        let ink = if part == "remove" {
            look.danger
        } else {
            look.secondary
        };
        let button = row()
            .key(self.key(part))
            .role("button")
            .label(label)
            .focusable(true)
            .h(self.w.tap(28.0))
            .center()
            .radius(6.0)
            .hover(look.active)
            .child(icons::draw(icon, 18.0, ink));
        if named {
            button
                .px(8.0)
                .gap(6.0)
                .fill(look.button())
                .child(text(word.to_owned()).font(type_::SMALL).color(look.text))
        } else {
            button.w(self.w.tap(28.0)).help(word)
        }
    }
}

/// The edit `pick` names of a staged file's fields; they're there while the
/// card that asks is drawn.
fn field(
    w: &mut Window,
    place: Place,
    index: usize,
    pick: fn(&mut Fields) -> &mut Typed,
) -> &mut rune::TextEdit {
    let fields = w
        .uploads
        .tray
        .fields
        .entry((place, index))
        .or_insert_with(|| Fields {
            path: PathBuf::new(),
            name: Typed::default(),
            description: Typed::default(),
        });
    &mut pick(fields).edit
}

/// What a file is, in a line: its type, its size across, its size on disk.
pub fn facts(name: &str, across: Option<(u32, u32)>, bytes: Option<u64>) -> String {
    let kind = name
        .rsplit_once('.')
        .map(|(_, kind)| kind)
        .filter(|kind| (1..=5).contains(&kind.len()))
        .map(str::to_uppercase);
    let across = across.map(|(width, height)| format!("{width} × {height}"));
    [kind, across, bytes.map(file_size)]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_share_the_row_in_columns() {
        assert_eq!(columns(0.0, 3), 1, "before it's laid out");
        assert_eq!(columns(700.0, 3), 2);
        assert_eq!(columns(2600.0, 1), 1, "one takes the row");
        assert_eq!(columns(2600.0, 10), 7);
    }

    #[test]
    fn facts_leave_out_what_is_not_known() {
        let all = facts("cat.png", Some((640, 480)), Some(2048));
        assert_eq!(all, "PNG · 640 × 480 · 2 KB");
        assert_eq!(facts("README", None, Some(3)), "3 B");
    }
}
