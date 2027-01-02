//! A return with alternative evidence projects to the very same
//! ordered links at all endpoints of any one visit. Check this
//! directly in the two public panels, including the call sign.
use super::*;

type Links = BTreeMap<u64, Vec<Vec<[usize; 3]>>>;

#[derive(Default)]
struct Return<'a> {
    dots: BTreeMap<&'a str, (usize, Links)>,
    arrow: Option<(&'a str, &'a str, usize, Links)>,
}

fn visits(m: Node<'_, '_>) -> u64 {
    let set = u64::from_str_radix(m.attribute("data-rv-ways").unwrap(), 16).unwrap();
    assert_ne!(set, 0);
    set
}

pub(super) fn split(mark: Node<'_, '_>, d: &Details) -> Links {
    let [item] = d.items.as_slice() else {
        panic!("combined release")
    };
    let ids = &item.pieces;
    let mut bits = visits(mark);
    let mut links = Links::new();
    for rest in ids[1..].split(|&i| i == ids[0]) {
        assert_ne!(bits, 0);
        let bit = 1 << bits.trailing_zeros();
        bits ^= bit;
        assert!(!rest.is_empty(), "missing issue");
        let ranges = std::iter::once(ids[0])
            .chain(rest.iter().copied())
            .map(|i| d.pieces[i - 1].clone())
            .collect();
        assert!(links.insert(bit, ranges).is_none());
    }
    assert_eq!(bits, 0, "missing visit");
    links
}

// The public links distinguish an address supplied directly
// (anchor, issue) from a borrow kept alive through another
// operand (also the read, and possibly a lifetime witness).
// The second may end even where no such address reached the call.
fn direct_returns(group: Node<'_, '_>, source: &Source<'_>) {
    let mut ends = BTreeMap::new();
    let mut signs = BTreeMap::new();
    let mut owners = vec![];
    for mark in group.children().filter(|n| n.has_tag_name("g")) {
        let name = || mark.attribute("data-rv-var").unwrap();
        match mark.attribute("data-rv-kind").unwrap() {
            "fn" => {
                let rect = mark.first_element_child().unwrap();
                let y = number(rect, "y") + number(rect, "height") / 2;
                let x = number(rect, "x") + number(rect, "width") / 2;
                assert!(signs.insert((name(), x, y), mark).is_none());
            }
            "arrow"
                if mark.attribute("data-rv-event") == Some("end_borrow")
                    && name().starts_with('f') =>
            {
                let to = mark.attribute("data-rv-to").unwrap();
                let (_, y) = sign_endpoint(mark, true);
                assert!(ends.insert((to, y), mark).is_none());
            }
            "dot"
                if mark
                    .attribute("data-rv-details")
                    .unwrap()
                    .contains("Release") =>
            {
                let d = caption(mark, source);
                let item = &d.items[0];
                let witness = &item.pieces;
                if item.text.starts_with("Rust has copied the element, so ")
                    || item.text.starts_with("The result of ")
                        && item.text.contains(" isn’t used, so ")
                    || item.text.contains(" has returned, so ")
                        && witness.len().is_multiple_of(2)
                        && witness.chunks_exact(2).all(|pair| pair[0] == witness[0])
                {
                    owners.push((name(), mark));
                }
            }
            _ => {}
        }
    }
    for (name, dot) in owners {
        let y = number(dot.first_element_child().unwrap(), "cy");
        let arrow = ends[&(name, y)];
        assert_eq!(
            dot.attribute("data-rv-details"),
            arrow.attribute("data-rv-details")
        );
        let call = arrow.attribute("data-rv-var").unwrap();
        let (x, at) = sign_endpoint(arrow, false);
        assert_eq!(at, y);
        let (end, _) = sign_endpoint(arrow, true);
        let centre = if end < x { x + 10 } else { x - 10 };
        let sign = signs[&(call, centre, y)];
        assert_eq!(
            arrow.attribute("data-rv-label"),
            sign.attribute("data-rv-label")
        );
        assert!(arrow
            .children()
            .any(|n| n.attribute("stroke-dasharray") == Some("5 3")));
        for part in [arrow, sign] {
            assert_eq!(
                part.attribute("data-rv-line"),
                dot.attribute("data-rv-line")
            );
            assert_eq!(
                part.attribute("data-rv-ways"),
                dot.attribute("data-rv-ways")
            );
        }
    }
}

pub(super) fn check(group: Node<'_, '_>, source: &Source<'_>) {
    direct_returns(group, source);
    let mut returns = BTreeMap::<_, Return<'_>>::new();
    let mut signs = BTreeMap::new();
    for m in group.children().filter(|n| n.has_tag_name("g")) {
        let kind = m.attribute("data-rv-kind").unwrap();
        if kind == "fn" && m.has_attribute("data-rv-ways") {
            let r = m.first_element_child().unwrap();
            assert!(r.has_tag_name("rect"));
            let y = number(r, "y") + number(r, "height") / 2;
            let name = m.attribute("data-rv-var").unwrap();
            assert!(signs.insert((name, y), visits(m)).is_none());
        }
        if !m
            .attribute("data-rv-details")
            .is_some_and(|s| s.contains("ReleaseOn"))
        {
            continue;
        }
        let d = caption(m, source);
        let Some(id) = d.items[0].fact.get("ReleaseOn") else {
            continue;
        };
        let [issue, anchor, first] = serde_json::from_value::<[u64; 3]>(id.clone()).unwrap();
        let p = returns.entry((issue, anchor, first)).or_default();
        let links = split(m, &d);
        let name = m.attribute("data-rv-var").unwrap();
        match kind {
            "dot" => {
                let y = number(m.first_element_child().unwrap(), "cy");
                assert!(p.dots.insert(name, (y, links)).is_none());
            }
            "arrow" => {
                assert_eq!(m.attribute("data-rv-event"), Some("end_borrow"));
                let to = m.attribute("data-rv-to").unwrap();
                let shaft = m
                    .children()
                    .find(|n| n.attribute("class") == Some("shaft arrow-shaft"))
                    .unwrap();
                let y = track(shaft).next().unwrap();
                assert!(track(shaft).all(|v| v == y));
                assert!(p.arrow.replace((name, to, y, links)).is_none());
            }
            _ => panic!("wrong release glyph"),
        }
    }
    for ((issue, anchor, first), mut p) in returns {
        let owner = if let Some((from, to, y, arrows)) = p.arrow {
            let (at, owner) = p.dots.remove(to).unwrap();
            assert_eq!(y, at);
            for (bit, links) in &arrows {
                assert_eq!(&owner[bit], links);
            }
            if from.starts_with('f') {
                assert_eq!(signs[&(from, y)], arrows.keys().sum::<u64>());
            } else {
                assert_eq!(p.dots.remove(from), Some((at, arrows)));
            }
            owner
        } else {
            p.dots.pop_first().unwrap().1 .1
        };
        assert!(p.dots.is_empty());
        let (&witness, evidence) = owner.first_key_value().unwrap();
        assert_eq!(first, witness);
        assert_eq!(source.bytes(evidence[0][0]).start, anchor as usize);
        let root = evidence[1][0];
        let id = source.release_origin(root, evidence.iter().map(|p| p[0]));
        assert_eq!(source.bytes(id).start, issue as usize);
    }
}
