//! A failed test sees the effects of evaluating the guard. An
//! earlier mismatch must not pass through the guard's release.
use super::*;

fn crossing(d: &Document<'_>, key: &str, to: &str, after: bool) {
    let a = decision_point(d, key);
    let b = decision_point(d, to);
    let h = port_id(d, key).attribute("data-hash").unwrap();
    assert_eq!(port_id(d, to).attribute("data-hash"), Some(h));
    let edges = d
        .descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(h))
        .map(|n| {
            (
                (coord(n, "x1"), coord(n, "y1")),
                (coord(n, "x2"), coord(n, "y2")),
            )
        })
        .collect::<Vec<_>>();
    let cross = edges
        .iter()
        .find(|(x, y)| {
            (x.0 - a.0).abs() < 2.
                && x.1 > a.1 + 8.
                && (y.0 - b.0).abs() < 2.
                && y.1 > x.1
                && if after {
                    y.1 > b.1 + 10.
                } else {
                    (y.1 - b.1).abs() < 2.
                }
        })
        .unwrap_or_else(|| panic!("missing path from {key} to the other arm at {to}"));
    assert!(
        edges.iter().any(|(x, y)| (x.0 - a.0).abs() < 2.
            && (y.0 - a.0).abs() < 2.
            && (x.1 - a.1).abs() < 2.
            && y.1 > cross.0 .1),
        "crossing must start on the test's lane"
    );
    if after {
        // The two releases cannot both occur. Keep the first dot
        // out of the path from the call, even when the call is split.
        assert_eq!(a.1, b.1);
        assert!(!edges
            .iter()
            .any(|(x, y)| x.0 < b.0 - 5. && x.1 >= a.1 - 2. && dist(*y, b) < 4.));
        assert!(edges.iter().any(|(x, y)| (x.0 - b.0).abs() < 2.
            && (y.0 - b.0).abs() < 2.
            && x.1 <= b.1
            && y.1 >= cross.1 .1));
    }
}

// The other Some requires the assignment and then the guard's
// false outcome. There is no direct entrance from the fork.
fn assigned(d: &Document<'_>, key: &str, pass: &str, fail: &str) {
    let dot = decision_point(d, key);
    let first = decision_point(d, pass);
    let other = decision_point(d, fail);
    let h = port_id(d, key).attribute("data-hash").unwrap();
    assert!(
        d.descendants().any(|n| {
            if !n.has_tag_name("line") || n.attribute("data-hash") != Some(h) {
                return false;
            }
            let a = (coord(n, "x1"), coord(n, "y1"));
            let b = (coord(n, "x2"), coord(n, "y2"));
            (a.0 - dot.0).abs() < 2.
                && a.1 > dot.1 + 5.
                && a.1 < first.1 - 5.
                && b.0 > a.0 + 4.
                && reaches(d, key, a, other)
        }),
        "the new reference must reach the next arm"
    );
    assert!(
        !d.descendants().any(|n| n.has_tag_name("line")
            && n.attribute("data-hash") == Some(h)
            && (coord(n, "x1") - other.0).abs() < 2.
            && (coord(n, "x2") - other.0).abs() < 2.
            && coord(n, "y1") < dot.1
            && coord(n, "y2") >= dot.1),
        "no entrance around the assignment"
    );
}

// The original loan ends on the first arm, and rustc still counts
// it on the fallback. The two paths split at the release.
fn original(d: &Document<'_>, old: &str, key: &str, after: &str) {
    let a = decision_point(d, old);
    let b = decision_point(d, key);
    let c = decision_point(d, after);
    assert!(
        reaches(d, old, a, b),
        "no fork from the old reference at {old}"
    );
    assert!(reaches(d, old, b, c));
    let h = port_id(d, old).attribute("data-hash");
    assert!(
        d.descendants().any(|n| n.attribute("data-hash") == h
            && n.attribute("data-rv-state") == Some("partial_privilege")
            && n.attribute("data-tooltip-brief")
                .is_some_and(|t| t.contains("Rust still counts"))),
        "explain why the original loan still restricts t"
    );
    assert!(
        !d.descendants().any(|n| n.has_tag_name("line")
            && n.attribute("data-hash") == h
            && (coord(n, "x1") - b.0).abs() < 2.
            && (coord(n, "x2") - b.0).abs() < 2.
            && coord(n, "y1") < a.1
            && coord(n, "y2") >= a.1),
        "the second Some cannot skip the assignment"
    );
}

