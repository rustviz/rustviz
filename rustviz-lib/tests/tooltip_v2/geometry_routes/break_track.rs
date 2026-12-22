//! A `break` or `continue` ends an arm, not the value: what the arm still
//! holds, and what exists past the loop or block, needs a line from there to
//! the row where that ends. The stop bar is for a path that stops, and for a
//! place with no whole value to take on.
use super::*;

pub(super) type Pos = (f64, f64);

/// The centre line of every hit area of a column, with its state.
pub(super) fn pieces<'a>(d: &'a Document<'_>, var: &str) -> Vec<(Pos, Pos, &'a str)> {
    d.descendants()
        .filter(|n| n.has_tag_name("polygon"))
        // (A stroke of several lines has its attributes on their group.)
        .filter_map(|n| {
            [Some(n), n.parent_element()]
                .into_iter()
                .flatten()
                .find(|m| m.has_attribute("data-rv-kind"))
                .map(|m| (n, m))
        })
        .filter(|(_, m)| {
            m.attribute("data-rv-var") == Some(var)
                && matches!(m.attribute("data-rv-kind"), Some("branch_line" | "line"))
        })
        .filter_map(|(n, m)| {
            let points: Vec<Pos> = n
                .attribute("points")?
                .split_whitespace()
                .map(|p| {
                    let (x, y) = p.split_once(',').unwrap();
                    (x.parse().unwrap(), y.parse().unwrap())
                })
                .collect();
            let &[a, b, c, e] = points.as_slice() else {
                return None;
            };
            let middle = |p: Pos, q: Pos| ((p.0 + q.0) / 2., (p.1 + q.1) / 2.);
            Some((middle(a, e), middle(b, c), m.attribute("data-rv-state")?))
        })
        .collect()
}

pub(super) fn dots(d: &Document<'_>, var: &str, row: usize) -> Vec<Pos> {
    let row = row.to_string();
    d.descendants()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-var") == Some(var)
                && n.attribute("data-rv-line") == Some(&row)
        })
        .filter_map(|n| n.descendants().find(|c| c.has_tag_name("circle")))
        .map(|c| (coord(c, "cx"), coord(c, "cy")))
        .collect()
}

fn bar(d: &Document<'_>, var: &str, row: usize) -> bool {
    let key = format!("{var}@L{row}:stop_bar");
    d.descendants()
        .any(|n| n.attribute("data-rv-id") == Some(&key))
}

/// The one line that leaves the `break`'s dot on `from`: down to a dot of
/// the column on `to`, in `state` all the way, clear of the column's other
/// lines.
pub(super) fn routed(d: &Document<'_>, var: &str, from: usize, to: usize, state: &str) {
    assert!(!bar(d, var, from), "{var} seems finished on L{from}");
    let start = decision_point(d, &format!("{var}@L{from}:dot:break_jump"));
    let ends = dots(d, var, to);
    let all = pieces(d, var);
    let near = |a: Pos, b: Pos| (a.0 - b.0).hypot(a.1 - b.1) < 1.;
    let mut path = vec![start];
    // (It joins just below a mark that is only of the loop's own end.)
    let lands = |a: Pos, end: Pos| (a.0 - end.0).abs() < 1. && (-1. ..14.).contains(&(a.1 - end.1));
    while !ends.iter().any(|&end| lands(*path.last().unwrap(), end)) {
        let here = *path.last().unwrap();
        let next: Vec<_> = all
            .iter()
            .filter(|(a, b, _)| near(*a, here) && b.1 > a.1)
            .collect();
        let &[(_, b, paint)] = next.as_slice() else {
            panic!(
                "{var}: {} lines go on from {here:?}, not to {ends:?}",
                next.len()
            )
        };
        assert_eq!(*paint, state, "{var} at {here:?}");
        path.push(*b);
    }
    // Two lines drawn as one would hide which path is which.
    for w in path.windows(2).filter(|w| w[0].0 == w[1].0) {
        for (a, b, _) in all.iter().filter(|(a, b, _)| a.0 == b.0 && *a != w[0]) {
            let shared = w[1].1.min(b.1) - w[0].1.max(a.1);
            assert!(
                shared < 2. || (a.0 - w[0].0).abs() >= 9.,
                "{var}: the route at x {} runs into the line at x {}",
                w[0].0,
                a.0
            );
        }
    }
}

