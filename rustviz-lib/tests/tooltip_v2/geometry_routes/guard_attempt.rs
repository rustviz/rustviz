//! Endpoints come from the compiled pattern loan and both guard edges.
//! The registered dot alone cannot prove which disk an arrow leaves.
use super::*;

type Pos = (f64, f64);

fn dist(a: Pos, b: Pos) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn shaft(d: &Document<'_>, key: &str) -> Pos {
    let mut points = port_id(d, key)
        .descendants()
        .find_map(|n| {
            if n.has_tag_name("polyline") {
                n.attribute("points")
            } else if n.has_tag_name("path") {
                n.attribute("d")?.strip_prefix('M')
            } else {
                None
            }
        })
        .unwrap()
        .split_whitespace();
    (
        points.next().unwrap().parse().unwrap(),
        points.next().unwrap().parse().unwrap(),
    )
}

fn reaches(d: &Document<'_>, key: &str, start: Pos, end: Pos) -> bool {
    let hash = port_id(d, key).attribute("data-hash").unwrap();
    let sides: Vec<_> = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.attribute("data-hash") == Some(hash)
                && n.attribute("class")
                    .is_some_and(|v| v.starts_with("hollow") || v.starts_with("solid"))
        })
        .map(|n| {
            (
                (coord(n, "x1"), coord(n, "y1")),
                (coord(n, "x2"), coord(n, "y2")),
            )
        })
        .collect();
    let mut nodes = vec![start];
    while let Some(p) = nodes.pop() {
        for &(a, b) in &sides {
            if dist(p, a) < 3.6
                && (b.0 > a.0 + 4. || b.1 > a.1 + 4.)
                && b.0 >= a.0 - 0.01
                && b.1 >= a.1 - 0.01
            {
                if dist(b, end) < 4. {
                    return true;
                }
                nodes.push(b);
            }
        }
    }
    false
}

fn fork(d: &Document<'_>, key: &str, fail: &str, arrow: &str) {
    let group = port_id(d, key);
    let positions: Vec<_> = group
        .descendants()
        .filter(|n| n.has_tag_name("circle"))
        .map(|n| (coord(n, "cx"), coord(n, "cy")))
        .collect();
    let &[common, success] = positions.as_slice() else {
        panic!("guard attempt needs its own entrance before the transfer at {key}")
    };
    assert!(group
        .descendants()
        .skip(1)
        .all(|n| !n.has_attribute("data-rv-id")
            && !n.has_attribute("data-tooltip-text")
            && !n.has_tag_name("polygon")));
    assert_eq!(common.0, success.0);
    assert!(success.1 >= common.1 + 12.);
    let end = decision_point(d, fail);
    assert!(
        reaches(d, key, common, end),
        "failed guard never reaches {fail}"
    );
    assert!(
        !reaches(d, key, success, end),
        "failed guard runs through the move"
    );
    let tail = shaft(d, arrow);
    assert!(dist(tail, success) < 6. && dist(tail, common) > 10.);
}

fn optional(d: &Document<'_>, commit: bool) {
    let id = if commit {
        d.descendants()
            .filter_map(|n| n.attribute("data-rv-id"))
            .find(|v| v.starts_with("slot@L3:dot:borrow#occ-"))
            .unwrap()
    } else {
        "slot@L3:dot:static_lend"
    };
    let issue = decision_point(d, id);
    let end = decision_point(d, "slot@L3:dot:conditional_release");
    let rest = d
        .descendants()
        .find_map(|n| {
            n.attribute("data-rv-id")
                .filter(|id| id.starts_with("slot@L") && id.ends_with(":dot:move"))
        })
        .unwrap();
    let fallback = decision_point(d, rest);
    assert!(
        issue.0 + 10. < end.0 && end.0 + 10. < fallback.0,
        "pattern mismatch must bypass the attempted guard"
    );
    decision_bridge(d, issue, end);
    decision_bridge(
        d,
        end,
        (fallback.0, if commit { end.1 } else { end.1 + 12. }),
    );
    if commit {
        let arrow = shaft(d, "slot>x@L3:arrow:move");
        assert!(
            dist(arrow, issue) > 10.
                && dist(
                    arrow,
                    decision_point(d, "slot@L3:dot:move+static_reacquire")
                ) < 6.
        );
    }
}

