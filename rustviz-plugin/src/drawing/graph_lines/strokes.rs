//! What `lines` found, as strokes: for the page and for the trial's own
//! picture alike, each with its own places for lanes and rows. Standard
//! library only.
use super::lines::{seen, waits, Drawn, Ink, Piece, NOTHING, UNRUN};

/// How far below or above a dot a lane has reached its own place.
const SLANT: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Brush {
    /// It can be changed.
    Solid,
    /// It can be read.
    Hollow,
    /// It is lent to be changed.
    Lent,
    /// Thin: something is still here, but not the whole.
    Part,
    /// Double with short dashes: no value one could use.
    Unusable,
}

pub(crate) struct Stroke {
    pub points: Vec<(f64, f64)>,
    pub brush: Brush,
    /// Only other paths run code beside it: long dashes in its own brush.
    pub waits: bool,
    /// Code that never runs.
    pub dim: bool,
    /// The piece it is of, and which of its stretches.
    pub of: (usize, usize),
    pub rows: (usize, usize),
}

pub(crate) struct Bracket { pub points: [(f64, f64); 4], pub rows: (usize, usize), pub dashed: bool }

/// A piece row by row, so that a part of it that only waits shows as such.
pub(crate) fn stretches(d: &Drawn, p: &Piece) -> Vec<(usize, usize)> {
    let (a, b) = (d.rows[&p.from], d.rows[&p.to]);
    let mut stops: Vec<usize> = p.rows.iter().copied().filter(|r| a < *r && *r < b).collect();
    stops.insert(0, a);
    stops.push(b);
    stops.windows(2).map(|w| (w[0], w[1])).collect()
}

fn brush(d: &Drawn, state: &str) -> Brush {
    if state.starts_with("partly") { return Brush::Part; }
    if matches!(state, NOTHING | "soon" | "moved" | "barred" | "counted") || state.starts_with("maybe") { return Brush::Unusable; }
    if state.ends_with("+mut") { Brush::Lent } else if state.ends_with("+shared") || !d.writable { Brush::Hollow } else { Brush::Solid }
}

/// The lane a node's dot stands on; a piece leaves and meets others there.
fn lane_of(d: &Drawn, node: usize, else_: usize) -> usize { d.dots.iter().find(|x| x.node == node).map_or(else_, |x| x.lane) }

pub(crate) fn strokes(d: &Drawn, x: &dyn Fn(usize) -> f64, y: &dyn Fn(usize) -> f64) -> Vec<Stroke> {
    let mut out = Vec::new();
    for (i, p) in d.pieces.iter().enumerate() {
        let (a, b) = (d.rows[&p.from], d.rows[&p.to]);
        let (xa, xb, xl) = (x(lane_of(d, p.from, p.lane)), x(lane_of(d, p.to, p.lane)), x(p.lane));
        for (k, (from, to)) in stretches(d, p).into_iter().enumerate() {
            let mut points = vec![(if from == a { xa } else { xl }, y(from))];
            if from == a && xa != xl { points.push((xl, y(from) + SLANT)); }
            if to == b && xb != xl { points.push((xl, y(to) - SLANT)); }
            points.push((if to == b { xb } else { xl }, y(to)));
            let ink = if d.ink.is_empty() {
                if waits(d,p.from,from,to) { Ink::Wait } else { Ink::Here(p.state) }
            } else { d.ink[i][k] };
            let (brush, waits) = match ink {
                Ink::Wait => (brush(d, seen(&p.state)), true),
                Ink::Here(s) => (brush(d, seen(&s)), false),
            };
            out.push(Stroke { points, brush, waits, dim: p.state.starts_with(UNRUN), of: (i, k), rows: (from, to) });
        }
    }
    out
}

pub(crate) fn bracketed(p:&Piece) -> bool {
    !matches!(seen(&p.state), NOTHING | "soon" | "moved" | "barred" | "counted")
}

/// A reference's bracket: along each stretch on which it is in use, over all
/// its lanes. Dashed for `&`, unbroken for `&mut`.
pub(crate) fn brackets(d: &Drawn, x: &dyn Fn(usize) -> f64, y: &dyn Fn(usize) -> f64) -> Vec<Bracket> {
    if d.reference == "own" { return Vec::new(); }
    let live = |p: &&Piece| bracketed(p);
    let mut spans: Vec<(usize, usize, usize)> = d.pieces.iter().filter(live).map(|p| (d.rows[&p.from], d.rows[&p.to], p.lane)).collect();
    spans.sort_unstable();
    let mut whole: Vec<(usize, usize, usize)> = Vec::new();
    for (a, b, lane) in spans {
        match whole.last_mut() { Some(l) if a <= l.1 => (l.1, l.2) = (l.1.max(b), l.2.max(lane)), _ => whole.push((a, b, lane)) }
    }
    whole.into_iter().map(|(a, b, lane)| {
        // (Outside of every lane beside it, also one on which it isn't in use.)
        let lane = d.pieces.iter().filter(|p| d.rows[&p.from] < b && d.rows[&p.to] > a).map(|p| p.lane).fold(lane, usize::max);
        // (It leaves the line at its first dot and comes back at its last.)
        let at = |row: usize, last: bool| d.pieces.iter().filter(live).filter(|p| d.rows[if last { &p.to } else { &p.from }] == row)
            .map(|p| lane_of(d, if last { p.to } else { p.from }, p.lane)).max().unwrap_or(lane);
        let (first, end, side) = (x(at(a, false)), x(at(b, true)), x(lane) + 15.0);
        // It is out before a lane opens beside its line, and stays until the
        // last one has closed. (Those that open at its own first dot fan out
        // below it.)
        let slant = |start: usize, last: bool| {
            let beside = d.pieces.iter().filter(|p| p.lane > at(start, last) && d.rows[&p.from] < b && d.rows[&p.to] > a);
            let room = beside.map(|p| (y(d.rows[if last { &p.to } else { &p.from }]) - y(start)).abs()).fold(f64::MAX, f64::min);
            ((y(b) - y(a)) / 5.0).min(if room == 0.0 { SLANT } else { room })
        };
        Bracket { points: [(first, y(a)), (side, y(a) + slant(a, false)), (side, y(b) - slant(b, true)), (end, y(b))], rows: (a, b), dashed: d.reference != "mut" }
    }).collect()
}
