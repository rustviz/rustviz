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
    strokes: BTreeMap<usize, (usize, Option<[usize; 3]>)>,
}
impl Column {
    fn check(self, causes: &BTreeSet<(usize, [usize; 3])>) {
        let mut here = *self.dots.first().unwrap();
        let mut empty = false;
        for (from, (to, loss)) in self.strokes {
            // A reference can become unusable without a dot of
            // its own. Require the very access cited on its line.
            if !empty && !self.dots.contains(&from) {
                if let Some(at) = loss {
                    assert!(
                        causes.contains(&(from, at)),
                        "missing cause at {from} for {at:?}"
                    );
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
        let slot = m.attribute("data-rv-var").unwrap();
        if matches!(kind, "line" | "scope" | "connector") {
            let ys = heights(m.first_element_child().unwrap());
            let [a, b] = ys[..] else { panic!("bad stroke") };
            let loss = (m
                .last_element_child()
                .unwrap()
                .attribute("stroke-dasharray")
                == Some("4 3"))
            .then(|| {
                let d = caption(m, source);
                *dates::links(source, &d, &d.items[0]).last().unwrap()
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
        transfers.check(source, &d, row);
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
            for port in [slot, mark.attribute("data-rv-to").unwrap()] {
                if !matches!(port, "literal" | "caller") {
                    required.insert((port, y));
                }
            }
        } else {
            seen.insert((slot, y));
            if kind == "dot" {
                assert!(columns.entry(slot).or_default().dots.insert(y));
            } else if d.items.iter().any(|i| i.fact["Function"].is_number()) {
                signs.insert((slot, y));
            }
        }
    }
    assert!(
        signs.is_subset(&required),
        "function sign without a transfer"
    );
    assert!(required.is_subset(&seen), "arrow without an endpoint");
    for column in columns.into_values() {
        column.check(&causes);
    }
}
