//! A fallback binding is conditional even when its own pattern needs no test.
//! Its dot must be on the incoming arm. Its arrows leave that same dot.
use super::*;
use roxmltree::Node;

fn coord(n: Node<'_, '_>, key: &str) -> f64 {
    n.attribute(key).unwrap().parse().unwrap()
}

fn binding(svg: &str, name: &str, row: usize, arm: usize, arrows: &[&str], handoff: bool) {
    let tree = Document::parse(svg).unwrap();
    let row = row.to_string();
    let column = |n: &Node<'_, '_>| n.attribute("data-rv-var") == Some(name);
    let on_row = |n: &Node<'_, '_>| n.attribute("data-rv-line") == Some(&row);
    let mut found = tree
        .descendants()
        .filter(column)
        .filter(on_row)
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-event").is_some_and(|ev| {
                    ev.split_whitespace()
                        .any(|k| matches!(k, "move" | "duplicate"))
                })
        });
    let dot = found.next().unwrap();
    assert!(found.next().is_none());
    let glyph = dot
        .descendants()
        .find(|n| n.has_tag_name("circle"))
        .unwrap();
    let (x, y) = (coord(glyph, "cx"), coord(glyph, "cy"));
    let incoming: Vec<_> = tree
        .descendants()
        .filter(column)
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("branch_line")
                && n.attribute("data-rv-leg")
                    .is_some_and(|s| s.ends_with(&format!(".{arm}")))
                && n.has_tag_name("line")
                && coord(*n, "y2") == y
                && coord(*n, "y1") < y
                && coord(*n, "x1") == coord(*n, "x2")
                && (coord(*n, "x2") - x).abs() < coord(glyph, "r")
        })
        .collect();
    assert_eq!(
        incoming.len(),
        2,
        "{name} on L{row} must meet both sides of its own arm"
    );
    assert_eq!(coord(incoming[0], "x2") + coord(incoming[1], "x2"), 2.0 * x);
    for side in incoming {
        assert_eq!(side.attribute("data-rv-state"), Some("full_privilege"));
        if handoff {
            let release = tree
                .descendants()
                .filter(column)
                .find(|n| {
                    n.attribute("data-rv-event") == Some("static_reacquire")
                        && n.attribute("cx") == glyph.attribute("cx")
                })
                .unwrap();
            assert_eq!(coord(side, "y1"), coord(release, "cy"));
            assert!(side
                .attribute("style")
                .unwrap()
                .contains("pointer-events: none"));
            for key in ["data-rv-mark", "data-tooltip-text", "data-tooltip-brief"] {
                assert!(!side.has_attribute(key), "{key} on paint-only continuation");
            }
            assert!(!tree
                .descendants()
                .filter(column)
                .any(|n| n.has_tag_name("polygon")
                    && n.attribute("data-rv-leg") == side.attribute("data-rv-leg")
                    && n.attribute("data-rv-line-end") == Some(&row)
                    && n.attribute("data-rv-line") == release.attribute("data-rv-line")));
        }
    }
    for dest in arrows {
        let arrow = tree
            .descendants()
            .filter(column)
            .filter(on_row)
            .find(|n| {
                n.attribute("data-rv-kind") == Some("arrow")
                    && n.attribute("data-rv-to") == Some(*dest)
            })
            .unwrap();
        let path = arrow
            .descendants()
            .find_map(|n| n.attribute("points").or_else(|| n.attribute("d")))
            .unwrap();
        let mut xy = path
            .trim_start_matches('M')
            .split_whitespace()
            .map(|v| v.parse::<f64>().unwrap());
        let distance = (xy.next().unwrap() - x).hypot(xy.next().unwrap() - y);
        assert!(
            (distance - coord(glyph, "r") - 0.25).abs() < 1e-5,
            "arrow {name} to {dest} starts {distance}px from the dot"
        );
    }
}

// Compare the centre of a route to its ports. A hollow route has
// two parallel lines, 1.75 pixels on either side of the centre.
fn continuation_line(n: Node<'_, '_>, from: (f64, f64), to: (f64, f64), dashed: bool) -> bool {
    let near = |x: &str, y: &str, p: (f64, f64)| (coord(n, x) - p.0).hypot(coord(n, y) - p.1) < 1.9;
    n.has_tag_name("line")
        && n.attribute("x1").is_some()
        && near("x1", "y1", from)
        && near("x2", "y2", to)
        && n.attribute("style").is_some_and(|v| {
            v.contains("pointer-events: none") && v.contains("stroke-dasharray: 4 4") == dashed
        })
        && n.attribute("data-rv-id").is_none()
}
fn continuation_point(n: Node<'_, '_>) -> (f64, f64) {
    let c = n.descendants().find(|c| c.has_tag_name("circle")).unwrap();
    (coord(c, "cx"), coord(c, "cy"))
}

#[test]
fn continuation_partial_nested_merges() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "nested_merges",
        r#"struct Pair {
    a: String,
    b: String,
}

fn else_if(p: Pair, c: bool, d: bool) {
    let s2 = p.b;
    if c {
        drop(p.a);
    } else if d {
        drop(p.a);
    }
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    for name in ["p", "p.a"] {
        let mut joins: Vec<_> = tree
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-var") == Some(name)
                    && n.attribute("data-rv-event") == Some("branch_join")
            })
            .map(continuation_point)
            .collect();
        joins.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(joins.len(), 2);
        assert!(
            tree.descendants()
                .any(|n| continuation_line(n, joins[0], joins[1], true)),
            "unconnected joins for {name}"
        );
    }
}

#[test]
fn continuation_success_path_and_delayed_receipt() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "continue_clone",
        r#"fn f(c: bool, k: u8, s: String) {
    let result = if c {
        match k {
            0 => 'pick: {
                if s.is_empty() { break 'pick s; }
                s.clone()
            },
            1 => return,
            2 => return,
            _ => s,
        }
    } else {
        String::new()
    };
    drop(result);
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    let point = |v: &str, row: &str| {
        continuation_point(
            tree.descendants()
                .find(|n| {
                    n.attribute("data-rv-var") == Some(v)
                        && n.attribute("data-rv-line") == Some(row)
                        && n.attribute("data-rv-kind") == Some("dot")
                })
                .unwrap(),
        )
    };
    let (x, _) = point("s", "6");
    let inner = point("s", "11");
    let stem = point("result", "5");
    // The clone cannot also execute the L5 break. Its receipt enters the
    // waiting stem of their arm on two dashed rails below its dot. The L10
    // arm waits on a lane of its own: the arms that return meet none of it.
    assert_ne!(point("result", "10").0, stem.0);
    for value in ["result@L5:dot:staged_init", "result@L10:dot:staged_init"] {
        assert!(arm_lanes::leads(&tree, value, "result@L11:dot:branch_join"));
    }
    for row in ["6"] {
        let staged = point("result", row);
        let key = format!("result@L{row}:dot:staged_init");
        let receipt = tree
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(key.as_str()))
            .unwrap();
        assert_eq!((stem.0 - staged.0).abs(), 18.);
        let joins = tree
            .descendants()
            .filter(|n| {
                if !n.has_tag_name("line")
                    || n.attribute("data-hash") != receipt.attribute("data-hash")
                    || n.attribute("class") != Some("hollow")
                    || n.has_attribute("data-rv-id")
                    || !n.attribute("style").is_some_and(|s| {
                        s.contains("pointer-events: none") && s.contains("stroke-dasharray: 4 4")
                    })
                {
                    return false;
                }
                let (x, y) = (coord(*n, "x1"), coord(*n, "y1"));
                let (u, v) = (coord(*n, "x2"), coord(*n, "y2"));
                (4.0..5.4).contains(&(x - staged.0).hypot(y - staged.1))
                    && staged.1 < y
                    && y < v
                    && v < staged.1 + 19.
                    && (u - stem.0).abs() == 1.75
                    && (u - stem.0) * (staged.0 - stem.0) > 0.
            })
            .count();
        assert_eq!(joins, 2);
    }
    // A miter extends one side of the bend and shortens the other.
    // Check their common centre at both ends of the clone approach. (The
    // break moved s, so past the block only some ways still hold it.)
    let approach: Vec<_> = tree
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.attribute("class").is_some_and(|c| c.starts_with("hollow"))
                && n.attribute("style").is_some_and(|s| {
                    s.contains("stroke-dasharray: 4 4;")
                })
                && (coord(*n, "x2") - inner.0).hypot(coord(*n, "y2") - inner.1) < 1.8
        })
        .collect();
    assert_eq!(approach.len(), 2);
    let mid = |key: &str| (coord(approach[0], key) + coord(approach[1], key)) / 2.0;
    assert!((mid("x1") - x).hypot(mid("y1") - (inner.1 - 10.0)) < 1e-6);
    assert!((mid("x2") - inner.0).hypot(mid("y2") - inner.1) < 1e-6);
    for (from, to) in [
        ("s@L11:dot:branch_join", "s@L14:dot:branch_join"),
        ("result@L11:dot:branch_join", "result@L14:dot:acquire+owner_go_out_of_scope+branch_join"),
    ] {
        assert!(arm_lanes::leads(&tree, from, to), "{from} doesn't reach {to}");
    }
}

#[test]
fn continuation_conditional_first_assignment() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "conditional_first",
        r#"fn three_arms(c: bool, k: u8) {
    let mut x;
    if c {
        x = String::new();
    }
    match k {
        0 => x = String::new(),
        1 => {
            x = String::new();
            drop(x);
        }
        _ => {}
    }
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    let first = |event: &str| {
        continuation_point(
            tree.descendants()
                .find(|n| {
                    n.attribute("data-rv-var") == Some("x")
                        && n.attribute("data-rv-event") == Some(event)
                })
                .unwrap(),
        )
    };
    let fork = first("branch");
    let receipt = first("acquire");
    assert!(tree.descendants().any(|n| continuation_line(
        n,
        fork,
        (receipt.0, fork.1 + 10.0),
        true
    )));
    assert!(tree.descendants().any(|n| continuation_line(
        n,
        (receipt.0, fork.1 + 10.0),
        receipt,
        true
    )));
}

#[test]
fn continuation_alternative_payload() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "alt_payload",
        r#"struct P { n: String }
fn main() {
    let t = (Some(P { n: String::from("a") }), Some(P { n: String::from("b") }));
    if let (Some(x), _) | (_, Some(x)) = t {
        println!("{}", x.n);
    }
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    let dot = |event: &str| {
        continuation_point(
            tree.descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-var") == Some("t.0")
                        && n.attribute("data-rv-event") == Some(event)
                        && n.attribute("data-rv-mark")
                            .is_some_and(|s| !s.contains(";g=;"))
                })
                .unwrap(),
        )
    };
    assert!(tree.descendants().any(|n| continuation_line(
        n,
        dot("move"),
        dot("branch_join"),
        true
    )));
}

#[test]
fn continuation_skip_starts_at_jump() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "skip_starts",
        r#"
struct Step(usize);
impl Drop for Step {
    fn drop(&mut self) {}
}

fn sum_valid(items: Vec<Option<String>>) -> usize {
    let mut total = 0;
    for (i, item) in items.into_iter().enumerate() {
        let _step = Step(i);
        let Some(s) = item else {
            continue;
        };
        total += s.len();
    }
    total
}

fn main() {
    let _ = sum_valid(vec![None, Some(String::from("ok"))]);
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    for var in ["item", "_step"] {
        assert!(
            tree.descendants()
                .any(|n| n.attribute("data-rv-var") == Some(var)
                    && n.attribute("data-rv-state") == Some("full_privilege")
                    && n.attribute("data-rv-line") == Some("11")
                    && n.attribute("data-rv-line-end") == Some("12")
                    && n.has_tag_name("line")
                    && coord(n, "x1") == coord(n, "x2")
                    && coord(n, "y2") > coord(n, "y1")
                    && n.attribute("data-tooltip-text").is_some()),
            "no live approach to continue for {var}"
        );
    }
}

#[test]
fn continuation_aggregate_receipt_precedes_dispatch() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "temporary_field",
        r#"struct Record { left: Option<String>, right: String }
fn make() -> String { "fresh".to_owned() }
fn record() -> Record { Record { left: Some(make()), right: make() } }
fn main() {
    let x = Some(make());
    if let Record { left: Some(a), .. } = (Record { left: x, right: make() }) {
        drop(a);
    }
    let y = Some(make());
    match (y, record().right) {
        (Some(b), _) => drop(b),
        (None, c) => drop(c),
    }
    let z = Some(make());
    let (Some(d), _) = (z, make()) else { return };
    drop(d);
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    let arrow = tree
        .descendants()
        .find(|n| {
            n.attribute("data-rv-kind") == Some("arrow") && n.attribute("data-rv-var") == Some("y")
        })
        .unwrap();
    let site = arrow.attribute("data-rv-to-site").unwrap();
    assert!(tree
        .descendants()
        .any(|n| n.attribute("data-rv-kind") == Some("dot")
            && n.attribute("data-rv-var") == arrow.attribute("data-rv-to")
            && n.attribute("data-rv-line") == arrow.attribute("data-rv-line")
            && n.attribute("data-rv-event")
                .is_some_and(|s| s.contains("acquire"))
            && n.attribute("data-rv-site")
                .is_some_and(|s| s.split_whitespace().any(|k| k == site))));
}

#[test]
fn continuation_try_success_is_not_a_second_invocation() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "try_invocation",
        r#"fn staged_borrow(arg: Option<u32>) -> Option<()> {
    let mut sum = 0;
    let mut f = |n| { sum += n; };
    f(arg?);
    Some(())
}
fn last_char(text: &str) -> Option<char> {
    text.lines().next()?.chars().last()
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    let mut calls = tree
        .descendants()
        .filter(|n| n.attribute("data-rv-kind") == Some("fn"));
    assert!(calls
        .clone()
        .any(|n| n.attribute("data-rv-var") == Some("chars")
            && n.attribute("data-tooltip-text").is_some()));
    assert!(!calls.any(|n| n.attribute("data-rv-var") == Some("branch")
        && n.attribute("data-tooltip-text").is_none()));
}

#[test]
fn range_fallback_consumes_enum_on_its_own_arm() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "range_enum",
        r#"enum Score { Points(u32, String), Forfeit }
fn classify(score: Score, bonus: bool) -> String {
    match score {
        Score::Points(p, tag) if bonus && p >= 50 => tag,
        Score::Points(50..=100, tag) => tag,
        Score::Points(_, tag) => tag,
        Score::Forfeit => String::from("none"),
    }
}
"#,
        false,
    );
    binding(&svg, "score", 6, 2, &["tag"], false);
}

// The ? leaves after the pattern takes the payload. On this arm the
// owner cannot be used whole, including when a guard made the move
// conditional. Check the visible rails as well as the hidden hit area.
fn check_moved_exit(name: &str, src: &str, key: &str, conditional: bool, same_row: bool) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, src, true);
    let doc = Document::parse(&svg).unwrap();
    let tip = format!("{key}:branch_line:full_privilege_uninit");
    let mark = review_paths::at(&doc, &tip);
    let site = mark.attribute("data-rv-to-site").unwrap();
    assert_eq!(mark.attribute("data-rv-incoming"), Some("true"));
    let var = key.split('@').next().unwrap();
    for side in ["side1", "side2"] {
        let line = review_paths::at(&doc, &format!("{tip}/{side}"));
        assert!(line
            .attribute("style")
            .unwrap()
            .contains("stroke-dasharray: 4 4;"));
        assert_eq!(line.attribute("data-rv-to-site"), Some(site));
        if same_row {
            // A let chain takes the payload between the two shoulders.
            let approach =
                review_paths::at(&doc, &format!("{key}:branch_line:full_privilege/{side}"));
            assert!(approach
                .attribute("style")
                .unwrap()
                .contains("stroke-dasharray: none;"));
            assert_ne!(
                approach.attribute("data-rv-leg"),
                mark.attribute("data-rv-leg")
            );
        }
    }
    assert!(doc
        .descendants()
        .any(|n| n.attribute("data-rv-kind") == Some("dot")
            && n.attribute("data-rv-var") == mark.attribute("data-rv-var")
            && n.attribute("data-rv-event")
                .is_some_and(|e| e.contains("owner_go_out_of_scope"))
            && n.attribute("data-rv-site")
                .is_some_and(|s| s.split_whitespace().any(|p| p == site))));
    let text = mark.attribute("data-tooltip-text").unwrap();
    assert!(text.contains(&format!("can’t use {var} as a whole")));
    assert_eq!(text.contains("may have been moved out"), conditional);
    assert!(mark
        .attribute("data-tooltip-brief")
        .unwrap()
        .contains(&format!("No whole use of {var}")));
    let records = audit["records"].as_array().unwrap();
    let proofs: Vec<_> = records.iter().filter(|p| p["mark"] == tip).collect();
    assert_eq!(proofs.len(), 1);
    let proof = proofs[0];
    assert_eq!(proof["fact"]["kind"], "Access");
    assert!(proof["evidence"].as_str().unwrap().contains("residual arm"));
    assert_eq!(proof["explain"], text);
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

#[test]
fn moved_exit_conditional() {
    check_moved_exit(
        "moved_exit_conditional",
        r#"pub fn keeps_payload(maybe: Option<String>, take: bool) {
    match maybe {
        Some(value) if take => drop(value),
        _ => (),
    }
}

pub fn known_some(maybe: Option<String>) {
    let Some(value) = maybe else { return };
    drop(value);
}

pub fn residual(maybe: Option<String>, take: bool, result: Option<()>) -> Option<()> {
    match maybe {
        Some(value) if take => drop(value),
        _ => (),
    }
    result?;
    Some(())
}
"#,
        "maybe@b5_p2@L18",
        true,
        false,
    );
}

#[test]
fn moved_exit_chain() {
    check_moved_exit(
        "moved_exit_chain",
        r#"// #636 with a chain that moves first: `let Some(a) = x` moves the
// String out of `x` into `a`, then `check(&a)?` may return from `f`.
// On that early return `f` drops `w`'s String and `a`'s (the one taken
// from `x`); `x` no longer holds a String, so nothing of it is dropped.

fn check(s: &str) -> Option<bool> {
    if s.is_empty() { None } else { Some(true) }
}

fn f(x: Option<String>) -> Option<usize> {
    let w = String::from("w");
    if let Some(a) = x && check(&a)? {
        println!("{} {}", a, w);
    } else {
        println!("{}", w);
    }
    Some(1)
}

fn main() {
    f(Some(String::from("hi")));
}
"#,
        "x@L12",
        false,
        true,
    );
}

#[test]
fn moved_exit_init() {
    check_moved_exit(
        "moved_exit_init",
        r#"fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    let s: String;
    if let Some(t) = a && b? {
        s = t;
        Some(s.len())
    } else {
        None
    }
}
"#,
        "a@L3",
        false,
        true,
    );
}

#[test]
fn moved_exit_after_guard() {
    check_moved_exit(
        "moved_exit_after_guard",
        r#"// combo: try_op + guard + nested_match: ? inside a match guard short-circuits the enclosing function while the matched value is still unmoved, dropping it cleanly
fn check(opt: Option<String>, gate: Option<bool>) -> Option<String> {
    match opt {
        Some(s) if gate.is_some() => {gate?; Some(s)},
        _ => None,
    }
}
"#,
        "opt@L4",
        false,
        false,
    );
}

#[test]
fn moved_exit_no_guard() {
    check_moved_exit(
        "moved_exit_no_guard",
        r#"// combo: try_op + guard + nested_match: ? inside a match guard short-circuits the enclosing function while the matched value is still unmoved, dropping it cleanly
fn check(opt: Option<String>, gate: Option<bool>) -> Option<String> {
    match opt {
        Some(s) => {gate?; Some(s)},
        _ => None,
    }
}
"#,
        "opt@L4",
        false,
        false,
    );
}

#[test]
fn moved_exit_match_arm() {
    check_moved_exit(
        "moved_exit_match_arm",
        r#"// `?` in a match arm (#636): `Some(s) =>` moved the String out of `o`
// into `s`, so when the `?` returns early `f` drops `s`, `v` and `t`,
// and nothing of `o`. Before, the arm's columns dropped the `?`'s
// events; drawn, they'd have named `o` and not `s`, because the arm's
// pattern bindings were left out of what the `?` saw.

fn f(o: Option<String>, v: Vec<String>) -> Option<usize> {
    let t = String::from("t");
    match o {
        Some(s) => {
            let first = v.first()?;
            println!("{} {} {}", s, first, t);
        }
        None => println!("{}", t),
    }
    Some(1)
}

fn main() {
    f(Some(String::from("a")), vec![]);
}
"#,
        "o@L11",
        false,
        false,
    );
}

#[test]
fn moved_exit_cleanup() {
    check_moved_exit(
        "moved_exit_cleanup",
        r#"fn go(slot: Option<String>, gate: Option<bool>) -> Option<String> {
    match slot {
        Some(x) => { loop { gate?; break Some(x) } },
        _ => None,
    }
}
"#,
        "slot@L3",
        false,
        false,
    );
}

// The restriction must name every field taken together. Check both
// forms, including the modal wording after a guarded pattern.
fn residual_fields(name: &str, source: &str, row: usize, expected: &str, maybe: bool) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, source, true);
    let doc = Document::parse(&svg).unwrap();
    let key = format!("slot@L{row}:branch_line:full_privilege_uninit");
    let tip = review_paths::at(&doc, &key);
    for attr in ["data-tooltip-text", "data-tooltip-brief"] {
        let title = tip.attribute(attr).unwrap();
        assert!(
            title.starts_with(expected),
            "missing moved fields in {title}"
        );
        assert_eq!(title.contains("may have been moved out"), maybe);
    }
    let records = audit["records"].as_array().unwrap();
    let proof = records.iter().find(|q| q["mark"] == key).unwrap();
    let evidence = proof["evidence"].as_str().unwrap();
    assert!(evidence.contains("residual arm"));
    assert_eq!(
        evidence.contains("co-occurring field moves"),
        expected.contains(" and ")
    );
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

#[test]
fn moved_exit_two_fields() {
    residual_fields(
        "moved_exit_copy_field",
        r#"fn go(slot: Option<(u8,String)>, gate: Option<bool>) -> Option<(u8,String)> {
    match slot {
        Some((x,y)) => { gate?; Some((x,y)) },
        _ => None,
    }
}
"#,
        3,
        "The second field of the Some part of slot",
        false,
    );
    residual_fields(
        "moved_exit_two_fields",
        r#"fn go(slot: Option<(String,String)>, gate: Option<bool>) -> Option<(String,String)> {
    match slot {
        Some((x,y)) => { gate?; Some((x,y)) },
        _ => None,
    }
}
"#,
        3,
        "The first and second fields of the Some part of slot",
        false,
    );
}

