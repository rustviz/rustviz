//! The drawing's known flaws, `drawing_known.tsv`: one line per flaw with
//! check, program, kind, mark and cause.

use std::collections::BTreeSet;

type Key = (String, String, String, String);

/// One finding of a check, now.
pub struct Row { pub program: String, pub kind: String, pub mark: String, pub message: String }

fn known() -> BTreeSet<Key> {
    let mut out = BTreeSet::new();
    for line in include_str!("../drawing_known.tsv").lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        let [check, program, kind, mark, cause] = f[..] else { panic!("drawing_known.tsv: not five fields: {line:?}") };
        assert!(!cause.trim().is_empty(), "drawing_known.tsv: no cause: {line:?}");
        assert!(out.insert((check.into(), program.into(), kind.into(), mark.into())), "drawing_known.tsv: listed twice: {line:?}");
    }
    out
}

/// Fails if `found`, the findings of `check` over the programs `names`,
/// aren't exactly the listed ones.
pub fn compare(check: &str, names: &[String], found: &[Row]) {
    let names: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let listed: BTreeSet<Key> = known().into_iter().filter(|k| k.0 == check && names.contains(k.1.as_str())).collect();
    let key = |f: &Row| (check.to_owned(), f.program.clone(), f.kind.clone(), f.mark.clone());
    let new: Vec<String> = found.iter().filter(|f| !listed.contains(&key(f)))
        .map(|f| format!("NEW  {} {}: {}", f.program, f.kind, f.message)).collect();
    let now: BTreeSet<Key> = found.iter().map(key).collect();
    let gone: Vec<String> = listed.difference(&now).map(|k| format!("GONE {} {}: {}", k.1, k.2, k.3)).collect();
    eprintln!("drawing, {check}: {} programs, {} known flaws", names.len(), listed.len());
    assert!(new.is_empty() && gone.is_empty(),
        "the drawing's flaws differ from rustviz-lib/tests/drawing_known.tsv. NEW: a flaw this change introduced. \
         GONE: fixed, take its line off the list.\n{} new, {} gone\n{}\n{}", new.len(), gone.len(), new.join("\n"), gone.join("\n"));
}
