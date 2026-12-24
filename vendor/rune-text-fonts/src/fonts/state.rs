//! Encapsulated font state for [`crate::TextSystem`]: font collection, family slots, aliases,
//! loaded files, shared store handles, per-script fallbacks, per-family OpenType features,
//! tracking/hidden-axis caches, deferred PUA/on-demand font tracking, and pending invalidation
//! effects consumed by [`crate::TextSystem`].

use std::rc::Rc;
use std::sync::Arc;

use rune_core::tok::Family;
use rune_core::{HashMap as FxHashMap, HashSet as FxHashSet};
use rune_text_types::engine_types::Variation;

pub use super::active_ids::ActiveFamilyIdCache;
use super::aliases::FamilyAliases;
use super::blob::FontBlob as Blob;
use super::collection::{FontCollection as Collection, MatchedFace};
use super::css::FontFamilyName;
use super::face_weights;
use super::family_features::FamilyFeatureMap;
use super::hidden_axes::hidden_axes;
use super::lazy_pua::LazyPuaState;
use super::locale::{
    Attributes, FontStyle as RuneFontStyle, FontWeight as RuneFontWeight,
    FontWidth as RuneFontWidth, Language,
};
#[cfg(all(
    all(target_arch = "wasm32", target_os = "unknown"),
    feature = "web-browser"
))]
use super::platform_face;
use super::script_fonts::ScriptFallbackMap;
use super::shared_fonts::SharedCollectionState;
use super::system_fonts::{self, LoadedFiles, named_list};
use super::system_weight;
use super::trak::{Trak, Traks, font_trak};

/// Drops roughly half of `map`'s entries in place when a bounded cache reaches its cap,
/// avoiding full-clear cache cliffs without maintaining a separate LRU structure.
#[inline]
pub(crate) fn evict_half<K, V>(map: &mut FxHashMap<K, V>) {
    let mut keep = false;
    map.retain(|_, _| {
        keep = !keep;
        keep
    });
}

#[inline]
fn mix_u64(acc: &mut u64, val: u64) {
    *acc = (acc.rotate_left(5) ^ val).wrapping_mul(0x517cc1b727220a95);
}

#[inline]
fn mix_bytes(acc: &mut u64, bytes: &[u8]) {
    mix_u64(acc, bytes.len() as u64);
    let mut chunks = bytes.chunks_exact(8);
    for chunk in &mut chunks {
        let mut word = [0u8; 8];
        word.copy_from_slice(chunk);
        mix_u64(acc, u64::from_le_bytes(word));
    }
    let rem = chunks.remainder();
    if !rem.is_empty() {
        let mut word = [0u8; 8];
        word[..rem.len()].copy_from_slice(rem);
        mix_u64(acc, u64::from_le_bytes(word));
    }
}

/// Shaped-layout invalidation requested by a [`FontState`] mutation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontInvalidation {
    #[default]
    None,
    /// Additive system fallback registration: clear non-paragraph shaped caches and extend
    /// `fallback_chain` while retaining `paragraphs`.
    SystemFallback,
    /// Full font, family, feature, script, or language change: clear every shaped cache including
    /// `paragraphs`.
    DropAll,
}

impl FontInvalidation {
    #[inline]
    fn merge(&mut self, next: Self) {
        *self = match (*self, next) {
            (Self::DropAll, _) | (_, Self::DropAll) => Self::DropAll,
            (Self::SystemFallback, _) | (_, Self::SystemFallback) => Self::SystemFallback,
            (Self::None, Self::None) => Self::None,
        };
    }
}

/// Deferred side effects recorded by [`FontState`] mutators for [`crate::TextSystem`] to apply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct FontEffects {
    pub invalidation: FontInvalidation,
    pub sync_gauge: bool,
}

impl FontEffects {
    #[inline]
    pub fn is_empty(self) -> bool {
        self.invalidation == FontInvalidation::None && !self.sync_gauge
    }
}