#[test]
fn moved_exit_guarded_fields() {
    residual_fields(
        "moved_exit_guarded_fields",
        r#"fn go(slot:Option<(String,String)>,gate:Option<u8>,ok:bool)->Option<()> {
    match slot {
        Some((x,y)) if ok => drop((x,y)),
        _ => (),
    }
    gate?;
    Some(())
}
"#,
        6,
        "The first and second fields of the Some part of slot",
        true,
    );
}

// A retained loan is tested by adding a read, independently of the
// continued storage of the holder. Check the physical break on both rails.
fn check_conflict_boundary(
    src: &str,
    name: &str,
    owner: &str,
    read: &str,
    row: &str,
    cause: &str,
    denied: bool,
) {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(d.path(), name, src, false);
    let t = Document::parse(&svg).unwrap();
    let dot = t
        .descendants()
        .find(|n| {
            n.attribute("data-rv-var") == Some(owner)
                && n.attribute("data-rv-line") == Some(row)
                && n.attribute("data-rv-kind") == Some("dot")
        })
        .unwrap();
    let y = continuation_point(dot).1;
    let mut rails = 0;
    for mark in t.descendants().filter(|n| {
        n.attribute("data-rv-var") == Some(read) && n.attribute("data-rv-kind") == Some("line")
    }) {
        for n in mark.descendants().filter(|n| n.has_tag_name("line")) {
            if !(coord(n, "y1") < y && y < coord(n, "y2")) {
                continue;
            }
            rails += 1;
            for key in [replay::TEXT, replay::BRIEF] {
                assert_eq!(mark.attribute(key).unwrap().contains(cause), denied);
            }
            let dash = n
                .attribute("style")
                .unwrap()
                .split_once("stroke-dasharray: ")
                .unwrap()
                .1
                .split(';')
                .next()
                .unwrap();
            if denied {
                let mut values = dash.split_whitespace();
                assert_eq!(
                    values.next().unwrap().parse::<f64>().unwrap(),
                    y - coord(n, "y1")
                );
                let rest = values.collect::<Vec<_>>();
                assert!(
                    rest.len() % 2 == 1
                        && rest.iter().all(|&v| v == "4")
                        && rest.len() as f64 * 4. >= coord(n, "y2") - y
                );
            } else {
                assert_eq!(dash, "none");
            }
        }
    }
    assert_eq!(rails, 2);
}

#[test]
fn invalidated_conditional_or_independent_holder() {
    // Reading choice after the move gives E0505 only when its value
    // can depend on fallback. A read beforehand compiles in all three.
    for (name, source, blocked) in [
        (
            "direct_holder",
            r#"static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
fn run(a: bool, b: bool, fallback: Vec<u8>) {
    let choice = DATA.get().or_else(|| Some(&fallback));
    if !b {
        match &choice { _ => {} }
    }
    drop(fallback);
}
"#,
            true,
        ),
        (
            "conditional_holder",
            r#"static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
fn run(a: bool, b: bool, fallback: Vec<u8>) {
    let choice = if b { DATA.get() } else { Some(&fallback) };
    if a != b {
        match &choice { _ => {} }
    }
    drop(fallback);
}
"#,
            true,
        ),
        (
            "independent_holder",
            r#"static DATA: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
fn run(a: bool, b: bool, fallback: Vec<u8>) {
    let choice = DATA.get();
    if !b {
        match &choice { _ => {} }
    }
    drop(fallback);
}
"#,
            false,
        ),
    ] {
        check_conflict_boundary(
            source,
            name,
            "fallback",
            "choice",
            "7",
            "You can’t use choice after the move on L7.",
            blocked,
        );
    }
}

#[test]
fn invalidated_first_conditional_aggregate_input() {
    // The first read rejected by E0502 is already after a.clear().
    check_conflict_boundary(
        r#"fn read(_: &String) {}
fn conditional(flag: bool) {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let mut c = String::from("c");
    let items = [if flag { &a } else { &b }, &c];
    let second = items[1];
    read(second);
    a.clear();
    b.clear();
    c.clear();
}
"#,
        "aggregate_holder",
        "a",
        "items",
        "9",
        "You can’t use items after clear on L9.",
        true,
    );
}

#[test]
fn invalidated_join_after_a_push() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "push_holder",
        r#"fn find_long(words: &[String], min: usize) -> Option<&String> {
    for w in words {
        if w.len() >= min {
            return Some(w);
        }
    }
    None
}
fn main() {
    let mut v = vec![String::from("hi"), String::from("hello")];
    let found = find_long(&v, 3);
    match found {
        Some(w) => println!("{w}"),
        None => v.push(String::from("none")),
    }
    println!("{}", v.len());
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    // A use of found after the match gives E0502 at the push in None.
    let mut actual = Vec::new();
    for n in tree
        .descendants()
        .filter(|n| n.attribute("data-rv-var") == Some("found"))
    {
        match (n.attribute("data-rv-kind"), n.attribute("data-rv-line")) {
            (Some("branch_line"), Some(row @ ("13" | "14")))
                if n.has_tag_name("line")
                    && n.attribute("data-rv-state") == Some("full_privilege")
                    && n.attribute("data-rv-id")
                        .is_some_and(|v| v.contains("/side")) =>
            {
                let blocked = row == "14";
                assert_eq!(
                    n.attribute("style")
                        .unwrap()
                        .contains("stroke-dasharray: 4 4;"),
                    blocked
                );
                actual.push(row);
            }
            (Some("line"), Some("15")) => {
                assert!(n
                    .attribute(replay::TEXT)
                    .unwrap()
                    .contains("You can’t use found after push on L14."));
                assert_eq!(
                    n.descendants()
                        .filter(|v| v.has_tag_name("line")
                            && v.attribute("style")
                                .unwrap()
                                .contains("stroke-dasharray: 4 4;"))
                        .count(),
                    2
                );
                actual.push("15");
            }
            _ => {}
        }
    }
    for row in ["13", "14", "15"] {
        assert!(actual.contains(&row));
    }
}

#[test]
fn invalidated_conflict_stays_off_the_sibling() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "sibling_holder",
        r#"fn run(c: bool) {
    let s = String::from("abc");
    let vr = vec![&s];
    if c {
        drop(s);
        if c { return; }
    } else {
        println!("{:?}", vr);
    }
}
"#,
        false,
    );
    let tree = Document::parse(&svg).unwrap();
    let mut valid = 0;
    for n in tree.descendants().filter(|n| {
        n.attribute("data-rv-var") == Some("vr")
            && n.attribute("data-rv-line") == Some("8")
            && n.attribute("data-rv-kind") == Some("branch_line")
            && n.attribute("data-rv-state") == Some("full_privilege")
            && n.has_tag_name("line")
    }) {
        valid += 1;
        for key in [replay::TEXT, replay::BRIEF] {
            assert!(!n.attribute(key).unwrap().contains("You can’t use vr"));
        }
        assert!(n
            .attribute("style")
            .unwrap()
            .contains("stroke-dasharray: none;"));
    }
    assert!(valid >= 2);
    // A read after the two arms rejoin still conflicts with drop(s).
    assert!(tree
        .descendants()
        .any(|n| n.attribute("data-rv-var") == Some("vr")
            && n.attribute("data-rv-line") == Some("9")
            && n.attribute("data-rv-kind") == Some("line")
            && n.attribute(replay::TEXT)
                .is_some_and(|v| v.contains("You can’t use vr after the move on L5."))
            && n.descendants()
                .filter(|v| v.has_tag_name("line")
                    && v.attribute("style")
                        .is_some_and(|s| s.contains("stroke-dasharray: 4 4;")))
                .count()
                == 2));
}

#[test]
fn invalidated_bypass_stops_at_reference_end() {
    for (name, src, holder) in [
        (
            "continue_ref",
            r#"fn f(s: String, r: &String, c: bool) {
    let _n = 1;
    if c {
        loop {
            if r.len() > 1 {
                continue;
            }
            let mut v = vec![String::new()];
            v.push(String::new());
            break;
        }
        println!("{s}");
    }
}
"#,
            "r",
        ),
        (
            "nested_ref",
            r#"fn else_if_bool(a: bool, b: bool) {
    let mut s = String::from("x");
    let m = &mut s;
    if a {
    } else if b {
        let n = m.len();
    }
    println!("x");
}
"#,
            "m",
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        let (svg, _) = render_source(d.path(), name, src, false);
        let tree = Document::parse(&svg).unwrap();
        let column = |n: &Node<'_, '_>| n.attribute("data-rv-var") == Some(holder);
        let end = continuation_point(
            tree.descendants()
                .filter(column)
                .find(|n| {
                    n.attribute("data-rv-line") == Some("7")
                        && n.attribute("data-rv-kind") == Some("dot")
                })
                .unwrap(),
        );
        let mut reaches = 0;
        for n in tree.descendants().filter(column).filter(|n| {
            n.has_tag_name("line")
                && n.attribute("data-rv-line") == Some("5")
                && n.attribute(replay::TEXT) == Some("This path skips the if body.")
        }) {
            assert!(coord(n, "y2") <= end.1);
            if (coord(n, "x2") - end.0).hypot(coord(n, "y2") - end.1) < 1.8 {
                reaches += 1;
            }
        }
        assert_eq!(reaches, 2);
    }
}

#[test]
fn invalidated_reference_and_owner_turns_close_both_rails() {
    for (name, src, corners) in [
        (
            "continue_turn",
            r#"fn f(s: String, r: &String, c: bool) {
    let _n = 1;
    if c {
        loop {
            if r.len() > 1 {
                continue;
            }
            let mut v = vec![String::new()];
            v.push(String::new());
            break;
        }
        println!("{s}");
    }
}
"#,
            &[(70., 195.), (285., 195.)][..],
        ),
        (
            "clone_turn",
            r#"fn f(c: bool, k: u8, s: String) {
    let result = if c {
        match k {
            1 => return,
            2 => return,
            3 => s,
            _ => 'pick: {
                if s.is_empty() { break 'pick String::new(); }
                s.clone()
            },
        }
    } else {
        String::new()
    };
    drop(result);
}
"#,
            &[(360., 475.)][..],
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        let (svg, _) = render_source(d.path(), name, src, false);
        let tree = Document::parse(&svg).unwrap();
        for &(x, y) in corners {
            let tips = |ax: &str, ay: &str| {
                tree.descendants()
                    .filter(|n| {
                        n.has_tag_name("line")
                            && n.has_attribute(ax)
                            && n.attribute("class").is_some_and(|v| v.contains("hollow"))
                            && n.attribute("style").is_some_and(|s| {
                                s.contains("stroke-dasharray: none;")
                            })
                    })
                    .map(|n| (coord(n, ax), coord(n, ay)))
                    .filter(|(a, b)| (a - x).hypot(b - y) < 3.)
                    .collect::<Vec<_>>()
            };
            let top = tips("x2", "y2");
            let bottom = tips("x1", "y1");
            // (Two rails, and two bevels where the turn has them.)
            assert!(top.len() >= 2);
            assert_eq!(top.len(), bottom.len());
            assert!(top.iter().all(|p| bottom.contains(p)));
        }
    }
}

// A later dot or the surviving arm of a fork does not extend a loan
// across a conflicting operation. Check both the visible line and the
// bracket, and keep the active line before and after each gap.
fn ref_runs(name: &str, src: &str, owner: &str, expected: &[(usize, usize)]) {
    let tmp = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(tmp.path(), name, src, false);
    let tree = Document::parse(&svg).unwrap();
    let mut brackets = Vec::new();
    let mut lines = Vec::new();
    for n in tree
        .descendants()
        .filter(|n| n.attribute("data-rv-var") == Some(owner))
    {
        let range = || {
            (
                n.attribute("data-rv-line")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap(),
                n.attribute("data-rv-line-end")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap(),
            )
        };
        match n.attribute("data-rv-kind") {
            Some("bracket") => brackets.push(range()),
            Some("line") => lines.push(range()),
            _ => {}
        }
    }
    lines.sort_unstable();
    brackets.sort_unstable();
    assert_eq!(brackets, expected, "{name} {owner}");
    let mut run = Vec::<(usize, usize)>::new();
    for (p, q) in lines {
        if let Some(last) = run.last_mut().filter(|x| x.1 == p) {
            last.1 = q;
        } else {
            run.push((p, q));
        }
    }
    assert_eq!(run, expected, "{name} {owner}");
}

#[test]
fn ref_end_replacement_after_lender_write() {
    // &*c before reassignment fails with E0506 on the arm that wrote x.
    ref_runs(
        "repoint",
        r#"fn after() {
    let mut x = 8;
    let y = 9;
    let mut c = &x;
    if y > 5 {
        x = 2;
        c = &y;
    }
    println!("{}", c);
}
"#,
        "c",
        &[(4, 5), (7, 9)],
    );
}
#[test]
fn ref_end_copied_before_branch() {
    // Only r is read on the first arm. A use after clear gets E0502.
    let src = r#"fn see(_: &String) {}
fn test(_: &String) -> bool { true }

fn copied(s: &mut String, choose: bool) {
    let r = &*s;
    let q = r;
    if choose {
        see(r);
        s.clear();
    } else {
        see(q);
        s.clear();
    }
}
"#;
    ref_runs("copied_branch", src, "r", &[(5, 8)]);
    ref_runs("copied_other", src, "q", &[(6, 7), (10, 11)]);
}
#[test]
fn ref_end_nested_arms() {
    // The write in the innermost arm excludes reads at all three exits.
    ref_runs(
        "nested_ref",
        r#"fn f_s1520_three() {
    let mut a = String::from("x");
    let m = &mut a;
    let n = 3;
    if n > 1 {
        if n > 2 {
            if n > 3 {
                a.push('a');
            } else {
                m.push('b');
            }
        } else {
            m.push('c');
        }
    } else {
        m.push('d');
    }
}
"#,
        "m",
        &[(3, 7), (9, 11), (12, 14), (15, 16)],
    );
}
#[test]
fn ref_end_panicking_sibling() {
    // Even an immutable read through m after printing s conflicts.
    ref_runs(
        "panicking_sibling",
        r#"fn panics_in_else(o: Option<i32>, s: &mut String) {
    let m = &mut *s;
    let Some(x) = o else {
        println!("{}", s);
        panic!("none");
    };
    m.push_str(&x.to_string());
}
"#,
        "m",
        &[(2, 3), (6, 7)],
    );
}
#[test]
fn ref_end_loop_restart() {
    // r on the continuing arm is rebound to y. On the path through
    // the push, using r before the new assignment gives E0499.
    ref_runs(
        "reacquire_loop",
        r#"pub fn f(mut x: Vec<i32>, mut y: Vec<i32>, n: usize) {
    let mut r = &mut x;
    for i in 0..n {
        r.push(1);
        if i % 2 == 0 {
            r = &mut y;
            continue;
        }
        x.push(0);
        r = &mut x;
    }
    r.clear();
}
"#,
        "r",
        &[(2, 8), (10, 12)],
    );
    ref_runs(
        "valid_loop",
        r#"pub fn f(mut a: String, mut b: String, v: Vec<bool>) {
    let mut r = &mut a;
    for swap in v {
        r.push('?');
        if swap {
            r = &mut b;
            continue;
        }
        r = &mut a;
    }
    r.clear();
}
"#,
        "r",
        &[(2, 11)],
    );
}
#[test]
fn ref_end_nested_match_in_skipped_arm() {
    // m borrows the payload only on the route that calls push_str.
    ref_runs(
        "match_on_holder",
        r#"fn run(mut o: Option<String>, flag: bool) -> Option<usize> {
    let m = o.as_mut().unwrap();
    if flag {
        let s2 = match o {
            Some(y) if y.len() > 1 => y,
            Some(_) => String::new(),
            None => String::new(),
        };
    } else {
        m.push_str("ab");
    }
    Some(0)
}
"#,
        "m",
        &[(2, 3), (9, 10)],
    );
    // The later move is legal because the last use has already run.
    ref_runs(
        "move_after_match",
        r#"fn run(s: String, mut v: Vec<String>) -> Option<usize> {
    let s2 = s.to_uppercase();
    let mut r = &s;
    if s.len() > 1 {
        let x2 = s2.as_str();
        match &v[..] {
            [] => {
            }
            [x3] => {
                let n = r.len() as i32;
            }
            [x31, rest @ ..] => {
                let r3 = &s2;
            }
        }
        let s5;
        s5 = s;
    }
    Some(0)
}
"#,
        "r",
        &[(3, 10)],
    );
}
// Only the residual of ? leaves, on a side spur off the lane. On success
// the original borrow or owner stays on its lane until its release or the
// row where the arms meet.
fn ref_end_port(src: &str, name: &str, var: &str, release: Option<&str>, class: &str, dashed: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(tmp.path(), name, src, false);
    let tree = Document::parse(&svg).unwrap();
    let dots = |event: &str, line: Option<&str>| -> Vec<(f64, f64)> {
        tree.descendants()
            .filter(|n| {
                n.attribute("data-rv-var") == Some(var)
                    && n.attribute("data-rv-kind") == Some("dot")
                    && line.is_none_or(|l| n.attribute("data-rv-line") == Some(l))
                    && n.attribute("data-rv-id").is_some_and(|id| {
                        id.split(':')
                            .next_back()
                            .is_some_and(|s| s.split('+').any(|e| e == event))
                    })
            })
            .map(continuation_point)
            .collect()
    };
    let rails: Vec<_> = tree
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.has_attribute("x1")
        })
        .map(|n| {
            let p = |x, y| (coord(n, x), coord(n, y));
            let dashed = n.attribute("style").unwrap_or("").contains("stroke-dasharray: 4 4");
            (p("x1", "y1"), p("x2", "y2"), n.attribute("class").unwrap_or("").to_owned(), dashed)
        })
        .collect();
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) < 4.0;
    let (px, fy) = *dots("branch", Some("2")).first().expect("a fork");
    let (_, jy) = *dots("branch_join", None).last().unwrap();
    let (x, top) = (px - 25.0, fy + 10.0);
    let end = release.map_or(jy - 10.0, |event| dots(event, None)[0].1);
    // The lane: from the fork, straight down to the release or the join.
    assert!(rails.iter().any(|r| near(r.0, (px, fy)) && near(r.1, (x, top)) && r.2.starts_with(class)), "{name} {var}: no way in");
    let mut y = top;
    while y < end - 4.0 {
        let next = rails.iter().find(|r| near(r.0, (x, y)) && (r.1 .0 - x).abs() < 4.0 && r.1 .1 > y + 4.0
            && (y > top + 4.0 || (r.2.starts_with(class) && r.3 == dashed)));
        y = next.unwrap_or_else(|| panic!("{name} {var}: the lane stops at {y}")).1 .1;
    }
    // The exit: off that lane, never on its way, and it leads nowhere. (A
    // moved value isn't dropped there.)
    let left: Vec<_> = tree
        .descendants()
        .filter(|n| {
            n.has_tag_name("circle")
                && n.ancestors().any(|g| {
                    g.attribute("data-rv-id").is_some_and(|id| {
                        id.starts_with(&format!("{var}@L2:dot:")) && id.contains("exit_path_drop")
                    })
                })
        })
        .map(|n| (coord(n, "cx"), coord(n, "cy")))
        .filter(|p| (p.0 - x).abs() > 4.0)
        .collect();
    if !dashed {
        assert_eq!(left.len(), 1, "{name} {var}: {left:?}");
        assert!(rails.iter().any(|r| near(r.1, left[0])), "{name} {var}: the exit hangs loose");
        assert!(!rails.iter().any(|r| near(r.0, left[0])), "{name} {var}: the exit goes on");
    }
    // The words say what this path did, so the shape can't pass for another.
    let words = if dashed {
        "was moved out"
    } else {
        "goes out of scope. Its resource is dropped"
    };
    assert!(
        tree.descendants().any(|n| n
            .attribute("data-rv-id")
            .is_some_and(|id| id.starts_with(&format!("{var}@L2")))
            && n.attribute("data-tooltip-text").is_some_and(|t| t.contains(words))),
        "{name} {var}: {words}"
    );
}

#[test]
fn ref_end_try_success_borrows() {
    ref_end_port(
        r#"fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = &a && b? {
        Some(s.len())
    } else {
        None
    }
}
"#,
        "success_shared",
        "a",
        Some("static_reacquire"),
        "hollow",
        false,
    );
    ref_end_port(
        r#"fn test(mut a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = &mut a && b? {
        s.push('x');
        Some(s.len())
    } else {
        None
    }
}
"#,
        "success_exclusive",
        "a",
        Some("mutable_reacquire"),
        "lent",
        false,
    );
}

#[test]
fn ref_end_try_success_outer_value() {
    let src = r#"fn test(a: Option<String>, b: Option<bool>, s: String) -> Option<usize> {
    if let Some(s) = a && b? {
        Some(s.len())
    } else {
        Some(s.len())
    }
}
"#;
    ref_end_port(src, "shadowed_owner", "s", None, "hollow", false);
    ref_end_port(src, "moved_payload", "a", None, "hollow", true);
}

// For an incoming or outgoing value, the italic f belongs to the call.
// A nearby arm, or an unrelated column beside the gutter, must remain
// distinct. Check the painted rail itself, not its wide pointer polygon.
fn check_logo_space(svg: &str, row: usize, name: &str, to: &str) {
    let doc = Document::parse(svg).unwrap();
    let icons: Vec<_> = doc
        .descendants()
        .filter(|n| {
            n.attribute("data-rv-kind") == Some("fn")
                && n.attribute("data-rv-var") == Some(name)
                && n.attribute("data-rv-to") == Some(to)
                && n.attribute("data-rv-line")
                    .and_then(|v| v.parse::<usize>().ok())
                    == Some(row)
        })
        .collect();
    assert!(!icons.is_empty());
    for icon in icons {
        let (x, y) = (coord(icon, "x"), coord(icon, "y"));
        for el in doc.descendants().filter(|n| {
            n.has_tag_name("line")
                && n.ancestors()
                    .any(|p| matches!(p.attribute("data-rv-kind"), Some("line" | "branch_line")))
        }) {
            let (a, b, c, d) = (
                coord(el, "x1"),
                coord(el, "y1"),
                coord(el, "x2"),
                coord(el, "y2"),
            );
            let (u, v) = (c - a, d - b);
            for (h, k) in [(x + 6., y - 11.), (x + 3., y - 5.), (x, y + 2.)] {
                let t = (((h - a) * u + (k - b) * v) / (u * u + v * v).max(1e-9)).clamp(0., 1.);
                assert!(
                    (a + t * u - h).hypot(b + t * v - k) > 5.5,
                    "{name} to {to} at {x},{y} meets {a},{b} to {c},{d}"
                );
            }
        }
    }
}

