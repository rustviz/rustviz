//! The arrows' geometric invariants, in one place for the renderer and
//! the corpus checker (D59, lanerev §3.1). The arrow search
//! (`timeline_panel::untangle`) accepts a drawing only by its
//! `ArrowCost`, whose first term is what `findings` reports; the checker
//! (`rustviz-lib/tests/common/geometry.rs`, which includes this file with
//! `#[path]`) reports the same `findings` as its `arrows-overlap`,
//! `heads-or-logos-overlap`, `arrow-along-leg`, `shaft-through-mark`,
//! `arrow-near-dot`, `arrows-end-to-end`, `arrow-in-gutter` and (for
//! logos) `marks-on-one-spot` violations. So no accepted step of the
//! search can add a violation the checker would report, and the two
//! can't drift apart.
//!
//! Plain `std`: the checker builds it outside the plugin. A column is
//! whatever the caller identifies it by (`C`): the renderer's column
//! hash, the checker's `data-rv-var`.

/// A point, and a straight piece of a stroke.
pub type Pt = (f64, f64);
pub type Piece = (Pt, Pt);

/// How far apart two points the drawing means to be one may be.
pub const TOL: f64 = 1.0;
/// Two arrows may share this much of a straight stretch: where a short
/// arrow's elbow meets another at a column (a one-line function's
/// parameter coming in and its result going out) they touch for up to
/// 10 px. An arrow head is 12.75 px long.
pub const OVERLAP_PX: f64 = 12.0;
/// Half a shaft's stroke (5 px wide).
pub const SHAFT_HALF: f64 = 2.5;

pub fn dist(a: Pt, b: Pt) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

/// How far `c` is from the segment p–q.
pub fn off_piece(c: Pt, (p, q): Piece) -> f64 {
    let l = dist(p, q);
    let t = if l < 1e-9 { 0.0 } else { (((c.0 - p.0) * (q.0 - p.0) + (c.1 - p.1) * (q.1 - p.1)) / (l * l)).clamp(0.0, 1.0) };
    dist(c, (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t))
}

/// Points 1 px apart along `pieces`.
pub fn samples(pieces: &[Piece]) -> Vec<Pt> {
    let mut v = Vec::new();
    for &(p, q) in pieces {
        let n = (dist(p, q).ceil() as usize).max(1);
        for k in 0..=n {
            let t = k as f64 / n as f64;
            v.push((p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t));
        }
    }
    v
}

pub fn tri_edges(t: &[Pt]) -> Vec<Piece> {
    if t.len() < 3 {
        return Vec::new();
    }
    vec![(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]
}

/// How far `p` lies inside the triangle `t` (negative outside).
pub fn inside_tri(t: &[Pt], p: Pt) -> f64 {
    if t.len() < 3 {
        return f64::NEG_INFINITY;
    }
    let area = (t[1].0 - t[0].0) * (t[2].1 - t[0].1) - (t[2].0 - t[0].0) * (t[1].1 - t[0].1);
    let s = area.signum();
    tri_edges(t).iter().map(|&(a, b)| {
        let l = dist(a, b).max(1e-9);
        s * ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)) / l
    }).fold(f64::INFINITY, f64::min)
}

/// How long a stretch of the piece p–q has the piece r–s's centre line
/// within `SHAFT_HALF` of its own (and alongside r–s, not past its ends):
/// the two 5 px strokes lie at least half on each other there. Two pieces
/// on one track share their common stretch; two crossing at an angle
/// share 5 px / sin(angle) or less (12 px at 25 degrees), so a slanted
/// shaft rising across a level track at 5 degrees shares 40 px or more of
/// it (#1468).
pub fn shared_stretch(a: Piece, b: Piece) -> f64 {
    stretch_within(a, b, SHAFT_HALF)
}

