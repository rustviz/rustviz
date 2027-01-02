//! Read the ink independently of the labels on it. Use one measured
//! height for both ends of a transfer and for a change of stroke.
use super::*;

pub(super) fn heights(shape: Node<'_, '_>) -> Vec<usize> {
    shape
        .attribute("points")
        .unwrap()
        .split_whitespace()
        .map(|xy| xy.split_once(',').unwrap().1.parse().unwrap())
        .collect()
}

fn center(mark: Node<'_, '_>, kind: &str) -> usize {
    let first = mark.first_element_child().unwrap();
    match kind {
        "dot" => {
            let y = number(first, "cy");
            for shape in mark.children().filter(Node::is_element).skip(1) {
                if shape.has_tag_name("polygon") {
                    assert_eq!(heights(shape), [y - 2, y - 2, y + 4]);
                } else {
                    let path: Vec<_> = shape.attribute("d").unwrap().split_whitespace().collect();
                    let star = |i: usize| path[i].parse::<usize>().unwrap();
                    assert_eq!([star(2), star(7), star(13)], [y - 14, y - 12, y - 8]);
                }
            }
            y
        }
        "arrow" => {
            let shaft = first.next_sibling_element().unwrap();
            let head = shaft.next_sibling_element().unwrap();
            let points = shaft.attribute("points").unwrap();
            assert_eq!(first.attribute("points"), Some(points));
            let tip = points.split_whitespace().last().unwrap().replace(',', " ");
            let rotation = head
                .attribute("transform")
                .unwrap()
                .strip_prefix(&format!("translate({tip}) rotate("))
                .unwrap()
                .strip_suffix(')')
                .unwrap();
            assert!(rotation.parse::<f64>().unwrap().is_finite());
            let ys = heights(shaft);
            match ys.as_slice() {
                [a, b] if a == b => *a,
                [a, b, c] if a == b || b == c => *b, // bend at the caller
                [_, a, _, _, _, b, _, _] => usize::midpoint(*a, *b), // self move
                _ => panic!("unexpected shaft {points}"),
            }
        }
        "fn" | "build" => {
            let y = number(first, "y") + number(first, "height") / 2;
            let text = mark.last_element_child().unwrap();
            assert_eq!(number(text, "y"), y + if kind == "fn" { 6 } else { 4 });
            if kind == "build" {
                assert_eq!(
                    heights(text.prev_sibling_element().unwrap()),
                    [y - 13, y, y + 13, y]
                );
            }
            y
        }
        _ => unreachable!(),
    }
}

// The segments partition the life of a column. A shadow, edit or
// uncertainty can add a joint. No segment can run through a dot.
#[derive(Default)]
struct Column {
    dots: BTreeSet<usize>,
    strokes: BTreeMap<usize, (usize, Option<Obstacle>)>,
}
#[derive(Clone, Copy)]
struct Obstacle {
    site: [usize; 3],
    future: bool,
}
impl Column {
    fn check(self, causes: &BTreeSet<(usize, [usize; 3])>) {
        let mut here = *self.dots.first().unwrap();
        let mut empty = false;
        for (from, (to, loss)) in self.strokes {
            // A reference can become unusable without a dot of
            // its own. Require the very access cited on its line.
            if !empty && !self.dots.contains(&from) {
                if let Some(Obstacle { site, future }) = loss {
                    // Extending a loan here can make it meet a *later*
                    // access. The dashed answer starts at the edit. A
                    // past loss must still begin at the cited mark.
                    if future {
                        assert!(
                            causes
                                .range((from, [0; 3])..=(from, [usize::MAX; 3]))
                                .next()
                                .is_some(),
                            "no event at the edit"
                        );
                        assert!(
                            causes.range((to, [0; 3])..).any(|(_, at)| *at == site),
                            "missing later obstacle to extending a borrow"
                        );
                    } else {
                        assert!(
                            causes.contains(&(from, site)),
                            "missing cause at {from} for {site:?}"
                        );
                    }
                }
            }
            empty = loss.is_some();
            assert_eq!(from, here, "broken column");
            assert!(
                from < to && self.dots.range(from + 1..to).next().is_none(),
                "stroke across a dot"
            );
            here = to;
        }
        assert_eq!(Some(&here), self.dots.last(), "missing stroke");
    }
}