#[test]
fn clearance_result_beside_residual_fork() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "refcell_fork",
        r#"// combo: let_else + temp_scrutinee + rc_refcell: a temporary Ref guard in a let-else scrutinee drops before the else block runs, allowing borrow_mut inside else
use std::cell::RefCell;

fn first_len_or_seed(cell: &RefCell<Vec<String>>) -> usize {
    let Some(n) = cell.borrow().first().map(|s| s.len()) else {
        cell.borrow_mut().push(String::from("seed"));
        return 0;
    };
    n
}

fn main() {
    let c = RefCell::new(Vec::new());
    let _ = first_len_or_seed(&c);
}
"#,
        true,
    );
    check_logo_space(&svg, 5, "borrow", "(temporary)");
}
#[test]
fn clearance_call_takes_the_matching_string() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "if_consume",
        include_str!("../../../rustviz-plugin/tests/edition2024/if_let_chain_else_move.rs"),
        true,
    );
    check_logo_space(&svg, 15, "a", "consume");
}
#[test]
fn clearance_gutter_beside_closure() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "closure_gutter",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1595_struct_arm_parts_moved.rs"),
        true,
    );
    check_logo_space(&svg, 323, "String::from", "");
    check_logo_space(&svg, 334, "String::new", "");
    check_logo_space(&svg, 335, "String::new", "");
}

#[test]
fn clearance_successful_let_else_ends_on_its_own_dot() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "nested_replace",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1581_letelse_in_arm_two_refs.rs"),
        true,
    );
    let doc = Document::parse(&svg).unwrap();
    let exists = |id: &str| {
        doc.descendants()
            .any(|n| n.attribute("data-rv-id") == Some(id))
    };
    // Only None runs replace and returns. Some has no later use for m.
    assert!(exists("m@L4:branch_line:full_privilege"));
    assert!(exists("m@L4:dot:hold_end"));
    assert!(exists("m@L5:dot:mutable_lend+mutable_reacquire+hold_end"));
    assert!(!doc.descendants().any(|n| n
        .attribute("data-rv-id")
        .is_some_and(|id| id.starts_with("m@L4-7:branch_line:"))));
}
// The move is in the body. Its drop arrow must not cross the
// column for the path that skips the body.
#[test]
fn clearance_drop_before_the_other_arm() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "skip_or_drop",
        include_str!("../../../rustviz-plugin/tests/edition2024/let_chain_join_before_if_1460.rs"),
        true,
    );
    check_logo_space(&svg, 78, "p", "drop");
    let doc = Document::parse(&svg).unwrap();
    let arrow = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some("p>drop@L78:arrow:move"))
        .unwrap();
    let head = arrow
        .descendants()
        .find(|n| n.attribute("class") == Some("arrow-head"))
        .unwrap();
    let tip = head
        .attribute("points")
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap();
    let (x, y) = tip.split_once(',').unwrap();
    let (x, y) = (x.parse::<f64>().unwrap(), y.parse::<f64>().unwrap());
    let mut checked = false;
    for el in doc.descendants().filter(|n| {
        n.has_tag_name("line")
            && n.attribute("data-rv-id")
                .is_some_and(|id| id.starts_with("p@L77-79:branch_line:full_privilege_gray"))
    }) {
        if coord(el, "y1") < y && y < coord(el, "y2") {
            assert!(x < coord(el, "x1") - 3.0);
            checked = true;
        }
    }
    assert!(checked);
}

#[test]
fn range_guard_fallback_moves_only_the_owned_field() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "range_tuple",
        r#"fn route(req: (u16, String), allow_redirect: bool) -> String {
    match req {
        (code @ 300..=399, url) if allow_redirect && code != 304 => url,
        (code @ 300..=399, url) => format!("blocked-{code}:{url}"),
        (_, url) => url,
    }
}
"#,
        false,
    );
    binding(&svg, "req.1", 5, 2, &["url"], false);
}

// A return before the let finishes is not on the path that supplies its
// binding. Look at both the colored column and the actual exit target.
fn check_staged_exit(name: &str, src: &str, offset: f64, paint: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, src, true);
    let doc = Document::parse(&svg).unwrap();
    let by_event = |ev: &str| {
        doc.descendants()
            .find(|n| {
                n.attribute("data-rv-event")
                    .is_some_and(|e| e.split_whitespace().any(|word| word == ev))
            })
            .unwrap()
    };
    let stage = by_event("staged_init");
    let end = by_event("scope_end");
    let member = |n: &Node<'_, '_>| n.attribute("data-hash") == end.attribute("data-hash");
    let bind = doc
        .descendants()
        .filter(member)
        .find(|n| n.attribute("data-rv-event") == Some("acquire"))
        .unwrap();
    let x = coord(stage, "cx");
    let y = coord(end, "cy");
    assert!(member(&stage));
    assert!(coord(stage, "cy") < y && y < coord(bind, "cy"));
    assert_eq!(coord(end, "cx") - x, offset);
    assert!(end.attribute("data-rv-leg").is_some_and(|s| !s.is_empty()));
    let mut strokes = doc.descendants().filter(member).filter(|n| {
        n.has_tag_name("path")
            && n.attribute("style").is_some_and(|s| {
                s.contains("pointer-events: none") && s.contains("stroke-dasharray: 4 4")
            })
    });
    if offset == 0. {
        // An existing nested arm already has its own lane.
        assert_ne!(coord(bind, "cx"), x);
        assert!(strokes.next().is_none());
    } else {
        assert_eq!(coord(bind, "cx"), x);
        let path = strokes.next().unwrap();
        assert!(strokes.next().is_none());
        assert_eq!(path.attribute("class"), Some(paint));
        assert!(path.attribute("data-rv-id").is_none());
        assert!(path.attribute("data-tooltip-text").is_none());
        let count = if paint == "solid" { 1 } else { 2 };
        assert_eq!(path.attribute("d").unwrap().matches("M ").count(), count);
    }
    let records = audit["records"].as_array().unwrap();
    let receipt = records
        .iter()
        .find(|p| p["mark"] == end.attribute("data-rv-id").unwrap())
        .unwrap();
    assert_eq!(receipt["fact"]["kind"], "StorageEnd");
    assert_eq!(receipt["fact"]["initialized"], false);
    assert_eq!(
        receipt["explain"],
        end.attribute("data-tooltip-text").unwrap()
    );
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

#[test]
fn staged_exit_plain() {
    check_staged_exit(
        "staged_exit_plain",
        r#"fn run(choose: bool, left: bool, x: String, y: String) {
    let v = loop {
        if choose { break if left { x } else { y }; }
        return;
    };
    drop(v);
}
"#,
        25.,
        "hollow",
    );
}

#[test]
fn staged_exit_match_shadow() {
    check_staged_exit(
        "staged_exit_match_shadow",
        r#"fn run(arg: Option<String>,other:String, g:bool) {
    let x = match arg {
        Some(x) => x,
        None => {
            drop(other);
            return;
        }
    };
    drop(x);
}
"#,
        25.,
        "hollow",
    );
}

#[test]
fn staged_exit_match_borrow() {
    check_staged_exit(
        "staged_exit_match_borrow",
        r#"fn run(arg: Option<String>,other:String, g:bool) {
    let v = match arg {
        Some(x) => x.to_string(),
        None => {
            drop(other);
            return;
        }
    };
    drop(v);
}
"#,
        25.,
        "hollow",
    );
}

#[test]
fn staged_exit_single_mut() {
    check_staged_exit(
        "staged_exit_single_mut",
        r#"fn run(choose: bool, left: bool, x: String, y: String) {
    let mut v = loop {
        if choose { break x; }
        return;
    };
    v.clear();
}
"#,
        25.,
        "solid",
    );
}

#[test]
fn staged_exit_ref() {
    check_staged_exit(
        "staged_exit_ref",
        r#"fn run(choose: bool, left: bool, x: &'static str, y: &'static str) {
    let v = loop {
        if choose { break if left { x } else { y }; }
        return;
    };
    drop(v);
}
"#,
        -25.,
        "hollow",
    );
}

#[test]
fn staged_exit_cascade() {
    check_staged_exit(
        "staged_exit_cascade",
        r#"fn run(x: String, y: String, left: bool, choose: bool, gate: bool) {
    let v = loop {
        if choose {break if left {x} else {y};}
        if gate {return;}
        break x;
    };
    drop(v);
}
"#,
        -25.,
        "hollow",
    );
    check_staged_exit(
        "staged_exit_deep",
        r#"fn run(x: String, y: String, left: bool, choose: bool, gate: bool) {
    let v = if gate {
        loop {
            if choose { break if left {x} else {y}; }
            return;
        }
    } else {String::new()};
    drop(v);
}
"#,
        0.,
        "",
    );
}

#[test]
fn guarded_copy_and_move_have_a_connected_fallback() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "fallback_fields",
        r#"fn pick_copy<T: Copy>(pair: (T, String), ok: bool) -> (T, String) {
    match pair {
        (x @ _, s) if ok && !s.is_empty() => (x, s),
        (x, s) => (x, s),
    }
}
"#,
        false,
    );
    binding(&svg, "pair.1", 4, 1, &["s"], true);
    binding(&svg, "pair.0", 4, 1, &["x"], false);
}

// A hollow stroke has two visible lines and a transparent hover quad.
// Both sides must reach the next piece of this path. The points of the
// quad still describe the original perpendicular cut, even at a miter.
type Tip = (f64, f64);

fn hollow_tips(doc: &Document<'_>, id: &str, start: bool) -> [Tip; 2] {
    let node = review_paths::at(doc, id);
    let quad = node
        .descendants()
        .find(|e| e.has_tag_name("polygon"))
        .unwrap();
    let pts: Vec<Tip> = quad
        .attribute("points")
        .unwrap()
        .split_whitespace()
        .map(|p| {
            let (x, y) = p.split_once(',').unwrap();
            (x.parse().unwrap(), y.parse().unwrap())
        })
        .collect();
    let sides: Vec<_> = if node.has_tag_name("g") {
        node.descendants()
            .filter(|n| n.has_tag_name("line"))
            .collect()
    } else {
        ["side1", "side2"]
            .map(|key| review_paths::at(doc, &format!("{id}/{key}")))
            .to_vec()
    };
    assert_eq!(sides.len(), 2);
    let (i, j, x, y) = if start {
        (0, 3, "x1", "y1")
    } else {
        (1, 2, "x2", "y2")
    };
    let [p, q] = [0, 1].map(|k| {
        let side = sides[k];
        assert!(side
            .attribute("class")
            .unwrap()
            .split_whitespace()
            .any(|c| c == "hollow"));
        assert!(side
            .attribute("style")
            .unwrap()
            .contains("stroke-dasharray: none"));
        (coord(side, x), coord(side, y))
    });
    let (u, v) = (pts[i], pts[j]);
    let (dx, dy) = (u.0 - v.0, u.1 - v.1);
    assert!((dx.hypot(dy) - 3.5).abs() < 1e-6);
    assert!(
        (p.0 + q.0 - u.0 - v.0).abs() < 1e-6 && (p.1 + q.1 - u.1 - v.1).abs() < 1e-6,
        "{id} off centre"
    );
    assert!(
        ((p.0 - q.0) * dx + (p.1 - q.1) * dy - 3.5 * 3.5).abs() < 1e-6,
        "{id} changed width"
    );
    [p, q]
}

fn closed_turn(doc: &Document<'_>, before: &str, after: &str) {
    let a = hollow_tips(doc, before, false);
    let b = hollow_tips(doc, after, true);
    for (p, q) in a.into_iter().zip(b) {
        assert!(
            (p.0 - q.0).hypot(p.1 - q.1) < 1e-6,
            "open corner {before} -> {after}: {p:?} to {q:?}"
        );
    }
}

fn inspect_turn(name: &str, source: &str, check: impl FnOnce(&Document<'_>)) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, audit) = render_source(dir.path(), name, source, true);
    let doc = Document::parse(&svg).unwrap();
    check(&doc);
    let records = audit["records"].as_array().unwrap();
    assert_eq!(replay::audit(&doc, &svg, records, records), Ok(()));
}

#[test]
fn hollow_turn_nested_break_keeps_separate_rails() {
    inspect_turn(
        "turn_break",
        r#"// combo: let_else + val_jump + labeled_loop: let ... else { break 'outer val; } moves an outer value out on failure while keeping it unmoved on success
fn take_first_pair(mut a: Option<String>, b: Option<String>) -> String {
    'outer: loop {
        let fallback = String::from("none");
        let Some(x) = a.take() else {
            break 'outer fallback;
        };
        let Some(y) = b else {
            break 'outer x;
        };
        break 'outer format!("{x}-{y}");
    }
}

fn main() {
    let _ = take_first_pair(Some(String::from("a")), None);
}
"#,
        |doc| {
            for key in ["b@L6-12", "b@L9-12", "x@L9-12"] {
                let id = format!("{key}:branch_line:full_privilege");
                closed_turn(doc, &id, &format!("{id}#2"));
                closed_turn(doc, &format!("{id}#2"), &format!("{id}#3"));
            }
        },
    );
}

#[test]
fn hollow_turn_interleaved_jump_and_ordinary_arm() {
    inspect_turn(
        "turn_interleaved",
        r#"fn run(a: bool, b: bool, mut v: Vec<Vec<u8>>) {
    while let Some(x) = v.pop() {
        drop(&x);
        if a && b { break; }
        drop(x);
    }
    drop(v);
}
"#,
        |doc| {
            for name in ["a", "b"] {
                let id = format!("{name}@L4-6:branch_line:full_privilege");
                closed_turn(doc, &id, &format!("{id}#3"));
                closed_turn(doc, &format!("{id}#3"), &format!("{id}#5"));
                closed_turn(doc, &format!("{id}#2"), &format!("{id}#4"));
            }
        },
    );
}

#[test]
fn hollow_turn_bypasses_unreachable_call_arguments() {
    inspect_turn(
        "turn_calls",
        r#"#![allow(unreachable_patterns)]

fn take<T>(_: T) {}

pub fn shadowed(n: i32, owned: String, count: i32) {
    match n {
        _ => {}
        1 => {
            take(Some(owned));
            take(Some((count, count)));
        }
    }
}
"#,
        |doc| {
            let id = "n@L8-12:line:full_privilege";
            closed_turn(doc, "n@L7-8:line:full_privilege", id);
            closed_turn(doc, &format!("{id}#3"), "n@L12-13:line:full_privilege");
        },
    );
}

#[test]
fn hollow_turn_deferred_assignment_skips_dead_else() {
    inspect_turn(
        "turn_deferred",
        r#"#![allow(irrefutable_let_patterns, unused_variables, unused_assignments)]

fn deferred(a: String) {
    let value: String;
    if let binding = a {
        value = binding;
    } else {
        println!("dead");
        drop(a);
        println!("still dead");
    }
    println!("join");
}
"#,
        |doc| {
            closed_turn(
                doc,
                "value@L6-7:line:full_privilege",
                "value@L7-11:line:full_privilege",
            );
        },
    );
}

#[test]
fn array_fallback_has_one_dot_for_copy_and_move() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "array_arm",
        r#"fn inspect(rows: [(u8, String); 2]) -> (u8, String) {
    match rows {
        [(lvl @ 1..=3, msg), (_, _)] => (lvl, msg),
        [(lvl, _), (_, msg)] => (lvl, msg),
    }
}
"#,
        false,
    );
    binding(&svg, "rows", 4, 1, &["lvl", "msg"], false);
}

#[test]
fn moving_a_drop_type_aligns_each_column_with_the_fallback() {
    let d = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        d.path(),
        "drop_type_fallback",
        r#"struct Wrap { code: u8, text: String }
impl Drop for Wrap { fn drop(&mut self) {} }
fn inspect(w: Wrap) -> usize {
    match w {
        ref whole @ Wrap { code: 1..=5, ref text } => whole.code as usize + text.len(),
        other => other.text.len(),
    }
}
"#,
        false,
    );
    binding(&svg, "w", 6, 1, &["other"], false);
    binding(&svg, "w.code", 6, 1, &[], false);
    binding(&svg, "w.text", 6, 1, &["other.text"], false);
}

// The guard borrows the payload before evaluating gate. The residual
// releases it and drops opt. Only the successful guard moves the payload.
// Reading opt is accepted on rejection and E0382 in the success body.
const GUARD_TRY: &str = r#"// combo: try_op + guard + nested_match: ? inside a match guard short-circuits the enclosing function while the matched value is still unmoved, dropping it cleanly
fn check(opt: Option<String>, gate: Option<bool>) -> Option<String> {
    match opt {
        Some(s) if gate? => Some(s),
        _ => None,
    }
}

fn main() {
    let _ = check(Some(String::from("hi")), None);
}
"#;

#[test]
fn guard_residual_owns_a_separate_exit() {
    review_paths::inspect("exit_position", GUARD_TRY, |doc| {
        let fork = review_paths::at(doc, "opt@L4:dot:branch");
        let moved = review_paths::at(doc, "opt@L4:dot:move+static_reacquire");
        let exit = review_paths::at(doc, "opt@L4:dot:static_reacquire+owner_go_out_of_scope");
        let glyph = exit
            .descendants()
            .find(|n| n.has_tag_name("circle"))
            .unwrap();
        let (x, y) = (coord(moved, "cx"), coord(moved, "cy"));
        assert_eq!(x, coord(fork, "cx"));
        assert!(y - coord(fork, "cy") > coord(fork, "r") + coord(moved, "r"));
        assert_eq!(y, coord(glyph, "cy"));
        assert!((x - coord(glyph, "cx")).abs() > coord(moved, "r") + coord(glyph, "r"));
        let a = review_paths::at(doc, "opt@L4:branch_line:partial_privilege/side1");
        let b = review_paths::at(doc, "opt@L4:branch_line:partial_privilege/side2");
        for (attr, end, k) in [
            ("x1", fork, "cx"),
            ("y1", fork, "cy"),
            ("x2", glyph, "cx"),
            ("y2", glyph, "cy"),
        ] {
            assert!((coord(a, attr) + coord(b, attr) - 2.0 * coord(end, k)).abs() < 1e-6);
        }
    });
}

#[test]
fn guard_residual_ends_the_loan_before_the_drop() {
    review_paths::inspect("residual_end", GUARD_TRY, |doc| {
        let fork = review_paths::at(doc, "opt@L4:dot:branch");
        let exit = review_paths::at(doc, "opt@L4:dot:static_reacquire+owner_go_out_of_scope");
        let moved = review_paths::at(doc, "opt@L4:dot:move+static_reacquire");
        assert!(moved.has_attribute("data-rv-loan"));
        assert_eq!(
            exit.attribute("data-rv-loan"),
            moved.attribute("data-rv-loan")
        );
        for key in [replay::TEXT, replay::BRIEF] {
            assert!(fork.attribute(key).unwrap().contains("guard"));
            let end = exit.attribute(key).unwrap();
            let head = "When matching Some and ? fails, ";
            assert_eq!(end.matches(head).count(), 2);
            assert!(end.starts_with(&format!(
                "{head}the immutable borrow of the String in opt ends"
            )));
            assert!(end.contains(&format!("{head}opt ")));
            assert!(end.ends_with("dropped."));
            assert!(!end.contains("mov"));
        }
    });
}

fn guard_move_cues(name: &str, source: &str, mark: &str) {
    review_paths::inspect(name, source, |doc| {
        let moved = review_paths::at(doc, mark);
        for key in [replay::TEXT, replay::BRIEF] {
            let s = moved.attribute(key).unwrap();
            let head = "If the guard succeeds, ";
            let (release, take) = s.strip_prefix(head).unwrap().split_once(head).unwrap();
            assert!(release.contains("borrow") && release.contains("ends"));
            assert!(take.contains("mov") && take.contains("as a whole"));
            assert!(!s.contains("? fails"));
        }
    });
}

#[test]
fn guard_residual_success_qualifies_release_and_transfer() {
    guard_move_cues(
        "guard_commit",
        GUARD_TRY,
        "opt@L4:dot:move+static_reacquire",
    );
}

#[test]
fn guard_residual_qualifies_a_move_after_an_ordinary_guard_call() {
    guard_move_cues(
        "panicking_guard",
        r#"// combo: panic_unwind + guard: panicking inside a match guard unwinds and drops the scrutinee as a whole because no pattern binding was moved yet
struct Guard(u8);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn check(boom: bool) -> bool {
    if boom {
        panic!("guard panic");
    }
    true
}

fn run(opt: Option<Guard>, boom: bool) -> u8 {
    match opt {
        Some(g) if check(boom) => g.0,
        _ => 0,
    }
}

fn main() {
    let _ = run(Some(Guard(1)), false);
}
"#,
        "opt@L16:dot:move+static_reacquire",
    );
}

#[test]
fn guard_residual_qualifies_a_move_of_the_mutable_reference() {
    guard_move_cues(
        "reference_guard",
        r#"pub fn f(mut a: Option<&mut String>, b: bool) {
    match a {
        Some(x) if {
            let ok = x.is_empty();
            ok && b
        } => {
            x.clear();
        }
        _ => (),
    }
}
"#,
        "a@L6:dot:static_reacquire+move",
    );
}

#[test]
fn guard_residual_explicit_test_keeps_both_path_cues() {
    review_paths::inspect(
        "compare_guard",
        r#"// combo: try_op + guard + nested_match: ? inside a match guard short-circuits the enclosing function while the matched value is still unmoved, dropping it cleanly
fn check(opt: Option<String>, gate: Option<bool>) -> Option<String> {
    match opt {
        Some(s) if gate? == true => Some(s),
        _ => None,
    }
}
"#,
        |doc| {
            let moved = review_paths::at(doc, "opt@L4:dot:move+static_reacquire");
            for key in [replay::TEXT, replay::BRIEF] {
                let words = moved.attribute(key).unwrap();
                assert_eq!(words.matches("On this path, ").count(), 2);
                assert!(!words.contains("? fails"));
            }
        },
    );
}