#[test]
fn break_track_goes_to_the_end_of_the_loop() {
    inspect_turn(
        "for_break",
        r#"fn run(a: bool, mut v: Box<[String]>) {
    for x in &mut *v {
        if a {
            x.truncate(1);
            break;
        }
        x.truncate(1);
    }
    drop(v);
}
"#,
        |d| routed(d, "v", 5, 8, "full_privilege"),
    );
}

#[test]
fn break_track_leaves_only_the_loop_it_names() {
    inspect_turn(
        "inner_loop",
        r#"fn nested(mut v: Vec<String>, rows: &[Vec<u8>]) {
    for row in rows {
        for x in &mut v {
            if row.len() > 2 {
                x.push('!');
                break;
            }
            x.push('?');
        }
        println!("{}", v.len());
    }
    drop(v);
}
"#,
        |d| routed(d, "v", 6, 9, "full_privilege"),
    );
    inspect_turn(
        "outer_loop",
        r#"fn labeled(mut v: Vec<String>, rows: &[Vec<u8>], stop: u8) {
    'outer: for row in rows {
        for n in row {
            if *n == stop {
                v.push(String::from("stop"));
                break 'outer;
            }
            v.push(String::from("go"));
        }
        v.clear();
    }
    drop(v);
}
"#,
        |d| routed(d, "v", 6, 11, "full_privilege"),
    );
}

#[test]
fn break_track_stays_clear_of_the_other_match_arms() {
    inspect_turn(
        "match_break",
        r#"fn match_arm(mut v: Vec<String>, tags: &[u8]) {
    for t in tags {
        match t {
            0 => v.push(String::from("zero")),
            1 => {
                v.clear();
                break;
            }
            _ => v.push(String::from("more")),
        }
    }
    drop(v);
}
"#,
        |d| routed(d, "v", 7, 11, "full_privilege"),
    );
}

#[test]
fn break_track_two_exits_keep_their_own_lines() {
    inspect_turn(
        "two_exits",
        r#"fn two_forks(mut v: Vec<String>, a: bool) {
    for x in &mut v {
        if a {
            x.push('1');
            break;
        }
        if x.is_empty() {
            x.push('2');
            break;
        }
        x.push('3');
    }
    drop(v);
}
"#,
        |d| {
            routed(d, "v", 5, 12, "full_privilege");
            routed(d, "v", 9, 12, "full_privilege");
        },
    );
}

// The loan made on the way out is this path's alone until the join.
#[test]
fn break_track_carries_its_own_state_to_the_join() {
    inspect_turn(
        "block_exit",
        r#"pub fn join_after_break(mut a: String, take_borrow: bool) {
    let mut q = None;
    'outer: {
        if take_borrow {
            q = Some(&a);
            break 'outer;
        }
        {
            a.clear();
        }
    }
    std::hint::black_box(q);
    a.clear();
}
"#,
        |d| routed(d, "a", 6, 11, "partial_privilege"),
    );
}

// Only the `break` reaches L13. t was given away before it.
#[test]
fn break_track_when_the_other_path_returns() {
    inspect_turn(
        "only_break_goes_on",
        r#"fn moved(flags: &[bool]) {
    let mut s = Some(String::from("a"));
    let t = String::from("b");
    loop {
        if flags.len() > 3 {
            drop(t);
            break;
        }
        s = None;
        println!("{:?} {}", s, t);
        return;
    }
    println!("{:?}", s);
}
"#,
        |d| {
            routed(d, "s", 7, 12, "full_privilege");
            assert!(dots(d, "t", 7).is_empty());
            assert!(!d.descendants().any(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|k| k.starts_with("t@L7:"))
            }));
        },
    );
}

