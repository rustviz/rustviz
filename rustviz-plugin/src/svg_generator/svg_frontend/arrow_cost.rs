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
/// An arrow's visible ends stop this close to the event dots' centres
/// (8.2 px for a diagonal head).
pub const ARROW_REACH: f64 = 10.0;
/// At the first column allow a dot radius and half the width of its arrow shaft.
pub const GUTTER_MARGIN: f64 = 8.0;
/// An arrow's head may lie over this much of a column's slanted leg's
/// centre line (`arrow-along-leg`): a leg ending at the dot the head
/// points at, or crossing the head, passes under it for a few px.
pub const HEAD_ON_LEG_PX: f64 = 6.0;

pub fn dist(a: Pt, b: Pt) -> f64 {
    (b.0 - a.0).hypot(b.1 - a.1)
}

pub fn mid(p: Pt, q: Pt) -> Pt {
    ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0)
}

/// How far `c` is from the segment p–q.
pub fn off_piece(c: Pt, (p, q): Piece) -> f64 {
    let l = dist(p, q);
    let t = if l < 1e-9 { 0.0 } else { (((c.0 - p.0) * (q.0 - p.0) + (c.1 - p.1) * (q.1 - p.1)) / (l * l)).clamp(0.0, 1.0) };
    dist(c, (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t))
}

/// Where `p` lies along the segment a–b, in px from a, if it's within
/// `tol` of the segment's line.
pub fn along(p: Pt, a: Pt, b: Pt, tol: f64) -> Option<f64> {
    let l = dist(a, b);
    if l < 1e-9 {
        return None;
    }
    let (dx, dy) = ((b.0 - a.0) / l, (b.1 - a.1) / l);
    let off = ((p.0 - a.0) * dy - (p.1 - a.1) * dx).abs();
    (off <= tol).then(|| (p.0 - a.0) * dx + (p.1 - a.1) * dy)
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

/// A box around the triangle `t` that holds every point less than `d`
/// outside it (`inside_tri(t, p) > -d`, or `off_tri(t, p) < d`): the
/// triangle's box, widened by how far its corners reach once its edges
/// are moved `d` out (`d / sin(half the corner's angle)`). `None` for a
/// triangle too thin to bound that way.
fn tri_box(t: &[Pt], d: f64) -> Option<(f64, f64, f64, f64)> {
    if t.len() < 3 {
        return None;
    }
    let mut reach: f64 = d;
    for k in 0..3 {
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1));
        let (lu, lv) = (u.0.hypot(u.1), v.0.hypot(v.1));
        if lu < 1e-9 || lv < 1e-9 {
            return None;
        }
        let angle = ((u.0 * v.0 + u.1 * v.1) / (lu * lv)).clamp(-1.0, 1.0).acos();
        if angle < 1f64.to_radians() {
            return None;
        }
        reach = reach.max(d / (angle / 2.0).sin());
    }
    let m = reach + 1e-6;
    Some(t.iter().fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        |b, p| (b.0.min(p.0 - m), b.1.min(p.1 - m), b.2.max(p.0 + m), b.3.max(p.1 + m))))
}

fn in_bounds(b: Option<(f64, f64, f64, f64)>, p: Pt) -> bool {
    b.is_none_or(|b| p.0 >= b.0 && p.0 <= b.2 && p.1 >= b.1 && p.1 <= b.3)
}

/// How many of `samples(&[piece])` lie less than `d` outside the
/// triangle `t` (`inside_tri(t, p) > -d`), trying only the ones in its
/// box (`tri_box`).
fn samples_inside(piece: Piece, t: &[Pt], d: f64) -> usize {
    let (p, q) = piece;
    let n = (dist(p, q).ceil() as usize).max(1);
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    if let Some(b) = tri_box(t, d) {
        for (s, e, min, max) in [(p.0, q.0, b.0, b.2), (p.1, q.1, b.1, b.3)] {
            let dv = e - s;
            if dv.abs() < 1e-12 {
                if s < min || s > max { return 0; }
                continue;
            }
            let (t1, t2) = ((min - s) / dv, (max - s) / dv);
            lo = lo.max(t1.min(t2));
            hi = hi.min(t1.max(t2));
        }
        if lo > hi {
            return 0;
        }
    }
    let (k0, k1) = (((lo * n as f64).floor() as usize).saturating_sub(1), ((hi * n as f64).ceil() as usize + 1).min(n));
    (k0..=k1).filter(|&k| {
        let s = k as f64 / n as f64;
        inside_tri(t, (p.0 + (q.0 - p.0) * s, p.1 + (q.1 - p.1) * s)) > -d
    }).count()
}

