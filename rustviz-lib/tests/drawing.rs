//! The drawing of every program, against rules that hold for all of them:
//! where things lie (`common/geometry.rs`), what they are
//! (`common/invariants.rs`), and whether both panels are sound
//! (`common/well_formed.rs`). What the page says is `pages.rs`.
//!
//! What is wrong today is listed in `drawing_known.tsv`, one line per
//! flaw: check, program, kind, mark, cause. A flaw that isn't listed fails
//! the test, and so does a listed one that is gone (take it off the list).
//!
//! `RV_INVARIANTS_ONLY=a,b` checks only the programs whose name starts
//! with a prefix. `DRAWING_FINDINGS=<file>` writes every finding as a
//! row, listed or not; `DRAWING_PAGES=<dir>` saves the pages. (Not `RV_…`:
//! those are part of the render cache's key.)

mod common;

use common::fixtures::{drawing_snippets, read_corpus};
use common::{invariants, known, well_formed, workers};
use rustviz_lib::Rustviz;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, Once, OnceLock};
use std::{env, fs, path::Path};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Finding { check: &'static str, program: String, kind: String, mark: String, message: String }

fn plugin_env() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        env::set_var("RV_RUNNER", "local");
        // (The facts and the contract's records change
        // nothing drawn, and with them both binaries share cached renders.)
        env::set_var("RV3_FACTS", "1");
        env::set_var("RV3_CONTRACT", "1");
        common::use_render_cache();
    });
}

/// The mark a message is about: the first element id in it, or the whole
/// message where it names none.
fn mark_of(message: &str) -> String {
    let id = message.split("data-rv-id=\"").nth(1).and_then(|r| r.split('"').next())
        .or_else(|| message.split(|c: char| c.is_whitespace() || c == '"')
            .find(|t| t.contains("@L") || t.starts_with("hdr:")).map(|t| t.trim_end_matches(':')));
    // An element's parts (`/side1`) are one mark.
    id.map_or_else(|| message.chars().take(80).collect(), |id| id.split('/').next().unwrap_or(id).to_owned())
}

fn check_page(program: &str) -> Result<Vec<Finding>, String> {
    let src = read_corpus(program);
    let rv = Rustviz::new(&src).map_err(|e| format!("{program}: {e}"))?;
    let (code, timeline) = (rv.code_panel_string(), rv.timeline_panel_string());
    if let Some(dir) = env::var_os("DRAWING_PAGES") {
        let base = Path::new(&dir).join(program);
        fs::create_dir_all(base.parent().unwrap()).unwrap();
        fs::write(format!("{}.code.svg", base.display()), &code).unwrap();
        fs::write(format!("{}.svg", base.display()), &timeline).unwrap();
    }
    let row = |check| move |(kind, message): (&'static str, String)| Finding {
        check, program: program.to_owned(), kind: kind.to_owned(), mark: mark_of(&message), message };
    let mut out: Vec<Finding> = well_formed::findings(&code, &timeline).into_iter().map(row("well-formed")).collect();
    // (Some texts missing: the plugin says so beside the figure.)
    out.extend(rv.warnings().iter().filter(|w| w.contains("isn't complete")).map(|w| ("texts-withheld", w.clone())).map(row("well-formed")));
    if !out.iter().any(|f| f.kind == "bad-xml") {
        out.extend(invariants::check(&invariants::parse(&timeline)).into_iter().map(row("invariants")));
    }
    Ok(out)
}

/// Every finding of all checks, computed once for the whole binary. A
/// page is dropped as soon as it is checked.
fn findings() -> &'static (Vec<String>, Vec<Finding>, Vec<String>) {
    static ALL: OnceLock<(Vec<String>, Vec<Finding>, Vec<String>)> = OnceLock::new();
    ALL.get_or_init(|| {
        plugin_env();
        let names = drawing_snippets();
        let next = AtomicUsize::new(0);
        let done = Mutex::new((Vec::new(), Vec::new()));
        workers::run(names.len(), || loop {
            let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
            let checked = std::panic::catch_unwind(|| check_page(name)).unwrap_or_else(|_| Err(format!("{name}: a check panicked")));
            let mut done = done.lock().unwrap();
            match checked {
                Ok(f) => done.0.extend(f),
                Err(e) => done.1.push(e),
            }
        });
        let (mut found, mut failed) = done.into_inner().unwrap();
        found.sort();
        failed.sort();
        if let Some(path) = env::var_os("DRAWING_FINDINGS") {
            let clean = |s: &str| s.replace(['\t', '\n'], " ");
            let rows: String = found.iter().map(|f| format!("{}\t{}\t{}\t{}\t{}\n",
                f.check, f.kind, f.program, clean(&f.mark), clean(&f.message))).collect();
            fs::write(path, format!("check\tkind\tprogram\tmark\tmessage\n{rows}")).unwrap();
        }
        (names, found, failed)
    })
}

