//! Rustc tests both bounds on one final candidate. Each failure has
//! only an unreachable continuation. Both reads belong on its live arm.
use super::*;
use roxmltree::Node;

fn axis(n: Node<'_, '_>, a: &str) -> f64 {
    n.attribute(a).unwrap().parse().unwrap()
}

fn fallback(src: &str) {
    let dir = tempfile::tempdir().unwrap();
    let (svg, _) = render_source(dir.path(), "bounds", src, false);
    let doc = Document::parse(&svg).unwrap();
    let mut dots = doc.descendants().filter(|n| {
        n.has_tag_name("circle")
            && n.attribute("data-rv-var") == Some("b")
            && n.attribute("data-rv-event") == Some("duplicate")
            && n.attribute("data-rv-line") == Some("5")
    });
    let dot = dots.next().expect("two comparisons of b");
    assert!(dots.next().is_none(), "one range test split across columns");
    let effects = dot
        .attribute("data-rv-effect")
        .unwrap()
        .split_whitespace()
        .collect::<Vec<_>>();
    assert_eq!(effects.len(), 2);
    assert!(effects.iter().all(|e| e.starts_with("Copy@")));
    assert_ne!(effects[0], effects[1]);
    let (x, y) = (axis(dot, "cx"), axis(dot, "cy"));
    let leg = dot
        .attribute("data-rv-mark")
        .unwrap()
        .split(';')
        .find_map(|p| p.strip_prefix("g="))
        .unwrap();
    assert!(leg.ends_with(".1"));
    // The active arm arrives at the dot and goes on from it.
    for start in [false, true] {
        assert!(
            doc.descendants().any(|s| {
                if !s.has_tag_name("polygon")
                    || s.attribute("data-hash") != dot.attribute("data-hash")
                    || s.attribute("data-rv-leg") != Some(leg)
                    || s.attribute("data-rv-state") != Some("full_privilege")
                {
                    return false;
                }
                let points = s
                    .attribute("points")
                    .unwrap()
                    .split_whitespace()
                    .map(|v| {
                        let (u, v) = v.split_once(',').unwrap();
                        (u.parse::<f64>().unwrap(), v.parse::<f64>().unwrap())
                    })
                    .collect::<Vec<_>>();
                matches!(points.as_slice(),[a,b,c,d] if a.0 == b.0 && c.0 == d.0 && a.0+d.0 == 2.*x
                && a.1 < b.1 && (if start { a.1 } else { b.1 }) == y)
            }),
            "no active arm through ({x}, {y})"
        );
    }
}

#[test]
fn exhaustive_range_uses_its_arm() {
    fallback(
        "fn choose(b:u8) -> Scope {
    let n;
    match b {
        0..=127 => n = Scope(0),
        128..=255 => n = Scope(1),
    }
    n
}
struct Scope(u8);
impl Drop for Scope { fn drop(&mut self) {} }",
    );
}

#[test]
fn unequal_range_uses_its_arm() {
    fallback(
        "fn choose(b:u16) -> Scope {
    let n;
    match b {
        0..=302 => n = Scope(0),
        303..=65535 => n = Scope(1),
    }
    n
}
struct Scope(u8);
impl Drop for Scope { fn drop(&mut self) {} }",
    );
}
