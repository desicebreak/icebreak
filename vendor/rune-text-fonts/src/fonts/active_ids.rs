//! Cached active non-emoji `FamilyId` slices for fallback coverage checks, owned directly by
//! [`super::FontState`].

use std::rc::Rc;

use rune_core::HashMap as FxHashMap;

use super::collection::FamilyId;

const MAX_NAMED_IDS: usize = 32;

#[inline]
fn hashbrown_map_bytes(cap: usize, entry_size: usize) -> usize {
    if cap == 0 {
        return 0;
    }
    let buckets = if cap < 8 {
        (cap + 1).next_power_of_two()
    } else {
        cap.saturating_mul(8).saturating_div(7).next_power_of_two()
    };
    buckets
        .saturating_mul(entry_size.saturating_add(1))
        .saturating_add(16)
}

#[inline]
fn id_slice_bytes(slice: Option<&[FamilyId]>) -> usize {
    slice.map_or(0, |s| {
        (2 * std::mem::size_of::<usize>()).saturating_add(std::mem::size_of_val(s))
    })
}

/// Cached active non-emoji, explicit, slot-named, and keyboard `FamilyId` slices for fallback
/// coverage checks, owned directly by [`super::FontState`].
///
/// Owned directly by [`FontState`] so `fonts::system_fonts::coverage` stays decoupled from
/// `layout::shape_styles`'s shaping-only `PlainAsciiPlanCache` and `ShapeScratch`.
pub struct ActiveFamilyIdCache {
    valid: bool,
    epoch: u64,
    sans_ids: Option<Rc<[FamilyId]>>,
    mono_ids: Option<Rc<[FamilyId]>>,
    system_mono_ids: Option<Rc<[FamilyId]>>,
    named_ids: FxHashMap<Box<str>, Rc<[FamilyId]>>,
    sans_explicit_ids: Option<Rc<[FamilyId]>>,
    mono_explicit_ids: Option<Rc<[FamilyId]>>,
    system_mono_explicit_ids: Option<Rc<[FamilyId]>>,
    named_explicit_ids: FxHashMap<Box<str>, Rc<[FamilyId]>>,
    sans_named_ids: Option<Rc<[FamilyId]>>,
    mono_named_ids: Option<Rc<[FamilyId]>>,
    keyboard_cov_ids: [Option<Rc<[FamilyId]>>; 2],
    lease: procwatch::Lease,
}

impl Default for ActiveFamilyIdCache {
    fn default() -> Self {
        Self {
            valid: false,
            epoch: 0,
            sans_ids: None,
            mono_ids: None,
            system_mono_ids: None,
            named_ids: FxHashMap::default(),
            sans_explicit_ids: None,
            mono_explicit_ids: None,
            system_mono_explicit_ids: None,
            named_explicit_ids: FxHashMap::default(),
            sans_named_ids: None,
            mono_named_ids: None,
            keyboard_cov_ids: [None, None],
            lease: procwatch::Lease::empty(&super::FONTS_GAUGE),
        }
    }
}

fn named_map_bytes(map: &FxHashMap<Box<str>, Rc<[FamilyId]>>) -> usize {
    let table = hashbrown_map_bytes(
        map.capacity(),
        std::mem::size_of::<(Box<str>, Rc<[FamilyId]>)>(),
    );
    let entries: usize = map
        .iter()
        .map(|(k, v)| k.len().saturating_add(id_slice_bytes(Some(v))))
        .sum();
    table.saturating_add(entries)
}

impl ActiveFamilyIdCache {
    pub fn heap_bytes(&self) -> usize {
        id_slice_bytes(self.sans_ids.as_deref())
            .saturating_add(id_slice_bytes(self.mono_ids.as_deref()))
            .saturating_add(id_slice_bytes(self.system_mono_ids.as_deref()))
            .saturating_add(named_map_bytes(&self.named_ids))
            .saturating_add(id_slice_bytes(self.sans_explicit_ids.as_deref()))
            .saturating_add(id_slice_bytes(self.mono_explicit_ids.as_deref()))
            .saturating_add(id_slice_bytes(self.system_mono_explicit_ids.as_deref()))
            .saturating_add(named_map_bytes(&self.named_explicit_ids))
            .saturating_add(id_slice_bytes(self.sans_named_ids.as_deref()))
            .saturating_add(id_slice_bytes(self.mono_named_ids.as_deref()))
            .saturating_add(id_slice_bytes(self.keyboard_cov_ids[0].as_deref()))
            .saturating_add(id_slice_bytes(self.keyboard_cov_ids[1].as_deref()))
    }

    /// Drops cached slices and releases backing allocations (for idle teardown and `rest()`).
    pub fn clear(&mut self) {
        self.valid = false;
        self.epoch = 0;
        self.sans_ids = None;
        self.mono_ids = None;
        self.system_mono_ids = None;
        self.named_ids = FxHashMap::default();
        self.sans_explicit_ids = None;
        self.mono_explicit_ids = None;
        self.system_mono_explicit_ids = None;
        self.named_explicit_ids = FxHashMap::default();
        self.sans_named_ids = None;
        self.mono_named_ids = None;
        self.keyboard_cov_ids = [None, None];
        self.sync_gauge();
    }

    #[inline]
    fn sync_gauge(&mut self) {
        if procwatch::gauges_enabled() {
            self.lease.set(self.heap_bytes());
        }
    }