// A call consumes one value even if the source access and the final
// argument operand occur at different MIR locations.
fn one_input(svg: &str, source: &str, callee: &str, row: usize) {
    let doc = Document::parse(svg).unwrap();
    for kind in ["arrow", "fn"] {
        let hits: Vec<_> = doc
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-kind") == Some(kind)
                    && n.attribute("data-rv-var") == Some(source)
                    && n.attribute("data-rv-to") == Some(callee)
            })
            .collect();
        assert_eq!(hits.len(), 1, "{kind} from {source} to {callee}");
        assert_eq!(coord(hits[0], "data-rv-line"), row as f64);
        if kind == "arrow" {
            assert!(!hits[0]
                .attribute("data-tooltip-text")
                .unwrap_or("")
                .is_empty());
        }
    }
}
#[test]
fn separate_one_argument_from_a_field() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "stack_access",
        r#"// combo: option_box + let_else + reinit_field: extracting Option<Box<Node>> with let-else leaves the container partially moved until reassigned
struct Node {
    val: String,
    next: Option<Box<Node>>,
}

struct Stack {
    top: Option<Box<Node>>,
    count: usize,
}

fn pop(mut st: Stack) -> (Option<String>, Stack) {
    let Some(node) = st.top else {
        return (None, st);
    };
    st.top = node.next;
    st.count = st.count.saturating_sub(1);
    (Some(node.val), st)
}

fn main() {
    let n = Box::new(Node { val: String::from("top"), next: None });
    let _ = pop(Stack { top: Some(n), count: 1 });
}
"#,
        true,
    );
    one_input(&svg, "st.count", "saturating_sub", 17);
}
#[test]
fn separate_one_move_out_of_a_loop() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "loop_argument",
        include_str!("../../../rustviz-plugin/tests/break_out_after_move_1156.rs"),
        true,
    );
    one_input(&svg, "q", "take", 55);
}

fn first_segment(doc: &Document<'_>, id: &str) -> (f64, f64) {
    let mark = doc
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(id))
        .unwrap();
    let shaft = mark
        .descendants()
        .find(|n| n.attribute("class") == Some("arrow-shaft"))
        .unwrap();
    let points = shaft
        .attribute("points")
        .or_else(|| shaft.attribute("d"))
        .unwrap();
    let xs: Vec<_> = points
        .split(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | '-'))
        .filter(|s| !s.is_empty())
        .take(4)
        .map(|s| s.parse::<f64>().unwrap())
        .collect();
    (xs[2] - xs[0], xs[3] - xs[1])
}
fn shaft_angle(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 * b.1 - a.1 * b.0)
        .atan2(a.0 * b.0 + a.1 * b.1)
        .abs()
        .to_degrees()
}

#[test]
fn separate_two_copies_from_one_dot() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "separate_copies",
        include_str!("../../../rustviz-plugin/tests/arrow_heads_1316.rs"),
        true,
    );
    let doc = Document::parse(&svg).unwrap();
    let a = first_segment(&doc, "o@b10_p0>_y@b10_p0@L24:arrow:copy");
    let b = first_segment(&doc, "o@b10_p0>x@b10_p0@L24:arrow:copy");
    assert!(shaft_angle(a, b) > 29.0);
}

#[test]
fn separate_aggregate_releases_on_the_same_side() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "separate_fields",
        include_str!("../../../rustviz-plugin/tests/aggregate_operand_loans_1657.rs"),
        true,
    );
    let doc = Document::parse(&svg).unwrap();
    let ids = [
        "bag>a@b18_p0@L27:arrow:static_die",
        "bag>p@b18_p1@L27:arrow:static_die",
        "bag>y@b18_p0@L27:arrow:mutable_die",
        "bag>p@b18_p1@L27:arrow:mutable_die",
        "bag>q@b18_p0@L27:arrow:mutable_die",
    ];
    for (i, a) in ids.iter().enumerate() {
        for b in &ids[i + 1..] {
            let angle = shaft_angle(first_segment(&doc, a), first_segment(&doc, b));
            assert!(angle >= 25.0, "{a} and {b} only {angle} degrees apart");
        }
    }
}

#[test]
fn separate_the_break_and_normal_approaches_to_a_join() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "separate_break",
        r#"fn main() {
    let mut queue = vec![String::from("a"), String::from("b")];
    let mut found = None;
    while let Some(item) = queue.pop() {
        if item == "a" {
            found = Some(item);
            break;
        }
        println!("skip {item}");
    }
    println!("{:?} {}", found, queue.len());
}
"#,
        true,
    );
    let doc = Document::parse(&svg).unwrap();
    let line = |id: &str| {
        let n = doc
            .descendants()
            .find(|n| n.attribute("data-rv-id") == Some(id))
            .unwrap();
        (
            coord(n, "x2") - coord(n, "x1"),
            coord(n, "y2") - coord(n, "y1"),
        )
    };
    let normal = line("found@L8-10:branch_line:full_privilege#2/line");
    let jump = line("found@L7-10:branch_line:full_privilege#3/line");
    assert!(shaft_angle(normal, jump) > 30.0);
}

fn approach_dashes(svg: &str, name: &str, row: usize) {
    let doc = Document::parse(svg).unwrap();
    let mut count = 0;
    for n in doc.descendants().filter(|n| {
        n.has_tag_name("line")
            && n.attribute("data-rv-var") == Some(name)
            && n.attribute("data-rv-exit-stub") == Some("true")
            && n.attribute("data-rv-line") == Some(row.to_string().as_str())
    }) {
        count += 1;
        assert!(
            n.attribute("style")
                .unwrap()
                .contains("stroke-dasharray: 4 4;"),
            "still available on exit"
        );
    }
    assert_eq!(count, 2);
}

#[test]
fn separate_a_return_after_both_arms_move() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "exit_from_join",
        include_str!("../../../rustviz-plugin/tests/borrow_ends_at_condition_exit_1525.rs"),
        true,
    );
    approach_dashes(&svg, "vr@b7_p3", 50);
}
#[test]
fn separate_a_nested_return_from_the_valid_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(
        dir.path(),
        "early_return",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1569_nested_return_other_arm.rs"),
        true,
    );
    approach_dashes(&svg, "vr", 6);
    let doc = Document::parse(&svg).unwrap();
    for side in ["side1", "side2"] {
        for (row, style) in [("6-7", "4 4"), ("7-8", "none")] {
            let id = format!("vr@L{row}:branch_line:full_privilege/{side}");
            let n = doc
                .descendants()
                .find(|n| n.attribute("data-rv-id") == Some(&id))
                .unwrap();
            assert!(n
                .attribute("style")
                .unwrap()
                .contains(&format!("stroke-dasharray: {style};")));
        }
    }
}

// Follow physical segments too. A connector has no hover, event or
// data-rv-id, but both its ends must still meet the adjacent paint.
fn port_id<'a, 'input>(d: &'a Document<'input>, key: &str) -> Node<'a, 'input> {
    d.descendants()
        .find(|n| n.attribute("data-rv-id") == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"))
}
fn port_ink(d: &Document<'_>, a: (f64, f64), b: (f64, f64), dashed: bool) {
    let near = |n: Node<'_, '_>, x: &str, y: &str, p: (f64, f64)| {
        (coord(n, x) - p.0).hypot(coord(n, y) - p.1) < 2.75
    };
    assert!(
        d.descendants().any(|n| n.has_tag_name("line")
            && n.attribute("x1").is_some()
            && near(n, "x1", "y1", a)
            && near(n, "x2", "y2", b)
            && n.attribute("style")
                .is_some_and(|s| s.contains("pointer-events: none")
                    && s.contains("stroke-dasharray: 4 4") == dashed)
            && n.attribute("data-rv-id").is_none()
            && n.attribute("data-tooltip-text").is_none()),
        "missing continuation {a:?} to {b:?}, dashed={dashed}"
    );
}

#[test]
fn ports_success_and_residual_are_separate() {
    inspect_turn(
        "residual_arm",
        r#"fn test(a: Option<String>, b: Option<bool>) -> Option<String> {
    if let Some(s) = a && b? {
        Some(s)
    } else {
        None
    }
}
"#,
        |d| {
            let (x, _) = continuation_point(port_id(d, "s@L2:dot:acquire+branch"));
            let (exit, _) = continuation_point(port_id(d, "s@L2:dot:owner_go_out_of_scope"));
            let pass = port_id(d, "s@L2-4:branch_line:full_privilege/side1");
            let stop = port_id(d, "s@L2:branch_line:full_privilege/side1");
            assert!((coord(pass, "x2") - x) * (exit - x) < 0.);
            assert!((coord(stop, "x2") - exit).abs() < 2.);
        },
    );
}

#[test]
fn ports_two_residuals_use_different_stops() {
    inspect_turn(
        "pair_residual",
        r#"fn test(a: Option<String>, b: Option<bool>, c: Option<bool>) -> Option<usize> {
    if let Some(s) = a && b? && c? {
        Some(s.len())
    } else {
        None
    }
}
"#,
        |d| {
            let a = port_id(d, "s@L2:dot:owner_go_out_of_scope");
            let b = port_id(d, "s@L2:dot:owner_go_out_of_scope#2");
            let (x, y) = continuation_point(a);
            let (u, v) = continuation_point(b);
            assert!((x - u).abs() >= 35. && y == v);
            assert_ne!(a.attribute("data-rv-effect"), b.attribute("data-rv-effect"));
        },
    );
}

#[test]
fn ports_while_test_reaches_the_body_only_once() {
    inspect_turn(
        "test_to_body",
        include_str!("../../../rustviz-plugin/tests/temporary_drop_early_exit.rs"),
        |d| {
            let begin = continuation_point(port_id(d, "(temporary)@b4_p0@L12:dot:acquire+branch"));
            let body = continuation_point(port_id(d, "(temporary)@b4_p0@L13:dot:branch"));
            port_ink(d, begin, body, false);
            let bypass = d
                .descendants()
                .filter(|n| {
                    n.has_tag_name("line")
                        && n.attribute("data-rv-id").is_some_and(|k| {
                            k.starts_with(
                                "(temporary)@b4_p0@L12-20:branch_line:full_privilege_gray",
                            )
                        })
                })
                .collect::<Vec<_>>();
            assert_eq!(bypass.len(), 3);
            assert!(bypass
                .iter()
                .all(|n| n.attribute("data-rv-leg") == Some("8.1")));
        },
    );
}

#[test]
fn ports_else_preserves_the_unmoved_value() {
    inspect_turn(
        "else_owned",
        r#"pub fn f(s: String, c: bool, k: u8) -> String {
    let r = if c {
        match k {
            0 => s,
            _ => String::from("z"),
        }
    } else {
        String::from("e")
    };
    r
}
"#,
        |d| {
            port_ink(d, (195., 275.), (195., 295.), false);
            port_ink(
                d,
                (195., 295.),
                continuation_point(port_id(d, "s@L9:dot:branch_join")),
                false,
            );
        },
    );
}

#[test]
fn ports_pending_result_and_owning_input_have_different_brushes() {
    inspect_turn(
        "unbound_result",
        r#"fn f(c: bool, k: u8, s: String) {
    let result = if !c {
        match k {
            0 => 'pick: {
                if s.is_empty() { break 'pick s; }
                s.clone()
            },
            1 => String::new(),
            _ => s,
        }
    } else {
        String::new()
    };
    drop(result);
}
"#,
        |d| {
            port_ink(d, (435., 515.), (435., 535.), false);
            port_ink(d, (435., 535.), (410., 545.), false);
            port_ink(d, (555., 485.), (555., 535.), true);
            port_ink(d, (555., 535.), (680., 545.), true);
        },
    );
}

#[test]
fn ports_inner_and_outer_merges_are_connected() {
    inspect_turn(
        "shared_brace",
        r#"fn f(s: String, o: Option<String>, a: bool, b: bool, c: bool, d: bool) {
    if a {
        let _r = &s;
    } else if b {
        if c {
            println!("x");
        } else if d {
            let _w = s;
        } else {
            println!("z");
        }
        if let Some(x) = &o { } else { let _z = o.as_ref(); }
    } else {
        if let Some(x) = o { println!("{x}"); }
    }
    let _i = 1;
}
"#,
        |d| {
            // The arms of `else if b` and `else` meet at a join of their
            // own on L15, just above the outer one.
            let edge = |id: &str, a: (f64, f64), b: (f64, f64), dashed: bool| {
                assert!(
                    d.descendants().any(|n| n.has_tag_name("line")
                        && n.attribute("data-rv-id").is_some_and(|s| s.starts_with(id))
                        && (coord(n, "x1") - a.0).hypot(coord(n, "y1") - a.1) < 2.75
                        && (coord(n, "x2") - b.0).hypot(coord(n, "y2") - b.1) < 2.75
                        && n.attribute("style")
                            .is_some_and(|s| s.contains("stroke-dasharray: 4 4") == dashed)),
                    "{id} {a:?} to {b:?}"
                );
            };
            edge("s@L13-15:", (145., 705.), (270., 715.), true);
            edge("s@L14-15:", (295., 705.), (270., 715.), false);
            port_ink(d, (270., 715.), (95., 725.), true);
            edge("o@L13-15:", (440., 705.), (465., 715.), true);
            edge("o@L14-15:", (490., 705.), (465., 715.), true);
            port_ink(d, (465., 715.), (390., 725.), true);
            port_ink(d, (220., 355.), (145., 365.), true);
        },
    );
}

#[test]
fn ports_partial_move_reaches_both_ends_of_nested_if() {
    inspect_turn(
        "nested_partial",
        r#"fn test(a: Option<String>, b: Option<bool>, c: bool) -> Option<usize> {
    if let Some(s) = a && b? {
        if c { drop(s); }
        Some(1)
    } else {
        None
    }
}
"#,
        |d| {
            // One straight lane past the exit, no detour beside it. (These
            // lines have words, so `port_ink` doesn't count them.)
            for (from, to) in [(105., 155.), (155., 305.), (305., 355.)] {
                assert!(
                    d.descendants().any(|n| n.has_tag_name("line")
                        && n.has_attribute("x1")
                        && (coord(n, "x1") - 70.).abs() < 2.75
                        && (coord(n, "x2") - 70.).abs() < 2.75
                        && (coord(n, "y1"), coord(n, "y2")) == (from, to)
                        && n.attribute("style")
                            .is_some_and(|s| s.contains("stroke-dasharray: 4 4"))),
                    "{from} to {to}"
                );
            }
            let words = port_id(d, "a@L2-3:branch_line:full_privilege_uninit/side1")
                .attribute("data-tooltip-text")
                .unwrap();
            assert!(words.contains("was moved out"));
            assert!(!d.descendants().any(|n| n.has_tag_name("line")
                && n.attribute("x1") == Some("82.25")
                && coord(n, "y1") < 155.
                && coord(n, "y2") > 305.));
        },
    );
}

#[test]
fn ports_macro_copy_continues_on_success() {
    inspect_turn(
        "copy_after_macro",
        r#"macro_rules! check { ($x:expr) => { { if $x.is_none() { return None; } $x? } }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#,
        |d| {
            port_ink(d, (140., 185.), (140., 235.), false);
            port_ink(d, (140., 235.), (165., 245.), false);
        },
    );
}

#[test]
fn ports_guarded_move_ends_on_its_own_arm() {
    inspect_turn(
        "guarded_field",
        r#"// combo: guard + at_bind + range_pat: an @ binding over a range with a guard copies the scalar in the guard while moving a sibling owned field only on guard success
fn route(req: (u16, String), allow_redirect: bool) -> String {
    match req {
        (code @ 300..=399, url) if allow_redirect && code != 304 => url,
        (code @ 300..=399, url) => format!("blocked-{code}:{url}"),
        (_, url) if !url.is_empty() => url,
        _ => String::new(),
    }
}

fn main() {
    let _ = route((304, String::from("/home")), true);
}
"#,
        |d| {
            let mark = port_id(d, "req.1@L6:dot:static_lend+static_reacquire+move");
            assert!(mark.attribute("data-rv-effect").unwrap().contains("Move@"));
            assert!(!d
                .descendants()
                .any(|n| n.attribute("data-rv-var") == Some("req.1")
                    && n.attribute("data-rv-kind") == Some("branch_line")
                    && n.attribute("data-rv-leg") == Some("6.2")
                    && n.attribute("data-rv-line") == Some("6")));
            // (`(_, url)` always matches. Only its guard's failure leads to `_`.)
            port_id(d, "req.1@L6:dot:static_reacquire");
        },
    );
}

#[test]
fn ports_two_moves_at_the_same_row_keep_their_own_source() {
    inspect_turn(
        "same_row_field",
        r#"// combo: guard + at_bind + range_pat: an @ binding over a range with a guard copies the scalar in the guard while moving a sibling owned field only on guard success
fn route(req: (u16, String), allow_redirect: bool) -> String {
    match req {
        (code @ 300..=399, url) if allow_redirect && code != 304 => url,
        (code @ 300..=399, url) => format!("blocked-{code}:{url}"), (_, url) => url,
    }
}

fn main() {
    let _ = route((304, String::from("/home")), true);
}
"#,
        |d| {
            for (id, part, arrow, col) in [
                (
                    "req.1@L5:dot:move",
                    "req.1@L4-5:branch_line:full_privilege/side1",
                    "req.1>url@b3_p1@L5:arrow:move",
                    "L5:C28",
                ),
                (
                    "req.1@L5:dot:move#2",
                    "req.1@L4-5:branch_line:full_privilege#3/side1",
                    "req.1>url@b3_p0@L5:arrow:move",
                    "L5:C73",
                ),
            ] {
                let dot = port_id(d, id);
                let (x, y) = continuation_point(dot);
                let end = port_id(d, part);
                assert!((coord(end, "x2") - x).hypot(coord(end, "y2") - y) < 2.);
                let fx = dot.attribute("data-rv-effect").unwrap();
                assert_eq!(Some(fx), port_id(d, arrow).attribute("data-rv-effect"));
                assert_eq!(fx.matches("Move@").count(), 1);
                assert!(dot.attribute("data-tooltip-text").unwrap().contains(col));
            }
        },
    );
}

// Check both the visible brush and the actual row transition. The
// test is independent of which sibling numbered its stroke first.
fn approach_piece<'a, 'b>(
    d: &'a Document<'b>,
    var: &str,
    leg: &str,
    from: u32,
    to: u32,
    skipped: bool,
) -> Node<'a, 'b> {
    let hit = d
        .descendants()
        .find(|n| {
            n.has_tag_name("line")
                && n.attribute("data-rv-var") == Some(var)
                && n.attribute("data-rv-leg") == Some(leg)
                && n.attribute("data-rv-kind") == Some("branch_line")
                && n.attribute("data-rv-line").and_then(|r| r.parse().ok()) == Some(from)
                && n.attribute("data-rv-line-end").and_then(|r| r.parse().ok()) == Some(to)
                && coord(*n, "x1") == coord(*n, "x2")
                && coord(*n, "y1") < coord(*n, "y2")
        })
        .unwrap_or_else(|| panic!("{var} {leg} L{from}-{to}"));
    assert_eq!(
        hit.attribute("data-rv-state").unwrap().ends_with("_gray"),
        skipped
    );
    assert_eq!(
        hit.attribute("style").unwrap_or("").contains("4 4"),
        skipped
    );
    assert_eq!(
        hit.attribute("data-tooltip-brief")
            .unwrap_or("")
            .contains("skips"),
        skipped
    );
    hit
}
fn late_arm(d: &Document<'_>, var: &str, leg: &str, jump: u32) {
    let a = approach_piece(d, var, leg, 5, jump - 1, true);
    let b = approach_piece(d, var, leg, jump - 1, jump, false);
    assert_eq!(coord(a, "x2"), coord(b, "x1"));
    assert_eq!(coord(a, "y2"), coord(b, "y1"));
}
fn late_continue(d: &Document<'_>, var: &str, leg: &str, jump: u32) {
    late_arm(d, var, leg, jump);
    let b = approach_piece(d, var, leg, jump - 1, jump, false);
    // From the `continue` on, the pass that ends has a way of its own down
    // to the closing brace.
    let c = approach_piece(d, var, leg, jump, jump + 3, false);
    assert_eq!(c.attribute("data-rv-jump"), Some("true"));
    assert_ne!(coord(c, "x1"), coord(b, "x1"));
}

#[test]
fn approach_none_skips_some_but_runs_its_continue() {
    inspect_turn(
        "late_none",
        r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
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
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"#,
        |d| {
            late_continue(d, "out", "25.2", 8);
            late_continue(d, "item", "25.2", 8);
        },
    );
}
#[test]
fn approach_late_some_skips_previous_candidates() {
    inspect_turn(
        "late_some",
        r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<&'static str>>) -> Vec<&'static str> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            None => continue,
            Some(s) if s.len() < 3 => continue,
            Some(s) if s.len() > 4 => s,
            Some(_) => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some("a"), Some("abcd")]);
}
"#,
        |d| {
            late_continue(d, "out", "25.3", 9);
            // (A copy with nothing to drop: its line ends at the `continue`.)
            late_arm(d, "item", "25.3", 9);
        },
    );
}
#[test]
fn approach_after_two_guards() {
    inspect_turn(
        "after_two_guards",
        r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<&'static str>>) -> Vec<&'static str> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 1 => continue,
            Some(s) if s.len() < 3 => continue,
            Some(s) if s.len() > 4 => s,
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some("a"), Some("abcd")]);
}
"#,
        |d| late_continue(d, "item", "25.4", 10),
    );
}
#[test]
fn approach_shared_item_keeps_loan() {
    inspect_turn(
        "shared_item",
        r#"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match &item {
            Some(s) if s.len() <= 2 => continue,
            Some(s) if s.len() == 3 => s.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"#,
        |d| {
            late_continue(d, "item", "25.3", 9);
            // (Nothing uses the borrow in this arm: `drop(item)` compiles.)
            assert_eq!(
                approach_piece(d, "item", "25.3", 8, 9, false).attribute("data-rv-state"),
                Some("full_privilege")
            );
        },
    );
}
const JUMP_GUARD: &str = r#"pub fn f(v: Vec<Option<String>>, mut a: String) -> String {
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
"#;
const LOOP_GUARD: &str = r#"pub fn f(mut v: Vec<Option<String>>) {
    while let Some(t) = v.pop() {
        match t {
            Some(x) if {
                if x.is_empty() { continue; }
                x.len() == 1
            } => break,
            _ => (),
        }
    }
}
"#;
fn reaches_guard(d: &Document<'_>, leg: &str) {
    let line = approach_piece(d, "t", leg, 3, 4, false);
    let (x, y) = continuation_point(port_id(d, "t@L4:dot:static_lend"));
    assert!((coord(line, "x2") - x).hypot(coord(line, "y2") - y) < 2.);
    assert_eq!(line.attribute("data-rv-state"), Some("full_privilege"));
    assert_eq!(
        approach_piece(d, "t", leg, 4, 5, false).attribute("data-rv-state"),
        Some("partial_privilege")
    );
}
#[test]
fn approach_first_arm_owns_until_guard_lend() {
    inspect_turn("guard_entrance", JUMP_GUARD, |d| reaches_guard(d, "18.0"));
}
#[test]
fn approach_first_arm_of_while_match() {
    inspect_turn("pop_entrance", LOOP_GUARD, |d| reaches_guard(d, "14.0"));
}
#[test]
fn approach_break_keeps_guard_view_to_transfer() {
    inspect_turn("guard_success", JUMP_GUARD, |d| {
        port_ink(
            d,
            (640., 305.),
            continuation_point(port_id(d, "t@L9:dot:exit_path_scope_end")),
            false,
        );
        port_id(d, "t>x@L9:arrow:move");
    });
}
#[test]
fn approach_while_guard_reaches_success() {
    inspect_turn("pop_success", LOOP_GUARD, |d| {
        port_ink(
            d,
            (165., 335.),
            continuation_point(port_id(d, "t@L7:dot:exit_path_scope_end")),
            false,
        );
        port_id(d, "t>x@L7:arrow:move");
    });
}

