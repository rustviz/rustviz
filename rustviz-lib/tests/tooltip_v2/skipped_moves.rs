//! `if a { break if b { x } else { y }; }` puts a test and the moves it
//! guards on one row, so on one dot. A `return` on a later row belongs to
//! the paths on which the test failed: its line leaves above that dot.
use super::*;
use roxmltree::Node;

type Point = (f64, f64);

fn num(n: Node<'_, '_>, key: &str) -> f64 {
    n.attribute(key).unwrap().parse().unwrap()
}

/// The dot of `var` on `row` with this event.
fn mark(d: &Document<'_>, var: &str, row: &str, event: &str) -> (String, Point) {
    let n = d
        .descendants()
        .find(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-var") == Some(var)
                && n.attribute("data-rv-line") == Some(row)
                && n.attribute("data-rv-event")
                    .is_some_and(|e| e.split([' ', '+']).any(|e| e == event))
        })
        .unwrap_or_else(|| panic!("no {event} dot of {var} on L{row}"));
    let c = n
        .descendants()
        .find(|n| n.has_tag_name("circle"))
        .unwrap();
    (
        n.attribute("data-hash").unwrap().into(),
        (num(c, "cx"), num(c, "cy")),
    )
}

/// Whether two rails of this column, solid or dashed, follow `a` to `b`.
fn rails(d: &Document<'_>, hash: &str, a: Point, b: Point, dashed: bool) -> bool {
    let near = |x: f64, y: f64, p: Point| (x - p.0).hypot(y - p.1) < 3.;
    d.descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.attribute("data-hash") == Some(hash)
                && n.attribute("class").is_some_and(|c| c.contains("hollow"))
                && n.attribute("style")
                    .is_some_and(|s| s.contains("stroke-dasharray: 4 4"))
                    == dashed
                && near(num(*n, "x1"), num(*n, "y1"), a)
                && near(num(*n, "x2"), num(*n, "y2"), b)
        })
        .count()
        == 2
}

fn draw(name: &str, source: &str, check: impl FnOnce(&Document<'_>)) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, source, true);
    let doc = Document::parse(&svg).unwrap();
    check(&doc);
    let records = audit["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

/// The value reaches the return's drop on its own lane, and the column
/// below the move no longer shows it as owned.
fn leaves_above(d: &Document<'_>, var: &str, row: &str, exit: &str) {
    let (hash, dot) = mark(d, var, row, "move");
    let (_, end) = mark(d, var, exit, "exit_path_drop");
    assert_ne!(dot.0, end.0);
    assert!(rails(d, &hash, (dot.0, dot.1 - 16.), (end.0, dot.1), false));
    assert!(rails(d, &hash, (end.0, dot.1), end, false));
    assert!(rails(d, &hash, dot, (dot.0, end.1), true));
    assert!(!rails(d, &hash, dot, (dot.0, end.1), false));
}

/// The return's path does pass the dot: its stub leaves on its own row.
fn leaves_below(d: &Document<'_>, var: &str, row: &str, event: &str, exit: &str) {
    let (hash, dot) = mark(d, var, row, event);
    let (_, end) = mark(d, var, exit, "exit_path_drop");
    assert_ne!(dot.0, end.0);
    assert!(rails(d, &hash, (dot.0, end.1 - 10.), end, false));
    assert!(!rails(d, &hash, (dot.0, dot.1 - 16.), (end.0, dot.1), false));
}

#[test]
fn return_leaves_above_both_moves() {
    draw(
        "skip_two_moves",
        r#"fn run(a: bool, b: bool, x: String, y: String) {
    let v = loop {
        if a { break if b { x } else { y }; }
        return;
    };
    drop(v);
}
"#,
        |d| {
            for var in ["x", "y"] {
                leaves_above(d, var, "3", "4");
            }
        },
    );
}

#[test]
fn return_leaves_above_moves_behind_two_tests() {
    draw(
        "skip_after_two_tests",
        r#"fn run(a: bool, b: bool, x: Result<String,String>, y: Result<String,String>) {
    let v = loop {
        if a && b { break if a || !b { x } else { y }; }
        return;
    };
    drop(v);
}
"#,
        |d| {
            for var in ["x", "y"] {
                leaves_above(d, var, "3", "4");
            }
        },
    );
}

// The test itself borrows x, and it runs before the return too. That
// borrow and the move share x's dot; the return passes the dot.
#[test]
fn return_after_a_borrow_on_the_dot_leaves_below_it() {
    draw(
        "borrow_then_move",
        r#"fn run(x: String, y: String, b: bool) {
    let v = loop {
        if x.len() > 1 { break if b { x } else { y }; }
        return;
    };
    drop(v);
}
"#,
        |d| {
            leaves_below(d, "x", "3", "static_lend", "4");
            leaves_above(d, "y", "3", "4");
        },
    );
}

