//! Change the answer on an otherwise complete page. In particular,
//! change the words in both the tooltip and the linked pieces.
use super::*;

#[test]
fn the_right_side_has_its_own_words_support_and_drop() {
    with_compiler("80/first_steps", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();

        for (label, text, wrong) in [
            (
                "right side",
                "The right side of &amp;&amp;.",
                "The right side of ||.",
            ),
            (
                "skip",
                "The right side of &amp;&amp; is skipped.",
                "The right side of &amp;&amp;.",
            ),
            ("skip link", "[[4,13,15]]", "[[4,16,30]]"),
            ("right link", "[[4,16,30]]", "[[4,13,15]]"),
            (
                "reason",
                "s may have moved on L12, so you can’t use s.",
                "You can use s.",
            ),
            (
                "conditional drop",
                "data-rv-drop-ways=\"2\"",
                "data-rv-drop-ways=\"1\"",
            ),
        ] {
            let mut p = page::render(&file, &records);
            let s = &mut p.timeline_panel;
            assert!(s.contains(text));
            *s = s.replace(text, wrong);
            Document::parse(s).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{label}");
        }

        for (kind, ways, wrong) in [
            ("leg", "3", None),
            ("leg", "4", Some("1")),
            ("leg", "3", Some("7")),
        ] {
            let mut p = page::render(&file, &records);
            let s = &mut p.timeline_panel;
            let doc = Document::parse(s).unwrap();
            let leg = doc
                .descendants()
                .find(|m| {
                    m.attribute("data-rv-kind") == Some(kind)
                        && m.attribute("data-rv-line") == Some("4")
                        && m.attribute("data-tooltip-text")
                            .is_some_and(|w| w.starts_with("The right side"))
                        && m.attribute("data-rv-ways") == Some(ways)
                })
                .unwrap();
            if let Some(instead) = wrong {
                s.replace_range(
                    leg.attribute_node("data-rv-ways").unwrap().range_value(),
                    instead,
                );
            } else {
                s.replace_range(leg.range(), "");
            }
            Document::parse(s).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{ways} -> {wrong:?}"
            );
        }
    });
}

#[test]
fn the_input_must_have_its_own_date_before_the_write() {
    with_compiler("80/input_dates", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let s = &mut p.timeline_panel;
        let doc = Document::parse(s).unwrap();
        let r = doc
            .descendants()
            .find(|m| {
                m.attribute("data-rv-kind") == Some("dot")
                    && m.attribute("data-rv-line") == Some("13")
                    && m.attribute("data-tooltip-text") == Some("b is read here.")
            })
            .unwrap()
            .range();
        s.replace_range(r, "");
        Document::parse(s).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn a_later_check_cannot_be_dated_at_the_assignment() {
    with_compiler("82/later_reader", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();

        for (line, wrong) in [
            ("26", None),
            ("37", None),
            ("26", Some("23")),
            ("37", Some("34")),
        ] {
            let mut p = page::render(&file, &records);
            let s = &mut p.timeline_panel;
            let doc = Document::parse(s).unwrap();
            let start = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some(line)
                        && n.attribute("data-tooltip-text")
                            == Some("The call to record starts here.")
                })
                .unwrap();
            if let Some(earlier) = wrong {
                let range = start.range();
                let amended =
                    s[range.clone()].replace(&format!("=\"{line}\""), &format!("=\"{earlier}\""));
                assert_ne!(s[range.clone()], amended);
                s.replace_range(range, &amended);
            } else {
                s.replace_range(start.range(), "");
            }
            Document::parse(s).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "start on {line} -> {wrong:?}"
            );
        }
        for (text, wrong) in [
            ("[[22,11,15]]", "[[23,8,12]]"),
            ("was checked for a mutable borrow", "was borrowed mutably"),
            (
                "The call to record starts here.",
                "The call to record ends here.",
            ),
        ] {
            let mut p = page::render(&file, &records);
            let s = &mut p.timeline_panel;
            let doc = Document::parse(s).unwrap();
            let mark = doc
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-line") == Some("26")
                        && n.attribute("data-tooltip-text").is_some_and(|w| {
                            if text.starts_with("was") {
                                w.contains(text)
                            } else {
                                w == "The call to record starts here."
                            }
                        })
                })
                .unwrap()
                .range();
            assert!(s[mark.clone()].contains(text));
            let amended = s[mark.clone()].replace(text, wrong);
            s.replace_range(mark, &amended);
            Document::parse(s).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{wrong}");
        }
    });
}

