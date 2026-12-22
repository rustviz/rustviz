//! Final attachment check, also compiled by the installed-plugin tests.
//! The trusted slice comes from the checker and catalog, never from
//! parsing English. The submitted records and both SVG styles are
//! untrusted. Exact comparison includes qualifier, projected participants,
//! ordered occurrences, intervening bytes, markup and all attachments.
use roxmltree::{Document, Node};
use serde_json::Value;
use std::{collections::BTreeMap, fmt::Write};

pub(super) const TEXT: &str = "data-tooltip-text";
pub(super) const BRIEF: &str = "data-tooltip-brief";
pub(super) const IDS: &str = "data-rv-proofs";
pub(super) const BEFORE: &str = "data-rv-before";

// Check the endpoint of a source-dot claim against both the
// transfer and the aggregate it reaches. A ConstantIndex of an
// array is not a tuple projection with the same number.
fn component_receipt(q: &Value, all: &[Value]) -> bool {
    let dest = &q["fact"]["to"]["Place"];
    let (Some(steps), Some(projection)) = (
        dest["components"].as_array(), dest["id"]["projection"].as_array(),
    ) else { return false };
    if steps.is_empty() || steps.len() != projection.len() ||
        q["fact"]["source"]["ty"] != dest["ty"] {
        return false;
    }
    for (step, p) in steps.iter().zip(projection) {
        if let (Some(i), Some(n)) = (step["Array"]["index"].as_u64(), step["Array"]["length"].as_u64()) {
            let index = &p["constant_index"];
            if i >= n || index["offset"] != i || index["min_length"] != n || index["from_end"] != false {
                return false;
            }
        } else if let Some(i) = step["Tuple"].as_u64().or_else(||step["Field"]["index"].as_u64()) {
            if p["field"] != i { return false; }
        } else { return false; }
    }
    // An update to an existing variable is certified by the move
    // and the named destination. Its aggregate needn't have a
    // separate acquisition dot (e.g. x = Pair { a: s, b: x.f() }).
    if q["literal_input"].is_null() {
        return dest["name"].as_str().is_some_and(|s|s.split_whitespace().count()==1)
            && steps.iter().all(|t| t["Tuple"].is_number() || t["Field"].is_object());
    }
    q["literal_input"] == true && all.iter().any(|s| {
        let store = &s["fact"];
        let agg = &store["origin"]["Aggregate"];
        let Some(n) = agg["arity"].as_u64() else { return false };
        let head = &steps[0];
        let shape = match agg["form"].as_str() {
            Some("Array") => head["Array"]["length"] == n,
            Some("Tuple") => head["Tuple"].as_u64().is_some_and(|i|i<n),
            _ => agg["form"]["Struct"].is_string() && agg["form"]["Struct"] == head["Field"]["adt"]
                && head["Field"]["index"].as_u64().is_some_and(|i|i<n),
        };
        shape && store["kind"] == "Store" && store["dest"]["id"]["local"] == dest["id"]["local"]
            && store["dest"]["id"]["projection"].as_array().is_some_and(Vec::is_empty)
            && ["body","delivery"].iter().all(|k|s[k]==q[k])
    })
}

pub(super) const PRIVATE: [&str; 12] = [
    "data-rv-v2-exit-junction",
    "data-rv-v2-exit-spur",
    "data-rv-v2-stem",
    "data-rv-claim",
    "data-rv-stmt",
    "data-rv-v2",
    "data-rv-v2-local",
    "data-rv-v2-capture",
    "data-rv-v2-temp",
    "data-rv-v2-call",
    "data-rv-v2-return",
    "data-rv-v2-static",
];

pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub(super) fn inactive(s: &str) -> String {
    s.split_whitespace()
        .filter(|s| !matches!(*s,"tooltip-trigger"|"fn-trigger"))
        .collect::<Vec<_>>()
        .join(" ")
}
fn identity(n: Node<'_, '_>) -> Vec<(String, String)> {
    n.attributes()
        .filter(|a| !PRIVATE.contains(&a.name()) && ![TEXT, BRIEF, IDS, BEFORE].contains(&a.name()))
        .map(|a| {
            (
                a.name().to_owned(),
                if a.name() == "class" {
                    inactive(a.value())
                } else {
                    a.value().to_owned()
                },
            )
        })
        .collect()
}

fn check_line(r: &Value, style: &str, range: &str, offset: usize) -> Result<usize, &'static str> {
    let s = r[style].as_str().ok_or("missing text")?;
    let end = offset + s.len();
    if s.trim().is_empty()
        || s.split_whitespace().count() > 25
        || r[range][0] != offset
        || r[range][1] != end
    {
        return Err("bad visible range");
    }
    Ok(end)
}

// A bound reborrow is an adjacent pair of Ref statements, followed,
// for a tracked child, by an exact edge in the same block.
fn bound_reborrow(r: &Value) -> Option<()> {
    fn point(value: &Value) -> Option<(usize,usize)> {
        let (block, index) = value.as_str()?.strip_prefix("bb")?.strip_suffix(']')?.split_once('[')?;
        Some((block.parse().ok()?, index.parse().ok()?))
    }
    let f = &r["fact"];
    let b = &r["reborrow"];
    let a = &b["parent"];
    let via = &b["reference"];
    let tmp = via["local"].as_u64()?;
    let (block,first) = point(&a["issue"])?;
    let issue = b["issue"].as_str()?;
    let at = first.checked_add(1)?;
    if f["kind"] != "Store" || !f["origin"].is_null() || !f["stored"].is_null()
        || f["dest"] != b["holder"] || !a["receiver"].is_null()
        || point(&b["issue"])? != (block,at) || r["witness"] != format!("Point(At({issue}))")
        || tmp == 0 || tmp == f["dest"]["id"]["local"].as_u64()? || tmp == a["source"]["id"]["local"].as_u64()?
        || !via["projection"].as_array()?.is_empty()
        || b["borrowed"]["local"] != tmp || b["borrowed"]["projection"].as_array()?.as_slice() != ["deref"]
        || b["region"].as_u64()? == a["region"].as_u64()?
        || !matches!((b["kind"].as_str()?,f["dest"]["ty"].as_str()?),
            ("Shared","SharedRef") | ("Mutable","MutRef"))
    {
        return None;
    }
    let end = &b["end"];
    match a["kind"].as_str()? {
        "Shared" => (end.is_null() && b["kind"] == "Shared").then_some(()),
        "Mutable" => {
            let (bb,last) = point(&end["from"])?;
            (a["index"].as_u64()? != end["index"].as_u64()?
                && bb == block && last >= at
                && point(&end["to"])? == (bb,last.checked_add(1)?)
                && end["tracking_only"].is_boolean()).then_some(())
        }
        _ => None,
    }
}

// A source occurrence and the reborrow of that reference must supply
// one element, even when two positions use the same lender.
fn vector_loan(r: &Value, s: &Value) -> bool {
    let a = &r["fact"]["delivery"];
    let b = &s["fact"]["delivery"];
    let x = &a["origin"]["Borrow"];
    let y = &b["origin"]["Borrow"];
    let v = &a["parcel"]["Vector"];
    let (Some(index), Some(n), Some(route), Some(first), Some(second)) =
        (v["index"].as_u64(), v["list"]["arity"].as_u64(), r["route"].as_array(),
            a["definitions"].as_array(), b["definitions"].as_array()) else { return false };
    let Some(components) = a["components"].as_array() else { return false };
    let Some(offset) = route.len().checked_sub(components.len() + 5) else { return false };
    let [initial, again, .., array, pass, call] = &route[offset..] else { return false };
    matches!((r["phrase"].as_str(), s["phrase"].as_str()),
        (Some("VectorReborrow"), Some("VectorElement")) |
        (Some("VectorPosition"), Some("VectorHolds"))) && index < n && initial != again
        && ["body","arm","cue","label","route","delivery"].iter().all(|&k| r[k] == s[k])
        && r["fact"]["kind"] == "Handoff" && s["fact"]["kind"] == "Handoff"
        && r["witness"] != s["witness"] && r["delivery"] == *call
        && a["parcel"] == b["parcel"] && a["destination"] == b["destination"]
        && a["destination"]["Argument"]["slot"] == 0 && a["destination"]["Argument"]["callee"] == "vec!"
        && v["list"]["build"] == *array && v["list"]["pass"] == *pass
        && x["issue"] == *initial && y["issue"] == *again && a["reborrow"] == *again
        && b["reborrow"].is_null() && second.split_first() == Some((initial, first.as_slice()))
        && x["source"]["id"] == a["input"] && x["source"] == y["source"]
        && x["producer"] == y["producer"] && x["kind"] == y["kind"]
        && matches!(x["kind"].as_str(), Some("Shared" | "Mutable"))
        && b["input"] == v["reborrow_input"]
        && b["input"]["projection"].as_array().is_some_and(|p| p.len() == 1 && p[0] == "deref")
        && a["components"] == b["components"]
        && [a,b].iter().all(|d| d["source_side"] == true && d["receipt"] == false
            && d["read"] == d["origin"]["Borrow"]["issue"])
}

fn vector_reference(lines: &[&Value]) -> Option<()> {
    let &[start, position, holds] = lines else { return None };
    let fact = &start["fact"];
    let loan = &fact["loan"];
    let delivery = &position["fact"]["delivery"];
    let original = &delivery["origin"]["Borrow"];
    if fact["kind"] != "Borrow" || !start["phrase"].is_null()
        || !["usage", "to", "formatting"].iter().all(|&k| fact[k].is_null())
        || !["body", "arm", "cue", "label", "witness"].iter().all(|&k| start[k] == position[k])
        || !loan["index"].is_u64() || !["issue", "source", "kind"].iter().all(|&k| loan[k] == original[k])
        || start["witness"] != format!("Point(At({}))", loan["issue"].as_str()?)
        || holds["explain"] != "holds this reference." || holds["brief"] != holds["explain"]
    {
        return None;
    }
    let index = delivery["parcel"]["Vector"]["index"].as_u64()?;
    let (full, short) = match delivery["components"].as_array()?.as_slice() {
        [] => (format!("Element {index} of the new vector"), format!("Vector element {index}")),
        [part] => {
            let field = part["Field"]["field"].as_str()?;
            (format!("Field {field} of element {index} of the new vector"),
                format!("Field {field} of vector element {index}"))
        }
        _ => return None,
    };
    (position["explain"] == full && position["brief"] == short).then_some(())
}

// A single guard message has three proof ranges. One edge can
// leave at the switch, the other after reads in the selected block.
// Check the encoded paths independently of the original MIR query.
fn guard_exits(start:&Value, first:&Value, second:&Value) -> Option<()> {
    fn point(s:&str)->Option<(usize,usize)>{
        let (b,i)=s.strip_prefix("bb")?.strip_suffix(']')?.split_once('[')?;
        Some((b.parse().ok()?,i.parse().ok()?))
    }
    let fact=&start["fact"];
    let loan=&fact["loan"];
    let guard=&fact["usage"]["Guard"];
    let name=guard["binding"].as_str()?;
    let issue=loan["issue"].as_str()?;
    point(issue)?;
    if fact["kind"]!="Borrow" || !guard["slot"]["local"].is_u64() ||
        !guard["slot"]["projection"].as_array()?.is_empty() ||
        loan["kind"]!="Shared" || !loan["index"].is_u64() || !loan["region"].is_u64() ||
        start["witness"]!=format!("Point(At({issue}))") ||
        first["phrase"]["GuardLoan"]["binding"]!=name || second["phrase"]!="GuardExits" {
        return None
    }
    let leg=|end:&Value|{
        if ["body","node"].iter().any(|k|start[k]!=end[k]) ||
            end["fact"]["kind"]!="End" || end["fact"]["loan"]!=*loan ||
            !end["cue"].is_null() || !end["label"].is_null() ||
            ["returning","link","purpose","guard_end","operand","possible","secondary"].iter()
                .any(|k|!end["fact"][k].is_null()){return None}
        let (split,entry)=end["arm"].as_str()?.split_once(" -> ")?;
        let (from,to)=end["witness"].as_str()?.strip_prefix("Edge(")?.strip_suffix(')')?.split_once(", ")?;
        let (a,b,x,y)=(point(split)?,point(entry)?,point(from)?,point(to)?);
        (b.1==0 && ((a,b)==(x,y) || x.0==b.0 && y==(x.0,x.1.checked_add(1)?))).then_some((a,b))
    };
    let (split,a)=leg(first)?;
    let (other,b)=leg(second)?;
    (split==other && a!=b).then_some(())
}

// A drop of an old occupant precedes the store into its slot. A
// claim of a *numbered* reassignment also needs every earlier store
// on the same surface in its own certified straight-line history.
fn replacement(lines: &[&Value], i: usize) -> Option<()> {
    let r=lines[i];
    let edge=&r["overwrite"];
    let f=&r["fact"];
    let destroy=f["kind"]=="Drop";
    let base=&edge["base"];
    let subject=match f["kind"].as_str()? {
        "Store"|"WriteThrough"=>&f["dest"],
        "Drop"=>&f["place"],
        _=>return None,
    };
    let at=edge[if destroy{"drop"}else{"store"}].as_str()?;
    let outgoing=f["kind"]=="WriteThrough" && at.strip_suffix("[0]").is_some_and(|bb|
        r["witness"]==format!("Edge({at}, {bb}[1])"));
    if base["local"].as_u64()?!=subject["id"]["local"].as_u64()? ||
        !subject["id"]["projection"].as_array()?.starts_with(base["projection"].as_array()?) ||
        (!outgoing && r["witness"]!=format!("Point(At({at}))")) || !edge["store"].as_str()?.ends_with("[0]") ||
        edge["drop"].as_str()?==edge["store"].as_str()? {
        return None
    }
    let earlier=edge["earlier"].as_array()?;
    let mut rank=1;
    for q in &lines[..i] {
        if q["body"]!=r["body"] || q["overwrite"]["base"]!=*base {continue}
        let prev=&q["overwrite"];
        if q["fact"]["kind"]=="Drop" {
            if prev["drop"]==edge["drop"] && prev["store"]!=edge["store"] {return None}
        } else if destroy && prev["store"]==edge["store"] {
            return None
        } else if !r["reassignment"].is_null() && !q["reassignment"].is_null() {
            if !earlier.contains(&prev["store"]) {return None}
            rank+=1;
        }
    }
    if !r["reassignment"].is_null() {
        let lead=if destroy{"Before the "}else{"After the "};
        if r["reassignment"]!=rank || subject["id"]!=*base ||
            !r["label"].as_str()?.starts_with(lead) ||
            !r["explain"].as_str()?.starts_with(r["label"].as_str()?) ||
            !r["brief"].as_str()?.starts_with(r["label"].as_str()?) {return None}
        if destroy && !lines[i+1..].iter().any(|q|q["body"]==r["body"] &&
            q["overwrite"]==*edge && q["reassignment"]==rank && q["fact"]["dest"]["id"]==*base &&
            q["refill"].is_null()) {return None}
    }
    if !r["refill"].is_null() && (r["refill"][0]!=edge["drop"] ||
        r["refill"][1]!=edge["store"] || r["refill"][2]!=*base) {return None}
    Some(())
}

// Check complete sentences a second time, from their serialized
// certificates. An action or end on its own is never a valid phrase.
// Comparing the mark and a printed method name cannot disambiguate
// repeated calls. Require the precise loan, directed edge and cue.
// On a combined hover the call can consume a value before the
// environment is destroyed. An empty environment on return requires
// the separately witnessed move of this very field in this invocation.
fn capture_transfer(r: &Value, all: &[Value]) -> Option<()> {
    let field = &r["capture"]["source"];
    let f = &r["fact"];
    let route = r["route"].as_array()?;
    if let Some(read) = r["capture_moved"].as_str() {
        let [end] = route.as_slice() else { return None };
        let [moved] = f["moves"].as_array()?.as_slice() else { return None };
        let [slot] = field["id"]["projection"].as_array()?.as_slice() else { return None };
        if f["kind"] != "CheckedUse" || !f["cleanup"].is_null() || !f["blocks"].as_array()?.is_empty()
            || f["place"]["id"]["local"] != 1 || !f["place"]["id"]["projection"].as_array()?.is_empty()
            || field["id"]["local"] != 1 || slot["field"] != 0 || r["capture"]["field"] != 0
            || field["name"] != f["place"]["name"] || r["delivery"] != *end || end == read
            || r["witness"] != format!("Point(At({}))", end.as_str()?)
            || moved.as_str()?.split_once(' ')?.0 != read
        { return None }
        let mut peers = all.iter().filter(|q| q["fact"]["kind"] == "Move"
            && q["fact"]["source"] == *field && q["witness"] == format!("Point(At({read}))")
            && ["body", "capture", "panel"].iter().all(|&k| q[k] == r[k]));
        let peer = peers.next()?;
        return (peers.next().is_none() && peer["route"].as_array()?.first()? == read).then_some(())
    }
    let [read, end] = route.as_slice() else { return None };
    let dest = &f["to"]["Call"];
    (read != end && end == &dest["at"] && r["delivery"] == *end
        && r["witness"] == format!("Point(At({}))", read.as_str()?) && f["operand"] == 0
        && f["source"] == *field && field["id"]["local"] == 1 && dest["argument"].as_u64()? > 0
        && !dest["callee"].as_str()?.is_empty() && dest["for_loop"] == false
        && (dest["explicit_drop"] == false || dest["explicit_drop"] == true && dest["callee"] == "drop"
            && dest["argument"] == 1)).then_some(())
}

// Paired words refer to a whole final mark. Require every participant
// from the approved record sequence, in its final order and style.
fn drop_word(r: &Value, sentence_start: bool) -> &'static str {
    match r["drop_handle"].as_str() {
        Some("Rc") => "Rc",
        Some("Arc") => "Arc",
        Some("Weak") => "Weak",
        _ if sentence_start => "Resource",
        _ => "resource",
    }
}

fn scope_group(lines: &[&Value]) -> Option<()> {
    let first = lines.first()?;
    let place = &first["fact"]["place"];
    if !place["id"]["projection"].as_array()?.is_empty()
        || !lines.iter().all(|r| {
            r["role"] == "dot"
                && r["fact"]["place"] == *place
                && r["body"] == first["body"]
                && r["node"] == first["node"]
                && r["label"].is_null()
                && r["capture"].is_null()
                && r["scope_anchor"].is_null()
        })
    {
        return None;
    }
    let full = |q: &Value| q["arm"].is_null() && q["cue"].is_null();
    let field = |v: &Value, i: u64| {
        v["id"]["local"] == place["id"]["local"]
            && v["id"]["projection"]
                .as_array()
                .is_some_and(|a| a.len() == 1 && a[0]["field"] == i)
    };
    let empty = |f: &Value| {
        f["kind"] == "NoPayload"
            && f["subject"] == place["id"]
            && f["checked"] == true
            && f["boxed"] == false
            && f["variant"].is_null()
    };
    match lines {
        &[a] if full(a) => {
            let f = &a["fact"];
            let w = &a["phrase"]["Scope"];
            if matches!(w["Handle"].as_str(), Some("Rc" | "Arc" | "Weak")) {
                return (a["drop_handle"] == w["Handle"]
                    && f["kind"] == "Drop"
                    && f["decision"] == "Direct"
                    && f["temporary"] == false
                    && f["flag"] == false
                    && f["scope_resource"] == true
                    && a["scope_end"].is_string())
                .then_some(());
            }
            if w["Sibling"].is_object() {
                let s = &w["Sibling"];
                return (empty(f)
                    && f["known"].is_null()
                    && (0..2).any(|i| field(&s["moved"], i) && field(&s["sibling"], 1 - i))
                    && s["destination"]["id"]["projection"].as_array()?.is_empty())
                .then_some(());
            }
            let receiver = &w["Receiver"]["field"];
            (f["kind"] == "FieldsMoved"
                && field(receiver, 0)
                && f["paths"].as_array()?.len() == 1
                && f["paths"][0] == receiver["id"])
                .then_some(())
        }
        &[a, b] if full(a) && full(b) => {
            let (x, y) = (&a["fact"], &b["fact"]);
            let (l, r) = (&a["phrase"]["Scope"], &b["phrase"]["Scope"]);
            if l == "End" && r == "Remaining" {
                return (x["kind"] == "StorageEnd"
                    && x["initialized"] == true
                    && x["parameter"] != true
                    && y["kind"] == "Drop"
                    && y["decision"] == "Partial"
                    && y["parts"]["moved"] == true
                    && y["parts"]["skipped"]["id"] != y["parts"]["retained"]["id"]
                    && a["witness"] == format!("Point(At({}))", b["scope_end"].as_str()?))
                .then_some(());
            }
            let (lead, tail) = (&l["First"], &r["Last"]);
            (x["kind"] == "PartTaken"
                && y["kind"] == "FieldsMoved"
                && x["part"] == lead["part"]
                && field(&lead["part"], 0)
                && field(&tail["part"], 1)
                && lead["destination"]["id"] != tail["destination"]["id"]
                && y["paths"].as_array()?.len() == 2
                && y["paths"][0] == lead["part"]["id"]
                && y["paths"][1] == tail["part"]["id"]
                && a["witness"] != b["witness"])
                .then_some(())
        }
        &[end, a, b] if full(end) => {
            let (x, y) = (&a["fact"], &b["fact"]);
            let (some, none) = (&a["cue"]["Enum"], &b["cue"]["Enum"]);
            let (h, yes) = a["arm"].as_str()?.split_once(" -> ")?;
            let (k, no) = b["arm"].as_str()?.split_once(" -> ")?;
            let exits = b["early_exits"].as_array()?;
            (end["phrase"].is_null()
                && end["fact"]["kind"] == "StorageEnd"
                && end["fact"]["parameter"] == true
                && h == k
                && yes != no
                && some["def"] == none["def"]
                && some["source"] == place["id"]
                && none["source"] == place["id"]
                && some["choice"]["Variant"] == "Some"
                && none["choice"]["Variant"] == "None"
                && empty(x)
                && empty(y)
                && x["known"].is_null()
                && y["known"] == "None"
                && a["witness"] != b["witness"]
                && a["moved_string"] == true
                && b["moved_string"] == false
                && a["phrase"]["Scope"]["Present"]["binding"]["id"]["local"].is_u64()
                && exits.len() == 1
                && exits[0][1] == false
                && exits[0][0] == b["phrase"]["Scope"]["Absent"]["line"])
                .then_some(())
        }
        _ => None,
    }
}

// One invocation can place related sentences on five different
// pointer targets. Preserve the original combination of facts,
// in particular the Copy, the earlier drop and the result edge.
fn invocation_receipts(r: &Value, info: &Value, all: &[Value]) -> Option<()> {
    let written = info["written"].as_str()?;
    let line = info["line"].as_u64()?;
    let call = info["call"].as_str()?;
    let copy = info["copy"].as_str()?;
    let write = info["write"].as_str()?;
    let failure = info["failure"].as_str()?;
    let same_body = |p: &Value| p["body"] == r["body"] && p["panel"] == r["panel"];
    let labels = all
        .iter()
        .filter(|p| same_body(p) && &p["phrase"]["InInvocation"] == info)
        .collect::<Vec<_>>();
    if labels.len() != 4
        || !r["label"].is_null()
        || r["fact"]["kind"] != "Drop"
        || ![copy, call, write, failure]
            .iter()
            .all(|s| s.starts_with("bb"))
        || copy == call
        || call == write
    {
        return None;
    }
    let find = |kind: &str| labels.iter().copied().find(|p| p["fact"]["kind"] == kind);
    let d = find("Drop")?;
    let result = find("Result")?;
    let empty = find("NoPayload")?;
    let receipt = find("Handoff")?;
    let subject = r["fact"]["place"]["name"].as_str()?;
    let normal =
        format!("When {written} finishes without returning early, {subject} goes out of scope");
    let exit = format!("When {written} returns early, ");
    let prior = format!("When {written} returns early on L{line}, ");
    let step = &d["fact"];
    let arms = d["cue"]["All"].as_array()?;
    let [matched, residual] = arms.as_slice() else {
        return None;
    };
    let point = |at: &str| format!("Point(At({at}))");
    if r["explain"] != normal
        || r["brief"] != normal
        || step["place"] != r["fact"]["place"]
        || d["witness"] != point(failure)
        || step["flag"] != false
        || step["temporary"] != false
        || step["decision"] != "Direct"
        || step["scope_resource"] != true
        || !step["leg"].is_null()
        || write != format!("bb{}[{}]", step["exit"][0], step["exit"][1])
        || d["early_exits"].as_array()?.len() != 1
        || d["early_exits"][0][1] != true
        || d["early_exits"][0][2] != write
        || d["early_exits"][0][0] != line
        || line == 0
        || matched[2]["Enum"]["choice"]["Variant"] != "Some"
        || residual[2]["Enum"]["choice"] != "Residual"
        || d["arm"] != format!("{} -> {}", residual[0].as_str()?, residual[1].as_str()?)
        || [empty, result]
            .iter()
            .any(|q| q["arm"] != d["arm"] || q["cue"] != d["cue"])
        || ![d, result].iter().all(|q| q["label"] == exit)
        || empty["label"] != prior
    {
        return None;
    }
    let e = &empty["fact"];
    let owner = e["place"]["name"].as_str()?;
    if e["subject"]!=matched[2]["Enum"]["source"] || e["subject"]!=e["place"]["id"]
        || !e["subject"]["projection"].as_array()?.is_empty() || e["checked"]!=true
        || e["boxed"]!=false || !e["known"].is_null() || !e["variant"].is_null()
        || empty["moved_string"]!=true || e["moves"].as_array()?.is_empty()
        || empty["early_exits"]!=d["early_exits"] || result["fact"]["dest"]["id"]["local"]!=0
        || !result["witness"].as_str()?.starts_with(&format!("Edge({write}, "))
        || result["fact"]["via"]!="Whole"
        || empty["explain"]!=format!("{prior}any String in {owner} was moved out. There's nothing left in {owner} to drop.")
        || empty["brief"]!=format!("{prior}{owner} has no String left to drop.") {
        return None;
    }
    let del = &receipt["fact"]["delivery"];
    let source = &del["origin"]["Binding"]["place"];
    let b = source["name"].as_str()?;
    let (mac, operand) = written.split_once("!(")?;
    if mac.is_empty()
        || !mac.chars().all(|c| c.is_alphanumeric() || c == '_')
        || operand != format!("{b})")
        || receipt["witness"] != point(call)
        || del["read"] != call
        || del["definitions"].as_array()?.len() != 1
        || del["definitions"][0] != copy
        || del["origin"]["Binding"]["mode"] != "Copy"
        || del["mode"] != "ByValue"
        || del["destination"]["Argument"]["callee"] != "the ? operator"
        || del["destination"]["Argument"]["slot"] != 0
        || receipt["cue"] != matched[2]
        || receipt["arm"] != format!("{} -> {}", matched[0].as_str()?, matched[1].as_str()?)
        || receipt["explain"] != format!("The ? operator inside {written} receives a copy of {b}.")
        || receipt["brief"] != format!("Pass a copy of {b} to ? inside {written}.")
        || !all.iter().any(|p| {
            same_body(p)
                && p["fact"]["kind"] == "Copy"
                && &p["fact"]["source"] == source
                && p["witness"] == point(copy)
                && p["node"] == receipt["node"]
                && p["id"] == receipt["scope_anchor"]
                && p["cue"] == receipt["cue"]
                && p["arm"] == receipt["arm"]
        })
    {
        return None;
    }
    Some(())
}

