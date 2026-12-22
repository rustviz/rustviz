//! What V2 (the default) tells the reader, against rustc: the V2 render of
//! every fixture. `corpus.rs` makes the same kind of checks on V1.
//!
//! There is no list of known failures. A failure is a sentence or a line that
//! rustc contradicts: fix the plugin, never the expectation.
//!
//! Opt-in like the other rustc oracles (`RV3_ORACLE=1`), since each program is
//! compiled several times. `RV_INVARIANTS_ONLY=learner/,book/c4` narrows it.
mod common;

use common::oracle::{self, Stats, Violation};
use rustviz_lib::Rustviz;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Every directory of fixture programs; "" is `rustviz-plugin/tests` itself.
const DIRS: &[&str] = &["", "book", "edition2024", "geometry_1907", "known_bugs", "learner", "rv3_issues", "shapes"];

fn tests_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-plugin/tests")
}

fn fixtures() -> Vec<String> {
    let mut names = Vec::new();
    for dir in DIRS {
        for entry in std::fs::read_dir(tests_dir().join(dir)).unwrap_or_else(|e| panic!("read {dir:?}: {e}")) {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let stem = path.file_stem().unwrap().to_str().unwrap();
                names.push(if dir.is_empty() { stem.to_owned() } else { format!("{dir}/{stem}") });
            }
        }
    }
    if let Ok(only) = std::env::var("RV_INVARIANTS_ONLY") {
        names.retain(|n| only.split(',').any(|p| !p.is_empty() && n.starts_with(p)));
    }
    names.sort();
    names
}

fn on() -> bool {
    std::env::var("RV3_ORACLE").is_ok_and(|v| !v.is_empty() && v != "0")
}

fn setup() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        std::env::set_var("RV_RUNNER", "local");
        std::env::remove_var("RV3_TOOLTIP_V2");
        common::use_render_cache();
    });
}

