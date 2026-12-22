//! `if let Some(x) = o && f(r) { .. } else { .. }`: `f` runs on the first
//! arm's side. When it returns false the path goes over to the `else`.
use super::*;

type Pos = (f64, f64);

/// Where lines leave the lane of the dot `from`, just below it, for the
/// lane of the dot `to`. (A hollow line has two sides.)
fn crossings(d: &Document<'_>, from: &str, to: &str) -> Vec<f64> {
    crossings_at(d, from, decision_point(d, from), decision_point(d, to))
}

/// The same from the point `start` of the lanes of `of`.
pub(super) fn crossings_at(d: &Document<'_>, of: &str, start: Pos, end: Pos) -> Vec<f64> {
    let hash = port_id(d, of).attribute("data-hash");
    let sides: Vec<(Pos, Pos)> = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line") && n.attribute("data-hash") == hash && n.has_attribute("x1")
        })
        .map(|n| {
            (
                (coord(n, "x1"), coord(n, "y1")),
                (coord(n, "x2"), coord(n, "y2")),
            )
        })
        .collect();
    let step = (end.0 - start.0).signum();
    let mut out: Vec<f64> = Vec::new();
    for &(a, b) in &sides {
        if (a.0 - start.0).abs() > 4. || a.1 < start.1 - 4. || a.1 > start.1 + 30. {
            continue;
        }
        let mut here = b;
        while (here.0 - end.0) * step < -4. {
            let Some(&(_, next)) = sides
                .iter()
                .find(|(p, q)| (p.0 - here.0).hypot(p.1 - here.1) < 3.6 && (q.0 - p.0) * step > 4.)
            else {
                break;
            };
            here = next;
        }
        if (b.0 - a.0) * step > 4. && (here.0 - end.0).abs() < 4. && here.1 > end.1 + 6. {
            out.push(a.1);
        }
    }
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 5.);
    out
}

#[test]
fn later_test_fails_into_the_else() {
    inspect_turn(
        "chain_else",
        r#"fn bump(r: &mut i32) -> bool { *r += 1; *r > 2 }
fn chain(o: Option<i32>) {
    let mut a = 0;
    let r = &mut a;
    if let Some(x) = o && bump(r) {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("{}", a);
}
"#,
        |d| {
            let (yes, no) = ("a@L5:dot:mutable_reacquire", "a@L5:dot:conditional_release");
            assert_eq!(crossings(d, yes, no).len(), 1);
            // The `else` was entered: no way back into the first arm.
            assert!(crossings(d, no, yes).is_empty());
        },
    );
}

#[test]
fn later_test_fails_past_an_empty_body() {
    inspect_turn(
        "chain_empty",
        r#"fn chain(o: Option<String>) {
    if let Some(x) = &o && x.len() > 1 {
    } else {
        println!("{:?}", o);
    }
    println!("{:?}", o);
}
"#,
        |d| {
            let (yes, no) = ("o@L2:dot:static_reacquire", "o@L2:dot:conditional_release");
            assert_eq!(crossings(d, yes, no).len(), 1);
        },
    );
}

// Control: a condition over several lines had its crossing already.
#[test]
fn later_test_on_its_own_line_crosses_once() {
    inspect_turn(
        "chain_lines",
        r#"fn bump(r: &mut i32) -> bool { *r += 1; *r > 2 }
fn chain(o: Option<i32>) {
    let mut c = 0;
    let r = &mut c;
    if let Some(x) = o
        && bump(r)
    {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("{}", c);
}
"#,
        |d| {
            let (yes, no) = ("c@L6:dot:mutable_reacquire", "c@L6:dot:conditional_release");
            assert_eq!(crossings(d, yes, no).len(), 1);
        },
    );
}

// Control: one test, no second way into the `else`.
#[test]
fn later_test_only_where_there_is_one() {
    inspect_turn(
        "one_test",
        r#"fn chain(o: Option<String>) {
    if let Some(x) = &o {
        println!("{}", x);
    } else {
        println!("no");
    }
    println!("{:?}", o);
}
"#,
        |d| {
            let (yes, no) = ("o@L3:dot:static_reacquire", "o@L4:dot:static_reacquire");
            assert!(crossings(d, yes, no).is_empty());
            assert!(crossings(d, no, yes).is_empty());
        },
    );
}

#[test]
fn later_test_of_a_while_leaves_the_loop() {
    inspect_turn(
        "while_chain",
        r#"fn pop_while_short(stack: &mut Vec<String>, limit: usize) -> usize {
    let mut popped = 0;
    while let Some(top) = stack.last() && top.len() <= limit {
        let _ = stack.pop();
        popped += 1;
    }
    popped
}
"#,
        |d| {
            let (yes, no) = (
                "stack@L3:dot:static_reacquire",
                "stack@L3:dot:hold_end+conditional_release",
            );
            // Both tests end the hold on their way out of the loop, so the
            // second runs into that mark too.
            assert!(leads(d, yes, no, &[]));
            assert!(crossings(d, no, yes).is_empty());
        },
    );
}

