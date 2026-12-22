//! A `break` whose value is used past its loop or block needs a line of
//! its own beside the code it skips. Choose where that line runs. The
//! column's other arms, forks and joins are fixed; a crossing would let
//! a reader leave one path and arrive on another.
use super::*;

type Point = (f64, f64);
type Piece = (Point, Point);

/// Closer than this, two parallel lines of one column read as one.
const CLEAR: f64 = 9.0;

fn side(a: Point, b: Point, p: Point) -> f64 {
    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
}

fn crosses(a: Piece, b: Piece) -> bool {
    let apart = |p: f64, q: f64| p > 1e-6 && q < -1e-6 || p < -1e-6 && q > 1e-6;
    apart(side(a.0, a.1, b.0), side(a.0, a.1, b.1)) && apart(side(b.0, b.1, a.0), side(b.0, b.1, a.1))
}

/// Two vertical stretches side by side, too close to tell apart.
fn hugs(a: Piece, b: Piece) -> bool {
    let vertical = |p: Piece| p.0 .0 == p.1 .0;
    vertical(a) && vertical(b) && (a.0 .0 - b.0 .0).abs() < CLEAR
        && a.0 .1.max(b.0 .1) + 2.0 < a.1 .1.min(b.1 .1)
}

/// The line from a break's own port down to where its target ends.
pub(super) fn pieces(start: Point, x: f64, end: Point) -> [Piece; 3] {
    let turn = SLANT as f64;
    let (a, b) = ((x, start.1 + turn), (x, end.1 - turn));
    [(start, a), (a, b), (b, end)]
}

/// What the column draws beside the track: every arm's column with its
/// turns out of the fork and into the join. The lane the break leaves
/// stops at the break, and the lane it returns to runs all the way.
fn drawn(cc: &ColCtx<'_>, a: &SiteLayout, lane: &Leg, onto: f64, (from, to): (f64, f64)) -> Vec<Piece> {
    let mut out = vec![((onto, from), (onto, to))];
    for (key, branch) in cc.plan.iter().filter(|(_, b)| b.forks) {
        let parent = branch.lane.clone().unwrap_or_default();
        let px = a.x_of(&parent);
        for arm in &branch.arms {
            let l = arm_lane(&parent, key, arm.index);
            let Some(x) = a.x.get(&l).copied() else { continue };
            let (Some(&top), Some(&low)) = (a.top.get(&l), a.bottom.get(&l)) else { continue };
            let (top, mut low) = (top as f64, low as f64);
            if let Some(&y) = a.stub_fork.get(&l).or_else(|| a.fork.get(key)) {
                out.push(((px, y as f64), (x, top)));
            }
            if l == *lane { low = low.min(from); }
            if low > top { out.push(((x, top), (x, low))); }
            if let Some(&y) = a.join.get(key).filter(|_| !a.open.contains(&l)) {
                out.push(((x, low), (px, y as f64)));
            }
        }
    }
    out
}

/// The x of the line from `start` (the break's dot) to `end` (the dot
/// where its loop or block ends), clear of the column's other lines and
/// of the tracks already placed. The break's own column if it is free.
pub(super) fn place(
    cc: &ColCtx<'_>, a: &SiteLayout, lane: &Leg, start: Point, end: Point, taken: &[Piece],
) -> f64 {
    let mut fixed = drawn(cc, a, lane, end.0, (start.1, end.1));
    fixed.extend_from_slice(taken);
    let mut xs: Vec<f64> = fixed.iter()
        .filter(|(p, q)| p.0 == q.0 && p.1 < end.1 && q.1 > start.1).map(|(p, _)| p.0).collect();
    xs.push(start.0);
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    let (left, right) = (xs[0], xs[xs.len() - 1]);
    let mut choices = vec![start.0];
    choices.extend(xs.windows(2).map(|w| (w[0] + w[1]) / 2.0));
    choices.extend([left - JUMP_DX, right + JUMP_DX, left - 2.0 * JUMP_DX, right + 2.0 * JUMP_DX]);
    // The column's dots in between: a track through one would seem to
    // reach it.
    let dots: Vec<Point> = a.dots.iter().map(|((l, _), &y)| (a.x_of(l), y as f64))
        .filter(|d| start.1 < d.1 && d.1 < end.1).collect();
    let cost = |x: f64| {
        let path = pieces(start, x, end);
        let near = |p: &Piece| dots.iter().filter(|d| p.0 .1 <= d.1 && d.1 <= p.1 .1
            && (p.0 .0 + (p.1 .0 - p.0 .0) * (d.1 - p.0 .1) / (p.1 .1 - p.0 .1) - d.0).abs() < CLEAR).count();
        let hits = path.iter().map(|p| fixed.iter()
            .map(|q| usize::from(crosses(*p, *q)) + 2 * usize::from(hugs(*p, *q))).sum::<usize>() + near(p)).sum::<usize>();
        (hits, (x - start.0).abs())
    };
    choices.into_iter().map(|x| (cost(x), x))
        .min_by(|(a, _), (b, _)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
        .map_or(start.0, |(_, x)| x)
}
