//! Obstacle-verified arrow, sign, and exit-tick router (standard library only).
//!
//! One router places every arrow in deterministic order (same-row arrows
//! top-to-bottom, narrowest first; then multi-row arrows). For each arrow it
//! tries the classic simple shapes first (straight, single arch, single step),
//! followed by stepped shapes, extra space and other angles at shared dots.
//! If no candidate clears every obstacle, the router uses the same checks
//! to choose the least costly remaining path. The tests measure the faults
//! in the painted SVG independently.

use super::arrow_cost::{dist, off_piece as off};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type P = (f64, f64);
pub(crate) type Key = (usize, usize);

const ROW: f64 = 30.0;
const TRACK: f64 = ROW / 2.0;
const LEG: f64 = 20.0;
const CALM_TRACK: f64 = 17.5; // 45.0° with CALM_LEG=17.5: 6.75 px straight shaft behind head & >= 2.69 px head gap!
const CALM_LEG: f64 = 17.5;
const WIDE_TRACK: f64 = 20.2; // 52.0° with WIDE_LEG=15.8: 7.65 px behind head, >= 4.73 px head gap, 9.8 px >= SHAFT_DOT_MIN to row above, AND 10.2 px >= SHAFT_MIN_SEP around r=10 hops!
const WIDE_LEG: f64 = 15.8;
const TAIL_WIDE_LEG: f64 = 11.5; // 52.5° tail departure at TRACK=15: 13.65 px straight shaft from tail dot!
const CALLER_NECK: f64 = 6.0; // Property (i): >= 6 px straight shaft between 90° bend and upward head base
const HOP_R: f64 = 10.0;
const AT_DOT: f64 = 7.0;

// Visual rule tolerances (matching rustviz-lib/tests/page/arrows.rs).
const STEEP_COS: f64 = 0.904_827_052_466_019_5; // cos(25.2°) — Property (a) & (f) crossing
const ALONG_COS: f64 = 0.985;
const ALONG_CLOSE: f64 = 5.5;
const ALONG_MAX_LEN: f64 = 10.0;
const SHAFT_PERP: f64 = 4.0;
const SHAFT_MAX_OVERLAP: f64 = 8.0;
const SHAFT_MIN_SEP: f64 = 10.0; // Property (b): >= 1 shaft width (5 px) background gap
const SHAFT_PAR_COS: f64 = 0.895; // matches arrows.rs PAR_COS = 0.90
const SHAFT_SHARED_R: f64 = 12.0;
const SHAFT_CLOSE_LEN: f64 = 7.0; // stricter than arrows.rs's 7.5
const HEAD_OVERLAP_MAX: f64 = 0.45; // Property (c)
const HEAD_ANGLE_COS: f64 = 0.811_063_762_991_158_4; // cos(35.8°) — Property (c)
const SHAFT_DOT_MIN: f64 = 9.55; // Property (d)
const HEAD_DOT_MIN: f64 = 7.05;
const SHAFT_SIGN_MIN: f64 = 5.02;
const HEAD_SIGN_MIN: f64 = 2.6;
const SHAFT_TICK_MIN: f64 = 5.55;
const HEAD_TICK_MIN: f64 = 3.05;
const SHAFT_HDR_MIN: f64 = 5.8;
const HEAD_HDR_MIN: f64 = 2.6;
const BEND_CLEAR: f64 = 5.75; // Property (f): no bend or non-shared end on another shaft
const SHAFT_HEAD_MIN: f64 = 4.55; // Property (g): 2.5 px shaft half-width + 2.05 px clear background
const HEAD_HEAD_MIN: f64 = 2.05; // Property (g): >= 2.05 px clear background between arrowheads
const MIN_END_PIECE: f64 = 5.9; // Property (i): >= ~6 px straight shaft between end bend and head/tail
const SIGN_DOT_MIN: f64 = 7.1; // Property (k): >= 2.1 px clear background from sign box to r=5 dot
const SIGN_HOLLOW_DOT_MIN: f64 = 8.1; // Property (k): >= 2.1 px clear background from sign box to r=6 hollow dot
const TOUR_PENALTY: f64 = 120.0; // Property (j): leaving [prev_col, next_col] costs more than ~5 blank rows

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rect { pub left: f64, pub top: f64, pub right: f64, pub bottom: f64 }

