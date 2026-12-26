//! The page's own list of marks (`rustviz-plugin/page/src/plan.rs`). What
//! each element stands for, in the compiler's terms. The texts are written
//! from this list, so the rules hold it against rustc as they do the drawing.

use super::rustc::{at, At, Place};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind { Dot, Line, Bracket, Arrow, Call, Function, Header, Frame, Other }

/// A point of the compiler's graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Point { Before(At), After(At), Edge(At, At) }

/// What a line says of its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shows { Held, ReadOnly, Lent, Partly, Nothing, Refused, CountedGone, TakenOut }

impl Shows {
    /// It says the value is all there, whoever may use it now.
    pub fn held(self) -> bool { matches!(self, Shows::Held | Shows::ReadOnly | Shows::Lent) }
}

#[derive(Clone, Debug)]
pub struct Event { pub at: At, pub exit: Option<At>, pub to: Option<At>, pub role: String }

/// The drawing numbers points and edges separately in each body.
/// Keep the translation outside the render changed by a damage test.
pub struct Positions(BTreeMap<u64, Coordinates>);

struct Coordinates {
    points: Vec<At>,
    edges: Vec<(usize, usize)>,
    gaps: Vec<Vec<usize>>,
}

impl Coordinates {
    fn point(&self, n: usize) -> Result<At, String> {
        self.points.get(n).copied().ok_or_else(|| format!("missing point {n}"))
    }

    fn edge(&self, e: usize) -> Result<(At, At), String> {
        let &(a, b) = self.edges.get(e).ok_or_else(|| format!("missing edge {e}"))?;
        Ok((self.point(a)?, self.point(b)?))
    }

    fn cuts(&self, at: &Value, row: usize, points: &mut Vec<(Point, usize)>) -> Result<(), String> {
        if let Some(n) = at["Before"].as_u64() {
            points.push((Point::Before(self.point(n as usize)?), row));
        } else if let Some(e) = at["Along"].as_u64() {
            let (a, b) = self.edge(e as usize)?;
            points.push((Point::Edge(a, b), row));
        } else if let Some(g) = at["Entering"][0].as_u64() {
            // A gap can belong to just some predecessors of a join.
            // A Before at the common successor would admit the others.
            let n = at["Entering"][1].as_u64().ok_or("missing join point")? as usize;
            let to = self.point(n)?;
            let mut found = false;
            for &e in self.gaps.get(g as usize).ok_or("missing gap")? {
                let (a, b) = self.edge(e)?;
                if b == to {
                    points.push((Point::Edge(a, b), row));
                    found = true;
                }
            }
            if !found { return Err(format!("no way into gap {g} at {to:?}")); }
        } else { return Err(format!("unknown point {at}")); }
        Ok(())
    }
}

impl Positions {
    pub fn read(witnesses: &Value) -> Self {
        Self(witnesses.as_array().into_iter().flatten().map(|w| {
            let pairs = |name: &str| w[name].as_array().unwrap().iter().map(|q| at(q).unwrap()).collect();
            let gaps = w["cuts"].as_array().unwrap().iter().map(|c| {
                c[3].as_array().unwrap().iter().map(|e| e.as_u64().unwrap() as usize).collect()
            }).collect();
            (w["body"].as_u64().unwrap(), Coordinates { points: pairs("locations"), edges: pairs("edges"), gaps })
        }).collect())
    }

    /// The strings in a mark's events array describe its appearance.
    /// Several instructions with one appearance can have different
    /// destinations. Read all of them from the typed reasons.
    fn events(&self, mark: &Value, points: &mut Vec<(Point, usize)>) -> Result<Vec<Event>, String> {
        let mut events = Vec::new();
        for part in mark["reason"]["parts"].as_array().into_iter().flatten() {
            let body = part[0].as_u64().ok_or("missing body in reason")?;
            for c in part[1]["causes"].as_array().into_iter().flatten() {
                let site = || self.0.get(&body).ok_or_else(|| format!("no positions for body {body}"));
                if let Some(line) = c["fact"].get("Line") {
                    let row = c["interval"][0].as_u64().ok_or("line without an interval")?;
                    site()?.cuts(&line[1], row as usize, points)?;
                }
                let Some(event) = c["data"].get("Event") else { continue };
                let what = &event["what"];
                let role = if c["fact"].get("Entry").is_some() { "Parameter" }
                    else if let Some(p) = what.get("Transfer") {
                        if let Some(give) = p.get("Give") { give["method"].as_str().ok_or("missing method")? }
                        else if p.get("Result").is_some() { "Init" }
                        else if p.get("Lend").is_some() { "Borrow" }
                        else if p.get("Back").is_some() { "End" }
                        else if p.get("Parameter").is_some() { "Parameter" }
                        else { return Err(format!("unknown transfer {p}")); }
                    } else if what.get("Store").is_some() { "Init" }
                    else if what.get("Inspect").is_some() { "Read" }
                    else if what.get("Change").is_some() { "Write" }
                    else if what.get("Destruction").is_some() || c["fact"].get("Cleanup").is_some() { "Drop" }
                    else { what.as_object().and_then(|m| m.keys().next()).ok_or("unknown event")? };
                let site = site()?;
                let here = site.point(c["at"].as_u64().ok_or("event without a point")? as usize)?;
                let exit = c["jump"].as_u64().map(|n| site.point(n as usize)).transpose()?;
                let (at, to) = if let Some(e) = c["way"].as_u64() {
                    let (a, b) = site.edge(e as usize)?;
                    (a, Some(b))
                } else { (here, None) };
                events.push(Event { at, exit, to, role: role.to_owned() });
            }
        }
        Ok(events)
    }
}

