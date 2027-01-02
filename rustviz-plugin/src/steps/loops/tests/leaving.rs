//! The outgoing token, the state on arrival and the list of
//! destructions are three different observations.
use super::*;
use crate::steps::history::Cause;

#[test]
fn a_break_has_its_own_source_and_destination() {
    with_compiler("87/leaving", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let render = || page::render(&file, &records);
        let good = render();
        assert!(good.inventory.iter().all(|e| e.drawn));
        audit::publish(tcx, &file, &records, render()).unwrap();
        let doc = Document::parse(&good.timeline_panel).unwrap();
        let select = |kind: &str, line: &str, label: &str| {
            doc.descendants()
                .find(|e| {
                    e.attribute("data-rv-kind") == Some(kind)
                        && e.attribute("data-rv-line") == Some(line)
                        && e.attribute("data-rv-label") == Some(label)
                })
                .unwrap()
        };
        let start = select("head", "6", "book");
        let edge = select("break", "24", "book");
        let end = select("dot", "35", "copy");
        assert_eq!(edge.attribute("data-rv-ways"), Some("12"));
        assert_eq!(edge.attribute("data-rv-next"), Some("12"));
        assert_eq!(end.attribute("data-rv-drop"), Some("true"));
        assert_eq!(end.attribute("data-rv-drop-ways"), Some("12"));
        assert!(!doc
            .descendants()
            .any(|e| e.attribute("data-rv-kind") == Some("back")
                && matches!(
                    e.attribute("data-rv-line"),
                    Some("6" | "14" | "54" | "65" | "79")
                )));
        let ring = edge.last_element_child().unwrap();
        let exit = ring.attribute("cy").unwrap().parse::<usize>().unwrap();
        let reject = |node: roxmltree::Node<'_, '_>, change: String| {
            let mut p = render();
            let at = node.range();
            assert_ne!(&p.timeline_panel[at.clone()], change);
            p.timeline_panel.replace_range(at, &change);
            Document::parse(&p.timeline_panel).unwrap();
            let error = audit::publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                !format!("{error:#}").contains("timeline group sizes"),
                "{error:#}"
            );
        };
        for m in [start, edge, end] {
            reject(m, String::new());
        }
        let arrow = &good.timeline_panel[edge.range()];
        for (old, new) in [
            ("data-rv-kind=\"break\"", "data-rv-kind=\"leave\""),
            ("data-rv-ways=\"12\"", "data-rv-ways=\"10\""),
            ("data-rv-next=\"12\"", "data-rv-next=\"10\""),
            ("data-rv-line=\"24\"", "data-rv-line=\"23\""),
            ("leaves the loop", "starts the loop"),
        ] {
            reject(edge, arrow.replace(old, new));
        }
        // Keep the ring and shaft together but land a whole
        // track early. A valid path needs the actual common exit.
        reject(
            edge,
            arrow
                .replace(&format!(",{exit} "), &format!(",{} ", exit - 36))
                .replace(&format!(",{exit}\""), &format!(",{}\"", exit - 36))
                .replace(&format!("cy=\"{exit}\""), &format!("cy=\"{}\"", exit - 36)),
        );
    });
}

#[test]
fn a_local_closes_at_the_break_before_the_outer_value() {
    with_compiler("87/books_at_break", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter().find(|r| r.name == "before_break").unwrap();
        let proof = r.proof.as_ref().unwrap().as_ref().unwrap();
        let mut charged = vec![];
        for path in proof.iter() {
            let h = &path.value.observed;
            let Some(d) = h.piece.as_ref().unwrap().departure else {
                continue;
            };
            assert_eq!(d.site.first, 24);
            let mut paid = vec![];
            for e in &h.events[d.first..d.end] {
                if let Action::Drop {
                    cause: Cause::Exit(s),
                    ..
                } = e.action
                {
                    assert_eq!(e.row, d.site.first);
                    paid.push(s);
                }
            }
            charged.push(paid);
        }
        assert_eq!(charged, [vec![3], vec![3, 2], vec![3], vec![3, 2]]);
        let render = || page::render(&file, &records);
        let good = render();
        audit::publish(tcx, &file, &records, render()).unwrap();
        let doc = Document::parse(&good.timeline_panel).unwrap();
        let mark = |label: &str| {
            doc.descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some("24")
                        && n.attribute("data-rv-kind") == Some("dot")
                        && n.attribute("data-rv-label") == Some(label)
                })
                .unwrap()
        };
        let inner = mark("cover");
        let outer = mark("book");
        let y = |e: roxmltree::Node<'_, '_>| {
            e.first_element_child()
                .unwrap()
                .attribute("cy")
                .unwrap()
                .parse::<usize>()
                .unwrap()
        };
        assert!(y(inner) < y(outer));
        assert_eq!(inner.attribute("data-rv-drop"), Some("true"));
        assert_eq!(outer.attribute("data-rv-drop"), Some("may"));
        let at = outer.range();
        for (old, new) in [
            ("data-rv-drop=\"may\"", "data-rv-drop=\"true\""),
            ("data-rv-drop-ways=\"24\"", "data-rv-drop-ways=\"12\""),
            ("data-rv-ways=\"36\"", "data-rv-ways=\"24\""),
            ("data-rv-line=\"24\"", "data-rv-line=\"25\""),
        ] {
            let mut p = render();
            let word = &p.timeline_panel[at.clone()];
            let changed = word.replace(old, new);
            assert_ne!(changed, word);
            p.timeline_panel.replace_range(at.clone(), &changed);
            let err = audit::publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                !format!("{err:#}").contains("timeline group sizes"),
                "{err:#}"
            );
        }
    });
}