#[test]
fn wildcard_after_call() {
    inspect_turn(
        "wildcard_after_call",
        r#"fn f(a: String, b: String, k: u8) -> usize {
    let chosen = match k {
        0 => &b[..],
        1 if b.is_empty() => {
            &a[1..]
        }
        _ => &a[..],
    };
    chosen.len()
}
fn separate(a: &String) -> usize {
    a.len() + a.len()
}
"#,
        |d| {
            crossing(
                d,
                "b@L4:dot:static_lend+static_reacquire+branch_join",
                "b@L7:dot:guard_fail",
                false,
            );
        },
    );
}

#[test]
fn alternative_calls() {
    inspect_turn(
        "alternative_calls",
        include_str!("../../../../rustviz-plugin/tests/rv3_1954_inline_calls.rs"),
        |d| {
            crossing(
                d,
                "calls@b22_p1@L54:dot:static_reacquire",
                "calls@b22_p1@L54:dot:conditional_release",
                true,
            );
        },
    );
}

#[test]
fn mutable_call() {
    inspect_turn(
        "mutable_call",
        include_str!("../../../../rustviz-plugin/tests/edition2024/chain_multiline_split_1291.rs"),
        |d| {
            crossing(
                d,
                "c@b12_p5@L97:dot:mutable_reacquire",
                "c@b12_p5@L97:dot:conditional_release",
                true,
            );
        },
    );
}

#[test]
fn if_let_after_store() {
    inspect_turn(
        "if_let_after_store",
        include_str!("../../../../rustviz-plugin/tests/edition2024/join_write_review.rs"),
        |d| {
            crossing(
                d,
                "s@b4_p1@L5:dot:move+acquire+static_lend+static_reacquire",
                "s@b4_p1@L7:dot:branch_join",
                false,
            );
            let t = decision_point(d, "s@b4_p1@L7:dot:branch_join");
            let h = port_id(d, "s@b4_p1@L7:dot:branch_join").attribute("data-hash");
            assert!(
                d.descendants().any(|n| n.has_tag_name("line")
                    && n.attribute("data-hash") == h
                    && dist((coord(n, "x1"), coord(n, "y1")), t) < 3.
                    && coord(n, "y2") > t.1
                    && n.attribute("data-rv-state")
                        .is_some_and(|v| v.ends_with("_uninit"))),
                "the value is not available throughout the fallback"
            );
        },
    );
}

#[test]
fn read_only_on_success() {
    inspect_turn(
        "read_only_on_success",
        include_str!("../../../../rustviz-plugin/tests/match_guard_assigns_moved_603.rs"),
        |d| {
            crossing(
                d,
                "z@L6:dot:acquire+static_lend+static_reacquire+conditional_release",
                "z@L7:dot:branch_join",
                false,
            );
            let t = decision_point(d, "z@L7:dot:branch_join");
            let h = port_id(d, "z@L7:dot:branch_join").attribute("data-hash");
            assert!(
                d.descendants().any(|n| n.has_tag_name("line")
                    && n.attribute("data-hash") == h
                    && dist((coord(n, "x1"), coord(n, "y1")), t) < 3.
                    && coord(n, "y2") > t.1
                    && n.attribute("data-rv-state")
                        .is_some_and(|v| v.ends_with("_uninit"))),
                "the value is not available throughout the fallback"
            );
        },
    );
}

