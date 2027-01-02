use super::*;
use history::{Action, Element, Literal};

#[test]
fn even_two_matching_texts_need_the_right_element_and_length() {
    with_compiler("20/lists", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let good = draw();
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for (before, after) in [
            ("(element 0)", "(element 1)"),
            ("a moves into shelf", "b moves into shelf"),
            (
                "Two of them are clones of word",
                "Three of them are clones of word",
            ),
            ("clones of word", "clones of labels"),
            ("drops the supplied value", "keeps the supplied value"),
            ("(length)", "(element 1)"),
            ("with 4 elements", "with 3 elements"),
        ] {
            let mut p = draw();
            assert!(p.timeline_panel.contains(before));
            p.timeline_panel = p.timeline_panel.replace(before, after);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{after}");
        }
    });
}

#[test]
fn the_written_list_is_evidence_even_when_both_histories_change() {
    with_compiler("20/lists", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for name in ["zero", "scores"] {
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let b = &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed;
            for h in [a, b] {
                let fields = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Build { fields, .. } => Some(fields),
                        _ => None,
                    })
                    .unwrap();
                if name == "zero" {
                    let Element::Constant { value, .. } = &mut fields[1].element else {
                        panic!()
                    };
                    let Literal::Scalar { bits, .. } = &mut value.value else {
                        panic!()
                    };
                    *bits = "3".into();
                } else {
                    // Lose just the last written literal. No mark
                    // accounted for it in the first place.
                    fields.pop().unwrap();
                }
            }
            let draft = page::render(&file, &records);
            let err = publish(tcx, &file, &records, draft).unwrap_err();
            assert!(
                format!("{err:#}").contains(&format!("lists for {name}")),
                "{err:#}"
            );
            records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
        }
    });
}

#[test]
fn two_agreeing_histories_cannot_lose_an_inner_loan_or_a_later_conflict() {
    with_compiler("20/borrowed_books", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        assert!(good.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for (name, why) in [
            ("add_a_book", "wrong lifetime requirements"),
            ("take_one", "wrong last demand"),
            ("another_list", "wrong lifetime obstruction"),
            ("moving_the_list", "wrong permissions at break"),
        ] {
            let r = records.iter_mut().find(|r| r.name == name).unwrap();
            let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
            for h in [a, &mut proof.observed] {
                match name {
                    "add_a_book" => {
                        let books = h
                            .events
                            .iter()
                            .position(|e| matches!(e.action, Action::Write { .. }))
                            .unwrap();
                        let b = h.events.iter().position(|e| matches!(&e.action, Action::Borrow { source,.. } if source.slot == 1)).unwrap();
                        assert_eq!(
                            h.shared.enclosed.get_mut(&books).unwrap().issues.pop(),
                            Some(b)
                        );
                    }
                    "take_one" => {
                        let b = h.events.iter().rposition(|e| matches!(&e.action, Action::Borrow { source,.. } if source.slot == 1)).unwrap();
                        h.shared
                            .ends
                            .iter_mut()
                            .find(|l| l.issue == b)
                            .unwrap()
                            .last_mut()
                            .after = b + 1;
                    }
                    "another_list" => {
                        assert_eq!(
                            h.shared.blocked.get_mut(&8).unwrap().bridge.take(),
                            Some(13)
                        );
                    }
                    _ => {
                        let g = h.gaps.iter_mut().find(|g| g.first == 23).unwrap();
                        assert!(g.slots[0].demands.pop().is_some());
                    }
                }
            }
            let err = Facts::check(
                tcx,
                r.def,
                &file,
                r.written.as_ref().ok().unwrap(),
                r.proof.as_ref().unwrap().as_ref().unwrap(),
            )
            .err()
            .expect("wrong borrow accepted");
            assert!(format!("{err:#}").contains(why), "{err:#}");
        }
    });
}

