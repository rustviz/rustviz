//! Preserve each trigger, its order and physical footprint. The visible
//! rails or dots run along the original ribbon. A short transparent
//! stroke on the same segment keeps the old hit area between dots.
use super::*;
mod rails;
mod parents;
mod exits;
pub(super) use exits::exit_pair;
pub(super) use parents::{dashed_side, owner_rail};
pub(super) use rails::{exclusive_rail, grey_rail, way_out};
use crate::facts::table::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use std::ops::Range;

type Edit = (Range<usize>, String);
pub(super) struct Change {
    pub edits: Vec<Edit>,
    pub children: Vec<(usize, usize)>,
}

fn number(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}
fn key(old: &str, from: &str, state: &str, ids: &mut BTreeSet<String>) -> Option<String> {
    let (base, tail) = old.rsplit_once(&format!(":{from}"))?;
    if !tail.is_empty() && tail.strip_prefix('#')?.parse::<usize>().ok()? < 2 {
        return None;
    }
    for index in 1.. {
        let suffix = if index == 1 {
            String::new()
        } else {
            format!("#{index}")
        };
        let stem = format!("{base}:{state}{suffix}");
        let members =
            ["", "/line", "/side1", "/side2", "/bevel1", "/bevel2"].map(|s| format!("{stem}{s}"));
        if members.iter().all(|v| !ids.contains(v)) {
            ids.extend(members);
            return Some(stem);
        }
    }
    None
}

type Point = (f64, f64);

fn line(n: Node<'_, '_>) -> Option<(Point, Point)> {
    if !n.has_tag_name("line")
        || n.first_element_child().is_some()
        || n.has_attribute("transform")
        || !n
            .attribute("style")?
            .split(';')
            .any(|s| s.trim() == "stroke-dasharray: none")
    {
        return None;
    }
    let value = |k| number(n.attribute(k)?);
    Some(((value("x1")?, value("y1")?), (value("x2")?, value("y2")?)))
}

// A grouped stroke has one target. Both visible sides must belong
// to its polygon, with no independent mark or proof on either side.
fn ribbon_nodes<'a, 'i>(n: Node<'a, 'i>, hash: u64) -> Option<(Node<'a, 'i>, Node<'a, 'i>, Ribbon)> {
    if !n.has_tag_name("g") || n.has_attribute("transform") {
        return None;
    }
    let mut children = n.children().filter(|t| t.is_element());
    let (a, b, poly) = (children.next()?, children.next()?, children.next()?);
    let ribbon = Ribbon::from_polygon(poly)?;
    if children.next().is_some()
        || [a, b, poly].iter().any(|t| {
            t.has_attribute("data-rv-id")
                || t.has_attribute("data-tooltip-text")
                || t.attribute("data-hash").and_then(|x| x.parse::<u64>().ok()) != Some(hash)
        })
        || a.attribute("class")? != "hollow"
        || b.attribute("class")? != "hollow"
    {
        return None;
    }
    Some((a, b, ribbon))
}

fn grouped<'a, 'i>(n: Node<'a, 'i>, hash: u64) -> Option<(Node<'a, 'i>, Node<'a, 'i>, Ribbon)> {
    let (a, b, ribbon) = ribbon_nodes(n, hash)?;
    ([line(a)?, line(b)?] == ribbon.sides).then_some((a, b, ribbon))
}

// A miter extends one side and shortens the other by exactly
// the same distance along the rail. The original hit polygon is
// unchanged. For brush-only changes verify both lines, both ends
// and the centre, leaving the miter intact.
pub(super) fn joined_sides<'a, 'i>(n: Node<'a, 'i>, hash: u64) -> Option<[Node<'a, 'i>; 2]> {
    let (a, b, ribbon) = ribbon_nodes(n, hash)?;
    ribbon.aligned(a, b).then_some([a, b])
}

