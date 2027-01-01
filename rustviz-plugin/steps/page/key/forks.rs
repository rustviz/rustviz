//! Compound samples in the drawing key. Keep adjacent strokes on the
//! same visit. An open circle alone could equally well be on an arrow.
use super::super::details;
use super::{arrow, borrowed_dot, check_crop, coord, dot, ink, numbers, shaft, view_box, Node};
use serde_json::{json, Value};

pub(super) fn ways(n: Node<'_, '_>) -> u64 {
    u64::from_str_radix(n.attribute("data-rv-ways").unwrap(), 16).unwrap()
}

fn partition(common: Node<'_, '_>, a: Node<'_, '_>, b: Node<'_, '_>) {
    assert_ne!(ways(a), 0);
    assert_ne!(ways(b), 0);
    assert_eq!(ways(a) & ways(b), 0);
    assert_eq!(ways(a) | ways(b), ways(common));
}

fn fact(n: Node<'_, '_>) -> Value {
    let d = details(n);
    let [item] = d["items"].as_array().unwrap().as_slice() else {
        panic!("expected one explanation")
    };
    item["fact"].clone()
}

fn same_subject<'a>(mark: Node<'a, 'a>, kind: &'static str) -> impl Iterator<Item = Node<'a, 'a>> {
    mark.parent_element().unwrap().children().filter(move |n| {
        n.attribute("data-rv-kind") == Some(kind)
            && n.attribute("data-rv-var") == mark.attribute("data-rv-var")
    })
}

fn points(n: Node<'_, '_>) -> Vec<usize> {
    numbers(n.attribute("points").unwrap())
}

fn thin(group: Node<'_, '_>) -> [usize; 4] {
    let line = group.last_element_child().unwrap();
    assert_eq!(line.attribute("stroke-width"), Some("2"));
    points(line).try_into().unwrap()
}

// Show both rings on the unlabelled fork. On the variable, keep enough
// of the incident lines to identify the ring even without the full fork.
pub(super) fn column(svg: &str, sample: Node<'_, '_>, mark: Node<'_, '_>) -> String {
    let choice = coord(mark, "data-rv-choice");
    let here = |n: &Node<'_, '_>| coord(*n, "data-rv-choice") == choice;
    let ring = same_subject(mark, "fork").find(here).unwrap();
    let legs = same_subject(mark, "leg").filter(here).collect::<Vec<_>>();
    let [first, second] = legs[..] else {
        panic!("expected two legs")
    };
    partition(ring, first, second);
    let upper = ring.first_element_child().unwrap();
    let lower = ring.last_element_child().unwrap();
    assert!(upper != lower && coord(upper, "r") == 5 && coord(lower, "r") == 5);
    let (x, y, z) = (coord(upper, "cx"), coord(upper, "cy"), coord(lower, "cy"));
    assert_eq!(coord(lower, "cx"), x);
    let [left, top, width, height] = view_box(sample);
    let mut crop = String::from("<g>");
    let bare = mark.has_attribute("data-rv-control");
    if bare {
        assert!(left + 6 < x && x + 6 < left + width && top + 6 < y && z + 6 < top + height);
    } else {
        assert_eq!((left + width / 2, top + height / 2), (x, y));
        assert!(width >= 40 && height >= 24 && top + height < z - 6);
        let entry = same_subject(mark, "line")
            .find(|n| {
                let line = points(n.last_element_child().unwrap());
                line[1] <= top && line[3] == y
            })
            .unwrap();
        assert_eq!(ways(entry), ways(ring));
        crop.push_str(&ink(svg, entry));
    }
    for (arm, &leg) in legs.iter().enumerate() {
        assert_eq!(fact(leg), json!({"Way":[choice,arm]}));
        if bare {
            let rail = same_subject(mark, "rail")
                .filter(here)
                .find(|&n| ways(n) == ways(leg))
                .unwrap();
            assert_eq!(fact(rail), fact(leg));
            let [lane, a, end, b] = thin(rail);
            assert!(left + 1 < lane && lane + 1 < left + width && y < a && a < b && b < z);
            assert!(if arm == 0 { lane < x } else { lane > x });
            assert_eq!(lane, end);
            assert_eq!(thin(leg.first_element_child().unwrap()), [x, y, lane, a]);
            assert_eq!(thin(leg.last_element_child().unwrap()), [lane, b, x, z]);
            crop.push_str(&ink(svg, rail));
        }
        crop.push_str(&ink(svg, leg));
    }
    crop.push_str(&ink(svg, ring));
    crop.push_str("</g>");
    crop
}

// A thin unlabelled control can look like a waiting result. Keep the
// receipt, in this example the one supplied by get in the match.
pub(super) fn result(svg: &str, sample: Node<'_, '_>, line: Node<'_, '_>) -> String {
    let [x, y, end, z] = thin(line);
    assert_eq!(x, end);
    let [left, top, width, height] = view_box(sample);
    assert_eq!(x, left + width / 2);
    let bottom = top + height;
    assert!(y + 20 <= bottom && bottom <= z);
    let start = same_subject(line, "dot")
        .find(|n| coord(n.first_element_child().unwrap(), "cy") == y)
        .unwrap();
    let circle = start.first_element_child().unwrap();
    assert_eq!(dot(start), "dot");
    assert_eq!(coord(circle, "cx"), x);
    assert_eq!(circle.attribute("fill"), Some("var(--rv-arrow)"));
    assert_eq!(circle.attribute("fill"), line.attribute("stroke"));
    assert_eq!(ways(line), ways(start));
    check_crop(sample, start);
    format!("<g>{}{}</g>", ink(svg, line), ink(svg, start))
}

// A ring on a dashed arrow is part of a return. On every visit there
// is one ordinary end to read, even for two tips on the same column.
pub(super) fn end(stem: Node<'_, '_>) -> &'static str {
    let shared = fact(stem);
    let [call, first, second] = shared["OneEnd"].as_array().unwrap().as_slice() else {
        panic!("expected a call and two issues")
    };
    let tips = same_subject(stem, "arrow")
        .filter(|n| n.attribute("data-rv-event") == Some("end_borrow"))
        .collect::<Vec<_>>();
    assert_ne!(first, second);
    let [upper, lower] = tips[..] else {
        panic!("expected two tips")
    };
    partition(stem, upper, lower);
    let ring = stem.last_element_child().unwrap();
    assert_eq!(coord(ring, "r"), 5);
    let (x, y) = (coord(ring, "cx"), coord(ring, "cy"));
    let common = shaft(stem);
    assert_eq!(common.attribute("stroke-width"), Some("2"));
    assert_eq!(common.attribute("stroke-dasharray"), Some("5 3"));
    assert_eq!(points(common), [x + 30, y, x, y]);
    for (tip, issue, start) in [(upper, first, y - 5), (lower, second, y + 5)] {
        assert_eq!(arrow(tip), "end_borrow");
        assert_eq!(fact(tip), json!({"ReleaseAt":[issue,call]}));
        let [a, b, c, d, edge, row] = points(shaft(tip))[..] else {
            panic!("expected a bend and a tip")
        };
        assert_eq!((a, b), (x - 5, start));
        assert!(edge < c && c < a && d == row);
        assert!(if start < y { row < start } else { row > start });
        let endpoint = borrowed_dot(tip, tip.attribute("data-rv-to").unwrap(), row);
        assert_eq!(ways(tip), ways(endpoint));
        let dot = endpoint.first_element_child().unwrap();
        assert_eq!(coord(dot, "cx") + coord(dot, "r"), edge);
    }
    "end_borrow"
}
