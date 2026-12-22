//! Fill exposed corners where two solid pieces of one branch meet.
//! The native bevel pass sees only contiguous runs. A jump and a
//! returning arm can be emitted in several runs on the same lane.
use super::*;
use roxmltree::Node;

type Point = (i64, i64);
fn point(n: Node<'_, '_>, x: &str, y: &str) -> Option<Point> {
    let number = |s| {
        let v = n.attribute(s)?.parse::<f64>().ok()?;
        (v.fract() == 0.).then_some(v as i64)
    };
    Some((number(x)?, number(y)?))
}
pub(super) fn fill(nodes: &[Node<'_, '_>], paint: &mut String) {
    let mut covered = BTreeSet::new();
    let mut joins = BTreeMap::<_, Vec<_>>::new();
    for &n in nodes {
        let Some(h) = n.attribute("data-hash").and_then(|v| v.parse::<u64>().ok()) else {
            continue;
        };
        if n.has_tag_name("circle") {
            if let Some(p) = point(n, "cx", "cy") {
                covered.insert((h, p));
            }
        }
        if !n.has_tag_name("line") || n.has_attribute("transform") {
            continue;
        }
        let (Some(a), Some(b)) = (point(n, "x1", "y1"), point(n, "x2", "y2")) else {
            continue;
        };
        let style = n.attribute("style").unwrap_or("");
        if !n
            .attribute("class")
            .is_some_and(|s| s.split_whitespace().any(|c| c == "solid"))
        {
            continue;
        }
        if style.contains("round") || n.attribute("stroke-linecap") == Some("round") {
            covered.insert((h, a));
            covered.insert((h, b));
            continue;
        }
        if n.attribute("data-rv-part") != Some("line")
            || n.attribute("data-rv-kind") != Some("branch_line")
            || n.attribute("data-rv-state") != Some("full_privilege")
            || style != "stroke-dasharray: none;"
            || a.1 >= b.1
        {
            continue;
        }
        let Some(token) = n.attribute("data-rv-mark") else {
            continue;
        };
        joins.entry((h, token)).or_default().push((a, b));
    }
    for ((h, _), pieces) in joins {
        for &(a, b) in &pieces {
            for &(start, c) in &pieces {
                if start != b || covered.contains(&(h, b)) {
                    continue;
                }
                // The missing circular sector has area theta*r²/2.
                // Apply the normal-zoom one square pixel threshold.
                let angle = |(x, y): Point, (u, v): Point| ((u - x) as f64).atan2((v - y) as f64);
                if (angle(a, b) - angle(b, c)).abs() * 2.5 * 2.5 / 2. < 1. {
                    continue;
                }
                let (x, y) = b;
                write!(paint,r#"<line data-hash="{h}" class="solid" data-underline="none" x1="{x}" y1="{y}" x2="{x}" y2="{y}" style="stroke-linecap: round; pointer-events: none;"/>"#).unwrap();
                covered.insert((h, b));
            }
        }
    }
}