#[test]
fn return_after_a_borrow_alone_leaves_below_it() {
    draw(
        "borrow_only",
        r#"fn run(x: String) {
    let n = loop {
        if x.len() > 1 { break 1; }
        return;
    };
    println!("{n} {x}");
}
"#,
        |d| leaves_below(d, "x", "3", "static_lend", "4"),
    );
}

/// The centre lines that this column draws from `a`, as the far ends.
/// A solid stroke has one line, a hollow one two rails beside its centre.
fn ways(d: &Document<'_>, hash: &str, a: Point) -> Vec<Point> {
    d.descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("data-hash") == Some(hash) && n.attribute("x1").is_some())
        .map(|n| ((num(n, "x1"), num(n, "y1")), (num(n, "x2"), num(n, "y2"))))
        .filter(|(p, q)| (p.0 - a.0).hypot(p.1 - a.1) < 3. && (p.0 - q.0).hypot(p.1 - q.1) > 5.)
        .map(|(_, q)| q)
        .collect()
}

/// Whether the column draws a stroke straight from `a` to `b`.
fn way(d: &Document<'_>, hash: &str, a: Point, b: Point) -> bool {
    ways(d, hash, a).iter().any(|q| (q.0 - b.0).hypot(q.1 - b.1) < 3.)
}

/// The circles inside the pointer target of this mark.
fn circles(d: &Document<'_>, var: &str, row: &str, event: &str) -> Vec<Point> {
    d.descendants()
        .find(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-var") == Some(var)
                && n.attribute("data-rv-line") == Some(row)
                && n.attribute("data-rv-event").is_some_and(|e| e.split(' ').any(|e| e == event))
        })
        .unwrap()
        .descendants()
        .filter(|n| n.has_tag_name("circle"))
        .map(|n| (num(n, "cx"), num(n, "cy")))
        .collect()
}

// Where the pattern matches, s takes the String. Where it fails, the
// return drops it. MIR has the move and the drop in the two targets of
// one switch, so the drop's end can't hang below the move.
#[test]
fn let_else_moves_or_drops_on_two_ends() {
    draw(
        "move_or_drop",
        r#"fn run(c: Option<i32>) {
    let t = (c, String::from("t"));
    let (Some(n), s) = t else { return };
    println!("{n} {s}");
}
"#,
        |d| {
            let (hash, dot) = mark(d, "t.1", "3", "move");
            let [moved, dropped] = circles(d, "t.1", "3", "move")[..] else {
                panic!("the drop has no end of its own")
            };
            assert_eq!(moved, dot);
            assert!(way(d, &hash, (dot.0, dot.1 - 16.), dropped));
            assert!(ways(d, &hash, dot).is_empty());
        },
    );
}

// `x?` can fail before y moves. This dot has no drop notch and states each
// condition; it keeps its one circle.
#[test]
fn a_question_mark_beside_a_move_keeps_one_dot() {
    draw(
        "try_pair",
        r#"fn run(x: Option<i32>, y: Option<String>) -> Option<(i32, String)> {
    let p = (x?, y?);
    Some(p)
}
"#,
        |d| assert_eq!(circles(d, "y", "2", "move").len(), 1),
    );
}

// Only `n > 1` leads to the new borrow. The path that skips the body from
// there never ends the old one, and `n > 5` can still fail after it.
#[test]
fn a_store_in_the_condition_is_skipped_above_its_dot() {
    draw(
        "store_in_condition",
        r#"fn run(n: i32) {
    let s = String::from("s");
    let mut r = &s;
    println!("{r}");
    if n > 1 && { r = &s; n > 5 } {
        println!("{r}");
    }
    println!("{r}");
}
"#,
        |d| {
            for (var, end, new) in [("r", "static_die", "acquire"), ("s", "static_reacquire", "static_lend")] {
                let (hash, dot) = mark(d, var, "5", end);
                let (_, stored) = mark(d, var, "5", new);
                assert!(stored.0 < dot.0);
                let above = ways(d, &hash, (dot.0, dot.1 - 16.));
                let lane = above.iter().find(|q| q.0 > dot.0 + 10.).copied();
                let lane = lane.unwrap_or_else(|| panic!("{var} is not skipped above its dot"));
                assert!(ways(d, &hash, dot).iter().all(|q| q.0 < dot.0 + 10.));
                // One way over, in one piece or two (solid, then dashed).
                let over = ways(d, &hash, stored).into_iter().filter(|q| q.0 > stored.0 + 10. && q.1 > stored.1);
                let over = over.collect::<Vec<_>>();
                let first = *over.first().unwrap_or_else(|| panic!("{var} has no way over"));
                assert!(over.iter().all(|q| (q.0 - first.0).hypot(q.1 - first.1) < 4.), "{var}: {over:?}");
                let arrives = |q: &Point| (q.0 - lane.0).abs() < 4.;
                assert!(arrives(&first) || ways(d, &hash, first).iter().any(arrives), "{var}");
            }
        },
    );
}

