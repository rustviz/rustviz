//! Keep the words, links, signs, shafts and hit areas consistent.
//! Moving a whole pair must still respect its place in the history.
use super::*;

// Translate the two coordinates of both polylines, the head and
// the two signs of a horizontal transfer, including the hit areas.
fn shift(xml: &mut String, arrow: Element<'_>, signs: [Element<'_>; 2], dx: Px, dy: Px) {
    let mut edits = vec![];
    for mark in [arrow, signs[0], signs[1]] {
        for attr in mark.children().flat_map(|e| e.attributes()) {
            let value = attr.value();
            let step = |s: &str, n: Px| s.parse::<Px>().unwrap() + n;
            let new = match attr.name() {
                "x" => step(value, dx).to_string(),
                "y" => step(value, dy).to_string(),
                "points" if mark == arrow && !value.starts_with("0,0 ") => value
                    .split_whitespace()
                    .map(|pair| {
                        let (x, y) = pair.split_once(',').unwrap();
                        format!("{},{}", step(x, dx), step(y, dy))
                    })
                    .collect::<Vec<_>>()
                    .join(" "),
                "transform" => {
                    let (pair, rest) = value
                        .strip_prefix("translate(")
                        .unwrap()
                        .split_once(')')
                        .unwrap();
                    let (x, y) = pair.split_once(' ').unwrap();
                    format!("translate({} {}){rest}", step(x, dx), step(y, dy))
                }
                _ => continue,
            };
            edits.push((attr.range_value(), new));
        }
    }
    assert_eq!(edits.len(), 11);
    edits.sort_by_key(|e| e.0.start);
    for (range, new) in edits.into_iter().rev() {
        xml.replace_range(range, &new);
    }
}

#[test]
fn the_pair_dates_the_result_even_with_a_free_place_on_an_earlier_track() {
    with_compiler("19/between_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut page = page::render(&file, &records);
        let original = page.timeline_panel.clone();
        let doc = Document::parse(&original).unwrap();
        let arrow = doc
            .descendants()
            .find(|n| n.attribute("data-tooltip-text") == Some("delay moves a String into take."))
            .unwrap();
        let cy = |n: Element<'_>| {
            n.first_element_child()
                .unwrap()
                .attribute("cy")
                .unwrap()
                .parse::<Px>()
                .unwrap()
        };
        let dots = doc
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-kind") == Some("dot")
                    && n.attribute("data-rv-line") == Some("33")
            })
            .map(cy)
            .collect::<Vec<_>>();
        let [input, write] = dots[..] else { panic!() };
        assert!(input < write);
        let sign = |role| {
            doc.descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("fn")
                        && n.attribute("data-rv-var") == arrow.attribute(role)
                        && n.last_element_child()
                            .unwrap()
                            .attribute("y")
                            .unwrap()
                            .parse::<Px>()
                            .unwrap()
                            == write + 6
                })
                .unwrap()
        };
        shift(
            &mut page.timeline_panel,
            arrow,
            [sign("data-rv-var"), sign("data-rv-to")],
            0,
            input - write,
        );
        let err = publish(tcx, &file, &records, page).unwrap_err();
        assert!(
            format!("{err:#}").contains("effects out of order"),
            "{err:#}"
        );
    });
}

#[test]
fn both_calls_and_the_transfer_remain_obligatory() {
    with_compiler("19/between_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        let original = draft().timeline_panel;
        let doc = Document::parse(&original).unwrap();
        let find = |row, name, kind| {
            doc.descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some(row)
                        && n.attribute("data-rv-kind") == Some(kind)
                        && n.attribute("data-rv-label") == Some(name)
                })
                .unwrap()
        };
        let reject = |mark: Element<'_>, replacement: &str| {
            let mut p = draft();
            p.timeline_panel.replace_range(mark.range(), replacement);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        };
        let move_arrow = find("10", "String::from", "arrow");
        reject(move_arrow, "");
        reject(move_arrow, &original[move_arrow.range()].repeat(2));
        reject(find("10", "take", "fn"), "");
        let copy = find("22", "position", "arrow");
        let mut thick = original[copy.range()].to_owned();
        first(&mut thick, r#"stroke-width="2""#, r#"stroke-width="4""#);
        first(
            &mut thick,
            r#"data-rv-event="copy""#,
            r#"data-rv-event="move""#,
        );
        reject(copy, &thick);
        // Same name, different callee. Keep the shaft and its matching label.
        let middle = find("17", "keep", "arrow");
        let mut wrong = original[middle.range()].to_owned();
        let old = middle.attribute("data-rv-to").unwrap();
        let other = middle.attribute("data-rv-var").unwrap();
        first(
            &mut wrong,
            &format!(r#"data-rv-to="{old}""#),
            &format!(r#"data-rv-to="{other}""#),
        );
        reject(middle, &wrong);
    });
}

