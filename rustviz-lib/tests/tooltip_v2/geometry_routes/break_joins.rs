//! `loop { if c { if d { break; } .. } else { .. } }`: the path through the
//! `if`'s body reaches the join. Its lane goes there, whatever the nested
//! `break` does.
use super::ends_tests::stroke;
use super::*;

/// The lane of the mark `last` runs dashed from the `else`'s row, `rows`
/// below it, into the join.
fn joins(d: &Document<'_>, last: &str, rows: f64, join: &str) {
    let (at, to) = (decision_point(d, last), decision_point(d, join));
    assert!((at.0 - to.0).abs() > 10., "{last} {at:?}");
    let turn = (at.0, to.1 - 10.);
    stroke(d, at, (at.0, at.1 + rows * 30.), false);
    stroke(d, (at.0, at.1 + rows * 30.), turn, true);
    stroke(d, turn, to, true);
}

#[test]
fn lane_with_a_nested_break_reaches_the_join() {
    inspect_turn(
        "break_join",
        r#"fn f(c: bool, n: u32, s: String) {
    loop {
        if c {
            if n > 3 {
                break;
            } else {
                println!("{s}");
            }
            println!("yes {}", s);
        } else {
            println!("no {}", s);
        }
        println!("next");
    }
    println!("{}", s);
}
"#,
        |d| joins(d, "s@L9:dot:static_lend+static_reacquire", 1., "s@L12:dot:branch_join"),
    );
}

#[test]
fn lane_with_a_break_in_the_condition_reaches_the_join() {
    inspect_turn(
        "break_join_condition",
        r#"fn f(c: bool, n: u32, s: String) {
    loop {
        if c && (if n > 3 { break } else { s.len() > 1 }) {
            println!("yes {}", s);
        } else {
            println!("no {}", s);
        }
    }
    println!("{}", s);
}
"#,
        |d| joins(d, "s@L4:dot:static_lend+static_reacquire", 1., "s@L7:dot:branch_join"),
    );
}

#[test]
fn lane_with_a_return_in_the_condition_reaches_the_join() {
    inspect_turn(
        "return_join_condition",
        r#"fn f(c: bool, n: u32, s: String) {
    if c && (if n > 3 { return } else { s.len() > 1 }) {
        println!("yes {}", s);
    } else {
        println!("no {}", s);
    }
    println!("{}", s);
}
"#,
        |d| {
            joins(d, "s@L3:dot:static_lend+static_reacquire", 1., "s@L6:dot:branch_join");
            // The `return` leaves from the condition's test on that lane.
            let (test, left) = (
                decision_point(d, "s@L2:dot:static_lend+static_reacquire"),
                decision_point(d, "s@L2:dot:exit_path_drop"),
            );
            assert_eq!(test.0, decision_point(d, "s@L3:dot:static_lend+static_reacquire").0);
            stroke(d, test, left, false);
        },
    );
}

#[test]
fn nested_test_hangs_on_the_lane_it_runs_on() {
    inspect_turn(
        "break_join_nested",
        r#"fn f(c: bool, s: String) {
    loop {
        if c
            && (if s.len() > 3 {
                break;
            } else {
                s.is_empty()
            })
        {
            println!("empty");
        }
    }
    println!("{s}");
}
"#,
        |d| {
            let test = decision_point(d, "s@L4:dot:static_lend+static_reacquire+branch");
            let meet = decision_point(d, "s@L8:dot:branch_join");
            let join = decision_point(d, "s@L11:dot:branch_join");
            assert_eq!(test.0, meet.0);
            assert!((test.0 - join.0).abs() > 10.);
            stroke(d, meet, (meet.0, join.1 - 10.), false);
            stroke(d, (meet.0, join.1 - 10.), join, false);
            // False: over to the other lane, once `s.is_empty()` ran.
            stroke(d, meet, (join.0 + 25., meet.1 + 24.), false);
        },
    );
}

#[test]
fn path_past_a_nested_if_leaves_the_condition_below_it() {
    inspect_turn(
        "nested_condition",
        r#"fn f(c: bool, n: u32, s: String) {
    if c
        && (if s.len() > 3 {
            n < 5
        } else {
            s.is_empty()
        })
    {
        println!("empty");
    }
    println!("{s}");
}
"#,
        |d| {
            let (meet, join) = (decision_point(d, "s@L7:dot:branch_join"), decision_point(d, "s@L10:dot:branch_join"));
            stroke(d, meet, (join.0 + 25., meet.1 + 24.), false);
        },
    );
}

#[test]
fn arm_that_breaks_out_leaves_the_line_control() {
    inspect_turn(
        "break_join_value",
        r#"fn f(mut n: u32, s: String) -> String {
    let r = loop {
        n += 1;
        if n == 3 {
            break s;
        }
    };
    r
}
"#,
        |d| {
            let (from, end) = (decision_point(d, "s@L1:dot:init_ref_param"), decision_point(d, "s@L7:dot:loop_end"));
            let gone = decision_point(d, "s@L5:dot:exit_path_move");
            assert!((gone.0 - from.0).abs() > 10., "{gone:?}");
            stroke(d, from, end, false);
        },
    );
}
