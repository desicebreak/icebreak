//! The stage's layout, with no window in it: which tiles there are and
//! in what order, where each goes at a size, which the corner shows, the
//! pixels a tile's frames are made at, and the words under a tile.

use icebreak_model::voice::State;
use std::collections::BTreeSet;

use icebreak_model::voice::Participant;
pub use icebreak_rune_kit::ui::call::Focus;
pub use icebreak_rune_kit::ui::call::Size;
use icebreak_text::i18n::tr;

/// Between tiles, and round the stage's edge; none full screen.
pub const GAP: f32 = 12.0;

pub const INSET: f32 = 24.0;

/// Tiles' shape.
pub const ASPECT: f32 = 0.5625;

/// The widest a tile of the grid gets in a call of `count`: a few people
/// fill the stage, and many keep a size a face reads at.
fn widest(count: usize) -> f32 {
    match count {
        0 | 1 => 960.0,
        2..=4 => 720.0,
        _ => 480.0,
    }
}

/// The narrowest tile a call of more than four still fits the stage with,
/// before it scrolls instead: a name, its mute and its avatar still read.
pub const FITS: f32 = 120.0;

/// The Hide/Show Members pill.
pub const MEMBERS: (f32, f32) = (96.0, 28.0);

/// Under a large tile beside others, the band the members pill sits in, clear
/// of every tile and the buttons on them: over the strip, or, with the strip
/// hidden, over the controls.
pub const MEMBERS_BAND: f32 = MEMBERS.1 + 2.0 * 6.0;

/// What a tile shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    OwnScreen,
    Stream(usize),
    Person(usize),
}

/// The call's tiles.
#[derive(Clone, Copy)]
pub struct Stage<'a> {
    pub participants: &'a [Participant],
    pub sharing: bool,
    pub hide_own_camera: bool,
    pub hide_non_video: bool,
    /// Whose camera this account has disabled, by user id across devices.
    pub disabled: Option<&'a BTreeSet<String>>,
    /// The tiles popped out into windows of their own, which the stage
    /// and the corner leave out, as Discord's client does.
    pub out: &'a [Focus],
}

/// A camera disabled here shows the participant's picture instead.
pub fn camera_shown(person: &Participant, disabled: Option<&BTreeSet<String>>) -> bool {
    person.video.is_some()
        && (person.local || disabled.is_none_or(|ids| !ids.contains(&person.person)))
}

impl<'a> Stage<'a> {
    pub fn of(voice: &'a State) -> Self {
        Self {
            participants: if voice.active() {
                &voice.participants
            } else {
                &[]
            },
            sharing: voice.sharing.is_some(),
            hide_own_camera: false,
            hide_non_video: false,
            disabled: None,
            out: &[],
        }
    }

    /// The same with the tiles `out` popped out.
    pub fn without(self, out: &'a [Focus]) -> Self {
        Self { out, ..self }
    }