#[test]
fn dates_and_suppliers_in_the_borrowed_list_picture_must_be_readable_back() {
    with_compiler("20/keeping_books", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        publish(tcx, &file, &records, draw()).unwrap();
        for (old, new) in [
            (
                "push borrows b immutably.",
                "push borrows b immutably until it returns.",
            ),
            (
                "last keeps b borrowed immutably because Rust uses one lifetime for the elements of books.",
                "last keeps b borrowed immutably.",
            ),
            (
                "one lifetime for the elements of books.",
                "one lifetime for the elements of last.",
            ),
            ("This borrow ends on L6.", "This borrow ends on L5."),
            ("all 3 immutable borrows end", "both immutable borrows end"),
            (
                "◇1 still needs the reference.",
                "◇2 still needs the reference.",
            ),
            ("You can assign books a new value.", "You can use books."),
        ] {
            let mut wrong = draw();
            assert!(wrong.timeline_panel.contains(old), "{old}");
            wrong.timeline_panel = wrong.timeline_panel.replace(old, new);
            Document::parse(&wrong.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, wrong).is_err(), "{new}");
        }
    });
}

#[test]
fn the_selected_body_can_disprove_three_matching_accounts_of_repetition() {
    use crate::steps::{
        history::{Constructor, Initialization},
        written,
    };
    with_compiler("20/repeating_books", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let good = draw();
        assert!(good.inventory.iter().all(|x| x.drawn));
        publish(tcx, &file, &records, good).unwrap();
        for (before, after) in [
            (". Two of them are clones of row", ""),
            (
                "One of them is a clone of page",
                "Two of them are clones of page",
            ),
            ("clones of the supplied reference", "clones of name"),
            (
                "At length zero, vec! drops the supplied value.",
                "At length zero, vec! keeps the supplied value.",
            ),
            (
                "with 5 elements.",
                "with 5 elements. vec! clones the supplied value.",
            ),
        ] {
            let mut page = draw();
            assert!(page.timeline_panel.contains(before), "{before}");
            page.timeline_panel = page.timeline_panel.replace(before, after);
            Document::parse(&page.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, page).is_err(), "{before}");
        }

        let r = records.iter_mut().find(|r| r.name == "shelves").unwrap();
        let written::Action::Let {
            value: Some(expr), ..
        } = &mut r.written.as_mut().ok().unwrap().body.statements[0].action
        else {
            panic!()
        };
        let written::Form::Build { shape, .. } = &mut expr.form else {
            panic!()
        };
        let change = |c: &mut Constructor| {
            let Constructor::Repeat { initialization, .. } = c else {
                panic!()
            };
            assert_eq!(*initialization, Initialization::Clone);
            *initialization = Initialization::Fill;
        };
        change(&mut shape.constructor);
        for h in [
            r.values.as_mut().unwrap().as_mut().unwrap().single_mut(),
            &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed,
        ] {
            let Action::Build { shape, .. } = &mut h.events[2].action else {
                panic!()
            };
            change(&mut shape.constructor);
        }
        let wrong = page::render(&file, &records);
        assert!(!wrong
            .timeline_panel
            .contains("Two of them are clones of row"));
        let err = publish(tcx, &file, &records, wrong).unwrap_err();
        assert!(format!("{err:#}").contains("wrong clone policy"), "{err:#}");
    });
}

#[test]
fn a_later_assignment_limits_the_claim_about_last_use() {
    with_compiler("20/replacing_books", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        publish(tcx, &file, &records, draw()).unwrap();
        let limit = "best isn’t used again before it gets a new value on L5";
        for wrong in [
            "best isn’t used after L4",
            "best isn’t used again before it gets a new value on L6",
            "b isn’t used again before it gets a new value on L5",
        ] {
            let mut page = draw();
            assert!(page.timeline_panel.contains(limit));
            page.timeline_panel = page.timeline_panel.replace(limit, wrong);
            Document::parse(&page.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, page).is_err(), "{wrong}");
        }
    });
}