#[derive(Clone, Debug)]
pub struct Mark {
    pub kind: Kind,
    pub body: Option<u64>,
    /// The column it is on, or where an arrow starts; and where one leads.
    pub on: Option<u64>,
    pub to: Option<u64>,
    /// Its first and last row in the source.
    pub rows: Option<(usize, usize)>,
    pub events: Vec<Event>,
    /// True when the mark's raw `events` list in `marks.json` is non-empty (string or structured).
    pub has_events: bool,
    /// The points it stands for, each with the row it is drawn on.
    pub points: Vec<(Point, usize)>,
    /// The drawing's promise about the dot and about a separate way out.
    pub filled: bool,
    pub exit_drop: bool,
    pub shows: Option<Shows>,
    /// Other ways run beside this stretch of it.
    pub waits: bool,
    pub without: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Column {
    pub body: Option<u64>,
    pub label: String,
    pub places: Vec<Place>,
    /// Its header has what it leads to beside its name.
    pub is_reference: bool,
}

#[derive(Default)]
pub struct List {
    pub marks: Vec<Mark>,
    /// Each element of the page, by its id: which mark it draws.
    pub of: BTreeMap<String, usize>,
    pub columns: BTreeMap<u64, Column>,
}

fn point(v: &Value) -> Option<Point> {
    if let Some(e) = v.get("Edge") { return Some(Point::Edge(at(&e["from"])?, at(&e["to"])?)) }
    if let Some(l) = v.get("After") { return Some(Point::After(at(l)?)) }
    Some(Point::Before(at(&v["Before"])?))
}

impl List {
    pub fn read(v: &Value, positions: &Positions) -> Result<Self, String> {
        let mut out = List::default();
        for m in v["list"].as_array().into_iter().flatten() {
            let name = |v: &Value| v.as_str().map(str::to_owned).or_else(|| Some(v.as_object()?.keys().next()?.clone())).unwrap_or_default();
            let mut column = |v: &Value| {
                let c = v.get("Column")?;
                let hash = c["hash"].as_u64()?;
                out.columns.entry(hash).or_insert_with(|| Column { body: c["body"].as_u64(), label: c["label"].as_str().unwrap_or("").to_owned(),
                    places: c["places"].as_array().into_iter().flatten().filter_map(Place::read).collect(), is_reference: false });
                Some(hash)
            };
            let (on, to) = (column(&m["on"]), column(&m["to"]));
            let cuts = ["from", "on", "to"].into_iter().flat_map(|k| m["path"][k].as_array().into_iter().flatten());
            let mut points = cuts.filter_map(|c| Some((point(&c["at"])?, c["row"].as_u64()? as usize))).collect();
            let events = if m.get("reason").is_some() {
                positions.events(m, &mut points)?
            } else {
                m["events"].as_array().into_iter().flatten().filter_map(|e| {
                    let o = &e["occurrence"];
                    Some(Event { at: at(&o["at"])?, exit: at(&o["exit"]), to: at(&o["successor"]), role: name(&e["role"]) })
                }).collect()
            };
            out.marks.push(Mark {
                kind: match name(&m["kind"]).as_str() {
                    "Dot" => Kind::Dot, "Line" => Kind::Line, "Bracket" => Kind::Bracket, "Arrow" => Kind::Arrow, "Call" => Kind::Call,
                    "Function" => Kind::Function, "Header" => Kind::Header, "Frame" => Kind::Frame, _ => Kind::Other },
                body: m["body"].as_u64(), on, to,
                rows: m["rows"][0].as_u64().zip(m["rows"][1].as_u64()).map(|(a, b)| (a as usize, b as usize)),
                filled: m["falls"] == "Always",
                exit_drop: m["falls"] == "Never" && m["reason"]["parts"].as_array().into_iter().flatten()
                    .flat_map(|part| part[1]["causes"].as_array().into_iter().flatten()).any(|c| {
                        let e = &c["data"]["Event"];
                        let what = &e["what"];
                        let fate = &what["Leaves"]["then"];
                        // An early return can have no introduction.
                        // The jump still owns the fate of the value.
                        c["jump"].is_number() && (
                            matches!(name(fate).as_str(), "Dropped" | "IfPresent") || what["Destruction"].get("Part").is_some())
                    }),
                has_events: !events.is_empty() || m["events"].as_array().is_some_and(|a| !a.is_empty()),
                events,
                points,
                shows: m["state"].get("shows").map(|s| match name(s).as_str() {
                    "All" => Shows::Held, "ReadOnly" => Shows::ReadOnly, "Lent" => Shows::Lent, "Partly" => Shows::Partly, "NoValue" => Shows::Nothing,
                    "Refused" => Shows::Refused, "CountedGone" => Shows::CountedGone, "TakenOut" => Shows::TakenOut,
                    other => panic!("a state no rule knows: {other}") }),
                waits: m["state"]["waits"] == true,
                without: m["without"].as_array().into_iter().flatten().map(&name).collect(),
            });
        }
        out.of = v["elements"].as_array().into_iter().flatten().filter_map(|e| Some((e[0].as_str()?.to_owned(), e[1].as_u64()? as usize))).collect();
        Ok(out)
    }
}
