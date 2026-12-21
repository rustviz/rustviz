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
    for (from, to, maybe) in [
        ((x, inner.1 - 10.0), inner, false),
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