// An earlier `if` whose paths all leave doesn't hide the second exit.
#[test]
fn break_track_after_an_arm_that_always_leaves() {
    inspect_turn(
        "second_exit",
        r#"fn inner(a: bool, b: bool) -> usize {
    let s = String::from("hi");
    let mut n = 0;
    loop {
        n += s.len();
        if a {
            println!("{}", s);
            if b {
                println!("b");
                break;
            } else {
                break;
            }
        }
        if n > 9 {
            println!("{}", s);
            break;
        }
    }
    drop(s);
    n
}
"#,
        |d| routed(d, "s", 17, 19, "full_privilege"),
    );
}

#[test]
fn break_track_from_a_guarded_arm() {
    inspect_turn(
        "guard_break",
        r#"pub fn f(v: Vec<Option<String>>, mut a: String) -> String {
    'outer: for t in v {
        match t {
            Some(x) if {
                if x.is_empty() {
                    continue 'outer;
                }
                x == a
            } => break,
            Some(y) => a = y,
            None => return a,
        }
    }
    a
}
"#,
        |d| {
            routed(d, "a", 9, 13, "full_privilege");
            // The loop's own iterator is dropped by the `break`.
            assert!(!d.descendants().any(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|k| k.starts_with("(temporary)") && k.contains("break_jump"))
            }));
        },
    );
}

// The same two loops, but for the last line. Nothing after the first one
// reads k, but k still holds its value there, as its line past the loop says.
#[test]
fn break_track_for_a_value_used_later_or_not() {
    for (name, last) in [("k_unused", "\"done\""), ("k_read", "\"{}\", k")] {
        let src = format!(
            r#"fn count(n: i32) {{
    let k = 3;
    for i in 0..n {{
        if i > 2 {{
            println!("{{}}", k);
            break;
        }}
        println!("{{}}", i);
    }}
    println!({last});
}}
"#
        );
        inspect_turn(name, &src, |d| routed(d, "k", 6, 9, "full_privilege"));
    }
}

// Out of two loops: the array is held until the end of the function.
#[test]
fn break_track_of_an_array_only_the_loop_reads() {
    inspect_turn(
        "grid",
        r#"fn main() {
    let grid = [["a", "b"], ["c", "x"]];
    let mut found = None;
    'search: for (r, row) in grid.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if *cell == "x" {
                found = Some((r, c));
                break 'search;
            }
        }
        println!("row {r} done");
    }
    if let Some((r, c)) = found {
        println!("{r} {c}");
    }
}
"#,
        |d| routed(d, "grid", 8, 12, "full_privilege"),
    );
}

// The pass a `continue` ends goes round where the others do.
#[test]
fn continue_track_goes_to_the_end_of_the_pass() {
    inspect_turn(
        "taken",
        r#"use std::mem;

fn collect_steps(mut buf: String) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..3 {
        buf.push('x');
        if i == 1 {
            out.push(mem::take(&mut buf));
            continue;
        }
        buf.push('y');
    }
    out.push(buf);
    out
}
"#,
        |d| routed(d, "buf", 9, 12, "full_privilege"),
    );
}

// It goes round the loop it names, not the one it is written in.
#[test]
fn continue_track_goes_round_the_loop_it_names() {
    inspect_turn(
        "outer_round",
        r#"fn rows(mut v: Vec<String>, rows: &[Vec<u8>]) {
    'rows: for row in rows {
        for n in row {
            if *n == 0 {
                v.push(String::from("zero"));
                continue 'rows;
            }
            println!("{}", n);
        }
        println!("row done");
    }
    println!("{}", v.len());
}
"#,
        |d| routed(d, "v", 6, 11, "full_privilege"),
    );
}

