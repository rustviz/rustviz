//! Keep the words, links, signs, shafts and hit areas consistent.
//! Moving a whole pair must still respect its place in the history.
use super::*;

// Translate the two coordinates of both polylines, the head and
// the two signs of a horizontal transfer, including the hit areas.
type Edits = Vec<(std::ops::Range<usize>, String)>;
fn shift(arrow: Element<'_>, signs: [Element<'_>; 2], dx: Px, dy: Px) -> Edits {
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
    edits
}
fn apply(xml: &mut String, mut edits: Edits) {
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
        apply(
            &mut page.timeline_panel,
            shift(
                arrow,
                [sign("data-rv-var"), sign("data-rv-to")],
                0,
                input - write,
            ),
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
    with_compiler("19/arrivals", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let original = p.timeline_panel.clone();
        let doc = Document::parse(&original).unwrap();
        let find = |kind, name| {
            doc.descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some("47")
                        && n.attribute("data-rv-kind") == Some(kind)
                        && n.attribute("data-rv-label") == Some(name)
                })
                .unwrap()
        };
        let arrow = find("arrow", "keep");
        let from = find("fn", "keep");
        let to = find("fn", "take");
        // Move the second pair away and leave a fresh sign for
        // the first transfer. Each would be fine on its own.
        apply(&mut p.timeline_panel, shift(arrow, [from, to], 52, 0));
        let mut copy = original[from.range()].to_owned();
        let insert = {
            let moved = Document::parse(&p.timeline_panel).unwrap();
            let group = moved
                .descendants()
                .find(|n| n.attribute("data-rv-owner") == from.attribute("data-rv-body"))
                .unwrap();
            let next = group
                .children()
                .filter(|n| n.has_attribute("data-rv-id"))
                .count();
            first(
                &mut copy,
                from.attribute("data-rv-id").unwrap(),
                &format!("b{}m{next}", from.attribute("data-rv-body").unwrap()),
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

struct Pair<'a> {
    left: Px,
    y: Px,
    arrow: Element<'a>,
    ends: [Element<'a>; 2],
}

impl Pair<'_> {
    fn translate(&self, dx: Px, dy: Px) -> Edits {
        shift(self.arrow, self.ends, dx, dy)
    }
}

fn pairs<'a>(doc: &'a Document<'_>, row: &str) -> Vec<Pair<'a>> {
    let marks = |kind| {
        doc.descendants().filter(move |n| {
            n.attribute("data-rv-line") == Some(row) && n.attribute("data-rv-kind") == Some(kind)
        })
    };
    marks("arrow")
        .filter(|n| {
            ["data-rv-var", "data-rv-to"]
                .into_iter()
                .all(|key| n.attribute(key).unwrap().starts_with('f'))
        })
        .map(|arrow| {
            let p = arrow
                .first_element_child()
                .unwrap()
                .attribute("points")
                .unwrap()
                .split([' ', ','])
                .map(|q| q.parse::<Px>().unwrap())
                .collect::<Vec<_>>();
            let [a, y, b, _] = p[..] else { panic!() };
            let sign = |x: Px| {
                marks("fn")
                    .find(|n| {
                        let t = n.last_element_child().unwrap();
                        t.attribute("x").unwrap().parse::<Px>().unwrap() == x
                            && t.attribute("y").unwrap().parse::<Px>().unwrap() == y + 6
                    })
                    .unwrap()
            };
            Pair {
                left: a - 10,
                y,
                arrow,
                ends: [sign(a - 10), sign(b + 10)],
            }
        })
        .collect()
}

// Exchange two pairs, leaving their identities, sizes and hit
// areas intact. Even the taller example keeps all vertical dates.
#[test]
fn the_visible_order_is_owed_even_if_every_arrow_is_true() {
    for (lesson, rows) in [
        ("19/call_order", &["10", "11"][..]),
        ("19/arrivals", &["17", "21", "42"][..]),
    ] {
        with_compiler(lesson, move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let draft = || page::render(&file, &records);
            publish(tcx, &file, &records, draft()).unwrap();
            let original = draft().timeline_panel;
            let doc = Document::parse(&original).unwrap();
            let reject = |edits| {
                let mut page = draft();
                apply(&mut page.timeline_panel, edits);
                let err = publish(tcx, &file, &records, page).unwrap_err();
                let why = format!("{err:#}");
                assert!(
                    why.contains("reversed call inputs")
                        || why.contains("reversed or overlapping free pairs"),
                    "{why}"
                );
            };
            for &row in rows {
                let all = pairs(&doc, row);
                let (a, b) = (&all[0], all.last().unwrap());
                let dx = b.left - a.left;
                assert!(dx > 0);
                let mut edits = a.translate(dx, 0);
                edits.extend(b.translate(-dx, 0));
                reject(edits);
                if row == "17" {
                    // The first free pair now stands to the right
                    // of a later column input on the same track.
                    // Even the order of the free pairs is intact.
                    assert!(a.y < b.y);
                    reject(a.translate(0, b.y - a.y));
                }
            }
        })
    }
}

#[test]
fn another_input_or_a_close_prevents_a_continuation() {
    with_compiler("19/arrivals", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let original = draft().timeline_panel;
        let doc = Document::parse(&original).unwrap();
        // Extra argument on the same row, intervening close,
        // extra argument on the preceding row.
        for row in ["21", "51", "56"] {
            let all = pairs(&doc, row);
            let [.., a, b] = all.as_slice() else { panic!() };
            let common = a.ends[1];
            assert_eq!(
                common.attribute("data-rv-var"),
                b.ends[0].attribute("data-rv-var")
            );
            assert_eq!(a.y, b.y);
            let mut edits = b.translate(a.left + 44 - b.left, 0);
            // Keep the second copy at the joint. Delete the first
            // copy and close the gap in the serial numbers.
            edits.push((common.range(), String::new()));
            for n in common.next_siblings().skip(1) {
                let id = n.attribute_node("data-rv-id").unwrap();
                let (body, k) = id.value().split_once('m').unwrap();
                edits.push((
                    id.range_value(),
                    format!("{body}m{}", k.parse::<usize>().unwrap() - 1),
                ));
            }
            let mut page = draft();
            apply(&mut page.timeline_panel, edits);
            let err = publish(tcx, &file, &records, page).unwrap_err();
            assert!(
                format!("{err:#}").contains("reversed or overlapping free pairs"),
                "{row}: {err:#}"
            );
        }
    })
}