// Both loans must refer to different parts of the displayed owner.
// Unlike an or-pattern, the intervals overlap. Check the exact MIR
// loans wherever their formation was also displayed on another mark.
fn simultaneous_loan(r: &Value, all: &[Value]) -> Option<()> {
    let [shared, exclusive] = r["simultaneous_loan"].as_array()?.as_slice() else {return None};
    let f = &r["fact"];
    let root = &f["place"];
    let owner = root["id"]["local"].as_u64()?;
    let path = root["id"]["projection"].as_array()?;
    let chosen = &f["access"]["Constraint"];
    if f["kind"] != "Access" || root["ty"] != "Value" || chosen["mutable"] != false
        || chosen["specific"] != true || chosen["guarded"] != false
        || chosen["through"] != false || chosen["entire"] != true
        || shared["kind"] != "Shared" || exclusive["kind"] != "Mutable"
        || shared["source"] != chosen["target"] || shared["index"] != chosen["loan"]
        || shared["index"].as_u64()? == exclusive["index"].as_u64()?
        || shared["issue"].as_str()? == exclusive["issue"].as_str()?
    { return None }
    for loan in [shared, exclusive] {
        let id = &loan["source"]["id"];
        let parts = id["projection"].as_array()?;
        if id["local"].as_u64()? != owner || !parts.starts_with(path) || parts.len() == path.len()
            || !loan["region"].is_number() || all.iter().any(|q| {
                let b = &q["fact"]["loan"];
                q["body"] == r["body"] && q["fact"]["kind"] == "Borrow" && b["index"] == loan["index"]
                    && ["source", "region", "issue", "kind"].iter().any(|&t| b[t] != loan[t])
            })
        { return None }
    }
    let p = root["name"].as_str()?;
    let a = shared["source"]["name"].as_str()?;
    let b = exclusive["source"]["name"].as_str()?;
    let x = shared["source"]["id"]["projection"].as_array()?;
    let y = exclusive["source"]["id"]["projection"].as_array()?;
    (a != b && !x.starts_with(y) && !y.starts_with(x)
        && r["explain"].as_str()?.contains(&format!("{a} is borrowed immutably and {b} mutably. While both borrows last, you can’t use {p} as a whole."))
        && r["brief"].as_str()?.contains(&format!("{a} borrowed immutably, {b} mutably. {p} can’t be used as a whole."))).then_some(())
}

// The compiler checked both NLL regions. Recheck the participants of
// the displayed disjunction against the exact selected restriction.
fn pattern_loan(r: &Value, all: &[Value]) -> Option<()> {
    let pair = &r["pattern_loan"];
    let f = &r["fact"];
    let owner = &f["place"]["id"];
    let restriction = &f["access"]["Constraint"];
    let [left,right] = pair["alternatives"].as_array()?.as_slice() else {return None};
    let holder = &left["receiver"];
    if f["kind"] != "Access" || restriction["mutable"] != true
        || restriction["through"] != false || restriction["entire"] != true
        || restriction["guarded"] != false || restriction["specific"] != false
        || !owner["projection"].as_array()?.is_empty()
        || holder["ty"] != "MutRef" || holder != &right["receiver"]
        || !holder["id"]["projection"].as_array()?.is_empty()
        || holder["id"]["local"].as_u64()? == owner["local"].as_u64()?
        || left["index"].as_u64()? == right["index"].as_u64()?
        || left["issue"].as_str()? == right["issue"].as_str()?
        || ![left,right].iter().any(|loan| loan["index"] == restriction["loan"]
            && loan["source"] == restriction["target"])
    { return None }
    let receiver = holder["name"].as_str()?;
    let base = f["place"]["name"].as_str()?;
    if left["source"]["id"]["projection"][1] != right["source"]["id"]["projection"][1]
        || !r["explain"].as_str()?.contains(&format!(
            "{receiver} mutably borrows the String in {base}.0 or {base}.1."))
        || !r["brief"].as_str()?.contains(&format!(
            "{receiver} borrows from {base}.0 or {base}.1 mutably."))
    { return None }
    for (field, loan) in [left,right].into_iter().enumerate() {
        // The audit can also see separate loan receipts in this body.
        // Any with this index must agree, including the incoming edge
        // not named by the single underlying restriction.
        if all.iter().any(|q| q["body"] == r["body"] && q["fact"]["kind"] == "Borrow"
            && q["fact"]["loan"]["index"] == loan["index"] && &q["fact"]["loan"] != loan)
        { return None }
        let source = &loan["source"]["id"];
        let [part,variant,item] = source["projection"].as_array()?.as_slice() else {return None};
        if loan["kind"] != "Mutable" || source["local"] != owner["local"]
            || part["field"] != field || !variant["downcast"].is_number() || item["field"] != 0
        { return None }
    }
    Some(())
}

// Bind the two visible subjects to different locals on this very
// conjunction. The compiler rechecks the receiver and enum input.
fn match_subject(r: &Value) -> Option<()> {
    let Some(terms) = r["cue"]["All"].as_array() else { return Some(()) };
    let Some(index) = terms.iter().position(|t| !t[2]["Enum"]["subjects"].is_null()) else {
        return Some(());
    };
    let [one, two] = terms.as_slice() else { return None };
    let prior = &one[2]["CallTest"];
    let test = &two[2]["Enum"];
    let [receiver, target] = test["subjects"].as_array()?.as_slice() else { return None };
    let before = receiver["name"].as_str()?;
    let name = target["name"].as_str()?;
    let variant = test["choice"]["Variant"].as_str()?;
    let written = prior["written"].as_str()?;
    let value = prior["value"].as_bool()?;
    if index != 1 || before == name || name.is_empty()
        || !written.strip_prefix(before)?.starts_with('.')
        || receiver["id"]["local"].as_u64()? == target["id"]["local"].as_u64()?
        || !receiver["id"]["projection"].as_array()?.is_empty()
        || !target["id"]["projection"].as_array()?.is_empty()
    {
        return None;
    }
    let label = r["label"].as_str()?;
    let full = format!("When {written} is {value} and {name} matches {variant}, ");
    let compact = format!("When {written} and {name} matches {variant}, ");
    ((label == full || value && label == compact)
        && r["explain"].as_str()?.starts_with(label)
        && r["brief"].as_str()?.starts_with(label)).then_some(())
}

// A mixed state on entry is different from a definite move by a
// particular cut. Bind the student wording to the displayed interval,
// its original place and the equal endpoints of the checked paths.
fn outgoing_state(r: &Value) -> Option<()> {
    let text = r["explain"].as_str()?;
    let brief = r["brief"].as_str()?;
    let place = &r["fact"]["place"];
    let end = &r["closing_move"];
    let join = &r["block_join"];
    let outgoing = &r["loop_join"];
    let bypass = &r["bypass_assignment"];
    if !bypass.is_null() || text.contains("At the join, Rust treats ")
        || brief.contains(" on this path. At the join, no read of ")
    {
        let [test, other, store, exit, tail, entry] = bypass.as_array()?.as_slice() else { return None };
        let points = [test, other, store, exit, tail, entry].map(Value::as_str);
        let [Some(test), Some(other), Some(store), Some(exit), Some(tail), Some(entry)] = points else {return None};
        let var = place["name"].as_str()?;
        if !end.is_null() || !join.is_null() || !outgoing.is_null()
            || r["fact"]["kind"] != "Access" || r["fact"]["access"] != "Unavailable"
            || r["fact"]["copy"] != false || !place["id"]["projection"].as_array()?.is_empty()
            || points.iter().enumerate().any(|(i,value)|points[..i].contains(value))
            || r["witness"] != format!("Span {{ from: [OnEdge({exit}, {entry})], to: [Before({entry})] }}")
            || !r["evidence"].as_str()?.contains(&format!("; if let at {test}, String assigned at {store} before {exit}, unassigned from {other} through {tail}, mixed at {entry}"))
            || text != format!("On this path, {var} holds a String. At the join, Rust treats {var} as possibly unassigned. You can’t read it then.")
            || brief != format!("{var} holds a String on this path. At the join, no read of {var}.")
        {
            return None;
        }
    }
    let notice = "After the loop, Rust treats ";
    if !outgoing.is_null() || text.starts_with(notice) || brief.starts_with(notice) {
        let [lo, hi] = outgoing["rows"].as_array()?.as_slice() else { return None };
        let (lo, hi) = (lo.as_u64()?, hi.as_u64()?);
        let points = outgoing["points"].as_array()?;
        let [a, b, z, q] = points.as_slice() else { return None };
        let (a, b, z, q) = (a.as_str()?, b.as_str()?, z.as_str()?, q.as_str()?);
        let var = place["name"].as_str()?;
        let witness = r["witness"].as_str()?;
        let access = &r["fact"]["access"];
        if !end.is_null() || !join.is_null() || lo >= hi || r["fact"]["copy"] != false
            || !place["id"]["projection"].as_array()?.is_empty()
            || !r["mark"].as_str()?.contains(&format!("@L{lo}-{hi}:line:"))
            || points.iter().enumerate().any(|(i,v)| points[..i].contains(v))
            || text != format!("{notice}{var} as possibly moved. You can’t read it then.")
            || brief != format!("{notice}{var} as possibly moved. No read then.")
        {
            return None;
        }
        if access["Moved"]["possible"] == true {
            if !witness.starts_with(&format!("Union([DrawnSpan {{ from: OnEdge({a}, {z}), "))
                || !witness.contains(&format!("}}, DrawnSpan {{ from: OnEdge({b}, {z}), "))
                || witness.matches("DrawnSpan").count() != 2
                || !matches!((witness.matches(&format!("Before({q})")).count(),
                               witness.matches(&format!("AfterNormal({q})")).count()),
                             (2, 0) | (0, 2))
            {
                return None;
            }
        } else if access["Refilled"]["partial"] != false || !access["Refilled"]["part"].is_null()
            || !witness.starts_with(&format!("DrawnSpan {{ from: Before({q}), "))
            || !witness.contains(&format!("OnEdge({q}, {a})"))
            || !witness.contains(&format!("OnEdge({b}, {z})"))
        {
            return None;
        }
    }
    if !end.is_null() || text.starts_with("By the end of L") || brief.starts_with("By the end of L") {
        let [line, moved, stop] = end.as_array()?.as_slice() else { return None };
        let row = line.as_u64()?;
        let var = place["name"].as_str()?;
        let first = &r["real_partial"];
        let other = &r["conditional_field"];
        let x = first["name"].as_str()?;
        let y = other["name"].as_str()?;
        let landed = format!("to: [Before({})]", stop.as_str()?);
        let witness = r["witness"].as_str()?;
        if !join.is_null() || !r["fact"]["access"]["PartMoved"].is_object()
            || moved.as_str()? == stop.as_str()? || !witness.starts_with("Union(")
            || !witness.contains(&landed) || witness.matches(&landed).count() != witness.matches("DrawnSpan").count()
            || !r["mark"].as_str()?.contains(&format!("@L{row}-{}:line:", row + 1))
            || first["id"]["local"] != place["id"]["local"] || other["id"]["local"] != place["id"]["local"]
            || first["id"] == other["id"] || x == y
            || text != format!("By the end of L{row}, {x} was moved out. {y} may have been moved out. You can’t use {var} as a whole.")
            || brief != format!("By the end of L{row}, {x} moved out. Possible move of {y}. No whole use of {var}.")
        {
            return None;
        }
    }
    if !join.is_null() || text.starts_with("At the block’s exit, ") || brief.starts_with("At the block’s exit, ") {
        let [issue, exit, tail, merge] = join.as_array()?.as_slice() else { return None };
        let (a, b, z) = (exit.as_str()?, tail.as_str()?, merge.as_str()?);
        let var = place["name"].as_str()?;
        let witness = r["witness"].as_str()?;
        if r["fact"]["access"]["Moved"]["possible"] != true || a == b || issue.as_str()? == z
            || !witness.starts_with(&format!("DrawnSpan {{ from: OnEdge({a}, {z}), to: [Before({z})], avoid: ["))
            || !witness.contains(&format!("OnEdge({b}, {z})"))
            || text != format!("At the block’s exit, {var} may have been moved out, so you can’t read it.")
            || brief != format!("At the block’s exit, {var} may have moved. No read there.")
        {
            return None;
        }
    }
    Some(())
}

// Each label on a brace has to agree with the original MIR endpoints,
// every recorded residual of this binding, and the effects on the other
// paths. In particular an unrelated return in the body cannot be reused.
// No user-visible transfer may disappear with the hidden copies. The
// retained reads, handoffs and both returns still have disjoint ranges.
fn body_name(row: &Value) -> &'static str {
    if row["closure_body"] == true { "closure" } else { "function" }
}