// A path that stops keeps its bar: nothing takes the value on.
#[test]
fn break_track_not_where_the_path_stops() {
    inspect_turn(
        "stops",
        r#"fn demo(n: u8) -> String {
    let value = match n {
        0 => String::from("even"),
        1 => String::from("odd"),
        _ => panic!("no value"),
    };
    value
}
"#,
        |d| assert!(bar(d, "value", 5)),
    );
}

// The payload goes on as the block's value. What it left of opt doesn't.
#[test]
fn break_track_not_for_the_rest_of_a_moved_value() {
    inspect_turn(
        "payload_exit",
        r#"fn unwrap_label(opt: Option<String>) -> String {
    'blk: {
        if let Some(s) = opt {
            break 'blk s;
        }
        panic!("missing");
    }
}
"#,
        |d| assert!(bar(d, "opt", 4)),
    );
}

// Both arms leave the loop, so no path passes between them.
#[test]
fn break_track_is_the_only_way_past_a_fork_that_always_leaves() {
    inspect_turn(
        "all_leave",
        r#"fn all_leave(first: bool) {
    let value = String::from("v");
    loop {
        if first {
            println!("{}", value);
            break;
        } else {
            println!("no {}", value);
            break;
        }
    }
    println!("{}", value);
}
"#,
        |d| {
            routed(d, "value", 6, 11, "full_privilege");
            routed(d, "value", 9, 11, "full_privilege");
            let fork = decision_point(d, "value@L4:dot:branch");
            let join = dots(d, "value", 11)[0];
            assert!(
                !pieces(d, "value").iter().any(|(a, b, _)| a.0 == fork.0
                    && b.0 == fork.0
                    && a.1 < join.1 - 1.
                    && b.1 > fork.1 + 1.),
                "a line runs where no path does"
            );
        },
    );
}

// Nothing reads k after the loop. But its line goes on to the end of its
// scope, and only the `break` gets there.
#[test]
fn break_track_leads_to_a_line_no_other_path_reaches() {
    inspect_turn(
        "only_way",
        r#"fn only_way(limit: usize) {
    let k = 3;
    let mut i = 0;
    loop {
        if i > limit {
            println!("{}", k);
            break;
        }
        println!("{} {}", i, k);
        i += 1;
    }
    println!("done");
}
"#,
        |d| routed(d, "k", 7, 11, "full_privilege"),
    );
    inspect_turn(
        "other_returns",
        r#"fn returns(limit: usize) {
    let k = 3;
    'b: {
        if limit > 2 {
            println!("{}", k);
            break 'b;
        }
        println!("no {}", k);
        return;
    }
    println!("done");
}
"#,
        |d| routed(d, "k", 6, 10, "full_privilege"),
    );
}

// c is dropped where the `break` leaves its block.
#[test]
fn break_track_not_for_a_value_of_the_block_itself() {
    inspect_turn(
        "inner_value",
        include_str!(
            "../../../../rustviz-plugin/tests/edition2024/progen_1968_6607_stored_borrow_before_closure_move.rs"
        ),
        |d| {
            assert!(!d.descendants().any(|n| {
                n.attribute("data-rv-id")
                    .is_some_and(|k| k.starts_with("c@") && k.contains("break_jump"))
            }));
        },
    );
}

