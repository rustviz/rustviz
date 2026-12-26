//! The finished page of every program, as a reader gets it: the test programs
//! of all folders, and nothing but the page and what its marks say as data
//! (`RV_CLAIMS=1`). No program has expectations of its own here.
//!
//!   * `page`: it draws, both panels are well-formed and their attributes are
//!     those of `rustviz-plugin/docs/element-ids.md`, and nothing lies outside.
//!   * `text`: every text on it comes from a claim, and every claim is on it.
//!     (Once the arrows of all pages kept the words of a removed drawing;
//!     whoever measured read the claims and not the page.)
//!   * `name`: no text shows a name only the compiler knows (`_3`, `{closure@`).
//!   * `gap`: no mark that needs a text is without one: the page would say so
//!     in its notes.
//!   * `line`: a piece of line and its text say the same about the value: free,
//!     read-only, lent out or not usable.
//!   * `repaired`: no text had to be read anew because it said another state
//!     than its line shows. (The page is right then; what made the text isn't.)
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
use common::{svg, well_formed, workers};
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
    // (Another path's rows: no state is told.)
    if any(&["OtherPathBeside"]) { return None; }
    let lent = any(&["Borrowed", "Reserved", "UntilDrop"]);
    let free = any(&["Holds", "IsReference", "IsBorrowing"]) && !lent;
    let gone = any(&["MovedOut", "NoValue"]);
    let no_use = any(&["Borrowed"]) && facts::holds(claims, &Fact::NoUse(""));
    match drawn(state) {
        "revoked_privilege" if free => Some("drawn lent out, the text says it is free"),
        "partial_privilege" if no_use => Some("drawn read-only, the text says it can't be used"),
        "full_privilege" if gone => Some("drawn usable, the text says it can't be used"),
        "full_privilege" if no_use => Some("drawn usable, the text says it is lent out"),
        "full_privilege_uninit" if free && !gone => Some("drawn not usable, the text says it is free"),
        _ => None,
    }
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// MIR temporaries (`_3`) in `text` that `src` doesn't declare as a name.
fn mir_temporaries(text: &str, src: &str) -> Vec<String> {
    let words = |s: &str| -> Vec<String> {
        let chars: Vec<char> = s.chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            let before_ok = i == 0 || !(is_ident_char(chars[i - 1]) || chars[i - 1] == '.' || chars[i - 1] == '$');
            if chars[i] == '_' && before_ok && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()) {
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                if j == chars.len() || !is_ident_char(chars[j]) {
                    out.push(chars[i..j].iter().collect());
                }
                i = j;
            } else {
                i += 1;
            }
        }
        out
    };
    let declared = words(src);
    words(text).into_iter().filter(|w| !declared.contains(w)).collect()
}

/// Internal names a tooltip must never show a student.
fn leaks(line: &str, src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for needle in ["{closure@", ".rs:", "internal error", "Anonymous", "<cap"] {
        if line.contains(needle) {
            out.push(needle.to_owned());
        }
    }
    let chars: Vec<char> = line.chars().collect();
    if chars.windows(2).any(|w| w[0] == '%' && w[1].is_ascii_digit()) {
        out.push("%N".to_owned());
    }
    out.extend(mir_temporaries(line, src).into_iter().map(|t| format!("MIR temporary {t}")));
    out
}

