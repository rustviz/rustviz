//! A repeated value leaves the loop body by the latch. A terminal
//! move instead reaches the code after the loop, still moved out.
use super::*;
use roxmltree::Node;

fn coord(n: Node<'_, '_>, k: &str) -> f64 {
    n.attribute(k).unwrap().parse().unwrap()
}

fn phases(check: fn(&Document<'_>)) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "state",
        r#"enum Task {
    Open(String),
    Busy(String),
    Done(String),
}

fn drive(mut item: Task) -> String {
    loop {
        match item {
            Task::Open(mut s) => {
                s.push_str("->mid");
                item = Task::Busy(s);
            }
            Task::Busy(mut s) => {
                s.push_str("->fin");
                item = Task::Done(s);
            }
            Task::Done(s) => break s,
        }
    }
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    check(&tree);
}

fn phase_piece<'a, 'b>(doc: &'a Document<'b>, r: &str, state: &str) -> Node<'a, 'b> {
    doc.descendants()
        .find(|s| {
            s.has_tag_name("line")
                && s.attribute("data-rv-var") == Some("item")
                && s.attribute("data-rv-line") == Some(r)
                && s.attribute("data-rv-state") == Some(state)
                && s.attribute("data-rv-kind") == Some("line")
        })
        .expect("loop trunk")
}

#[test]
fn terminal_move_bypasses_the_repeated_value() {
    phases(|tree| {
        // Reading item just before either assignment and immediately
        // after the loop is E0382. The two repetitions reinitialize it.
        let latch = phase_piece(tree, "19", "full_privilege");
        let after = phase_piece(tree, "20", "full_privilege_uninit");
        let taken = tree
            .descendants()
            .find(|n| {
                n.has_tag_name("circle")
                    && n.attribute("data-rv-line") == Some("18")
                    && n.attribute("data-rv-var") == Some("item")
                    && n.attribute("data-rv-event") == Some("move")
            })
            .unwrap();
        let (x, y) = (coord(taken, "cx"), coord(taken, "cy"));
        let (parent, exit) = (coord(after, "x1"), coord(after, "y1"));
        assert!(x > parent, "terminal arm cannot share the repeating lane");
        assert_eq!(coord(latch, "y2"), exit);
        let legs = tree
            .descendants()
            .filter(|s| {
                s.has_tag_name("line")
                    && s.attribute("data-hash") == taken.attribute("data-hash")
                    && s.attribute("data-rv-leg")
                        .is_some_and(|g| g.ends_with(".2"))
            })
            .collect::<Vec<_>>();
        let owns = legs
            .iter()
            .find(|s| coord(**s, "x2") == x && coord(**s, "y2") == y)
            .expect("active approach");
        assert_eq!(owns.attribute("data-rv-state"), Some("full_privilege"));
        let mut current = (x, y);
        for _ in 0..legs.len() {
            if current == (parent, exit) {
                break;
            }
            let line = legs
                .iter()
                .find(|s| (coord(**s, "x1"), coord(**s, "y1")) == current)
                .expect("moved exit reaches the lower trunk");
            assert_eq!(
                line.attribute("data-rv-state"),
                Some("full_privilege_uninit")
            );
            assert!(
                !line.has_attribute("data-tooltip-text") && !line.has_attribute("data-rv-mark")
            );
            assert!(line
                .attribute("style")
                .is_some_and(|v| v.contains("pointer-events: none")));
            current = (coord(*line, "x2"), coord(*line, "y2"));
        }
        assert_eq!(current, (parent, exit));
    })
}

#[test]
fn reinitialized_arms_flow_to_the_latch() {
    phases(|tree| {
        let latch = phase_piece(tree, "19", "full_privilege");
        let goal = (coord(latch, "x1"), coord(latch, "y1"));
        for (row, index) in [("12", ".0"), ("16", ".1")] {
            let start = tree
                .descendants()
                .find(|n| {
                    n.has_tag_name("circle")
                        && n.attribute("data-rv-var") == Some("item")
                        && n.attribute("data-rv-line") == Some(row)
                })
                .unwrap();
            let mut current = (coord(start, "cx"), coord(start, "cy"));
            let lines = tree
                .descendants()
                .filter(|s| {
                    s.has_tag_name("line")
                        && s.attribute("data-hash") == start.attribute("data-hash")
                        && s.attribute("data-rv-leg")
                            .is_some_and(|leg| leg.ends_with(index))
                })
                .collect::<Vec<_>>();
            for _ in 0..lines.len() {
                if current == goal {
                    break;
                }
                let line = lines
                    .iter()
                    .find(|s| (coord(**s, "x1"), coord(**s, "y1")) == current)
                    .expect("reinitialized lane ends early");
                assert!(matches!(
                    line.attribute("data-rv-state"),
                    Some("full_privilege" | "full_privilege_gray")
                ));
                current = (coord(*line, "x2"), coord(*line, "y2"));
            }
            assert_eq!(current, goal);
        }
    })
}

fn conditional_break(src: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "loop_exit", src, false);
    let tree = Document::parse(&svg).unwrap();
    // Each of x and y is E0382 both before and after drop(v). The
    // early return is a separate path, where both are still readable.
    for name in ["x", "y"] {
        let boxes = tree
            .descendants()
            .filter(|node| node.has_tag_name("polygon"))
            .filter_map(|node| {
                let group = if node.has_attribute("data-rv-kind") {
                    node
                } else {
                    node.parent_element()?
                };
                if group.attribute("data-rv-var") != Some(name)
                    || group.attribute("data-rv-state") != Some("full_privilege_uninit")
                {
                    return None;
                }
                let pts = node
                    .attribute("points")?
                    .split_whitespace()
                    .map(|p| {
                        let (x, y) = p.split_once(',').unwrap();
                        (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap())
                    })
                    .collect::<Vec<_>>();
                let [a, b, c, d] = pts.as_slice() else {
                    return None;
                };
                (a.0 == b.0 && c.0 == d.0).then_some((
                    group.attribute("data-rv-line")?,
                    a.0 + c.0,
                    a.1,
                    b.1,
                ))
            })
            .collect::<Vec<_>>();
        let before = boxes
            .iter()
            .find(|s| s.0 == "4")
            .expect("lower side of split");
        let after = boxes.iter().find(|s| s.0 == "6").expect("exit stroke");
        assert_eq!(
            (before.1, before.3),
            (after.1, after.2),
            "break landing misses {name}"
        );
    }
}

#[test]
fn short_circuit_break_carries_both_move_possibilities() {
    conditional_break(
        r#"fn run(a: bool, b: bool, x: Vec<u8>, y: Vec<u8>) {
    let v = loop {
        if a && b { break if a || !b { x } else { y }; }
        return;
    };
    drop(v);
}
"#,
    );
}

#[test]
fn conditional_string_break_reaches_the_next_statement() {
    conditional_break(
        r#"fn run(a: bool, b: bool, x: String, y: String) {
    let v = loop {
        if a && b { break if a != b { x } else { y }; }
        return;
    };
    drop(v);
}
"#,
    );
}
