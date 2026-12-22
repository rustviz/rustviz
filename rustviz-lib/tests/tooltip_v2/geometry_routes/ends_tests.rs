//! `if let Some(x) = a && c { drop(x) } ..`: where `c` is false, x goes out
//! of scope on the way out of the condition. That end has a lane of its own;
//! the dot on the main lane speaks for the body only.
use super::{break_track::pieces, *};

/// A straight stroke of the drawing from `a` to `b`, in one or more pieces end
/// to end, each dashed or not. (A hollow piece is drawn as its two sides.)
pub(super) fn stroke(d: &Document<'_>, a: (f64, f64), b: (f64, f64), dashed: bool) {
    let near = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1) < 2.75;
    let pieces: Vec<_> = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.has_attribute("x1")
                && n.attribute("style")
                    .is_some_and(|s| s.contains("stroke-dasharray: 4 4") == dashed)
        })
        .map(|n| ((coord(n, "x1"), coord(n, "y1")), (coord(n, "x2"), coord(n, "y2"))))
        .collect();
    // How far along the stroke a point is, and the point of the stroke there.
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let part = |p: (f64, f64)| ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy);
    let point = |t: f64| (a.0 + t * dx, a.1 + t * dy);
    let mut done = 0.;
    while !near(point(done), b) {
        let next = pieces.iter().find(|(from, to)| {
            near(*from, point(done)) && part(*to) > done + 0.01 && near(*to, point(part(*to)))
        });
        let at = point(done);
        done = part(next.unwrap_or_else(|| panic!("no line {a:?} to {b:?} at {at:?}, dashed={dashed}")).1);
    }
}

fn notches(d: &Document<'_>, key: &str) -> usize {
    port_id(d, key)
        .descendants()
        .filter(|n| n.attribute("style").is_some_and(|s| s.contains("--rv-drop-notch")))
        .count()
}

/// The dot `first` makes the binding; its two ends are on the row of `end`,
/// and `drops` says whether the body's path drops it there.
fn parted(d: &Document<'_>, first: &str, end: &str, drops: bool) {
    let other = format!("{end}#2");
    let (made, body, failed) = (decision_point(d, first), decision_point(d, end), decision_point(d, &other));
    assert_eq!(body.0, made.0, "{end}");
    assert_eq!(failed.1, body.1, "{end}");
    assert!(failed.0 < body.0 - 10., "{end} {failed:?}");
    let turn = (failed.0, made.1 + 10.);
    stroke(d, made, turn, false);
    stroke(d, turn, failed, false);
    assert_eq!((notches(d, end), notches(d, &other)), (usize::from(drops), 1), "{end}");
}

#[test]
fn binding_ends_where_one_of_two_later_tests_fails() {
    inspect_turn(
        "ends_two",
        r#"fn f(a: Option<String>, c: bool, d: bool) {
    if let Some(x) = a && c && d {
        drop(x);
        println!("moved");
    }
    println!("end");
}
"#,
        |d| parted(d, "x@L2:dot:acquire", "x@L5:dot:owner_go_out_of_scope", false),
    );
}

#[test]
fn binding_ends_where_a_while_condition_fails() {
    inspect_turn(
        "ends_while",
        r#"fn f(mut v: Vec<String>, c: bool) {
    while let Some(s) = v.pop() && c && s.len() > 0 {
        let x = s;
        v.push(x);
    }
    v.clear();
}
"#,
        |d| {
            parted(
                d,
                "s@L2:dot:acquire+static_lend+static_reacquire",
                "s@L5:dot:owner_go_out_of_scope",
                false,
            )
        },
    );
}

#[test]
fn binding_used_by_the_body_still_ends_apart() {
    inspect_turn(
        "ends_used",
        r#"fn f(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        println!("{}", x);
        drop(x);
    } else {
        println!("no");
    }
}
"#,
        |d| parted(d, "x@L2:dot:acquire", "x@L5:dot:owner_go_out_of_scope", false),
    );
}