impl Rect {
    pub(crate) fn new(left: f64, top: f64, right: f64, bottom: f64) -> Self { Self { left, top, right, bottom } }
    /// Keep the routing margin on both sides of the baseline. A shaft
    /// under the name needs room even below the descenders.
    pub(crate) fn label(x: f64, baseline: f64, half: f64) -> Self {
        Self::new(x - half, baseline - 8.5, x + half, baseline + 8.5)
    }
    /// The target of a 14px name reaches 14px above the alphabetic
    /// baseline and 4px below it, with another half pixel of stroke.
    fn lettering(self) -> Self {
        let y = self.middle().1;
        Self::new(self.left, y - 14.5, self.right, y + 4.5)
    }
    fn shrunk(self, dx: f64, dy: f64) -> Self { Self { left: self.left + dx, top: self.top + dy, right: self.right - dx, bottom: self.bottom - dy } }
    fn middle(self) -> P { ((self.left + self.right) * 0.5, (self.top + self.bottom) * 0.5) }
    fn has(self, p: P) -> bool { p.0 >= self.left && p.0 <= self.right && p.1 >= self.top && p.1 <= self.bottom }
    fn shares(self, o: &Self) -> (f64, f64) { ((self.right.min(o.right) - self.left.max(o.left)).max(0.0), (self.bottom.min(o.bottom) - self.top.max(o.top)).max(0.0)) }
    fn off_seg(self, s: (P, P)) -> f64 {
        if self.has(s.0) || self.has(s.1) { return 0.0; }
        let c = [(self.left, self.top), (self.right, self.top), (self.right, self.bottom), (self.left, self.bottom)];
        [(c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0])].into_iter().map(|e| seg_gap(s, e)).fold(f64::MAX, f64::min)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SignObstacle { pub area: Rect, pub beside: bool }
impl SignObstacle {
    pub(crate) fn on_call(x: f64, y: f64) -> Self { Self { area: Rect::new(x - 5.5, y - 9.5, x + 5.5, y + 9.5), beside: false } }
    pub(crate) fn beside_fn(x: f64, y_base: f64) -> Self { Self { area: Rect::new(x - 2.0, y_base - 14.0, x + 11.0, y_base + 5.0), beside: true } }
    // A pointer can hit more than the dark strokes of the italic f.
    // The call icon uses a central baseline and a radius-7 target. The
    // free-standing sign is a 20px label on an alphabetic baseline.
    fn covers_name(self, headers: &[Rect]) -> bool {
        let r = self.area;
        let target = if self.beside {
            Rect::new(r.left, r.top - 5.0, r.right + 2.0, r.bottom + 1.0)
        } else {
            let (x, y) = r.middle();
            Rect::new(x - 8.0, y - 12.0, x + 8.0, y + 13.0)
        };
        headers.iter().any(|h| {
            let (w, t) = h.lettering().shares(&target);
            w > 0.0 && t > 0.0
        })
    }
    fn ink(self) -> Rect { if self.beside { self.area.shrunk(2.0, 3.0) } else { self.area.shrunk(1.0, 2.0) } }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TickSpec { pub at: P, pub radius: f64 }

#[derive(Clone, Copy, Debug)]
pub(crate) struct GutterItem { pub key: Key, pub logo_x: f64, pub row_y: f64, pub has_logo: bool }

#[derive(Clone, Debug)]
pub(crate) struct PlacedArrow {
    pieces: Vec<(P, P)>,
    straight: Vec<(P, P)>,
    bends: Vec<P>,
    head: [P; 3],
    head_bbox: Rect,
    tail_pt: P,
    tip: P,
    tail_dot: P,
    head_dot: P,
    bbox: Rect,
}

impl PlacedArrow {
    pub(crate) fn from_fixed(pieces: Vec<(P, P)>, head: [P; 3], tail_dot: P, head_dot: P) -> Self {
        let bends = extract_bends(&pieces);
        Self::new(pieces.clone(), pieces, bends, head, tail_dot, head_dot)
    }
    fn new(pieces: Vec<(P, P)>, straight: Vec<(P, P)>, bends: Vec<P>, head: [P; 3], tail_dot: P, head_dot: P) -> Self {
        let (mut l, mut r, mut t, mut b) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for &(p, q) in &pieces { l = l.min(p.0).min(q.0); r = r.max(p.0).max(q.0); t = t.min(p.1).min(q.1); b = b.max(p.1).max(q.1); }
        let (mut hl, mut hr, mut ht, mut hb) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in head { hl = hl.min(p.0); hr = hr.max(p.0); ht = ht.min(p.1); hb = hb.max(p.1); }
        l = l.min(hl); r = r.max(hr); t = t.min(ht); b = b.max(hb);
        let tail_pt = pieces.first().map_or(tail_dot, |s| s.0);
        Self { pieces, straight, bends, head, head_bbox: Rect::new(hl, ht, hr, hb), tail_pt, tip: head[1], tail_dot, head_dot, bbox: Rect::new(l, t, r, b) }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Between { pub key: Key, pub tail: P, pub head: P, pub tail_is_dot: bool, pub head_gap: f64 }

#[derive(Clone, Copy, Debug)]
pub(crate) struct Side {
    pub key: Key,
    pub dot: P,
    pub turns: bool,
    pub prefer_right: bool,
    pub incoming: bool,
    pub base_ext: f64,
    pub head_gap: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct PlacedLogo { pub x: f64, pub y_base: f64, pub route: Route }

#[derive(Default, Clone)]
pub(crate) struct Scene {
    pub dots: Vec<P>,
    /// Dots drawn with a larger radius (r=6 hollow drop notch) or drop-notched dots.
    pub hollow_dots: Vec<P>,
    /// On-column call icons that sit centered on their own dot.
    pub call_signs: Vec<SignObstacle>,
    /// Dots whose call icon is raised off the dot and must be placed clear of all dots/headers/signs.
    pub raised_calls: Vec<P>,
    pub fixed_signs: Vec<SignObstacle>,
    pub fixed_arrows: Vec<PlacedArrow>,
    pub lines: Vec<(P, P)>,
    pub brackets: Vec<(P, P)>,
    pub headers: Vec<Rect>,
    pub tick_dots: Vec<TickSpec>,
    pub live_rows: Vec<f64>,
    pub col_xs: Vec<f64>,
    pub gutter_items: Vec<GutterItem>,
    pub settled: bool,
}

#[derive(Default, Debug)]
pub(crate) struct Laid {
    pub routes: BTreeMap<Key, Route>,
    pub caller_routes: BTreeMap<Key, Route>,
    pub logos: BTreeMap<Key, PlacedLogo>,
    pub gutter_overrides: BTreeMap<Key, (f64, i64)>,
    /// Verified `(x, y)` for each raised on-column call icon, keyed by its dot's `(x, y)`.
    pub raised_call_pos: BTreeMap<(i64, i64), (i64, i64)>,
    pub extra: BTreeMap<i64, usize>,
    pub extra_col_gap: BTreeMap<i64, i64>,
    pub room_made: usize,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Obstacles {
    pub dots: Vec<P>,
    pub hollow_dots: Vec<P>,
    pub signs: Vec<SignObstacle>,
    pub lines: Vec<(P, P)>,
    pub brackets: Vec<(P, P)>,
    pub headers: Vec<Rect>,
    pub arrows: Vec<PlacedArrow>,
    pub tick_dots: Vec<TickSpec>,
    pub live_rows: Vec<f64>,
    pub col_xs: Vec<f64>,
    /// Dots that still need a `Side` (`beside` `f` sign or `CallerL`) attached to them.
    pub side_dots: Vec<P>,
    /// Dots that were sealed off on a prior pass: never hop over them on retry.
    pub no_hop_dots: Vec<P>,
}

/// A shaft and its matching head. Only this router can construct them.
#[derive(Clone, Debug)]
pub(crate) struct Route {
    path: String,
    pieces: Vec<(P, P)>,
    straight: Vec<(P, P)>,
    bends: Vec<P>,
    hops: Vec<(P, bool)>,
    head: [P; 3],
}

impl Route {
    pub(crate) fn path(&self) -> &str { &self.path }
    pub(crate) fn pieces(&self) -> &[(P, P)] { &self.pieces }
    pub(crate) fn hops(&self) -> &[(P, bool)] { &self.hops }
    pub(crate) fn head(&self) -> [P; 3] { self.head }
    pub(crate) fn tip(&self) -> P { self.head[1] }
    fn as_placed(&self, tail_dot: P, head_dot: P) -> PlacedArrow {
        PlacedArrow::new(self.pieces.clone(), self.straight.clone(), self.bends.clone(), self.head, tail_dot, head_dot)
    }

    pub(crate) fn verify(corners: Vec<P>, obs: &Obstacles, spec: VerifySpec) -> Option<Self> {
        let corners = clean_corners(corners);
        if corners.len() < 2 { return None; }
        // Fast ceiling pre-check before allocating shaft segments.
        if spec.check_ceiling {
            let low_y = spec.tail_dot.1.max(spec.head_dot.1);
            let limit = spec.allow_below_row.unwrap_or_else(|| {
                obs.live_rows.iter().copied().find(|&ry| ry > low_y + 15.0).map_or(f64::MAX, |ry| ry - 8.5)
            });
            if corners.iter().skip(1).take(corners.len().saturating_sub(2)).any(|p| p.1 > limit) { return None; }
        }
        let (mut route, p_adj) = build_verified_shaft(&corners, obs, spec)?;
        route.path = format_shaft_path(&p_adj, &route.hops);
        Some(route)
    }

    pub(crate) fn verify_caller_l(pts: Vec<P>, obs: &Obstacles, dot: P, allow_below: Option<f64>) -> Option<Self> {
        let pts = clean_corners(pts);
        if pts.len() < 2 { return None; }
        let end = *pts.last().unwrap();
        let prev = pts[pts.len() - 2];
        let l = dist(prev, end);
        if l < 1.0 || (pts.len() >= 3 && l < MIN_END_PIECE) { return None; }
        if pts.len() >= 3 && dist(pts[0], dot) <= AT_DOT && dist(pts[0], pts[1]) < MIN_END_PIECE { return None; }
        let (cos, sin) = ((end.0 - prev.0) / l, (end.1 - prev.1) / l);
        let head = [(end.0 + 6.0 * sin, end.1 - 6.0 * cos), (end.0 + 12.75 * cos, end.1 + 12.75 * sin), (end.0 - 6.0 * sin, end.1 + 6.0 * cos)];
        let pieces: Vec<(P, P)> = pts.windows(2).map(|w| (w[0], w[1])).collect();
        let bends = extract_bends(&pieces);
        let mut route = Route { path: String::new(), pieces: pieces.clone(), straight: pieces, bends, hops: Vec::new(), head };
        let spec = VerifySpec { gap: 12.75, tail_pullback: 0.0, tail_dot: dot, head_dot: head[1], allow_below_row: allow_below, check_ceiling: true, allow_hops: false, tail_is_sign: false };
        if !check_route(&route, &pts, obs, spec) { return None; }
        route.path = format_shaft_path(&pts, &[]);
        Some(route)
    }

    /// Lenient constructor used ONLY by `best_effort_*` when no 0-fault route exists (Property l).
    /// Always produces valid SVG geometry and returns its exact fault severity cost.
    fn build_lenient(corners: Vec<P>, obs: &Obstacles, spec: VerifySpec, x_range: Option<(f64, f64)>) -> Option<(Self, u32)> {
        let corners = clean_corners(corners);
        if corners.len() < 2 { return None; }
        let last = corners.len() - 1;
        if dist(corners[0], corners[1]) < 0.5 || dist(corners[last - 1], corners[last]) < 0.5 {
            return None;
        }
        Some(Self::score_shaft(&corners, obs, spec, x_range))
    }

    /// Endpoints of a side sign are separated by the space reserved
    /// for the sign. Other callers first check both outer segments.
    fn score_shaft(corners: &[P], obs: &Obstacles, spec: VerifySpec, x_range: Option<(f64, f64)>) -> (Self, u32) {
        let mut p = corners.to_vec();
        let n = p.len();
        let (tail, end) = (p[0], p[n - 1]);
        let l_last = dist(p[n - 2], end);
        let l_first = dist(tail, p[1]);
        let mut extra_fault: u32 = 0;
        let pull = if n == 2 {
            spec.tail_pullback.min((l_first - 1.0).max(0.0))
        } else {
            spec.tail_pullback.min((l_first - 0.5).max(0.0))
        };
        let gap = if n == 2 {
            spec.gap.min((l_last - pull - 0.5).max(0.0))
        } else {
            spec.gap.min((l_last - 0.5).max(0.0))
        };
        if n >= 3 {
            if l_last < spec.gap + MIN_END_PIECE { extra_fault += 10; }
            if spec.tail_pullback > 0.0 && l_first < spec.tail_pullback + MIN_END_PIECE { extra_fault += 10; }
        }
        // On a straight shaft the first corner also sets the direction
        // of the head. Measure it before clipping either end.
        let base = towards(end, p[n - 2], gap);
        let (cos, sin) = ((end.0 - p[n - 2].0) / l_last, (end.1 - p[n - 2].1) / l_last);
        if pull > 0.0 { p[0] = towards(tail, p[1], pull); }
        p[n - 1] = base;
        let head = [(base.0 + 6.0 * sin, base.1 - 6.0 * cos), (base.0 + 12.75 * cos, base.1 + 12.75 * sin), (base.0 - 6.0 * sin, base.1 + 6.0 * cos)];
        let pieces: Vec<(P, P)> = p.windows(2).map(|w| (w[0], w[1])).collect();
        let bends = extract_bends(&pieces);
        let mut route = Route { path: String::new(), pieces: pieces.clone(), straight: pieces, bends, hops: Vec::new(), head };
        let fc = extra_fault + eval_route_faults(&route, corners, obs, spec, x_range, false);
        route.path = format_shaft_path(&p, &[]);
        (route, fc)
    }

    // A caller path always has a horizontal leg and a vertical neck.
    // The unshifted track alone suffices to guarantee a drawable route.
    fn score_caller(dot: P, side: f64, track: i64, dx: f64, obs: &Obstacles) -> (Self, u32) {
        let pts = caller_l_pts(dot, side, track, dx);
        let (x, y) = pts[pts.len() - 1];
        let head = [(x - 6., y), (x, y - 12.75), (x + 6., y)];
        let pieces: Vec<_> = pts.windows(2).map(|w| (w[0], w[1])).collect();
        let route = Route {
            path: format_shaft_path(&pts, &[]), bends: extract_bends(&pieces),
            straight: pieces.clone(), pieces, hops: Vec::new(), head,
        };
        let spec = VerifySpec {
            gap: 12.75, tail_pullback: 0., tail_dot: dot, head_dot: head[1],
            allow_below_row: None, check_ceiling: true, allow_hops: false, tail_is_sign: false,
        };
        let cost = eval_route_faults(&route, &pts, obs, spec, None, false);
        (route, cost)
    }

    /// Guaranteed total fallback for a `Between` arrow when no 0-fault route exists (Property l).
    /// Evaluates a compact candidate set with structured fault severity and returns the
    /// minimum-fault route — never `Option`, never omits an arrow.
    fn best_effort_between(
        a: &Between,
        extra_cands: &[Vec<P>],
        obs: &Obstacles,
        spec: VerifySpec,
        x_range: (f64, f64),
        end_dots: &[P],
    ) -> (Self, u32) {
        let (t, h) = (a.tail, a.head);
        let mut pool: Vec<Vec<P>> = Vec::with_capacity(extra_cands.len().min(48) + 12);
        for c in extra_cands.iter().take(48) {
            pool.push(c.clone());
        }
        if dist(t, h) < 1.0 {
            for &dx in &[26.0, -26.0, 20.0, -20.0, 36.0, -36.0] {
                pool.push(vec![t, (t.0 + dx, t.1 + 13.0), (t.0 + dx, t.1 - 13.0), h]);
            }
        } else {
            let s = if (h.0 - t.0).abs() < 1.0 { 1.0 } else { (h.0 - t.0).signum() };
            pool.push(vec![t, h]);
            if (t.1 - h.1).abs() < 0.5 {
                let y = t.1;
                let w = (h.0 - t.0).abs();
                for &d in &[15.0, -15.0, WIDE_TRACK, -WIDE_TRACK, 26.0, -26.0, 36.0, -36.0] {
                    let leg = (d.abs() * 0.77).max(16.0).min(w * 0.45);
                    pool.push(vec![t, (t.0 + s * leg, y + d), (h.0 - s * leg, y + d), h]);
                }
            } else {
                pool.push(vec![t, (t.0 + s * 16.0, h.1), h]);
                pool.push(vec![t, (h.0 - s * 16.0, t.1), h]);
            }
        }
        let mut best: Option<(u32, f64, Route)> = None;
        for pts in pool {
            if let Some((route, fc)) = Self::build_lenient(pts, obs, spec, Some(x_range)) {
                let sc = score_route(&route, obs, end_dots, 0, 0.0, x_range);
                if best.as_ref().is_none_or(|b| fc < b.0 || (fc == b.0 && sc < b.1)) {
                    best = Some((fc, sc, route));
                    if fc == 0 { break; }
                }
            }
        }
        if let Some((fc, _, r)) = best { return (r, fc); }
        // Degenerate zero-length fallback (only possible if `t` and `h` coincide on a zero-size arrow).
        let (dx, dy) = if dist(t, h) > 0.1 { ((h.0 - t.0) / dist(t, h), (h.1 - t.1) / dist(t, h)) } else { (1.0, 0.0) };
        let base = (h.0 - dx * 12.75, h.1 - dy * 12.75);
        let head = [(base.0 + 6.0 * dy, base.1 - 6.0 * dx), h, (base.0 - 6.0 * dy, base.1 + 6.0 * dx)];
        let pieces = vec![(t, base)];
        let path = format_shaft_path(&[t, base], &[]);
        (Route { path, pieces: pieces.clone(), straight: pieces, bends: Vec::new(), hops: Vec::new(), head }, 1000)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct VerifySpec {
    pub gap: f64,
    pub tail_pullback: f64,
    pub tail_dot: P,
    pub head_dot: P,
    pub allow_below_row: Option<f64>,
    pub check_ceiling: bool,
    pub allow_hops: bool,
    pub tail_is_sign: bool,
}

// ── Geometry primitives ─────────────────────────────────────────────────────

fn unit(a: P, b: P) -> Option<P> { let l = dist(a, b); (l > 1e-6).then(|| ((b.0 - a.0) / l, (b.1 - a.1) / l)) }
fn towards(a: P, b: P, d: f64) -> P { let l = dist(a, b).max(1e-9); (a.0 + (b.0 - a.0) / l * d, a.1 + (b.1 - a.1) / l * d) }
fn cross2(a: P, b: P, c: P) -> f64 { (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0) }

pub(super) fn cross((a, b): (P, P), (c, d): (P, P)) -> bool {
    cross2(a, b, c) * cross2(a, b, d) < -1e-6 && cross2(c, d, a) * cross2(c, d, b) < -1e-6
}

pub(super) fn seg_cross_pt(a: (P, P), b: (P, P)) -> Option<P> {
    let (dx1, dy1) = (a.1.0 - a.0.0, a.1.1 - a.0.1);
    let (dx2, dy2) = (b.1.0 - b.0.0, b.1.1 - b.0.1);
    let den = dx1 * dy2 - dy1 * dx2;
    if den.abs() < 1e-6 { return None; }
    let (rx, ry) = (b.0.0 - a.0.0, b.0.1 - a.0.1);
    let t = (rx * dy2 - ry * dx2) / den;
    let u = (rx * dy1 - ry * dx1) / den;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((a.0.0 + t * dx1, a.0.1 + t * dy1))
}

fn seg_gap(a: (P, P), b: (P, P)) -> f64 {
    if seg_cross_pt(a, b).is_some() { return 0.0; }
    off(a.0, b).min(off(a.1, b)).min(off(b.0, a)).min(off(b.1, a))
}

fn parallel_segs(a: (P, P), b: (P, P), cos_min: f64) -> bool {
    matches!((unit(a.0, a.1), unit(b.0, b.1)), (Some(ua), Some(ub)) if (ua.0 * ub.0 + ua.1 * ub.1).abs() >= cos_min)
}

fn overlap_along(a: (P, P), b: (P, P), tol: f64) -> f64 {
    let Some(u) = unit(a.0, a.1) else { return 0.0 };
    let proj = |p: P| (p.0 - a.0.0) * u.0 + (p.1 - a.0.1) * u.1;
    let perp = |p: P| ((p.0 - a.0.0) * (-u.1) + (p.1 - a.0.1) * u.0).abs();
    let (lo, hi) = (0.0_f64.max(proj(b.0).min(proj(b.1))), dist(a.0, a.1).min(proj(b.0).max(proj(b.1))));
    if hi <= lo { return 0.0; }
    if perp(b.0) > tol && perp(b.1) > tol { return 0.0; }
    hi - lo
}

fn shared_stretch(a: (P, P), b: (P, P), perp: f64) -> f64 {
    if !parallel_segs(a, b, 0.96) || seg_gap(a, b) >= perp { return 0.0; }
    overlap_along(a, b, perp)
}

fn tri_pt_dist(t: [P; 3], p: P) -> f64 {
    let (s0, s1, s2) = (cross2(t[0], t[1], p), cross2(t[1], t[2], p), cross2(t[2], t[0], p));
    if (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0) { return 0.0; }
    off(p, (t[0], t[1])).min(off(p, (t[1], t[2]))).min(off(p, (t[2], t[0])))
}

fn tri_seg_dist(t: [P; 3], s: (P, P)) -> f64 {
    if tri_pt_dist(t, s.0) == 0.0 || tri_pt_dist(t, s.1) == 0.0 { return 0.0; }
    seg_gap(s, (t[0], t[1])).min(seg_gap(s, (t[1], t[2]))).min(seg_gap(s, (t[2], t[0])))
}

fn tri_tri_dist(a: [P; 3], b: [P; 3]) -> f64 {
    if a.iter().any(|&p| tri_pt_dist(b, p) == 0.0) || b.iter().any(|&p| tri_pt_dist(a, p) == 0.0) { return 0.0; }
    let ea = [(a[0], a[1]), (a[1], a[2]), (a[2], a[0])];
    let eb = [(b[0], b[1]), (b[1], b[2]), (b[2], b[0])];
    let mut best = f64::MAX;
    for &s1 in &ea { for &s2 in &eb { best = best.min(seg_gap(s1, s2)); } }
    best
}

fn tri_bbox(t: [P; 3]) -> Rect {
    Rect::new(t[0].0.min(t[1].0).min(t[2].0), t[0].1.min(t[1].1).min(t[2].1), t[0].0.max(t[1].0).max(t[2].0), t[0].1.max(t[1].1).max(t[2].1))
}

/// Exact zero-allocation check whether `a_segs` runs parallel within `SHAFT_MIN_SEP`
/// of `b_segs` for > `SHAFT_CLOSE_LEN` outside `SHAFT_SHARED_R` of `shared_dots`.
fn shafts_too_close(a_segs: &[(P, P)], b_segs: &[(P, P)], shared_dots: &[P]) -> bool {
    let mut close_len = 0.0;
    for &s in a_segs {
        let len = dist(s.0, s.1);
        if len < 1e-6 { continue; }
        let us = ((s.1.0 - s.0.0) / len, (s.1.1 - s.0.1) / len);
        let horiz = (s.0.1 - s.1.1).abs() < 0.05;
        let vert = (s.0.0 - s.1.0).abs() < 0.05;
        let (sl, sr, st, sb) = (s.0.0.min(s.1.0) - SHAFT_MIN_SEP, s.0.0.max(s.1.0) + SHAFT_MIN_SEP, s.0.1.min(s.1.1) - SHAFT_MIN_SEP, s.0.1.max(s.1.1) + SHAFT_MIN_SEP);

        // Fast exact O(1) interval union for axis-aligned parallel pieces (95%+ of shafts).
        let mut ivs = [(0.0_f64, 0.0_f64); 16];
        let mut niv = 0usize;
        let mut any_slanted = false;
        let mut has_par = false;
        for &t in b_segs {
            if t.0.0.max(t.1.0) < sl || t.0.0.min(t.1.0) > sr || t.0.1.max(t.1.1) < st || t.0.1.min(t.1.1) > sb { continue; }
            let Some(ut) = unit(t.0, t.1) else { continue };
            if (us.0 * ut.0 + us.1 * ut.1).abs() < SHAFT_PAR_COS { continue; }
            if seg_gap(s, t) >= SHAFT_MIN_SEP { continue; }
            has_par = true;
            if horiz && (t.0.1 - t.1.1).abs() < 0.05 {
                let dy = (s.0.1 - t.0.1).abs();
                if dy < SHAFT_MIN_SEP {
                    let rx = (SHAFT_MIN_SEP * SHAFT_MIN_SEP - dy * dy).sqrt();
                    let u0 = (t.0.0 - s.0.0) * us.0;
                    let u1 = (t.1.0 - s.0.0) * us.0;
                    let lo = (u0.min(u1) - rx).max(0.0);
                    let hi = (u0.max(u1) + rx).min(len);
                    if hi > lo && niv < ivs.len() { ivs[niv] = (lo, hi); niv += 1; } else if hi > lo { any_slanted = true; }
                }
            } else if vert && (t.0.0 - t.1.0).abs() < 0.05 {
                let dx = (s.0.0 - t.0.0).abs();
                if dx < SHAFT_MIN_SEP {
                    let ry = (SHAFT_MIN_SEP * SHAFT_MIN_SEP - dx * dx).sqrt();
                    let u0 = (t.0.1 - s.0.1) * us.1;
                    let u1 = (t.1.1 - s.0.1) * us.1;
                    let lo = (u0.min(u1) - ry).max(0.0);
                    let hi = (u0.max(u1) + ry).min(len);
                    if hi > lo && niv < ivs.len() { ivs[niv] = (lo, hi); niv += 1; } else if hi > lo { any_slanted = true; }
                }
            } else {
                any_slanted = true;
            }
        }
        if !has_par { continue; }
        if !any_slanted {
            if niv == 0 { continue; }
            ivs[..niv].sort_by(|a, b| a.0.total_cmp(&b.0));
            // Merge intervals and subtract shared-dot exclusion disks analytically.
            let mut m = [(0.0_f64, 0.0_f64); 16];
            let mut nm = 0usize;
            for &(lo, hi) in &ivs[..niv] {
                if nm > 0 && lo <= m[nm - 1].1 { m[nm - 1].1 = m[nm - 1].1.max(hi); }
                else { m[nm] = (lo, hi); nm += 1; }
            }
            for &sd in shared_dots {
                let perp = ((sd.0 - s.0.0) * (-us.1) + (sd.1 - s.0.1) * us.0).abs();
                if perp >= SHAFT_SHARED_R { continue; }
                let reach = (SHAFT_SHARED_R * SHAFT_SHARED_R - perp * perp).sqrt();
                let u = (sd.0 - s.0.0) * us.0 + (sd.1 - s.0.1) * us.1;
                let (elo, ehi) = (u - reach, u + reach);
                let mut next = [(0.0_f64, 0.0_f64); 16];
                let mut nn = 0usize;
                for &(lo, hi) in &m[..nm] {
                    if hi <= elo || lo >= ehi { if nn < 16 { next[nn] = (lo, hi); nn += 1; } }
                    else {
                        if lo < elo && nn < 16 { next[nn] = (lo, elo); nn += 1; }
                        if hi > ehi && nn < 16 { next[nn] = (ehi, hi); nn += 1; }
                    }
                }
                m = next; nm = nn;
            }
            for &(lo, hi) in &m[..nm] { close_len += hi - lo; }
            if close_len > SHAFT_CLOSE_LEN { return true; }
        } else {
            // Slanted parallel pieces: sample ONLY across projected overlap, zero heap allocation.
            let mut lo_u = len;
            let mut hi_u = 0.0_f64;
            for &t in b_segs {
                if let Some(ut) = unit(t.0, t.1) {
                    if (us.0 * ut.0 + us.1 * ut.1).abs() >= SHAFT_PAR_COS && seg_gap(s, t) < SHAFT_MIN_SEP {
                        let u0 = (t.0.0 - s.0.0) * us.0 + (t.0.1 - s.0.1) * us.1;
                        let u1 = (t.1.0 - s.0.0) * us.0 + (t.1.1 - s.0.1) * us.1;
                        lo_u = lo_u.min((u0.min(u1) - SHAFT_MIN_SEP).max(0.0));
                        hi_u = hi_u.max((u0.max(u1) + SHAFT_MIN_SEP).min(len));
                    }
                }
            }
            if hi_u <= lo_u { continue; }
            let span = hi_u - lo_u;
            let steps = (span / 1.5).ceil().max(1.0) as usize;
            let step = span / steps as f64;
            for k in 0..steps {
                let u = lo_u + (k as f64 + 0.5) * step;
                let q = (s.0.0 + us.0 * u, s.0.1 + us.1 * u);
                if shared_dots.iter().any(|&d| dist(q, d) <= SHAFT_SHARED_R) { continue; }
                let hit = b_segs.iter().any(|&t| {
                    unit(t.0, t.1).is_some_and(|ut| (us.0 * ut.0 + us.1 * ut.1).abs() >= SHAFT_PAR_COS) && off(q, t) < SHAFT_MIN_SEP
                });
                if hit {
                    close_len += step;
                    if close_len > SHAFT_CLOSE_LEN { return true; }
                }
            }
        }
    }
    false
}

fn tri_rect_dist(t: [P; 3], r: &Rect) -> f64 {
    if t.iter().any(|&p| r.has(p)) { return 0.0; }
    let c = [(r.left, r.top), (r.right, r.top), (r.right, r.bottom), (r.left, r.bottom)];
    if c.iter().any(|&p| tri_pt_dist(t, p) == 0.0) { return 0.0; }
    [(c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0])].into_iter().map(|e| tri_seg_dist(t, e)).fold(f64::MAX, f64::min)
}

fn tri_overlap_area(a: [P; 3], b: [P; 3]) -> f64 {
    let ccw = |mut t: [P; 3]| { if cross2(t[0], t[1], t[2]) < 0.0 { t.swap(1, 2); } t };
    let (a, b) = (ccw(a), ccw(b));
    let mut poly = a.to_vec();
    for i in 0..3 {
        let (e0, e1) = (b[i], b[(i + 1) % 3]);
        if poly.is_empty() { return 0.0; }
        let prev = poly;
        poly = Vec::with_capacity(prev.len() + 1);
        for j in 0..prev.len() {
            let (p, q) = (prev[j], prev[(j + 1) % prev.len()]);
            let (dp, dq) = (cross2(e0, e1, p), cross2(e0, e1, q));
            let isect = || { let d = dp - dq; if d.abs() < 1e-12 { p } else { (p.0 + dp / d * (q.0 - p.0), p.1 + dp / d * (q.1 - p.1)) } };
            if dp >= -1e-9 { if dq >= -1e-9 { poly.push(q); } else { poly.push(isect()); } }
            else if dq >= -1e-9 { poly.push(isect()); poly.push(q); }
        }
    }
    if poly.len() < 3 { return 0.0; }
    let mut area = 0.0;
    for i in 0..poly.len() { let (p, q) = (poly[i], poly[(i + 1) % poly.len()]); area += p.0 * q.1 - q.0 * p.1; }
    (area * 0.5).abs()
}

fn clean_corners(pts: Vec<P>) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_none_or(|&q| dist(p, q) > 0.25) { out.push(p); }
    }
    let mut i = 1;
    while i + 1 < out.len() {
        let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
        if let (Some(u1), Some(u2)) = (unit(a, b), unit(b, c)) {
            if u1.0 * u2.0 + u1.1 * u2.1 > 0.9999 { out.remove(i); continue; }
        }
        i += 1;
    }
    out
}

fn extract_bends(straight: &[(P, P)]) -> Vec<P> {
    let mut out = Vec::new();
    for w in straight.windows(2) {
        if dist(w[0].1, w[1].0) < 0.5 {
            if let (Some(u0), Some(u1)) = (unit(w[0].0, w[0].1), unit(w[1].0, w[1].1)) {
                if u0.0 * u1.0 + u0.1 * u1.1 < 0.995 { out.push(w[0].1); }
            }
        }
    }
    out
}

// ── Shaft construction (with verified hop arcs over dots) ───────────────────

fn format_shaft_path(p: &[P], hops: &[(P, bool)]) -> String {
    use std::fmt::Write;
    let mut path = String::with_capacity(p.len() * 24 + hops.len() * 48);
    let _ = write!(path, "M {} {}", p[0].0, p[0].1);
    for w in p.windows(2) {
        let (a, b) = (w[0], w[1]);
        if !hops.is_empty() && (a.1 - b.1).abs() < 0.5 {
            let right = b.0 > a.0;
            let (lo, hi) = (a.0.min(b.0), a.0.max(b.0));
            for &(hc, up) in hops {
                if (hc.1 - a.1).abs() < 0.5 && hc.0 > lo && hc.0 < hi {
                    let d = if right { HOP_R } else { -HOP_R };
                    let (p0, p1) = ((hc.0 - d, a.1), (hc.0 + d, a.1));
                    let _ = write!(path, " L {} {} A {HOP_R} {HOP_R} 0 0 {} {} {}", p0.0, p0.1, u8::from(right == up), p1.0, p1.1);
                }
            }
        }
        let _ = write!(path, " L {} {}", b.0, b.1);
    }
    path
}

/// Build 8 chord segments approximating a semicircular hop of radius `HOP_R` centered at `(x, y)`.
fn hop_arc_segs(x: f64, y: f64, right: bool, up: bool) -> [(P, P); 8] {
    let d = if right { HOP_R } else { -HOP_R };
    let mut prev = (x - d, y);
    let mut out = [(prev, prev); 8];
    for (k, slot) in out.iter_mut().enumerate() {
        let ang = std::f64::consts::PI * ((k + 1) as f64 / 8.0);
        let pt = (x - d * ang.cos(), y + if up { -HOP_R } else { HOP_R } * ang.sin());
        *slot = (prev, pt);
        prev = pt;
    }
    out
}

/// Evaluate whether a hop over `(x, y)` on side `up` (over) or `!up` (under) is locally clear
/// of arrowhead triangles, placed shafts, dots, signs, and headers, and return its minimum
/// clearance to placed arrows so we choose the side away from any arrow at that dot.
fn hop_side_clearance(x: f64, y: f64, right: bool, up: bool, obs: &Obstacles) -> (bool, f64) {
    let segs = hop_arc_segs(x, y, right, up);
    let (al, ar) = (x - HOP_R, x + HOP_R);
    let (at, ab) = if up { (y - HOP_R, y) } else { (y, y + HOP_R) };
    if at < 3.0 || al < 3.0 { return (false, 0.0); }
    for &d in &obs.dots {
        if dist(d, (x, y)) <= 1.0 { continue; }
        if d.0 < al - 10.0 || d.0 > ar + 10.0 || d.1 < at - 10.0 || d.1 > ab + 10.0 { continue; }
        if segs.iter().any(|&s| off(d, s) < SHAFT_DOT_MIN) { return (false, 0.0); }
    }
    for s in &obs.signs {
        if s.area.right < al - 6.0 || s.area.left > ar + 6.0 || s.area.bottom < at - 6.0 || s.area.top > ab + 6.0 { continue; }
        let min_s = if s.beside { SHAFT_SIGN_MIN + 0.1 } else { SHAFT_SIGN_MIN };
        if segs.iter().any(|&seg| s.area.off_seg(seg) < min_s) { return (false, 0.0); }
    }
    for h in &obs.headers {
        if h.right < al - 6.0 || h.left > ar + 6.0 || h.bottom < at - 6.0 || h.top > ab + 6.0 { continue; }
        if segs.iter().any(|&seg| h.off_seg(seg) < SHAFT_HDR_MIN) { return (false, 0.0); }
    }
    let mut min_arrow_d = 100.0_f64;
    let mut opp_side_busy = false;
    for o in &obs.arrows {
        if o.bbox.right < al - 12.0 || o.bbox.left > ar + 12.0 || o.bbox.bottom < at - 12.0 || o.bbox.top > ab + 12.0 { continue; }
        // Never draw a second hop on the opposite side of a dot that already has a hop (avoids sealing the dot in a ring).
        let opp_apex = (x, if up { y + HOP_R } else { y - HOP_R });
        if o.pieces.iter().any(|&os| off(opp_apex, os) < 2.0) { return (false, 0.0); }
        // Check arrowhead triangle explicitly (Property g).
        for &seg in &segs {
            let hd = tri_seg_dist(o.head, seg);
            if hd < SHAFT_HEAD_MIN { return (false, 0.0); }
            min_arrow_d = min_arrow_d.min(hd);
        }
        // Check placed arrow bends and endpoints against the hop arc (Property f).
        for &b in &o.bends {
            if segs.iter().any(|&seg| off(b, seg) < BEND_CLEAR) { return (false, 0.0); }
        }
        for &ep in &[o.tail_pt, o.tip] {
            if segs.iter().any(|&seg| off(ep, seg) < BEND_CLEAR) { return (false, 0.0); }
        }
        // Check parallel proximity near the apex (Property b) and general arrow clearance.
        let apex = (x, if up { y - HOP_R } else { y + HOP_R });
        let opp_band = (x, if up { y + TRACK } else { y - TRACK });
        for &os in &o.pieces {
            let d = off(apex, os);
            min_arrow_d = min_arrow_d.min(d);
            if (os.0.1 - os.1.1).abs() < 1.0 && d < SHAFT_MIN_SEP { return (false, 0.0); }
            if off(opp_band, os) < 10.0 { opp_side_busy = true; }
        }
        // Prefer hopping onto the side away from any arrow ending or starting at this dot.
        if dist(o.head_dot, (x, y)) < 1.0 {
            let hc_y = (o.head[0].1 + o.head[1].1 + o.head[2].1) / 3.0;
            if (up && hc_y < y - 0.5) || (!up && hc_y > y + 0.5) { min_arrow_d = min_arrow_d.min(2.0); }
            else { opp_side_busy = true; }
        }
        if dist(o.tail_dot, (x, y)) < 1.0 {
            if let Some(&(p0, p1)) = o.pieces.first() {
                let mid_y = (p0.1 + p1.1) * 0.5;
                if (up && mid_y < y - 0.5) || (!up && mid_y > y + 0.5) { min_arrow_d = min_arrow_d.min(2.0); }
                else { opp_side_busy = true; }
            }
        }
    }
    // Never hop over a dot that was sealed off on a prior pass.
    if obs.no_hop_dots.iter().any(|&d| dist(d, (x, y)) < 1.0) {
        return (false, 0.0);
    }
    // If this dot still needs a `Side` sign/CallerL attached and its opposite side is already occupied
    // by another arrow, do not seal the dot's last remaining side with a horizontal hop.
    if opp_side_busy && obs.side_dots.iter().any(|&d| dist(d, (x, y)) < 1.0) {
        return (false, 0.0);
    }
    (true, min_arrow_d)
}

#[allow(clippy::type_complexity)]
fn build_shaft_with_mask(
    p: &[P],
    hop_specs: &[(usize, f64, bool)],
    up_mask: u32,
) -> (Vec<(P, P)>, Vec<(P, P)>, Vec<(P, bool)>) {
    let n = p.len();
    let (mut pieces, mut straight, mut hops) = (Vec::with_capacity(n + hop_specs.len() * 8), Vec::with_capacity(n + hop_specs.len()), Vec::with_capacity(hop_specs.len()));
    let mut h_idx = 0usize;
    for (seg_idx, w) in p.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let mut from = a;
        while h_idx < hop_specs.len() && hop_specs[h_idx].0 == seg_idx {
            let (_, x, right) = hop_specs[h_idx];
            let up = ((up_mask >> h_idx) & 1) != 0;
            let d = if right { HOP_R } else { -HOP_R };
            let (p0, p1) = ((x - d, a.1), (x + d, a.1));
            if dist(from, p0) > 0.2 { pieces.push((from, p0)); straight.push((from, p0)); }
            pieces.extend_from_slice(&hop_arc_segs(x, a.1, right, up));
            hops.push(((x, a.1), up));
            from = p1;
            h_idx += 1;
        }
        if dist(from, b) > 0.2 { pieces.push((from, b)); straight.push((from, b)); }
    }
    (pieces, straight, hops)
}

fn build_verified_shaft(corners: &[P], obs: &Obstacles, spec: VerifySpec) -> Option<(Route, Vec<P>)> {
    let mut p = corners.to_vec();
    let n = p.len();
    let (tail, end) = (p[0], p[n - 1]);
    if dist(tail, p[1]) < spec.tail_pullback + 0.5 || dist(p[n - 2], end) < spec.gap + 0.5 { return None; }
    if n == 2 && dist(tail, end) < spec.tail_pullback + spec.gap + 0.5 { return None; }
    // Property (i): a bent arrow keeps >= ~6 px of straight shaft between its last bend and head base,
    // and between its tail dot and first bend.
    if n >= 3 {
        if dist(p[n - 2], end) < spec.gap + MIN_END_PIECE { return None; }
        if spec.tail_pullback > 0.0 && dist(tail, p[1]) < spec.tail_pullback + MIN_END_PIECE { return None; }
    }
    if spec.tail_pullback > 0.0 { p[0] = towards(tail, p[1], spec.tail_pullback); }
    let base = towards(end, p[n - 2], spec.gap);
    let l = dist(p[n - 2], end);
    let (cos, sin) = ((end.0 - p[n - 2].0) / l, (end.1 - p[n - 2].1) / l);
    p[n - 1] = base;
    let head = [(base.0 + 6.0 * sin, base.1 - 6.0 * cos), (base.0 + 12.75 * cos, base.1 + 12.75 * sin), (base.0 - 6.0 * sin, base.1 + 6.0 * cos)];

    // Collect every intermediate dot along horizontal segments (including dots where another arrow ends!).
    let mut hop_specs: Vec<(usize, f64, bool)> = Vec::new();
    let mut pref_mask: u32 = 0;
    let mut alt_ok: u32 = 0;
    if spec.allow_hops {
        for (seg_idx, w) in p.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if (a.1 - b.1).abs() >= 0.5 { continue; }
            let right = b.0 > a.0;
            let (lo, hi) = (a.0.min(b.0) + HOP_R, a.0.max(b.0) - HOP_R);
            let mut over: Vec<f64> = obs.dots.iter()
                .filter(|q| (q.1 - a.1).abs() < 0.5 && q.0 > lo && q.0 < hi)
                .filter(|q| !obs.signs.iter().any(|s| !s.beside && dist(s.area.middle(), **q) < 12.0))
                .map(|q| q.0).collect();
            over.sort_by(|x, y| if right { x.total_cmp(y) } else { y.total_cmp(x) });
            over.dedup_by(|x, y| (*x - *y).abs() < 0.5);
            for x in over {
                let idx = hop_specs.len();
                if idx >= 16 { return None; }
                let (ok_up, d_up) = hop_side_clearance(x, a.1, right, true, obs);
                let (ok_dn, d_dn) = hop_side_clearance(x, a.1, right, false, obs);
                if !ok_up && !ok_dn { return None; }
                let choose_up = match (ok_up, ok_dn) {
                    (true, false) => true,
                    (false, true) => false,
                    (true, true) => d_up + 0.5 >= d_dn,
                    (false, false) => unreachable!(),
                };
                if choose_up { pref_mask |= 1 << idx; }
                if ok_up && ok_dn { alt_ok |= 1 << idx; }
                hop_specs.push((seg_idx, x, right));
            }
        }
    }

    // Try preferred hop-side combination first; if check_route rejects it, try other locally-clear combinations (up to 3 flippable hops).
    let try_mask = |mask: u32| -> Option<Route> {
        let (pieces, straight, hops) = build_shaft_with_mask(&p, &hop_specs, mask);
        let bends = extract_bends(&straight);
        let route = Route { path: String::new(), pieces, straight, bends, hops, head };
        check_route(&route, corners, obs, spec).then_some(route)
    };
    if let Some(r) = try_mask(pref_mask) { return Some((r, p)); }
    let flippable: Vec<usize> = (0..hop_specs.len()).filter(|&i| ((alt_ok >> i) & 1) != 0).take(3).collect();
    if !flippable.is_empty() {
        for bits in 1u32..(1u32 << flippable.len()) {
            let mut m = pref_mask;
            for (k, &idx) in flippable.iter().enumerate() {
                if ((bits >> k) & 1) != 0 { m ^= 1 << idx; }
            }
            if let Some(r) = try_mask(m) { return Some((r, p)); }
        }
    }
    None
}

// ── Complete obstacle & rule verification (old + a, b, c, d, f) ─────────────

const TICK_DIRS: [(f64, f64); 8] = [(1.0, 0.0), (-1.0, 0.0), (0.8, 0.8), (-0.8, 0.8), (0.8, -0.8), (-0.8, -0.8), (0.0, 1.0), (0.0, -1.0)];

/// Use the very same options during route selection and painting.
/// A crowded dot can have arrows at every ordinary angle.
fn directions() -> impl Iterator<Item=P> {
    TICK_DIRS.iter().copied().chain((0..32).map(|i| {
        let angle=std::f64::consts::TAU * (i as f64 / 32.);
        (angle.cos(),angle.sin())
    }))
}

fn tick_dir_clear(
    td: TickSpec,
    dir: (f64, f64),
    arrows: &[PlacedArrow],
    extra: Option<&PlacedArrow>,
    signs: &[SignObstacle],
    brackets: &[(P, P)],
    other_lines: &[(P, P)],
) -> bool {
    let (at, (dx, dy)) = (td.at, dir);
    let len = if td.radius > 0. { 10.0 } else { 11.0 };
    let to = (at.0 + dx * len, at.1 + dy * len);
    let circle_c = (at.0 + dx * 14.0, at.1 + dy * 14.0);
    let far_end = if td.radius > 0. { 14.0 + td.radius } else { 15.0 };
    let tip = (at.0 + dx * far_end, at.1 + dy * far_end);
    if tip.0 < 3.0 || tip.1 < 3.0 { return false; }
    let seg = (at, to);
    let full = (at, tip);
    let check_arr = |a: &PlacedArrow| -> bool {
        if a.bbox.right < at.0.min(tip.0) - 11.0 || a.bbox.left > at.0.max(tip.0) + 11.0
            || a.bbox.bottom < at.1.min(tip.1) - 11.0 || a.bbox.top > at.1.max(tip.1) + 11.0 { return true; }
        let uses = dist(a.tail_pt, at) < AT_DOT || dist(a.tip, at) < AT_DOT || dist(a.tail_dot, at) < 1.0 || dist(a.head_dot, at) < 1.0;
        // The tick stops at ten units, the circle is centred at
        // fourteen. Check each with its own width, including the
        // larger outline used for a conditional drop.
        if td.radius > 0.0 {
            let extra = td.radius - 5.0;
            if a.pieces.iter().any(|&s| off(circle_c, s) < SHAFT_DOT_MIN + extra)
                || tri_pt_dist(a.head, circle_c) < HEAD_DOT_MIN + extra { return false; }
        }
        if uses {
            if a.pieces.iter().any(|&s| off(to, s) < SHAFT_TICK_MIN)
                || tri_pt_dist(a.head, to) < HEAD_TICK_MIN { return false; }
            let mid = (at.0 + dx * (far_end * 0.6), at.1 + dy * (far_end * 0.6));
            for &s in &a.pieces {
                let near_s = dist(s.0, at) < AT_DOT + 1.0 || dist(s.1, at) < AT_DOT + 1.0;
                if near_s {
                    let other_end = if dist(s.0, at) < dist(s.1, at) { s.1 } else { s.0 };
                    if off(mid, s) < 3.5 && dist(other_end, to) < dist(other_end, at) { return false; }
                }
            }
        } else {
            if a.pieces.iter().any(|&s| seg_gap(seg, s) < SHAFT_TICK_MIN) { return false; }
            if tri_seg_dist(a.head, seg) < HEAD_TICK_MIN { return false; }
        }
        true
    };
    if extra.is_some_and(|e| !check_arr(e)) || arrows.iter().any(|a| !check_arr(a)) { return false; }
    if signs.iter().any(|g| (g.beside || dist(g.area.middle(), at) >= AT_DOT) && g.ink().off_seg(full) < 1.5) { return false; }
    if brackets.iter().any(|&b| {
        if off(at,b)<0.6 {
            off(to, b) < 2.0 || td.radius > 0. && off(circle_c, b) < td.radius + 2.
        } else {seg_gap(full,b)<2.0}
    }) {return false;}
    if other_lines.iter().any(|&l| seg_gap(full, l) < 2.5) { return false; }
    true
}

pub(crate) fn pick_tick_dir(
    td: TickSpec,
    arrows: &[PlacedArrow],
    signs: &[SignObstacle],
    brackets: &[(P, P)],
    other_lines: &[(P, P)],
) -> (f64, f64) {
    if let Some(dir)=directions().find(|&d|tick_dir_clear(td,d,arrows,None,signs,brackets,other_lines)) {
        return dir;
    }
    // Even a minimum-fault arrow layout needs its exit. A fixed
    // fallback direction can put it directly on a transfer head.
    let room=|&(dx,dy):&P| {
        let (x,y)=td.at;
        let reach=if td.radius > 0. {14.} else {11.};
        let end=(x+dx*reach,y+dy*reach);
        let mut space=end.0.min(end.1)-7.;
        for a in arrows {
            space=space.min(tri_pt_dist(a.head,end)-HEAD_DOT_MIN);
            for &s in &a.pieces {space=space.min(off(end,s)-SHAFT_DOT_MIN);}
        }
        for sign in signs {space=space.min(sign.ink().off_seg((end,end))-SIGN_DOT_MIN);}
        for &s in brackets.iter().chain(other_lines) {space=space.min(off(end,s)-7.);}
        space
    };
    directions().max_by(|a,b|room(a).total_cmp(&room(b))).unwrap()
}

#[test]
fn an_exit_keeps_clear_of_a_head_on_a_crowded_dot() {
    let tick=TickSpec {at:(60.,60.),radius:6.};
    let arrow=PlacedArrow::from_fixed(vec![((82.,60.),(78.,60.))],
        [(78.,66.),(65.25,60.),(78.,54.)],(82.,60.),tick.at);
    let through=[((42.,60.),(60.,60.))];
    let (dx,dy)=pick_tick_dir(tick,std::slice::from_ref(&arrow),&[],&[],&through);
    assert!(tri_pt_dist(arrow.head,(60.+dx*14.,60.+dy*14.))>6.);
}

fn departure_clear(origin: P, seg: (P, P), other: &PlacedArrow) -> bool {
    if dist(origin, other.tail_dot) >= 1.0 { return true; }
    let Some(&s) = other.pieces.first() else { return true };
    unit(seg.0, seg.1).zip(unit(s.0, s.1)).is_none_or(|(u, v)| u.0 * v.0 + u.1 * v.1 <= STEEP_COS)
}

fn check_route(route: &Route, corners: &[P], obs: &Obstacles, spec: VerifySpec) -> bool {
    eval_route_faults(route, corners, obs, spec, None, true) == 0
}

/// Evaluates all geometric rules against `route`.
/// When `early_exit == true` (used by `Route::verify`), returns `1` on the very first fault.
/// When `early_exit == false` (used by `Route::best_effort_*`), returns a weighted fault severity
/// so fallback routes prefer breaking the fewest and mildest rules (Property l).
fn eval_route_faults(
    route: &Route,
    corners: &[P],
    obs: &Obstacles,
    spec: VerifySpec,
    x_range: Option<(f64, f64)>,
    early_exit: bool,
) -> u32 {
    let segs = &route.pieces;
    let head = route.head;
    let tail_pt = segs.first().map_or(spec.tail_dot, |s| s.0);
    let tip_pt = head[1];
    let mut cost: u32 = 0;

    let (mut bl, mut br, mut bt, mut bb) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(a, b) in segs { bl = bl.min(a.0).min(b.0); br = br.max(a.0).max(b.0); bt = bt.min(a.1).min(b.1); bb = bb.max(a.1).max(b.1); }
    for p in head { bl = bl.min(p.0); br = br.max(p.0); bt = bt.min(p.1); bb = bb.max(p.1); }
    // 1. Page bounds.
    if bl < 3.0 || bt < 3.0 {
        if early_exit { return 1; }
        cost += 500;
    }
    if !early_exit && x_range.is_some_and(|(xl, xr)| bl < xl || br > xr) {
        cost += 120;
    }

    // 2. Ceiling (`arrow-in-later-row`).
    if spec.check_ceiling {
        let low_y = spec.tail_dot.1.max(spec.head_dot.1);
        let limit = spec.allow_below_row.unwrap_or_else(|| {
            obs.live_rows.iter().copied().find(|&ry| ry > low_y + 15.0).map_or(f64::MAX, |ry| ry - 8.5)
        });
        if corners.iter().skip(1).take(corners.len().saturating_sub(2)).any(|p| p.1 > limit) {
            if early_exit { return 1; }
            cost += 400;
        }
    }

    // 2b. Property (i): no bend corner reaches beside the arrowhead.
    let head_mid = ((head[0].0 + head[2].0) * 0.5, (head[0].1 + head[2].1) * 0.5);
    if !route.bends.is_empty() {
        if let Some(uf) = unit(head_mid, tip_pt) {
            for &v in &route.bends {
                let proj = (v.0 - head_mid.0) * uf.0 + (v.1 - head_mid.1) * uf.1;
                if proj > -5.5 && tri_pt_dist(head, v) < 8.6 {
                    if early_exit { return 1; }
                    cost += 10;
                    break;
                }
            }
        }
    }

    // 3. Property (a): clear angle (>= 25.2°) at tail and head dots against EVERY line meeting that dot.
    let u_arr = unit(tip_pt, head_mid);
    let u_dep = segs.first().and_then(|s| unit(s.0, s.1));
    'steep: for (end_pt, dot_ref, u_opt) in [(tail_pt, spec.tail_dot, u_dep), (tip_pt, spec.head_dot, u_arr)] {
        let Some(u) = u_opt else { continue };
        for &d in &obs.dots {
            if dist(d, end_pt) > AT_DOT && dist(d, dot_ref) >= 1.0 { continue; }
            for &(p, q) in &obs.lines {
                let away = if dist(p, d) < 1.5 { Some(q) } else if dist(q, d) < 1.5 { Some(p) }
                    else if off(d, (p, q)) < 1.5 {
                        if let Some(lu) = unit(p, q) {
                            if (u.0 * lu.0 + u.1 * lu.1).abs() > STEEP_COS {
                                if early_exit { return 1; }
                                cost += 30;
                                continue 'steep;
                            }
                        }
                        None
                    } else { None };
                if let Some(other) = away {
                    if let Some(lu) = unit(d, other) {
                        if u.0 * lu.0 + u.1 * lu.1 > STEEP_COS {
                            if early_exit { return 1; }
                            cost += 30;
                            continue 'steep;
                        }
                    }
                }
            }
        }
    }