fn restricted(d: &Document<'_>, key: &str, to: Pos) {
    let hash = port_id(d, key).attribute("data-hash").unwrap();
    let start = decision_point(d, key);
    let n = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.attribute("data-hash") == Some(hash)
                && n.attribute("class")
                    .is_some_and(|v| v.starts_with("hollow"))
                && dist((coord(*n, "x1"), coord(*n, "y1")), start) < 2.
                && dist((coord(*n, "x2"), coord(*n, "y2")), to) < 2.
        })
        .count();
    assert_eq!(
        n, 2,
        "shared interval should extend from {start:?} to {to:?}"
    );
}

#[test]
fn ref_or_unmatched() {
    inspect_turn(
        "ref_or_unmatched",
        r#"fn run(a: bool, b: bool, slot: Option<Vec<u8>>) {
    match slot {
        Some(ref x) if !b => {
            let mut slot = Some(x); drop(slot.take());
        }
        rest => drop(rest),
    }
}
"#,
        |d| optional(d, false),
    );
}

#[test]
fn short_circuit_ref() {
    inspect_turn(
        "short_circuit_ref",
        r#"fn run(a: bool, b: bool, slot: Option<Result<String,String>>) {
    match slot {
        Some(ref x) if a && b => {
            std::hint::black_box(x);
        }
        rest => drop(rest),
    }
}
"#,
        |d| optional(d, false),
    );
}

#[test]
fn by_value_or_unmatched() {
    inspect_turn(
        "by_value_or_unmatched",
        r#"fn run(a: bool, b: bool, slot: Option<Result<String,String>>) {
    match slot {
        Some(mut x) if a && b => {
            let mut slot = Some(x); drop(slot.take());
        }
        rest => drop(rest),
    }
}
"#,
        |d| optional(d, true),
    );
}

#[test]
fn copy_and_move_commit() {
    inspect_turn(
        "copy_and_move_commit",
        r#"// combo: generics_copy + at_bind + guard: a tuple pattern (x @ _, y) with a guard copies x if T: Copy but moves x only on guard success if unconstrained
fn pick_copy<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),
        ref other => other.clone(),
    }
}

fn main() {
    let _ = pick_copy((9u32, String::from("ok")), true);
}
"#,
        |d| {
            fork(
                d,
                "pair.0@L4:dot:static_lend+static_reacquire+duplicate",
                "pair.0@L4:dot:static_reacquire",
                "pair.0>x@L4:arrow:copy",
            );
            fork(
                d,
                "pair.1@L4:dot:static_lend+static_reacquire+move",
                "pair.1@L4:dot:static_reacquire",
                "pair.1>s@L4:arrow:move",
            );
        },
    );
}

#[test]
fn success_only_move() {
    inspect_turn(
        "success_only_move",
        r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(s) => s,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"#,
        |d| {
            fork(
                d,
                "item@L6:dot:static_lend+static_reacquire+move",
                "item@L6:dot:static_reacquire",
                "item>s@b3_p1@L6:arrow:move",
            )
        },
    );
}

#[test]
fn consecutive_attempts() {
    inspect_turn(
        "consecutive_attempts",
        r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() <= 2 => continue,
            Some(ref s) if s.len() == 3 => s.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"#,
        |d| {
            let next = "item@L7:dot:static_lend+static_reacquire";
            fork(
                d,
                "item@L6:dot:static_lend+static_reacquire+move",
                next,
                "item>s@b3_p1@L6:arrow:move",
            );
            assert!(reaches(
                d,
                next,
                decision_point(d, next),
                decision_point(d, "item@L7:dot:conditional_release")
            ));
        },
    );
}

