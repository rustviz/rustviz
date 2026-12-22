//! Geometric invariants: properties of the drawing itself, checked on
//! every snippet alongside the ownership invariants in `invariants.rs`
//! (they share its `KNOWN_INVARIANT_FAILURES` list and its test,
//! `corpus_invariants_hold`).
//!
//! The ownership checks read what the picture says; these read where it
//! is drawn. A segment that runs past a fork dot, a column that starts or
//! stops in mid-air, two arrows along one stretch, two dots on one spot:
//! the text of every tooltip can be right and the picture still wrong,
//! and no tooltip assertion notices (#1278's `else if` stub was found by
//! eye).
//!
//! A column is its `data-hash`. Its segments are the `line` and
//! `branch_line` elements, each reduced to its centre line: a hollow
//! segment's two sides (separate `side1` / `side2` parts or two
//! `<line>`s in one group) are averaged, the bevels and hover polygons ignored.
//! Positions are compared to `TOL` px: the plugin computes every shared
//! point with the same arithmetic, so a real joint matches far closer.

use std::collections::BTreeMap;

/// The geometric invariants' names (described in `invariants::INVARIANTS`).
pub const INVARIANTS: &[&str] = &[
    "line-starts-nowhere", "line-ends-nowhere", "line-through-fork", "arrows-overlap",
    "marks-on-one-spot", "arrow-misses-target", "outside-figure", "heads-or-logos-overlap",
    "shaft-through-mark", "arrows-end-to-end",
    "fork-without-dot", "arrow-along-leg", "arrow-near-dot", "arrow-in-gutter",
    "arrow-past-later-row",
];

// (The arrows' constants and their invariants are the renderer's,
// `arrow_cost.rs`.)
#[path = "../../../rustviz-plugin/src/svg_generator/svg_frontend/arrow_cost.rs"]
mod arrow_cost;
use arrow_cost::{ARROW_REACH, SHAFT_HALF, TOL};

#[derive(Debug, Clone)]
struct Seg {
    id: String,
    var: String,
    hash: String,
    /// A main column's `line` (not a conditional's arm).
    main: bool,
    arm_rows: Option<String>,
    /// The MIR sites the stroke is drawn from (`data-rv-from-site`,
    /// `data-rv-to-site`, `data-rv-site`: the single renderer's span
    /// identity, `single.rs`'s `span_identity`), and its `data-rv-rule`.
    sites: Vec<String>,
    rule: String,
    leg: String,
    imaginary: bool,
    claims_reference: bool,
    /// geo7a2: an exit fork's stub (`data-rv-exit-stub`): the leg an exit's
    /// path leaves its line by, on the exit's row, to the exit's mark.
    exit_stub: bool,
    /// (V2) The slant from a branch to a mark on the branch's row.
    incoming: bool,
    state: String,
    a: (f64, f64),
    b: (f64, f64),
}

#[derive(Debug, Clone)]
struct Dot {
    id: String,
    var: String,
    hash: String,
    x: f64,
    y: f64,
    line: String,
    radius: f64,
    painted_radius: f64,
    events: Vec<String>,
    tip: String,
}

#[derive(Debug, Clone)]
struct Arrow {
    id: String,
    var: String,
    to: String,
    line: String,
    tip: String,
    event: String,
    /// `data-rv-effect`: what the arrow draws (`arrow_cost::one_arrow`).
    effect: String,
    /// The shaft's straight pieces (a hop's arc left out).
    pieces: Vec<((f64, f64), (f64, f64))>,
    hops: Vec<Hop>,
    /// The hops, as the arrow invariants read them (`Hop::arc`).
    arcs: Vec<arrow_cost::Arc>,
    miters: Vec<(Pt, Pt)>,
    head: Option<(f64, f64)>,
    /// The head's triangle.
    tri: Vec<(f64, f64)>,
}

impl Arrow {
    /// For a shaft that goes below both of its ends: the lower end's y and the
    /// shaft's lowest y.
    fn dip(&self) -> Option<(f64, f64)> {
        let start = self.pieces.first()?.0;
        let end = self.head.or_else(|| self.pieces.last().map(|p| p.1))?;
        let end_hi = start.1.max(end.1);
        let max_y = self.pieces.iter().flat_map(|&(p, q)| [p.1, q.1]).fold(f64::NEG_INFINITY, f64::max);
        (max_y > end_hi + TOL).then_some((end_hi, max_y))
    }

    /// Shaft geometry and head vertices. A horizontal half-hop reaches its
    /// vertical extreme at the midpoint. The parser flattens other SVG arcs.
    fn path_points(&self) -> impl Iterator<Item = Pt> + '_ {
        self.pieces.iter().flat_map(|&(p, q)| [p, q])
            .chain(self.tri.iter().copied())
            .chain(self.hops.iter().flat_map(|h| {
                [h.chord.0, h.chord.1, h.point_at(h.start_angle + h.sweep / 2.0)].into_iter()
                    .chain(h.flattened.iter().map(|&(_, q)| q))
            }))
    }

    /// The shaft uses butt caps and miter joins. The head is a filled triangle.
    fn painted_points(&self) -> impl Iterator<Item = Pt> + '_ {
        self.pieces.iter().filter_map(|&(p, q)| {
            let length = len(p, q);
            if length == 0.0 { return None }
            let nx = SHAFT_HALF * (p.1 - q.1) / length;
            let ny = SHAFT_HALF * (q.0 - p.0) / length;
            Some([(p.0 + nx, p.1 + ny), (p.0 - nx, p.1 - ny),
                  (q.0 + nx, q.1 + ny), (q.0 - nx, q.1 - ny)])
        }).flatten().chain(self.hops.iter().flat_map(Hop::stroke_extrema))
            .chain(self.miters.iter().flat_map(|&(p, q)| [p, q]))
            .chain(self.tri.iter().copied())
    }

}

/// An SVG elliptical arc in an arrow shaft, in centre parameterization.
#[derive(Debug, Clone)]
struct Hop {
    chord: (Pt, Pt),
    center: Pt,
    radii: Pt,
    axis: Pt,
    start_angle: f64,
    sweep: f64,
    /// Other than the renderer's circular half-hops, approximate the arc
    /// with segments short enough to have <0.001 px chord error.
    flattened: Vec<(Pt, Pt)>,
}

impl Hop {
    fn from_svg(chord @ (from, to): (Pt, Pt), radii: Pt, rotation: f64, large: bool, forwards: bool) -> Option<Self> {
        let (mut rx, mut ry) = (radii.0.abs(), radii.1.abs());
        if from == to || rx == 0.0 || ry == 0.0 {
            return None;
        }
        // SVG 2, B.2.4–5: rotate to the ellipse's axes and scale
        // radii that are too small to connect the endpoints.
        let (sin, cos) = rotation.to_radians().sin_cos();
        let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
        let (x, y) = (cos * dx + sin * dy, -sin * dx + cos * dy);
        let scale = (x / rx).hypot(y / ry);
        rx *= scale.max(1.0);
        ry *= scale.max(1.0);
        let ratio = (x / rx).powi(2) + (y / ry).powi(2);
        let side = if large == forwards { -1.0 } else { 1.0 };
        let offset = side * ((1.0 - ratio).max(0.0) / ratio).sqrt();
        let (cx, cy) = (offset * rx * y / ry, -offset * ry * x / rx);
        let midpoint = mid(from, to);
        let center = (midpoint.0 + cos * cx - sin * cy, midpoint.1 + sin * cx + cos * cy);
        let start_angle = ((y - cy) / ry).atan2((x - cx) / rx);
        let end_angle = ((-y - cy) / ry).atan2((-x - cx) / rx);
        let tau = std::f64::consts::TAU;
        let sweep = if forwards { (end_angle - start_angle).rem_euclid(tau) }
            else { -(start_angle - end_angle).rem_euclid(tau) };
        let mut arc = Self { chord, center, radii: (rx, ry), axis: (cos, sin), start_angle, sweep, flattened: Vec::new() };
        if !arc.is_horizontal_semicircle() {
            let max_radius = rx.max(ry);
            let count = (sweep.abs() * (max_radius / 0.008).sqrt()).ceil().max(1.0) as usize;
            let mut p = from;
            for k in 1..=count {
                let q = if k == count { to } else { arc.point_at(start_angle + sweep * k as f64 / count as f64) };
                arc.flattened.push((p, q));
                p = q;
            }
        }
        Some(arc)
    }

    fn is_horizontal_semicircle(&self) -> bool {
        self.radii.0 == self.radii.1 && self.chord.0.1 == self.chord.1.1
            && len(self.center, mid(self.chord.0, self.chord.1)) < 1e-9
    }

    fn rotate(&self, (x, y): Pt) -> Pt {
        let (cos, sin) = self.axis;
        (cos * x - sin * y, sin * x + cos * y)
    }

    fn point_at(&self, angle: f64) -> Pt {
        let (sin, cos) = angle.sin_cos();
        let (x, y) = self.rotate((self.radii.0 * cos, self.radii.1 * sin));
        (self.center.0 + x, self.center.1 + y)
    }

    /// Stroke edges at the caps and the x/y extrema swept by this arc.
    fn stroke_extrema(&self) -> impl Iterator<Item = Pt> + '_ {
        let (rx, ry) = self.radii;
        let (cos, sin) = self.axis;
        let x_extreme = (-ry * sin).atan2(rx * cos);
        let y_extreme = (ry * cos).atan2(rx * sin);
        let pi = std::f64::consts::PI;
        let extrema = [x_extreme, x_extreme + pi, y_extreme, y_extreme + pi];
        [self.start_angle, self.start_angle + self.sweep].into_iter()
            .chain(extrema.into_iter().filter(move |angle| {
                ((angle - self.start_angle) * self.sweep.signum()).rem_euclid(2.0 * pi) <= self.sweep.abs()
            }))
            .flat_map(move |angle| {
                let (x, y) = self.point_at(angle);
                let (sin, cos) = angle.sin_cos();
                let (nx, ny) = self.rotate((ry * cos, rx * sin));
                let scale = SHAFT_HALF / nx.hypot(ny);
                [(x + scale * nx, y + scale * ny), (x - scale * nx, y - scale * ny)]
            })
    }

    fn tangent(&self, at_end: bool) -> Pt {
        let angle = self.start_angle + if at_end { self.sweep } else { 0.0 };
        let (sin, cos) = angle.sin_cos();
        let (x, y) = self.rotate((-self.radii.0 * sin, self.radii.1 * cos));
        let scale = self.sweep.signum() / x.hypot(y);
        (x * scale, y * scale)
    }

    /// The arc as the arrow invariants read it (`arrow_cost::Arc`).
    fn arc(&self) -> arrow_cost::Arc {
        let (from, to) = self.chord;
        arrow_cost::Arc {
            chord: self.chord, center: self.center, radius: self.radii.0,
            up: (to.0 > from.0) == (self.sweep > 0.0),
            apex: self.point_at(self.start_angle + self.sweep / 2.0),
            tangents: (self.tangent(false), self.tangent(true)),
            flattened: self.flattened.clone(),
        }
    }
}

/// A function logo (`fn`).
#[derive(Debug, Clone)]
struct Logo {
    id: String,
    event: String,
    var: String,
    to: String,
    line: String,
    x: f64,
    y: f64,
    tip: String,
}

#[derive(Debug, Clone, Default)]
pub struct Geo {
    /// Display metadata for fixture selectors; all geometry joins use raw IDs.
    labels: std::collections::BTreeMap<String, String>,
    segs: Vec<Seg>,
    dots: Vec<Dot>,
    bare: Vec<Bare>,
    arrows: Vec<Arrow>,
    logos: Vec<Logo>,
    /// Stop bars, by column: (hash, centre).
    stops: Vec<(String, (f64, f64))>,
    headers: Vec<String>,
    plan_stops: Vec<(String, String, Pt, String)>,
    dead_reference_rows: Vec<(String, String, f64)>,
    brackets: Vec<(String, String, (f64, f64))>,
    gaps: Vec<BoundaryGap>,
    /// The `<svg>`'s width and height.
    size: (f64, f64),
    /// Every coordinate a hoverable element is drawn at: (id, x or y, value).
    coords: Vec<(String, char, f64)>,
}

#[derive(Debug, Clone)]
pub struct BoundaryGap {
    pub column: String,
    pub leg: String,
    pub between: String,
    pub kind: String,
    pub reason: String,
    hash: String,
    x: f64,
    ends: (f64, f64),
}

fn num(n: roxmltree::Node, a: &str) -> f64 {
    n.attribute(a).and_then(|v| v.trim_end_matches("px").parse().ok()).unwrap_or(f64::NAN)
}

fn ends(n: roxmltree::Node) -> ((f64, f64), (f64, f64)) {
    ((num(n, "x1"), num(n, "y1")), (num(n, "x2"), num(n, "y2")))
}

pub(super) fn is_branch_group(n: roxmltree::Node<'_, '_>) -> bool {
    n.has_tag_name("g")
        && n.attribute("data-rv-kind") == Some("branch_line")
        && n.attribute("data-rv-id").is_some()
        && n.attribute("data-rv-part").is_none()
}