pub(super) fn check(group: Node<'_, '_>, source: &Source<'_>) {
    let mut transfers = dates::Transfers::default();
    let mut columns = BTreeMap::<_, Column>::new();
    let mut causes = BTreeSet::new();
    let mut required = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut signs = BTreeSet::new();
    let mut marks = vec![];
    for m in group.children().filter(|m| m.has_attribute("data-rv-kind")) {
        let kind = m.attribute("data-rv-kind").unwrap();
        let Some(slot) = m.attribute("data-rv-var") else {
            assert_eq!(m.attribute("data-rv-control"), Some("true"));
            continue;
        };
        // The family checks account for legs, rails and joins. A
        // single partition below is for a straight column only.
        if matches!(kind, "line" | "scope" | "connector") && !m.has_attribute("data-rv-ways") {
            let ys = heights(m.first_element_child().unwrap());
            let [a, b] = ys[..] else { panic!("bad stroke") };
            let loss = (m
                .last_element_child()
                .unwrap()
                .attribute("stroke-dasharray")
                == Some("4 3"))
            .then(|| {
                let d = caption(m, source);
                let item = &d.items[0];
                let links = dates::links(source, &d, item);
                let extension = item.text.contains(" would make the ");
                let site = if extension {
                    links[3]
                } else {
                    *links.last().unwrap()
                };
                Obstacle {
                    site,
                    future: extension && dates::end(source, site) > number(m, "data-rv-line"),
                }
            });
            assert!(columns
                .entry(slot)
                .or_default()
                .strokes
                .insert(a, (b, loss))
                .is_none());
            if kind != "scope" {
                let start = &source.tracks[&number(m, "data-rv-line")];
                let last = &source.tracks[&number(m, "data-rv-line-end")];
                assert!(
                    start.contains(&a) && last.contains(&b),
                    "stroke out of its rows {ys:?}"
                );
                if kind == "line" && start != last {
                    assert_eq!((a, b), (*start.end(), *last.start()));
                }
            }
        } else if matches!(kind, "dot" | "fn" | "build" | "arrow") {
            let d = caption(m, source);
            transfers.record(&d);
            marks.push((m, kind, slot, d));
        }
    }
    for (mark, kind, slot, d) in marks {
        let row = number(mark, "data-rv-line");
        assert_eq!(row, number(mark, "data-rv-line-end"));
        transfers.check(mark, source, &d, row);
        let y = center(mark, kind);
        assert!(
            source.tracks[&row].contains(&y),
            "{slot} {kind} on L{row} at {y}"
        );
        for link in &d.pieces {
            if dates::end(source, link[0]) == row {
                causes.insert((y, link[0]));
            }
        }
        if kind == "arrow" {
            // Two alternative returns can share one sign. The
            // shafts then start five pixels either side of its centre
            // and each finishes horizontally at a different lender.
            let ys = heights(mark.first_element_child().unwrap());
            let from = match ys.as_slice() {
                [a, b, c] if slot.starts_with('f') && b == c && a != b => {
                    if a < b {
                        a - 5
                    } else {
                        a + 5
                    }
                }
                _ => y,
            };
            for (port, at) in [(slot, from), (mark.attribute("data-rv-to").unwrap(), y)] {
                if !matches!(port, "literal" | "caller") {
                    required.insert((port, at));
                }
            }
        } else {
            seen.insert((slot, y));
            if kind == "dot" {
                if !mark.has_attribute("data-rv-ways") {
                    assert!(columns.entry(slot).or_default().dots.insert(y));
                }
            } else if d.items.iter().any(|i| i.fact["Function"].is_number()) {
                signs.insert((slot, y));
            }
        }
    }
    assert!(
        signs.is_subset(&required),
        "function sign without a transfer {:?}",
        signs.difference(&required).collect::<Vec<_>>()
    );
    assert!(required.is_subset(&seen), "arrow without an endpoint");
    for column in columns.into_values() {
        column.check(&causes);
    }
}