/// The condition's exit, the last end of the mark `exit`, stands beside the
/// lane of `yes`. That lane goes on to `yes`, and one crossing leads over to
/// the lane of `no`.
fn passes_the_exit(d: &Document<'_>, exit: &str, yes: &str, no: &str) {
    let ends: Vec<Pos> = port_id(d, exit)
        .descendants()
        .filter(|n| n.has_tag_name("circle"))
        .map(|n| (coord(n, "cx"), coord(n, "cy")))
        .collect();
    let (top, out) = (ends[0].1, ends[ends.len() - 1]);
    let (on, off) = (decision_point(d, yes), decision_point(d, no));
    assert!((out.0 - on.0).abs() > 10., "{exit} is on the lane of {yes}");
    let hash = port_id(d, yes).attribute("data-hash");
    let drawn = |y: f64| {
        d.descendants().any(|n| {
            n.has_tag_name("line")
                && n.attribute("data-hash") == hash
                && n.has_attribute("x1")
                && (coord(n, "x1") - on.0).abs() < 4.
                && (coord(n, "x2") - on.0).abs() < 4.
                && coord(n, "y1") <= y
                && y <= coord(n, "y2")
        })
    };
    let mut y = top + 2.;
    while y < on.1 - 6. {
        assert!(drawn(y), "no lane at {y} between {exit} and {yes}");
        y += 2.;
    }
    assert_eq!(crossings_at(d, yes, (on.0, top), (off.0, top)).len(), 1);
}

#[test]
fn later_test_after_a_question_mark() {
    inspect_turn(
        "chain_try",
        r#"fn f(cond: bool, opt: Option<usize>, s: String) -> Option<usize> {
    if cond && opt? > 0 {
        println!("yes {}", s);
    } else {
        println!("no {}", s);
    }
    Some(s.len())
}
"#,
        |d| {
            passes_the_exit(
                d,
                "s@L2:dot:exit_path_drop",
                "s@L3:dot:static_lend+static_reacquire",
                "s@L5:dot:static_lend+static_reacquire",
            );
        },
    );
}

#[test]
fn later_test_after_a_return() {
    inspect_turn(
        "chain_return",
        r#"fn f(cond: bool, stop: bool, s: String) -> Option<usize> {
    if cond && (if stop { return None } else { s.len() > 1 }) {
        println!("yes {}", s);
    } else {
        println!("no {}", s);
    }
    Some(s.len())
}
"#,
        |d| {
            let (yes, no) = (
                "s@L3:dot:static_lend+static_reacquire",
                "s@L5:dot:static_lend+static_reacquire",
            );
            // The mark of `s.len()` stays on the lane, the exit's own is off it.
            passes_the_exit(d, "s@L2:dot:exit_path_drop", yes, no);
            let test = decision_point(d, "s@L2:dot:static_lend+static_reacquire");
            assert_eq!(test.0, decision_point(d, yes).0);
        },
    );
}

#[test]
fn later_test_after_an_exit_on_its_own_line() {
    inspect_turn(
        "chain_try_lines",
        r#"fn f(cond: bool, opt: Option<usize>, s: String) -> Option<usize> {
    if cond
        && opt? > 0
    {
        println!("yes {}", s);
    } else {
        println!("no {}", s);
    }
    Some(s.len())
}
"#,
        |d| {
            let (yes, no) = (
                "s@L5:dot:static_lend+static_reacquire",
                "s@L7:dot:static_lend+static_reacquire",
            );
            passes_the_exit(d, "s@L3:dot:exit_path_drop", yes, no);
            // The exit is the row's only mark.
            let marks: Vec<_> = d
                .descendants()
                .filter_map(|n| n.attribute("data-rv-id"))
                .filter(|id| id.starts_with("s@L3:dot") || id.starts_with("s@L3:stop"))
                .collect();
            assert_eq!(marks, ["s@L3:dot:exit_path_drop"]);
        },
    );
}

/// Whether lines lead down from the dot `from` to the dot `to` past no mark
/// of `not`.
pub(super) fn leads(d: &Document<'_>, from: &str, to: &str, not: &[&str]) -> bool {
    let near = |a: Pos, b: Pos| (a.0 - b.0).hypot(a.1 - b.1) < 4.;
    let (start, end) = (decision_point(d, from), decision_point(d, to));
    let not: Vec<Pos> = not.iter().map(|id| decision_point(d, id)).collect();
    let hash = port_id(d, from).attribute("data-hash");
    let lines: Vec<(Pos, Pos)> = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line") && n.attribute("data-hash") == hash && n.has_attribute("x1")
        })
        .map(|n| {
            (
                (coord(n, "x1"), coord(n, "y1")),
                (coord(n, "x2"), coord(n, "y2")),
            )
        })
        .collect();
    let (mut work, mut seen) = (vec![start], Vec::new());
    while let Some(here) = work.pop() {
        if near(here, end) {
            return true;
        }
        if seen.contains(&here) || not.iter().any(|&p| near(p, here)) {
            continue;
        }
        seen.push(here);
        for &(a, b) in &lines {
            // (Also from a place along the line, where another leaves it.)
            let along = (a.0 - b.0).abs() < 1.
                && (a.0 - here.0).abs() < 4.
                && a.1 - 4. <= here.1
                && here.1 < b.1;
            if along || near(a, here) {
                work.push(b);
                let leaves = |p: &Pos| along && (p.0 - a.0).abs() < 4. && here.1 < p.1 && p.1 < b.1;
                work.extend(lines.iter().map(|l| l.0).filter(leaves));
            }
        }
    }
    false
}