#[test]
fn two_named_columns_still_owe_their_actual_argument_positions() {
    with_compiler("19/arrivals", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "fixed").unwrap();
        let source = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        let replay = &mut r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .observed;
        for h in [source, replay] {
            let args = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    history::Action::Call { args, .. } => Some(args),
                    _ => None,
                })
                .unwrap();
            args.swap(0, 1);
        }
        let page = page::render(&file, &records);
        let err = publish(tcx, &file, &records, page).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong call or operand producer"),
            "{err:#}"
        );
    })
}

// A complete pair can cross an edit and keep both its labels,
// the order of all supplied values and the row of the source.
// Move a result up to its input, then an input down to its result.
#[test]
fn the_arrow_between_calls_belongs_on_one_side_of_the_edit() {
    with_compiler("19/strokes", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        let original = draft().timeline_panel;
        let doc = Document::parse(&original).unwrap();
        for (row, to_earlier) in [("41", true), ("42", false)] {
            let all = pairs(&doc, row);
            let [pair] = &all[..] else {
                panic!("one result handed on")
            };
            let mut ends = doc
                .descendants()
                .filter(|n| {
                    n.attribute("data-rv-kind") == Some("line")
                        && n.attribute("data-rv-line") == Some(row)
                        && n.attribute("data-rv-line-end") == Some(row)
                        && n.attribute("data-rv-label") == Some("x")
                })
                .flat_map(|n| {
                    n.first_element_child()
                        .unwrap()
                        .attribute("points")
                        .unwrap()
                        .split_whitespace()
                })
                .map(|point| point.split_once(',').unwrap().1.parse::<Px>().unwrap())
                .collect::<Vec<_>>();
            ends.sort_unstable();
            let first = ends[0];
            let last = *ends.last().unwrap();
            assert!(first < last);
            let y = if to_earlier {
                assert!(last <= pair.y);
                first
            } else {
                assert!(pair.y <= first);
                last
            };
            let mut page = draft();
            apply(&mut page.timeline_panel, pair.translate(0, y - pair.y));
            let err = publish(tcx, &file, &records, page).unwrap_err();
            assert!(
                format!("{err:#}").contains("inline edit crosses an operation"),
                "{err:#}"
            );
        }
    });
}

#[test]
fn the_result_column_receives_the_number_at_the_load() {
    use history::{Action, Input};
    with_compiler("114/saved_number", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let mut copies = 0;
        for record in &records {
            let m = Member::derive(tcx, &file, &Grid::new(&file), record).unwrap();
            for (c, h) in m.contracts.iter().zip(&m.visits) {
                let mut g = tracks::Geometry::new(800, h, c).unwrap();
                for (save, e) in h.events.iter().enumerate() {
                    let Action::Save {
                        input: Input::From(load),
                        ..
                    } = e.action
                    else {
                        continue;
                    };
                    assert!(matches!(h.events[load].action, Action::Load { .. }));
                    assert!(h
                        .shared
                        .ends
                        .iter()
                        .any(|e| e.last().is_some_and(|u| u.after == load)));
                    // A late receipt would cross the end of the loan.
                    // The assignment after the choice has its own date.
                    g.date(load, 100).unwrap();
                    assert_eq!(g.event_height(save).unwrap(), 100);
                    assert!(matches!(h.events[save + 1].action,
                        Action::Write { input: Input::From(id), .. } if id == save));
                    g.date(save + 1, 150).unwrap();
                    assert!(g.date(save, 130).is_err());
                    copies += 1;
                }
            }
        }
        assert_eq!(copies, 3);
    });
}