fn repeated_input(lines: &[&Value], all: &[Value]) -> Option<usize> {
    let first = *lines.first()?;
    let proof = &first["phrase"]["RepeatedInput"];
    let together = proof["together"].as_bool()?;
    let terms = proof["steps"].as_array()?;
    let n = terms.len();
    let size = if together { 2 } else { 1 };
    if !(2..=3).contains(&n) || lines.len() != n * (size + 1) {
        return None;
    }
    let word = terms[0]["operation"]["written"].as_str()?;
    let name = word.strip_suffix('?')?;
    let point = |s: &Value| format!("Point(At({}))", s.as_str().unwrap_or(""));
    let cue = &first["cue"]["Enum"];
    if cue["choice"]["Variant"] != "Some" || !first["arm"].is_string() {
        return None;
    }
    for (i, line) in lines.iter().enumerate() {
        let p = &line["phrase"]["RepeatedInput"];
        if p["index"].as_u64()? != i as u64
            || &p["steps"] != &proof["steps"]
            || p["together"] != together
            || ["body", "mark", "node", "panel"]
                .iter()
                .any(|k| line[*k] != first[*k])
            || [
                "label",
                "scope_anchor",
                "capture",
                "both",
                "contrast",
                "expansion",
            ]
            .iter()
            .any(|k| !line[*k].is_null())
        {
            return None;
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut expected = (String::new(), String::new());
    for (i, t) in terms.iter().enumerate() {
        let op = &t["operation"];
        let call = op["call"].as_str()?;
        let arg = op["operand"].as_u64()?;
        let read = op["copy"].as_str()?;
        let source = |p: &Value| {
            p["body"] == first["body"]
                && p["panel"] == first["panel"]
                && p["fact"]["kind"] == "Copy"
                && p["witness"] == point(&op["copy"])
                && p["fact"]["source"]["name"] == name
                && p["fact"]["source"]["id"]["local"] == arg
                && p["fact"]["source"]["id"]["projection"]
                    .as_array()
                    .is_some_and(Vec::is_empty)
        };
        let mut copies = all.iter().filter(|p| source(p));
        let copy = copies.next()?;
        let hand = &lines[(i + 1) * size - 1];
        let delivery = &hand["fact"]["delivery"];
        let result = lines[size * n + i];
        let via = &result["fact"]["via"]["EarlyReturn"];
        let back = result["witness"].as_str()?;
        if op["written"] != word
            || op["operand"] != terms[0]["operation"]["operand"]
            || !seen.insert(call)
            || !seen.insert(read)
            || !seen.insert(op["result"].as_str()?)
            || !seen.insert(op["read"].as_str()?)
            || !op["payload"].is_number()
            || !op["flow"].is_number()
            || !op["input"].is_number()
            || !op["success"].is_string()
            || !t["exit"].is_string()
            || op["success"] == t["exit"]
            || !t["yes"].is_string()
            || !t["no"].is_string()
            || t["yes"] == t["no"]
            || copies.next().is_some()
            || (together && lines[i * size] != copy)
            || (copy["node"] == hand["node"]) != together
            || copy["cue"] != hand["cue"]
            || copy["arm"] != hand["arm"]
            || hand["fact"]["kind"] != "Handoff"
            || hand["witness"] != point(&op["call"])
            || delivery["definitions"] != serde_json::json!([read])
            || delivery["read"] != call
            || delivery["origin"]["Binding"]["place"] != copy["fact"]["source"]
            || delivery["origin"]["Binding"]["mode"] != "Copy"
            || delivery["input"]["local"] != op["input"]
            || delivery["mode"] != "ByValue"
            || delivery["destination"]["Argument"]["callee"] != "the ? operator"
            || (i > 0
                && hand["arm"]
                    != format!(
                        "{} -> {}",
                        terms[i - 1]["split"].as_str()?,
                        terms[i - 1]["yes"].as_str()?
                    ))
            || result["fact"]["kind"] != "Result"
            || result["fact"]["dest"]["id"]["local"] != 0
            || via["family"] != "Option"
            || via["moves_parse_error"] != false
            || via["branch"] != call
            || via["input"] != delivery["input"]
            || via["residual"]["local"] != op["flow"]
            || result["arm"] != format!("{} -> {}", op["test"].as_str()?, t["exit"].as_str()?)
            || !back.starts_with(&format!("Edge({}, ", t["write"].as_str()?))
            || all.iter().any(|e| {
                e["body"] == first["body"]
                    && e["fact"]["kind"] == "Copy"
                    && e["witness"] == point(&op["read"])
            })
        {
            return None;
        }
        if i == 0 {
            expected = (
                format!("When Rust matches Some, the first {word} receives a copy of {name}."),
                format!("On Some, pass a copy of {name} to the first {word}."),
            );
        } else if i == 1 {
            expected.0 +=
                &format!(" If it succeeds with true, the second {word} receives a copy of {name}.");
            expected.1 +=
                &format!(" If it gives true, pass a copy of {name} to the second {word}.");
        } else {
            expected.0+=&format!(" If the second {word} succeeds with true, the third {word} receives a copy of {name}.");
            expected.1 += &format!(
                " If the second {word} gives true, pass a copy of {name} to the third {word}."
            );
        }
    }
    let any = if n == 2 { "either" } else { "any" };
    expected.0 += &format!(" If {any} {word} fails, the {} returns None.",body_name(first));
    expected.1 += &format!(" If {any} fails, return None.");
    for (key, required) in [("explain", expected.0), ("brief", expected.1)] {
        let actual = lines
            .iter()
            .map(|r| r[key].as_str())
            .collect::<Option<Vec<_>>>()?
            .join(" ");
        if required != actual {
            return None;
        }
    }
    Some(lines.len())
}

// Check the entire chain, including a prior operation on the same
// input that might return before this particular local is bound.
fn checked_occurrences(r: &Value, all: &[Value]) -> Option<()> {
    let proof = &r["phrase"]["Condition"]["condition"];
    let list = proof["occurrences"].as_array()?;
    let tests = proof["tests"].as_array()?;
    let prior = tests.len() == 1;
    if !(2..=3).contains(&list.len()) || tests.len() + usize::from(prior) != list.len() {
        return None;
    }
    let shadow = prior && proof["qualified_line"].is_number();
    if shadow && list[0]["operand"] == list[1]["operand"] {
        return None;
    }
    let mut calls = std::collections::BTreeSet::new();
    let mut copies = std::collections::BTreeSet::new();
    let mut results = std::collections::BTreeSet::new();
    let point = |t: &Value| format!("Point(At({}))", t.as_str().unwrap_or(""));
    let same = |q: &Value| q["body"] == r["body"] && q["panel"] == r["panel"];
    let first = &list[0];
    let word = first["written"].as_str()?;
    let name = word.strip_suffix('?')?;
    for (i, op) in list.iter().enumerate() {
        let from = op["copy"].as_str()?;
        let call = op["call"].as_str()?;
        if op["written"] != word
            || !shadow && op["operand"] != first["operand"]
            || !op["operand"].is_number()
            || !op["flow"].is_number()
            || !op["input"].is_number()
            || !op["payload"].is_number()
            || !op["result"].is_string()
            || !op["read"].is_string()
            || !calls.insert(call)
            || !copies.insert(from)
            || !results.insert(op["flow"].as_u64()?)
        {
            return None;
        }
        let input = all
            .iter()
            .filter(|q| {
                same(q)
                    && q["fact"]["kind"] == "Copy"
                    && q["witness"] == point(&op["copy"])
                    && q["fact"]["source"]["name"].as_str().is_some_and(|n| {
                        n == name
                            || shadow
                                && n.strip_prefix(name).is_some_and(|v| {
                                    !v.is_empty() && v.chars().all(|c| ('₀'..='₉').contains(&c))
                                })
                    })
                    && q["fact"]["source"]["id"]["local"] == op["operand"]
                    && q["fact"]["source"]["id"]["projection"]
                        .as_array()
                        .is_some_and(Vec::is_empty)
            })
            .count();
        let takes = all
            .iter()
            .filter(|q| {
                let d = &q["fact"]["delivery"];
                same(q)
                    && q["fact"]["kind"] == "Handoff"
                    && q["witness"] == point(&op["call"])
                    && d["read"] == call
                    && d["input"]["local"] == op["input"]
                    && d["definitions"] == serde_json::json!([from])
                    && d["origin"]["Binding"]["place"]["id"]["local"] == op["operand"]
                    && all.iter().any(|x| {
                        same(x)
                            && x["witness"] == point(&op["copy"])
                            && x["fact"]["source"] == d["origin"]["Binding"]["place"]
                    })
                    && d["origin"]["Binding"]["mode"] == "Copy"
                    && d["destination"]["Argument"]["callee"] == "the ? operator"
            })
            .count();
        if input != 1 || takes != 1 {
            return None;
        }
        let exit = all
            .iter()
            .filter(|q| {
                same(q)
                    && q["fact"]["kind"] == "Result"
                    && q["fact"]["via"]["EarlyReturn"]["branch"] == call
                    && q["fact"]["via"]["EarlyReturn"]["input"]["local"] == op["input"]
                    && q["fact"]["via"]["EarlyReturn"]["residual"]["local"] == op["flow"]
                    && q["fact"]["via"]["EarlyReturn"]["family"] == "Option"
            })
            .count();
        if exit != 1 {
            return None;
        }
        if prior && i == 0 {
            let mut success = all.iter().filter(|q| {
                same(q)
                    && q["fact"]["kind"] == "Copy"
                    && q["witness"] == point(&op["read"])
                    && q["fact"]["source"]["id"]["local"] == op["payload"]
            });
            let item = success.next()?;
            if success.next().is_some()
                || item["arm"] != format!("{} -> {}", op["test"].as_str()?, op["success"].as_str()?)
            {
                return None;
            }
            continue;
        }
        let q = &tests[i - usize::from(prior)]["question"];
        if ["written", "call", "test", "success"]
            .iter()
            .any(|k| q[*k] != op[*k])
        {
            return None;
        }
    }
    Some(())
}

// The rejected end and the accepted one can be two dots. Check them
// together from either dot, and count only the lines on this one.
fn condition_ends(lines: &[&Value], all: &[Value]) -> Option<usize> {
    let r = *lines.first()?;
    let proof = |p: &Value| p["phrase"]["Condition"]["condition"].clone();
    let elsewhere = |outcomes: &[&str]| {
        all.iter()
            .filter(|p| {
                p["node"] != r["node"]
                    && p["body"] == r["body"]
                    && p["panel"] == r["panel"]
                    && p["phrase"]["Condition"]["outcome"].as_str().is_some_and(|o| outcomes.contains(&o))
                    && proof(p) == proof(r)
            })
            .collect::<Vec<_>>()
    };
    match r["phrase"]["Condition"]["outcome"].as_str()? {
        "Negative" | "Rejected" if lines.get(1).is_none_or(|q| proof(q) != proof(r)) => {
            let whole = [vec![r], elsewhere(&["Positive", "Spent", "End"])].concat();
            (condition_receipts(&whole, all)? == whole.len()).then_some(1)
        }
        "Positive" | "Spent" => {
            let [head] = elsewhere(&["Negative", "Rejected"])[..] else {
                return None;
            };
            condition_receipts(&[&[head], lines].concat(), all)?.checked_sub(1)
        }
        _ => condition_receipts(lines, all),
    }
}

fn condition_receipts(lines: &[&Value], all: &[Value]) -> Option<usize> {
    let r = *lines.first()?;
    let word = &r["phrase"]["Condition"];
    let proof = &word["condition"];
    let tests = proof["tests"].as_array()?;
    let outcome = word["outcome"].as_str()?;
    let place = &r["fact"]["place"];
    let name = place["name"].as_str()?;
    let same = |x: &Value| {
        x["body"] == r["body"] && x["panel"] == r["panel"] && &x["fact"]["place"] == place
    };
    let point = |s: &str| format!("Point(At({s}))");
    let role = |record: &Value, kind: &str| {
        same(record)
            && record["phrase"]["Condition"]["outcome"] == kind
            && &record["phrase"]["Condition"]["condition"] == proof
    };
    let copy = outcome == "CopyCondition";
    let repeated = proof["occurrences"].is_array();
    let scope = |p: &Value| {
        p["fact"]["kind"] == "StorageEnd"
            && p["fact"]["initialized"] == true
            && p["fact"].get("parameter").is_none()
    };
    let body = &proof["interior"];
    let after = body["Question"].is_object();
    let spent = body["Moved"].is_object();
    let fields=body["Fields"].is_object();
    if fields {
        if after || spent || tests.len()!=1 || outcome!="Negative" || repeated {return None}
    } else if !body.is_null() && (after == spent || tests.len()!=2) {return None}
    let main = |p: &Value| {
        if after {
            role(p, "AfterBody")
        } else {
            role(p, "Rejected") || !spent && role(p, "Finished")
        }
    };
    if matches!(outcome, "FirstFailure" | "SecondFailure" | "ThirdFailure") {
        return (repeated && (2..=3).contains(&tests.len())
            && proof["qualified_line"].is_null()
            && all.iter().filter(|p|main(p)).count()==1).then_some(1);
    }
    if !body.is_null() && !fields && outcome!=if spent {"Rejected"}else{"AfterBody"} {return None}
    if outcome == "LineFailure" {
        return (repeated
            && (2..=3).contains(&tests.len())
            && all.iter().filter(|p| main(p)).count() == 1)
            .then_some(1);
    }
    if outcome == "Failed" {
        return ((2..=3).contains(&tests.len())
            && all.iter().filter(|p| main(p)).count() == 1)
            .then_some(1);
    }
    let q = *lines.get(1)?;
    let apart = q["node"] != r["node"];
    let on = |p: &Value, dot: &Value| p["node"] == dot["node"] && p["mark"] == dot["mark"];
    let plain = |p: &Value| {
        same(p)
            && p["fact"]["exit"].is_null()
            && p["fact"]["leg"].is_null()
            && p["capture"].is_null()
            && p["contrast"].is_null()
            && p["both"].is_null()
            && p["drop_regions"].as_array().is_some_and(Vec::is_empty)
    };
    let direct = |p: &Value| {
        p["fact"]["kind"] == "Drop"
            && p["fact"]["decision"] == "Direct"
            && p["fact"]["flag"] == false
            && p["fact"]["temporary"] == false
            && p["fact"]["scope_resource"] == true
    };
    if !plain(r)
        || !plain(q)
        || !(on(q, r) || apart && q["mark"] != r["mark"] && matches!(outcome, "Negative" | "Rejected"))
        || if copy {
            !scope(r) || !scope(q)
        } else {
            !direct(r)
        }
        || !proof["binding"].is_string()
        || r["witness"] != point(proof[if copy { "accepted" } else { "rejected" }].as_str()?)
        || q["witness"] != point(proof[if copy { "rejected" } else if spent { "storage_end" } else { "accepted" }].as_str()?)
        || r["witness"] == q["witness"]
    {
        return None;
    }
    if repeated {
        checked_occurrences(r, all)?;
    }
    let mut operands = Vec::new();
    let mut points = Vec::new();
    for test in tests {
        let split = test["split"].as_str()?;
        let no = test["no"].as_str()?;
        let yes = test["yes"].as_str()?;
        if no == yes || no == split || yes == split {
            return None;
        }
        let op = &test["question"];
        if op.is_null() {
            continue;
        }
        let text = op["written"].as_str()?;
        let fail = op["failure"].as_str()?;
        let write = op["write"].as_str()?;
        let select = op["test"].as_str()?;
        let exit = op["exit"].as_str()?;
        if points.contains(&fail)
            || (!repeated && operands.contains(&text))
            || !text.ends_with('?')
            || !op["expression"].is_number()
            || !op["call"].is_string()
            || op["success"].as_str()? == exit
            || proof["accepted"] == fail
            || proof["rejected"] == fail
        {
            return None;
        }
        points.push(fail);
        operands.push(text);
        let mut sites = all
            .iter()
            .filter(|p| same(p) && p["witness"] == point(fail) && (!after || p["departure"]==write));
        let e = sites.next()?;
        let f = &e["fact"];
        if sites.next().is_some()
            || (!copy && !direct(e))
            || (copy && (!scope(e) || e["mark"] != r["mark"] || e["node"] != r["node"]))
            || !f["leg"].is_null()
            || (!copy && write != format!("bb{}[{}]", f["exit"][0], f["exit"][1]))
            || e["early_exits"].as_array()?.len() != 1
            || e["early_exits"][0][1] != true
            || e["early_exits"][0][2] != write
            || (!body.is_null() || outcome=="Negative" && tests.len()==2) && e["departure"]!=write
            || e["arm"] != format!("{select} -> {exit}")
        {
            return None;
        }
        let named = &e["cue"]["Question"];
        let cue = if named.is_object() {
            if named["success"] != false
                || (!repeated && !named["line"].is_null())
                || !["expression", "written", "call"]
                    .iter()
                    .all(|field| named[*field] == op[*field])
                || e["label"]
                    != if repeated {
                        format!("When {text} on L{} fails, ", named["line"].as_u64()?)
                    } else {
                        format!("When {text} fails, ")
                    }
            {
                return None;
            }
            if matches!(outcome, "Success" | "Second" | "LaterLine") {
                let terms = named["prior"]["All"].as_array()?;
                if terms.len() != 3
                    || terms[0][2]["Enum"]["choice"] != "Continue"
                    || terms[1][2]["Enum"]["choice"]["Variant"] != "Some"
                    || terms[0][2]["Enum"]["source"] == terms[2][2]["Enum"]["source"]
                {
                    return None;
                }
            }
            &named["prior"]
        } else {
            &e["cue"]
        };
        if !cue.is_null() {
            let last = cue["All"].as_array()?.last()?;
            if last[0] != select || last[1] != exit || last[2]["Enum"]["choice"] != "Residual" {
                return None;
            }
        }
        if repeated && tests.len() > 1 {
            let line = e["early_exits"][0][0].as_u64()?;
            let prefix = if after {
                if test == &tests[0] && role(e,"FirstFailure") {
                    format!("When the first {text} fails, ")
                } else if test == &tests[1] && role(e,"SecondFailure") {
                    format!("When the second {text} fails, ")
                } else {return None}
            } else if let Some(row) = proof["qualified_line"].as_u64() {
                if tests.len() != 2
                    || (if test == &tests[0] {
                        line != row || !role(e, "LineFailure")
                    } else {
                        line == row || named["line"] != line || !e["phrase"].is_null()
                    })
                {
                    return None;
                }
                format!("When {text} on L{line} fails, ")
            } else {
                let (kind, ordinal) = if test == &tests[0] {
                    ("FirstFailure", "first")
                } else if test == &tests[1] {
                    ("SecondFailure", "second")
                } else if tests.get(2) == Some(test) {
                    ("ThirdFailure", "third")
                } else {return None};
                if !role(e, kind)
                    || all.iter().any(|x| {
                        ["FirstFailure","SecondFailure","ThirdFailure"].iter().any(|k| role(x,k))
                            && x["early_exits"][0][0] != line
                    })
                {
                    return None;
                }
                format!("When the {ordinal} {text} fails, ")
            };
            if e["label"] != prefix
                || e["explain"]
                    != format!("{prefix}{name} goes out of scope. Its {} is dropped.",drop_word(e,false))
                || e["brief"] != format!("{prefix}{name} goes out of scope. {} dropped.",drop_word(e,true))
            {
                return None;
            }
        } else if tests.len() == 3 && !copy {
            if !role(e, "Failed") || e["label"] != format!("When {text} fails, ") {
                return None;
            }
        } else if tests.len()==2 && outcome=="Negative" {
            if test == &tests[0] {
                if !e["phrase"].is_null() || cue["All"][0][2]["Enum"]["choice"]["Variant"]!="Some"
                    || cue["All"].as_array()?.len()!=2 {return None}
            } else if !named.is_object(){return None}
        } else if tests.len() == 2
            && tests[0]["question"].is_object()
            && tests[1]["question"].is_object()
            && (if test == &tests[0] {
                !role(e, "Failed") || e["label"] != format!("When {text} fails, ")
            } else {
                !named.is_object()
            })
        {
            return None;
        }
    }
    let last = tests.last()?;
    let split = last["split"].as_str()?;
    let a = format!("{split} -> {}", last["no"].as_str()?);
    let b = format!("{split} -> {}", last["yes"].as_str()?);
    let text = *operands.first()?;
    let same_words = |s: &str| r["explain"] == s && r["brief"] == s;
    match outcome {
        // The whole value ends on both dots.
        "Rejected" if body.is_null() => {
            let start=format!("If {name} is bound and the condition is false, ");
            let head="When the condition is true, ";
            (apart && (2..=3).contains(&tests.len()) && r["arm"].is_null() && q["arm"]==b && direct(q)
                && role(q,"Spent") && r["label"]==start && q["label"]==head
                &&r["explain"]==format!("{start}{name} goes out of scope. Its {} is dropped.",drop_word(r,false))
                &&r["brief"]==format!("{start}{name} goes out of scope. {} dropped.",drop_word(r,true))
                &&q["explain"]==format!("{head}{name} goes out of scope. Its {} is dropped.",drop_word(q,false))
                &&q["brief"]==format!("{head}{name} goes out of scope. {} dropped.",drop_word(q,true))).then_some(2)
        }
        "Rejected" => {
            let consumed=&proof["interior"]["Moved"];
            let read=consumed["read"].as_str()?;
            let at=consumed["call"].as_str()?;
            let valid=|x:&Value|x["panel"]==r["panel"]&&x["body"]==r["body"]&&x["arm"]==b
                &&x["witness"]==point(read)&&&x["fact"]["source"]==place;
            let sources=all.iter().filter(|p|{
                let f=&p["fact"];
                valid(p)&&f["kind"]=="Consumed"&&f["resource"]==true&&f["replaced"]==false&&f["mutable"]==false
                 &&f["macro_name"].is_null()&&f["expansion_input"].is_null()
            }).count();
            let arrows=all.iter().filter(|p|{
                let f=&p["fact"];
                let call=&f["to"]["Call"];
                valid(p)&&f["kind"]=="Move"&&call["at"]==at&&call["argument"]==1&&call["callee"]=="drop"
                 &&p["route"]==serde_json::json!([read,at])
            }).count();
            let start=format!("If {name} is bound and the condition is false, ");
            (sources==1&&arrows==1&&read!=at&&proof["accepted"].is_string()
                &&proof["storage_end"]!=proof["accepted"]&&proof["accepted"]!=proof["rejected"]
                &&!all.iter().any(|x|same(x)&&x["fact"]["kind"]=="Drop" &&
                    x["witness"]==point(proof["accepted"].as_str().unwrap_or("")))
                &&tests.len()==2&&operands.len()==if repeated{2}else{1}
                &&scope(q)&&role(q,"Spent")&&r["arm"].is_null()&&q["arm"]==b&&r["cue"].is_null()&&q["cue"].is_null()
                &&r["label"]==start&&q["label"]=="When the condition is true, "
                &&r["explain"]==format!("{start}{name} goes out of scope. Its {} is dropped.",drop_word(r,false))
                &&r["brief"]==format!("{start}{name} goes out of scope. {} dropped.",drop_word(r,true))
                &&q["explain"]==format!("When the condition is true, {name} goes out of scope.")
                &&q["brief"]==q["explain"]).then_some(2)
        }
        "AfterBody" => {
            let tail=&proof["interior"]["Question"];
            let word=tail["written"].as_str()?;
            let call=tail["call"].as_str()?;
            let split=tail["test"].as_str()?;
            let success=tail["success"].as_str()?;
            let failure=tail["exit"].as_str()?;
            let write=tail["write"].as_str()?;
            let last=&last["question"];
            let failed=point(tail["failure"].as_str()?);
            let mut found=all.iter().filter(|p|same(p)&&p["witness"]==failed
                &&p["arm"]==format!("{split} -> {failure}"));
            let e=found.next()?;
            let late=|p:&Value,yes:bool|{
                let x=&p["cue"]["Question"];
                x["written"]==word&&x["expression"]==tail["expression"]&&x["success"]==yes
                    &&x["call"]==call&&x["line"].is_null()&&x["prior"].is_null()
            };
            let store=all.iter().filter(|x|x["panel"]==r["panel"]&&x["body"]==r["body"]
                &&x["fact"]["kind"]=="Store"&&&x["fact"]["dest"]==place
                &&x["fact"]["origin"]=="OwnedString"&&x["fact"]["stored"]["mode"]=="Move"
                &&x["cue"]["Enum"]["choice"]["Variant"]=="Some"
                &&x["label"]=="When Rust matches Some, "
                &&x["fact"]["stored"]["read"]==proof["binding"]
                &&x["fact"]["stored"]["input"]==x["fact"]["stored"]["source"]["Binding"]["id"]
                &&x["fact"]["stored"]["input"]["local"]==x["cue"]["Enum"]["source"]["local"]
                &&x["fact"]["stored"]["input"]["projection"]==serde_json::json!([{"downcast":1},{"field":0}])
                &&x["witness"]==point(proof["binding"].as_str().unwrap_or(""))
                &&all.iter().any(|v|role(v,"SecondFailure")&&x["node"]==v["node"]&&x["mark"]==v["mark"])).count();
            (repeated&&tests.len()==2&&operands.len()==2&&store==1&&found.next().is_none()
             &&direct(q)&&role(q,"Resource")&&q["scope_end"]==proof["storage_end"]
             &&r["arm"].is_null()&&r["cue"].is_null()&&q["arm"]==format!("{split} -> {success}")
             &&r["label"].is_null()&&q["label"].is_null()&&late(q,true)&&late(e,false)
             &&tail["expression"].is_number()&&word.ends_with('?')&&word!=text&&call!=last["call"]
             &&success!=failure&&last["failure"]==tail["failure"]
             &&tests.iter().all(|x|x["question"]["write"]!=write&&x["question"]["call"]!=call
                &&x["question"]["test"]!=split&&x["question"]["expression"]!=tail["expression"])
             &&all.iter().filter(|p|same(p)&&p["witness"]==e["witness"]).count()==2
             &&e["early_exits"].as_array()?.len()==1&&e["early_exits"][0][1]==true
             &&e["early_exits"][0][2]==write&&e["departure"]==write
             &&direct(e)&&write==format!("bb{}[{}]",e["fact"]["exit"][0],e["fact"]["exit"][1])
             &&e["label"]==format!("When {word} fails, ")
             &&e["explain"]==format!("When {word} fails, {name} goes out of scope. Its {} is dropped.",drop_word(e,false))
             &&e["brief"]==format!("When {word} fails, {name} goes out of scope. {} dropped.",drop_word(e,true))
             &&same_words(&format!("If {name} is bound and the {} reaches the end without returning early, {name} goes out of scope.",body_name(r)))
             &&q["explain"]==format!("Its {} is dropped.",drop_word(q,false))&&q["brief"]==format!("{} dropped.",drop_word(q,true))).then_some(2)
        }
        "CopyCondition"=> ((2..=3).contains(&tests.len()) && !repeated && operands.len()==1
            && r["arm"]==b && q["arm"].is_null() && role(q,"CopyEnd") && r["label"].is_null()
            && q["label"].is_null() && proof["accepted"]==proof["storage_end"]
            && same_words(&format!("If {name} is bound and the condition finishes without returning early,"))
            && q["explain"]==format!("{name} goes out of scope.") && q["brief"]==q["explain"]
            && all.iter().filter(|v|same(v) && scope(v)).count()==3).then_some(2),
        "LaterLine"=> {
            let l=proof["qualified_line"].as_u64()?;
            (repeated && tests.len()==1 && r["arm"]==a && q["arm"]==b && direct(q)
            && q["phrase"]=="EitherOutcome" && r["label"].is_null() && q["label"].is_null()
            && all.iter().any(|x|same(x) && x["cue"]["Question"]["line"]==l && x["early_exits"][0][0]==l)
            && same_words(&format!("When {text} on L{l} succeeds, {name} goes out of scope"))).then_some(2)
        }
        "Second"=> (repeated && proof["qualified_line"].is_null() && tests.len()==1 && r["arm"]==a && q["arm"]==b && direct(q)
            && q["phrase"]=="EitherOutcome" && r["label"].is_null() && q["label"].is_null()
            && same_words(&format!("When the second {text} succeeds, {name} goes out of scope"))).then_some(2),
        "Success"=> (!repeated && tests.len()==1 && r["arm"]==a && q["arm"]==b && direct(q)
            && q["phrase"]=="EitherOutcome" && r["label"].is_null() && q["label"].is_null()
            && same_words(&format!("When {text} succeeds, {name} goes out of scope"))).then_some(2),
        "Finished"=> ((2..=3).contains(&tests.len()) && r["arm"].is_null() && q["arm"]==b && direct(q)
            && role(q,"Resource") && r["label"].is_null() && q["label"].is_null()
            && same_words(&format!("If {name} is bound and the condition finishes without returning early, {name} goes out of scope."))
            && q["explain"]==format!("Its {} is dropped.",drop_word(q,false)) && q["brief"]==format!("{} dropped.",drop_word(q,true))).then_some(2),
        "Negative"=>{
            let end=*lines.get(2)?;
            let f=&q["fact"];
            let (prefix,head)=match tests.len(){
                1 if r["arm"]==a => (format!("When {text} is false, "),format!("When {text} is true, ")),
                2 if r["arm"].is_null() && r["cue"].is_null() && !repeated && body.is_null()
                    && f["decision"]=="Partial" && operands.len()==2 =>
                    (format!("If {name} is bound and the condition is false, "),"When the condition is true, ".into()),
                _=>return None,
            };
            if !role(q,"Positive") || !role(end,"End")
                || !plain(end) || !on(end, q) || end["fact"]["kind"]!="StorageEnd" || end["fact"]["initialized"]!=true
                // The wire format omits parameter on a non-parameter.
                || end["fact"].get("parameter").is_some() || end["arm"]!=q["arm"] || end["cue"]!=q["cue"]
                || end["witness"]!=point(proof["storage_end"].as_str()?)
                || (!fields && end["explain"]!=format!("Then {name} goes out of scope."))
                || (!fields && end["brief"]!=format!("Then {name} leaves scope."))
                || r["explain"]!=format!("{prefix}{name} goes out of scope. Its {} is dropped.",drop_word(r,false))
                || r["brief"]!=format!("{prefix}{name} goes out of scope. {} dropped.",drop_word(r,true))
                || end["witness"]==r["witness"] || end["witness"]==q["witness"]
                || r["label"]!=prefix || q["label"]!=head || end["label"]!=if fields{"If it is false, "}else{"Then "}
                || f["kind"]!="Drop" || f["temporary"]!=false || !f["scope_resource"].is_null(){
                return None
            }
            if fields {
                if q["scope_end"]!=proof["storage_end"] {return None}
                // Tie the two moves to opposite edges of the very
                // same call that ended the borrow of the first field.
                let source=&body["Fields"];
                let test=source["test"].as_str()?;
                let loan=source["borrow"].as_str()?;
                let call=source["call"].as_str()?;
                let split=source["split"].as_str()?;
                let steps=source["moves"].as_array()?;
                let here=|p:&Value|p["body"]==r["body"] && p["panel"]==r["panel"];
                let member=|x:&Value,n:u64|x["local"]==place["id"]["local"] &&
                    x["projection"]==serde_json::json!([{"field":n}]);
                if f["decision"]!="ConditionalFields"||f["flag"]!=false||!member(&f["field_flag"],0)
                    || !q["arm"].is_null() || !q["cue"].is_null()
                    || test!=format!("{name}.0.is_empty()") || steps.len()!=4
                    || steps[0]==steps[2] || steps[1]==steps[3] || loan==call || split==call
                    || end["explain"]!=format!("If it is false, {name}.0 was moved out, so Rust drops only {name}.1. Then {name} goes out of scope.")
                    || end["brief"]!=format!("If it is false, {name}.0 moved out and {name}.1 is dropped. Then {name} leaves scope.")
                    || q["explain"]!=format!("{head}Rust checks which fields {name} still holds. If {test} is true, {name}.1 was moved out, so Rust drops only {name}.0.")
                    || q["brief"]!=format!("{head}Rust checks which fields {name} still holds. If {test} is true, {name}.1 moved out and {name}.0 is dropped.")
                {return None}
                let [zero,one]=q["parts"].as_array()?.as_slice() else{return None};
                if zero["block"]!=f["block"] || zero["block"]==one["block"] || zero["guard"]==one["guard"] {return None}
                for (n,p) in [(0,zero),(1,one)]{
                    if !p["block"].is_number() || !p["guard"].is_number() || p["action"]!="DropIfSet"
                        || !member(&p["place"],n) || p["name"]!=format!("{name}.{n}") {return None}
                }
                let mut loans=all.iter().filter(|p| {
                    let t=&p["fact"];
                    let op=&t["to"]["Call"];
                    here(p)&&p["arm"]==b&&p["witness"]==point(loan)
                    && t["kind"]=="Borrow"&&t["loan"]["issue"]==loan&&t["loan"]["kind"]=="Shared"
                    && member(&t["loan"]["source"]["id"],0)
                    && op["callee"]=="is_empty"&&op["at"]==call&&op["argument"]==1
                });
                let borrow=loans.next()?;
                if loans.next().is_some() || all.iter().filter(|p|here(p)&&p["arm"]==b
                    &&p["fact"]["kind"]=="End"&&p["fact"]["loan"]==borrow["fact"]["loan"]
                    &&p["fact"]["returning"]["Named"]=="is_empty"
                    &&p["witness"]==format!("Edge({call}, {split})")).count()!=1 {return None}
                for (step,n) in [(0,1),(2,0)] {
                    let arm=format!("{split} -> {}",steps[step].as_str()?);
                    let site=point(steps[step+1].as_str()?);
                    if all.iter().filter(|p|here(p)&&p["arm"]==arm&&p["witness"]==site
                        &&p["fact"]["kind"]=="Move"&&member(&p["fact"]["source"]["id"],n)
                        &&p["fact"]["source"]["name"]==format!("{name}.{n}")).count()!=1
                    {return None}
                }
            }else if f["decision"]=="Partial" {
                let sub=&f["parts"];
                let moved=&sub["skipped"];
                let kept=&sub["retained"];
                let field=|p:&Value| {
                    let projection=p["id"]["projection"].as_array()?;
                    let n=projection.first()?["field"].as_u64()?;
                    (p["id"]["local"]==place["id"]["local"] && projection.len()==1 && n<2
                        && p["name"]==format!("{name}.{n}")).then_some(n)
                };
                let gone=field(moved)?;
                let here=field(kept)?;
                if tests.len()==2 {
                    if tests[0]["split"] == tests[1]["split"] || tests[0]["no"] == tests[1]["no"] {
                        return None;
                    }
                    let [part]=q["parts"].as_array()?.as_slice() else{return None};
                    if part["action"]!="Drop" || part["block"]!=f["block"] || !part["guard"].is_null()
                        || part["place"]!=kept["id"] || part["name"]!=kept["name"]
                        || q["scope_end"]!=proof["storage_end"] || !q["cue"].is_null() {return None}
                    // The moved field must be witnessed at the move and
                    // at the subsequent loss of whole-value usability.
                    let mut movements=all.iter().filter(|p|p["body"]==r["body"]&&p["panel"]==r["panel"]
                        &&p["arm"]==b&&p["fact"]["kind"]=="Move"&&&p["fact"]["source"]==moved);
                    let movement=movements.next()?;
                    let read=movement["route"][0].as_str()?;
                    if movements.next().is_some() || movement["witness"]!=point(read)
                       || all.iter().filter(|p|same(p)&&p["arm"]==b
                            &&p["witness"]==format!("Point(AfterNormal({read}))")
                            &&p["fact"]["kind"]=="PartTaken"&&&p["fact"]["part"]==moved).count()!=1
                    {return None}
                }
                if f["flag"]!=false || sub["moved"]!=true || gone==here || q["arm"]!=b
                    || q["explain"]!=format!("{head}{name}.{gone} was moved out, so Rust drops only {name}.{here}.")
                    || q["brief"]!=format!("{head}{name}.{gone} moved out; {name}.{here} dropped.") {return None}
            } else {
                if f["decision"]!="Direct" || f["flag"]!=true || !q["arm"].is_null() {
                    return None;
                }
                let guard = &q["phrase"]["Condition"]["guarded_move"];
                if !guard.is_null() {
                    let mut matches = all.iter().filter(|v| v["body"] == q["body"]
                        && v["panel"] == q["panel"] && v["fact"]["kind"] == "Consumed"
                        && v["fact"]["source"] == f["place"] && &v["guarded_move"] == guard);
                    guarded_move(matches.next()?, all)?;
                    let test = guard["tested"]["name"].as_str()?;
                    let keep = !guard["value"].as_bool()?;
                    if matches.next().is_some() || &guard["condition"] != proof
                        || q["explain"] != format!("{head}Rust drops {name} here only if {test} is {keep}.")
                        || q["brief"] != format!("{head}{name} is dropped here only if {test} is {keep}.")
                    {
                        return None;
                    }
                } else if q["explain"]!=format!("{head}Rust checks a drop flag and drops {name} only if it still holds a value.")
                    || q["brief"]!=format!("{head}{name} dropped if initialized.") {return None}
            }
            Some(3)
        }
        _=>None,
    }
}

// At a second guard a shared reference may die on the false edge
// or have its last use as a Clone receiver on the true edge. Keep
// the failure clause on the same dot, holder and actual switch.
fn failed_reference_guard(r: &Value, all: &[Value]) -> Option<()> {
    let line = r["retry_guard"].as_u64()?;
    let f = &r["fact"];
    let h = &f["holder"];
    let name = h["name"].as_str()?;
    let head = format!("If the guard fails on L{line}, ");
    if line == 0 || !r["mark"].as_str()?.contains(&format!("@L{line}:dot:"))
        || r["role"] != "dot" || !r["guard_exits"].is_null() || !r["guard_departure"].is_null()
        || f["kind"] != "DirectLimit" || f["limit"] != "Branch" || f["exposed"] != false
        || h["ty"] != "SharedRef" || !h["id"]["projection"].as_array()?.is_empty()
        || r["label"] != head
        || r["explain"] != format!("{head}there are no more direct uses of the current reference in {name}.")
        || r["brief"] != format!("{head}no more direct uses of the current reference in {name}.")
    {return None}
    let [item,variant,first,last] = r["cue"]["All"].as_array()?.as_slice() else{return None};
    let split = last[0].as_str()?;
    let no = last[1].as_str()?;
    let test = &last[2]["Comparison"];
    if item[2]["Enum"]["choice"]["Next"] != "Some" || !variant[2]["Enum"]["choice"]["Variant"].is_string()
        || first[2]["Comparison"]["value"] != false || test["value"] != false
        || r["arm"] != format!("{split} -> {no}") || r["witness"] != format!("Edge({split}, {no})")
    {return None}
    let same = |p: &&Value| p["mark"] == r["mark"] && p["node"] == r["node"] && p["body"] == r["body"];
    let mut uses = all.iter().filter(same).filter(|p| p["fact"]["kind"] == "DirectLimit"
        && p["fact"]["limit"] == "Current" && p["fact"]["holder"] == *h);
    let current = uses.next()?;
    let [i,v,a,z] = current["cue"]["All"].as_array()?.as_slice() else{return None};
    let yes = z[1].as_str()?;
    let mut cmp = test.clone();
    cmp["value"] = Value::Bool(true);
    let success = format!("On each pass where {}, ",test["written"].as_str()?);
    if uses.next().is_some() || i != item || v != variant || a != first || z[0] != split
        || yes == no || z[2]["Comparison"] != cmp || current["label"] != success
        || current["arm"] != format!("{split} -> {yes}") || current["fact"]["exposed"] != false
    {return None}
    let mut borrows = all.iter().filter(same).filter(|p| p["fact"]["kind"] == "Borrow"
        && p["fact"]["loan"]["kind"] == "Shared" && p["fact"]["loan"]["reborrow_through"] == *h
        && p["arm"] == current["arm"] && p["cue"] == current["cue"]
        && p["witness"] == current["witness"] && p["label"] == success);
    borrows.next()?;
    borrows.next().is_none().then_some(())
}

// A short-circuit guard can retire the same loan on two distinct
// edges. Neither edge belongs to the scope-end case below.
fn opposed_guard(r: &Value, all: &[Value]) -> Option<()> {
    let rows: Vec<_> = all.iter().filter(|q| {
        q["node"] == r["node"] && q["body"] == r["body"] && q["mark"] == r["mark"]
    }).collect();
    let &[first, second] = rows.as_slice() else {return None};
    let g = &first["branch_description"]["Guard"];
    let rhs = &second["branch_description"]["GuardCall"];
    let line = g["line"].as_u64()?;
    let call = rhs["call"].as_str()?;
    let written = rhs["written"].as_str()?;
    let loan = &first["fact"]["loan"];
    let name = loan["source"]["name"].as_str()?;
    if line==0 || g["expression"].as_u64()? != rhs["guard"].as_u64()?
        || g["right"].as_u64()? != rhs["expression"].as_u64()?
        || rhs["expression"] == rhs["guard"] || g["later"] != second["arm"]
        || call.is_empty() || !written.ends_with("()") || !second["cue"].is_null()
        || loan["kind"]!="Shared" || !loan["index"].is_number()
        || first["arm"] == second["arm"] || !first["mark"].as_str()?.contains(&format!("@L{line}:dot:conditional_release"))
        || !all.iter().any(|p| p["body"] == r["body"] && p["fact"]["kind"] == "Borrow"
            && p["fact"]["usage"]["Guard"]["binding"].is_string() && p["fact"]["loan"] == *loan
            && p["mark"].as_str().is_some_and(|id|id.contains(&format!("@L{line}:dot:"))))
    {return None}
    let terms = first["cue"]["All"].as_array()?;
    let (last,prior) = terms.split_last()?;
    let boolean = &last[2]["Boolean"];
    let value = boolean["value"].as_bool()?;
    if value || !boolean["tested"].is_object()
        || !prior.iter().any(|t| t[2]["Boolean"]["tested"] == boolean["tested"] && t[2]["Boolean"]["value"] == true)
        || first["arm"] != format!("{} -> {}",last[0].as_str()?,last[1].as_str()?) {return None}
    for (q,head) in [(first,format!("If the guard fails on L{line}, ")),(second,format!("When {written} is true, "))] {
        let (a,b)=q["arm"].as_str()?.split_once(" -> ")?;
        if q["witness"] != format!("Edge({a}, {b})") || q["role"] != "dot"
            || q["fact"]["kind"]!="End" || q["fact"]["loan"] != *loan
            || !q["guard_exits"].is_null() || !q["guard_departure"].is_null()
            || !q["retry_guard"].is_null() || q["label"]!=head
            || q["explain"]!=format!("{head}the immutable borrow of {name} ends here.")
            || q["brief"]!=format!("{head}the immutable borrow of {name} ends.") {return None}
    }
    Some(())
}

// A shortcut can reach the arm without testing the right operand.
// A bare comparison of the final result must not replace the full cue.
fn guard_loan_release(r: &Value, all: &[Value]) -> Option<()> {
    let c = &r["contrast"];
    let g = &c["guard"];
    let row = g["line"].as_u64()?;
    let tests = g["tests"].as_array()?;
    let loan = &r["fact"]["loan"];
    let holder = &loan["receiver"];
    let name = loan["source"]["name"].as_str()?;
    let kind = match loan["kind"].as_str()? {
        "Shared" => "immutable",
        "Mutable" => "mutable",
        _ => return None,
    };
    let (from,to) = r["witness"].as_str()?.strip_prefix("Edge(")?.strip_suffix(')')?.split_once(", ")?;
    let success = g["successes"].as_array()?;
    if r["fact"]["kind"] != "End" || row == 0 || tests.len() < 2 || tests.last()? != from
        || tests.iter().enumerate().any(|(i,t)| !t.is_string() || tests[..i].contains(t))
        || !success.contains(&c["other"]) || success.iter().any(|s| !s.is_string() || s == to)
        || !g["entry"].is_string() || !g["retire"].is_string() || g["entry"] == g["retire"]
        || !r["mark"].as_str()?.contains(&format!("@L{row}:dot:"))
        || !all.iter().any(|p| p["body"] == r["body"] && p["fact"]["kind"] == "Borrow"
            && p["fact"]["usage"]["Guard"]["binding"] == holder["name"]
            && p["fact"]["loan"]["source"] == *holder && p["fact"]["loan"]["issue"] == g["view"])
    {return None}
    let head = if g["operands"].is_null() {
        format!("If the guard fails on L{row}, ")
    } else {
        let [left,right] = g["operands"].as_array()?.as_slice() else {return None};
        let (a,b)=(left[0]["name"].as_str()?,right[0]["name"].as_str()?);
        let (x,y)=(left[1].as_bool()?,right[1].as_bool()?);
        if tests.len()!=2 || a==b || left[0]["id"]==right[0]["id"]
            || c["ended"]["Boolean"]["tested"]!=right[0] || c["ended"]["Boolean"]["value"]!=y
            || c["continues"]["Boolean"]["tested"]!=right[0] || c["continues"]["Boolean"]["value"]==y
        {return None}
        format!("When {a} is {x} and {b} is {y}, ")
    };
    let which = match (c["beside"]["through"].as_bool(), holder["name"].as_str()) {
        (None,_) => String::new(),
        (Some(true),Some(h)) => format!(" through {h}"),
        (Some(false),Some(h)) => format!(" created for {h}"),
        _ => return None,
    };
    let expected=format!("{head}the {kind} borrow of {name}{which} ends here.");
    (r["explain"]==expected && r["brief"]==expected).then_some(())
}

// Both exits refer to one guard view of the same reference binding.
// Independently check the precise row and both visible outcomes. The
// second short-circuit failure also preserves its two tested operands.
fn guard_binding_exits(r: &Value, all: &[Value]) -> Option<()> {
    if !r["contrast"]["guard"].is_null() {
        return guard_loan_release(r,all);
    }
    if r["branch_description"]["Guard"].is_object() || r["branch_description"]["GuardCall"].is_object() {
        return opposed_guard(r, all);
    }
    if !r["retry_guard"].is_null() {
        return failed_reference_guard(r, all);
    }
    if !r["guard_departure"].is_null() {
        // Validated with the physical lane in audit().
        return r["guard_exits"].is_null().then_some(());
    }
    let g = &r["guard_exits"];
    let text = r["explain"].as_str()?;
    let brief = r["brief"].as_str()?;
    if g.is_null() {
        return (!text.starts_with("If the guard fails on L")
            && !brief.starts_with("If the guard fails on L")).then_some(());
    }
    let row = g["line"].as_u64()?;
    let view = g["view"].as_str()?;
    let first = g["first"].as_str()?;
    let success = g["success"].as_str()?;
    let failure = g["failure"].as_str()?;
    let f = &r["fact"];
    let place = match f["kind"].as_str()? {
        "DirectLimit" if g["passed"].is_null()=>&f["holder"],
        "End" if g["passed"].is_null()=>&f["loan"]["receiver"],
        "StorageEnd" if g["passed"].is_boolean()=>&f["place"],
        _=>return None,
    };
    let x = place["name"].as_str()?;
    let tests = g["tests"].as_array()?;
    let category = if g["mutable"].as_bool()? {"MutRef"} else {"SharedRef"};
    let paths=g["paths"].as_array()?;
    let targets=g["targets"].as_array()?;
    if row == 0 || success == failure
        || paths.len()!=tests.len() || targets.len()!=tests.len()
        || paths.iter().chain(targets).any(|t| !t.as_array().is_some_and(|q|q.len()==2
            && q[0]!=q[1] && q.iter().all(Value::is_string)))
        || tests.first()? != first
        || tests.iter().enumerate().any(|(i,t)| !t.is_string() || tests[..i].contains(t))
        || place["ty"] != category || !place["id"]["projection"].as_array()?.is_empty()
        || !r["scope_anchor"].is_null()
        || !all.iter().any(|p| {
            p["body"] == r["body"] && p["fact"]["kind"] == "Borrow"
                && p["fact"]["usage"]["Guard"]["binding"] == x
                && p["fact"]["loan"]["issue"] == view && p["fact"]["loan"]["source"] == *place
                && p["mark"].as_str().is_some_and(|id| id.contains(&format!("@L{row}:dot:")))
        })
    {
        return None;
    }
    if tests.len()==1 {
        let passed=g["passed"].as_bool()?;
        let [variant,condition]=r["cue"]["All"].as_array()?.as_slice() else {return None};
        let input=&condition[2]["Boolean"];
        let value=usize::from(input["value"].as_bool()?);
        if !g["second"].is_null() || !g["rhs_if"].is_null() || !g["continuing"].is_null()
            || category!="SharedRef" || f["kind"]!="StorageEnd"
            || !variant[2]["Enum"]["choice"]["Variant"].is_string()
            || !input["tested"]["id"]["projection"].as_array()?.is_empty()
            || condition[0]!=first || condition[1]!=targets[0][value]
            || r["arm"]!=format!("{first} -> {}",condition[1].as_str()?)
            || paths[0][value]!=if passed {"pass"} else {"fail"}
            || paths[0][1-value]!=if passed {"fail"} else {"pass"}
        {return None}
    } else {
        let second=g["second"].as_str()?;
        if first==second || tests.get(1)?!=second
            || paths[0][usize::from(g["rhs_if"].as_bool()?)]!=second
        {return None}
    }
    let pair = |passed: bool| {
        let endpoint = if passed { success } else { failure };
        let matches = |p: &&Value| {
            let c = &p["guard_exits"];
            c["passed"] == passed && p["body"] == r["body"]
                && p["fact"]["kind"] == "StorageEnd" && p["fact"]["place"] == *place
                && p["fact"]["initialized"] == true
                && p["witness"] == format!("Point(At({endpoint}))")
                && ["line","view","first","second","success","failure","rhs_if","tests","mutable","paths","targets","continuing"]
                    .iter().all(|&k| c[k] == g[k])
        };
        let mut ends = all.iter().filter(matches);
        let id = ends.next()?["node"].as_u64()?;
        ends.next().is_none().then_some(id)
    };
    let node = pair(true)?;
    if pair(false)? != node {return None}
    let pass = if g["continuing"].is_null() {
        "If the guard succeeds, ".to_owned()
    } else {
        let tested = &g["continuing"];
        let other = tested["name"].as_str()?;
        let mut returns=all.iter().filter(|p|{
            let exit=&p["cue"]["ExitBranch"];
            p["body"]==r["body"] && p["node"]!=node
                && p["fact"]["kind"]=="StorageEnd" && p["fact"]["place"]==*place
                && p["fact"]["initialized"]==true && exit["chain"].is_null()
                && exit["condition"]["Boolean"]["tested"]==*tested
                && exit["condition"]["Boolean"]["value"]==true
                && p["early_exits"].as_array().is_some_and(|a|a.len()==1 && a[0][1]==false)
        });
        if returns.next().is_none() || returns.next().is_some() {return None}
        format!("If the guard succeeds and {other} is false, ")
    };
    let label = r["label"].as_str()?;
    if let Some(passed) = g["passed"].as_bool() {
        let (head, adverb) = if passed {
            (pass, "here")
        } else {
            (format!("If the guard fails on L{row}, "), "then")
        };
        return (r["node"] == node && label == head
            && text == format!("{head}{x} goes out of scope {adverb}.")
            && brief == format!("{head}{x} leaves scope {adverb}.")).then_some(());
    }
    let [variant,rest @ ..]=r["cue"]["All"].as_array()?.as_slice() else{return None};
    if !variant[2]["Enum"]["choice"]["Variant"].is_string() || !(2..=3).contains(&rest.len())
        || rest.len()>tests.len() {return None}
    let mut parts=Vec::new();
    for (i,term) in rest.iter().enumerate() {
        let b=&term[2]["Boolean"];
        let value=b["value"].as_bool()?;
        let name=b["tested"]["name"].as_str()?;
        let goal=if let Some(next)=rest.get(i+1){next[0].as_str()?}else{"fail"};
        if term[0]!=tests[i] || term[1]!=targets[i][usize::from(value)]
            || paths[i][usize::from(value)]!=goal || rest[..i].iter().any(|old|{
                let prior=&old[2]["Boolean"]["tested"];
                prior["name"]==name || prior["id"]==b["tested"]["id"]
            }) {return None}
        parts.push(format!("{name} is {value}"));
    }
    let last=parts.pop()?;
    let head=format!("When {} and {last}, ",parts.join(", "));
    let edge=rest.last()?;
    if r["witness"]!=format!("Edge({}, {})",edge[0].as_str()?,edge[1].as_str()?)
        || !r["mark"].as_str()?.contains(&format!("@L{row}:dot:")) || label!=head {return None}
    if f["kind"]=="End" {
        let source=f["loan"]["source"]["name"].as_str()?;
        let kind=match f["loan"]["kind"].as_str()? {"Shared"=>"immutable","Mutable"=>"mutable",_=>return None};
        let line=format!("{head}the {kind} borrow of {source} created for {x} ends");
        return (text==format!("{line} here.") && brief==format!("{line}.")).then_some(())
    }
    (f["kind"] == "DirectLimit" && f["limit"] == "Branch"
        && text == format!("{head}there are no more direct uses of the current reference in {x}.")
        && brief == format!("{head}no more direct uses of the current reference in {x}.")).then_some(())
}

// Find the earlier return independently of the later exit. The first
// action on this mark comes from its sibling Continue arm and a distinct
// Some selection. The last edge on this mark must be the later Break.
fn earlier_invocation(start: &Value, drop: &Value, proof: &Value, all: &[Value]) -> Option<()> {
    let [test, pass, stop, write] = proof["previous"].as_array()?.as_slice() else {
        return None;
    };
    let [success, chosen] = start["cue"]["All"].as_array()?.as_slice() else {
        return None;
    };
    let [same, second, later] = drop["cue"]["All"].as_array()?.as_slice() else {
        return None;
    };
    let ok = &success[2]["Enum"];
    let bad = &later[2]["Enum"];
    let edge = |a: &Value, b: &Value| Some(format!("{} -> {}", a.as_str()?, b.as_str()?));
    let fork = &proof["routes"]
        .as_array()?
        .iter()
        .find(|r| r["write"].is_string())?["forks"][0];
    if pass == stop
        || success[0] != *test
        || success[1] != *pass
        || success != same
        || chosen != second
        || start["arm"] != edge(&chosen[0], &chosen[1])?
        || drop["arm"] != edge(&later[0], &later[1])?
        || ok["choice"] != "Continue"
        || ok["value"] != "0"
        || bad["choice"] != "Residual"
        || bad["value"] != "1"
        || !ok["source"]["projection"].as_array()?.is_empty()
        || ok["source"]["local"] == bad["source"]["local"]
        || chosen[2]["Enum"]["choice"]["Variant"] != "Some"
        || later[0] != fork["test"]
        || later[1] != fork["leg"]
        || fork["residual"] != true
        || fork["test"] == *test
        || drop["early_exits"][0][2] == *write
    {
        return None;
    }
    let reverse = edge(test, stop)?;
    let mut opposite = all.iter().filter(|r| {
        let cue = &r["cue"]["Enum"];
        r["body"] == start["body"]
            && r["panel"] == start["panel"]
            && r["arm"] == reverse
            && r["fact"]["kind"] == "Result"
            && r["fact"]["callee"] == "FromResidual::from_residual"
            && r["fact"]["dest"]["id"]["local"] == 0
            && r["delivery"] == *write
            && cue["choice"] == "Residual"
            && cue["source"] == ok["source"]
            && cue["def"] == ok["def"]
    });
    let other = opposite.next()?;
    (opposite.next().is_none()
        && other["witness"]
            .as_str()?
            .starts_with(&format!("Edge({}, ", write.as_str()?)))
    .then_some(())
}

// A macro input or return still belongs to the same set of paths
// as its scope ends. Compare the complete group and keep the witness
// of each copy, call and return even where one sentence spans two.
fn macro_operations(lines: &[&Value], all: &[Value]) -> Option<usize> {
    let r = *lines.first()?;
    let info = &r["phrase"]["MacroExit"]["proof"];
    let written = info["written"].as_str()?;
    let point = |s: &str| format!("Point(At({s}))");
    let same = |p: &Value| p["body"] == r["body"] && p["panel"] == r["panel"];
    let role = |p: &Value, which: &str| {
        same(p)
            && p["phrase"]["MacroExit"]["part"] == which
            && &p["phrase"]["MacroExit"]["proof"] == info
    };
    let origin = if info["prior"].is_number() {
        "Both"
    } else {
        "Complete"
    };
    let mut scopes = all.iter().filter(|p| role(p, origin));
    let scope = scopes.next()?;
    let valid = |parts: &[&str]| {
        parts.len() == lines.len()
            && lines
                .iter()
                .zip(parts)
                .all(|(p, kind)| role(p, kind) && p["node"] == r["node"] && p["mark"] == r["mark"])
    };
    if scopes.next().is_some() {
        return None;
    }
    let mut residuals = info["routes"]
        .as_array()?
        .iter()
        .filter(|x| {
            x["forks"]
                .as_array()
                .and_then(|v| v.last())
                .is_some_and(|f| f["residual"] == true)
        })
        .collect::<Vec<_>>();
    residuals.sort_by_key(|p| p["forks"].as_array().map(Vec::len));
    let result = |p: &Value, n: usize, label: String| -> Option<()> {
        let route = *residuals.get(n)?;
        let write = route["write"].as_str()?;
        let fork = route["forks"].as_array()?.last()?;
        let f = &p["fact"];
        (f["kind"]=="Result"&&f["callee"]=="FromResidual::from_residual"&&f["via"]=="Whole"
            &&f["dest"]["id"]["local"]==0&&f["dest"]["id"]["projection"].as_array()?.is_empty()
            &&p["witness"].as_str()?.starts_with(&format!("Edge({write}, "))
            &&p["delivery"]==write&&p["arm"]==format!("{} -> {}",fork["test"].as_str()?,fork["leg"].as_str()?)
            &&p["label"]==label&&p["explain"]==format!("{label}the call to FromResidual::from_residual supplies {}’s return value.", if p["closure_body"] == true { "the closure" } else { "this function" })
            &&p["brief"]==format!("{label}FromResidual::from_residual’s result is returned.")).then_some(())
    };
    if let Some(prior) = info["prior"].as_u64() {
        let line = info["line"].as_u64()?;
        let later = format!("When {written} on L{line} returns early, ");
        if residuals.len() != 1 || !info["inputs"].is_null() {
            return None;
        }
        if valid(&["LaterResult"]) {
            result(r, 0, later)?;
        } else if valid(&["PriorStore", "LaterExit"]) {
            let p = lines[1];
            let place = &scope["fact"]["place"];
            let name = place["name"].as_str()?;
            let source = &r["fact"]["stored"]["source"]["Binding"];
            let from = source["name"].as_str()?;
            let earlier = format!("When {written} on L{prior} succeeds and Rust matches Some, ");
            earlier_invocation(r, p, info, all)?;
            if &r["fact"]["dest"] != place
                || r["fact"]["kind"] != "Store"
                || &p["fact"]["place"] != place
                || p["fact"]["kind"] != "Drop"
                || source["id"] != r["fact"]["stored"]["input"]
                || r["label"] != earlier
                || p["label"] != later
                || r["explain"] != format!("{earlier}{name} now holds a String moved from {from}.")
                || r["brief"] != format!("{earlier}{name} gets a String moved from {from}.")
                || p["explain"]
                    != format!("{later}{name} goes out of scope. Its {} is dropped.",drop_word(p,false))
                || p["brief"] != format!("{later}{name} goes out of scope. {} dropped.",drop_word(p,true))
            {
                return None;
            }
        } else {
            return None;
        }
        return Some(lines.len());
    }
    let inputs = info["inputs"].as_array()?;
    let twice = inputs.len() == 2;
    if inputs.len() != residuals.len() || !(1..=2).contains(&inputs.len()) {
        return None;
    }
    if valid(&["FirstResult", "NextResult"]) && twice {
        result(r, 0, format!("When the first ? inside {written} fails, "))?;
        result(
            lines[1],
            1,
            format!("When the second ? inside {written} fails, "),
        )?;
        return Some(2);
    }
    if valid(&["GuardedResult"]) && !twice {
        result(r, 0, format!("When the ? inside {written} fails, "))?;
        return Some(1);
    }
    if !(twice && valid(&["FirstCopy", "FirstInput", "NextCopy", "NextInput"])
        || !twice && valid(&["GuardedInput"]))
        || lines.iter().any(|p| !p["label"].is_null())
    {
        return None;
    }
    let name = inputs[0]["name"].as_str()?;
    for (j, input) in inputs.iter().enumerate() {
        let path = residuals[j]["forks"].as_array()?;
        let call = input["call"].as_str()?;
        let copy = input["copy"].as_str()?;
        let hand = if twice { lines[2 * j + 1] } else { r };
        let d = &hand["fact"]["delivery"];
        let origin = &d["origin"]["Binding"]["place"];
        let mut copies = all.iter().filter(|p| {
            same(p)
                && p["fact"]["kind"] == "Copy"
                && p["witness"] == point(copy)
                && p["arm"] == hand["arm"]
                && p["cue"] == hand["cue"]
                && &p["fact"]["source"] == origin
        });
        let copied = copies.next()?;
        if copies.next().is_some()
            || hand["fact"]["kind"] != "Handoff"
            || hand["witness"] != point(call)
            || input["name"] != name
            || input["local"] != inputs[0]["local"]
            || !input["flow"].is_number()
            || input["flow"] == d["input"]["local"]
            || origin["name"] != name
            || origin["id"]["local"] != input["local"]
            || !origin["id"]["projection"].as_array()?.is_empty()
            || d["origin"]["Binding"]["mode"] != "Copy"
            || d["destination"]["Argument"]["callee"] != "the ? operator"
            || d["destination"]["Argument"]["slot"] != 0
            || d["definitions"] != serde_json::json!([copy])
            || d["read"] != call
            || d["mode"] != "ByValue"
            || d["receipt"] != false
            || d["source_side"] != false
            || d["input"]["local"].as_u64().is_none()
            || path.last()?["question"] != call
        {
            return None;
        }
        if j == 1 || !twice {
            let gate = path.get(j)?;
            if !gate["question"].is_null()
                || hand["arm"] != format!("{} -> {}", gate["test"].as_str()?, gate["leg"].as_str()?)
                || !hand["cue"].is_null()
            {
                return None;
            }
        }
        if twice {
            let (long, short, n) = if j == 0 {
                if path.len() != 1
                    || hand["cue"]["Enum"]["choice"]["Variant"] != "Some"
                    || !all.iter().any(|p| {
                        same(p)
                            && p["arm"] == hand["arm"]
                            && p["cue"] == hand["cue"]
                            && p["fact"]["kind"] == "Store"
                            && p["fact"]["dest"] == scope["fact"]["place"]
                    })
                {
                    return None;
                }
                ("When Rust matches Some,", "On Some,", "first")
            } else {
                if path.len() != 3
                    || path[0]["question"] != inputs[0]["call"]
                    || path[0]["residual"] != false
                    || input["flow"] == inputs[0]["flow"]
                    || call == inputs[0]["call"]
                    || copy == inputs[0]["copy"]
                {
                    return None;
                }
                ("If it succeeds with true,", "If it gives true,", "second")
            };
            if copied != lines[2 * j]
                || copied["explain"] != long
                || copied["brief"] != short
                || hand["explain"]
                    != format!("the {n} ? inside {written} receives a copy of {name}.")
                || hand["brief"] != format!("pass a copy of {name} to the {n} ? inside {written}.")
            {
                return None;
            }
        } else if path.len() != 2
            || copied["node"] == hand["node"]
            || hand["explain"]
                != format!(
                    "If {written} reaches the ? operator, that operator receives a copy of {name}."
                )
            || hand["brief"]
                != format!("If {written} reaches the ? operator, pass a copy of {name} to it.")
        {
            return None;
        }
    }
    Some(lines.len())
}

// The early pair and the return boundary are on different marks.
// Both must point back to the same two ordinary endings and move.
fn macro_boundary(lines: &[&Value], all: &[Value]) -> Option<usize> {
    let first = *lines.first()?;
    let proof = &first["phrase"]["MacroExit"]["proof"];
    let same = |p: &Value| p["panel"] == first["panel"] && p["body"] == first["body"];
    let mut normal = all.iter().filter(|p| {
        same(p)
            && p["phrase"]["MacroExit"]["part"] == "Complete"
            && &p["phrase"]["MacroExit"]["proof"] == proof
    });
    let scope = normal.next()?;
    let place = &scope["fact"]["place"];
    let mut stores = all
        .iter()
        .filter(|p| same(p) && p["fact"]["kind"] == "Store" && &p["fact"]["dest"] == place);
    let start = stores.next()?;
    let initial = &start["cue"]["Enum"];
    if normal.next().is_some()
        || stores.next().is_some()
        || initial["choice"]["Variant"] != "Some"
        || lines.iter().any(|p| {
            !same(p)
                || first["node"] != p["node"]
                || first["mark"] != p["mark"]
                || &p["phrase"]["MacroExit"]["proof"] != proof
                || !p["label"].is_null()
        })
    {
        return None;
    }
    let part = |p: &Value, what: &str| p["phrase"]["MacroExit"]["part"] == what;
    match lines {
        [a, b] if part(a, "Early") && part(b, "EarlyDrop") => {
            let call = proof["written"].as_str()?;
            let subject = place["name"].as_str()?;
            let text = format!("When {call} returns early, {subject} goes out of scope.");
            if start["node"] != a["node"]
                || a["fact"]["exit"] == b["fact"]["exit"]
                || lines.iter().any(|p| {
                    p["fact"]["kind"] != "Drop"
                        || &p["fact"]["place"] != place
                        || !p["fact"]["exit"].is_array()
                })
                || a["explain"] != text
                || a["brief"] != text
                || b["explain"] != format!("Its {} is dropped.",drop_word(b,false))
                || b["brief"] != format!("{} dropped.",drop_word(b,true))
            {
                return None;
            }
        }
        [end, one, two] if part(end, "Parameter") && part(one, "When") && part(two, "Empty") => {
            let f = &end["fact"];
            let owner = &f["place"];
            let name = owner["name"].as_str()?;
            let locations = proof["parameter"].as_array()?;
            let read = proof["binding"].as_str()?;
            if f["kind"] != "StorageEnd"
                || f["parameter"] != true
                || f["initialized"] != true
                || initial["source"] != owner["id"]
                || initial["source"]["local"] != start["fact"]["stored"]["input"]["local"]
                || !owner["id"]["projection"].as_array()?.is_empty()
                || locations.len() != 3
                || locations[1] == locations[2]
                || end["scope_end"] != locations[0]
                || lines.iter().zip(locations).any(|(p, at)| {
                    p["witness"] != format!("Point(At({}))", at.as_str().unwrap_or_default())
                        || !p["arm"].is_null()
                        || !p["cue"].is_null()
                        || !p["early_exits"].is_null()
                        || !p["departure"].is_null()
                        || !p["drop_regions"].as_array().is_some_and(Vec::is_empty)
                })
            {
                return None;
            }
            for p in [one, two] {
                let e = &p["fact"];
                if e["kind"] != "NoPayload"
                    || &e["place"] != owner
                    || e["subject"] != owner["id"]
                    || e["boxed"] != false
                    || e["checked"] != true
                    || !e["known"].is_null()
                    || !e["variant"].is_null()
                    || p["moved_string"] != true
                    || e["moves"].as_array()?.len() != 1
                    || !e["moves"][0].as_str()?.starts_with(&format!("{read} "))
                {
                    return None;
                }
            }
            if end["explain"] != format!("Parameter {name} goes out of scope")
                || end["brief"] != format!("{name} goes out of scope")
                || one["explain"] != format!("when the {} returns.", body_name(one))
                || one["brief"] != "on return."
                || two["explain"] != "Any String it held was moved out, so nothing is dropped."
                || two["brief"] != "No String left to drop."
            {
                return None;
            }
        }
        _ => return None,
    }
    Some(lines.len())
}

// The macro can hide two different return writes and those can reach
// one destructor. Keep the writes distinct even in the latter case.
fn macro_exits(lines: &[&Value], all: &[Value]) -> Option<usize> {
    if matches!(
        lines.first()?["phrase"]["MacroExit"]["part"].as_str(),
        Some(
            "PriorStore"
                | "LaterResult"
                | "FirstCopy"
                | "FirstResult"
                | "GuardedInput"
                | "GuardedResult"
        )
    ) {
        return macro_operations(lines, all);
    }
    if matches!(
        lines.first()?["phrase"]["MacroExit"]["part"].as_str(),
        Some("Early" | "Parameter")
    ) {
        return macro_boundary(lines, all);
    }
    let [a, b] = lines else { return None };
    let part = |x: &Value| x["phrase"]["MacroExit"]["part"].as_str().map(str::to_owned);
    let proof = &a["phrase"]["MacroExit"]["proof"];
    let written = proof["written"].as_str()?;
    let line = proof["line"].as_u64()?;
    let local = &a["fact"]["place"];
    let name = local["name"].as_str()?;
    let binding = proof["binding"].as_str()?;
    let both = match part(a)?.as_str() {
        "Both" => true,
        "Complete" => false,
        _ => return None,
    };
    let row = if proof["prior"].is_null() {
        String::new()
    } else {
        let earlier = proof["prior"].as_u64()?;
        if !both || earlier == 0 || earlier >= line {
            return None;
        }
        format!(" on L{line}")
    };
    let text = if both {
        format!("When {written}{row} finishes without returning early, {name} goes out of scope on both paths.")
    } else {
        format!("If {name} is bound and the condition finishes without returning early, {name} goes out of scope.")
    };
    if !written.contains("!(")
        || !written.ends_with(')')
        || written.len() > 42
        || line == 0
        || !local["id"]["projection"].as_array()?.is_empty()
        || !["body", "panel", "mark", "node"]
            .iter()
            .all(|&k| a[k] == b[k])
        || a["witness"] == b["witness"]
        || part(b)? != "Resource"
        || &b["phrase"]["MacroExit"]["proof"] != proof
        || !a["label"].is_null()
        || !b["label"].is_null()
        || a["explain"] != text
        || a["brief"] != text
        || b["explain"] != format!("Its {} is dropped.",drop_word(b,false))
        || b["brief"] != format!("{} dropped.",drop_word(b,true))
    {
        return None;
    }
    let point = |at: &str| format!("Point(At({at}))");
    let same = |p: &Value| p["body"] == a["body"] && p["panel"] == a["panel"];
    let mut starts = all
        .iter()
        .filter(|x| same(x) && x["fact"]["kind"] == "Store" && &x["fact"]["dest"] == local);
    let start = starts.next()?;
    let stored = &start["fact"]["stored"];
    if starts.next().is_some()
        || start["fact"]["origin"] != "OwnedString"
        || stored["read"] != binding
        || !stored["definitions"].as_array()?.is_empty()
        || stored["mode"] != "Move"
        || start["witness"] != point(binding)
    {
        return None;
    }
    let selected = if let Some(steps) = start["cue"]["All"].as_array() {
        &steps.last()?[2]["Enum"]
    } else {
        &start["cue"]["Enum"]
    };
    let input = &stored["input"];
    let [variant, field] = input["projection"].as_array()?.as_slice() else {
        return None;
    };
    if selected["choice"]["Variant"] != "Some"
        || selected["source"]["local"] != input["local"]
        || !selected["source"]["projection"].as_array()?.is_empty()
        || variant["downcast"] != 1
        || field["field"] != 0
    {
        return None;
    }
    let drops = all
        .iter()
        .filter(|x| same(x) && x["fact"]["kind"] == "Drop" && &x["fact"]["place"] == local)
        .collect::<Vec<_>>();
    if !(3..=4).contains(&drops.len())
        || drops.iter().any(|x| {
            let f = &x["fact"];
            f["decision"] != "Direct"
                || f["scope_resource"] != true
                || f["flag"] != false
                || f["temporary"] != false
                || !f["leg"].is_null()
                || !x["capture"].is_null()
                || !x["contrast"].is_null()
                || !x["both"].is_null()
                || !x["drop_regions"].as_array().is_some_and(Vec::is_empty)
        })
    {
        return None;
    }
    let early = drops
        .iter()
        .copied()
        .filter(|x| x["fact"]["exit"].is_array())
        .collect::<Vec<_>>();
    if early.len() == 2 {
        if early
            .iter()
            .any(|p| &p["phrase"]["MacroExit"]["proof"] != proof)
            || early[0]["phrase"]["MacroExit"]["part"] != "Early"
            || early[1]["phrase"]["MacroExit"]["part"] != "EarlyDrop"
        {
            return None;
        }
    } else if proof["prior"].is_number() {
        if early.len() != 1
            || start["phrase"]["MacroExit"]["part"] != "PriorStore"
            || early[0]["phrase"]["MacroExit"]["part"] != "LaterExit"
            || &early[0]["phrase"]["MacroExit"]["proof"] != proof
            || &start["phrase"]["MacroExit"]["proof"] != proof
        {
            return None;
        }
    } else if early.len() != 1 || !early[0]["phrase"].is_null() {
        return None;
    }
    if !proof["parameter"].is_null()
        && (early.len() != 2
            || early[0]["witness"] != early[1]["witness"]
            || all
                .iter()
                .filter(|p| {
                    same(p)
                        && &p["phrase"]["MacroExit"]["proof"] == proof
                        && p["phrase"]["MacroExit"]["part"] == "Parameter"
                })
                .count()
                != 1)
    {
        return None;
    }
    let extra: &[&str] = if proof["prior"].is_number() {
        &["PriorStore", "LaterExit", "LaterResult"]
    } else if early.len() == 2 {
        match proof["inputs"].as_array()?.len() {
            1 => &["GuardedInput", "GuardedResult"],
            2 => &[
                "FirstCopy",
                "FirstInput",
                "NextCopy",
                "NextInput",
                "FirstResult",
                "NextResult",
            ],
            _ => return None,
        }
    } else {
        &[]
    };
    if extra.iter().any(|&part| {
        all.iter()
            .filter(|p| {
                same(p)
                    && p["phrase"]["MacroExit"]["part"] == part
                    && &p["phrase"]["MacroExit"]["proof"] == proof
            })
            .count()
            != 1
    }) {
        return None;
    }
    let routes = proof["routes"].as_array()?;
    if !(3..=5).contains(&routes.len()) || both != (routes.len() == 3) {
        return None;
    }
    let mut used = vec![false; drops.len()];
    let mut splits = BTreeMap::new();
    for r in routes {
        let end = point(r["end"].as_str()?);
        let forks = r["forks"].as_array()?;
        let write = r["write"].as_str();
        let mut arms = vec![];
        for fork in forks {
            let t = fork["test"].as_str()?;
            let leg = fork["leg"].as_str()?;
            let op = fork["question"].as_str();
            let residual = fork["residual"].as_bool()?;
            if !leg.ends_with("[0]")
                || !t.starts_with("bb")
                || !leg.starts_with("bb")
                || (residual && (op.is_none() || Some(fork) != forks.last() || write.is_none()))
            {
                return None;
            }
            let (call, edges) = splits.entry(t).or_insert_with(|| (op, BTreeMap::new()));
            if *call != op || edges.insert(leg, residual).is_some_and(|v| v != residual) {
                return None;
            }
            arms.push(format!("{t} -> {leg}"));
        }
        let arm = arms.last()?;
        let mut matches = drops.iter().enumerate().filter(|(_, x)| {
            if x["witness"] != end {
                return false;
            }
            let exit = &x["fact"]["exit"];
            if let Some(at) = write {
                x["node"] == start["node"]
                    && x["arm"] == *arm
                    && exit.is_array()
                    && format!("bb{}[{}]", exit[0], exit[1]) == at
                    && (x["departure"] == at && x["early_exits"].is_null()
                        || x["early_exits"].as_array().is_some_and(|v| {
                            v.len() == 1 && v[0][0] == line && v[0][1] == true && v[0][2] == at
                        }) && forks.last().is_some_and(|f| f["residual"] == true))
            } else {
                x["node"] == a["node"]
                    && exit.is_null()
                    && x["early_exits"].is_null()
                    && (x["arm"] == *arm || !both && x["arm"].is_null())
                    && forks.iter().any(|f| f["question"].is_string())
            }
        });
        let (index, _) = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        used[index] = true;
    }
    if used.contains(&false)
        || splits.len() + 1 != routes.len()
        || splits.values().any(|(op, edges)| {
            edges.len() != 2 || edges.values().filter(|&&v| v).count() != usize::from(op.is_some())
        })
    {
        return None;
    }
    Some(2)
}

// The first pattern's reference is retired on the edge to the
// fallback, before its body. The two retirements are distinct dots.
// Tie every rail and the central hit area to the same retiring edge.
// The final test of a guard block can be several lines below the
// binding. Validate the limit against the two distinct retirements,
// before accepting it on the same dot as the failed one.
fn shared_guard_limit(n: Node<'_, '_>, r: &Value, all: &[Value]) -> Option<()> {
    let g = &r["guard_departure"];
    let (start, line, end) = (g["acquisition"].as_u64()?, g["line"].as_u64()?, g["shared_end"].as_u64()?);
    let (test, view) = (g["test"].as_str()?, g["view"].as_str()?);
    let (failure, success) = (g["failure"].as_str()?, g["success"].as_str()?);
    let no = g["no"].as_str()?;
    let fact = &r["fact"];
    let place = &fact["holder"];
    let name = place["name"].as_str()?;
    if start == 0 || start >= line || line >= end || g["negated"] != false
        || n.attribute("data-rv-line")?.parse::<u64>().ok()? != start
        || n.has_attribute("data-rv-line-end") || r["role"] != "dot"
        || !n.attribute("data-rv-event")?.split_whitespace().any(|e|e=="acquire")
        || fact["kind"] != "DirectLimit" || fact["limit"] != "Branch" || fact["exposed"] != false
        || place["ty"] != "MutRef" || !place["id"]["projection"].as_array()?.is_empty()
        || r["home"] != format!("Operand({test})")
        || r["witness"] != format!("Edge({test}, {no})") || r["arm"] != format!("{test} -> {no}")
    {return None}
    let column = all.iter().filter(|q| q["body"] == r["body"]
        && q["column_hash"] == r["column_hash"] && q["role"] == "dot");
    let dot = column.clone().filter(|q| q["node"] == r["node"] && q["mark"] == r["mark"]);
    if !dot.clone().any(|q|q["fact"]["kind"]=="Store" && q["fact"]["dest"]==*place)
        || !dot.clone().any(|q|{
            q["fact"]["kind"] == "Borrow" && q["fact"]["loan"]["source"] == *place
                && q["fact"]["loan"]["kind"] == "Shared"
                && q["fact"]["usage"]["Guard"]["binding"] == name
                && q["fact"]["loan"]["issue"] == view && q["witness"] == format!("Point(At({view}))")
        }) {return None}
    let mut ends = column.filter(|q|q["fact"]["kind"]=="StorageEnd" && q["fact"]["place"]==*place);
    let q = ends.next()?;
    if ends.next().is_some() || q["fact"]["initialized"]!=true || !q["arm"].is_null()
        || q["node"]==r["node"] || q["mark"]==r["mark"] || !q["guard_departure"].is_null()
        || !q["mark"].as_str()?.contains(&format!("@L{end}:dot:ref_go_out_of_scope"))
        || ![(failure,success),(success,failure)].into_iter().any(|(x,y)|
            q["witness"]==format!("Union([Point(At({x})), Point(At({y}))])"))
    {return None}
    let head = format!("If the guard fails on L{line}, ");
    let tail = format!("no more direct uses of the current reference in {name}.");
    (r["label"] == head && r["explain"] == format!("{head}there are {tail}")
        && r["brief"] == format!("{head}{tail}")).then_some(())
}

fn block_guard_limit(n: Node<'_, '_>, r: &Value, all: &[Value]) -> Option<()> {
    let g = &r["guard_departure"];
    let (start, line) = (g["acquisition"].as_u64()?, g["line"].as_u64()?);
    let (test, view) = (g["test"].as_str()?, g["view"].as_str()?);
    let (yes, no) = (g["yes"].as_str()?, g["no"].as_str()?);
    let end = n.attribute("data-rv-line")?.parse::<u64>().ok()?;
    let lane = n.attribute("data-rv-mark")?.split(';').find_map(|s| s.strip_prefix("g="))?;
    let fact = &r["fact"];
    let place = &fact["holder"];
    let name = place["name"].as_str()?;
    if start == 0 || start >= line || line >= end || g["negated"] != false
        || lane.rsplit('/').next()? != format!("{}.1", g["branch"].as_u64()?)
        || r["role"] != "dot" || n.attribute("data-rv-event")? != "ref_go_out_of_scope"
        || n.has_attribute("data-rv-line-end")
        || fact["kind"] != "DirectLimit" || fact["limit"] != "Branch" || fact["exposed"] != false
        || place["ty"] != "MutRef" || !place["id"]["projection"].as_array()?.is_empty()
        || r["home"] != format!("Operand({test})")
        || r["witness"] != format!("Edge({test}, {no})") || r["arm"] != format!("{test} -> {no}")
    {
        return None;
    }
    let column = all.iter().filter(|q| q["body"] == r["body"]
        && q["column_hash"] == r["column_hash"] && q["role"] == "dot");
    if !column.clone().any(|q| {
        q["fact"]["kind"] == "Borrow"
            && q["fact"]["loan"]["source"] == *place
            && q["fact"]["loan"]["kind"] == "Shared"
            && q["fact"]["usage"]["Guard"]["binding"] == name
            && q["fact"]["loan"]["issue"] == view
            && q["witness"] == format!("Point(At({view}))")
            && q["mark"].as_str().is_some_and(|s| s.contains(&format!("@L{start}:dot:")))
    }) {
        return None;
    }
    for (arm, key, same) in [(no, "failure", true), (yes, "success", false)] {
        let mut ends = column.clone().filter(|q| {
            q["fact"]["kind"] == "StorageEnd" && q["fact"]["place"] == *place
                && q["arm"] == format!("{test} -> {arm}")
        });
        let q = ends.next()?;
        if ends.next().is_some() || q["fact"]["initialized"] != true
            || q["witness"] != format!("Point(At({}))", g[key].as_str()?)
            || !q["guard_departure"].is_null()
            || !q["mark"].as_str()?.contains(&format!("@L{end}:dot:ref_go_out_of_scope"))
            || (q["node"] == r["node"]) != same || (q["mark"] == r["mark"]) != same
            || same && q["order"][1].as_u64()? <= r["order"][1].as_u64()?
        {
            return None;
        }
    }
    let head = format!("If the guard fails on L{line}, ");
    let tail = format!("no more direct uses of the current reference in {name}.");
    (r["label"] == head && r["explain"] == format!("{head}there are {tail}")
        && r["brief"] == format!("{head}{tail}")).then_some(())
}

fn guard_departure(n: Node<'_, '_>, r: &Value, all: &[Value]) -> Option<()> {
    let g = &r["guard_departure"];
    let (branch, line) = (g["branch"].as_u64()?, g["line"].as_u64()?);
    let hash = r["column_hash"].as_u64()?;
    let (yes, no) = (g["yes"].as_str()?, g["no"].as_str()?);
    let (failure, success) = (g["failure"].as_str()?, g["success"].as_str()?);
    let (test, view) = (g["test"].as_str()?, g["view"].as_str()?);
    if line == 0
        || yes == no
        || test == view
        || success == failure
        || failure == g["fallback"].as_str()?
        || g["negated"].as_bool().is_none()
        || !r["guard_exits"].is_null()
        || !r["scope_anchor"].is_null()
        || r["mark"].as_str()? != n.attribute("data-rv-id")?
        || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
    {
        return None;
    }
    if !g["shared_end"].is_null() {
        return shared_guard_limit(n, r, all);
    }
    if !g["acquisition"].is_null() {
        return block_guard_limit(n, r, all);
    }
    let mut by_column = all
        .iter()
        .filter(|q| q["body"] == r["body"] && q["column_hash"] == hash);
    let mut ends = by_column
        .clone()
        .filter(|q| q["fact"]["kind"] == "StorageEnd" && q["guard_departure"] == *g);
    let end = ends.next()?;
    let place = &end["fact"]["place"];
    let name = place["name"].as_str()?;
    if ends.next().is_some()
        || place["ty"] != "MutRef"
        || !place["id"]["projection"].as_array()?.is_empty()
        || end["fact"]["initialized"] != true
        || end["arm"] != format!("{test} -> {no}")
        || end["witness"] != format!("Point(At({failure}))")
        || !by_column.clone().any(|q| {
            q["fact"]["kind"] == "StorageEnd"
                && q["fact"]["place"] == *place
                && q["fact"]["initialized"] == true
                && q["witness"] == format!("Point(At({success}))")
                && q["arm"] == format!("{test} -> {yes}")
                && q["node"] != end["node"]
                && q["guard_departure"].is_null()
        })
        || !by_column.clone().any(|q| {
            q["fact"]["kind"] == "Borrow"
                && q["fact"]["loan"]["source"] == *place
                && q["fact"]["usage"]["Guard"]["binding"] == name
                && q["fact"]["loan"]["issue"] == view
                && q["witness"] == format!("Point(At({view}))")
                && q["mark"]
                    .as_str()
                    .is_some_and(|s| s.contains(&format!("@L{line}:dot:")))
        })
        || !by_column.clone().any(|q| {
            q["fact"]["kind"] == "DirectLimit"
                && q["fact"]["holder"] == *place
                && q["fact"]["limit"] == "Branch"
                && q["arm"] == format!("{test} -> {no}")
                && q["witness"] == format!("Edge({test}, {no})")
        })
        || !by_column.any(|q| {
            q["guard_departure"] == *g
                && q["role"] == "branch_line"
                && q["fact"]["kind"] == "Caption"
        })
    {
        return None;
    }
    let leg = format!("{branch}.1");
    let actual = n
        .attribute("data-rv-mark")?
        .split(';')
        .find_map(|s| s.strip_prefix("g="))?;
    if actual.rsplit('/').next()? != leg {
        return None;
    }
    if r["role"] == "branch_line" {
        let arm = &r["fact"]["label"]["Arm"];
        if r["fact"]["kind"] != "Caption"
            || arm["name"] != name
            || arm["subject"] != place["id"]
            || arm["hash"] != hash
            || arm["gray"] != false
            || arm["branch"] != branch
            || arm["index"] != 1
            || n.attribute("data-rv-leg")? != actual
            || n.attribute("data-rv-incoming")? != "true"
            || n.attribute("data-rv-rule")? != "fork_cell"
            || n.attribute("data-rv-line")?.parse::<u64>().ok()? != line
            || n.has_attribute("data-rv-line-end")
        {
            return None;
        }
    } else if r["role"] != "dot"
        || end != r
        || n.attribute("data-rv-line")?.parse::<u64>().ok()? <= line
    {
        return None;
    }
    let head = format!("If the guard fails on L{line}, ");
    (r["label"] == head
        && r["explain"] == format!("{head}{name} goes out of scope then.")
        && r["brief"] == format!("{head}{name} leaves scope then."))
    .then_some(())
}

// The break receipt combines alternative paths. Keep the named inputs,
// their individual moves and the common binding tied to one another,
// even when only one transfer had its own occurrence on the drawing.
fn break_receipt(lines: &[&Value], all: &[Value]) -> Option<()> {
    let [store, sources] = lines else { return None };
    let a = &sources["fact"]["alternatives"];
    let [left, right] = a["input"].as_array()?.as_slice() else {
        return None;
    };
    let [first, second] = a["moves"].as_array()?.as_slice() else {
        return None;
    };
    let moves = [first.as_str()?, second.as_str()?];
    let dest = &a["dest"];
    if store["fact"]["kind"] != "Store"
        || sources["fact"]["kind"] != "BreakInputs"
        || store["fact"]["dest"] != *dest
        || store["body"].as_u64()? != sources["body"].as_u64()?
        || store["witness"] != sources["witness"]
        || store["mark"] != sources["mark"]
        || !sources["label"].is_null()
        || first == second
        || left["id"] == right["id"]
        || left["name"] == right["name"]
        || a["expression"].as_u64()? == a["inner"].as_u64()?
    {
        return None;
    }
    let name = dest["name"].as_str()?;
    let some = a["some"].as_bool()?;
    let stores = a["stores"].as_array()?;
    let (subject, witness) = if some {
        let [site] = stores.as_slice() else {
            return None;
        };
        let agg = &store["fact"]["origin"]["Aggregate"];
        if agg["arity"] != 1
            || agg["form"]["Variant"]["name"] != "Some"
            || site == first
            || site == second
        {
            return None;
        }
        let subject = if a["string"].as_bool()? {
            format!("The String in {name}")
        } else {
            format!("The Some payload of {name}")
        };
        (subject, format!("Point(At({}))", site.as_str()?))
    } else {
        if stores.len() != 2 || !stores.contains(first) || !stores.contains(second) {
            return None;
        }
        (
            format!("The value for {name}"),
            format!("Union([Point(At({})), Point(At({}))])", moves[0], moves[1]),
        )
    };
    let words = format!(
        "{subject} comes from moving {} or {}.",
        left["name"].as_str()?,
        right["name"].as_str()?
    );
    if store["witness"] != witness || sources["explain"] != words || sources["brief"] != words {
        return None;
    }
    let mut seen = [false, false];
    let inputs = [left, right];
    for d in sources["fact"]["deliveries"].as_array()? {
        let origin = &d["origin"]["Binding"];
        let side = inputs.iter().position(|&input| input == &origin["place"])?;
        if d["source_side"] != false
            || d["mode"] != "Move"
            || origin["mode"] != "Move"
            || d["destination"]["Binding"]["root"] != dest["id"]
            || !stores.contains(&d["read"])
            || seen[side]
        {
            return None;
        }
        if some {
            let [def] = d["definitions"].as_array()?.as_slice() else {
                return None;
            };
            if def != moves[side] {
                return None;
            }
        } else if d["read"] != moves[side] || d["input"] != inputs[side]["id"] {
            return None;
        }
        seen[side] = true;
    }
    if !seen.contains(&true) {
        return None;
    }
    for (side, input) in inputs.into_iter().enumerate() {
        let point = format!("Point(At({}))", moves[side]);
        let cue = if side == 0 {
            "In the inner if branch, "
        } else {
            "In the inner else branch, "
        };
        for record in all.iter().filter(|r| {
            r["body"] == store["body"] && r["witness"] == point && r["fact"]["kind"] == "Consumed"
        }) {
            if record["fact"]["source"] != *input || record["label"] != cue {
                return None;
            }
        }
    }
    Some(())
}

// An owner can leave scope after a loan ends at the drop of
// another value. Both scope exits and the loan must belong to the
// same return. Check the order on the actual, folded target.
fn drop_order(end: &Value, tail: &Value, all: &[Value]) -> Option<()> {
    let s=&end["drop_sequence"];
    let loan=&end["fact"]["loan"];
    let source=&loan["source"];
    let owner=&s["owner"];
    let holder=&s["holder"];
    let who=holder["name"].as_str()?;
    let name=owner["name"].as_str()?;
    let (early,next,late)=(s["earlier"].as_str()?,s["next"].as_str()?,s["later"].as_str()?);
    let [bb,pos]=s["exit"].as_array()?.as_slice() else{return None};
    let exit=format!("bb{}[{}]",bb.as_u64()?,pos.as_u64()?);
    let drop=|r:&Value,place:&Value,at:&str| {
        let f=&r["fact"];
        f["kind"]=="Drop" && f["decision"]=="Direct" && f["scope_resource"]==true
            && f["flag"]==false && f["temporary"]==false && f["place"]==*place
            && f["exit"]==s["exit"] && r["body"]==end["body"]
            && r["arm"]==end["arm"] && r["cue"]==end["cue"]
            && r["witness"]==format!("Point(At({at}))")
    };
    let mut earlier=all.iter().filter(|r|drop(r,holder,early));
    let first=earlier.next()?;
    let [leave]=tail["early_exits"].as_array()?.as_slice() else {return None};
    let storage=s["storage_only"]==true;
    let later=if storage {
        let f=&tail["fact"];
        f["kind"]=="StorageEnd" && f["initialized"]==true && f["parameter"].is_null()
            && f["place"]==*owner && *source==*owner
            && tail["body"]==end["body"] && tail["arm"]==end["arm"] && tail["cue"]==end["cue"]
            && tail["scope_end"]==late && tail["witness"]==format!("Point(At({late}))")
            && next.strip_suffix("[0]").is_some_and(|b| late==format!("{b}[1]"))
    } else {
        s["storage_only"].is_null() && drop(tail,owner,late)
    };
    if earlier.next().is_some() || !later || end["fact"]["kind"]!="End"
        || end["fact"]["link"]["exit"]!=s["exit"] || first["node"]==end["node"]
        || first["early_exits"]!=tail["early_exits"] || first["label"]!=end["label"]
        || leave[1]!=false || leave[2]!=exit || tail["on_exit_row"]!=true
        || tail["early_exits"]!=end["early_exits"] || end["on_exit_row"]!=true
        || s!=&tail["drop_sequence"] || end["node"]!=tail["node"] || end["mark"]!=tail["mark"]
        || !end["scope_anchor"].is_null() || !tail["scope_anchor"].is_null()
        || end["route"].as_array()?.first()?!=&exit || end["route"].as_array()?.last()?!=early
        || end["witness"]!=format!("Edge({early}, {next})") || early==late || early==next
        || name==who || holder["id"]["local"]==owner["id"]["local"]
        || source["id"]["local"]!=owner["id"]["local"]
        || !owner["id"]["projection"].as_array()?.is_empty()
        || !holder["id"]["projection"].as_array()?.is_empty()
    {return None}
    let object=match source["id"]["projection"].as_array()?.as_slice(){
        []=>name.to_string(),[step] if step=="deref"=>format!("*{name}"),_=>return None,
    };
    let kind=match loan["kind"].as_str()?{"Shared"=>"immutable","Mutable"=>"mutable",_=>return None};
    let head=end["label"].as_str()?;
    let words=format!("{head}the {kind} borrow of {object} ends when {who} is dropped.");
    let ending=if storage {
        tail["explain"]==format!("Then {name} goes out of scope.")
            && tail["brief"]==format!("Then {name} leaves scope.")
    } else {
        tail["explain"]==format!("Then {name} goes out of scope. Its {} is dropped.",drop_word(tail,false))
            && tail["brief"]==format!("Then {name} goes out of scope. {} dropped.",drop_word(tail,true))
    };
    (source["name"]==object && !head.is_empty() && end["explain"]==words && end["brief"]==words
        && tail["label"]=="Then " && ending).then_some(())
}

// Reconstruct the two projections before accepting the pronoun on a
// Some payload. A sibling's constant is not evidence for this member.
fn option_member(lines: &[&Value]) -> Option<()> {
    let &[r, s] = lines else { return None };
    let f = &r["fact"];
    let item = &f["origin"]["Member"];
    let dest = &f["dest"];
    let name = dest["name"].as_str()?;
    let d = &s["fact"]["delivery"];
    let target = &d["destination"]["Binding"];
    let slot = &target["dest"];
    let [member] = dest["id"]["projection"].as_array()?.as_slice() else { return None };
    let [parent, variant, inside] = slot["id"]["projection"].as_array()?.as_slice() else { return None };
    let [field, some] = d["components"].as_array()?.as_slice() else { return None };
    let [store] = r["route"].as_array()?.as_slice() else { return None };
    let [read, write] = s["route"].as_array()?.as_slice() else { return None };
    let option = &some["Variant"];
    let index = item["operand"].as_u64()?;
    (r["phrase"] == "OptionMember" && s["phrase"] == "SomeConstant"
        && ["node", "mark", "body", "witness", "delivery"].iter().all(|&k| r[k] == s[k])
        && lines.iter().all(|a| a["arm"].is_null() && a["cue"].is_null())
        && store == write && read == &d["read"] && store == &r["delivery"] && read != store
        && f["kind"] == "Store" && item["constant"] == false
        && item["string"] == false && item["copied_from"].is_null()
        && member["field"] == index && member == parent
        && dest["components"].as_array()?.as_slice() == std::slice::from_ref(field)
        && target["root"]["local"] == dest["id"]["local"]
        && target["root"]["projection"].as_array()?.is_empty()
        && slot["id"]["local"] == dest["id"]["local"] && slot["components"] == d["components"]
        && variant["downcast"] == option["variant"] && inside["field"] == 0
        && option["variant_name"] == "Some" && option["arity"] == 1 && option["index"] == 0
        && s["fact"]["kind"] == "Handoff" && d["source_side"] == false && d["receipt"] == false
        && d["origin"] == "Constant" && d["operand"] == 0
        && r["explain"] == format!("{name} now holds a value of type Option.")
        && r["brief"] == r["explain"]
        && s["explain"] == "Its Some payload is the constant written here."
        && s["brief"] == "Its Some payload is a constant.").then_some(())
}

// Column disambiguation runs after the pattern loan group was sealed.
// Its one optional trailing note is a separate claim about the Store's
// exact binding. Require the original column certificate and location
// as well as the correct dot. Keep the loan grammar unchanged.
fn pattern_actions<'a, 'b>(
    lines: &'a [&'b Value],
    all: &[Value],
) -> Result<&'a [&'b Value], &'static str> {
    let Some((&note, actions)) = lines.split_last() else { return Ok(lines) };
    let d = &note["fact"]["label"]["Declaration"];
    if d.is_null() {
        return Ok(lines);
    }
    let wrong = "different pattern declaration";
    let start = actions.first().ok_or(wrong)?;
    let dest = &start["fact"]["dest"];
    let name = dest["name"].as_str().ok_or(wrong)?;
    let site = &d["site"];
    let mut at = format!("L{}", site["line"].as_u64().ok_or(wrong)?);
    if !site["column"].is_null() {
        write!(at, ":C{}", site["column"].as_u64().ok_or(wrong)?).unwrap();
    }
    let shared = note["scope_anchor"] == start["id"]
        && ["arm", "cue", "label", "brief_label"].iter().all(|&k| note[k] == start[k]);
    let plain = ["arm", "cue", "label", "brief_label", "scope_anchor"]
        .iter().all(|&k| note[k].is_null());
    if note["fact"]["kind"] != "Caption" || d["place"] != *dest
        || !d["alias"].is_null() || !d["hash"].is_u64() || site["inline"] != false
        || !(plain || shared)
        || ["body", "panel", "mark", "node", "role", "witness", "home", "view",
            "window", "order", "route", "context"].iter().any(|&k| note[k] != start[k])
        || ["phrase", "contrast", "both", "capture", "departure", "expansion"]
            .iter().any(|&k| !note[k].is_null())
        || note["explain"] != format!("{name} was declared on {at}.")
        || note["brief"] != format!("{name} from {at}.")
        || !all.iter().any(|r| {
            let header = &r["fact"]["label"]["Column"];
            r["role"] == "header" && r["node"] != note["node"]
                && r["body"] == note["body"] && r["panel"] == note["panel"]
                && r["fact"]["kind"] == "Caption" && header["bracket"] == false
                && header["hash"] == d["hash"] && header["place"] == *dest
                && header["declaration"] == *site
        })
    {
        return Err(wrong);
    }
    Ok(actions)
}