#[test]
fn later_test_runs_into_its_own_release() {
    inspect_turn(
        "own_release",
        r#"fn show(_r: &String) {}
fn main() {
    let x = Some(String::from("a"));
    let y = Some(2);
    if let Some(b) = y && let Some(a) = &x {
        show(a);
        drop(b);
    }
}
"#,
        |d| {
            // The failed `Some(a) = &x` ends the borrow it began.
            let (lent, over) = ("x@L5:dot:static_lend", "x@L5:dot:static_reacquire");
            assert!(leads(d, lent, over, &[]));
        },
    );
}

#[test]
fn later_test_joins_below_another_tests_release() {
    inspect_turn(
        "other_release",
        r#"fn bump(r: &mut i32) -> bool { *r += 1; *r > 2 }
fn chain(o: Option<i32>, p: Option<i32>) {
    let mut d = 0;
    let r = &mut d;
    if let Some(x) = o && let Some(y) = p && bump(r) {
        println!("{} {}", x, y);
    } else {
        println!("no");
    }
    println!("{}", d);
}
"#,
        |d| {
            // The mark on L7 is where a failed pattern ends the borrow.
            // `bump` returned it before its own test failed.
            let (yes, no) = ("d@L5:dot:mutable_reacquire", "d@L7:dot:mutable_reacquire");
            assert_eq!(crossings(d, yes, no).len(), 1);
        },
    );
}

#[test]
fn later_test_joins_where_the_arms_meet() {
    inspect_turn(
        "release_at_the_join",
        r#"pub fn f(a: Option<String>, b: Option<String>) -> usize {
    if let Some(x) = a && let Some(y) = &b && x.len() > y.len() {
        return x.len();
    }
    b.map(|s| s.len()).unwrap_or(0)
}
"#,
        |d| {
            let from = "b@L2:dot:static_lend+static_reacquire";
            let (join, other) = ("b@L4:dot:branch_join", "b@L4:dot:static_reacquire");
            assert!(leads(d, from, join, &[other]));
        },
    );
}

#[test]
fn later_test_after_a_question_mark_while_borrowed() {
    for (name, borrow) in [("chain_try_shared", "&a"), ("chain_try_mutable", "&mut a")] {
        inspect_turn(
            name,
            &format!(
                r#"fn f(mut a: Option<String>, b: Option<bool>) -> Option<usize> {{
    if let Some(s) = {borrow} && b? {{
        Some(s.len())
    }} else {{
        a = None;
        None
    }}
}}
"#
            ),
            |d| {
                // `b?` was false: from the matched arm's lane into the mark
                // where the borrow ends on that path. The exit's own mark
                // is off that lane, on its spur.
                let fork = decision_point(
                    d,
                    if borrow == "&a" {
                        "a@L2:dot:static_lend+branch"
                    } else {
                        "a@L2:dot:mutable_lend+branch"
                    },
                );
                let no = decision_point(d, "a@L2:dot:conditional_release");
                let lane = (fork.0 - 25., fork.1 + 10.);
                let exit = decision_point(d, "a@L2:dot:exit_path_drop+conditional_release");
                assert!((exit.0 - lane.0).abs() > 10., "{borrow}: {exit:?}");
                let hash = port_id(d, "a@L2:dot:conditional_release").attribute("data-hash");
                let near = |a: Pos, b: Pos| (a.0 - b.0).hypot(a.1 - b.1) < 4.;
                let ends = |n: Node<'_, '_>| {
                    (
                        (coord(n, "x1"), coord(n, "y1")),
                        (coord(n, "x2"), coord(n, "y2")),
                    )
                };
                let lines: Vec<_> = d
                    .descendants()
                    .filter(|n| {
                        n.has_tag_name("line")
                            && n.has_attribute("x1")
                            && n.attribute("data-hash") == hash
                    })
                    .map(ends)
                    .collect();
                assert!(
                    lines.iter().any(|&(a, b)| near(a, lane)
                        && lines.iter().any(|&(p, q)| near(p, b) && near(q, no))),
                    "{borrow}: no way over"
                );
            },
        );
    }
}
