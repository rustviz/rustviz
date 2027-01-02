//! A common mistake in the histories must still fail when the
//! independent reader checks the scope and the argument position.
use super::*;
use history::Action;

#[test]
fn the_scope_tree_and_not_the_order_of_the_dots_identifies_the_drop() {
    with_compiler("81/temporary_string", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let r = records
            .iter_mut()
            .find(|r| r.name == "two_strings")
            .unwrap();
        let draw = r
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        let replay = r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        for h in [draw, &mut replay.observed] {
            let ends: Vec<_> = h
                .events
                .iter()
                .enumerate()
                .filter_map(|(i, e)| matches!(e.action, Action::EndTemporary { .. }).then_some(i))
                .collect();
            assert_eq!(ends.len(), 2);
            h.events.swap(ends[0], ends[1]);
        }
        let e = listing::inspect(tcx, &file, &records)
            .err()
            .expect("accepted reversed drops");
        assert!(format!("{e:#}").contains("temporary from event"), "{e:#}");
    });
}

#[test]
fn the_consumer_cannot_borrow_a_different_result_from_the_same_line() {
    with_compiler("81/temporary_string", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        listing::inspect(tcx, &file, &records).unwrap();
        let r = records
            .iter_mut()
            .find(|r| r.name == "two_strings")
            .unwrap();
        let draw = r
            .values
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        let replay = r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        for h in [draw, &mut replay.observed] {
            let mut other = None;
            for e in &mut h.events {
                if let Action::Lend { value, .. } = &mut e.action {
                    if let Some(k) = other {
                        *value = k;
                    } else {
                        other = Some(*value);
                    }
                }
            }
        }
        let e = listing::inspect(tcx, &file, &records)
            .err()
            .expect("accepted different temporary");
        assert!(
            format!("{e:#}").contains("wrong temporary producer"),
            "{e:#}"
        );
    });
}

#[test]
fn the_right_side_owes_the_temporary_and_its_own_borrow_and_drop() {
    with_compiler("81/temporary_string", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = || page::render(&file, &records);
        publish(tcx, &file, &records, good()).unwrap();
        for (a, b) in [
            (
                "len borrows the temporary String immutably until it returns.",
                "len borrows the temporary String₂ immutably until it returns.",
            ),
            ("[[9,9,15]]", "[[9,25,31]]"),
            ("[[9,36,37]]", "[[9,34,35]]"),
            (
                "The temporary String₂ goes out of scope. The String it owns is dropped here.",
                "The temporary String₂ goes out of scope.",
            ),
        ] {
            let mut p = good();
            assert!(p.timeline_panel.contains(a));
            p.timeline_panel = p.timeline_panel.replace(a, b);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{a}");
        }
        for (kind, attr, value) in [
            ("dot", "data-rv-drop-ways", None),
            ("dot", "data-rv-drop-ways", Some("2")),
            ("arrow", "data-rv-ways", Some("3")),
            ("arrow", "data-rv-ways", None),
        ] {
            let mut p = good();
            let s = &mut p.timeline_panel;
            let doc = Document::parse(s).unwrap();
            let mark = doc
                .descendants()
                .find(|m| {
                    m.attribute("data-rv-kind") == Some(kind)
                        && m.attribute("data-rv-line") == Some("9")
                        && m.attribute(attr) == Some("1")
                        && m.attribute("data-rv-label") == Some("the temporary String₂")
                })
                .unwrap();
            match value {
                Some(wrong) => {
                    s.replace_range(mark.attribute_node(attr).unwrap().range_value(), wrong)
                }
                None => s.replace_range(mark.range(), ""),
            };
            Document::parse(s).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{kind} {value:?}"
            );
        }
    });
}

#[test]
fn a_clone_between_fields_cannot_supply_both_addresses() {
    paths::refused(
        "84/waiting_for_a_number",
        "a_temporary_before_a_number",
        |_, h| {
            let mut owners = h.events.iter_mut().filter_map(|e| match &mut e.action {
                Action::Lend { value, .. } => Some(value),
                _ => None,
            });
            let first = *owners.next().unwrap();
            let second = owners.next().unwrap();
            assert_ne!(*second, first);
            *second = first;
            assert!(owners.next().is_none());
            None
        },
        "wrong occurrence on selected way",
    );
}
