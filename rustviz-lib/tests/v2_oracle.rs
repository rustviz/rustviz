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

#[test]
fn a_false_denial_beside_a_macro_is_caught() {
    if !on() { return }
    setup();
    let src = include_str!("../../rustviz-plugin/tests/rv3_v2_iterator_contents.rs");
    let rv = Rustviz::new(src).unwrap();
    let (timeline, code) = (rv.timeline_panel_string(), rv.code_panel_string());
    let found = |s: &str| oracle::denials::check(src, s, &code).0;
    assert!(found(&timeline).is_empty(), "{:?}", found(&timeline));
    // Read option just before assert_eq!, or an independent value after
    // it. Keep another copy of the true denial in the very same batch.
    let claim = "option after the read on L18";
    assert!(timeline.matches(claim).count() > 1);
    for (lie, place, line) in [
        ("option after the read on L17", "option", 17),
        ("values after the read on L18", "values", 18),
    ] {
        let edited = timeline.replacen(claim, lie, 1);
        let wrong = found(&edited);
        assert!(wrong.iter().any(|v| v.check == "denial" && v.line == line && v.text.contains(place)), "{lie}: {wrong:?}");
    }
}

#[test]
fn a_wrong_capture_or_a_wrong_row_is_caught() {
    if !on() { return }
    setup();
    for (src, lender, wrong_lender, event, early, row) in [
        (include_str!("../../rustviz-plugin/tests/known_bugs/1627_closure_unique_capture.rs"),
         "another closure takes mutable access through r", "another closure takes mutable access through f",
         "use f after L19", "use f after L18", 18),
        (include_str!("../../rustviz-plugin/tests/rtfix1_rt03_closure_unique_immutable_capture.rs"),
         "It keeps mutable access through r", "It keeps mutable access through add_bang",
         "use add_bang after println! on L10", "use add_bang after println! on L9", 9),
    ] {
        let rv = Rustviz::new(src).unwrap();
        let (timeline, code) = (rv.timeline_panel_string(), rv.code_panel_string());
        let found = |s: &str| oracle::denials::check(src, s, &code).0;
        assert!(found(&timeline).is_empty(), "{:?}", found(&timeline));
        assert!(timeline.contains(lender) && timeline.contains(event));
        let wrong = found(&timeline.replace(lender, wrong_lender));
        assert!(wrong.iter().any(|v| v.check == "holder"), "{wrong_lender}: {wrong:?}");
        let wrong = found(&timeline.replace(event, early));
        assert!(wrong.iter().any(|v| v.check == "denial" && v.line == row), "{early}: {wrong:?}");
    }
}