#[test]
fn break_track_joins_below_the_end_of_the_loops_own_borrow() {
    inspect_turn(
        "own_borrow",
        r#"fn run(a: bool, mut v: Vec<String>) {
    for x in &mut v {
        if a {
            x.push('!');
            break;
        }
        std::hint::black_box(x);
    }
    drop(v);
}
"#,
        |d| {
            // `v` is free again at L4 on this path. The mark on L8 is of
            // the other one, where the loop runs out.
            let (free, end) = (dots(d, "v", 4)[0], dots(d, "v", 8)[0]);
            let next = dots(d, "v", 9)[0];
            let onto: Vec<f64> = pieces(d, "v")
                .iter()
                .filter(|(a, b, _)| {
                    (a.0 - free.0).abs() < 1. && (b.0 - end.0).abs() < 1. && b.0 != a.0
                })
                .map(|(_, b, _)| b.1)
                .filter(|&y| y > end.1 - 15.)
                .collect();
            assert_eq!(onto.len(), 1, "{onto:?}");
            assert!(end.1 + 6. < onto[0] && onto[0] < next.1 - 6., "{onto:?}");
        },
    );
}

// Past the `continue`, a is as writable as before it: no loan of `*a` is
// left on this arm. On the arm that skips it `cur` still borrows it.
#[test]
fn continue_track_keeps_the_stroke_of_a_mutable_reference() {
    inspect_turn(
        "writable_round",
        r#"fn scan(a: &mut String, b: &String) -> usize {
    let mut cur: &str = a.as_str();
    let mut total = 0;
    for i in 0..3 {
        total += cur.len();
        if i == 0 {
            cur = b.as_str();
            continue;
        }
    }
    a.push('!');
    total
}
"#,
        |d| {
            routed(d, "a", 8, 10, "full_privilege");
            let solid = |id: &str| {
                let side = d.descendants().find(|n| {
                    n.attribute("data-rv-id") == Some(&format!("a@{id}:branch_line:full_privilege/side1"))
                });
                side.unwrap().attribute("style").unwrap().contains("stroke:transparent")
            };
            assert!(solid("L6-8") && solid("L8-10"));
        },
    );
}

// Such an `else` runs no code of its own. Its way still leaves at the
// `continue`: the code after the `let` is another way's.
#[test]
fn continue_track_of_an_else_that_only_continues() {
    for (name, before) in [("bare", ""), ("prints", "println!(\"none\"); ")] {
        let src = format!(
            r#"fn moves(words: &[&str]) {{
    let mut kept = Vec::new();
    for word in words {{
        let name = word.to_string();
        let Some(letter) = word.chars().next() else {{
            {before}continue;
        }};
        kept.push((name, letter));
    }}
    println!("{{}}", kept.len());
}}
"#
        );
        inspect_turn(name, &src, |d| {
            routed(d, "kept", 6, 9, "full_privilege");
            assert!(!bar(d, "name", 6));
        });
    }
}

// The lane of the way that goes on reaches the brace itself.
#[test]
fn continue_track_where_the_arms_meet_on_the_brace() {
    inspect_turn(
        "brace_join",
        r#"fn main() {
    let pairs = vec![(Some(String::from("sun")), 3), (None, 5)];
    let mut kept = Vec::new();
    for pair in pairs {
        let (Some(word), size) = pair else {
            println!("no word");
            continue;
        };
        if size == 0 {
            println!("drop {word}");
            break;
        }
        kept.push(word);
    }
    println!("{kept:?}");
}
"#,
        |d| {
            routed(d, "kept", 7, 14, "full_privilege");
        },
    );
}

// Both `continue`s end `item` on the same way back. On the way from `None`
// it still has its value.
#[test]
fn continue_track_of_an_arm_that_shares_its_way_back() {
    inspect_turn(
        "shared_way_back",
        r#"fn long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => continue,
            Some(s) => s,
            None => continue,
        };
        out.push(s);
    }
    out
}
fn main() {
    println!("{:?}", long(vec![Some(String::from("abcd")), None]));
}
"#,
        |d| {
            routed(d, "out", 7, 10, "full_privilege");
            let exit = dots(d, "item", 7)[0];
            assert!(pieces(d, "item").iter().any(|(p, q, state)| {
                *state == "full_privilege" && p.0 == q.0 && p.1 > exit.1 && q.1 > p.1 + 40.
            }));
        },
    );
}
