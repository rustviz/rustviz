//! The drawn ways between two dots against rustc's control flow, on the
//! pages users get (V2 text, the default).
//!
//! `scripts/rv3_route_corpus.py` renders every program with rustc's own
//! event dump and walks each drawn line with `rv3_route_check.py`;
//! `rv3_route_v2.py` holds V2's drawing conventions. What is left is
//! compared with the rows `routes` of `drawing_known.tsv`. It keeps its own
//! renders (`<target>/tmp/rv-route-cache`): the dump isn't part of the
//! render cache. `RV_INVARIANTS_ONLY` works as in `drawing.rs`.

mod common;

use common::fixtures::drawing_snippets;
use common::known;
use std::path::{Path, PathBuf};
use std::{env, fs, process::Command};

fn script(name: &str) -> Command {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut run = Command::new("python3");
    run.arg(root.join("scripts").join(name)).arg("--cache").arg(Path::new(env!("CARGO_TARGET_TMPDIR")).join("rv-route-cache"));
    // (Both are part of the cache's key and change nothing here.)
    run.env_remove("RV_INVARIANTS_ONLY").env_remove("RV_INVARIANTS_EXTRA");
    run
}

/// As many renders at once as `common::workers` runs.
fn jobs() -> String { env::var("DRAWING_JOBS").unwrap_or_else(|_| "4".into()) }

#[test]
fn drawn_ways_are_rustcs_on_v2() {
    let names = drawing_snippets();
    let out: PathBuf = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("rv-routes-{}", std::process::id()));
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("names.txt"), names.join("\n")).unwrap();
    let run = script("rv3_route_corpus.py").arg("--out").arg(&out).arg("--names").arg(out.join("names.txt"))
        .args(["--jobs", &jobs()]).output().expect("python3 runs");
    assert!(run.status.success(), "rv3_route_corpus.py failed:\n{}", String::from_utf8_lossy(&run.stderr));
    let read = |name: &str| fs::read_to_string(out.join(name)).unwrap();
    let failed = read("failed.tsv");
    assert!(failed.is_empty(), "programs that could not be checked:\n{failed}");
    let rows: Vec<known::Row> = read("findings.tsv").lines().map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        known::Row { program: f[2].into(), kind: f[1].into(), mark: f[3].into(), message: f[3].into() }
    }).collect();
    known::compare("routes", &names, &rows);
    fs::remove_dir_all(&out).unwrap();
}

/// Every convention of `rv3_route_v2.py` still fails on a damaged drawing.
#[test]
fn route_conventions_fail_on_a_broken_drawing() {
    let run = script("test_rv3_route_v2.py").output().expect("python3 runs");
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
}
