//! Check where each path enters, including the path that skips the pattern.
use super::*;

fn released(d: &Document<'_>, key: &str, failure: &str, arrow: &str) {
    fork(d, key, failure, arrow);
    let a = decision_point(d, key);
    let b = decision_point(d, failure);
    assert_eq!(a.1, b.1);
    restricted(d, key, b);
    let hash = port_id(d, key).attribute("data-hash");
    // A pattern mismatch retains its independent entrance. It does
    // not touch the dot ending a loan that it did not take.
    assert!(d.descendants().any(|n| n.has_tag_name("line")
        && n.attribute("data-hash") == hash
        && coord(n, "x1") == coord(n, "x2")
        && coord(n, "x1") > b.0 + 10.
        && coord(n, "y1") < b.1
        && coord(n, "y2") >= b.1));
    assert!(d.descendants().any(|n| n.has_tag_name("line")
        && n.attribute("data-hash") == hash
        && dist((coord(n, "x1"), coord(n, "y1")), b) < 2.
        && coord(n, "x2") > b.0 + 10.
        && (coord(n, "y2") - b.1).abs() < 2.));
}

#[test]
fn result_mismatch() {
    inspect_turn(
        "result_mismatch",
        r#"fn f(s: Result<String, String>) {
    let x = match s {
        Ok(x) if x.len() != 0 => x,
        Ok(mut x) | Err(mut x) => {
            x.push('!');
            x
        }
    };
    drop(x);
}
"#,
        |d| {
            released(
                d,
                "s@L3:dot:static_lend+static_reacquire+move",
                "s@L3:dot:static_reacquire",
                "s>x@b3_p1@L3:arrow:move",
            );
        },
    );
}

#[test]
fn tuple_pattern() {
    inspect_turn(
        "tuple_pattern",
        r#"// shape: patterns: a guarded arm that moves a tuple field, then a fallback arm.
// Found by ver13 (probes/shapes/s41_guard_moves_then_fallback.rs); class CR18.
fn keep(v: Vec<i32>) -> usize {
    v.len()
}

fn main() {
    let data = (vec![1, 2, 3], true);
    let n = match data {
        (v, true) if !v.is_empty() => keep(v),
        (v, _) => v.len() + 100,
    };
    println!("{n}");
}
"#,
        |d| {
            released(
                d,
                "data.0@L10:dot:static_lend+static_reacquire+move",
                "data.0@L10:dot:static_reacquire",
                "data.0>v@b4_p1@L10:arrow:move",
            );
        },
    );
}

#[test]
fn nested_guard_loan() {
    inspect_turn(
        "nested_guard_loan",
        r#"// combo: panic_unwind + guard: panicking inside a match guard unwinds and drops the scrutinee as a whole because no pattern binding was moved yet
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn check(boom: bool) -> bool {
    if boom {
        panic!("guard panic");
    }
    true
}

fn run(opt: Option<Guard>, boom: bool) -> u8 {
    match opt {
        Some(g) if { let _ = &opt; check(boom) } => g.0,
        _ => 0,
    }
}

fn main() {
    let _ = run(Some(Guard(1)), false);
}
"#,
        |d| {
            released(
                d,
                "opt@L16:dot:move+static_lend+static_reacquire",
                "opt@L16:dot:static_reacquire",
                "opt>g@L16:arrow:move",
            );
            let key = "opt@L16:dot:move+static_lend+static_reacquire";
            let attempt = decision_point(d, key);
            let issue = d
                .descendants()
                .filter_map(|n| n.attribute("data-rv-id"))
                .find(|id| id.starts_with("opt@L16:dot:borrow#"))
                .unwrap();
            let start = decision_point(d, issue);
            assert_eq!(start.0, attempt.0);
            assert!(start.1 <= attempt.1 - 12.);
        },
    );
}

