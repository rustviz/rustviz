//! `if let Some(x) = o && f(r) { .. } else { .. }`: `f` runs on the first
//! arm's side. When it returns false the path goes over to the `else`.
use super::*;

type Pos = (f64, f64);

/// Where lines leave the lane of the dot `from`, just below it, for the
/// lane of the dot `to`. (A hollow line has two sides.)
fn crossings(d: &Document<'_>, from: &str, to: &str) -> Vec<f64> {
    let (start, end) = (decision_point(d, from), decision_point(d, to));
    let hash = port_id(d, from).attribute("data-hash");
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
            assert_eq!(crossings(d, yes, no).len(), 1);
            assert!(crossings(d, no, yes).is_empty());
        },
    );
}