/// How far `p` lies from the triangle `t` (0 inside it).
pub fn off_tri(t: &[Pt], p: Pt) -> f64 {
    if inside_tri(t, p) >= 0.0 {
        return 0.0;
    }
    tri_edges(t).into_iter().map(|edge| off_piece(p, edge)).fold(f64::INFINITY, f64::min)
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
    pub apex: Pt,
    pub tangents: (Pt, Pt),
    pub flattened: Vec<Piece>,
}

impl Arc {
    /// A level half-circle of radius `r` over `center`, drawn left to
    /// right when `right`.
    pub fn half_circle(center: Pt, r: f64, up: bool, right: bool) -> Self {
        let (x, y) = center;
        let dx = if right { r } else { -r };
        let side = if up { -1.0 } else { 1.0 };
        Arc {
            chord: ((x - dx, y), (x + dx, y)), center, radius: r, up,
            apex: (x, y + side * r), tangents: ((0.0, side), (0.0, -side)), flattened: Vec::new(),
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

/// Outer edges of a shaft's painted sharp joins (SVG's miter joins,
/// limit 4): the shaft distance already covers the rest of each join,
/// including a bevel where the miter would reach past four stroke halves.
pub fn shaft_miters(pieces: &[Piece], arcs: &[Arc]) -> Vec<Piece> {
    let mut edges = Vec::new();
    let mut join = |at: Pt, incoming: Pt, outgoing: Pt| {
        let (dx, dy) = incoming;
        let (ex, ey) = outgoing;
        let cross = dx * ey - dy * ex;
        if cross.abs() < 1e-9 {
            return;
        }
        let scale = SHAFT_HALF * cross.signum();
        let (nx, ny) = (scale * dy, -scale * dx);
        let (mx, my) = (scale * ey, -scale * ex);
        let alignment = 1.0 + dx * ex + dy * ey;
        let tip = ((nx + mx) / alignment, (ny + my) / alignment);
        if tip.0.hypot(tip.1) <= 4.0 * SHAFT_HALF {
            let (x, y) = at;
            let corner = (x + tip.0, y + tip.1);
            edges.extend([((x + nx, y + ny), corner), (corner, (x + mx, y + my))]);
        }
    };
    let mut lines = pieces.iter().copied().filter_map(|(p, q)| {
        let length = dist(p, q);
        (length > 1e-9).then(|| ((p, q), ((q.0 - p.0) / length, (q.1 - p.1) / length)))
    }).peekable();
    while let Some(((p, q), tangent)) = lines.next() {
        if let Some(&(_, next)) = lines.peek().filter(|((start, _), _)| *start == q) {
            join(q, tangent, next);
        }
        for arc in arcs {
            if q == arc.chord.0 {
                join(q, tangent, arc.tangents.0);
            }
            if p == arc.chord.1 {
                join(p, arc.tangents.1, tangent);
            }
        }
    }
    edges
}

/// An arrow, or a call's logo, as drawn: `data-rv-var`, `data-rv-to`,
/// its line, `data-rv-event`, its tooltip and the effect it draws
/// (`data-rv-effect`, empty where it has none); the columns it leaves and
/// reaches; whether it runs between two columns (a column's arrow to
/// itself, or one to or from a call or the caller, doesn't); its shaft's
/// straight pieces and arcs, in drawing order (tail to head), and their
/// joins' outer edges (`shaft_miters`); its head's triangle (the tip
/// second); or a logo's text anchor.
#[derive(Clone, Debug)]
pub struct Mark<'a, C> {
    pub var: &'a str,
    pub to: &'a str,
    pub line: usize,
    pub event: &'a str,
    pub tip: &'a str,
    pub effect: &'a str,
    pub from: Option<C>,
    pub into: Option<C>,
    pub between: bool,
    pub pieces: &'a [Piece],
    pub arcs: &'a [Arc],
    pub miters: Vec<Piece>,
    pub tri: &'a [Pt],
    pub logo: Option<Pt>,
}

impl<C> Mark<'_, C> {
    fn head(&self) -> Option<Pt> {
        self.tri.get(1).copied()
    }

    /// Shaft geometry and head vertices. A level half-hop reaches its
    /// vertical extreme halfway along.
    fn path_points(&self) -> impl Iterator<Item = Pt> + '_ {
        self.pieces.iter().flat_map(|&(p, q)| [p, q])
            .chain(self.tri.iter().copied())
            .chain(self.arcs.iter().flat_map(|h| [h.chord.0, h.chord.1, h.apex].into_iter()
                .chain(h.flattened.iter().map(|&(_, q)| q))))
    }

