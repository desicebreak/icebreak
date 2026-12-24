//! Run matching and coverage checks for on-demand font rules against a shaped Parley layout.

use std::ops::{ControlFlow, Range};

use crate::fonts::css::FontFamilyName;
use crate::fonts::shaped_runs::ShapedLayoutRuns;

use crate::fonts::collection::FontCollection;
use crate::fonts::locale::{Attributes, FontStyle, FontWeight, FontWidth};
use rune_core::tok::TextStyle;

use crate::fonts::aliases::FamilyAliases;
use crate::fonts::fallback::Route;
use crate::fonts::system_fonts::coverage::FamilyCoverage;
use crate::fonts::system_fonts::emoji_family_list;
use rune_text_types::Span;

use super::{FetchStatus, OnDemandState};

fn spans_are_disjoint(spans: &[Span]) -> bool {
    spans
        .windows(2)
        .all(|w| w[0].start <= w[0].end && w[0].end <= w[1].start)
        && spans.last().is_none_or(|s| s.start <= s.end)
}

fn spans_are_sorted(spans: &[Span]) -> bool {
    spans.windows(2).all(|w| w[0].start <= w[1].start)
}

fn ranges_are_disjoint<T>(ranges: &[(Range<usize>, T)]) -> bool {
    ranges
        .windows(2)
        .all(|w| w[0].0.start <= w[0].0.end && w[0].0.end <= w[1].0.start)
        && ranges.last().is_none_or(|(r, _)| r.start <= r.end)
}

fn span_attrs_from(
    style: TextStyle,
    spans: &[Span],
    at: usize,
    disjoint: bool,
    sorted: bool,
    cursor: &mut usize,
) -> (f32, bool, bool) {
    let mut weight = style.weight;
    let mut italic = style.italic;
    let mut is_mono = false;
    if disjoint {
        while *cursor < spans.len() && (spans[*cursor].end as usize) <= at {
            *cursor += 1;
        }
        if let Some(s) = spans.get(*cursor)
            && s.start < s.end
            && (s.start as usize) <= at
            && at < (s.end as usize)
        {
            if let Some(w) = s.weight {
                weight = w;
            }
            if s.italic {
                italic = true;
            }
            if s.mono {
                is_mono = true;
            }
        }
        return (weight, italic, is_mono);
    }
    for s in spans {
        if sorted && (s.start as usize) > at {
            break;
        }
        if s.start < s.end && (s.start as usize) <= at && at < (s.end as usize) {
            if let Some(w) = s.weight {
                weight = w;
            }
            if s.italic {
                italic = true;
            }
            if s.mono {
                is_mono = true;
            }
        }
    }
    (weight, italic, is_mono)
}

fn span_weight_italic_at(
    style: TextStyle,
    spans: &[Span],
    at: usize,
    disjoint: bool,
    sorted: bool,
) -> (f32, bool) {
    if disjoint {
        let mut cursor = spans.partition_point(|s| (s.end as usize) <= at);
        let (w, it, _) = span_attrs_from(style, spans, at, true, true, &mut cursor);
        return (w, it);
    }
    let mut cursor = 0;
    let (w, it, _) = span_attrs_from(style, spans, at, false, sorted, &mut cursor);
    (w, it)
}

