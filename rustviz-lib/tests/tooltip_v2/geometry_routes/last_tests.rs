//! `if a` / `&& b` / `&& c {` on lines of their own: a path that `b` or `c`
//! sends to the `else` goes over from the first arm's lane at the last test,
//! also for a value that has no mark on that lane before it.
use super::later_tests::crossings_at;
use super::*;

/// How many lines go over to the other lane of the fork `fork` from `rows`
/// below it, or from the row after that. The dot `first` is on the first
/// arm's lane.
fn over(d: &Document<'_>, fork: &str, first: &str, rows: f64) -> usize {
    let (fork, lane) = (decision_point(d, fork), decision_point(d, first).0);
    assert!((lane - fork.0).abs() > 10., "{first}");
    let other = (2. * fork.0 - lane, fork.1);
    crossings_at(d, first, (lane, fork.1 + rows * 30.), other).len()
}

#[test]
fn value_without_a_mark_goes_over_at_the_last_test() {
    inspect_turn(
        "last_test",
        r#"use std::collections::HashMap;
fn main() {
    let mut settings = HashMap::from([("size", String::from("12"))]);
    let mut size = 10;
    if let Some(text) = settings.remove("size")
        && let Ok(number) = text.parse::<u32>()
        && number > 0
    {
        println!("read {text}");
        size = number;
    }
    println!("{size} {}", settings.len());
}
"#,
        |d| {
            let (fork, set) = ("size@L5:dot:branch", "size@L10:dot:copy+acquire");
            // From L7, and from nowhere else.
            assert_eq!([0., 1., 2., 3.].map(|r| over(d, fork, set, r)), [0, 1, 1, 0]);
        },
    );
}

#[test]
fn two_owners_go_over_at_the_second_test() {
    inspect_turn(
        "last_test_two",
        r#"fn greet(first: Option<String>, last: Option<String>) -> String {
    if let Some(a) = first
        && let Some(b) = last
    {
        return format!("{a} {b}");
    }
    String::from("guest")
}
"#,
        |d| {
            assert_eq!(over(d, "first@L2:dot:branch", "first@L2:dot:move", 1.), 1);
            // `last` moves only where the test holds: above that dot.
            assert_eq!([2. / 3., 1.].map(|r| over(d, "last@L2:dot:branch", "last@L3:dot:move", r)), [1, 0]);
        },
    );
}

/// `a || b`: a path on the first arm's lane has passed the condition.
#[test]
fn no_way_over_behind_or_control() {
    inspect_turn(
        "last_test_or",
        r#"fn f(a: bool, b: bool, s: String) {
    if a
        || b
    {
        drop(s);
    }
    println!("end");
}
"#,
        |d| {
            let (fork, first) = ("s@L2:dot:branch", "s@L5:dot:move");
            assert_eq!([0., 1., 2.].map(|r| over(d, fork, first, r)), [0; 3]);
        },
    );
}

/// The borrow `lines` lent has ended on every path that gets to the other
/// lane by the last test: its dot is there, and the crossing runs into it.
fn given_back(d: &Document<'_>, x: &str, fork: &str, first: &str, end: &str) {
    let (from, to) = (decision_point(d, first), decision_point(d, end));
    let fork = decision_point(d, &format!("{x}{fork}"));
    assert!((from.0 - fork.0) * (to.0 - fork.0) < 0., "{from:?} {to:?}");
    let middle = ((from.0 + to.0) / 2., to.1);
    super::ends_tests::stroke(d, (from.0, to.1), middle, false);
    super::ends_tests::stroke(d, middle, to, false);
}

#[test]
fn borrow_ends_at_the_last_test() {
    inspect_turn(
        "last_test_borrow",
        r#"fn f(mut lines: Vec<String>) {
    if let Some(line) = lines.first()
        && let Some(task) = line.strip_prefix("todo: ")
        && !task.is_empty()
    {
        let copy = task.to_uppercase();
        lines.push(copy);
    }
    println!("{lines:?}");
}
"#,
        |d| {
            let (first, end) = ("lines@L6:dot:static_reacquire", "lines@L4:dot:static_reacquire");
            given_back(d, "lines", "@L2:dot:static_lend+branch", first, end);
        },
    );
}

#[test]
fn borrow_ends_at_the_last_test_with_an_else() {
    inspect_turn(
        "last_test_borrow_else",
        r#"fn shared(names: Vec<String>) -> usize {
    if let Some(name) = names.first()
        && let Some(c) = name.chars().next()
        && c == 'a'
    {
        println!("{name}");
    } else {
        println!("none");
    }
    names.len()
}
"#,
        |d| {
            let (first, end) = ("names@L6:dot:static_reacquire", "names@L4:dot:static_reacquire");
            given_back(d, "names", "@L2:dot:static_lend+branch", first, end);
        },
    );
}