    /// What it covers, a little wider: two marks whose boxes don't meet
    /// can't lie on each other. (CR46: its whole path, hop arcs too, as
    /// `path_points` gives it, and its logo.)
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let pts = self.path_points()
            .chain(self.logo.into_iter().flat_map(|(x, y)| [(x - 1.0, y - 15.0), (x + 11.0, y + 3.0)]));
        pts.fold((f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |b, p| (b.0.min(p.0 - 3.0), b.1.min(p.1 - 3.0), b.2.max(p.0 + 3.0), b.3.max(p.1 + 3.0)))
    }
}

/// An event dot: its centre, column and line, its radius and its
/// radius with half its stroke.
#[derive(Clone, Debug)]
pub struct Dot<C> {
    pub x: f64,
    pub y: f64,
    pub col: C,
    pub line: usize,
    pub radius: f64,
    pub painted_radius: f64,
}

/// What the arrows are drawn among: the dots, the columns' strokes (each
/// a straight piece: a column's stretch, or a leg into or out of an arm)
/// and the stop bars' centres.
#[derive(Clone, Debug)]
pub struct Scene<'a, C> {
    pub marks: Vec<Mark<'a, C>>,
    pub dots: Vec<Dot<C>>,
    pub segs: Vec<Piece>,
    pub stops: Vec<Pt>,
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
    pub fn name(self) -> &'static str {
        match self {
            Invariant::ArrowsOverlap => "arrows-overlap",
            Invariant::HeadsOrLogosOverlap => "heads-or-logos-overlap",
            Invariant::ArrowAlongLeg => "arrow-along-leg",
            Invariant::ShaftThroughMark => "shaft-through-mark",
            Invariant::ArrowNearDot => "arrow-near-dot",
            Invariant::ArrowsEndToEnd => "arrows-end-to-end",
            Invariant::ArrowInGutter => "arrow-in-gutter",
            Invariant::MarksOnOneSpot => "marks-on-one-spot",
        }
    }
}

/// What a finding's mark lies on (indices into the scene's lists).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum On {
    Mark(usize),
    Dot(usize),
    Seg(usize),
    Stop(usize),
    /// The gutter left of the first column.
    Gutter,
}

/// One violation: the mark (an index into `Scene::marks`), what it lies
/// on, whether it is the mark's head (rather than its shaft) that does,
/// and how much or where: the shared px, the point, the gutter's bound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finding {
    pub invariant: Invariant,
    pub mark: usize,
    pub on: On,
    pub head: bool,
    pub px: f64,
    pub at: Pt,
}

impl Finding {
    fn new(invariant: Invariant, mark: usize, on: On) -> Self {
        Finding { invariant, mark, on, head: false, px: 0.0, at: (0.0, 0.0) }
    }
}

/// Whether two arrows are one, by identity, never by their text (D25,
/// D50; lanerev §3.2): the same effect drawn as the same arrow (its
/// `data-rv-id` but for the `#n` suffix, and its `data-rv-effect`). Two
/// distinct effects with the same ends and wording are two arrows, and
/// may not lie on each other. An arrow with no effect (the default
/// renderer's) is told by its tooltip, as before. Two arrows between
/// columns on different lines are never one: the same return drawn on
/// two rows of an arm's lines, along one track, reads as one arrow with
/// two heads (#1559). One exemption, made explicit: the arrows of one
/// call-logo group (the same call and column, kind, line and words, as
/// `String::from` into `s` twice on one row), which rv3 draws as one
/// logo.
pub fn one_arrow<C>(a: &Mark<'_, C>, b: &Mark<'_, C>) -> bool {
    let ends = a.var == b.var && a.to == b.to && a.event == b.event;
    let same = if a.effect.is_empty() || b.effect.is_empty() { a.tip == b.tip } else { ends && a.effect == b.effect };
    same && (a.line == b.line || !a.between || !b.between) || call_logo_group(a, b)
}