fn stack_mentions_family(stack: &[FontFamilyName<'_>], target: &str) -> bool {
    stack.iter().any(|f| {
        matches!(f, FontFamilyName::Named(name) if name.eq_ignore_ascii_case(target))
    })
}

fn match_uncovered(
    state: &mut OnDemandState,
    urls: &mut Vec<String>,
    ch: char,
    weight: f32,
    italic: bool,
) {
    for i in 0..state.rules.len() {
        let url_idx = state.rules[i].url_idx;
        if state.urls[url_idx].status != FetchStatus::Idle || state.rules[i].family.is_some() {
            continue;
        }
        if state.rules[i].matches_weight(weight)
            && state.rules[i].matches_italic(italic)
            && state.rules[i].matches_char(ch)
            && let Some(url) = state.mark_loading(url_idx)
        {
            urls.push(url);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn collect_matching_urls(
    state: &mut OnDemandState,
    aliases: &FamilyAliases,
    fonts: &FontCollection,
    layout: &impl ShapedLayoutRuns,
    text: &str,
    style: TextStyle,
    spans: &[Span],
    sans: &[FontFamilyName<'_>],
    mono: &[FontFamilyName<'_>],
    span_families: &[(Range<usize>, Vec<FontFamilyName<'static>>)],
    script_families: &[(Range<usize>, Vec<FontFamilyName<'static>>)],
    routes: &[(Range<usize>, Route)],
    preferred_emoji: Option<&str>,
) -> Vec<String> {
    if text.is_empty() || !state.has_idle() {
        return Vec::new();
    }
    let mut urls = Vec::new();
    let spans_disjoint = spans_are_disjoint(spans);
    let spans_sorted = spans_disjoint || spans_are_sorted(spans);

    if state.has_idle_family_rules() {
        let emoji_families = match preferred_emoji {
            Some(list) if routes.iter().any(|(_, route)| *route == Route::Emoji) => {
                emoji_family_list(list)
            }
            _ => Vec::new(),
        };
        let has_any_emoji_route = !emoji_families.is_empty();
        let len = text.len();
        let emoji_cuts = if has_any_emoji_route { routes.len() * 2 } else { 0 };
        let mut cuts = Vec::with_capacity(
            2 + spans.len() * 2 + span_families.len() * 2 + script_families.len() * 2 + emoji_cuts,
        );
        cuts.push(0);
        cuts.push(len);
        for s in spans {
            if s.start < s.end && (s.mono || s.weight.is_some() || s.italic) {
                let a = (s.start as usize).min(len);
                let b = (s.end as usize).min(len);
                if text.is_char_boundary(a) {
                    cuts.push(a);
                }
                if text.is_char_boundary(b) {
                    cuts.push(b);
                }
            }
        }
        for (r, _) in span_families.iter().chain(script_families.iter()) {
            let a = r.start.min(len);
            let b = r.end.min(len);
            if text.is_char_boundary(a) {
                cuts.push(a);
            }
            if text.is_char_boundary(b) {
                cuts.push(b);
            }
        }
        if has_any_emoji_route {
            for (r, route) in routes {
                if *route != Route::Emoji {
                    continue;
                }
                let a = r.start.min(len);
                let b = r.end.min(len);
                if text.is_char_boundary(a) {
                    cuts.push(a);
                }
                if text.is_char_boundary(b) {
                    cuts.push(b);
                }
            }
        }
        rune_core::sort::sort_usize(&mut cuts);
        cuts.dedup();

        let span_fam_disjoint = ranges_are_disjoint(span_families);
        let script_fam_disjoint = ranges_are_disjoint(script_families);
        let routes_disjoint = has_any_emoji_route && ranges_are_disjoint(routes);
        let mut span_cursor = 0usize;
        let mut span_fam_cursor = 0usize;
        let mut script_fam_cursor = 0usize;
        let mut route_cursor = 0usize;

        for win in cuts.windows(2) {
            let (a, b) = (win[0], win[1]);
            if a >= b || !state.has_idle_family_rules() {
                continue;
            }
            let seg = &text[a..b];
            let (weight, italic, is_mono) =
                span_attrs_from(style, spans, a, spans_disjoint, spans_sorted, &mut span_cursor);
            let span_fam_stack = if span_fam_disjoint {
                while span_fam_cursor < span_families.len()
                    && span_families[span_fam_cursor].0.end <= a
                {
                    span_fam_cursor += 1;
                }
                span_families
                    .get(span_fam_cursor)
                    .filter(|(r, _)| r.start <= a && a < r.end)
                    .map(|(_, sf)| sf.as_slice())
            } else {
                span_families
                    .iter()
                    .rfind(|(r, _)| r.start <= a && a < r.end)
                    .map(|(_, sf)| sf.as_slice())
            };
            let active_stack: &[FontFamilyName<'_>] = if let Some(sf) = span_fam_stack {
                sf
            } else if !mono.is_empty() && is_mono {
                mono
            } else {
                sans
            };
            let script_stack = if script_fam_disjoint {
                while script_fam_cursor < script_families.len()
                    && script_families[script_fam_cursor].0.end <= a
                {
                    script_fam_cursor += 1;
                }
                script_families
                    .get(script_fam_cursor)
                    .filter(|(r, _)| r.start <= a && a < r.end)
                    .map(|(_, s)| s.as_slice())
            } else {
                script_families
                    .iter()
                    .rfind(|(r, _)| r.start <= a && a < r.end)
                    .map(|(_, s)| s.as_slice())
            };
            let seg_has_emoji = if !has_any_emoji_route {
                false
            } else if routes_disjoint {
                while route_cursor < routes.len() && routes[route_cursor].0.end <= a {
                    route_cursor += 1;
                }
                let mut k = route_cursor;
                let mut found = false;
                while k < routes.len() && routes[k].0.start < b {
                    if routes[k].1 == Route::Emoji && a < routes[k].0.end {
                        found = true;
                        break;
                    }
                    k += 1;
                }
                found
            } else {
                routes
                    .iter()
                    .any(|(r, route)| *route == Route::Emoji && r.start < b && a < r.end)
            };

            for i in 0..state.rules.len() {
                let url_idx = state.rules[i].url_idx;
                if state.urls[url_idx].status != FetchStatus::Idle {
                    continue;
                }
                let Some(target) = state.rules[i].family.as_deref() else {
                    continue;
                };
                if !state.rules[i].matches_weight(weight) || !state.rules[i].matches_italic(italic) {
                    continue;
                }
                let mentioned = stack_mentions_family(active_stack, target)
                    || script_stack.is_some_and(|s| stack_mentions_family(s, target))
                    || (seg_has_emoji && stack_mentions_family(&emoji_families, target));
                if !mentioned {
                    continue;
                }
                let matched = if state.rules[i].unicode_ranges.is_empty() {
                    true
                } else {
                    let mut cov: Option<Option<FamilyCoverage>> = None;
                    let rule = &state.rules[i];
                    seg.chars().any(|ch| {
                        if !rule.matches_char(ch) {
                            return false;
                        }
                        let cov = cov.get_or_insert_with(|| {
                            let id = aliases.resolve_id(fonts, target)?;
                            let font_style =
                                if italic { FontStyle::Italic } else { FontStyle::Normal };
                            let attributes =
                                Attributes::new(FontWidth::NORMAL, font_style, FontWeight::new(weight));
                            Some(FamilyCoverage::from_ids([id], attributes))
                        });
                        !cov.as_mut().is_some_and(|c| c.covers(fonts, ch))
                    })
                };
                if matched && let Some(url) = state.mark_loading(url_idx) {
                    urls.push(url);
                }
            }
        }
    }

    if state.has_idle_fallback_rules() {
        #[cfg(all(target_arch = "wasm32", target_os = "unknown", feature = "web-browser"))]
        let is_platform: fn(u64) -> bool = crate::fonts::platform_face::is_blob;
        #[cfg(not(all(target_arch = "wasm32", target_os = "unknown", feature = "web-browser")))]
        let is_platform: fn(u64) -> bool = |_| false;

        layout.for_each_uncovered_range(is_platform, |range| {
            let start = range.start.min(text.len());
            let end = range.end.min(text.len());
            if start < end && text.is_char_boundary(start) && text.is_char_boundary(end) {
                for (rel, ch) in text[start..end].char_indices() {
                    let (weight, italic) =
                        span_weight_italic_at(style, spans, start + rel, spans_disjoint, spans_sorted);
                    match_uncovered(state, &mut urls, ch, weight, italic);
                    if !state.has_idle_fallback_rules() {
                        return ControlFlow::Break(());
                    }
                }
            }
            ControlFlow::Continue(())
        });
    }

    urls
}