/// Runs `check` on the source and V2 panels of every fixture and fails with
/// everything it reports.
fn hold(what: &str, check: impl Fn(&str, &str, &str) -> (Vec<Violation>, Stats) + Sync) {
    if !on() {
        eprintln!("{what}: skipped (set RV3_ORACLE=1 to run it)");
        return;
    }
    setup();
    let names = fixtures();
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::new());
    common::workers::run(names.len(), || loop {
        let Some(name) = names.get(next.fetch_add(1, Ordering::Relaxed)) else { break };
        let src = std::fs::read_to_string(tests_dir().join(format!("{name}.rs"))).unwrap();
        let checked = Rustviz::new(&src).map_err(|e| e.to_string()).and_then(|rv| {
            let timeline = rv.timeline_panel_string();
            // (A render without V2's marks would pass everything.)
            if !rv.warnings().is_empty() { return Err(rv.warnings().join(" ")) }
            Ok(check(&src, &timeline, &rv.code_panel_string()))
        });
        results.lock().unwrap().push((name.clone(), checked));
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by(|a, b| a.0.cmp(&b.0));
    let mut total = Stats::default();
    let mut wrong = Vec::new();
    for (name, checked) in results {
        match checked {
            Ok((violations, stats)) => {
                total.add(&stats);
                wrong.extend(violations.into_iter().map(|v| format!("{name}\t{}\tL{}\t{}\t{}", v.check, v.line, v.var, v.text)));
            }
            Err(e) => wrong.push(format!("{name}\tno render\t{e}")),
        }
    }
    eprintln!("{what}: {} programs, {} claims, {} tested ({} name a holder), {} contradicted; not tested: {:?}",
        total.programs, total.claims, total.tested, total.holders, total.violations, total.skips);
    assert!(total.tested > 0 || std::env::var_os("RV_INVARIANTS_ONLY").is_some(), "{what} tested nothing");
    assert!(wrong.is_empty(), "{what}: rustc contradicts V2 in {} places:\n{}", wrong.len(), wrong.join("\n"));
}

/// The drawn state of every variable after every statement: a use the drawing
/// shows as fine must compile, and one it rules out must not.
#[test]
fn v2_states_match_rustc() {
    hold("v2_states_match_rustc", |src, timeline, code| {
        let (violations, _, stats) = oracle::check(src, timeline, code);
        (violations, stats)
    });
}

/// Every access a stroke's caption forbids is refused by rustc.
#[test]
fn v2_denials_match_rustc() {
    hold("v2_denials_match_rustc", oracle::denials::check);
}

/// Who holds a borrow, how long, and which use of a reference is the last:
/// every sentence that names a holder, against rustc's NLL facts.
#[test]
fn v2_holders_match_rustc() {
    hold("v2_holders_match_rustc", |src, timeline, _| {
        // (A hidden line shifts the page's rows from the source's lines.)
        if oracle::has_marker(src) {
            let mut stats = Stats { programs: 1, ..Stats::default() };
            stats.skips.insert("program: rustviz: hide/skip", 1);
            return (vec![], stats);
        }
        let ((violations, _), found) = common::holders::check(src, timeline);
        let violations = violations.into_iter().map(|v| Violation {
            check: v.check, line: v.row, var: v.column, text: format!("{} ({})", v.claim, v.why),
        }).collect::<Vec<_>>();
        let mut stats = Stats { programs: 1, claims: found.claims, tested: found.tested, holders: found.tested, violations: found.violations, ..Stats::default() };
        for (why, n) in found.skips { *stats.skips.entry(why.into()).or_default() += n; }
        (violations, stats)
    });
}

/// The holder check finds one false sentence of each form it reads.
#[test]
fn a_false_holder_is_caught() {
    if !on() { return }
    setup();
    let src = "fn main() {\n    let mut s = String::from(\"a\");\n    let t = String::from(\"b\");\n    let r = &mut s;\n    let q = &t;\n    let u = String::from(\"c\");\n    let p = &u;\n    println!(\"{q}\");\n    r.push('x');\n    r.push('y');\n    println!(\"{p} {s}\");\n}\n";
    let timeline = Rustviz::new(src).unwrap().timeline_panel_string();
    let found = |timeline: &str| common::holders::check(src, timeline).0.0.into_iter().map(|v| v.check).collect::<std::collections::BTreeSet<_>>();
    assert!(found(&timeline).is_empty(), "{:?}", common::holders::check(src, &timeline).0.0);
    for (check, from, to) in [
        // q holds no borrow of s.
        ("holder-in-use", "s is mutably borrowed through r.", "s is mutably borrowed through q."),
        ("holder-held", "q receives an immutable reference to t.", "q receives an immutable reference to u."),
        ("holder-held", "p is an immutable reference to u.", "p is an immutable reference to t."),
        // p holds no borrow of t.
        ("holder-done", "The immutable borrow of t created for q ends", "The immutable borrow of t created for p ends"),
        // r is used on L9 and again on L10.
        ("holder-last-use", "push borrows *r mutably until the call returns.", "This is the last direct use of the reference in r."),
    ] {
        assert!(timeline.contains(from), "no {from:?} in the captions; change the edit to what they say now");
        assert!(found(&timeline.replace(from, to)).contains(check), "missed {to:?}: {:?}", found(&timeline.replace(from, to)));
    }
}

/// The checks find a caption made false by hand, of each kind they look for.
#[test]
fn a_false_caption_is_caught() {
    if !on() { return }
    setup();
    let src = "fn main() {\n    let mut s = String::from(\"a\");\n    let t = String::from(\"b\");\n    let r = &mut s;\n    let q = &t;\n    println!(\"{q}\");\n    r.push('c');\n    println!(\"{q}{s}\");\n}\n";
    let rv = Rustviz::new(src).unwrap();
    let (timeline, code) = (rv.timeline_panel_string(), rv.code_panel_string());
    let found = |timeline: &str| oracle::denials::check(src, timeline, &code).0.into_iter().map(|v| v.check).collect::<std::collections::BTreeSet<_>>();
    assert!(found(&timeline).is_empty(), "{:?}", oracle::denials::check(src, &timeline, &code).0);
    let with = |from: &str, to: &str| {
        assert!(timeline.contains(from), "no {from:?} in the captions; change the edit to what they say now");
        timeline.replace(from, to)
    };
    for (what, false_timeline) in [
        // q holds no borrow of s.
        ("holder", with("mutably borrowed through r", "mutably borrowed through q")),
        // rustc refuses reading s, too.
        ("denial-too-little", with("s is mutably borrowed through r. You can’t use s directly here.", "You can’t change s here.")),
        // Nothing forbids reading t while q borrows it.
        ("denial", with("You can’t use s directly here.", "You can’t use t here.")),
        ("denial-unread", with("You can’t use s directly here.", "You can’t frob s here.")),
    ] {
        assert!(found(&false_timeline).contains(what), "missed a false caption of the kind {what:?}: {:?}", found(&false_timeline));
    }
}
