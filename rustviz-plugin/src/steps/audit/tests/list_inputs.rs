use super::*;

#[test]
fn a_generated_parent_cannot_stand_for_its_written_child() {
    use crate::steps::Reason;
    with_compiler("84/written_in_macros", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let p = page::render(&file, &records);
        assert!(p
            .inventory
            .iter()
            .map(|f| f.drawn)
            .eq([true, true, true, false, true]));
        publish(tcx, &file, &records, p).unwrap();

        let original = records[3].written.as_ref().err().unwrap();
        assert_eq!(original.reason, Reason::PatternBinding);
        let test = original.site.unwrap();
        let start = file.text[..test.start].rfind("eprintln!").unwrap();
        let end = file.text[start..].find("});").unwrap() + start + 2;
        let outer = file.range(start, end).unwrap();
        let other_body = records[2].heading;
        for (reason, site) in [
            (Reason::PatternBinding, outer),
            (Reason::IfArgument, test),
            (Reason::Match, test),
            (Reason::PatternBinding, other_body),
        ] {
            let err = records[3].written.as_mut().err().unwrap();
            err.site = Some(site);
            err.reason = reason;
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(format!("{err:#}").contains("no source witness"), "{err:#}");
        }
    })
}

#[test]
fn storing_the_result_continues_the_borrow_until_the_list_is_used() {
    with_compiler("84/storing_a_slice", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        let p = draw();
        assert!(p.inventory.iter().all(|r| r.drawn));
        publish(tcx, &file, &records, p).unwrap();

        for (right, wrong) in [
            ("[[22,55,58]]", "[[22,11,15]]"),
            (
                "result is passed to push, so this borrow ends on L4",
                "result is passed to push, so this borrow ends on L3",
            ),
            (
                "through name[..] for insert. This borrow ends on L11",
                "through name[..] for insert. This borrow ends on L9",
            ),
        ] {
            let mut p = draw();
            assert!(p.timeline_panel.contains(right), "{right}");
            p.timeline_panel = p.timeline_panel.replace(right, wrong);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{wrong}");
        }
    })
}

#[test]
fn an_address_passed_to_a_method_keeps_the_list_borrowed_until_return() {
    reject_word_change(
        "84/first_title",
        "len has returned, so this immutable borrow of books ends here.",
        "Rust has copied the element, so this immutable borrow of books ends here.",
    );
}

#[test]
fn a_constant_at_the_same_cut_does_not_consume_the_tag_again() {
    with_compiler("27/still_checked", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        assert!(page.inventory.iter().all(|f| f.drawn));
        publish(tcx, &file, &records, page).unwrap();
    });
}

#[test]
fn the_tag_uses_the_option_before_the_switch() {
    for name in [
        "a_book_on_loan",
        "the_last_page",
        "check_both_ways",
        "look_again",
    ] {
        with_compiler("84/the_last_page", move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let page = page::render(&file, &records);
            assert!(page.inventory.iter().all(|f| f.drawn));
            publish(tcx, &file, &records, page).unwrap();
            let record = records.iter_mut().find(|r| r.name == name).unwrap();
            let proof = record
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .values_mut()
                .next()
                .unwrap();
            let h = &proof.observed;
            let date = &mut proof.loans.instructions;
            let read = h.turns[0].start - 1;
            let switch = date.switches[0][0];
            assert_eq!(date.points[read] + 1, switch);
            if name == "the_last_page" || name == "check_both_ways" {
                assert!(
                    matches!(h.events[read].action, history::Action::InspectResult {call} if call+1==read)
                );
                let ends = &h.shared.ends;
                assert_eq!(h.shared.loans[&ends[0].issue].owner, 1);
                assert_eq!(h.shared.loans[&ends[1].issue].owner, 0);
                assert_eq!(ends[0].last().unwrap().after, read - 2);
                assert_eq!(ends[1].last().unwrap().after, read);
            }
            date.points[read] = switch;
            let err = publish(tcx, &file, &records, page::render(&file, &records)).unwrap_err();
            assert!(
                format!("{err:#}").contains("tag read at wrong instruction"),
                "{err:#}"
            );
        });
    }
}

#[test]
fn the_same_number_in_the_other_arm_has_its_own_position() {
    use history::Action;
    paths::refused(
        "84/choosing_scores",
        "same_score",
        |visit, h| {
            if visit == 0 {
                // The two occurrences of 2 are eleven bytes apart.
                let e = h
                    .events
                    .iter_mut()
                    .find(|e| matches!(e.action, Action::Save { .. }))
                    .unwrap();
                let site = e.arm_value.as_mut().unwrap();
                site.start += 11;
                site.end += 11;
            }
            None
        },
        "wrong selected tail",
    );
    paths::refused(
        "84/choosing_scores",
        "another_round",
        |visit, h| {
            if visit == 1 {
                let fields = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Build { fields, .. } if fields.len() == 2 => Some(fields),
                        _ => None,
                    })
                    .unwrap();
                fields.swap(0, 1);
            }
            None
        },
        "wrong expression at construction position",
    );
}

#[test]
fn the_list_being_prepared_keeps_the_other_title_borrowed() {
    paths::refused(
        "84/getting_ready",
        "titles",
        |visit, h| {
            if visit == 0 {
                let saved = h
                    .events
                    .iter()
                    .position(|e| matches!(e.action, history::Action::PrepareList { .. }))
                    .unwrap();
                let list = h.shared.enclosed.get_mut(&saved).unwrap();
                let blue = list.issues.pop().unwrap();
                assert_eq!(h.shared.loans[&blue].owner, 2);
            }
            None
        },
        "wrong lifetime requirements",
    );
}