// Read the pair back from the submitted records. The two points
// must disagree only on the leg of the later switch. Keep the
// common first test tied to the actual store, mark, and both styles.
fn shared_pattern(first:&Value, next:&Value, p:&Value, all:&[Value]) -> Option<()> {
    let fact=&first["fact"];
    let place=&fact["place"];
    let name=place["name"].as_str()?;
    let subject=p["subject"].as_str()?;
    let variant=p["variant"].as_str()?;
    let test=p["test"].as_str()?;
    let split=p["split"].as_str()?;
    let bind=p["bind"].as_str()?;
    let [a,x]=first["cue"]["All"].as_array()?.as_slice() else {return None};
    let [b,y]=next["cue"]["All"].as_array()?.as_slice() else {return None};
    let initial=&a[2]["Enum"];
    let source=&initial["tested"];
    let edge=format!("{test} -> {}",a[1].as_str()?);
    if a!=b || test==split || a[0]!=test || source["split"]!=test || source["other"]!=split
        || source["place"]["name"]!=subject || initial["choice"]["Variant"]!=variant
        || source["mismatch"]!=false || x[1]==y[1]
        || x[2]["Enum"]["value"]==y[2]["Enum"]["value"]
        || x[2]["Enum"]["choice"]["Variant"]==y[2]["Enum"]["choice"]["Variant"]
        || fact["kind"]!="StorageEnd" || fact["initialized"]!=true || fact.get("parameter").is_some()
        || !place["id"]["projection"].as_array()?.is_empty()
        || first["witness"]==next["witness"] || first["id"]==next["id"]
        || !["body","panel","mark","node","fact"].iter().all(|&k|first[k]==next[k])
        || next["phrase"]!="FirstMatchEnd"
        || first["explain"]!=format!("When {subject} matches {variant},")
        || first["brief"]!=first["explain"]
        || next["explain"]!=format!("{name} goes out of scope.")
        || next["brief"]!=format!("{name} leaves scope.")
        || !all.iter().any(|v|v["body"]==first["body"] && v["fact"]["kind"]=="Store"
            && v["fact"]["dest"]==*place && v["witness"]==format!("Point(At({bind}))")
            && v["cue"]==a[2] && v["arm"]==edge) {
        return None
    }
    for (z,term) in [(first,x),(next,y)] {
        let later=&term[2]["Enum"];
        let tested=&later["tested"];
        if term[0]!=split || tested["split"]!=split || tested["other"]!=test
            || tested["place"]!=source["place"] || !later["choice"]["Variant"].is_string()
            || z["arm"]!=format!("{split} -> {}",term[1].as_str()?)
            || !z["witness"].as_str()?.starts_with("Point(At(")
            || z.get("early_exits").is_some()
            || !z["drop_regions"].as_array()?.is_empty()
            || !["label","capture","contrast","both","approach","expansion"].iter().all(|&k|z[k].is_null()) {
            return None
        }
    }
    Some(())
}

