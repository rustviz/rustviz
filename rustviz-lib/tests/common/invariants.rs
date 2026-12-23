//! What a finished timeline must keep to, whatever program it is of: rules a
//! reader could check with the page alone. They are about the drawing (lines,
//! dots, arrows); whether a line's state is right, its text and rustc say
//! (`pages.rs`, `scripts/text_truth.py`).
//!
//! `geometry.rs` has the rules about where things lie. Here are those about
//! what they are:
//!
//!   * `dot-without-line`: a dot no line of its column comes to or leaves,
//!     though its column doesn't get its value there. (What comes and goes on
//!     one row is a dot alone.)
//!   * `gap-in-line`: between the first and the last dot of a column that isn't
//!     a reference there is a row where it has no line, and the next dot doesn't
//!     bring a new value. (A reference's line ends at its last use.)
//!   * `line-after-drop`: a line leaves the dot of a drop downwards, though
//!     nothing new comes into the column there.
//!   * `two-lines-on-one-spot`: two pieces of one column lie on each other: only
//!     the upper one can be read. (Close to where both end they may.)
//!   * `paint-beside-its-line`: what is painted of a line isn't where the
//!     pointer finds it.
//!   * `self-borrow`: a borrow arrow from a column to itself.
//!   * `return-without-lend`: a loan goes back by an arrow, but no way of
//!     arrows leads from the lender to who gives it back.
//!   * `borrow-kind-mismatch`: a loan goes back as another kind than it came.
//!   * `arrow-effects-folded`: one arrow for two transfers.
//!   * `fact-boundary`: the plugin says that facts are missing.
//!
//! `drawing.rs` runs them over every program and shows that each finds a page
//! that was damaged by hand.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::geometry::{dots_reached, legs, off_piece, Reached};

type Pt = (f64, f64);

// ─── Reading a timeline ─────────────────────────────────────────────

/// A dot's part in loans, by the compiler's names for them.
#[derive(Debug, Clone)]
struct Dot { id: String, hash: String, drop: bool, events: Vec<String>, identity: LoanIdentity }

#[derive(Debug, Clone)]
struct Arrow {
    id: String,
    var: String,
    to: String,
    event: String,
    line: u32,
    tip: String,
    columns: Option<(String, String)>,
    identity: LoanIdentity,
    /// `data-rv-effect`'s tokens, and the decision `data-rv-fold` cites.
    effects: Vec<String>,
    fold: Option<String>,
}

/// Compiler loan identities are local to a body. Keep the effect role:
/// a HoldEnd stops one holder, whereas BorrowEnd releases the root loan.
#[derive(Debug, Clone, Default)]
struct LoanIdentity {
    body: Option<u32>,
    issued: BTreeSet<String>,
    ended: BTreeSet<String>,
}

impl LoanIdentity {
    fn read(n: roxmltree::Node) -> Self {
        let bodies: BTreeSet<u32> = ["data-rv-site", "data-rv-from-site", "data-rv-to-site"]
            .into_iter().flat_map(|a| n.attribute(a).unwrap_or("").split_whitespace())
            .filter_map(|s| s.split_once(':')?.0.parse().ok()).collect();
        // (clos1: or the body an inline closure's arrow names, `data-rv-body`.)
        let body = (bodies.len() == 1).then(|| *bodies.first().unwrap())
            .or_else(|| n.attribute("data-rv-body").and_then(|b| b.parse().ok()));
        let mut result = Self { body, ..Self::default() };
        for effect in n.attribute("data-rv-effect").unwrap_or("").split_whitespace() {
            let Some((role, occurrence)) = effect.split_once('@') else { continue };
            let Some((_, loan)) = occurrence.rsplit_once('/') else { continue };
            if !loan.starts_with("loan") { continue; }
            match role {
                "Borrow" => { result.issued.insert(loan.to_owned()); }
                "BorrowEnd" => { result.ended.insert(loan.to_owned()); }
                _ => {}
            }
        }
        result
    }

