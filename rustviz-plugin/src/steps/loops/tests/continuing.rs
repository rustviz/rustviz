//! A continuing transfer has a source inside an arm and a set
//! of possible next arrivals. Check both independently.
use super::{leaving::draw, *};

#[test]
fn two_ways_back_with_different_borrows() {
    with_compiler("87/read_on_return", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let render = || page::render(&file, &records);
        let good = render();
        assert!(good.inventory.iter().all(|e| e.drawn));
        audit::publish(tcx, &file, &records, render()).unwrap();
        let doc = Document::parse(&good.timeline_panel).unwrap();
        let arrow = |kind: &str, name: &str| {
            doc.descendants()
                .find(|e| {
                    e.attribute("data-rv-kind") == Some(kind)
                        && e.attribute("data-rv-line") == Some("32")
                        && e.attribute("data-rv-label") == Some(name)
                })
                .unwrap()
        };
        let first = arrow("continue", "first");
        let second = arrow("back", "second");
        for (node, owner, line) in [(first, "first", "36"), (second, "second", "39")] {
            assert_eq!(node.attribute("data-rv-line-end"), Some(line));
            assert_eq!(
                node.attribute("data-tooltip-text").unwrap(),
                format!("r is used on L33 in the next iteration, so {owner} stays borrowed here.")
            );
        }
        assert_eq!(
            arrow("continue", "second").attribute("data-tooltip-text"),
            Some("This continue goes back to the start of the loop.")
        );
        assert_eq!(
            arrow("back", "first").attribute("data-tooltip-text"),
            Some("The end of the body leads back to the start of the loop.")
        );
        let mask = |n: roxmltree::Node<'_, '_>, attr: &str| {
            u64::from_str_radix(n.attribute(attr).unwrap(), 16).unwrap()
        };
        let a = mask(first, "data-rv-next");
        let b = mask(second, "data-rv-next");
        assert!(a != 0 && b != 0 && a & b == 0);
        let at = first.range();
        let correct = &good.timeline_panel[at.clone()];
        let reject = |replacement: String| {
            let mut p = render();
            assert_ne!(correct, replacement);
            p.timeline_panel.replace_range(at.clone(), &replacement);
            Document::parse(&p.timeline_panel).unwrap();
            let error = audit::publish(tcx, &file, &records, p).unwrap_err();
            assert!(format!("{error:#}").contains("timeline panel"), "{error:#}");
        };
        reject(String::new());
        for wrong in [b, a | b] {
            reject(correct.replace(
                &format!("data-rv-next=\"{a:x}\""),
                &format!("data-rv-next=\"{wrong:x}\""),
            ));
        }
        for (from, to) in [
            ("data-rv-kind=\"continue\"", "data-rv-kind=\"break\""),
            ("data-rv-line-end=\"36\"", "data-rv-line-end=\"39\""),
            ("is used on L33", "may be used on L33"),
            ("on L33 in the next iteration", "on L38 after the loop"),
            ("so first stays", "so second stays"),
        ] {
            reject(correct.replace(from, to));
        }
    });
}

#[test]
fn one_live_copy_on_one_return() {
    with_compiler("87/continuing", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        let d = Document::parse(&page.timeline_panel).unwrap();
        let local = |row: &str| {
            d.descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-label") == Some("copy")
                        && n.attribute("data-rv-line") == Some(row)
                })
                .unwrap()
        };
        assert_eq!(local("42").attribute("data-rv-drop"), None);
        let owned = local("44");
        assert_eq!(owned.attribute("data-rv-drop"), Some("true"));
        assert_eq!(
            owned.attribute("data-rv-ways"),
            owned.attribute("data-rv-drop-ways")
        );
        assert!(!d
            .descendants()
            .any(|n| n.attribute("data-rv-line") == Some("38")
                && n.attribute("data-rv-kind") == Some("back")));
        let r = records
            .iter()
            .find(|r| r.name == "two_ways_to_continue")
            .unwrap();
        let mut jumps = std::collections::BTreeSet::new();
        for p in r.proof.as_ref().unwrap().as_ref().unwrap().iter() {
            let h = &p.value.observed;
            let v = h.piece.as_ref().unwrap();
            if v.from.is_none() || v.to.is_none() {
                assert!(v.departure.is_none());
                continue;
            }
            let d = v.departure.unwrap();
            assert_eq!(Some(d.target), v.to);
            jumps.insert(d.site.first);
            assert_eq!(d.end, h.events.len());
            assert_eq!(d.end - d.first, usize::from(d.site.first == 44));
            for e in &h.events[d.first..d.end] {
                assert_eq!(e.row, 44);
                assert!(matches!(e.action, Action::Drop { .. }));
            }
        }
        assert_eq!(jumps, std::collections::BTreeSet::from([42, 44]));
        audit::publish(tcx, &file, &records, page).unwrap();
    });
}

#[test]
fn two_arms_sharing_a_successor_still_have_two_edges() {
    with_compiler("87/other_ways", |tcx, mut file| {
        let mut rows = read(tcx, &mut file);
        evidence(tcx, &file, &mut rows, Trace::Page);
        let page = page::render(&file, &rows);
        let mut rows = read(tcx, &mut file);
        evidence(tcx, &file, &mut rows, Trace::Page);
        let row = rows.iter_mut().find(|r| r.name == "both_ways").unwrap();
        let body = row
            .lowered
            .as_ref()
            .ok()
            .unwrap()
            .iteration
            .as_ref()
            .unwrap();
        let mut labels = body.continues.iter();
        let (&(left, a), &first) = labels.next().unwrap();
        let (&(right, b), &second) = labels.next().unwrap();
        assert!(labels.next().is_none());
        assert_eq!(left, right);
        assert_ne!(a, b);
        assert_ne!(first, second);
        // Corrupt the same visit in both accounts. Publication
        // must recover the original switch edge from the compiler.
        let proof = row.proof.as_mut().unwrap().as_mut().unwrap();
        let path = row
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .nth(1)
            .unwrap();
        let observed = &mut proof.values_mut().nth(1).unwrap().observed;
        for h in [path, observed] {
            let d = h.piece.as_mut().unwrap().departure.as_mut().unwrap();
            d.site = if d.site == first { second } else { first };
        }
        let reason = audit::publish(tcx, &file, &rows, page).unwrap_err();
        assert!(
            format!("{reason:#}").contains("checking the loop in both_ways"),
            "{reason:#}"
        );
    });
}

#[test]
fn continue_can_leave_an_empty_body() {
    draw("87/continuing")
}
#[test]
fn read_on_each_return() {
    draw("87/read_on_return")
}
#[test]
fn continuing_on_either_arm() {
    draw("87/other_ways")
}
#[test]
fn supplying_a_fresh_local_on_a_later_visit() {
    draw("87/returning_a_book")
}
#[test]
fn an_arm_can_land_on_the_header() {
    draw("87/choose_a_jump")
}
#[test]
fn move_and_replace_a_mutable_reference() {
    draw("87/next_page")
}
#[test]
fn the_next_edit_can_be_on_the_incoming_edge() {
    draw("87/at_the_header")
}
