//! Properties every rendered program must have, checked on every snippet
//! we have: `rustviz-plugin/tests/*.rs`, `edition2024/`, the Rust Book
//! corpus (`book/`) and the repros of open bugs (`known_bugs/`).
//!
//! `corpus.rs` and `book.rs` are example-based: each snippet asserts a few
//! tooltips, so a wrong picture that nobody thought to forbid passes. The
//! checks here don't know what any program should look like; they look for
//! pictures that contradict themselves, the way a student reading the
//! diagram would: a column used after it ended, a value dropped where
//! nothing holds one, a borrow returned that was never lent, a mutable
//! borrow ended as an immutable one.
//!
//! They read the structured `data-rv-*` attributes
//! (`rustviz-plugin/docs/element-ids.md`) and the drawn geometry: a dot is
//! *reached* by its column when a live segment of that column ends at the
//! dot or runs through it, and it *continues* when one starts at the dot.
//! Live means drawn solid, hollow or dotted (lent), including the dashed
//! segments of a conditional's other arms; not the dashed "no value yet"
//! segments. A few checks also read a fixed phrase of a tooltip where the
//! SVG has no structure for it, including whether a move takes a payload
//! or the entire column's value.
//!
//! `KNOWN_INVARIANT_FAILURES` lists the violations main has today, each
//! with the issue that tracks it. The test fails on a violation that isn't
//! listed, and on a listed one that no longer happens: a fix PR deletes its
//! entries (and may move the repro from `known_bugs/` into the corpus with
//! `EXPECTED_TOOLTIPS` entries in `corpus.rs`).
//!
//! `geometry.rs` adds checks of the drawing itself (a column that starts
//! or ends in mid-air, a segment drawn past a fork dot, two arrows along
//! one stretch, ...); they share this file's list and test.
//!
//! The test is `corpus_invariants_hold` in `corpus.rs` (it reuses that
//! binary's renders). `RV_INVARIANTS_ONLY=a,b` checks only the snippets
//! whose name starts with one of the prefixes (`book/c4`, `known_bugs/`);
//! `RV_INVARIANTS_EXTRA=<dir>` also checks every `.rs` file in `<dir>`
//! (a program generator's output, a batch of bug repros), so
//! `RV_INVARIANTS_EXTRA=<dir> RV_INVARIANTS_ONLY=<dir>` checks just those.
//!

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::geometry::{legs, branch_group_lines, is_branch_group, off_piece};

/// Violations main has today: (snippet, invariant, issue). Snippet names
/// are file stems, with `edition2024/`, `book/` or `known_bugs/` before
/// the ones in those directories. One entry covers every violation of
/// that invariant in that snippet.
pub const KNOWN_INVARIANT_FAILURES: &[(&str, &str, u32)] = &[
    // The join says a Copy leaf of a moved field was moved (true), but its
    // column's line goes on (#1923).
    // (vfix14a2: ver14's P051 probe, `break 'outer if d { a } else { b }`
    // with a: D(&'static str); a.0 and b.0 at the L10 join. Base draws the
    // same.)
    ("vfix14a2_nc5_break_if_value", "owner-after-maybe-moved-join", 1923),
    // Geometric (`geometry.rs`), from here on.
    // Arrows fanned into one dot from below (#1312): one head still comes
    // in at 70-85 degrees along the column under the dot.
    // Programs kept from the closed 2.x fix PRs (known_bugs/README.md); each is tracked by the issue named.
    // Ownership failures that predate the geometry fixes in #1907.
    // The single-source renderer's own violations, listed when it became the only
    // renderer (D38, flip2): its keys beyond rv3, judged in the line's key reviews (D54:
    // the line's geometry is kept for 2.2; none judged false). Tracked under #1966.
    // (geo7e: progen_1906_2711_42/44's drop-without-value gone: s5's `?` drop
    // hangs off its trunk now that the `while` no longer divides s5, #2021.)
    // (geo8: if_let_temp_exit_fork_1360's drop-without-value and
    // line-ends-nowhere gone: the `if let` arm in the `loop` keeps its leg,
    // so the temporary's lane runs to its L72 drop, #2028.)
    // fubatch2: a guard that gives r a new reference (`Some(_) if { r = &s;
    // … } => println!("{}", r)`) puts the end of r's old loan of t on the
    // guard arm's row, where r's line on that arm doesn't reach. The base
    // draws the same for the `r = &s` form; the `r = q` form is drawn since
    // #1068 was lifted. Geometry, no false text; it needs its own issue.
    ("fubatch2_guard_copies_ref_1068", "event-on-dead-column", 1068),
    ("fubatch2_guard_ref_arm_lanes", "event-on-dead-column", 1068),
    ("let_else_temp_fork_1481", "column-ends-without-scope-end", 1966),
    // D50, D59 (geoW2): with identity (`arrow_cost::one_arrow`), 1888's two
    // loans of t on one row and their two ends were already this key and an
    // `arrows-overlap` (coincident shafts and heads) on the base; the bundle
    // fixes the overlap, but s's own end into s's dot, which the bundle's
    // tracks pass under and over, still has its head on one of them. The
    // text-identity checker missed both (same tooltips). Not a new defect;
    // the drawing needs rows of its own for the bundle (geoW2 report).
    ("repeated_field_loan_1888", "heads-or-logos-overlap", 1966),
    ("scrutinee_temp_split_1386", "line-after-column-ends", 1966),
    // geo7core: the `Err(_) => break` drop of the scrutinee temporary at L111
    // is now named `exit_path_drop` (the exit wording reads the cell table:
    // on the `Ok` path the temporary is still held until the pass's end, so
    // this drop is one path's). Its tooltip is unchanged and true, but the
    // temporary's single lane ends on it, so the checker sees a column end
    // with no scope end of its own. The `Ok` path's lane past L111 is the
    // missing piece: cause C, #2029 (geo7's per-arm temporary lanes).
    ("scrutinee_temp_split_1386", "column-ends-without-scope-end", 2029),
    // (intR50: geo10_after_loop_partly's #2022 entry is gone: forO item 1
    // forks the `for` head where its `None` edge keeps p.name, so the
    // maybe-moved line past the loop starts at the loop-exit join at L40.)
];

/// Former replay diagnostic cases. Run the table boundary invariant on
/// all six independently of the corpus filters used by the invariant gate.
pub const FACT_BOUNDARY_REPROS: &[(&str, u32)] = &[
    ("known_bugs/1578_match_scrutinee_ref_repointed", 1578),
    ("known_bugs/1585_unused_ref_binding_nested_return", 1585),
    ("known_bugs/1625_repoint_live_reborrow", 1625),
    ("known_bugs/1662_arm_loan_kinds", 1662),
    ("known_bugs/1823_shared_ref_of_mut_kinds", 1823),
    ("known_bugs/1823_shared_ref_of_mut_siblings", 1823),
];

/// The invariants, by the name the failure list and messages use.
pub const INVARIANTS: &[(&str, &str)] = &[
    ("fact-boundary",
     "an exact receipt or transfer refers to a MIR point that has no cell for the pictured place"),
    ("event-on-dead-column",
     "a column is lent, moved, copied or has a borrow end on a row its line doesn't reach \
      (after it was moved or before it has a value), with no event on that dot giving it a value"),
    ("drop-without-value",
     "a drop mark on a column whose line doesn't reach it: nothing is there to drop \
      (not counting a drop flag after a conditional move, or a Box whose contents were moved out)"),
    ("line-after-column-ends",
     "a column's line goes on after a whole-value move or scope end, \
      or claims continued access against a region summary"),
    ("owner-after-maybe-moved-join",
     "a join dot says the value may have been moved, but the column's line goes on after it \
      (Rust doesn't let it be used until it's assigned again)"),
    ("borrow-kind-mismatch",
     "a borrow ends as the other kind than it started: a mutable loan given back as an immutable one \
      or the reverse (an arrow back, or a column's borrow end)"),
    ("return-without-lend",
     "an arrow gives a mutable borrow back to a column that never lent it (no borrow arrow to the \
      reference or what it was copied/moved from, no mutable lend on the lender)"),
    ("self-borrow",
     "a borrow arrow from a column to itself"),
    ("arrow-effects-folded",
     "one arrow states two transfers that are not one (two reads of one place, two calls' results) \
      with no decision folding them cited (`data-rv-fold`), or two arrows draw one effect: arrows \
      with the same ends number the distinct effects (D50)"),
    ("reference-after-its-borrow",
        "the line of a reference goes on after the dot where its borrow ended, to a dot that is only its scope end: nothing uses it on the way"),
    ("field-outlives-moved-struct",
     "a struct column is moved away as a whole, but a field's column goes on as if it still \
      held its value"),
    ("drop-of-moved-value-at-reassign",
     "one dot moves a column's value out and then drops the previous value without showing \
      an intervening store"),
    ("column-ends-without-scope-end",
     "an owner's column ends on a dot that neither moves it nor ends its scope, so its drop \
      (or that nothing is dropped) is never stated"),
    // Geometric: where things are drawn (`geometry.rs`).
    ("line-starts-nowhere",
     "a column's segment starts where none of its dots, other segments or (for a struct) its fields' \
      dots are: the column appears out of nowhere"),
    ("line-ends-nowhere",
     "a column's segment ends where none of its dots, other segments, stop bars or (for a struct) its \
      fields' dots are: it stops in mid-air"),
    ("line-through-fork",
     "a column's segment runs through a fork or join dot and on past it, so it reads as one more arm"),
    ("arrows-overlap",
     "two arrows with different tooltips run along the same stretch (on one track, or one slanting across \
      the other's at a shallow angle), so only the one on top can be hovered"),
    ("marks-on-one-spot",
     "two dots of one column, or two function logos, drawn on the same spot with different tooltips: \
      only one can be hovered"),
    ("arrow-misses-target",
     "an arrow to a column ends at none of that column's dots"),
    ("outside-figure",
     "an element is drawn outside the timeline's width or height"),
    ("arrow-in-gutter",
     "an arrow extends left of the column margin, its caller or function endpoint, or the space reserved for a borrow-end stub"),
    ("fork-without-dot",
     "two legs of a column leave a point in different directions (a fork) or meet there (a join) \
      with no dot of that column there: the conditional's split or join is drawn in mid-line"),
    ("heads-or-logos-overlap",
     "an arrow's head lies on another arrow's shaft or head, or a function logo lies on an arrow not its \
      own or on another logo: the marks under it can't be told apart or hovered"),
    ("shaft-through-mark",
     "an arrow's shaft runs through the centre of a dot, or along a column's stop bar, with no hop: the \
      mark reads as part of the arrow and can't be hovered"),
    ("arrow-near-dot",
     "an arrow's head, shaft or crossing arc leaves less than a pixel of space beside an unrelated event dot"),
    ("arrows-end-to-end",
     "one arrow leaves the dot another points at straight on in the same direction: the two read as \
      one arrow through the dot"),
    ("arrow-along-leg",
     "an arrow's head or shaft lies along a column's slanted leg into or out of a conditional's arm \
      (the head coming into a dot at about the leg's angle, or the shaft leaving one along it), or \
      its head along a column's vertical line (coming steeply up or down into a dot): the arrow \
      hides that stretch of the column"),
    ("arrow-past-later-row",
     "an arrow dips below both of its endpoints far enough to reach or cross a later statement's row: \
      lane-row insertion missed blank rows needed for that line's arrows"),
];

