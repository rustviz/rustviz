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
