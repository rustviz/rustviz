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
    let outer = point("s", "14");
    let staged = point("result", "10");
    let binding = point("result", "14");
    // A miter extends one side of the bend and shortens the other.
    // Check their common centre at both ends of the clone approach.
    let approach: Vec<_> = tree
        .descendants()
        .filter(|n| {
            n.has_tag_name("line")
                && n.attribute("class") == Some("hollow")
                && n.attribute("style").is_some_and(|s| {
                    s.contains("pointer-events: none") && s.contains("stroke-dasharray: none;")
                })
                && (coord(*n, "x2") - inner.0).hypot(coord(*n, "y2") - inner.1) < 1.8
        })
        .collect();
    assert_eq!(approach.len(), 2);
    let mid = |key: &str| (coord(approach[0], key) + coord(approach[1], key)) / 2.0;
    assert!((mid("x1") - x).hypot(mid("y1") - (inner.1 - 10.0)) < 1e-6);
    assert!((mid("x2") - inner.0).hypot(mid("y2") - inner.1) < 1e-6);
    for (from, to, maybe) in [
        ((inner.0, outer.1 - 10.0), outer, true),
        ((staged.0, binding.1 - 10.0), binding, true),
    ] {
        assert!(
            tree.descendants()
                .any(|n| continuation_line(n, from, to, maybe)),
            "no path from {from:?} to {to:?}"
        );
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
            &[(235., 475.)][..],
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
                            && !n.has_attribute("data-rv-id")
                            && n.attribute("style").is_some_and(|s| {
                                s.contains("pointer-events: none")
                                    && s.contains("stroke-dasharray: none;")
                            })
                    })
                    .map(|n| (coord(n, ax), coord(n, ay)))
                    .filter(|(a, b)| (a - x).hypot(b - y) < 3.)
                    .collect::<Vec<_>>()
            };
            let top = tips("x2", "y2");
            let bottom = tips("x1", "y1");
            assert_eq!(top.len(), 2);
            assert_eq!(bottom.len(), 2);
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
// Only the residual of ? terminates at the bar. On success the
// original borrow or owner must reach its release or merge.
fn ref_end_port(src: &str, name: &str, var: &str, release: Option<(&str, &str)>, partial: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(tmp.path(), name, src, false);
    let tree = Document::parse(&svg).unwrap();
    let point = |event: &str| {
        let dot = tree
            .descendants()
            .find(|n| {
                n.attribute("data-rv-var") == Some(var)
                    && n.attribute("data-rv-kind") == Some("dot")
                    && (event != "owner_go_out_of_scope"
                        || n.attribute("data-rv-line") == Some("2"))
                    && (event != "branch_join" || !matches!(n.attribute("data-rv-line"), Some("4")))
                    && n.attribute("data-rv-id").is_some_and(|id| {
                        id.split(':')
                            .next_back()
                            .is_some_and(|s| s.split('+').any(|e| e == event))
                    })
            })
            .unwrap();
        continuation_point(dot)
    };
    let (px, fy) = point("branch");
    let (x, sy) = point("owner_go_out_of_scope");
    let (_, jy) = point("branch_join");
    let target = release.map_or(jy - 10.0, |(id, _)| point(id).1);
    let via = x + 14.0;
    // The two sides of a miter do not stop abreast. Their midpoint
    // is the exact port regardless of the angle or the stroke offset.
    let line = |a: (f64, f64), b: (f64, f64)| {
        let rails: Vec<_> = tree
            .descendants()
            .filter(|n| {
                n.has_tag_name("line")
                    && n.has_attribute("x1")
                    && (coord(*n, "x1") - a.0).hypot(coord(*n, "y1") - a.1) < 4.0
                    && (coord(*n, "x2") - b.0).hypot(coord(*n, "y2") - b.1) < 4.0
                    && !n.has_attribute("data-rv-id")
                    && n.attribute("style").is_some_and(|v| {
                        v.contains("pointer-events: none")
                            && v.contains("stroke-dasharray: 4 4") == partial
                    })
            })
            .collect();
        let expected = if rails
            .first()
            .is_some_and(|n| n.attribute("class") == Some("hollow"))
        {
            2
        } else {
            1
        };
        assert_eq!(rails.len(), expected, "{name} {var} {a:?} {b:?}");
        for (key, port) in [("x1", a.0), ("y1", a.1), ("x2", b.0), ("y2", b.1)] {
            let center = rails.iter().map(|n| coord(*n, key)).sum::<f64>() / rails.len() as f64;
            assert!((center - port).abs() < 0.01, "{name} {var} {key}");
        }
        rails[0]
    };
    line((px, fy), (via, sy));
    let middle = line((via, sy), (via, target - 10.0));
    if let Some((_, class)) = release {
        assert_eq!(middle.attribute("class"), Some(class));
    }
    line((via, target - 10.0), (x, target));
    line((x, jy - 10.0), (px, jy));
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
        Some(("static_reacquire", "hollow")),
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
        Some(("mutable_reacquire", "lent")),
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
    ref_end_port(src, "shadowed_owner", "s", None, false);
    ref_end_port(src, "moved_payload", "a", None, true);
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
            port_ink(d, (145., 425.), (145., 675.), true);
            port_ink(d, (145., 675.), (95., 725.), true);
            port_ink(d, (295., 605.), (295., 715.), false);
            port_ink(d, (295., 715.), (95., 725.), false);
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
            port_ink(d, (84., 145.), (70., 155.), true);
            port_ink(d, (70., 305.), (70., 355.), true);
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
            port_id(d, "req.1@L6:dot:conditional_release");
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
