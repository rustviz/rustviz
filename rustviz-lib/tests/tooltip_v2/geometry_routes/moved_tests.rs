//! `if let Some(x) = a && c { .. } else { .. }`: `a` has moved into `x` when
//! `c` turns out false. That path goes over to the `else` too, moved.
use super::later_tests::crossings_at;
use super::*;

type Pos = (f64, f64);

/// The columns' strokes that lead from the lane of `from`, not from above
/// it, to the lane of `to`: how many crossings there are, and whether every
/// stroke that leaves that lane is dashed.
fn over(d: &Document<'_>, from: &str, to: Pos) -> (usize, bool) {
    over_at(d, from, decision_point(d, from), to)
}

fn over_at(d: &Document<'_>, of: &str, start: Pos, to: Pos) -> (usize, bool) {
    let hash = port_id(d, of).attribute("data-hash");
    let step = (to.0 - start.0).signum();
    let dashed = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.has_attribute("x1")
                && n.attribute("data-hash") == hash
                && (coord(*n, "x1") - start.0).abs() < 4.
                && (coord(*n, "x2") - coord(*n, "x1")) * step > 4.
                && coord(*n, "y1") >= start.1 - 4.
                && coord(*n, "y1") <= start.1 + 30.
        })
        .all(|n| n.attribute("style").is_some_and(|s| s.contains("stroke-dasharray: 4 4")));
    (crossings_at(d, of, start, (to.0, start.1)).len(), dashed)
}

#[test]
fn moved_value_goes_over_when_a_later_test_fails() {
    inspect_turn(
        "moved_else",
        r#"fn f(a: Option<String>, c: bool) {
    if let Some(x) = a && c {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("end");
}
"#,
        |d| {
            let no = decision_point(d, "a@L4:dot:branch_join");
            assert_eq!(over(d, "a@L2:dot:move", no), (1, true));
        },
    );
}

#[test]
fn moved_whole_value_goes_over_at_its_own_test() {
    // `take(a)` has run when its result turns out false.
    inspect_turn(
        "moved_whole",
        r#"fn take(s: String) -> bool { s.is_empty() }
fn f(a: String, c: bool) {
    if c && take(a) {
        println!("yes");
    } else {
        println!("no");
    }
    println!("end");
}
"#,
        |d| {
            let no = decision_point(d, "a@L5:dot:branch_join");
            assert_eq!(over(d, "a@L3:dot:move", no), (1, true));
        },
    );
}

#[test]
fn moved_value_leaves_a_while() {
    inspect_turn(
        "moved_while",
        r#"fn f(mut a: Option<String>, c: bool) {
    while let Some(x) = a && c {
        println!("{}", x);
        a = None;
    }
    println!("end");
}
"#,
        |d| {
            let (at, top) = (
                decision_point(d, "a@L2:dot:move"),
                decision_point(d, "a@L2:dot:branch"),
            );
            assert_eq!(over(d, "a@L2:dot:move", (2. * top.0 - at.0, at.1)), (1, true));
        },
    );
}

#[test]
fn moved_field_takes_its_struct_along() {
    inspect_turn(
        "moved_field",
        r#"struct P { name: Option<String>, id: String }
fn f(p: P, c: bool) {
    if let Some(a) = p.name && c {
        println!("{}", a);
    } else {
        println!("short");
    }
    println!("{}", p.id);
}
"#,
        |d| {
            let no = decision_point(d, "p.name@L5:dot:branch_join");
            assert_eq!(over(d, "p.name@L3:dot:move", no), (1, true));
            // `p` still has its `id`: one crossing, not dashed.
            let (top, no) = (
                decision_point(d, "p@L3:dot:branch"),
                decision_point(d, "p@L5:dot:branch_join"),
            );
            let lane = (2. * top.0 - no.0, decision_point(d, "p.name@L3:dot:move").1);
            assert_eq!(over_at(d, "p@L3:dot:branch", lane, no), (1, false));
        },
    );
}

#[test]
fn a_struct_with_no_part_left_goes_over_dashed() {
    inspect_turn(
        "moved_both_fields",
        r#"fn f(t: (Option<String>, Option<String>), c: bool) {
    if let Some(a) = t.0 && let Some(b) = t.1 && c {
        println!("{} {}", a, b);
    } else {
        println!("short");
    }
}
"#,
        |d| {
            let (top, no) = (
                decision_point(d, "t@L2:dot:branch"),
                decision_point(d, "t@L4:dot:branch_join"),
            );
            let lane = (2. * top.0 - no.0, decision_point(d, "t.1@L2:dot:move").1);
            assert_eq!(over_at(d, "t@L2:dot:branch", lane, no), (1, true));
        },
    );
}

#[test]
fn moved_value_goes_over_when_a_guard_fails() {
    inspect_turn(
        "moved_guard",
        r#"fn take(s: String) -> bool { s.is_empty() }
fn f(a: String, n: i32, c: bool) {
    match n {
        1 if take(a) && c => println!("one"),
        _ => println!("other"),
    }
    println!("end");
}
"#,
        |d| {
            let no = decision_point(d, "a@L5:dot:branch_join");
            assert_eq!(over(d, "a@L4:dot:move", no), (1, true));
        },
    );
}

#[test]
fn a_new_value_before_the_test_goes_over_owned() {
    inspect_turn(
        "moved_restored",
        r#"fn take(s: String) -> bool { s.is_empty() }
fn f(o: Option<i32>, mut t: String) {
    if let Some(_) = o && { take(t); t = String::from("new"); !t.is_empty() } {
        println!("yes");
    } else {
        println!("no");
    }
    println!("end");
}
"#,
        |d| {
            let from = "t@L3:dot:move+acquire+static_lend+static_reacquire";
            let start = decision_point(d, from);
            // (The `else` has no mark of its own: its lane is as far on the
            // other side of the column.)
            let no = (2. * decision_point(d, "t@L2:dot:init_ref_param").0 - start.0, start.1);
            assert_eq!(over_at(d, from, start, no), (1, false));
        },
    );
}

// Control: with one test the path that moves never reaches the `else`.
#[test]
fn moved_value_stays_when_there_is_one_test() {
    inspect_turn(
        "moved_one_test",
        r#"fn f(a: Option<String>) {
    if let Some(x) = a {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("end");
}
"#,
        |d| {
            let (at, top) = (
                decision_point(d, "a@L2:dot:move"),
                decision_point(d, "a@L2:dot:branch"),
            );
            assert_eq!(over(d, "a@L2:dot:move", (2. * top.0 - at.0, at.1)).0, 0);
        },
    );
}

// Control: the move comes after every test.
#[test]
fn moved_in_the_body_stays_there() {
    inspect_turn(
        "moved_body",
        r#"fn f(a: String, b: bool, c: bool) {
    if b && c {
        drop(a);
    } else {
        println!("{}", a);
    }
    println!("end");
}
"#,
        |d| {
            let no = decision_point(d, "a@L5:dot:static_lend+static_reacquire");
            assert_eq!(over(d, "a@L3:dot:move", no).0, 0);
        },
    );
}

#[test]
fn moved_value_goes_over_from_the_third_part() {
    // The `else` lane is cut in two at the height of b's move.
    inspect_turn(
        "moved_third",
        r#"fn f(a: Option<String>, b: Option<String>) {
    if let Some(x) = a
        && !x.is_empty()
        && let Some(y) = b
        && x != y {
        drop((x, y));
    } else {
        println!("no");
    }
}
"#,
        |d| {
            let no = decision_point(d, "b@L7:dot:branch_join");
            assert_eq!(over(d, "b@L4:dot:move", no), (1, true));
        },
    );
}