#[test]
fn a_chosen_number_must_link_both_the_value_and_the_list() {
    with_compiler("84/choosing_scores", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draw = || page::render(&file, &records);
        publish(tcx, &file, &records, draw()).unwrap();
        for (good, bad) in [
            ("[[73,20,21]]", "[[73,31,32]]"),
            ("[[73,4,8]]", "[[68,13,17]]"),
            ("(element 0).", "(element 1)."),
            ("(length).", "(value to repeat)."),
        ] {
            let mut p = draw();
            first(&mut p.timeline_panel, good, bad);
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err(), "{bad}");
        }
    });
}

#[test]
fn the_second_argument_only_counts_when_it_has_the_result_lifetime() {
    for (right, wrong) in [
        (
            "Using it keeps blue borrowed and may also keep red borrowed.",
            "Using it keeps blue or red borrowed.",
        ),
        (
            "Using it keeps blue or red borrowed.",
            "Using it keeps blue borrowed and may also keep red borrowed.",
        ),
    ] {
        reject_word_change("84/the_third_name", right, wrong);
    }
}

#[test]
fn the_saved_literal_still_has_to_come_from_the_selected_arm() {
    paths::refused(
        "84/the_third_name",
        "from_a_parameter",
        |visit, h| {
            if visit == 0 {
                let e = h
                    .events
                    .iter_mut()
                    .find(|e| matches!(e.action, history::Action::Save { .. }))
                    .unwrap();
                // Offer the other three-letter name to both readers.
                let leaf = e.arm_value.as_mut().unwrap();
                leaf.start += 15;
                leaf.end += 15;
            }
            None
        },
        "wrong receiver of chosen reference",
    );
}

#[test]
fn the_operand_before_the_plus_cannot_pay_for_the_one_after_it() {
    paths::refused(
        "84/choosing_the_ending",
        "two_choices",
        |visit, h| {
            if visit == 1 {
                let args = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        history::Action::Call { args, .. } if args.len() == 2 => Some(args),
                        _ => None,
                    })
                    .unwrap();
                args.swap(0, 1);
            }
            None
        },
        "wrong call or operand producer",
    );
}

#[test]
fn two_promoted_sums_still_occupy_distinct_positions() {
    paths::refused(
        "84/printing_constants",
        "same_number_twice",
        |_, h| {
            let args = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    history::Action::Call {
                        format: Some(_),
                        args,
                        ..
                    } => Some(args),
                    _ => None,
                })
                .unwrap();
            assert_ne!(args[0], args[1]);
            args.swap(0, 1);
            None
        },
        "wrong format argument",
    );
}

#[test]
fn a_literal_also_occupies_the_saved_position() {
    paths::refused(
        "84/another_title",
        "print_after",
        |visit, h| {
            if visit == 1 {
                let literal = h
                    .events
                    .iter()
                    .position(|e| {
                        matches!(
                            e.action,
                            history::Action::Save {
                                input: history::Input::Constant,
                                ..
                            }
                        )
                    })
                    .unwrap();
                let held = h.shared.enclosed.remove(&literal).unwrap();
                assert_eq!(held.issues.len(), 2);
            }
            None
        },
        "wrong lifetime requirements",
    );
}

#[test]
fn the_direct_borrow_does_not_replace_the_selected_position() {
    paths::refused(
        "84/another_title",
        "next_use",
        |visit, h| {
            if visit == 1 {
                let (saved, source) = h
                    .events
                    .iter()
                    .enumerate()
                    .find_map(|(i, e)| match e.action {
                        history::Action::Save {
                            input: history::Input::From(k),
                            ..
                        } => Some((i, k)),
                        _ => None,
                    })
                    .unwrap();
                assert!(h.shared.arguments.contains_key(&source));
                let held = h.shared.enclosed.get_mut(&saved).unwrap();
                let history::Holder::Argument { operand, .. } = &mut held.by else {
                    panic!()
                };
                assert_eq!(*operand, saved);
                *operand = source;
            }
            None
        },
        "wrong lifetime requirements",
    );
}

#[test]
fn a_search_of_a_book_requires_the_slice_of_that_book() {
    for (printed, changed) in [
        (
            "to take a slice of books[0] for contains.",
            "to take a slice of books[0] for trim.",
        ),
        (
            "through names[0] for to_string.",
            "through names[0]. A string slice is passed to to_string.",
        ),
    ] {
        reject_word_change("84/looking_at_a_title", printed, changed);
    }
}

#[test]
fn two_identical_keys_still_have_two_addresses() {
    use history::{Action, Input, Operator};
    paths::refused(
        "84/waiting_for_a_number",
        "two_copies",
        |_, h| {
            let mut copied = h.events.iter_mut().filter_map(|e| match &mut e.action {
                Action::Compute {
                    operator: Operator::CopyElement,
                    args,
                    ..
                } => {
                    let [Input::From(k)] = args.as_mut_slice() else {
                        panic!()
                    };
                    Some(k)
                }
                _ => None,
            });
            let earlier = *copied.next().unwrap();
            let later = copied.next().unwrap();
            assert_ne!(*later, earlier);
            *later = earlier;
            assert!(copied.next().is_none());
            None
        },
        "wrong calculation input",
    );
}
