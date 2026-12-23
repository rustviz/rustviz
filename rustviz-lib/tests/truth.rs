//! Is what the pages say true? rustc is asked, not the plugin: every claim of
//! a finished page goes through `scripts/text_truth.py`, which confirms it,
//! contradicts it (with rustc's answer) or leaves it undecided. It shares
//! nothing with the code that makes the claims. Checked are the programs of
//! the Book, learner, shapes and of the regression tables.
//!
//! Only its gate counts here (`--gate`): the kinds of claim it hardly ever
//! contradicts wrongly, and those where rustc itself was asked.
//!
//! What is false today stands in `truth_known.tsv`, one line per claim:
//! form, program, mark, cause. A new one fails the test, and so does a listed
//! one that is gone (take it off the list), so the list only shrinks. Of the Book
//! two programs stand in it (`BOOK` below), and no other may be added.
//! `TRUTH_FINDINGS=<file>` writes all findings (form, program, mark, sentence,
//! rustc's answer); `RV_TRUTH_ONLY=book/,learner/box_` checks only the programs
//! whose name starts so.
//!
//! Needs `python3` and the toolchain's rustc-dev; Linux only (the answers are
//! rustc's and the same everywhere). rustc's answers are kept in
//! `target/truth/cache`, the pages in the tests' render cache.
#![cfg(target_os = "linux")]

mod common;

use common::fixtures::{corpus_dir, read_corpus};
use common::workers;
use rustviz_lib::Rustviz;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// What stops the gate: form, program, mark, sentence, rustc's answer.
type Finding = [String; 5];

/// The Book, learner, shapes, and every program a regression table names.
fn programs() -> Vec<String> {
    let mut names = BTreeSet::new();
    for dir in ["book", "learner", "shapes"] {
        for file in std::fs::read_dir(corpus_dir().join(dir)).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") { names.insert(format!("{dir}/{}", path.file_stem().unwrap().to_str().unwrap())); }
        }
    }
    let tables = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/regressions");
    for file in std::fs::read_dir(tables).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") { continue; }
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            if let Some(id) = line.trim_start().strip_prefix("id: \"").and_then(|l| l.split('"').next()) { names.insert(id.to_owned()); }
        }
    }
    names.into_iter().collect()
}

/// The page as the plugin prints it, in the form the script reads.
fn page(program: &str) -> Option<serde_json::Value> {
    let page = Rustviz::new(&read_corpus(program)).ok()?;
    Some(serde_json::json!({ "timeline_panel": page.timeline_panel_string(), "claims": page.claims() }))
}

fn keep(dir: &Path, program: &str, page: &serde_json::Value) {
    std::fs::write(dir.join(program.replace('/', "__") + ".json"), page.to_string()).unwrap();
}

/// Runs the gate on these programs, whose pages stand in `pages`.
fn gate(programs: &[&str], pages: &Path, jobs: usize) -> Vec<Finding> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let stops = pages.join("stops.tsv");
    let out = Command::new("python3").arg(root.join("scripts/text_truth.py"))
        .arg("--gate").arg("--pages").arg(pages).arg("--stops").arg(&stops).args(["--jobs", &jobs.to_string()])
        .args(programs.iter().map(|p| corpus_dir().join(format!("{p}.rs"))))
        .output().expect("python3 runs scripts/text_truth.py");
    let Ok(stops) = std::fs::read_to_string(&stops) else {
        panic!("scripts/text_truth.py gave no result:\n{}", String::from_utf8_lossy(&out.stderr));
    };
    let found: Vec<Finding> = stops.lines().map(|l| l.split('\t').map(str::to_owned).collect::<Vec<_>>().try_into().unwrap()).collect();
    assert_eq!(out.status.success(), found.is_empty(), "the script's exit code and its list agree");
    found
}

fn set_up() {
    std::env::set_var("RV_RUNNER", "local");
    std::env::set_var("RV_CLAIMS", "1");
    common::use_render_cache();
}

/// The Book's programs with a false claim, found when the check learned to decide
/// every borrow. No other may join them.
const BOOK: &[&str] = &["book/c6_10_match_guard", "book/c8_14_hashmap_entry"];

