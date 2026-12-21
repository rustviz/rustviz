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