    /// This is evidence about the root lender's restriction, never about
    /// the type of the currently stored holder reference. Only a unanimous
    /// kind for every bound ending loan proves a merged lender clause's kind.
    /// A missing issuance or mixed kinds supplies no such proof.
    fn root_end_kind<'a>(&self, issued: &'a BTreeMap<(u32, String), BTreeSet<String>>) -> Option<&'a str> {
        let body = self.body?;
        if self.ended.is_empty() { return None; }
        let mut kinds = BTreeSet::new();
        for loan in &self.ended {
            let evidence = issued.get(&(body, loan.clone()))?;
            if evidence.len() != 1 { return None; }
            kinds.insert(evidence.first()?.as_str());
        }
        (kinds.len() == 1).then(|| *kinds.first().unwrap())
    }
}

#[derive(Clone, Copy)]
struct ArrowColumn<'a> {
    name: &'a str,
    hash: Option<&'a str>,
}

impl ArrowColumn<'_> {
    /// Reject a proven difference in column identity. Some arrows
    /// connect to a call logo or have no uniquely attached dot.
    fn matches(self, other: Self) -> bool {
        self.name == other.name && self.hash.zip(other.hash).is_none_or(|(a, b)| a == b)
    }
}

impl Arrow {
    fn from_column(&self) -> ArrowColumn<'_> {
        ArrowColumn { name: &self.var, hash: self.columns.as_ref().map(|(a, _)| a.as_str()) }
    }

    fn to_column(&self) -> ArrowColumn<'_> {
        ArrowColumn { name: &self.to, hash: self.columns.as_ref().map(|(_, b)| b.as_str()) }
    }
}

#[derive(Default)]
pub struct Fig {
    dots: Vec<Dot>,
    arrows: Vec<Arrow>,
    /// What a call can put into a column: from the call, to the column.
    puts: Vec<Arrow>,
    header_vars: HashSet<String>,
    /// Hashes of reference columns (they have a bracket).
    ref_hashes: HashSet<String>,
    references: HashSet<String>,
    missing_boundaries: String,
    /// Where things are drawn.
    geo: super::geometry::Geo,
    /// Each column's lines, by its hash: the piece, and one straight part of it.
    lines: HashMap<String, Vec<(String, Pt, Pt)>>,
    /// The lines whose paint is elsewhere.
    beside: Vec<String>,
}

/// Tooltip text without its markup: `<br>` becomes " / ".
fn plain(t: &str) -> String {
    let t = t.replace("<br>", " / ");
    let mut out = String::with_capacity(t.len());
    let mut in_tag = false;
    for c in t.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn short(t: &str) -> String {
    let mut s: String = t.chars().take(180).collect();
    if t.chars().count() > 180 {
        s.push('…');
    }
    s
}

/// `x,y x,y ...`
fn points(s: &str) -> Vec<Pt> {
    s.split_whitespace().filter_map(|p| p.split_once(',')).filter_map(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))).collect()
}

/// How far a line's paint may be from its middle: a line that can only be read
/// is two, one on each side.
const SIDE: f64 = 3.0;