fn known() -> BTreeSet<[String; 3]> {
    include_str!("truth_known.tsv").lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        let [form, program, mark, cause] = f[..] else { panic!("truth_known.tsv: not four fields: {line:?}") };
        assert!(!cause.is_empty(), "truth_known.tsv: no cause: {line:?}");
        assert!(!program.starts_with("book/") || BOOK.contains(&program), "truth_known.tsv: the Book gets no new case: {line:?}");
        [form, program, mark].map(str::to_owned)
    }).collect()
}

#[test]
fn what_the_pages_say_is_true() {
    set_up();
    let only = std::env::var("RV_TRUTH_ONLY").ok();
    let programs: Vec<String> = programs().into_iter().filter(|p| only.as_ref().is_none_or(|o| o.split(',').any(|x| p.starts_with(x)))).collect();
    let start = std::time::Instant::now();
    let pages = tempfile::tempdir().unwrap();
    let (next, blank) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    workers::run(programs.len(), || while let Some(p) = programs.get(next.fetch_add(1, Ordering::SeqCst)) {
        match page(p) {
            Some(page) => keep(pages.path(), p, &page),
            None => blank.lock().unwrap().push(p.clone()),
        }
    });
    let blank = blank.into_inner().unwrap();
    assert!(blank.is_empty(), "these programs don't draw: {blank:?}");
    let drawn = start.elapsed().as_secs();
    let all = gate(&programs.iter().map(String::as_str).collect::<Vec<_>>(), pages.path(), workers::limit());
    if let Some(file) = std::env::var_os("TRUTH_FINDINGS") { std::fs::write(file, all.iter().map(|f| f.join("\t") + "\n").collect::<String>()).unwrap(); }
    let listed: BTreeSet<_> = known().into_iter().filter(|k| only.is_none() || programs.contains(&k[1])).collect();
    let key = |f: &Finding| [f[0].clone(), f[1].clone(), f[2].clone()];
    let now: BTreeSet<_> = all.iter().map(key).collect();
    let new: Vec<String> = all.iter().filter(|f| !listed.contains(&key(f))).map(|f| format!("NEW  {}  {}  {}\n       page:  {}\n       rustc: {}", f[0], f[1], f[2], f[3], f[4])).collect();
    let gone: Vec<String> = listed.difference(&now).map(|k| format!("GONE {}", k.join("  "))).collect();
    eprintln!("{} programs, {} known false claims; pages {drawn} s, check {} s", programs.len(), listed.len(), start.elapsed().as_secs() - drawn);
    assert!(new.is_empty() && gone.is_empty(), "what the pages say differs from rustviz-lib/tests/truth_known.tsv. NEW: a false claim \
        this change introduced. GONE: fixed, take its line off the list.\n{} new, {} gone\n{}\n{}", new.len(), gone.len(),
        new.iter().take(40).cloned().collect::<Vec<_>>().join("\n"), gone.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}

/// A true sentence of the Book made false: program, mark, the claim's data and
/// its words, each before and after.
type Lie = (&'static str, &'static str, [&'static str; 2], [&'static str; 2]);
const LIES: &[Lie] = &[
    ("book/c10_01_largest_generic", "number_list@L13-14:line:partial_privilege", ["\"how\":\"Shared\"", "\"how\":\"Mutable\""], ["borrowed immutably", "borrowed mutably"]),
    ("book/c10_01_largest_generic", "number_list@L13-14:line:partial_privilege", ["\"Line\":14", "\"Line\":15"], ["Until L14", "Until L15"]),
    ("book/c10_01_largest_generic", "number_list@L12-13:line:full_privilege", ["\"NotMut\":{\"cell\":false,", "\"CanChange\":{\"through\":null,"], ["number_list isn’t mut, so you can’t change it.", "You can read and change it."]),
    ("book/c13_03_fnmut_counter", "inc@L6-7:line:full_privilege_uninit", ["\"line\":6", "\"line\":5"], ["and L6 borrows", "and L5 borrows"]),
    ("book/c4_14_partial_move_field", "p@L8-9:line:full_privilege_uninit", ["\"StillUsable\":{\"what\":[{\"place\":{\"local\":1,\"projection\":[{\"field\":1}]},\"text\":\"p.age\"}]}", "\"StillUsable\":{\"what\":[{\"place\":{\"local\":1,\"projection\":[{\"field\":0}]},\"text\":\"p.name\"}]}"], ["still use p.age", "still use p.name"]),
    ("book/c4_14_partial_move_field", "p@L8-9:line:full_privilege_uninit", ["\"parts\":[{\"place\":{\"local\":1,\"projection\":[{\"field\":0}]},\"text\":\"p.name\"}]", "\"parts\":[{\"place\":{\"local\":1,\"projection\":[{\"field\":1}]},\"text\":\"p.age\"}]"], ["p.name moved out", "p.age moved out"]),
    ("book/c6_04_match_moves_string", "opt@L5-6:branch_line:full_privilege", ["\"NotMut\":{\"cell\":false,", "\"CanChange\":{\"through\":null,"], ["opt isn’t mut, so you can’t change it.", "You can read and change it."]),
    ("book/c13_02_fnonce_move_return", "s@L3:dot:move", ["\"does\":\"Returns\"", "\"does\":\"OnlyReads\""], ["it returns s", "it only reads s"]),
    ("book/c13_03_fnmut_counter", "inc@L6:dot", ["\"how\":\"Mutable\"", "\"how\":\"Shared\""], ["the mutable borrow", "the immutable borrow"]),
    ("book/c13_08_iter_mut", "v@L3:dot:borrow", ["\"LoopKeeps\":{\"by\":\"iter_mut\",\"how\":\"Mutable\"", "\"LoopKeeps\":{\"by\":\"iter_mut\",\"how\":\"Shared\""], ["iter_mut borrows v mutably", "iter_mut borrows v immutably"]),
    // (One of two holders left out; over when the call returns, though its result keeps it.)
    ("book/c4_06_nll_shared_then_mut", "s@L4-5:line:partial_privilege", [",{\"place\":{\"local\":3,\"projection\":[]},\"text\":\"r2\"}", ""], ["by r1 and r2", "by r1"]),
    ("book/c10_01_largest_generic", "number_list@L13:dot:borrow", ["{\"Keeps\":{\"until\":{\"LastUse\":{\"anew\":false,\"line\":14,\"of\":{\"All\":[{\"place\":{\"local\":4,\"projection\":[]},\"text\":\"result\"}]}}},\"who\":{\"All\":[{\"place\":{\"local\":4,\"projection\":[]},\"text\":\"result\"}]}}}", "\"OnlyHere\""], [", and result keeps this borrow until result’s last use on L14", " until it returns"]),
];

/// The test sees a false sentence: each of these stops the gate at its mark,
/// and nothing else on the page does.
#[test]
fn a_false_sentence_is_found() {
    set_up();
    let (next, missed) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    workers::run(LIES.len(), || while let Some((program, mark, data, words)) = LIES.get(next.fetch_add(1, Ordering::SeqCst)) {
        let mut page = page(program).unwrap();
        let said = page["claims"][mark].to_string();
        assert!(said.contains(data[0]), "{program} {mark} no longer claims {}: {said}", data[0]);
        page["claims"][mark] = serde_json::from_str(&said.replace(data[0], data[1])).unwrap();
        let svg = page["timeline_panel"].as_str().unwrap().to_owned();
        // (An id stands on the page as XML: `>` is `&gt;`.)
        let id = [mark.to_string(), mark.replace('>', "&gt;")].into_iter().find_map(|m| svg.find(&format!("data-rv-id=\"{m}\""))).unwrap();
        let (a, z) = (svg[..id].rfind('<').unwrap(), id + svg[id..].find('>').unwrap());
        assert!(svg[a..z].contains(words[0]), "{program} {mark} no longer says {:?}: {}", words[0], &svg[a..z]);
        page["timeline_panel"] = format!("{}{}{}", &svg[..a], svg[a..z].replace(words[0], words[1]), &svg[z..]).into();
        let dir = tempfile::tempdir().unwrap();
        keep(dir.path(), program, &page);
        let found = gate(&[program], dir.path(), 1);
        eprintln!("{program} {mark}: {:?} -> {found:?}", words[1]);
        if found.is_empty() || found.iter().any(|f| f[2] != *mark) { missed.lock().unwrap().push(format!("{program} {mark}: {:?} -> {found:?}", words[1])); }
    });
    let missed = missed.into_inner().unwrap();
    assert!(missed.is_empty(), "false sentences not found, or others found with them:\n{}", missed.join("\n"));
}