#[test]
fn binding_moved_on_some_ways_through_the_body() {
    inspect_turn(
        "ends_maybe",
        r#"fn f(a: Option<String>, c: bool, d: bool) {
    if let Some(x) = a && c {
        if d { drop(x); }
        println!("yes");
    } else {
        println!("no");
    }
}
"#,
        |d| parted(d, "x@L2:dot:acquire", "x@L5:dot:owner_go_out_of_scope", false),
    );
}

#[test]
fn binding_made_below_the_first_test() {
    // The lane starts on L3, not where the `if` does.
    inspect_turn(
        "ends_below",
        r#"fn f(a: Option<String>, c: bool, d: bool) {
    if c
        && let Some(x) = a
        && d
    {
        drop(x);
        println!("yes");
    }
    println!("end");
}
"#,
        |d| parted(d, "x@L3:dot:acquire", "x@L8:dot:owner_go_out_of_scope", false),
    );
}

#[test]
fn binding_with_one_later_test_control() {
    inspect_turn(
        "ends_one",
        r#"fn f(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        drop(x);
        println!("moved");
    }
    println!("end");
}
"#,
        |d| parted(d, "x@L2:dot:acquire", "x@L5:dot:owner_go_out_of_scope", false),
    );
}

#[test]
fn a_continue_that_drops_the_loops_temporary_stays_on_its_lane() {
    // MIR gives the code after the `continue`'s drops the `if`'s own row.
    inspect_turn(
        "ends_continue",
        r#"use std::cell::RefCell;
fn main() {
    let queue = RefCell::new(vec![1, 2, 3]);
    while let Some(job) = queue.borrow_mut().pop() {
        if job == 2 {
            continue;
        }
        println!("{}", job);
    }
}
"#,
        |d| {
            let from = decision_point(d, "queue@L5:dot:branch");
            let to = decision_point(d, "queue@L6:dot:static_reacquire+break_jump+temporary_drop");
            let turn = (to.0, from.1 + 10.);
            stroke(d, from, turn, false);
            stroke(d, turn, to, false);
            // Then down beside the code it skips, to the pass that goes on.
            let end = decision_point(d, "queue@L9:dot:conditional_release");
            let row = decision_point(d, "queue@L7:dot:branch_join");
            assert_eq!(row.0, end.0);
            stroke(d, row, end, false);
            let down = pieces(d, "queue").into_iter().any(|(p, q, _)| {
                p.0 == q.0 && to.0 <= p.0 && p.0 < end.0 && p.1 < row.1 && row.1 < q.1 && q.1 < end.1
            });
            assert!(down);
            stroke(d, (to.0, end.1 - 10.), end, false);
        },
    );
}

#[test]
fn binding_of_a_while_with_one_later_test_ends_apart() {
    inspect_turn(
        "ends_while_one",
        r#"fn f(mut v: Vec<String>, c: bool) {
    while let Some(s) = v.pop() && c {
        let x = s;
        v.push(x);
    }
    v.clear();
}
"#,
        |d| parted(d, "s@L2:dot:acquire", "s@L5:dot:owner_go_out_of_scope", false),
    );
}

/// From the mark `test`, the failing way to its end `end`.
fn way_out(d: &Document<'_>, test: &str, end: &str, below: f64) {
    let (at, to) = (decision_point(d, test), decision_point(d, end));
    let turn = (to.0, at.1 + below + 10.);
    stroke(d, (at.0, at.1 + below), turn, false);
    stroke(d, turn, to, false);
    assert_eq!(notches(d, end), 1, "{end}");
}

/// A later test's way onto the same line.
fn way_in(d: &Document<'_>, test: &str, end: &str) {
    let (at, to) = (decision_point(d, test), decision_point(d, end));
    stroke(d, at, (to.0, at.1 + 10.), false);
}