/// The findings of one check against `drawing_known.tsv`.
fn compare(check: &str) {
    let (names, found, failed) = findings();
    assert!(failed.is_empty(), "programs the plugin failed on: {failed:#?}");
    let rows: Vec<known::Row> = found.iter().filter(|f| f.check == check).map(|f| known::Row {
        program: f.program.clone(), kind: f.kind.clone(), mark: f.mark.replace(['\t', '\n'], " "), message: f.message.clone() }).collect();
    known::compare(check, names, &rows);
}

#[test]
fn every_drawing_keeps_the_rules() { compare("invariants"); }

#[test]
fn every_panel_is_well_formed() { compare("well-formed"); }

// ─── Damage by hand ─────────────────────────────────────────────────
// Each test takes a page the rules accept, breaks one thing on it, and
// expects the finding.

/// One program's panels, as rendered.
fn page(program: &str) -> (String, String) {
    plugin_env();
    let rv = Rustviz::new(&read_corpus(program)).unwrap_or_else(|e| panic!("{program}: {e}"));
    (rv.code_panel_string(), rv.timeline_panel_string())
}

/// `svg` with every element `pick` takes replaced by `change` of its text
/// (its descendants with it). Something must be picked and changed.
fn edit(svg: &str, pick: impl Fn(&roxmltree::Node) -> bool, change: impl Fn(&str) -> String) -> String {
    let doc = roxmltree::Document::parse(svg).unwrap();
    let mut ranges: Vec<std::ops::Range<usize>> = doc.descendants().filter(|n| n.is_element() && pick(n)).map(|n| n.range()).collect();
    ranges.sort_by_key(|r| r.start);
    ranges.dedup_by(|r, kept| r.end <= kept.end);
    assert!(!ranges.is_empty(), "nothing to damage");
    let mut out = svg.to_owned();
    for r in ranges.into_iter().rev() {
        let new = change(&svg[r.clone()]);
        assert_ne!(new, svg[r.clone()], "the damage changes nothing");
        out.replace_range(r, &new);
    }
    out
}

/// The value of an element's attribute.
fn attribute<'a>(n: &roxmltree::Node<'a, '_>, name: &str) -> &'a str { n.attribute(name).unwrap_or("") }

/// The first element of a kind, and all of that id.
fn kind(svg: &str, kind: &str, holds: impl Fn(&str) -> bool) -> String {
    let doc = roxmltree::Document::parse(svg).unwrap();
    let found = doc.descendants().find(|n| attribute(n, "data-rv-kind") == kind && holds(attribute(n, "data-rv-id")));
    attribute(&found.unwrap_or_else(|| panic!("no such {kind}")), "data-rv-id").to_owned()
}

fn id(want: &str) -> impl Fn(&roxmltree::Node) -> bool + '_ { move |n| attribute(n, "data-rv-id") == want }

/// The `points` in an element's text, each list changed.
fn points(text: &str, change: impl Fn(&mut Vec<(f64, f64)>)) -> String {
    let mut parts = text.split(" points=\"");
    let mut out = parts.next().unwrap_or("").to_owned();
    for part in parts {
        let (value, rest) = part.split_once('"').unwrap();
        let n: Vec<f64> = value.split([' ', ',']).filter_map(|v| v.parse().ok()).collect();
        let mut all: Vec<(f64, f64)> = n.chunks_exact(2).map(|c| (c[0], c[1])).collect();
        change(&mut all);
        out.push_str(&format!(" points=\"{}\"{rest}", all.iter().map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(" ")));
    }
    out
}

fn kinds(code: &str, timeline: &str) -> BTreeSet<&'static str> {
    well_formed::findings(code, timeline).into_iter().chain(invariants::check(&invariants::parse(timeline))).map(|(kind, _)| kind).collect()
}

/// `program`'s page has no `kind`; damaged, it has.
#[track_caller]
fn breaks(program: &str, kind: &str, damage: impl Fn(&str) -> String) {
    let (code, timeline) = page(program);
    let before = kinds(&code, &timeline);
    assert!(!before.contains(kind), "{program} has {kind} undamaged");
    let after = kinds(&code, &damage(&timeline));
    assert!(after.contains(kind), "{program}: the damage isn't found as {kind}, only {after:?}");
}

/// A `match` with a String that one arm moves: a fork, two lanes and a join.
const FORK: &str = "shapes/cr_p01_strlit_arm";
/// A vector lent to a reference that is used twice.
const LOAN: &str = "book/c8_02_vec_index_ref";

