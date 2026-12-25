//! Arrows, call signs, names and ticks: are they whole, does one hide or
//! touch another, and does every value that goes somewhere have one?

use super::read::{far, gap, off, pieces, Arrow, Page, Said, Sign, Xy};
use super::{found, Found, Program, Rule};
use std::collections::{BTreeMap, BTreeSet};

/// An arrow's end stands this close to the middle of its dot.
pub const AT_DOT: f64 = 9.0;

pub const RULES: &[Rule] = &[
    Rule { name: "arrow-end-loose", says: "an arrow starts or ends at no dot and no call sign", look: arrow_end_loose },
    Rule { name: "arrow-through-dot", says: "an arrow runs through a dot it has nothing to do with", look: arrow_through_dot },
    Rule { name: "arrow-over-sign", says: "an arrow runs over a call sign", look: arrow_over_sign },
    Rule { name: "arrow-along-line", says: "an arrow runs along a column's line", look: arrow_along_line },
    Rule { name: "arrow-steep-at-dot", says: "an arrow leaves or reaches a dot at less than 25° to a line at that dot", look: arrow_steep_at_dot },
    Rule { name: "arrow-in-later-row", says: "an arrow's bend reaches down to a row that isn't its own", look: arrow_in_later_row },
    Rule { name: "arrows-on-one-shaft", says: "two arrows run on one shaft", look: arrows_on_one_shaft },
    Rule { name: "arrows-too-close", says: "two shafts run side by side without a shaft width of background between them", look: arrows_too_close },
    Rule { name: "arrow-heads-overlap", says: "two arrowheads overlap or crowd at one dot", look: arrow_heads_overlap },
    Rule { name: "arrow-too-close-to-mark", says: "an arrow's shaft or head lacks a clear margin to a sign, dot, tick or header", look: arrow_too_close_to_mark },
    Rule { name: "arrow-bend-on-shaft", says: "an arrow bends or ends on another's shaft, or crosses it at a shallow angle", look: arrow_bend_on_shaft },
    Rule { name: "arrow-over-head", says: "a shaft runs over another arrow's head, or two arrowheads touch without clear background", look: arrow_over_head },
    Rule { name: "arrow-backtracks", says: "an arrow goes back in a direction it has already gone", look: arrow_backtracks },
    Rule { name: "arrow-short-end-piece", says: "a bent arrow has less than 6 px of straight shaft beside its head or tail, or a bend reaches beside the head", look: arrow_short_end_piece },
    Rule { name: "arrow-tour", says: "an arrow leaves the columns between its two ends plus one gap on each side", look: arrow_tour },
    Rule { name: "arrows-read-as-one", says: "one arrow goes on where another ends, with nothing between them", look: arrows_read_as_one },
    Rule { name: "tick-in-the-way", says: "a tick touches an arrow, a call sign or another column", look: tick_in_the_way },
    Rule { name: "sign-covered", says: "a call sign lies on a line, a dot, a bracket or another sign, or lacks clear background to a dot", look: sign_covered },
    Rule { name: "names-overlap", says: "a column's name touches another name or a call sign", look: names_overlap },
    Rule { name: "move-unsaid", says: "a value moves away, and no arrow or call sign says where", look: |p| nothing_said(p, MOVES) },
    Rule { name: "borrow-unsaid", says: "a value is lent, and no arrow or call sign says to whom", look: |p| nothing_said(p, BORROWS) },
];

/// `a` on the page, away from the shape's own edge.
fn ink(s: &Sign) -> super::read::Area { if s.beside { s.area.shrunk(2.0, 3.0) } else { s.area.shrunk(1.0, 2.0) } }

fn ends(a: &Arrow) -> Vec<Xy> { std::iter::once(a.tail()).chain(a.tips.iter().copied()).collect() }

/// The arrow ends at the sign: at its height, or right above or below it.
fn at_sign(s: &Sign, p: Xy) -> bool {
    let (a, m) = (&s.area, s.area.middle());
    a.off((p, p)) < 9.0 && ((p.1 - m.1).abs() <= 8.5 || (a.left - 2.0..=a.right + 2.0).contains(&p.0))
}

/// A dot or a call sign is there.
pub fn held(page: &Page, e: Xy) -> bool { page.dots.iter().any(|d| far(d.at, e) <= AT_DOT) || page.signs.iter().any(|s| at_sign(s, e)) }

fn arrow_end_loose(p: &Program) -> Vec<Found> {
    let page = &p.page;
    page.arrows.iter().flat_map(|a| {
        // (To and from the caller, an arrow leaves the figure.)
        let caller = a.said.id.contains("caller");
        ends(a).into_iter().enumerate().filter(move |(_, e)| !caller && !held(page, *e))
            .map(|(i, e)| found(&a.said.id, format!("its {} at {e:?}", if i == 0 { "tail" } else { "tip" }))).collect::<Vec<_>>()
    }).collect()
}

fn arrow_through_dot(p: &Program) -> Vec<Found> {
    p.page.arrows.iter().flat_map(|a| {
        let own = ends(a);
        p.page.dots.iter().filter(move |d| own.iter().all(|e| far(*e, d.at) >= 12.0)).filter(|d| a.shaft.iter().any(|s| off(d.at, *s) < 6.5))
            .map(|d| found(&a.said.id, format!("through {}", d.said.id))).collect::<Vec<_>>()
    }).collect()
}

fn arrow_over_sign(p: &Program) -> Vec<Found> {
    p.page.arrows.iter().flat_map(|a| {
        let own = ends(a);
        p.page.signs.iter().filter(|s| if s.beside { a.shaft.iter().any(|x| ink(s).off(*x) < 2.0) } else {
            own.iter().all(|e| far(*e, s.area.middle()) >= 12.0) && a.shaft.iter().any(|x| off(s.area.middle(), *x) < 8.0)
        }).map(|s| found(&a.said.id, format!("over {}", s.said.id))).collect::<Vec<_>>()
    }).collect()
}

fn part(s: (Xy, Xy), f: f64) -> Xy { (s.0.0 + (s.1.0 - s.0.0) * f, s.0.1 + (s.1.1 - s.0.1) * f) }