/// A grouped arm owns its painted lines even when their generated ids
/// differ from the group's id and from each other.
pub(super) fn branch_group_lines<'a, 'input>(
    n: roxmltree::Node<'a, 'input>,
) -> Option<(&'a str, Vec<roxmltree::Node<'a, 'input>>)> {
    let lines: Vec<_> = n.children().filter(|line| line.has_tag_name("line")).collect();
    let hash = lines.first()?.attribute("data-hash").filter(|h| !h.is_empty())?;
    let valid = match lines.as_slice() {
        [line] => line.attribute("class") == Some("lent"),
        [a, b] => a.attribute("class") == Some("hollow") && b.attribute("class") == Some("hollow")
            && b.attribute("data-hash") == Some(hash),
        _ => false,
    };
    (valid && n.attribute("data-hash").is_none_or(|own| own == hash)).then_some((hash, lines))
}

/// A stroke painted with no id and no tooltip of its own (V2): an exit's
/// or a guard's way off its line, or the paint of a stroke that kept only
/// its hit area. It is as visible as any other.
#[derive(Debug, Clone)]
pub(super) struct Bare {
    pub hash: String,
    pub a: Pt,
    pub b: Pt,
    pub dashed: bool,
    /// Its painted lines (two for a hollow stroke).
    pub lines: Vec<(Pt, Pt)>,
    stub: bool,
}

/// The bare strokes, top to bottom each: `<line>`s with a column's hash
/// outside every element with an id. Two hollow lines in a row, a stroke's
/// width apart, are one stroke; the round caps (no length) are none.
pub(super) fn bare_strokes(doc: &roxmltree::Document) -> Vec<Bare> {
    let painted = |n: &roxmltree::Node| n.has_tag_name("line") && !n.has_attribute("data-rv-id") && n.has_attribute("data-hash")
        && !n.attribute("style").is_some_and(|s| s.contains("stroke:transparent"))
        && !n.ancestors().any(|p| p.has_attribute("data-rv-id"));
    let mut out = Vec::new();
    let mut side: Option<(roxmltree::NodeId, (Pt, Pt))> = None;
    for n in doc.descendants().filter(painted) {
        let (p, q) = ends(n);
        if len(p, q) < TOL {
            continue;
        }
        let mut lines = vec![(p, q)];
        let centre = if n.attribute("class") == Some("hollow") {
            let before = n.prev_sibling_element().map(|b| b.id());
            match side.take() {
                Some((id, (r, s))) if before == Some(id) && len(p, r) < 6.0 && len(q, s) < 6.0
                    && n.prev_sibling_element().and_then(|b| b.attribute("data-hash")) == n.attribute("data-hash") => {
                    lines.push((r, s));
                    (mid(p, r), mid(q, s))
                }
                _ => {
                    side = Some((n.id(), (p, q)));
                    continue;
                }
            }
        } else {
            side = None;
            (p, q)
        };
        let (a, b) = if centre.0.1 <= centre.1.1 { centre } else { (centre.1, centre.0) };
        out.push(Bare {
            hash: n.attribute("data-hash").unwrap_or("").to_owned(), a, b, lines,
            dashed: n.attribute("style").is_some_and(|s| s.contains("4 4")),
            stub: n.attribute("data-rv-exit-stub").is_some(),
        });
    }
    out
}

/// The stroke a part of an arm's segment paints. A part is its own
/// `<line>`, or (V2) a `<g>` that carries the tooltip, with a transparent
/// hit path and the paint as `<line>`s without a tooltip: one for a lent or
/// a dashed side's stroke, a hollow stroke's two sides for `line`. A `<g>`
/// that paints nothing, or anything else, is no stroke.
fn part_stroke(n: roxmltree::Node, part: &str) -> Option<((f64, f64), (f64, f64))> {
    if n.has_tag_name("line") {
        return Some(ends(n));
    }
    let hidden = |l: &roxmltree::Node| l.attribute("style").is_some_and(|s| s.contains("stroke:transparent"));
    let paint: Vec<_> = n.children().filter(|l| l.has_tag_name("line") && !hidden(l)).collect();
    match paint.as_slice() {
        [l] => Some(ends(*l)),
        [l, m] if part == "line" && [l, m].iter().all(|s| s.attribute("class") == Some("hollow")) => {
            let (l, m) = (ends(*l), ends(*m));
            Some((mid(l.0, m.0), mid(l.1, m.1)))
        }
        _ => None,
    }
}

/// The points of `points="x y x y"` (or `x,y x,y`).
fn points(s: &str) -> Vec<(f64, f64)> {
    let n: Vec<f64> = s.split(|c: char| c == ',' || c.is_whitespace())
        .filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).collect();
    n.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

/// The straight pieces of a hop arrow's `d` (`M x y L x y A rx ry r l s x y
/// L x y …`, absolute commands only): the arcs hop over a column and are
/// left out.
fn path_pieces(d: &str) -> Vec<((f64, f64), (f64, f64))> {
    path_parts(d).0
}

/// A hop arrow's straight pieces and arcs.
fn path_parts(d: &str) -> (Vec<(Pt, Pt)>, Vec<Hop>) {
    let toks: Vec<&str> = d.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).collect();
    let f = |i: usize| toks.get(i).and_then(|t| t.parse::<f64>().ok());
    let mut out = Vec::new();
    let mut hops = Vec::new();
    let mut at: Option<(f64, f64)> = None;
    let mut i = 0;
    while i < toks.len() {
        let (n, to) = match toks[i] {
            "M" | "L" => (3, f(i + 1).zip(f(i + 2))),
            "A" => (8, f(i + 6).zip(f(i + 7))),
            _ => break,
        };
        let Some(to) = to else { break };
        if let Some(from) = at {
            match toks[i] {
                "L" => out.push((from, to)),
                "A" => {
                    let Some((rx, ry)) = f(i + 1).zip(f(i + 2)) else { break };
                    let Some(rotation) = f(i + 3) else { break };
                    if let Some(arc) = Hop::from_svg((from, to), (rx, ry), rotation, f(i + 4) == Some(1.0), f(i + 5) == Some(1.0)) {
                        hops.push(arc);
                    } else if from != to {
                        out.push((from, to));
                    }
                }
                _ => {}
            }
        }
        at = Some(to);
        i += n;
    }
    (out, hops)
}

pub fn parse(doc: &roxmltree::Document) -> Geo {
    let root = doc.root_element();
    let mut g = Geo { size: (num(root, "width"), num(root, "height")), bare: bare_strokes(doc), ..Default::default() };
    for n in doc.descendants().filter(|n| n.has_tag_name("metadata")) {
        let attr = |key| n.attribute(key).unwrap_or("").to_owned();
        if let Some(stop) = n.attribute("data-rv-stop") {
            g.plan_stops.push((attr("data-hash"), attr("data-rv-leg"),
                (num(n, "data-rv-x"), num(n, "data-rv-y")), stop.to_owned()));
        }
        if n.attribute("data-rv-dead-reference").is_some() {
            g.dead_reference_rows.push((attr("data-hash"), attr("data-rv-leg"), num(n, "data-rv-dead-reference")));
        }
        if let Some(kind) = n.attribute("data-rv-missing-boundary") {
            let between = attr("data-rv-between");
            let (from, to) = between.split_once("..").unwrap_or_default();
            let y = |s: &str| s.split_once(':').and_then(|(_, y)| y.parse().ok()).unwrap_or(f64::NAN);
            let ends = (y(from), y(to));
            g.gaps.push(BoundaryGap { column: attr("data-rv-column"), leg: attr("data-rv-leg"),
                hash: attr("data-hash"), x: num(n, "data-rv-x"), between, kind: kind.to_owned(), reason: attr("data-rv-reason"), ends });
        }
    }
    // A conditional arm's segment: its parts, by element id.
    let mut arms: BTreeMap<String, (usize, Seg, BTreeMap<String, ((f64, f64), (f64, f64))>)> = BTreeMap::new();
    let sites = |n: roxmltree::Node| -> Vec<String> { ["data-rv-from-site", "data-rv-to-site", "data-rv-site"].iter().flat_map(|k| n.attribute(*k).unwrap_or("").split_whitespace()).map(str::to_owned).collect::<Vec<_>>() };
    for n in doc.descendants().filter(|n| n.attribute("data-rv-id").is_some()) {
        let a = |k: &str| n.attribute(k).unwrap_or("").to_owned();
        if let (Some(id), Some(label)) = (n.attribute("data-rv-var"), n.attribute("data-rv-label")) {
            g.labels.insert(id.to_owned(), label.to_owned());
        }
        let id = a("data-rv-id");
        let base = id.split('/').next().unwrap_or("").to_owned();
        let hash = n.attribute("data-hash")
            .or_else(|| n.descendants().find_map(|c| c.attribute("data-hash"))).unwrap_or("").to_owned();
        let claims_reference = n.attribute("data-tooltip-text").is_some_and(|text|
            ["holds a reference", "holds a mutable reference", "holds an immutable reference", "holds a shared reference"]
                .iter().any(|claim| text.contains(claim)));
        for c in n.descendants() {
            for (k, axis) in [("x", 'x'), ("cx", 'x'), ("x1", 'x'), ("x2", 'x'), ("y", 'y'), ("cy", 'y'), ("y1", 'y'), ("y2", 'y')] {
                if let Some(v) = c.attribute(k).and_then(|v| v.parse::<f64>().ok()) {
                    g.coords.push((id.clone(), axis, v));
                }
            }
        }
        match n.attribute("data-rv-kind").unwrap_or("") {
            "dot" => {
                // (V2: one mark can be two circles, a guard's test and, below
                // it, the move once the guard holds.)
                for c in n.descendants().filter(|c| c.has_tag_name("circle")) {
                    let radius = num(c, "r");
                    g.dots.push(Dot {
                        id: id.clone(), var: a("data-rv-var"), hash: hash.clone(), x: num(c, "cx"), y: num(c, "cy"), line: a("data-rv-line"), radius,
                        painted_radius: radius + c.attribute("stroke-width")
                            .and_then(|width| width.trim_end_matches("px").parse::<f64>().ok()).unwrap_or(1.0) / 2.0,
                        events: a("data-rv-event").split(' ').filter(|e| !e.is_empty()).map(str::to_owned).collect(),
                        tip: a("data-tooltip-text"),
                    });
                }
            }
            "line" => {
                let ls: Vec<_> = n.descendants().filter(|c| c.has_tag_name("line")).map(ends).collect();
                let (p, q) = match ls.as_slice() {
                    [l] => *l,
                    // (V2: held, then lent from a row in between: two pieces
                    // of one stroke, end to end.)
                    [l, m] if near(l.1, m.0) => (l.0, m.1),
                    [l, m] => (mid(l.0, m.0), mid(l.1, m.1)),
                    _ => continue,
                };
                g.segs.push(Seg {
                    id, var: a("data-rv-var"), hash, main: true, arm_rows: None, sites: sites(n), rule: a("data-rv-rule"),
                    leg: a("data-rv-leg"), imaginary: false, claims_reference, exit_stub: false, incoming: false,
                    state: a("data-rv-state"), a: p, b: q,
                });
            }
            "branch_line" => {
                if n.parent().is_some_and(is_branch_group) {
                    continue;
                }
                let (part, points, hash) = if is_branch_group(n) {
                    let Some((stroke_hash, lines)) = branch_group_lines(n) else { continue };
                    let points = match lines.as_slice() {
                        [line] => ends(*line),
                        [a, b] => {
                            let (a, b) = (ends(*a), ends(*b));
                            (mid(a.0, b.0), mid(a.1, b.1))
                        }
                        _ => unreachable!("a grouped arm has one lent line or two hollow sides"),
                    };
                    ("line", points, stroke_hash.to_owned())
                } else {
                    // (V2: a jump's stroke, from a `break` to where its
                    // path goes on, is one `<line>` with no parts.)
                    let part = match n.attribute("data-rv-part") {
                        Some(part @ ("line" | "side1" | "side2")) => part,
                        None if n.has_tag_name("line") && n.attribute("data-rv-jump").is_some() => "line",
                        _ => continue,
                    };
                    let Some(points) = part_stroke(n, part) else { continue };
                    (part, points, hash)
                };
                let order = arms.len();
                let e = arms.entry(base.clone()).or_insert_with(|| (order, Seg {
                    id: base, var: a("data-rv-var"), hash, main: false, sites: sites(n), rule: a("data-rv-rule"),
                    leg: a("data-rv-leg"),
                    imaginary: n.parent().is_some_and(|g| g.attribute("data-rv-cause") == Some("imaginary")),
                    claims_reference,
                    // (A lent stub is one line in its group: read its lines.)
                    incoming: n.attribute("data-rv-incoming").is_some(),
                    exit_stub: n.attribute("data-rv-exit-stub").is_some() || n.descendants().any(|c| c.attribute("data-rv-exit-stub").is_some()),
                    arm_rows: n.parent().and_then(|g| g.attribute("data-arm-rows")).map(str::to_owned),
                    state: a("data-rv-state"), a: (0.0, 0.0), b: (0.0, 0.0),
                }, BTreeMap::new()));
                // (V2: a lent stroke that was hollow keeps its two parts as
                // hit areas; the first one paints the one centre line.)
                let lent = n.has_tag_name("g") && n.children().any(|l| l.has_tag_name("line") && l.attribute("class") == Some("lent"));
                e.2.insert(if lent { "line" } else { part }.to_owned(), points);
            }
            "bracket" if claims_reference => {
                if let Some((start, end)) = n.attribute("data-rv-reference-span").and_then(|span| span.split_once(':')) {
                    let (start, end) = (start.parse().unwrap(), end.parse().unwrap());
                    g.brackets.push((id, hash, (start, end)));
                }
            }
            "stop_bar" if n.attribute("data-rv-part").is_none() => {
                let ((x1, y1), (x2, y2)) = ends(n);
                g.stops.push((hash, mid((x1, y1), (x2, y2))));
            }
            "arrow" => {
                let mut pieces = Vec::new();
                let mut hops = Vec::new();
                let mut miters = Vec::new();
                for c in n.descendants().filter(|c| c.attribute("class").is_some_and(|k| k.split(' ').any(|k| k == "arrow-shaft"))) {
                    let (straight, arcs) = if c.has_tag_name("polyline") {
                        let p = points(c.attribute("points").unwrap_or(""));
                        (p.windows(2).map(|w| (w[0], w[1])).collect(), Vec::new())
                    } else {
                        path_parts(c.attribute("d").unwrap_or(""))
                    };
                    miters.extend(arrow_cost::shaft_miters(&straight, &arcs.iter().map(Hop::arc).collect::<Vec<_>>()));
                    pieces.extend(straight);
                    hops.extend(arcs);
                }
                let tri = n.descendants()
                    .find(|c| c.attribute("class").is_some_and(|k| k.split(' ').any(|k| k == "arrow-head")))
                    .map(|c| points(c.attribute("points").unwrap_or(""))).unwrap_or_default();
                let head = tri.get(1).copied();
                let arcs = hops.iter().map(Hop::arc).collect();
                g.arrows.push(Arrow {
                    id, var: a("data-rv-var"), to: a("data-rv-to"), line: a("data-rv-line"),
                    event: a("data-rv-event"), tip: a("data-tooltip-text"), effect: a("data-rv-effect"), pieces, hops, arcs, miters, head, tri,
                });
            }
            "fn" => g.logos.push(Logo {
                event: a("data-rv-event"), id, var: a("data-rv-var"), to: a("data-rv-to"), line: a("data-rv-line"),
                x: num(n, "x"), y: num(n, "y"), tip: a("data-tooltip-text"),
            }),
            "header" => g.headers.push(a("data-rv-var")),
            _ => {}
        }
    }
    let mut arms: Vec<_> = arms.into_values().collect();
    arms.sort_by_key(|(order, _, _)| *order);
    for (_, mut seg, parts) in arms {
        let (p, q) = match (parts.get("line"), parts.get("side1"), parts.get("side2")) {
            (Some(l), _, _) => *l,
            (None, Some(s), Some(t)) => (mid(s.0, t.0), mid(s.1, t.1)),
            _ => continue,
        };
        seg.a = p;
        seg.b = q;
        g.segs.push(seg);
    }
    g
}