/// Owned font collection, slot configuration, fallback discovery, and font-side metadata state.
///
/// The public `sans` and `mono` slot strings stay directly on [`crate::TextSystem`] as the single
/// source of truth and are passed by reference into the methods that read or update them.
#[doc(hidden)]
pub struct FontState {
    pub fonts: Collection,
    /// The slots' families as named; `sans` and `mono` are the lists text asks for.
    pub families: (String, String),
    /// The `choose_families` change these slots follow.
    pub chosen: u64,
    /// The language text shapes in, and the `set_language` change it follows.
    pub language: Option<Language>,
    pub language_epoch: u64,
    /// How many of the faces a web app adds after its first frame it registered (`full_faces`).
    pub faces_taken: usize,
    /// Whether this text system has the bundled cut-Inter fallback faces registered (cleared once
    /// full or app-supplied `"Inter"` faces replace them via `full_faces`).
    pub has_embedded_inter: bool,
    /// Optional per-instance embedded-Inter demand latch for parallel native unit tests.
    #[cfg(any(test, feature = "test-hooks"))]
    pub local_embedded_inter: Option<Arc<super::full_faces::EmbeddedInterDemand>>,
    /// Browser `document.fonts` generation last observed on `wasm32` (`platform_face`).
    #[cfg(all(
        all(target_arch = "wasm32", target_os = "unknown"),
        feature = "web-browser"
    ))]
    pub platform_font_gen: u32,
    pub symbol_families: Vec<&'static str>,
    /// The colour emoji family among `symbol_families`.
    pub emoji: Option<&'static str>,
    /// Opt-in app-preferred emoji family (`set_emoji_family`), tried ahead of selected
    /// active-stack colour fonts and the lazily loaded system `emoji` family on `Route::Emoji`.
    pub preferred_emoji: Option<String>,
    /// Opt-in per-script fallback families (`set_script_fallback`, `set_script_fonts`),
    /// tried after a run's own families and before mono-script, symbol, math, and system fallbacks.
    pub script_fallbacks: ScriptFallbackMap,
    /// The `set_script_fonts` / `choose_script_fallback` epoch this text system last followed.
    pub script_fonts_epoch: u64,
    /// Per-font-family default OpenType features (`set_family_features`),
    /// scoped strictly to runs resolved to each matching family.
    pub family_features: FamilyFeatureMap,
    /// Precomputed 64-bit hash of `family_features` (`0` when empty, keeping plain keys unchanged).
    pub family_features_hash: u64,
    /// The `set_family_features` / `choose_family_features` epoch this text system last followed.
    pub family_features_epoch: u64,
    /// Predicted primary font's per-family default OpenType features per `(Family, weight, italic)`.
    pub primary_family_features:
        FxHashMap<(Family, u32, bool), Option<Rc<[([u8; 4], u16)]>>>,
    /// Resolved font face `(blob_id, face_index)` -> per-family default OpenType features cache.
    pub family_feature_blobs: FxHashMap<(u64, u32), Option<Rc<[([u8; 4], u16)]>>>,
    /// The installed math families, once a text has needed them.
    pub math: Option<Vec<&'static str>>,
    /// The installed monospace families with Arabic and Hebrew (`fallback::MONO_SCRIPT_FAMILIES`),
    /// once a text has needed them: code keeps its columns in those scripts too.
    pub mono_scripts: Option<Vec<&'static str>>,
    /// The installed `Family::SystemMono` families, once a text has needed them.
    pub system_mono: Option<Vec<String>>,
    /// Whether the sans (`[0]`) or mono (`[1]`) slot names `ui-monospace` (see `family_list`).
    pub slot_system_mono: [bool; 2],
    /// Bit `i` is set once `fallback::SCRIPT_FONTS[i]` has been looked up.
    pub scripts: u64,
    pub font_files: LoadedFiles,
    /// Shared mutation coordinator when this text system shares the default font collection.
    pub shared_fonts: Option<Arc<SharedCollectionState>>,
    /// The system fonts looked up so far, and the app's own (`load_fallbacks`).
    pub fallbacks: system_fonts::Fallbacks,
    /// The loaded system faces' families, for the face DirectWrite picks (`system_weight`).
    pub system_faces: system_weight::Faces,
    /// Localized and alternate family-name aliases mapping into `self.fonts`.
    pub family_aliases: FamilyAliases,
    /// Installed families looked up by name (`load_installed`), lowercase.
    pub installed: FxHashSet<String>,
    /// Raw CSS family lists already resolved by `load_installed` (non-emoji mode).
    pub installed_lists: FxHashSet<String>,
    #[cfg(any(test, feature = "test-hooks"))]
    pub installed_list_parses: u32,
    pub fonts_gauge: procwatch::Lease,
    pub traks: Traks,
    /// The `trak` table of the first font of a family slot at a weight, upright or italic.
    pub primary_traks: FxHashMap<(Family, u32, bool), Option<Rc<Trak>>>,
    /// The hidden-axis coordinates (`hidden_axes`) of the same first font.
    pub primary_axes: FxHashMap<(Family, u32, bool), Rc<[Variation]>>,
    /// Cached ascent/descent per em of the first font of a family slot at `(Family, weight, italic)`.
    pub primary_extents: FxHashMap<(Family, u32, bool), Option<(f32, f32)>>,
    primary_extents_epoch: u64,
    /// When `true` (`TextSystem::with_config`), never reads or mutates global font/measurement state.
    pub isolated: bool,
    /// Optional per-instance deferred PUA font state (`FontConfig::lazy_pua_fonts`).
    pub local_lazy_pua: Option<Box<LazyPuaState>>,
    /// The `register_lazy_pua_fonts` epoch this text system last observed.
    pub lazy_pua_reg_epoch: u64,
    /// Optional per-instance on-demand font state for isolated unit tests.
    #[cfg(any(test, feature = "test-hooks"))]
    pub local_on_demand: Option<Box<super::on_demand::LocalOnDemand>>,
    /// The `on_demand::reg_epoch` this text system last observed.
    pub on_demand_reg_epoch: u64,
    /// The `on_demand::fallback_epoch` this text system last observed.
    pub on_demand_fallback_epoch: u64,
    /// Optional per-instance OS system-font discovery override (`None` inherits process switch).
    pub system_fonts: Option<bool>,
    /// Whether any layout shaped in the current `shaped_epoch` produced a `.notdef` glyph or
    /// deferred an async fallback lookup. Synchronous fallback registration only invalidates
    /// earlier shaped caches and advances `shaped_epoch` when this is set.
    pub has_unresolved_fallback: bool,
    /// Cached resolved active `FamilyId` slices for fallback coverage checks.
    pub active_ids: ActiveFamilyIdCache,
    /// Monotonic counter bumped on every font invalidation so `active_ids` drops stale entries.
    pub invalidation_epoch: u64,
    /// Monotonic counter bumped on internal `FontState` fallback-list mutations.
    state_epoch: u64,
    pending_effects: FontEffects,
}