fn phrases(lines:&[&Value],all:&[Value])->Result<(),&'static str>{
    for (i,r) in lines.iter().enumerate() {
        if !r["drop_sequence"].is_null(){
            match r["fact"]["kind"].as_str() {
                Some("End")=>drop_order(r,lines.get(i+1).ok_or("missing later drop")?,all)
                    .ok_or("different destructor order")?,
                Some("Drop"|"StorageEnd") if i>0 && !lines[i-1]["drop_sequence"].is_null()
                    && lines[i-1]["fact"]["kind"]=="End"=>(),
                _=>return Err("missing prior release"),
            }
        }
        guard_binding_exits(r,all).ok_or("different guard binding ends")?;
        if !r["contrast"]["guard"].is_null() {
            let g=&r["contrast"]["guard"];
            let next=lines.get(i+1).ok_or("missing guard success")?;
            let link=&next["fact"]["label"]["GuardContinuation"];
            let arm=if g["arm"].as_u64().ok_or("missing guard index")?==0 {"first arm"} else {"arm"};
            let claim=format!("It continues into the {arm} if the guard succeeds.");
            let entry=g["entry"].as_str().ok_or("missing guard entry")?;
            if link["release"]!=r["id"] || link["issue"]!=r["fact"]["loan"]["issue"]
                || link["arm"]!=g["arm"] || next["body"]!=r["body"] || next["mark"]!=r["mark"]
                || next["node"]!=r["node"] || next["fact"]["kind"]!="Caption"
                || next["witness"]!=format!("Point(Before({entry}))")
                || next["explain"]!=claim || next["brief"]!=claim
            {return Err("different guard success")}
        }
        if !r["fact"]["label"]["GuardContinuation"].is_null()
            && (i==0 || lines[i-1]["contrast"]["guard"].is_null()) {
            return Err("missing guard release")
        }
        match_subject(r).ok_or("different match subject")?;
        outgoing_state(r).ok_or("different outgoing state")?;
        if (!r["capture_moved"].is_null() || !r["capture"].is_null()
            && matches!(r["fact"]["kind"].as_str(), Some("Move" | "Copy"))
            && r["fact"]["to"]["Call"].is_object()) && capture_transfer(r, all).is_none() {
            return Err("different capture transfer")
        }
        if (!r["overwrite"].is_null() || !r["reassignment"].is_null()) &&
            replacement(lines,i).is_none() {
            return Err("different replacement order")
        }
    }
    let mut i=0;
    while i<lines.len(){
        let r=lines[i];
        // A partial list is easily read as an exhaustive list.
        // Borrow restrictions and Copy values have separate rules.
        let f=&r["fact"];
        if (!r["simultaneous_loan"].is_null() || f["kind"] == "Access"
            && r["explain"].as_str().is_some_and(|s| s.contains("While both borrows last,")))
            && simultaneous_loan(r,all).is_none() {
            return Err("different simultaneous borrows")
        }
        if (!r["pattern_loan"].is_null() || (f["kind"]=="Access"
            && r["brief"].as_str().is_some_and(|s| s.contains(" mutably. No whole-"))))
            && pattern_loan(r,all).is_none() {
            return Err("different disjunctive borrow")
        }
        if !r["reborrow"].is_null() && bound_reborrow(r).is_none() {
            return Err("different bound reborrow")
        }
        if f["kind"]=="Access" && f["copy"]==false && !f["gap"].is_null() {
            for style in ["explain","brief"] {
                let line=r[style].as_str().ok_or("missing owner wording")?;
                if (line.contains("You can read") || line.contains("Read, ") ||
                    line.contains("Reads, ") || line.contains("Reads and ")) &&
                    (!line.contains("move") || !line.contains("change") ||
                      f["gap"]["movable"]!=true || f["gap"]["writable"]!=true) {
                    return Err("partial owner permission list")
                }
            }
        }
        if !r["consumed_call"].is_null() || !r["consumed_place"].is_null() {
            let mut peers = all.iter().filter(|q|
                q["fact"]["kind"] == "Move" && q["fact"]["source"] == f["source"] &&
                !q["delivery"].is_null() && ["arm","cue","witness","body","panel"].iter().all(|k| q[k] == r[k]));
            let q = peers.next().ok_or("missing move route")?;
            let to = &q["fact"]["to"];
            let call = &r["consumed_call"];
            if f["kind"] != "Consumed" || !f["recipient"].is_null() || f["replaced"] != false ||
                !f["macro_name"].is_null() || peers.next().is_some() ||
                if call.is_null() {
                    to["Place"] != r["consumed_place"] || !component_receipt(q,all)
                } else {
                    !r["consumed_place"].is_null() || to["Call"]["for_loop"] != false ||
                    to["Call"]["at"] != q["delivery"] ||
                    if call == "+" { q["addition"] != true || to["Call"]["callee"] != "add" }
                    else { to["Call"]["callee"] != *call }
                } {
                return Err("different move consuming source")
            }
        }
        if r["phrase"] == "TrueMove" {
            let &[x, y, a, b] = lines else { return Err("incomplete Result move") };
            let split = |z: &Value| -> Option<(String, String)> {
                let (u,v) = z["arm"].as_str()?.split_once(" -> ")?;
                Some((u.into(), v.into()))
            };
            let (test, yes) = split(x).ok_or("missing true edge")?;
            let (other, no) = split(y).ok_or("missing false edge")?;
            let owner = &x["result_owner"];
            let v = |p: &Value| p["fact"]["delivery"]["components"][0]["Variant"]["variant_name"].clone();
            if test != other || yes == no || owner["id"].is_null() ||
                x["cue"]["Boolean"]["tested"].is_null() ||
                x["cue"]["Boolean"]["tested"] != y["cue"]["Boolean"]["tested"] ||
                !matches!((v(x).as_str(), v(y).as_str()), (Some("Ok"), Some("Err")) | (Some("Err"), Some("Ok"))) ||
                a["fact"]["source"] != b["fact"]["source"] || y["phrase"] != "FalseMove" ||
                a["phrase"] != "Unavailable" || b["phrase"] != "EitherMove" ||
                ![(x,a,true), (y,b,false)].iter().all(|&(p,q,truth)| {
                    let d = &p["fact"]["delivery"];
                    let dest = &d["destination"]["Binding"];
                    let c = &q["fact"];
                    d["source_side"] == true && d["receipt"] == false && d["mode"] == "Move" &&
                    d["origin"]["Binding"]["mode"] == "Move" && d["origin"]["Binding"]["place"] == c["source"] &&
                    d["input"] == c["source"]["id"] && d["read"] == q["delivery"] &&
                    p["result_owner"] == *owner && dest["root"] == owner["id"] &&
                    d["components"] == dest["dest"]["components"] && d["components"].as_array().is_some_and(|s| s.len() == 1) &&
                    d["components"][0]["Variant"]["arity"] == 1 && d["components"][0]["Variant"]["index"] == 0 &&
                    c["kind"] == "Consumed" && c["mutable"] == false && c["replaced"] == false &&
                    c["recipient"].is_null() && c["macro_name"].is_null() && p["fact"]["kind"] == "Handoff" &&
                    p["body"] == x["body"] && p["cue"]["Boolean"]["value"] == truth &&
                    ["arm","cue","witness","body","node"].iter().all(|k| p[k] == q[k])
                }) {
                return Err("unrelated Result arms or consequences")
            }
            i += 4;
            continue
        }
        if r["fact"]["kind"]=="Shadow" &&
            (r["fact"]["prior"]["id"]["local"]==r["fact"]["dest"]["id"]["local"] ||
            !lines.iter().any(|a|a["fact"]["kind"]=="Store" && a["body"]==r["body"] &&
                a["witness"]==r["witness"] && a["fact"]["dest"]==r["fact"]["dest"])){
            return Err("shadow without fresh binding")
        }
        if (f["kind"]=="CopyBehavior" || f["kind"]=="ReferenceType") &&
            (!r["label"].is_null() || !r["scope_anchor"].is_null()) {
            return Err("conditional type classification")
        }
        if r["fact"]["kind"]=="CopyBehavior"{
            let f=&r["fact"];
            let src=if f["origin"]=="Store"{"dest"}else{"source"};
            if !lines.iter().any(|a|a["fact"]["kind"]==f["origin"] && a["fact"][src]==f["subject"] &&
                ["body","witness","arm","cue"].iter().all(|&k|a[k]==r[k])) ||
                f["origin"]!="Store" && (f["origin"]=="Copy")!=(f["copy"]==true){
                return Err("detached Copy explanation")
            }
        }
        if r["phrase"]=="NonCopyReason"{
            let q=*lines.get(i+1).ok_or("missing move after Copy reason")?;
            let f=&r["fact"];
            if q["phrase"]!="NonCopyMove" || q["fact"]["kind"]!="Consumed" ||
                f["kind"]!="CopyBehavior" || f["origin"]!="Consumed" || f["copy"]!=false ||
                q["fact"]["recipient"].is_null() || q["fact"]["replaced"]!=false ||
                !q["fact"]["macro_name"].is_null() || q["fact"]["source"]!=f["subject"] ||
                !q["arm"].is_null() || !["body","witness","arm","node"].iter().all(|&k|q[k]==r[k]){
                return Err("different transfer after Copy reason")
            }
            i+=2;
            continue
        }
        if let Some(src)=r["fact"]["label"]["Related"]["original"].as_u64(){
            let link = &r["fact"]["label"]["Related"];
            let position = src.checked_sub(all[0]["id"].as_u64().ok_or("missing first id")?)
                .ok_or("original outside panel")? as usize;
            let q = all.get(position).filter(|q| q["id"] == src).ok_or("missing original proof")?;
            if q["fact"]["kind"]=="Caption" || q["node"]==r["node"] || !r["phrase"].is_null() ||
                !["witness","body","route"].iter().all(|k|q[k] == r[k]) ||
                r["explain"] != link["explain"] || r["brief"] != link["brief"] {
                return Err("different linked occurrence")
            }
            if !link["component"].is_null() {
                let child = &link["component"][0];
                let place = &q["fact"]["place"];
                let name = child["name"].as_str().ok_or("missing field name")?;
                let root = place["name"].as_str().ok_or("missing owner")?;
                let path = q["label"].as_str().unwrap_or("");
                let path = if let Some(jump) = q["jump_dot"].as_array() {
                    let [at, what, lexical] = jump.as_slice() else { return Err("invalid jump dot") };
                    let kind = what.as_str().ok_or("missing exit kind")?;
                    if !matches!(kind, "continue" | "break") || !at.is_u64() || *at != q["owner_row"]
                        || !lexical.is_u64() || at == lexical
                    {
                        return Err("different owner exit");
                    }
                    if r["component_row"] == *at {
                        path.to_owned()
                    } else if r["component_row"] == *lexical {
                        let condition = match path {
                            "" | "On each pass, " | "On this path, " => String::new(),
                            s if s.starts_with("On each pass where ") => format!("when {}", &s["On each pass where ".len()..]),
                            s => format!("{}{}", s[..1].to_ascii_lowercase(), &s[1..]),
                        };
                        format!("On the {kind} at L{at}, {condition}")
                    } else {
                        return Err("component on different row");
                    }
                } else {
                    path.to_owned()
                };
                let fields = child["id"]["projection"].as_array().ok_or("missing fields")?;
                let prefix = place["id"]["projection"].as_array().ok_or("missing parent")?;
                if link["reason"] != "same scope end on a component" || r["role"] != "dot" ||
                    !matches!(q["fact"]["kind"].as_str(), Some("StorageEnd" | "Drop" | "CheckedUse")) ||
                    !q["scope_end"].is_string() || link["component"][1] != q["scope_end"] ||
                    child["id"]["local"] != place["id"]["local"] || fields.len() <= prefix.len() ||
                    !fields.starts_with(prefix) || fields.iter().any(|f| !f["field"].is_u64()) ||
                    !all.iter().any(|t| {
                        let header = &t["fact"]["label"]["Column"];
                        t["body"] == q["body"] && header["bracket"] == false &&
                            header["hash"] == r["column_hash"] && header["place"] == *child
                    }) || r["explain"] != format!("{path}{name} goes out of scope with {root}.") ||
                    r["brief"] != format!("{path}{name} leaves scope with {root}.") {
                    return Err("different component, parent or storage end")
                }
                i+=1;
                continue
            }
            if q["phrase"]["Coerced"].is_object() && r["role"]=="dot" {
                let t = all.get(position+1).ok_or("missing adjusted parameter")?;
                if t["node"] != q["node"] || t["body"] != q["body"] || t["phrase"]!="AsParameter" ||
                    !["explain","brief"].iter().all(|k|
                        Some(r[k].clone()) == q[k].as_str().zip(t[k].as_str())
                            .map(|(a,b)| Value::String(format!("{a} {b}")))) {
                    return Err("different adjusted parameter at dot")
                }
                i+=1;
                continue
            }
            if q["phrase"] == "BothSome" || q["phrase"] == "NoWhole" {
                let &[left, right] = lines else { return Err("missing paired move at join") };
                let original = |z: &Value| all.iter().find(|o|o["id"] == z["fact"]["label"]["Related"]["original"]);
                let x = original(left).ok_or("missing first move")?;
                let y = original(right).ok_or("missing second move")?;
                if x["node"] != y["node"] || x["node"] == r["node"] ||
                    x["phrase"] != "BothSome" || y["phrase"] != "NoWhole" ||
                    ["explain", "brief", "witness", "body", "route"].iter().any(|k| q[k] != r[k]) {
                    return Err("different original paired move")
                }
                i += 1;
                continue
            }
            if q["fact"]["kind"]=="Caption" || q["node"]==r["node"] ||
                (if q["standalone"].is_array(){
                    r["explain"]!=q["standalone"][0] || r["brief"]!=q["standalone"][1]
                }else{r["explain"]!=q["explain"] || r["brief"]!=q["brief"]}) ||
                ["witness","body","route"].iter().any(|&key|q[key]!=r[key]) ||
                (!q["phrase"].is_null() && q["fact"]["kind"]!="Activate" && q["fact"]["kind"]!="End"
                    && q["phrase"].get("Coerced").is_none() && q["phrase"].get("Input").is_none() && q["phrase"]!="Pointer"){
                return Err("different original occurrence")
            }
            i+=1;
            continue
        }
        if r["phrase"].is_null(){i+=1;continue}
        if let Some(p)=r["phrase"].get("SharedPattern") {
            let q=*lines.get(i+1).ok_or("missing repeated test at shared end")?;
            shared_pattern(r,q,p,all).ok_or("different pattern, binding or exit")?;
            i+=2;
            continue
        }
        if let Some(p)=r["phrase"].get("FirstMatch") {
            let q=*lines.get(i+1).ok_or("missing shared binding exit")?;
            let written=p["written"].as_str().ok_or("missing first match method")?;
            let call=p["call"].as_str().ok_or("missing first match receipt")?;
            let at=p["bind"].as_str().ok_or("missing first match binding")?;
            let steps=&r["cue"]["All"];
            let name=f["place"]["name"].as_str().ok_or("missing chain name")?;
            if !written.ends_with(".first()") || steps.as_array().map(Vec::len)!=Some(3)
                || steps[0][0]!=p["test"] || steps[0][2]["Enum"]["choice"]["Variant"]!="Some"
                || steps[1][2]["Comparison"]["value"]!=true || steps[2][2]["Enum"]["choice"]["Variant"]!="Some"
                || !q["cue"].is_null() || !q["arm"].is_null() || q["phrase"]!="FirstMatchEnd"
                || r["witness"]==q["witness"] || f["kind"]!="StorageEnd" || f["initialized"]!=true
                || f["place"]["ty"]!="SharedRef"
                || !["body","fact","panel","mark","node"].iter().all(|&k|q[k]==r[k])
                || ![r,q].iter().all(|x|x["witness"].as_str().is_some_and(|w|w.starts_with("Point(At("))
                    && x["label"].is_null() && x["capture"].is_null() && x["contrast"].is_null())
                || !all.iter().any(|v|v["body"]==r["body"] && v["fact"]["kind"]=="Store"
                    && v["fact"]["dest"]==f["place"] && v["witness"]==format!("Point(At({at}))")
                    && v["fact"]["stored"]["definitions"]==serde_json::json!([call]))
                || r["explain"]!=format!("When {written} returns Some,") || r["brief"]!=r["explain"]
                || q["explain"]!=format!("{name} goes out of scope.") || q["brief"]!=format!("{name} leaves scope.") {
                return Err("different first match or shared exit")
            }
            i+=2;
            continue
        }
        if r["phrase"].get("Scope").is_some() {
            scope_group(lines).ok_or("unmatched scope or field receipt")?;
            i+=1;
            continue
        }
        if r["phrase"]["GuardLoan"].is_object() {
            if i==0 || !lines.get(i+1).is_some_and(|q|guard_exits(lines[i-1],r,q).is_some()) {
                return Err("different guard loan or exits")
            }
            i+=2;
            continue
        }
        if r["phrase"] == "OptionMember" {
            option_member(lines).ok_or("different constant or recipient field")?;
            i += 2;
            continue
        }
        if r["phrase"]=="VectorReborrow" || r["phrase"]=="VectorPosition" {
            if !lines.get(i+1).is_some_and(|q|vector_loan(r,q)) {
                return Err("different vector element or reborrow")
            }
            if r["phrase"]=="VectorPosition" && (i != 1 || vector_reference(lines).is_none()) {
                return Err("different reference or vector position")
            }
            i+=2;
            continue
        }
        if r["phrase"]=="MethodResult"{
            let &[first,_]=lines else{return Err("missing method receiver")};
            let input=&first["fact"];
            let call=&input["to"]["Call"];
            let method=&f["mode"]["Method"];
            let before=first["route"].as_array().ok_or("missing method input")?;
            let route=r["route"].as_array().ok_or("missing method transfer")?;
            if i!=1 || input["kind"]!="Borrow" || f["kind"]!="Relay" ||
                call["argument"]!=1 || call["callee"]!=f["callee"] ||
                method["source"]!=input["loan"]["source"] || method["how"]!="ByValue" ||
                f["argument"]!=1 || first["input"]["receiver"]!=true || r["input"]["receiver"]!=true ||
                before.len()!=2 || !route.starts_with(before) ||
                ["body","arm","cue","label"].iter().any(|&k|first[k]!=r[k]){
                return Err("different borrowed receiver of method result")
            }
            i+=1;
            continue
        }
        if r["phrase"]=="PatternReference"{
            let lines = pattern_actions(lines, all)?;
            let &[start, last, end, ref rest @ ..]=lines else{return Err("missing pattern use")};
            let dest=&f["dest"];
            let h=&r["interval"];
            let through=&h["loan"];
            let format=&end["fact"]["loan"];
            let issue=through["issue"].as_str().ok_or("missing pattern reborrow")?;
            let read=format["issue"].as_str().ok_or("missing formatting borrow")?;
            let from=h["from"].as_str().ok_or("missing macro exit")?;
            let to=h["to"].as_str().ok_or("missing macro return")?;
            let mac=h["limit"]["Payload"]["mac"].as_str().ok_or("missing formatting macro")?;
            if i!=0 || start["role"]!="dot" || f["kind"]!="Store" || dest["ty"]!="SharedRef" ||
                !f["origin"].is_null() || !f["stored"].is_null() || h["issue"]!=issue ||
                r["witness"]!=format!("Point(At({issue}))") || through["receiver"]!=*dest ||
                !through["index"].is_null() || through["kind"]!="Shared" ||
                last["phrase"]["PatternUse"]["mac"]!=mac || last["fact"]["kind"]!="LastUse" ||
                last["fact"]["holder"]!=*dest || last["fact"]["definition"]!=issue ||
                issue==read || last["witness"]!=format!("Point(At({read}))") ||
                end["phrase"]!="PatternEnds" || end["fact"]["kind"]!="End" ||
                end["fact"]["returning"]["InMacro"]!=mac || end["expansion"]["mac"]!=mac ||
                end["expansion"]["effect"]!=from || !matches!(mac,"print"|"println"|"eprint"|"eprintln") ||
                end["witness"]!=format!("Edge({from}, {to})") || format["kind"]!="Shared" ||
                format["source"]!=*dest || !format["index"].is_u64() || through["region"]==format["region"] ||
                !all.iter().any(|q|q["fact"]["kind"]=="Borrow" && q["fact"]["formatting"]["mac"]==mac
                    && q["fact"]["loan"]==*format && q["fact"]["to"].is_null()
                    && ["body","arm","cue","witness"].iter().all(|&k|q[k]==last[k])) ||
                ["secondary","link","possible","purpose","guard_end","operand"].iter().any(|&k|!end["fact"][k].is_null()) ||
                lines.iter().any(|q|["body","mark","node","panel","arm","cue","label"].iter().any(|&k|q[k]!=r[k])
                    || ["contrast","both","capture"].iter().any(|&k|!q[k].is_null())) ||
                rest.iter().any(|q|q["fact"]["kind"]!="StorageEnd" || q["fact"]["place"]!=*dest) {
                return Err("different pattern reference or macro return")
            }
            i+=3;
            continue
        }
        if matches!(r["phrase"].as_str(),Some("TryExit"|"TryRead")){
            let other=if r["phrase"]=="TryExit"{"TryRead"}else{"TryExit"};
            let b=*lines.iter().find(|q|q["phrase"]==other && q["body"]==r["body"] &&
                q["fact"]["holder"]==r["fact"]["holder"]).ok_or("missing paired reborrow")?;
            let (duration,read)=if other=="TryRead"{(r,b)}else{(b,r)};
            let t=&duration["fact"]["boundary"]["ThroughTry"];
            let issue=t["reborrow"]["issue"].as_str().ok_or("missing try issue")?;
            if ![r,b].iter().all(|q|q["arm"].is_null() && q["label"].is_null()) ||
                read["fact"]["kind"]!="DirectLimit" || read["fact"]["limit"]!="Current" ||
                read["witness"]!=format!("Point(At({issue}))") ||
                !duration["witness"].as_str().is_some_and(|s|s.starts_with(&format!("Edge({issue}, "))){
                return Err("different direct use before ?")
            }
            if !t["carrier"].is_null(){
                let x=&t["carrier"][0];
                let at=t["continued"].as_str().ok_or("missing continued point")?;
                if !all.iter().any(|s| s["body"]==r["body"] && s["fact"]["dest"]==*x &&
                    s["fact"]["stored"]["source"]["Payload"]["split"]==t["split"] &&
                    s["fact"]["stored"]["source"]["Payload"]["leg"]==t["success"] &&
                    s["witness"]==format!("Point(At({at}))")) ||
                    !all.iter().any(|s| s["body"]==r["body"] && s["fact"]["kind"]=="End" &&
                        s["fact"]["loan"]==t["reborrow"] && s["cue"]["Enum"]["choice"]=="Continue"){
                    return Err("unmatched success carrier")
                }
            }
            i+=1;continue
        }
        if r["phrase"]["RepeatedInput"].is_object() {
            i+=repeated_input(&lines[i..],all).ok_or("different ordered inputs to the question operators")?;
            continue
        }
        if r["phrase"]["Condition"].is_object() {
            i+=condition_ends(&lines[i..],all).ok_or("different effects of the condition")?;
            continue
        }
        if r["phrase"]["MacroExit"].is_object() {
            i+=macro_exits(&lines[i..],all).ok_or("incomplete macro exits")?;
            continue
        }
        let expanded = &r["phrase"]["AfterInvocation"];
        let detail = &r["phrase"]["InInvocation"];
        if detail.is_object() {
            if all.iter().filter(|p|p["body"]==r["body"] && p["panel"]==r["panel"]
                && &p["phrase"]["AfterInvocation"]==detail).count()!=1 {
                return Err("missing normal completion of the invocation")
            }
            i+=1;continue
        }
        if expanded.is_object() {
            invocation_receipts(r,expanded,all).ok_or("unmatched expanded question")?;
        }
        let after = &r["phrase"]["ScopeAfterQuestion"];
        if r["phrase"]=="EitherScope" || after.is_object() || expanded.is_object() {
            let q=*lines.get(i+1).ok_or("missing other path at scope end")?;
            let arm=|x: &Value| x["arm"].as_str()?.split_once(" -> ")
                .map(|(split,leg)|(split.to_owned(),leg.to_owned()));
            let (x,a)=arm(r).ok_or("missing path to scope end")?;
            let (y,b)=arm(q).ok_or("missing other path to scope end")?;
            let same=["kind","place","decision","scope_resource","initialized"];
            if q["phrase"]!="EitherOutcome" || x!=y || a==b || q["witness"]==r["witness"] ||
                !["body","panel","mark","node"].iter().all(|&k|q[k]==r[k]) ||
                !same.iter().all(|&k|q["fact"][k]==r["fact"][k]) ||
                ![r,q].iter().all(|z|{
                    let f=&z["fact"];
                    z["label"].is_null() && z["capture"].is_null() && z["contrast"].is_null()
                        && z["both"].is_null() && z["drop_regions"].as_array().is_some_and(Vec::is_empty)
                        && z["witness"].as_str().is_some_and(|s|s.starts_with("Point(At("))
                        && (f["kind"]=="StorageEnd" && f["initialized"]==true && f["parameter"]!=true ||
                            f["kind"]=="Drop" && f["temporary"]==false && f["decision"]=="Direct" &&
                            f["flag"]==false && f["exit"].is_null() && f["leg"].is_null() &&
                            f["scope_resource"]==true)
                }){
                return Err("incompatible paths or outcomes at scope end")
            }
            if ["explain", "brief"].iter().any(|&style| {
                r[style].as_str().is_some_and(|s| s.starts_with("When ? succeeds, ")) != after.is_object()
            }) {
                return Err("wrong question qualifier at scope end")
            }
            if after.is_object() {
                let early = after["failure"].as_str().ok_or("missing residual scope end")?;
                let write = after["write"].as_str().ok_or("missing residual write")?;
                let mut matching = all.iter().filter(|e| {
                    let f = &e["fact"];
                    let exits = &e["early_exits"];
                    let arm = e["cue"]["All"].as_array().and_then(|parts| parts.last());
                    let residual = match arm {
                        Some(last) => {
                            let from = last[0].as_str().unwrap_or_default();
                            let to = last[1].as_str().unwrap_or_default();
                            last[2]["Enum"]["choice"] == "Residual" && e["arm"] == format!("{from} -> {to}")
                        }
                        None => e["cue"]["Enum"]["choice"] == "Residual" && e["arm"].is_string(),
                    };
                    residual && e["body"] == r["body"] && e["panel"] == r["panel"]
                        && same.iter().all(|&k| f[k] == r["fact"][k])
                        && e["witness"] == format!("Point(At({early}))")
                        && e["witness"] != r["witness"] && e["witness"] != q["witness"]
                        && exits.as_array().is_some_and(|v| v.len() == 1)
                        && exits[0][1] == true && exits[0][2] == write
                        && (f["kind"] == "StorageEnd" && f["parameter"] != true
                            || f["kind"] == "Drop" && f["temporary"] == false
                                && f["flag"] == false && f["exit"].is_array() && f["leg"].is_null()
                                && write == format!("bb{}[{}]", f["exit"][0], f["exit"][1]))
                });
                if matching.next().is_none() || matching.next().is_some() {
                    return Err("unmatched residual at scope end")
                }
            }
            i+=2;
            continue
        }
        if r["phrase"]=="CommonScope" {
            let q=*lines.get(i+1).ok_or("missing second scope end")?;
            if q["phrase"]!="CommonEmpty" || q["body"]!=r["body"] || q["witness"]==r["witness"]
                || q["fact"]["subject"]!=r["fact"]["subject"] || q["fact"]["place"]!=r["fact"]["place"] ||
                ![r,q].iter().all(|x|x["fact"]["kind"]=="NoPayload" && x["fact"]["checked"]==true &&
                    x["fact"]["variant"].is_null() && x["fact"]["known"].is_null() && x["fact"]["boxed"]==false &&
                    x["drop_regions"].as_array().is_some_and(|a|a.is_empty())){
                return Err("incompatible outcomes at common scope end")
            }
            i+=2;continue
        }
        if let Some(proof)=r["phrase"]["ArgumentPayload"].as_object() {
            let q=*lines.get(i.checked_sub(1).ok_or("missing preceding exit")?).ok_or("missing parameter")?;
            let end=proof.get("end").and_then(Value::as_str).ok_or("missing return point")?;
            let early=proof.get("earlier").and_then(Value::as_array).ok_or("missing return alternatives")?;
            let f=&r["fact"];
            if q["fact"]["kind"]!="StorageEnd" || q["fact"]["parameter"]!=true ||
                q["fact"]["initialized"]!=true || !q["phrase"].is_null() ||
                q["fact"]["place"]!=f["place"] || f["place"]["id"]!=f["subject"] ||
                !f["subject"]["projection"].as_array().is_some_and(Vec::is_empty) ||
                f["kind"]!="NoPayload" || f["known"]!=Value::Null || !f["variant"].is_null() ||
                f["boxed"]!=false || f["checked"]!=true || r["moved_string"]!=true ||
                !f["moves"].as_array().is_some_and(|xs|!xs.is_empty()) ||
                q["witness"]!=format!("Point(At({end}))") || q["witness"]==r["witness"] ||
                !r["witness"].as_str().is_some_and(|s|s.starts_with("Point(At(")) ||
                !["panel","node","mark","body"].iter().all(|&k|q[k]==r[k]) ||
                [r,q].iter().any(|p| !p["label"].is_null() || !p["arm"].is_null()
                    || !p["cue"].is_null() || !p["capture"].is_null() || !p["contrast"].is_null()
                    || !p["expansion"].is_null() || !p["departure"].is_null() ||
                    !p["approach"].is_null() || !p["both"].is_null() || !p["early_exits"].is_null()
                    || !p["drop_regions"].as_array().is_some_and(Vec::is_empty)) ||
                early.iter().enumerate().any(|(n,loc)| !loc.as_str().is_some_and(|s|s.starts_with("bb"))
                    || *loc==end || early[..n].contains(loc)) {
                return Err("different return or empty parameter")
            }
            let name=f["place"]["name"].as_str().ok_or("missing parameter name")?;
            let (long,short)=if early.is_empty() {
                ("Any String it held was moved out, so nothing is dropped.".to_owned(),
                    "No String left to drop.")
            }else{
                (format!("If the {} reaches the end without returning early, any String in {name} has moved out, so nothing is left to drop.",body_name(r)),
                    "Without an early return, no String is left to drop.")
            };
            if r["explain"]!=long || r["brief"]!=short {
                return Err("wrong condition for parameter payload")
            }
            i+=1;
            continue
        }
        if r["phrase"]=="EmptyParameter" {
            let q=*lines.get(i.checked_sub(1).ok_or("missing preceding parameter")?).ok_or("missing parameter end")?;
            if q["fact"]["kind"]!="StorageEnd" || q["fact"]["parameter"]!=true ||
                q["body"]!=r["body"] || q["fact"]["place"]!=r["fact"]["place"] ||
                [q,r].iter().any(|x|!x["label"].is_null() || !x["arm"].is_null()) ||
                r["fact"]["kind"]!="NoPayload" || r["fact"]["checked"]!=true ||
                r["fact"]["boxed"]!=false || !r["fact"]["known"].is_null() ||
                !r["fact"]["variant"].is_null() || r["fact"]["place"]["id"]!=r["fact"]["subject"] ||
                !r["drop_regions"].as_array().is_some_and(|v|v.is_empty()){
                return Err("different scope or payload for parameter")
            }
            i+=1;
            continue
        }
        if r["phrase"]=="EmptyArgument" {
            if r["fact"]["kind"]!="NoPayload" || r["moved_string"]!=true ||
                !r["drop_regions"].as_array().is_some_and(|a|a.is_empty()) ||
                !lines.iter().any(|s|s["body"]==r["body"] && s["arm"].is_null() &&
                    s["fact"]["parameter"]==true && s["fact"]["kind"]=="StorageEnd" &&
                    s["fact"]["place"]==r["fact"]["place"]){
                return Err("missing parameter exit for moved String")
            }
            i+=1;
            continue
        }
        if r["phrase"]=="StaticSource" {
            let q=*lines.get(i+1).ok_or("missing static receipt")?;
            let x=&q["fact"]["origin"]["StaticRead"];
            if q["phrase"]!="StaticReceipt" || r["fact"]["kind"]!="StaticCopy" || q["fact"]["kind"]!="Store" ||
                r["fact"]["dest"]!=q["fact"]["dest"] || ["body","witness","route","arm","cue"].iter().any(|&k|q[k]!=r[k]) ||
                ["address","source","item"].iter().any(|&k|r["fact"][k]!=x[k]){
                return Err("different static read")
            }
            i+=2;
            continue
        }
        if r["phrase"]=="PackedValue" {
            let q=*lines.get(i+1).ok_or("missing constructed argument")?;
            let a=&r["fact"];
            let b=&q["fact"];
            let packed=&a["mode"]["Packed"];
            let v=&packed["parts"][0]["Variant"];
            let route=r["route"].as_array().ok_or("missing construction route")?;
            let mut nested=a["callee"]=="Box::new" && a["receiver"]=="Box::new" && r["packed_type"]=="Box";
            if !r["boxed_fields"].is_null() {
                let origins = r["boxed_fields"].as_array().ok_or("missing sibling sources")?;
                let field = v["index"].as_u64().ok_or("missing variant field")? as usize;
                if !nested || v["arity"] != 2 || origins.len() != 2 || !origins.iter().all(Value::is_string)
                    || origins[0] == origins[1] || field > 1 || route.first() != Some(&origins[field])
                {
                    return Err("different boxed field")
                }
                nested = false;
            }
            if q["phrase"]["PackedArgument"]["nested"]!=nested || a["kind"]!="Relay" || b["kind"]!="Constructed" ||
                a["argument"]!=1 || b["passed"]["argument"]!=1 || a["passed"]!=b["slot"] || a["receiver"]!=b["passed"]["callee"] ||
                packed["how"]!="Move" || !packed["parts"].as_array().is_some_and(|xs|xs.len()==1) ||
                v["variant"]!=b["tag"] || v["arity"]!=b["fields"] || v["variant_name"]!=b["variant"] || b["tuple"]!=true ||
                route.len()!=3 || q["route"].as_array().map(Vec::as_slice)!=Some(&route[1..]) ||
                route[2]!=b["passed"]["at"] || ["body","arm","cue"].iter().any(|&k|r[k]!=q[k]){
                return Err("different constructor or recipient")
            }
            i+=2;
            continue
        }
        if r["phrase"] == "BothSome" || r["phrase"] == "NoWhole" {
            let &[x, y] = lines else { return Err("incomplete paired move") };
            let pair = x["fact"]["some_pair"].as_array().ok_or("missing pair pattern")?;
            if x["phrase"] != "BothSome" || y["phrase"] != "NoWhole" || pair.len() != 5 ||
                x["arm"].is_null() || x["cue"].is_null() || y["scope_anchor"] != x["id"] ||
                ["body", "arm", "cue", "route", "label"].iter().any(|k| x[k] != y[k]) ||
                x["fact"]["place"] != y["fact"]["place"] || x["label"] != "In the Some arm, " ||
                ![x, y].iter().enumerate().all(|(k, q)| {
                    let f = &q["fact"];
                    f["kind"] == "PartTaken" && f["some_pair"] == x["fact"]["some_pair"] &&
                    f["part"]["id"]["local"] == f["place"]["id"]["local"] &&
                    f["part"]["id"]["projection"] == serde_json::json!([{"downcast":1},{"field":0},{"field":k}]) &&
                    q["witness"] == format!("Point(At(bb{}[{}]))", pair[2], pair[k+3])
                }) {
                return Err("different pattern, owner, path or field")
            }
            i += 1;
            continue
        }
        if r["phrase"]=="FieldOwner"{
            let b=*lines.get(i+1).ok_or("missing receipt")?;
            let c=*lines.get(i+2).ok_or("missing field")?;
            let x=&b["fact"]["delivery"];
            let y=&c["fact"]["delivery"];
            if b["phrase"]!="FieldReceipt" || c["phrase"]!="FieldOrigin" ||
                b["destructuring"]!=true || c["destructuring"]!=true || r["fact"]["origin"]!="OwnedString" ||
                x["destination"]["Binding"]["dest"]!=r["fact"]["dest"] || x["origin"]!=y["origin"] ||
                x["mode"]!="Move" || y["mode"]!="Move" || x["destination"]!=y["destination"] ||
                x["source_side"]!=false || y["source_side"]!=true || y["extracted"]!=true ||
                x["origin"]["Projection"]["part"]["id"]!=y["input"] ||
                b["route"]!=c["route"] || b["witness"]!=r["witness"] || b["body"]!=r["body"] || c["body"]!=r["body"]{
                return Err("unmatched destructuring assignment")
            }
            i+=3;
            continue
        }
        if r["phrase"]=="OptionOwner"{
            let part=*lines.get(i+1).ok_or("missing payload")?;
            let dest=&part["fact"]["dest"];
            let item=&part["fact"]["stored"];
            let op=&item["source"]["Produced"];
            if r["fact"]["origin"]["Aggregate"]["form"]["Variant"]["name"]!="Some" ||
                part["phrase"]!="OptionValue" || part["witness"]!=r["witness"] || part["body"]!=r["body"] ||
                dest["components"][0]["Variant"]["option_string"]!=true ||
                part["fact"]["origin"]["Element"]["aggregate"]!=r["fact"]["dest"]["id"] ||
                item["mode"]!="Move" || !all.iter().any(|q|q["body"]==r["body"] && q["role"]=="arrow" &&
                    q["fact"]["kind"]=="Result" && q["fact"]["dest"]==*dest && q["fact"]["callee"]==op["callee"] &&
                    q["route"][0]==op["at"] && q["fact"]["via"]["Staged"]["source"]==item["input"]){
                return Err("unmatched enum receipt")
            }
            i+=2;
            continue
        }
        if r["phrase"]=="SourceLoan" || r["phrase"]["Coerced"].is_object(){
            let b=*lines.get(i+1).ok_or("missing coercion")?;
            let u=&r["fact"]["usage"]["Argument"];
            let route=r["route"].as_array().ok_or("missing loan route")?;
            let br=b["route"].as_array().ok_or("missing receiver route")?;
            let mode=&b["fact"]["mode"]["Reborrow"];
            if r["fact"]["kind"]!="Borrow" || b["fact"]["kind"]!="Relay" || b["body"]!=r["body"] ||
                r["fact"]["loan"]["kind"]!="Shared" || u["kind"]!="Shared" || mode["kind"]!="Shared" ||
                !u["passed"].is_object() || u["passed"]!=b["adjustment"]["input"] ||
                r["fact"]["loan"]["source"]!=mode["source"] || !br.starts_with(route) ||
                route.last()!=Some(&r["delivery"]) || !r["arm"].is_null() || !b["arm"].is_null(){
                return Err("different adjustment input")
            }
            if r["phrase"]=="SourceLoan"{
                let c=*lines.get(i+2).ok_or("missing second coercion")?;
                if c["phrase"]!="FinalCall" || c["body"]!=b["body"] || !c["arm"].is_null() ||
                    c["fact"]["mode"]["Lent"]["kind"]!="Shared" ||
                    c["adjustment"]["input"]!=b["fact"]["passed"] || c["route"][0]!=b["delivery"] ||
                    !c["input"]["name"].is_string() || b["phrase"]["Adapted"]["param"]!=c["input"]["name"]{
                    return Err("different adjustment output")
                }
                i+=3;
            }else{
                if b["phrase"]!="AsParameter" || b["adjustment"]["standard"]!=true ||
                    r["phrase"]["Coerced"]["callee"]!=b["fact"]["receiver"] || !b["input"]["name"].is_string(){
                    return Err("different parameter")
                }
                i+=2;
            }
            continue
        }
        if r["phrase"]=="LastDirect"{
            let b=*lines.get(i+1).ok_or("missing skipped arm")?;
            let c=*lines.get(i+2).ok_or("missing last read")?;
            let skip=b["witness"].as_str().ok_or("missing switch")?;
            let read=c["witness"].as_str().and_then(|s|s.strip_prefix("Point(At("))
                .and_then(|s|s.strip_suffix("))")).ok_or("missing read point")?;
            let union=r["witness"].as_str().ok_or("missing union")?;
            if r["fact"]["boundary"]!="Both" || r["fact"]["kind"]!="CallerBoundary" ||
                b["phrase"]!="BothPaths" || b["fact"]["limit"]!="Branch" ||
                c["fact"]["limit"]!="Current" || !union.starts_with(&format!("Union([{skip}, Edge({read}, ")) ||
                [b,c].iter().any(|x| x["fact"]["kind"]!="DirectLimit" || x["fact"]["exposed"]!=false ||
                    x["body"]!=r["body"] || x["fact"]["holder"]!=r["fact"]["holder"]){
                return Err("mismatched paths for last use")
            }
            if c["phrase"]=="ReturnCopy" && !all.iter().any(|q|
                q["fact"]["kind"]=="Copy" && q["fact"]["to"]=="Return" &&
                q["fact"]["source"]==r["fact"]["holder"] &&
                ["body","witness","arm","cue"].iter().all(|&key|q[key]==c[key])){
                return Err("missing return transfer")
            }
            i+=if c["phrase"]=="ReturnCopy"{3}else{2};
            continue
        }
        let same=|x:&Value| ["body","mark","panel","arm","cue","label","node"].iter().all(|&k|r[k]==x[k])
            && r["fact"]["loan"]==x["fact"]["loan"] && x["contrast"].is_null() && x["both"].is_null();
        let a=*lines.get(i+1).ok_or("missing activation")?;
        let mut count=2;
        if r["phrase"]=="Pointer"{
            let input=&a["pointer_input"];
            let issue=r["fact"]["loan"]["issue"].as_str().ok_or("missing pointer loan")?;
            let at=input["address"].as_str().ok_or("missing address")?;
            let after=input["after"].as_str().ok_or("missing address successor")?;
            if !same(a) || !same(r) || r["fact"]["kind"]!="Borrow" || a["fact"]["kind"]!="End" ||
                r["fact"]["loan"]["kind"]!="Shared" || !input["holder"].is_null() ||
                !matches!(input["argument"].as_u64(),Some(1|2)) || !input["callee"].is_string() ||
                !input["source"]["local"].is_u64() || !input["passed"]["local"].is_u64() ||
                !input["call"].is_string() || input["source"]==input["passed"] ||
                r["witness"]!=format!("Point(At({issue}))") || a["phrase"]!="Address" ||
                a["witness"]!=format!("Edge({at}, {after})") ||
                ["returning","secondary","link","possible","purpose","guard_end","operand"].iter().any(|&k|!a["fact"][k].is_null()){
                return Err("wrong raw argument or borrow interval")
            }
        }else if r["phrase"]["Input"].is_object(){
            let input=&r["phrase"]["Input"];
            let issue=r["fact"]["loan"]["issue"].as_str().ok_or("missing input loan")?;
            let call=input["activation"].as_str().ok_or("missing argument call")?;
            let after=input["after"].as_str().ok_or("missing return successor")?;
            if !same(a) || !same(r) || r["fact"]["kind"]!="Borrow" || a["fact"]["kind"]!="End" ||
                r["fact"]["loan"]["kind"]!="Mutable" || !input["reserve"].is_string() ||
                !input["loan"].is_u64() || input["loan"]==r["fact"]["loan"]["index"] ||
                !input["passed"]["local"].is_u64() || !input["callee"].is_string() ||
                r["witness"]!=format!("Point(At({issue}))") || a["phrase"]!="Finish" ||
                a["fact"]["returning"]["Named"]!=input["callee"] || a["witness"]!=format!("Edge({call}, {after})") ||
                ["secondary","link","possible","purpose","guard_end","operand"].iter().any(|&k|!a["fact"][k].is_null()){
                return Err("wrong mutable argument or return edge")
            }
        }else if !same(a) || !same(r) || r["fact"]["kind"]!="Reserve" || a["fact"]["kind"]!="Activate"
            || r["fact"]["loan"]["kind"]!="Mutable" || !r["fact"]["loan"]["issue"].is_string(){
            return Err("unmatched phases")
        }else if r["phrase"]=="UnnamedCall" || r["phrase"]=="Build"{
            let build=r["phrase"]=="Build";
            let (action,site)=if build{("DuringBuild","Aggregate")}else{("DuringCall","Call")};
            let aggregate=&r["fact"]["aggregate"];
            let issue=r["fact"]["loan"]["issue"].as_str().unwrap();
            if a["phrase"]!=action || a["fact"]["site"]!=site || !a["fact"]["method"].is_null()
                || r["fact"]["slice_coercion"]!=false || r["witness"]!=format!("Point(At({issue}))")
                || (if build{
                    !aggregate[1].is_u64() || !aggregate[0].as_str()
                        .is_some_and(|at|a["witness"]==format!("Point(At({at}))"))
                }else{!aggregate.is_null()}){
                return Err("wrong destination of mutable borrow")
            }
        }else if r["phrase"]=="Slice" || r["phrase"]["SliceFor"].is_object(){
            if a["phrase"]!="Coercion" || r["fact"]["slice_coercion"]!=true || !{
                let input=&a["fact"]["site"]["SliceInput"];
                a["fact"]["site"]=="Slice" && r["phrase"]=="Slice" || (input["at"].is_string() && input["callee"].is_string() &&
                    r["phrase"]["SliceFor"]["callee"]==input["callee"] &&
                    input["argument"].as_u64().is_some_and(|i|i>0))
            }{
                return Err("wrong coercion")
            }
        }else{
            let method=&a["fact"]["method"];
            let name=method["method"].as_str().ok_or("missing method")?;
            let call=if method["constant"].is_null(){name.to_string()}else{format!("{}({})",name,method["constant"])};
            let step=&a["phrase"]["Action"];
            if r["phrase"]["Subject"]["call"]!=call || step["direct"]!=(a["fact"]["site"]=="Direct")
                || !step["ending"].is_boolean(){return Err("wrong activation")}
            if step["ending"]==true{
                let e=*lines.get(i+2).ok_or("missing end")?;
                if !same(e) || e["fact"]["kind"]!="End" || e["phrase"]!="Finish" ||
                    e["fact"]["returning"]["Named"]!=name || e["witness"]!=a["witness"] ||
                    ["secondary","link","possible","purpose","guard_end","operand"].iter().any(|&k|!e["fact"][k].is_null()){
                    return Err("wrong return edge")
                }
                count=3;
            }
        }
        for style in ["explain","brief"]{
            if lines[i..i+count].iter().map(|x|x[style].as_str().map_or(26,|s|s.split_whitespace().count())).sum::<usize>()>25{
                return Err("combined sentence too long")
            }
        }
        i+=count;
    }
    Ok(())
}

