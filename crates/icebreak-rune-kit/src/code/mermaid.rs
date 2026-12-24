//! ```` ```mermaid ```` fences drawn as diagrams. `mermaid-rs-renderer` lays
//! the diagram out and writes SVG; Rune's `rune-svg` rasterises that, with
//! labels from DM Sans alone (never the system's fonts). Both run on a job's
//! thread ([`super::jobs`]) with a deadline, only for a block that is being
//! built, and the picture is kept by source, theme and scale.
//!
//! The renderer is held to what it can do for us: `fast_text_metrics` so it
//! neither scans the system's fonts nor writes its font cache under
//! `~/.cache`, and no call to its config loader, which reads a file. What it
//! is given is cut first (size, lines, parts) and its `%%{init}` directives,
//! which a sender could use to restyle it, go.

use std::{
    hash::{Hash, Hasher},
    sync::{Arc, OnceLock},
};

use mermaid_rs_renderer::{RenderOptions, Theme, render_with_options};
use rune::{Color, SvgRasterOptions};

use super::{
    jobs::Picture,
    palette::{Palette, hsl},
};
use crate::look::Look;

/// Source bytes, lines and parts a diagram may have.
pub const MAX_BYTES: usize = 16 * 1024;
const MAX_LINES: usize = 400;
const MAX_PARTS: usize = 150;
/// The SVG it makes, at most.
const MAX_SVG: usize = 512 * 1024;
/// A diagram is shown no wider or taller than this, in points.
pub const MAX_WIDTH: f32 = 720.0;
pub const MAX_HEIGHT: f32 = 600.0;
/// The most pixels on a side.
const MAX_SIDE: f32 = 4096.0;

/// `source` ready to draw, or none if it's over a limit. The `%%{init}`
/// directives are cut out.
pub fn admit(source: &str) -> Option<String> {
    if source.len() > MAX_BYTES || source.lines().count() > MAX_LINES {
        return None;
    }
    let cleaned = strip_directives(source);
    let parts = cleaned.matches(['[', '(', '{']).count()
        + cleaned.matches("--").count()
        + cleaned.matches("==").count();
    (parts <= MAX_PARTS && !cleaned.trim().is_empty()).then_some(cleaned)
}