    // 4. Non-own dots (`arrow-through-dot` + Property d).
    for &d in &obs.dots {
        if d.1 < bt - 11.0 || d.1 > bb + 11.0 || d.0 < bl - 11.0 || d.0 > br + 11.0 { continue; }
        if dist(d, spec.tail_dot) < 1.0 || dist(d, spec.head_dot) < 1.0 || dist(d, tail_pt) < 12.0 || dist(d, tip_pt) < 12.0 { continue; }
        if route.hops.iter().any(|&(hc, _)| dist(hc, d) < 1.0) { continue; }
        let ds = segs.iter().map(|&s| off(d, s)).fold(f64::MAX, f64::min);
        let dh = tri_pt_dist(head, d);
        if ds < SHAFT_DOT_MIN || dh < HEAD_DOT_MIN {
            if early_exit { return 1; }
            cost += if ds < 5.5 || dh < 5.5 { 300 } else { 15 };
        }
    }

    // 5. Non-own signs (`arrow-over-sign` + Property d).
    let at_sign = |a: Rect, pt: P| a.off_seg((pt, pt)) < 5.0;
    for s in &obs.signs {
        if s.area.bottom < bt - 7.0 || s.area.top > bb + 7.0 || s.area.right < bl - 7.0 || s.area.left > br + 7.0 { continue; }
        let own = (spec.tail_is_sign && s.beside && at_sign(s.area, spec.tail_dot))
            || (!s.beside && (dist(s.area.middle(), spec.tail_dot) < 1.0 || dist(s.area.middle(), spec.head_dot) < 1.0));
        if own { continue; }
        let min_s = if s.beside { SHAFT_SIGN_MIN + 0.1 } else { SHAFT_SIGN_MIN };
        let ds = segs.iter().map(|&seg| s.area.off_seg(seg)).fold(f64::MAX, f64::min);
        let dh = tri_rect_dist(head, &s.area);
        if ds < min_s || dh < HEAD_SIGN_MIN {
            if early_exit { return 1; }
            cost += if ds < 2.5 || dh < 1.0 { 200 } else { 15 };
        }
    }

    // 6. Column headers (Property d).
    for h in &obs.headers {
        if h.bottom < bt - 7.0 || h.top > bb + 7.0 || h.right < bl - 7.0 || h.left > br + 7.0 { continue; }
        let ds = segs.iter().map(|&seg| h.off_seg(seg)).fold(f64::MAX, f64::min);
        let dh = tri_rect_dist(head, h);
        if ds < SHAFT_HDR_MIN || dh < HEAD_HDR_MIN {
            if early_exit { return 1; }
            cost += if ds < 2.5 || dh < 1.0 { 250 } else { 15 };
        }
    }

    // 7. Column & branch lines (`arrow-along-line`).
    for &seg in segs {
        if (seg.0.1 - seg.1.1).abs() < 1.0 { continue; }
        let (sl, sr, st, sb) = (seg.0.0.min(seg.1.0) - ALONG_CLOSE, seg.0.0.max(seg.1.0) + ALONG_CLOSE, seg.0.1.min(seg.1.1) - ALONG_CLOSE, seg.0.1.max(seg.1.1) + ALONG_CLOSE);
        for &line in &obs.lines {
            if line.0.1.max(line.1.1) < st || line.0.1.min(line.1.1) > sb || line.0.0.max(line.1.0) < sl || line.0.0.min(line.1.0) > sr { continue; }
            if seg_gap(seg, line) < ALONG_CLOSE && parallel_segs(seg, line, ALONG_COS) && overlap_along(seg, line, ALONG_CLOSE) > ALONG_MAX_LEN {
                if early_exit { return 1; }
                cost += 120;
            }
        }
    }

    // 8. Already-placed arrows (Properties b, c, f, g + on-one-shaft + read-as-one + same-dot departure).
    let first_seg = segs.first().copied();
    let last_seg = segs.last().copied();
    let hb = tri_bbox(head);
    for other in &obs.arrows {
        let ob = &other.bbox;
        if ob.bottom < bt - 15.0 || ob.top > bb + 15.0 || ob.right < bl - 15.0 || ob.left > br + 15.0 { continue; }

        // 8a. Properties (c) & (g): arrowheads keep >= 2.05 px clear background, and no shaft within 4.55 px of another head (NO shared-dot exclusion!).
        let ohb = &other.head_bbox;
        if ohb.bottom >= hb.top - HEAD_HEAD_MIN && ohb.top <= hb.bottom + HEAD_HEAD_MIN
            && ohb.right >= hb.left - HEAD_HEAD_MIN && ohb.left <= hb.right + HEAD_HEAD_MIN
            && (tri_tri_dist(head, other.head) < HEAD_HEAD_MIN || tri_overlap_area(head, other.head) > HEAD_OVERLAP_MAX)
        {
            if early_exit { return 1; }
            cost += 40;
        }
        if dist(tip_pt, other.tip) < 16.0 && obs.dots.iter().any(|&d| dist(d, tip_pt) <= AT_DOT && dist(d, other.tip) <= AT_DOT) {
            let om = ((other.head[0].0 + other.head[2].0) * 0.5, (other.head[0].1 + other.head[2].1) * 0.5);
            if let (Some(u1), Some(u2)) = (u_arr, unit(other.tip, om)) {
                if u1.0 * u2.0 + u1.1 * u2.1 > HEAD_ANGLE_COS {
                    if early_exit { return 1; }
                    cost += 40;
                }
            }
        }
        if ohb.bottom >= bt - SHAFT_HEAD_MIN && ohb.top <= bb + SHAFT_HEAD_MIN
            && ohb.right >= bl - SHAFT_HEAD_MIN && ohb.left <= br + SHAFT_HEAD_MIN
            && segs.iter().any(|&s| tri_seg_dist(other.head, s) < SHAFT_HEAD_MIN)
        {
            if early_exit { return 1; }
            cost += 60;
        }
        if ob.bottom >= hb.top - SHAFT_HEAD_MIN && ob.top <= hb.bottom + SHAFT_HEAD_MIN
            && ob.right >= hb.left - SHAFT_HEAD_MIN && ob.left <= hb.right + SHAFT_HEAD_MIN
            && other.pieces.iter().any(|&s| tri_seg_dist(head, s) < SHAFT_HEAD_MIN)
        {
            if early_exit { return 1; }
            cost += 60;
        }

        // 8b. Property (b) & `arrows-on-one-shaft`: shared stretch and exact O(1) parallel gap.
        let mut shared_dots = [(0.0, 0.0); 2];
        let mut shared_n = 0usize;
        for &d in &obs.dots {
            if shared_n == 2 { break; }
            if (dist(d, tail_pt) <= AT_DOT || dist(d, tip_pt) <= AT_DOT)
                && (dist(d, other.tail_pt) <= AT_DOT || dist(d, other.tip) <= AT_DOT)
            {
                shared_dots[shared_n] = d;
                shared_n += 1;
            }
        }
        'stretch: for &s1 in segs {
            for &s2 in &other.pieces {
                if shared_stretch(s1, s2, SHAFT_PERP) > SHAFT_MAX_OVERLAP {
                    if early_exit { return 1; }
                    cost += 150;
                    break 'stretch;
                }
            }
        }
        if shafts_too_close(segs, &other.pieces, &shared_dots[..shared_n])
            || shafts_too_close(&other.pieces, segs, &shared_dots[..shared_n])
        {
            if early_exit { return 1; }
            cost += 20;
        }

        // 8c. Property (f): no bend or non-shared endpoint on another arrow's shaft, and crossings >= 25.2°.
        if route.bends.iter().any(|&v| other.pieces.iter().any(|&s| off(v, s) < BEND_CLEAR))
            || other.bends.iter().any(|&v| segs.iter().any(|&s| off(v, s) < BEND_CLEAR))
        {
            if early_exit { return 1; }
            cost += 50;
        }
        let end_hits = |e: P, target_segs: &[(P, P)], target_ends: [P; 2]| -> bool {
            let sd = obs.dots.iter().find(|&&d| dist(d, e) <= AT_DOT && (dist(d, target_ends[0]) <= AT_DOT || dist(d, target_ends[1]) <= AT_DOT)).copied();
            target_segs.iter().any(|&s| {
                if let Some(d) = sd {
                    if dist(s.0, d) <= AT_DOT {
                        let away = (e.0 - s.0.0) * (s.1.0 - s.0.0) + (e.1 - s.0.1) * (s.1.1 - s.0.1) <= 0.0;
                        let clear_ang = unit(d, e).zip(unit(s.0, s.1)).is_some_and(|(u1, u2)| u1.0 * u2.0 + u1.1 * u2.1 <= STEEP_COS);
                        if away && clear_ang { return false; }
                    }
                }
                off(e, s) < BEND_CLEAR
            })
        };
        if end_hits(tail_pt, &other.pieces, [other.tail_pt, other.tip]) || end_hits(tip_pt, &other.pieces, [other.tail_pt, other.tip])
            || end_hits(other.tail_pt, segs, [tail_pt, tip_pt]) || end_hits(other.tip, segs, [tail_pt, tip_pt])
        {
            if early_exit { return 1; }
            cost += 50;
        }
        'cross: for &s1 in &route.straight {
            let Some(u1) = unit(s1.0, s1.1) else { continue };
            for &s2 in &other.straight {
                let Some(u2) = unit(s2.0, s2.1) else { continue };
                if let Some(ix) = seg_cross_pt(s1, s2) {
                    if !obs.dots.iter().any(|&d| dist(d, ix) <= AT_DOT + 1.0) && (u1.0 * u2.0 + u1.1 * u2.1).abs() > STEEP_COS {
                        if early_exit { return 1; }
                        cost += 50;
                        break 'cross;
                    }
                }
            }
        }

        // 8d. Same-dot departure separation.
        if first_seg.is_some_and(|seg| !departure_clear(spec.tail_dot, seg, other)) {
            if early_exit { return 1; }
            cost += 30;
        }

        // 8e. `arrows-read-as-one`.
        let read_one = |l: Option<(P, P)>, tip: P, f: Option<(P, P)>| -> bool {
            let (Some(l), Some(f)) = (l, f) else { return false };
            if dist(tip, f.0) >= 13.0 || (l.0.1 - l.1.1).abs() >= 1.0 || (f.0.1 - f.1.1).abs() >= 1.0 || (l.0.1 - f.0.1).abs() >= 1.0 { return false; }
            if (l.1.0 - l.0.0) * (f.1.0 - f.0.0) <= 0.0 { return false; }
            let mid = ((tip.0 + f.0.0) * 0.5, (tip.1 + f.0.1) * 0.5);
            !obs.dots.iter().any(|&d| dist(d, mid) < AT_DOT) && !obs.signs.iter().any(|s| s.area.off_seg((tip, f.0)) < 1.0)
        };
        if read_one(last_seg, tip_pt, other.pieces.first().copied()) || read_one(other.pieces.last().copied(), other.tip, first_seg) {
            if early_exit { return 1; }
            cost += 25;
        }
    }

    // 9. Nearby exit ticks keep at least one clear direction.
    if !obs.tick_dots.is_empty() {
        let mut cand: Option<PlacedArrow> = None;
        for &td in &obs.tick_dots {
            if td.at.0 < bl - 24.0 || td.at.0 > br + 24.0 || td.at.1 < bt - 24.0 || td.at.1 > bb + 24.0 { continue; }
            let ca = cand.get_or_insert_with(|| route.as_placed(spec.tail_dot, spec.head_dot));
            let other_lines: Vec<(P, P)> = obs.lines.iter().copied()
                .filter(|&(p, q)| dist(p, td.at) > 0.6 && dist(q, td.at) > 0.6
                    && p.0.max(q.0) >= td.at.0 - 24.0 && p.0.min(q.0) <= td.at.0 + 24.0
                    && p.1.max(q.1) >= td.at.1 - 24.0 && p.1.min(q.1) <= td.at.1 + 24.0)
                .collect();
            if !directions().any(|dir| tick_dir_clear(td, dir, &obs.arrows, Some(ca), &obs.signs, &obs.brackets, &other_lines)) {
                if early_exit { return 1; }
                cost += 25;
            }
        }
    }
    cost
}

// ── Coordinated multi-arrival planner & candidate generation ────────────────

#[derive(Clone, Copy, Debug)]
enum ArrivalSlot {
    /// No special coordination needed (single arrival on this side).
    Auto,
    /// Horizontal arrival from the natural incoming side (0°).
    Level,
    /// Angled arrival from above on the natural side (-52.5°, leg = WIDE_LEG).
    Upper,
    /// Angled arrival from below on the natural side (+52.5°, leg = WIDE_LEG).
    Lower,
    /// Coordinated opposite-side concentric wrap when natural side has >= 3 arrivals.
    WrapLower(f64),
    WrapLevel(f64),
    WrapUpper(f64),
}

/// Plans coordinated arrival slots for dots receiving multiple arrows from the same side:
/// sorts by lane/span so the outermost lane takes the outermost arrival angle and arrows nest
/// without crossing each other's shafts or heads; once 3 natural-side slots are filled,
/// assigns concentric opposite-side wrap offsets (`ox = 24, 36, 48, ...`).
fn plan_arrivals(between: &[Between]) -> BTreeMap<Key, ArrivalSlot> {
    let mut by_head: BTreeMap<(i64, i64, i8), Vec<&Between>> = BTreeMap::new();
    for a in between {
        if dist(a.tail, a.head) < 1.0 || (a.head.0 - a.tail.0).abs() < 1.0 { continue; }
        let side = if a.head.0 > a.tail.0 { 1i8 } else { -1i8 };
        by_head.entry((a.head.0.round() as i64, a.head.1.round() as i64, side)).or_default().push(a);
    }
    let mut out = BTreeMap::new();
    for (_, mut grp) in by_head {
        if grp.len() < 2 { continue; }
        let mut above: Vec<&Between> = Vec::new();
        let mut same: Vec<&Between> = Vec::new();
        let mut below: Vec<&Between> = Vec::new();
        for a in grp.drain(..) {
            if a.tail.1 < a.head.1 - 0.5 { above.push(a); }
            else if a.tail.1 > a.head.1 + 0.5 { below.push(a); }
            else { same.push(a); }
        }
        // Shortest span first on the same row so inner arrows stay inside outer arches.
        // Above/below: furthest row first (outermost lane gets outermost angle), then closest column
        // on ties so the inner column stays on the outer edge while the outer column runs underneath.
        same.sort_by(|a, b| (a.head.0 - a.tail.0).abs().total_cmp(&(b.head.0 - b.tail.0).abs()).then(a.key.cmp(&b.key)));
        above.sort_by(|a, b| (b.head.1 - b.tail.1).total_cmp(&(a.head.1 - a.tail.1)).then((a.head.0 - a.tail.0).abs().total_cmp(&(b.head.0 - b.tail.0).abs())).then(a.key.cmp(&b.key)));
        below.sort_by(|a, b| (b.tail.1 - b.head.1).total_cmp(&(a.tail.1 - a.head.1)).then((a.head.0 - a.tail.0).abs().total_cmp(&(b.head.0 - b.tail.0).abs())).then(a.key.cmp(&b.key)));

        let (mut has_up, mut has_mid, mut has_dn) = (false, false, false);
        let mut overflow: Vec<&Between> = Vec::new();
        for a in &above {
            if !has_up { out.insert(a.key, ArrivalSlot::Upper); has_up = true; }
            else if !has_mid { out.insert(a.key, ArrivalSlot::Level); has_mid = true; }
            else { overflow.push(a); }
        }
        for a in &below {
            if !has_dn { out.insert(a.key, ArrivalSlot::Lower); has_dn = true; }
            else if !has_mid { out.insert(a.key, ArrivalSlot::Level); has_mid = true; }
            else { overflow.push(a); }
        }
        for a in &same {
            if !has_mid { out.insert(a.key, ArrivalSlot::Level); has_mid = true; }
            else if !has_up { out.insert(a.key, ArrivalSlot::Upper); has_up = true; }
            else if !has_dn { out.insert(a.key, ArrivalSlot::Lower); has_dn = true; }
            else { overflow.push(a); }
        }
        // Concentric opposite-side wrap slots: innermost wrap enters Lower, next Level, outermost Upper.
        for (idx, a) in overflow.into_iter().enumerate() {
            let ox = 24.0 + idx as f64 * 12.0;
            let slot = match idx % 3 {
                0 => ArrivalSlot::WrapLower(ox),
                1 => ArrivalSlot::WrapLevel(ox),
                _ => ArrivalSlot::WrapUpper(ox),
            };
            out.insert(a.key, slot);
        }
    }
    out
}