#[test]
fn the_end_of_pop_and_its_result_need_separate_arrows() {
    with_compiler("84/decisions_on_lists", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let mut wrong = draw();
        publish(tcx, &file, &records, draw()).unwrap();
        let pop = file.text.find("pop().is_some()").unwrap();
        let at = |op: &str| format!("&quot;At&quot;:[{pop},{},&quot;{op}&quot;]", pop + 3);
        let issue = file.text.find("vec![title].pop()").unwrap();
        let end = format!("&quot;ReleaseAt&quot;:[{issue},{pop}]");
        let result = at("Call");
        let page = &mut wrong.timeline_panel;
        assert_eq!(page.matches(&end).count(), 2);
        assert!(page.contains(&result));
        *page = page.replace(&end, &result);
        Document::parse(page).unwrap();
        assert!(publish(tcx, &file, &records, wrong).is_err());
    });
}

#[test]
fn each_copy_needs_its_own_brackets_loan_and_last_use() {
    with_compiler("84/reading_a_score", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        publish(tcx, &file, &records, draw()).unwrap();
        for (old, wrong) in [
            (
                "Rust copies the value of points[1].",
                "Rust copies the value of points[0].",
            ),
            ("immutably for points[2].", "immutably for points[1]."),
            (
                "once the element is copied.",
                "before the element is copied.",
            ),
        ] {
            let mut p = draw();
            let text = &mut p.timeline_panel;
            assert!(text.matches(old).count() >= 2);
            *text = text.replace(old, wrong);
            Document::parse(text).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{wrong}");
        }
        let mut p = draw();
        let text = &mut p.timeline_panel;
        let doc = Document::parse(text).unwrap();
        let last = doc
            .descendants()
            .find(|n| {
                n.attribute("data-rv-kind") == Some("dot")
                    && n.attribute("data-tooltip-text")
                        .is_some_and(|s| s.starts_with("Rust has copied the element"))
            })
            .unwrap()
            .range();
        text.replace_range(last, "");
        Document::parse(text).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());

        let r = records.iter_mut().find(|r| r.name == "add_three").unwrap();
        let raw = &mut r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .loans
            .instructions;
        let mut found = raw.elements.values_mut();
        let first = found.next().unwrap();
        let second = found.next().unwrap();
        // Same type, same line. Even interchanging both spans and
        // both dates cannot explain the actual uses of the pointers.
        std::mem::swap(first, second);
        assert!(Member::derive(tcx, &file, &Grid::new(&file), r).is_err());
    });
}

#[test]
fn the_borrow_of_books_and_the_two_borrows_of_titles_have_different_ends() {
    with_compiler("84/copy_the_title", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        publish(tcx, &file, &records, draw()).unwrap();
        for (truth, wrong) in [
            (
                "books[0] copies a reference out of books into title.",
                "books[0] copies an element out of books into title.",
            ),
            (
                "title holds an immutable reference copied out of books.",
                "title is an immutable reference to books.",
            ),
            (
                "red and blue stay borrowed while title is used.",
                "red and books stay borrowed while title is used.",
            ),
            (
                "red and blue stay borrowed while first, second, or saved is used.",
                "red and blue stay borrowed while first or second is used.",
            ),
        ] {
            let mut p = draw();
            let text = &mut p.timeline_panel;
            assert!(text.matches(truth).count() >= 2, "{truth}");
            *text = text.replace(truth, wrong);
            Document::parse(text).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{wrong}");
        }
        let r = records.iter_mut().find(|r| r.name == "first_book").unwrap();
        let h = &mut r
            .proof
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .single_mut()
            .observed;
        let reference = h.shared.references.values_mut().next().unwrap();
        let history::Origin::Element(k) = reference.origin else {
            panic!("no title")
        };
        reference.origin = history::Origin::Result(k);
        assert!(Member::derive(tcx, &file, &Grid::new(&file), r).is_err());
    });
}

#[test]
fn the_other_shelf_supplies_the_same_destination() {
    with_compiler("84/two_shelves", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let mut changed = page::render(&file, &records);
        let text = &mut changed.timeline_panel;
        let truth = "title holds an immutable reference copied out of day or night.";
        assert!(text.matches(truth).count() >= 2);
        *text = text.replace(
            truth,
            "title holds an immutable reference copied out of day.",
        );
        Document::parse(text).unwrap();
        assert!(publish(tcx, &file, &records, changed).is_err());
        for (r, name) in records.iter_mut().take(2).zip([7, 5]) {
            let h = &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .values_mut()
                .next()
                .unwrap()
                .observed;
            let title = h
                .shared
                .enclosed
                .values_mut()
                .find(|e| matches!(e.by, history::Holder::Named {slot,..} if slot == name))
                .unwrap();
            assert_eq!(title.issues.len(), 2);
            title.issues.pop();
            assert!(Member::derive(tcx, &file, &Grid::new(&file), r).is_err());
        }
    });
}