#[test]
fn disjoint_guard() {
    inspect_turn(
        "disjoint_guard",
        r#"// combo: guard + disjoint_fields: a guard reading one field via ref allows the arm body to mutably borrow a disjoint field of the same struct
struct Record {
    key: String,
    val: String,
}

fn update(mut rec: Record) -> Record {
    match rec {
        Record { ref key, ref mut val } if key.starts_with('k') => {
            val.push_str(key);
        }
        _ => {}
    }
    rec
}

fn main() {
    let _ = update(Record { key: String::from("k1"), val: String::from("v") });
}
"#,
        |d| {
            let key = "rec.key@L9:dot:static_lend";
            let end = decision_point(d, "rec.key@L9:dot:conditional_release");
            restricted(d, key, end);
            let hash = port_id(d, key).attribute("data-hash").unwrap();
            // The incoming fork must reach the borrow without grazing
            // the release. Its paint extends 1.75px from the center.
            let start = decision_point(d, key);
            let incoming = d
                .descendants()
                .find(|n| {
                    n.has_tag_name("line")
                        && n.attribute("data-hash") == Some(hash)
                        && n.attribute("data-rv-state") == Some("full_privilege")
                        && (coord(*n, "x2"), coord(*n, "y2")) == start
                })
                .unwrap();
            let dx = coord(incoming, "x1") - start.0;
            let dy = coord(incoming, "y1") - start.1;
            let clearance = ((end.0 - start.0) * dy - (end.1 - start.1) * dx).abs() / dx.hypot(dy);
            assert!(clearance > 7., "release disk touches the incoming fork");

            assert!(d.descendants().any(|n| n.has_tag_name("line")
                && n.attribute("data-hash") == Some(hash)
                && n.attribute("data-rv-state") == Some("full_privilege")
                && coord(n, "x1") == end.0
                && coord(n, "x2") > end.0));
        },
    );
}

#[test]
fn shared_field_until_release() {
    inspect_turn(
        "shared_field_until_release",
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
            let key = "job.name@L10:dot:static_lend+static_reacquire+move";
            let fail = "job.name@L10:dot:static_reacquire";
            fork(d, key, fail, "job.name>name@L10:arrow:move");
            let end = decision_point(d, fail);
            restricted(d, key, end);
            assert!(d.descendants().any(|n| n.has_tag_name("line")
                && n.attribute("data-hash") == port_id(d, key).attribute("data-hash")
                && n.attribute("data-rv-state") == Some("full_privilege")
                && coord(n, "x1") == end.0
                && coord(n, "y1") == end.1
                && coord(n, "y2") > end.1));
        },
    );
}

#[test]
fn partial_move_after_success() {
    inspect_turn(
        "partial_move_after_success",
        r#"fn first<'a>(s: &'a String) -> &'a str {
    s.as_str()
}

fn run(m: &mut String, mut o: Option<String>, mut v: Vec<String>, flag: bool) -> Option<usize> {
    let m3 = m;
    if flag {
        let r = v.first()?;
        if let Some(x) = &o && x.len() > 1 && let Some(y) = v.last() {
        }
    } else if flag {
        let m4 = &mut *m3;
    } else {
        match o {
            Some(x2) if x2.len() > 1 => {
            }
            Some(_) => {
            }
            None => {
                if m3.len() > 2 { return Some(v.len()); }
            }
        }
        let r2 = &*m3;
    }
    Some(0)
}
"#,
        |d| {
            let key = "o@L15:dot:static_lend+static_reacquire+move";
            let fail = "o@L15:dot:conditional_release";
            fork(d, key, fail, "o>x2@L15:arrow:move");
            restricted(d, key, decision_point(d, fail));
            let disk = port_id(d, key)
                .descendants()
                .filter(|n| n.has_tag_name("circle"))
                .nth(1)
                .unwrap();
            let pos = (coord(disk, "cx"), coord(disk, "cy"));
            restricted(d, key, pos);
            assert!(d.descendants().any(|n| n.has_tag_name("line")
                && n.attribute("data-hash") == port_id(d, key).attribute("data-hash")
                && n.attribute("data-rv-state") == Some("full_privilege_uninit")
                && (coord(n, "x1"), coord(n, "y1")) == pos));
        },
    );
}