struct Cand { corners: Vec<P>, extra: usize, blank_row: Option<i64>, bonus: f64, backtrack: bool }

#[derive(Clone, Copy)]
enum Departure { Arch(usize), Wrap(usize), Radial(usize) }

/// Coordinates >= 4 same-row, same-side departures from one dot so each gets a distinct ray
/// without greedy collisions or Cartesian search (Properties l and m).
fn plan_departures(between: &[Between]) -> BTreeMap<Key, Departure> {
    let mut groups: BTreeMap<(i64, i64, bool), Vec<(f64, Key)>> = BTreeMap::new();
    for a in between {
        let dx = a.head.0 - a.tail.0;
        if !a.tail_is_dot || (a.tail.1 - a.head.1).abs() > 0.5 || dx.abs() < 1.0 { continue; }
        let key = (a.tail.0.round() as i64, a.tail.1.round() as i64, dx > 0.0);
        groups.entry(key).or_default().push((dx.abs(), a.key));
    }
    let mut slots = BTreeMap::new();
    for group in groups.values_mut().filter(|g| g.len() >= 4) {
        group.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (i, &(_, key)) in group.iter().enumerate() {
            let slot = if group.len() >= 8 { Departure::Radial(i) }
                else if i < 4 { Departure::Arch(i) } else { Departure::Wrap(i - 4) };
            slots.insert(key, slot);
        }
    }
    slots
}

fn departure(a: &Between, slot: Departure, obs: &Obstacles, allow_blanks: bool, x_range: (f64, f64)) -> Option<Cand> {
    let (t, h) = (a.tail, a.head);
    let y = t.1;
    let s = (h.0 - t.0).signum();
    let (corners, low) = match slot {
        Departure::Arch(i) => {
            let (dx, dy) = if i.is_multiple_of(2) { (LEG * 2.0, TRACK) } else { (LEG, ROW) };
            let lane = if i < 2 { y - dy } else { y + dy };
            (vec![t, (t.0 + s * dx, lane), (h.0 - s * LEG, lane), h], lane)
        }
        Departure::Wrap(i) => {
            let k = i as f64;
            let outer = t.0 - s * (LEG + k * TRACK);
            let bottom = y + (3.0 + k) * TRACK;
            let near = h.0 - s * (a.head_gap + MIN_END_PIECE + 1.0);
            let level = y + (1.0 - k) * TRACK;
            (vec![t, (t.0 - s * LEG, level), (outer, level), (outer, bottom), (near, bottom), (near, y), h], bottom)
        }
        Departure::Radial(i) => {
            const SPOKES: [((f64, f64), f64, (f64, f64)); 8] = [
                ((48.0, -6.0), -6.0, (39.0, -6.0)),
                ((20.0, -28.0), -28.0, (21.0, -28.0)),
                ((17.0, 24.0), 24.0, (20.0, 24.0)),
                ((-13.0, 27.0), 43.0, (-18.0, 27.0)),
                ((-13.0, -27.0), -42.0, (30.0, -12.0)),
                ((-46.0, -29.0), -75.0, (12.0, -29.0)),
                ((-40.0, 25.0), 60.0, (30.0, 12.0)),
                ((-56.0, 0.0), 76.0, (12.0, 29.0)),
            ];
            let ((dx, dy), base_lane, (hx, hy)) = SPOKES[i % 8];
            let extra_tier = (i / 8) as f64;
            let lane = base_lane + extra_tier * 16.0 * if base_lane >= 0.0 { 1.0 } else { -1.0 };
            let left = t.0 + s * (dx + extra_tier * 12.0 * dx.signum());
            let right = h.0 - s * hx;
            (vec![t, (left, y + dy), (left, y + lane), (right, y + lane), (right, y + hy), h], y + lane)
        }
    };
    if corners.iter().any(|c| c.0 < x_range.0 || c.0 > x_range.1) { return None; }
    let limit = obs.live_rows.iter().copied().find(|&ry| ry > y + TRACK).map_or(f64::MAX, |ry| ry - 8.5);
    let extra = ((low - limit) / ROW).ceil().max(0.0) as usize;
    if extra > 0 && !allow_blanks { return None; }
    Some(Cand { corners, extra, blank_row: (extra > 0).then_some(y.round() as i64), bonus: 0.0, backtrack: !matches!(slot, Departure::Arch(_) | Departure::Radial(0..=2)) })
}

fn line_crosses(route: &Route, obs: &Obstacles) -> usize {
    let [a, b, c] = route.head;
    let (mut bl, mut br, mut bt, mut bb) = (a.0.min(b.0).min(c.0), a.0.max(b.0).max(c.0), a.1.min(b.1).min(c.1), a.1.max(b.1).max(c.1));
    for &(p, q) in &route.pieces { bl = bl.min(p.0).min(q.0); br = br.max(p.0).max(q.0); bt = bt.min(p.1).min(q.1); bb = bb.max(p.1).max(q.1); }
    let head_edges = [(a, b), (b, c), (c, a)];
    obs.lines.iter().filter(|&&l| {
        l.0.1.max(l.1.1) >= bt && l.0.1.min(l.1.1) <= bb && l.0.0.max(l.1.0) >= bl && l.0.0.min(l.1.0) <= br
            && (route.straight.iter().any(|&s| cross(s, l))
                || route.hops.iter().any(|&(hc, up)| {
                    let hy = hc.1 + if up { -HOP_R * 0.5 } else { HOP_R * 0.5 };
                    cross(((hc.0 - HOP_R, hy), (hc.0 + HOP_R, hy)), l)
                })
                || head_edges.iter().any(|&e| cross(e, l)))
    }).count()
}

/// Allowed X range for an arrow: between its two endpoints plus one column gap on each side (Property j),
/// scoped to the headers of the arrow's own function when multiple functions share the page.
fn allowed_x_range(t: P, h: P, obs: &Obstacles) -> (f64, f64) {
    let lo = t.0.min(h.0);
    let hi = t.0.max(h.0);
    let top_y = t.1.min(h.1);
    let mut fn_cols: Vec<f64> = Vec::new();
    if let Some(hdr_y) = obs.headers.iter().map(|r| (r.top + r.bottom) * 0.5).filter(|&y| y <= top_y + 1.0).max_by(f64::total_cmp) {
        // Include headers on the same function's header band (allowing raised headers up to 1 row higher).
        for r in &obs.headers {
            let cy = (r.top + r.bottom) * 0.5;
            if (hdr_y - cy).abs() <= ROW + 4.0 {
                fn_cols.push((r.left + r.right) * 0.5);
            }
        }
        fn_cols.sort_by(f64::total_cmp);
        fn_cols.dedup_by(|a, b| (*a - *b).abs() < 2.0);
    }
    let cols: &[f64] = if fn_cols.is_empty() { &obs.col_xs } else { &fn_cols };
    let left = cols.iter().copied().rev().find(|&c| c < lo - 15.0).map_or(lo - 80.0, |c| c + 2.0);
    let right = cols.iter().copied().find(|&c| c > hi + 15.0).map_or(hi + 80.0, |c| c - 2.0);
    (left.max(8.0), right)
}

fn score_route(route: &Route, obs: &Obstacles, end_dots: &[P], extra: usize, bonus: f64, x_range: (f64, f64)) -> f64 {
    let (mut bl, mut br, mut bt, mut bb, mut len) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN, 0.0);
    for &(a, b) in &route.pieces { bl = bl.min(a.0).min(b.0); br = br.max(a.0).max(b.0); bt = bt.min(a.1).min(b.1); bb = bb.max(a.1).max(b.1); len += dist(a, b); }
    for p in route.head { bl = bl.min(p.0); br = br.max(p.0); bt = bt.min(p.1); bb = bb.max(p.1); }
    let mut crosses = 0usize;
    for o in &obs.arrows {
        if o.bbox.bottom < bt || o.bbox.top > bb || o.bbox.right < bl || o.bbox.left > br { continue; }
        for &s in &route.straight { for &t in &o.straight { if cross(s, t) { crosses += 1; } } }
    }
    let lcross = line_crosses(route, obs);
    // Quiet-dot hops cost 4.0 (preferred over ±15 arches); hops over another arrow's endpoint cost 9.5
    // (preserves clean 2-arrow ±15 pairs like m_07/m_09, while still far cheaper than an extra blank row's 22.0).
    let hop_cost: f64 = route.hops.iter().map(|&(hc, _)| {
        if end_dots.iter().any(|&d| dist(d, hc) < 1.0) { 9.5 } else { 4.0 }
    }).sum();
    let tour = if bl < x_range.0 || br > x_range.1 { TOUR_PENALTY } else { 0.0 };
    extra as f64 * 22.0 + tour + bonus + crosses as f64 * 45.0 + lcross as f64 * 8.0 + route.bends.len() as f64 * 3.0 + hop_cost + len * 0.025
}

fn generate_candidates(a: &Between, obs: &Obstacles, allow_blanks: bool, slot: ArrivalSlot, crowded_row: bool, x_range: (f64, f64)) -> Vec<Cand> {
    let (t, h) = (a.tail, a.head);
    let mut out = Vec::new();
    let mut push = |corners: Vec<P>, extra: usize, blank_row: Option<i64>, bonus: f64, backtrack: bool| {
        out.push(Cand { corners, extra, blank_row, bonus, backtrack });
    };

    // 1. Self-loop (`t == h`): prefer directions staying within [x_range.0, x_range.1] (Property j).
    if dist(t, h) < 1.0 {
        for (idx, &dx) in [26.0, -26.0, 20.0, -20.0, 36.0, -36.0, 48.0, -48.0, 62.0, -62.0].iter().enumerate() {
            let x_ok = t.0 + dx >= x_range.0 && t.0 + dx <= x_range.1;
            let pen = if x_ok { 0.0 } else { TOUR_PENALTY };
            for &dy in &[13.0, 10.0, 16.0] {
                push(vec![t, (t.0 + dx, t.1 + dy), (t.0 + dx, t.1 - dy), h], 0, None, pen + idx as f64 * 1.5 + (dy - 13.0).abs(), false);
            }
        }
        return out;
    }

    let s = if (h.0 - t.0).abs() < 1.0 { 1.0 } else { (h.0 - t.0).signum() };
    let w = (h.0 - t.0).abs();
    let min_hyp = a.head_gap + MIN_END_PIECE + 0.15; // guarantees >= 6.05 px straight shaft behind head!
    let head_leg_for = |ad: f64, pref: f64| -> f64 {
        let min_l = if ad < min_hyp { (min_hyp * min_hyp - ad * ad).sqrt() } else { 0.0 };
        pref.max(min_l)
    };
    let arr_dy_52 = if a.head_gap > 18.5 { 21.5 } else { WIDE_TRACK };
    let arr_dx_52 = head_leg_for(arr_dy_52, WIDE_LEG);
    let arr_dy_45 = if a.head_gap > 18.5 { 19.5 } else { CALM_TRACK };
    let arr_dx_45 = head_leg_for(arr_dy_45, CALM_LEG);

    // 2. Same-row arrow (`t.1 == h.1`): monotonic Tier 1 first (classic straight -> arches -> stepped -> blank rows),
    //    then coordinated/fallback Tier 2 opposite-side wraps ONLY if every monotonic route is blocked.
    if (t.1 - h.1).abs() < 0.5 {
        let y = t.1;
        let rk = y.round() as i64;
        push(vec![t, h], 0, None, if matches!(slot, ArrivalSlot::Level | ArrivalSlot::Auto) { -2.0 } else { 0.0 }, false);

        let add_mono = |out: &mut Vec<Cand>, d: f64, extra: usize, base: f64, prefer_wide: bool| {
            let br = (extra > 0).then_some(rk);
            let ad = d.abs();
            // Guarantee >= 6 px straight shaft behind head for every arch candidate (Property i)!
            let safe_h = head_leg_for(ad, (ad * 0.55).max(LEG));
            let wide_h = head_leg_for(ad, (ad * 0.77).max(WIDE_LEG));
            let safe_t = (ad * 0.55).max(LEG);
            let wide_t = (ad * 0.77).max(TAIL_WIDE_LEG);
            let reach = |lt: f64, lh: f64| {
                if w < lt + lh + 4.0 { vec![t, ((t.0 + h.0) * 0.5, y + d), h] }
                else { vec![t, (t.0 + s * lt, y + d), (h.0 - s * lh, y + d), h] }
            };
            let pref = match slot {
                ArrivalSlot::Upper if d < 0.0 && ad <= 22.0 => -3.5,
                ArrivalSlot::Lower if d > 0.0 && ad <= 22.0 => -1.0,
                _ => 0.0,
            };
            let (b_safe, b_wide) = if prefer_wide { (0.4, 0.0) } else { (0.0, 0.4) };
            out.push(Cand { corners: reach(safe_t, safe_h), extra, blank_row: br, bonus: base + b_safe + pref, backtrack: false });
            out.push(Cand { corners: reach(wide_t, safe_h), extra, blank_row: br, bonus: base + 0.25 + pref, backtrack: false });
            out.push(Cand { corners: reach(wide_t, wide_h), extra, blank_row: br, bonus: base + b_wide + pref, backtrack: false });
            out.push(Cand { corners: reach(safe_t, wide_h), extra, blank_row: br, bonus: base + 0.8 + pref, backtrack: false });
            // Clean chamfered drop into deep track (arrives at ~52° with >= 6.6 px straight shaft behind head!).
            if ad > 22.0 {
                let dx_t = 18.0_f64.min(w * 0.35);
                let dx_h = arr_dx_52.min(w * 0.35);
                if w > dx_t + dx_h + 12.0 {
                    out.push(Cand { corners: vec![t, (t.0 + s * dx_t, y + d.signum() * 14.0), (t.0 + s * dx_t, y + d), (h.0 - s * dx_h, y + d), (h.0 - s * dx_h, y + d.signum() * arr_dy_52), h], extra, blank_row: br, bonus: base + 1.8, backtrack: false });
                }
            }
            // Stepped U-routes (90° horizontal entry into dot with >= 6.5 px straight shaft!).
            for &dx in &[26.0, 34.0] {
                if w > dx + wide_t + 6.0 {
                    out.push(Cand { corners: vec![t, (t.0 + s * wide_t, y + d), (h.0 - s * dx, y + d), (h.0 - s * dx, y), h], extra, blank_row: br, bonus: base + 3.5, backtrack: false });
                }
                if w > dx + wide_h + 6.0 {
                    out.push(Cand { corners: vec![t, (t.0 + s * dx, y), (t.0 + s * dx, y + d), (h.0 - s * wide_h, y + d), h], extra, blank_row: br, bonus: base + 3.5, backtrack: false });
                }
                if w > 2.0 * dx + 6.0 {
                    out.push(Cand { corners: vec![t, (t.0 + s * dx, y), (t.0 + s * dx, y + d), (h.0 - s * dx, y + d), (h.0 - s * dx, y), h], extra, blank_row: br, bonus: base + 4.5, backtrack: false });
                }
            }
            if w > 66.0 {
                out.push(Cand { corners: vec![t, (t.0 + s * 34.0, y), (t.0 + s * 34.0, y + d), (h.0 - s * 26.0, y + d), (h.0 - s * 26.0, y), h], extra, blank_row: br, bonus: base + 4.8, backtrack: false });
                out.push(Cand { corners: vec![t, (t.0 + s * 26.0, y), (t.0 + s * 26.0, y + d), (h.0 - s * 34.0, y + d), (h.0 - s * 34.0, y), h], extra, blank_row: br, bonus: base + 4.8, backtrack: false });
            }
        };

        // Skip any horizontal track `y + d` already occupied within 9.8 px across our interior X span.
        let (x_in_lo, x_in_hi) = (t.0.min(h.0) + 22.0, t.0.max(h.0) - 22.0);
        let track_taken = |yt: f64| -> bool {
            x_in_hi > x_in_lo + 8.0 && obs.arrows.iter().any(|o| {
                o.bbox.bottom >= yt - 9.8 && o.bbox.top <= yt + 9.8 && o.bbox.right >= x_in_lo && o.bbox.left <= x_in_hi
                    && o.straight.iter().any(|&(p, q)| (p.1 - q.1).abs() < 0.2 && (p.1 - yt).abs() < 9.8
                        && p.0.max(q.0).min(x_in_hi) - p.0.min(q.0).max(x_in_lo) > 7.5)
            })
        };

        // On >= 3-way overlapping rows, ±19.5/±21 px (52.4° arrival, >= 6.6 px behind head) keeps
        // arrowheads steep enough for middle-row hops (e.g. book/m_06_tuple_index) without blank rows.
        let tracks: &[(f64, f64, bool)] = if crowded_row {
            &[(WIDE_TRACK, 0.0, true), (-WIDE_TRACK, 0.8, true), (-21.0, 1.2, true), (21.0, 1.6, true), (CALM_TRACK, 2.0, true), (-CALM_TRACK, 2.2, true), (TRACK, 2.6, false), (-TRACK, 3.2, false), (12.0, 6.0, false), (-12.0, 6.5, false)]
        } else {
            &[(TRACK, 0.0, false), (-TRACK, 1.0, false), (CALM_TRACK, 1.8, true), (-CALM_TRACK, 2.2, true), (WIDE_TRACK, 2.8, true), (-WIDE_TRACK, 3.2, true), (21.0, 3.8, true), (-21.0, 4.2, true), (12.0, 5.5, false), (-12.0, 6.0, false)]
        };
        for &(d, b, pw) in tracks {
            if !track_taken(y + d) { add_mono(&mut out, d, 0, b, pw); }
        }
        let free_d = obs.live_rows.iter().copied().find(|&ry| ry > y + 15.0).map_or(8.0 * ROW, |ry| (ry - 8.5 - y).max(21.5));
        let max_d = if allow_blanks { 6.0 * ROW } else { free_d.min(6.0 * ROW) };
        let mut ds: Vec<f64> = Vec::new();
        let mut d = 26.0;
        while d <= max_d + 0.5 { ds.push(d); d += 12.0; }
        for (i, &d) in ds.iter().enumerate() {
            let extra = ((d - free_d) / ROW).ceil().max(0.0) as usize;
            if (extra == 0 && !track_taken(y + d)) || (extra > 0 && allow_blanks) {
                add_mono(&mut out, d, extra, (i + 2) as f64 * 1.5, crowded_row);
            }
        }

        // Tier 2 (backtrack = true): coordinated concentric opposite-side wraps, staying inside x_range (Property j)!
        let mut add_wrap = |d: f64, extra: usize, ox: f64, kind: u8, bonus: f64| {
            let br = (extra > 0).then_some(rk);
            let sl = (d.abs() * 0.77).max(TAIL_WIDE_LEG).min(w * 0.45);
            let sl_h = head_leg_for(d.abs(), (d.abs() * 0.77).max(WIDE_LEG)).min(w * 0.45);
            let hx = h.0 + s * ox;
            if hx >= 10.0 {
                let tour_p = if hx < x_range.0 || hx > x_range.1 { TOUR_PENALTY } else { 0.0 };
                let pts = match kind {
                    0 => vec![t, (t.0 + s * sl, y + d), (hx, y + d), (hx, y + d.signum() * arr_dy_52), (h.0 + s * arr_dx_52, y + d.signum() * arr_dy_52), h],
                    1 => vec![t, (t.0 + s * sl, y + d), (hx, y + d), (hx, y), h],
                    _ => vec![t, (t.0 + s * sl, y + d), (hx, y + d), (hx, y - arr_dy_52), (h.0 + s * arr_dx_52, y - arr_dy_52), h],
                };
                out.push(Cand { corners: pts, extra, blank_row: br, bonus: bonus + tour_p, backtrack: true });
            }
            let tx = t.0 - s * ox;
            if tx >= 10.0 {
                let tour_p = if tx < x_range.0 || tx > x_range.1 { TOUR_PENALTY } else { 0.0 };
                let pts_t = match kind {
                    0 => vec![t, (t.0 - s * arr_dx_52, y + d.signum() * arr_dy_52), (tx, y + d.signum() * arr_dy_52), (tx, y + d), (h.0 - s * sl_h, y + d), h],
                    1 => vec![t, (tx, y), (tx, y + d), (h.0 - s * sl_h, y + d), h],
                    _ => vec![t, (t.0 - s * arr_dx_52, y - arr_dy_52), (tx, y - arr_dy_52), (tx, y + d), (h.0 - s * sl_h, y + d), h],
                };
                out.push(Cand { corners: pts_t, extra, blank_row: br, bonus: bonus + 1.0 + tour_p, backtrack: true });
            }
        };
        let pref_ox_kind = match slot {
            ArrivalSlot::WrapLower(ox) => Some((ox, 0u8)),
            ArrivalSlot::WrapLevel(ox) => Some((ox, 1u8)),
            ArrivalSlot::WrapUpper(ox) => Some((ox, 2u8)),
            _ => None,
        };
        let mut wrap_oxs = vec![24.0, 30.0, 36.0, 48.0];
        let max_ox_h = if s > 0.0 { x_range.1 - h.0 } else { h.0 - x_range.0 };
        let max_ox_t = if s > 0.0 { t.0 - x_range.0 } else { x_range.1 - t.0 };
        for cap in [max_ox_h, max_ox_t] {
            if (18.0..=56.0).contains(&cap) { wrap_oxs.push(cap.floor()); }
        }
        wrap_oxs.sort_by(f64::total_cmp);
        wrap_oxs.dedup_by(|a, b| (*a - *b).abs() < 2.0);
        let wrap_ds: Vec<(f64, usize)> = [(19.5, 0), (15.0, 0)].into_iter().chain(ds.iter().map(|&d| (d, ((d - free_d) / ROW).ceil().max(0.0) as usize)))
            .filter(|&(d, ex)| (ex == 0 && !track_taken(y + d)) || (ex > 0 && allow_blanks))
            .take(8)
            .collect();
        for (i, &(d, extra)) in wrap_ds.iter().enumerate() {
            let b = 200.0 + i as f64 * 1.5;
            if let Some((ox, k)) = pref_ox_kind {
                add_wrap(d, extra, ox, k, b - 10.0);
            }
            for &ox in &wrap_oxs {
                for k in [0u8, 1, 2] {
                    add_wrap(d, extra, ox, k, b + ox * 0.1 + k as f64 * 0.5);
                }
            }
        }
        return out;
    }

    // 3. Same-column multi-row (`|dx| < 1`): stepping out and back in X is unavoidable since tail.x == head.x.
    let down = (h.1 - t.1).signum();
    if w < 1.0 {
        for (i, &side) in [25.0, -25.0, 40.0, -40.0, 55.0, -55.0, 72.0, -72.0].iter().enumerate() {
            let x_ok = t.0 + side >= x_range.0 && t.0 + side <= x_range.1;
            let b = (if x_ok { 0.0 } else { TOUR_PENALTY }) + i as f64 * 2.5 + if side < 0.0 { 1.0 } else { 0.0 };
            push(vec![t, (t.0 + side, t.1 + down * 10.0), (t.0 + side, h.1 - down * 10.0), h], 0, None, b, false);
            push(vec![t, (t.0 + side, t.1), (t.0 + side, h.1), h], 0, None, b + 1.5, false);
        }
        return out;
    }

    // 4. Multi-row, different columns: STRICTLY MONOTONIC Tier 1 first (NO Y-reversal, NO X-reversal!).
    let leg = LEG.min(w * 0.5);
    let t_wleg = TAIL_WIDE_LEG.min(w * 0.5);
    let far = ((h.1 - t.1).abs() / ROW).min(4.0);
    let want_level = matches!(slot, ArrivalSlot::Level);
    let want_angled = (down > 0.0 && matches!(slot, ArrivalSlot::Upper)) || (down < 0.0 && matches!(slot, ArrivalSlot::Lower));
    let lvl_pref = if want_level { -8.0 } else { 0.0 };
    let ang_pref = if want_angled { -8.0 } else { 0.0 };
    // Classic monotonic shapes first (exact old fees for non-backtracking shapes!).
    push(vec![t, (t.0 + s * leg, h.1), h], 0, None, 2.0 * far + lvl_pref, false);
    push(vec![t, (t.0 + s * t_wleg, h.1), h], 0, None, 2.0 * far + 0.4 + lvl_pref, false);
    push(vec![t, (h.0 - s * leg, t.1), h], 0, None, 2.0 * far + 1.0 + ang_pref, false);
    if (h.1 - t.1).abs() >= 20.0 {
        let steep_x = h.0 - s * ((h.1 - t.1).abs() * 0.77).min(w - 2.0);
        if (steep_x - t.0) * s >= 2.0 {
            push(vec![t, (steep_x, t.1), h], 0, None, 2.0 * far + 0.8 + ang_pref, false);
        }
    }
    push(vec![t, h], 0, None, if far > 1.0 { 4.0 } else { 7.0 }, false);
    // Monotonic mid-row bands (strictly between t.1 and h.1 — NO overshooting h.1 or t.1!).
    let (y_lo, y_hi) = (t.1.min(h.1), t.1.max(h.1));
    for &(yt, b) in &[(t.1 + down * TRACK, 2.0 * far), (h.1 - down * TRACK, 2.0 * far), (h.1 - down * arr_dy_45, 2.0 * far + 0.4), (h.1 - down * arr_dy_52, 2.0 * far + 0.8)] {
        if yt >= y_lo + 1.0 && yt <= y_hi - 1.0 {
            let lh = head_leg_for((h.1 - yt).abs(), LEG).min(w * 0.48);
            let lh_w = head_leg_for((h.1 - yt).abs(), ((h.1 - yt).abs() * 0.77).max(WIDE_LEG)).min(w * 0.48);
            let lt_steep = ((yt - t.1).abs() * 0.77).max(7.5).min(w * 0.45);
            push(vec![t, (t.0 + s * leg, yt), (h.0 - s * lh, yt), h], 0, None, b + ang_pref * 0.5, false);
            push(vec![t, (t.0 + s * t_wleg, yt), (h.0 - s * lh_w, yt), h], 0, None, b + 0.5 + ang_pref * 0.5, false);
            push(vec![t, (t.0 + s * lt_steep, yt), (h.0 - s * lh_w, yt), h], 0, None, b + 0.6 + ang_pref * 0.5, false);
        }
    }
    // Monotonic angled arrival into h with >= 6.6 px straight shaft behind head (calm 45° first, then 52.4°).
    for &(dy_a, dx_a, extra_b) in &[(arr_dy_45, arr_dx_45, 1.0), (arr_dy_52, arr_dx_52, 1.4)] {
        if (h.1 - t.1).abs() >= dy_a + 1.0 && w >= dx_a + 2.0 {
            let ax = h.0 - s * dx_a;
            if (ax - t.0) * s >= 2.0 {
                push(vec![t, (ax, t.1), (ax, h.1 - down * dy_a), h], 0, None, 2.0 * far + extra_b + ang_pref, false);
            }
            let vx = t.0 + s * 14.0_f64.min(w * 0.4);
            if (ax - vx) * s >= 4.0 {
                push(vec![t, (vx, t.1), (vx, h.1 - down * dy_a), (ax, h.1 - down * dy_a), h], 0, None, 2.0 * far + extra_b + 1.0 + ang_pref, false);
            }
        }
    }

    // Strictly monotonic vertical corridors inside [min(t.0, h.0) + 10, max(t.0, h.0) - 10].
    let (x_lo, x_hi) = (t.0.min(h.0), t.0.max(h.0));
    let mut xs: Vec<f64> = [14.0, 22.0, 32.0, 44.0].into_iter().map(|d| t.0 + s * d)
        .chain([14.0, 22.0, 32.0, 44.0].into_iter().map(|d| h.0 - s * d))
        .chain(obs.col_xs.windows(2).map(|c| (c[0] + c[1]) * 0.5))
        .filter(|&x| x >= x_lo + 10.0 && x <= x_hi - 10.0)
        .collect();
    xs.sort_by(|a, b| a.total_cmp(b));
    xs.dedup_by(|a, b| (*a - *b).abs() < 7.0);

    let mut ys = Vec::new();
    let mut ym = y_lo + 12.0;
    while ym < y_hi - 5.0 { ys.push(ym); ym += 12.0; }

    for &xv in &xs {
        let dt = (xv - t.0).abs();
        let dh = (xv - h.0).abs();
        // Z-step: horizontal from t -> vertical at xv -> horizontal into h.
        push(vec![t, (xv, t.1), (xv, h.1), h], 0, None, 2.0 * far + 2.0 + lvl_pref, false);
        // Monotonic slanted entry into h (guaranteed >= 6 px straight shaft behind head!).
        for &(dy_h, dx_h) in &[(arr_dy_45, arr_dx_45), (arr_dy_52, arr_dx_52), (TRACK, head_leg_for(TRACK, LEG))] {
            let ay = h.1 - down * dy_h;
            if dh >= dx_h + 0.5 && ay >= y_lo + 1.0 && ay <= y_hi - 1.0 {
                let ax = h.0 - s * dx_h;
                if (ax - xv) * s >= -0.5 {
                    push(vec![t, (xv, t.1), (xv, ay), (ax, ay), h], 0, None, 2.0 * far + 3.0 + ang_pref, false);
                }
            }
        }
        // Monotonic slanted departure from t (handles busy tail rows, e.g. closure captures!).
        for &dy_t in &[TRACK, arr_dy_45, arr_dy_52] {
            let ty_s = t.1 + down * dy_t;
            if dt >= 12.0 && ty_s >= y_lo + 1.0 && ty_s <= y_hi - 1.0 {
                let tx_s = t.0 + s * (dy_t * 0.77).min(dt - 1.0);
                push(vec![t, (tx_s, ty_s), (xv, ty_s), (xv, h.1), h], 0, None, 2.0 * far + 3.5 + lvl_pref, false);
                for &(dy_h, dx_h) in &[(arr_dy_45, arr_dx_45), (arr_dy_52, arr_dx_52)] {
                    let ay = h.1 - down * dy_h;
                    if dh >= dx_h + 0.5 && (ay - ty_s) * down >= -0.5 {
                        let ax = h.0 - s * dx_h;
                        if (ax - xv) * s >= -0.5 {
                            push(vec![t, (tx_s, ty_s), (xv, ty_s), (xv, ay), (ax, ay), h], 0, None, 2.0 * far + 4.2, false);
                        }
                    }
                }
            }
        }
        // Monotonic mid-band Z-steps.
        for &my in &ys {
            if (my - t.1).abs() > 8.0 && (my - h.1).abs() > 8.0 {
                let lh = head_leg_for((h.1 - my).abs(), ((h.1 - my).abs() * 0.77).max(WIDE_LEG));
                if dh >= lh + 0.5 {
                    let ax = h.0 - s * lh;
                    push(vec![t, (xv, t.1), (xv, my), (ax, my), h], 0, None, 2.0 * far + 5.0, false);
                }
            }
        }
    }
    // Additional monotonic mid-row horizontal bands (handles adjacent-row busy dots without Y-overshoot!).
    for &my in &ys {
        if (my - t.1).abs() >= 10.0 && (my - h.1).abs() >= 10.0 {
            let lt = ((my - t.1).abs() * 0.77).max(TAIL_WIDE_LEG).min(w * 0.45);
            let lh = head_leg_for((h.1 - my).abs(), ((h.1 - my).abs() * 0.77).max(WIDE_LEG)).min(w * 0.48);
            if lt + lh + 2.0 <= w {
                push(vec![t, (t.0 + s * lt, my), (h.0 - s * lh, my), h], 0, None, 2.0 * far + 2.5, false);
            }
        }
    }

    // Tier 2 (backtrack = true): ONLY tried if NO strictly monotonic route exists!
    // Clamp wrap offsets inside [x_range.0, x_range.1] (Property j) AND allow blank rows below h.1!
    let mut wrap_oxs = vec![24.0, 30.0, 36.0, 48.0];
    let max_ox_h = if s > 0.0 { x_range.1 - h.0 } else { h.0 - x_range.0 };
    let max_ox_t = if s > 0.0 { t.0 - x_range.0 } else { x_range.1 - t.0 };
    for cap in [max_ox_h, max_ox_t] {
        if (18.0..=56.0).contains(&cap) { wrap_oxs.push(cap.floor()); }
    }
    wrap_oxs.sort_by(f64::total_cmp);
    wrap_oxs.dedup_by(|a, b| (*a - *b).abs() < 2.0);
    for &ox in &wrap_oxs {
        let hx = h.0 + s * ox;
        if hx >= 10.0 {
            let tp = if hx < x_range.0 || hx > x_range.1 { TOUR_PENALTY } else { 0.0 };
            push(vec![t, (hx, t.1), (hx, h.1), h], 0, None, tp + 200.0 + ox * 0.2, true);
            push(vec![t, (t.0 + s * t_wleg, t.1 + down * TRACK), (hx, t.1 + down * TRACK), (hx, h.1), h], 0, None, tp + 201.0 + ox * 0.2, true);
            push(vec![t, (hx, t.1), (hx, h.1 - down * arr_dy_52), (h.0 + s * arr_dx_52, h.1 - down * arr_dy_52), h], 0, None, tp + 202.0 + ox * 0.2, true);
            push(vec![t, (t.0 + s * t_wleg, t.1 + down * TRACK), (hx, t.1 + down * TRACK), (hx, h.1 - down * arr_dy_52), (h.0 + s * arr_dx_52, h.1 - down * arr_dy_52), h], 0, None, tp + 203.0 + ox * 0.2, true);
        }
        let tx = t.0 - s * ox;
        if tx >= 10.0 {
            let tp = if tx < x_range.0 || tx > x_range.1 { TOUR_PENALTY } else { 0.0 };
            push(vec![t, (tx, t.1), (tx, h.1), h], 0, None, tp + 204.0 + ox * 0.2, true);
            push(vec![t, (tx, t.1), (tx, h.1 - down * arr_dy_52), (h.0 - s * arr_dx_52, h.1 - down * arr_dy_52), h], 0, None, tp + 205.0 + ox * 0.2, true);
            push(vec![t, (tx, t.1), (tx, h.1 + down * arr_dy_52), (h.0 - s * arr_dx_52, h.1 + down * arr_dy_52), h], 0, None, tp + 206.0 + ox * 0.2, true);
        }
    }
    // Slight Y-overshoot and in-range under-wraps (with optional blank rows below h.1 to avoid page tours!).
    let row_y = t.1.max(h.1);
    let rk_low = row_y.round() as i64;
    let free_d = obs.live_rows.iter().copied().find(|&ry| ry > row_y + 15.0).map_or(6.0 * ROW, |ry| (ry - 8.5 - row_y).max(21.5));
    let mut under_ys: Vec<(f64, usize)> = vec![(h.1 + down * arr_dy_52, 0), (h.1 + down * arr_dy_45, 0), (t.1 - down * arr_dy_52, 0)];
    if down > 0.0 {
        let mut d = 26.0;
        let max_d = if allow_blanks { 3.5 * ROW } else { free_d.min(3.5 * ROW) };
        while d <= max_d + 0.5 {
            let ex = ((d - free_d) / ROW).ceil().max(0.0) as usize;
            if ex == 0 || allow_blanks { under_ys.push((h.1 + d, ex)); }
            d += 14.0;
        }
    }
    // In-range vertical corridors including one gap to the left of lo and one gap to the right of hi.
    let mut in_xs = xs.clone();
    for &ox in &[24.0, 36.0] {
        if h.0 + s * ox >= x_range.0 && h.0 + s * ox <= x_range.1 { in_xs.push(h.0 + s * ox); }
        if t.0 - s * ox >= x_range.0 && t.0 - s * ox <= x_range.1 { in_xs.push(t.0 - s * ox); }
    }
    in_xs.sort_by(f64::total_cmp);
    in_xs.dedup_by(|a, b| (*a - *b).abs() < 6.0);
    for (yi, &(yt, ex)) in under_ys.iter().enumerate() {
        if yt < 12.0 { continue; }
        let br = (ex > 0).then_some(rk_low);
        let b = 208.0 + yi as f64 * 1.5;
        let dy_h = (yt - h.1).abs();
        let dx_h = head_leg_for(dy_h, WIDE_LEG);
        for &xv in &in_xs {
            let dh = (xv - h.0).abs();
            let s_in = if xv < h.0 { -1.0 } else { 1.0 };
            if dh >= dx_h + 1.0 && dy_h >= arr_dy_52 - 1.0 && dy_h <= 23.0 {
                push(vec![t, (xv, t.1), (xv, yt), (h.0 + s_in * dx_h, yt), h], ex, br, b - 2.0, true);
            } else if dh >= arr_dx_52 + 1.0 && dy_h > 23.0 {
                let s_y = (yt - h.1).signum();
                push(vec![t, (xv, t.1), (xv, yt), (h.0 + s_in * arr_dx_52, yt), (h.0 + s_in * arr_dx_52, h.1 + s_y * arr_dy_52), h], ex, br, b - 1.5, true);
            }
            // Wrap around h via an in-range corridor xv, passing underneath at yt and arriving from h's far side!
            for &ox in &wrap_oxs {
                let hx = h.0 + s * ox;
                if hx >= x_range.0 && hx <= x_range.1 && (xv - hx).abs() > 8.0 {
                    let s_y = (yt - h.1).signum();
                    push(vec![t, (xv, t.1), (xv, yt), (hx, yt), (hx, h.1 + s_y * arr_dy_52), (h.0 + s * arr_dx_52, h.1 + s_y * arr_dy_52), h], ex, br, b + 1.0 + ox * 0.05, true);
                    push(vec![t, (xv, t.1), (xv, yt), (hx, yt), (hx, h.1), h], ex, br, b + 0.5 + ox * 0.05, true);
                }
            }
        }
        if dy_h >= arr_dy_52 - 1.0 && dy_h <= 23.0 {
            push(vec![t, (t.0 + s * t_wleg, yt), (h.0 - s * dx_h, yt), h], ex, br, b, true);
            push(vec![t, (t.0 + s * leg, yt), (h.0 - s * head_leg_for(dy_h, LEG), yt), h], ex, br, b + 1.0, true);
        }
    }
    out
}