#[test]
fn the_earlier_book_is_due_on_both_ways_and_the_new_book_on_one() {
    with_compiler("20/a_choice_of_titles", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();

        for (owner, wrong) in [("blue", Some("3")), ("red", Some("2")), ("blue", None)] {
            let mut p = page::render(&file, &records);
            let xml = &mut p.timeline_panel;
            let doc = Document::parse(xml).unwrap();
            let sentence =
                format!("println! has returned, so this immutable borrow of {owner} ends here.");
            // Change both ends of the sign together. Checking just
            // the agreement between dot and arrow would accept it.
            let parts: Vec<_> = doc
                .descendants()
                .filter(|m| {
                    m.attribute("data-rv-line") == Some("24")
                        && m.attribute("data-tooltip-text") == Some(sentence.as_str())
                })
                .map(|m| {
                    if wrong.is_some() {
                        m.attribute_node("data-rv-ways").unwrap().range_value()
                    } else {
                        m.range()
                    }
                })
                .collect();
            assert_eq!(parts.len(), 2);
            for range in parts.into_iter().rev() {
                xml.replace_range(range, wrong.unwrap_or(""));
            }
            Document::parse(xml).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{owner} {wrong:?}"
            );
        }
    });
}

#[test]
fn a_borrow_through_a_name_constrains_the_other_arm() {
    paths::refused(
        "84/who_lends_a_number",
        "which_number",
        |visit, h| {
            if visit == 1 {
                // No reborrow in None. Both the installed bag and
                // the argument of println! still require second.
                let requirements = &mut h.shared.enclosed;
                assert_eq!(requirements.len(), 2);
                for held in requirements.values() {
                    let [issue] = held.issues[..] else { panic!() };
                    assert_eq!(h.shared.loans[&issue].owner, 2);
                }
                requirements.clear();
            }
            None
        },
        "wrong lifetime requirements",
    );
}

#[test]
fn which_assignment_ends_the_restriction_on_the_name() {
    with_compiler("71/reassigned_scope", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        assert!(page.inventory.iter().all(|body| body.drawn));
        publish(tcx, &file, &records, page).unwrap();
        // The three assignments have the same text. The first
        // changes a shadowing name. The last follows the call.
        for other in ["[[8,8,9]]", "[[12,4,5]]"] {
            let mut wrong = page::render(&file, &records);
            let panel = &mut wrong.timeline_panel;
            let mark=Document::parse(panel).unwrap().descendants().find(|n|
                n.attribute("data-tooltip-text")==Some("p₁ is reassigned, so the mutable borrow on L11 no longer restricts p₁.")
            ).unwrap().range();
            let changed = panel[mark.clone()].replace("[[11,13,14]]", other);
            assert_ne!(panel[mark.clone()], changed);
            panel.replace_range(mark, &changed);
            let err = publish(tcx, &file, &records, wrong).unwrap_err();
            assert!(format!("{err:#}").contains("wrong source range"), "{err:#}");
        }
    });

    fn move_end<const ROW: usize>(_: usize, h: &mut history::History) -> Option<usize> {
        use history::{Action, Holder, Requirement};
        let other = h
            .events
            .iter()
            .position(|e| e.row == ROW && matches!(e.action, Action::Write { .. }))
            .unwrap();
        let end = h
            .shared
            .ends
            .iter_mut()
            .find(|e| matches!(e.last().map(|u| u.by), Some(Holder::Replaced { .. })))
            .unwrap()
            .last_mut();
        assert_eq!(h.events[end.after].row, 11);
        assert!(matches!(end.by,Holder::Replaced{last:Requirement::Use(k),..} if k>end.after));
        end.after = other;
        None
    }
    paths::refused(
        "71/reassigned_scope",
        "which",
        move_end::<8>,
        "wrong last demand",
    );
    paths::refused(
        "71/reassigned_scope",
        "which",
        move_end::<12>,
        "wrong last demand",
    );
}

#[test]
fn a_list_loan_cannot_stand_for_the_reference_passed_on() {
    for (file, truth, wrong) in [
        (
            "84/last_lookup",
            "books[0] passes an immutable reference from books to show.",
            "An immutable reference to books[0] is passed to show.",
        ),
        (
            "84/last_lookup",
            "The reference has been read, so this immutable borrow of books ends here.",
            "show has returned, so this immutable borrow of books ends here.",
        ),
        (
            "84/reading_a_slice",
            "title receives a string slice from books[0].",
            "title receives an immutable reference from books[0].",
        ),
        (
            "84/passing_a_title",
            "title receives an immutable reference from morning[0].",
            "title receives an immutable reference from evening[0].",
        ),
    ] {
        with_compiler(file, |tcx, mut source| {
            let mut records = read(tcx, &mut source);
            evidence(tcx, &source, &mut records, Trace::Page);
            let mut page = page::render(&source, &records);
            let panel = &mut page.timeline_panel;
            assert!(panel.matches(truth).count() >= 2, "{truth}");
            *panel = panel.replace(truth, wrong);
            Document::parse(panel).unwrap();
            assert!(publish(tcx, &source, &records, page).is_err(), "{wrong}");
        });
    }
}