impl Geo {
    fn selected_label(&self, identity: &str, selector: &str) -> bool {
        identity == selector || self.labels.get(identity).is_some_and(|label| label == selector)
    }

    /// Centre-line endpoints and code-panel arm rows, in drawing order.
    pub fn branch_segments<'a>(&'a self, var: &'a str) -> impl Iterator<Item = (Pt, Pt, Option<&'a str>)> + 'a {
        self.segs.iter().filter(move |s| !s.main && self.selected_label(&s.var, var))
            .map(|s| (s.a, s.b, s.arm_rows.as_deref()))
    }

    /// Centre-line endpoints of branch (lane) segments in the given state.
    pub fn branch_segments_in<'a>(&'a self, var: &'a str, state: &'a str) -> impl Iterator<Item = (Pt, Pt)> + 'a {
        self.segs.iter().filter(move |s| !s.main && self.selected_label(&s.var, var) && s.state == state)
            .map(|s| (s.a, s.b))
    }

    /// Centre-line endpoints of main column segments in the given state.
    pub fn main_segments<'a>(&'a self, var: &'a str, state: &'a str) -> impl Iterator<Item = (Pt, Pt)> + 'a {
        self.segs.iter().filter(move |s| s.main && self.selected_label(&s.var, var) && s.state == state)
            .map(|s| (s.a, s.b))
    }

    /// Whether a drawn path runs down a column from one of its dots on
    /// line `from` to one on line `to`: strokes that touch end to end, the
    /// grey ones that pass another arm's rows included. A gap ends the path.
    pub fn path_leads(&self, var: &str, from: &str, to: &str) -> bool {
        let dots = |line: &'_ str| -> Vec<&Dot> {
            self.dots.iter().filter(|d| self.selected_label(&d.var, var) && d.line == line).collect()
        };
        let targets = dots(to);
        dots(from).iter().any(|start| self.path_down(&start.var, (start.x, start.y), start.radius + 1.0, |p, s| {
            targets.iter().any(|d| d.var == start.var && d.y > start.y && d.y >= p.1 - TOL
                && dist_to_segment((d.x, d.y), s.a, s.b) <= d.radius + 1.0)
        }))
    }

    /// Whether a drawn path runs down from one of a column's lanes on line
    /// `from` into another lane on line `to`. The column needs no dot on
    /// either; a dot of any column tells where the line is.
    pub fn path_changes_lane(&self, var: &str, from: &str, to: &str) -> bool {
        let row = |line: &str| self.dots.iter().find(|d| d.line == line).map(|d| d.y);
        let (Some(from), Some(to)) = (row(from), row(to)) else { return false };
        // Where a stroke that runs down passes a row. (A drop's dot is up to
        // 3 px off it.)
        let at = |s: &Seg, y: f64| {
            let (top, low) = if s.a.1 <= s.b.1 { (s.a, s.b) } else { (s.b, s.a) };
            (low.1 - top.1 > TOL && top.1 - 3.0 <= y && y <= low.1 + 3.0)
                .then(|| top.0 + (low.0 - top.0) * ((y - top.1) / (low.1 - top.1)).clamp(0.0, 1.0))
        };
        self.segs.iter().filter(|s| self.selected_label(&s.var, var)).any(|first| {
            at(first, from).is_some_and(|x| self.path_down(&first.var, (x, from), 3.0, |_, s| {
                at(s, to).is_some_and(|other| (other - x).abs() > 6.0)
            }))
        })
    }

    /// Follow the strokes of column `var` down from `start` (`reach` is how
    /// far off it the first one may be), until `found` holds for one that is
    /// entered at the given point.
    fn path_down(&self, var: &str, start: Pt, reach: f64, found: impl Fn(Pt, &Seg) -> bool) -> bool {
        let segs: Vec<&Seg> = self.segs.iter().filter(|s| s.var == var).collect();
        let mut seen = vec![false; segs.len()];
        // False for a stroke whose ends can't be read (NaN).
        let on = |p: Pt, s: &Seg, reach: f64| dist_to_segment(p, s.a, s.b) <= reach;
        let mut open = vec![(start, reach)];
        while let Some((p, reach)) = open.pop() {
            for (i, s) in segs.iter().enumerate() {
                if seen[i] || !on(p, s, reach) {
                    continue;
                }
                let low = if s.a.1 > s.b.1 { s.a } else { s.b };
                if low.1 < p.1 - reach {
                    continue;
                }
                if (s.a.1 - s.b.1).abs() > TOL && low.1 <= p.1 + TOL {
                    continue; // it ends here, coming from above
                }
                seen[i] = true;
                if found(p, s) {
                    return true;
                }
                let ends = if (s.a.1 - s.b.1).abs() > TOL { vec![low] } else { vec![s.a, s.b] };
                open.extend(ends.into_iter().map(|e| (e, 1.0)));
            }
        }
        false
    }

    /// How many arrows go below both of their ends: those `arrow-past-later-row`
    /// has something to say about.
    pub fn dipping_arrows(&self) -> usize {
        self.arrows.iter().filter(|a| a.dip().is_some()).count()
    }

    /// Check that the shaft starts at the source dot and the head reaches
    /// the target dot. Both are set back a few pixels from the dot centres.
    pub fn arrow_connects(
        &self,
        var: &str,
        to: &str,
        line: &str,
        (from, target): (Pt, Pt),
        matches_tip: impl Fn(&str) -> bool,
    ) -> bool {
        self.arrows.iter().any(|a| {
            self.selected_label(&a.var, var) && self.selected_label(&a.to, to) && a.line == line && matches_tip(&a.tip)
                && a.pieces.first().is_some_and(|&(start, _)| len(start, from) <= ARROW_REACH)
                && a.head.is_some_and(|head| len(head, target) <= ARROW_REACH)
        })
    }

    fn endpoint_dots(&self, a: &Arrow) -> Option<(&Dot, &Dot)> {
        let dot = |var: &str, point| self.dots.iter()
            .find(|d| d.var == var && d.line == a.line && len((d.x, d.y), point) <= ARROW_REACH);
        dot(&a.var, a.pieces.first()?.0).zip(dot(&a.to, a.head?))
    }

    /// The drawn columns at the arrow ends, when each end reaches a
    /// unique dot. A label can appear on several different columns.
    pub(super) fn arrow_column_hashes(&self, id: &str) -> Option<(&str, &str)> {
        let arrow = self.arrows.iter().find(|arrow| arrow.id == id)?;
        let hash = |var: &str, end: Pt| {
            let mut dots = self.dots.iter().filter(|d| {
                d.var == var && d.line == arrow.line && len((d.x, d.y), end) <= ARROW_REACH
            });
            let dot = dots.next()?;
            (dots.next().is_none() && !dot.hash.is_empty()).then_some(dot.hash.as_str())
        };
        hash(&arrow.var, arrow.pieces.first()?.0).zip(hash(&arrow.to, arrow.head?))
    }

    /// Straight shaft pieces and hop chords must stay on the event row.
    pub fn arrow_stays_on_row(&self, var: &str, to: &str, line: &str, event: &str, crossed: &[&str]) -> bool {
        self.arrows.iter().any(|a| {
            if !self.selected_label(&a.var, var) || !self.selected_label(&a.to, to) || a.line != line || a.event != event {
                return false;
            }
            let Some((source, target)) = self.endpoint_dots(a) else { return false };
            let (left, right) = (source.x.min(target.x), source.x.max(target.x));
            let row = source.y;
            row == target.y && a.head.is_some_and(|h| (h.1 - row).abs() < 1e-8)
                && a.pieces.iter().all(|(p, q)| (p.1 - row).abs() < 1e-8 && (q.1 - row).abs() < 1e-8)
                && a.hops.iter().all(|h| h.is_horizontal_semicircle() && h.chord.0.1 == row)
                && a.path_points().all(|(x, y)| (left - 0.01..=right + 0.01).contains(&x) && (y - row).abs() <= 15.0)
                && crossed.iter().all(|col| a.hops.iter().any(|hop| {
                    let center = mid(hop.chord.0, hop.chord.1);
                    self.dots.iter().any(|d| self.selected_label(&d.var, col) && d.line == line && near((d.x, d.y), center))
                        || self.segs.iter().any(|s| !s.main && self.selected_label(&s.var, col)
                            && off_piece(center, s.a, s.b) <= TOL)
                }))
        })
    }

    /// On a displaced track, a hop leaves a gap in the straight shaft where
    /// the branch leg crosses. Derive the intersection from the drawn leg.
    /// (D81.3: the return may end on an arm's port below its source row,
    /// where borrowck ends the loan; it never ends above it.)
    pub fn return_clears_off_row_legs(&self, var: &str, to: &str, line: &str, branch: &str) -> bool {
        self.arrows.iter().any(|a| {
            if !self.selected_label(&a.var, var) || !self.selected_label(&a.to, to) || a.line != line || a.event != "static_die" { return false }
            let Some((source, target)) = self.endpoint_dots(a) else { return false };
            if target.y < source.y { return false }
            let mut legs = self.segs.iter().filter(|s| !s.main && self.selected_label(&s.var, branch)).peekable();
            legs.peek().is_some() && legs.all(|s| a.pieces.iter().all(|&(p, q)| {
                if p.1 == source.y || p.1 != q.1 || s.a.1 == s.b.1 { return true }
                let t = (p.1 - s.a.1) / (s.b.1 - s.a.1);
                let x = s.a.0 + t * (s.b.0 - s.a.0);
                !(0.0..=1.0).contains(&t) || x < p.0.min(q.0) || x > p.0.max(q.0)
            }))
        })
    }

    /// Keep every route between the columns it connects, with room for a
    /// short head approach from the far side.
    pub fn arrows_stay_between_columns(&self, from: &str, to: &str, line: &str, jog: f64) -> bool {
        let mut arrows = self.arrows.iter().filter(|a| self.selected_label(&a.var, from) && self.selected_label(&a.to, to) && a.line == line).peekable();
        arrows.peek().is_some() && arrows.all(|a| {
            let Some((source, target)) = self.endpoint_dots(a) else { return false };
            let span = (source.x.min(target.x) - jog)..=(source.x.max(target.x) + jog);
            a.pieces.iter().flat_map(|&(p, q)| [p, q])
                .chain(a.tri.iter().copied())
                .chain(a.hops.iter().flat_map(|hop| [hop.chord.0, hop.chord.1]))
                .all(|(x, _)| span.contains(&x))
        })
    }
}