// A mutable sibling cannot give an immutable binding permission to
// write. Inspect the rendered rails, including both sides of a hollow
// line. A correct header alone would not catch a wrong owner brush.
fn sibling_brush(d: &Document<'_>, name: &str, lo: u32, hi: u32, mutable: bool) {
    let k = format!("{name}@L{lo}-{hi}:line:full_privilege");
    let mark = d
        .descendants()
        .find(|n| n.attribute("data-rv-id") == Some(&k))
        .unwrap_or_else(|| panic!("missing {k}"));
    let rails: Vec<_> = mark
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.attribute("style")
                    .is_none_or(|s| !s.contains("transparent"))
        })
        .collect();
    assert_eq!(rails.len(), if mutable { 1 } else { 2 }, "{k}");
    for n in &rails {
        assert_eq!(coord(*n, "x1"), coord(*n, "x2"));
        assert!(coord(*n, "y1") < coord(*n, "y2"));
        assert!(!n.attribute("style").unwrap_or_default().contains("4 4"));
    }
    if mutable {
        assert!(mark
            .attribute("class")
            .unwrap_or_default()
            .split_whitespace()
            .any(|w| w == "solid"));
    } else {
        assert!((coord(rails[0], "x1") - coord(rails[1], "x1")).abs() > 3.0);
        assert_eq!(coord(rails[0], "y1"), coord(rails[1], "y1"));
        assert_eq!(coord(rails[0], "y2"), coord(rails[1], "y2"));
    }
}
const DIFFERENT_BINDINGS: &str =
    include_str!("../../../rustviz-plugin/tests/nfix1_mixed_mut_header.rs");
#[test]
fn sibling_brush_shadowing_match() {
    inspect_turn("two_labels", DIFFERENT_BINDINGS, |d| {
        sibling_brush(d, "label₂", 7, 8, false);
        sibling_brush(d, "label₂", 11, 12, true);
    });
}
#[test]
fn sibling_brush_three_bindings_and_uniform_controls() {
    inspect_turn("three_bindings", DIFFERENT_BINDINGS, |d| {
        sibling_brush(d, "y", 33, 34, false);
        sibling_brush(d, "y", 37, 38, true);
        sibling_brush(d, "y", 42, 43, false);
        sibling_brush(d, "x", 21, 22, true);
        sibling_brush(d, "x", 25, 26, false);
        sibling_brush(d, "z", 50, 51, true);
        sibling_brush(d, "z", 54, 55, true);
    });
}
#[test]
fn sibling_brush_v_in_two_loops() {
    inspect_turn(
        "two_loops",
        r#"fn f(a: Vec<String>, b: Vec<String>) {
    for v in a {
        let v = v.len();
        drop(v);
    }
    for mut v in b {
        v.clear();
        let v = &v;
        let n = v.len();
    }
}
"#,
        |d| {
            sibling_brush(d, "v", 2, 3, false);
            sibling_brush(d, "v", 3, 5, false);
            sibling_brush(d, "v", 6, 7, true);
        },
    );
}
#[test]
fn sibling_brush_field_around_capture() {
    inspect_turn(
        "field_capture",
        r#"struct Rec { x: String }
fn f(a: Rec, b: Rec, flag: bool) {
    if flag {
        let x = a;
        let read = || x.x.len();
        let x = read();
        drop(x);
    } else {
        let mut x = b;
        let mut write = || x.x.clear();
        write();
        let x = x.x;
        drop(x);
    }
}
"#,
        |d| {
            for name in ["x.x", "x"] {
                sibling_brush(d, name, 4, 5, false);
                sibling_brush(d, name, 6, 8, false);
                sibling_brush(d, name, 9, 10, true);
            }
        },
    );
}
#[test]
fn sibling_brush_immutable_second() {
    inspect_turn(
        "second_immutable",
        r#"fn f(x: String, a: String, b: String, k: bool) {
    if k {
        let mut x = a;
        x.push('c');
        drop(x);
    } else {
        let x = b;
        drop(x);
    }
    drop(x);
}
"#,
        |d| {
            sibling_brush(d, "x₂", 3, 4, true);
            sibling_brush(d, "x₂", 7, 8, false);
        },
    );
}
#[test]
fn sibling_brush_individual_tuple_parts() {
    inspect_turn(
        "tuple_parts",
        r#"fn f(x: (String, String), k: bool) {
    let x = if k {
        let x = x;
        drop(x.0);
        x.1
    } else {
        let mut x = x;
        x.1.push('a');
        x.1
    };
    drop(x);
}
"#,
        |d| {
            sibling_brush(d, "x₂@b3_p1.0", 3, 4, false);
            sibling_brush(d, "x₂@b3_p1.1", 3, 5, false);
            sibling_brush(d, "x₂@b3_p1", 3, 4, false);
            sibling_brush(d, "x₂@b3_p1.0", 7, 10, true);
        },
    );
}
#[test]
fn sibling_brush_destructuring() {
    inspect_turn(
        "destructured",
        r#"struct Rec { left: String, right: String }
fn f(a: Rec, b: Rec, flag: bool) {
    let message = if flag {
        let Rec {left: message, right: ref text} = a;
        let n = text.len();
        message
    } else {
        let Rec {right: mut message, left: ref text} = b;
        message.push_str(text);
        message
    };
    drop(message);
}
"#,
        |d| {
            sibling_brush(d, "message@b6_p1", 4, 6, false);
            sibling_brush(d, "message@b6_p1", 8, 9, true);
        },
    );
}
#[test]
fn sibling_brush_raw_identifier() {
    inspect_turn(
        "raw_binding",
        r#"fn f(r#gen: String, c: bool) {
    let r#gen = if c {
        let r#gen = r#gen;
        r#gen
    } else {
        let mut r#gen = r#gen.clone();
        r#gen.push('r');
        r#gen
    };
    drop(r#gen);
}
"#,
        |d| {
            sibling_brush(d, "r#gen₂@b3_p1", 3, 4, false);
            sibling_brush(d, "r#gen₂@b3_p1", 6, 7, true);
        },
    );
}
// Independent successive blocks and the merge of two or-pattern stores.
const MORE_BINDINGS: &str = r#"fn blocks(first:String,second:String) {
    {
        let mut name = first;
        name.clear();
        drop(name);
    }
    {
        let name = second;
        drop(name);
    }
}
fn alternates(a:Result<String,String>, b: Option<String>) {
    match a {
        Ok(name) | Err(name) => {
            drop(name);
        }
    }
    if let Some(mut name) = b {
        name.clear();
    }
}
"#;
#[test]
fn sibling_brush_successive_blocks() {
    inspect_turn("successive_bindings", MORE_BINDINGS, |d| {
        sibling_brush(d, "name@b3_p0", 3, 4, true);
        sibling_brush(d, "name@b3_p0", 8, 9, false);
    });
}
#[test]
fn sibling_brush_or_pattern_stores_join() {
    inspect_turn("joined_alternatives", MORE_BINDINGS, |d| {
        sibling_brush(d, "name@b4_p1", 14, 15, false);
        sibling_brush(d, "name@b4_p1", 18, 19, true);
    });
}

// The active first arm starts at the fork, even where the guard
// releases a borrow on the same row as the jump. A subsequent sibling
// can still have a genuine dashed bypass.
fn guard_rail_arrival(d: &Document<'_>, column: &str, row: &str, lane: &str) {
    let mut ends = 0;
    for line in d.descendants().filter(|e| {
        e.attribute("data-rv-var") == Some(column)
            && e.attribute("data-rv-line-end") == Some(row)
            && e.attribute("data-rv-leg") == Some(lane)
            && e.attribute("data-rv-kind") == Some("branch_line")
            && e.has_tag_name("line")
    }) {
        assert!(!line.attribute("data-rv-state").unwrap().ends_with("_gray"));
        assert!(line
            .attribute("style")
            .unwrap()
            .contains("stroke-dasharray: none"));
        for k in ["data-tooltip-brief", "data-tooltip-text"] {
            let words = line.attribute(k).unwrap();
            assert!(!words.is_empty() && !words.contains("skips"));
        }
        if coord(line, "x1") == coord(line, "x2") {
            ends += 1;
        }
    }
    assert_eq!(ends, 2);
}

#[test]
fn guard_rail_immediate_move() {
    inspect_turn(
        "guard_commit",
        r###"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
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
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"###,
        |d| guard_rail_arrival(d, "item", "6", "25.0"),
    );
}
#[test]
fn guard_rail_immediate_copy() {
    inspect_turn(
        "guard_copy",
        r###"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<&'static str>>) -> Vec<&'static str> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() < 3 => return out,
            Some(s) if s.len() > 4 => s,
            Some(_) => return out,
            None => return out,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some("a"), Some("abcd")]);
}
"###,
        |d| guard_rail_arrival(d, "item", "6", "25.0"),
    );
}
#[test]
fn guard_rail_or_pattern() {
    inspect_turn(
        "guard_or",
        r###"// combo: guard + or_pat: a guard attached to an or-pattern borrows the bound variable on each alternative before any move in the arm body
fn pick_pair(pair: (Option<String>, Option<String>), min: usize) -> String {
    match pair {
        (Some(s), None) | (None, Some(s)) if s.len() >= min => s,
        (Some(a), Some(b)) => format!("{a}+{b}"),
        _ => String::new(),
    }
}

fn main() {
    let _ = pick_pair((Some(String::from("hi")), None), 5);
}
"###,
        |d| guard_rail_arrival(d, "pair.0", "4", "6.0"),
    );
}
#[test]
fn guard_rail_borrowed_match() {
    inspect_turn(
        "guard_borrow",
        r###"// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match &item {
            Some(s) if s.len() > 5 => continue,
            Some(s) if s.len() < 4 => s.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"###,
        |d| guard_rail_arrival(d, "item", "6", "25.0"),
    );
}
#[test]
fn guard_rail_renamed_first_binding() {
    inspect_turn(
        "guard_renamed",
        r###"

// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for maybe in items {
        let wort = match &maybe {
            Some(wort) if wort.len() < 3 => continue,
            Some(wort) if wort.len() > 4 => wort.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(wort);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"###,
        |d| guard_rail_arrival(d, "maybe", "8", "25.0"),
    );
}

const GUARD_CONFIRM: &str = r###"pub fn f(mut a: String, b: bool) {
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
"###;
fn guard_rail_piece(d: &Document<'_>, hash: &str, x: f64, start: f64, end: f64, class: &str) {
    assert_eq!(
        d.descendants()
            .filter(|n| {
                n.has_tag_name("line")
                    && n.attribute("data-hash") == Some(hash)
                    && n.attribute("class") == Some(class)
                    && coord(*n, "x1") == x
                    && coord(*n, "x2") == x
                    && coord(*n, "y1") == start
                    && coord(*n, "y2") == end
                    && n.attribute("style")
                        .is_some_and(|v| v.contains("stroke-dasharray: none"))
            })
            .count(),
        1,
        "{class} at ({x}, {start}) to {end}"
    );
}
#[test]
fn guard_rail_reference_binding_reaches_call() {
    inspect_turn("guard_reach", GUARD_CONFIRM, |d| {
        for x in [278.25, 281.75] {
            guard_rail_piece(d, "3", x, 135., 155., "hollow");
        }
    });
}
#[test]
fn guard_rail_end_of_protected_pattern() {
    inspect_turn("guard_end", GUARD_CONFIRM, |d| {
        for x in [278.25, 281.75] {
            guard_rail_piece(d, "3", x, 155., 215., "hollow");
        }
        guard_rail_piece(d, "3", 280., 215., 245., "solid");
    });
}
#[test]
fn guard_rail_after_field_write() {
    inspect_turn(
        "field_write_access",
        r###"// #2023 sibling: a doubly nested Option<Box<..>> (a node's leaf, inside the
// list), each reached through as_mut. Stack overflow before the fix.
struct Leaf { val: i32 }
struct Node { leaf: Option<Box<Leaf>>, next: Option<Box<Node>> }
fn bump_leaves(head: &mut Option<Box<Node>>) {
    let mut cur = head;
    while let Some(n) = cur.as_mut() {
        if let Some(l) = n.leaf.as_mut() {
            l.val += 1;
        }
        cur = &mut n.next;
    }
}
"###,
        |d| {
            // While `l` is in use rustc refuses even a read of `n` as a whole
            // (E0502): dots down the middle.
            assert!(d.descendants().any(|n| n.attribute("data-hash") == Some("6") && n.attribute("class") == Some("lent")
                && ["x1", "y1", "x2", "y2"].map(|key| coord(n, key)) == [320., 285., 320., 305.]));
            guard_rail_piece(d, "6", 320., 305., 325., "solid");
        },
    );
}

// This loan ends on branch selection. The release dot belongs at the
// beginning of the active line, with a distinct caption on that arm.
fn released_at_turn(d: &Document<'_>, id: &str, lane: &str, row: &str, word: &str) {
    let mut dots = d
        .descendants()
        .filter(|n| n.attribute("data-rv-id") == Some(id));
    let dot = dots.next().unwrap();
    assert!(dots.next().is_none());
    assert_eq!(dot.attribute("data-rv-event"), Some("mutable_reacquire"));
    let port = dot
        .descendants()
        .find(|n| n.has_tag_name("circle"))
        .unwrap();
    let (x, y) = (coord(port, "cx"), coord(port, "cy"));
    let mut edges = d.descendants().filter(|e| {
        e.has_tag_name("line")
            && e.attribute("data-rv-leg") == Some(lane)
            && e.attribute("data-rv-line-end") == Some(row)
            && e.attribute("data-rv-state") == Some("full_privilege")
            && coord(*e, "x1") == x
            && coord(*e, "x2") == x
    });
    let line = edges.next().unwrap();
    assert!(edges.next().is_none());
    assert_eq!(y, coord(line, "y1"));
    assert!(y < coord(line, "y2"));
    assert!(line
        .attribute("style")
        .unwrap()
        .contains("stroke-dasharray: none"));
    assert!(d.descendants().any(|e| e.has_tag_name("line")
        && e.attribute("data-rv-leg") == Some(lane)
        && e.attribute("data-rv-state") == Some("full_privilege_gray")
        && coord(e, "x2") == x
        && coord(e, "y2") == y));
    for k in ["data-tooltip-brief", "data-tooltip-text"] {
        let s = dot.attribute(k).unwrap();
        assert!(s.contains(word) && s.contains("ends"), "{s}");
    }
}

#[test]
fn arm_release_tuple() {
    inspect_turn(
        "release_tuple",
        r###"fn f(mut s: Option<(String, String)>) {
    match &mut s {
        Some((x, y)) => {
            x.clear();
            y.clear();
        }
        None => (),
    }
}
"###,
        |d| released_at_turn(d, "s@L7:dot:mutable_reacquire", "4.1", "7", "None"),
    );
}

#[test]
fn arm_release_reference() {
    inspect_turn(
        "release_reference",
        r###"pub fn f() {
    let mut opt = Some(String::from("a"));
    match &mut opt {
        Some(x) => x.push('!'),
        None => {}
    }
    if let Some(y) = opt.as_mut() {
        *y = String::from("z");
    }
    println!("{:?}", opt);
}
"###,
        |d| released_at_turn(d, "opt@L5:dot:mutable_reacquire", "14.1", "5", "None"),
    );
}

#[test]
fn arm_release_iter() {
    inspect_turn(
        "release_iter",
        r###"// #1399: an iterator over a `Vec<&String>` kept in a local, or passed
// through adapters, points into refs, as `refs.iter_mut().next()
// .unwrap()` does (#1395): `it` is an `IterMut<'a, &String>` whose `'a`
// borrows refs mutably; the `&String`s in refs borrow a1, but `it` and
// the `el` taken out of it reach a1 only through refs. They were drawn
// borrowing a1 too, mutably ("so it may borrow from either"), though
// a1 is only ever lent immutably, to refs.
fn local() {
    let a1 = String::from("a1");
    let t1 = String::from("t1");
    let mut refs = vec![&a1];
    let mut it = refs.iter_mut();
    let el = it.next().unwrap();
    *el = &t1;
    println!("{:?}", refs);
}

// Adapters, with no local and in one.
fn adapters() {
    let a1 = String::from("a1");
    let t1 = String::from("t1");
    let mut refs = vec![&a1];
    let el = refs.iter_mut().rev().next().unwrap();
    *el = &t1;
    let e2 = refs.iter_mut().skip(0).next().unwrap();
    *e2 = &a1;
    let mut it = refs.iter_mut().skip(0).take(2).rev();
    let e3 = it.next().unwrap();
    *e3 = &t1;
    println!("{:?}", refs);
}

// `if let`, `while let`, `match`, `let ... else` on `it.next()`.
fn patterns() {
    let a1 = String::from("a1");
    let t1 = String::from("t1");
    let mut refs = vec![&a1];
    let mut it = refs.iter_mut();
    if let Some(el) = it.next() {
        *el = &t1;
    }
    let mut it2 = refs.iter_mut();
    while let Some(e2) = it2.next() {
        *e2 = &a1;
    }
    let mut it3 = refs.iter_mut();
    match it3.next() {
        Some(e3) => *e3 = &t1,
        None => {}
    }
    let mut it4 = refs.iter_mut();
    let Some(e4) = it4.next() else { return };
    *e4 = &a1;
    println!("{:?}", refs);
}

// Moved to another variable, kept in an `Option`, `nth`, `by_ref`,
// `enumerate`, `peekable`, `into_iter` on `&mut refs`.
fn more() {
    let a1 = String::from("a1");
    let t1 = String::from("t1");
    let mut refs = vec![&a1];
    let it = refs.iter_mut();
    let mut it2 = it;
    let el = it2.next().unwrap();
    *el = &t1;
    let mut it3 = refs.iter_mut();
    let o = it3.next();
    if let Some(e2) = o {
        *e2 = &a1;
    }
    let mut it4 = refs.iter_mut();
    let e3 = it4.nth(0).unwrap();
    *e3 = &t1;
    let mut it5 = refs.iter_mut();
    let e4 = it5.by_ref().next().unwrap();
    *e4 = &a1;
    let mut it6 = refs.iter_mut().enumerate();
    let (i, e5) = it6.next().unwrap();
    *e5 = &t1;
    let mut it7 = refs.iter_mut().peekable();
    let e6 = it7.next().unwrap();
    *e6 = &a1;
    let mut it8 = (&mut refs).into_iter();
    let e7 = it8.next().unwrap();
    *e7 = &t1;
    println!("{} {:?}", i, refs);
}

fn set<'a>(el: &mut &'a String, t: &'a String) {
    *el = t;
}

// A call argument, a write through the reference with no variable, an
// array, a `Vec<&mut String>`.
fn other() {
    let mut a1 = String::from("a1");
    let t1 = String::from("t1");
    let a2 = String::from("a2");
    let mut refs = vec![&a2];
    let mut it = refs.iter_mut();
    set(it.next().unwrap(), &t1);
    let mut it2 = refs.iter_mut();
    *it2.next().unwrap() = &a2;
    let mut arr = [&a2];
    let mut it3 = arr.iter_mut();
    let el = it3.next().unwrap();
    *el = &t1;
    let mut muts = vec![&mut a1];
    let mut it4 = muts.iter_mut();
    let e2 = it4.next().unwrap();
    e2.push('x');
    println!("{:?} {:?} {:?}", refs, arr, muts);
}

fn main() {
    local();
    adapters();
    patterns();
    more();
    other();
}
"###,
        |d| {
            released_at_turn(
                d,
                "refs@b5_p2@L49:dot:mutable_reacquire",
                "111.1",
                "49",
                "None",
            )
        },
    );
}

#[test]
fn arm_release_repoint() {
    inspect_turn(
        "release_repoint",
        r###"// Known bug, from the closed 2.x fix PRs (cx/hedge-f3); kept as a RustViz 3 regression case.
// Issue(s): #1626 (see known_bugs/README.md for what main draws wrong).
fn main() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let mut r = &mut a;
    let Some(_) = std::env::args().nth(1) else {
        r = &mut b;
        return;
    };
    *r = String::new();
}

// The last arm visited returns. Either of the other two can reach the write.
fn match_write(choice: u8) {
    let mut left = String::from("left");
    let mut right = String::from("right");
    let mut leaving = String::from("leaving");
    let mut cursor = &mut left;
    match choice {
        0 => (),
        1 => { cursor = &mut right; }
        _ => {
            cursor = &mut leaving;
            return;
        }
    }
    *cursor = String::new();
}
"###,
        |d| released_at_turn(d, "left@L22:dot:mutable_reacquire", "37.1", "22", "1 arm"),
    );
}