fn arrow_along_line(p: &Program) -> Vec<Found> {
    // An arrow runs along a line when a nearly parallel piece (within 20°)
    // stays within `CLOSE` of a stroke piece for more than `4 * CLOSE` (14 px).
    const CLOSE: f64 = 3.5;
    // Keep the original 17 samples too. On a long stroke they can
    // disagree with the fine scan. Count either kind of objection.
    let samples = |s: (Xy, Xy), t: (Xy, Xy)| (0..=16).filter(|k| off(part(s, f64::from(*k) / 16.0), t) < CLOSE).count() as f64 / 16.0 * far(s.0, s.1);
    const COS_MAX_ANGLE: f64 = 0.9397; // cos(20°)
    let parallel = |s: (Xy, Xy), t: (Xy, Xy)| {
        let (ls, lt) = (far(s.0, s.1), far(t.0, t.1));
        if ls < 1e-6 || lt < 1e-6 { return false }
        let dot = (s.1.0 - s.0.0) * (t.1.0 - t.0.0) + (s.1.1 - s.0.1) * (t.1.1 - t.0.1);
        dot.abs() / (ls * lt) >= COS_MAX_ANGLE
    };
    let along = |s: (Xy, Xy), t: (Xy, Xy)| {
        let len = far(s.0, s.1);
        let steps = len.ceil().max(1.0) as usize;
        let step = len / steps as f64;
        (0..steps).filter(|&k| off(part(s, (k as f64 + 0.5) / steps as f64), t) < CLOSE).count() as f64 * step
    };
    p.page.arrows.iter().filter_map(|a| {
        let s = p.page.strokes.iter().find(|s| a.shaft.iter().filter(|x| (x.0.1 - x.1.1).abs() >= 1.0)
            .any(|x| pieces(&s.points).filter(|y| gap(*x, *y) < CLOSE).any(|y| {
                samples(*x, y) > 4.0 * CLOSE || (parallel(*x, y) && along(*x, y) > 4.0 * CLOSE)
            })))?;
        Some(found(&a.said.id, format!("along {}", s.said.id)))
    }).collect()
}

fn unit(a: Xy, b: Xy) -> Option<Xy> {
    let l = far(a, b);
    (l > 1e-6).then(|| ((b.0 - a.0) / l, (b.1 - a.1) / l))
}

/// Sample an arrow's straight pieces plus any semicircular hop arches as short segments.
fn arrow_pieces(a: &Arrow) -> Vec<(Xy, Xy)> {
    let mut out = a.shaft.clone();
    for &(from, to, r, sweep) in &a.arches {
        let mid = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        let rad = r.max(far(from, to) / 2.0);
        let right = to.0 >= from.0;
        let up = right == sweep;
        let steps = 8usize;
        let mut prev = from;
        for k in 1..=steps {
            let t = k as f64 / steps as f64;
            let ang = if right { std::f64::consts::PI * (1.0 - t) } else { std::f64::consts::PI * t };
            let next = (mid.0 + rad * ang.cos(), mid.1 + if up { -rad * ang.sin() } else { rad * ang.sin() });
            out.push((prev, next));
            prev = next;
        }
    }
    out
}

