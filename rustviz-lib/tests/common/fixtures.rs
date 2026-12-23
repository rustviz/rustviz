//! The programs the corpus-wide checks run on.

use std::{env, fs, path::PathBuf};

/// Fixtures the well-formedness test does not render, each with the reason.
/// Every other `.rs` file in `rustviz-plugin/tests/` (and `edition2024/`) is
/// rendered by `corpus_all_fixtures_produce_well_formed_svg`, so a new
/// fixture is run automatically and a crash in it can't go unnoticed. A
/// fixture that crashes the plugin gets a `crash` issue (CLAUDE.md) and an
/// entry here naming it.
pub const SKIP_WELL_FORMED: &[(&str, &str)] = &[];

/// Stems of every fixture, sorted; `edition2024/x` for the subdirectory.
pub fn all_fixtures() -> Vec<String> {
    let mut names = Vec::new();
    for dir in ["", "edition2024"] {
        let d = corpus_dir().join(dir);
        for entry in fs::read_dir(&d).unwrap_or_else(|e| panic!("read {:?}: {}", d, e)) {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let stem = path.file_stem().unwrap().to_str().unwrap();
            names.push(if dir.is_empty() { stem.to_string() } else { format!("{}/{}", dir, stem) });
        }
    }
    names.sort();
    names
}

pub fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("rustviz-plugin")
        .join("tests")
}

pub fn read_corpus(name: &str) -> String {
    let path = corpus_dir().join(format!("{}.rs", name));
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {:?}: {}", path, e))
}

pub fn geometry_repros() -> Vec<String> {
    let dir = "geometry_1907";
    let mut names: Vec<_> = fs::read_dir(corpus_dir().join(dir)).unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "rs"))
        .map(|path| format!("{dir}/{}", path.file_stem().unwrap().to_str().unwrap()))
        .collect();
    names.sort();
    names
}

/// The programs the property checks run on: every fixture (minus
/// `SKIP_WELL_FORMED`), Book snippet and known-bug repro, plus
/// `RV_INVARIANTS_EXTRA`'s files, narrowed by `RV_INVARIANTS_ONLY`; sorted.
pub fn property_snippets() -> Vec<String> {
    snippets(&["book", "known_bugs"])
}

/// The programs the drawing checks run on (`drawing.rs`):
/// `property_snippets` and every other folder of programs a test renders.
/// `inline/` holds short programs, each once written for one question about
/// the figure and named after the test that asked it.
pub fn drawing_snippets() -> Vec<String> {
    snippets(&["book", "known_bugs", "learner", "shapes", "rv3_issues", "inline"])
}

fn snippets(dirs: &[&str]) -> Vec<String> {
    let skipped: Vec<&str> = SKIP_WELL_FORMED.iter().map(|(n, _)| *n).collect();
    let mut names: Vec<String> = all_fixtures().into_iter().filter(|n| !skipped.contains(&n.as_str())).collect();
    for dir in dirs {
        let d = corpus_dir().join(dir);
        for entry in fs::read_dir(&d).unwrap_or_else(|e| panic!("read {:?}: {}", d, e)) {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                names.push(format!("{}/{}", dir, path.file_stem().unwrap().to_str().unwrap()));
            }
        }
    }
    names.extend(geometry_repros());
    // Programs outside the corpus (a generator's output, bug repros):
    // reported like the rest. An absolute name is read from its path.
    if let Ok(extra) = env::var("RV_INVARIANTS_EXTRA") {
        for entry in fs::read_dir(&extra).unwrap_or_else(|e| panic!("read {:?}: {}", extra, e)) {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) == Some("rs") {
                let path = fs::canonicalize(&path).unwrap();
                names.push(path.with_extension("").to_str().unwrap().to_owned());
            }
        }
    }
    if let Ok(only) = env::var("RV_INVARIANTS_ONLY") {
        let prefixes: Vec<&str> = only.split(',').filter(|p| !p.is_empty()).collect();
        names.retain(|n| prefixes.iter().any(|p| n.starts_with(p)));
    }
    names.sort();
    names
}