pub fn parse(svg: &str) -> Fig {
    let doc = roxmltree::Document::parse(svg).expect("well-formed timeline SVG");
    let mut fig = Fig {
        missing_boundaries: doc.root_element().attribute("data-rv-fact-boundary").unwrap_or("").to_owned(),
        geo: super::geometry::parse(&doc),
        ..Default::default()
    };
    for n in doc.descendants().filter(|n| n.attribute("data-rv-id").is_some()) {
        let a = |k: &str| n.attribute(k).unwrap_or("").to_owned();
        let hash = n.descendants().find_map(|c| c.attribute("data-hash")).unwrap_or("").to_owned();
        let id = a("data-rv-id");
        match n.attribute("data-rv-kind").unwrap_or("") {
            "dot" => fig.dots.push(Dot { id, hash, drop: n.attribute("data-rv-drop") == Some("true"), identity: LoanIdentity::read(n),
                events: a("data-rv-event").split_whitespace().map(str::to_owned).collect() }),
            "line" | "branch_line" => {
                let Some(legs) = legs(n) else { continue };
                fig.lines.entry(hash).or_default().extend(legs.iter().map(|&(a, b)| (id.clone(), a, b)));
                let paint: Vec<Pt> = n.children().filter(|c| c.has_tag_name("polyline") && c.has_attribute("class"))
                    .flat_map(|c| points(c.attribute("points").unwrap_or(""))).collect();
                let painted = |p: Pt| paint.iter().any(|q| (p.0 - q.0).hypot(p.1 - q.1) <= SIDE);
                if !paint.iter().all(|&p| legs.iter().any(|&leg| off_piece(p, leg.0, leg.1) <= SIDE)) || !legs.iter().all(|&(a, b)| painted(a) && painted(b)) { fig.beside.push(id); }
            }
            "arrow" => {
                let columns = fig.geo.arrow_column_hashes(&id).map(|(a, b)| (a.to_owned(), b.to_owned()));
                fig.arrows.push(Arrow {
                    id,
                    var: a("data-rv-var"),
                    to: a("data-rv-to"),
                    event: a("data-rv-event"),
                    line: a("data-rv-line").parse().unwrap_or(0),
                    tip: plain(&a("data-tooltip-text")),
                    columns,
                    identity: LoanIdentity::read(n),
                    effects: a("data-rv-effect").split_whitespace().map(str::to_owned).collect(),
                    fold: n.attribute("data-rv-fold").map(str::to_owned),
                });
            }
            // (A call that has a column by `&mut` can put something into it.)
            "call" if a("data-rv-event").contains("pass_by_mutable_reference") => {
                let callee = a("data-rv-mark").split(';').find_map(|p| Some(p.strip_prefix("t=")?.to_owned())).unwrap_or_default();
                fig.puts.push(Arrow { id, var: callee, to: a("data-rv-var"), event: "call".into(), line: a("data-rv-line").parse().unwrap_or(0), tip: String::new(),
                    columns: None, identity: LoanIdentity::default(), effects: Vec::new(), fold: None });
            }
            "header" => { fig.header_vars.insert(a("data-rv-var")); }
            "bracket" => { fig.ref_hashes.insert(hash); fig.references.insert(a("data-rv-var")); }
            _ => {}
        }
    }
    fig
}

// ─── The rules ──────────────────────────────────────────────────────

/// Events that bring a value into a column.
const GETS: &[&str] = &["acquire", "copy", "static_borrow", "mutable_borrow", "init_ref_param", "parameter", "static_init"];

/// D50 (`arrow-effects-folded`): an arrow draws one transfer. From its
/// `data-rv-effect` tokens (`{role}@{location}[~{successor}][^{exit}]/{slot}`),
/// two transfers that can't be one are two reads of one place (a `Move` or
/// `Copy` of the same place slot at two locations: `Self { width: size,
/// height: size }`) or two calls' results (`Init`s of `result` at two
/// call locations), unless a decision folding them is cited
/// (`data-rv-fold`). A value carried through a temporary (`_5 = move s`
/// then `take(move _5)`) reads `s` once, its call operand `op0` after:
/// one transfer. And no two arrows with the same id draw one effect.
fn effects_folded(arrows: &[Arrow]) -> Vec<String> {
    let mut out = Vec::new();
    let parse = |t: &str| -> Option<(String, String, String)> {
        let (role, rest) = t.split_once('@')?;
        let (occurrence, slot) = rest.rsplit_once('/')?;
        let at = occurrence.split(['~', '^']).next()?;
        Some((role.to_owned(), at.to_owned(), slot.to_owned()))
    };
    for a in arrows.iter().filter(|a| a.fold.is_none()) {
        let tokens: Vec<_> = a.effects.iter().filter_map(|t| Some((t, parse(t)?))).collect();
        let two = |(role, at, slot): &(String, String, String), (r, l, s): &(String, String, String)| l != at && s == slot && r == role
            && (matches!(role.as_str(), "Move" | "Copy") && slot.starts_with(['_', '(']) || role == "Init" && slot == "result");
        if let Some((x, y)) = tokens.iter().enumerate()
            .find_map(|(i, (x, p))| tokens[i + 1..].iter().find(|(_, q)| two(p, q)).map(|(y, _)| (x, y))) {
            out.push(format!("{} folds {x} and {y}: {}", a.id, short(&a.tip)));
        }
    }
    // (An effect token is local to its body, as a loan id is: two bodies
    // drawn on one row, two one-line closures `(|| String::new())()` twice,
    // have their own effects at the same MIR locations, clos1.)
    let mut drawn: HashMap<(String, Option<u32>, &str), &str> = HashMap::new();
    for a in arrows {
        let base = a.id.split('#').next().unwrap_or(&a.id).to_owned();
        for t in &a.effects {
            if let Some(other) = drawn.insert((base.clone(), a.identity.body, t.as_str()), a.id.as_str()) {
                if other != a.id { out.push(format!("{other} and {} both draw {t}", a.id)); }
            }
        }
    }
    out
}

