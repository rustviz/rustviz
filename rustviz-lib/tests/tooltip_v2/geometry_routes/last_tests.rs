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