// Both arms follow this read of r.
#[test]
fn a_read_in_the_condition_forks_at_its_dot() {
    draw(
        "read_in_condition",
        r#"fn run(n: i32) {
    let s = String::from("s");
    let r = &s;
    if r.len() > 1 && n > 5 {
        println!("{r}");
    }
    println!("{r}");
}
"#,
        |d| {
            let (hash, dot) = mark(d, "r", "4", "branch");
            assert!(ways(d, &hash, dot).iter().any(|q| q.0 > dot.0 + 10.));
            assert!(ways(d, &hash, (dot.0, dot.1 - 16.)).iter().all(|q| (q.0 - dot.0).abs() < 3.));
        },
    );
}

// "hi" ends the borrow of s where it matches. Otherwise "ab" is tested,
// and the borrow ends after that test. Both patterns enter the same arm, on
// one row: the arm leaves the line once.
#[test]
fn two_patterns_of_an_arm_share_one_way_in() {
    draw(
        "two_patterns",
        r#"fn run(s: String) {
    match s.as_str() {
        "hi" | "ab" => {}
        _ => {}
    }
}
"#,
        |d| {
            let (hash, dot) = mark(d, "s", "3", "static_reacquire");
            let (_, first) = mark(d, "s", "3", "conditional_release");
            assert!(way(d, &hash, dot, first));
            assert!(!way(d, &hash, (dot.0, dot.1 - 16.), first));
            assert!(!way(d, &hash, dot, (first.0, first.1 + 16.)));
        },
    );
}

// The `?` returns before the store: that path drops the old value only.
#[test]
fn a_failed_question_mark_leaves_above_the_store() {
    draw(
        "try_store",
        r#"fn next() -> Option<String> { None }
fn run() -> Option<()> {
    let mut t = String::from("t");
    t = next()?;
    println!("{t}");
    Some(())
}
"#,
        |d| {
            let (hash, dot) = mark(d, "t", "4", "acquire");
            let end = (dot.0 - 25., dot.1 + 10.);
            assert!(way(d, &hash, (dot.0, dot.1 - 16.), end));
            assert!(!way(d, &hash, dot, end));
        },
    );
}

// The return follows the read that its test makes.
#[test]
fn a_return_after_the_fork_s_read_leaves_from_its_dot() {
    draw(
        "read_then_return",
        r#"fn run(s: String) {
    if s.len() > 1 { return; }
    println!("{s}");
}
"#,
        |d| {
            let (hash, dot) = mark(d, "s", "2", "static_lend");
            assert!(ways(d, &hash, (dot.0, dot.1 - 16.)).iter().all(|q| (q.0 - dot.0).abs() < 3.));
        },
    );
}

// The fork's dot and the arm's mark both carry the move into `take`.
#[test]
fn a_move_in_the_condition_stays_behind_the_fork() {
    draw(
        "move_in_condition",
        r#"fn take(s: String) -> bool { s.len() > 3 }
fn main() {
    let b = Box::new(String::from("a"));
    let y = Some(1);
    if let Some(_n) = y && take(*b) {
        println!("long");
    } else {
        println!("short or none");
    }
}
"#,
        |d| {
            let (hash, moved) = mark(d, "b", "5", "move");
            let (_, dot) = mark(d, "b", "5", "branch");
            assert!(way(d, &hash, dot, moved));
        },
    );
}