/// Two arrows of one call-logo group (`one_arrow`): to or from a call on
/// one line, with the same column at the other end and the same kind,
/// that say the same thing. (Saying different things, `v1.iter()` and
/// `v2.iter()` into one `it`, one would hide the other's words: those
/// are two logos. Not a column's arrow to itself, nor an arrow to or
/// from the caller: each of those has a shaft of its own.)
pub fn call_logo_group<C>(a: &Mark<'_, C>, b: &Mark<'_, C>) -> bool {
    !a.between && !b.between && a.var == b.var && a.to == b.to && a.event == b.event && a.line == b.line
        && a.var != a.to && ![a.var, a.to].contains(&"caller") && a.tip == b.tip
}

/// Whether `a`'s head lies on `b`'s shaft (2.5 px either side of its
/// centre line). A shaft that starts or ends at the head's column, or
/// hops over the dot the head points at, can't keep clear of it there: it
/// may come up to the head. One passing by may not touch it (its edge
/// within 1 px of the triangle, #1316's `y -> a` grazing `a -> z`'s
/// head).
pub fn head_on_shaft<C>(a: &Mark<'_, C>, b: &Mark<'_, C>) -> bool {
    head_on_samples(a, b, &samples(b.pieces))
}

/// `head_on_shaft`, with `b`'s shaft's `samples`.
fn head_on_samples<C>(a: &Mark<'_, C>, b: &Mark<'_, C>, shaft: &[Pt]) -> bool {
    if a.tri.len() < 3 {
        return false;
    }
    let related = b.var == a.to || b.to == a.to
        || a.head().is_some_and(|h| b.arcs.iter().any(|hop| dist(mid(hop.chord.0, hop.chord.1), h) < 8.0));
    let near = tri_box(a.tri, 1.5_f64.max(SHAFT_HALF + 1.0));
    shaft.iter().filter(|&&p| in_bounds(near, p))
        .any(|&p| inside_tri(a.tri, p) > -1.5 || (!related && off_tri(a.tri, p) < SHAFT_HALF + 1.0))
}