#[derive(Default)]
pub struct TrunkChecks {
    pub strokes: usize,
    pub proven: usize,
    pub connectivity: Vec<String>,
    pub dot_gaps: Vec<String>,
    pub dead_reference_claims: Vec<String>,
    pub past_stop: Vec<String>,
    pub provenance: Vec<String>,
}

impl Geo {
    pub fn boundary_gaps(&self) -> &[BoundaryGap] {
        &self.gaps
    }

    pub fn check_trunk(&self, column: Option<&str>) -> TrunkChecks {
        self.check_row_plan(column, true)
    }

    pub fn check_arms(&self, column: Option<&str>) -> TrunkChecks {
        self.check_row_plan(column, false)
    }

    fn check_row_plan(&self, column: Option<&str>, trunk: bool) -> TrunkChecks {
        let mut result = TrunkChecks::default();
        let dead_in_span = |hash: &str, leg: &str, start: f64, end: f64| {
            self.dead_reference_rows.iter().find(|(col, path, y)|
                col == hash && path == leg && start - TOL <= *y && *y < end - TOL)
        };
        if trunk {
            for (id, hash, (start, end)) in &self.brackets {
                if let Some((_, _, y)) = dead_in_span(hash, "", *start, *end) {
                    result.dead_reference_claims.push(format!("{id} claims a reference at {y}"));
                }
            }
        }
        for gap in self.gaps.iter().filter(|gap| gap.leg.is_empty() == trunk && column.is_none_or(|var| self.selected_label(&gap.column, var))) {
            let (start, end) = gap.ends;
            let marked = |y: f64| self.dots.iter().any(|dot| dot.hash == gap.hash && (dot.y - y).abs() <= TOL
                && ((dot.x - gap.x).abs() <= TOL || gap.x.is_nan() || !trunk && is_fork_or_join(dot)));
            let painted = self.segs.iter().any(|stroke| stroke.main == trunk && stroke.hash == gap.hash
                && stroke.leg == gap.leg && stroke.a.1.min(stroke.b.1) < end - TOL
                && start + TOL < stroke.a.1.max(stroke.b.1));
            if end > start + TOL && marked(start) && marked(end) && !painted {
                result.dot_gaps.push(format!("{} {} {}", gap.column, gap.leg, gap.between));
            }
        }
        for s in self.segs.iter().filter(|s| s.main == trunk && !s.imaginary && column.is_none_or(|var| self.selected_label(&s.var, var))) {
            // (An inactive arm's gray stretch, `inactive_arm`, says only
            // which arm the rows are for: no state, so no cell to come from.)
            // (Its ends are still checked below.)
            let states = s.rule != "inactive_arm";
            result.strokes += usize::from(states);
            // (rowplan, D80: a stroke's provenance is the MIR sites it is
            // drawn from, its span identity. The row plan's `data-rv-cell`
            // metadata this read went with the replay renderer (74f4d9dd);
            // a stroke the lane plan drew from no site says so with
            // `data-rv-origin="unbound_stroke:…"` and names none.)
            if states && !s.sites.is_empty() {
                result.proven += 1;
            } else if states {
                result.provenance.push(format!("{} names no site it is drawn from (rule {:?})", s.id, s.rule));
            }
            let same_column = |hash: &str| hash == s.hash;
            if s.claims_reference {
                if let Some((_, _, y)) = dead_in_span(&s.hash, &s.leg, s.a.1.min(s.b.1), s.a.1.max(s.b.1)) {
                    result.dead_reference_claims.push(format!("{} claims a reference at {y}", s.id));
                }
            }
            for end in [s.a, s.b] {
                // (The same question as `check`'s line-ends-nowhere, asked of
                // every stroke: `check` leaves out one drawn over a longer one.)
                let meets = anchored(self, s, end, end.1 <= s.a.1.min(s.b.1));
                if !meets {
                    result.connectivity.push(format!("{} at ({:.1}, {:.1})", s.id, end.0, end.1));
                }
            }
            if !s.state.ends_with("_uninit") && s.state != "resource_moved" {
                for (hash, leg, p, kind) in &self.plan_stops {
                    if same_column(hash) && *leg == s.leg && (!trunk || (s.a.0 - p.0).abs() <= TOL)
                        && s.a.1.min(s.b.1) + TOL < p.1 && p.1 < s.a.1.max(s.b.1) - TOL
                    {
                        result.past_stop.push(format!("{} crosses {kind} at {:.1}", s.id, p.1));
                    }
                }
            }
        }
        result
    }
}

fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0) };
    len(p, (a.0 + t * dx, a.1 + t * dy))
}

pub fn near(p: (f64, f64), q: (f64, f64)) -> bool {
    (p.0 - q.0).abs() <= TOL && (p.1 - q.1).abs() <= TOL
}

use arrow_cost::{along, dist as len, mid};

/// Whether the segment a–b lies within the segment c–d (a stretch drawn
/// twice, like an arm's own row over the rest of its column, #845).
fn within(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let l = len(c, d);
    [a, b].iter().all(|&p| along(p, c, d, TOL).is_some_and(|t| t >= -TOL && t <= l + TOL))
}

/// How far `c` is from the segment p–q.
pub(super) fn off_piece(c: (f64, f64), p: (f64, f64), q: (f64, f64)) -> f64 {
    arrow_cost::off_piece(c, (p, q))
}

type Pt = (f64, f64);

fn is_fork_or_join(d: &Dot) -> bool {
    d.events.iter().any(|e| e == "branch" || e == "branch_join")
}

/// A field's column and its struct's (`p` and `p.name`, `p.name` and
/// `p.name.0`).
fn family(a: &str, b: &str) -> bool {
    a != b && (a.strip_prefix(b).is_some_and(|r| r.starts_with('.')) || b.strip_prefix(a).is_some_and(|r| r.starts_with('.')))
}

/// The arrow invariants' violations (`arrow_cost::findings`), told by the
/// marks' ids.
fn arrow_findings(g: &Geo) -> Vec<(&'static str, String)> {
    use arrow_cost::{Invariant as I, On};
    let fmt = |p: (f64, f64)| format!("({:.1}, {:.1})", p.0, p.1);
    let line = |l: &str| l.parse().unwrap_or(usize::MAX);
    let between = |var: &String, to: &String| var != to && g.headers.contains(var) && g.headers.contains(to);
    let mut marks: Vec<arrow_cost::Mark<'_, &str>> = g.arrows.iter().map(|a| arrow_cost::Mark {
        var: &a.var, to: &a.to, line: line(&a.line), event: &a.event, tip: &a.tip, effect: &a.effect,
        from: Some(a.var.as_str()), into: Some(a.to.as_str()), between: between(&a.var, &a.to),
        pieces: &a.pieces, arcs: &a.arcs, miters: a.miters.clone(), tri: &a.tri, logo: None,
    }).collect();
    marks.extend(g.logos.iter().map(|l| arrow_cost::Mark {
        var: &l.var, to: &l.to, line: line(&l.line), event: &l.event, tip: &l.tip, effect: "",
        from: Some(l.var.as_str()), into: Some(l.to.as_str()), between: false,
        pieces: &[], arcs: &[], miters: Vec::new(), tri: &[], logo: Some((l.x, l.y)),
    }));
    let scene = arrow_cost::Scene {
        marks,
        dots: g.dots.iter().map(|d| arrow_cost::Dot {
            x: d.x, y: d.y, col: d.var.as_str(), line: line(&d.line), radius: d.radius, painted_radius: d.painted_radius,
        }).collect(),
        segs: g.segs.iter().map(|s| (s.a, s.b)).collect(),
        stops: g.stops.iter().map(|&(_, c)| c).collect(),
    };
    let n = g.arrows.len();
    let id = |m: usize| if m < n { &g.arrows[m].id } else { &g.logos[m - n].id };
    // (V2: a guard's mark has a second circle for the move, and the arrow
    // starts at its centre. Whether the circle covers that tail is
    // `arrow-tail-in-dot`'s question; here only the rest of the shaft
    // must keep clear.)
    let starts_at = |m: usize, d: &Dot| g.arrows.get(m).is_some_and(|a| a.var == d.var
        && a.pieces.first().is_some_and(|&(p, _)| near(p, (d.x, d.y)))
        && a.pieces[1..].iter().all(|&piece| arrow_cost::off_piece((d.x, d.y), piece) > d.painted_radius + 1.0 + arrow_cost::SHAFT_HALF));
    arrow_cost::findings(&scene).into_iter().filter(|f| match f.on {
        On::Dot(d) if f.invariant == I::ShaftThroughMark => !starts_at(f.mark, &g.dots[d]),
        _ => true,
    }).map(|f| {
        let a = id(f.mark);
        let text = match (f.invariant, f.on) {
            (I::ArrowsOverlap, On::Mark(b)) => format!("{a} and {} share {:.0} px", id(b), f.px),
            (I::MarksOnOneSpot, On::Mark(b)) => format!("{a} and {} at {}", id(b), fmt(f.at)),
            (I::HeadsOrLogosOverlap, On::Mark(b)) if f.mark >= n && b >= n => format!("logo {a} on logo {}", id(b)),
            (I::HeadsOrLogosOverlap, On::Mark(b)) if f.mark >= n => format!("logo {a} on {}", id(b)),
            (I::HeadsOrLogosOverlap, On::Mark(b)) =>
                format!("head of {a} on {} of {}", if f.head { "the head" } else { "the shaft" }, id(b)),
            (I::ArrowAlongLeg, On::Seg(s)) if f.head => format!("head of {a} lies along {} for {} px", g.segs[s].id, f.px),
            (I::ArrowAlongLeg, On::Seg(s)) => format!("{a} runs along {} for {:.0} px", g.segs[s].id, f.px),
            (I::ShaftThroughMark, On::Dot(d)) => format!("{a} runs through {} at {}", g.dots[d].id, fmt(f.at)),
            (I::ShaftThroughMark, On::Stop(s)) => format!("{a} runs along the stop bar of column {} at {}", g.stops[s].0, fmt(f.at)),
            (I::ArrowNearDot, On::Dot(d)) => format!("{a} passes too close to {} at {}", g.dots[d].id, fmt(f.at)),
            (I::ArrowsEndToEnd, On::Mark(b)) => format!("{} runs on from the head of {a} at {}", id(b), fmt(f.at)),
            (I::ArrowInGutter, _) => format!("{a} at {} runs left of {:.1}", fmt(f.at), f.px),
            (i, on) => format!("{a} on {on:?} ({})", i.name()),
        };
        (f.invariant.name(), text)
    }).collect()
}

/// Whether `s` is the slant to an exit's own mark (V2 marks it
/// `data-rv-incoming`, not as an exit's stub): it ends on a dot of the
/// column that nothing leaves. The slant to an arm's first dot, which the
/// arm goes on from, belongs on the fork's dot.
fn exit_slant(g: &Geo, s: &Seg) -> bool {
    let (_, foot) = if s.a.1 <= s.b.1 { (s.a, s.b) } else { (s.b, s.a) };
    let leaves = |a: Pt, b: Pt| near(if a.1 <= b.1 { a } else { b }, foot) && len(a, b) >= TOL;
    s.incoming && g.dots.iter().any(|d| d.hash == s.hash && near(foot, (d.x, d.y)))
        && !g.segs.iter().any(|o| o.hash == s.hash && leaves(o.a, o.b))
        && !g.bare.iter().any(|o| o.hash == s.hash && leaves(o.a, o.b))
}

