//! The router has already drawn its hops when we place supplemental dots.
//! Give an existing horizontal shaft the same D56 semicircle. Its endpoints,
//! head, target and element index stay where they were.
use super::Point;
use roxmltree::Node;
use std::collections::BTreeSet;
use std::ops::Range;

const RADIUS: f64 = 10.0;
// A 5px dot, half of a 5px shaft and half a pixel of outline.
const CLEARANCE: f64 = 8.0;

fn clear(x: f64, y: f64, up: bool, occupied: &BTreeSet<Point>) -> bool {
    occupied.iter().all(|&(ox, oy)| {
        let (dx, dy) = ((ox as f64 - x).abs(), oy as f64 - y);
        if dx > RADIUS + CLEARANCE || dy.abs() > RADIUS + CLEARANCE {
            return true;
        }
        // On the open side of the diameter the nearest point lies
        // on the arc. On the other side it is one of the two ends.
        let distance = if (dy <= 0.0) == up {
            (dx.hypot(dy) - RADIUS).abs()
        } else {
            (dx - RADIUS).hypot(dy)
        };
        distance >= CLEARANCE
    })
}

fn shaft(n: Node<'_, '_>, moved: &[Point], occupied: &BTreeSet<Point>) -> Option<String> {
    if !n.has_tag_name("polyline")
        || n.attribute("class") != Some("arrow-shaft")
        || n.parent_element()?.attribute("data-rv-kind") != Some("arrow")
        || n.attributes().len() != 4
        || n.attribute("stroke-width") != Some("5px")
        || n.attribute("style") != Some("fill: none;")
    {
        return None;
    }
    let points = n
        .attribute("points")?
        .split_ascii_whitespace()
        .map(|s| s.parse::<f64>().ok().filter(|x| x.is_finite()))
        .collect::<Option<Vec<_>>>()?;
    let mut vertices = points.chunks_exact(2);
    let start = vertices.next()?;
    if !vertices.remainder().is_empty() {
        return None;
    }
    let (mut from, mut row) = (start[0], start[1]);
    let mut path = format!("M {from} {row}");
    let mut changed = false;
    for next in vertices {
        let (x, y) = (next[0], next[1]);
        if y == row && (x - from).abs() > 2.0 * RADIUS {
            let mut hits = moved
                .iter()
                .copied()
                .filter(|&(ox, oy)| {
                    let center = ox as f64;
                    (oy as f64 - y).abs() < CLEARANCE
                        && center > from.min(x) + RADIUS
                        && center < from.max(x) - RADIUS
                })
                .collect::<Vec<_>>();
            hits.sort_unstable();
            let right = x > from;
            if !right {
                hits.reverse();
            }
            let step = if right { RADIUS } else { -RADIUS };
            let mut last: Option<f64> = None;
            for (ox, oy) in hits {
                let center = ox as f64;
                // Never backtrack along the shaft or intercept a second dot.
                if last.is_some_and(|prev| (prev - center).abs() < 2.0 * RADIUS) {
                    return None;
                }
                let away = oy as f64 >= y;
                let up = [away, !away]
                    .into_iter()
                    .find(|&up| clear(center, y, up, occupied))?;
                let sweep = u8::from(up == right);
                path.push_str(&format!(
                    " L {} {y} A {RADIUS} {RADIUS} 0 0 {sweep} {} {y}",
                    center - step,
                    center + step
                ));
                last = Some(center);
                changed = true;
            }
        }
        path.push_str(&format!(" L {x} {y}"));
        (from, row) = (x, y);
    }
    changed.then(|| {
        format!(r#"<path class="arrow-shaft" stroke-width="5px" d="{path}" style="fill: none;"/>"#)
    })
}

pub(super) fn changes(
    nodes: &[Node<'_, '_>],
    moved: &[Point],
    occupied: &BTreeSet<Point>,
) -> Vec<(Range<usize>, String)> {
    if moved.is_empty() {
        return vec![];
    }
    nodes
        .iter()
        .filter_map(|&n| Some((n.range(), shaft(n, moved, occupied)?)))
        .collect()
}