// The two records must still describe exactly the straight return
// authorized by the HIR proof. The preceding iterator decision cannot
// stand in for the comparison that selected this return.
fn return_operand(lines: &[&Value], node: Node<'_, '_>) -> Option<()> {
    let [head, tail] = lines else { return None };
    let route = &tail["return_operand"];
    let test = route["test_row"].as_u64()?;
    let row = node.attribute("data-rv-line")?.parse::<u64>().ok()?;
    let [exit] = tail["early_exits"].as_array()?.as_slice() else { return None };
    let [item, condition] = tail["cue"]["All"].as_array()?.as_slice() else { return None };
    let [split, entry, copy, write, end] = ["split", "entry", "copy", "write", "end"]
        .map(|key| route[key].as_str());
    let (split, entry, copy, write, end) = (split?, entry?, copy?, write?, end?);
    let slot = &tail["fact"]["place"];
    (test < row && head["fact"]["kind"] == "Copy" && head["fact"]["source"] == *slot
        && head["fact"]["to"] == "Unspecified" && slot["ty"] == "Value"
        && slot["id"]["projection"].as_array()?.is_empty()
        && tail["fact"]["kind"] == "StorageEnd" && tail["fact"]["initialized"] == true
        && tail["fact"]["parameter"] != true && tail["jump_origin"].is_null()
        && tail["on_exit_row"] == true && exit[0] == row && exit[1] == false && exit[2] == write
        && item[2]["Enum"]["choice"]["Next"] == "Some"
        && condition[2]["Comparison"]["value"] == true
        && condition[0] == split && condition[1] == entry
        && tail["arm"] == format!("{split} -> {entry}")
        && head["witness"] == format!("Point(At({copy}))")
        && tail["witness"] == format!("Point(At({end}))")
        && copy != write && write != end && copy != end).then_some(())
}