#[test]
fn guard_changes_reference() {
    inspect_turn(
        "guard_changes_reference",
        include_str!("../../../../rustviz-plugin/tests/match_guard_assigns_ref_603.rs"),
        |d| {
            assigned(
                d,
                "r@L7:dot:static_die+static_borrow+acquire+static_lend+static_reacquire",
                "r@L8:dot:static_lend+static_die+static_reacquire",
                "r@L10:dot:guard_fail",
            );
            assigned(
                d,
                "s@L7:dot:static_lend",
                "s@L8:dot:static_reacquire",
                "s@L11:dot:static_reacquire",
            );
            original(
                d,
                "t@L7:dot:static_reacquire",
                "t@L10:dot:branch_join",
                "t@L11:dot:static_reacquire",
            );
        },
    );
}

#[test]
fn guard_changes_reference_via_call() {
    inspect_turn(
        "guard_changes_reference_via_call",
        include_str!("../../../../rustviz-plugin/tests/match_guard_assigns_call_ref_1068.rs"),
        |d| {
            assigned(
                d,
                "r@L11:dot:static_die+acquire+static_lend+static_borrow+static_reacquire",
                "r@L12:dot:static_lend+static_die+static_reacquire",
                "r@L14:dot:guard_fail",
            );
            assigned(
                d,
                "v@b4_p1@L11:dot:static_lend",
                "v@b4_p1@L12:dot:static_reacquire",
                "v@b4_p1@L15:dot:static_reacquire",
            );
            original(
                d,
                "t@L11:dot:static_reacquire",
                "t@L14:dot:branch_join",
                "t@L15:dot:static_reacquire",
            );
        },
    );
}

#[test]
fn guard_stores_before_empty_fallback() {
    inspect_turn(
        "guard_stores_before_empty_fallback",
        include_str!("../../../../rustviz-plugin/tests/fubatch2_guard_ref_arm_lanes.rs"),
        |d| {
            crossing(
                d,
                "t@L6:dot:static_reacquire",
                "t@L7:dot:branch_join",
                false,
            );
            crossing(d, "s@L6:dot:static_lend", "s@L7:dot:branch_join", false);
            crossing(d,"r@L6:dot:static_die+static_lend+static_borrow+acquire+static_reacquire+conditional_release","r@L7:dot:guard_fail",false);
        },
    );
}

#[test]
fn guard_copies_before_fallback_read() {
    inspect_turn(
        "guard_copies_before_fallback_read",
        include_str!("../../../../rustviz-plugin/tests/fubatch2_guard_copies_ref_1068.rs"),
        |d| {
            let key = "r@L7:dot:static_die+static_lend+static_borrow+acquire+static_reacquire+conditional_release";
            let to = "r@L8:dot:static_lend+loan_end+static_die+static_reacquire";
            let a = decision_point(d, key);
            let b = decision_point(d, to);
            let h = port_id(d, key).attribute("data-hash").unwrap();
            let edges = d
                .descendants()
                .filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(h))
                .map(|n| {
                    (
                        (coord(n, "x1"), coord(n, "y1")),
                        (coord(n, "x2"), coord(n, "y2")),
                    )
                })
                .collect::<Vec<_>>();
            // On Some the guard stores a reborrow before testing its length.
            // None also reaches the print, without executing that assignment.
            let close = |x: (f64, f64), y: (f64, f64)| (x.0 - y.0).hypot(x.1 - y.1) < 2.;
            assert_eq!(
                edges
                    .iter()
                    .filter(|(x, y)| close(*x, a) && close(*y, b))
                    .count(),
                2,
                "both sides of the failed test reach the read"
            );
            assert_eq!(
                edges
                    .iter()
                    .filter(|(x, y)| (x.0 - b.0).abs() < 2. && x.1 < b.1 - 8. && close(*y, b))
                    .count(),
                2,
                "a pattern mismatch still goes directly to the read"
            );
            crossing(
                d,
                "t@L7:dot:static_reacquire",
                "t@L8:dot:static_reacquire+branch_join",
                false,
            );
        },
    );
}