    #[inline]
    pub fn sync(&mut self, epoch: u64) {
        if self.valid && self.epoch == epoch {
            return;
        }
        self.valid = true;
        self.epoch = epoch;
        self.sans_ids = None;
        self.mono_ids = None;
        self.system_mono_ids = None;
        self.named_ids.clear();
        self.sans_explicit_ids = None;
        self.mono_explicit_ids = None;
        self.system_mono_explicit_ids = None;
        self.named_explicit_ids.clear();
        self.sans_named_ids = None;
        self.mono_named_ids = None;
        self.keyboard_cov_ids = [None, None];
        self.sync_gauge();
    }

    #[inline]
    pub fn sans_ids(&self) -> Option<Rc<[FamilyId]>> {
        self.sans_ids.as_ref().map(Rc::clone)
    }
    #[inline]
    pub fn set_sans_ids(&mut self, ids: Rc<[FamilyId]>) {
        self.sans_ids = Some(ids);
        self.sync_gauge();
    }
    #[inline]
    pub fn mono_ids(&self) -> Option<Rc<[FamilyId]>> {
        self.mono_ids.as_ref().map(Rc::clone)
    }
    #[inline]
    pub fn set_mono_ids(&mut self, ids: Rc<[FamilyId]>) {
        self.mono_ids = Some(ids);
        self.sync_gauge();
    }
    #[inline]
    pub fn system_mono_ids(&self) -> Option<Rc<[FamilyId]>> {
        self.system_mono_ids.as_ref().map(Rc::clone)
    }
    #[inline]
    pub fn set_system_mono_ids(&mut self, ids: Rc<[FamilyId]>) {
        self.system_mono_ids = Some(ids);
        self.sync_gauge();
    }
    #[inline]
    pub fn named_ids(&self, list: &str) -> Option<Rc<[FamilyId]>> {
        self.named_ids.get(list).map(Rc::clone)
    }
    #[inline]
    pub fn set_named_ids(&mut self, list: &str, ids: Rc<[FamilyId]>) {
        if !self.named_ids.contains_key(list) && self.named_ids.len() >= MAX_NAMED_IDS {
            super::state::evict_half(&mut self.named_ids);
        }
        self.named_ids.insert(Box::from(list), ids);
        self.sync_gauge();
    }

    #[inline]
    pub(crate) fn sans_explicit_ids(&self) -> Option<Rc<[FamilyId]>> {
        self.sans_explicit_ids.as_ref().map(Rc::clone)
    }
    #[inline]
    pub(crate) fn set_sans_explicit_ids(&mut self, ids: Rc<[FamilyId]>) {
        self.sans_explicit_ids = Some(ids);
        self.sync_gauge();
    }
    #[inline]
    pub(crate) fn mono_explicit_ids(&self) -> Option<Rc<[FamilyId]>> {
        self.mono_explicit_ids.as_ref().map(Rc::clone)
    }
    #[inline]
    pub(crate) fn set_mono_explicit_ids(&mut self, ids: Rc<[FamilyId]>) {
        self.mono_explicit_ids = Some(ids);
        self.sync_gauge();
    }
    #[inline]
    pub(crate) fn system_mono_explicit_ids(&self) -> Option<Rc<[FamilyId]>> {
        self.system_mono_explicit_ids.as_ref().map(Rc::clone)
    }
    #[inline]
    pub(crate) fn set_system_mono_explicit_ids(&mut self, ids: Rc<[FamilyId]>) {
        self.system_mono_explicit_ids = Some(ids);
        self.sync_gauge();
    }
    #[inline]
    pub(crate) fn named_explicit_ids(&self, list: &str) -> Option<Rc<[FamilyId]>> {
        self.named_explicit_ids.get(list).map(Rc::clone)
    }
    #[inline]
    pub(crate) fn set_named_explicit_ids(&mut self, list: &str, ids: Rc<[FamilyId]>) {
        if !self.named_explicit_ids.contains_key(list)
            && self.named_explicit_ids.len() >= MAX_NAMED_IDS
        {
            super::state::evict_half(&mut self.named_explicit_ids);
        }
        self.named_explicit_ids.insert(Box::from(list), ids);
        self.sync_gauge();
    }

    #[inline]
    pub(crate) fn slot_named_ids(&self, mono: bool) -> Option<Rc<[FamilyId]>> {
        if mono {
            self.mono_named_ids.as_ref().map(Rc::clone)
        } else {
            self.sans_named_ids.as_ref().map(Rc::clone)
        }
    }
    #[inline]
    pub(crate) fn set_slot_named_ids(&mut self, mono: bool, ids: Rc<[FamilyId]>) {
        if mono {
            self.mono_named_ids = Some(ids);
        } else {
            self.sans_named_ids = Some(ids);
        }
        self.sync_gauge();
    }

    #[inline]
    pub(crate) fn keyboard_cov_ids(&self, prefer_apple_ui: bool) -> Option<Rc<[FamilyId]>> {
        self.keyboard_cov_ids[usize::from(prefer_apple_ui)]
            .as_ref()
            .map(Rc::clone)
    }
    #[inline]
    pub(crate) fn set_keyboard_cov_ids(&mut self, prefer_apple_ui: bool, ids: Rc<[FamilyId]>) {
        self.keyboard_cov_ids[usize::from(prefer_apple_ui)] = Some(ids);
        self.sync_gauge();
    }

    #[cfg(any(test, feature = "test-hooks"))]
    #[inline]
    pub fn named_ids_len(&self) -> usize {
        self.named_ids.len()
    }
    #[cfg(any(test, feature = "test-hooks"))]
    #[inline]
    pub fn gauge_bytes(&self) -> usize {
        self.lease.bytes()
    }
}