impl FontState {
    /// Builds an unallocated placeholder [`FontState`] matching `TextSystem::empty()`.
    pub fn empty() -> Self {
        Self {
            fonts: Collection::new(),
            families: (String::new(), String::new()),
            chosen: 0,
            language: None,
            language_epoch: 0,
            faces_taken: 0,
            has_embedded_inter: false,
            #[cfg(any(test, feature = "test-hooks"))]
            local_embedded_inter: None,
            #[cfg(all(
                all(target_arch = "wasm32", target_os = "unknown"),
                feature = "web-browser"
            ))]
            platform_font_gen: platform_face::generation(),
            symbol_families: Vec::new(),
            emoji: None,
            preferred_emoji: None,
            script_fallbacks: std::collections::BTreeMap::new(),
            script_fonts_epoch: 0,
            family_features: std::collections::BTreeMap::new(),
            family_features_hash: 0,
            family_features_epoch: 0,
            primary_family_features: Default::default(),
            family_feature_blobs: Default::default(),
            math: None,
            mono_scripts: None,
            system_mono: None,
            slot_system_mono: [false; 2],
            scripts: 0,
            font_files: LoadedFiles::new(),
            shared_fonts: None,
            fallbacks: system_fonts::Fallbacks::default(),
            system_faces: Default::default(),
            family_aliases: Default::default(),
            installed: Default::default(),
            installed_lists: Default::default(),
            #[cfg(any(test, feature = "test-hooks"))]
            installed_list_parses: 0,
            fonts_gauge: procwatch::Lease::empty(&super::FONTS_GAUGE),
            traks: Traks::new(),
            primary_traks: Default::default(),
            primary_axes: Default::default(),
            primary_extents: Default::default(),
            primary_extents_epoch: 0,
            isolated: false,
            local_lazy_pua: None,
            lazy_pua_reg_epoch: 0,
            #[cfg(any(test, feature = "test-hooks"))]
            local_on_demand: None,
            on_demand_reg_epoch: 0,
            on_demand_fallback_epoch: 0,
            system_fonts: None,
            has_unresolved_fallback: false,
            active_ids: ActiveFamilyIdCache::default(),
            invalidation_epoch: 0,
            state_epoch: 0,
            pending_effects: FontEffects::default(),
        }
    }

    #[inline]
    pub(crate) fn bump_state_epoch(&mut self) {
        self.state_epoch = self.state_epoch.wrapping_add(1);
    }

    #[inline]
    pub fn take_effects(&mut self) -> FontEffects {
        std::mem::take(&mut self.pending_effects)
    }

    #[inline]
    pub fn clear_pending_invalidation(&mut self) {
        self.pending_effects.invalidation = FontInvalidation::None;
    }

    #[inline]
    pub fn clear_primary_caches(&mut self) {
        self.primary_traks.clear();
        self.primary_axes.clear();
        self.primary_extents.clear();
        self.primary_family_features.clear();
        self.family_feature_blobs.clear();
    }

    pub fn release_primary_caches(&mut self) {
        self.primary_traks = Default::default();
        self.primary_axes = Default::default();
        self.primary_extents = Default::default();
        self.primary_extents_epoch = 0;
        self.primary_family_features = Default::default();
        self.family_feature_blobs = Default::default();
        self.active_ids.clear();
    }

    pub fn drop_shaped(&mut self) {
        self.has_unresolved_fallback = false;
        self.clear_primary_caches();
        self.invalidation_epoch = self.invalidation_epoch.wrapping_add(1);
        self.bump_state_epoch();
        self.pending_effects
            .invalidation
            .merge(FontInvalidation::DropAll);
    }

    pub fn invalidate_for_system_fallback(&mut self) {
        self.has_unresolved_fallback = false;
        self.clear_primary_caches();
        self.invalidation_epoch = self.invalidation_epoch.wrapping_add(1);
        self.bump_state_epoch();
        self.pending_effects
            .invalidation
            .merge(FontInvalidation::SystemFallback);
    }

    pub fn drop_shaped_if_unresolved(&mut self) {
        if self.has_unresolved_fallback {
            self.invalidate_for_system_fallback();
        }
        self.sync_fonts_gauge();
    }

    #[inline]
    pub fn sync_fonts_gauge(&mut self) {
        self.pending_effects.sync_gauge = true;
    }

    #[inline]
    pub fn allows_system_fonts(&self) -> bool {
        match self.system_fonts {
            Some(false) => false,
            Some(true) | None => system_fonts::system_fonts_enabled(),
        }
    }

    /// Loads the installed families CSS family list `list` names that aren't registered, by name.
    pub fn load_installed(&mut self, slot: (&str, &str), list: &str) {
        self.load_installed_maybe_async(slot, list, false);
    }

    /// Loads any installed system font families named by `list` for preferred emoji resolution.
    pub fn load_installed_emoji(&mut self, slot: (&str, &str), list: &str) {
        self.load_installed_maybe_async(slot, list, true);
    }

    /// The installed `Family::SystemMono` families, loading them the first time.
    pub fn system_mono(&mut self) -> &[String] {
        self.load_system_mono_maybe_async()
    }

    fn active_ids_epoch(&self, slot: (&str, &str)) -> u64 {
        let mut h = 0u64;
        mix_u64(&mut h, self.state_epoch);
        mix_u64(&mut h, self.invalidation_epoch);
        mix_u64(&mut h, self.fonts.mutation_epoch());
        mix_u64(
            &mut h,
            self.shared_fonts.as_deref().map_or(0, |s| s.mutation_epoch()),
        );
        mix_u64(&mut h, self.family_aliases.len() as u64);
        mix_u64(&mut h, self.font_files.len() as u64);
        mix_u64(
            &mut h,
            if self.isolated {
                self.faces_taken as u64
            } else {
                super::full_faces::count() as u64
            },
        );
        mix_u64(&mut h, self.faces_taken as u64);
        mix_u64(
            &mut h,
            if self.isolated {
                self.local_lazy_pua
                    .as_deref()
                    .map_or(0, |s| s.families().len() as u64)
            } else {
                super::lazy_pua::materialized_epoch()
            },
        );
        mix_u64(&mut h, u64::from(self.fallbacks.symbols));
        mix_bytes(&mut h, slot.0.as_bytes());
        mix_bytes(&mut h, slot.1.as_bytes());
        #[cfg(any(test, feature = "test-hooks"))]
        {
            if let Some(e) = self.emoji {
                mix_u64(&mut h, 1);
                mix_bytes(&mut h, e.as_bytes());
            } else {
                mix_u64(&mut h, 0);
            }
            mix_u64(&mut h, self.symbol_families.len() as u64);
            for &s in &self.symbol_families {
                mix_bytes(&mut h, s.as_bytes());
            }
            if let Some(m) = self.math.as_deref() {
                mix_u64(&mut h, m.len() as u64 + 1);
                for &s in m {
                    mix_bytes(&mut h, s.as_bytes());
                }
            }
            if let Some(ms) = self.mono_scripts.as_deref() {
                mix_u64(&mut h, ms.len() as u64 + 1);
                for &s in ms {
                    mix_bytes(&mut h, s.as_bytes());
                }
            }
            if let Some(sm) = self.system_mono.as_deref() {
                mix_u64(&mut h, sm.len() as u64 + 1);
                for s in sm {
                    mix_bytes(&mut h, s.as_bytes());
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            mix_u64(&mut h, u64::from(self.windows_fast_path_dir().is_some()));
        }
        h
    }

    pub fn sync_active_ids(&mut self, slot: (&str, &str)) {
        let epoch = self.active_ids_epoch(slot);
        self.active_ids.sync(epoch);
    }

    #[inline]
    fn ensure_bundled_inter_for_weight(&mut self, weight: f32) {
        #[cfg(all(
            not(all(target_arch = "wasm32", target_os = "unknown")),
            any(any(test, feature = "test-hooks"), feature = "embedded-sans"),
        ))]
        {
            let has_overrides = face_weights::has_declared();
            self.ensure_bundled_inter_for_weight_with(
                weight,
                has_overrides,
                face_weights::declared_snapshot,
            );
        }
        #[cfg(not(all(
            not(all(target_arch = "wasm32", target_os = "unknown")),
            any(any(test, feature = "test-hooks"), feature = "embedded-sans"),
        )))]
        let _ = weight;
    }

    #[cfg(all(
        not(all(target_arch = "wasm32", target_os = "unknown")),
        any(any(test, feature = "test-hooks"), feature = "embedded-sans"),
    ))]
    #[inline]
    pub fn ensure_bundled_inter_for_weight_with(
        &mut self,
        weight: f32,
        has_overrides: bool,
        faces: impl FnOnce() -> &'static [face_weights::FaceWeights],
    ) {
        if !has_overrides && (!weight.is_finite() || weight <= 400.0) {
            return;
        }
        let Some(shared) = self.shared_fonts.as_ref() else {
            return;
        };
        let needed = super::default_fonts::BundledInterMask::for_weight(weight, has_overrides);
        if shared.ensure_bundled_inter_with_faces(&mut self.fonts, needed, faces) {
            self.primary_traks.clear();
            self.primary_axes.clear();
            self.primary_extents.clear();
            self.bump_state_epoch();
            self.sync_fonts_gauge();
        }
    }

    /// The `trak` table of the font text in `family` at `weight` shapes with first.
    pub fn primary_trak(
        &mut self,
        slot: (&str, &str),
        family: Family,
        weight: f32,
        italic: bool,
    ) -> Option<Rc<Trak>> {
        self.ensure_bundled_inter_for_weight(weight);
        let key = (family, weight.to_bits(), italic);
        if let Some(trak) = self.primary_traks.get(&key) {
            return trak.clone();
        }
        let font = self.primary_font(slot, family, weight, italic);
        let trak = font.and_then(|f| font_trak(&mut self.traks, f.face.blob(), f.face.index()));
        if !self.primary_traks.contains_key(&key) && self.primary_traks.len() >= 256 {
            evict_half(&mut self.primary_traks);
        }
        self.primary_traks.insert(key, trak.clone());
        trak
    }

    /// The hidden-axis coordinates (`hidden_axes`) of the font text in `family` at `weight`
    /// shapes with first.
    pub fn primary_axes(
        &mut self,
        slot: (&str, &str),
        family: Family,
        weight: f32,
        italic: bool,
    ) -> Rc<[Variation]> {
        self.ensure_bundled_inter_for_weight(weight);
        let key = (family, weight.to_bits(), italic);
        if let Some(axes) = self.primary_axes.get(&key) {
            return axes.clone();
        }
        let font = self.primary_font(slot, family, weight, italic);
        let axes: Rc<[Variation]> = font
            .and_then(|f| {
                rune_font::FontRef::from_index(f.face.blob().as_ref(), f.face.index())
                    .ok()
                    .map(|r| hidden_axes(&r, weight))
            })
            .unwrap_or_default()
            .into();
        if !self.primary_axes.contains_key(&key) && self.primary_axes.len() >= 256 {
            evict_half(&mut self.primary_axes);
        }
        self.primary_axes.insert(key, axes.clone());
        axes
    }

    /// The ascent and descent per em of the font text in `family` at `weight` shapes with first.
    pub fn primary_extents(
        &mut self,
        slot: (&str, &str),
        family: Family,
        weight: f32,
        italic: bool,
    ) -> Option<(f32, f32)> {
        self.ensure_bundled_inter_for_weight(weight);
        let epoch = self.active_ids_epoch(slot);
        if self.primary_extents_epoch != epoch {
            self.primary_extents.clear();
            self.primary_extents_epoch = epoch;
        }
        let key = (family, weight.to_bits(), italic);
        if let Some(&extents) = self.primary_extents.get(&key) {
            return extents;
        }
        let extents = self.primary_font(slot, family, weight, italic).and_then(|font| {
            let face =
                rune_font::FontRef::from_index(font.face.blob().as_ref(), font.face.index()).ok()?;
            let m = face.scaled_metrics(None, &[]);
            let em = f32::from(m.units_per_em.max(1));
            Some((m.ascent / em, -m.descent / em))
        });
        let post_epoch = self.active_ids_epoch(slot);
        if post_epoch != epoch {
            self.primary_extents.clear();
            self.primary_extents_epoch = post_epoch;
        }
        if !self.primary_extents.contains_key(&key) && self.primary_extents.len() >= 256 {
            evict_half(&mut self.primary_extents);
        }
        self.primary_extents.insert(key, extents);
        extents
    }

    /// The font text in `family` at `weight` shapes with first.
    pub fn primary_font(
        &mut self,
        slot: (&str, &str),
        family: Family,
        weight: f32,
        italic: bool,
    ) -> Option<MatchedFace> {
        self.ensure_bundled_inter_for_weight(weight);
        if self.needs_system_mono(family, false) {
            self.system_mono();
        }
        if let Family::Named(list) = family {
            self.load_installed(slot, list);
        }
        let style = if italic {
            RuneFontStyle::Italic
        } else {
            RuneFontStyle::Normal
        };
        let attrs = Attributes::new(RuneFontWidth::NORMAL, style, RuneFontWeight::new(weight));
        let first = match family {
            Family::Sans => {
                let ids = self.slot_named_family_ids(slot, false);
                self.fonts.first_matching_face(&ids, attrs)
            }
            Family::Mono => {
                let ids = self.slot_named_family_ids(slot, true);
                self.fonts.first_matching_face(&ids, attrs)
            }
            Family::Named(list) => {
                let slot_ids = self.slot_named_family_ids(slot, false);
                let mut ids = Vec::with_capacity(slot_ids.len() + 4);
                let system = self.system_mono.as_deref().unwrap_or_default();
                for entry in named_list(list, system) {
                    if let FontFamilyName::Named(name) = entry
                        && let Some(id) = self.family_aliases.resolve_id(&self.fonts, &name)
                        && !ids.contains(&id)
                    {
                        ids.push(id);
                    }
                }
                for &id in slot_ids.iter() {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                self.fonts.first_matching_face(&ids, attrs)
            }
            Family::SystemMono => {
                let slot_ids = self.slot_named_family_ids(slot, true);
                let mut ids = Vec::with_capacity(slot_ids.len() + 4);
                let system = self.system_mono.as_deref().unwrap_or_default();
                for name in system {
                    if let Some(id) = self.family_aliases.resolve_id(&self.fonts, name)
                        && !ids.contains(&id)
                    {
                        ids.push(id);
                    }
                }
                for &id in slot_ids.iter() {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                self.fonts.first_matching_face(&ids, attrs)
            }
        };
        #[cfg(all(
            all(target_arch = "wasm32", target_os = "unknown"),
            feature = "web-browser"
        ))]
        if first.is_none() {
            let fallback_ids: Vec<FamilyId> = platform_face::FAMILY
                .iter()
                .filter_map(|name| self.fonts.family_id(name))
                .collect();
            return self.fonts.first_matching_face(&fallback_ids, attrs);
        }
        first
    }

    pub fn add_static_font_bytes(
        &mut self,
        slot: (&str, &str),
        bytes: &'static [u8],
    ) -> Vec<String> {
        let Some(blob) = super::woff2::normalize_static_font(bytes) else {
            return Vec::new();
        };
        self.register_local_blob(slot, blob)
    }

    pub fn add_font_bytes_inner(
        &mut self,
        slot: (&str, &str),
        bytes: Arc<[u8]>,
    ) -> Vec<String> {
        let Some(arc) = super::woff2::decode_if_woff2(bytes, super::full_faces::MAX_FONT_BYTES)
        else {
            return Vec::new();
        };
        self.register_local_blob(slot, Blob::from_arc_slice(arc))
    }

    fn register_local_blob(&mut self, slot: (&str, &str), blob: Blob) -> Vec<String> {
        let ids =
            face_weights::register_blob_normalized(&mut self.fonts, &mut self.family_aliases, blob);
        let mut names = Vec::with_capacity(ids.len());
        for id in ids {
            if !self.fallbacks.own_families.contains(&id) {
                self.fallbacks.own_families.push(id);
            }
            if let Some(name) = self.fonts.family_name(id) {
                let owned = name.to_string();
                if !names.contains(&owned) {
                    names.push(owned);
                }
            }
        }
        if !names.is_empty() {
            if let Some(shared) = &self.shared_fonts {
                shared.bump_mutation_epoch();
            }
            self.fallbacks.clear_color_family_cache();
            self.sync_cjk_fallbacks(slot);
            self.drop_shaped();
            self.sync_fonts_gauge();
        }
        names
    }

    pub fn private_font_metadata_bytes(&self, color_faces_bytes: usize) -> usize {
        let installed_bytes = self
            .installed
            .capacity()
            .saturating_mul(std::mem::size_of::<String>().saturating_add(1))
            .saturating_add(self.installed.iter().map(String::capacity).sum::<usize>())
            .saturating_add(
                self.installed_lists
                    .capacity()
                    .saturating_mul(std::mem::size_of::<String>().saturating_add(1)),
            )
            .saturating_add(
                self.installed_lists
                    .iter()
                    .map(String::capacity)
                    .sum::<usize>(),
            );
        super::trak::traks_heap_bytes(&self.traks)
            .saturating_add(self.system_faces.heap_bytes())
            .saturating_add(color_faces_bytes)
            .saturating_add(self.family_aliases.private_heap_bytes())
            .saturating_add(self.font_files.private_heap_bytes())
            .saturating_add(installed_bytes)
    }

    pub fn shared_font_collection_bytes(&mut self) -> u64 {
        if self.shared_fonts.is_none() {
            return 0;
        }
        super::collection_heap_bytes(&self.fonts)
            .saturating_add(self.family_aliases.shared_heap_bytes())
            .saturating_add(self.font_files.shared_heap_bytes()) as u64
    }

    pub fn flush_fonts_gauge(&mut self, color_faces_bytes: usize) {
        self.pending_effects.sync_gauge = false;
        if !procwatch::gauges_enabled() {
            return;
        }
        let mut bytes = self.private_font_metadata_bytes(color_faces_bytes);
        if let Some(shared) = self.shared_fonts.as_ref() {
            shared.set_collection_gauge(super::collection_heap_bytes(&self.fonts));
        } else {
            bytes = bytes.saturating_add(super::collection_heap_bytes(&self.fonts));
        }
        self.fonts_gauge.set(bytes);
    }

    #[cfg(any(test, feature = "test-hooks"))]
    pub fn fonts_gauge_bytes(&self) -> usize {
        self.fonts_gauge
            .bytes()
            .saturating_add(self.active_ids.gauge_bytes())
    }
}