/// `source` without its `%%{ ... }%%` directives, which can run over lines.
fn strip_directives(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(at) = rest.find("%%{") {
        out.push_str(&rest[..at]);
        rest = match rest[at..].find("}%%") {
            Some(end) => &rest[at + end + 3..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// What a picture of `source` is kept under.
pub fn key(source: &str, palette: &Palette, scale: f32) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (
        "mermaid",
        source,
        palette.key,
        scale.to_bits(),
        MAX_WIDTH.to_bits(),
    )
        .hash(&mut hasher);
    hasher.finish()
}

/// The theme's colours as the renderer's own `Theme`, light or dark.
pub struct Colours {
    dark: bool,
    ground: String,
    text: String,
    node: String,
    border: String,
    line: String,
    cluster: String,
    slices: [String; 12],
}

impl Colours {
    pub fn of(look: &Look) -> Self {
        let hex = |color: Color| color.hex()[..7].to_owned();
        Self {
            dark: Palette::dark(look),
            ground: hex(look.rail),
            text: hex(look.text),
            node: hex(look.raised),
            border: hex(look.secondary),
            line: hex(look.muted.mix(look.text, 0.4)),
            cluster: hex(look.rail.mix(look.text, 0.06)),
            slices: std::array::from_fn(|n| {
                let lightness = if Palette::dark(look) { 0.62 } else { 0.5 };
                hex(hsl(n as f32 * 30.0 + 200.0, 0.55, lightness))
            }),
        }
    }

    fn theme(&self) -> Theme {
        let mut theme = if self.dark {
            Theme::dark()
        } else {
            Theme::modern()
        };
        crate::fonts::SANS.clone_into(&mut theme.font_family);
        theme.background.clone_from(&self.ground);
        theme.text_color.clone_from(&self.text);
        theme.primary_text_color.clone_from(&self.text);
        theme.primary_color.clone_from(&self.node);
        theme.primary_border_color.clone_from(&self.border);
        theme.line_color.clone_from(&self.line);
        theme.secondary_color.clone_from(&self.cluster);
        theme.tertiary_color.clone_from(&self.node);
        theme.edge_label_background.clone_from(&self.ground);
        theme.cluster_background.clone_from(&self.cluster);
        theme.cluster_border.clone_from(&self.border);
        theme.sequence_actor_fill.clone_from(&self.node);
        theme.sequence_actor_border.clone_from(&self.border);
        theme.sequence_actor_line.clone_from(&self.line);
        theme.sequence_note_fill.clone_from(&self.cluster);
        theme.sequence_note_border.clone_from(&self.border);
        theme.sequence_activation_fill.clone_from(&self.cluster);
        theme.sequence_activation_border.clone_from(&self.border);
        theme.pie_colors.clone_from(&self.slices);
        theme.pie_stroke_color.clone_from(&self.ground);
        for slot in [
            &mut theme.pie_title_text_color,
            &mut theme.pie_section_text_color,
            &mut theme.pie_legend_text_color,
        ] {
            slot.clone_from(&self.text);
        }
        theme
    }
}

/// The diagram `source` as a picture at `scale` device pixels a point, and
/// the size to draw it at in points, or none when it can't be made.
pub fn picture(source: &str, colours: &Colours, scale: f32) -> Option<Picture> {
    let mut options = RenderOptions {
        theme: colours.theme(),
        ..RenderOptions::default()
    };
    options.layout.fast_text_metrics = true;
    let svg = render_with_options(source, options).ok()?;
    if svg.len() > MAX_SVG {
        return None;
    }
    rasterise(&svg, scale)
}

fn rasterise(svg: &str, scale: f32) -> Option<Picture> {
    let (width, height) = view_box(svg)?;
    let fit = (MAX_WIDTH / width).min(MAX_HEIGHT / height).min(1.0);
    let side = (width.max(height) * fit * scale).ceil().min(MAX_SIDE);
    let options = SvgRasterOptions::new(side as u32)
        .font_bytes(font())
        .fallback_family(crate::fonts::SANS);
    let (w, h, rgba) = rune::svg_rgba_with_options(svg.as_bytes(), &options).ok()?;
    Some(Picture::rgba(w, h, rgba))
}

/// The drawing's own size, from `viewBox="0 0 W H"`.
fn view_box(svg: &str) -> Option<(f32, f32)> {
    let head = svg.get(..svg.len().min(2048))?;
    let at = head.find("viewBox=\"")? + 9;
    let mut numbers = head[at..]
        .split('"')
        .next()?
        .split_whitespace()
        .map(str::parse::<f32>);
    let (_, _) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    let (width, height) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    (width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0)
        .then_some((width, height))
}

/// DM Sans, as one shared copy for every raster, made on the first.
fn font() -> Arc<[u8]> {
    static FONT: OnceLock<Arc<[u8]>> = OnceLock::new();
    FONT.get_or_init(|| Arc::from(crate::fonts::DM_SANS))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOW: &str =
        "flowchart LR\n  A[Start] --> B{Check}\n  B -->|yes| C[Done]\n  B -->|no| A\n";

    #[test]
    fn init_directives_are_cut_out_even_over_lines() {
        let cleaned = strip_directives(
            "%%{init: {\"theme\": \"dark\"}}%%\nflowchart TD\nA-->B\n%%{init:\n{x}\n}%%\nB-->C",
        );
        assert!(!cleaned.contains("%%{") && cleaned.contains("A-->B") && cleaned.contains("B-->C"));
        assert_eq!(strip_directives("a %%{ never closed"), "a ");
    }

    #[test]
    fn what_is_too_big_is_turned_away() {
        assert!(admit(FLOW).is_some());
        assert!(admit(&"A-->B\n".repeat(3000)).is_none());
        assert!(admit(&format!("flowchart TD\n{}", "N[x]-->M[y]\n".repeat(100))).is_none());
        assert!(admit(&"x".repeat(MAX_BYTES + 1)).is_none());
        assert!(admit("%%{init: {}}%%").is_none());
    }

    #[test]
    fn the_view_box_gives_the_size() {
        assert_eq!(
            view_box("<svg width=\"10\" viewBox=\"0 0 120.5 60\">"),
            Some((120.5, 60.0))
        );
        assert_eq!(view_box("<svg viewBox=\"0 0 0 5\">"), None);
        assert_eq!(view_box("<svg>"), None);
    }

    #[test]
    fn a_flowchart_becomes_a_picture_in_either_ground() {
        for look in [Look::default(), light()] {
            let picture = picture(FLOW, &Colours::of(&look), 2.0).expect("a picture");
            assert!(picture.width > 100 && picture.height > 50);
            assert!(picture.width <= MAX_SIDE as u32);
        }
    }

    #[test]
    fn bad_source_is_none_not_a_panic() {
        assert!(picture("this is not a diagram", &Colours::of(&Look::default()), 2.0).is_none());
    }

    #[test]
    fn rendering_neither_reads_system_fonts_nor_writes_a_cache() {
        // The renderer's font cache is `$XDG_CACHE_HOME/mmdr` or `~/.cache/mmdr`;
        // only its font measuring (off by `fast_text_metrics`) makes it.
        let caches = [
            std::env::var_os("XDG_CACHE_HOME").map(std::path::PathBuf::from),
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".cache")),
        ];
        let before: Vec<bool> = caches
            .iter()
            .map(|dir| dir.as_ref().is_some_and(|dir| dir.join("mmdr").exists()))
            .collect();
        picture(FLOW, &Colours::of(&Look::default()), 1.0).expect("a picture");
        for (dir, existed) in caches.iter().zip(before) {
            let now = dir.as_ref().is_some_and(|dir| dir.join("mmdr").exists());
            assert!(existed || !now, "{dir:?} gained an mmdr cache");
        }
    }

    fn light() -> Look {
        use icebreak_themes::theme::BUILT_IN;
        BUILT_IN
            .iter()
            .map(|b| Look::of(&b.theme))
            .find(|look| !Palette::dark(look))
            .expect("a light theme")
    }
}
