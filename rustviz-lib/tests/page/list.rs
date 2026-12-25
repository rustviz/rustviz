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
    pub fn read(v: &Value) -> Self {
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
            out.marks.push(Mark {
                kind: match name(&m["kind"]).as_str() {
                    "Dot" => Kind::Dot, "Line" => Kind::Line, "Bracket" => Kind::Bracket, "Arrow" => Kind::Arrow, "Call" => Kind::Call,
                    "Function" => Kind::Function, "Header" => Kind::Header, "Frame" => Kind::Frame, _ => Kind::Other },
                body: m["body"].as_u64(), on, to,
                rows: m["rows"][0].as_u64().zip(m["rows"][1].as_u64()).map(|(a, b)| (a as usize, b as usize)),
                events: m["events"].as_array().into_iter().flatten().filter_map(|e| {
                    let o = &e["occurrence"];
                    Some(Event { at: at(&o["at"])?, exit: at(&o["exit"]), to: at(&o["successor"]), role: name(&e["role"]) })
                }).collect(),
                has_events: m["events"].as_array().is_some_and(|a| !a.is_empty()),
                points: cuts.filter_map(|c| Some((point(&c["at"])?, c["row"].as_u64()? as usize))).collect(),
                shows: m["state"].get("shows").map(|s| match name(s).as_str() {
                    "All" => Shows::Held, "ReadOnly" => Shows::ReadOnly, "Lent" => Shows::Lent, "Partly" => Shows::Partly, "NoValue" => Shows::Nothing,
                    "Refused" => Shows::Refused, "CountedGone" => Shows::CountedGone, "TakenOut" => Shows::TakenOut,
                    other => panic!("a state no rule knows: {other}") }),
                waits: m["state"]["waits"] == true,
                without: m["without"].as_array().into_iter().flatten().map(&name).collect(),
            });
        }
        out.of = v["elements"].as_array().into_iter().flatten().filter_map(|e| Some((e[0].as_str()?.to_owned(), e[1].as_u64()? as usize))).collect();
        out
    }
}