fn check(program: &str, findings: &mut Vec<Finding>) {
    let mut found = |check: &str, mark: &str, what: String| findings.push([check.into(), program.into(), mark.into(), what]);
    let src = read_corpus(program);
    let page = match Rustviz::new(&src) {
        Ok(page) => page,
        Err(e) => return found("page", "", format!("does not draw: {}", e.to_string().lines().next().unwrap_or(""))),
    };
    let (code, timeline) = (page.code_panel_string(), page.timeline_panel_string());
    for (panel, svg) in [("code", &code), ("timeline", &timeline)] {
        for problem in svg::xml_error(svg).into_iter().chain(svg::rv_problems(svg)) { found("page", panel, problem); }
        for y in well_formed::off_canvas_ys(svg) { found("page", panel, format!("drawn outside the panel, where nobody sees it: {y}")); }
    }
    for note in page.notes().iter().filter(|n| n.contains("isn't complete")) { found("gap", "", note.split(" Please report").next().unwrap_or(note).into()); }
    let none = serde_json::Map::new();
    let claims = page.claims().and_then(|c| c.as_object()).unwrap_or(&none);
    let Ok(doc) = roxmltree::Document::parse(&timeline) else { return };
    // (The page shows the text read anew; what made the first one is still wrong.)
    for id in claims.get("repaired").and_then(|r| r.as_array()).into_iter().flatten().filter_map(|id| id.as_str()) { found("repaired", id, "its first text said another state than its line shows".into()); }
    let mut told = BTreeSet::new();
    for n in doc.descendants().filter(|n| n.attribute("data-tooltip-text").is_some_and(|t| !t.is_empty())) {
        let (id, kind) = (n.attribute("data-rv-id").unwrap_or(""), n.attribute("data-rv-kind").unwrap_or(""));
        let mark = if claims.contains_key(id) { id } else { id.rsplit_once('/').map_or(id, |(mark, _)| mark) };
        // (A header without a claim and a call's sign show a name; a
        // static's note and a closure's frame are the page's own.)
        for name in leaks(n.attribute("data-tooltip-text").unwrap_or(""), &src) { found("name", id, format!("a name no source has: {name}")); }
        if claims.contains_key(mark) { told.insert(mark); }
        else if kind == "header" && n.attribute("data-rv-label").or(n.attribute("data-rv-var")) != n.attribute("data-tooltip-text") {
            found("text", id, format!("a name that says more than itself, from no claim: {}", n.attribute("data-tooltip-text").unwrap_or("")));
        } else if !matches!(kind, "header" | "fn" | "note" | "closure_frame") { found("text", id, format!("from no claim: {}", n.attribute("data-tooltip-text").unwrap_or(""))); }
    }
    for (id, val) in claims.iter().filter(|(id, val)| *id != "repaired" && !told.contains(id.as_str()) && !val.as_array().is_some_and(Vec::is_empty)) {
        let _ = val;
        found("text", id, "a claim that isn't on the page".into());
    }
    for n in doc.descendants() {
        let (Some(id), Some(said)) = (n.attribute("data-rv-id"), n.attribute("data-rv-id").and_then(|id| claims.get(id))) else { continue };
        if let Some(what) = n.attribute("data-rv-state").and_then(|s| against(s, said)) { found("line", id, what.into()); }
        if n.attribute("data-rv-kind") == Some("header") { for what in name_against(id, said, n.attribute("data-tooltip-text").unwrap_or("")) { found("name", id, what); } }
        let nothing = facts::kinds(said).iter().any(|k| k == "ItMovedOut" || k == "NothingLeft");
        // (Filled: dropped on every way that comes there; hollow: on some.)
        let drops = facts::holds(said, &Fact::Drops(""));
        // (An emptied Box is freed on one way: its text says what is left.)
        let may = facts::holds(said, &Fact::MayDrop("")) || facts::holds(said, &Fact::Sometimes(&Fact::Drops("")))
            || facts::kinds(said).iter().any(|k| ["OnlyRestWhen", "LeftDropped", "LeftDroppedWhen", "TemporaryLeft", "TemporaryMaybe", "TemporaryOnly", "PartOutOfScope", "GetsAsPart", "PathEnds", "WayNeverRuns", "OutOfScope", "Is",
                // (Whether the old value was still there at a new one: only the triangle says perhaps.)
                "GetsNew", "Gets", "GetsResult", "Changes", "ChangesThrough", "BorrowMade"].contains(&k.as_str()));
        let mark = n.attribute("data-rv-drop");
        // (One answer for both: the text's words for a value that may be gone, against the
        // triangle. "If anything is left of it" is only careful.)
        let unsure = facts::kinds(said).iter().any(|k| k == "DroppedIfThere") || said.to_string().contains("\"left\":\"IfAny\"");
        // (The dot's own and its tick's: what a way does that ends there.
        // Exit ticks are placed 14px from their dot in any obstacle-free direction.)
        let spot = |n: roxmltree::Node| -> Option<(String, f64, f64)> {
            let h = n.attribute("data-hash")?.to_owned();
            let c = n.descendants().find(|d| d.has_attribute("cx") && d.has_attribute("cy"))?;
            Some((h, c.attribute("cx")?.parse().ok()?, c.attribute("cy")?.parse().ok()?))
        };
        let signs: Vec<&str> = mark.into_iter().chain(doc.descendants().filter(|t| {
            t.attribute("class") == Some("tick") && t.has_attribute("data-rv-drop") &&
                spot(*t).zip(spot(n)).is_some_and(|((th, tx, ty), (dh, dx, dy))| th == dh && (tx - dx).hypot(ty - dy) <= 16.0)
        }).filter_map(|t| t.attribute("data-rv-drop"))).collect();
        if mark == Some("true") && nothing && !drops && !may { found("drop", id, "a filled triangle, and the text says nothing is dropped".into()); }
        if unsure && !drops && !signs.contains(&"maybe") { found("drop", id, format!("{}, and the text says it is dropped if it is still there", if signs.is_empty() { "no triangle" } else { "a filled triangle" })); }
        if mark == Some("maybe") && !may { found("drop", id, format!("a hollow triangle, and the text says {}", if drops { "it is dropped" } else { "nothing of a drop" })); }
    }
}