/// Property (a): an arrow leaves and reaches a dot at >= 25° to every stroke meeting that dot.
fn arrow_steep_at_dot(p: &Program) -> Vec<Found> {
    const COS_25: f64 = 0.906_307_8; // cos(25°)
    let page = &p.page;
    let mut out = Vec::new();
    for a in &page.arrows {
        let mut checks: Vec<(&'static str, Xy, Xy)> = Vec::new();
        if let Some(&(p0, p1)) = a.shaft.first() {
            if let Some(dir) = unit(p0, p1) {
                checks.push(("leaves", p0, dir));
            }
        }
        for &[b0, tip, b1] in &a.heads {
            let mid = ((b0.0 + b1.0) / 2.0, (b0.1 + b1.1) / 2.0);
            if let Some(dir) = unit(tip, mid) {
                checks.push(("reaches", tip, dir));
            }
        }
        'arrow: for (verb, end, dir) in checks {
            for d in page.dots.iter().filter(|d| far(d.at, end) <= AT_DOT) {
                for s in &page.strokes {
                    for (u, v) in pieces(&s.points) {
                        if far(u, v) < 4.0 { continue; }
                        let mut rays = Vec::new();
                        if far(u, d.at) < 8.0 {
                            if let Some(r) = unit(u, v) { rays.push(r); }
                        } else if far(v, d.at) < 8.0 {
                            if let Some(r) = unit(v, u) { rays.push(r); }
                        } else if off(d.at, (u, v)) < 2.0 {
                            if far(d.at, v) > 4.0 { if let Some(r) = unit(u, v) { rays.push(r); } }
                            if far(d.at, u) > 4.0 { if let Some(r) = unit(v, u) { rays.push(r); } }
                        }
                        for r in rays {
                            let c = dir.0 * r.0 + dir.1 * r.1;
                            if c > COS_25 {
                                let deg = c.clamp(-1.0, 1.0).acos().to_degrees();
                                out.push(found(&a.said.id, format!("{verb} {} at {deg:.1}° to {}", d.said.id, s.said.id)));
                                break 'arrow;
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// Property (b): two shafts running side by side keep at least one shaft width (5 px)
/// of clear background between them (>= 9.8 px center-to-center), except within 12 px of a shared dot.
fn arrows_too_close(p: &Program) -> Vec<Found> {
    const MIN_CENTER_DIST: f64 = 9.8; // 5 px shaft + 4.8 px clear background (~1 full shaft width)
    const COS_25: f64 = 0.906_307_8;
    const SHARED_R: f64 = 12.0;
    let page = &p.page;
    let all_pieces: Vec<Vec<(Xy, Xy)>> = page.arrows.iter().map(arrow_pieces).collect();
    let all_ends: Vec<Vec<Xy>> = page.arrows.iter().map(ends).collect();
    let mut out = Vec::new();
    for i in 0..page.arrows.len() {
        for j in (i + 1)..page.arrows.len() {
            let (a, b) = (&page.arrows[i], &page.arrows[j]);
            let shared: Vec<Xy> = page.dots.iter()
                .filter(|d| all_ends[i].iter().any(|e| far(*e, d.at) <= AT_DOT) && all_ends[j].iter().any(|e| far(*e, d.at) <= AT_DOT))
                .map(|d| d.at).collect();
            let mut close_len = 0.0;
            let mut min_d = f64::MAX;
            for &s in &all_pieces[i] {
                let Some(us) = unit(s.0, s.1) else { continue };
                let ls = far(s.0, s.1);
                let steps = ls.ceil().max(1.0) as usize;
                let step = ls / steps as f64;
                // Only inspect parallel pieces of b.
                let par_b: Vec<(Xy, Xy)> = all_pieces[j].iter().copied().filter(|&t| {
                    unit(t.0, t.1).is_some_and(|ut| (us.0 * ut.0 + us.1 * ut.1).abs() > COS_25) && gap(s, t) < MIN_CENTER_DIST
                }).collect();
                if par_b.is_empty() { continue; }
                for k in 0..steps {
                    let q = part(s, (k as f64 + 0.5) / steps as f64);
                    if shared.iter().any(|&d| far(q, d) <= SHARED_R) { continue; }
                    let d = par_b.iter().map(|&t| off(q, t)).fold(f64::MAX, f64::min);
                    if d < MIN_CENTER_DIST {
                        close_len += step;
                        min_d = min_d.min(d);
                    }
                }
            }
            if close_len > 6.0 {
                let caller = |x: &Arrow| x.said.id.contains("caller");
                let mark = if caller(a) && caller(b) && a.said.line == b.said.line { "from the caller and back" } else { &a.said.id };
                out.push(found(mark, format!("{close_len:.0} px within {min_d:.1} px of {}", b.said.id)));
            }
        }
    }
    out
}

fn cross2(o: Xy, a: Xy, b: Xy) -> f64 { (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0) }

/// Exact intersection area of two triangles via Sutherland-Hodgman clipping.
fn tri_overlap_area(t1: [Xy; 3], t2: [Xy; 3]) -> f64 {
    let ccw = |mut t: [Xy; 3]| { if cross2(t[0], t[1], t[2]) < 0.0 { t.swap(1, 2); } t };
    let (a, b) = (ccw(t1), ccw(t2));
    let mut poly: Vec<Xy> = a.to_vec();
    for e in 0..3 {
        let (p1, p2) = (b[e], b[(e + 1) % 3]);
        let mut next = Vec::new();
        if poly.is_empty() { break; }
        for k in 0..poly.len() {
            let (curr, prev) = (poly[k], poly[(k + poly.len() - 1) % poly.len()]);
            let ic = cross2(p1, p2, curr) >= 0.0;
            let ip = cross2(p1, p2, prev) >= 0.0;
            let intersect = |u: Xy, v: Xy| {
                let (du, dv) = (cross2(p1, p2, u), cross2(p1, p2, v));
                let denom = du - dv;
                let t = if denom.abs() < 1e-12 { 0.0 } else { du / denom };
                (u.0 + t * (v.0 - u.0), u.1 + t * (v.1 - u.1))
            };
            if ic {
                if !ip { next.push(intersect(prev, curr)); }
                next.push(curr);
            } else if ip {
                next.push(intersect(prev, curr));
            }
        }
        poly = next;
    }
    if poly.len() < 3 { return 0.0; }
    let mut area = 0.0;
    for k in 0..poly.len() {
        let (u, v) = (poly[k], poly[(k + 1) % poly.len()]);
        area += u.0 * v.1 - v.0 * u.1;
    }
    area.abs() * 0.5
}

/// Property (c): arrowheads don't overlap, and heads arriving at the same dot keep >= 35.5° apart.
fn arrow_heads_overlap(p: &Program) -> Vec<Found> {
    const COS_MIN_HEAD_ANGLE: f64 = 0.814_115_5; // cos(35.5°) — standard 0° + 36.87° (TRACK/LEG=15/20) passes
    let page = &p.page;
    let mut out = Vec::new();
    for (a, b) in pairs(page) {
        'pair: for &h1 in &a.heads {
            let m1 = ((h1[0].0 + h1[2].0) / 2.0, (h1[0].1 + h1[2].1) / 2.0);
            let u1 = unit(h1[1], m1);
            for &h2 in &b.heads {
                let ov = tri_overlap_area(h1, h2);
                let same_dot = page.dots.iter().any(|d| far(d.at, h1[1]) <= AT_DOT && far(d.at, h2[1]) <= AT_DOT);
                let m2 = ((h2[0].0 + h2[2].0) / 2.0, (h2[0].1 + h2[2].1) / 2.0);
                let u2 = unit(h2[1], m2);
                let ang_bad = same_dot && u1.zip(u2).is_some_and(|(v1, v2)| v1.0 * v2.0 + v1.1 * v2.1 > COS_MIN_HEAD_ANGLE);
                if ov > 0.5 || ang_bad {
                    let deg = u1.zip(u2).map_or(0.0, |(v1, v2)| (v1.0 * v2.0 + v1.1 * v2.1).clamp(-1.0, 1.0).acos().to_degrees());
                    out.push(found(&a.said.id, format!("head overlaps {} (area={ov:.1}, angle={deg:.1}°)", b.said.id)));
                    break 'pair;
                }
            }
        }
    }
    out
}

fn tri_pt_dist(t: [Xy; 3], p: Xy) -> f64 {
    let (s0, s1, s2) = (cross2(t[0], t[1], p), cross2(t[1], t[2], p), cross2(t[2], t[0], p));
    if (s0 >= 0.0 && s1 >= 0.0 && s2 >= 0.0) || (s0 <= 0.0 && s1 <= 0.0 && s2 <= 0.0) { return 0.0; }
    off(p, (t[0], t[1])).min(off(p, (t[1], t[2]))).min(off(p, (t[2], t[0])))
}

fn tri_seg_dist(t: [Xy; 3], s: (Xy, Xy)) -> f64 {
    if tri_pt_dist(t, s.0) == 0.0 || tri_pt_dist(t, s.1) == 0.0 { return 0.0; }
    gap(s, (t[0], t[1])).min(gap(s, (t[1], t[2]))).min(gap(s, (t[2], t[0])))
}

fn tri_tri_dist(t1: [Xy; 3], t2: [Xy; 3]) -> f64 {
    if t1.iter().any(|&p| tri_pt_dist(t2, p) == 0.0) || t2.iter().any(|&p| tri_pt_dist(t1, p) == 0.0) {
        return 0.0;
    }
    let e1 = [(t1[0], t1[1]), (t1[1], t1[2]), (t1[2], t1[0])];
    let e2 = [(t2[0], t2[1]), (t2[1], t2[2]), (t2[2], t2[0])];
    e1.iter().flat_map(|&a| e2.iter().map(move |&b| gap(a, b))).fold(f64::MAX, f64::min)
}

fn tri_area_dist(t: [Xy; 3], a: &super::read::Area) -> f64 {
    if t.iter().any(|&p| a.has(p)) { return 0.0; }
    let corners = [(a.left, a.top), (a.right, a.top), (a.right, a.bottom), (a.left, a.bottom)];
    if corners.iter().any(|&p| tri_pt_dist(t, p) == 0.0) { return 0.0; }
    [(corners[0], corners[1]), (corners[1], corners[2]), (corners[2], corners[3]), (corners[3], corners[0])]
        .into_iter().map(|e| tri_seg_dist(t, e)).fold(f64::MAX, f64::min)
}

/// Property (d): an arrow's shaft or head keeps a clear margin (~2.5 px of background)
/// to non-own dots, signs, ticks, and column headers.
fn arrow_too_close_to_mark(p: &Program) -> Vec<Found> {
    // Shaft half-width = 2.5 px; dot r = 5.0 px; tick half-width = 1.0 px.
    // Standard hop arch r = 10.0 px leaves 10.0 - 5.0 - 2.5 = 2.5 px whitespace around a dot.
    const SHAFT_DOT_MIN: f64 = 9.5;   // >= 2.0 px clear whitespace to dot edge (allows r=10 hops cleanly)
    const HEAD_DOT_MIN: f64 = 7.0;    // >= 2.0 px clear whitespace from head triangle to dot edge
    const SHAFT_SIGN_MIN: f64 = 5.0;  // >= 2.5 px clear whitespace to sign glyph box
    const HEAD_SIGN_MIN: f64 = 2.5;   // >= 2.5 px clear whitespace from head triangle to sign glyph box
    const SHAFT_TICK_MIN: f64 = 5.5;  // >= 2.0 px clear whitespace to tick stroke (2.5 + 1.0 + 2.0)
    const HEAD_TICK_MIN: f64 = 3.0;   // >= 2.0 px clear whitespace from head triangle to tick stroke
    const SHAFT_HDR_MIN: f64 = 5.0;   // >= 2.5 px clear whitespace to header text box
    const HEAD_HDR_MIN: f64 = 2.5;
    let page = &p.page;
    let mut out = Vec::new();
    for a in &page.arrows {
        let own = ends(a);
        let segs = arrow_pieces(a);
        // 1. Non-own dots
        for d in &page.dots {
            if own.iter().any(|e| far(*e, d.at) < 12.0) { continue; }
            let sd = segs.iter().map(|&s| off(d.at, s)).fold(f64::MAX, f64::min);
            let hd = a.heads.iter().map(|&h| tri_pt_dist(h, d.at)).fold(f64::MAX, f64::min);
            if sd < SHAFT_DOT_MIN || hd < HEAD_DOT_MIN {
                out.push(found(&a.said.id, format!("too close to dot {} (shaft={sd:.1}, head={hd:.1})", d.said.id)));
            }
        }
        // 2. Non-own signs (both beside `fn` and on-column `call`)
        for s in &page.signs {
            let is_own = own.iter().any(|&e| at_sign(s, e) || (!s.beside && far(e, s.area.middle()) < 12.0));
            if is_own { continue; }
            let sd = segs.iter().map(|&x| s.area.off(x)).fold(f64::MAX, f64::min);
            let hd = a.heads.iter().map(|&h| tri_area_dist(h, &s.area)).fold(f64::MAX, f64::min);
            if sd < SHAFT_SIGN_MIN || hd < HEAD_SIGN_MIN {
                out.push(found(&a.said.id, format!("too close to sign {} (shaft={sd:.1}, head={hd:.1})", s.said.id)));
            }
        }
        // 3. Exit ticks
        for t in &page.ticks {
            let uses_dot = own.iter().any(|e| far(*e, t.from) < AT_DOT);
            let seg = (t.from, t.to);
            let has_circle = t.triangle != super::read::Triangle::None;
            let bad = if uses_dot {
                let sd_tip = segs.iter().map(|&x| off(t.to, x)).fold(f64::MAX, f64::min);
                let hd_tip = a.heads.iter().map(|&h| tri_pt_dist(h, t.to)).fold(f64::MAX, f64::min);
                sd_tip < if has_circle { SHAFT_DOT_MIN } else { SHAFT_TICK_MIN }
                    || hd_tip < if has_circle { HEAD_DOT_MIN } else { HEAD_TICK_MIN }
            } else {
                let sd = segs.iter().map(|&x| gap(seg, x)).fold(f64::MAX, f64::min);
                let hd = a.heads.iter().map(|&h| tri_seg_dist(h, seg)).fold(f64::MAX, f64::min);
                let sd_tip = segs.iter().map(|&x| off(t.to, x)).fold(f64::MAX, f64::min);
                let hd_tip = a.heads.iter().map(|&h| tri_pt_dist(h, t.to)).fold(f64::MAX, f64::min);
                sd < SHAFT_TICK_MIN || hd < HEAD_TICK_MIN
                    || (has_circle && (sd_tip < SHAFT_DOT_MIN || hd_tip < HEAD_DOT_MIN))
            };
            if bad {
                out.push(found(&a.said.id, format!("too close to tick at {:?}", t.from)));
            }
        }
        // 4. Column header text
        for h in &page.headers {
            let sd = segs.iter().map(|&x| h.area.off(x)).fold(f64::MAX, f64::min);
            let hd = a.heads.iter().map(|&tri| tri_area_dist(tri, &h.area)).fold(f64::MAX, f64::min);
            if sd < SHAFT_HDR_MIN || hd < HEAD_HDR_MIN {
                out.push(found(&a.said.id, format!("too close to header {} (shaft={sd:.1}, head={hd:.1})", h.said.id)));
            }
        }
    }
    out
}

fn seg_cross_pt(a: (Xy, Xy), b: (Xy, Xy)) -> Option<Xy> {
    let (dx1, dy1) = (a.1.0 - a.0.0, a.1.1 - a.0.1);
    let (dx2, dy2) = (b.1.0 - b.0.0, b.1.1 - b.0.1);
    let den = dx1 * dy2 - dy1 * dx2;
    if den.abs() < 1e-6 { return None; }
    let (rx, ry) = (b.0.0 - a.0.0, b.0.1 - a.0.1);
    let t = (rx * dy2 - ry * dx2) / den;
    let u = (rx * dy1 - ry * dx1) / den;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some((a.0.0 + t * dx1, a.0.1 + t * dy1))
    } else {
        None
    }
}

fn arrow_bends(a: &Arrow) -> Vec<Xy> {
    let mut out = Vec::new();
    for w in a.shaft.windows(2) {
        if far(w[0].1, w[1].0) < 0.5 {
            if let (Some(u0), Some(u1)) = (unit(w[0].0, w[0].1), unit(w[1].0, w[1].1)) {
                if (u0.0 * u1.0 + u0.1 * u1.1) < 0.995 {
                    out.push(w[0].1);
                }
            }
        }
    }
    out
}

/// Property (f): an arrow has no bend and no end on another arrow's shaft;
/// two shafts cross only where both run straight, at a clear angle (>= 25°).
fn arrow_bend_on_shaft(p: &Program) -> Vec<Found> {
    const BEND_CLEAR: f64 = 5.5;
    const CROSS_COS_MAX: f64 = 0.9063077870366499; // cos(25°)
    let arrows = &p.page.arrows;
    let pieces: Vec<Vec<(Xy, Xy)>> = arrows.iter().map(arrow_pieces).collect();
    let bends: Vec<Vec<Xy>> = arrows.iter().map(arrow_bends).collect();
    let all_ends: Vec<Vec<Xy>> = arrows.iter().map(ends).collect();
    let mut out = Vec::new();

    for (i, a) in arrows.iter().enumerate() {
        for (j, b) in arrows.iter().enumerate() {
            if i == j { continue; }
            let mut reported = false;
            for &v in &bends[i] {
                if pieces[j].iter().any(|&s| off(v, s) < BEND_CLEAR) {
                    out.push(found(&a.said.id, format!("bend at ({:.1}, {:.1}) lies on {}", v.0, v.1, b.said.id)));
                    reported = true;
                    break;
                }
            }
            if reported { continue; }
            for &e in &all_ends[i] {
                let shared_dot = p.page.dots.iter().find(|d| {
                    far(d.at, e) <= AT_DOT && all_ends[j].iter().any(|&eb| far(d.at, eb) <= AT_DOT)
                }).map(|d| d.at);
                let hit = pieces[j].iter().any(|&s| {
                    if let Some(sd) = shared_dot {
                        // Only exempt two ends cleanly parting from the same dot: `s` starts at `sd`,
                        // moves away from `e`, and parts at >= 25° from `(sd -> e)`.
                        if far(s.0, sd) <= AT_DOT {
                            let away = (e.0 - s.0.0) * (s.1.0 - s.0.0) + (e.1 - s.0.1) * (s.1.1 - s.0.1) <= 0.0;
                            let clear_ang = unit(sd, e).zip(unit(s.0, s.1))
                                .is_some_and(|(u1, u2)| u1.0 * u2.0 + u1.1 * u2.1 <= CROSS_COS_MAX);
                            if away && clear_ang { return false; }
                        }
                    }
                    off(e, s) < BEND_CLEAR
                });
                if hit {
                    out.push(found(&a.said.id, format!("end at ({:.1}, {:.1}) lies on {}", e.0, e.1, b.said.id)));
                    reported = true;
                    break;
                }
            }
            if reported || i > j { continue; }
            'cross_check: for &s1 in &a.shaft {
                let Some(u1) = unit(s1.0, s1.1) else { continue };
                for &s2 in &b.shaft {
                    let Some(u2) = unit(s2.0, s2.1) else { continue };
                    if let Some(ix) = seg_cross_pt(s1, s2) {
                        let shared = p.page.dots.iter().any(|d| far(d.at, ix) <= AT_DOT + 1.0);
                        if shared { continue; }
                        let cos_a = (u1.0 * u2.0 + u1.1 * u2.1).abs();
                        if cos_a > CROSS_COS_MAX {
                            let deg = cos_a.min(1.0).acos().to_degrees();
                            out.push(found(&a.said.id, format!("crosses {} at shallow {deg:.1}°", b.said.id)));
                            break 'cross_check;
                        }
                    }
                }
            }
        }
    }
    out
}

/// Property (g): no shaft runs over or crowds another arrow's head triangle
/// (2.5 px shaft half-width + 2.0 px clear background = 4.5 px), and no two
/// arrowheads touch (< 2.0 px clear background), including at a shared dot.
fn arrow_over_head(p: &Program) -> Vec<Found> {
    const SHAFT_HEAD_MIN: f64 = 4.5;
    const HEAD_HEAD_MIN: f64 = 2.0;
    let arrows = &p.page.arrows;
    let pieces: Vec<Vec<(Xy, Xy)>> = arrows.iter().map(arrow_pieces).collect();
    let mut out = Vec::new();
    for (i, a) in arrows.iter().enumerate() {
        for (j, b) in arrows.iter().enumerate() {
            if i == j { continue; }
            // 1. Shaft of `a` against every head triangle of `b` (no shared-dot exclusion).
            let mut min_sh = f64::MAX;
            for &h in &b.heads {
                for &s in &pieces[i] {
                    min_sh = min_sh.min(tri_seg_dist(h, s));
                }
            }
            if min_sh < SHAFT_HEAD_MIN {
                out.push(found(&a.said.id, format!("shaft within {min_sh:.1} px of {}'s head", b.said.id)));
                continue;
            }
            // 2. Head triangle of `a` against head triangle of `b` (no shared-dot exclusion).
            if i < j {
                let mut min_hh = f64::MAX;
                for &h1 in &a.heads {
                    for &h2 in &b.heads {
                        min_hh = min_hh.min(tri_tri_dist(h1, h2));
                    }
                }
                if min_hh < HEAD_HEAD_MIN {
                    out.push(found(&a.said.id, format!("head within {min_hh:.1} px of {}'s head", b.said.id)));
                }
            }
        }
    }
    out
}

/// Property (h): an arrow never goes back in a direction it has already gone
/// (right then left, down then up) unless forced.
fn arrow_backtracks(p: &Program) -> Vec<Found> {
    const MIN_STEP: f64 = 2.0;
    let mut out = Vec::new();
    for a in &p.page.arrows {
        let Some(&tip) = a.tips.first() else { continue };
        let tail = a.tail();
        // Self-loops on a single dot naturally leave and return to that dot.
        if far(tail, tip) < 16.0 { continue; }
        let mut steps: Vec<(f64, f64)> = a.shaft.iter().map(|&(u, v)| (v.0 - u.0, v.1 - u.1)).collect();
        if let Some(&[b0, ht, b1]) = a.heads.first() {
            let bm = ((b0.0 + b1.0) * 0.5, (b0.1 + b1.1) * 0.5);
            steps.push((ht.0 - bm.0, ht.1 - bm.1));
        }
        let caller = a.said.id.contains("caller");
        let x_rev = (tip.0 - tail.0).abs() >= 2.0
            && steps.iter().any(|&(dx, _)| dx > MIN_STEP)
            && steps.iter().any(|&(dx, _)| dx < -MIN_STEP);
        let y_signs: Vec<i8> = steps.iter().filter_map(|&(_, dy)| {
            if dy > MIN_STEP { Some(1) } else if dy < -MIN_STEP { Some(-1) } else { None }
        }).collect();
        let y_changes = y_signs.windows(2).filter(|w| w[0] != w[1]).count();
        let dot_y = |pt: Xy| p.page.dots.iter().find(|d| far(d.at, pt) <= AT_DOT).map_or(pt.1, |d| d.at.1);
        let same_row = (dot_y(tip) - dot_y(tail)).abs() < 2.0;
        let y_rev = if same_row { y_changes > 1 } else { !caller && y_changes > 0 };
        if x_rev || y_rev {
            let kind = match (x_rev, y_rev) {
                (true, true) => "reverses X and Y",
                (true, false) => "reverses X",
                (false, true) => "reverses Y",
                _ => unreachable!(),
            };
            // Distinguish opposite-side arrival/departure at endpoints vs. mid-flight hook.
            let first_dx = steps.first().map_or(0.0, |s| s.0);
            let last_dx = steps.last().map_or(0.0, |s| s.0);
            let opp_head = x_rev && last_dx * (tip.0 - tail.0) < -MIN_STEP;
            let opp_tail = x_rev && first_dx * (tip.0 - tail.0) < -MIN_STEP;
            let tag = match (opp_head, opp_tail) {
                (true, true) => "opposite-side departure and arrival",
                (true, false) => "opposite-side arrival",
                (false, true) => "opposite-side departure",
                (false, false) => "mid-flight hook",
            };
            out.push(found(&a.said.id, format!("{kind} ({tag})")));
        }
    }
    out
}

/// Property (i): between the last bend and the head's base (and between a tail dot
/// and the first bend) at least ~6 px of straight shaft must be visible, and no
/// bend corner may reach beside the arrowhead.
fn arrow_short_end_piece(p: &Program) -> Vec<Found> {
    const MIN_END_PIECE: f64 = 5.8;
    let page = &p.page;
    let mut out = Vec::new();
    for a in &page.arrows {
        let bends = arrow_bends(a);
        if bends.is_empty() { continue; }
        let mut reported = false;
        for &h in &a.heads {
            let base = ((h[0].0 + h[2].0) * 0.5, (h[0].1 + h[2].1) * 0.5);
            if let Some(&(p0, p1)) = a.shaft.last() {
                if far(p1, base) < 1.5 && bends.iter().any(|&v| far(v, p0) < 0.5) {
                    let len = far(p0, p1);
                    if len < MIN_END_PIECE {
                        let kind = if a.said.id.contains("caller") { "caller" } else { "between" };
                        out.push(found(&a.said.id, format!("only {len:.1} px straight shaft between last bend and head base ({kind})")));
                        reported = true;
                        break;
                    }
                }
            }
            if let Some(u) = unit(base, h[1]) {
                for &v in &bends {
                    let proj = (v.0 - base.0) * u.0 + (v.1 - base.1) * u.1;
                    if proj > -5.5 && tri_pt_dist(h, v) < 8.5 {
                        out.push(found(&a.said.id, format!("bend at ({:.1}, {:.1}) reaches beside arrowhead", v.0, v.1)));
                        reported = true;
                        break;
                    }
                }
            }
            if reported { break; }
        }
        if reported { continue; }
        if let Some(&(p0, p1)) = a.shaft.first() {
            if bends.iter().any(|&v| far(v, p1) < 0.5)
                && page.dots.iter().any(|d| far(d.at, p0) <= AT_DOT)
            {
                let len = far(p0, p1);
                if len < MIN_END_PIECE {
                    out.push(found(&a.said.id, format!("only {len:.1} px straight shaft between tail dot and first bend")));
                }
            }
        }
    }
    out
}

/// Property (j): an arrow stays within the columns of its function between its two
/// ends plus one column gap on each side (never crossing past an outside column).
fn arrow_tour(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let mut by_body: BTreeMap<Option<u64>, Vec<f64>> = BTreeMap::new();
    let mut all_cols: Vec<f64> = Vec::new();
    for h in &page.headers {
        let x = h.area.middle().0;
        let body = p.mark(&h.said.id).and_then(|m| m.body);
        by_body.entry(body).or_default().push(x);
        all_cols.push(x);
    }
    for v in by_body.values_mut() { v.sort_by(f64::total_cmp); v.dedup_by(|a, b| (*a - *b).abs() < 2.0); }
    all_cols.sort_by(f64::total_cmp);
    all_cols.dedup_by(|a, b| (*a - *b).abs() < 2.0);
    if all_cols.is_empty() { return Vec::new(); }
    let mut out = Vec::new();
    for a in &page.arrows {
        let Some(&tip) = a.tips.first() else { continue };
        let tail = a.tail();
        let body = p.mark(&a.said.id).and_then(|m| m.body);
        let cols = by_body.get(&body).filter(|c| !c.is_empty()).unwrap_or(&all_cols);
        let lo = tail.0.min(tip.0);
        let hi = tail.0.max(tip.0);
        let left_bound = cols.iter().copied().rev().find(|&c| c < lo - 15.0).map_or(lo - 85.0, |c| c - 2.0);
        let right_bound = cols.iter().copied().find(|&c| c > hi + 15.0).map_or(hi + 85.0, |c| c + 2.0);
        let mut min_x = f64::MAX;
        let mut max_x = f64::MIN;
        for &(u, v) in &a.shaft {
            min_x = min_x.min(u.0).min(v.0);
            max_x = max_x.max(u.0).max(v.0);
        }
        for &h in &a.heads {
            for pt in h { min_x = min_x.min(pt.0); max_x = max_x.max(pt.0); }
        }
        if min_x < left_bound || max_x > right_bound {
            out.push(found(&a.said.id, format!("x=[{min_x:.0}..{max_x:.0}] leaves [{left_bound:.0}..{right_bound:.0}] (ends {lo:.0}..{hi:.0})")));
        }
    }
    out
}

fn arrow_in_later_row(p: &Program) -> Vec<Found> {
    let page = &p.page;
    page.arrows.iter().filter_map(|a| {
        let end = ends(a).iter().map(|e| e.1).fold(f64::MIN, f64::max);
        let low = a.shaft.iter().flat_map(|s| [s.0.1, s.1.1]).fold(f64::MIN, f64::max);
        // (Half a row is between a row's middle and the space below it. An
        // empty row of the program is such a space too.)
        let (row, y) = page.rows.iter().find(|(row, y)| **y > end + 15.0 && !p.text(**row).is_empty())?;
        (low > y - 8.0).then(|| found(&a.said.id, format!("down to {low:.0}, row {row} is at {y}")))
    }).collect()
}

/// How long two level or two upright pieces run side by side.
fn beside(s: (Xy, Xy), t: (Xy, Xy)) -> f64 {
    let turned = |s: (Xy, Xy)| ((s.0.1, s.0.0), (s.1.1, s.1.0));
    let level = |s: (Xy, Xy)| (s.0.1 - s.1.1).abs() < 0.6;
    let shared = |s: (Xy, Xy), t: (Xy, Xy)| if level(s) && level(t) && (s.0.1 - t.0.1).abs() < 4.5 {
        s.0.0.max(s.1.0).min(t.0.0.max(t.1.0)) - s.0.0.min(s.1.0).max(t.0.0.min(t.1.0)) } else { 0.0 };
    shared(s, t).max(shared(turned(s), turned(t)))
}

fn pairs(page: &Page) -> impl Iterator<Item = (&Arrow, &Arrow)> {
    page.arrows.iter().enumerate().flat_map(move |(i, a)| page.arrows[i + 1..].iter().map(move |b| (a, b)))
}

fn arrows_on_one_shaft(p: &Program) -> Vec<Found> {
    pairs(&p.page).filter_map(|(a, b)| {
        let long = a.shaft.iter().flat_map(|s| b.shaft.iter().map(move |t| beside(*s, *t))).fold(0.0, f64::max);
        // (A value the caller gives and gets back on one row.)
        let caller = |a: &Arrow| a.said.id.contains("caller");
        let mark = if caller(a) && caller(b) && a.said.line == b.said.line { "from the caller and back" } else { &a.said.id };
        (long > 8.0).then(|| found(mark, format!("{long:.0} px on {}", b.said.id)))
    }).collect()
}

fn arrows_read_as_one(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let goes_on = |a: &Arrow, b: &Arrow| {
        let (Some(last), Some(first)) = (a.shaft.last(), b.shaft.first()) else { return false };
        a.tips.iter().any(|tip| {
            let (t, m) = (first.0, ((tip.0 + first.0.0) / 2.0, (tip.1 + first.0.1) / 2.0));
            far(*tip, t) < 13.0 && [last.0.1 - last.1.1, first.0.1 - first.1.1, last.0.1 - first.0.1].iter().all(|d| d.abs() < 1.0)
                && (last.1.0 - last.0.0) * (first.1.0 - first.0.0) > 0.0
                && !page.dots.iter().any(|d| far(d.at, m) < AT_DOT) && !page.signs.iter().any(|s| s.area.off((*tip, t)) < 1.0)
        })
    };
    pairs(page).flat_map(|(a, b)| [(a, b), (b, a)]).filter(|(a, b)| goes_on(a, b)).map(|(a, b)| found(&a.said.id, format!("goes on as {}", b.said.id))).collect()
}

fn tick_in_the_way(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let mut out = Vec::new();
    for t in &page.ticks {
        let mut hit = |what: &str| out.push(found(super::shape::column(p, t.hash), format!("its tick at {:?} touches {what}", t.from)));
        let s = (t.from, t.to);
        for a in page.arrows.iter().filter(|a| ends(a).iter().all(|e| far(*e, t.from) >= AT_DOT)) {
            if a.shaft.iter().any(|x| gap(s, *x) < 2.5) { hit(&a.said.id) }
        }
        // (An arrow that uses this very dot leaves on the other side.)
        for a in page.arrows.iter().filter(|a| ends(a).iter().any(|e| far(*e, t.from) < AT_DOT)) {
            if a.shaft.iter().any(|x| off(t.to, *x) < 2.5) { hit(&a.said.id) }
        }
        for g in page.signs.iter().filter(|g| (g.beside || far(g.area.middle(), t.from) >= AT_DOT) && ink(g).off(s) < 1.0) { hit(&g.said.id) }
        for l in page.strokes.iter().filter(|l| l.said.hash != t.hash) { if pieces(&l.points).any(|x| gap(s, x) < 2.0) { hit(&l.said.id) } }
    }
    out
}

fn sign_covered(p: &Program) -> Vec<Found> {
    const SIGN_DOT_CLEAR: f64 = 2.0; // same clear background as arrows (dot r + 2.0 px)
    let page = &p.page;
    let mut out = Vec::new();
    for (i, s) in page.signs.iter().enumerate() {
        for o in &page.signs[i + 1..] {
            let (w, h) = s.area.shares(&o.area);
            if w > 4.0 && h > 6.0 { out.push(found(&s.said.id, format!("on {}", o.said.id))); }
        }
        // Property (k): every pair of a sign and a dot keeps >= 2.0 px clear background,
        // unless the sign is an on-column call icon meant to sit centered on its own dot.
        for d in &page.dots {
            if !s.beside && far(s.area.middle(), d.at) < 2.0 { continue; }
            let dot_r = if d.triangle == super::read::Triangle::Hollow { 6.0 } else { 5.0 };
            let dist_to_box = s.area.off((d.at, d.at));
            if dist_to_box < dot_r + SIGN_DOT_CLEAR {
                let kind = if s.beside { "beside" } else { "raised" };
                out.push(found(&s.said.id, format!("{kind} sign within {:.1} px of dot {} (need {:.1})", dist_to_box, d.said.id, dot_r + SIGN_DOT_CLEAR)));
            }
        }
        // (A sign on a column has its line behind it.)
        if !s.beside { continue }
        let area = ink(s);
        let on: Vec<&Said> = page.strokes.iter().filter(|l| pieces(&l.points).any(|x| area.off(x) < 1.0)).map(|l| &l.said)
            .chain(page.dots.iter().filter(|d| s.area.shrunk(-3.0, 0.0).has(d.at)).map(|d| &d.said))
            .chain(page.brackets.iter().filter(|b| pieces(&b.points).any(|x| area.off(x) < 1.0)).map(|b| &b.said)).collect();
        out.extend(on.into_iter().map(|o| found(&s.said.id, format!("on {}", o.id))));
    }
    out
}

fn names_overlap(p: &Program) -> Vec<Found> {
    let page = &p.page;
    let mut out = Vec::new();
    for (i, h) in page.headers.iter().enumerate() {
        let others = page.headers[i + 1..].iter().map(|o| (&o.said.id, o.area)).chain(page.signs.iter().map(|s| (&s.said.id, ink(s))));
        for (id, area) in others {
            let (w, t) = h.area.shares(&area);
            if w > 0.0 && t > 2.0 { out.push(found(&h.said.id, format!("touches {id}"))); }
        }
    }
    out
}

const MOVES: &[&str] = &["move"];
const BORROWS: &[&str] = &["borrow", "static_lend", "mutable_lend", "static_borrow", "mutable_borrow"];

/// The rows and variables that an arrow or a call sign is at.
pub fn told(p: &Program) -> BTreeSet<(usize, Variable)> {
    let page = &p.page;
    let said: Vec<Xy> = page.arrows.iter().flat_map(ends).collect();
    let calls: BTreeSet<(u64, usize)> = page.signs.iter().filter(|s| !s.beside).map(|s| (s.said.hash, s.said.line)).collect();
    page.dots.iter().filter(|d| calls.contains(&(d.said.hash, d.said.line)) || said.iter().any(|e| far(*e, d.at) < AT_DOT + 0.5))
        .map(|d| (d.said.line, variable(p, d.said.hash))).collect()
}

/// A variable with all of its parts: its function and its number there.
pub type Variable = (u64, usize);
pub fn variable(p: &Program, hash: u64) -> Variable {
    p.list.columns.get(&hash).and_then(|c| Some((c.body?, c.places.first()?.local))).unwrap_or((u64::MAX, hash as usize))
}

/// Rows on which a variable's dots tell one of `events`, and no arrow or
/// call sign is at any dot of the variable or its parts, nor where the value
/// comes to its new variable (a name in an arm is on the arm's row). With a
/// dot, and where the value goes.
fn unsaid<'a>(p: &'a Program, events: &[&str]) -> BTreeMap<(usize, Variable), (&'a Said, &'static str)> {
    let told = told(p);
    let mut asks: BTreeMap<(usize, Variable), &Said> = BTreeMap::new();
    for d in p.page.dots.iter().filter(|d| !d.said.pale && events.iter().any(|e| d.said.is(e))) { asks.entry((d.said.line, variable(p, d.said.hash))).or_insert(&d.said); }
    let drawn: BTreeSet<(Variable, Variable, usize)> = p.page.arrows.iter().filter_map(|a| { let m = p.mark(&a.said.id)?; Some((variable(p, m.on?), variable(p, m.to?), a.said.line)) }).collect();
    asks.into_iter().filter(|(k, _)| !told.contains(k)).filter_map(|(k, s)| {
        let body = p.body(k.1.0);
        let goes: Vec<_> = p.mark(&s.id).into_iter().flat_map(|m| &m.events).filter_map(|e| Some(super::events::goes_to(p, body?, e.at, k.1.1))).collect();
        let arrives = goes.iter().flat_map(|g| &g.1).any(|(to, at)| body.is_some_and(|b| b.may_stand_on(*at).iter().any(|r| drawn.contains(&(k.1, variable(p, *to), *r)))));
        (!arrives).then(|| (k, (s, goes.iter().find_map(|g| g.0).unwrap_or("nowhere"))))
    }).collect()
}

/// Where a value moves or is lent, and nothing at all is said of it.
pub fn says_nothing(p: &Program) -> BTreeSet<(usize, Variable)> {
    unsaid(p, MOVES).into_keys().chain(unsaid(p, BORROWS).into_keys()).collect()
}

/// Named by where the value goes.
fn nothing_said(p: &Program, events: &[&str]) -> Vec<Found> {
    unsaid(p, events).into_iter().filter(|(k, (s, to))| !needs_none(p, events, *k, s, to)).map(|((line, (body, local)), (s, to))| {
        let named = p.body(body).is_none_or(|b| b.is_named(local));
        found(if named { to.to_owned() } else { format!("a temporary, {to}") }, format!("{}: {}", s.id, p.text(line)))
    }).collect()
}

/// (What goes to no variable, no call and no caller, as in `let _ = &x`, has
/// its dot and the dot's text: there is nothing an arrow could lead to. A value
/// without a name is lent to calls all over: no sign for that.)
fn needs_none(p: &Program, events: &[&str], (_, (body, local)): (usize, Variable), s: &Said, to: &str) -> bool {
    !s.text.is_empty() && (to == "nowhere" || events == BORROWS && to == "into a call" && p.body(body).is_some_and(|b| !b.is_named(local)))
}
/// Whether a dot would be missed without its arrows and signs.
pub fn would_miss(p: &Program, d: &super::read::Dot, events: &[&str]) -> bool {
    let (Some(m), key) = (p.mark(&d.said.id), variable(p, d.said.hash)) else { return false };
    let Some(body) = p.body(key.0) else { return false };
    let to = m.events.iter().find_map(|e| super::events::goes_to(p, body, e.at, key.1).0).unwrap_or("nowhere");
    !needs_none(p, if events == MOVES { MOVES } else { BORROWS }, (d.said.line, key), &d.said, to)
}