/// Whether the end `end` of `s` (its upper one, if `top`) is at something:
/// a dot, a stop or another stroke of its column.
fn anchored(g: &Geo, s: &Seg, end: Pt, top: bool) -> bool {
    // (Not the same stroke drawn a second time: it hangs where `s` hangs.)
    let twin = |o: &Seg| near(o.a, s.a) && near(o.b, s.b) || near(o.a, s.b) && near(o.b, s.a);
    let col = || g.segs.iter().filter(|o| o.hash == s.hash && !twin(o));
    g.dots.iter().any(|d| d.hash == s.hash && (near(end, (d.x, d.y))
            // (V2: a guard's level way back stops at the dot's side,
            // inside its circle.)
            || (s.a.1 - s.b.1).abs() < TOL && (end.1 - d.y).abs() < TOL && len(end, (d.x, d.y)) < d.radius))
        || col().any(|o| near(end, o.a) || near(end, o.b))
        || g.stops.iter().any(|(h, p)| *h == s.hash && near(end, *p))
        // (V2: a bare stroke goes on from here. Not the segment's
        // own paint, which ends where the segment does.)
        || g.bare.iter().any(|b| b.hash == s.hash && !within(b.a, b.b, s.a, s.b) && !within(s.a, s.b, b.a, b.b)
            && (near(end, b.a) || near(end, b.b)))
        // (geo7a2: an exit's stub leaves the line it goes on from a
        // point on that line, a slant above the exit's row.)
        || ((s.exit_stub || top && exit_slant(g, s)) && col().any(|o| !o.exit_stub && along(end, o.a, o.b, TOL).is_some_and(|t| t >= -TOL && t <= len(o.a, o.b) + TOL)))
        // A struct's column stops on the row its field is moved out
        // (and starts again where the field gets a value back): the
        // event is on the field's dot.
        || (s.main && g.dots.iter().any(|d| (d.y - end.1).abs() <= TOL && family(&d.var, &s.var)))
}

/// One circle of a dot, whether a line of its column reaches it, and
/// whether one goes on below it.
#[derive(Clone)]
pub(super) struct Reached { pub label: String, pub goes_on: bool, pub id: String, pub hash: String, pub var: String, pub at: Pt, pub line: String, pub events: Vec<String>, pub tip: String, pub by_line: bool }

/// Every dot's circles. A line through a circle's centre reaches it, and so
/// does one that ends inside it (a guard's way back, a dashed line that
/// starts at the rim). One that passes beside the centre doesn't.
pub(super) fn dots_reached(g: &Geo) -> Vec<Reached> {
    g.dots.iter().map(|d| {
        let reaches = |a: Pt, b: Pt| {
            let c = (d.x, d.y);
            dist_to_segment(c, a, b) <= TOL || len(a, c) < d.painted_radius || len(b, c) < d.painted_radius
        };
        let goes_on = g.segs.iter().filter(|s| s.hash == d.hash).map(|s| (s.a, s.b))
            .chain(g.bare.iter().filter(|s| s.hash == d.hash).map(|s| (s.a, s.b)))
            .any(|(a, b)| reaches(a, b) && a.1.max(b.1) > d.y + d.painted_radius);
        let by_line = g.segs.iter().any(|s| s.hash == d.hash && !s.imaginary && reaches(s.a, s.b))
            || g.bare.iter().any(|s| s.hash == d.hash && reaches(s.a, s.b));
        Reached { label: g.labels.get(&d.var).cloned().unwrap_or_else(|| d.var.clone()), goes_on, id: d.id.clone(), hash: d.hash.clone(), var: d.var.clone(), at: (d.x, d.y), line: d.line.clone(), events: d.events.clone(), tip: d.tip.clone(), by_line }
    }).collect()
}

/// Whether the column `hash` has a line at the height `y` that comes from
/// above it.
pub(super) fn line_at(g: &Geo, hash: &str, y: f64) -> bool {
    g.segs.iter().filter(|s| s.hash == hash && !s.imaginary).map(|s| (s.a, s.b))
        .chain(g.bare.iter().filter(|s| s.hash == hash).map(|s| (s.a, s.b)))
        .any(|(a, b)| a.1.min(b.1) < y - TOL && a.1.max(b.1) >= y - TOL)
}

/// Every geometric violation in one timeline: (invariant, what and where).
pub fn check(g: &Geo) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let fmt = |p: (f64, f64)| format!("({:.1}, {:.1})", p.0, p.1);

    for s in &g.segs {
        if len(s.a, s.b) < TOL {
            continue;
        }
        let col = || g.segs.iter().filter(|o| o.hash == s.hash);
        // Drawn twice: the longer segment's ends are checked.
        if col().any(|o| !std::ptr::eq(o, s) && len(o.a, o.b) > len(s.a, s.b) + TOL && within(s.a, s.b, o.a, o.b)) {
            continue;
        }
        let (top, bottom) = if s.a.1 <= s.b.1 { (s.a, s.b) } else { (s.b, s.a) };
        for (end, inv) in [(top, "line-starts-nowhere"), (bottom, "line-ends-nowhere")] {
            let anchored = anchored(g, s, end, inv == "line-starts-nowhere");
            if !anchored {
                out.push((inv, format!("{} at {}: no dot or other segment of {} there", s.id, fmt(end), s.var)));
            }
        }
    }

    // A bare stroke starts and ends at something too.
    for (i, s) in g.bare.iter().enumerate() {
        if g.segs.iter().any(|o| o.hash == s.hash && (within(s.a, s.b, o.a, o.b) || within(o.a, o.b, s.a, s.b))) {
            continue; // the paint of a segment, checked above
        }
        for (end, inv) in [(s.a, "line-starts-nowhere"), (s.b, "line-ends-nowhere")] {
            // (A dashed one starts at its dot's rim.)
            let anchored = g.dots.iter().any(|d| d.hash == s.hash && len(end, (d.x, d.y)) < d.painted_radius)
                || g.stops.iter().any(|(h, p)| *h == s.hash && near(end, *p))
                || g.segs.iter().any(|o| o.hash == s.hash && (near(end, o.a) || near(end, o.b)
                    || s.stub && dist_to_segment(end, o.a, o.b) <= TOL))
                || g.bare.iter().enumerate().any(|(j, o)| i != j && o.hash == s.hash && (near(end, o.a) || near(end, o.b)
                    || s.stub && dist_to_segment(end, o.a, o.b) <= TOL));
            if !anchored {
                let var = g.segs.iter().find(|o| o.hash == s.hash).map(|o| &o.var)
                    .or_else(|| g.dots.iter().find(|d| d.hash == s.hash).map(|d| &d.var)).map_or("?", |v| v.as_str());
                out.push((inv, format!("bare stroke of {var} at {}: no dot or other segment there", fmt(end))));
            }
        }
    }

    // A segment that runs through a fork or join dot and on past it, instead
    // of ending there (#1278's `else if` stub).
    for d in g.dots.iter().filter(|d| is_fork_or_join(d)) {
        for s in g.segs.iter().filter(|s| s.hash == d.hash) {
            let l = len(s.a, s.b);
            if let Some(t) = along((d.x, d.y), s.a, s.b, TOL) {
                if t > 2.0 && t < l - 2.0 {
                    out.push(("line-through-fork",
                        format!("{} runs from {} to {}, through {} at {}", s.id, fmt(s.a), fmt(s.b), d.id, fmt((d.x, d.y)))));
                }
            }
        }
    }

    // Two or more legs of one column leaving a point downwards in different
    // directions (a fork), or arriving at it from above (a join), meet at a
    // dot: the conditional's split or join. Without one the diamond starts
    // or ends in mid-line (#1371: a column mutably lent out across an
    // `if let` forked and joined with no dots).
    // (geo7a2: not an exit's stub, which leaves the line it goes on on the
    // exit's row and ends at the exit's own mark: that mark says where the
    // path ends, and the line goes on undivided.)
    let mut forks: Vec<(String, (f64, f64))> = Vec::new();
    for s in g.segs.iter().filter(|s| len(s.a, s.b) >= TOL && !s.exit_stub) {
        for (end, other) in [(s.a, s.b), (s.b, s.a)] {
            let down = other.1 > end.1 + TOL;
            let up = other.1 < end.1 - TOL;
            if !down && !up {
                continue;
            }
            let dir = |p: (f64, f64), q: (f64, f64)| { let l = len(p, q); ((q.0 - p.0) / l, (q.1 - p.1) / l) };
            let d1 = dir(end, other);
            let splits = g.segs.iter().filter(|o| o.hash == s.hash && !std::ptr::eq(*o, s) && len(o.a, o.b) >= TOL && !o.exit_stub)
                .filter_map(|o| if near(end, o.a) { Some(o.b) } else if near(end, o.b) { Some(o.a) } else { None })
                .any(|q| {
                    let same_side = if down { q.1 > end.1 + TOL } else { q.1 < end.1 - TOL };
                    let d2 = dir(end, q);
                    same_side && (d1.0 * d2.1 - d1.1 * d2.0).abs() > 0.05
                });
            if splits && !g.dots.iter().any(|d| d.hash == s.hash && near(end, (d.x, d.y)))
                && !forks.iter().any(|(h, p)| *h == s.hash && near(*p, end)) {
                forks.push((s.hash.clone(), end));
                out.push(("fork-without-dot", format!("{} legs {} at {}, where {} has no dot",
                    s.var, if down { "fork" } else { "join" }, fmt(end), s.var)));
            }
        }
    }

    // The arrow invariants (`arrows-overlap`, `heads-or-logos-overlap`,
    // `arrow-along-leg`, `shaft-through-mark`, `arrow-near-dot`,
    // `arrows-end-to-end`, `arrow-in-gutter`, and two logos on one spot)
    // are the renderer's own arrow cost (`arrow_cost.rs`): what its arrow
    // search keeps a drawing by is what is checked here.
    out.extend(arrow_findings(g));

    // Two marks on one spot with different tooltips: only one can be hovered.
    for (i, d) in g.dots.iter().enumerate() {
        for e in &g.dots[i + 1..] {
            if d.hash == e.hash && (d.x - e.x).abs() < 2.0 && (d.y - e.y).abs() < 2.0 && d.tip != e.tip {
                out.push(("marks-on-one-spot", format!("{} and {} at {}", d.id, e.id, fmt((d.x, d.y)))));
            }
        }
    }

    // An arrow to a column ends at one of its dots. (Not an arrow to a
    // function's logo, nor one to a static or literal drawn beside its own
    // column, `s>s`.)
    for a in &g.arrows {
        let Some(h) = a.head else { continue };
        if a.var == a.to || !g.headers.contains(&a.to)
            || g.logos.iter().any(|l| l.var == a.var && l.to == a.to && l.line == a.line) {
            continue;
        }
        if !g.dots.iter().any(|d| d.var == a.to && len(h, (d.x, d.y)) <= ARROW_REACH) {
            out.push(("arrow-misses-target", format!("{} ends at {}, at no dot of {}", a.id, fmt(h), a.to)));
        }
    }

    // An arrow whose shaft dips below both of its endpoints must not reach or
    // cross a later statement's row (missing lane-row insertion).
    let mut row_ys: BTreeMap<usize, f64> = BTreeMap::new();
    for d in &g.dots {
        if let Ok(line) = d.line.parse::<usize>() {
            if d.y.is_finite() {
                row_ys
                    .entry(line)
                    .and_modify(|y| *y = y.max(d.y))
                    .or_insert(d.y);
            }
        }
    }
    for a in &g.arrows {
        let Ok(line_num) = a.line.parse::<usize>() else { continue };
        let Some((end_hi, max_y)) = a.dip() else { continue };
        if let Some((&later_line, &later_y)) = row_ys
            .range((line_num + 1)..)
            .find(|(_, &y)| y > end_hi + 10.0 && max_y >= y - SHAFT_HALF)
        {
            out.push((
                "arrow-past-later-row",
                format!(
                    "{} dips to y={:.1}, reaching later statement row L{} at y={:.1}",
                    a.id, max_y, later_line, later_y
                ),
            ));
        }
    }

    // Inside the figure.
    let (w, ht) = g.size;
    for a in &g.arrows {
        if let Some(p) = a.painted_points().find(|&(x, y)| x < -1e-8 || x > w + 1e-8 || y < -1e-8 || y > ht + 1e-8) {
            out.push(("outside-figure", format!("{} at {} outside {w} × {ht}", a.id, fmt(p))));
        }
    }
    if w.is_finite() && ht.is_finite() {
        for (id, axis, v) in &g.coords {
            let lim = if *axis == 'x' { w } else { ht };
            if *v < -0.5 || *v > lim + 0.5 {
                out.push(("outside-figure", format!("{id}: {axis} = {v} outside 0..{lim}")));
            }
        }
    }
    out
}

#[cfg(test)]
mod unit {
    use super::*;