/// Fast multi-pass fan fallback: tries strictly monotonic in-range first, then wrapping in-range
/// (with blank rows if needed), and ONLY considers out-of-range tours if every in-range route is blocked.
fn connect_via_fan(
    a: &Between,
    obs: &Obstacles,
    allow_blanks: bool,
    x_range: (f64, f64),
    shift_below: &dyn Fn(&Obstacles, f64, f64) -> Obstacles,
) -> Option<(Route, usize, Option<i64>)> {
    let (t, h) = (a.tail, a.head);
    let s = if (h.0 - t.0).abs() < 1.0 { 1.0 } else { (h.0 - t.0).signum() };
    let same_row = (t.1 - h.1).abs() < 0.5;
    let pull = if a.tail_is_dot { 5.25 } else { 11.0 };
    let row_y = t.1.max(h.1);
    let rk = row_y.round() as i64;
    let min_hyp = a.head_gap + MIN_END_PIECE + 0.15;
    let arr_dy_52 = if a.head_gap > 18.5 { 21.5 } else { WIDE_TRACK };
    let arr_dx_52 = if arr_dy_52 < min_hyp { (min_hyp * min_hyp - arr_dy_52 * arr_dy_52).sqrt().max(WIDE_LEG) } else { WIDE_LEG };
    let arr_dy_45 = if a.head_gap > 18.5 { 19.5 } else { CALM_TRACK };
    let arr_dx_45 = if arr_dy_45 < min_hyp { (min_hyp * min_hyp - arr_dy_45 * arr_dy_45).sqrt().max(CALM_LEG) } else { CALM_LEG };
    let lvl_dx = (a.head_gap + MIN_END_PIECE + 1.0).max(25.0);
    let fan = |p: P, dir: f64| -> Vec<P> {
        vec![
            (p.0 + dir * lvl_dx, p.1), (p.0 + dir * arr_dx_45, p.1 + arr_dy_45), (p.0 + dir * arr_dx_45, p.1 - arr_dy_45),
            (p.0 + dir * arr_dx_52, p.1 + arr_dy_52), (p.0 + dir * arr_dx_52, p.1 - arr_dy_52),
            (p.0 + dir * 20.0, p.1 + 15.0), (p.0 + dir * 20.0, p.1 - 15.0),
            (p.0 + dir * 18.0, p.1 + 26.0), (p.0 + dir * 18.0, p.1 - 26.0),
            (p.0 - dir * lvl_dx, p.1), (p.0 - dir * arr_dx_45, p.1 + arr_dy_45), (p.0 - dir * arr_dx_45, p.1 - arr_dy_45),
            (p.0 - dir * arr_dx_52, p.1 + arr_dy_52), (p.0 - dir * arr_dx_52, p.1 - arr_dy_52),
            (p.0 - dir * 20.0, p.1 + 15.0), (p.0 - dir * 20.0, p.1 - 15.0),
            (p.0 - dir * 18.0, p.1 + 26.0), (p.0 - dir * 18.0, p.1 - 26.0),
        ]
    };
    let head_ok = |p: P| -> bool {
        if p.0 < 8.0 || p.1 < 8.0 { return false; }
        let l = dist(p, h);
        if l < a.head_gap + MIN_END_PIECE { return false; }
        let base = towards(h, p, a.head_gap);
        let (cos, sin) = ((h.0 - p.0) / l, (h.1 - p.1) / l);
        let tri = [(base.0 + 6.0 * sin, base.1 - 6.0 * cos), (base.0 + 12.75 * cos, base.1 + 12.75 * sin), (base.0 - 6.0 * sin, base.1 + 6.0 * cos)];
        obs.arrows.iter().all(|o| tri_tri_dist(tri, o.head) >= HEAD_HEAD_MIN && o.pieces.iter().all(|&sg| tri_seg_dist(tri, sg) >= SHAFT_HEAD_MIN))
    };
    let tail_ok = |p: P| -> bool {
        if p.0 < 8.0 || p.1 < 8.0 || dist(t, p) < pull + MIN_END_PIECE { return false; }
        let tp = towards(t, p, pull);
        obs.arrows.iter().all(|o| departure_clear(t, (tp, p), o) && tri_seg_dist(o.head, (tp, p)) >= SHAFT_HEAD_MIN)
    };
    let all_t: Vec<P> = fan(t, s).into_iter().filter(|&p| tail_ok(p)).take(8).collect();
    let all_h: Vec<P> = fan(h, -s).into_iter().filter(|&p| head_ok(p)).take(8).collect();
    if all_t.is_empty() || all_h.is_empty() { return None; }

    let free_d = obs.live_rows.iter().copied().find(|&ry| ry > row_y + 15.0).map_or(5.0 * ROW, |ry| (ry - 8.5 - row_y).max(21.5));
    let max_d = if allow_blanks { (free_d + 3.0 * ROW).min(6.0 * ROW) } else { free_d.min(5.0 * ROW) };
    let mut y_tracks: Vec<(f64, usize)> = vec![(row_y + 15.0, 0), (row_y + 21.0, 0), (t.1.min(h.1) - 15.0, 0)];
    if !same_row {
        let mut ym = t.1.min(h.1) + 15.0;
        while ym < row_y - 5.0 && y_tracks.len() < 7 { y_tracks.push((ym, 0)); ym += 15.0; }
    }
    let mut d = 26.0;
    while d <= max_d + 0.5 && y_tracks.len() < 11 {
        let extra = ((d - free_d) / ROW).ceil().max(0.0) as usize;
        if extra == 0 || allow_blanks { y_tracks.push((row_y + d, extra)); }
        d += 12.0;
    }
    let max_x = obs.col_xs.iter().copied().fold(t.0.max(h.0), f64::max);
    // In-range vertical corridors: midpoints between columns inside [x_range.0, x_range.1] + edges of x_range.
    let mut in_corridors: Vec<f64> = obs.col_xs.windows(2)
        .map(|c| (c[0] + c[1]) * 0.5)
        .chain([x_range.0 + 6.0, x_range.1 - 6.0, t.0.min(h.0) - 24.0, t.0.max(h.0) + 24.0])
        .filter(|&x| x >= x_range.0 && x <= x_range.1 && x >= 8.0)
        .collect();
    in_corridors.sort_by(f64::total_cmp);
    in_corridors.dedup_by(|a, b| (*a - *b).abs() < 10.0);
    let mut shift_cache: BTreeMap<usize, Obstacles> = BTreeMap::new();
    const MAX_FAN_CHECKS: usize = 450;
    let mut checks = 0usize;

    for (monotonic_only, in_range_only) in [(true, true), (false, true), (false, false)] {
        if checks >= MAX_FAN_CHECKS { break; }
        let t_anc: Vec<P> = all_t.iter().copied().filter(|&p| (!monotonic_only || (p.0 - t.0) * s >= -0.5) && (!in_range_only || (p.0 >= x_range.0 && p.0 <= x_range.1))).take(5).collect();
        let h_anc: Vec<P> = all_h.iter().copied().filter(|&p| (!monotonic_only || (h.0 - p.0) * s >= -0.5) && (!in_range_only || (p.0 >= x_range.0 && p.0 <= x_range.1))).take(5).collect();
        if t_anc.is_empty() || h_anc.is_empty() { continue; }
        let mut best: Option<(f64, Route, usize, Option<i64>)> = None;

        'tracks: for &(yt, extra) in &y_tracks {
            if checks >= MAX_FAN_CHECKS { break; }
            if yt < 12.0 { continue; }
            if monotonic_only && !same_row && (yt < t.1.min(h.1) - 0.5 || yt > t.1.max(h.1) + 0.5) { continue; }
            if best.as_ref().is_some_and(|b| extra as f64 * 22.0 >= b.0) { continue; }
            let obs_u = if extra > 0 {
                shift_cache.entry(extra).or_insert_with(|| shift_below(obs, row_y, extra as f64 * ROW))
            } else { obs };
            let spec = VerifySpec { gap: a.head_gap, tail_pullback: pull, tail_dot: t, head_dot: h, allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: !a.tail_is_dot };
            for &ta in &t_anc {
                let mut tx_list = vec![ta.0];
                if !monotonic_only {
                    if in_range_only {
                        let mut near = in_corridors.clone();
                        near.sort_by(|a, b| (a - ta.0).abs().total_cmp(&(b - ta.0).abs()));
                        tx_list.extend(near.into_iter().take(2));
                    } else { tx_list.push(max_x + 30.0); }
                }
                for &ha in &h_anc {
                    let mut hx_list = vec![ha.0];
                    if !monotonic_only {
                        if in_range_only {
                            let mut near = in_corridors.clone();
                            near.sort_by(|a, b| (a - ha.0).abs().total_cmp(&(b - ha.0).abs()));
                            hx_list.extend(near.into_iter().take(2));
                        } else { hx_list.push(max_x + 42.0); }
                    }
                    for &tx in &tx_list {
                        if tx < 8.0 || (in_range_only && (tx < x_range.0 || tx > x_range.1)) { continue; }
                        for &hx in &hx_list {
                            if checks >= MAX_FAN_CHECKS { break 'tracks; }
                            if hx < 8.0 || (in_range_only && (hx < x_range.0 || hx > x_range.1)) { continue; }
                            if monotonic_only && (hx - tx) * s < -0.5 { continue; }
                            checks += 1;
                            let mut pts = vec![t, ta];
                            if (tx - ta.0).abs() > 0.5 { pts.push((tx, ta.1)); }
                            pts.push((tx, yt));
                            pts.push((hx, yt));
                            if (hx - ha.0).abs() > 0.5 { pts.push((hx, ha.1)); }
                            pts.push(ha);
                            pts.push(h);
                            if let Some(route) = Route::verify(pts, obs_u, spec) {
                                let detour = if monotonic_only { 14.0 } else { 220.0 };
                                let sc = score_route(&route, obs_u, &[], extra, detour, x_range);
                                if best.as_ref().is_none_or(|b| sc < b.0) { best = Some((sc, route, extra, (extra > 0).then_some(rk))); }
                                if extra == 0 && monotonic_only && sc < 40.0 { return best.map(|(_, r, e, b)| (r, e, b)); }
                            }
                        }
                    }
                }
            }
            if best.is_some() { break; }
        }
        if let Some((_, r, e, b)) = best { return Some((r, e, b)); }
    }
    None
}

// ── Side placement (CallerL, beside `fn` logo + short arrow, apart `fn`) ────

fn caller_l_pts(dot: P, side: f64, track: i64, extra_dx: f64) -> Vec<P> {
    let (cx, cy) = dot;
    let dx = 28.0 + extra_dx;
    if track == 0 {
        vec![(cx + side * 5.25, cy), (cx + side * dx, cy), (cx + side * dx, cy - CALLER_NECK)]
    } else {
        let dy = track as f64 * 15.0;
        let l = (dx - 16.0).hypot(dy);
        vec![(cx + side * 5.25 * (dx - 16.0) / l, cy + 5.25 * dy / l), (cx + side * (dx - 16.0), cy + dy), (cx + side * dx, cy + dy), (cx + side * dx, cy + dy - CALLER_NECK)]
    }
}

fn dot_clearance_for_sign(d: P, obs: &Obstacles) -> f64 {
    if obs.hollow_dots.iter().any(|&h| dist(h, d) < 1.0) { SIGN_HOLLOW_DOT_MIN } else { SIGN_DOT_MIN }
}