// The return's drop of s has its end mark beside the last arm. The arm's
// way to the join stays clear of that mark.
#[test]
fn an_arm_turns_below_the_end_of_an_exit() {
    draw(
        "exit_beside_the_join",
        r#"fn next(s: String) -> Option<String> { Some(s) }
fn run(a: bool, b: bool, s: String, t: String) -> Option<()> {
    if a {
        println!("{s}");
    } else if b {
        println!("a");
    } else {
        let u = next(t)?;
    }
    println!("{s}");
    Some(())
}
"#,
        |d| {
            let n = d
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-label") == Some("s")
                        && n.attribute("data-rv-line") == Some("8")
                        && n.attribute("data-rv-event") == Some("owner_go_out_of_scope")
                })
                .unwrap();
            let c = n.descendants().find(|n| n.has_tag_name("circle")).unwrap();
            let end = (num(c, "cx"), num(c, "cy"));
            let mut nearest = f64::MAX;
            for l in d.descendants().filter(|l| {
                l.has_tag_name("line") && l.attribute("data-hash") == n.attribute("data-hash") && l.attribute("x1").is_some()
            }) {
                let (a, b) = ((num(l, "x1"), num(l, "y1")), (num(l, "x2"), num(l, "y2")));
                // The exit's own stub ends at the mark.
                if [a, b].iter().any(|p| (p.0 - end.0).hypot(p.1 - end.1) < 3.) {
                    continue;
                }
                let (x, y) = (b.0 - a.0, b.1 - a.1);
                let t = (((end.0 - a.0) * x + (end.1 - a.1) * y) / (x * x + y * y).max(0.01)).clamp(0., 1.);
                nearest = nearest.min((a.0 + x * t - end.0).hypot(a.1 + y * t - end.1));
            }
            assert!(nearest > 7., "a stroke of s passes {nearest:.1} px from the exit's end");
        },
    );
}


/// Whether the column goes straight on past `y` at `x`, without a break there.
fn goes_on(d: &Document<'_>, hash: &str, x: f64, y: f64) -> bool {
    d.descendants().any(|n| {
        n.has_tag_name("line")
            && n.attribute("data-hash") == Some(hash)
            && n.attribute("x1").is_some()
            && (num(n, "x1") - x).abs() < 3.
            && (num(n, "x2") - x).abs() < 3.
            && num(n, "y1") <= y
            && num(n, "y2") > y
    })
}

/// The mark is off the line, on its own way out of it, and the line goes on.
fn beside(d: &Document<'_>, var: &str, row: &str, event: &str, last: (&str, &str)) {
    let (hash, dot) = mark(d, var, row, event);
    let (_, end) = mark(d, var, last.0, last.1);
    assert_ne!(dot.0, end.0, "{var} on L{row}");
    assert!(way(d, &hash, (end.0, dot.1 - 24.), dot));
    assert!(goes_on(d, &hash, end.0, dot.1));
}

// Where c is false, p.0 stays in p and is dropped at the end of the body.
#[test]
fn a_break_s_move_leaves_the_line_that_goes_on() {
    draw(
        "break_field",
        r#"fn run(c: bool) -> String {
    loop {
        let p = (String::from("a"), String::from("b"));
        if c { break p.0; }
    }
}
"#,
        |d| {
            beside(d, "p.0", "4", "exit_path_move", ("5", "owner_go_out_of_scope"));
            // The arrow to the caller starts at the mark, not on the line.
            let (_, dot) = mark(d, "p.0", "4", "exit_path_move");
            assert!(d.descendants().any(|n| {
                n.has_tag_name("polyline")
                    && n.attribute("points").is_some_and(|p| {
                        let mut p = p.split_whitespace().map(|v| v.parse::<f64>().unwrap());
                        let (x, y) = (p.next().unwrap(), p.next().unwrap());
                        (y - dot.1).abs() < 3. && x > dot.0 && x < dot.0 + 14.
                    })
            }));
        },
    );
}

// Each `break` value is moved on one path and dropped on the other. The
// two ends stand on the two sides of the line.
#[test]
fn a_break_s_move_and_drop_keep_two_ends() {
    draw(
        "break_either",
        r#"fn run(c: bool, d: bool) -> String {
    loop {
        let a = String::from("a");
        let b = String::from("b");
        if c { break if d { a } else { b }; }
    }
}
"#,
        |d| {
            for var in ["a", "b"] {
                beside(d, var, "5", "exit_path_move", ("6", "owner_go_out_of_scope"));
                let (hash, _) = mark(d, var, "5", "exit_path_move");
                let [moved, dropped] = circles(d, var, "5", "exit_path_move")[..] else {
                    panic!("{var} has one end")
                };
                let (_, end) = mark(d, var, "6", "owner_go_out_of_scope");
                assert!((moved.0 - end.0) * (dropped.0 - end.0) < 0.);
                assert!(way(d, &hash, (end.0, dropped.1 - 24.), dropped));
            }
        },
    );
}