fn lines_and_dots(fig: &Fig, out: &mut Vec<(&'static str, String)>) {
    let mut columns: BTreeMap<String, Vec<Reached>> = BTreeMap::new();
    for d in dots_reached(&fig.geo) { columns.entry(d.hash.clone()).or_default().push(d); }
    for (hash, dots) in &mut columns {
        dots.sort_by(|a, b| a.at.1.total_cmp(&b.at.1));
        let gets = |d: &Reached| d.events.iter().any(|e| GETS.contains(&e.as_str()));
        for d in dots.iter() {
            if !d.by_line && !gets(d) && dots.len() > 1 { out.push(("dot-without-line", format!("{} at ({:.1}, {:.1})", d.id, d.at.0, d.at.1))); }
            if d.goes_on && !gets(d) && fig.dots.iter().any(|f| f.drop && f.id == d.id && f.hash == *hash) { out.push(("line-after-drop", d.id.clone())); }
        }
        let lines = fig.lines.get(hash).map_or(&[][..], Vec::as_slice);
        for (i, (one, a, b)) in lines.iter().enumerate() {
            let n = ((a.0 - b.0).hypot(a.1 - b.1) / 2.0).ceil().max(1.0) as usize;
            for (other, c, d) in &lines[i + 1..] {
                let shared = [a, b].into_iter().find(|p| [c, d].iter().any(|q| (p.0 - q.0).hypot(p.1 - q.1) < 1.0));
                let on = (0..=n).map(|k| { let t = k as f64 / n as f64; (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)) })
                    .filter(|p| off_piece(*p, *c, *d) < 0.5 && shared.is_none_or(|q| (p.0 - q.0).hypot(p.1 - q.1) > 16.0)).count();
                if on > 3 { out.push(("two-lines-on-one-spot", format!("{one} and {other}"))); }
            }
        }
        // (What is behind a reference ends with it.)
        let behind = |var: &str| var.match_indices('.').any(|(i, _)| fig.references.contains(&var[..i]));
        if fig.ref_hashes.contains(hash) || dots.iter().any(|d| behind(&d.var)) { continue; }
        for pair in dots.windows(2).filter(|p| !gets(&p[1])) {
            let (from, to) = (pair[0].at.1, pair[1].at.1);
            let mut y = from + 6.0;
            while y < to - 6.0 {
                if !lines.iter().any(|(_, a, b)| a.1.min(b.1) <= y && y <= a.1.max(b.1)) { out.push(("gap-in-line", format!("{} has no line at {y:.0}, before {}", pair[0].id, pair[1].id))); break; }
                y += 6.0;
            }
        }
    }
    out.extend(fig.beside.iter().map(|id| ("paint-beside-its-line", id.clone())));
}

/// Whether a way of arrows, none of them a loan's way back, leads from one
/// name to another by the row `line`. (To a part of a value is to the value.)
fn leads(arrows: &[&Arrow], from: &str, to: &str, line: u32) -> bool {
    let below = |p: &str, of: &str| p.strip_prefix(of).is_some_and(|r| r.starts_with('.'));
    let part = |p: &str, of: &str| p == of || below(p, of) || below(of, p);
    let (mut met, mut i) = (vec![from], 0);
    while i < met.len() {
        let at = met[i];
        for a in arrows.iter().filter(|a| a.line <= line && !a.event.ends_with("_die") && part(&a.var, at)) {
            if part(&a.to, to) { return true; }
            if !met.contains(&a.to.as_str()) { met.push(&a.to); }
        }
        i += 1;
    }
    false
}