#[test]
fn arm_release_call() {
    inspect_turn(
        "release_call",
        r###"// A binding inside the initializer of a `let` of the same name (`let n =
// match o { Some(n) => n, .. }`) gets a column of its own: on a shared
// column the outer n had no line from its initialization (#1201).
// A binding by reference into what a call's returned reference points to
// borrows what the call borrowed, not the function (#1222).
// (#1239: `let v = match o { Some(v) => v, None => String::new() };`
// panicked.)
fn get(o: &Option<String>) -> &Option<String> { o }
fn get_mut(o: &mut Option<String>) -> &mut Option<String> { o }
fn pick<'a>(a: &'a Option<String>, b: &'a Option<String>) -> &'a Option<String> {
    if a.is_some() { a } else { b }
}

fn arm(o: Option<usize>) -> usize {
    let s = String::from("s");
    let w = &s;
    let n = match o {
        Some(n) => n,
        None => return w.len(),
    };
    w.len() + n
}

fn arm_string(opt: Option<String>) {
    let s = String::from("s");
    let x = match opt {
        Some(x) => x,
        None => {
            drop(s);
            return;
        }
    };
    println!("{} {}", x, s);
}

// A `None` arm that doesn't leave: main panicked here (#1239).
fn arm_value(o: Option<String>) {
    let v = match o { Some(v) => v, None => String::new() };
    println!("{}", v);
}

fn if_let_init(o: Option<String>) {
    let y = if let Some(y) = o { y } else { String::new() };
    println!("{}", y);
}

fn block_init() {
    let b = {
        let b = String::from("b");
        b
    };
    println!("{}", b);
}

fn call_scrutinee() {
    let o = Some(String::from("a"));
    match get(&o) {
        Some(x) => println!("{}", x),
        None => {}
    }
    if let Some(z) = get(&o) {
        println!("{}", z);
    }
    let mut m = Some(String::from("m"));
    match get_mut(&mut m) {
        Some(mx) => mx.push('!'),
        None => {}
    }
    let a = Some(String::from("p"));
    let b = Some(String::from("q"));
    if let Some(pq) = pick(&a, &b) {
        println!("{}", pq);
    }
}

fn main() {
    println!("{}", arm(Some(1)));
    arm_string(Some(String::from("x")));
    arm_value(None);
    if_let_init(None);
    block_init();
    call_scrutinee();
}
"###,
        |d| released_at_turn(d, "m@L67:dot:mutable_reacquire", "139.1", "67", "None"),
    );
}

#[test]
fn arm_release_fields() {
    inspect_turn(
        "release_fields",
        r###"// A reference field of a struct bound by a pattern (`x.part: &str`) is
// a reference, not an owner. It holds the reference the matched value
// held (here, a borrow of `s` made on line 10), so it borrows `s` (#692).
// `w` mixes a `&s` and a `&mut k`, which `w` holds with their own kinds (#708).
struct E<'a> { part: &'a str, n: i32 }
struct W<'a> { e: E<'a>, m: &'a mut i32 }

fn main() {
    let s = String::from("hi there");
    let o = Some(E { part: &s[3..], n: 2 });
    if let Some(x) = o {
        let q = x.part;
        println!("{} {}", q, x.n);
    }
    let mut k = 1;
    let w = Some(W { e: E { part: &s, n: 1 }, m: &mut k });
    match w {
        Some(y) => println!("{} {}", y.e.part, y.m),
        None => {}
    }
    println!("{}", k);
}
"###,
        |d| released_at_turn(d, "k@L19:dot:mutable_reacquire", "127.1", "19", "None"),
    );
}

#[test]
fn arm_release_guarded() {
    inspect_turn(
        "release_guarded",
        r###"// #1527: `let r2 = r;` in a `match` arm, r a reborrow through m, both
// last used there. r2's end is drawn on the line's row and r's (with m's
// own end) on a row below it, but the arm's events stayed in their
// visit order, r's ends first: m's states ran back up from the lower
// row, its column stopped at the lower dot and its dashed "borrow has
// ended" rest began a row further down, in mid-air. Now the rest starts
// at that dot. r2 is a copy of r and the last holder of their loan on the
// `0` path (r isn't used on it again), so between the two dots m is no
// longer shared: rustc accepts `m.clear()` right after `let _r2 = r;`.
fn mutable() {
    let c = 1;
    let mut s = String::from("hi");
    let m = &mut s;
    let r = &*m;
    match c {
        0 => {
            let _r2 = r;
        }
        _ => {
            println!("{}", r);
        }
    }
}
fn shared() {
    let c = 1;
    let s = String::from("hi");
    let m = &s;
    let r = &*m;
    match c {
        0 => {
            let _r2 = r;
        }
        _ => {
            println!("{}", r);
        }
    }
}
fn option_arm() {
    let o = Some(1);
    let mut s = String::from("hi");
    let m = &mut s;
    let r = &*m;
    match o {
        Some(_) => {
            let _r2 = r;
            println!("x");
        }
        None => {
            println!("{}", r);
        }
    }
}
fn id<T>(t: T) -> T {
    t
}
fn maybe(s: String) -> Option<String> {
    Some(s)
}
// The generator's program (seed 202, bucket 01): a guarded arm.
fn guarded() {
    let mut s2 = String::from("hey");
    let s3 = s2.clone();
    let o = maybe(id(s3));
    let m = &mut s2;
    let r = &*m;
    match o {
        Some(x) if x.len() > 1 => {
            let mut _r2 = r;
        }
        Some(_) => {
            let _s4 = format!("{}!", r);
        }
        None => {
        }
    }
}
fn main() {
    mutable();
    shared();
    option_arm();
    guarded();
}
"###,
        |d| released_at_turn(d, "s2@L73:dot:mutable_reacquire", "42.2", "73", "None"),
    );
}

#[test]
fn arm_release_literal() {
    inspect_turn(
        "release_literal",
        r###"struct E<'a> { part: &'a str, n: i32 }
struct W<'a> { e: E<'a>, m: &'a mut i32 }
fn main() {
    let s = String::from("hi there");
    let mut k = 1;
    let w = Some(W { e: E { part: &s, n: 1 }, m: &mut k });
    println!("{}", s);
    match w {
        Some(y) => println!("{} {}", y.e.part, y.m),
        None => {}
    }
    println!("{}", k);
}
"###,
        |d| released_at_turn(d, "k@L10:dot:mutable_reacquire", "79.1", "10", "None"),
    );
}
// The outer path goes straight past this whole decision. Its vertical
// stroke must clear the inner fork as well as the returning shoulder.
fn outside_decision(d: &Document<'_>, span: &str, inner: &str) {
    let a = port_id(d, span);
    let b = port_id(d, &format!("{span}#2"));
    let c = port_id(d, &format!("{span}#3"));
    let u = port_id(d, inner);
    let x = coord(b, "x1");
    assert_eq!(x, coord(b, "x2"));
    assert!(x >= coord(u, "x1") + 10.0);
    assert!(coord(b, "y1") < coord(u, "y1") && coord(u, "y2") < coord(b, "y2"));
    assert_eq!(coord(a, "x2"), x);
    assert_eq!(coord(c, "x1"), x);
    assert_eq!(coord(a, "x1"), coord(c, "x2"));
    for edge in [a, b, c] {
        assert_eq!(edge.attribute("data-rv-jump"), Some("true"));
        assert_eq!(edge.attribute("data-rv-rule"), Some("loop_exit"));
    }
}
#[test]
fn outer_bypass_with_back_edge() {
    inspect_turn(
        "outer_back",
        include_str!("../../../rustviz-plugin/tests/loop_back_edge_move_992.rs"),
        |d| {
            outside_decision(
                d,
                "t@L39-47:branch_line:full_privilege_uninit",
                "t@L42-45:branch_line:full_privilege_gray#2/line",
            );
        },
    );
}
#[test]
fn outer_bypass_with_drop_flag() {
    inspect_turn(
        "outer_flag",
        include_str!("../../../rustviz-plugin/tests/loop_drop_flags_1026.rs"),
        |d| {
            outside_decision(
                d,
                "t@L84-92:branch_line:full_privilege_uninit",
                "t@L87-90:branch_line:full_privilege_gray#2/line",
            );
        },
    );
}
#[test]
fn outer_bypass_separate_break() {
    inspect_turn(
        "outer_break",
        include_str!("../../../rustviz-plugin/tests/loop_move_before_break_980.rs"),
        |d| {
            outside_decision(
                d,
                "y@L82-88:branch_line:full_privilege",
                "y@L83-86:branch_line:full_privilege_gray#2/line",
            );
        },
    );
}
#[test]
fn outer_bypass_separate_temporary() {
    inspect_turn(
        "outer_temp",
        include_str!("../../../rustviz-plugin/tests/temporary_drop_early_exit.rs"),
        |d| {
            let prefix = "(temporary)@b4_p0@L12-20:branch_line:full_privilege_gray";
            let a = port_id(d, &format!("{prefix}/line"));
            let b = port_id(d, &format!("{prefix}#2/line"));
            let c = port_id(d, &format!("{prefix}#3/line"));
            let drop = continuation_point(port_id(
                d,
                "(temporary)@b4_p0@L14:dot:owner_go_out_of_scope",
            ));
            let ret = port_id(
                d,
                "(temporary)@b4_p0@L19-20:branch_line:full_privilege#2/line",
            );
            let x = coord(b, "x1");
            assert!(x + 10.0 <= drop.0);
            assert!(coord(c, "x1") < coord(ret, "x2") && coord(ret, "x2") < coord(ret, "x1"));
            assert_eq!(coord(a, "x2"), x);
            assert_eq!(coord(c, "x1"), x);
            assert_eq!(coord(a, "x1"), coord(c, "x2"));
            assert_eq!(coord(ret, "y2"), coord(c, "y2"));
            for edge in [a, b, c] {
                assert_eq!(edge.attribute("data-rv-leg"), Some("8.1"));
                assert!(edge.attribute("style").unwrap().contains("4 4"));
            }
        },
    );
}

// A pattern comparison does not necessarily reach the binding. The
// shared tests and the transfer are different occurrences on this row.
#[test]
fn match_position_tests_before_binding() {
    inspect_turn(
        "range_tests",
        r#"// combo: guard + at_bind + range_pat: an @ binding over a range with a guard copies the scalar in the guard while moving a sibling owned field only on guard success
fn route(req: (u16, String), allow_redirect: bool) -> String {
    match req {
        (code @ 300..=399, url) if allow_redirect && code != 304 => url,
        (code @ (300..=319 | 360..=399), url) => format!("blocked-{code}:{url}"),
        (_, url) => url,
    }
}

fn main() {
    let _ = route((304, String::from("/home")), true);
}
"#,
        |d| {
            let tests = port_id(d, "req.0@L5:dot:duplicate");
            let bind = port_id(d, "req.0@L5:dot:duplicate#2");
            let (x, y) = continuation_point(tests);
            let (u, v) = continuation_point(bind);
            assert_eq!(x, u);
            assert!(y + 10.0 < v && v - y < 15.0);
            let fx = tests.attribute("data-rv-effect").unwrap();
            assert_eq!(fx.matches("Copy@").count(), 4);
            assert!(!fx.contains("bb9[1]"));
            assert!(tests.attribute("data-tooltip-text").is_none());
            assert_eq!(bind.attribute("data-rv-effect"), Some("Copy@bb9[1]/_1.0"));
            assert!(bind
                .attribute("data-tooltip-text")
                .unwrap()
                .contains("Copy from req.0 to code"));
        },
    );
}

#[test]
fn match_position_two_partial_moves() {
    inspect_turn(
        "partial_move_ports",
        r#"// combo: guard + at_bind + range_pat: an @ binding over a range with a guard copies the scalar in the guard while moving a sibling owned field only on guard success
fn route(req: (u16, String), allow_redirect: bool) -> String {
    match req {
        (code @ 300..=399, url) if allow_redirect && code != 304 => url,
        (code @ 300..=399, url) => format!("blocked-{code}:{url}"), (_, url) => url,
    }
}

fn main() {
    let _ = route((304, String::from("/home")), true);
}
"#,
        |d| {
            let mut last = None;
            for (suffix, leg, at, edge) in [
                ("", "6.1", "5.3", "#4"),
                ("+branch_join", "6.2", "1.1", "#6"),
            ] {
                let dot = port_id(d, &format!("req@L5:dot:move{suffix}"));
                let handle = dot.attribute("data-rv-mark").unwrap();
                let (x, y) = continuation_point(dot);
                if let Some(u) = last {
                    assert!(x > u);
                }
                last = Some(x);
                let line = port_id(
                    d,
                    &format!("req@L4-5:branch_line:full_privilege{edge}/side1"),
                );
                assert!((coord(line, "x2") - x).hypot(coord(line, "y2") - y) < 2.);
                assert!(handle.contains(&format!(";g={leg};")));
                assert!(handle.contains(&format!(";at={at}")));
                assert!(dot
                    .attribute("data-tooltip-text")
                    .unwrap()
                    .contains("Moving req.1 out"));
            }
        },
    );
}
fn check_jump_elbows(d: &Document<'_>, prefix: &str) {
    for suffix in ["", "#2", "#3"] {
        let line = port_id(d, &format!("{prefix}{suffix}"));
        assert_eq!(line.attribute("data-rv-jump"), Some("true"));
        assert_eq!(line.attribute("stroke-linecap"), Some("round"));
    }
}
#[test]
fn match_position_dead_else() {
    inspect_turn(
        "jump_assignment",
        include_str!("../../../rustviz-plugin/tests/edition2024/dead_else_987.rs"),
        |d| {
            check_jump_elbows(d, "h@L44-46:line:full_privilege");
        },
    );
}
#[test]
fn match_position_jump_around_loop() {
    inspect_turn(
        "jump_around_loop",
        r#"// combo: labeled_loop + option_box + val_jump: walking Option<Box<Node>> in a labeled loop and breaking with a moved field frees the current Box shell on exit
struct Node {
    val: String,
    next: Option<Box<Node>>,
}

fn find_prefix(mut cur: Option<Box<Node>>, prefix: &str) -> Option<String> {
    'walk: loop {
        let Some(node) = cur else {
            break 'walk None;
        };
        if node.val.starts_with(prefix) {
            break 'walk Some(node.val);
        }
        cur = node.next;
    }
}

fn main() {
    let n = Box::new(Node { val: String::from("ok_1"), next: None });
    let _ = find_prefix(Some(n), "ok");
}
"#,
        |d| {
            check_jump_elbows(d, "cur@L10-16:branch_line:full_privilege");
        },
    );
}

// The merge after the repeating path cannot assume the intact
// value seen on that path. Either mixed break may have moved it.
fn after_mixed_break(d: &Document<'_>, dot: &str, next: &str) {
    let (x, y) = continuation_point(port_id(d, dot));
    let rails = port_id(d, next);
    let mut count = 0;
    for line in rails
        .descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("x1").is_some())
    {
        assert_eq!(coord(line, "y1"), y);
        assert!((coord(line, "x1") - x).abs() < 2.);
        assert!(line.attribute("style").unwrap().contains("4 4"));
        count += 1;
    }
    assert_eq!(count, 2);
}
#[test]
fn carry_path_labeled_exit() {
    inspect_turn(
        "label_exit",
        r#"fn f(a: bool, b: bool) {
    let s = String::from("a");
    'outer: loop {
        loop {
            if a {
                drop(s);
                break 'outer;
            }
            if b {
                break 'outer;
            }
        }
    }
}
fn main() { f(true, false); }
"#,
        |d| {
            after_mixed_break(
                d,
                "s@L13:dot:branch_join",
                "s@L13-14:line:full_privilege_uninit",
            )
        },
    );
}
#[test]
fn carry_path_nested_break_return() {
    inspect_turn(
        "mixed_loop",
        include_str!("../../../rustviz-plugin/tests/loop_break_join_1296.rs"),
        |d| {
            let after = "s@L51-52:line:full_privilege_uninit";
            after_mixed_break(d, "s@L51:dot:branch_join", after);
            // The join says nothing itself, the line out of it says why.
            let words = port_id(d, after).attribute("data-tooltip-text").unwrap();
            assert!(words.contains("may have been moved out on an earlier path"));
        },
    );
}
#[test]
fn carry_path_last_staged_receipt() {
    inspect_turn(
        "staged_join",
        include_str!("../../../rustviz-plugin/tests/p4_note_review.rs"),
        |d| {
            for (name, event) in [
                ("r@b28_p0", "static_borrow+acquire"),
                ("r@b28_p0.0", "acquire"),
            ] {
                let a = port_id(d, &format!("{name}@L87:dot:{event}"));
                let b = port_id(d, &format!("{name}@L87:dot:branch_join"));
                port_ink(d, continuation_point(a), continuation_point(b), true);
            }
        },
    );
}
#[test]
fn carry_path_drop_holder_waits_for_store() {
    inspect_turn(
        "holder_rhs",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1778_drop_holder_moved_in_rhs.rs"),
        |d| {
            let a = continuation_point(port_id(d, "h.0@L11:dot:static_borrow"));
            let b = continuation_point(port_id(d, "h.0@L14:dot:loan_end+acquire+branch_join"));
            let turn = (a.0, b.1 - 10.0);
            port_ink(d, a, turn, true);
            port_ink(d, turn, b, true);
        },
    );
}
#[test]
fn carry_path_released_before_repoint() {
    inspect_turn(
        "reborrow_released",
        include_str!("../../../rustviz-plugin/tests/shapes/str8_loop_repoint_bottom_read_top.rs"),
        |d| {
            let a = port_id(d, "r@b6_p1@L26:dot:mutable_reacquire");
            let b = port_id(d, "r@b6_p1@L27:dot:mutable_borrow+acquire");
            port_ink(d, continuation_point(a), continuation_point(b), false);
        },
    );
}

// The chosen value exits. The assignment below the break reaches
// the next iteration, never the return directly.
const CHOOSE_ON_BREAK: &str = r#"pub fn f(mut v: Vec<String>, mut s: String) -> String {
    loop {
        let old = s;
        let Some(x) = v.pop() else {
            return old;
        };
        if x == old {
            s = x;
            break;
        }
        s = old;
    }
    s
}
"#;
#[test]
fn break_route_previous_assignment_exits() {
    inspect_turn("choose_exit", CHOOSE_ON_BREAK, |d| {
        let (x, y) = continuation_point(port_id(d, "s@L8:dot:acquire"));
        let (_, end) = continuation_point(port_id(d, "s@L13:dot:move"));
        let edge = port_id(d, "s@L12-13:line:full_privilege");
        let line = edge
            .descendants()
            .find(|n| n.has_tag_name("line") && n.attribute("x1").is_some())
            .unwrap();
        let bend = (coord(line, "x1"), coord(line, "y1"));
        assert!(bend.0 < x - 8.0);
        assert_eq!(coord(line, "y2"), end);
        port_ink(d, (x, y + 30.), (bend.0, y + 40.), false);
        port_ink(d, (bend.0, y + 40.), bend, false);
    });
}
#[test]
fn break_route_moved_before_departure() {
    inspect_turn("moved_break", CHOOSE_ON_BREAK, |d| {
        let (_, cut) = continuation_point(port_id(d, "s@L8:dot:acquire"));
        let end = continuation_point(port_id(d, "x@L9:dot:exit_path_move+exit_path_scope_end"));
        let rail = port_id(d, "x@L7-9:branch_line:full_privilege#2/side1");
        let line = rail
            .descendants()
            .find(|n| n.has_tag_name("line") && n.attribute("x1").is_some())
            .unwrap();
        assert_eq!(coord(line, "y2"), cut);
        port_ink(d, (end.0, cut), end, true);
    });
}
#[test]
fn break_route_skips_return_and_drop() {
    inspect_turn(
        "kept_ret",
        include_str!("../../../rustviz-plugin/tests/loop_exit_kept_1000.rs"),
        |d| {
            let (x, y) = continuation_point(port_id(d, "r@L38:dot:exit_path_scope_end"));
            let side = port_id(d, "r@L34-35:branch_line:full_privilege#2/side1");
            let end = side
                .descendants()
                .find(|n| n.has_tag_name("line") && n.attribute("x1").is_some())
                .unwrap();
            let leg = (coord(end, "x2"), coord(end, "y2"));
            assert!(leg.0 < x - 10.);
            port_ink(d, leg, (leg.0, y), false);
            let after = port_id(d, "r@L38-39:line:full_privilege");
            let diagonal = after
                .descendants()
                .find(|n| n.has_tag_name("line") && n.attribute("x1").is_some())
                .unwrap();
            assert!((coord(diagonal, "x1") - leg.0).abs() < 4.);
            assert!((coord(diagonal, "x2") - x).abs() < 3.);
            assert!(!d.descendants().any(|n| n
                .attribute("data-rv-id")
                .is_some_and(|k| k.starts_with("r@L35:stop_bar"))));
        },
    );
}

fn fork_rails<'a, 'i>(d: &'a Document<'i>, key: &str) -> Vec<Node<'a, 'i>> {
    let lines = port_id(d, key)
        .descendants()
        .filter(|n| n.has_tag_name("line") && n.attribute("x1").is_some())
        .collect::<Vec<_>>();
    assert!(!lines.is_empty());
    lines
}
fn fork_dashed(d: &Document<'_>, key: &str) {
    for n in fork_rails(d, key) {
        assert!(n.attribute("style").unwrap().contains("4 4"));
    }
}