    fn invs(body: &str) -> Vec<&'static str> {
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"500px\" height=\"500px\">{body}</svg>");
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let mut v: Vec<_> = check(&parse(&doc)).into_iter().map(|(i, _)| i).collect();
        v.sort();
        v.dedup();
        v
    }
    fn dot(var: &str, x: f64, y: f64, ev: &str) -> String {
        format!("<circle cx=\"{x}\" cy=\"{y}\" r=\"5\" data-hash=\"{var}\" data-tooltip-text=\"{ev} {x} {y}\" \
                 data-rv-id=\"{var}@{x},{y}:dot:{ev}\" data-rv-kind=\"dot\" data-rv-event=\"{ev}\" data-rv-var=\"{var}\"/>")
    }
    /// A main column's hollow segment (two side lines).
    fn line(var: &str, x: f64, y1: f64, y2: f64) -> String {
        format!("<g data-rv-id=\"{var}@{y1}:line\" data-rv-kind=\"line\" data-rv-var=\"{var}\">\
                 <line data-hash=\"{var}\" x1=\"{}\" y1=\"{y1}\" x2=\"{}\" y2=\"{y2}\"/>\
                 <line data-hash=\"{var}\" x1=\"{}\" y1=\"{y1}\" x2=\"{}\" y2=\"{y2}\"/></g>",
                x - 1.75, x - 1.75, x + 1.75, x + 1.75)
    }
    /// A conditional arm's segment: hollow sides 1.75 px either side of
    /// the centre line, plus its hover polygon.
    fn arm(var: &str, n: u32, a: (f64, f64), b: (f64, f64)) -> String {
        let l = len(a, b);
        let (px, py) = (-(b.1 - a.1) / l * 1.75, (b.0 - a.0) / l * 1.75);
        let id = format!("{var}@L1:branch_line:full_privilege#{n}");
        let side = |s: f64, part: &str| format!(
            "<line data-hash=\"{var}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-rv-id=\"{id}/{part}\" \
             data-rv-kind=\"branch_line\" data-rv-part=\"{part}\" data-rv-var=\"{var}\"/>",
            a.0 + s * px, a.1 + s * py, b.0 + s * px, b.1 + s * py);
        format!("{}{}<polygon data-hash=\"{var}\" points=\"0,0 1,1 2,2\" data-rv-id=\"{id}\" data-rv-kind=\"branch_line\" data-rv-var=\"{var}\"/>",
                side(1.0, "side1"), side(-1.0, "side2"))
    }

    #[test]
    fn a_grouped_arm_anchors_the_segment_it_actually_touches() {
        let trunk = line("s", 70.0, 95.0, 155.0);
        let begin = dot("s", 70.0, 95.0, "acquire");
        let end = dot("s", 92.0, 185.0, "move");
        let branch = |strokes: &str| format!(
            r#"{trunk}{begin}{end}
            <g data-rv-id="arm" data-rv-kind="branch_line" data-rv-var="s">
                {strokes}<polygon points="68,155 72,155 94,185 90,185"/>
            </g>"#
        );
        let strokes = r#"
            <line class="hollow" data-hash="s" x1="68.6" x2="90.6" y1="156" y2="186"
                data-rv-kind="branch_line" data-rv-id="arm#2/side1" data-rv-part="side1"/>
            <line class="hollow" data-hash="s" x1="71.4" x2="93.4" y1="154" y2="184"
                data-rv-kind="branch_line" data-rv-id="arm#3/side2" data-rv-part="side2"/>"#;
        assert!(invs(&branch(strokes)).is_empty());
        assert_eq!(invs(&branch("")), ["line-ends-nowhere"]);
        let gap = strokes.replace("y1=\"156\"", "y1=\"163\"").replace("y1=\"154\"", "y1=\"161\"");
        assert_eq!(invs(&branch(&gap)), ["line-ends-nowhere", "line-starts-nowhere"]);
    }

    fn arrow(id: &str, var: &str, to: &str, pts: &str, head: &str) -> String {
        format!("<g data-rv-id=\"{id}\" data-rv-kind=\"arrow\" data-rv-var=\"{var}\" data-rv-to=\"{to}\" \
                 data-rv-line=\"1\" data-tooltip-text=\"{id}\"><polyline class=\"arrow-shaft\" points=\"{pts}\"/>\
                 <polygon class=\"arrow-head\" points=\"{head}\"/></g>")
    }
    fn header(var: &str) -> String {
        format!("<text x=\"10\" y=\"10\" data-rv-id=\"hdr:{var}\" data-rv-kind=\"header\" data-rv-var=\"{var}\">{var}</text>")
    }

    /// `let a = if c { f } else if d { g } else { h };` (#1278): an `else`
    /// arm whose column forks again. Drawn right, the outer arm's leg ends
    /// at the inner fork and the inner join's leg goes on to the outer join.
    fn else_if(stub: bool) -> String {
        let mut s = [
            dot("a", 100.0, 100.0, "branch"), dot("a", 150.0, 130.0, "branch"),
            dot("a", 125.0, 160.0, "acquire"), dot("a", 175.0, 160.0, "acquire"),
            dot("a", 150.0, 190.0, "branch_join"), dot("a", 100.0, 220.0, "branch_join"),
            dot("a", 75.0, 160.0, "acquire"),
            arm("a", 1, (100.0, 100.0), (75.0, 130.0)), arm("a", 2, (75.0, 130.0), (75.0, 190.0)),
            arm("a", 3, (75.0, 190.0), (100.0, 220.0)),
            arm("a", 4, (100.0, 100.0), (150.0, 115.0)),
            arm("a", 5, (150.0, 130.0), (125.0, 160.0)), arm("a", 6, (150.0, 130.0), (175.0, 160.0)),
            arm("a", 7, (125.0, 160.0), (150.0, 190.0)), arm("a", 8, (175.0, 160.0), (150.0, 190.0)),
            arm("a", 9, (150.0, 190.0), (100.0, 220.0)),
        ].concat();
        // The outer arm's column, down to the inner fork, or past it.
        s.push_str(&arm("a", 10, (150.0, 115.0), (150.0, if stub { 145.0 } else { 130.0 })));
        s
    }

    #[test]
    fn one_return_on_two_lines_along_one_track_is_caught() {
        // #1559: the same return (one tooltip) drawn on two lines of an
        // arm, both along the track between the rows, reads as one arrow
        // with two heads. On one line, one tooltip is one arrow.
        let ret = |line: u32, y: f64| format!(
            "<g data-rv-id=\"r>s@L{line}\" data-rv-kind=\"arrow\" data-rv-var=\"r\" data-rv-to=\"s\" \
             data-rv-line=\"{line}\" data-tooltip-text=\"Return from r to s\"><polyline class=\"arrow-shaft\" \
             points=\"400 {y} 390 137 120 137 110 {y}\"/><polygon class=\"arrow-head\" points=\"0,0 1,1 2,2\"/></g>");
        let cols = [header("r"), header("s")].concat();
        // (The heads are stubs: only the shafts matter here.)
        assert!(invs(&[cols.clone(), ret(1, 125.0), ret(2, 150.0)].concat()).contains(&"arrows-overlap"));
        let same_line = ret(1, 150.0).replace("r>s@L1", "r>s@L1#2");
        assert!(!invs(&[cols, ret(1, 125.0), same_line].concat()).contains(&"arrows-overlap"));
    }

    #[test]
    fn two_effects_on_one_shaft_are_caught() {
        // D50, D59 (geoW2): identity, not text, tells two arrows apart.
        // `h.r = &t; h.r = &t;` has two loans of t with one tooltip: drawn
        // on one shaft (the planted pair), only one can be hovered, and the
        // mutation control must fire; one effect drawn as one arrow, or two
        // drawn half a row apart, doesn't.
        let borrow = |id: &str, effect: &str, y: f64| format!(
            "<g data-rv-id=\"{id}\" data-rv-kind=\"arrow\" data-rv-var=\"t\" data-rv-to=\"h.r\" data-rv-event=\"static_borrow\" \
             data-rv-line=\"5\" data-rv-effect=\"{effect}\" data-tooltip-text=\"Immutable borrow from t to h.r\"><polyline class=\"arrow-shaft\" \
             points=\"110 {y} 390 {y}\"/><polygon class=\"arrow-head\" points=\"0,0 1,1 2,2\"/></g>");
        let cols = [header("t"), header("h.r")].concat();
        let planted = [cols.clone(), borrow("t>h.r@L5:arrow:static_borrow", "Borrow@bb0[11]/loan1", 125.0),
            borrow("t>h.r@L5:arrow:static_borrow#2", "Borrow@bb0[18]/loan2", 125.0)].concat();
        assert!(invs(&planted).contains(&"arrows-overlap"));
        let apart = [cols.clone(), borrow("t>h.r@L5:arrow:static_borrow", "Borrow@bb0[11]/loan1", 125.0),
            borrow("t>h.r@L5:arrow:static_borrow#2", "Borrow@bb0[18]/loan2", 140.0)].concat();
        assert!(!invs(&apart).contains(&"arrows-overlap"));
        let one = [cols, borrow("t>h.r@L5:arrow:static_borrow", "Borrow@bb0[11]/loan1", 125.0),
            borrow("t>h.r@L5:arrow:static_borrow#2", "Borrow@bb0[11]/loan1", 125.0)].concat();
        assert!(!invs(&one).contains(&"arrows-overlap"));
    }

    #[test]
    fn a_column_drawn_past_a_fork_is_caught() {
        assert_eq!(invs(&else_if(false)), Vec::<&str>::new());
        assert_eq!(invs(&else_if(true)), vec!["line-ends-nowhere", "line-through-fork"]);
    }

    #[test]
    fn a_fork_or_join_with_no_dot_is_caught() {
        // #1371: the legs of a column lent out across an `if let` forked
        // and joined in mid-line.
        for (gone, inv) in [("branch 150 130", "fork-without-dot"), ("branch_join 100 220", "fork-without-dot")] {
            let body = else_if(false).split_inclusive("/>")
                .filter(|el| !el.contains(&format!("data-tooltip-text=\"{gone}\"")))
                .collect::<String>();
            assert_eq!(invs(&body), vec![inv], "{gone}");
        }
    }

    /// The row plan checks (`check_trunk`) on hand-written columns.
    fn trunk(body: &str) -> TrunkChecks {
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"500px\" height=\"500px\">{body}</svg>");
        parse(&roxmltree::Document::parse(&svg).unwrap()).check_trunk(None)
    }

    #[test]
    fn row_plan_connectivity_takes_a_family_mark_and_still_catches_a_gap() {
        // rowplan: p's column ends on the row its field p.x is moved out
        // (the event is on p.x's dot), as the invariants accept.
        let sited = |l: String| l.replace("data-rv-kind=\"line\"", "data-rv-kind=\"line\" data-rv-from-site=\"1:2\"");
        let partial = [dot("p", 70.0, 95.0, "acquire"), sited(line("p", 70.0, 95.0, 125.0)), dot("p.x", 170.0, 125.0, "move")].concat();
        assert!(trunk(&partial).connectivity.is_empty());
        // Mutation controls: an unrelated column's dot on that row, or the
        // field's dot on another row, anchors nothing.
        assert_eq!(trunk(&partial.replace("p.x", "q")).connectivity.len(), 1);
        assert_eq!(trunk(&partial.replace("cy=\"125\"", "cy=\"155\"")).connectivity.len(), 1);
        // A real gap in one column is still caught at both of its ends.
        let gap = [dot("s", 70.0, 95.0, "acquire"), sited(line("s", 70.0, 95.0, 125.0)), sited(line("s", 70.0, 140.0, 155.0)),
                   dot("s", 70.0, 155.0, "owner_go_out_of_scope")].concat();
        assert_eq!(trunk(&gap).connectivity.len(), 2);
    }

    #[test]
    fn row_plan_provenance_is_the_strokes_sites() {
        // rowplan (D80): a stroke is proven by the MIR sites it names.
        let column = |attrs: &str| [dot("s", 70.0, 95.0, "acquire"),
            line("s", 70.0, 95.0, 125.0).replace("data-rv-kind=\"line\"", &format!("data-rv-kind=\"line\"{attrs}")),
            dot("s", 70.0, 125.0, "owner_go_out_of_scope")].concat();
        let proven = trunk(&column(" data-rv-from-site=\"3:144\" data-rv-to-site=\"3:146\" data-rv-rule=\"observed\""));
        assert_eq!((proven.strokes, proven.proven), (1, 1));
        // Mutation control: the same stroke with its sites stripped.
        let bare = trunk(&column(" data-rv-origin=\"unbound_stroke:observed\" data-rv-rule=\"observed\""));
        assert_eq!((bare.strokes, bare.proven, bare.provenance.len()), (1, 0, 1));
        // An inactive arm's gray stretch states no state: not counted.
        let gray = trunk(&column(" data-rv-rule=\"inactive_arm\""));
        assert_eq!((gray.strokes, gray.proven), (0, 0));
    }

    #[test]
    fn columns_start_and_end_at_dots_or_joints() {
        let ok = [dot("s", 70.0, 95.0, "acquire"), line("s", 70.0, 95.0, 125.0), line("s", 70.0, 125.0, 155.0),
                  dot("s", 70.0, 155.0, "owner_go_out_of_scope")].concat();
        assert_eq!(invs(&ok), Vec::<&str>::new());
        // A gap: the column stops on row 125 and starts again on row 140.
        let gap = ok.replace("y1=\"125\"", "y1=\"140\"");
        assert_eq!(invs(&gap), vec!["line-ends-nowhere", "line-starts-nowhere"]);
        // A struct's column stops on the row its field is moved out.
        let partial = [dot("p", 70.0, 95.0, "acquire"), line("p", 70.0, 95.0, 125.0),
                       dot("p.name", 170.0, 125.0, "move")].concat();
        assert_eq!(invs(&partial), Vec::<&str>::new());
        assert_eq!(invs(&partial.replace("p.name", "q")), vec!["line-ends-nowhere"]);
        // A stretch drawn twice (an arm's own row over its column) is fine.
        let twice = [ok.clone(), line("s", 70.0, 100.0, 110.0)].concat();
        assert_eq!(invs(&twice), Vec::<&str>::new());
        // A diverging arm's column ends in a stop bar.
        let stop = [dot("s", 70.0, 95.0, "acquire"), line("s", 70.0, 95.0, 125.0),
                    "<line data-hash=\"s\" x1=\"64\" y1=\"125\" x2=\"76\" y2=\"125\" data-rv-id=\"s@L2:stop_bar\" data-rv-kind=\"stop_bar\"/>".into()].concat();
        assert_eq!(invs(&stop), Vec::<&str>::new());
    }

    #[test]
    fn arrows_along_one_stretch_are_caught() {
        let f = arrow("f>a", "f", "a", "75 135 300 135", "300,129 312.75,135 300,141");
        let h = arrow("h>a", "h", "a", "195 135 300 135", "300,129 312.75,135 300,141");
        let k = arrow("k>b", "k", "b", "75 165 300 165", "300,159 312.75,165 300,171");
        assert_eq!(invs(&[f.clone(), k.clone()].concat()), Vec::<&str>::new());
        // (Their heads lie on one spot too.)
        assert_eq!(invs(&[f.clone(), h].concat()), vec!["arrows-overlap", "heads-or-logos-overlap"]);
        // A one-line function's parameter in and result out touch at the elbow.
        let p = arrow("caller>s", "caller", "s", "98 117 98 125 88 125", "88,131 75.25,125 88,119");
        let r = arrow("s>caller", "s", "caller", "75.25 125 98 125 98 120", "92,120 98,107.25 104,120");
        assert_eq!(invs(&[p, r].concat()), Vec::<&str>::new());
        // #1468: a level return on the track half a row below, and a
        // binding arrow rising across that track at under 5 degrees: their
        // strokes lie on each other for 47 px.
        let ret = arrow("pair>a", "pair", "a", "305.8 218.15 290 230 90 230 84.4 225.8", "80.8,230.6 74.2,218.15 88,221");
        let slant = arrow("a>x", "a", "x", "100.23 244.56 432.06 216.52", "431.56,210.54 444.77,215.44 432.57,222.49");
        assert_eq!(invs(&[ret.clone(), slant].concat()), vec!["arrows-overlap"]);
        // Crossing it at 45 or 30 degrees, it touches the track for 7 or
        // 10 px.
        let steep = arrow("a>x", "a", "x", "150 280 250 180", "245.76,175.76 259.02,170.98 254.24,184.24");
        let shallow = arrow("a>x", "a", "x", "150 260 300 173.4", "297,168.2 311,167 303,178.6");
        assert_eq!(invs(&[ret.clone(), steep].concat()), Vec::<&str>::new());
        assert_eq!(invs(&[ret, shallow].concat()), Vec::<&str>::new());
        // A hop arrow's straight pieces count, its arc doesn't.
        assert_eq!(path_pieces("M 145.25 335 L 300 335 A 10 10 0 0 1 320 335 L 362 335"),
                   vec![((145.25, 335.0), (300.0, 335.0)), ((320.0, 335.0), (362.0, 335.0))]);
    }

    #[test]
    fn heads_and_logos_on_other_arrows_are_caught() {
        // g runs level along row 135; h comes up to it from below.
        let g = arrow("g>a", "g", "a", "75 135 300 135", "300,129 312.75,135 300,141");
        let clear = arrow("h>b", "h", "b", "200 200 200 160", "194,160 200,147.25 206,160");
        assert_eq!(invs(&[g.clone(), clear].concat()), Vec::<&str>::new());
        // h's head ends on g's shaft: under `OVERLAP_PX` of shared stretch.
        let onto = arrow("h>b", "h", "b", "200 200 200 141", "194,141 200,128.25 206,141");
        assert_eq!(invs(&[g.clone(), onto].concat()), vec!["heads-or-logos-overlap"]);
        // A shaft passing by g's head, its centre line 3 px off the triangle
        // (its edge 0.5 px off): touching (#1316's `y -> a` at
        // `chain_block_if_1287` line 54).
        let by = arrow("k>c", "k", "c", "100 126 400 126", "400,120 412.75,126 400,132");
        assert_eq!(invs(&[g.clone(), by.clone()].concat()), vec!["heads-or-logos-overlap"]);
        assert_eq!(invs(&[g.clone(), by.replace("126", "125")].concat()), Vec::<&str>::new());
        // An arrow leaving a's column may come that close to a head into it.
        let from_a = arrow("a>c", "a", "c", "100 126 400 126", "400,120 412.75,126 400,132");
        assert_eq!(invs(&[g.clone(), from_a].concat()), Vec::<&str>::new());
        // So may one hopping over the dot the head points at: a head coming
        // up into b's dot under the hop (`match_copy_ref_out_of_tuple` l6).
        let hop = "<g data-rv-id=\"p>a\" data-rv-kind=\"arrow\" data-rv-var=\"p\" data-rv-to=\"a\" data-rv-line=\"1\" \
                   data-tooltip-text=\"p>a\"><path class=\"arrow-shaft\" d=\"M 295.75 215 L 150 215 A 10 10 0 0 0 130 215 L 88 215\"/>\
                   <polygon class=\"arrow-head\" points=\"88,209 75.25,215 88,221\"/></g>";
        let up = arrow("q>b", "q", "b", "155.38 224.35 160 240", "152.26,229.48 144.49,217.73 158.5,219.23");
        assert_eq!(invs(&[hop.to_string(), up.clone()].concat()), Vec::<&str>::new());
        assert_eq!(invs(&[hop.replace("A 10 10 0 0 0 130 215", "L 130 215"), up].concat()), vec!["heads-or-logos-overlap"]);
        // A call's logo on an arrow not its own.
        let logo = "<text x=\"150\" y=\"140\" data-rv-id=\"q>caller@L5:fn:move\" data-rv-kind=\"fn\" \
                    data-rv-var=\"q\" data-rv-to=\"caller\" data-tooltip-text=\"q\">f</text>".to_string();
        assert_eq!(invs(&[g, logo].concat()), vec!["heads-or-logos-overlap"]);
    }

    #[test]
    fn shafts_through_dots_and_stop_bars_are_caught() {
        // `match (a, (b, c))` (#1344): b's move to x dips half a row, onto
        // the row of c's dot.
        let source = dot("b", 140.0, 185.0, "acquire");
        let c = dot("c", 210.0, 245.0, "move");
        let through = arrow("b>x", "b", "x", "142.9 219.4 160 245 330 245 340 230", "334.8,226.7 345.6,219.3 344.8,233.3");
        assert_eq!(invs(&[source.clone(), c.clone(), through].concat()), vec!["shaft-through-mark"]);
        // On a track that misses it, or hopping it, it's fine.
        let clear = arrow("b>x", "b", "x", "144.2 218.2 160 230 330 230 335.6 225.8", "332,221 345.8,218 339.2,230.6");
        assert_eq!(invs(&[source.clone(), c.clone(), clear].concat()), Vec::<&str>::new());
        let grazing = arrow("b>x", "b", "x", "144 218 160 237 330 237 340 230", "334.8,226.7 345.6,219.3 344.8,233.3");
        assert_eq!(invs(&[source.clone(), c.clone(), grazing].concat()), vec!["arrow-near-dot"]);
        let near_head = dot("q", 349.0, 215.0, "branch_join");
        let head = arrow("b>x", "b", "x", "140 220 330 220", "330,214 342.75,220 330,226");
        assert_eq!(invs(&[source.clone(), near_head, head.clone()].concat()), Vec::<&str>::new());
        let near_head = dot("q", 347.0, 220.0, "branch_join");
        assert_eq!(invs(&[source.clone(), near_head, head].concat()), vec!["arrow-near-dot"]);
        let hop = "<g data-rv-id=\"b>x\" data-rv-kind=\"arrow\" data-rv-var=\"b\" data-rv-to=\"x\" data-rv-line=\"1\" \
                   data-tooltip-text=\"b>x\"><path class=\"arrow-shaft\" d=\"M 142.9 219.4 L 160 245 L 200 245 A 10 10 0 0 1 220 245 L 330 245 L 340 230\"/>\
                   <polygon class=\"arrow-head\" points=\"334.8,226.7 345.6,219.3 344.8,233.3\"/></g>";
        assert_eq!(invs(&[source.clone(), c.clone(), hop.to_string()].concat()), Vec::<&str>::new());
        let near_hop = dot("q", 210.0, 230.0, "branch_join");
        assert_eq!(invs(&[&source, hop, &near_hop].concat()), vec!["arrow-near-dot"]);
        // Its own dots (5.25 px off their centres) don't count.
        let own = [dot("b", 70.0, 245.0, "move"), dot("x", 300.0, 245.0, "acquire"),
                   arrow("b>x", "b", "x", "75.25 245 282 245", "282,239 294.75,245 282,251")].concat();
        assert_eq!(invs(&own), Vec::<&str>::new());
        // A return along the row of a `break` arm's stop bars
        // (`loop_break_call_arg`): they look like legs ending on the shaft.
        let bar = "<line data-hash=\"f\" x1=\"184\" y1=\"175\" x2=\"196\" y2=\"175\" data-rv-id=\"f@L31:stop_bar\" data-rv-kind=\"stop_bar\"/>";
        let along = arrow("re>e", "re", "e", "374.75 175 138 175", "138,169 125.25,175 138,181");
        assert_eq!(invs(&[bar, &along].concat()), vec!["shaft-through-mark"]);
        assert_eq!(invs(&[bar, &along.replace("175 138 175", "190 138 190")].concat()), Vec::<&str>::new());
    }

    #[test]
    fn clearance_includes_the_dot_stroke() {
        let source = dot("b", 9.75, 20.0, "move");
        let near = dot("q", 50.0, 29.0, "branch_join");
        let straight = arrow("b>x", "b", "x", "15 20.25 80 20.25", "80,14.25 92.75,20.25 80,26.25");
        assert_eq!(invs(&format!("{source}{near}{straight}")), vec!["arrow-near-dot"]);
        assert!(invs(&format!("{source}{}{straight}", dot("q", 50.0, 29.25, "branch_join"))).is_empty());
    }

    #[test]
    fn clearance_includes_the_stroke_miter() {
        let source = dot("b", 9.75, 20.0, "move");
        let near = dot("q", 46.0, 13.0, "branch_join");
        let bent = arrow("b>x", "b", "x", "15 20 40 20 40 40", "34,40 40,52.75 46,40");
        assert_eq!(invs(&format!("{source}{near}{bent}")), vec!["arrow-near-dot"]);
        assert!(invs(&format!("{source}{}{bent}", dot("q", 48.0, 13.0, "branch_join"))).is_empty());
    }

    #[test]
    fn crossing_clearance_uses_both_svg_arc_radii() {
        let near = dot("q", 50.0, 50.0, "branch_join");
        let svg = r#"<g data-rv-id="b>x" data-rv-kind="arrow" data-rv-var="b" data-rv-to="x">
            <path class="arrow-shaft" d="M 15 50 L 40 50 A 10 10 0 0 1 60 50 L 90 50"/></g>"#;
        assert!(invs(&[&near, svg].concat()).is_empty());
        for ellipse in ["A 10 3", "A 20 10"] {
            assert_eq!(invs(&format!("{near}{}", svg.replace("A 10 10", ellipse))), vec!["arrow-near-dot"]);
        }
    }

    #[test]
    fn event_row_pin_requires_the_event_and_all_straights_on_row() {
        let row_dot = |name, x| dot(name, x, 80.0, "branch_join").replace("/>", " data-rv-line=\"19\"/>");
        let (source, target, r, hr) = (row_dot("r2", 220.0), row_dot("s", 20.0), row_dot("r", 150.0), row_dot("h.r", 60.0));
        let path = r#"<g data-rv-id="r2>s" data-rv-kind="arrow" data-rv-var="r2" data-rv-to="s" data-rv-line="19" data-rv-event="static_die">
            <path class="arrow-shaft" d="M 214.75 80 L 160 80 A 10 10 0 0 0 140 80 L 70 80 A 10 10 0 0 0 50 80 L 38 80"/>
            <polygon class="arrow-head" points="38,74 25.25,80 38,86"/></g>"#;
        let matches = |source: &str, target: &str, r: &str, hr: &str, path: &str| {
            let svg = format!("<svg>{source}{target}{r}{hr}{path}</svg>");
            let doc = roxmltree::Document::parse(&svg).unwrap();
            parse(&doc).arrow_stays_on_row("r2", "s", "19", "static_die", &["r", "h.r"])
        };
        assert!(matches(&source, &target, &r, &hr, path));
        let wrong_row = |mark: &str| mark.replace("line=\"19\"", "line=\"18\"");
        let accepted: Vec<_> = [
            ("wrong source row", matches(&wrong_row(&source), &target, &r, &hr, path)),
            ("wrong target row", matches(&source, &wrong_row(&target), &r, &hr, path)),
            ("wrong crossing row", matches(&source, &target, &wrong_row(&r), &hr, path)),
            ("missing crossing", matches(&source, &target, &r, &hr, &path.replace("A 10 10 0 0 0 50 80", "L 50 80"))),
            ("wrong event", matches(&source, &target, &r, &hr, &path.replace("static_die", "move"))),
            ("short off-row track", matches(&source, &target, &r, &hr,
                &path.replace("L 70 80", "L 135 80 L 132 92 L 118 92 L 115 80 L 70 80"))),
            ("deep jog", matches(&source, &target, &r, &hr, &path.replace("L 160 80", "L 210 55 L 200 55 L 195 80 L 160 80"))),
        ].into_iter().filter_map(|(reason, matched)| matched.then_some(reason)).collect();
        assert!(accepted.is_empty(), "accepted invalid routes: {accepted:?}");
    }

    #[test]
    fn arrows_end_to_end_are_caught() {
        // `r.name = a` then r's borrow returned to p on one row (#1349):
        // the move's head at r's dot, the return leaving it straight on.
        let cols = [header("a"), header("r"), header("p"), dot("a", 420.0, 335.0, "move"),
                    dot("r", 300.0, 335.0, "mutable_die"), dot("p", 40.0, 335.0, "mutable_reacquire")].concat();
        let a_r = arrow("a>r", "a", "r", "414.75 335 318 335", "318,329 305.25,335 318,341");
        let r_p = arrow("r>p", "r", "p", "294.75 335 58 335", "58,329 45.25,335 58,341");
        assert_eq!(invs(&[cols.clone(), a_r.clone(), r_p].concat()), vec!["arrows-end-to-end"]);
        // The return dipping half a row instead.
        let dips = arrow("r>p", "r", "p", "295.8 338.15 280 350 60 350 54.4 345.8", "50.8,350.6 44.2,339 57.9,341");
        assert_eq!(invs(&[cols.clone(), a_r.clone(), dips].concat()), Vec::<&str>::new());
        // Two heads meeting at a dot from either side read as two arrows.
        let p_r = arrow("p>r", "p", "r", "45.25 335 282 335", "282,329 294.75,335 282,341");
        assert_eq!(invs(&[cols.clone(), a_r.clone(), p_r].concat()), Vec::<&str>::new());
        // Nor a call's short arrow on to its logo (`opt>s` then `s>show`).
        let call = arrow("r>show", "r", "show", "294.75 335 270 335", "270,329 257.25,335 270,341");
        assert_eq!(invs(&[cols, a_r, call].concat()), Vec::<&str>::new());
    }

    #[test]
    fn a_head_along_a_column_is_caught() {
        // `let z = *c;` (basic_deref2, #1488): the copy dips two rows and
        // comes back up into z's first dot.
        let cols = [header("c"), header("z"), dot("c", 250.0, 185.0, "copy"), dot("z", 320.0, 185.0, "copy"),
                    dot("z", 320.0, 275.0, "owner_go_out_of_scope"), line("z", 320.0, 185.0, 275.0)].concat();
        // At 72 degrees its head lies along z's column for 10 px.
        let steep = arrow("c>z", "c", "z", "251.66 189.98 270 245 300 245 314.31 202.08",
                          "308.62,200.18 318.34,189.98 320,203.97");
        assert_eq!(invs(&[cols.clone(), steep].concat()), vec!["arrow-along-leg"]);
        // At 56 degrees (its last leg 40 px long), clear of it.
        let clear = arrow("c>z", "c", "z", "251.66 189.98 270 245 280 245 310.02 199.98",
                          "305.02,196.65 317.09,189.37 315.01,203.31");
        assert_eq!(invs(&[cols, clear].concat()), Vec::<&str>::new());
    }

    #[test]
    fn gutter_clearance_belongs_to_the_endpoint() {
        let col = [header("s"), dot("s", 70.0, 90.0, "acquire")].concat();
        let route = |pts| arrow("r>s", "r", "s", pts, "52,84 64.75,90 52,96");
        let hook = route("170 90 150 120 44 120 44 90 52 90");
        assert!(invs(&format!("{col}{hook}")).contains(&"arrow-in-gutter"));
        let stub = arrow("s>s", "s", "s", "64.75 90 52 90", "52,84 39.25,90 52,96");
        assert!(invs(&format!("{col}{stub}")).contains(&"arrow-in-gutter"));
        let from_logo = route("20 90 52 90");
        assert!(invs(&format!("{col}{from_logo}")).contains(&"arrow-in-gutter"));
        let logo = r#"<text x="8" y="95" data-rv-id="call" data-rv-kind="fn"
            data-rv-var="r" data-rv-to="s" data-rv-line="1"/>"#;
        assert!(!invs(&format!("{}{col}{from_logo}{logo}", header("r"))).contains(&"arrow-in-gutter"));

        let caller = arrow("r>caller", "r", "caller", "75 90 42 90 42 78", "36,78 42,65.25 48,78")
            .replace("data-rv-kind=\"arrow\"", "data-rv-kind=\"arrow\" data-rv-event=\"move\"");
        assert!(!invs(&format!("{col}{caller}")).contains(&"arrow-in-gutter"));
        let bad_column_end = arrow("r>s", "r", "s", "20 90 37 90", "37,84 49.75,90 37,96");
        assert!(invs(&format!("{col}{bad_column_end}{logo}")).contains(&"arrow-in-gutter"));
        // (d46r1: a return mark lies in the gutter at both ends; the same
        // L from a column's name, or with another event, doesn't.)
        let mark = |var: &str, event: &str| arrow(&format!("{var}>caller"), var, "caller", "18 90 44 90 44 85", "38,85 44,72.25 50,85")
            .replace("data-rv-kind=\"arrow\"", &format!("data-rv-kind=\"arrow\" data-rv-event=\"{event}\""));
        assert!(!invs(&format!("{col}{}", mark("return", "return"))).contains(&"arrow-in-gutter"));
        assert!(invs(&format!("{col}{}", mark("s", "return"))).contains(&"arrow-in-gutter"));
        assert!(invs(&format!("{col}{}", mark("return", "move"))).contains(&"arrow-in-gutter"));

        // The logo identifies only the endpoint next to its glyph.
        let far_logo = logo.replace("x=\"8\"", "x=\"155\"");
        let bad_head = arrow("r>s", "r", "s", "152 90 50 90 50 120", "49,116 40,120 51,126");
        assert!(invs(&format!("{col}{bad_head}{far_logo}")).contains(&"arrow-in-gutter"));
        let bad_tail = arrow("s>f", "s", "f", "40 90 140 90", "140,84 152.75,90 140,96");
        let target_logo = far_logo.replace("var=\"r\"", "var=\"s\"").replace("to=\"s\"", "to=\"f\"");
        assert!(invs(&format!("{col}{bad_tail}{target_logo}")).contains(&"arrow-in-gutter"));
    }

    #[test]
    fn outside_figure_includes_the_painted_shaft_and_joins() {
        let arc = |y: f64| format!(r#"<g data-rv-id="arc" data-rv-kind="arrow">
            <path class="arrow-shaft" d="M 10 {y} L 20 {y} A 10 10 0 0 1 40 {y} L 50 {y}"/></g>"#);
        assert_eq!(invs(&arc(5.0)), vec!["outside-figure"]);
        assert_eq!(invs(&arc(11.0)), vec!["outside-figure"]); // apex at y=1
        assert!(invs(&arc(12.5)).is_empty()); // outer stroke touches y=0
        let turn = arrow("r>s", "r", "s", "480 60 497.5 42.5 480 25", "480,25 470,20 478,30");
        assert_eq!(invs(&turn), vec!["outside-figure"]); // only the miter exceeds x=500
        let flat = arrow("r>s", "r", "s", "0 2.5 100 2.5", "100,0 110,2.5 100,5");
        assert!(invs(&flat).is_empty()); // butt cap flush with the left edge
        assert_eq!(invs(&flat.replace("0 2.5", "0 2")), vec!["outside-figure"]);
    }

    #[test]
    fn hidden_marks_and_stray_arrows_are_caught() {
        let two = [dot("p", 70.0, 95.0, "acquire"), dot("p", 70.0, 95.0, "mutable_reacquire")].concat();
        assert_eq!(invs(&two), vec!["marks-on-one-spot"]);
        let logo = |f: &str| format!("<text x=\"14\" y=\"190\" data-rv-id=\"{f}>caller@L5:fn:move\" data-rv-kind=\"fn\" \
                                      data-rv-var=\"{f}\" data-rv-to=\"caller\" data-tooltip-text=\"{f}\">f</text>");
        assert_eq!(invs(&[logo("make"), logo("make")].concat()), Vec::<&str>::new());
        assert_eq!(invs(&[logo("make"), logo("String::from")].concat()), vec!["heads-or-logos-overlap", "marks-on-one-spot"]);
        let to_a = [header("a"), dot("a", 70.0, 95.0, "acquire")].concat();
        let hit = arrow("f>a", "f", "a", "200 95 88 95", "88,101 75.25,95 88,89");
        assert_eq!(invs(&[to_a.clone(), hit].concat()), Vec::<&str>::new());
        let miss = arrow("f>a", "f", "a", "200 125 88 125", "88,131 75.25,125 88,119");
        assert_eq!(invs(&[to_a, miss].concat()), vec!["arrow-misses-target"]);
        assert_eq!(invs(&dot("s", 70.0, 520.0, "acquire")), vec!["outside-figure"]);
    }

    #[test]
    fn arrow_dipping_into_later_statement_row_is_caught() {
        let dot_line = |var: &str, x: f64, y: f64, line: u32, ev: &str| format!(
            "<circle cx=\"{x}\" cy=\"{y}\" r=\"5\" data-hash=\"{var}\" data-tooltip-text=\"{ev} {x} {y}\" \
             data-rv-id=\"{var}@L{line}:dot:{ev}\" data-rv-kind=\"dot\" data-rv-event=\"{ev}\" \
             data-rv-var=\"{var}\" data-rv-line=\"{line}\"/>"
        );
        let cols = [
            header("p"),
            header("q"),
            dot_line("p", 70.0, 125.0, 3, "duplicate"),
            dot_line("q", 280.0, 125.0, 3, "acquire"),
            dot_line("p", 70.0, 155.0, 4, "static_lend"),
            dot_line("q", 280.0, 155.0, 4, "static_lend"),
        ].concat();
        let dip_to = |track_y: f64| format!(
            "<g data-rv-id=\"p>q@L3:arrow:copy\" data-rv-kind=\"arrow\" data-rv-var=\"p\" data-rv-to=\"q\" \
             data-rv-line=\"3\" data-tooltip-text=\"Copy from p to q\"><polyline class=\"arrow-shaft\" \
             points=\"74 128 95 {track_y} 255 {track_y} 271 133\"/>\
             <polygon class=\"arrow-head\" points=\"268,129 276,128 273,136\"/></g>"
        );
        assert!(invs(&format!("{cols}{}", dip_to(155.0))).contains(&"arrow-past-later-row"));
        assert!(invs(&format!("{cols}{}", dip_to(185.0))).contains(&"arrow-past-later-row"));
        assert!(invs(&format!("{cols}{}", dip_to(153.0))).contains(&"arrow-past-later-row"));
        assert!(!invs(&format!("{cols}{}", dip_to(150.0))).contains(&"arrow-past-later-row"));
        assert!(!invs(&format!("{cols}{}", dip_to(140.0))).contains(&"arrow-past-later-row"));
    }

    #[test]
    fn a_path_changes_lane_once_its_line_is_drawn() {
        // Two lanes with a dot-less row 2 to row 3 between them.
        let row = |line: u32, y: f64| dot("other", 300.0, y, "acquire").replace("/>", &format!(" data-rv-line=\"{line}\"/>"));
        let lanes = format!("{}{}{}{}{}", row(1, 60.0), row(2, 80.0), row(3, 100.0),
            arm("s", 1, (70.0, 60.0), (70.0, 90.0)), arm("s", 2, (95.0, 90.0), (95.0, 120.0)));
        let forks = |body: &str, var: &str| {
            let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"500px\" height=\"500px\">{body}</svg>");
            parse(&roxmltree::Document::parse(&svg).unwrap()).path_changes_lane(var, "2", "3")
        };
        assert!(!forks(&lanes, "s"), "two lanes that nothing joins");
        assert!(!forks(&format!("{lanes}{}", arm("s", 3, (70.0, 90.0), (70.0, 120.0))), "s"), "the first lane goes straight on");
        let joined = format!("{lanes}{}", arm("s", 3, (70.0, 80.0), (95.0, 90.0)));
        assert!(forks(&joined, "s"));
        assert!(!forks(&joined, "other"));
    }
}