#[test]
fn individually_correct_arrows_do_not_authorize_a_detached_pair() {
    with_compiler("19/between_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let original = p.timeline_panel.clone();
        let doc = Document::parse(&original).unwrap();
        let find = |kind, name| {
            doc.descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some("12")
                        && n.attribute("data-rv-kind") == Some(kind)
                        && n.attribute("data-rv-label") == Some(name)
                })
                .unwrap()
        };
        let arrow = find("arrow", "String::from");
        let from = find("fn", "String::from");
        let to = find("fn", "push");
        // Shift the pair intact into the ample free space on the
        // right. Restore a sign for the reservation in its old place
        // with a fresh serial. Both arrows now work in isolation.
        shift(&mut p.timeline_panel, arrow, [from, to], 216, 0);
        let mut copy = original[to.range()].to_owned();
        let insert = {
            let moved = Document::parse(&p.timeline_panel).unwrap();
            let group = moved
                .descendants()
                .find(|n| n.attribute("data-rv-owner") == to.attribute("data-rv-body"))
                .unwrap();
            let next = group
                .children()
                .filter(|n| n.has_attribute("data-rv-id"))
                .count();
            first(
                &mut copy,
                to.attribute("data-rv-id").unwrap(),
                &format!("b{}m{next}", to.attribute("data-rv-body").unwrap()),
            );
            group.last_element_child().unwrap().range().end
        };
        p.timeline_panel.insert_str(insert, &copy);
        let err = publish(tcx, &file, &records, p).unwrap_err();
        assert!(
            format!("{err:#}").contains("separated consecutive calls"),
            "{err:#}"
        );
    });
}

// Exchange the two suppliers of a label. Keep the identities, hit
// areas, widths, heads, captions, links and shared receiver intact.
#[test]
fn the_visible_order_is_owed_even_if_every_arrow_is_true() {
    with_compiler("19/call_order", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        let original = draft().timeline_panel;
        let doc = Document::parse(&original).unwrap();
        for row in ["10", "11"] {
            let mut edits = Vec::new();
            for kind in ["arrow", "fn"] {
                let ends: Vec<_> = doc
                    .descendants()
                    .filter(|n| {
                        n.attribute("data-rv-line") == Some(row)
                            && n.attribute("data-rv-kind") == Some(kind)
                            && matches!(
                                n.attribute("data-rv-label"),
                                Some("String::from" | "corner")
                            )
                    })
                    .collect();
                let [a, b] = ends[..] else { panic!() };
                for (p, q) in a.children().zip(b.children()) {
                    for key in ["x", "points", "transform"] {
                        if let (Some(l), Some(r)) = (p.attribute_node(key), q.attribute_node(key)) {
                            // The polygon's local points are identical.
                            // Only its transform moves the head.
                            if l.value() != r.value() {
                                edits.push((l.range_value(), r.value()));
                                edits.push((r.range_value(), l.value()));
                            }
                        }
                    }
                }
            }
            assert_eq!(edits.len(), 10);
            let mut page = draft();
            edits.sort_by_key(|e| e.0.start);
            for (range, value) in edits.into_iter().rev() {
                page.timeline_panel.replace_range(range, value);
            }
            let err = publish(tcx, &file, &records, page).unwrap_err();
            assert!(
                format!("{err:#}").contains("reversed call arguments"),
                "{err:#}"
            );
        }
    });
}