// Recheck the identifying attributes even if the initial element was
// changed in the same way as the rendered one. The layout pass has
// the model-to-display row map. Here we can independently check the
// displayed interval in the id, and match the handle and its children.
fn interval_identity(n: Node<'_, '_>, row: &Value, state: &str) -> Option<()> {
    let key = n.attribute("data-rv-var")?;
    let id = n.attribute("data-rv-id")?;
    let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
    let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
    let label = n.attribute("data-rv-label").unwrap_or(key);
    let kind=n.attribute("data-rv-kind")?;
    let lane=n.attribute("data-rv-leg").unwrap_or("");
    if row["role"]!=kind || !matches!((kind,lane.is_empty()),("line",true)|("branch_line",false)) {
        return None;
    }
    let stem = format!("{key}@L{lo}-{hi}:{kind}:{state}");
    let tail = id.strip_prefix(&stem)?;
    if hi <= lo || row["mark"] != id || row["fact"]["place"]["name"] != label
        || n.attribute("data-rv-state")? != state || n.has_attribute("transform")
        || (!tail.is_empty() && tail.strip_prefix('#')?.parse::<usize>().ok()? < 2)
    {
        return None;
    }
    let body = row["body"].as_u64()?;
    let single=n.has_tag_name("g") && n.has_attribute("data-hash");
    let hit = |m: Node<'_, '_>| m.has_tag_name("path") &&
        m.attribute("style")==Some(if single {"fill:none;stroke:transparent;stroke-width:5px;pointer-events:stroke"}
            else {"fill:none;stroke:transparent;stroke-width:1.5px;pointer-events:stroke"}) &&
        m.attribute("d").is_some_and(|d|d.starts_with('M') && d.contains('L')) &&
        m.attributes().len()==2;
    let hash = match n.tag_name().name() {
        "g" if state=="revoked_privilege"=>{
            // The pointer area still includes the two outer edges.
            // Only the center line and the polygon carry a column.
            let mut parts=n.children().filter(|c|c.is_element());
            let (a,line)=(parts.next()?,parts.next()?);
            if !hit(a) || !line.has_tag_name("line") {return None}
            if single {
                if n.attribute("data-hash")!=line.attribute("data-hash") {return None}
            } else if !hit(parts.next()?) || !parts.next()?.has_tag_name("polygon") {return None}
            if parts.next().is_some(){return None}
            line.attribute("data-hash")?
        }
        "g"=>n.first_element_child()?.attribute("data-hash")?,
        "polygon" if kind=="branch_line"=>n.attribute("data-hash")?,
        "line" if kind=="line"=>n.attribute("data-hash")?,
        _=>return None,
    };
    hash.parse::<u64>().ok()?;
    let prefix = format!("k=stroke;b={body};h={hash};g={lane};r=");
    let token = n.attribute("data-rv-mark")?.strip_prefix(&prefix)?;
    let (a, token) = token.split_once(";e=")?;
    let (b, _) = token.split_once(";p=")?;
    if a.parse::<usize>().ok()? >= b.parse::<usize>().ok()?
        || n.children().filter(|t| t.is_element()).any(|t|
            !(state=="revoked_privilege" && hit(t)) &&
            (t.attribute("data-hash") != Some(hash) || t.has_attribute("transform")))
    {
        return None;
    }
    Some(())
}

