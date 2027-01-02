//! The empty body and the prelude have the same list of choice
//! keys. Their permissions, debts and physical gaps are different.
use super::*;

#[test]
fn no_exit_is_owed_for_a_plain_loop() {
    with_compiler("87/plain_loop", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for r in records.iter().skip(3) {
            let f = r.written.as_ref().ok().expect("source");
            let syntax = f.iteration.as_ref().unwrap();
            assert!(syntax.test.is_none());
            let p = r.lowered.as_ref().ok().expect("compiler control");
            assert_eq!(p.normal.entries().len(), 2);
            assert!(p
                .normal
                .entries()
                .flat_map(|(_, to)| to)
                .all(|d| *d == Some(1)));
            assert_eq!(f.ways, if r.name == "choose_a_local" { 3 } else { 2 });
            let paths = r
                .proof
                .as_ref()
                .and_then(|p| p.as_ref().ok())
                .unwrap_or_else(|| panic!("no evidence for {}", r.name));
            for (index, path) in paths.iter().enumerate() {
                let h = &path.value.observed;
                let piece = h.piece.as_ref().unwrap();
                assert_eq!(piece.to, Some(syntax.keyword));
                assert!(h.closes.iter().all(|c| !c.outer));
                assert!(h.gaps.iter().all(|g| g.last <= syntax.body.last));
                assert!(!h
                    .events
                    .iter()
                    .any(|e| matches!(e.action, Action::Return { .. })));
                if r.name == "empty_loop" {
                    assert!(path.via.is_empty() && h.turns.is_empty());
                    assert_eq!(h.gaps.len(), 1);
                    assert_eq!(h.gaps[0].first, if index == 0 { 6 } else { 7 });
                    assert_eq!(h.gaps[0].slots[0].take, Some(index == 0));
                }
                if r.name == "read_in_every_iteration" {
                    assert!(h.shared.ends.is_empty());
                    assert_eq!(h.shared.suspended.len(), 1);
                    let debt = &h.shared.suspended.values().next().unwrap()[0];
                    assert_eq!(debt.uses.iter().map(|s| s.first).collect::<Vec<_>>(), [41]);
                }
                if r.name == "move_after_assigning" {
                    let count = h.events[h.first()..]
                        .iter()
                        .filter(|e| matches!(e.action, Action::Drop { .. }))
                        .count();
                    assert_eq!(count, usize::from(index == 1));
                }
                if r.name == "choose_a_local" && index > 0 {
                    assert_eq!(path.via.len(), 1);
                    let count = h.events[h.first()..]
                        .iter()
                        .filter(|e| matches!(e.action, Action::Drop { .. }))
                        .count();
                    assert_eq!(count, path.via[0].arm);
                }
            }
        }
        let page = page::render(&file, &records);
        assert!(page.inventory.iter().all(|e| e.drawn));
        audit::publish(tcx, &file, &records, page).unwrap();
    });
}

#[test]
fn read_back_the_single_return_arrow() {
    with_compiler("87/plain_loop", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let render = || page::render(&file, &records);
        let good = render();
        let doc = Document::parse(&good.timeline_panel).unwrap();
        let arcs: Vec<_> = doc
            .descendants()
            .filter(|n| n.attribute("data-rv-kind") == Some("back"))
            .collect();
        assert!(!doc
            .descendants()
            .any(|n| n.attribute("data-rv-kind") == Some("leave")));
        let book = arcs
            .iter()
            .find(|m| m.attribute("data-rv-line") == Some("6"))
            .unwrap();
        assert_eq!(book.attribute("data-rv-ways"), Some("6"));
        assert_eq!(book.attribute("data-rv-next"), Some("4"));
        let range = book.range();
        let held = arcs
            .iter()
            .find(|m| {
                m.attribute("data-rv-line") == Some("40")
                    && m.attribute("data-rv-label") == Some("book")
            })
            .unwrap()
            .range();
        assert!(arcs
            .iter()
            .any(|m| m.attribute("data-rv-line") == Some("54")));
        audit::publish(tcx, &file, &records, good).unwrap();
        // Corrupt a single mark. A second invalid lane elsewhere in
        // the diagram would hide a missing check on this very arrow.
        for (at, from, to, reason) in [
            (
                &range,
                "leads back to the start of the loop",
                "leads back to the test",
                "",
            ),
            (&held, "in the next iteration", "after the loop", ""),
            (&held, "r is used on L41", "r is used on L42", ""),
            (
                &range,
                "data-rv-next=\"4\"",
                "data-rv-next=\"6\"",
                "wrong data-rv-next",
            ),
            (
                &range,
                "data-rv-ways=\"6\"",
                "data-rv-ways=\"4\"",
                "wrong paying leaves",
            ),
            (
                &range,
                "data-rv-kind=\"back\"",
                "data-rv-kind=\"leave\"",
                "",
            ),
        ] {
            let mut p = render();
            let mark = &p.timeline_panel[at.clone()];
            let changed = mark.replace(from, to);
            assert_ne!(mark, changed, "{from}");
            p.timeline_panel.replace_range(at.clone(), &changed);
            Document::parse(&p.timeline_panel).unwrap();
            let error = audit::publish(tcx, &file, &records, p).expect_err(from);
            if !reason.is_empty() {
                assert!(format!("{error:#}").contains(reason), "{error:#}");
            }
        }
        let mut p = render();
        p.timeline_panel.replace_range(range, "");
        assert!(audit::publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn one_body_has_several_arrivals() {
    positions::check_marks(
        "87/every_iteration",
        &[
            (
                "line",
                "55",
                "book",
                "moved on L54, so",
                "moved on L54 in an earlier iteration, so",
            ),
            (
                "dot",
                "69",
                "book",
                "The old value of book is dropped here.",
                "The old value of book is kept.",
            ),
        ],
    );
    positions::check_marks(
        "87/a_new_book",
        &[
            (
                "line",
                "22",
                "book",
                "on L24 in an earlier iteration",
                "on L24",
            ),
            (
                "dot",
                "23",
                "book",
                "If book still has a value, that value is dropped first.",
                "The old value of book is dropped here.",
            ),
            (
                "dot",
                "33",
                "first",
                "first goes out of scope.",
                "second goes out of scope.",
            ),
        ],
    );
}

#[test]
fn the_first_choice_in_the_body_is_a_real_choice() {
    positions::check_marks(
        "87/other_bodies",
        &[
            ("dot", "11", "p", "p borrows y", "p borrows x"),
            ("line", "13", "p", "reference to x", "reference to y"),
            (
                "line",
                "51",
                "p",
                "may have been reassigned",
                "was reassigned",
            ),
        ],
    );
}
