//! The finished page of every program, as a reader gets it: the test programs
//! of all folders, and nothing but the page and what its marks say as data
//! (`RV_CLAIMS=1`). No program has expectations of its own here.
//!
//!   * `page`: it draws, both panels are well-formed and their attributes are
//!     those of `rustviz-plugin/docs/element-ids.md`.
//!   * `text`: every text on it comes from a claim, and every claim is on it.
//!     (Once the arrows of all pages kept the words of a removed drawing;
//!     whoever measured read the claims and not the page.)
//!   * `gap`: no mark that needs a text is without one: the page would say so
//!     in its notes.
//!   * `line`: a piece of line and its text say the same about the value: free,
//!     read-only, lent out or not usable.
//!   * `drop`: no dot has the drop mark while its text says that nothing is
//!     dropped.
//!
//! What is wrong today stands in `pages_known.tsv`, one line per finding:
//! check, program, mark, cause. A new one fails the test, and so does a listed
//! one that is gone (take it off the list). `PAGES_FINDINGS=<file>` writes all
//! findings in that form; `RV_INVARIANTS_ONLY=book/,learner/box_` checks only
//! the programs whose name starts so.

mod common;

use common::facts::{self, Fact};
use common::fixtures::{drawing_snippets, read_corpus};
use common::{svg, workers};
use rustviz_lib::Rustviz;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

type Finding = [String; 4];

/// What a piece of line is drawn as, by its `data-rv-state`.
fn drawn(state: &str) -> &str { state.trim_end_matches("_gray") }

/// Where a piece and its text disagree.
fn against(state: &str, claims: &serde_json::Value) -> Option<&'static str> {
    let kinds = facts::kinds(claims);
    let any = |k: &[&str]| kinds.iter().any(|x| k.contains(&x.as_str()));
    // (Another path's rows, or a temporary nobody can name: no state is told.)
    if any(&["Skips", "WayNeverRuns", "NeverRuns", "TemporaryPart", "TemporaryOnly", "ThisIs", "LoopItems"]) { return None; }
    let lent = any(&["Borrowed", "Restricted"]);
    let free = any(&["CanChange", "NotMut", "OnlyReads"]) && !lent;
    let gone = any(&["MovedOut", "CantUse", "LacksWhen", "Unclear", "NoValue", "DeadCodeCounts", "Barred", "GivenBack", "NotInScope"]);
    let no_use = kinds.iter().any(|k| k == "Restricted") && facts::holds(claims, &Fact::NoUse(""));
    match drawn(state) {
        "revoked_privilege" if free => Some("drawn lent out, the text says it is free"),
        "partial_privilege" if free => Some("drawn read-only, the text says it is free"),
        "partial_privilege" if no_use => Some("drawn read-only, the text says it can't be used"),
        "full_privilege" if gone => Some("drawn usable, the text says it can't be used"),
        "full_privilege" if no_use => Some("drawn usable, the text says it is lent out"),
        "full_privilege_uninit" if free && !gone => Some("drawn not usable, the text says it is free"),
        _ => None,
    }
}

