//! The borrower comes into existence only after the pattern matches.
//! The guard of an irrefutable pattern, on the other hand, runs on
//! both routes to the join.
use super::*;

fn borrow_to_failure(d: &Document<'_>, issue: &str, release: &str, direct: bool) {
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
    // Only the failed path can reach this release. Its incoming
    // stroke must still show that a mutable borrow is live.
    let lent = strokes.iter().any(|n| {
        let (x, y) = ends(n);
        dist(x, a) < 2.
            && dist(y, b) < 2.
            && n.attribute("class").is_some_and(|v| v.starts_with("lent"))
    });
    assert!(lent, "no mutable loan from {issue} to {release}");
    assert!(
        !strokes.iter().any(|n| {
            let (x, y) = ends(n);
            (x.0 - b.0).abs() < 2. && (y.0 - b.0).abs() < 2. && x.1 < b.1 - 6. && y.1 >= b.1 - 2.
        }),
        "a pattern mismatch cannot release this loan"
    );
    let after = strokes
        .iter()
        .find(|n| {
            let (x, y) = ends(n);
            dist(x, b) < 3.
                && y.0 > x.0 + 6.
                && n.attribute("class").is_some_and(|v| v.starts_with("solid"))
        })
        .expect("mutable access has to resume after release");
    if direct {
        let end = ends(after).1;
        assert!(
            strokes.iter().any(|n| {
                let (x, y) = ends(n);
                (x.0 - end.0).abs() < 2.
                    && (y.0 - end.0).abs() < 2.
                    && x.1 < end.1 - 5.
                    && y.1 >= end.1 - 2.
            }),
            "a skipped guard also reaches the wildcard"
        );
    }
}

#[test]
fn mutable_guard_or_wildcard() {
    inspect_turn(
        "mutable_guard_or_wildcard",
        r#"fn check(mut slot: Option<String>, other: &mut String) -> usize {
    match slot {
        Some(ref mut s) if !s.is_empty() && !other.is_empty() => {
            s.push_str(other);
            s.len()
        }
        _ => {
            other.push('!');
            0
        }
    }
}
"#,
        |d| {
            borrow_to_failure(
                d,
                "slot@L3:dot:mutable_lend",
                "slot@L3:dot:conditional_release",
                true,
            )
        },
    );
}

#[test]
fn mutable_guard_or_same_variant() {
    inspect_turn(
        "mutable_guard_or_same_variant",
        r#"fn edit(mut slot: Option<String>, done: bool) {
    match slot {
        Some(ref mut text) if !done => {
            text.push_str(" v2");
            println!("{text}");
        }
        Some(_) => println!("done"),
        None => slot = Some(String::from("new")),
    }
    println!("{slot:?}");
}
"#,
        |d| {
            borrow_to_failure(
                d,
                "slot@L3:dot:mutable_lend",
                "slot@L3:dot:conditional_release",
                false,
            )
        },
    );
}

fn flag_before_fork(d: &Document<'_>) {
    let key = "ok@L3:dot:duplicate";
    let read = decision_point(d, key);
    let h = port_id(d, key).attribute("data-hash").unwrap();
    let fork = decision_point(d, "ok@L3:dot:branch");
    let strokes = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.attribute("data-hash") == Some(h)
                && n.attribute("class")
                    .is_some_and(|v| v.starts_with("hollow"))
        })
        .map(|n| {
            (
                (coord(n, "x1"), coord(n, "y1")),
                (coord(n, "x2"), coord(n, "y2")),
            )
        })
        .collect::<Vec<_>>();
    assert!(
        !strokes
            .iter()
            .any(|(p, q)| dist(*p, fork) < 4. && q.0 > fork.0 + 10.),
        "the fallback still skips the copy"
    );
    assert!(
        strokes
            .iter()
            .any(|(p, q)| dist(*p, read) < 4. && q.0 > fork.0 + 10.),
        "the guard must precede the fallback"
    );
    assert!(strokes
        .iter()
        .any(|(p, q)| dist(*p, read) < 4. && (q.0 - read.0).abs() < 3. && q.1 > read.1 + 5.));
}

#[test]
fn tuple_guard_reads_flag_before_either_arm() {
    inspect_turn(
        "tuple_guard_reads_flag_before_either_arm",
        r#"fn pick<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),
        fallback => fallback,
    }
}
"#,
        flag_before_fork,
    );
}

#[test]
fn tuple_guard_reads_before_a_gap() {
    inspect_turn(
        "tuple_guard_reads_before_a_gap",
        r#"fn pick<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),

        // no binding before this row
        (n, left) => (n, left),
    }
}
"#,
        flag_before_fork,
    );
}

#[test]
fn binding_starts_on_split_row() {
    inspect_turn(
        "binding_starts_on_split_row",
        r#"fn edit(mut a: String, b: bool) {
    match a {
        ref mut x if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
"#,
        |d| {
            borrow_to_failure(
                d,
                "a@L3:dot:mutable_lend",
                "a@L3:dot:conditional_release",
                false,
            )
        },
    );
}

#[test]
fn second_some_requires_a_failed_guard() {
    inspect_turn(
        "second_some_requires_a_failed_guard",
        r#"fn main() {
    let input = Some(String::from("save"));
    let limit = 3;
    let command = match input {
        Some(word) if word.len() > limit => word,
        Some(word) => {
            println!("short: {word}");
            String::from("help")
        }
        None => String::from("quit"),
    };
    println!("{command}");
}
"#,
        |d| {
            let key = "input@L5:dot:static_lend+static_reacquire+move";
            let fail = "input@L5:dot:static_reacquire";
            fork(d, key, fail, "input>word@L5:arrow:move");
            let release = decision_point(d, fail);
            let second = decision_point(d, "input@L6:dot:move");
            assert!(reaches(d, key, release, second));
            let branch = decision_point(d, "input@L4:dot:branch");
            assert!(
                !reaches(d, key, branch, release),
                "the second Some cannot be entered directly from the fork"
            );
        },
    );
}