/// The kind each loan came with, by body and loan.
fn issued(fig: &Fig) -> BTreeMap<(u32, String), BTreeSet<String>> {
    let mut issued: BTreeMap<(u32, String), BTreeSet<String>> = BTreeMap::new();
    let marks = fig.dots.iter().map(|d| (&d.identity, d.events.iter().map(String::as_str).collect::<Vec<_>>()))
        .chain(fig.arrows.iter().map(|a| (&a.identity, vec![a.event.as_str()])));
    for (identity, events) in marks {
        let Some(body) = identity.body else { continue };
        let kinds: BTreeSet<String> = events.iter().filter_map(|e| e.strip_suffix("_lend").or_else(|| e.strip_suffix("_borrow"))).map(str::to_owned).collect();
        if kinds.is_empty() { continue; }
        for loan in &identity.issued { issued.entry((body, loan.clone())).or_default().extend(kinds.iter().cloned()); }
    }
    issued
}

/// Every flaw of one timeline: (rule, what and where).
pub fn check(fig: &Fig) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = super::geometry::check(&fig.geo);
    if !fig.missing_boundaries.is_empty() { out.push(("fact-boundary", fig.missing_boundaries.clone())); }
    lines_and_dots(fig, &mut out);
    out.extend(effects_folded(&fig.arrows).into_iter().map(|w| ("arrow-effects-folded", w)));
    let issued = issued(fig);
    let mut arrows: Vec<&Arrow> = fig.arrows.iter().collect();
    arrows.sort_by_key(|a| a.line);
    let steps: Vec<&Arrow> = arrows.iter().copied().chain(&fig.puts).collect();
    for a in &arrows {
        let what = || format!("{}: {}", a.id, a.tip);
        if matches!(a.event.as_str(), "static_borrow" | "mutable_borrow") && a.var == a.to { out.push(("self-borrow", what())); }
        let Some(kind) = a.event.strip_suffix("_die") else { continue };
        // An arrow that ends one loan is of that loan's kind. Else of one the
        // holder got from the lender, if arrows say so.
        let came = (a.identity.ended.len() == 1).then(|| a.identity.root_end_kind(&issued)).flatten();
        let kinds = loan_kinds_into(&arrows, &fig.header_vars, a.from_column(), a.to_column(), a.line, 0);
        if came.map_or(!kinds.is_empty() && !kinds.contains(kind), |came| came != kind) { out.push(("borrow-kind-mismatch", what())); }
        if a.var != a.to && fig.header_vars.contains(&a.to) && !leads(&steps, &a.to, &a.var, a.line) { out.push(("return-without-lend", what())); }
    }
    out
}

/// Whether the arrow `c` re-points the reference `holder` by a copy of
/// another column's value (`Copy from r2 to r`), not a copy written
/// through it (`Copy from y to *r`) or a call's result copied in.
fn repoints(c: &Arrow, holder: &str, headers: &HashSet<String>) -> bool {
    c.event == "copy" && c.to == holder && headers.contains(&c.var) && c.tip.ends_with(&format!(" to {holder}"))
}