#[test]
fn a_first_break_is_still_an_iteration() {
    positions::check_marks(
        "87/leaving_with_a_book",
        &[
            (
                "dot",
                "13",
                "book",
                "If it still owns a String, that String is dropped here.",
                "Its String is dropped here only after zero iterations.",
            ),
            (
                "dot",
                "69",
                "book",
                "only after zero iterations",
                "only in the first iteration",
            ),
            (
                "dot",
                "10",
                "book",
                "only in the first iteration",
                "only after zero iterations",
            ),
        ],
    );
}

#[test]
fn a_shared_ladder_does_not_identify_the_break() {
    with_compiler("87/books_at_break", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let pristine = records;
        let page = page::render(&file, &pristine);
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records
            .iter_mut()
            .find(|r| r.name == "same_drop_different_breaks")
            .unwrap();
        let paths = r.values.as_mut().unwrap().as_mut().unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
        let first = paths
            .iter()
            .nth(1)
            .unwrap()
            .value
            .piece
            .as_ref()
            .unwrap()
            .departure
            .unwrap();
        let h = paths.values_mut().nth(2).unwrap();
        let p = proof.values_mut().nth(2).unwrap();
        for row in [h, &mut p.observed] {
            let d = row.piece.as_mut().unwrap().departure.as_mut().unwrap();
            assert_ne!(d.site, first.site);
            d.site = first.site;
            for e in &mut row.events[d.first..d.end] {
                e.row = d.site.first;
            }
        }
        let err = audit::publish(tcx, &file, &records, page).unwrap_err();
        assert!(
            format!("{err:#}").contains("checking the loop in same_drop_different_breaks"),
            "{err:#}"
        );
    });
}

pub(super) fn draw(example: &'static str) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        let all = page.inventory.iter().all(|item| item.drawn);
        audit::publish(tcx, &file, &records, page).unwrap();
        assert!(all);
    });
}

#[test]
fn break_and_failed_test_have_different_arrows() {
    draw("87/leaving");
}

#[test]
fn drops_depend_on_the_ways_to_this_break() {
    draw("87/books_at_break");
}

#[test]
fn exits_from_the_first_body_and_the_first_test() {
    draw("87/leaving_with_a_book");
}

#[test]
fn the_next_use_can_follow_a_break() {
    draw("87/borrow_and_leave");
    draw("87/borrows_on_exit");
}

#[test]
fn no_notice_for_a_lost_transfer() {
    with_compiler("87/leaving", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "two_exits").unwrap();
        r.lowered = Err(crate::steps::Exclusion {
            reason: crate::steps::Reason::MissingFacts,
            site: None,
        });
        r.decision = crate::steps::Decision::Unchecked;
        let page = page::render(&file, &records);
        let error = audit::publish(tcx, &file, &records, page).unwrap_err();
        assert!(
            format!("{error:#}").contains("missing evidence for reachable jumps"),
            "{error:#}"
        );
    });
}

#[test]
fn no_arrow_or_question_after_an_unconditional_break() {
    with_compiler("87/after_a_break", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        assert!(page.inventory.iter().all(|e| e.drawn));
        let d = Document::parse(&page.timeline_panel).unwrap();
        let jumps: Vec<_> = d
            .descendants()
            .filter(|n| n.attribute("data-rv-kind") == Some("break"))
            .filter_map(|n| n.attribute("data-rv-line")?.parse::<usize>().ok())
            .filter(|&i| i <= 18)
            .collect();
        assert_eq!(jumps, [8, 15]);
        for (name, row) in [("written_after_a_break", 9), ("another_break", 16)] {
            let r = records.iter().find(|r| r.name == name).unwrap();
            let p = r.lowered.as_ref().ok().unwrap().iteration.as_ref().unwrap();
            assert_eq!(p.jumps.len(), 1);
            assert_eq!(p.syntax.breaks.len(), if row == 16 { 2 } else { 1 });
            for path in r.proof.as_ref().unwrap().as_ref().unwrap().iter() {
                let h = &path.value.observed;
                assert!(h.gaps.iter().all(|g| row < g.first || row > g.last));
                assert!(h.events.iter().all(|e| e.row != row));
            }
        }
        audit::publish(tcx, &file, &records, page).unwrap();
    });
}

#[test]
fn a_declaration_survives_an_unreachable_call() {
    with_compiler("87/after_a_break", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let read = records
            .iter()
            .find(|r| r.name == "read")
            .unwrap()
            .def
            .local_def_index
            .as_u32();
        let body = records
            .iter_mut()
            .find(|r| r.name == "written_after_a_break")
            .unwrap();
        let written = body.written.as_mut().ok().unwrap();
        let lowered = body.lowered.as_mut().ok().unwrap();
        assert!(written.interfaces.remove(&read).is_some());
        assert!(lowered.interfaces.remove(&read).is_some());
        let error = audit::publish(tcx, &file, &records, page).expect_err("omitted declaration");
        assert!(format!("{error:#}").contains("declarations"), "{error:#}");
    });
}