#[test]
fn a_line_that_stops_short_or_is_missing_is_found() {
    for (program, of) in [(FORK, "line"), (FORK, "branch_line"), (LOAN, "line")] {
        let piece = |s: &str| kind(s, of, |_| true);
        breaks(program, "line-ends-nowhere", |s| edit(s, id(&piece(s)), |t| points(t, |p| p.last_mut().unwrap().1 -= 9.0)));
        breaks(program, "line-starts-nowhere", |s| edit(s, id(&piece(s)), |t| points(t, |p| p[0].1 += 9.0)));
    }
    breaks(LOAN, "gap-in-line", |s| edit(s, id(&kind(s, "line", |_| true)), |_| String::new()));
    // Its paint alone, moved aside or cut short.
    let paint = |s: &str, change: fn(&mut Vec<(f64, f64)>)| {
        let piece = kind(s, "line", |_| true);
        edit(s, |n| n.has_tag_name("polyline") && n.has_attribute("class") && n.ancestors().any(|p| id(&piece)(&p)), |t| points(t, change))
    };
    breaks(LOAN, "paint-beside-its-line", |s| paint(s, |p| for q in p.iter_mut() { q.0 += 8.0; }));
    breaks(LOAN, "paint-beside-its-line", |s| paint(s, |p| p.last_mut().unwrap().1 -= 9.0));
}

#[test]
fn a_dot_beside_its_line_is_found() {
    let last = |s: &str| kind(s, "dot", |i| i.contains("owner_go_out_of_scope"));
    let aside = |t: &str| {
        let (before, rest) = t.split_once(" cx=\"").unwrap();
        let (x, rest) = rest.split_once('"').unwrap();
        format!("{before} cx=\"{}\"{rest}", x.parse::<f64>().unwrap() + 12.0)
    };
    breaks(LOAN, "dot-without-line", |s| edit(s, id(&last(s)), aside));
    breaks(LOAN, "line-ends-nowhere", |s| edit(s, id(&last(s)), |_| String::new()));
}

#[test]
fn a_line_past_a_drop_or_on_another_is_found() {
    let dropped = |s: &str| roxmltree::Document::parse(s).unwrap().descendants().find(|n| attribute(n, "data-rv-drop") == "true")
        .map(|n| attribute(&n, "data-rv-line").to_owned()).unwrap();
    let last = |s: &str| kind(s, "line", |i| i.contains(&format!("-{}:line", dropped(s))));
    breaks(LOAN, "line-after-drop", |s| edit(s, id(&last(s)), |t| points(t, |p| p.last_mut().unwrap().1 += 30.0)));
    breaks(LOAN, "two-lines-on-one-spot", |s| edit(s, id(&last(s)), |t| format!("{t}{}", t.replacen("data-rv-id=\"", "data-rv-id=\"again ", 1))));
}

#[test]
fn an_arrow_off_its_dots_or_without_its_other_half_is_found() {
    let arrow = |s: &str, end: &str| kind(s, "arrow", |i| i.contains(end));
    breaks(LOAN, "arrow-misses-target", |s| edit(s, id(&arrow(s, "_borrow")), |t| points(t, |p| for q in p.iter_mut() { q.1 += 13.0; })));
    // (Drawn over its dot, and from the dot's middle, not from its rim.)
    breaks(LOAN, "arrow-tail-in-dot", |s| {
        let arrow = arrow(s, "_borrow");
        let mut over = String::new();
        let without = std::cell::RefCell::new(&mut over);
        let rest = edit(s, id(&arrow), |t| { **without.borrow_mut() = t.to_owned(); String::new() });
        let (before, d) = over.split_once(" d=\"M ").unwrap();
        let (x, d) = d.split_once(' ').unwrap();
        rest.replace("</svg>", &format!("{before} d=\"M {} {d}</svg>", x.parse::<f64>().unwrap() - 5.0))
    });
    breaks(LOAN, "return-without-lend", |s| edit(s, id(&arrow(s, "_borrow")), |_| String::new()));
    breaks(LOAN, "borrow-kind-mismatch", |s| edit(s, id(&arrow(s, "_borrow")), |t| t.replace("static_borrow", "mutable_borrow")));
}

#[test]
fn a_page_whose_marks_say_nothing_is_found() {
    let texts = |s: &str, holds: fn(&str) -> bool, gone: bool| {
        let mut out = s.to_owned();
        let doc = roxmltree::Document::parse(s).unwrap();
        let ranges: Vec<_> = doc.descendants().filter(|n| holds(attribute(n, "data-rv-id"))).filter_map(|n| Some(n.attribute_node("data-tooltip-text")?.range())).collect();
        for r in ranges.into_iter().rev() { out.replace_range(r, if gone { "" } else { "data-tooltip-text=\"\"" }); }
        out
    };
    breaks(LOAN, "marks-without-texts", |s| texts(s, |_| true, true));
    breaks(LOAN, "empty-tooltip", |s| texts(s, |i| i.contains(":arrow:"), false));
}
