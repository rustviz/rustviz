//! The drawn page as it is: every painted element, by what it is and where.
//!
//! The reader is strict. It knows each shape the page is made of; anything
//! else becomes `Page::unknown`, which is a finding of its own. So a change
//! of the drawing can't leave a rule looking for shapes that aren't there
//! any more.

use roxmltree::{Document, Node};
use std::collections::BTreeMap;

pub type Xy = (f64, f64);

pub fn far(a: Xy, b: Xy) -> f64 { (a.0 - b.0).hypot(a.1 - b.1) }

/// How far `p` is from the piece `a`–`b`.
pub fn off(p: Xy, (a, b): (Xy, Xy)) -> f64 {
    let d = (b.0 - a.0, b.1 - a.1);
    let long = d.0 * d.0 + d.1 * d.1;
    let t = if long == 0.0 { 0.0 } else { (((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / long).clamp(0.0, 1.0) };
    far(p, (a.0 + t * d.0, a.1 + t * d.1))
}

pub fn pieces(line: &[Xy]) -> impl Iterator<Item = (Xy, Xy)> + '_ { line.windows(2).map(|w| (w[0], w[1])).filter(|(a, b)| a != b) }

/// How far `p` is from the line.
pub fn off_line(p: Xy, line: &[Xy]) -> f64 { pieces(line).map(|s| off(p, s)).fold(f64::MAX, f64::min) }

/// The smallest distance between two pieces.
pub fn gap(s: (Xy, Xy), t: (Xy, Xy)) -> f64 {
    let side = |p: Xy, q: Xy, r: Xy| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    if side(s.0, s.1, t.0) * side(s.0, s.1, t.1) < 0.0 && side(t.0, t.1, s.0) * side(t.0, t.1, s.1) < 0.0 { return 0.0 }
    off(s.0, t).min(off(s.1, t)).min(off(t.0, s)).min(off(t.1, s))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area { pub left: f64, pub top: f64, pub right: f64, pub bottom: f64 }

impl Area {
    pub fn has(&self, p: Xy) -> bool { self.left <= p.0 && p.0 <= self.right && self.top <= p.1 && p.1 <= self.bottom }
    pub fn middle(&self) -> Xy { ((self.left + self.right) / 2.0, (self.top + self.bottom) / 2.0) }
    pub fn shrunk(&self, x: f64, y: f64) -> Area { Area { left: self.left + x, top: self.top + y, right: self.right - x, bottom: self.bottom - y } }
    /// How far a piece is from it.
    pub fn off(&self, s: (Xy, Xy)) -> f64 {
        if self.has(s.0) || self.has(s.1) { return 0.0 }
        let (a, b, c, d) = ((self.left, self.top), (self.right, self.top), (self.right, self.bottom), (self.left, self.bottom));
        [(a, b), (b, c), (c, d), (d, a)].into_iter().map(|e| gap(s, e)).fold(f64::MAX, f64::min)
    }
    /// How much of the two lies on one spot.
    pub fn shares(&self, o: &Area) -> (f64, f64) { (self.right.min(o.right) - self.left.max(o.left), self.bottom.min(o.bottom) - self.top.max(o.top)) }
}

/// What every element that says something has.
#[derive(Clone, Debug, Default)]
pub struct Said {
    pub id: String,
    /// Its column's number.
    pub hash: u64,
    /// The source row it is on.
    pub line: usize,
    pub events: Vec<String>,
    pub text: String,
    /// Code that never runs, drawn pale.
    pub pale: bool,
    /// The first and last row it says it is on, as the page numbers them.
    pub shown: (usize, usize),
}

impl Said {
    pub fn is(&self, event: &str) -> bool { self.events.iter().any(|e| e == event) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush { Solid, Hollow, Lent, Part, Unusable }

#[derive(Clone, Debug)]
pub struct Stroke {
    pub said: Said,
    /// Its middle, from the top down.
    pub points: Vec<Xy>,
    pub brushes: Vec<Brush>,
    pub inlets: Vec<(Xy, Xy)>,
    /// Long dashes: other ways run here.
    pub waits: bool,
    /// Where the pointer finds it.
    pub touch: Vec<Xy>,
}

impl Stroke {
    pub fn segments(&self) -> impl Iterator<Item = (Xy, Xy)> + '_ {
        pieces(&self.points).chain(self.inlets.iter().copied())
    }

    pub fn first(&self) -> Xy { self.points[0] }
    pub fn last(&self) -> Xy { *self.points.last().unwrap() }
}

#[derive(Clone, Debug)]
pub struct Dot {
    pub said: Said,
    pub at: Xy,
    pub triangle: Triangle,
    // The binding circle in a mark with two positions.
    second: bool,
}

/// The triangle in a dot: filled (dropped on every way that comes there),
/// hollow (on some), or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Triangle { #[default] None, Hollow, Filled }

/// The end of a way beside a line that goes on.
#[derive(Clone, Debug)]
pub struct Tick { pub hash: u64, pub from: Xy, pub to: Xy, pub tip: Option<(Xy, f64)>, pub triangle: Triangle }

#[derive(Clone, Debug)]
pub struct Arrow {
    pub said: Said,
    /// Its pieces, and the arches it jumps over dots and lines with: `(from, to, r, sweep)`.
    pub shaft: Vec<(Xy, Xy)>,
    pub arches: Vec<(Xy, Xy, f64, bool)>,
    pub tips: Vec<Xy>,
    /// Each arrowhead triangle `[base_a, tip, base_b]`.
    pub heads: Vec<[Xy; 3]>,
}

impl Arrow {
    pub fn tail(&self) -> Xy { self.shaft.first().map_or((0.0, 0.0), |s| s.0) }
}

/// The ƒ of a call: at an arrow's end (`beside`), or on a column.
#[derive(Clone, Debug)]
pub struct Sign { pub said: Said, pub area: Area, pub beside: bool }

#[derive(Clone, Debug)]
pub struct Bracket { pub said: Said, pub points: Vec<Xy>, pub dashed: bool }

#[derive(Clone, Debug)]
pub struct Header {
    pub said: Said,
    pub area: Area,
    /// Also `r|*r`: a reference, and what it leads to.
    pub name: String,
}

/// The box around a closure's code, or a struct's names.
#[derive(Clone, Debug)]
pub struct Frame { pub said: Said, pub area: Area }

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub width: f64,
    pub height: f64,
    pub strokes: Vec<Stroke>,
    pub dots: Vec<Dot>,
    pub ticks: Vec<Tick>,
    pub arrows: Vec<Arrow>,
    pub signs: Vec<Sign>,
    pub brackets: Vec<Bracket>,
    pub headers: Vec<Header>,
    pub frames: Vec<Frame>,
    /// Painted elements of no known shape.
    pub unknown: Vec<String>,
    /// Where the code panel has each row, in the middle of its letters.
    pub rows: BTreeMap<usize, f64>,
}

fn number(n: Node, name: &str) -> f64 { n.attribute(name).and_then(|v| v.trim_end_matches("px").parse().ok()).unwrap_or(f64::NAN) }

fn numbers(s: &str) -> Vec<f64> {
    s.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter(|s| !s.is_empty()).map(|s| s.parse().unwrap_or(f64::NAN)).collect()
}

/// Check the distance across a pair of rails on each segment.
/// At a bend the distance between the vertices can be greater.
/// Coordinates are rounded to hundredths in the file.
fn spaced(a: &[Xy], b: &[Xy]) -> bool {
    a.windows(2).zip(b.windows(2)).all(|(u, v)| {
        let dx = u[1].0 + v[1].0 - u[0].0 - v[0].0;
        let dy = u[1].1 + v[1].1 - u[0].1 - v[0].1;
        let width = |i: usize| (dx * (u[i].1 - v[i].1) - dy * (u[i].0 - v[i].0)) / dx.hypot(dy);
        (width(0).abs() - 3.5).abs() < 0.02 && (width(1) - width(0)).abs() < 0.04
            && (width(1).abs() - 3.5).abs() < 0.02
    })
}

/// A pair of hollow rails, the inlet that joins them and the path used
/// for pointing are different things. Read the visible geometry first,
/// independently of the pointer path that will be tested against it.
fn stroke(n: Node, said: Said, unknown: &mut Vec<String>) -> Option<Stroke> {
    let mut ink = Vec::new();
    let mut touch = None;
    let mut owner = None;
    for c in n.children().filter(Node::is_element) {
        if !c.has_tag_name("polyline") || c.has_attribute("transform") { return None }
        let p = points(c.attribute("points")?);
        if p.len() < 2 { return None }
        let style = c.attribute("style").unwrap_or("");
        if style.contains("stroke: transparent") {
            if touch.replace(p).is_some() { return None }
            continue
        }
        let hash: u64 = c.attribute("data-hash")?.parse().ok()?;
        if owner.replace(hash).is_some_and(|h| h != hash) { return None }
        let dash = style.split("stroke-dasharray:").nth(1).map_or("", |d| d.split(';').next().unwrap().trim());
        let pen = match (c.attribute("class")?, dash) {
            ("hollow", "4 4") => (Brush::Unusable, false),
            ("hollow", "9 5") => (Brush::Hollow, true), ("hollow", "") => (Brush::Hollow, false),
            ("solid", "9 5") => (Brush::Solid, true), ("solid", "") => (Brush::Solid, false),
            ("lent", "9 5") => (Brush::Lent, true), ("lent", "") => (Brush::Lent, false),
            ("part", "9 5") => (Brush::Part, true), ("part", "") => (Brush::Part, false),
            _ => return None,
        };
        ink.push((p, pen));
    }
    let mut rails = Vec::new();
    let mut ink = ink.into_iter().peekable();
    while let Some((mut p, pen)) = ink.next() {
        let hollow = matches!(pen.0, Brush::Hollow | Brush::Unusable);
        let pair = ink.peek().is_some_and(|(q, style)| *style == pen && q.len() == p.len()
            && (hollow || spaced(&p, q)));
        // A single hollow rail, a double solid line or rails meeting
        // at the tip are shape errors. Keep their location and pen for
        // the state and reachability checks, even on a damaged page.
        if hollow != pair || (pair && !spaced(&p, &ink.peek()?.0)) {
            unknown.push(format!("{}: inconsistent rails", said.id));
        }
        if pair {
            let (q, _) = ink.next()?;
            for (a, b) in p.iter_mut().zip(q) {
                *a = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            }
        }
        rails.push((p, pen));
    }
    // Each run is painted after its incoming legs. In a waiting arm
    // a new run can continue the line using a different pen.
    // A common continuation can use the slot of any of its inputs.
    // A vertical leg meeting a sloping stroke is as valid as a
    // sloping leg meeting a vertical stroke. Each must approach
    // from outside that stroke and end exactly on it.
    let (mut points, (pen, waits)) = rails.pop()?;
    let mut brushes = vec![pen];
    let mut inlets = Vec::new();
    while let Some((mut p, (brush, also_waits))) = rails.pop() {
        if also_waits != waits { return None }
        if waits && far(*p.last()?, points[0]) < 0.02 {
            p.pop();
            p.append(&mut points);
            points = p;
            brushes.push(brush);
        } else if p.len() == 2 && brush == *brushes.last()? && p[0].1 < p[1].1 &&
            p[0].1 >= points[0].1 && off_line(p[0], &points) > 0.02 && off_line(p[1], &points) < 0.02 {
            inlets.push((p[0], p[1]));
        } else {
            return None
        }
    }
    brushes.reverse();
    Some(Stroke { said: Said { hash: owner?, ..said }, points, brushes, waits, inlets, touch: touch.unwrap_or_default() })
}

fn points(s: &str) -> Vec<Xy> { numbers(s).chunks_exact(2).map(|c| (c[0], c[1])).collect() }

/// A path's straight pieces and its arches. `None`: it has something else.
fn path(d: &str) -> Option<(Vec<(Xy, Xy)>, Vec<(Xy, Xy, f64, bool)>)> {
    let (mut lines, mut arches, mut now) = (Vec::new(), Vec::new(), None::<Xy>);
    let mut rest = d.trim();
    while let Some(c) = rest.chars().next() {
        let end = rest[1..].find(|c: char| c.is_ascii_alphabetic()).map_or(rest.len(), |i| i + 1);
        let v = numbers(&rest[1..end]);
        rest = &rest[end..];
        let to = match (c, v.as_slice()) {
            ('M' | 'L', [x, y]) => (*x, *y),
            ('V', [y]) => (now?.0, *y),
            ('H', [x]) => (*x, now?.1),
            ('A', [r, _, _, _, sweep, x, y]) => { arches.push((now?, (*x, *y), *r, *sweep > 0.5)); now = Some((*x, *y)); continue }
            ('l' | 'm', [x, y]) => (now?.0 + x, now?.1 + y),
            _ => return None,
        };
        if !matches!(c, 'M' | 'm') { lines.push((now?, to)); }
        now = Some(to);
    }
    Some((lines, arches))
}

/// The columns' labels are set in 16 px, ƒ in 20 px.
const LETTER: f64 = 8.5;

impl Page {
    /// The geometry sees all the circles. A single explained action
    /// can own two of them. Only the first can have a drop.
    pub fn dot_marks(&self) -> impl Iterator<Item=&[Dot]> {
        self.dots.chunk_by(|_,b| b.second)
    }

    pub fn actions(&self) -> impl Iterator<Item=&Dot> {
        self.dot_marks().map(|group| &group[0])
    }

    pub fn read(timeline: &str, code: &str) -> Result<Page, String> {
        let (doc, code) = (Document::parse(timeline).map_err(|e| e.to_string())?, Document::parse(code).map_err(|e| e.to_string())?);
        let root = doc.root_element();
        let rows = code.descendants().filter(|n| n.attribute("data-rv-kind") == Some("code_line"))
            .filter_map(|n| Some((n.attribute("data-rv-line")?.parse().ok()?, number(n, "y") - 5.0))).collect();
        let mut page = Page { width: number(root, "width"), height: number(root, "height"), rows, ..Page::default() };
        page.walk(root);
        Ok(page)
    }

    fn walk(&mut self, at: Node) {
        // In the new SVG layout a reference's bracket is emitted as one visible
        // `<path class="mutref|staticref">` followed by one or more per-row
        // `<g data-rv-kind="bracket">` hover/span groups sharing the same hash.
        let mut active_bracket: Option<usize> = None;
        for n in at.children().filter(Node::is_element) {
            if n.has_tag_name("path")
                && n.attribute("data-rv-kind").is_none()
                && !n.has_attribute("transform")
                && matches!(n.attribute("class"), Some("mutref" | "staticref"))
            {
                if let Some((h, pts, dashed)) = parse_bracket_path(n) {
                    let mut said = said(n);
                    said.hash = h;
                    self.brackets.push(Bracket { said, points: pts, dashed });
                    active_bracket = Some(self.brackets.len() - 1);
                    continue;
                }
            }
            if n.attribute("data-rv-kind") == Some("bracket") && !n.has_attribute("transform") {
                if self.mark_bracket(n, active_bracket).is_none() {
                    self.unknown.push(shape(n));
                }
                continue;
            }
            active_bracket = None;
            match (n.tag_name().name(), n.attribute("data-rv-kind")) {
                ("defs" | "style" | "desc" | "title", _) => {}
                // (It would be drawn elsewhere than it says.)
                _ if n.has_attribute("transform") => self.unknown.push(shape(n)),
                (_, Some(kind)) => if self.mark(n, kind).is_none() { self.unknown.push(shape(n)) },
                ("path" | "g", None) if n.attribute("class") == Some("tick") => if self.tick(n).is_none() { self.unknown.push(shape(n)) },
                ("rect", None) if n.has_attribute("rx") => self.frames.push(Frame { said: said(n), area: rect(n) }),
                ("g" | "svg", None) if !n.has_attribute("data-tooltip-text") => self.walk(n),
                _ => self.unknown.push(shape(n)),
            }
        }
    }

    fn mark_bracket(&mut self, n: Node, active: Option<usize>) -> Option<()> {
        let s = said(n);
        let ways: Vec<Node> = n.children().filter(|c| c.has_tag_name("path")).collect();
        match (active, ways.as_slice()) {
            // New split layout: one or more `<g data-rv-kind="bracket"><path .../></g>`
            // following the visible `<path class="mutref|staticref">` of the same hash.
            (Some(idx), [touch]) => {
                let (th, _, _) = parse_bracket_path(*touch)?;
                let br = self.brackets.get_mut(idx)?;
                if br.said.hash != th { return None }
                if br.said.id.is_empty() { br.said.id = s.id; }
                if br.said.text.is_empty() && !s.text.is_empty() { br.said.text = s.text; }
                Some(())
            }
            // Legacy layout: both `<path>`s inside `<g data-rv-kind="bracket">`.
            (_, [line, touch]) => {
                let (h, pts, dashed) = parse_bracket_path(*line)?;
                let (_, tpts, _) = parse_bracket_path(*touch)?;
                if pts != tpts { return None }
                self.brackets.push(Bracket { said: Said { hash: h, ..s }, points: pts, dashed });
                Some(())
            }
            _ => None,
        }
    }

    fn mark(&mut self, n: Node, kind: &str) -> Option<()> {
        let said = said(n);
        let children = || n.children().filter(Node::is_element);
        match kind {
            "line" | "branch_line" => self.strokes.push(stroke(n, said, &mut self.unknown)?),
            "dot" => {
                let circles: Vec<Node> = if n.has_tag_name("circle") { vec![n] } else { children().filter(|c| c.has_tag_name("circle")).collect() };
                // A reference and its referent can each receive a
                // transfer in one ordered explanation. The first
                // circle alone can carry the replacement triangle.
                let (c,binding) = match circles.as_slice() {
                    [c] => (c,None),
                    [c,other] if other.attribute("data-rv-binding")==Some("true") &&
                        number(*other,"cy")==number(*c,"cy") &&
                        number(*other,"cx")+10.0<number(*c,"cx") => (c,Some(*other)),
                    _ => return None,
                };
                // A drop at the other end of this dot's tick shares
                // its hover. It is still a separate painted triangle.
                for tip in children().filter(|e| e.has_tag_name("g") && e.attribute("class")==Some("tick")) {
                    // Keep reading the dot even if a fault moved
                    // or duplicated its tip. Check them independently.
                    if self.tick(tip).is_none() {self.unknown.push(shape(tip));}
                }
                let other=binding.map(|b| Dot { second:true, said: said.clone(),
                    at: (number(b,"cx"),number(b,"cy")), triangle: Triangle::None });
                self.dots.push(Dot { second:false, said, at: (number(*c, "cx"), number(*c, "cy")), triangle: triangle(n) });
                self.dots.extend(other);
            }
            "arrow" => {
                let mut a = Arrow { said, shaft: Vec::new(), arches: Vec::new(), tips: Vec::new(), heads: Vec::new() };
                for c in children() {
                    match (c.tag_name().name(), c.attribute("class").unwrap_or("")) {
                        ("polyline", class) if class.contains("arrow-shaft") => a.shaft.extend(pieces(&points(c.attribute("points")?))),
                        ("path", class) if class.contains("arrow-shaft") => { let (l, o) = path(c.attribute("d")?)?; a.shaft.extend(l); a.arches.extend(o); }
                        ("polygon", class) if class.contains("arrow-head") => {
                            let pts = points(c.attribute("points")?);
                            a.tips.push(*pts.get(1)?);
                            if pts.len() >= 3 { a.heads.push([pts[0], pts[1], pts[2]]); }
                        }
                        _ => return None,
                    }
                }
                if a.shaft.is_empty() { return None }
                self.arrows.push(a);
            }
            "fn" => {
                let (x, y) = (number(n, "x"), number(n, "y"));
                self.signs.push(Sign { said, area: Area { left: x, top: y - 14.0, right: x + 11.0, bottom: y + 5.0 }, beside: true });
            }
            "call" => {
                let (x, y) = (number(n, "x"), number(n, "y"));
                self.signs.push(Sign { said, area: Area { left: x - 5.5, top: y - 9.5, right: x + 5.5, bottom: y + 9.5 }, beside: false });
            }
            "bracket" => {
                // (Its line, and a wider one of the same way for the pointer.)
                let ways: Vec<Node> = n.children().filter(|c| c.has_tag_name("path")).collect();
                let [line, touch] = ways[..] else { return None };
                if line.attribute("d") != touch.attribute("d") { return None }
                let (lines, arches) = path(line.attribute("d")?)?;
                if !arches.is_empty() { return None }
                let mut points: Vec<Xy> = lines.iter().map(|l| l.0).collect();
                points.push(lines.last()?.1);
                let said = Said { hash: line.attribute("data-hash")?.parse().ok()?, ..said };
                self.brackets.push(Bracket { said, points, dashed: line.has_attribute("stroke-dasharray") });
            }
            "header" => {
                let (x, y) = (number(n, "x"), number(n, "y"));
                let name: String = n.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect();
                let half = name.trim().chars().count() as f64 * LETTER / 2.0;
                self.headers.push(Header { said, area: Area { left: x - half, top: y - 8.0, right: x + half, bottom: y + 8.0 }, name });
            }
            "closure_frame" => {
                let r = if n.has_tag_name("rect") { n } else { children().find(|c| c.has_tag_name("rect"))? };
                self.frames.push(Frame { said, area: rect(r) });
            }
            // A sentence beside the last column.
            "note" => {}
            _ => return None,
        }
        Some(())
    }

    fn tick(&mut self, n: Node) -> Option<()> {
        let hash = n.attribute("data-hash")?.parse().ok()?;
        if n.has_tag_name("path") {
            let (lines, _) = path(n.attribute("d")?)?;
            let &(from, to) = lines.first()?;
            self.ticks.push(Tick { hash, from, to, tip: None, triangle: Triangle::None });
        } else {
            // The triangle at the end of a tick, drawn after it.
            let c = n.children().find(|c| c.has_tag_name("circle"))?;
            let at = (number(c, "cx"), number(c, "cy"));
            let t = self.ticks.iter_mut().filter(|t| t.hash == hash && t.triangle == Triangle::None).min_by(|a, b| far(a.to, at).total_cmp(&far(b.to, at)))?;
            let drop = triangle(n);
            if far(t.to, at) > 8.0 || drop == Triangle::None { return None }
            t.tip = Some((at, number(c, "r")));
            t.triangle = drop;
        }
        Some(())
    }
}

/// A stroke can precede all the dots of its column. Locate its
/// particular end by geometry when planting a fault.
pub(super) fn tick_end(tick:&Tick, n:Node) -> bool {
    if !n.has_tag_name("g") || n.attribute("class")!=Some("tick")
        || n.attribute("data-hash").and_then(|v|v.parse().ok())!=Some(tick.hash) {return false;}
    n.children().find(|c|c.has_tag_name("circle")).is_some_and(|c|
        tick.tip.is_some_and(|(p, _)| far(p, (number(c, "cx"), number(c, "cy"))) < 0.01))
}

fn parse_bracket_path(n: Node) -> Option<(u64, Vec<Xy>, bool)> {
    let (lines, arches) = path(n.attribute("d")?)?;
    if !arches.is_empty() || lines.is_empty() { return None }
    let mut pts: Vec<Xy> = lines.iter().map(|l| l.0).collect();
    pts.push(lines.last()?.1);
    let h = n.attribute("data-hash")?.parse().ok()?;
    let dashed = n.has_attribute("stroke-dasharray") || n.attribute("style").is_some_and(|s| s.contains("stroke-dasharray"));
    Some((h, pts, dashed))
}

/// The triangle in a dot, by its own ink. It is one only if it is on the dot.
fn triangle(n: Node) -> Triangle {
    let Some(c) = n.children().find(|c| c.has_tag_name("circle")) else { return Triangle::None };
    let (at, r) = ((number(c, "cx"), number(c, "cy")), number(c, "r"));
    n.children().filter(|p| p.has_tag_name("polygon")).filter(|p| { let p = points(p.attribute("points").unwrap_or("")); p.len() == 3 && p.iter().all(|p| far(*p, at) <= r + 0.1) })
        .map(|p| if p.attribute("style").is_some_and(|s| s.contains("fill: none")) { Triangle::Hollow } else { Triangle::Filled }).max().unwrap_or_default()
}

fn rect(n: Node) -> Area {
    let (x, y) = (number(n, "x"), number(n, "y"));
    Area { left: x, top: y, right: x + number(n, "width"), bottom: y + number(n, "height") }
}

fn said(n: Node) -> Said {
    let a = |name| n.attribute(name).unwrap_or("");
    let line = a("data-rv-line").parse().unwrap_or(0);
    Said {
        id: a("data-rv-id").to_owned(), hash: a("data-hash").parse().unwrap_or(0), line, shown: (line, a("data-rv-line-end").parse().unwrap_or(line)),
        events: a("data-rv-event").split_whitespace().map(str::to_owned).collect(), text: a("data-tooltip-text").to_owned(),
        pale: a("opacity") == "0.4",
    }
}

/// An element in a few words, for a message.
fn shape(n: Node) -> String {
    let more: Vec<String> = n.attributes().take(6).map(|a| format!("{}=\"{}\"", a.name(), a.value().chars().take(40).collect::<String>())).collect();
    format!("<{} {}>", n.tag_name().name(), more.join(" "))
}

#[test]
fn two_circles_with_one_drop() {
    let pair = r#"<g data-rv-id="slot" data-rv-kind="dot">
        <circle cx="54" cy="20" r="5"/>
        <polygon points="51,19 57,19 54,23"/>
        <circle cx="30" cy="20" r="5" data-rv-binding="true"/>
    </g>"#;
    let read = |s: &str| Page::read(&format!("<svg>{s}</svg>"), "<svg/>").unwrap();
    let page = read(pair);
    assert!(page.unknown.is_empty());
    assert_eq!(page.dots.len(), 2);
    assert_eq!(page.actions().map(|d| d.triangle).collect::<Vec<_>>(), [Triangle::Filled]);
    // A duplicated ID does not make separate marks into one.
    assert_eq!(read(&pair.repeat(2)).actions().count(), 2);
    for bad in [pair.replace("<polygon", "<path"), pair.replace("51,19 57,19 54,23","27,19 33,19 30,23")] {
        assert_eq!(read(&bad).actions().next().unwrap().triangle, Triangle::None);
    }
    for bad in [pair.replace("true","false"), pair.replace(r#"cx="30""#,r#"cx="54""#)] {
        assert_eq!(read(&bad).unknown.len(), 1);
    }
}