#[test]
fn a_shared_view_has_a_position_even_when_both_arguments_have_the_same_name() {
    use crate::steps::written;
    with_compiler("20/borrowing_contents", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        publish(tcx, &file, &records, draw()).unwrap();
        for (before, after) in [
            (
                "A slice of the String that title refers to goes into push_str.",
                "push_str borrows the contents through title immutably.",
            ),
            (
                "sort borrows books mutably until it returns.",
                "sort reserves a mutable borrow of books.",
            ),
            (
                "books is copied into contains.",
                "page is copied into contains.",
            ),
            (
                "push_str immutably reborrows what b points to as a string slice until it returns.",
                "b is copied into push_str.",
            ),
            (
                "sort mutably reborrows what pages points to until it returns.",
                "sort immutably reborrows what pages points to until it returns.",
            ),
            (
                "sort has returned, so this immutable borrow of a ends here.",
                "reverse has returned, so this immutable borrow of a ends here.",
            ),
        ] {
            let mut wrong = draw();
            assert!(wrong.timeline_panel.contains(before));
            wrong.timeline_panel = wrong.timeline_panel.replace(before, after);
            Document::parse(&wrong.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, wrong).is_err());
        }

        // Change both histories and the ordinary expression tree.
        // All three could now omit the second conversion. Its
        // public copy arrow is due even with no conversion.
        let original = draw().timeline_panel;
        let r = records.iter_mut().find(|r| r.name == "same_pages").unwrap();
        let written::Action::Let {
            value: Some(expr), ..
        } = &mut r.written.as_mut().ok().unwrap().body.statements[1].action
        else {
            panic!()
        };
        let written::Form::Call { views, .. } = &mut expr.form else {
            panic!()
        };
        assert_eq!(views.remove(&1), Some(history::View::Slice));
        for h in [
            r.values.as_mut().unwrap().as_mut().unwrap().single_mut(),
            &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed,
        ] {
            let Action::Call { views, .. } = &mut h.events[10].action else {
                panic!()
            };
            assert_eq!(views.remove(&1), Some(history::View::Slice));
        }
        let wrong = page::render(&file, &records);
        assert_eq!(wrong.timeline_panel, original);
        assert!(wrong
            .timeline_panel
            .contains("books is copied into starts_with."));
        let err = publish(tcx, &file, &records, wrong).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong call conversion"),
            "{err:#}"
        );
    });
}

#[test]
fn a_comparison_borrows_the_right_slot_and_uses_the_written_constant() {
    use crate::steps::written;
    with_compiler("20/comparing_titles", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let original = draw().timeline_panel;
        publish(tcx, &file, &records, draw()).unwrap();
        for (before, after) in [
            (
                "== borrows other immutably until it returns.",
                "other is copied into ==.",
            ),
            (
                "other is copied into &lt;.",
                "&lt; borrows other immutably until it returns.",
            ),
            (
                "== has returned, so this immutable borrow of a ends here.",
                "== has returned, so this immutable borrow of first ends here.",
            ),
            (
                "What last points to is borrowed mutably until",
                "last is borrowed mutably until",
            ),
        ] {
            let mut changed = draw();
            assert!(changed.timeline_panel.contains(before), "{before}");
            changed.timeline_panel = changed.timeline_panel.replace(before, after);
            Document::parse(&changed.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, changed).is_err(), "{after}");
        }

        // No ink is owed for the literal, so agreement on the ink
        // cannot distinguish two different promoted strings.
        let r = records
            .iter_mut()
            .find(|r| r.name == "yellow_cover")
            .unwrap();
        let wrong = |views: &mut history::Views| {
            let Some(history::View::PromotedText { text, .. }) = views.get_mut(&1) else {
                panic!()
            };
            assert_eq!(text, "Yellow");
            *text = "Purple".into();
        };
        let tail = r.written.as_mut().ok().unwrap().body.tail.as_mut().unwrap();
        let written::Form::Call { views, .. } = &mut tail.form else {
            panic!()
        };
        wrong(views);
        for h in [
            r.values.as_mut().unwrap().as_mut().unwrap().single_mut(),
            &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed,
        ] {
            let Action::Call { views, .. } = &mut h.events[3].action else {
                panic!()
            };
            wrong(views);
        }
        let changed = page::render(&file, &records);
        assert_eq!(original, changed.timeline_panel);
        let err = publish(tcx, &file, &records, changed).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong call conversion"),
            "{err:#}"
        );
    });
}

