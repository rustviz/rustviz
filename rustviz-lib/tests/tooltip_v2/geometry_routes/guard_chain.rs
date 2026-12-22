//! When an earlier test fails, a later operand may not even borrow.
//! The release lies on the later crossing only.
use super::*;

fn clear_corner(d: &Document<'_>, start: &str, id: &str) {
    let p = decision_point(d, start);
    let turn = port_id(d, id);
    for k in ["y1", "y2"] {
        assert!(
            coord(turn, k) > p.1 + 5.,
            "a horizontal borrow covers the corner"
        );
    }
}

fn attempted(d: &Document<'_>, issue: &str, release: &str, mismatch: bool) {
    let a = decision_point(d, issue);
    let b = decision_point(d, release);
    let h = port_id(d, issue).attribute("data-hash").unwrap();
    assert_eq!(port_id(d, release).attribute("data-hash"), Some(h));
    let strokes = d
        .descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(h))
        .collect::<Vec<_>>();
    let ends = |n: &Node<'_, '_>| {
        (
            (coord(*n, "x1"), coord(*n, "y1")),
            (coord(*n, "x2"), coord(*n, "y2")),
        )
    };
    let cross = |n: &Node<'_, '_>| {
        n.attribute("data-rv-id").is_none()
            && n.attribute("data-tooltip-text").is_none()
            && n.attribute("style")
                .is_some_and(|v| v.contains("pointer-events: none"))
    };
    assert!(b.0 > a.0 + 10. && b.1 >= a.1);
    let start = strokes
        .iter()
        .filter(|n| {
            let (p, q) = ends(n);
            cross(n)
                && n.attribute("class")
                    .is_some_and(|v| v.starts_with("hollow"))
                && dist(q, b) < 3.
                && p.0 < b.0 + 4.
        })
        .map(|s| ends(s).0)
        .next()
        .expect("the release must follow the shared loan, on its own crossing");
    assert!(
        (start.0 - a.0).abs() < 3.
            || strokes.iter().any(|n| {
                let (p, q) = ends(n);
                cross(n) && (p.0 - a.0).abs() < 3. && dist(q, start) < 4.
            }),
        "the crossing must leave the lane of the attempted operand"
    );
    assert!(
        !strokes.iter().any(|n| {
            let (p, q) = ends(n);
            !cross(n)
                && (p.0 - b.0).abs() < 3.
                && (q.0 - b.0).abs() < 3.
                && p.1 < b.1 - 4.
                && q.1 > b.1 - 3.
        }),
        "an earlier failure must not run through the release"
    );
    if mismatch {
        let meet = strokes
            .iter()
            .find_map(|n| {
                let (p, q) = ends(n);
                (cross(n) && dist(p, b) < 3. && q.0 > p.0 + 8.).then_some(q)
            })
            .expect("the restored owner must connect to the other arm");
        assert!(
            strokes.iter().any(|n| {
                let (p, q) = ends(n);
                !cross(n)
                    && (p.0 - meet.0).abs() < 4.
                    && (q.0 - meet.0).abs() < 4.
                    && p.1 < meet.1 - 4.
                    && q.1 >= meet.1 - 3.
            }),
            "the direct mismatch must still reach the join"
        );
    }
}

#[test]
fn second_pattern_checks_a_borrow() {
    inspect_turn(
        "second_pattern_checks_a_borrow",
        r#"fn show(_s: &String) {}
fn count(_k: i32) {}
fn main() {
    let x = Some(String::from("a"));
    let y = Some(2);
    if let Some(b) = y && let Some(a) = &x {
        show(a);
        count(b);
    }
}
"#,
        |d| attempted(d, "x@L6:dot:static_lend", "x@L6:dot:static_reacquire", true),
    );
}

#[test]
fn assignment_only_on_right_operand() {
    inspect_turn(
        "assignment_only_on_right_operand",
        r#"fn check(s: &String) -> bool { s.len() > 0 }
fn run() {
    let a = String::from("hello");
    let b = String::from("hi");
    let mut q = &b;
    if let true = check(q) && { q = &a; q.len() > 3 } {
        println!("{}", q);
    } else {
        println!("no");
    }
}
"#,
        |d| attempted(d, "a@L6:dot:static_lend", "a@L8:dot:static_reacquire", true),
    );
}

#[test]
fn pattern_between_two_other_tests() {
    inspect_turn(
        "pattern_between_two_other_tests",
        r#"fn run(a: Option<String>, b: Option<String>) -> usize {
    if let Some(x) = a && let Some(y) = &b && x.len() > y.len() {
        return x.len();
    }
    b.map(|s| s.len()).unwrap_or(0)
}
"#,
        |d| {
            let start = "b@L2:dot:static_lend+static_reacquire";
            attempted(d, start, "b@L4:dot:static_reacquire", true);
            clear_corner(d, start, "b@L2-4:branch_line:full_privilege_gray/bevel2");
        },
    );
}

#[test]
fn later_borrow_before_mutable_iteration() {
    inspect_turn(
        "later_borrow_before_mutable_iteration",
        r#"fn run(o: Option<String>, mut v: Vec<String>) -> Option<usize> {
    if let Some(x) = o && x.len() > 1 && let Some(y) = v.last() {
    } else {
        for e in v.iter_mut() {
        }
    }
    Some(0)
}
"#,
        |d| {
            attempted(
                d,
                "v@L2:dot:static_lend+static_reacquire",
                "v@L3:dot:static_reacquire",
                true,
            )
        },
    );
}