/// The kinds (`static` / `mutable`) of `lender`'s loans that `holder`
/// holds at `line`: those of the borrow arrows from `lender` into it after
/// it was last re-pointed by a copy (`r = r2;`), or else, of that copy's
/// source then (#1521). Empty when none is drawn.
fn loan_kinds_into(
    arrows: &[&Arrow], headers: &HashSet<String>,
    holder: ArrowColumn<'_>, lender: ArrowColumn<'_>, line: u32, depth: u32,
) -> BTreeSet<&'static str> {
    let copies_into_holder = |c: &Arrow| repoints(c, holder.name, headers) && holder.matches(c.to_column());
    let repoint = arrows.iter()
        .filter(|c| copies_into_holder(c))
        .filter(|c| !lender.matches(c.from_column()) && c.line <= line)
        .map(|c| c.line)
        .max();
    let kinds: BTreeSet<&'static str> = arrows.iter()
        .filter(|b| matches!(b.event.as_str(), "static_borrow" | "mutable_borrow")
            && lender.matches(b.from_column()) && holder.matches(b.to_column())
            && b.line <= line && repoint.is_none_or(|r| b.line >= r))
        .map(|b| if b.event == "static_borrow" { "static" } else { "mutable" })
        .collect();
    match repoint {
        Some(r) if kinds.is_empty() && depth < 8 => arrows.iter()
            .filter(|c| copies_into_holder(c))
            .filter(|c| c.line == r)
            .flat_map(|c| loan_kinds_into(arrows, headers, c.from_column(), lender, r, depth + 1))
            .collect(),
        _ => kinds,
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    fn svg(body: &str, root: &str) -> String {
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\"{root}>{body}</svg>")
    }
    fn dot(var: &str, hash: u32, y: u32, ev: &str, drop: bool) -> String {
        format!("<circle cx=\"70\" cy=\"{y}\" r=\"5\" data-hash=\"{hash}\" data-tooltip-text=\"{ev}\" \
                 data-rv-id=\"{var}@{y}:dot:{ev}\" data-rv-kind=\"dot\" data-rv-event=\"{ev}\" \
                 data-rv-var=\"{var}\"{}/>", if drop { " data-rv-drop=\"true\"" } else { "" })
    }
    fn line(var: &str, hash: u32, y1: u32, y2: u32) -> String {
        format!("<g data-rv-id=\"{var}@{y1}:line\" data-rv-kind=\"line\" data-rv-var=\"{var}\"><polyline data-hash=\"{hash}\" class=\"solid\" points=\"70,{y1} 70,{y2}\"/>\
                 <polyline points=\"70,{y1} 70,{y2}\" style=\"stroke: transparent;\"/></g>")
    }
    fn header(var: &str, hash: u32) -> String {
        format!("<text x=\"70\" y=\"35\" data-hash=\"{hash}\" data-rv-id=\"hdr:{var}\" data-rv-kind=\"header\" data-rv-var=\"{var}\">{var}</text>")
    }
    /// The rules of this file a hand-written timeline breaks.
    fn invs(body: &str) -> Vec<&'static str> {
        check(&parse(&svg(body, ""))).into_iter().map(|(i, _)| i)
            .filter(|i| !super::super::geometry::INVARIANTS.contains(i)).collect()
    }

    #[test]
    fn a_column_is_one_line_from_its_first_dot_to_its_last() {
        let (a, b, c) = (dot("s", 1, 95, "acquire", false), dot("s", 1, 155, "move", false), dot("s", 1, 215, "owner_go_out_of_scope", true));
        let all = [header("s", 1), a, b, c].concat();
        assert_eq!(invs(&[all.clone(), line("s", 1, 95, 155), line("s", 1, 155, 215)].concat()), Vec::<&str>::new());
        assert_eq!(invs(&[all.clone(), line("s", 1, 95, 155)].concat()), ["dot-without-line", "gap-in-line"]);
        assert_eq!(invs(&[all.clone(), line("s", 1, 95, 155), line("s", 1, 180, 215)].concat()), ["gap-in-line"]);
        assert_eq!(invs(&[all.clone(), line("s", 1, 95, 215), line("s", 1, 215, 245)].concat()), ["line-after-drop"]);
        // A reference may stop between two uses.
        let bracket = "<path data-hash=\"1\" data-rv-id=\"s:bracket\" data-rv-kind=\"bracket\" data-rv-var=\"s\"/>";
        assert_eq!(invs(&[&all, bracket, &line("s", 1, 95, 155), &line("s", 1, 180, 215)].concat()), Vec::<&str>::new());
        let off = line("s", 1, 95, 215).replacen("70,215", "76,215", 1);
        assert_eq!(invs(&[all, off].concat()), ["paint-beside-its-line"]);
    }

    #[test]
    fn a_missing_fact_boundary_is_caught() {
        assert_eq!(check(&parse(&svg("", r#" data-rv-fact-boundary="s@L4:receipt""#))),
            vec![("fact-boundary", "s@L4:receipt".to_owned())]);
    }

    fn arrow(from: &str, to: &str, ev: &str, line: u32) -> String {
        let tip = if ev == "copy" { format!("Copy from {from} to {to}") } else { ev.to_owned() };
        format!("<g data-rv-id=\"{from}>{to}@L{line}:arrow:{ev}\" data-rv-kind=\"arrow\" data-rv-var=\"{from}\" \
                 data-rv-to=\"{to}\" data-rv-event=\"{ev}\" data-rv-line=\"{line}\" data-tooltip-text=\"{tip}\"/>")
    }

    #[test]
    fn a_loan_comes_before_it_goes_back() {
        let all = |arrows: &[String]| [header("v", 1), header("r", 2), header("s", 3)].concat() + &arrows.concat();
        let back = arrow("s", "v", "static_die", 5);
        assert_eq!(invs(&all(&[back.clone()])), ["return-without-lend"]);
        assert_eq!(invs(&all(&[arrow("v", "s", "static_borrow", 2), back.clone()])), Vec::<&str>::new());
        // By way of r, through a call, into a part of s; not after it.
        assert_eq!(invs(&all(&[arrow("v", "r", "static_borrow", 2), arrow("r", "f", "copy", 3), arrow("f", "s.0", "move", 3), back.clone()])), Vec::<&str>::new());
        assert_eq!(invs(&all(&[arrow("v", "r", "static_borrow", 2), arrow("r", "s", "copy", 6), back.clone()])), ["return-without-lend"]);
        assert_eq!(invs(&all(&[arrow("v", "s", "mutable_borrow", 2), back])), ["borrow-kind-mismatch"]);
    }

    #[test]
    fn a_return_uses_the_columns_its_arrow_reaches() {
        // Separate function bodies can draw the same labels. The first
        // body's shared borrow says nothing about the second body's return.
        let mark = |var, hash, x, y, row, event| dot(var, hash, y, event, false)
            .replace("cx=\"70\"", &format!("cx=\"{x}\" data-rv-line=\"{row}\""));
        let routed = |from, to, event, row, x1, x2, y| arrow(from, to, event, row).replace("/>", &format!(
            r#"><polyline class="arrow-shaft" points="{x1},{y} {x2},{y}"/>
            <polygon class="arrow-head" points="{x2},{} {x2},{y} {x2},{}"/></g>"#, y - 3, y + 3,
        ));
        let body = |first_lender, first_holder| [
            mark("s", first_lender, 70, 95, 1, "acquire"),
            mark("r", first_holder, 140, 95, 1, "static_borrow"),
            routed("s", "r", "static_borrow", 1, 75, 135, 95),
            mark("s", 3, 70, 155, 3, "acquire mutable_reacquire"),
            mark("r", 4, 140, 155, 3, "acquire mutable_die"),
            routed("r", "s", "mutable_die", 3, 135, 75, 155),
        ].concat();
        let arrow_mismatch = |body: &str| {
            check(&parse(&svg(body, ""))).into_iter().any(|(kind, detail)| {
                kind == "borrow-kind-mismatch" && detail.starts_with("r>s@L3:arrow:mutable_die:")
            })
        };
        assert!(!arrow_mismatch(&body(1, 2)));
        assert!(arrow_mismatch(&body(3, 4)));
    }

    #[test]
    fn an_arrow_folding_two_transfers_is_caught() {
        let with = |mark: String, attrs: &str| mark.replace("/>", &format!(" {attrs}/>"));
        let folded = |attrs: &str| invs(&with(arrow("size", "caller", "copy", 8), attrs)).contains(&"arrow-effects-folded");
        // (Two copies of one place, two calls' results.)
        assert!(folded(r#"data-rv-effect="Copy@bb0[1]/_1 Copy@bb0[3]/_1""#));
        assert!(folded(r#"data-rv-effect="Init@bb0[2]~bb1[0]/result Init@bb1[1]~bb2[0]/result""#));
        // (One copy each; a value carried into a call; a reborrow's two loans.)
        assert!(!folded(r#"data-rv-effect="Copy@bb0[1]/_1""#));
        assert!(!folded(r#"data-rv-effect="Move@bb0[1]/_1 Move@bb0[2]~bb1[0]/op0""#));
        assert!(!folded(r#"data-rv-effect="Borrow@bb0[1]/loan1 Borrow@bb0[2]/loan2""#));
        // (Alternatives on exclusive paths, D10.)
        assert!(!folded(r#"data-rv-effect="Copy@bb1[1]/_1 Copy@bb4[1]/_1" data-rv-fold="D10""#));
        let two = [with(arrow("size", "caller", "copy", 8), r#"data-rv-effect="Copy@bb0[1]/_1""#),
                   with(arrow("size", "caller", "copy", 8), r#"data-rv-effect="Copy@bb0[3]/_1""#).replace(":arrow:copy\"", ":arrow:copy#2\"")].concat();
        assert!(!invs(&two).contains(&"arrow-effects-folded"));
        // (One effect drawn by two arrows.)
        let twice = two.replace("Copy@bb0[3]/_1", "Copy@bb0[1]/_1");
        assert!(invs(&twice).contains(&"arrow-effects-folded"));
    }
}