fn verify_logo_sign(sg: SignObstacle, dot: P, obs: &Obstacles) -> bool {
    let r = sg.area;
    if r.left < 3.0 || r.top < 3.0 { return false; }
    let ink = sg.ink();
    if sg.covers_name(&obs.headers) { return false; }
    if obs.signs.iter().any(|o| { let (w, h) = r.shares(&o.area); w > 3.5 && h > 5.5 }) { return false; }
    // Property (k): every beside sign keeps >= 2 px clear background to every dot (including its own!).
    if r.off_seg((dot, dot)) < dot_clearance_for_sign(dot, obs)
        || obs.dots.iter().any(|&d| r.off_seg((d, d)) < dot_clearance_for_sign(d, obs))
    {
        return false;
    }
    if obs.brackets.iter().any(|&b| ink.off_seg(b) < 1.5) || obs.lines.iter().any(|&l| r.off_seg(l) < 3.5) { return false; }
    for a in &obs.arrows {
        if a.bbox.bottom < r.top - 7.0 || a.bbox.top > r.bottom + 7.0 || a.bbox.right < r.left - 7.0 || a.bbox.left > r.right + 7.0 { continue; }
        if a.pieces.iter().any(|&s| r.off_seg(s) < SHAFT_SIGN_MIN) || tri_rect_dist(a.head, &r) < HEAD_SIGN_MIN { return false; }
    }
    true
}

/// Property (k): place a raised on-column `call` icon (`f`) with >= 2 px clear background
/// from every dot (including its own), headers, other signs, brackets, and fixed arrows.
fn verify_raised_call(pos: P, own_dot: P, obs: &Obstacles) -> bool {
    let sg = SignObstacle::on_call(pos.0, pos.1);
    let r = sg.area;
    let ink = sg.ink();
    if r.left < 3.0 || r.top < 3.0 { return false; }
    if sg.covers_name(&obs.headers) { return false; }
    if obs.signs.iter().any(|o| { let (w, h) = r.shares(&o.area); w > 3.5 && h > 5.5 }) { return false; }
    if r.off_seg((own_dot, own_dot)) < dot_clearance_for_sign(own_dot, obs)
        || obs.dots.iter().any(|&d| r.off_seg((d, d)) < dot_clearance_for_sign(d, obs))
    {
        return false;
    }
    if obs.brackets.iter().any(|&b| ink.off_seg(b) < 1.5) { return false; }
    if (pos.0 - own_dot.0).abs() > 1.0 && obs.lines.iter().any(|&l| ink.off_seg(l) < 2.0) { return false; }
    for a in &obs.arrows {
        if a.bbox.bottom < r.top - 7.0 || a.bbox.top > r.bottom + 7.0 || a.bbox.right < r.left - 7.0 || a.bbox.left > r.right + 7.0 { continue; }
        if a.pieces.iter().any(|&s| r.off_seg(s) < SHAFT_SIGN_MIN) || tri_rect_dist(a.head, &r) < HEAD_SIGN_MIN { return false; }
    }
    true
}

fn place_raised_call(dot: P, obs: &Obstacles, between: &[Between]) -> P {
    let (x, y) = dot;
    let mut left_busy = false;
    let mut right_busy = false;
    for a in between {
        if dist(a.tail, dot) < 1.0 {
            if a.head.0 > x + 1.0 { right_busy = true; } else if a.head.0 < x - 1.0 { left_busy = true; }
        }
        if dist(a.head, dot) < 1.0 {
            if a.tail.0 > x + 1.0 { right_busy = true; } else if a.tail.0 < x - 1.0 { left_busy = true; }
        }
    }
    // Prefer the quiet horizontal side when stepping off-column so straight horizontal arrows stay unobstructed.
    let s1 = if right_busy && !left_busy { -1.0 } else { 1.0 };
    let s2 = -s1;
    // Several heads can occupy both diagonals directly under a sign.
    if between.iter().filter(|a| dist(a.head, dot) < 1.0).count() >= 4 {
        let p = (x + s1 * 14.0, y - 18.0);
        if verify_raised_call(p, dot, obs) { return p; }
    }
    let cands = [
        (x, y - 18.0),
        (x, y + 18.0),
        (x + s1 * 14.0, y - 14.0),
        (x + s2 * 14.0, y - 14.0),
        (x + s1 * 14.0, y + 14.0),
        (x + s2 * 14.0, y + 14.0),
        (x + s1 * 16.0, y),
        (x + s2 * 16.0, y),
        (x + s1 * 18.0, y - 14.0),
        (x + s2 * 18.0, y - 14.0),
        (x + s1 * 18.0, y + 14.0),
        (x + s2 * 18.0, y + 14.0),
        (x + s1 * 22.0, y - 14.0),
        (x + s2 * 22.0, y - 14.0),
        (x + s1 * 22.0, y + 14.0),
        (x + s2 * 22.0, y + 14.0),
        (x + s1 * 26.0, y - 14.0),
        (x + s2 * 26.0, y - 14.0),
    ];
    for p in cands {
        if verify_raised_call(p, dot, obs) { return p; }
    }
    // Relax off-column line check only if every candidate was boxed in by tight branch legs.
    for p in cands {
        let sg = SignObstacle::on_call(p.0, p.1);
        let r = sg.area;
        if r.left >= 3.0 && r.top >= 3.0
            && !sg.covers_name(&obs.headers)
            && !obs.signs.iter().any(|o| { let (w, h) = r.shares(&o.area); w > 3.5 && h > 5.5 })
            && r.off_seg((dot, dot)) >= dot_clearance_for_sign(dot, obs)
            && obs.dots.iter().all(|&d| r.off_seg((d, d)) >= dot_clearance_for_sign(d, obs))
        {
            return p;
        }
    }
    (x, y - 18.0)
}

struct SidePlaced {
    caller: Option<Route>,
    logo: Option<PlacedLogo>,
    sign: Option<SignObstacle>,
    arrow: PlacedArrow,
}

/// Start at the dot's own height, on the preferred side. If even the
/// best position has a fault, keep both its drawing and its cost.
fn least_cost_side<T: Copy, S: Copy>(
    level: T, tracks: &[T], extensions: &[f64], sides: [S; 2],
    place: impl Fn(T, f64, S) -> (u32, SidePlaced),
) -> (SidePlaced, usize, u32) {
    let mut best = place(level, 0., sides[0]);
    let levels = std::iter::once(&level).chain(tracks);
    for (i, &track) in levels.enumerate() {
        for (j, &extra) in std::iter::once(&0.).chain(extensions).enumerate() {
            let start = usize::from(i == 0 && j == 0);
            for &side in &sides[start..] {
                let next = place(track, extra, side);
                if next.0 < best.0 { best = next; }
            }
        }
    }
    (best.1, 0, best.0.max(1))
}

fn sign_fault_cost(sg: SignObstacle, dot: P, obs: &Obstacles) -> u32 {
    let r = sg.area;
    let mut cost = 0u32;
    if r.left < 3.0 || r.top < 3.0 { cost += 500; }
    let ink = sg.ink();
    if sg.covers_name(&obs.headers) { cost += 250; }
    if obs.signs.iter().any(|o| { let (w, h) = r.shares(&o.area); w > 3.5 && h > 5.5 }) { cost += 200; }
    if r.off_seg((dot, dot)) < dot_clearance_for_sign(dot, obs)
        || obs.dots.iter().any(|&d| r.off_seg((d, d)) < dot_clearance_for_sign(d, obs))
    {
        cost += 180;
    }
    if obs.brackets.iter().any(|&b| ink.off_seg(b) < 1.5) { cost += 80; }
    if obs.lines.iter().any(|&l| r.off_seg(l) < 3.5) { cost += 60; }
    for a in &obs.arrows {
        if a.bbox.bottom < r.top - 7.0 || a.bbox.top > r.bottom + 7.0 || a.bbox.right < r.left - 7.0 || a.bbox.left > r.right + 7.0 { continue; }
        if a.pieces.iter().any(|&s| r.off_seg(s) < SHAFT_SIGN_MIN) || tri_rect_dist(a.head, &r) < HEAD_SIGN_MIN { cost += 50; }
    }
    cost
}