// ─── Reading a timeline ─────────────────────────────────────────────

#[derive(Debug, Clone)]
struct Dot {
    id: String,
    var: String,
    label: String,
    hash: String,
    line: u32,
    x: f64,
    y: f64,
    /// Every circle of the mark, top to bottom (V2: a guard's test and,
    /// below it, the move once the guard holds are one mark).
    circles: Vec<(f64, f64)>,
    /// Every move stated here takes a part of the column's place (V2: read
    /// from `data-rv-effect`'s slots, since V2 may leave a dot's text out).
    moves_part: bool,
    events: Vec<String>,
    identity: LoanIdentity,
    drop: bool,
    tip: String,
}

impl Dot {
    fn has(&self, e: &str) -> bool {
        self.events.iter().any(|x| x == e)
    }
    fn has_any(&self, es: &[&str]) -> bool {
        es.iter().any(|e| self.has(e))
    }
    fn pos(&self, e: &str) -> Option<usize> {
        self.events.iter().position(|x| x == e)
    }
    fn describe(&self) -> String {
        format!("{}: {}", self.id, short(&self.tip))
    }
}

#[derive(Debug, Clone)]
struct Seg {
    id: String,
    var: String,
    label: String,
    hash: String,
    /// `line` (a column outside conditionals), not `branch_line`.
    main: bool,
    state: String,
    tip: String,
    lines: Vec<(f64, f64, f64, f64)>,
    /// geo7a2: an exit fork's stub (`data-rv-exit-stub`): the leg an exit's
    /// path leaves its line by, to the exit's mark. It reaches that mark;
    /// it is no continuation of a mark it leaves from (the line the mark is
    /// on is), and it states nothing of its own.
    exit_stub: bool,
}

impl Seg {
    /// Drawn as a live column, including an initialized ManuallyDrop
    /// wrapper whose contents were taken.
    fn live(&self) -> bool {
        ["full_privilege", "partial_privilege", "revoked_privilege",
         "manually_taken", "manually_taken_shared", "manually_taken_mut"]
            .iter()
            .any(|s| self.state == *s || self.state == format!("{}_gray", s))
    }
    fn gray(&self) -> bool {
        self.state.ends_with("_gray")
    }
}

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
    segs: Vec<Seg>,
    arrows: Vec<Arrow>,
    /// Column name -> x of its header, by hash.
    header_x: HashMap<String, f64>,
    header_vars: HashSet<String>,
    /// Hashes of reference columns (they have a bracket).
    ref_hashes: HashSet<String>,
    missing_boundaries: String,
    /// Where things are drawn, for the geometric invariants.
    geo: super::geometry::Geo,
    /// The strokes without an id (V2).
    bare: Vec<super::geometry::Bare>,
}