fn check(program: &str, findings: &mut Vec<Finding>) {
    let mut found = |check: &str, mark: &str, what: String| findings.push([check.into(), program.into(), mark.into(), what]);
    let page = match Rustviz::new(&read_corpus(program)) {
        Ok(page) => page,
        Err(e) => return found("page", "", format!("does not draw: {}", e.to_string().lines().next().unwrap_or(""))),
    };
    let (code, timeline) = (page.code_panel_string(), page.timeline_panel_string());
    for (panel, svg) in [("code", &code), ("timeline", &timeline)] {
        for problem in svg::xml_error(svg).into_iter().chain(svg::rv_problems(svg)) { found("page", panel, problem); }
    }
    for note in page.notes().iter().filter(|n| n.contains("isn't complete")) { found("gap", "", note.split(" Please report").next().unwrap_or(note).into()); }
    let none = serde_json::Map::new();
    let claims = page.claims().and_then(|c| c.as_object()).unwrap_or(&none);
    let Ok(doc) = roxmltree::Document::parse(&timeline) else { return };
    let mut told = BTreeSet::new();
    for n in doc.descendants().filter(|n| n.attribute("data-tooltip-text").is_some_and(|t| !t.is_empty())) {
        let (id, kind) = (n.attribute("data-rv-id").unwrap_or(""), n.attribute("data-rv-kind").unwrap_or(""));
        let mark = if claims.contains_key(id) { id } else { id.rsplit_once('/').map_or(id, |(mark, _)| mark) };
        // (A header and a call's sign show a name; a static's note and a
        // closure's frame are the page's own.)
        if claims.contains_key(mark) { told.insert(mark); }
        else if !matches!(kind, "header" | "fn" | "note" | "closure_frame") { found("text", id, format!("from no claim: {}", n.attribute("data-tooltip-text").unwrap_or(""))); }
    }
    for id in claims.keys().filter(|id| !told.contains(id.as_str())) { found("text", id, "a claim that isn't on the page".into()); }
    for n in doc.descendants() {
        let (Some(id), Some(said)) = (n.attribute("data-rv-id"), n.attribute("data-rv-id").and_then(|id| claims.get(id))) else { continue };
        if let Some(what) = n.attribute("data-rv-state").and_then(|s| against(s, said)) { found("line", id, what.into()); }
        let nothing = facts::kinds(said).iter().any(|k| k == "ItMovedOut" || k == "NothingLeft");
        if n.attribute("data-rv-drop") == Some("true") && nothing && !facts::holds(said, &Fact::Drops("")) && !facts::holds(said, &Fact::MayDrop("")) { found("drop", id, "the drop mark, and the text says nothing is dropped".into()); }
    }
}

fn known(names: &BTreeSet<&str>) -> BTreeSet<[String; 3]> {
    include_str!("pages_known.tsv").lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        let [check, program, mark, cause] = f[..] else { panic!("pages_known.tsv: not four fields: {line:?}") };
        assert!(!cause.is_empty(), "pages_known.tsv: no cause: {line:?}");
        [check, program, mark].map(str::to_owned)
    }).filter(|k| names.contains(k[1].as_str())).collect()
}

#[test]
fn every_page_as_a_reader_gets_it() {
    std::env::set_var("RV_RUNNER", "local");
    std::env::set_var("RV_CLAIMS", "1");
    common::use_render_cache();
    let programs = drawing_snippets();
    std::env::remove_var("RV_INVARIANTS_ONLY");
    let (next, all) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    workers::run(programs.len(), || while let Some(p) = programs.get(next.fetch_add(1, Ordering::SeqCst)) {
        let mut found = Vec::new();
        check(p, &mut found);
        all.lock().unwrap().extend(found);
    });
    let mut all = all.into_inner().unwrap();
    all.sort();
    if let Some(file) = std::env::var_os("PAGES_FINDINGS") { std::fs::write(file, all.iter().map(|f| f.join("\t") + "\n").collect::<String>()).unwrap(); }
    let listed = known(&programs.iter().map(String::as_str).collect());
    let key = |f: &Finding| [f[0].clone(), f[1].clone(), f[2].clone()];
    let now: BTreeSet<[String; 3]> = all.iter().map(key).collect();
    let new: Vec<String> = all.iter().filter(|f| !listed.contains(&key(f))).map(|f| format!("NEW  {}", f.join("  "))).collect();
    let gone: Vec<String> = listed.difference(&now).map(|k| format!("GONE {}", k.join("  "))).collect();
    eprintln!("{} programs, {} known findings", programs.len(), listed.len());
    assert!(new.is_empty() && gone.is_empty(), "the pages differ from rustviz-lib/tests/pages_known.tsv. NEW: a flaw this change \
        introduced. GONE: fixed, take its line off the list.\n{} new, {} gone\n{}\n{}", new.len(), gone.len(),
        new.iter().take(60).cloned().collect::<Vec<_>>().join("\n"), gone.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}

/// The checks find what they are for.
#[test]
fn a_line_that_contradicts_its_text_is_found() {
    let says = |claim: serde_json::Value| serde_json::json!([{ "claim": claim }]);
    let name = |n: &str| serde_json::json!({ "text": n });
    let free = says(serde_json::json!({ "CanChange": { "through": null } }));
    let moved = says(serde_json::json!({ "MovedOut": { "what": name("s"), "line": 3 } }));
    assert!(against("revoked_privilege", &free).is_some() && against("full_privilege", &free).is_none());
    assert!(against("full_privilege", &moved).is_some() && against("full_privilege_uninit", &moved).is_none());
    assert!(against("full_privilege_gray", &says(serde_json::json!({ "Skips": { "from": 3, "to": 4, "tested": false } }))).is_none());
}