/// Total side placement (Property l): ALWAYS returns `(SidePlaced, extra_blank_rows, fault_cost)`.
/// Tries every 0-fault placement first (including making room when `allow_blanks`), then falls
/// back to the minimum-fault placement — never `Option`, never omits a call sign or return arrow.
fn place_side(
    s: &Side,
    obs: &Obstacles,
    allow_blanks: bool,
    shift_below: &impl Fn(&Obstacles, f64, f64) -> Obstacles,
) -> (SidePlaced, usize, u32) {
    if s.turns {
        for &extra_dx in &[0.0, 12.0, 24.0, 36.0, 52.0, 72.0, 96.0] {
            for &track in &[0i64, 1, -1, 2, -2, 3, -3] {
                let mut best: Option<(usize, SidePlaced)> = None;
                for &side in &[1.0_f64, -1.0] {
                    let pts = caller_l_pts(s.dot, side, track, extra_dx);
                    let mut cands = vec![pts];
                    if track != 0 {
                        let (cx, cy) = s.dot;
                        let (dx, dy) = (28.0 + extra_dx, track as f64 * 15.0);
                        let step_x = (14.0_f64).min(dx - 14.0).max(10.0);
                        let knee_x = step_x + 12.0;
                        let end_x = (knee_x + 14.0).max(dx);
                        cands.push(vec![(cx + side * 5.25, cy), (cx + side * step_x, cy), (cx + side * knee_x, cy + dy), (cx + side * end_x, cy + dy), (cx + side * end_x, cy + dy - CALLER_NECK)]);
                    }
                    for c in cands {
                        if let Some(route) = Route::verify_caller_l(c, obs, s.dot, None) {
                            let l_box = Rect::new(s.dot.0.min(route.tip().0), route.tip().1.min(s.dot.1), s.dot.0.max(route.tip().0), route.tip().1.max(s.dot.1));
                            let enclosed = obs.lines.iter().chain(&obs.brackets).filter(|&&(p, q)| ((p.0 - s.dot.0).abs() > 2.0 || (q.0 - s.dot.0).abs() > 2.0) && l_box.off_seg((p, q)) < 2.0).count();
                            let lc = line_crosses(&route, obs) * 4 + enclosed;
                            if best.as_ref().is_none_or(|b| lc < b.0) {
                                let arrow = route.as_placed(s.dot, route.tip());
                                best = Some((lc, SidePlaced { caller: Some(route), logo: None, sign: None, arrow }));
                                if lc == 0 { return (best.unwrap().1, 0, 0); }
                            }
                        }
                    }
                }
                if let Some((_, sp)) = best { return (sp, 0, 0); }
            }
        }
        for &dy in &[0.0, 12.0, -12.0, 18.0, -18.0, 24.0, -24.0, 32.0, -32.0] {
            for &dx in &[28.0, 42.0, 58.0, 78.0, 102.0] {
                for &side in &[1.0_f64, -1.0] {
                    let (cx, cy) = s.dot;
                    let sx = cx + side * 16.0;
                    let ex = cx + side * dx;
                    let pts = vec![(cx + side * 5.25, cy), (sx, cy), (sx, cy + dy), (ex, cy + dy), (ex, cy + dy - CALLER_NECK)];
                    if let Some(route) = Route::verify_caller_l(pts, obs, s.dot, None) {
                        let arrow = route.as_placed(s.dot, route.tip());
                        return (SidePlaced { caller: Some(route), logo: None, sign: None, arrow }, 0, 0);
                    }
                }
            }
        }
        return least_cost_side(0, &[1, -1, 2, -2], &[16., 36.], [1., -1.], |track, dx, side| {
            let (route, cost) = Route::score_caller(s.dot, side, track, dx, obs);
            let arrow = route.as_placed(s.dot, route.tip());
            (cost, SidePlaced { caller: Some(route), logo: None, sign: None, arrow })
        });
    }

    let sides = if s.prefer_right { [true, false] } else { [false, true] };
    let logo_geom = |right: bool, ext: f64, y2: f64| {
        let (cx, cy) = s.dot;
        if s.incoming {
            let (tx, lx, gap) = if right { (cx + ext, (cx + ext + 3.0).round(), s.head_gap) } else { (cx - ext, (cx - ext - 12.0).round(), 18.0) };
            ((tx, y2), (cx, cy), lx, gap, 0.0)
        } else {
            let (hx, lx) = if right { (cx + ext + 7.75, (cx + ext + 10.0).round()) } else { (cx - ext - 7.75, (cx - ext - 15.0).round()) };
            ((cx, cy), (hx, y2), lx, 12.75, 5.0)
        }
    };
    let free_d = obs.live_rows.iter().copied().find(|&ry| ry > s.dot.1 + 15.0).map_or(5.0 * ROW, |ry| (ry - 8.5 - s.dot.1).max(21.5));
    let mut shift_cache: BTreeMap<usize, Obstacles> = BTreeMap::new();

    for &dy in &[0.0, TRACK, -TRACK, 11.0, -11.0, 22.0, -22.0, 30.0, -30.0, 42.0, -42.0, 56.0, -56.0, 70.0, -70.0] {
        let extra = if dy > free_d { ((dy - free_d) / ROW).ceil().max(0.0) as usize } else { 0 };
        if extra > 0 && !allow_blanks { continue; }
        let obs_u = if extra > 0 { shift_cache.entry(extra).or_insert_with(|| shift_below(obs, s.dot.1, extra as f64 * ROW)) } else { obs };
        for &ext_add in &[0.0, 6.0, 12.0, 20.0, 32.0, 48.0, 68.0, 92.0, 120.0] {
            let mut best: Option<(usize, SidePlaced)> = None;
            for &right in &sides {
                let y2 = (s.dot.1 + dy).round();
                let (tail, head, lx, gap, pull) = logo_geom(right, s.base_ext + ext_add, y2);
                let sign = SignObstacle::beside_fn(lx, y2 + 5.0);
                if !verify_logo_sign(sign, s.dot, obs_u) { continue; }
                let spec = VerifySpec { gap, tail_pullback: pull, tail_dot: tail, head_dot: head, allow_below_row: None, check_ceiling: false, allow_hops: false, tail_is_sign: false };
                if let Some(route) = Route::verify(vec![tail, head], obs_u, spec) {
                    let lc = line_crosses(&route, obs_u);
                    if best.as_ref().is_none_or(|b| lc < b.0) {
                        let arrow = route.as_placed(tail, head);
                        best = Some((lc, SidePlaced { caller: None, logo: Some(PlacedLogo { x: lx, y_base: y2 + 5.0, route }), sign: Some(sign), arrow }));
                        if lc == 0 { return (best.unwrap().1, extra, 0); }
                    }
                }
            }
            if let Some((_, sp)) = best { return (sp, extra, 0); }
        }
    }
    let mut side_checks = 0usize;
    const MAX_SIDE_CHECKS: usize = 160;
    // Clean 1-bend or 2-bend elbow to escape dense rows / branch forks.
    'logo_elbow: for &dy in &[0.0, TRACK, -TRACK, 11.0, -11.0, 22.0, -22.0, 30.0, -30.0, 42.0, -42.0, 56.0, -56.0, 70.0, -70.0] {
        let extra = if dy > free_d { ((dy - free_d) / ROW).ceil().max(0.0) as usize } else { 0 };
        if extra > 0 && !allow_blanks { continue; }
        let obs_u = if extra > 0 { shift_cache.entry(extra).or_insert_with(|| shift_below(obs, s.dot.1, extra as f64 * ROW)) } else { obs };
        for &right in &sides {
            for &ext_add in &[12.0, 24.0, 40.0, 60.0, 84.0, 116.0] {
                if side_checks >= MAX_SIDE_CHECKS { break 'logo_elbow; }
                let (cx, cy) = s.dot;
                let y2 = (cy + dy).round();
                let (tail, head, lx, gap, pull) = logo_geom(right, s.base_ext + ext_add, y2);
                let sign = SignObstacle::beside_fn(lx, y2 + 5.0);
                if !verify_logo_sign(sign, s.dot, obs_u) { continue; }
                let spec = VerifySpec { gap, tail_pullback: pull, tail_dot: tail, head_dot: head, allow_below_row: None, check_ceiling: false, allow_hops: false, tail_is_sign: false };
                let dir = if right { 1.0 } else { -1.0 };
                let max_off = (s.base_ext + ext_add - 4.0).max(0.0);
                let sy = if dy == 0.0 { 1.0 } else { dy.signum() };
                for &mx_off in &[18.0, 26.0, 36.0, 48.0] {
                    if mx_off >= max_off { continue; }
                    let mx = cx + dir * mx_off;
                    let sh45 = (cx + dir * CALM_LEG, cy + sy * CALM_TRACK);
                    let sh52 = (cx + dir * WIDE_LEG, cy + sy * WIDE_TRACK);
                    let cands = if s.incoming {
                        [vec![tail, (mx, y2), head], vec![tail, (mx, y2), (mx, cy), head], vec![tail, (mx, y2), sh45, head], vec![tail, (mx, y2), sh52, head], vec![tail, (cx + dir * (mx_off + 8.0).min(max_off), y2), sh52, head]]
                    } else {
                        [vec![tail, (mx, cy), head], vec![tail, (mx, cy), (mx, y2), head], vec![tail, (mx, y2), head], vec![tail, sh45, (mx, y2), head], vec![tail, sh52, (mx, y2), head]]
                    };
                    for pts in cands {
                        if side_checks >= MAX_SIDE_CHECKS { break 'logo_elbow; }
                        side_checks += 1;
                        if let Some(route) = Route::verify(pts, obs_u, spec) {
                            let arrow = route.as_placed(tail, head);
                            return (SidePlaced { caller: None, logo: Some(PlacedLogo { x: lx, y_base: y2 + 5.0, route }), sign: Some(sign), arrow }, extra, 0);
                        }
                    }
                }
            }
        }
    }
    least_cost_side(
        0., &[16., -16., 30., -30., 46., -46.], &[14., 28., 48., 72.], sides,
        |dy, dx, right| {
            let y = (s.dot.1 + dy).round();
            let (tail, head, x, gap, pull) = logo_geom(right, s.base_ext.max(1.) + dx, y);
            let sign = SignObstacle::beside_fn(x, y + 5.);
            let spec = VerifySpec {
                gap, tail_pullback: pull, tail_dot: tail, head_dot: head,
                allow_below_row: None, check_ceiling: false, allow_hops: false, tail_is_sign: false,
            };
            let (route, cost) = Route::score_shaft(&[tail, head], obs, spec, None);
            let total = cost + sign_fault_cost(sign, s.dot, obs);
            let arrow = route.as_placed(tail, head);
            let logo = PlacedLogo { x, y_base: y + 5., route };
            (total, SidePlaced { caller: None, logo: Some(logo), sign: Some(sign), arrow })
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn place_apart_sign(
    dot: P,
    y: f64,
    placed: &[P],
    dots: &[P],
    lines: &[(P, P)],
    brackets: &[(P, P)],
    headers: &[Rect],
    turns: bool,
    ends_info: &[(P, P)],
) -> f64 {
    let taken = |x: f64| {
        let r = Rect::new(x - 10.0, y - 9.0, x + 10.0, y + 9.0);
        x < 12.0
            || placed.iter().any(|p| (p.1 - y).abs() < 16.0 && (p.0 - x).abs() < 20.0)
            || dots.iter().any(|p| (p.0 - x).abs() < 16.0 && (p.1 - y).abs() < 16.0)
            || lines.iter().any(|&l| r.off_seg(l) < 2.0)
            || brackets.iter().any(|&b| r.off_seg(b) < 2.0)
            || SignObstacle::beside_fn(x - 5.0, y + 5.0).covers_name(headers)
    };
    let passed = |x: f64| ends_info.iter().filter(|&&(head, tail)| {
        (tail.1 - y).abs() < 1.0 || (head.1 - y).abs() < 1.0
    }).filter(|&&(head, tail)| head.0.min(tail.0) < x && x < head.0.max(tail.0) + if head.0 > tail.0 { 0.0 } else { 8.0 }).count();
    // A result going back up to an earlier dot must pass the earlier
    // operands already approaching that dot from below. At a tie, give
    // those arrows their side. Ordinary downward transfers keep their lanes.
    let earlier = |x: f64| ends_info.iter().filter(|&&(head, tail)| {
        head == dot && dot.1 < tail.1 && tail.1 < y && (tail.0 - dot.0) * (x - dot.0) > 0.0
    }).count();
    let beyond = |x: f64| dots.iter().any(|p| {
        ((p.0 > dot.0 + 30.0 && p.0 < x + 16.0) || (p.0 < dot.0 - 30.0 && p.0 > x - 16.0))
            && p.1 >= y.min(dot.1) - ROW && p.1 <= y.max(dot.1) + ROW
    });
    [-40.0, -32.0, 40.0, 65.0, 90.0, -65.0, 115.0].into_iter()
        .map(|d| dot.0 + d)
        .filter(|&x| !taken(x))
        .min_by_key(|&x| (passed(x) + usize::from(turns && x > dot.0) * 2 + usize::from(beyond(x)) * 4, earlier(x)))
        .unwrap_or_else(|| { let mut x = dot.0 + 115.0; while taken(x) && x < dot.0 + 600.0 { x += 25.0; } x })
}

// ── Main single-router entry point ──────────────────────────────────────────

/// Total, bounded-work router (Properties l and m):
/// - Every `Between` arrow in `between` is guaranteed to appear in `laid.routes`.
/// - Every `Side` item in `beside` is guaranteed to appear in `laid.caller_routes` or `laid.logos`.
/// - Runs Pass 1 with coordinated/classic shapes (fast); only if any arrow/side needed a
///   minimum-fault fallback does it run at most ONE retry Pass 2 promoting those items first
///   with bounded fan search (`<= 250` checks/arrow).
pub(crate) fn lay(scene: &Scene, between: &[Between], beside: &[Side]) -> Laid {
    let mut pri_b: BTreeSet<Key> = BTreeSet::new();
    let mut pri_s: BTreeSet<Key> = BTreeSet::new();
    let mut no_hop: Vec<P> = Vec::new();
    let (mut best_laid, mut best_fb, mut best_fs, mut best_cost) =
        lay_inner(scene, between, beside, &pri_b, &pri_s, &no_hop, false);
    for retry in 0..2 {
        if best_fb.is_empty() && best_fs.is_empty() { break; }
        let before_n = pri_b.len() + pri_s.len() + no_hop.len();
        for &k in &best_fb {
            pri_b.insert(k);
            if let Some(a) = between.iter().find(|b| b.key == k) {
                for &d in &scene.dots {
                    if ((d.1 - a.tail.1).abs() < 1.0 || (d.1 - a.head.1).abs() < 1.0)
                        && !no_hop.iter().any(|&q| dist(d, q) < 1.0)
                    {
                        no_hop.push(d);
                    }
                }
            }
        }
        pri_s.extend(best_fs.iter().copied());
        if retry > 0 && pri_b.len() + pri_s.len() + no_hop.len() == before_n { break; }
        let (laid2, fb2, fs2, cost2) = lay_inner(scene, between, beside, &pri_b, &pri_s, &no_hop, true);
        if (cost2, fb2.len() + fs2.len()) < (best_cost, best_fb.len() + best_fs.len())
            || (retry == 0 && (cost2, fb2.len() + fs2.len()) <= (best_cost, best_fb.len() + best_fs.len()))
        {
            best_laid = laid2;
            best_fb = fb2;
            best_fs = fs2;
            best_cost = cost2;
        }
    }
    // A call may need horizontal room even when every column
    // arrow fitted. Widen the gap facing the obstructed sign.
    if !scene.settled {
        for s in beside {
            if !best_fs.contains(&s.key) { continue; }
            let Some(sign) = best_laid.logos.get(&s.key) else { continue };
            let col = if sign.x < s.dot.0 {
                Some(s.dot.0)
            } else {
                scene.col_xs.iter().copied().filter(|x| *x > s.dot.0 + 1.0).min_by(f64::total_cmp)
            };
            if let Some(x) = col {
                best_laid.extra_col_gap.insert(x.round() as i64, 30);
            }
        }
    }
    debug_assert_eq!(best_laid.routes.len(), between.len());
    debug_assert_eq!(best_laid.caller_routes.len() + best_laid.logos.len(), beside.len());
    best_laid
}

/// Pre-reserves blank rows in one step for genuinely overcrowded rows (Property m):
/// avoids discovering needed vertical space incrementally through repeated retries.
fn reserve_crowded_row_blanks(
    between: &[Between],
    beside: &[Side],
    obs: &Obstacles,
) -> BTreeMap<i64, usize> {
    let mut same_row_count: BTreeMap<i64, usize> = BTreeMap::new();
    let mut dot_dep: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    let mut dot_arr: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    let mut dot_logos: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    for a in between {
        if (a.tail.1 - a.head.1).abs() < 0.5 && dist(a.tail, a.head) >= 1.0 {
            let rk = a.tail.1.round() as i64;
            *same_row_count.entry(rk).or_default() += 1;
            *dot_dep.entry((a.tail.0.round() as i64, rk)).or_default() += 1;
            *dot_arr.entry((a.head.0.round() as i64, rk)).or_default() += 1;
        }
    }
    for s in beside {
        if !s.turns {
            *dot_logos.entry((s.dot.0.round() as i64, s.dot.1.round() as i64)).or_default() += 1;
        }
    }
    let mut needed_lanes_by_row: BTreeMap<i64, usize> = BTreeMap::new();
    for (&rk, &cnt) in &same_row_count {
        if cnt >= 8 {
            let e = needed_lanes_by_row.entry(rk).or_default();
            *e = (*e).max((cnt / 2).min(6));
        }
    }
    for (&(_, rk), &cnt) in dot_dep.iter().chain(&dot_arr) {
        if cnt >= 5 {
            let e = needed_lanes_by_row.entry(rk).or_default();
            *e = (*e).max((cnt - 2).min(6));
        }
    }
    for (&(_, rk), &cnt) in &dot_logos {
        if cnt >= 3 {
            let e = needed_lanes_by_row.entry(rk).or_default();
            *e = (*e).max((cnt - 1).min(4));
        }
    }
    let mut out = BTreeMap::new();
    for (rk, lanes) in needed_lanes_by_row {
        let y = rk as f64;
        let free_d = obs.live_rows.iter().copied().find(|&ry| ry > y + 15.0).map_or(6.0 * ROW, |ry| (ry - 8.5 - y).max(21.5));
        let need_px = 18.0 + lanes as f64 * 15.0;
        let extra = ((need_px - free_d) / ROW).ceil().max(0.0) as usize;
        if extra > 0 { out.insert(rk, extra.min(5)); }
    }
    out
}

fn lay_inner(
    scene: &Scene,
    between: &[Between],
    beside: &[Side],
    priority_between: &BTreeSet<Key>,
    priority_sides: &BTreeSet<Key>,
    no_hop_dots: &[P],
    allow_fan: bool,
) -> (Laid, BTreeSet<Key>, BTreeSet<Key>, u64) {
    let mut laid = Laid::default();
    let mut obs = Obstacles {
        dots: scene.dots.clone(),
        hollow_dots: scene.hollow_dots.clone(),
        signs: scene.call_signs.iter().chain(&scene.fixed_signs).copied().collect(),
        lines: scene.lines.clone(),
        brackets: scene.brackets.clone(),
        headers: scene.headers.clone(),
        arrows: scene.fixed_arrows.clone(),
        tick_dots: scene.tick_dots.clone(),
        live_rows: scene.live_rows.clone(),
        col_xs: scene.col_xs.clone(),
        side_dots: beside.iter().filter(|s| !priority_sides.contains(&s.key)).map(|s| s.dot).collect(),
        no_hop_dots: no_hop_dots.to_vec(),
    };
    obs.live_rows.sort_by(|a, b| a.total_cmp(b));
    obs.live_rows.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    obs.col_xs.sort_by(|a, b| a.total_cmp(b));
    obs.col_xs.dedup_by(|a, b| (*a - *b).abs() < 0.5);

    // 0. Place raised on-column call icons clear of every dot, header, sign, and bracket (Property k).
    let mut raised = scene.raised_calls.clone();
    raised.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
    for p in raised {
        let pos = place_raised_call(p, &obs, between);
        obs.signs.push(SignObstacle::on_call(pos.0, pos.1));
        laid.raised_call_pos.insert((p.0.round() as i64, p.1.round() as i64), (pos.0.round() as i64, pos.1.round() as i64));
    }

    // 1. Keep gutter (`FnResult` / `OwnMark`) arrows clear of column headers, dots, and other arrows.
    for &gi in &scene.gutter_items {
        let (bx, sx, hey) = (gi.logo_x + 30.0, if gi.has_logo { gi.logo_x + 16.0 } else { gi.logo_x + 4.0 }, gi.row_y - CALLER_NECK);
        let cur_head = [(bx - 6.0, hey), (bx, hey - 12.75), (bx + 6.0, hey)];
        let cur_pcs = [((sx, gi.row_y), (bx, gi.row_y)), ((bx, gi.row_y), (bx, hey))];
        let hits = obs.headers.iter().any(|h| cur_pcs.iter().any(|&s| h.off_seg(s) < SHAFT_HDR_MIN) || tri_rect_dist(cur_head, h) < HEAD_HDR_MIN)
            || (gi.has_logo && {
                let sign = SignObstacle::beside_fn(gi.logo_x, gi.row_y + 5.0);
                sign.covers_name(&obs.headers)
                    || obs.dots.iter().any(|&d| sign.area.off_seg((d, d)) < dot_clearance_for_sign(d, &obs))
            });
        if !hits { continue; }
        let old_arr = obs.arrows.iter().position(|a| dist(a.tip, cur_head[1]) <= 0.5 && dist(a.tail_dot, (sx, gi.row_y)) <= 0.5).map(|i| obs.arrows.remove(i));
        let sr = SignObstacle::beside_fn(gi.logo_x, gi.row_y + 5.0).area;
        let old_sign = gi.has_logo.then(|| obs.signs.iter().position(|s| s.beside && (s.area.left - sr.left).abs() < 0.5 && (s.area.top - sr.top).abs() < 0.5).map(|i| obs.signs.remove(i))).flatten();
        let mut placed = None;
        'g: for &dy in &[0i64, 6, 10, 14, 18, 22, 26] {
            for &lx in &[gi.logo_x, 8.0, 4.0, gi.logo_x - 8.0, gi.logo_x + 46.0, gi.logo_x + 92.0] {
                if lx < 4.0 { continue; }
                let (bx2, sx2, y) = (lx + 30.0, if gi.has_logo { lx + 16.0 } else { lx + 4.0 }, gi.row_y + dy as f64);
                if gi.has_logo && !verify_logo_sign(SignObstacle::beside_fn(lx, y + 5.0), (sx2, y), &obs) { continue; }
                if let Some(route) = Route::verify_caller_l(vec![(sx2, y), (bx2, y), (bx2, y - CALLER_NECK)], &obs, (sx2, y), Some(y + 4.0)) {
                    placed = Some((lx, dy, route));
                    break 'g;
                }
            }
        }
        if let Some((lx, dy, route)) = placed {
            laid.gutter_overrides.insert(gi.key, (lx, dy));
            let (sx2, y) = (if gi.has_logo { lx + 16.0 } else { lx + 4.0 }, gi.row_y + dy as f64);
            obs.arrows.push(route.as_placed((sx2, y), route.tip()));
            if gi.has_logo { obs.signs.push(SignObstacle::beside_fn(lx, y + 5.0)); }
        } else {
            if let Some(a) = old_arr { obs.arrows.push(a); }
            if let Some(s) = old_sign { obs.signs.push(s); }
        }
    }

    // 2. One deterministic order: priority retries first, then same-row arrows top-to-bottom (shortest span first),
    //    then multi-row (shortest dy, dx first).
    let mut order: Vec<&Between> = between.iter().collect();
    order.sort_by(|a, b| {
        let k = |x: &Between| {
            let pri = !priority_between.contains(&x.key);
            let (dy, dx) = ((x.tail.1 - x.head.1).abs(), (x.tail.0 - x.head.0).abs());
            let same_row = dy < 0.5;
            let self_loop = same_row && dx < 1.0;
            (pri, !same_row, if same_row { x.tail.1.round() as i64 } else { i64::MAX }, self_loop, dy.round() as i64, dx.round() as i64, x.tail.1.round() as i64, x.tail.0.round() as i64, x.head.1.round() as i64, x.head.0.round() as i64, x.key)
        };
        k(a).cmp(&k(b))
    });

    let allow_blanks = !scene.settled;
    let shift_below = |base: &Obstacles, row_y: f64, dy: f64| -> Obstacles {
        let cut = row_y + 1.0;
        let sh = |p: P| if p.1 > cut { (p.0, p.1 + dy) } else { p };
        let sha = |p: P| (p.0, p.1 + dy);
        let shr = |r: Rect| if (r.top + r.bottom) * 0.5 > cut { Rect::new(r.left, r.top + dy, r.right, r.bottom + dy) } else { r };
        // Preserve the true angle of 10 px branch-fork diagonals leaving `row_y` (only the
        // vertical arm below the fork elbow stretches when a blank row is inserted below `row_y`).
        let sh_line = |(a, b): (P, P)| -> (P, P) {
            let (lo, hi) = if a.1 <= b.1 { (a, b) } else { (b, a) };
            if lo.1 <= cut && hi.1 > cut && (lo.0 - hi.0).abs() > 0.5 && hi.1 - lo.1 <= 15.0 {
                (a, b)
            } else if lo.1 > cut && lo.1 <= cut + 14.0 && (lo.0 - hi.0).abs() < 0.5 && hi.1 > cut + 14.0 {
                if a.1 <= b.1 { (a, (b.0, b.1 + dy)) } else { ((a.0, a.1 + dy), b) }
            } else {
                (sh(a), sh(b))
            }
        };
        Obstacles {
            dots: base.dots.iter().map(|&p| sh(p)).collect(),
            hollow_dots: base.hollow_dots.iter().map(|&p| sh(p)).collect(),
            signs: base.signs.iter().map(|s| SignObstacle { area: shr(s.area), beside: s.beside }).collect(),
            lines: base.lines.iter().map(|&seg| sh_line(seg)).collect(),
            brackets: base.brackets.iter().map(|&(a, b)| (sh(a), sh(b))).collect(),
            headers: base.headers.iter().map(|&h| shr(h)).collect(),
            arrows: base.arrows.iter().map(|a| {
                if a.tail_dot.1 > cut && a.head_dot.1 > cut {
                    PlacedArrow::new(a.pieces.iter().map(|&(p, q)| (sha(p), sha(q))).collect(), a.straight.iter().map(|&(p, q)| (sha(p), sha(q))).collect(), a.bends.iter().map(|&p| sha(p)).collect(), [sha(a.head[0]), sha(a.head[1]), sha(a.head[2])], sha(a.tail_dot), sha(a.head_dot))
                } else if a.tail_dot.1 > cut || a.head_dot.1 > cut {
                    PlacedArrow::new(a.pieces.iter().map(|&(p, q)| (sh(p), sh(q))).collect(), a.straight.iter().map(|&(p, q)| (sh(p), sh(q))).collect(), a.bends.iter().map(|&p| sh(p)).collect(), [sh(a.head[0]), sh(a.head[1]), sh(a.head[2])], sh(a.tail_dot), sh(a.head_dot))
                } else { a.clone() }
            }).collect(),
            tick_dots: base.tick_dots.iter().map(|&t| TickSpec { at: sh(t.at), ..t }).collect(),
            live_rows: base.live_rows.iter().map(|&y| if y > cut { y + dy } else { y }).collect(),
            col_xs: base.col_xs.clone(),
            side_dots: base.side_dots.iter().map(|&p| sh(p)).collect(),
            no_hop_dots: base.no_hop_dots.iter().map(|&p| sh(p)).collect(),
        }
    };

    // 2a. Pre-reserve blank rows in one step for genuinely overcrowded rows (Property m).
    if allow_blanks {
        let pre = reserve_crowded_row_blanks(between, beside, &obs);
        for (orig_ry, ex) in pre {
            let shifted_ry = orig_ry as f64 + laid.extra.range(..orig_ry).map(|(_, &e)| e as f64 * ROW).sum::<f64>();
            obs = shift_below(&obs, shifted_ry, ex as f64 * ROW);
            *laid.extra.entry(orig_ry).or_default() += ex;
            laid.room_made += 1;
        }
    }

    let mut total_fault_cost: u64 = 0;
    let mut faulted_sides: BTreeSet<Key> = BTreeSet::new();

    // 2b. Place any priority `Side` items whose dots were sealed on the first pass (total: never omits).
    if !priority_sides.is_empty() {
        let mut pri: Vec<&Side> = beside.iter().filter(|s| priority_sides.contains(&s.key)).collect();
        pri.sort_by(|a, b| a.dot.1.total_cmp(&b.dot.1).then(a.turns.cmp(&b.turns)).then(a.dot.0.total_cmp(&b.dot.0)).then(a.key.cmp(&b.key)));
        for s_orig in pri {
            let dy: f64 = laid.extra.range(..(s_orig.dot.1.round() as i64)).map(|(_, &e)| e as f64 * ROW).sum();
            let s = Side { dot: (s_orig.dot.0, s_orig.dot.1 + dy), ..*s_orig };
            let (sp, extra, fc) = place_side(&s, &obs, allow_blanks, &shift_below);
            if extra > 0 {
                let orig_ry = s_orig.dot.1.round() as i64;
                obs = shift_below(&obs, s.dot.1, extra as f64 * ROW);
                *laid.extra.entry(orig_ry).or_default() += extra;
                laid.room_made += 1;
            }
            if fc > 0 { faulted_sides.insert(s_orig.key); total_fault_cost += fc as u64; }
            if let Some(sg) = sp.sign { obs.signs.push(sg); }
            obs.arrows.push(sp.arrow);
            if let Some(r) = sp.caller { laid.caller_routes.insert(s.key, r); }
            if let Some(lg) = sp.logo { laid.logos.insert(s.key, lg); }
        }
    }

    // 3. Place EVERY Between arrow (coordinated arrivals + departures, bounded candidates, total fallback).
    let arrival_slots = plan_arrivals(between);
    let departure_slots = plan_departures(between);
    let orig_end_dots: Vec<P> = between.iter().flat_map(|b| [b.tail, b.head]).chain(beside.iter().map(|s| s.dot)).collect();
    let mut placed_between: Vec<(Key, Route)> = Vec::with_capacity(order.len());
    let mut faulted_between: BTreeSet<Key> = BTreeSet::new();
    const MAX_MONO_CHECKS: usize = 320;
    const MAX_WRAP_CHECKS: usize = 160;
    for a_orig in &order {
        let shift_of = |orig_y: f64, ex: &BTreeMap<i64, usize>| -> f64 {
            ex.range(..(orig_y.round() as i64)).map(|(_, &e)| e as f64 * ROW).sum()
        };
        let a_cur = Between {
            tail: (a_orig.tail.0, a_orig.tail.1 + shift_of(a_orig.tail.1, &laid.extra)),
            head: (a_orig.head.0, a_orig.head.1 + shift_of(a_orig.head.1, &laid.extra)),
            ..**a_orig
        };
        let pull = if a_cur.tail_is_dot { 5.25 } else { 11.0 };
        let min_len = dist(a_cur.tail, a_cur.head) * 0.025;
        let slot = arrival_slots.get(&a_orig.key).copied().unwrap_or(ArrivalSlot::Auto);
        let crowded_row = (a_orig.tail.1 - a_orig.head.1).abs() < 0.5 && {
            let (lo, hi) = (a_orig.tail.0.min(a_orig.head.0), a_orig.tail.0.max(a_orig.head.0));
            between.iter().filter(|b| (b.tail.1 - a_orig.tail.1).abs() < 0.5 && (b.head.1 - a_orig.tail.1).abs() < 0.5
                && b.tail.0.max(b.head.0) > lo + 1.0 && b.tail.0.min(b.head.0) < hi - 1.0).count() >= 3
        };
        let end_dots: Vec<P> = orig_end_dots.iter().map(|&p| (p.0, p.1 + shift_of(p.1, &laid.extra))).collect();
        let x_range = allowed_x_range(a_cur.tail, a_cur.head, &obs);
        let mut cands = generate_candidates(&a_cur, &obs, allow_blanks, slot, crowded_row, x_range);
        let lb = |c: &Cand| c.extra as f64 * 22.0 + c.bonus + c.corners.len().saturating_sub(2) as f64 * 3.0 + min_len;
        cands.sort_by(|x, y| x.backtrack.cmp(&y.backtrack).then_with(|| lb(x).total_cmp(&lb(y))));

        let planned = departure_slots.get(&a_cur.key)
            .and_then(|&dslot| departure(&a_cur, dslot, &obs, allow_blanks, x_range));
        let has_plan = planned.is_some();
        let mut fb_corners: Vec<Vec<P>> = Vec::with_capacity(48);
        let mut shift_cache: BTreeMap<(i64, usize), Obstacles> = BTreeMap::new();
        let mut best: Option<(f64, Route, usize, Option<i64>)> = None;
        let (mut mono_n, mut wrap_n) = (0usize, 0usize);
        for (idx, c) in planned.into_iter().chain(cands).enumerate() {
            if c.backtrack {
                if best.as_ref().is_some_and(|b| b.0 < TOUR_PENALTY) { break; }
                if wrap_n >= MAX_WRAP_CHECKS { break; }
                wrap_n += 1;
            } else {
                if mono_n >= MAX_MONO_CHECKS { continue; }
                mono_n += 1;
            }
            if best.as_ref().is_some_and(|b| lb(&c) >= b.0) {
                if c.backtrack { break; } else { continue; }
            }
            if c.extra == 0 && fb_corners.len() < 48 { fb_corners.push(c.corners.clone()); }
            let obs_u = if c.extra > 0 {
                let ry = c.blank_row.map_or(a_cur.tail.1.max(a_cur.head.1).round() as i64, |r| r);
                shift_cache.entry((ry, c.extra)).or_insert_with(|| shift_below(&obs, ry as f64, c.extra as f64 * ROW))
            } else { &obs };
            let spec = VerifySpec { gap: a_cur.head_gap, tail_pullback: pull, tail_dot: a_cur.tail, head_dot: a_cur.head, allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: !a_cur.tail_is_dot };
            if let Some(route) = Route::verify(c.corners, obs_u, spec) {
                let sc = score_route(&route, obs_u, &end_dots, c.extra, c.bonus, x_range);
                if best.as_ref().is_none_or(|b| sc < b.0) { best = Some((sc, route, c.extra, c.blank_row)); }
                if idx == 0 && has_plan { break; }
                if !c.backtrack && c.extra == 0 && sc < min_len + 12.0 { break; }
            }
        }
        let clean_route = best.map(|(_, r, e, b)| (r, e, b)).or_else(|| {
            if allow_fan { connect_via_fan(&a_cur, &obs, allow_blanks, x_range, &shift_below) } else { None }
        });
        let route = if let Some((route, extra, blank_y)) = clean_route {
            if extra > 0 {
                let shifted_ry = blank_y.map_or(a_cur.tail.1.max(a_cur.head.1), |r| r as f64);
                let orig_ry = if blank_y.is_some_and(|r| (r as f64 - a_cur.tail.1).abs() < 1.0) { a_orig.tail.1.round() as i64 }
                    else if blank_y.is_some_and(|r| (r as f64 - a_cur.head.1).abs() < 1.0) { a_orig.head.1.round() as i64 }
                    else { a_orig.tail.1.max(a_orig.head.1).round() as i64 };
                obs = shift_below(&obs, shifted_ry, extra as f64 * ROW);
                *laid.extra.entry(orig_ry).or_default() += extra;
                laid.room_made += 1;
            }
            route
        } else {
            // Total minimum-fault fallback (Property l): ALWAYS draws the arrow and requests room if possible.
            faulted_between.insert(a_orig.key);
            if allow_blanks {
                if let Some(cx) = obs.col_xs.iter().copied().find(|&x| x > a_cur.tail.0.min(a_cur.head.0) + 1.0 && x <= a_cur.tail.0.max(a_cur.head.0) + 1.0) {
                    let g = laid.extra_col_gap.entry(cx.round() as i64).or_default();
                    *g = (*g).max(30);
                    laid.room_made += 1;
                }
                let orig_ry = a_orig.tail.1.max(a_orig.head.1).round() as i64;
                obs = shift_below(&obs, a_cur.tail.1.max(a_cur.head.1), 2.0 * ROW);
                *laid.extra.entry(orig_ry).or_default() += 2;
                laid.room_made += 1;
            }
            let spec = VerifySpec { gap: a_cur.head_gap, tail_pullback: pull, tail_dot: a_cur.tail, head_dot: a_cur.head, allow_below_row: None, check_ceiling: true, allow_hops: false, tail_is_sign: !a_cur.tail_is_dot };
            let (fb_route, fc) = Route::best_effort_between(&a_cur, &fb_corners, &obs, spec, x_range, &end_dots);
            total_fault_cost += fc.max(1) as u64;
            fb_route
        };
        obs.arrows.push(route.as_placed(a_cur.tail, a_cur.head));
        placed_between.push((a_orig.key, route));
    }

    // 4. Place EVERY remaining Side item top-to-bottom (total: never omits a sign or CallerL).
    let mut sides: Vec<&Side> = beside.iter().filter(|s| !priority_sides.contains(&s.key)).collect();
    sides.sort_by(|a, b| a.dot.1.total_cmp(&b.dot.1).then(a.turns.cmp(&b.turns)).then(a.dot.0.total_cmp(&b.dot.0)).then(a.key.cmp(&b.key)));
    for s_orig in sides {
        let dy: f64 = laid.extra.range(..(s_orig.dot.1.round() as i64)).map(|(_, &e)| e as f64 * ROW).sum();
        let s = Side { dot: (s_orig.dot.0, s_orig.dot.1 + dy), ..*s_orig };
        let (sp, extra, fc) = place_side(&s, &obs, allow_blanks, &shift_below);
        if extra > 0 {
            let orig_ry = s_orig.dot.1.round() as i64;
            obs = shift_below(&obs, s.dot.1, extra as f64 * ROW);
            *laid.extra.entry(orig_ry).or_default() += extra;
            laid.room_made += 1;
        }
        if fc > 0 {
            faulted_sides.insert(s_orig.key);
            total_fault_cost += fc as u64;
            if allow_blanks && extra == 0 {
                let orig_ry = s_orig.dot.1.round() as i64;
                obs = shift_below(&obs, s.dot.1, ROW);
                *laid.extra.entry(orig_ry).or_default() += 1;
                laid.room_made += 1;
            }
        }
        if let Some(sg) = sp.sign { obs.signs.push(sg); }
        obs.arrows.push(sp.arrow);
        if let Some(r) = sp.caller { laid.caller_routes.insert(s.key, r); }
        if let Some(lg) = sp.logo { laid.logos.insert(s.key, lg); }
    }

    laid.routes = placed_between.into_iter().collect();
    laid.extra.retain(|_, v| *v > 0);
    (laid, faulted_between, faulted_sides, total_fault_cost)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arr(n: usize, tail: P, head: P) -> Between { Between { key: (n, 0), tail, head, tail_is_dot: true, head_gap: 18.0 } }

    #[test]
    fn shortening_the_start_of_a_straight_shaft_keeps_the_size_of_the_head() {
        let start = (180., 125.);
        for end in [(65., 125.), (208., 125.), (211., 157.)] {
            for (pull, gap) in [(5.25, 18.), (5., 12.75)] {
                let spec = VerifySpec { gap, tail_pullback: pull, tail_dot: start, head_dot: end,
                    allow_below_row: None, check_ceiling: true, allow_hops: false, tail_is_sign: false };
                let (route, _) = Route::score_shaft(&[start, end], &Obstacles::default(), spec, None);
                let [a, tip, b] = route.head();
                let base = route.pieces().last().unwrap().1;
                assert!((dist(a, b) - 12.).abs() < 1e-8);
                assert!((dist(base, tip) - 12.75).abs() < 1e-8);
                assert!((dist(tip, end) - (gap - 12.75)).abs() < 1e-8);
            }
        }
    }

    #[test]
    fn shared_departures_keep_every_arrow_in_both_directions() {
        for s in [1., -1.] {
            let tail = (if s > 0. { 140. } else { 630. }, 95.);
            let mut scene = Scene { live_rows: vec![65., 95., 125.], ..Default::default() };
            for col in 1..=10 {
                let x = col as f64 * 70.;
                scene.col_xs.push(x);
                scene.dots.extend([(x, 95.), (x, 125.)]);
                scene.lines.push(((x, 65.), (x, 125.)));
            }
            for n in 4..=7 {
                let mut group = (1..=n).map(|i| arr(i, tail, (tail.0 + s * i as f64 * 70., tail.1))).collect::<Vec<_>>();
                let laid = lay(&scene, &group, &[]);
                assert_eq!(laid.routes.len(), n);
                let mut settled = scene.clone();
                let dy = laid.extra.values().sum::<usize>() as f64 * ROW;
                settled.settled = true;
                settled.live_rows[2] += dy;
                for d in &mut settled.dots { if d.1 > tail.1 { d.1 += dy; } }
                for (_, end) in &mut settled.lines { end.1 += dy; }
                group.reverse();
                let result = lay(&settled, &group, &[]);
                assert_eq!(result.routes.len(), n);
                for a in &group {
                    let route = &result.routes[&a.key];
                    assert!(dist(route.tip(), a.head) < AT_DOT);
                }
            }
        }
    }

    #[test]
    fn opposite_rays_leave_space_for_another_line_and_for_signs() {
        for s in [1., -1.] {
            let t = (if s > 0. { 80. } else { 350. }, 215.);
            let a = (t.0 + s * 110., t.1);
            let b = (a.0 + s * 75., t.1);
            let mut scene = Scene {
                dots: vec![t, a, b], raised_calls: vec![a],
                col_xs: vec![t.0, a.0, b.0], live_rows: vec![185., 215., 245.],
                lines: vec![((t.0, 155.), (t.0, 305.)), (t, (t.0 + 25. * s, 225.))],
                ..Default::default()
            };
            scene.col_xs.sort_by(f64::total_cmp);
            let arrows = (0..8).map(|i| arr(i, t, if i % 2 == 0 { a } else { b })).collect::<Vec<_>>();
            let laid = lay(&scene, &arrows, &[]);
            assert_eq!(laid.routes.len(), arrows.len());
            assert_eq!(laid.raised_call_pos.len(), 1);
            for ar in arrows { assert!(dist(laid.routes[&ar.key].tip(), ar.head) < AT_DOT); }
        }
    }

    #[test]
    fn crowded_one_line_never_omits_and_finishes_fast_properties_l_and_m() {
        let y = 125.0;
        let mut scene = Scene { live_rows: vec![95.0, y, 155.0], settled: true, ..Default::default() };
        for c in 1..=14 {
            let x = c as f64 * 60.0;
            scene.col_xs.push(x);
            scene.dots.push((x, y));
            scene.lines.push(((x, 65.0), (x, 185.0)));
        }
        let between: Vec<Between> = (0..12).map(|i| arr(i, (120.0, y), (180.0 + (i % 10) as f64 * 60.0, y))).collect();
        let mut beside: Vec<Side> = (0..6).map(|i| Side {
            key: (100 + i, 0), dot: (180.0, y), turns: false, prefer_right: true, incoming: true, base_ext: 20.0, head_gap: 18.0,
        }).collect();
        beside.extend((0..4).map(|i| Side {
            key: (200 + i, 0), dot: (240.0, y), turns: true, prefer_right: true, incoming: false, base_ext: 0.0, head_gap: 18.0,
        }));
        let t0 = std::time::Instant::now();
        let laid = lay(&scene, &between, &beside);
        let elapsed_ms = t0.elapsed().as_millis();
        assert_eq!(laid.routes.len(), between.len(), "Property l: no Between arrow may ever be omitted");
        assert_eq!(laid.logos.len(), 6, "Property l: no Logo sign may ever be omitted");
        assert_eq!(laid.caller_routes.len(), 4, "Property l: no CallerL arrow may ever be omitted");
        assert!(elapsed_ms < 1500, "Property m: crowded one-line scene took {elapsed_ms} ms");
    }

    #[test]
    fn two_arrows_between_two_dots_take_two_tracks() {
        let scene = Scene { dots: vec![(100.0, 65.0), (200.0, 65.0)], ..Default::default() };
        let laid = lay(&scene, &[arr(1, (100.0, 65.0), (200.0, 65.0)), arr(2, (200.0, 65.0), (100.0, 65.0))], &[]);
        assert_eq!(laid.routes[&(1, 0)].bends, []);
        let (left, right) = ((100., 65.), (200., 65.));
        let prior = laid.routes[&(1, 0)].as_placed(left, right);
        let mut obs = Obstacles { dots: scene.dots, ..Default::default() };
        let spec = VerifySpec {
            gap: 18., tail_pullback: 5.25, tail_dot: right, head_dot: left,
            allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false,
        };
        let old = vec![right, (180., 80.), (120., 80.), left];
        let candidate = Route::verify(old.clone(), &obs, spec).unwrap();
        // The old track is clear on its own. With the first arrow
        // present its return head comes within 3.30 px of that shaft.
        assert_eq!(prior.straight, [((105.25, 65.), (182., 65.))]);
        let clearance = tri_seg_dist(candidate.head, prior.straight[0]);
        assert!((clearance - 3.297266).abs() < 1e-6, "{clearance}");
        assert!(clearance < SHAFT_HEAD_MIN);
        let return_head = laid.routes[&(2, 0)].head;
        let new_clearance = tri_seg_dist(return_head, prior.straight[0]);
        assert!((new_clearance - 4.600283).abs() < 1e-6, "{new_clearance}");
        assert!(new_clearance >= SHAFT_HEAD_MIN);
        obs.arrows.push(prior);
        assert!(Route::verify(old, &obs, spec).is_none());
        assert_eq!(laid.routes[&(2, 0)].bends, [(184.446, 85.2), (115.8, 85.2)]);
        let bends = &laid.routes[&(2, 0)].bends;
        assert!(Route::verify(vec![right, bends[0], bends[1], left], &obs, spec).is_some());
        assert_eq!(laid.routes[&(1, 0)].pieces().len(), 1);
        assert_eq!(laid.routes[&(2, 0)].pieces().len(), 3);
        assert!(laid.extra.is_empty());
    }

    #[test]
    fn the_wide_one_runs_around_the_narrow_one() {
        let dots = vec![(100.0, 65.0), (200.0, 65.0), (300.0, 65.0), (400.0, 65.0)];
        let laid = lay(&Scene { dots, ..Default::default() }, &[arr(1, (100.0, 65.0), (400.0, 65.0)), arr(2, (300.0, 65.0), (200.0, 65.0))], &[]);
        assert_eq!(laid.routes[&(2, 0)].pieces().len(), 1);
        assert_eq!(laid.routes[&(1, 0)].pieces().len(), 3);
    }

    #[test]
    fn a_blank_row_is_asked_for_only_where_every_track_is_taken() {
        let dots: Vec<P> = [65.0, 35.0, 95.0].into_iter().flat_map(|y| [100.0, 200.0, 300.0].map(|x| (x, y))).collect();
        let many: Vec<Between> = (0..4).map(|n| arr(n, (100.0, 65.0), (300.0, 65.0))).collect();
        let laid = lay(&Scene { dots, live_rows: vec![35.,65.,95.], ..Default::default() }, &many, &[]);
        assert_eq!(laid.extra.keys().copied().collect::<Vec<_>>(), [65]);
        let ys: std::collections::BTreeSet<i64> = laid.routes.values().map(|r| r.pieces()[0].1.1 as i64).collect();
        assert_eq!(ys.len(), 4);
    }

    #[test]
    fn three_give_way_together_where_two_cross() {
        // (`match (&left, &right) { (Some(a), Some(b)) .. }`: two lent on one
        // row to names on the next, and given back there.)
        let (l, r, a, b) = (100.0, 200.0, 400.0, 500.0);
        let dots = vec![(l, 65.0), (r, 65.0), (l, 95.0), (r, 95.0), (a, 95.0), (b, 95.0)];
        let all = [arr(1, (l, 65.0), (a, 95.0)), arr(2, (r, 65.0), (b, 95.0)), arr(3, (a, 95.0), (l, 95.0)), arr(4, (b, 95.0), (r, 95.0))];
        let laid = lay(&Scene { dots, ..Default::default() }, &all, &[]);
        assert_eq!(laid.routes.len(), 4);
        let routes: Vec<&Route> = laid.routes.values().collect();
        for (i, a) in routes.iter().enumerate() {
            for b in &routes[..i] {
                assert!(!a.pieces().iter().any(|&p| b.pieces().iter().any(|&q| cross(p, q))),
                        "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_result_going_back_up_leaves_room_for_earlier_operands() {
        let dot = (200.0, 155.0);
        for dx in [-100.0, 100.0] {
            for dy in [30.0, 60.0] {
                let ends = [(dot, (dot.0 + dx, dot.1 + dy)), (dot, (dot.0 + dx, dot.1 + 2.0 * dy))];
                let x = place_apart_sign(dot, dot.1 + 3.0 * dy, &[], &[dot], &[], &[], &[], false, &ends);
                assert!((x - dot.0) * dx < 0.0);
            }
        }
    }

    #[test]
    fn a_sign_goes_to_the_free_side() {
        let scene = Scene { dots: vec![(100.0, 65.0), (200.0, 65.0)], ..Default::default() };
        let side = Side { key: (9, 0), dot: (100.0, 65.0), turns: false, prefer_right: true, incoming: true, base_ext: 20.0, head_gap: 18.0 };
        let laid = lay(&scene, &[arr(1, (100.0, 65.0), (200.0, 65.0))], &[side]);
        let sign = &laid.logos[&(9, 0)];
        assert!(sign.x < 100.);
        assert_eq!(sign.y_base, 70.);
    }

    #[test]
    fn two_arrows_of_one_dot_do_not_leave_on_top_of_each_other() {
        // (`let back = secret.map(|c| shift(c, 23));`: `c` comes from the
        // caller and goes into a call, beside the sign of what `back` gets.)
        let scene = Scene { dots: vec![(284.0, 665.0), (354.0, 665.0)], fixed_signs: vec![SignObstacle {area: Rect::new(359.0, 653.0, 385.0, 669.0), beside: true}], ..Default::default() };
        let back = Side { key: (1, 0), dot: (284.0, 665.0), turns: false, prefer_right: true, incoming: true, base_ext: 20.0, head_gap: 18.0 };
        let c = Side { key: (2, 0), dot: (354.0, 665.0), turns: false, prefer_right: false, incoming: true, base_ext: 20.0, head_gap: 18.0 };
        let laid = lay(&scene, &[], &[back, c]);
        let (a,b) = (&laid.logos[&(1, 0)], &laid.logos[&(2, 0)]);
        assert!(a.x > 284. && b.x < 354.);
        assert_eq!((a.y_base, b.y_base), (670.,670.));
    }

    #[test]
    fn steep_departure_at_own_column_rejected_property_a() {
        let obs = Obstacles { dots: vec![(100.0, 65.0), (200.0, 215.0)], lines: vec![((100.0, 65.0), (100.0, 245.0))], ..Default::default() };
        let spec = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (100.0, 65.0), head_dot: (200.0, 215.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        assert!(Route::verify(vec![(100.0, 65.0), (120.0, 215.0), (200.0, 215.0)], &obs, spec).is_none());
        assert!(Route::verify(vec![(100.0, 65.0), (126.0, 65.0), (126.0, 215.0), (200.0, 215.0)], &obs, spec).is_some());
    }

    #[test]
    fn parallel_shafts_keep_full_shaft_width_gap_property_b() {
        let mut obs = Obstacles { dots: vec![(100.0, 65.0), (300.0, 65.0), (140.0, 65.0), (260.0, 65.0)], ..Default::default() };
        let s1 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (140.0, 65.0), head_dot: (260.0, 65.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        let r1 = Route::verify(vec![(140.0, 65.0), (160.0, 80.0), (240.0, 80.0), (260.0, 65.0)], &obs, s1).unwrap();
        obs.arrows.push(r1.as_placed((140.0, 65.0), (260.0, 65.0)));
        let s2 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (100.0, 65.0), head_dot: (300.0, 65.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        // 7 px parallel gap (< 10 px) must be rejected; 15 px parallel gap must pass!
        assert!(Route::verify(vec![(100.0, 65.0), (120.0, 87.0), (280.0, 87.0), (300.0, 65.0)], &obs, s2).is_none());
        assert!(Route::verify(vec![(100.0, 65.0), (120.0, 95.0), (280.0, 95.0), (300.0, 65.0)], &obs, s2).is_some());
    }

    #[test]
    fn four_heads_at_one_dot_separate_property_c() {
        let dots = vec![(80.0, 65.0), (160.0, 65.0), (240.0, 65.0), (320.0, 65.0), (420.0, 65.0)];
        let scene = Scene { dots: dots.clone(), live_rows: vec![65.0], col_xs: vec![80.0, 160.0, 240.0, 320.0, 420.0], ..Default::default() };
        let arrows: Vec<Between> = (0..4).map(|i| arr(i, dots[i], dots[4])).collect();
        let laid = lay(&scene, &arrows, &[]);
        assert_eq!(laid.routes.len(), 4);
        let heads: Vec<[P; 3]> = laid.routes.values().map(Route::head).collect();
        for i in 0..4 { for j in (i + 1)..4 { assert!(tri_overlap_area(heads[i], heads[j]) <= HEAD_OVERLAP_MAX); } }
    }

    #[test]
    fn column_names_clear_both_kinds_of_function_sign() {
        let lower = Rect::label(80.0, 95.0, 24.0);
        let upper = Rect::label(80.0, 35.0, 24.0);
        let obs = Obstacles { headers: vec![upper, lower], ..Default::default() };
        let dot = (94.0, 65.0);
        assert!(!verify_raised_call((80.0, 79.0), dot, &obs));
        let (x, y) = place_raised_call(dot, &obs, &[]);
        assert!(!SignObstacle::on_call(x, y).covers_name(&obs.headers));
        assert!(!verify_logo_sign(SignObstacle::beside_fn(77.0, 55.0), dot, &obs));
        assert!(verify_logo_sign(SignObstacle::beside_fn(116.0, 55.0), dot, &obs));
    }

    #[test]
    fn margin_to_signs_and_headers_enforced_property_d() {
        let obs = Obstacles {
            dots: vec![(100.0, 65.0), (300.0, 65.0)],
            signs: vec![SignObstacle::beside_fn(195.0, 81.0)],
            headers: vec![Rect::new(180.0, 40.0, 220.0, 52.0)],
            ..Default::default()
        };
        let spec = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (100.0, 65.0), head_dot: (300.0, 65.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        assert!(Route::verify(vec![(100.0, 65.0), (300.0, 65.0)], &obs, spec).is_none());
        assert!(Route::verify(vec![(100.0, 65.0), (120.0, 55.0), (280.0, 55.0), (300.0, 65.0)], &obs, spec).is_none());
    }

    #[test]
    fn bend_on_shaft_and_shallow_crossing_rejected_property_f() {
        let mut obs = Obstacles { dots: vec![(80.0, 95.0), (320.0, 95.0), (160.0, 65.0), (260.0, 155.0)], ..Default::default() };
        let s1 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (80.0, 95.0), head_dot: (320.0, 95.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        let r1 = Route::verify(vec![(80.0, 95.0), (320.0, 95.0)], &obs, s1).unwrap();
        obs.arrows.push(r1.as_placed((80.0, 95.0), (320.0, 95.0)));
        let s2 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (160.0, 65.0), head_dot: (260.0, 155.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        // Bend sitting right on r1's shaft (y = 95) must be rejected!
        assert!(Route::verify(vec![(160.0, 65.0), (185.0, 95.0), (185.0, 155.0), (260.0, 155.0)], &obs, s2).is_none());
        // Straight 90° crossing well clear of bends must pass!
        assert!(Route::verify(vec![(160.0, 65.0), (185.0, 65.0), (185.0, 155.0), (260.0, 155.0)], &obs, s2).is_some());
    }

    #[test]
    fn shaft_over_head_and_touching_heads_rejected_property_g() {
        let mut obs = Obstacles { dots: vec![(80.0, 95.0), (220.0, 95.0), (100.0, 155.0)], ..Default::default() };
        let s1 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (80.0, 95.0), head_dot: (220.0, 95.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        let r1 = Route::verify(vec![(80.0, 95.0), (220.0, 95.0)], &obs, s1).unwrap();
        obs.arrows.push(r1.as_placed((80.0, 95.0), (220.0, 95.0)));
        // A vertical shaft climbing through r1's head triangle at x = 208 must be rejected!
        let s2 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (100.0, 155.0), head_dot: (220.0, 95.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        assert!(Route::verify(vec![(100.0, 155.0), (208.0, 155.0), (208.0, 75.0), (220.0, 95.0)], &obs, s2).is_none());
        // A second arrow arriving at 36.87° (LEG=20, touching corner-to-corner) must be rejected;
        // 52.9° at WIDE_TRACK=20.5, WIDE_LEG=15.5 (7.7 px straight shaft behind head!) must pass!
        let s3 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (80.0, 95.0), head_dot: (220.0, 95.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        assert!(Route::verify(vec![(80.0, 95.0), (100.0, 110.0), (200.0, 110.0), (220.0, 95.0)], &obs, s3).is_none());
        assert!(Route::verify(vec![(80.0, 95.0), (95.5, 115.5), (204.5, 115.5), (220.0, 95.0)], &obs, s3).is_some());
    }

    #[test]
    fn short_end_piece_behind_head_or_tail_rejected_property_i() {
        let obs = Obstacles { dots: vec![(80.0, 95.0), (220.0, 95.0)], ..Default::default() };
        let spec = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (80.0, 95.0), head_dot: (220.0, 95.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        // Old (15, 11.5) leaves only 0.9 px straight shaft behind head base — must be rejected!
        assert!(Route::verify(vec![(80.0, 95.0), (91.5, 110.0), (208.5, 110.0), (220.0, 95.0)], &obs, spec).is_none());
        // Calm 45° (17.5, 17.5) leaves 6.75 px straight shaft behind head — must pass!
        assert!(Route::verify(vec![(80.0, 95.0), (97.5, 112.5), (202.5, 112.5), (220.0, 95.0)], &obs, spec).is_some());
        // Squashed tail bend (only 3.75 px from tail dot) — must be rejected!
        assert!(Route::verify(vec![(80.0, 95.0), (89.0, 95.0), (89.0, 115.0), (205.0, 115.0), (220.0, 95.0)], &obs, spec).is_none());
    }

    #[test]
    fn raised_call_sign_clears_own_dot_and_dot_above_property_k() {
        let scene = Scene {
            dots: vec![(100.0, 65.0), (100.0, 95.0), (180.0, 95.0)],
            hollow_dots: vec![(100.0, 95.0)],
            raised_calls: vec![(100.0, 95.0), (180.0, 95.0)],
            headers: vec![Rect::new(90.0, 27.0, 110.0, 43.0), Rect::new(170.0, 27.0, 190.0, 43.0)],
            lines: vec![((100.0, 65.0), (100.0, 125.0))],
            live_rows: vec![65.0, 95.0],
            col_xs: vec![100.0, 180.0],
            ..Default::default()
        };
        let laid = lay(&scene, &[], &[]);
        // (180, 95) has no dot above -> placed straight above at (180, 77), 8.5 px clear of its dot!
        assert_eq!(laid.raised_call_pos[&(180, 95)], (180, 77));
        // (100, 95) has a dot directly above at (100, 65) -> placed cleanly clear of BOTH dots!
        let pos = laid.raised_call_pos[&(100, 95)];
        let area = SignObstacle::on_call(pos.0 as f64, pos.1 as f64).area;
        assert!(area.off_seg(((100.0, 95.0), (100.0, 95.0))) >= SIGN_HOLLOW_DOT_MIN);
        assert!(area.off_seg(((100.0, 65.0), (100.0, 65.0))) >= SIGN_DOT_MIN);
    }

    #[test]
    fn prefers_blank_rows_over_page_tour_property_j() {
        // Columns at 80, 160, 240, 320, 400; arrow between 80 and 160 must stay <= 240 (one gap right of 160).
        let cols = vec![80.0, 160.0, 240.0, 320.0, 400.0];
        let dots = vec![(80.0, 65.0), (160.0, 65.0), (80.0, 125.0), (160.0, 95.0), (240.0, 95.0), (320.0, 95.0), (400.0, 95.0)];
        let scene = Scene { dots, live_rows: vec![65.0, 95.0, 125.0], col_xs: cols, ..Default::default() };
        let arrows = vec![
            arr(1, (160.0, 95.0), (80.0, 125.0)),
            arr(2, (160.0, 65.0), (80.0, 125.0)),
            arr(3, (240.0, 95.0), (80.0, 125.0)),
            arr(4, (160.0, 65.0), (80.0, 125.0)),
        ];
        let laid = lay(&scene, &arrows, &[]);
        assert_eq!(laid.routes.len(), 4);
        for (k, r) in &laid.routes {
            if k.0 != 3 {
                for &(a, b) in r.pieces() { assert!(a.0 <= 242.0 && b.0 <= 242.0, "arrow {k:?} toured past col 240: {a:?}->{b:?}"); }
            }
        }
    }

    #[test]
    fn six_arrivals_at_one_dot_nest_cleanly_property_g_and_h() {
        let dots = vec![(60.0, 65.0), (120.0, 65.0), (180.0, 65.0), (240.0, 65.0), (300.0, 65.0), (360.0, 65.0), (440.0, 65.0)];
        let lines: Vec<(P, P)> = dots.iter().map(|&(x, y)| ((x, y), (x, y + 90.0))).collect();
        let scene = Scene { dots: dots.clone(), lines, live_rows: vec![65.0], col_xs: dots.iter().map(|p| p.0).collect(), ..Default::default() };
        let arrows: Vec<Between> = (0..6).map(|i| arr(i, dots[i], dots[6])).collect();
        let laid = lay(&scene, &arrows, &[]);
        assert_eq!(laid.routes.len(), 6);
        let rs: Vec<&Route> = laid.routes.values().collect();
        for i in 0..6 {
            for j in 0..6 {
                if i == j { continue; }
                assert!(tri_tri_dist(rs[i].head(), rs[j].head()) >= HEAD_HEAD_MIN - 0.05);
                for &seg in rs[i].pieces() { assert!(tri_seg_dist(rs[j].head(), seg) >= SHAFT_HEAD_MIN - 0.05); }
            }
        }
    }

    #[test]
    fn prefers_making_room_over_wide_column_detour() {
        let dots = vec![(100.0, 65.0), (300.0, 65.0), (100.0, 95.0), (300.0, 95.0)];
        let lines = vec![((100.0, 65.0), (100.0, 125.0)), ((300.0, 65.0), (300.0, 125.0))];
        let scene = Scene { dots, lines, live_rows: vec![65.0, 95.0], col_xs: vec![100.0, 300.0], ..Default::default() };
        let arrows = vec![arr(1, (100.0, 65.0), (300.0, 65.0)), arr(2, (300.0, 65.0), (100.0, 65.0)), arr(3, (100.0, 65.0), (300.0, 65.0))];
        let laid = lay(&scene, &arrows, &[]);
        assert_eq!(laid.routes.len(), 3);
        // None of the 3 arrows should wrap outside [100, 300] when clean tracks/room exist!
        for r in laid.routes.values() {
            for &(a, b) in r.pieces() { assert!(a.0 >= 94.0 && a.0 <= 306.0 && b.0 >= 94.0 && b.0 <= 306.0, "unexpected detour: {a:?}->{b:?}"); }
        }
    }

    #[test]
    fn hop_picks_side_away_from_head_and_rejects_head_collision() {
        // Dot at (200, 125) receives an arrow arriving from above-left (-52.4° with >= 6.6 px straight shaft).
        // A straight arrow from (100, 125) to (300, 125) should hop UNDER (200, 125), away from the head!
        let mut obs = Obstacles { dots: vec![(100.0, 125.0), (200.0, 125.0), (300.0, 125.0)], live_rows: vec![125.0], col_xs: vec![100.0, 200.0, 300.0], ..Default::default() };
        let s1 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (100.0, 125.0), head_dot: (200.0, 125.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        let r1 = Route::verify(vec![(100.0, 125.0), (115.5, 104.5), (184.5, 104.5), (200.0, 125.0)], &obs, s1).expect("upper arch");
        obs.arrows.push(r1.as_placed((100.0, 125.0), (200.0, 125.0)));
        let s2 = VerifySpec { gap: 18.0, tail_pullback: 5.25, tail_dot: (100.0, 125.0), head_dot: (300.0, 125.0), allow_below_row: None, check_ceiling: true, allow_hops: true, tail_is_sign: false };
        let r2 = Route::verify(vec![(100.0, 125.0), (300.0, 125.0)], &obs, s2).expect("straight arrow with downward hop");
        assert_eq!(r2.hops().len(), 1);
        assert!(!r2.hops()[0].1, "hop must go UNDER (200, 125), away from upper-left arrowhead");
    }

    #[test]
    fn random_obstacles_routes_are_always_clean_and_deterministic() {
        let mut seed = 0x517cc1b727220a95_u64;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        for _ in 0..80 {
            let cols = [80.0, 180.0, 280.0, 380.0];
            let rows = [65.0, 95.0, 125.0, 155.0];
            let mut dots = Vec::new();
            let mut lines = Vec::new();
            for &x in &cols {
                lines.push(((x, 65.0), (x, 185.0)));
                for &y in &rows { dots.push((x, y)); }
            }
            let mut signs = Vec::new();
            for _ in 0..3 { signs.push(SignObstacle::beside_fn(cols[(next() % 4) as usize] + 22.0, rows[(next() % 4) as usize] + 5.0)); }
            let mut arrows = Vec::new();
            for k in 0..4 {
                let c1 = (next() % 4) as usize;
                let mut c2 = (next() % 4) as usize;
                if c1 == c2 { c2 = (c2 + 1) % 4; }
                let r1 = (next() % 3) as usize;
                let r2 = if next() % 2 == 0 { r1 } else { (r1 + 1) % 4 };
                arrows.push(arr(k, (cols[c1], rows[r1]), (cols[c2], rows[r2])));
            }
            let scene = Scene { dots, call_signs: signs, lines, live_rows: rows.to_vec(), col_xs: cols.to_vec(), ..Default::default() };
            let a = lay(&scene, &arrows, &[]);
            let b = lay(&scene, &arrows, &[]);
            assert_eq!(a.routes.len(), b.routes.len());
            for (k, r1) in &a.routes { assert_eq!(r1.path(), b.routes[k].path()); }
        }
    }
}