/// The second test of `a || b` runs only where `a` is false: its mark is on
/// the other arm's lane, with a way over to the body where it holds.
#[test]
fn second_test_of_or_is_on_the_other_lane() {
    inspect_turn(
        "or_other_lane",
        r#"fn f(secret: String, n: usize, m: &str) {
    if n == 3
        || m == secret
    {
        println!("yes {secret}");
    } else {
        println!("no");
    }
    println!("{secret}");
}
"#,
        |d| {
            let (fork, test) = ("secret@L2:dot:branch", "secret@L3:dot:static_lend+static_reacquire");
            assert!(decision_point(d, test).0 > decision_point(d, fork).0 + 10.);
            assert_eq!(over(d, fork, test, 1.), 1);
        },
    );
}

/// The same for a value the second test doesn't use.
#[test]
fn unused_value_goes_over_to_the_body_at_the_last_or() {
    inspect_turn(
        "or_unused",
        r#"fn f(v: Vec<i32>, a: bool, b: bool, c: bool) {
    if a
        || b
        || c
    {
        drop(v);
    }
    println!("end");
}
"#,
        |d| {
            let fork = decision_point(d, "v@L2:dot:branch");
            let body = decision_point(d, "v@L6:dot:move").0;
            let other = 2. * fork.0 - body;
            let from = |rows: f64| crossings_at(d, "v@L2:dot:branch", (other, fork.1 + rows * 30.), (body, fork.1)).len();
            // From L4, and from nowhere else.
            assert_eq!([0., 1., 2., 3.].map(from), [0, 1, 1, 0]);
        },
    );
}

/// `c && b` and `a || b` in one condition: each test is on the lane of the
/// arm that the tests so far have left open.
#[test]
fn mixed_tests_are_on_the_lane_still_open() {
    for (name, condition, right) in [
        ("or_and_or", "if a\n        && b\n        || m == s\n", true),
        ("or_or_and", "if a\n        || (b\n        && m == s)\n", false),
        ("or_in_and", "if (b\n        || a\n        || m == s) && a\n", false),
        ("or_not", "if !(a\n        || b\n        || m == s)\n", false),
    ] {
        let source = format!(
            "fn f(s: String, a: bool, b: bool, m: &str) {{\n    {condition}    {{\n        drop(s);\n    }} else {{\n        println!(\"no\");\n    }}\n}}\n"
        );
        inspect_turn(name, &source, |d| {
            let (fork, test) = ("s@L2:dot:branch", "s@L4:dot:static_lend+static_reacquire");
            let beside = decision_point(d, test).0 - decision_point(d, fork).0;
            assert!(if right { beside > 10. } else { beside < -10. }, "{name} {beside}");
            assert_eq!(over(d, fork, test, 2.), 1, "{name}");
        });
    }
}

/// `if a || b { break; }` on one line: the way of `b` runs into the `break`.
#[test]
fn second_test_of_or_gets_to_the_break() {
    inspect_turn(
        "or_break",
        r#"fn guess(secret: String, guesses: &[&str]) {
    let mut tries = 0;
    loop {
        if tries == guesses.len() || guesses[tries] == secret {
            break;
        }
        tries += 1;
    }
    println!("{secret}");
}
"#,
        |d| {
            let test = decision_point(d, "secret@L4:dot:static_lend+conditional_release");
            super::ends_tests::stroke(d, test, decision_point(d, "secret@L5:dot:break_jump"), false);
        },
    );
}

/// In a `while` the tests are on the body's lane: also a value they don't
/// use leaves from there, and never comes from the way out.
#[test]
fn unused_value_leaves_a_while_from_the_body_lane() {
    inspect_turn(
        "or_while",
        r#"fn wait(v: Vec<i32>, mut n: i32, m: i32) {
    while n == 1
        || n == m
    {
        n += v.len() as i32;
    }
    println!("{v:?}");
}
"#,
        |d| {
            let fork = decision_point(d, "v@L2:dot:branch");
            let body = decision_point(d, "v@L5:dot:static_lend+static_reacquire").0;
            let other = 2. * fork.0 - body;
            let ways = |a: f64, b: f64| crossings_at(d, "v@L2:dot:branch", (a, fork.1 + 30.), (b, fork.1)).len();
            assert_eq!((ways(body, other), ways(other, body)), (1, 0));
        },
    );
}

/// A writable `*r` is writable all the way over to the other lane.
#[test]
fn way_over_of_a_writable_reference_is_filled() {
    inspect_turn(
        "or_filled",
        r#"fn f(mut v: Vec<i32>, a: bool) {
    let r = &mut v;
    if a
        && r.len() > 3
    {
        r.push(1);
    } else {
        r.push(2);
    }
    println!("{v:?}");
}
"#,
        |d| {
            let key = "r@L4:dot:static_lend+static_reacquire";
            let (at, hash) = (decision_point(d, key), port_id(d, key).attribute("data-hash"));
            let halves: Vec<_> = d
                .descendants()
                .filter(|n| {
                    n.attribute("data-rv-exit-stub") == Some("true")
                        && n.attribute("data-hash") == hash
                        && coord(*n, "y1") >= at.1 - 4.
                        && coord(*n, "y1") < at.1 + 30.
                })
                .map(|n| n.attribute("class"))
                .collect();
            assert_eq!(halves, [Some("solid"); 2]);
        },
    );
}