// The last exit's drop lies on the line to the end of the scope.
#[test]
fn a_last_exit_s_drop_leaves_the_line_that_goes_on() {
    draw(
        "last_exit",
        r#"fn run(mut a: Option<String>, b: Option<String>) -> String {
    'outer: loop {
        let f = String::from("none");
        let Some(x) = a.take() else {
            break 'outer f;
        };
        let Some(y) = b else {
            break 'outer x;
        };
        break 'outer format!("{x}-{y}");
    }
}
"#,
        |d| {
            for (row, event) in [("5", "exit_path_move"), ("8", "exit_path_drop"), ("10", "exit_path_drop")] {
                let (hash, dot) = mark(d, "f", row, event);
                let (_, first) = mark(d, "f", "3", "acquire");
                assert_ne!(dot.0, first.0, "L{row}");
                assert!(way(d, &hash, (first.0, dot.1 - 24.), dot));
            }
        },
    );
}

// Nothing goes on below this move: the mark ends its arm.
#[test]
fn a_return_s_move_that_ends_its_arm_stays_on_it() {
    draw(
        "return_in_arm",
        r#"fn run(s: String, c: bool) -> String {
    if c {
        return s;
    }
    String::from("other")
}
"#,
        |d| {
            let (hash, dot) = mark(d, "s", "3", "exit_path_move");
            let (_, end) = mark(d, "s", "6", "owner_go_out_of_scope");
            assert_ne!(dot.0, end.0);
            assert!(!goes_on(d, &hash, dot.0, dot.1));
            assert!(!way(d, &hash, (end.0, dot.1 - 24.), dot));
        },
    );
}

// The rest of p drops behind the move, on the same way out: one notched
// mark. The other paths keep p on its line.
#[test]
fn a_move_and_the_drop_of_the_rest_share_a_mark() {
    draw(
        "move_then_rest",
        r#"fn run(p: (String, String), s: String, c: u8) -> String {
    match c {
        0 => { drop(p.0); return String::new(); }
        1 => return s,
        _ => {}
    }
    println!("on");
    p.1
}
"#,
        |d| {
            beside(d, "p", "3", "exit_path_move", ("8", "move"));
            assert_eq!(circles(d, "p", "3", "exit_path_move").len(), 1);
            assert!(d.descendants().any(|n| {
                n.attribute("data-rv-var") == Some("p")
                    && n.attribute("data-rv-line") == Some("3")
                    && n.descendants().any(|n| n.has_tag_name("polygon"))
            }));
        },
    );
}

// rc can still be written through on the way out: `rc.push('x'); break rc;`
// compiles. The way out is solid like the line. An owner without `mut`
// stays read-only, so its way out stays hollow.
#[test]
fn a_mutable_reference_s_way_out_is_solid() {
    for (name, value, solid) in [("break_mut", "&mut c", true), ("break_owned", "c", false)] {
        let source = format!(
            r#"fn run(go: bool) {{
    let mut c = String::from("c");
    let rc = {value};
    let r = loop {{
        if go {{ break rc; }}
    }};
    println!("{{}}", r);
}}
"#
        );
        draw(name, &source, |d| {
            let (hash, dot) = mark(d, "rc", "5", "exit_path_move");
            let stubs: Vec<_> = d
                .descendants()
                .filter(|n| {
                    n.attribute("data-rv-exit-stub").is_some()
                        && n.attribute("data-hash") == Some(hash.as_str())
                })
                .collect();
            let class = if solid { "solid" } else { "hollow" };
            assert_eq!(stubs.len(), if solid { 1 } else { 2 }, "{name}");
            for n in &stubs {
                assert_eq!(n.attribute("class"), Some(class));
                assert!((num(*n, "x2") - dot.0).hypot(num(*n, "y2") - dot.1) < 3.);
            }
            // The stretch it leaves has the same brush.
            assert!(d.descendants().any(|n| {
                n.has_tag_name("line")
                    && n.attribute("data-hash") == Some(hash.as_str())
                    && n.attribute("class").is_some_and(|c| c.split(' ').any(|c| c == class))
                    && n.attribute("data-rv-exit-stub").is_none()
                    && num(n, "y1") < dot.1 - 24.
                    && num(n, "y2") >= dot.1
            }));
        });
    }
}