impl Ribbon {
    fn aligned(&self, a: Node<'_, '_>, b: Node<'_, '_>) -> bool {
        let (Some(left), Some(right)) = (line(a), line(b)) else {return false};
        let ribbon = self;
    let ((x, y), (u, v)) = ribbon.center;
    let (dx, dy) = (u - x, v - y);
    let [(s, t), (m, k)] = [left, right];
    let [(s0, t0), (m0, k0)] = ribbon.sides;
    let fits = |l: Point, r: Point, p: Point, q: Point| {
        let (a, b) = (l.0 - p.0, l.1 - p.1);
        (a + (r.0 - q.0)).abs() < 1.0e-6
            && (b + (r.1 - q.1)).abs() < 1.0e-6
            && (a * dy - b * dx).abs() < 1.0e-6
    };
    let forward = |l: Point, r: Point| (r.0 - l.0) * dx + (r.1 - l.1) * dy > 0.;
    forward(s, t) && forward(m, k) && fits(s, m, s0, m0) && fits(t, k, t0, k0)
    }
}

// A single handle can own the inlet, stem and outlet. Only a
// verified outlet wholly below the preceding source gap may
// select just the last cut. The other pieces keep the full check.
pub(in super::super) fn outlet(n: Node<'_, '_>, prior: i64, y: i64) -> bool {
    let Some(ribbon) = Ribbon::from_polygon(n) else {return false};
    let ((x, a), (u, b)) = ribbon.center;
    x != u && a > (prior - 5) as f64 && b > a && b == (y - 5) as f64
}

pub(super) fn sides<'a, 'i>(n: Node<'a, 'i>, hash: u64) -> Option<[Node<'a, 'i>; 2]> {
    let (a, b, _) = grouped(n, hash)?;
    Some([a, b])
}