#[test]
fn binding_ends_below_a_brace_on_its_own_line() {
    inspect_turn(
        "ends_brace",
        r#"fn f(a: Option<String>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a
        && b?
    {
        Some(s)
    } else {
        None
    }
}
"#,
        |d| way_out(d, "s@L3:dot:branch", "s@L6:dot:owner_go_out_of_scope#2", 0.),
    );
}

#[test]
fn each_test_that_uses_the_binding_has_its_way_out() {
    inspect_turn(
        "ends_ways",
        r#"fn f(a: Option<String>, b: bool, c: bool) {
    if let Some(s) = a
        && s.len() > 2
        && b
        && !s.is_empty()
        && c
    {
        drop(s);
    }
    println!("end");
}
"#,
        |d| {
            let end = "s@L9:dot:owner_go_out_of_scope#2";
            way_out(d, "s@L3:dot:static_lend+static_reacquire", end, 0.);
            way_in(d, "s@L5:dot:static_lend+static_reacquire", end);
        },
    );
}

#[test]
fn an_exit_on_the_fork_row_is_not_on_the_failing_way() {
    inspect_turn(
        "ends_exits",
        r#"fn f(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? && c? {
        Some(s)
    } else {
        None
    }
}
"#,
        |d| way_out(d, "s@L2:dot:acquire+branch", "s@L4:dot:owner_go_out_of_scope#2", 12.),
    );
}

#[test]
fn an_exit_on_a_later_row_is_not_on_the_failing_way() {
    inspect_turn(
        "ends_exits_below",
        r#"fn f(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<String> {
    if let Some(s) = a
        && !s.is_empty()
        && b? && c?
        && s.len() > 3
    {
        return Some(s);
    }
    None
}
"#,
        |d| {
            let end = "s@L8:dot:owner_go_out_of_scope";
            way_out(d, "s@L3:dot:static_lend+static_reacquire", end, 0.);
            way_in(d, "s@L5:dot:static_lend+static_reacquire", end);
            for exit in ["s@L4:dot:owner_go_out_of_scope", "s@L4:dot:owner_go_out_of_scope#2"] {
                assert!((decision_point(d, exit).0 - decision_point(d, end).0).abs() >= 12., "{exit}");
            }
        },
    );
}

#[test]
fn a_temporary_left_empty_by_the_pattern_has_one_line_control() {
    // Where Ok matched, its String has gone into u: nothing goes on.
    inspect_turn(
        "ends_temporary",
        r#"fn res() -> Result<String, String> {
    Ok(String::from("r"))
}
fn main() {
    let n = 1;
    if n > 0 && let Ok(u) = res() {
        println!("{}", u);
    } else {
        println!("else");
    }
}
"#,
        |d| {
            let made = decision_point(d, "(temporary)@L6:dot:acquire+move");
            let below = d.descendants().filter(|n| {
                n.has_tag_name("line")
                    && n.attribute("data-hash") == port_id(d, "(temporary)@L6:dot:acquire+move").attribute("data-hash")
                    && (coord(*n, "x1") - made.0).abs() < 2.75
                    && coord(*n, "x1") == coord(*n, "x2")
                    && coord(*n, "y2") > made.1 + 4.
            });
            assert_eq!(below.count(), 0);
        },
    );
}

#[test]
fn a_later_variable_of_the_name_is_not_the_one_that_goes_on_control() {
    // Both variables are drawn in the column of q.
    inspect_turn(
        "ends_same_name",
        r#"fn f(mut n: i32) {
    while n > 0 {
        let q = String::from("a");
        println!("first {}", q);
        n -= 1;
    }
    let q = String::from("b");
    println!("second {}", q);
}
"#,
        |d| {
            stroke(d, decision_point(d, "q@L3:dot:acquire"), decision_point(d, "q@L6:dot:owner_go_out_of_scope"), false);
            stroke(d, decision_point(d, "q@L7:dot:acquire"), decision_point(d, "q@L9:dot:owner_go_out_of_scope"), false);
        },
    );
}