// The two paths share a skip lane only after the attempted guard
// returns the payload. The connector itself must stay active.
fn released_crossing(d: &Document<'_>, name: &str, row: usize) {
    let prefix = format!("{name}@");
    let suffix = format!("@L{row}:dot:static_reacquire");
    let mut releases = d
        .descendants()
        .filter_map(|e| e.attribute("data-rv-id"))
        .filter(|k| k.starts_with(&prefix) && k.ends_with(&suffix));
    let key = releases.next().expect("guard release");
    assert!(releases.next().is_none());
    let p = decision_point(d, key);
    let h = port_id(d, key).attribute("data-hash").unwrap();
    let mut incoming = 0;
    let mut outgoing = 0;
    for n in d.descendants().filter(|n| {
        n.has_tag_name("line")
            && n.attribute("data-hash") == Some(h)
            && n.attribute("data-rv-id").is_none()
    }) {
        let (u, v) = (
            (coord(n, "x1"), coord(n, "y1")),
            (coord(n, "x2"), coord(n, "y2")),
        );
        if u.1 != v.1 || u.0 + 6. >= v.0 || (dist(u, p) > 3. && dist(v, p) > 3.) {
            continue;
        }
        let stroke = n.attribute("style").unwrap_or("");
        assert!(
            stroke.contains("pointer-events: none") && n.attribute("data-tooltip-text").is_none()
        );
        assert!(
            stroke.contains("stroke-dasharray: none"),
            "a failed guard has not moved the payload"
        );
        incoming += usize::from(dist(v, p) < 3.);
        outgoing += usize::from(dist(u, p) < 3.);
    }
    assert!(
        incoming > 0 && incoming == outgoing,
        "the release has an approach and a return"
    );
}

#[test]
fn guard_stub_panicking_check() {
    inspect_turn(
        "guard_stub_panicking_check",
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
        Some(g) if check(boom) => g.0,
        _ => 0,
    }
}

fn main() {
    let _ = run(Some(Guard(1)), false);
}
"#,
        |d| {
            for row in [16] {
                released_crossing(d, "opt", row);
            }
        },
    );
}

#[test]
fn guard_stub_early_return() {
    inspect_turn(
        "guard_stub_early_return",
        r#"// combo: try_op + guard + nested_match: ? inside a match guard short-circuits the enclosing function while the matched value is still unmoved, dropping it cleanly
fn check(opt: Option<String>, gate: Option<bool>) -> Option<String> {
    match opt {
        Some(s) if gate? => Some(s),
        _ => None,
    }
}

fn main() {
    let _ = check(Some(String::from("hi")), None);
}
"#,
        |d| {
            for row in [4] {
                released_crossing(d, "opt", row);
            }
        },
    );
}

#[test]
fn guard_stub_drop_flag() {
    inspect_turn(
        "guard_stub_drop_flag",
        r#"pub fn keeps_payload(maybe: Option<String>, take: bool) {
    match maybe {
        Some(value) if take => drop(value),
        _ => (),
    }
}

pub fn known_some(maybe: Option<String>) {
    let Some(value) = maybe else { return };
    drop(value);
}

pub fn residual(maybe: Option<String>, take: bool, result: Option<()>) -> Option<()> {
    match maybe {
        Some(value) if take => drop(value),
        _ => (),
    }
    result?;
    Some(())
}
"#,
        |d| {
            for row in [3, 15] {
                released_crossing(d, "maybe", row);
            }
        },
    );
}

#[test]
fn guard_stub_another_transfer() {
    inspect_turn(
        "guard_stub_another_transfer",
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
            for row in [3] {
                released_crossing(d, "s", row);
            }
        },
    );
}

#[path = "guard_cases.rs"]
mod guard_cases;

#[path = "guard_outcomes.rs"]
mod guard_outcomes;

#[path = "guard_split.rs"]
mod guard_split;

#[path = "guard_chain.rs"]
mod guard_chain;

#[path = "guard_ref.rs"]
mod guard_ref;

#[path = "guard_group.rs"]
mod guard_group;

#[path = "guard_copy.rs"]
mod guard_copy;

#[path = "guard_lane.rs"]
mod guard_lane;

#[path = "guard_line.rs"]
mod guard_line;

#[path = "guard_rest.rs"]
mod guard_rest;