// A stroke that is lent over some of its rows keeps its handle, and so does
// one that bends into another piece. Its paint is solid, lent, solid from top
// to bottom, in one piece. A piece above or below the lent rows is solid.
fn lent_part(n:Node<'_, '_>,row:&Value)->Option<()>{
    let line=|key|n.attribute(key)?.parse::<u64>().ok();
    let (lo,hi)=(line("data-rv-line")?,line("data-rv-line-end")?);
    let (from,to)=match row["field_borrows"]["part"].as_array().map(Vec::as_slice) {
        Some([from,to])=>(from.as_u64()?,to.as_u64()?),
        None=>(lo,hi),
        _=>return None,
    };
    let hash=n.attribute("data-hash").or_else(||n.children().find_map(|m|m.attribute("data-hash")))?;
    let own=|m:&Node<'_, '_>|m.has_tag_name("line") && m.attribute("data-hash")==Some(hash) && !m.has_attribute("data-rv-id");
    let inks:Vec<_>=if n.has_tag_name("g") {n.children().filter(own).collect()}
        else {n.next_siblings().skip(1).filter(|m|m.is_element()).take_while(own).collect()};
    let classes:Vec<_>=inks.iter().filter_map(|m|m.attribute("class")).collect();
    let single=n.attribute("data-rv-kind")==Some("line");
    let expected:Vec<_>=[(lo<from,"solid"),(true,"lent"),(to<hi,"solid")].into_iter().filter(|x|x.0).map(|x|x.1).collect();
    let fits=if single {classes==expected} else {
        matches!(classes.as_slice(),["lent"]|["solid","lent"]|["lent","solid"]|["solid","lent","solid"])
            || classes==["solid"] && (lo,hi)!=(from,to)
    };
    (n.attribute("data-rv-state")?=="full_privilege" && row["mark"]==n.attribute("data-rv-id")?
        && lo<=from && from<to && to<=hi && fits).then_some(())
}

fn projected_fields(n:Node<'_, '_>,row:&Value,all:&[Value])->Option<()>{
    let part=n.attribute("data-rv-state")==Some("full_privilege");
    if part {lent_part(n,row)?} else {interval_identity(n,row,"revoked_privilege")?}
    if !part {
    // The center of a bend is painted by the first side, with a
    // separate pointer target. Check the exact stroke and handle.
    let ink = if n.has_tag_name("polygon") {
        let id = n.attribute("data-rv-id")?;
        let parts = [format!("{id}/side1"), format!("{id}/line")];
        n.document().descendants().find(|m| m.attribute("data-rv-id").is_some_and(|m| parts.iter().any(|p| p == m))
            && m.attribute("data-rv-mark")==n.attribute("data-rv-mark")
            && m.attribute("data-rv-state")==Some("revoked_privilege"))?
    } else { n };
    let line=ink.children().find(|m|m.has_tag_name("line"))?;
    if !ink.has_tag_name("g") || line.attribute("class")?!="lent"
        || line.attribute("style")?!="pointer-events:none" || line.has_attribute("transform")
        || (ink!=n && (line.attribute("data-hash")!=n.attribute("data-hash") ||
            ink.attribute("data-hash")!=n.attribute("data-hash") ||
            ink.children().filter(|m|m.is_element()).count()!=2)) {return None}
    }
    let record=&row["field_borrows"];
    let f=&row["fact"];
    let root=&f["place"];
    let name=root["name"].as_str()?;
    let fields=record["loans"].as_array()?;
    if let Some(lines)=record["lines"].as_array() {
        let from=match lines.as_slice() {
            [line]=>format!("the mutable reborrow from L{}",line.as_u64()?),
            [_,..]=>format!("a mutable reborrow through {name}"),
            []=>return None,
        };
        let said=format!("While {from} lasts, you can’t use {name} as a whole.");
        return (fields.is_empty() && matches!(row["role"].as_str()?,"line"|"branch_line")
            && f["kind"]=="Access" && f["access"]=="ReferenceSlot" && root["ty"]=="MutRef"
            && root["id"]["projection"].as_array()?.is_empty()
            && record["cuts"].as_array()?.iter().any(|q|q.is_string())
            && (part || n.attribute("data-rv-mark")?.ends_with(";p=own.00110"))
            && row["explain"]==format!("{name} holds a mutable reference here. {said}")
            && row["brief"]==said).then_some(());
    }
    let permission=if fields.iter().any(|l|l["kind"]=="Shared") {"own.01110"} else {"own.00110"};
    if !part && n.attribute("data-rv-mark")?.rsplit_once(";p=")?.1!=permission {return None}
    let points=record["cuts"].as_array()?;
    if !matches!(row["role"].as_str()?, "line" | "branch_line") || f["kind"]!="Access" || f["access"]!="ReferenceSlot"
        || root["ty"]!="MutRef" || !root["id"]["projection"].as_array()?.is_empty()
        || points.is_empty() || points.iter().any(|q|!q.is_string())
        || !(1..=2).contains(&fields.len()) || fields[0]["kind"]!="Mutable" {
        return None
    }
    let mut items=Vec::new();
    let mut captures=record.get("captures").map(|v|v.as_array().cloned()).unwrap_or_else(||Some(Vec::new()))?;
    for field in fields {
        let source=&field["source"];
        let original = if let Some(i) = captures.iter().position(|q|q[0]["index"]==field["index"]) {
            let q=captures.remove(i);
            let slot=&q[1]["Environment"];
            if q.as_array()?.len()!=2 || q[0]["kind"]!="Unique" || field["kind"]!="Mutable"
                || q[0]["source"]!=*source || q[0]["region"]!=field["region"] || q[0]["issue"]!=field["issue"]
                || !slot["aggregate"].is_string() || !slot["owner"].is_number()
                || !slot["field"].is_number() || !slot["kind"].is_string()
            {return None}
            Some(q[0].clone())
        } else {None};
        let label=source["name"].as_str()?;
        let (member,through)=source["id"]["projection"].as_array()?.split_last()?;
        if !field["index"].is_number() || !field["region"].is_number() || !field["issue"].is_string()
            || source["id"]["local"]!=root["id"]["local"] || !member["field"].is_number()
            || through.is_empty() || !through.iter().all(|op|op=="deref")
            || !label.strip_prefix(name)?.starts_with('.') || items.contains(&label)
            || !matches!(field["kind"].as_str()?, "Mutable"|"Shared")
            || all.iter().any(|q|{
                let loan=&q["fact"]["loan"];
                q["body"]==row["body"] && q["fact"]["kind"]=="Borrow" && loan["index"]==field["index"]
                    && (loan["issue"]!=field["issue"] || loan["kind"]!=original.as_ref().unwrap_or(field)["kind"]
                        || loan["source"]!=*source || loan["region"]!=field["region"])
            }){return None}
        items.push(label);
    }
    if !captures.is_empty(){return None}
    let a=items[0];
    let (explain,brief)=match items.get(1) {
        None=>(format!("While {a} is mutably borrowed, you can’t use {a} through {name} or borrow the whole target."),
               format!("Mutable borrow of {a}. No use of {a} through {name} or borrow of the whole target.")),
        Some(b) if fields[1]["kind"]=="Shared"=>(
            format!("Through {name}, you can’t use mutably borrowed {a}, assign to immutably borrowed {b} or borrow the whole target."),
            format!("Through {name}, no use of mutably borrowed {a}, assignment to immutably borrowed {b} or borrow of the whole target.")),
        Some(b)=>(format!("While {a} and {b} are mutably borrowed, you can’t use either through {name} or borrow the whole target."),
            format!("Mutable borrows of {a} and {b}. No use of either through {name} or borrow of the whole target."))
    };
    (row["explain"]==format!("{name} holds a mutable reference here. {explain}")
        && row["brief"]==format!("{name} holds a mutable reference. {brief}")).then_some(())
}

fn checked_return_stroke(n: Node<'_, '_>,r:&Value)->Option<()>{
    let f=&r["fact"];
    interval_identity(n,r,"full_privilege")?;
    let contact=&f["access"]["Contact"];
    let method=&r["completed_method"];
    let column=f["place"]["name"].as_str()?;
    let hi=r["owner_after_call"].as_str()?;
    let after=method["normal"].as_str()?;
    let name=method["method"].as_str()?;
    let line=contact["line"].as_u64()?;
    if n.tag_name().name()!="g" || r["role"]!="line" || f["kind"]!="Access" || !contact["loan"].is_number()
        || contact["mutable"]!=true || contact["target"]!=f["place"] || f["place"]["ty"]!="Value"
        || !f["place"]["id"]["projection"].as_array()?.is_empty()
        || !r["explain"].as_str()?.starts_with(&format!("L{line}’s {name} has returned, ending its mutable borrow of {column}."))
        || r["brief"]!=format!("{name} returned. L{line}’s mutable borrow of {column} ended.")
        || !after.ends_with("[0]") || hi.split_once('[')?.0!=after.split_once('[')?.0
        || method["call"]==after || n.attribute("data-rv-state")?!="full_privilege"
        || !n.attribute("data-rv-id")?.contains(":line:full_privilege")
        || !n.attribute("data-rv-mark")?.ends_with(";p=own.000n0") {return None}
    let mut children=n.children().filter(|x|x.is_element());
    let rail=children.next()?;
    let hit=children.next()?;
    if children.next().is_some() || rail.tag_name().name()!="line" || hit.tag_name().name()!="polygon"
        || rail.attribute("data-hash")?!=hit.attribute("data-hash")?
        || rail.attribute("class")?!="solid" || rail.has_attribute("transform") || hit.has_attribute("transform")
        || !rail.attribute("style")?.split(';').any(|x|x.trim()=="stroke-dasharray: none")
        || !hit.attribute("style")?.split(';').any(|x|x.trim()=="pointer-events:fill")
        || rail.attribute("x1")?!=rail.attribute("x2")?{return None}
    let x=rail.attribute("x1")?.parse::<f64>().ok()?;
    let y=rail.attribute("y1")?.parse::<f64>().ok()?;
    let z=rail.attribute("y2")?.parse::<f64>().ok()?;
    let mut corners=hit.attribute("points")?.split_whitespace();
    for (cx,cy) in [(x-1.75,y),(x-1.75,z),(x+1.75,z),(x+1.75,y)]{
        let (a,b)=corners.next()?.split_once(',')?;
        if a.parse::<f64>().ok()?!=cx || b.parse::<f64>().ok()?!=cy{return None}
    }
    (x.is_finite() && y<z && corners.next().is_none()).then_some(())
}

// The copied switch operand, its polarity and the successful question
// belong to one body. Check the independent copy and paired scope records.
fn guarded_move(r: &Value, all: &[Value]) -> Option<()> {
    fn coordinates(s: &str) -> Option<(usize,usize)> {
        let (block,index)=s.strip_prefix("bb")?.strip_suffix(']')?.split_once('[')?;
        Some((block.parse().ok()?,index.parse().ok()?))
    }
    let q=&r["guarded_move"];
    let condition=&q["condition"];
    let [gate]=condition["tests"].as_array()?.as_slice() else {return None};
    let question=gate["question"]["written"].as_str()?;
    let tested=&q["tested"];
    let name=tested["name"].as_str()?;
    let value=q["value"].as_bool()?;
    let split=q["split"].as_str()?;
    let taken=q["taken"].as_str()?;
    let copied=q["copied"].as_str()?;
    let (block,index)=coordinates(split)?;
    let move_block=coordinates(r["delivery"].as_str()?)?.0;
    let word=format!("When {question} is true and {name} is {value}, ");
    if r["fact"]["kind"]!="Consumed" || !r["cue"].is_null() || !r["phrase"].is_null()
        || r["arm"]!=format!("{split} -> {taken}")
        || q["question"]!=question || !question.ends_with('?') || gate["no"]==gate["yes"]
        || coordinates(gate["yes"].as_str()?)? != (block,0)
        || coordinates(copied)? != (block,index.checked_sub(1)?)
        || coordinates(taken)? != (move_block,0) || block==move_block
        || r["label"]!=word || !r["explain"].as_str()?.starts_with(&word)
        || !r["brief"].as_str()?.starts_with(&word) {
        return None;
    }
    let same = |x: &Value| x["body"]==r["body"] && x["panel"]==r["panel"];
    let source=&r["fact"]["source"];
    let copied_at=format!("Point(At({copied}))");
    let accepted=format!("Point(At({}))",condition["accepted"].as_str()?);
    let copies=all.iter().filter(|x|same(x) && x["witness"]==copied_at
        && x["fact"]["kind"]=="Copy" && &x["fact"]["source"]==tested).count();
    let ends=all.iter().filter(|x|same(x) && x["witness"]==accepted
        && x["fact"]["kind"]=="Drop" && x["fact"]["flag"]==true
        && &x["fact"]["place"]==source && x["phrase"]["Condition"]["outcome"]=="Positive"
        && &x["phrase"]["Condition"]["condition"]==condition).count();
    (copies==1 && ends==1).then_some(())
}

fn match_write(n: Node<'_, '_>, r: &Value) -> Option<()> {
    let [open,close]=r["match_write"].as_array()?.as_slice() else {return None};
    let store=r["delivery"].as_str()?;
    let fact=&r["fact"];
    let root=match fact["kind"].as_str()? {
        "Store"=>&fact["dest"]["id"],
        "Handoff"=>&fact["delivery"]["destination"]["Binding"]["root"],
        _=>return None,
    };
    let local=root["local"].as_u64()?;
    let (effect,closing)=match root["projection"].as_array()?.as_slice() {
        [] => (format!("Init@{store}/_{local}"), "branch_join"),
        [step] if step=="deref" => (format!("Init@{store}/(*_{local})"), "write_through_ref"),
        _ => return None,
    };
    let events=n.attribute("data-rv-event")?.split_whitespace().collect::<Vec<_>>();
    (open.as_u64()? < close.as_u64()?
        && close.as_u64()? == n.attribute("data-rv-line")?.parse::<u64>().ok()?
        && n.attribute("data-rv-kind")? == "dot" && r["role"]=="dot"
        && events.contains(&closing) && events.contains(&"acquire")
        && r["home"] == format!("Operand({store})")
        && r["witness"] == format!("Point(At({store}))")
        && r["route"].as_array()?.last()? == store
        && n.attribute("data-rv-effect")?.split_whitespace().filter(|s|*s==effect).count()==1).then_some(())
}

fn bound_exit(n: Node<'_, '_>, r: &Value) -> Option<()> {
    let b = &r["bound_exit"];
    let f = &r["fact"];
    let body = r["body"].as_u64()?;
    let sites = n.attribute("data-rv-site")?;
    let carries = |site:u64| {
        let tag = format!("{body}:{site}");
        sites.split_whitespace().filter(|&id| id == tag).count() == 1
    };
    let site=b["site"].as_u64()?;
    if !carries(site) || r["home"] != format!("DotEffect(SiteId({site}))")
        || b["anchor"].as_str()? != r["delivery"].as_str()? {
        return None
    }
    let events = n.attribute("data-rv-event")?.split_whitespace().collect::<Vec<_>>();
    if !matches!(events.as_slice(), ["exit_path_scope_end"]
        | ["duplicate", "exit_path_scope_end"] | ["exit_path_scope_end", "duplicate"])
        || n.attribute("data-rv-kind")? != "dot" || r["role"] != "dot"
        || b["line"].as_u64()? != n.attribute("data-rv-line")?.parse::<u64>().ok()?
        || f["kind"] != "StorageEnd" || !f["initialized"].is_null()
        || b["parameter"].as_bool()? != (f["parameter"] == true)
        || !r["cue"].is_null() || !r["label"].is_null()
        || b["departure"].as_str()? != r["departure"].as_str()?
        || b["end"].as_str()? == b["departure"].as_str()?
        || r["witness"].as_str()? != format!("Point(At({}))", r["delivery"].as_str()?)
        || !r["home"].as_str()?.starts_with("DotEffect(") {
        return None;
    }
    let cause = match (b["kind"].as_str()?, &b["trigger"]) {
        ("Question", Value::Null) => "?",
        ("Question", Value::String(s)) if s.len() > 1 && s.ends_with('?') => s,
        ("Return", Value::Null) => "return",
        ("Break", Value::Null) if b["parameter"] == false => "break",
        ("Continue", Value::Null) if b["parameter"] == false => "continue",
        _ => return None,
    };
    let who = f["place"]["name"].as_str()?;
    let first=b["departure"].as_str()?;
    let words = if let Some(next)=b.get("other") {
        let second=next["departure"].as_str()?;
        let id=next["site"].as_u64()?;
        if next.get("other").is_some() || next["kind"] != b["kind"]
            || next["parameter"] != b["parameter"] || next["line"] != b["line"]
            || next["end"].as_str()? != b["end"].as_str()?
            || next["anchor"].as_str()? == b["anchor"].as_str()?
            || second == first || second == next["end"].as_str()? || id == site || !carries(id)
            || r["context"] != format!("[At({first}), At({second})]") {
            return None;
        }
        match (b["kind"].as_str()?, &next["trigger"]) {
            ("Question",Value::String(name)) if cause.len()>1 && name.len()>1
                && name.ends_with('?') && name != cause =>
                format!("When {cause} or {name} takes the early exit, {who} goes out of scope."),
            ("Return",Value::Null) => format!("On either return, {who} goes out of scope."),
            _ => return None,
        }
    } else if r["context"] != format!("[At({first})]") {
        return None;
    } else if cause.ends_with('?') {
        format!("When {cause} takes the early exit, {who} goes out of scope.")
    } else {
        format!("On this {cause}, {who} goes out of scope.")
    };
    (r["explain"] == words && r["brief"] == words).then_some(())
}

pub(super) fn audit(
    old: &Document<'_>,
    new: &str,
    approved: &[Value],
    submitted: &[Value],
) -> Result<(), &'static str> {
    let failed = rejections(old, new, approved, submitted)?;
    failed.values().next().map_or(Ok(()), |&reason| Err(reason))
}

// A broken correspondence between documents cannot be localized. With
// that correspondence intact, identify every failing *element*, never
// just a mark name (which two physical occurrences may share). The
// caller must serialize and audit the surviving proofs from scratch.
pub(super) fn rejections(
    old: &Document<'_>,
    new: &str,
    approved: &[Value],
    submitted: &[Value],
) -> Result<BTreeMap<usize, &'static str>, &'static str> {
    if approved.len() != submitted.len() {
        return Err("changed proof record");
    }
    let doc = Document::parse(new).map_err(|_| "invalid V2 XML")?;
    let mut before = old.descendants().filter(|n| n.is_element());
    let mut marks = BTreeMap::<usize, Vec<_>>::new();
    let mut failed = BTreeMap::new();
    for (r, sent) in approved.iter().zip(submitted) {
        let node = r["node"].as_u64().ok_or("no node")? as usize;
        if r != sent {
            if ["id", "node", "panel"].iter().any(|&key| r[key] != sent[key]) {
                return Err("changed proof record");
            }
            failed.insert(node, "changed proof record");
        }
        marks.entry(node).or_default().push(r);
    }
    for (i, n) in doc.descendants().filter(|n| n.is_element()).enumerate() {
        let orig = before.next().ok_or("extra element")?;
        if orig.tag_name() != n.tag_name() || identity(orig) != identity(n) {
            return Err("changed attachment");
        }
        if PRIVATE.iter().any(|a| n.has_attribute(*a)) {
            return Err("private attribute survived");
        }
        let Some(lines) = marks.remove(&i) else {
            if highlights(n) {
                return Err("incorrect function hover target");
            }
            if trigger(n) || [TEXT, BRIEF, IDS, BEFORE].iter().any(|a| n.has_attribute(*a)) {
                return Err("unauthorized tooltip");
            }
            continue;
        };
        if let Err(reason) = check_mark(n, orig, lines, approved) {
            failed.entry(i).or_insert(reason);
        }
    }
    if before.next().is_some() || !marks.is_empty() {
        return Err("missing element");
    }
    Ok(failed)
}

fn trigger(n: Node<'_, '_>) -> bool {
    n.attribute("class")
        .is_some_and(|c| c.split_whitespace().any(|v| v == "tooltip-trigger"))
}

fn highlights(n: Node<'_, '_>) -> bool {
    n.attribute("class")
        .is_some_and(|c| c.split_whitespace().any(|v| v == "fn-trigger"))
}

fn check_mark(
    n: Node<'_, '_>,
    orig: Node<'_, '_>,
    lines: Vec<&Value>,
    approved: &[Value],
) -> Result<(), &'static str> {
    if highlights(n) != highlights(orig) {
        return Err("incorrect function hover target");
    }
    if (trigger(n)||highlights(n)) && (!trigger(n) || [TEXT,BRIEF].iter().any(|a|n.attribute(*a).is_none_or(|s|s.trim().is_empty()))){
        return Err("active hover without both styles")
    }
    if trigger(orig) != trigger(n) {
        return Err("lost tooltip trigger");
    }
    let mut ids = String::new();
    let (mut explain, mut brief) = (String::new(), String::new());
    if lines.iter().any(|r| r["fact"]["kind"] == "BreakInputs") {
        break_receipt(&lines, approved).ok_or("wrong alternative break inputs")?;
    }
    phrases(&lines,approved)?;
    for r in &lines {
        if !r["guarded_move"].is_null() {
            guarded_move(r,approved).ok_or("wrong switch on a conditional move")?;
        }
        if !r["bound_exit"].is_null() {
            bound_exit(n, r).ok_or("wrong binding or early exit")?;
        }
        if !r["match_write"].is_null() {
            match_write(n, r).ok_or("match assignment outside its closing dot")?;
        }
    }
    for r in &lines {
        if !r["guard_departure"].is_null() {
            guard_departure(n,r,approved).ok_or("wrong guard departure")?;
        }
        if !r["field_borrows"].is_null() {
            projected_fields(n, r, approved).ok_or("field borrow does not support its restriction")?;
        }
        if !r["owner_after_call"].is_null() {
            checked_return_stroke(n, r).ok_or("wrong ownership after return")?;
        }
    }
    let head=lines[0];
    let target = head["before_dot"].as_str();
    if n.attribute(BEFORE) != target
        || target.is_some() && head["role"] != "call"
        || lines[1..].iter().any(|r| !r["before_dot"].is_null()) {
        return Err("wrong position in shared tooltip");
    }
    if lines.iter().any(|r|r["shared_frontier"]==true) {
        let label=&head["cue"]["Frontier"]["label"];
        let lead=head["label"].as_str().ok_or("missing frontier heading")?;
        if head["shared_frontier"]==true || !head["arm"].is_null()
            || !(label["ShortCircuit"].is_array() || label["Inner"].is_object() || label=="Wildcard")
            || lead.is_empty() || !head["explain"].as_str().is_some_and(|s|s.starts_with(lead))
            || !head["brief"].as_str().is_some_and(|s|s.starts_with(lead))
            || lines.iter().skip(1).any(|q|!q["scope_anchor"].is_null()
                || ["body","arm","cue","node","panel"].iter().any(|&k|q[k]!=head[k])
                || if q["fact"]["kind"]=="CopyBehavior" {
                    !q["label"].is_null() || !q["shared_frontier"].is_null()
                } else {
                    q["shared_frontier"]!=true || !q["standalone"].is_array()
                        || ["label","qualifier","brief_qualifier"].iter().any(|&k|q[k]!=head[k])
                })
        {
            return Err("different frontier on shared dot");
        }
    }
    if lines.iter().any(|r|!r["scope_anchor"].is_null()) {
        // A later scope end on a conditional departure needs its
        // own visible qualifier, even on the identical MIR edge.
        for r in &lines[1..] {
            let f = &r["fact"];
            if lines[0]["fact"]["kind"] == "Store"
                && (lines[0]["fact"]["origin"]["Aggregate"].is_object()
                    || lines[0]["mark"].as_str().is_some_and(|s| s.contains(":dot:staged_init")))
                && (f["kind"] == "Store" || f["delivery"]["source_side"] == false
                    && f["delivery"]["destination"]["Binding"].is_object())
                && r["label"] != "On each pass, "
            {
                return Err("shared conditional receipt");
            }
            let scope = matches!(f["kind"].as_str(), Some("StorageEnd" | "NoPayload"))
                || f["kind"] == "Drop" && !f["scope_resource"].is_null();
            if !scope {
                continue;
            }
            let item = r["cue"]["Enum"]["choice"]["Next"] == "Some";
            let local = r["arm_local_exit"].is_number()
                && r["arm_local_exit"] == f["place"]["id"]["local"]
                && f["place"]["id"]["projection"].as_array().is_some_and(Vec::is_empty)
                && (r["cue"]["Enum"]["choice"]["Variant"].is_string()
                    || r["cue"]["Pattern"]["otherwise"] == false);
            let returning = r["early_exits"].as_array().is_some_and(|xs|
                xs.iter().any(|exit| !item || exit[1] == true));
            if !r["return_operand"].is_null() {
                return_operand(&lines, n).ok_or("shared conditional scope end")?;
                continue;
            }
            if !r["jump_origin"].is_null() || returning || !(item || local) {
                return Err("shared conditional scope end");
            }
        }
        let prefix=head["label"].as_str().ok_or("no arm heading")?;
        if prefix.is_empty() || head["arm"].is_null() || head["cue"].is_null()
            || !head["explain"].as_str().is_some_and(|s|s.starts_with(prefix))
            || !head["brief"].as_str().is_some_and(|s|s.starts_with(prefix))
            || lines.iter().skip(1).any(|r|r["scope_anchor"]!=head["id"]
                || ["body","arm","cue","label","qualifier","brief_qualifier"].iter().any(|&k|r[k]!=head[k])) {
            return Err("unproved common arm");
        }
    }
    for r in lines {
        if let Some(here) = r["jump_here"].as_array() {
            let [line, kind] = here.as_slice() else { return Err("invalid same-row jump") };
            let line = line.as_u64().ok_or("invalid same-row jump")?;
            let kind = kind.as_str().ok_or("invalid same-row jump")?;
            let heading = format!("On the {kind} at L{line}, ");
            if !matches!(kind, "break"|"continue") || !r["jump_origin"].is_string()
                || n.attribute("data-rv-line").and_then(|s| s.parse().ok()) != Some(line)
                || r["fact"]["kind"] != "Drop" || r["fact"]["scope_resource"].is_null()
                || !r["jump_dot"].is_null() || r["label"] == "On this path, "
                || r["label"].as_str().is_some_and(|s| s.starts_with("On the break at ")
                    || s.starts_with("On the continue at ")) && r["label"] != heading
            {
                return Err("invalid same-row jump");
            }
        }
        let binding = &r["pending_reference"];
        if !binding.is_null() {
            let place = &r["fact"]["place"];
            let row = |attr| n.attribute(attr).and_then(|s| s.parse::<u64>().ok());
            let start = row("data-rv-line").ok_or("no reference row")?;
            let end = row("data-rv-line-end").unwrap_or(start);
            if r["fact"]["kind"] != "ReferenceType" || place["ty"] != "SharedRef"
                || !place["id"]["projection"].as_array().is_some_and(Vec::is_empty)
                || !binding["first"].as_u64().is_some_and(|a|a <= start)
                || !binding["last"].as_u64().is_some_and(|z|start < z && start <= end && end <= z)
            {
                return Err("reference outside initializer")
            }
        }
        if r["mark"].as_str() != n.attribute("data-rv-id")
            || r["role"].as_str() != n.attribute("data-rv-kind")
        {
            return Err("wrong proof attachment");
        }
        if !ids.is_empty() {
            ids.push(' ');
            explain.push(' ');
            brief.push(' ');
        }
        let (a, b) = (explain.len(), brief.len());
        let z = check_line(r, "explain", "range", a)?;
        let y = check_line(r, "brief", "brief_range", b)?;
        explain.push_str(r["explain"].as_str().unwrap());
        brief.push_str(r["brief"].as_str().unwrap());
        write!(ids, "{}:{a}-{z}:{b}-{y}", r["id"]).unwrap();
    }
    if n.attribute(TEXT) != Some(escape(&explain).as_str())
        || n.attribute(BRIEF) != Some(escape(&brief).as_str())
        || n.attribute(IDS) != Some(ids.as_str())
    {
        return Err("wrong text, range or proof on mark");
    }
    Ok(())
}