#[test]
fn a_value_returned_from_a_match_arm_keeps_its_exits_mark_control() {
    // No part of a condition ends it: the exit does, beside its own row.
    inspect_turn(
        "ends_returned",
        r#"fn f(spare: String, route: u8) -> String {
    match route {
        0 => { return String::new(); }
        1 => return spare,
        _ => {}
    }
    println!("{}", spare);
    String::new()
}
"#,
        |d| {
            let exit = decision_point(d, "spare@L4:dot:exit_path_move+exit_path_scope_end");
            let main = decision_point(d, "spare@L1:dot:init_ref_param");
            assert!((exit.0 - main.0).abs() > 10.);
            // Its spur leaves the line just above, below the first arm's row.
            assert!(d.descendants().any(|n| n.has_tag_name("line") && n.has_attribute("x1")
                && (coord(n, "x2") - exit.0).abs() < 2.75 && (coord(n, "y2") - exit.1).abs() < 2.75
                && (coord(n, "x1") - main.0).abs() < 2.75 && coord(n, "y1") > exit.1 - 29.));
        },
    );
}

#[test]
fn binding_only_read_in_the_body_still_ends_apart() {
    inspect_turn(
        "ends_read",
        r#"fn show(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        println!("{x}");
    }
}
"#,
        |d| parted(d, "x@L2:dot:acquire", "x@L4:dot:owner_go_out_of_scope", true),
    );
}

#[test]
fn each_end_says_which_way_the_condition_went() {
    inspect_turn(
        "ends_read_words",
        r#"fn f(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(x) = a && b? && c {
        Some(x.len())
    } else {
        None
    }
}
"#,
        |d| {
            let text = |key: &str| port_id(d, key).attribute(replay::TEXT).unwrap().to_owned();
            let end = "x goes out of scope. Its resource is dropped.";
            assert_eq!(text("x@L4:dot:owner_go_out_of_scope"), format!("When the condition is true, {end}"));
            assert_eq!(
                text("x@L4:dot:owner_go_out_of_scope#2"),
                format!("If x is bound and the condition is false, {end}")
            );
            assert_eq!(text("x@L2:dot:owner_go_out_of_scope"), format!("When matching Some and ? fails, {end}"));
        },
    );
}

#[test]
fn return_from_the_body_keeps_off_the_failing_path() {
    inspect_turn(
        "ends_read_return",
        r#"fn f(a: Option<String>, c: bool, n: u32) -> usize {
    if let Some(x) = a && c {
        if n == 5 {
            return 0;
        }
        x.len()
    } else {
        2
    }
}
"#,
        |d| {
            parted(d, "x@L2:dot:acquire", "x@L7:dot:owner_go_out_of_scope", true);
            let body = decision_point(d, "x@L7:dot:owner_go_out_of_scope");
            let left = decision_point(d, "x@L4:dot:exit_path_drop");
            assert!(left.0 > body.0 + 10., "{left:?}");
            stroke(d, (body.0, left.1 - 10.), left, false);
        },
    );
}

#[test]
fn binding_the_body_leaves_alone_has_one_end_control() {
    inspect_turn(
        "ends_untouched",
        r#"fn show(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        println!("shown");
    }
}
"#,
        |d| {
            let (made, end) = (decision_point(d, "x@L2:dot:acquire"), decision_point(d, "x@L4:dot:owner_go_out_of_scope"));
            stroke(d, made, end, false);
            assert_eq!(notches(d, "x@L4:dot:owner_go_out_of_scope"), 1);
            let ends = d.descendants().filter(|n| n.attribute("data-rv-id").is_some_and(|i| i.starts_with("x@L4:dot:"))).count();
            assert_eq!(ends, 1);
        },
    );
}