#[test]
fn fork_path_partial_pair() {
    inspect_turn(
        "partial_pair",
        include_str!("../../../rustviz-plugin/tests/enum_payload_destructure_temp.rs"),
        |d| {
            for side in [1, 2] {
                fork_dashed(
                    d,
                    &format!("(temporary)@L7-9:branch_line:full_privilege_uninit/side{side}"),
                );
            }
            port_id(d, "(temporary)@L7:branch_line:full_privilege/side1");
        },
    );
}
#[test]
fn fork_path_partial_tuple() {
    inspect_turn(
        "partial_tuple",
        include_str!("../../../rustviz-plugin/tests/scrutinee_literal_temps_954.rs"),
        |d| {
            fork_dashed(
                d,
                "(temporary_2)@L27-29:branch_line:full_privilege_uninit/side1",
            );
            fork_dashed(
                d,
                "(temporary_4)@L34-35:branch_line:full_privilege_uninit/side1",
            );
            port_id(d, "(temporary_4)@L34-35:branch_line:full_privilege/side1");
        },
    );
}
#[test]
fn fork_path_while_let_owner() {
    inspect_turn(
        "while_owner",
        include_str!("../../../rustviz-plugin/tests/scrutinee_temp_split_1386.rs"),
        |d| {
            for k in ["128-131:line", "133-134:line", "132-134:branch_line"] {
                fork_dashed(
                    d,
                    &format!("(temporary)@b24_p11@L{k}:full_privilege_uninit"),
                );
            }
        },
    );
}
#[test]
fn fork_path_after_chain_move() {
    inspect_turn(
        "guard_fallback",
        r#"fn f(a: Option<String>, b: Option<String>) {
    if let Some(x) = a
        && !x.is_empty()
        && let Some(y) = b
        && x != y {
        drop((x,y));
    } else {
        let k = 0;
    }
}
"#,
        |d| {
            let (_, moved) = continuation_point(port_id(d, "b@L4:dot:move"));
            let side = fork_rails(d, "b@L3-5:branch_line:full_privilege/side1")[0];
            assert_eq!(coord(side, "y2"), moved);
            let x = coord(side, "x2");
            port_ink(d, (x, moved), (x, moved + 30.), true);
        },
    );
}
#[test]
fn fork_path_ok_move_or_err_drop() {
    inspect_turn(
        "ok_or_err",
        include_str!("../../../rustviz-plugin/tests/scrutinee_temp_split_1386.rs"),
        |d| {
            let (x, y) = continuation_point(port_id(d, "(temporary)@b22_p9@L110:dot:move"));
            let leg = fork_rails(d, "(temporary)@b22_p9@L110-111:line:full_privilege")[0];
            assert!(coord(leg, "x1") > x + 10.);
            assert!(coord(leg, "y1") < y && coord(leg, "y2") > y);
        },
    );
}
#[test]
fn fork_path_guarded_temporary() {
    inspect_turn(
        "guarded_temp",
        include_str!(
            "../../../rustviz-plugin/tests/edition2024/scrutinee_temp_split_chain_1386.rs"
        ),
        |d| {
            let (x, y) = continuation_point(port_id(d, "(temporary)@b4_p0@L9:dot:acquire+move"));
            let leg = fork_rails(d, "(temporary)@b4_p0@L9-11:line:full_privilege")[0];
            assert!(coord(leg, "x1") > x + 10.);
            let adjacent = |node: Node<'_, '_>| {
                node.has_tag_name("line")
                    && node.attribute("x1").is_some()
                    && node
                        .attribute("style")
                        .is_some_and(|s| s.contains("pointer-events: none"))
            };
            // It is received and moved on one row: both ways part at that
            // dot, and nothing of the temporary is above it.
            assert!(d.descendants().any(|n| adjacent(n)
                && (coord(n, "x1") - x).hypot(coord(n, "y1") - y) < 3.
                && coord(n, "x2") > x + 10.));
            assert!(!d.descendants().any(|n| adjacent(n)
                && (coord(n, "x2") - x).abs() < 3. && coord(n, "y2") == y));
        },
    );
}
#[test]
fn fork_path_mutually_exclusive_drops() {
    inspect_turn(
        "early_drop",
        include_str!("../../../rustviz-plugin/tests/if_let_temp_exit_fork_1360.rs"),
        |d| {
            for (name, early, late) in [
                ("b9_p5", 69, "72:dot:temporary_drop"),
                ("b12_p8", 107, "109:dot:owner_go_out_of_scope"),
            ] {
                let key = format!("(temporary)@{name}@L");
                let a = continuation_point(port_id(d, &format!("{key}{early}:dot:exit_path_drop")));
                let (x, _) = continuation_point(port_id(d, &format!("{key}{late}")));
                assert!((a.0 - x).abs() > 10.);
                port_ink(d, (x, a.1 - 30.), a, false);
            }
        },
    );
}
#[test]
fn fork_path_kept_both_bends() {
    inspect_turn(
        "kept_turn",
        include_str!("../../../rustviz-plugin/tests/loop_exit_kept_1000.rs"),
        |d| {
            for bend in fork_rails(d, "r@L38-39:line:full_privilege") {
                for (ax, ay, bx, by) in [("x1", "y1", "x2", "y2"), ("x2", "y2", "x1", "y1")] {
                    assert!(d.descendants().any(|n| n.has_tag_name("line")
                        && n.attribute("x1").is_some()
                        && coord(n, "x1") == coord(n, "x2")
                        && coord(n, bx) == coord(bend, ax)
                        && coord(n, by) == coord(bend, ay)));
                }
            }
        },
    );
}
#[test]
fn fork_path_nested_borrow_inputs() {
    inspect_turn(
        "nested_borrows",
        include_str!("../../../rustviz-plugin/tests/branch_extended_temp_1397.rs"),
        |d| {
            let a = continuation_point(port_id(d, "r@b10_p1@L39:dot:static_borrow"));
            let b = continuation_point(port_id(d, "r@b10_p1@L41:dot:static_borrow"));
            let end = continuation_point(port_id(d, "r@b10_p1@L42:dot:acquire"));
            port_ink(d, b, end, true);
            assert!(d.descendants().any(|n| n.has_tag_name("line")
                && n.attribute("x1").is_some()
                && n.attribute("style")
                    .is_some_and(|s| s.contains("4 4") && s.contains("pointer-events: none"))
                && coord(n, "x1") < a.0 - 10.
                && coord(n, "y1") < b.1
                && coord(n, "y2") > b.1));
        },
    );
}

#[test]
fn tip_clearance_kept_arm() {
    inspect_turn(
        "kept_head",
        include_str!("../../../rustviz-plugin/tests/loop_exit_kept_1000.rs"),
        |d| {
            let arm = port_id(d, "r@L34-35:branch_line:full_privilege#2/side1");
            let rail = arm
                .descendants()
                .find(|n| n.has_tag_name("line") && n.attribute("x1").is_some())
                .unwrap();
            let arrow = port_id(d, "r>drop@L37:arrow:move");
            let head = arrow
                .descendants()
                .find(|n| n.has_tag_name("polygon"))
                .unwrap();
            let xs: Vec<f64> = head
                .attribute("points")
                .unwrap()
                .split_whitespace()
                .map(|p| p.split_once(',').unwrap().0.parse().unwrap())
                .collect();
            assert!(xs.iter().all(|x| *x < coord(rail, "x2") - 2.));
            let icon = port_id(d, "r>drop@L37:fn:move");
            assert!((xs[1] - coord(icon, "x") - 7.25).abs() < 0.1);
        },
    );
}

#[test]
fn plain_move_tuple_literal() {
    inspect_turn(
        "plain_literal",
        include_str!("../../../rustviz-plugin/tests/edition2024/irrefutable_iflet_literal_981.rs"),
        |d| {
            for (body, spans) in [
                ("b4_p0", &["10-11", "11-12"][..]),
                ("b6_p1", &["23-24", "24-25", "25-26"][..]),
                ("b7_p2", &["31-32", "32-33"][..]),
            ] {
                for span in spans {
                    fork_dashed(
                        d,
                        &format!("(temporary)@{body}@L{span}:line:full_privilege_uninit"),
                    );
                }
            }
            port_id(d, "(temporary)@b4_p0@L12:dot:temporary_drop");
        },
    );
}

#[test]
fn plain_move_dead_else() {
    inspect_turn(
        "plain_else",
        include_str!("../../../rustviz-plugin/tests/edition2024/dead_else_987.rs"),
        |d| {
            for span in ["20-21", "21-22"] {
                fork_dashed(
                    d,
                    &format!("(temporary)@L{span}:line:full_privilege_uninit"),
                );
            }
        },
    );
    inspect_turn(
        "plain_drop",
        include_str!("../../../rustviz-plugin/tests/edition2024/dead_else_review_1873.rs"),
        |d| {
            for span in ["72-73", "73-74"] {
                fork_dashed(
                    d,
                    &format!("(temporary)@b15_p1@L{span}:line:full_privilege_uninit"),
                );
            }
        },
    );
}

#[test]
fn plain_move_both_alternatives() {
    inspect_turn(
        "plain_alternatives",
        include_str!("../../../rustviz-plugin/tests/or_pattern_join_review.rs"),
        |d| {
            fork_dashed(d, "(temporary)@L38-39:line:full_privilege_uninit");
        },
    );
}

#[test]
fn end_spur_read_through_first() {
    inspect_turn(
        "read_first",
        include_str!("../../../rustviz-plugin/tests/rv3_temporary_places.rs"),
        |d| {
            for (body, spans) in [
                ("b10_p2", &["38-40", "40-41"][..]),
                ("b11_p3", &["45-47", "49-50"][..]),
                ("b28_p7", &["91-94"][..]),
            ] {
                for span in spans {
                    let key = format!("(temporary)@{body}@L{span}:line:full_privilege_uninit");
                    fork_dashed(d, &key);
                    let part = port_id(d, &key);
                    assert!(part
                        .attribute("data-tooltip-text")
                        .is_some_and(|s| s.contains("first")));
                }
            }
        },
    );
}

fn end_temp_spur(d: &Document<'_>, var: &str, from: usize, early: usize, end: usize) {
    let key = format!("{var}@L{early}:dot:exit_path_drop");
    let dot = port_id(d, &key);
    let final_drop = port_id(d, &format!("{var}@L{end}:dot:temporary_drop"));
    let (x, top) = continuation_point(port_id(d, &format!("{var}@L{from}:dot:acquire+move")));
    let (a, b) = continuation_point(dot);
    let (h, z) = continuation_point(final_drop);
    let notch = |n: Node<'_, '_>| {
        n.descendants().any(|u| {
            u.has_tag_name("polygon")
                && u.attribute("style")
                    .is_some_and(|s| s.contains("rv-drop-notch"))
        })
    };
    assert!(notch(dot) && notch(final_drop));
    assert_eq!(x, h);
    assert!(top < b && b < z && (x - a).abs() >= 14.);
    let start = top.max(b - 24.);
    port_ink(d, (x, start), (a, b), true);
    for n in d.descendants().filter(|n| {
        n.attribute("data-rv-kind") == Some("dot")
            && n.attribute("data-rv-id")
                .is_some_and(|s| s.starts_with("first@") && s.contains(&format!("@L{early}:")))
    }) {
        assert!(!notch(n));
    }
}

#[test]
fn end_spur_for_return() {
    inspect_turn(
        "return_inside_for",
        include_str!("../../../rustviz-plugin/tests/rv3_temporary_places.rs"),
        |d| {
            end_temp_spur(d, "(temporary_2)@b9_p1", 30, 31, 33);
        },
    );
}

#[test]
fn end_spur_either_return() {
    inspect_turn(
        "either_return",
        include_str!("../../../rustviz-plugin/tests/rv3_temporary_places.rs"),
        |d| {
            end_temp_spur(d, "(temporary)@b10_p2", 38, 40, 42);
            let early = port_id(d, "(temporary)@b10_p2@L40:dot:exit_path_drop");
            assert_eq!(
                early
                    .attribute("data-rv-effect")
                    .unwrap()
                    .split_whitespace()
                    .filter(|e| e.starts_with("TempDrop@"))
                    .count(),
                2
            );
        },
    );
}

// The same owner has a continuation and a terminal exit. Find the
// painted connector by its terminal dot. Its centre must meet the
// continuing column, and both sides must be present for a hollow lane.
fn exit_link(d: &Document<'_>, key: &str, sides: usize, dashed: bool, left: bool) {
    let dot = port_id(d, key);
    let (x, y) = continuation_point(dot);
    let start = x + if left { 18. } else { -18. };
    let links: Vec<_> = d
        .descendants()
        .filter(|&n| {
            n.has_tag_name("line")
                && n.attribute("x1").is_some()
                && (coord(n, "x2") - x).hypot(coord(n, "y2") - y) < 2.
                && (coord(n, "x1") - start).hypot(coord(n, "y1") - (y - 24.)) < 2.
                && n.attribute("style").is_some_and(|s| {
                    s.contains("pointer-events: none")
                        && s.contains("stroke-dasharray: 4 4;") == dashed
                })
        })
        .collect();
    assert_eq!(links.len(), sides, "missing sides to {key}");
    let avg = |k: &str| links.iter().map(|&n| coord(n, k)).sum::<f64>() / sides as f64;
    assert!((avg("x1") - start).abs() < 1e-5 && (avg("y1") - y + 24.).abs() < 1e-5);
    assert!((avg("x2") - x).abs() < 1e-5 && (avg("y2") - y).abs() < 1e-5);
    assert!(
        links
            .iter()
            .all(|n| n.attribute("data-rv-id").is_none()
                && n.attribute("data-tooltip-text").is_none())
    );
    // A straight or sloping continuation starts at the cut or crosses it.
    assert!(
        d.descendants().any(|n| {
            if !n.has_tag_name("line") || n.attribute("x1").is_none() {
                return false;
            }
            let a = coord(n, "x1");
            let b = coord(n, "y1");
            let u = coord(n, "x2");
            let v = coord(n, "y2");
            if b > y + 2. || v < y + 4. {
                return false;
            }
            let r = (y - b) / (v - b);
            (a + (u - a) * r - start).abs() < 3.5
        }),
        "no continuation for {key}"
    );
    assert!(dot.attribute("data-rv-v2-exit-spur").is_none());
}

#[test]
fn through_drop_short_return_before_a_join() {
    inspect_turn(
        "two_returns",
        include_str!("../../../rustviz-plugin/tests/borrow_ends_at_condition_exit_1525.rs"),
        |d| {
            for r in [8, 10] {
                exit_link(
                    d,
                    &format!("s@b3_p0@L{r}:dot:exit_path_drop"),
                    1,
                    false,
                    false,
                );
            }
        },
    );
}

#[test]
fn through_drop_jump_at_the_exit() {
    inspect_turn(
        "inline",
        include_str!("../../../rustviz-plugin/tests/inline_exit_nested_1013.rs"),
        |d| {
            exit_link(d, "h@L64:dot:exit_path_drop", 2, false, true);
            exit_link(d, "(temporary)@L64:dot:exit_path_drop", 1, false, true);
        },
    );
}

#[test]
fn through_drop_early_residual_before_a_move() {
    inspect_turn(
        "residual",
        r#"fn run(a: bool, b: bool, x: Option<Box<String>>, y: Option<Box<String>>) -> Option<Box<String>> {
    let l = x?;
    let pair = (l, y?);
    if a {
        let mut slot = Some(pair.0); drop(slot.take());
    }
    Some(pair.1)
}
"#,
        |d| {
            exit_link(d, "y@L2:dot:exit_path_drop", 2, false, false);
            assert!(port_id(d, "y@L2:dot:exit_path_drop")
                .attribute("data-rv-effect")
                .unwrap()
                .contains('^'));
        },
    );
}

#[test]
fn through_drop_continue_while_other_routes_run() {
    inspect_turn(
        "continue_owners",
        r#"// A continue drops both loop locals.
struct Guard(usize);
impl Drop for Guard {
    fn drop(&mut self) {}
}

fn scan() {
    for i in 0..3 {
        let _first = Guard(i);
        let _second = Guard(i + 10);
        if i == 1 {
            continue;
        }
        let _third = Guard(i + 20);
    }
}
"#,
        |d| {
            for v in ["_first", "_second"] {
                exit_link(d, &format!("{v}@L12:dot:exit_path_drop"), 2, false, false);
            }
            // A copied number is only out of scope.
            let (from, exit) = ("i@L11:dot:duplicate", "i@L12:dot:exit_path_scope_end");
            assert!(arm_lanes::leads(d, from, exit));
            assert_ne!(arm_lanes::centre(d, from).0, arm_lanes::centre(d, exit).0);
        },
    );
}

#[test]
fn through_drop_bridges_follow_the_endpoint() {
    inspect_turn(
        "try_in_heads",
        include_str!("../../../rustviz-plugin/tests/fx5_try_in_heads.rs"),
        |d| {
            for (arrow, r) in [("w>a", 6), ("v>r", 12)] {
                let key = format!("t@L{r}:dot:exit_path_drop");
                exit_link(d, &key, 2, false, false);
                let (x, y) = continuation_point(port_id(d, &key));
                let arm = port_id(d, &format!("{arrow}@L{r}:arrow:static_borrow"));
                let paths = arm
                    .descendants()
                    .filter_map(|n| n.attribute("d"))
                    .collect::<Vec<_>>()
                    .join(" ");
                assert!(
                    [0, 1]
                        .into_iter()
                        .any(|sweep| [-10., 10.].into_iter().any(|offset| paths
                            .contains(&format!("A 10 10 0 0 {sweep} {} {y}", x + offset)))),
                    "{paths}"
                );
            }
        },
    );
}

#[test]
fn through_drop_flag_stays_dashed() {
    inspect_turn(
        "maybe_exit",
        include_str!("../../../rustviz-plugin/tests/exit_maybe_init_1436.rs"),
        |d| {
            exit_link(
                d,
                "s@b4_p0@L20:dot:exit_path_scope_end+exit_path_drop",
                2,
                true,
                false,
            );
        },
    );
}

#[test]
fn through_drop_empty_option_stays_plain() {
    inspect_turn(
        "known_empty",
        include_str!("../../../rustviz-plugin/tests/let_else_nested_exit_1500.rs"),
        |d| {
            let key = "p@L16:dot:exit_path_drop";
            exit_link(d, key, 1, false, false);
            assert!(!port_id(d, key).descendants().any(|z| z
                .attribute("style")
                .is_some_and(|s| s.contains("rv-drop-notch"))));
        },
    );
}

#[test]
fn through_drop_partial_parent() {
    inspect_turn(
        "break_field",
        include_str!("../../../rustviz-plugin/tests/break_field_out_1280.rs"),
        |d| {
            for (v, r) in [("l", 14), ("o", 39), ("o.inner", 39), ("b@b20_p1", 84)] {
                let key = format!("{v}@L{r}:dot:exit_path_move+exit_path_drop");
                exit_link(d, &key, 2, false, false);
                let fx = port_id(d, &key).attribute("data-rv-effect").unwrap();
                assert!(fx.contains("Move@") && fx.contains("Drop@"));
            }
        },
    );
}

#[test]
fn through_drop_return_glyph_avoids_the_owner() {
    inspect_turn(
        "macro_residual",
        include_str!("../../../rustviz-plugin/tests/checked_only_macro_residual_1929.rs"),
        |d| {
            let key = "owner@L14:dot:exit_path_drop";
            exit_link(d, key, 2, false, false);
            let (x, y) = continuation_point(port_id(d, key));
            let positions: Vec<_> = d
                .descendants()
                .filter(|n| {
                    n.has_tag_name("text")
                        && n.attribute("data-rv-line") == Some("14")
                        && n.attribute("data-rv-kind") == Some("fn")
                })
                .map(|n| coord(n, "x"))
                .collect();
            assert!(positions.len() >= 4);
            assert!(
                positions
                    .iter()
                    .all(|u| (x - u).abs() > 18. && (x - 18. - u).abs() > 14.),
                "crowded output at {positions:?}"
            );
            let result = d
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-id")
                        .is_some_and(|k| k.starts_with("↩@L14:fn:output"))
                })
                .unwrap();
            assert_eq!(coord(result, "y"), y);
            assert!(coord(result, "x") > x);
        },
    );
}

// A mixed event keeps the original pointer and a plain branching point.
// The connector and the two painted ends introduce no further identities.
fn common_exit(d: &Document<'_>, key: &str) -> ((f64, f64), (f64, f64)) {
    let dot = port_id(d, key);
    assert!(dot.has_tag_name("g"));
    let circles: Vec<_> = dot
        .children()
        .filter(|n| n.has_tag_name("circle"))
        .collect();
    assert_eq!(
        circles.len(),
        2,
        "one continuing junction and one end on {key}"
    );
    assert!(dot
        .descendants()
        .skip(1)
        .all(|n| !n.has_attribute("data-rv-id")
            && !n.has_attribute("data-tooltip-text")
            && !n.has_attribute("data-tooltip-brief")));
    let centre = |n| (coord(n, "cx"), coord(n, "cy"));
    let (a, b) = (centre(circles[0]), centre(circles[1]));
    assert!((b.0 - a.0).hypot(b.1 - a.1) >= 14.);
    if let Some(triangle) = dot.children().find(|n| n.has_tag_name("polygon")) {
        let (x, y) = (b.0 as i64, b.1 as i64);
        assert_eq!(
            triangle.attribute("points").unwrap(),
            format!("{},{} {},{} {},{}", x - 3, y - 1, x + 3, y - 1, x, y + 3)
        );
    }
    let links: Vec<_> = d
        .descendants()
        .filter(|&n| {
            n.has_tag_name("line")
                && n.has_attribute("x1")
                && (coord(n, "x1") - a.0).hypot(coord(n, "y1") - a.1) < 2.4
                && (coord(n, "x2") - b.0).hypot(coord(n, "y2") - b.1) < 2.4
        })
        .collect();
    assert!(
        (1..=2).contains(&links.len()),
        "missing exit branch at {key}"
    );
    assert!(d
        .descendants()
        .all(|t| !t.has_attribute("data-rv-v2-exit-junction")
            && !t.has_attribute("data-rv-v2-exit-spur")));
    (a, b)
}

// Every effect of this mark lies on a way out, and the column goes on. So
// each end is off the line `on` lies on, with its own way out of it.
fn exit_ends(d: &Document<'_>, key: &str, on: &str) -> Vec<(f64, f64)> {
    let dot = port_id(d, key);
    let hash = dot.attribute("data-hash").unwrap();
    let axis = port_id(d, on)
        .descendants()
        .find(|n| n.has_tag_name("circle"))
        .map(|n| coord(n, "cx"))
        .unwrap();
    let lines: Vec<_> = d
        .descendants()
        .filter(|n| {
            n.has_tag_name("line") && n.has_attribute("x1") && n.attribute("data-hash") == Some(hash)
        })
        .map(|n| {
            (
                (coord(n, "x1"), coord(n, "y1")),
                (coord(n, "x2"), coord(n, "y2")),
            )
        })
        .collect();
    let ends: Vec<_> = dot
        .descendants()
        .filter(|n| n.has_tag_name("circle"))
        .map(|n| (coord(n, "cx"), coord(n, "cy")))
        .collect();
    for &(x, y) in &ends {
        assert!((x - axis).abs() >= 14., "{key} is on the line");
        assert_eq!(
            lines
                .iter()
                .filter(|(a, b)| {
                    (a.0 - axis).hypot(a.1 - (y - 24.)) < 2.4 && (b.0 - x).hypot(b.1 - y) < 2.4
                })
                .count(),
            2,
            "missing exit branch at {key}"
        );
        assert!(lines.iter().any(|(a, b)| {
            (a.0 - axis).abs() < 2.4 && (b.0 - axis).abs() < 2.4 && a.1 <= y && b.1 > y
        }));
    }
    assert!(dot
        .descendants()
        .skip(1)
        .all(|n| !n.has_attribute("data-rv-id")
            && !n.has_attribute("data-tooltip-text")
            && !n.has_attribute("data-tooltip-brief")));
    ends
}