    /// Those whose streams take tiles of their own: others who share and
    /// film. Disabling a camera leaves the stream in its own tile, even
    /// when the participant's tile is popped out.
    pub fn streams(&self) -> impl Iterator<Item = usize> + '_ {
        self.participants
            .iter()
            .enumerate()
            .filter(|(_, person)| person.streaming && person.video.is_some() && !person.local)
            .map(|(index, _)| index)
    }

    /// Whether someone's stream shows in their own tile: they share
    /// without a camera, and the stream isn't popped out.
    pub fn stream_in_tile(&self, person: &Participant) -> bool {
        person.streaming
            && !person.local
            && person.video.is_none()
            && !self
                .out
                .iter()
                .any(|tile| matches!(tile, Focus::Stream(id) if id == &person.id))
    }

    /// Every tile, the popped out ones too.
    fn every(&self) -> impl Iterator<Item = Slot> + '_ {
        self.sharing
            .then_some(Slot::OwnScreen)
            .into_iter()
            .chain(self.streams().map(Slot::Stream))
            .chain(
                self.participants
                    .iter()
                    .enumerate()
                    .filter_map(|(index, person)| {
                        self.person_visible(person).then_some(Slot::Person(index))
                    }),
            )
    }

    fn person_visible(&self, person: &Participant) -> bool {
        if camera_shown(person, self.disabled) {
            return !(person.local && self.hide_own_camera);
        }
        !self.hide_non_video || self.stream_in_tile(person)
    }

    /// What pops out of the tile `slot`, its menu's Pop Out: the screen
    /// shared, a stream, or the person (their camera, or their picture).
    /// A tile showing someone's stream pops the stream out.
    pub fn tile_of(&self, slot: Slot) -> Focus {
        match slot {
            Slot::OwnScreen => Focus::OwnScreen,
            Slot::Stream(person) => Focus::Stream(self.participants[person].id.clone()),
            Slot::Person(person) => {
                let person = &self.participants[person];
                if self.stream_in_tile(person) {
                    Focus::Stream(person.id.clone())
                } else {
                    Focus::Person(person.id.clone())
                }
            }
        }
    }

    /// The tiles the stage shows, the popped out ones left out.
    pub fn slots(&self) -> Vec<Slot> {
        self.every().filter(|&slot| !self.is_popped(slot)).collect()
    }

    /// Whether there is any tile on the stage, ignoring whether it's popped out.
    pub fn has_any(&self) -> bool {
        self.every().next().is_some()
    }

    /// Whether `slot` is popped out: someone's tile whose stream is out
    /// keeps them, and goes only with them.
    fn is_popped(&self, slot: Slot) -> bool {
        if self.out.is_empty() {
            return false;
        }
        match slot {
            Slot::OwnScreen => self.out.iter().any(|tile| matches!(tile, Focus::OwnScreen)),
            Slot::Stream(person) => {
                let id = self.participants[person].id.as_str();
                self.out
                    .iter()
                    .any(|tile| matches!(tile, Focus::Stream(out_id) if out_id == id))
            }
            Slot::Person(person) => {
                let id = self.participants[person].id.as_str();
                self.out
                    .iter()
                    .any(|tile| matches!(tile, Focus::Person(out_id) if out_id == id))
            }
        }
    }

    /// Whether `slot` is the tile `focus` names: a stream without a tile of
    /// its own shows in its streamer's.
    fn names(&self, slot: Slot, focus: &Focus) -> bool {
        match (slot, focus) {
            (Slot::OwnScreen, Focus::OwnScreen) => true,
            (Slot::Stream(person), Focus::Stream(id))
            | (Slot::Person(person), Focus::Person(id)) => self.participants[person].id == *id,
            (Slot::Person(person), Focus::Stream(id)) => {
                let person = &self.participants[person];
                person.id == *id && self.stream_in_tile(person)
            }
            _ => false,
        }
    }

    /// Where `focus` is within precomputed `slots`, if it shows it.
    pub fn slot_in(&self, slots: &[Slot], focus: &Focus) -> Option<usize> {
        slots.iter().position(|&slot| self.names(slot, focus))
    }

    /// Where `focus` is, if the stage shows it.
    pub fn slot(&self, focus: &Focus) -> Option<usize> {
        self.every()
            .filter(|&slot| !self.is_popped(slot))
            .position(|slot| self.names(slot, focus))
    }

    /// What the tile at `slot` shows, to show it large.
    pub fn focus_at(&self, slot: usize) -> Option<Focus> {
        Some(
            match self
                .every()
                .filter(|&entry| !self.is_popped(entry))
                .nth(slot)?
            {
                Slot::Person(person) => {
                    let person = &self.participants[person];
                    let id = person.id.clone();
                    if person.local && person.streaming && person.video.is_none() && self.sharing {
                        Focus::OwnScreen
                    } else if self.stream_in_tile(person) {
                        Focus::Stream(id)
                    } else {
                        Focus::Person(id)
                    }
                }
                slot => self.tile_of(slot),
            },
        )
    }
}

/// The shape of the large tile for a picture of `size`: its own where it's
/// wider than a tile, as an ultrawide screen's is, so it fills the tile.
pub fn shape(size: Option<(u32, u32)>) -> f32 {
    size.filter(|&(width, height)| width > 0 && height > 0)
        .map_or(ASPECT, |(width, height)| {
            (height as f32 / width as f32).clamp(ASPECT / 2.0, ASPECT)
        })
}

