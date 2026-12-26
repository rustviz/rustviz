//! What `lines` found, as strokes: for the page and for the trial's own
//! picture alike, each with its own places for lanes and rows. Standard
//! library only.
use super::lines::{seen, waits, Drawn, Ink, Piece, NOTHING, UNRUN};

/// How far below or above a dot a lane has reached its own place.
const SLANT: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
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

pub struct Stroke {
    pub points: Vec<(f64, f64)>,
    pub inlets: Vec<[(f64,f64);2]>,
    pub brush: Brush,
    /// Only other paths run code beside it: long dashes in its own brush.
    pub waits: bool,
    /// Code that never runs.
    pub dim: bool,
    /// The piece it is of, and which of its stretches.
    pub of: (usize, usize),
    pub rows: (usize, usize),
}

pub struct Bracket { pub points: [(f64, f64); 4], pub rows: (usize, usize), pub dashed: bool }

/// A piece row by row, so that a part of it that only waits shows as such.
pub fn stretches(d: &Drawn, p: &Piece) -> Vec<(usize, usize)> {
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

pub fn strokes(d: &Drawn, x: &dyn Fn(usize) -> f64, y: &dyn Fn(usize) -> f64) -> Vec<Stroke> {
    strokes_at(d, x, y, &|_,lane|x(lane))
}

/// Use the incident dot's position only where a stroke starts or
/// stops. The lane between dots still belongs to the binding.
pub fn strokes_at(d: &Drawn, x: &dyn Fn(usize) -> f64, y: &dyn Fn(usize) -> f64,
                  anchor:&dyn Fn(usize,usize)->f64) -> Vec<Stroke> {
    let mut out = Vec::new();
    for (i, p) in d.pieces.iter().enumerate() {
        let (a, b) = (d.rows[&p.from], d.rows[&p.to]);
        let (xa, xb, xl) = (anchor(a,d.meets[&p.from]), anchor(b,*d.landings.get(&i).unwrap_or(&d.meets[&p.to])), x(p.lane));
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
            let inlets=if from==a {
                d.inlets.get(&p.from).into_iter().flatten().map(|&arm|
                    [(anchor(from,arm),y(from)),(xl,y(from)+SLANT)]).collect()
            } else {vec![]};
            out.push(Stroke { points, inlets, brush, waits, dim: p.state.starts_with(UNRUN), of: (i, k), rows: (from, to) });
        }
    }
    out
}

pub fn bracketed(p:&Piece) -> bool {
    !matches!(seen(&p.state), NOTHING | "soon" | "moved" | "barred" | "counted")
}

/// A reference's bracket: along each stretch on which it is in use, over all
/// its lanes. Dashed for `&`, unbroken for `&mut`.
pub fn brackets(d: &Drawn, x: &dyn Fn(usize) -> f64, y: &dyn Fn(usize) -> f64) -> Vec<Bracket> {
    brackets_at(d, x, y, &|_,_| 15., &|_|false)
}

/// Extra room for the head of an arrow entering the strand from
/// the left. Decide the width once per continuous reference.
pub fn brackets_at(d: &Drawn, x: &dyn Fn(usize) -> f64, y: &dyn Fn(usize) -> f64,
                   separation: &dyn Fn(usize, usize) -> f64, paired: &dyn Fn(usize)->bool) -> Vec<Bracket> {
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
        // At a shared end the strand meets the binding. Where
        // both have a dot, each line instead reaches its own.
        let at = |row: usize, last: bool| d.pieces.iter().filter(live).filter(|p| d.rows[if last { &p.to } else { &p.from }] == row)
            .map(|p| d.meets[&if last { p.to } else { p.from }]).max().unwrap_or(lane);
        let side = x(lane) + separation(a,b);
        let first = if paired(a) { side } else { x(at(a, false)) };
        let end = if paired(b) { side } else { x(at(b, true)) };
        // It is out before a lane opens beside its line, and stays until the
        // last one has closed. (Those that open at its own first dot fan out
        // below it.)
        let slant = |start: usize, last: bool| {
            let beside = d.pieces.iter().filter(|p| p.lane > at(start, last) && d.rows[&p.from] < b && d.rows[&p.to] > a);
            let room = beside.map(|p| (y(d.rows[if last { &p.to } else { &p.from }]) - y(start)).abs()).fold(f64::MAX, f64::min);
            // Beside the first and last rows a short interval must
            // have its own pointer target. Clear the holder in one
            // row even when the reference lasts for many more.
            let row=if last {b.saturating_sub(1)} else {a+1};
            let reach=(y(row)-y(start)).abs();
            ((y(b)-y(a))/5.0).min(if room==0.0 {SLANT} else {room}).min(reach)
        };
        Bracket { points: [(first, y(a)), (side, y(a) + slant(a, false)), (side, y(b) - slant(b, true)), (end, y(b))], rows: (a, b), dashed: d.reference != "mut" }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::lines::State;
    use std::collections::BTreeSet;

    #[test]
    fn a_long_bracket_clears_its_holder_in_the_first_and_last_rows() {
        for (rows,step) in [(1,30.),(4,24.),(26,30.),(400,32.)] {
            let mut d=Drawn::default();
            d.reference="mut".into();
            d.pieces.push(Piece {from:0,to:1,lane:0,state:State::of("own"),
                rows:BTreeSet::new(), edges:BTreeSet::new(), passes:BTreeSet::new(),
                approaches:BTreeSet::new()});
            d.rows.extend([(0,2),(1,rows+2)]);
            d.meets.extend([(0,0),(1,0)]);
            let y=|i:usize|i as f64 * step;
            let visible=brackets(&d,&|_|14.,&y);
            assert_eq!(visible.len(),1);
            let [start,above,below,end]=visible[0].points;
            assert_eq!(start,(14.,y(2)));
            assert_eq!(end,(14.,y(2+rows)));
            assert_eq!(above.0,29.);
            assert_eq!(below.0,29.);
            assert!(start.1 < above.1 && above.1 <= y(3));
            assert!(y(1+rows) <= below.1 && below.1 < end.1);
            assert!(above.1 < below.1);
            for (first,last) in [(true,false),(false,true),(true,true)] {
                let pair=|row| if row==2 {first} else {last};
                let wide=brackets_at(&d,&|_|14.,&y,&|_,_|24.,&pair);
                let [a,b,c,z]=wide[0].points;
                assert_eq!(a,if first {(38.,y(2))} else {start});
                assert_eq!((b.0,c.0),(38.,38.));
                assert_eq!(z,if last {(38.,y(2+rows))} else {end});
            }
            if rows<=5 {assert!((above.1-start.1-step*(rows as f64)/5.).abs() < 1e-8);}
        }
    }
}