#[test]
fn distinct_releases_in_nested_conditions() {
    inspect_turn(
        "distinct_releases_in_nested_conditions",
        r#"fn main() {
    let mut v = vec![String::new()];
    let w = vec![String::new()];
    if let Some(x) = v.first() && v.len() > 1 && let Some(y) = w.last() {
        if let Some(x2) = v.first() && v.len() > 1 && let Some(y2) = w.last() {
            let n = 0;
        }
    }
}
"#,
        |d| {
            for row in [4, 5] {
                attempted(
                    d,
                    &format!("w@L{row}:dot:static_lend+static_reacquire"),
                    &format!("w@L{row}:dot:static_reacquire"),
                    true,
                );
            }
        },
    );
}

#[test]
fn continue_precedes_last_guard_test() {
    inspect_turn(
        "continue_precedes_last_guard_test",
        r#"pub fn f(mut v: Vec<Option<String>>) {
    while let Some(t) = v.pop() {
        match t {
            Some(x) if {
                if x.is_empty() { continue; }
                x.len() == 1
            } => break,
            _ => (),
        }
    }
}
"#,
        |d| {
            let rel = "t@L6:dot:static_reacquire";
            attempted(d, "t@L4:dot:static_lend", rel, true);
            let call = port_id(d, "t@L6:call:pass_by_static_reference");
            let p = (coord(call, "x"), coord(call, "y"));
            assert!(
                dist(p, decision_point(d, rel)) < 1.,
                "len must stay with the guarded operand"
            );
            assert_eq!(call.attribute("pointer-events"), Some("visibleStroke"));
        },
    );
}

#[test]
fn only_failed_guard_leads_to_second_some() {
    inspect_turn(
        "only_failed_guard_leads_to_second_some",
        r#"pub fn f(v: Vec<Option<String>>, mut a: String) -> String {
    'outer: for t in v {
        match t {
            Some(x) if {
                if x.is_empty() {
                    continue 'outer;
                }
                x == a
            } => break,
            Some(y) => a = y,
            None => return a,
        }
    }
    a
}
"#,
        |d| {
            let end = "t@L8:dot:static_reacquire";
            attempted(d, "t@L4:dot:static_lend", end, false);
            let at = decision_point(d, end);
            let s = port_id(d, "t@L3-4:branch_line:full_privilege#3/side1");
            assert!(
                (coord(s, "y1") - at.1).abs() < 1. && coord(s, "y2") > at.1 + 12.,
                "the call hides the first ownership stroke"
            );
        },
    );
}

#[test]
fn multirow_guard_wildcard() {
    inspect_turn(
        "multirow_guard_wildcard",
        r#"pub fn f(t: Option<String>, b: bool) {
    match t {
        Some(x) if {
            drop(&x);
            b
        } => drop(x),
        _ => (),
    }
}
"#,
        |d| {
            attempted(
                d,
                "t@L3:dot:static_lend",
                "t@L5:dot:conditional_release",
                true,
            )
        },
    );
}

#[test]
fn next_operand_misses_the_prior_release_disk() {
    inspect_turn(
        "next_operand_misses_the_prior_release_disk",
        r#"fn main() {
    let s = String::from("hi");
    let o = Some(s.clone());
    let x2 = &s[..];
    if x2.len() > 1 && let Some(x3) = &o && x3.len() > 1 {
    } else {
        let s3 = 'blk: {
            if s.len() > 1 { }
        };
    }
    let s4;
    s4 = s;
}
"#,
        |d| {
            let src = "o@L5:dot:static_lend+static_reacquire";
            let release = "o@L6:dot:static_reacquire";
            attempted(d, src, release, true);
            let at = decision_point(d, release);
            let h = port_id(d, src).attribute("data-hash").unwrap();
            clear_corner(d, src, "o@L5-6:branch_line:full_privilege_gray/bevel2");
            let mut later = false;
            for n in d.descendants().filter(|n| {
                n.has_tag_name("line")
                    && n.attribute("data-hash") == Some(h)
                    && n.attribute("data-rv-id").is_none()
            }) {
                let p = (coord(n, "x1"), coord(n, "y1"));
                let q = (coord(n, "x2"), coord(n, "y2"));
                if dist(p, at) < 3. || dist(q, at) < 3. {
                    continue;
                }
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let t = (((at.0 - p.0) * dx + (at.1 - p.1) * dy) / (dx * dx + dy * dy).max(0.01))
                    .clamp(0., 1.);
                assert!(
                    dist((p.0 + t * dx, p.1 + t * dy), at) > 7.,
                    "a later crossing runs into the release disk"
                );
                later |= q.0 > at.0 + 6. && q.1 > at.1 + 12.;
            }
            assert!(later, "the last operand must retain its own failure route");
        },
    );
}

#[test]
fn borrow_passes_other_arms() {
    inspect_turn(
        "borrow_passes_other_arms",
        r#"fn run(mut o: Option<String>, flag: bool) -> Option<usize> {
    let s = String::from("abc");
    let v: Vec<String> = Vec::new();
    if flag && let Some(x) = &o && x.len() > 1 {
        let Some(x2) = v.last() else { return None; };
        let c = move || s;
    }
    Some(0)
}
"#,
        |d| {
            let start = "o@L4:dot:static_lend+static_reacquire";
            attempted(d, start, "o@L4:dot:static_reacquire", true);
            let dir = first_segment(d, "o>x@L4:arrow:static_borrow");
            assert!(
                shaft_angle(dir, (1., 0.)) > 15.,
                "a straight arrow masks the corners on s and v"
            );
        },
    );
}
