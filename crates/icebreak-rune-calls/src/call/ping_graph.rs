//! The connection's pings over the last five minutes: a smooth line across
//! the graph's whole width, however few they are, the newest at the right,
//! over a scale up to a round number.

use icebreak_model::call_details as words;
use rune::{Color, El, Path, Shape, ShapeGradient, canvas_with, col, el, row, text};

use icebreak_rune_kit::look::{Look, type_};

const HEIGHT: f32 = 88.0;
/// How thick the line is.
const LINE: f32 = 2.0;
/// The dot at the newest ping.
const DOT: f32 = 3.0;

/// The graph, its line in `ink`.
pub(super) fn view(look: &Look, pings: &[u16], ink: Color) -> El {
    let (levels, top) = words::graph(pings);
    let mark = |ping: u32| {
        text(words::milliseconds(ping))
            .font(type_::SMALL)
            .color(look.muted)
    };
    let grid = look.line;
    row()
        .key("call/pings")
        .w_full()
        .gap(8.0)
        .child(
            col()
                .h(HEIGHT)
                .items_end()
                .justify_between()
                .child(mark(top))
                .child(mark(top / 2))
                .child(mark(0)),
        )
        .child(
            el().grow(1.0).min_w(0.0).h(HEIGHT).child(
                canvas_with(move |size, _| draw(&levels, size, ink, grid))
                    .w_full()
                    .h(HEIGHT),
            ),
        )
}

fn draw(levels: &[f32], [width, height]: [f32; 2], ink: Color, grid: Color) -> Shape {
    // The scale's rules, each level with the middle of its words.
    let (top, bottom) = (8.0, height - 8.0);
    let mut shape = Shape::new();
    for at in [top, (top + bottom) / 2.0, bottom] {
        let at = at.floor() + 0.5;
        shape = shape.stroke(vec![[0.0, at], [width, at]], 1.0, grid);
    }
    let points = places(levels, width - DOT, top, bottom);
    let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
        return shape;
    };
    let line = curve(Path::new().move_to(first), &points);
    let area = curve(
        Path::new().move_to([first[0], bottom]).line_to(first),
        &points,
    )
    .line_to([last[0], bottom])
    .close();
    let fade = ShapeGradient::linear(
        [0.0, top],
        [0.0, bottom],
        [(0.0, ink.alpha(0.35)), (1.0, ink.alpha(0.0))],
    );
    shape
        .fill_path_gradient(&area, fade)
        .stroke_path(&line, LINE, rune::LineCap::Round, ink)
        .fill_path(
            &Path::arc(last, DOT, 0.0, std::f32::consts::TAU).close(),
            ink,
        )
}

/// Where each level goes, from the left edge to `right`; one alone is a
/// level line.
fn places(levels: &[f32], right: f32, top: f32, bottom: f32) -> Vec<[f32; 2]> {
    let y = |level: f32| bottom - level * (bottom - top);
    if let [only] = levels {
        return vec![[0.0, y(*only)], [right, y(*only)]];
    }
    let step = right / levels.len().saturating_sub(1).max(1) as f32;
    levels
        .iter()
        .enumerate()
        .map(|(at, &level)| [at as f32 * step, y(level)])
        .collect()
}

/// `path`, at the first of `points`, through the rest: a curve that never
/// goes above or below the two points it's between, so it shows no ping
/// that wasn't.
fn curve(mut path: Path, points: &[[f32; 2]]) -> Path {
    let rise = |at: usize| Some(points.get(at + 1)?[1] - points.get(at)?[1]);
    // How far the curve climbs in a step's width as it passes a point.
    let climb = |at: usize| {
        let before = at.checked_sub(1).and_then(rise).unwrap_or(0.0);
        let after = rise(at).unwrap_or(0.0);
        if before * after <= 0.0 {
            0.0
        } else {
            2.0 * before * after / (before + after)
        }
    };
    for (at, pair) in points.windows(2).enumerate() {
        let ([x0, y0], [x1, y1]) = (pair[0], pair[1]);
        // A steady ping is one straight line: the short pieces a curve is
        // drawn in would show along it, a bead where each two meet.
        if y0 == y1 {
            if points.get(at + 2).is_none_or(|&[_, y2]| y2 != y1) {
                path = path.line_to([x1, y1]);
            }
            continue;
        }
        let third = (x1 - x0) / 3.0;
        path = path.cubic_to(
            [x0 + third, y0 + climb(at) / 3.0],
            [x1 - third, y1 - climb(at + 1) / 3.0],
            [x1, y1],
        );
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_spans_the_width_and_stays_between_its_pings() {
        assert!(places(&[], 100.0, 0.0, 50.0).is_empty());
        assert_eq!(
            places(&[0.5], 100.0, 0.0, 50.0),
            [[0.0, 25.0], [100.0, 25.0]]
        );
        let points = places(&[0.2, 0.2, 1.0, 0.4], 90.0, 0.0, 50.0);
        assert_eq!((points[0][0], points[3][0]), (0.0, 90.0));
        let [_, low, _, high] = curve(Path::new().move_to(points[0]), &points)
            .bounds()
            .unwrap();
        assert!(low >= -0.01 && high <= 40.01, "{low} to {high}");
    }
}