/// Every violation of the arrow invariants in `scene`.
pub fn findings<C: PartialEq>(scene: &Scene<'_, C>) -> Vec<Finding> {
    let marks = &scene.marks;
    let mut out = Vec::new();
    let arrows: Vec<usize> = (0..marks.len()).filter(|&i| marks[i].logo.is_none()).collect();
    let logos: Vec<usize> = (0..marks.len()).filter(|&i| marks[i].logo.is_some()).collect();
    let boxes: Vec<(f64, f64, f64, f64)> = marks.iter().map(Mark::bounds).collect();
    // (Each shaft's and head's points 1 px apart, once.)
    let shafts: Vec<Vec<Pt>> = marks.iter().map(|m| samples(m.pieces)).collect();
    let heads: Vec<Vec<Pt>> = marks.iter().map(|m| samples(&tri_edges(m.tri))).collect();
    let meet = |i: usize, j: usize| {
        let (a, b) = (boxes[i], boxes[j]);
        a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
    };

    // Two arrows along one stretch: the pointer reaches only the one drawn
    // on top (#1264, #1187). On one track, or one slanting across the
    // other's track at a shallow angle, their centre lines within half a
    // stroke of each other (#1468: a level return and a binding arrow
    // rising 28 px over 330 px lay on each other for 47 px; two returns
    // leaving one dot 6 degrees apart, for 19 px).
    for (n, &i) in arrows.iter().enumerate() {
        for &j in &arrows[n + 1..] {
            let (a, b) = (&marks[i], &marks[j]);
            if one_arrow(a, b) || !meet(i, j) {
                continue;
            }
            let most = a.pieces.iter().flat_map(|&p| b.pieces.iter().map(move |&q| shared_stretch(p, q))).fold(0.0, f64::max);
            if most > OVERLAP_PX {
                out.push(Finding { px: most, ..Finding::new(Invariant::ArrowsOverlap, i, On::Mark(j)) });
            }
        }
    }

    // Two logos on one spot with different tooltips: only one can be
    // hovered.
    for (n, &i) in logos.iter().enumerate() {
        for &j in &logos[n + 1..] {
            let (Some(f), Some(e)) = (marks[i].logo, marks[j].logo) else { continue };
            if (f.0 - e.0).abs() < 2.0 && (f.1 - e.1).abs() < 2.0 && marks[i].tip != marks[j].tip {
                out.push(Finding { at: f, ..Finding::new(Invariant::MarksOnOneSpot, i, On::Mark(j)) });
            }
        }
    }

    // An arrow's head on another arrow (its shaft or head), or a logo on
    // an arrow other than its own or on another logo (#1307): under
    // `OVERLAP_PX` of shared shaft, so `arrows-overlap` misses them.
    for &i in &arrows {
        for &j in &arrows {
            let (a, b) = (&marks[i], &marks[j]);
            // A one-line function's parameter arriving and its value
            // returned share the stub right of its dot by design.
            let elbow = (a.var == "caller" && b.to == "caller" && a.to == b.var)
                || (b.var == "caller" && a.to == "caller" && b.to == a.var);
            if i == j || one_arrow(a, b) || a.tri.len() < 3 || (elbow && a.line == b.line) || !meet(i, j) {
                continue;
            }
            let shaft = head_on_samples(a, b, &shafts[j]);
            let head = b.tri.len() == 3 && i < j
                && heads[j].iter().any(|&p| inside_tri(a.tri, p) > 1.0);
            if shaft || head {
                out.push(Finding { head: !shaft, ..Finding::new(Invariant::HeadsOrLogosOverlap, i, On::Mark(j)) });
            }
        }
    }
    // A logo's box: the italic `f` at 20px, from its text anchor.
    let logo_box = |(x, y): Pt| (x - 1.0, y - 15.0, x + 11.0, y + 3.0);
    let in_box = |b: (f64, f64, f64, f64), p: Pt, m: f64| p.0 > b.0 - m && p.0 < b.2 + m && p.1 > b.1 - m && p.1 < b.3 + m;
    for (n, &i) in logos.iter().enumerate() {
        let l = &marks[i];
        let Some(at) = l.logo else { continue };
        let bx = logo_box(at);
        for &j in &arrows {
            let b = &marks[j];
            if (b.var == l.var && b.to == l.to && b.line == l.line) || !meet(i, j) {
                continue;
            }
            if shafts[j].iter().any(|&p| in_box(bx, p, 1.5))
                || heads[j].iter().any(|&p| in_box(bx, p, -1.0)) {
                out.push(Finding::new(Invariant::HeadsOrLogosOverlap, i, On::Mark(j)));
            }
        }
        for &j in &logos[n + 1..] {
            let m = &marks[j];
            let Some(mat) = m.logo else { continue };
            let c = logo_box(mat);
            if l.tip != m.tip && bx.0.max(c.0) < bx.2.min(c.2) - 1.0 && bx.1.max(c.1) < bx.3.min(c.3) - 1.0 {
                out.push(Finding::new(Invariant::HeadsOrLogosOverlap, i, On::Mark(j)));
            }
        }
    }

    // An arrow's head or shaft lying along a column's slanted leg, into
    // or out of a conditional's arm (#1476: a return coming down into a
    // lender's `else` drop dot at about the angle of the lender's own
    // `else` leg hid the leg's last 10 px under its head). A head: the
    // leg's centre line within 1 px of the triangle for more than
    // `HEAD_ON_LEG_PX` (a leg merely ending at the dot the head points at,
    // or crossing the head, is covered for a few px at most). A shaft:
    // see below. A head also lying along a column's vertical stretch
    // (#1488: a copy dipping two rows came back up into its target's
    // first dot at about 70 degrees, its head over the column under the
    // dot); a shaft there is other checks' business.
    for &i in &arrows {
        let a = &marks[i];
        let (lo_x, lo_y, hi_x, hi_y) = boxes[i];
        for (k, &(sa, sb)) in scene.segs.iter().enumerate() {
            // (Boxes 3 px wider than the arrow: nothing within 4.5 px of
            // it is missed.)
            if sa.0.max(sb.0) < lo_x - 2.0 || sa.0.min(sb.0) > hi_x + 2.0 || sa.1.max(sb.1) < lo_y - 2.0 || sa.1.min(sb.1) > hi_y + 2.0 {
                continue;
            }
            let covered = if a.tri.len() == 3 {
                samples_inside((sa, sb), a.tri, 1.0)
            } else {
                0
            };
            let head = Finding { head: true, px: covered as f64, ..Finding::new(Invariant::ArrowAlongLeg, i, On::Seg(k)) };
            // A column's vertical stretch: its head only (#1488).
            if (sa.0 - sb.0).abs() <= TOL {
                if covered as f64 > HEAD_ON_LEG_PX {
                    out.push(head);
                }
                continue;
            }
            // A shaft: `shaft_on_leg`, piece by piece.
            let (along, beside) = a.pieces.iter().map(|&p| along_leg(p, (sa, sb)))
                .fold((0.0, 0.0), |m: (f64, f64), l| (m.0.max(l.0), m.1.max(l.1)));
            if covered as f64 > HEAD_ON_LEG_PX {
                out.push(head);
            } else if along > OVERLAP_PX || beside > 8.0 {
                out.push(Finding { px: along.max(beside), ..Finding::new(Invariant::ArrowAlongLeg, i, On::Seg(k)) });
            }
        }
    }

    // A shaft through a dot's centre (#1344) makes it read as part of the
    // arrow and takes its hover. Even when the shaft misses the centre,
    // an unrelated dot needs a visible gap from the painted arrow.
    for &i in &arrows {
        let a = &marks[i];
        let (lo_x, lo_y, hi_x, hi_y) = boxes[i];
        let head = a.head();
        let head_extent = head.map_or(0.0, |h| a.tri.iter().map(|&corner| dist(h, corner)).fold(0.0, f64::max));
        for (k, d) in scene.dots.iter().enumerate() {
            let center = (d.x, d.y);
            let clearance = d.painted_radius + 1.0;
            // (Nothing farther than this from the arrow's box is near it:
            // a miter reaches four stroke halves past its bend, an arc its
            // radius past its chord.)
            let reach = clearance + 4.0 * SHAFT_HALF + a.arcs.iter().map(|h| h.radius).fold(0.0, f64::max);
            if center.0 < lo_x - reach || center.0 > hi_x + reach || center.1 < lo_y - reach || center.1 > hi_y + reach {
                continue;
            }
            let shaft_gap = a.pieces.iter().enumerate().filter_map(|(n, &(p, q))| {
                let distance = off_piece(center, (p, q));
                // The shaft may leave its source dot at the rim. A bend
                // or another part of the shaft still needs clearance.
                let leaves_dot = n == 0 && a.from.as_ref() == Some(&d.col) && dist(p, center) <= ARROW_REACH
                    && distance >= d.radius - 0.01 && distance >= dist(p, center) - 0.01;
                (!leaves_dot).then_some(distance)
            }).fold(f64::INFINITY, f64::min);
            if shaft_gap < SHAFT_HALF {
                out.push(Finding { at: center, ..Finding::new(Invariant::ShaftThroughMark, i, On::Dot(k)) });
                continue;
            }
            if shaft_gap < clearance + SHAFT_HALF
                || a.arcs.iter().any(|hop| hop.distance_to(center) < clearance + SHAFT_HALF)
                || a.miters.iter().any(|&m| off_piece(center, m) < clearance)
                || head.is_some_and(|h| dist(h, center) < head_extent + clearance && off_tri(a.tri, center) < clearance
                    && !(a.into.as_ref() == Some(&d.col) && dist(h, center) <= ARROW_REACH))
            {
                out.push(Finding { at: center, ..Finding::new(Invariant::ArrowNearDot, i, On::Dot(k)) });
            }
        }
        for (k, c) in scene.stops.iter().enumerate() {
            if a.pieces.iter().any(|&(p, q)| (p.1 - q.1).abs() < TOL && (p.1 - c.1).abs() < TOL
                && c.0 > p.0.min(q.0) && c.0 < p.0.max(q.0)) {
                out.push(Finding { at: *c, ..Finding::new(Invariant::ShaftThroughMark, i, On::Stop(k)) });
            }
        }
    }

    // Two arrows between columns end to end on one line: one's head
    // points at a dot and the other leaves that dot straight on in the
    // same direction, so the two read as one arrow through the dot
    // (#1349, #577). (Not a call's short arrow to or from its logo: the
    // logo marks where it starts or ends.)
    for &i in arrows.iter().filter(|&&i| marks[i].between) {
        let a = &marks[i];
        let (Some(&(p, q)), Some(tip)) = (a.pieces.last(), a.head()) else { continue };
        for &j in arrows.iter().filter(|&&j| marks[j].between) {
            let b = &marks[j];
            let Some(&(r, s)) = b.pieces.first() else { continue };
            if i == j || one_arrow(a, b) || dist(p, q) < TOL || dist(r, s) < TOL {
                continue;
            }
            let cos = ((q.0 - p.0) * (s.0 - r.0) + (q.1 - p.1) * (s.1 - r.1)) / (dist(p, q) * dist(r, s));
            let beyond = along(r, p, q, TOL).map(|t| t - dist(p, q));
            if cos > 0.99 && beyond.is_some_and(|t| t > 0.0) && dist(tip, r) < 15.0 {
                out.push(Finding { at: r, ..Finding::new(Invariant::ArrowsEndToEnd, i, On::Mark(j)) });
            }
        }
    }

    // Left of the first column: a caller or function logo can be an
    // endpoint in the gutter. Include the endpoints, but never let an
    // intermediate bend define the limit.
    let first_column = scene.dots.iter().map(|d| d.x)
        .chain(scene.segs.iter().flat_map(|&(a, b)| [a.0, b.0])).reduce(f64::min);
    for &i in &arrows {
        let a = &marks[i];
        let (Some(left), Some(&(start, _)), Some(head)) = (first_column, a.pieces.first(), a.head()) else { continue };
        // Only the endpoint beside the matching glyph gets its clearance.
        // A source function can have a header of its own elsewhere.
        let mut source_in_gutter = a.var == "caller" && a.event == "init_ref_param";
        let mut target_in_gutter = a.to == "caller" && matches!(a.event, "move" | "copy");
        // (d46r1: a return mark, a value no column holds handed to the
        // caller, `0` in `Some(0)`: both its ends are the gutter's.)
        if a.var == "return" && a.to == "caller" && a.event == "return" {
            source_in_gutter = true;
            target_in_gutter = true;
        }
        for &j in &logos {
            let l = &marks[j];
            let Some(at) = l.logo.filter(|_| l.var == a.var && l.to == a.to && l.line == a.line && l.event == a.event) else { continue };
            let center = (at.0 + 5.0, at.1 - 5.0);
            if dist(start, center) < dist(head, center) {
                source_in_gutter |= in_box(logo_box(at), start, 6.0);
            } else {
                target_in_gutter |= in_box(logo_box(at), head, 6.0);
            }
        }
        // A local borrow-end stub has its own narrow strip beside the dot.
        let stub = a.from.is_some() && a.from == a.into && matches!(a.event, "static_die" | "mutable_die")
            && matches!(a.pieces, [(p, q)] if p.1 == q.1 && q.1 == head.1) && a.arcs.is_empty()
            && scene.dots.iter().any(|d| a.from.as_ref() == Some(&d.col) && d.line == a.line && dist((d.x, d.y), start) <= ARROW_REACH);
        let edge = left - if stub { 30.75 } else { GUTTER_MARGIN };
        let source_limit = if source_in_gutter { edge.min(start.0 - GUTTER_MARGIN) } else { edge };
        let target_limit = if target_in_gutter { edge.min(head.0 - GUTTER_MARGIN) } else { edge };
        let limit = source_limit.min(target_limit);
        let outside = [(start, source_limit), (head, target_limit)].into_iter()
            .chain(a.path_points().map(|p| (p, limit))).find(|(p, bound)| p.0 < *bound);
        if let Some((p, bound)) = outside {
            out.push(Finding { at: p, px: bound, ..Finding::new(Invariant::ArrowInGutter, i, On::Gutter) });
        }
    }
    out
}

/// What a drawing of the arrows costs, compared lexicographically: the
/// checker's arrow invariants (`findings`); then what the renderer
/// counts as marks read wrongly beside them (two arrows in line and
/// touching, so they read as one; two logos on one spot; a stop bar
/// crowded); then what it weighs less (heads on hop arcs, dots a track
/// hops); then how many times two shafts cross. Every stage of the arrow
/// search keeps a change only if neither of the first two gets worse
/// (`no_worse`), so none can add a violation the checker reports, nor
/// trade one for a mark read wrongly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArrowCost {
    pub invariants: usize,
    pub visual: usize,
    pub soft: usize,
    pub crossings: usize,
}

impl ArrowCost {
    /// Neither the violations nor the marks read wrongly are more than
    /// `than`'s.
    pub fn no_worse(self, than: ArrowCost) -> bool {
        self.invariants <= than.invariants && self.visual <= than.visual
    }

    /// `no_worse` than `than`, and cheaper (leaving crossings aside).
    pub fn better(self, than: ArrowCost) -> bool {
        self.no_worse(than) && (self.invariants, self.visual, self.soft) < (than.invariants, than.visual, than.soft)
    }
}