#[test]
fn copy_before_macro() {
    inspect_turn(
        "copy_before_macro",
        r#"fn main() {
    let mut z = String::from("old");
    let opt = Some(5);
    match opt {
        Some(n) if { z = n.to_string(); n > 3 } => println!("big {}", z),
        _ => println!("other {}", z),
    }
}
"#,
        |d| {
            released(
                d,
                "opt@L5:dot:static_lend+static_reacquire+duplicate",
                "opt@L5:dot:static_reacquire",
                "opt>n@L5:arrow:copy",
            );
        },
    );
}

#[test]
fn irrefutable_tuple() {
    inspect_turn(
        "irrefutable_tuple",
        r#"// #395: `t.0` and `t.1.1` are moved out only when the first arm is
// taken. If the `_` arm runs, they still own their Strings, and Rust
// drops them at the end of `main` (a runtime drop flag decides). So
// `t`'s scope end can't say they "were moved out earlier".

fn main() {
    let t = (String::from("a"), (1, String::from("b")));
    match t {
        (first, (n, second)) if n > 0 => println!("{} {}", first, second),
        _ => {}
    }
}
"#,
        |d| {
            fork(
                d,
                "t.0@L9:dot:static_lend+static_reacquire+move",
                "t.0@L9:dot:static_reacquire",
                "t.0>first@L9:arrow:move",
            );
            fork(
                d,
                "t.1.0@L9:dot:static_lend+static_reacquire+duplicate",
                "t.1.0@L9:dot:static_reacquire",
                "t.1.0>n@L9:arrow:copy",
            );
            fork(
                d,
                "t.1.1@L9:dot:static_lend+static_reacquire+move",
                "t.1.1@L9:dot:static_reacquire",
                "t.1.1>second@L9:arrow:move",
            );
        },
    );
}

#[test]
fn break_after_guard() {
    inspect_turn(
        "break_after_guard",
        r#"pub fn f(mut v: Vec<Option<String>>) {
    loop {
        let Some(t) = v.pop() else { break };
        match t {
            Some(x) if x.len() > 2 => break,
            _ => {}
        }
    }
}
"#,
        |d| {
            released(
                d,
                "t@L5:dot:static_lend+static_reacquire+move+owner_go_out_of_scope",
                "t@L5:dot:conditional_release",
                "t>x@L5:arrow:move",
            );
        },
    );
}

#[test]
fn both_arms_see_store() {
    inspect_turn(
        "both_arms_see_store",
        r#"// combo: guard + rest_pat + partial_move: a guarded struct pattern with .. only partially moves the struct if the guard passes
struct Job {
    name: String,
    notes: String,
    priority: u8,
}

fn take_urgent(mut job: Job) -> (Option<String>, usize) {
    let taken = match job {
        Job { name, priority, .. } if { job.notes= Default::default(); priority > 5 } => Some(name),
        _ => None,
    };
    (taken, job.notes.len())
}

fn main() {
    let j = Job { name: String::from("a"), notes: String::from("b"), priority: 9 };
    let _ = take_urgent(j);
}
"#,
        |d| {
            let key = "job.notes@L10:dot:owner_drop_at_reassign+acquire";
            let start = decision_point(d, key);
            let fork = decision_point(d, "job.notes@L10:dot:branch");
            let hash = port_id(d, key).attribute("data-hash");
            let mut seen = false;
            for n in d.descendants().filter(|n| {
                n.has_tag_name("line")
                    && n.attribute("data-hash") == hash
                    && n.attribute("data-rv-kind") == Some("branch_line")
                    && n.attribute("data-rv-leg")
                        .is_some_and(|l| l.ends_with(".1"))
            }) {
                let a = (coord(n, "x1"), coord(n, "y1"));
                assert!(
                    dist(a, fork) > 5.,
                    "the other arm skips job.notes = Default::default()"
                );
                if dist(a, start) < 3. {
                    seen = true;
                    assert!(coord(n, "x2") > start.0 + 20.);
                }
            }
            assert!(seen, "the false arm must begin at the store");
        },
    );
}