/// `shared_stretch` with the centre lines within `half` px.
pub fn stretch_within((p, q): Piece, (r, s): Piece, half: f64) -> f64 {
    let (lp, lr) = (dist(p, q), dist(r, s));
    if lp < TOL || lr < TOL {
        return 0.0;
    }
    // A point p + t (q - p) / lp: its signed distance off r–s's line and
    // its place along r–s are both linear in t.
    let (dx, dy) = ((q.0 - p.0) / lp, (q.1 - p.1) / lp);
    let (ex, ey) = ((s.0 - r.0) / lr, (s.1 - r.1) / lr);
    let (wx, wy) = (p.0 - r.0, p.1 - r.1);
    let off = (wx * ey - wy * ex, dx * ey - dy * ex);
    let at = (wx * ex + wy * ey, dx * ex + dy * ey);
    // The t where a + b t lies in lo..=hi.
    let between = |(a, b): (f64, f64), lo: f64, hi: f64| -> (f64, f64) {
        if b.abs() < 1e-12 {
            return if a >= lo && a <= hi { (f64::NEG_INFINITY, f64::INFINITY) } else { (1.0, 0.0) };
        }
        let (t1, t2) = ((lo - a) / b, (hi - a) / b);
        (t1.min(t2), t1.max(t2))
    };
    let (o1, o2) = between(off, -half, half);
    let (a1, a2) = between(at, 0.0, lr);
    (o2.min(a2).min(lp) - o1.max(a1).max(0.0)).max(0.0)
}

/// The sine of the angle between two pieces.
pub fn sin_between(a: Piece, b: Piece) -> f64 {
    (((a.1 .0 - a.0 .0) * (b.1 .1 - b.0 .1) - (a.1 .1 - a.0 .1) * (b.1 .0 - b.0 .0)) / (dist(a.0, a.1) * dist(b.0, b.1)).max(1e-9)).abs()
}

/// How far a shaft's piece lies along a column's slanted leg: their
/// centre lines within half a stroke (`shared_stretch`), and, where the
/// piece leaves (or reaches) a dot the leg ends at less than 30 degrees
/// off it, the 5 px strokes on each other (centre lines within 4.5 px; 0
/// elsewhere): a borrow leaving a join dot steeply beside the leg into it
/// (#1476).
pub fn along_leg(piece: Piece, leg: Piece) -> (f64, f64) {
    let at_its_dot = [piece.0, piece.1].iter().any(|&e| dist(e, leg.0) < 8.0 || dist(e, leg.1) < 8.0);
    let beside = if dist(piece.0, piece.1) >= TOL && sin_between(piece, leg) < 0.5 && at_its_dot {
        stretch_within(piece, leg, 4.5)
    } else {
        0.0
    };
    (shared_stretch(piece, leg), beside)
}

/// A shaft's piece lying on a column's slanted leg (`arrow-along-leg`):
/// along it for more than `OVERLAP_PX`, as two arrows' shafts, or beside
/// it at its dot for more than 8 px (`along_leg`).
pub fn shaft_on_leg(piece: Piece, leg: Piece) -> bool {
    let (along, beside) = along_leg(piece, leg);
    along > OVERLAP_PX || beside > 8.0
}

/// An arc in an arrow's shaft (a hop over a dot): its chord in drawing
/// order, its centre, the point halfway along it, its tangents (unit, in
/// drawing order) at either end, and, for an arc that isn't one of the
/// renderer's level half-circles, straight pieces close enough to it.
#[derive(Clone, Debug)]
pub struct Arc {
    pub chord: Piece,
    pub center: Pt,
    pub radius: f64,
    /// A level half-circle bulging up (smaller y).
    pub up: bool,
    pub flattened: Vec<Piece>,
}

impl Arc {
    /// A level half-circle of radius `r` over `center`, drawn left to
    /// right when `right`.
    pub fn half_circle(center: Pt, r: f64, up: bool, right: bool) -> Self {
        let (x, y) = center;
        let dx = if right { r } else { -r };
        Arc {
            chord: ((x - dx, y), (x + dx, y)), center, radius: r, up,
              flattened: Vec::new(),
        }
    }

    /// How far `point` lies from the arc.
    pub fn distance_to(&self, point: Pt) -> f64 {
        let (from, to) = self.chord;
        if self.flattened.is_empty() {
            if (self.up && point.1 <= from.1) || (!self.up && point.1 >= from.1) {
                (dist(point, self.center) - self.radius).abs()
            } else {
                dist(point, from).min(dist(point, to))
            }
        } else {
            self.flattened.iter().map(|&p| off_piece(point, p)).fold(f64::INFINITY, f64::min)
        }
    }
}

/// The checker's names for the invariants `findings` reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Invariant {
    ArrowsOverlap,
    HeadsOrLogosOverlap,
    ArrowAlongLeg,
    ShaftThroughMark,
    ArrowNearDot,
    ArrowsEndToEnd,
    ArrowInGutter,
    MarksOnOneSpot,
}

impl Invariant {
}