#[test]
fn exit_junction_two_forks() {
    inspect_turn(
        "two_forks",
        include_str!("../../../rustviz-plugin/tests/fx5_try_in_heads.rs"),
        |d| {
            let (axis, end) = common_exit(d, "t@L4:dot:exit_path_drop+branch");
            common_exit(d, "t@L14:dot:exit_path_drop+branch");
            assert_eq!(axis.0, end.0);
            assert!(end.1 > axis.1);
            assert!(port_id(d, "t@L4:dot:exit_path_drop+branch")
                .children()
                .any(|n| n.has_tag_name("polygon")));
        },
    );
}

#[test]
fn exit_junction_reservation() {
    inspect_turn(
        "reservation",
        include_str!("../../../rustviz-plugin/tests/fub3_reserved_end.rs"),
        |d| {
            let (axis, end) = common_exit(
                d,
                "out@L7:dot:mutable_lend+mutable_reacquire+exit_path_drop+conditional_release",
            );
            common_exit(
                d,
                "out@L8:dot:mutable_lend+mutable_reacquire+exit_path_drop+conditional_release",
            );
            assert_ne!(axis.0, end.0);
            assert!(port_id(
                d,
                "out@L7:dot:mutable_lend+mutable_reacquire+exit_path_drop+conditional_release"
            )
            .has_attribute("data-tooltip-text"));
        },
    );
}

#[test]
fn exit_junction_acquisition() {
    inspect_turn(
        "acquisition",
        r#"macro_rules! check { ($x:expr) => { { if $x.is_none() { return None; } $x? } }; }
fn test(a: Option<String>, b: Option<bool>) -> Option<usize> {
    if let Some(s) = a && check!(b) {
        Some(s.len())
    } else {
        None
    }
}
"#,
        |d| {
            common_exit(d, "s@L3:dot:acquire+exit_path_drop");
        },
    );
}

#[test]
fn exit_junction_loan_ends() {
    inspect_turn(
        "loan_ends",
        include_str!("../../../rustviz-plugin/tests/pattern_let_else_struct_ref.rs"),
        |d| {
            common_exit(d, "s@L7:dot:exit_path_drop+branch_join+conditional_release");
        },
    );
}

#[test]
fn exit_junction_projected_copy() {
    inspect_turn(
        "projected_copy",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1699_try_projected_place.rs"),
        |d| {
            common_exit(d, "b@L41:dot:duplicate+exit_path_drop");
            common_exit(d, "b@L46:dot:duplicate+exit_path_drop");
            common_exit(d, "nested_copy@L44:dot:duplicate+exit_path_drop");
            common_exit(d, "left@L78:dot:move+exit_path_drop");
            common_exit(d, "right@L78:dot:move+exit_path_drop");
        },
    );
}

#[test]
fn exit_junction_transfer_or_drop() {
    inspect_turn(
        "transfer_or_drop",
        include_str!("../../../rustviz-plugin/tests/rv3_issues/1794_break_value_if_drops.rs"),
        |d| {
            // The break moves one value and drops the other. Where c is
            // false, both lines go on.
            for (key, on) in [
                (
                    "a@L5:dot:exit_path_move+exit_path_scope_end+exit_path_drop+branch_join",
                    "a@L3:dot:acquire",
                ),
                (
                    "b@L5:dot:exit_path_move+exit_path_drop+exit_path_scope_end+branch_join",
                    "b@L4:dot:acquire",
                ),
            ] {
                let ends = exit_ends(d, key, on);
                assert_eq!(ends.len(), 2);
                assert_eq!((ends[0].0 - ends[1].0).abs(), 36.);
            }
        },
    );
}

#[test]
fn exit_junction_replaced_then_checked() {
    inspect_turn(
        "replaced_then_checked",
        include_str!("../../../rustviz-plugin/tests/known_bugs/1736_try_call_arguments.rs"),
        |d| {
            let (axis, end) = common_exit(
                d,
                "text@L16:dot:owner_drop_at_reassign+acquire+exit_path_drop",
            );
            assert_ne!(axis, end);
            let plain = port_id(d, "s@L8:dot:owner_drop_at_reassign+acquire+exit_path_drop");
            assert_eq!(
                plain
                    .descendants()
                    .filter(|n| n.has_tag_name("circle"))
                    .count(),
                1
            );
        },
    );
}

#[test]
fn exit_junction_loop_exit() {
    inspect_turn(
        "loop_exit",
        r#"fn run(a: bool, b: bool, mut v: Vec<Vec<u8>>) {
    while let Some(x) = v.pop() {
        match &x { _ => {} }
        if a && b { break; }
        v.push(x); break;
    }
    drop(v);
}
"#,
        |d| {
            let (axis, end) = common_exit(d, "x@L4:dot:exit_path_drop+break_jump");
            assert!(end.0 != axis.0 && end.1 > axis.1);
            assert!(port_id(d, "x@L4-5:line:full_privilege").has_attribute("data-tooltip-text"));
        },
    );
}

#[test]
fn exit_junction_guarded_field() {
    inspect_turn(
        "guarded_field",
        include_str!(
            "../../../rustviz-plugin/tests/known_bugs/1761_try_field_and_whole_assignment.rs"
        ),
        |d| {
            common_exit(
                d,
                "pair.a@L15:dot:acquire+exit_path_scope_end+exit_path_drop",
            );
        },
    );
}

#[test]
fn exit_junction_partial_operand() {
    inspect_turn(
        "partial_operand",
        include_str!("../../../rustviz-plugin/tests/scope_drop_edges.rs"),
        |d| {
            // pair.a moves and then pair.b drops, both on the return's path.
            let key = "pair@b8_p0@L12:dot:exit_path_move+exit_path_drop";
            assert_eq!(exit_ends(d, key, "pair@b8_p0@L17:dot:move").len(), 1);
            assert!(port_id(d, key)
                .descendants()
                .any(|n| n.has_tag_name("polygon")));
        },
    );
}

#[test]
fn exit_junction_return_lane() {
    inspect_turn(
        "return_lane",
        include_str!("../../../rustviz-plugin/tests/edition2024/rv3_1955_nested_let_else.rs"),
        |d| {
            for key in [
                "v@b3_p0@L4:dot:static_lend+static_reacquire+exit_path_drop",
                "v@b4_p1@L12:dot:static_lend+static_reacquire+exit_path_drop",
            ] {
                let (axis, end) = common_exit(d, key);
                assert!(
                    end.0 < axis.0,
                    "leave room for the arrow to the right of {key}"
                );
            }
        },
    );
}

#[test]
fn call_slot_restricted_access() {
    inspect_turn(
        "restricted_access",
        include_str!("../../../rustviz-plugin/tests/downgrade_ends_1414.rs"),
        |doc| {
            let rail = port_id(doc, "s@b16_p4@L38-39:line:revoked_privilege");
            let icon = port_id(doc, "s@b16_p4@L39:call:pass_by_static_reference");
            let dot = port_id(
                doc,
                "s@b16_p4@L39:dot:mutable_reacquire+static_lend+static_reacquire",
            );
            for n in [rail, dot, icon] {
                assert!(
                    n.has_attribute("data-tooltip-text") && n.has_attribute("data-tooltip-brief")
                );
            }
            assert!(coord(icon, "x") + 12. <= coord(dot, "cx"));
            assert_eq!(coord(icon, "y"), coord(dot, "cy"));
        },
    );
}
#[test]
fn call_slot_adjacent_calls() {
    inspect_turn(
        "adjacent_calls",
        include_str!("../../../rustviz-plugin/tests/rv3_call_holders.rs"),
        |doc| {
            let a = port_id(doc, "alpha@L78:call:pass_by_static_reference");
            let b = port_id(doc, "alpha@L79:call:pass_by_static_reference");
            let dot = port_id(doc, "alpha@L79:dot:static_reacquire+static_lend");
            assert!(coord(b, "y") - coord(a, "y") >= 24.);
            assert!(coord(b, "x") + 12. <= coord(dot, "cx"));
        },
    );
}
#[test]
fn call_slot_three_gutter_labels() {
    inspect_turn(
        "three_gutter_labels",
        include_str!("../../../rustviz-plugin/tests/rv3_facts_review_1850.rs"),
        |doc| {
            let nested = port_id(doc, "Box::new>@L86:fn:call");
            assert!(nested.has_attribute("data-tooltip-text"));
            for key in ["boxed_fields>@L86:fn:call", "private_field>@L87:fn:call"] {
                let other = port_id(doc, key);
                assert!(coord(nested, "x") >= coord(other, "x") + 16.);
            }
        },
    );
}
#[test]
fn call_slot_mixed_order() {
    inspect_turn(
        "mixed_order",
        include_str!("../../../rustviz-plugin/tests/early_return_field_1141.rs"),
        |d| {
            let key = "l.bio@L64:dot:static_lend+static_reacquire+exit_path_drop+branch_join";
            let (axis, _) = common_exit(d, key);
            let icon = port_id(d, "l.bio@L64:call:pass_by_static_reference");
            assert_eq!((coord(icon, "x"), coord(icon, "y")), axis);
            let id = port_id(d, key)
                .attribute("data-rv-proofs")
                .unwrap()
                .split(':')
                .next()
                .unwrap();
            assert_eq!(icon.attribute("data-rv-before"), Some(id));
        },
    );
}
#[test]
fn call_slot_near_branch() {
    inspect_turn(
        "near_branch",
        r#"// combo: recursive_enum + nested_match: nested match moves one sub-expression by value while leaving a sibling Box unmoved
enum Expr {
    Lit(i32),
    Pair(Box<Expr>, Box<Expr>),
}

fn fold_left_lit(expr: Expr) -> (i32, Option<Box<Expr>>) {
    match expr {
        Expr::Pair(lhs, rhs) => match *lhs {
            Expr::Lit(v) => (v, Some(rhs)),
            other => (0, Some(Box::new(Expr::Pair(Box::new(other), rhs)))),
        },
        Expr::Lit(v) => (v, None),
    }
}

fn main() {
    let e = Expr::Pair(Box::new(Expr::Lit(3)), Box::new(Expr::Lit(4)));
    let _ = fold_left_lit(e);
}
"#,
        |d| {
            let icon = d
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-id")
                        .is_some_and(|k| k.starts_with("↩@L11:fn:output"))
                })
                .unwrap();
            for side in ["side1", "side2"] {
                let rail = port_id(
                    d,
                    &format!("expr@L10-11:branch_line:full_privilege_uninit/{side}"),
                );
                assert!((coord(rail, "x2") - coord(icon, "x")).abs() > 12.);
            }
        },
    );
}
#[test]
fn call_slot_borrow_in_neighbor_rows() {
    inspect_turn(
        "neighbor_rows",
        include_str!("../../../rustviz-plugin/tests/rv3_v2_reference_contents.rs"),
        |doc| {
            let a = port_id(doc, "b@L15:call:pass_by_static_reference");
            let b = port_id(doc, "b@L16:call:pass_by_static_reference");
            assert!((coord(b, "x") - coord(a, "x")).hypot(coord(b, "y") - coord(a, "y")) >= 24.);
        },
    );
}

#[test]
fn terminal_path_temporary() {
    inspect_turn(
        "chain_scrutinee",
        include_str!("../../../rustviz-plugin/tests/edition2024/temporary_let_chain_scrutinee.rs"),
        |doc| {
            let (at, terminal) = common_exit(doc, "(temporary_4)@L25:dot:acquire+temporary_drop");
            let end = port_id(doc, "(temporary_4)@L27:dot:temporary_drop");
            let end = end
                .descendants()
                .find(|n| n.has_tag_name("circle"))
                .unwrap();
            assert_eq!(at.0, coord(end, "cx"));
            assert!((at.0 - terminal.0).abs() >= 14.);
            assert!(at.1 < coord(end, "cy"));
        },
    );
}

fn separate_empty_end(doc: &Document<'_>, key: &str) {
    let join = port_id(doc, "item@L12:dot:branch_join+owner_go_out_of_scope");
    let dot = join
        .descendants()
        .find(|n| n.has_tag_name("circle"))
        .unwrap();
    let guide = port_id(doc, key);
    assert!(guide.has_attribute("data-tooltip-text"));
    let group = guide
        .ancestors()
        .find(|n| n.attribute("class") == Some("branch-group"))
        .unwrap();
    let plain = group
        .descendants()
        .find(|n| n.has_tag_name("circle") && n.attribute("r") == Some("5"))
        .unwrap();
    assert!(plain.attribute("data-rv-id").is_none());
    assert_eq!(
        plain.attribute("data-hash"),
        join.attribute("data-hash")
            .or_else(|| dot.attribute("data-hash"))
    );
    let (x, y) = (coord(plain, "cx"), coord(plain, "cy"));
    assert!((x - coord(dot, "cx")).abs() >= 14.);
    assert_eq!(y, coord(dot, "cy"));
    assert!(group
        .descendants()
        .any(|n| n.has_tag_name("line") && (coord(n, "x2") - x).hypot(coord(n, "y2") - y) < 2.6));
}
#[test]
fn terminal_path_ref_empty() {
    inspect_turn("rc_ref_equality",r#"
// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match item {
            Some(s) if s.len() <= 2 => continue,
            Some(ref s) if s.len() == 3 => s.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"#.trim_start(),|doc|{
     separate_empty_end(doc,"item@L9-12:branch_line:full_privilege#3");
    });
}
#[test]
fn terminal_path_borrow_empty() {
    inspect_turn("rc_borrow_equality",r#"
// combo: continue_kw + guard: calling continue inside a guarded match arm skips the rest of the loop body and drops arm bindings cleanly
fn collect_long(items: Vec<Option<String>>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let s = match &item {
            Some(s) if s.len() <= 2 => continue,
            Some(s) if s.len() == 3 => s.clone(),
            Some(_) => continue,
            None => continue,
        };
        out.push(s);
    }
    out
}

fn main() {
    let _ = collect_long(vec![Some(String::from("a")), Some(String::from("abcd"))]);
}
"#.trim_start(),|doc|{
     separate_empty_end(doc,"item@L9-12:branch_line:full_privilege#3");
    });
}
#[test]
fn terminal_path_success_after_return() {
    inspect_turn(
        "embedded_review_choose",
        r#"pub fn f(mut v: Vec<String>, mut s: String) -> String {
    loop {
        let old = s;
        let Some(x) = v.pop() else {
            return old;
        };
        if x == old {
            s = x;
            break;
        }
        s = old;
    }
    s
}
"#,
        |d| {
            let give = port_id(d, "old@L5:dot:move+exit_path_scope_end");
            let fork = port_id(d, "old@L7:dot:static_lend+static_reacquire+branch");
            let (x, y) = (coord(give, "cx"), coord(give, "cy"));
            let (p, q) = (coord(fork, "cx"), coord(fork, "cy"));
            assert!(d.descendants().any(|n| n.has_tag_name("line")
                && n.has_attribute("x1")
                && (coord(n, "y1") - y).abs() <= 3.
                && (coord(n, "x1") - x).abs() >= 13.
                && (coord(n, "x2") - p).hypot(coord(n, "y2") - q) < 3.));
        },
    );
}
#[test]
fn terminal_path_staged_operand() {
    inspect_turn(
        "staged_operand",
        r#"fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) -> Option<String> {
    let l = x?;
    let pair = (l, y?);
    if b || a {
        drop(pair.0);
    }
    Some(pair.1)
}
"#,
        |d| {
            let k = "(temporary)@L3:dot:acquire+move+owner_go_out_of_scope";
            common_exit(d, k);
            assert!(port_id(d, k).children().any(|n| n.has_tag_name("polygon")));
        },
    );
}

fn decision_point(d: &Document<'_>, key: &str) -> (f64, f64) {
    let n = port_id(d, key)
        .descendants()
        .find(|n| n.has_tag_name("circle"))
        .unwrap();
    (coord(n, "cx"), coord(n, "cy"))
}
fn decision_bridge(d: &Document<'_>, a: (f64, f64), b: (f64, f64)) {
    assert!(
        d.descendants().any(|n| n.has_tag_name("line")
            && n.has_attribute("x1")
            && (coord(n, "x1") - a.0).hypot(coord(n, "y1") - a.1) < 3.
            && (coord(n, "x2") - b.0).hypot(coord(n, "y2") - b.1) < 3.
            && !n.has_attribute("data-rv-id")),
        "no connector from {a:?} to {b:?}"
    );
}
#[test]
fn decision_path_body_end_before_next() {
    inspect_turn(
        "body_end",
        include_str!(
            "../../../rustviz-plugin/tests/rv3_issues/1773_fn_starts_on_previous_fn_end.rs"
        ),
        |d| {
            for (suffix, enter) in [
                ("", "init_ref_param"),
                (".a", "acquire"),
                (".b", "move+acquire"),
            ] {
                let end =
                    decision_point(d, &format!("ff@b6_p0{suffix}@L7:dot:owner_go_out_of_scope"));
                let start = decision_point(d, &format!("ff@b7_p1{suffix}@L7:dot:{enter}"));
                assert_eq!(end.1, start.1);
                assert!(end.0 + 32. <= start.0);
                let first = decision_point(d, "ff@b7_p1@L7:dot:init_ref_param");
                assert!(end.0 + 42. <= first.0);
                if suffix != ".a" {
                    let prior = port_id(d, &format!("ff@b6_p0{suffix}@L6-7:line:full_privilege"));
                    assert!(prior
                        .descendants()
                        .filter(|n| n.has_attribute("y2"))
                        .any(|n| (coord(n, "y2") - end.1).abs() < 1.));
                }
            }
        },
    );
}
#[test]
fn decision_path_moved_payload() {
    inspect_turn(
        "moved_payload",
        include_str!(
            "../../../rustviz-plugin/tests/edition2024/scrutinee_temp_split_chain_1386.rs"
        ),
        |d| {
            let origin = decision_point(d, "(temporary)@b5_p1@L17:dot:move");
            let arrow = port_id(d, "(temporary)@b5_p1>s@b5_p1@L17:arrow:move");
            let edge = arrow
                .descendants()
                .find(|n| n.has_tag_name("polyline"))
                .unwrap();
            let mut points = edge
                .attribute("points")
                .unwrap()
                .split_whitespace()
                .map(|x| x.parse::<f64>().unwrap());
            let p = (points.next().unwrap(), points.next().unwrap());
            assert!((p.0 - origin.0).hypot(p.1 - origin.1) < 8.);
        },
    );
}
#[test]
fn decision_path_skipped_after_call() {
    inspect_turn(
        "skipped_after_call",
        include_str!("../../../rustviz-plugin/tests/edition2024/chain_multiline_split_1291.rs"),
        |d| {
            let from = decision_point(d, "c@b6_p1@L30:dot:mutable_reacquire");
            let to = decision_point(d, "c@b6_p1@L30:dot:conditional_release");
            decision_bridge(d, from, (to.0, to.1 + 16.));
        },
    );
}
#[test]
fn decision_path_guard_keeps_store() {
    inspect_turn(
        "guard_keeps_store",
        include_str!("../../../rustviz-plugin/tests/guard_stores_borrow_1769.rs"),
        |d| {
            let from = decision_point(d, "guard_t@L13:dot:static_lend");
            let to = decision_point(d, "guard_t@L14:dot:branch_join");
            decision_bridge(d, (from.0, to.1 - 16.), to);
        },
    );
}
#[test]
fn decision_path_either_guard() {
    inspect_turn(
        "either_guard",
        include_str!("../../../rustviz-plugin/tests/rv3_1954_inline_calls.rs"),
        |d| {
            let from = decision_point(
                d,
                "f@b22_p1@L54:dot:static_lend+static_die+static_reacquire",
            );
            let to = decision_point(d, "f@b22_p1@L55:dot:guard_fail");
            decision_bridge(d, (from.0, to.1 - 16.), to);
        },
    );
}
#[test]
fn decision_path_or_match_exit() {
    inspect_turn(
        "or_match_exit",
        include_str!(
            "../../../rustviz-plugin/tests/or_pattern_let_else_struct_different_places.rs"
        ),
        |d| {
            let end = decision_point(d, "t@L4:dot:exit_path_scope_end");
            let join = decision_point(d, "t@L5:dot:branch_join");
            decision_bridge(d, (end.0 + 18., end.1), join);
        },
    );
}
#[test]
fn decision_path_both_patterns_call() {
    inspect_turn(
        "both_patterns_call",
        include_str!("../../../rustviz-plugin/tests/rv3_1957_shared_payload_swap.rs"),
        |d| {
            for label in ["left@b16_p4", "right@b16_p3"] {
                let call = decision_point(
                    d,
                    &format!("{label}@L86:dot:mutable_lend+mutable_reacquire"),
                );
                let path = port_id(
                    d,
                    &format!("{label}@L85-88:branch_line:partial_privilege_gray"),
                );
                let poly = path
                    .descendants()
                    .find(|n| n.has_tag_name("polygon"))
                    .unwrap();
                let (x, y) = poly
                    .attribute("points")
                    .unwrap()
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .split_once(',')
                    .unwrap();
                assert!(
                    (x.parse::<f64>().unwrap() - call.0).hypot(y.parse::<f64>().unwrap() - call.1)
                        < 3.
                );
            }
        },
    );
}

#[path = "geometry_routes/guard_attempt.rs"]
mod guard_attempt;

#[path = "geometry_routes/freed_box.rs"]
mod freed_box;

#[path = "geometry_routes/never_call.rs"]
mod never_call;

#[path = "geometry_routes/late_else.rs"]
mod late_else;
#[path = "geometry_routes/box_tail.rs"]
mod box_tail;
#[path = "geometry_routes/break_track.rs"]
pub(super) mod break_track;
#[path = "geometry_routes/nested_exits.rs"]
mod nested_exits;
#[path = "geometry_routes/later_tests.rs"]
mod later_tests;
#[path = "geometry_routes/moved_tests.rs"]
mod moved_tests;
#[path = "geometry_routes/ends_tests.rs"]
mod ends_tests;
#[path = "geometry_routes/break_moves.rs"]
mod break_moves;
#[path = "geometry_routes/break_joins.rs"]
mod break_joins;
#[path = "geometry_routes/label_breaks.rs"]
mod label_breaks;
#[path = "geometry_routes/last_tests.rs"]
mod last_tests;
#[path = "geometry_routes/zero_pass.rs"]
mod zero_pass;
#[path = "geometry_routes/own_lane.rs"]
mod own_lane;
#[path = "geometry_routes/closure_place.rs"]
mod closure_place;
#[path = "geometry_routes/leaving_sides.rs"]
mod leaving_sides;
#[path = "geometry_routes/lent_lane.rs"]
mod lent_lane;