/// What a variable's name must not say: two answers to one question, more than
/// a reader takes in at a glance, or `mut` of what isn't declared (a field, an
/// element, a temporary, what is behind a reference).
fn name_against(id: &str, said: &serde_json::Value, text: &str) -> Vec<String> {
    let kinds = facts::kinds(said);
    let of = |all: &[&str]| kinds.iter().filter(|k| all.contains(&k.as_str())).count();
    let mut out = vec![];
    if of(&["Assigning", "PassingMutable"]) > 1 { out.push("says twice what assigning it does".into()); }
    if of(&["NotMut"]) > 1 { out.push("says twice whether it is mut".into()); }
    let part = id.trim_start_matches("hdr:").contains(['.', '[', '*', '(']);
    if part && of(&["NotMut"]) > 0 { out.push("says mut of what isn't declared".into()); }
    // Under wordings.md §23 + §16, a 3-sentence reference header is 35–45 words;
    // with the joined immutable-ref sentence and an index rule (Note 176), up to 55 words.
    let words = text.split("<br>").next().unwrap_or(text).split_whitespace().count();
    let has_joined_or_index = text.contains("borrow it mutably or move it out.") || text.contains("can’t be moved out of ");
    let limit = if has_joined_or_index { 55 } else { 45 };
    if words > limit { out.push(format!("{words} words")); }
    out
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
    let free = says(serde_json::json!({ "Holds": { "what": name("s"), "owns": true, "noun": "String" } }));
    let moved = says(serde_json::json!({ "MovedOut": { "what": [name("s")], "lines": [3], "may": false, "whole": null, "until_new": false } }));
    assert!(against("revoked_privilege", &free).is_some() && against("full_privilege", &free).is_none());
    assert!(against("full_privilege", &moved).is_some() && against("full_privilege_uninit", &moved).is_none());
    assert!(against("full_privilege_gray", &says(serde_json::json!("OtherPathBeside"))).is_none());
}

#[test]
fn a_name_that_says_too_much_is_found() {
    let v = serde_json::json!({ "text": "v" });
    let (moves, isnt) = (serde_json::json!({ "claim": { "Assigning": { "what": v, "noun": "String", "copies": false } } }), serde_json::json!({ "claim": { "NotMut": { "what": v } } }));
    assert!(name_against("hdr:v", &serde_json::json!([moves, isnt]), "String isn't Copy").is_empty());
    assert_eq!(name_against("hdr:v", &serde_json::json!([moves, isnt, isnt]), "v").len(), 1);
    assert_eq!(name_against("hdr:v", &serde_json::json!([moves, moves]), &"word ".repeat(46)).len(), 2);
    assert_eq!(name_against("hdr:p@b3_p0.x", &serde_json::json!([moves, isnt]), "p.x").len(), 1);
}

#[test]
fn mir_temporary_check_spares_declared_names() {
    assert_eq!(mir_temporaries("_1 is a shared reference to _0", "let _0 = 1; let _1 = &_0;"), Vec::<String>::new());
    assert_eq!(mir_temporaries("Move from _3 to x", "let x = f();"), vec!["_3".to_owned()]);
    assert_eq!(mir_temporaries("field t._1 and x_2", ""), Vec::<String>::new());
    assert_eq!(leaks("rate 5%3", ""), vec!["%N".to_owned()]);
}