/// Whether every move among `effects` (`Move@bb9[0]/_4.0`; `/op0` is the
/// same value handed to a call) takes a field or element below the place
/// the column `label` stands for: more projections than the label's own.
fn moves_part(label: &str, effects: &str) -> bool {
    let depth = |s: &str| s.matches(['.', '[', '*']).count();
    let slots: Vec<&str> = effects.split_whitespace().filter(|e| e.starts_with("Move@"))
        .filter_map(|e| e.rsplit_once('/')).map(|(_, slot)| slot).filter(|s| !s.starts_with("op")).collect();
    !slots.is_empty() && slots.iter().all(|s| depth(s) > depth(label))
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

fn num(n: roxmltree::Node, a: &str) -> f64 {
    n.attribute(a).and_then(|v| v.parse().ok()).unwrap_or(f64::NAN)
}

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
        let var = a("data-rv-var");
        let part = n.attribute("data-rv-part");
        match n.attribute("data-rv-kind").unwrap_or("") {
            "dot" => {
                let Some(c) = n.descendants().find(|c| c.has_tag_name("circle")) else { continue };
                fig.dots.push(Dot {
                    label: n.attribute("data-rv-label").unwrap_or(&var).to_owned(),
                    id, var, hash,
                    identity: LoanIdentity::read(n),
                    line: a("data-rv-line").parse().unwrap_or(0),
                    circles: n.descendants().filter(|c| c.has_tag_name("circle")).map(|c| (num(c, "cx"), num(c, "cy"))).collect(),
                    moves_part: moves_part(n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var")).unwrap_or(""),
                        n.attribute("data-rv-effect").unwrap_or("")),
                    x: num(c, "cx"),
                    y: num(c, "cy"),
                    events: a("data-rv-event").split(' ').filter(|e| !e.is_empty()).map(str::to_owned).collect(),
                    drop: n.attribute("data-rv-drop") == Some("true"),
                    tip: plain(&a("data-tooltip-text")),
                });
            }
            kind @ ("line" | "branch_line") if legs(n).is_some() => {
                let lines = legs(n).into_iter().flatten().map(|((a, b), (c, d))| (a, b, c, d)).collect();
                let label = n.attribute("data-rv-label").unwrap_or(&var).to_owned();
                fig.segs.push(Seg { id, var, label, hash, main: kind == "line", state: a("data-rv-state"), tip: plain(&a("data-tooltip-text")), lines, exit_stub: false });
            }
            kind @ ("line" | "branch_line") => {
                let (hash, strokes) = if is_branch_group(n) {
                    let Some((hash, strokes)) = branch_group_lines(n) else { continue };
                    (hash.to_owned(), strokes)
                } else {
                    // A branch's hover polygon and bevels carry no segment.
                    if kind == "branch_line" && (n.parent().is_some_and(is_branch_group)
                        // (V2: a jump's stroke is one `<line>` with no parts.)
                        || !(matches!(part, Some("line" | "side1" | "side2"))
                            || part.is_none() && n.has_tag_name("line") && n.attribute("data-rv-jump").is_some())) {
                        continue;
                    }
                    (hash, n.descendants().filter(|c| c.has_tag_name("line")).collect())
                };
                let lines = strokes.into_iter().map(|l| (num(l, "x1"), num(l, "y1"), num(l, "x2"), num(l, "y2"))).collect();
                let exit_stub = n.attribute("data-rv-exit-stub").is_some() || n.descendants().any(|c| c.attribute("data-rv-exit-stub").is_some());
                let label = n.attribute("data-rv-label").unwrap_or(&var).to_owned();
                fig.segs.push(Seg { id, var, label, hash, main: kind == "line", state: a("data-rv-state"), tip: plain(&a("data-tooltip-text")), lines, exit_stub });
            }
            "arrow" => {
                let columns = fig.geo.arrow_column_hashes(&id).map(|(a, b)| (a.to_owned(), b.to_owned()));
                fig.arrows.push(Arrow {
                    id, var,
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
            "header" => {
                fig.header_x.entry(hash).or_insert(num(n, "x"));
                fig.header_vars.insert(var);
            }
            "bracket" => {
                fig.ref_hashes.insert(hash);
            }
            _ => {}
        }
    }
    // (V2: a stroke painted without an id reaches the mark it leads to, as
    // an exit's stub does, and states nothing. A dashed one shows no value.)
    fig.bare = super::geometry::bare_strokes(&doc);
    for b in fig.bare.iter().filter(|b| !b.dashed) {
        fig.segs.push(Seg { id: "bare".into(), var: String::new(), label: String::new(), hash: b.hash.clone(), main: false, state: "full_privilege".into(),
            tip: String::new(), lines: b.lines.iter().map(|&((x1, y1), (x2, y2))| (x1, y1, x2, y2)).collect(), exit_stub: true });
    }
    fig
}

/// How a column's segment meets a dot at (x, y): (reaches it, continues
/// from it). A dot's circle has radius 5 and a hollow segment's two sides
/// sit 1.75 px either side of the centre, so ends within 4.6 px count
/// for the usual tall approaches and departures. Also count an arm's
/// exact center-line contact, including on a gray inactive stroke.
fn meets(seg: &Seg, x: f64, y: f64) -> (bool, bool) {
    const TOL: f64 = 4.6;
    let (mut reach, mut cont) = (false, false);
    if !seg.main && !seg.hash.is_empty() {
        let center = match seg.lines.as_slice() {
            &[(x1, y1, x2, y2)] => Some(((x1, y1), (x2, y2))),
            &[(x1, y1, x2, y2), (x3, y3, x4, y4)] => {
                Some((((x1 + x3) / 2.0, (y1 + y3) / 2.0), ((x2 + x4) / 2.0, (y2 + y4) / 2.0)))
            }
            _ => None,
        };
        if let Some((from, to)) = center.filter(|&(from, to)| {
            from.1 != to.1 && off_piece((x, y), from, to) <= 0.5
        }) {
            reach = from.1.min(to.1) < y;
            cont = from.1.max(to.1) > y;
        }
    }
    for &(x1, y1, x2, y2) in &seg.lines {
        let (x1, y1, x2, y2) = if y1 > y2 { (x2, y2, x1, y1) } else { (x1, y1, x2, y2) };
        if (x1 - x2).abs() < 0.01 && (x1 - x).abs() <= TOL && y1 + 2.0 < y && y < y2 - 2.0 {
            reach = true;
            cont = true;
        }
        if (x2 - x).powi(2) + (y2 - y).powi(2) <= TOL * TOL && y1 < y - 2.0 {
            reach = true;
        }
        if (x1 - x).powi(2) + (y1 - y).powi(2) <= TOL * TOL && y2 > y + 2.0 {
            cont = true;
        }
    }
    (reach, cont)
}

/// Whether a (nearly) level way, with or without an id, comes in to the side of
/// `d` (V2: from a guard's test to where its loan ends if it fails). It
/// must touch the dot, and come from a dot of the column on the same row.
fn guard_way_back(fig: &Fig, d: &Dot) -> bool {
    // The level strokes on the dot's row, as spans of x. Two that meet are
    // one: half the way is the guarded arm's, half the next arm's.
    let mut level: Vec<(f64, f64)> = fig.segs.iter().filter(|s| s.hash == d.hash).flat_map(|s| s.lines.iter().copied())
        .chain(fig.bare.iter().filter(|b| b.hash == d.hash).map(|b| (b.a.0, b.a.1, b.b.0, b.b.1)))
        // (It may sink a few pixels, to make room for an arrow. Where it
        // crosses another lane of the column it hops: a half circle of short
        // pieces, 9 px up.)
        .filter(|&(x1, y1, x2, y2)| {
            let level = [y1, y2].iter().all(|y| (d.y - 6.0..=d.y + 2.0).contains(y))
                && (y1 - y2).abs() <= 6.0 && (x1 - x2).abs() > 2.0;
            let hop = [y1, y2].iter().all(|y| (d.y - 11.0..=d.y + 2.0).contains(y))
                && (x1 - x2).hypot(y1 - y2) <= 6.0;
            level || hop
        })
        .map(|(x1, _, x2, _)| (x1.min(x2), x1.max(x2))).collect();
    level.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut spans: Vec<(f64, f64)> = Vec::new();
    for (l, r) in level {
        match spans.last_mut() {
            Some(last) if l <= last.1 + 0.5 => last.1 = last.1.max(r),
            _ => spans.push((l, r)),
        }
    }
    let covers = |&(l, r): &(f64, f64), x: f64| l - 4.6 <= x && x <= r + 4.6;
    spans.iter().any(|s| covers(s, d.x) && fig.dots.iter().any(|p| p.hash == d.hash
        && p.circles.iter().any(|c| (d.y - 6.0..=d.y + 2.0).contains(&c.1) && (c.0 - d.x).abs() > 10.0 && covers(s, c.0))))
}

// ─── The invariants ─────────────────────────────────────────────────

/// Events that give a column a value (or a borrow).
const INIT: &[&str] = &[
    "acquire", "copy", "static_borrow", "mutable_borrow", "init_ref_param",
    "loop_maybe_init", "loop_exit_kept", "or_alt_borrow",
];
/// Events after which a column holds nothing.
const END: &[&str] = &[
    "move", "owner_go_out_of_scope", "ref_go_out_of_scope", "manually_drop_by_hand",
    "loop_exit_move", "or_alt_move", "closure_call", "loop_iterator_drop", "owner_drop_unless_returned",
];
/// Marks that truly end the one drawn pass of a loop (D13, D30): "x still
/// holds its resource where the loop goes back to its start". The column
/// still holds its value there, so this is not an `END`, but nothing more is
/// drawn for that pass: a column may end on it.
const PASS_END: &[&str] = &["loop_end"];
/// A column's last mark after which, by the plugin's reading of MIR (T5),
/// nothing of its place is left to state: no scope end of it runs after
/// the mark (`runs_no_further`: its last use before a call that never
/// returns or a loop nothing leaves), or the mark is an exit's scope end
/// and no normal path reaches the scope end (`exits_only`: every scope end
/// that runs is an exit's, stated on the column). Not an `END` (the place
/// may still hold its value there), but a column may end on it.
/// (V2: a static is never dropped, so the dot of its value is all there is
/// of it.)
const ENDS_STATED: &[&str] = &["runs_no_further", "exits_only", "static_init"];
/// Uses of a column's value.
const USE: &[&str] = &["static_lend", "mutable_lend", "duplicate", "move", "or_alt_lend"];
/// Ends of a borrow (the column's own, or a loan of it).
const BORROW_END: &[&str] = &["static_die", "mutable_die", "static_reacquire", "mutable_reacquire"];
/// Drops of something that came out of the column (a temporary, the
/// tuple a scrutinee built, a `for` loop's iterator): they're drawn on
/// the column after its value left it.
const TEMP_DROPS: &[&str] = &["tuple_temp_drop", "loop_iterator_drop", "temporary_drop"];
/// Events after which a column may or may not hold its value (a drop flag
/// decides): a join or a loop exit that moved it on some paths.
const MAYBE_EVENTS: &[&str] = &["loop_exit_move", "loop_maybe_init", "or_alt_move", "owner_drop_if_try_returns"];
/// What a dot says when the column may have been moved (a join after a
/// conditional move, `break a` out of a loop). The join dot carries no
/// structured mark for it.
const MAYBE_PHRASES: &[&str] = &[
    "moved in at least one branch", "may have been moved", "may have no value after",
    "moved out in at least one branch",
];

/// A move of what a Box points to (`let s = *b;`): the Box itself stays,
/// and the moved value is no longer its responsibility. Its dot names `*b`.
fn contents_moved(d: &Dot) -> bool {
    // A standalone move can also describe a conditional payload move.
    // On a compound dot, look for the payload-move clause among the
    // preceding borrow and release clauses.
    let payload = format!("{}'s ", d.label);
    d.tip.starts_with('*') || d.tip.split(" / ").any(|part| {
        let part = part.trim_start_matches("• ");
        part.starts_with('*') && part.trim_start_matches('*').starts_with(&payload)
            && part.contains(" is moved")
    })
}

/// `b = Box::new(*b);` (#1423): the right-hand side moves what the Box
/// points to out first. The move names `*b` and the assignment explains
/// why the old Box doesn't drop the moved value.
fn reboxes_contents(d: &Dot) -> bool {
    d.tip.split(" / ").any(|part| part.trim_start_matches("• ").starts_with(&format!("*{}'s ", d.label)))
        && d.tip.contains("contents were moved out earlier, so the previous Box doesn't drop them")
}

/// A slice pattern's move of some elements out of an array that keeps
/// the rest (`[c, _] => …`, #1285), or the join after branches that did:
/// the array's line goes on, holding the elements left. Its dot names
/// the elements (`pair[0]'s resource is moved`).
fn elems_moved(d: &Dot) -> bool {
    d.tip.trim_start_matches("• ").starts_with(&format!("{}[", d.label))
        // (An element of a Box's array, `(*b)[0]`, G1: "(*b)[0]'s resource is
        // moved to first (part of b's resource)".)
        || d.tip.split(" / ").any(|part| {
            let part = part.trim_start_matches("• ");
            part.starts_with(&format!("(*{})[", d.label)) && part.contains(&format!("(part of {}'s ", d.label))
        })
}

/// A move of part of a temporary's value, which keeps the rest (#1386: a
/// pattern's move out of a scrutinee temporary; "x.0 is moved out of x into
/// a; x keeps the rest"): its line goes on to its drop.
fn temp_keeps_rest(d: &Dot) -> bool {
    d.tip.contains(" keeps the rest") && (d.tip.contains("'s value into ") || d.tip.contains(" is moved out of "))
}

const WHOLE_RESTRICTED: &str = "can't be used as a whole";

/// V2's form of `WHOLE_RESTRICTED`, about the column itself: "p.a was
/// moved out, so you can’t use p as a whole."
/// (A name shared by two bindings has its line: "a₂(L3)".)
fn whole_restricted_v2(segment: &Seg) -> bool {
    segment.tip.split(&format!("ou can’t use {}", segment.label)).skip(1).any(|rest| {
        let rest = rest.strip_prefix("(L").and_then(|r| r.trim_start_matches(|c: char| c.is_ascii_digit()).strip_prefix(')')).unwrap_or(rest);
        rest.starts_with(" as a whole")
    })
}

/// V2, of a Box whose contents were moved out.
fn contents_restricted_v2(segment: &Seg) -> bool {
    let says = |rest: &str| segment.tip.contains(&format!("You can’t read {}, but {rest}", segment.label));
    segment.tip.contains(" moved out. ") && (says("it still owns its allocation.") || says("you still own the Box."))
}

fn describes_partial_move(segment: &Seg) -> bool {
    segment.tip.contains(WHOLE_RESTRICTED) || whole_restricted_v2(segment)
        // (every field moved out: rustc still calls the whole partially moved)
        || segment.tip.contains(" is partially moved: ") && segment.tip.contains("nor any of its fields can be used")
        || segment.tip.contains("still owns part of its value")
        || (segment.tip.contains("The pattern moved ") && segment.tip.contains("payload out; nothing is left"))
}

/// A route caption describes the control edge, not the value on it. Only
/// the complete caption on a diagonal has this role: appended claims and
/// actual vertical ownership intervals still need the restriction.
fn route_caption(segment: &Seg) -> bool {
    !segment.main && !segment.lines.is_empty()
        && segment.lines.iter().all(|&(x1, _, x2, _)| (x1 - x2).abs() > 0.01)
        && segment.tip.strip_prefix("Start of the ")
            .and_then(|s| s.strip_suffix(" arm.").or_else(|| s.strip_suffix(" branch.")))
            .or_else(|| segment.tip.strip_prefix("Entering the path where ").and_then(|s| s.strip_suffix('.')))
            .is_some_and(|label| !label.is_empty() && !label.contains(" / ") && !label.contains(". "))
}

/// Follow the painted route to its claim. Model metadata alone cannot
/// establish a connection. Stop at a drawn initialization: the restriction
/// belongs to the preceding value, not the newly assigned one.
fn restricted_continuation(fig: &Fig, segment: &Seg, seen: &mut HashSet<String>) -> bool {
    if !route_caption(segment) { return segment.tip.contains(WHOLE_RESTRICTED); }
    if !seen.insert(segment.id.clone()) { return false; }
    let n = segment.lines.len() as f64;
    let (x, y) = segment.lines.iter().map(|&(x1, y1, x2, y2)| {
        if y1 > y2 { (x1, y1) } else { (x2, y2) }
    }).fold((0.0, 0.0), |(x, y), (a, b)| (x + a / n, y + b / n));
    if fig.dots.iter().any(|d| d.hash == segment.hash && d.has_any(INIT)
        && (d.x - x).hypot(d.y - y) < 0.5) { return true; }
    let next: Vec<_> = fig.segs.iter().filter(|s| s.hash == segment.hash && s.live()
        && !s.gray() && s.id != segment.id && meets(s, x, y).1).collect();
    !next.is_empty() && next.into_iter().all(|s| restricted_continuation(fig, s, &mut seen.clone()))
}

/// A payload move can share the generic `move` tag with a whole move.
/// Read the painted continuation's restriction when the dot describes a
/// pattern transfer or leaves the kind of move unspecified.
fn payload_move(d: &Dot, restricted: bool) -> bool {
    contents_moved(d) || elems_moved(d) || temp_keeps_rest(d) || restricted && d.moves_part
        || restricted && d.tip.split(" / ").any(|clause| {
            // (A D20 note ends with its sentence's period.)
            let clause = clause.trim_start_matches("• ").trim_end_matches('.');
            // (mf5, G3: an or-pattern alternative's move, "When t.0 is
            // true: Part of t's resource (t.1.0) is moved to x".)
            let clause = clause.strip_prefix("When ").and_then(|rest| rest.split_once(": ")).map_or(clause, |(_, c)| c);
            // (txfix17: and a path the clause names first, "On this
            // control-flow path: Part of p.0's resource (…) is moved to s".)
            let clause = ["On ", "If "].iter().find_map(|w| clause.strip_prefix(w)).and_then(|rest| rest.split_once(": ")).map_or(clause, |(_, c)| c);
            clause.ends_with(" is moved")
                || clause.starts_with("Part of ") && clause.contains(" is moved")
                // (An element's or field's move the clause itself calls a
                // part: "arr[0]'s resource is moved to a (part of arr's
                // resource)", after a guard's borrow on one dot.)
                || clause.contains(" is moved") && clause.contains(&format!("(part of {}'s ", d.label))
                || clause.starts_with("The pattern moves ")
                || clause.starts_with("Move from the value inside ")
        })
}

fn says_maybe_moved(d: &Dot) -> bool {
    MAYBE_PHRASES.iter().any(|p| d.tip.contains(p))
}

/// What a scope end says when only part of the value is left to drop,
/// or a drop flag decides: a struct whose fields were moved out (one
/// in a `match` arm, an or-pattern binding from either field, one a
/// `loop` moves on some rounds), a value a branch or a `break` moved
/// on some paths only, a Box re-boxed on some paths. The column rightly
/// stops where the (partial or maybe) move made the whole unusable, and
/// the drop of what's left is stated on its own dot below, which no
/// line reaches. (A Box whose contents were moved out says "Its
/// contents were moved out earlier";
/// `contents_moved` covers it.)
// (A conditional drop says "drop flag" or "... here only if ...": not the
// Rc note's "the shared value is dropped only if that was its last Rc",
// which is about the pointee, not whether the handle is dropped.)
const PARTIAL_DROP_PHRASES: &[&str] = &["drop flag", "here only if", "Any remaining initialized fields that need dropping", "moved out earlier, so only", "Whatever it still holds (if anything)"];
/// A move drawn on the column's own line that says it happens on some
/// paths only (`break f` in a loop whose value is returned, #1171).
const CONDITIONAL_MOVE_PHRASES: &[&str] = &["if the loop ended with"];

fn states_partial_drop(d: &Dot) -> bool {
    PARTIAL_DROP_PHRASES.iter().any(|p| d.tip.contains(p)) && !d.tip.contains("Its contents were moved out earlier")
}

/// `break k` out of a `loop` is drawn where the loop ends, on the dot
/// where `k` goes out of scope on the iterations that don't break
/// (#431, #1156). When the body moves `k` on those iterations
/// (`take(k)` after the `if … { break k; }`), its line has ended above,
/// but on the iteration that breaks it still held its value.
/// The same for a local of a labeled block carried out by one of its ways
/// out, drawn where the block ends (#1288: "k's resource is moved to r if
/// the block ended with break 'blk k").
fn break_out_move(d: &Dot) -> bool {
    d.has("move") && (d.tip.contains("break that ends the loop") || d.tip.contains("the loop can end with break ") || block_local_break_move(d) || loop_break_alt_move(d))
}

/// A move of a labeled block's local by one of the block's ways out
/// (#1288): on the paths that leave the block another way, the local is
/// still there, and dropped where the block ends, below.
fn block_local_break_move(d: &Dot) -> bool {
    d.has("move") && d.tip.contains("if the block ended with")
        && !d.tip.contains("may have been moved")
}

/// The move by one `break` of a variable every other way out of the
/// `loop` moves too, on the way there (`loop { if c { break s; } break
/// id(s); }`, #1504): drawn where the loop ends, after that move.
fn loop_break_alt_move(d: &Dot) -> bool {
    d.has("move") && d.tip.contains("if the loop ended with")
        && !d.tip.contains("may have been moved")
}

/// Line `line` of `src` is a `for` loop's head (`for x in r {`,
/// `'outer: for x in r {`).
fn is_for_head(src: &str, line: u32) -> bool {
    let Some(l) = src.lines().nth((line as usize).wrapping_sub(1)) else { return false };
    let l = l.trim_start();
    let l = match l.strip_prefix('\'') {
        Some(rest) => rest.split_once(':').map_or(l, |(_, r)| r.trim_start()),
        None => l,
    };
    l.starts_with("for ") && l.contains(" in ")
}

/// Every violation in one timeline: (invariant, what and where).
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

pub fn check(fig: &Fig, src: &str) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = super::geometry::check(&fig.geo);
    if !fig.missing_boundaries.is_empty() {
        out.push(("fact-boundary", fig.missing_boundaries.clone()));
    }
    // `// rustviz: skip` hides a line's events (the fixture asks for an
    // incomplete picture), so a column can look used before it has a value.
    let skip = src.contains("rustviz: skip");

    let mut live: HashMap<&str, Vec<&Seg>> = HashMap::new();
    for s in fig.segs.iter().filter(|s| s.live()) {
        live.entry(s.hash.as_str()).or_default().push(s);
    }
    let mut dots_of: HashMap<&str, Vec<&Dot>> = HashMap::new();
    for d in &fig.dots {
        dots_of.entry(d.hash.as_str()).or_default().push(d);
    }
    for ds in dots_of.values_mut() {
        ds.sort_by(|a, b| a.y.total_cmp(&b.y));
    }
    let meets_col = |d: &Dot| {
        let (mut r, mut c) = (false, false);
        for s in live.get(d.hash.as_str()).into_iter().flatten() {
            // (A mark of two circles is reached at either; the line that
            // goes on from it leaves the last one.)
            let at = |&(x, y): &(f64, f64)| meets(s, x, y);
            let (a, b) = (d.circles.iter().any(|c| at(c).0), d.circles.last().is_some_and(|c| at(c).1));
            // Gray padding draws an approach along that arm. It carries no
            // claim that the dot's value remains usable after the event.
            r |= a;
            c |= b && !s.gray() && !s.exit_stub;
        }
        (r, c)
    };

    // The dashed line that reaches `d` says that a part was moved out.
    let partly_left = |d: &Dot| fig.segs.iter().any(|s| s.hash == d.hash && s.state.ends_with("_uninit") && meets(s, d.x, d.y).0
        && (whole_restricted_v2(s) || contents_restricted_v2(s)));
    let on_main = |d: &Dot| fig.header_x.get(&d.hash).is_some_and(|x| (x - d.x).abs() < 1.0);
    // A move of the whole value on the column's own line, on every path
    // as drawn: after it, a scope end that says part of the value is
    // left, or that a drop flag decides, contradicts the picture (the
    // reason the value may still be there isn't drawn).
    let whole_move = |p: &Dot| p.has("move") && on_main(p) && !contents_moved(p)
        && !p.tip.starts_with("The pattern moves part of ")
        && !says_maybe_moved(p) && !CONDITIONAL_MOVE_PHRASES.iter().any(|c| p.tip.contains(c));
    for d in &fig.dots {
        let (reached, continues) = meets_col(d);
        let inits = d.has_any(INIT);
        let split_or_join = d.has_any(&["branch", "branch_join"]);
        let earlier: Vec<&&Dot> = dots_of[d.hash.as_str()].iter().filter(|p| p.y < d.y).collect();
        // A join that some arm reaches holding the value but no line leaves:
        // other arms (that reach it) don't hold it, so it may hold one or not.
        let maybe = earlier.iter().any(|p| p.has_any(MAYBE_EVENTS) || says_maybe_moved(p)
            || (p.has("branch_join") && meets_col(p) == (true, false)));

        if !reached && !inits && !split_or_join && !skip {
            // `for x in r` (r a `&mut`) moves r into the loop's iterator,
            // which holds r's loan until the loop ends; that end is drawn
            // on r's column (the `for` loop has none, #1129).
            let into_for = fig.ref_hashes.contains(&d.hash)
                && earlier.iter().rev().find(|p| p.has_any(END))
                    .is_some_and(|p| p.has("move") && is_for_head(src, p.line));
            let uses = d.events.iter().any(|e| USE.contains(&e.as_str()) && !(e == "move" && break_out_move(d)));
            // (V2: a second element moved out by the next pattern, `let [a, _]
            // = x; let [_, b] = x;`: the dashed line that comes in says that
            // only a part was moved out before.)
            let uses = uses && !(d.moves_part && d.events == ["move"]
                && earlier.iter().rev().find(|p| p.has("move") || p.has_any(INIT)).is_some_and(|p| p.has("move") && p.moves_part)
                && partly_left(d));
            // (V2: a guard's level way back, to where its loan ends.)
            let maybe = maybe || guard_way_back(fig, d);
            // A maybe-moved value can't be used, but a loan of it can still end.
            if uses || (d.has_any(BORROW_END) && !maybe && !into_for) {
                out.push(("event-on-dead-column", d.describe()));
            }
            if d.drop && !d.has_any(TEMP_DROPS) {
                let box_contents = earlier.iter().rev().find(|p| p.has("move")).is_some_and(|p| contents_moved(p));
                // (Only a whole move the column gets no new value after:
                // `drop(p); p = Pair { .. };` gives the fields back, #1577.)
                let partial = states_partial_drop(d)
                    && !earlier.iter().rev().find(|p| p.has_any(END) || p.has_any(INIT))
                        .is_some_and(|p| whole_move(p) && !INIT.iter().any(|i| p.pos(i) > p.pos("move")));
                // Assigned on every path that runs, so the value is there to
                // drop, but drawn unusable (dashed) because the borrow checker
                // also checks an unreachable path that skips the assignment
                // (an irrefutable `if let`'s dead `else`, design Q5, #1867).
                // The same applies to a value moved only on an imaginary
                // edge: its dashed incoming line still carries a runtime drop.
                let held_at_runtime = fig.segs.iter().any(|s| s.hash == d.hash && meets(s, d.x, d.y).0
                    && (s.tip.contains("is assigned on every path that runs") || s.tip.contains("still holds its value at runtime")));
                // (V2: the dashed line that comes in says itself that only a
                // part was moved out; the rest is there to drop.)
                // (Or that line has no text, and the last move, stated on
                // its dot, took a part.)
                let part_left = partly_left(d) || earlier.iter().rev().find(|p| p.has("move") || p.has_any(INIT)).is_some_and(|p| p.has("move") && p.moves_part)
                    && fig.segs.iter().any(|s| s.hash == d.hash && s.state.ends_with("_uninit") && s.tip.is_empty() && meets(s, d.x, d.y).0);
                if !maybe && !box_contents && !partial && !held_at_runtime && !part_left {
                    out.push(("drop-without-value", d.describe()));
                }
            }
        }
        let outgoing = || live.get(d.hash.as_str()).into_iter().flatten()
            .copied().filter(|s| !s.gray() && !s.exit_stub && meets(s, d.x, d.y).1);
        if continues && !inits && d.has_any(END) && !split_or_join {
            let restricted = outgoing().all(|s| describes_partial_move(s) || contents_restricted_v2(s));
            let ends_here = d.events.iter().any(|event| match event.as_str() {
                "move" => !payload_move(d, restricted) && !block_local_break_move(d),
                "loop_exit_move" => false,
                event => END.contains(&event),
            });
            // A summary reports what earlier paths did. If a live segment
            // continues, its tooltip must still state the restriction.
            let contradicts_summary = d.has("loop_exit_move") && !restricted;
            if ends_here || contradicts_summary {
                out.push(("line-after-column-ends", d.describe()));
            }
        }
        if d.has("branch_join") && says_maybe_moved(d) && continues && !inits && !elems_moved(d) {
            // A partially moved aggregate can still carry its remaining
            // fields. Its trunk must state the same whole-value restriction.
            let partial = d.tip.contains(WHOLE_RESTRICTED)
                && outgoing().all(|s| restricted_continuation(fig, s, &mut HashSet::new()));
            if !partial {
                out.push(("owner-after-maybe-moved-join", d.describe()));
            }
        }
        if let (Some(m), Some(r)) = (d.pos("move"), d.pos("owner_drop_at_reassign")) {
            let intervening_store = d.pos("acquire").is_some_and(|a| m < a && a < r)
                && d.tip.contains("The right-hand side moved this place's old value before the stores.");
            if m < r && !reboxes_contents(d) && !intervening_store {
                out.push(("drop-of-moved-value-at-reassign", d.describe()));
            }
        }
        // (What the row plans' "past-stop" and "dead-reference" asked of
        // metadata that is gone: a reference's line ends at its last use.)
        if d.has_any(&["static_die", "mutable_die"]) && !inits && !split_or_join {
            for s in outgoing().filter(|s| dots_of[d.hash.as_str()].iter()
                .any(|e| e.y > d.y + 2.0 && e.events == ["ref_go_out_of_scope"] && meets(s, e.x, e.y).0)) {
                out.push(("reference-after-its-borrow", format!("{} after {}", s.id, d.describe())));
            }
        }
        // A whole struct moved away from its own column (not in an arm).
        // (V2: `'blk: { if c { break 'blk p.a; } p.b }` ends p's column at
        // p.b's move, and says so. p.a is still held on that path.)
        if d.has("move") && !d.moves_part && !inits && !continues && on_main(d) && !contents_moved(d) && !d.var.contains('.') {
            let prefix = format!("{}.", d.var);
            for s in fig.segs.iter().filter(|s| s.main && s.live() && s.var.starts_with(&prefix)) {
                if s.lines.iter().any(|&(_, y1, _, y2)| y1.min(y2) <= d.y + 0.5 && y1.max(y2) > d.y + 2.0) {
                    out.push(("field-outlives-moved-struct", format!("{} after {}", s.id, d.describe())));
                }
            }
        }
    }

    // Bind lender-side issuance claims by body and exact loan, including
    // projected loans drawn on another column. Labels and display order do
    // not identify a loan. A merged start with several kinds is ambiguous.
    let mut issued: BTreeMap<(u32, String), BTreeSet<String>> = BTreeMap::new();
    for d in &fig.dots {
        let Some(body) = d.identity.body else { continue };
        let kinds: BTreeSet<String> = d.events.iter().filter_map(|e| match e.as_str() {
            "static_lend" => Some("static".to_owned()),
            "mutable_lend" => Some("mutable".to_owned()),
            _ => None,
        }).collect();
        if kinds.is_empty() { continue; }
        for loan in &d.identity.issued {
            issued.entry((body, loan.clone())).or_default().extend(kinds.iter().cloned());
        }
    }
    for a in &fig.arrows {
        let Some(body) = a.identity.body else { continue };
        let kind = match a.event.as_str() {
            "static_borrow" => "static",
            "mutable_borrow" => "mutable",
            _ => continue,
        };
        for loan in &a.identity.issued {
            issued.entry((body, loan.clone())).or_default().insert(kind.to_owned());
        }
    }

    // A column's borrows end as the kind they started. Except a reborrow
    // through a reference that's re-pointed while the reborrow is live
    // (`let first = &*r; r = &mut b;`, #1182): r's old loan of `a` lasts
    // as long as `first` is used, so `first`'s last use gives `a`'s
    // *mutable* loan back (arrows a -> r -> first, then first -> a).
    let via_reborrow = |d: &Dot, e: &str| {
        let kind = e.split('_').next().unwrap_or("");
        let borrow = format!("{kind}_borrow");
        fig.arrows.iter().any(|ret| ret.var == d.var && ret.event == e && ret.line == d.line
            && fig.arrows.iter().any(|lend| lend.var == ret.to && lend.event == borrow && lend.line <= d.line
                && fig.arrows.iter().any(|re| re.var == lend.to && re.to == d.var && re.line <= d.line
                    && matches!(re.event.as_str(), "static_borrow" | "mutable_borrow"))))
    };
    // A reference re-pointed by a copy of another one (`r = r2;`) holds
    // that one's loan from then on, of its kind (#1521): the kinds of the
    // borrows the source's column last drew, at or before the copy.
    let last_borrow_kinds = |var: &str, line: u32| -> BTreeSet<&'static str> {
        let mut ds: Vec<&Dot> = fig.dots.iter().filter(|d| d.var == var && d.line <= line).collect();
        ds.sort_by(|a, b| a.y.total_cmp(&b.y));
        ds.iter().rev()
            .find(|d| d.has_any(&["static_borrow", "mutable_borrow"]))
            .map(|d| d.events.iter().filter_map(|e| match e.as_str() {
                "static_borrow" => Some("static"),
                "mutable_borrow" => Some("mutable"),
                _ => None,
            }).collect())
            .unwrap_or_default()
    };
    for ds in dots_of.values() {
        let (mut borrows, mut lends) = (BTreeSet::new(), BTreeSet::new());
        for d in ds {
            for e in &d.events {
                let kind = e.split('_').next().unwrap_or("");
                match e.as_str() {
                    // (Only a copy of another column's reference into the
                    // reference itself: a call's result copied in keeps the
                    // borrow its own arrow drew, and `*r = y` writes through r.)
                    "copy" if fig.ref_hashes.contains(&d.hash) => {
                        let from: Vec<&Arrow> = fig.arrows.iter()
                            .filter(|a| repoints(a, &d.var, &fig.header_vars) && a.line == d.line)
                            .collect();
                        if !from.is_empty() {
                            borrows = from.iter().flat_map(|a| last_borrow_kinds(&a.var, d.line)).collect();
                        }
                    }
                    "static_borrow" | "mutable_borrow" => { borrows.insert(kind); }
                    "static_lend" | "mutable_lend" => { lends.insert(kind); }
                    "static_die" | "mutable_die" if !borrows.is_empty() && !borrows.contains(kind) && !via_reborrow(d, e) =>
                        out.push(("borrow-kind-mismatch", d.describe())),
                    "static_reacquire" | "mutable_reacquire" => {
                        let wrong = match d.identity.root_end_kind(&issued) {
                            Some(expected) => kind != expected,
                            None => !lends.is_empty() && !lends.contains(kind),
                        };
                        if wrong { out.push(("borrow-kind-mismatch", d.describe())); }
                    }
                    _ => {}
                }
            }
        }
    }

    // Owners end by moving away or going out of scope, saying what's dropped.
    if !skip {
        for (h, ds) in &dots_of {
            if fig.ref_hashes.contains(*h) {
                continue;
            }
            let last = ds.last().unwrap();
            // A scrutinee temporary a binding can empty is one dot that
            // owns nothing; its tooltip states the drop on the paths where
            // no binding takes the value (#1367).
            let taken_temp = ds.len() == 1 && last.has("acquire")
                && last.tip.contains("what the temporary holds is dropped with it");
            // geo10: a column whose whole value was moved out on an earlier
            // dot (its end, stated there) may still get an exit's scope-end
            // mark on the exit's row ("If the loop ends through the `break`
            // at L59, p.bio goes out of scope here; no resource is dropped:
            // its value was moved to b at L58"): that mark states that
            // nothing is dropped, so it doesn't end the column silently.
            let moved_then_exit = last.events.iter().all(|e| e == "exit_path_scope_end")
                && ds[..ds.len() - 1].iter().any(|d| d.has("move"));
            // (V2 sums up on a dot of its own, `scope_end`, where a place
            // goes out of scope that its line already ended before.)
            let summed_up = last.events == ["scope_end"]
                && ds[..ds.len() - 1].iter().rev().find(|d| d.has_any(END) || d.has_any(INIT)).is_some_and(|d| d.has_any(END));
            if !last.has_any(END) && !last.has_any(PASS_END) && !last.has_any(ENDS_STATED) && !moved_then_exit && !summed_up
                && !last.has_any(&["tuple_temp_drop", "temporary_drop", "dead_else_note"]) && !taken_temp {
                out.push(("column-ends-without-scope-end", last.describe()));
            }
        }
    }

    // Arrows.
    out.extend(effects_folded(&fig.arrows).into_iter().map(|w| ("arrow-effects-folded", w)));
    let mut arrows: Vec<&Arrow> = fig.arrows.iter().collect();
    arrows.sort_by_key(|a| a.line);
    let is_borrow = |e: &str| e == "static_borrow" || e == "mutable_borrow";
    for a in &arrows {
        if is_borrow(&a.event) && a.var == a.to {
            out.push(("self-borrow", format!("{}: {}", a.id, a.tip)));
        }
        if a.event != "static_die" && a.event != "mutable_die" {
            continue;
        }
        // `a` gives back what `holder` borrowed from `lender`.
        let (holder, lender) = (&a.var, &a.to);
        let lent: Vec<&&Arrow> = arrows.iter()
            .filter(|b| is_borrow(&b.event) && &b.var == lender && &b.to == holder && b.line <= a.line)
            .collect();
        let shared = a.event == "static_die";
        // (The loans it holds since it was last re-pointed by a copy.)
        let kinds = loan_kinds_into(&arrows, &fig.header_vars, a.from_column(), a.to_column(), a.line, 0);
        let kind = if shared { "static" } else { "mutable" };
        // A single BorrowEnd arrow releases this exact root loan. HoldEnd
        // arrows describe a holder's current value and are not root evidence.
        let expected = (a.identity.ended.len() == 1)
            .then(|| a.identity.root_end_kind(&issued)).flatten();
        if expected.map_or(!kinds.is_empty() && !kinds.contains(kind), |expected| expected != kind) {
            out.push(("borrow-kind-mismatch", format!("{}: {}", a.id, a.tip)));
        }
        if !shared && lent.is_empty() && holder != lender && fig.header_vars.contains(lender) {
            // The loan may have reached `holder` by copies, moves and reborrows.
            let mut from: HashMap<&str, Vec<&str>> = HashMap::new();
            for b in arrows.iter().filter(|b| b.line <= a.line
                && matches!(b.event.as_str(), "static_borrow" | "mutable_borrow" | "copy" | "move")) {
                from.entry(b.to.as_str()).or_default().push(b.var.as_str());
            }
            let mut seen = HashSet::new();
            let mut stack = vec![holder.as_str()];
            let mut traced = false;
            while let Some(n) = stack.pop() {
                if !seen.insert(n) {
                    continue;
                }
                for &s in from.get(n).into_iter().flatten() {
                    traced |= s == lender.as_str();
                    stack.push(s);
                }
            }
            let lender_lent = fig.dots.iter().any(|d| &d.var == lender && d.has("mutable_lend") && d.line <= a.line);
            if !traced && !lender_lent {
                out.push(("return-without-lend", format!("{}: {}", a.id, a.tip)));
            }
        }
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

// ─── Comparing with the known list ──────────────────────────────────

/// What differs between `found` ((snippet, invariant) -> what violates
/// it, for the snippets in `checked`) and `KNOWN_INVARIANT_FAILURES`:
/// one paragraph per new violation, and per listed one that's gone.
pub fn report(found: &BTreeMap<(String, &'static str), Vec<String>>, checked: &HashSet<String>) -> String {
    let known: BTreeMap<(&str, &str), u32> = KNOWN_INVARIANT_FAILURES.iter().map(|(s, i, n)| ((*s, *i), *n)).collect();
    let mut out = String::new();
    for ((snippet, inv), whats) in found {
        if known.contains_key(&(snippet.as_str(), *inv)) {
            continue;
        }
        let why = INVARIANTS.iter().find(|(n, _)| n == inv).map_or("", |(_, w)| *w);
        out.push_str(&format!("\nNEW  {snippet}: {inv} ({why})\n"));
        for w in whats {
            out.push_str(&format!("       {w}\n"));
        }
    }
    for ((snippet, inv), issue) in &known {
        if checked.contains(*snippet) && !found.contains_key(&(snippet.to_string(), *inv)) {
            out.push_str(&format!(
                "\nGONE {snippet}: {inv} (#{issue}) no longer happens. Fixed? Delete its entry from \
                 KNOWN_INVARIANT_FAILURES (and check #{issue}).\n"));
        }
    }
    out
}

/// Every entry names an invariant, and no (snippet, invariant) twice.
pub fn known_list_problems() -> Vec<String> {
    let names: HashSet<&str> = INVARIANTS.iter().map(|(n, _)| *n).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (s, inv, issue) in KNOWN_INVARIANT_FAILURES {
        if !names.contains(inv) {
            out.push(format!("({s}, {inv}, #{issue}) names no invariant"));
        }
        if !seen.insert((*s, *inv)) {
            out.push(format!("({s}, {inv}) is listed twice"));
        }
    }
    out
}

/// The checks on hand-written timelines, so a change to them is tested
/// without the plugin.
#[cfg(test)]
mod unit {
    use super::*;

    fn svg(body: &str, root: &str) -> String {
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\"{root}>{body}</svg>")
    }
    fn dot(var: &str, hash: u32, y: u32, ev: &str, drop: bool, tip: &str) -> String {
        format!("<circle cx=\"70\" cy=\"{y}\" r=\"5\" data-hash=\"{hash}\" data-tooltip-text=\"{tip}\" \
                 data-rv-id=\"{var}@{y}:dot:{ev}\" data-rv-kind=\"dot\" data-rv-event=\"{ev}\" \
                 data-rv-var=\"{var}\"{}/>", if drop { " data-rv-drop=\"true\"" } else { "" })
    }
    fn line(var: &str, hash: u32, y1: u32, y2: u32, state: &str) -> String {
        format!("<line data-hash=\"{hash}\" x1=\"70\" y1=\"{y1}\" x2=\"70\" y2=\"{y2}\" \
                 data-rv-id=\"{var}@{y1}:line:{state}\" data-rv-kind=\"line\" data-rv-state=\"{state}\" \
                 data-rv-var=\"{var}\"/>")
    }
    fn header(var: &str, hash: u32) -> String {
        format!("<text x=\"70\" y=\"35\" data-hash=\"{hash}\" data-rv-id=\"hdr:{var}\" data-rv-kind=\"header\" data-rv-var=\"{var}\">{var}</text>")
    }
    /// The ownership invariants a hand-written timeline violates (these
    /// pictures leave out what doesn't matter to them, so their geometry,
    /// tested in `geometry.rs`, is incomplete).
    fn invs(body: &str) -> Vec<&'static str> {
        check(&parse(&svg(body, "")), "").into_iter().map(|(i, _)| i)
            .filter(|i| !super::super::geometry::INVARIANTS.contains(i)).collect()
    }

    #[test]
    fn a_moved_column_used_again_is_caught() {
        let ok = [header("s", 1), line("s", 1, 95, 155, "full_privilege"), dot("s", 1, 95, "acquire", false, "a"),
                  dot("s", 1, 155, "move", false, "m"), dot("s", 1, 215, "owner_go_out_of_scope", false, "o")].concat();
        assert_eq!(invs(&ok), Vec::<&str>::new());
        let used = [ok.clone(), dot("s", 1, 185, "static_lend static_reacquire", false, "b")].concat();
        assert_eq!(invs(&used), vec!["event-on-dead-column"]);
        let dropped = ok.replace("owner_go_out_of_scope\" data-rv-var=\"s\"/>", "owner_go_out_of_scope\" data-rv-var=\"s\" data-rv-drop=\"true\"/>");
        assert_eq!(invs(&dropped), vec!["drop-without-value"]);
        let on = ok.replace("y2=\"155\"", "y2=\"215\"");
        assert_eq!(invs(&on), vec!["line-after-column-ends"]);
    }

    #[test]
    fn grouped_arm_marks_require_a_painted_approach_on_the_column() {
        // The existing arm-call fixtures witness the move and mutable
        // borrow end. In breakless_loop_return_1041, brk drops b on exit.
        let hollow = r#"<line class="hollow" data-hash="1" x1="68.25" x2="68.25" y1="95" y2="155"/>
            <line class="hollow" data-hash="1" x1="71.75" x2="71.75" y1="95" y2="155"/>"#;
        let lent = r#"<line class="lent" data-hash="1" x1="70" x2="70" y1="95" y2="155"/>"#;
        let mut connected = Vec::new();
        for (state, stroke, event, drop, invariant) in [
            ("full_privilege", hollow, "move", false, "event-on-dead-column"),
            ("revoked_privilege", lent, "mutable_reacquire owner_go_out_of_scope", false, "event-on-dead-column"),
            ("full_privilege", hollow, "owner_go_out_of_scope", true, "drop-without-value"),
        ] {
            let mark = dot("s", 1, 155, event, drop, event);
            let body = |stroke: &str| format!(
                r#"<g data-rv-id="arm" data-rv-kind="branch_line" data-rv-var="s" data-rv-state="{state}">
                    {stroke}<polygon data-hash="1" points="68,95 72,95 72,155 68,155"/>
                </g>{mark}"#
            );
            connected.extend(invs(&body(stroke)).into_iter().map(|kind| (event, kind)));
            assert_eq!(invs(&body("")), [invariant], "{event}, hover polygon alone");
            let another_column = stroke.replace("data-hash=\"1\"", "data-hash=\"2\"");
            assert_eq!(invs(&body(&another_column)), [invariant], "{event}, other column");
        }
        assert!(connected.is_empty(), "{connected:?}");
    }

    #[test]
    fn a_release_needs_contact_with_its_arm_lane() {
        // In aggregate_hold_end_1941::alternatives the else edge ends
        // the shared loan of a before a.clear(). Use that release with
        // reduced SVGs for an interior contact and a short approach.
        let release = dot("a", 1, 155, "static_reacquire", false, "release");
        let scope_end = dot("a", 1, 215, "owner_go_out_of_scope", false, "scope end");
        let arm = |x1, y1, x2, y2, hash, state| format!(
            r#"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" data-hash="{hash}"
                data-rv-id="arm/line" data-rv-kind="branch_line" data-rv-part="line"
                data-rv-var="a" data-rv-state="{state}"/>{release}{scope_end}"#
        );
        let gray = "partial_privilege_gray";
        let hollow = format!(
            r#"<g data-rv-id="arm" data-rv-kind="branch_line" data-rv-state="{gray}" data-rv-var="a">
                <line class="hollow" data-hash="1" x1="46.25" y1="125" x2="90.25" y2="185"/>
                <line class="hollow" data-hash="1" x1="49.75" y1="125" x2="93.75" y2="185"/>
            </g>{release}{scope_end}"#
        );
        // A nearby diagonal, a sibling lane, another column, or an
        // uninitialized stroke cannot be the incoming line for the dot.
        for body in [
            arm(48.75, 125, 92.75, 185, 1, gray),
            arm(92.0, 125, 92.0, 185, 1, gray),
            arm(48.0, 125, 92.0, 185, 2, gray),
            arm(48.0, 125, 92.0, 185, 1, "partial_privilege_uninit"),
            arm(70.0, 155, 92.0, 185, 1, gray),
        ] {
            assert_eq!(invs(&body), ["event-on-dead-column"]);
        }
        assert_eq!([
            invs(&arm(48.0, 125, 92.0, 185, 1, gray)),
            invs(&arm(66.0, 154, 70.0, 155, 1, "partial_privilege")),
            invs(&hollow),
        ], [Vec::<&str>::new(), Vec::new(), Vec::new()]);
    }

    #[test]
    fn a_payload_move_allows_only_a_restricted_continuation() {
        let start = [
            header("p", 1), line("p", 1, 95, 155, "full_privilege"),
            dot("p", 1, 95, "acquire", false, "init"),
        ].concat();
        let plain = line("p", 1, 155, 215, "full_privilege");
        let partial = plain.replace("/>",
            " data-tooltip-text=\"Part of p was moved out, so p can't be used as a whole\"/>");
        let all_fields = plain.replace("/>",
            " data-tooltip-text=\"p is partially moved: p.0 and p.1 were moved out, so neither p nor any of its fields can be used; nothing is left in p to drop\"/>");
        for (event, title) in [
            ("move", "p's resource is moved"),
            ("loop_exit_move", "p may have been moved"),
        ] {
            let mark = dot("p", 1, 155, event, false, title);
            assert!(!invs(&format!("{start}{mark}{partial}")).contains(&"line-after-column-ends"));
            assert!(!invs(&format!("{start}{mark}{all_fields}")).contains(&"line-after-column-ends"));
            assert!(invs(&format!("{start}{mark}{plain}")).contains(&"line-after-column-ends"));
        }
        let scope = dot("p", 1, 155, "move owner_go_out_of_scope", false,
            "p's resource is moved / p goes out of scope");
        assert!(invs(&format!("{start}{scope}{partial}")).contains(&"line-after-column-ends"));
    }

    #[test]
    fn a_field_may_outlive_only_a_part_move() {
        let page = |effect: &str| [
            header("p", 1), header("p.a", 2),
            dot("p", 1, 95, "acquire", false, "init"), dot("p.a", 2, 95, "acquire", false, "init"),
            line("p", 1, 95, 155, "full_privilege"), line("p.a", 2, 95, 215, "full_privilege"),
            dot("p", 1, 155, "move", false, "moving p.b out").replacen("<circle ", &format!("<circle data-rv-effect=\"{effect}\" "), 1),
        ].concat();
        let outlives = |effect: &str| invs(&page(effect)).contains(&"field-outlives-moved-struct");
        assert!(page("x").contains("data-rv-effect"));
        assert!(!outlives("Move@bb3[1]/_4.1"));
        assert!(outlives("Move@bb3[1]/_4"));
        // The whole moved on another path of the same dot.
        assert!(outlives("Move@bb3[1]/_4.1 Move@bb5[1]/_4"));
    }

    /// t5a: a guarded slice arm's one dot states the guard's borrow, its
    /// end and the element's move (`[a, _] if c => …`): the move clause
    /// calls the element part of the whole, and the line that goes on says
    /// the whole can't be used. A whole move on such a dot is still caught.
    #[test]
    fn a_part_move_after_a_guard_borrow_allows_a_restricted_continuation() {
        let start = [
            header("p", 1), line("p", 1, 95, 155, "full_privilege"),
            dot("p", 1, 95, "acquire", false, "init"),
        ].concat();
        let partial = line("p", 1, 155, 215, "full_privilege").replace("/>",
            " data-tooltip-text=\"p is partially moved: p[0] was moved out, so p can't be used as a whole\"/>");
        let lent = "p's resource is immutably borrowed by a reference / On the [a, _] path: p's resource is no longer immutably borrowed";
        let part = dot("p", 1, 155, "static_lend static_reacquire move", false,
            &format!("{lent} / p[0]'s resource is moved to a (part of p's resource)"));
        assert!(!invs(&format!("{start}{part}{partial}")).contains(&"line-after-column-ends"));
        // (Mutation control: the same dot moving the whole value.)
        let whole = dot("p", 1, 155, "static_lend static_reacquire move", false, &format!("{lent} / p's resource is moved to a"));
        assert!(invs(&format!("{start}{whole}{partial}")).contains(&"line-after-column-ends"));
    }

    #[test]
    fn a_partial_join_requires_the_outgoing_trunk_to_show_the_restriction() {
        let title = "p may be partially moved: p.0 may have been moved out, so p can't be used as a whole";
        let outgoing = line("p", 1, 155, 215, "full_privilege");
        let start = [header("p", 1), line("p", 1, 95, 155, "full_privilege"),
            dot("p", 1, 95, "acquire", false, "init"), dot("p", 1, 155, "branch_join", false, title)].concat();
        assert!(invs(&format!("{start}{outgoing}")).contains(&"owner-after-maybe-moved-join"));
        let outgoing = outgoing.replace("/>", &format!(" data-tooltip-text=\"{title}\"/>"));
        assert!(!invs(&format!("{start}{outgoing}")).contains(&"owner-after-maybe-moved-join"));
    }

    #[test]
    fn a_missing_fact_boundary_is_caught() {
        assert_eq!(check(&parse(&svg("", r#" data-rv-fact-boundary="s@L4:receipt""#)), ""),
            vec![("fact-boundary", "s@L4:receipt".to_owned())]);
    }

    #[test]
    fn a_mismatched_borrow_kind_is_caught() {
        let r = [header("r", 2), line("r", 2, 95, 155, "full_privilege"),
                 dot("r", 2, 95, "mutable_borrow", false, "b"), dot("r", 2, 155, "static_die ref_go_out_of_scope", false, "e")].concat();
        assert_eq!(invs(&r), vec!["borrow-kind-mismatch"]);
    }

    /// MIR for borrow_stored_through_local_ref has &mut _3, followed by
    /// &_3.0. These are distinct loans even when the parent column states
    /// both releases. K327 similarly releases the newly assigned loan.
    #[test]
    fn exact_root_loans_do_not_inherit_column_history() {
        let bind = |mark: String, body: u32, effect: &str| mark.replace("/>", &format!(
            r#" data-rv-site="{body}:1" data-rv-effect="{effect}"/>"#));
        let old = bind(dot("h", 1, 95, "mutable_lend", false, "mutable lend"), 10, "Borrow@bb0[0]/loan0");
        let field = bind(dot("field", 2, 125, "static_lend", false, "shared lend"), 10, "Borrow@bb1[0]/loan1");
        let end = bind(dot("h", 1, 155, "static_reacquire", false, "shared release"), 10,
            "BorrowEnd@bb2[0]~bb3[0]/loan1");
        let wrong = end.replace("static_reacquire", "mutable_reacquire");
        let mismatch = |s: &str| invs(s).contains(&"borrow-kind-mismatch");
        assert!(!mismatch(&format!("{old}{field}{end}")));
        assert!(mismatch(&format!("{old}{field}{wrong}")));
        // The same loan index in another body proves nothing here.
        assert!(mismatch(&format!("{old}{}{end}", field.replace("10:1", "11:1"))));
        // A holder stopping use is not a release of the lender restriction.
        assert!(mismatch(&format!("{old}{field}{}", end.replace("BorrowEnd@", "HoldEnd@"))));
        let root = bind(arrow("s", "old", "mutable_borrow", 1), 10, "Borrow@bb0[0]/loan0");
        let new = bind(arrow("s", "new", "static_borrow", 2), 10, "Borrow@bb1[0]/loan1");
        let release = bind(arrow("old", "s", "static_die", 3), 10, "BorrowEnd@bb2[0]~bb3[0]/loan1");
        assert!(!mismatch(&format!("{root}{new}{release}")));
        assert!(mismatch(&format!("{root}{new}{}", release.replace("static_die", "mutable_die"))));
        // Metadata still cannot make the painted geometry connect.
        let gap = line("h", 1, 175, 215, "full_privilege")
            .replace("/>", r#" data-rv-from-site="10:1"/>"#);
        assert!(check(&parse(&svg(&format!("{old}{field}{end}{gap}"), "")), "")
            .iter().any(|(i, _)| *i == "line-starts-nowhere"));
    }

    /// K198: moving p.a on one path prohibits using p as a whole (E0382)
    /// until p.a is assigned. A route caption makes no ownership claim;
    /// the connected arm interval must still carry the restriction.
    #[test]
    fn a_partial_join_follows_route_captions_to_the_actual_claim() {
        let title = "p may be partially moved: p.a may have been moved out, so p can't be used as a whole";
        let start = [header("p", 1), line("p", 1, 95, 155, "full_privilege"),
            dot("p", 1, 95, "acquire", false, "init"),
            dot("p", 1, 155, "branch_join branch", false, title)].concat();
        let route = r#"<line data-hash="1" x1="70" y1="155" x2="90" y2="175"
            data-rv-id="route" data-rv-kind="branch_line" data-rv-part="line"
            data-rv-var="p" data-rv-state="full_privilege"
            data-tooltip-text="Start of the if branch."/>"#;
        let claim = |tip: &str| format!(r#"<line data-hash="1" x1="90" y1="175" x2="90" y2="215"
            data-rv-id="claim" data-rv-kind="branch_line" data-rv-part="line"
            data-rv-var="p" data-rv-state="full_privilege" data-tooltip-text="{tip}"/>"#);
        assert!(!invs(&format!("{start}{route}{}", claim(title))).contains(&"owner-after-maybe-moved-join"));
        assert!(invs(&format!("{start}{route}{}", claim("p is the owner of the resource")))
            .contains(&"owner-after-maybe-moved-join"));
        let lie = route.replace("if branch.", "if branch. p is the owner of the resource");
        assert!(invs(&format!("{start}{lie}{}", claim(title))).contains(&"owner-after-maybe-moved-join"));
        let assigned = dot("p", 1, 175, "acquire", false, "p gets a new value")
            .replace("cx=\"70\"", "cx=\"90\"");
        assert!(!invs(&format!("{start}{route}{assigned}{}", claim("p is the owner of the resource")))
            .contains(&"owner-after-maybe-moved-join"));
        // A model cell cannot excuse a disconnected painted interval.
        let gap = claim(title).replace("y1=\"175\"", "y1=\"185\"")
            .replace("data-rv-id=", "data-rv-cell=\"connected-in-model\" data-rv-id=");
        let violations = check(&parse(&svg(&format!("{start}{route}{gap}"), "")), "");
        assert!(violations.iter().any(|(i, _)| *i == "line-starts-nowhere"));
    }

    fn arrow(from: &str, to: &str, ev: &str, line: u32) -> String {
        let tip = if ev == "copy" { format!("Copy from {from} to {to}") } else { ev.to_owned() };
        format!("<g data-rv-id=\"{from}>{to}@L{line}:arrow:{ev}\" data-rv-kind=\"arrow\" data-rv-var=\"{from}\" \
                 data-rv-to=\"{to}\" data-rv-event=\"{ev}\" data-rv-line=\"{line}\" data-tooltip-text=\"{tip}\"/>")
    }

    #[test]
    fn a_return_uses_the_columns_its_arrow_reaches() {
        // Separate function bodies can draw the same labels. The first
        // body's shared borrow says nothing about the second body's return.
        let mark = |var, hash, x, y, row, event| dot(var, hash, y, event, false, event)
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
            check(&parse(&svg(body, "")), "").into_iter().any(|(kind, detail)| {
                kind == "borrow-kind-mismatch" && detail.starts_with("r>s@L3:arrow:mutable_die:")
            })
        };
        assert!(!arrow_mismatch(&body(1, 2)));
        assert!(arrow_mismatch(&body(3, 4)));
    }

    fn bracket(var: &str, hash: u32) -> String {
        format!("<path data-hash=\"{hash}\" data-rv-id=\"{var}:bracket\" data-rv-kind=\"bracket\" data-rv-var=\"{var}\"/>")
    }

    /// `let mut r = downgrade(&mut s); let r2 = &s; r = r2;` (#1521): r's
    /// mutable loan ends, then r holds a copy of r2's shared one, which
    /// ends as a shared one. A copy of a reference holding a mutable loan
    /// that ends as a shared one is still caught.
    #[test]
    fn a_reference_repointed_by_a_copy_has_the_copied_loans_kind() {
        // (Dots with their source line, which the copy's arrow names.)
        let dot = |var: &str, hash: u32, y: u32, ev: &str, line: u32|
            dot(var, hash, y, ev, false, "t").replace("/>", &format!(" data-rv-line=\"{line}\"/>"));
        let body = |kind2: &str, end: &str| [
            header("s", 1), header("r", 2), header("r2", 3), bracket("r", 2), bracket("r2", 3),
            line("r", 2, 95, 125, "partial_privilege"), line("r2", 3, 155, 185, "partial_privilege"),
            dot("r", 2, 95, "mutable_borrow", 1), dot("r", 2, 125, "mutable_die", 1),
            dot("r2", 3, 155, &format!("{kind2}_borrow"), 2),
            dot("r2", 3, 185, &format!("duplicate {kind2}_die"), 3),
            dot("r", 2, 185, &format!("copy {end}_die"), 3),
            arrow("s", "r", "mutable_borrow", 1), arrow("r", "s", "mutable_die", 1),
            arrow("s", "r2", &format!("{kind2}_borrow"), 2), arrow("r2", "r", "copy", 3),
            arrow("r2", "s", &format!("{kind2}_die"), 3), arrow("r", "s", &format!("{end}_die"), 3),
        ].concat();
        assert_eq!(invs(&body("static", "static")), Vec::<&str>::new());
        assert_eq!(invs(&body("static", "mutable")), vec!["borrow-kind-mismatch", "borrow-kind-mismatch"]);
        assert_eq!(invs(&body("mutable", "static")), vec!["borrow-kind-mismatch", "borrow-kind-mismatch"]);
        // A copy written through r (`*r = *r2;`, "Copy from r2 to *r")
        // doesn't re-point it: its mutable loan ending as a shared one is
        // still caught.
        let through = body("static", "static").replace("data-tooltip-text=\"Copy from r2 to r\"", "data-tooltip-text=\"Copy from r2 to *r\"");
        assert_eq!(invs(&through), vec!["borrow-kind-mismatch", "borrow-kind-mismatch"]);
    }

    #[test]
    fn a_stated_partial_drop_needs_a_reason_on_the_column() {
        // A struct whose fields were moved out in arms: its line stops
        // with no move of its own, and the scope end says a drop flag
        // decides.
        let flag = "s goes out of scope. Its resource is dropped here only if no branch above moved it (Rust tracks this with a runtime drop flag).";
        let arms = [header("s", 1), line("s", 1, 95, 155, "full_privilege"), dot("s", 1, 95, "acquire", false, "a"),
                    dot("s", 1, 215, "owner_go_out_of_scope", true, flag)].concat();
        assert_eq!(invs(&arms), Vec::<&str>::new());
        // The same after a move of the whole value on every path as drawn:
        // nothing says why it may still be there.
        let moved = [arms.clone(), dot("s", 1, 155, "move", false, "s's resource is moved into drop, which drops it")].concat();
        assert_eq!(invs(&moved), vec!["drop-without-value"]);
        // A plain drop after a move is caught as before.
        let plain = moved.replace(flag, "s goes out of scope. Its resource is dropped.");
        assert_eq!(invs(&plain), vec!["drop-without-value"]);
        // A whole move followed by a new value (`drop(s); s = S { .. };`,
        // then fields moved in an arm, #1577): the drop flag is about the
        // new value, so the stated partial drop is fine.
        let refilled = [header("s", 1), line("s", 1, 95, 125, "full_privilege"), line("s", 1, 155, 185, "full_privilege"),
                        dot("s", 1, 95, "acquire", false, "a"), dot("s", 1, 125, "move", false, "s's resource is moved into drop, which drops it"),
                        dot("s", 1, 155, "acquire", false, "a"), dot("s", 1, 215, "owner_go_out_of_scope", true, flag)].concat();
        assert_eq!(invs(&refilled), Vec::<&str>::new());
        // ...but moved again after that new value, it is caught again.
        let moved_again = [refilled.clone(), dot("s", 1, 185, "move", false, "s's resource is moved into drop, which drops it")].concat();
        assert_eq!(invs(&moved_again), vec!["drop-without-value"]);
        // A dot that moves the old value and then takes a new one
        // (`s = f(s)`) refills it; one whose last event is the move
        // doesn't.
        let one_dot = |evs: &str| [header("s", 1), line("s", 1, 95, 155, "full_privilege"), dot("s", 1, 95, "acquire", false, "a"),
                                    dot("s", 1, 125, evs, false, "t"), dot("s", 1, 215, "owner_go_out_of_scope", true, flag)].concat();
        assert_eq!(invs(&one_dot("move acquire")), Vec::<&str>::new());
        assert_eq!(invs(&one_dot("acquire move")), vec!["drop-without-value"]);
    }

    #[test]
    fn a_break_value_moved_at_the_loops_end_is_allowed() {
        // `break k` drawn where the loop ends, after the body moved k on
        // the iterations that don't break (#1156).
        let k = [header("k", 1), line("k", 1, 95, 155, "full_privilege"), dot("k", 1, 95, "acquire", false, "a"),
                 dot("k", 1, 155, "move", false, "k's resource is moved"),
                 dot("k", 1, 185, "owner_go_out_of_scope move", false,
                     "k goes out of scope. No resource is dropped. / k's resource is moved to found by the break that ends the loop")].concat();
        assert_eq!(invs(&k), Vec::<&str>::new());
        let other = k.replace("by the break that ends the loop", "by take");
        assert_eq!(invs(&other), vec!["event-on-dead-column"]);
    }

    #[test]
    fn a_box_reboxing_its_own_contents_is_allowed() {
        // `b = Box::new(*b);` (#1423): the old Box no longer owns the payload.
        let tip = "• *b's resource is moved / • b acquires ownership of a new resource. Its previous contents were moved out earlier, so the previous Box doesn't drop them; only its heap allocation, if it has one, is freed here.";
        let b = [header("b", 1), line("b", 1, 95, 215, "full_privilege"), dot("b", 1, 95, "acquire", false, "a"),
                 dot("b", 1, 155, "move acquire owner_drop_at_reassign", false, tip),
                 dot("b", 1, 215, "owner_go_out_of_scope", true, "o")].concat();
        assert_eq!(invs(&b), Vec::<&str>::new());
        // A move of the whole Box, then a drop of its previous value, is
        // still caught: nothing is left to drop.
        let whole = b.replace(tip, "• b's resource is moved / • b acquires ownership of a new resource; its previous resource is dropped");
        assert_eq!(invs(&whole), vec!["drop-of-moved-value-at-reassign"]);
        // And so is a contents move whose drop text says the old value is dropped.
        let wrong = b.replace("Its previous contents were moved out earlier, so the previous Box doesn't drop them; only its heap allocation, if it has one, is freed here.", "Its previous resource is dropped.");
        assert_eq!(invs(&wrong), vec!["drop-of-moved-value-at-reassign"]);
    }

    #[test]
    fn a_second_destructuring_store_can_drop_the_first_stores_value() {
        let tip = "• a's resource is moved / • a acquires ownership of a resource. The right-hand side moved this place's old value before the stores. / • a acquires ownership of a new resource; its previous resource is dropped";
        let figure = [header("a", 1), line("a", 1, 95, 215, "full_privilege"), dot("a", 1, 95, "acquire", false, "a"),
            dot("a", 1, 155, "move acquire owner_drop_at_reassign", true, tip),
            dot("a", 1, 215, "owner_go_out_of_scope", true, "o")].concat();
        assert_eq!(invs(&figure), Vec::<&str>::new());
        let wrong = figure.replace("move acquire owner_drop_at_reassign", "acquire move owner_drop_at_reassign");
        assert_eq!(invs(&wrong), vec!["drop-of-moved-value-at-reassign"]);
    }

    #[test]
    fn an_owner_ending_silently_is_caught() {
        let s = [header("s", 1), line("s", 1, 95, 155, "full_privilege"), dot("s", 1, 95, "acquire", false, "a"),
                 dot("s", 1, 155, "static_lend static_reacquire", false, "r")].concat();
        assert_eq!(invs(&s), vec!["column-ends-without-scope-end"]);
    }

    #[test]
    fn a_moved_column_may_end_on_an_exits_scope_end_geo10() {
        // geo10 (break_field_out_1280 L58-59): p.bio is moved to b, then the
        // `break` on the next row states its scope end on that exit path,
        // with nothing dropped. The move ended the column.
        let tip = "If the loop ends through the break at L59, p.bio goes out of scope here; no resource is dropped";
        let moved = [header("p.bio", 1), line("p.bio", 1, 95, 155, "full_privilege"), dot("p.bio", 1, 95, "acquire", false, "a"),
                     dot("p.bio", 1, 155, "move", false, "moved to b"), dot("p.bio", 1, 215, "exit_path_scope_end", false, tip)].concat();
        assert_eq!(invs(&moved), Vec::<&str>::new());
        // Mutation control: without the earlier move, an exit's scope end
        // that a normal path's (unstated) scope end follows still ends nowhere.
        assert_eq!(invs(&moved.replace("dot:move", "dot:static_lend").replace("data-rv-event=\"move\"", "data-rv-event=\"static_lend\"")),
                   vec!["column-ends-without-scope-end"]);
    }

    #[test]
    fn a_column_may_end_at_its_loop_end_dot_d30() {
        // D30.1: one pass of a loop is drawn (D13); the dot at the loop's
        // closing brace ends that pass, so the column may end there.
        let tip = "x still holds its resource where the loop goes back to its start";
        let x = [header("x", 1), line("x", 1, 95, 155, "full_privilege"), dot("x", 1, 95, "acquire", false, "a"),
                 dot("x", 1, 155, "loop_end", false, tip)].concat();
        assert_eq!(invs(&x), Vec::<&str>::new());
        // Mutation control: the same column ending on a dot that is not a
        // pass end (here a lend and its give-back) still ends nowhere.
        let nowhere = [header("x", 1), line("x", 1, 95, 155, "full_privilege"), dot("x", 1, 95, "acquire", false, "a"),
                       dot("x", 1, 155, "static_lend static_reacquire", false, tip)].concat();
        assert_eq!(invs(&nowhere), vec!["column-ends-without-scope-end"]);
        // And a loop-end dot that isn't the column's last doesn't excuse
        // a later dot the column really ends on.
        let after = [header("x", 1), line("x", 1, 95, 215, "full_privilege"), dot("x", 1, 95, "acquire", false, "a"),
                     dot("x", 1, 155, "loop_end", false, tip),
                     dot("x", 1, 215, "static_lend static_reacquire", false, "r")].concat();
        assert_eq!(invs(&after), vec!["column-ends-without-scope-end"]);
    }

    #[test]
    fn a_column_may_end_where_no_scope_end_of_it_runs_after_t5() {
        // T5: the plugin tags a column's last mark when, by MIR, no scope
        // end of its place runs after it (its last use before a call that
        // never returns), or when it is an exit's scope end and no normal
        // path reaches the scope end. The column may end there.
        let diverges = [header("n", 1), line("n", 1, 95, 155, "full_privilege"), dot("n", 1, 95, "acquire", false, "a"),
                        dot("n", 1, 155, "static_lend static_reacquire runs_no_further", false, "panic! borrows n")].concat();
        assert_eq!(invs(&diverges), Vec::<&str>::new());
        let exit = [header("p", 1), line("p", 1, 95, 155, "full_privilege"), dot("p", 1, 95, "acquire", false, "a"),
                    dot("p", 1, 155, "exit_path_move exit_path_scope_end exits_only", false, "If the loop ends through the break")].concat();
        assert_eq!(invs(&exit), Vec::<&str>::new());
        // Mutation controls: the same columns without the tag (a normal
        // path reaches a scope end nothing states) still end nowhere.
        assert_eq!(invs(&diverges.replace(" runs_no_further", "")), vec!["column-ends-without-scope-end"]);
        assert_eq!(invs(&exit.replace(" exits_only", "")), vec!["column-ends-without-scope-end"]);
        // A tagged mark that isn't the column's last doesn't excuse a later
        // dot the column really ends on.
        let after = [diverges.replace("y2=\"155\"", "y2=\"215\""), dot("n", 1, 215, "static_lend static_reacquire", false, "r")].concat();
        assert_eq!(invs(&after), vec!["column-ends-without-scope-end"]);
    }

    /// D50 (`arrow-effects-folded`), with the mutation control: c5_08's
    /// `Self { width: size, height: size }` drawn as one arrow of both
    /// copies (the folded drawing before geo6b1) is caught; as two arrows,
    /// or one citing a decision that folds them, it isn't.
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
