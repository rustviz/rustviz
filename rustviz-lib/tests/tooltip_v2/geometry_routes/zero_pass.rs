//! A `for` loop also ends without another pass. Where the body gives a
//! value away, that path has its own line, from the loop's head to the row
//! the loop ends on, past everything the body does.
use super::{
    break_track::{Pos, dots, pieces},
    *,
};

/// The states along each way from the column's dot on `head` to its dot on
/// `end` that meets no other dot of the column.
pub(super) fn past_the_body<'a>(
    d: &'a Document<'_>,
    var: &str,
    head: usize,
    end: usize,
) -> Vec<Vec<&'a str>> {
    let near = |a: Pos, b: Pos| (a.0 - b.0).hypot(a.1 - b.1) < 1.;
    let one = |row| match dots(d, var, row).as_slice() {
        &[at] => at,
        other => panic!("{var} L{row}: {other:?}"),
    };
    let (start, end) = (one(head), one(end));
    let others: Vec<Pos> = (1..40)
        .flat_map(|row| dots(d, var, row))
        .filter(|&at| !near(at, start) && !near(at, end))
        .collect();
    let all = pieces(d, var);
    let (mut work, mut out) = (vec![(start, Vec::new())], Vec::new());
    while let Some((here, states)) = work.pop() {
        if near(here, end) {
            out.push(states);
            continue;
        }
        for &(a, b, state) in &all {
            if near(a, here) && b.1 > a.1 && !others.iter().any(|&o| near(o, b)) {
                let mut states = states.clone();
                states.push(state);
                work.push((b, states));
            }
        }
    }
    out
}

fn held(ways: &[Vec<&str>]) {
    assert_eq!(ways.len(), 1, "{ways:?}");
    assert!(
        ways[0]
            .iter()
            .all(|s| s.starts_with("full_privilege") && !s.ends_with("uninit")),
        "{ways:?}"
    );
}

#[test]
fn zero_pass_of_a_body_that_refills() {
    inspect_turn(
        "kept",
        r#"fn kept(k: usize) {
    let mut v = String::from("a");
    for _ in 0..k {
        drop(v);
        v = String::from("b");
    }
}
"#,
        |d| held(&past_the_body(d, "v", 3, 6)),
    );
}

#[test]
fn zero_pass_beside_a_continue_and_a_break() {
    inspect_turn(
        "moves_then_breaks",
        r#"fn moves_then_breaks(n: u32, c: bool) {
    let s = String::from("a");
    for _ in 0..n {
        if c {
            continue;
        }
        drop(s);
        break;
    }
}
"#,
        |d| {
            let ways = past_the_body(d, "s", 3, 9);
            assert_eq!(ways.len(), 1, "{ways:?}");
        },
    );
}

#[test]
fn zero_pass_beside_a_break_that_keeps_the_value() {
    inspect_turn(
        "stop_early",
        r#"fn stop_early(n: u32) {
    let mut s = String::from("a");
    for i in 0..n {
        if i == 3 {
            break;
        }
        drop(s);
        s = String::from("b");
    }
    println!("{}", s);
}
"#,
        |d| {
            held(&past_the_body(d, "s", 3, 9));
            // The `break` has its line too.
            held(&past_the_body(d, "s", 5, 9));
        },
    );
}

// Controls: the line through the body stays whole, so no second one.
#[test]
fn zero_pass_needs_no_line_of_its_own() {
    inspect_turn(
        "refilled_on_the_row",
        r#"fn folded(names: Vec<String>) -> String {
    let mut all = String::new();
    for name in names {
        all = all + &name;
    }
    all
}
"#,
        |d| {
            assert!(dots(d, "all", 3).is_empty());
            assert_eq!(dots(d, "all", 4).len(), 1);
            assert!(pieces(d, "all").iter().all(|(a, b, _)| a.0 == b.0));
        },
    );
    inspect_turn(
        "one_arm_refills",
        r#"fn one_arm(n: u32) {
    let mut s = String::from("a");
    for i in 0..n {
        if i == 3 {
            drop(s);
            s = String::from("b");
        }
    }
    println!("{}", s);
}
"#,
        |d| {
            assert!(dots(d, "s", 3).is_empty());
            held(&past_the_body(d, "s", 4, 7));
        },
    );
}