struct Ribbon {
    sides: [(Point, Point); 2],
    center: (Point, Point),
}
impl Ribbon {
    fn from_polygon(poly: Node<'_, '_>) -> Option<Self> {
        if !poly.has_tag_name("polygon") || poly.has_attribute("transform") {
            return None;
        }
        let vertices = poly
            .attribute("points")?
            .split_whitespace()
            .map(|point| {
                let (x, y) = point.split_once(',')?;
                Some((number(x)?, number(y)?))
            })
            .collect::<Option<Vec<_>>>()?;
        let &[a, b, c, d] = vertices.as_slice() else {
            return None;
        };
        let midpoint = |x: Point, y: Point| ((x.0 + y.0) / 2., (x.1 + y.1) / 2.);
        let (start, stop) = (midpoint(a, d), midpoint(b, c));
        let (dx, dy) = (stop.0 - start.0, stop.1 - start.1);
        let eq = |x: f64, y: f64| (x - y).abs() < 1.0e-6;
        if dx.hypot(dy) <= 0.
            || !eq((a.0 - d.0).hypot(a.1 - d.1), 3.5)
            || !eq(b.0 - a.0, dx)
            || !eq(b.1 - a.1, dy)
            || !eq((a.0 - d.0) * dx + (a.1 - d.1) * dy, 0.)
        {
            return None;
        }
        Some(Self {
            sides: [(a, b), (d, c)],
            center: (start, stop),
        })
    }
    fn paint(&self, hash: u64, shared: bool) -> Option<String> {
        let mut out = String::new();
        if shared {
            for ((x, y), (u, v)) in self.sides {
                write!(out,r#"<line data-hash="{hash}" class="hollow" x1="{x}" y1="{y}" x2="{u}" y2="{v}" style="stroke-dasharray: none;pointer-events:none"/>"#).ok()?;
            }
        } else {
            let ((x, y), (u, v)) = self.center;
            write!(out,r#"<line data-hash="{hash}" class="lent" x1="{x}" y1="{y}" x2="{u}" y2="{v}" style="pointer-events:none"/>"#).ok()?;
        }
        Some(out)
    }
}

fn hit(n: Node<'_, '_>, width: f64) -> Option<String> {
    let ((x, y), (u, v)) = line(n)?;
    Some(format!(
        r#"<path d="M{x} {y}L{u} {v}" style="fill:none;stroke:transparent;stroke-width:{width}px;pointer-events:stroke"/>"#
    ))
}

// At function entry the column may be a primitive field accessed
// through a mutable parameter. Its permission belongs to the field,
// independent of the visual convention for the reference slot.
pub(super) fn changeable(p: &verify::Proven) -> bool {
    matches!(p.fact(), Fact::Access {
        access: Access::FieldOfReference { root, entry_read_write: true, after_direct_use: None },
        copy: true, ..
    } if root.ty == Category::MutRef)
}

pub(super) fn entry_field(
    p: &verify::Proven,
    nodes: &[Node<'_, '_>],
    by_id: &BTreeMap<&str, usize>,
    registered: &Columns,
    rows: &Rows,
) -> Option<Change> {
    let n = *nodes.get(p.node())?;
    let Fact::Access { place, .. } = p.fact() else {
        return None;
    };
    if !changeable(p)
        || n.attribute("data-rv-kind")? != "line"
        || n.attribute("data-rv-line")?.parse::<usize>().ok()? + 1
            != n.attribute("data-rv-line-end")?.parse::<usize>().ok()?
    {
        return None;
    }
    field_rails(p.node(), p.domain().body.def_index(), place, nodes, by_id, registered, rows, None)
}

/// `ended`: the height from which on the field can't be used any more.
#[allow(clippy::too_many_arguments)]
pub(super) fn field_rails(
    index: usize,
    def: u32,
    place: &Named,
    nodes: &[Node<'_, '_>],
    by_id: &BTreeMap<&str, usize>,
    registered: &Columns,
    rows: &Rows,
    ended: Option<i64>,
) -> Option<Change> {
    let n = *nodes.get(index)?;
    let mark = n.attribute("data-rv-mark")?;
    let handle = MarkHandle::parse(mark)?;
    let MarkHandle::Stroke {
        body,
        hash,
        leg,
        row,
        end,
        state: Some(s),
        inactive: None,
    } = &handle
    else {
        return None;
    };
    let (owner, places) = registered.get(hash)?;
    if handle.token() != mark
        || *body != def
        || body != owner
        || !places.contains(&place.id)
        || leg.0.is_empty() != (n.attribute("data-rv-kind")?=="line")
        || s.init != Init::Own
        || s.partial
        || s.shared
        || s.mutable
        || s.reserved
        || s.reference_live != matches!(place.ty, Category::SharedRef | Category::MutRef).then_some(true)
        || !matches!(n.attribute("data-rv-kind")?, "line" | "branch_line")
        || n.attribute("data-rv-state")? != "full_privilege"
        || n.attribute("data-rv-label")
            .or_else(|| n.attribute("data-rv-var"))?
            != place.name
        || n.attribute("data-rv-line")?.parse::<usize>().ok()? != rows.get(row)?.0
        || n.attribute("data-rv-line-end").or_else(|| (row == end).then(|| n.attribute("data-rv-line")).flatten())?.parse::<usize>().ok()? != rows.get(end)?.0
        || rows.get(row)?.0 > rows.get(end)?.0
    {
        return None;
    }
    if !leg.0.is_empty() {
        if !n.has_tag_name("polygon") || n.attribute("data-rv-leg")? != leg.to_string()
            || !matches!((n.attribute("data-rv-rule")?, row == end),("observed" | "observed exit" | "exit" | "break_port",false) | ("fork_cell",true)) {
            return None;
        }
        return exclusive_rail(index,nodes,by_id,None,ended,None);
    }
    // A skip over an irrefutable arm has two turns. The adjoining
    // uprights use the very same mitered ends as the sloping sides.
    exclusive_rail(index,nodes,by_id,None,ended,None)
}

/// The dashes of a centre line whose place can't be used from `ended` on.
fn ending(ribbon: &Ribbon, ended: Option<i64>) -> Option<String> {
    let ((x, y), (u, v)) = ribbon.center;
    let Some(cut) = ended.map(|cut| cut as f64) else {
        return Some("none".into());
    };
    if cut <= y {
        return Some("4 4".into());
    }
    if cut >= v {
        return Some("none".into());
    }
    let length = (u - x).hypot(v - y);
    invalidation::dashes(length * (cut - y) / (v - y), length)
}

/// The stretch of a rail over which its target is lent. Around it the rail
/// stays solid. Gives the lines from top to bottom.
fn lent_part(hash: u64, ribbon: &Ribbon, (from, to): (i64, i64)) -> Option<(String, usize)> {
    let ((x, top), (u, bottom)) = ribbon.center;
    if top >= bottom {
        return None;
    }
    let (from, to) = ((from as f64).clamp(top, bottom), (to as f64).clamp(top, bottom));
    let at = |y: f64| x + (u - x) * (y - top) / (bottom - top);
    let cap = if x != u { "stroke-linecap:round;" } else { "" };
    let mut out = String::new();
    let mut count = 0;
    for (class, y, v) in [("solid", top, from), ("lent", from, to), ("solid", to, bottom)] {
        if y < v {
            let cap = if class == "solid" { format!("stroke-dasharray: none;{cap}") } else { String::new() };
            write!(out, r#"<line data-hash="{hash}" class="{class}" x1="{}" y1="{y}" x2="{}" y2="{v}" style="{cap}pointer-events:none"/>"#, at(y), at(v)).ok()?;
            count += 1;
        }
    }
    Some((out, count))
}

/// A variable that can be given a new reference has a rail of one line in an
/// arm. Keep that line for the pointer and paint beside the hit polygon.
pub(super) fn lent_lane(
    index: usize,
    nodes: &[Node<'_, '_>],
    by_id: &BTreeMap<&str, usize>,
    rows: (i64, i64),
) -> Option<Change> {
    let n = *nodes.get(index)?;
    let part = nodes[*by_id.get(format!("{}/line", n.attribute("data-rv-id")?).as_str())?];
    let hash = n.attribute("data-hash")?.parse().ok()?;
    if part.attribute("data-hash") != n.attribute("data-hash") || line(part).is_none() {
        return None;
    }
    let (brush, count) = lent_part(hash, &Ribbon::from_polygon(n)?, rows)?;
    let end = n.range().end;
    Some(Change {
        edits: vec![
            (end..end, brush),
            (part.attribute_node("class")?.range(), r#"class="tooltip-trigger""#.to_owned()),
            (part.attribute_node("style")?.range(),
                r#"style="stroke:transparent;stroke-width:5px;pointer-events:stroke""#.to_owned()),
        ],
        children: vec![(index, count)],
    })
}

fn solid_group(index: usize, hash:u64, a: Node<'_, '_>, b: Node<'_, '_>, ribbon: &Ribbon, ended: Option<i64>, lent: Option<(i64, i64)>) -> Option<Change> {
    if let Some(rows) = lent {
        let (brush, count) = lent_part(hash, ribbon, rows)?;
        return Some(Change {
            edits: vec![(a.range(), hit(a, 1.5)? + &brush), (b.range(), hit(b, 1.5)?)],
            children: vec![(index, count)],
        });
    }
    let ((x, y), (u, v)) = ribbon.center;
    let dash = ending(ribbon, ended)?;
    let cap = if x != u { "stroke-linecap:round;" } else { "" };
    // Keep the transparent polygon and the original outer hit edges.
    let solid = format!(
        r#"<line data-hash="{hash}" class="solid" x1="{x}" y1="{y}" x2="{u}" y2="{v}" style="stroke-dasharray: {dash};{cap}pointer-events:none"/>"#
    );
    Some(Change {
        edits: vec![
            (a.range(), hit(a, 1.5)? + &solid),
            (b.range(), hit(b, 1.5)?),
        ],
        children: vec![(index, 1)],
    })
}

struct Stroke {
    stem: String,
    token: String,
    state: &'static str,
    hash: u64,
    reference: bool,
}

impl Stroke {
    fn for_mark(
        p: &verify::Proven,
        n: Node<'_, '_>,
        ids: &mut BTreeSet<String>,
        registered: &Columns,
        rows: &Rows,
    ) -> Option<Self> {
        let mark = n.attribute("data-rv-mark")?;
        let mut handle = MarkHandle::parse(mark)?;
        // A closure in the arguments runs after the call has started,
        // so there the receiver's reservation is already the borrow.
        let callback = matches!(p.fact(), Fact::Access {
            access: Access::Pending { callback: Some(_), .. }, ..
        });
        let old = if callback { "partial_privilege" } else { "full_privilege" };
        if handle.token() != mark
            || n.attribute("data-rv-state")? != old
            || n.has_attribute("transform")
        {
            return None;
        }
        let MarkHandle::Stroke {
            body,
            hash,
            state: Some(s),
            inactive: None,
            leg,
            row,
            end,
        } = &mut handle
        else {
            return None;
        };
        let (owner, places) = registered.get(hash)?;
        let Fact::Access { place, .. } = p.fact() else {
            return None;
        };
        let reference = place.ty == Category::MutRef;
        let kind = n.attribute("data-rv-kind")?;
        if *body != p.domain().body.def_index()
            || body != owner
            || !places.contains(&place.id)
            || leg.0.is_empty() != (kind == "line")
            || rows.get(row)?.0 != n.attribute("data-rv-line")?.parse::<usize>().ok()?
            || rows.get(end)?.0
                != n.attribute("data-rv-line-end")
                    .unwrap_or(n.attribute("data-rv-line")?)
                    .parse::<usize>()
                    .ok()?
            || s.init != Init::Own
            || s.partial
            || s.mutable
            || s.shared
            || s.reserved != callback
            || s.reference_live != reference.then_some(true)
        {
            return None;
        }
        s.reserved = false;
        let state = match p.execution.connector_loan? {
            LoanKind::Shared if !reference => {
                s.shared = true;
                "partial_privilege"
            }
            LoanKind::Mutable => {
                s.mutable = true;
                // The caption can name a simultaneous shared field loan.
                s.shared = matches!(
                    p.fact(),
                    Fact::Access {
                        access: Access::Constraint { mutable: false, .. },
                        ..
                    }
                ) || p.execution.field_borrows.as_ref().is_some_and(|detail|
                    detail.loans.iter().any(|l| l.kind == LoanKind::Shared));
                "revoked_privilege"
            }
            _ => return None,
        };
        let hash = *hash;
        let stem = key(n.attribute("data-rv-id")?, old, state, ids)?;
        Some(Self {
            stem,
            token: handle.token(),
            state,
            hash,
            // A reassignable parameter has a single 5px rail, even
            // when its stored value is a reference. Preserve that hit
            // area on an exclusive field loan through the parameter.
            reference: reference && !(n.has_tag_name("line") && p.execution.field_borrows.is_some()),
        })
    }
    fn edit(&self, n: Node<'_, '_>) -> Option<Change> {
        let mut edits = vec![];
        for (attr, value) in [
            ("data-rv-id", &*self.stem),
            ("data-rv-mark", &*self.token),
            ("data-rv-state", self.state),
        ] {
            edits.push((
                n.attribute_node(attr)?.range(),
                format!(r#"{attr}="{}""#, escape(value)),
            ));
        }
        Some(Change {
            edits,
            children: vec![],
        })
    }
    // A straight reference stroke has one enclosing pointer target.
    // Neither child rail carries a second proof.
    fn straight(&self, n: Node<'_, '_>, index: usize) -> Option<Change> {
        if n.has_tag_name("line") && !self.reference {
            let ((x, y), (u, v)) = line(n)?;
            if x != u
                || y >= v
                || n.attribute("data-hash")?.parse::<u64>().ok()? != self.hash
                || !n
                    .attribute("class")?
                    .split_whitespace()
                    .any(|s| s == "solid")
            {
                return None;
            }
            let ribbon = Ribbon {
                sides: [
                    ((x - 1.75, y), (x - 1.75, v)),
                    ((x + 1.75, y), (x + 1.75, v)),
                ],
                center: ((x, y), (x, v)),
            };
            let shared = self.state == "partial_privilege";
            let paint = ribbon.paint(self.hash, shared)?;
            let new = self.wrap(n, &self.stem, &self.token, &paint)?;
            return Some(Change {
                edits: vec![(n.range(), new)],
                children: vec![(index, if shared { 3 } else { 2 })],
            });
        }
        if !n.has_tag_name("g") || self.state != "revoked_privilege" {
            return None;
        }
        let (a, b, ribbon) = grouped(n, self.hash)?;
        let mut change = self.edit(n)?;
        change
            .edits
            .push((a.range(), hit(a, 1.5)? + &ribbon.paint(self.hash, false)?));
        change.edits.push((b.range(), hit(b, 1.5)?));
        change.children.push((index, 1));
        Some(change)
    }
    fn companion(
        &self,
        n: Node<'_, '_>,
        poly: Node<'_, '_>,
        part: &str,
        paint: &str,
    ) -> Option<String> {
        let bevel = matches!(part, "bevel1" | "bevel2");
        let old = poly.attribute("data-rv-mark")?;
        let token = if bevel && n.attribute("data-rv-mark")? != old {
            // This short joint retains the second (outgoing) stroke's
            // own identity and arm caption, even when it changes state.
            let (first, second) = n.attribute("data-rv-mark")?.split_once(' ')?;
            let MarkHandle::Stroke {
                body,
                hash,
                leg,
                row,
                ..
            } = MarkHandle::parse(second)?
            else {
                return None;
            };
            let MarkHandle::Stroke {
                body: b,
                leg: g,
                end,
                ..
            } = MarkHandle::parse(old)?
            else {
                return None;
            };
            if first != old || hash != self.hash || body != b || leg != g || row != end {
                return None;
            }
            format!("{} {second}", self.token)
        } else {
            if (bevel && n.has_attribute("data-rv-leg"))
                || (!bevel && n.attribute("data-rv-leg") != poly.attribute("data-rv-leg"))
                || [
                "data-rv-mark",
                "data-rv-rule",
                "data-rv-from-site",
                "data-rv-to-site",
                "data-rv-incoming",
            ]
            .iter()
            .any(|&k| n.attribute(k) != poly.attribute(k))
            {
                return None;
            }
            self.token.clone()
        };
        let class = if self.reference { "hollow" } else { "solid" };
        if n.attribute("data-rv-part")? != part
            || !n.attribute("class")?.split_whitespace().any(|v| v == class)
            || [
                "data-hash",
                "data-rv-line",
                "data-rv-line-end",
                "data-rv-var",
                "data-rv-kind",
                "data-rv-state",
            ]
            .iter()
            .any(|&k| n.attribute(k) != poly.attribute(k))
        {
            return None;
        }
        self.wrap(n, &format!("{}/{part}", self.stem), &token, paint)
    }
    fn wrap(&self, n: Node<'_, '_>, id: &str, token: &str, paint: &str) -> Option<String> {
        let mut out = String::from("<g");
        for attr in n.attributes() {
            let value = match attr.name() {
                "style" | "x1" | "x2" | "y1" | "y2" => continue,
                "class" => "tooltip-trigger".to_string(),
                "data-rv-id" => id.to_string(),
                "data-rv-state" => self.state.to_owned(),
                "data-rv-mark" => token.to_string(),
                _ => attr.value().to_owned(),
            };
            write!(out, r#" {}="{}""#, attr.name(), escape(&value)).ok()?;
        }
        write!(
            out,
            ">{}{paint}</g>",
            hit(n, if self.reference { 1.5 } else { 5. })?
        )
        .ok()?;
        Some(out)
    }
}

pub(super) fn replacement(
    p: &verify::Proven,
    proofs: &[verify::Proven],
    nodes: &[Node<'_, '_>],
    by_id: &BTreeMap<&str, usize>,
    ids: &mut BTreeSet<String>,
    registered: &Columns,
    rows: &Rows,
) -> Option<Change> {
    let poly = *nodes.get(p.node())?;
    let stroke = Stroke::for_mark(p, poly, ids, registered, rows)?;
    if poly.attribute("data-rv-kind") == Some("line") {
        return stroke.straight(poly, p.node());
    }
    if poly.attribute("data-hash")?.parse::<u64>().ok()? != stroke.hash {
        return None;
    }
    // The rail of a variable that can be given a new reference is one line.
    let stroke = Stroke {
        reference: stroke.reference && !(p.execution.field_borrows.is_some()
            && by_id.contains_key(format!("{}/line", poly.attribute("data-rv-id")?).as_str())),
        ..stroke
    };
    let mut change = stroke.edit(poly)?;
    let base = poly.attribute("data-rv-id")?;
    let ribbon = Ribbon::from_polygon(poly)?;
    let shared = stroke.state == "partial_privilege";
    let paint = ribbon.paint(stroke.hash, shared)?;
    let parts: &[_] = if stroke.reference {
        let bevels = ["bevel1", "bevel2"].map(|s| by_id.contains_key(format!("{base}/{s}").as_str()));
        match bevels {
            [true, true] => &["side1", "side2", "bevel1", "bevel2"],
            [false, false] if ribbon.center.0.0 == ribbon.center.1.0
                && ribbon.center.0.1 < ribbon.center.1.1 => &["side1", "side2"],
            _ => return None,
        }
    } else {
        &["line"]
    };
    // A vertical stem ending at a jump bar has a shorter hit
    // polygon. Verify both rail ends against the exact bar before
    // preserving those longer pointer paths.
    let at_stop = if stroke.reference && parts.len() == 2 {
        let sides = [
            nodes[*by_id.get(format!("{base}/side1").as_str())?],
            nodes[*by_id.get(format!("{base}/side2").as_str())?],
        ];
        if [line(sides[0])?, line(sides[1])?] != ribbon.sides {
            rails::meets_stop(&ribbon, poly, &sides, nodes)?;
            true
        } else {
            false
        }
    } else {
        false
    };
    for (idx, &part) in parts.iter().enumerate() {
        let &i = by_id.get(format!("{base}/{part}").as_str())?;
        let n = nodes[i];
        let (a, b) = line(n)?;
        if stroke.reference {
            let (start, stop) = ribbon.sides[idx % 2];
            if (idx < 2 && !at_stop && (a, b) != (start, stop)) || (idx >= 2 && a != stop) {
                return None;
            }
            if idx >= 2 && n.attribute("data-rv-mark") == poly.attribute("data-rv-mark")
            {
                verify::captions::loan_bend(nodes, proofs, n, p)?;
            }
        } else {
            let (start, stop) = ribbon.center;
            if (start.0 - a.0).hypot(start.1 - a.1) > 1.0e-6
                || (stop.0 - b.0).hypot(stop.1 - b.1) > 1.0e-6
            {
                return None;
            }
        }
        let group = stroke.companion(n, poly, part, if idx == 0 { &paint } else { "" })?;
        change.edits.push((n.range(), group));
        change.children.push((
            i,
            if idx != 0 {
                1
            } else if shared {
                3
            } else {
                2
            },
        ));
    }
    Some(change)
}
