//! Integration harness. All suites invoke the installed plugin, including
//! cases with no in-scope functions. No source fixture is executed.
#![allow(dead_code)]

pub mod page;
pub mod plugin;
pub mod rustc;

use page::Report;
use rustviz_lib::Rustviz;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustviz-plugin/tests")
}

pub fn read(name: &str) -> String {
    let file = root().join(format!("{name}.rs"));
    std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("read {file:?}: {e}"))
        .replace("\r\n", "\n")
}

pub fn files(dir: &str) -> Vec<String> {
    let mut names = vec![];
    for entry in std::fs::read_dir(root().join(dir)).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            names.push(path.file_stem().unwrap().to_str().unwrap().to_owned());
        }
    }
    names.sort();
    names
}

pub fn enabled(key: &str) -> bool {
    std::env::var(key).is_ok_and(|v| !v.is_empty() && v != "0")
}

pub fn run<T: Sync>(
    suite: &str,
    cases: &[(String, String, T)],
    jobs_var: &str,
    inspect: impl Fn(&str, &T, &Rustviz, &Report) + Sync,
) {
    assert!(!cases.is_empty(), "empty {suite} suite");
    plugin::ensure_installed();
    let oracle = enabled("RV3_ORACLE") || enabled("RV_ORACLE");
    let verbose = enabled("RV_ORACLE_VERBOSE");
    let report_cases = enabled("RV_REPORT_CASES");
    let jobs = std::env::var(jobs_var)
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(4)
        .clamp(1, cases.len());
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let totals = Mutex::new(Report::default());
    std::thread::scope(|sc| {
        for _ in 0..jobs {
            sc.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some((name, src, input)) = cases.get(index) else {
                    break;
                };
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let rv = plugin::render(src).unwrap_or_else(|e| panic!("{name}: {e}"));
                    let r = page::verify(src, &rv, oracle);
                    inspect(name, input, &rv, &r);
                    if verbose {
                        eprintln!(
                            "CASE {suite} {name} bodies={} drawn={} author={} marks={} probes={}",
                            r.bodies, r.drawn, r.author, r.marks, r.probes
                        );
                    }
                    let mut t = totals.lock().unwrap();
                    t.bodies += r.bodies;
                    t.drawn += r.drawn;
                    t.author += r.author;
                    t.marks += r.marks;
                    t.probes += r.probes;
                }));
                let reason = result.as_ref().err().map(|e| {
                    e.downcast_ref::<String>()
                        .map(String::as_str)
                        .or_else(|| e.downcast_ref::<&str>().copied())
                        .unwrap_or("plugin check panicked")
                });
                if report_cases {
                    // tools/progen needs one answer per input, including
                    // passes. A panic may contain newlines or other paths.
                    eprintln!("RV_CASE {}", serde_json::json!([name, oracle, reason]));
                }
                if let Some(reason) = reason {
                    failures.lock().unwrap().push(format!("{name}: {reason}"));
                }
            });
        }
    });
    let mut bad = failures.into_inner().unwrap();
    bad.sort();
    let t = totals.into_inner().unwrap();
    eprintln!("{suite}: {} pages passed, {} failed, {} functions, {} drawn, {} author omissions, {} other omissions, {} hovers, {} compiler edits",cases.len()-bad.len(),bad.len(),t.bodies,t.drawn,t.author,t.bodies-t.drawn-t.author,t.marks,t.probes);
    assert!(
        bad.is_empty(),
        "{suite}: {} failures\n{}",
        bad.len(),
        bad.join("\n")
    );
}