/// Where each tile goes on a stage of `size`, by place, with `focused`
/// large, of the shape `large`, and the others in rows beneath it, and how tall the tiles are
/// together. Full screen, or with `hide_members` while a tile is large,
/// shows the large one alone and sets every other to [`Size::ZERO`].
pub fn tiles(
    count: usize,
    focused: Option<usize>,
    large: f32,
    size: Size,
    full: bool,
    hide_members: bool,
) -> (Vec<Rectangle>, f32) {
    if count == 0 {
        return (Vec::new(), size.height);
    }
    let (gap, inset) = if full { (0.0, 0.0) } else { (GAP, INSET) };
    let (width, height) = (size.width, size.height);
    let span = width - 2.0 * inset;
    let focusing = focused.is_some_and(|focused| focused < count);
    let alone = focusing && (full || hide_members);
    // A few people take the columns, and the size, that make their tiles
    // largest within both the width and the height. Side by side wins
    // unless stacking makes tiles a tenth larger. More people take tiles at
    // least 240 px wide, and scroll.
    let fitted = |columns: usize| {
        let rows = count.div_ceil(columns) as f32;
        let columns = columns as f32;
        widest(count)
            .min((span - (columns - 1.0) * gap) / columns)
            .min((height - 2.0 * inset - (rows - 1.0) * gap) / rows / ASPECT)
    };
    let fewest = ((span + gap) / (240.0 + gap))
        .floor()
        .min(count as f32)
        .max(1.0) as usize;
    let mut best_fit = 1;
    while best_fit < count.min(4) && fitted(best_fit + 1) * 1.1 > fitted(best_fit) {
        best_fit += 1;
    }
    // More people fit the stage too, in the columns that make their tiles
    // largest, while those tiles stay at least FITS wide: a row cut off at
    // the stage's foot hides its names under the controls. Past that, they
    // take tiles 240 px wide and scroll.
    let fit_all = (count > 4)
        .then(|| {
            (1..=count)
                .max_by(|a, b| fitted(*a).total_cmp(&fitted(*b)))
                .filter(|&columns| fitted(columns) >= FITS)
        })
        .flatten();
    let others = count - 1;
    // Smaller on a short stage, whose height the large tile needs more.
    let most = (height * 0.18 / ASPECT).clamp(FITS, 192.0);
    let strip_width = if others == 0 {
        0.0
    } else {
        ((span - (others as f32 - 1.0) * gap) / others as f32).clamp(FITS, most)
    };
    let strip_columns = ((span + gap) / (strip_width + gap))
        .floor()
        .min(others as f32)
        .max(1.0) as usize;
    let strip_rows = if alone || others == 0 {
        0
    } else {
        others.div_ceil(strip_columns)
    };
    let strip_height =
        strip_rows as f32 * strip_width * ASPECT + (strip_rows as f32 - 1.0).max(0.0) * gap;
    // The members pill shows while a tile is large beside others.
    let pill = focusing && !full && count > 1;
    let under_focus = if strip_rows > 0 {
        MEMBERS_BAND + strip_height
    } else if pill {
        // With the strip hidden it sits at the stage's foot, under the tile.
        (MEMBERS_BAND - inset).max(0.0)
    } else {
        0.0
    };
    let focus_width = if full {
        width
    } else {
        span.min((height - 2.0 * inset - under_focus).max(160.0) / large)
    };
    let focus_height = if full { height } else { focus_width * large };
    let focus_top = if full {
        0.0
    } else {
        inset.max((height - focus_height - under_focus) / 2.0)
    };
    let columns = if focusing {
        strip_columns
    } else if count <= 4 {
        best_fit
    } else {
        fit_all.unwrap_or(fewest)
    };
    let tile_width = if focusing {
        strip_width
    } else if count <= 4 {
        fitted(columns).max(160.0)
    } else if fit_all.is_some() {
        fitted(columns)
    } else {
        widest(count).min((span - (columns as f32 - 1.0) * gap) / columns as f32)
    };
    let tile_height = tile_width * ASPECT;
    let placed = if focusing { others } else { count };
    let rows = placed.div_ceil(columns.max(1));
    let grid_height = rows as f32 * tile_height + (rows as f32 - 1.0).max(0.0) * gap;
    let grid_width = columns as f32 * tile_width + (columns as f32 - 1.0).max(0.0) * gap;
    let first_row = if focusing {
        focus_top + focus_height + MEMBERS_BAND
    } else {
        inset.max((height - grid_height) / 2.0)
    };
    let content = if focusing {
        height.max(focus_top + focus_height + under_focus + inset)
    } else {
        height.max(grid_height + 2.0 * inset)
    };
    // On whole pixels: a frame made at a tile's size is then copied in one
    // to one, and the tile's round corners take the renderer's fast path.
    let whole = |x: f32, y: f32, width: f32, height: f32| {
        let (left, top) = (x.round(), y.round());
        Rectangle {
            x: left,
            y: top,
            width: (x + width).round() - left,
            height: (y + height).round() - top,
        }
    };
    let rects = (0..count)
        .map(|slot| {
            if focusing && Some(slot) == focused {
                return whole(
                    (width - focus_width) / 2.0,
                    focus_top,
                    focus_width,
                    focus_height,
                );
            }
            // Full screen, or with the strip hidden, shows the large one alone.
            if alone {
                return Rectangle {
                    x: 0.0,
                    y: height,
                    width: 0.0,
                    height: 0.0,
                };
            }
            let place = if focusing && focused.is_some_and(|focused| slot > focused) {
                slot - 1
            } else {
                slot
            };
            let x =
                (width - grid_width) / 2.0 + (place % columns.max(1)) as f32 * (tile_width + gap);
            let y = first_row + (place / columns.max(1)) as f32 * (tile_height + gap);
            whole(x, y, tile_width, tile_height)
        })
        .collect();
    (rects, content)
}

/// What's wrong for someone in the call, in words their tile shows.
pub fn trouble(person: &Participant) -> Option<&str> {
    if let Some(problem) = &person.problem {
        Some(problem)
    } else if !person.connected {
        Some(tr("Connection lost"))
    } else if person.speaking_blocked {
        Some(tr("Speaking restricted"))
    } else {
        None
    }
}

/// How someone shows in a window of their own: what they're doing, or what's
/// wrong.
pub fn status(person: &Participant) -> &str {
    if let Some(problem) = &person.problem {
        problem
    } else if !person.connected {
        tr("Connection lost")
    } else if person.deafened {
        tr("Deafened")
    } else if person.speaking_blocked {
        tr("Speaking restricted")
    } else if person.muted {
        tr("Muted")
    } else if person.speaking {
        tr("Speaking")
    } else {
        tr("Listening")
    }
}

/// Where a tile goes on the stage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rectangle {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