#[test]
fn a_private_reborrow_is_still_required_for_a_temporary() {
    use crate::steps::written;
    with_compiler("20/borrowing_lists", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let original = draw().timeline_panel;
        publish(tcx, &file, &records, draw()).unwrap();
        for (before, after) in [
            (
                "count receives an immutable reference.",
                "count receives a mutable reference.",
            ),
            (
                "The temporary Vec&lt;String&gt; is borrowed mutably until count returns.",
                "The temporary Vec&lt;String&gt; is borrowed immutably until count returns.",
            ),
            (
                "divide borrows the temporary Vec&lt;String&gt;₂",
                "divide borrows the temporary Vec&lt;String&gt;",
            ),
            (
                "The temporary Vec&lt;String&gt;₂ goes out of scope.",
                "The temporary Vec&lt;String&gt; goes out of scope.",
            ),
        ] {
            let mut changed = draw();
            assert!(changed.timeline_panel.contains(before), "{before}");
            changed.timeline_panel = changed.timeline_panel.replace(before, after);
            Document::parse(&changed.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, changed).is_err());
        }
        // Keep the reservation of the slice. Omit the reborrow
        // which supplied DerefMut. The visible marks stay put.
        let r = records.iter_mut().find(|r| r.name == "reverse").unwrap();
        let written::Action::Evaluate(value) =
            &mut r.written.as_mut().ok().unwrap().body.statements[0].action
        else {
            panic!()
        };
        let written::Form::Call { args, .. } = &mut value.form else {
            panic!()
        };
        let written::Form::Lend { forward, .. } = &mut args[0].form else {
            panic!()
        };
        assert!(forward.take().is_some());
        for h in [
            r.values.as_mut().unwrap().as_mut().unwrap().single_mut(),
            &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed,
        ] {
            let chain = h.shared.forwarded.get_mut(&5).unwrap();
            assert_eq!(chain.remove(0).kind, history::BorrowKind::Mutable);
        }
        let changed = page::render(&file, &records);
        assert_eq!(original, changed.timeline_panel);
        let err = publish(tcx, &file, &records, changed).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong forwarded temporary loan"),
            "{err:#}"
        );
    });
}

#[test]
fn a_folded_argument_still_needs_a_source_interval() {
    use crate::steps::written;
    with_compiler("20/printing_titles", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        assert!(good.inventory.iter().all(|r| r.drawn));
        let drawn = good.timeline_panel.clone();
        publish(tcx, &file, &records, good).unwrap();
        // Forget the final number next to a surviving argument.
        // No mark or formatter was required for that number.
        let r = records.iter_mut().find(|r| r.name == "weight").unwrap();
        let written::Action::Evaluate(expr) =
            &mut r.written.as_mut().ok().unwrap().body.statements[0].action
        else {
            panic!()
        };
        let written::Form::Format {
            format: crate::steps::formatting::Consumer::Print(format),
            ..
        } = &mut expr.form
        else {
            panic!()
        };
        let lost = format.inlined.pop().unwrap();
        for h in [
            r.values.as_mut().unwrap().as_mut().unwrap().single_mut(),
            &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed,
        ] {
            let Action::Call {
                format: Some(crate::steps::formatting::Consumer::Print(form)),
                ..
            } = &mut h.events[4].action
            else {
                panic!()
            };
            assert_eq!(form.inlined.pop(), Some(lost));
        }
        let changed = page::render(&file, &records);
        assert_eq!(drawn, changed.timeline_panel);
        let err = publish(tcx, &file, &records, changed).unwrap_err();
        assert!(
            format!("{err:#}").contains("unaccounted printed argument"),
            "{err:#}"
        );
    });
}
