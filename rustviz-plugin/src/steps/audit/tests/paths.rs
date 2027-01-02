//! Alter both readings alike. Look for the particular check that
//! refuses the result, including evidence unused by the drawing.
use super::*;
use history::{Action, End, History, State};

type Change = fn(usize, &mut History) -> Option<usize>;

fn refused(source: &str, function: &'static str, change: Change, message: &'static str) {
    with_compiler(source, move |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let grid = Grid::new(&file);
        let record = records.iter_mut().find(|r| r.name == function).unwrap();
        Member::derive(&file, &grid, record).unwrap();
        let proposed = record.values.as_mut().unwrap().as_mut().unwrap();
        let observed = record.proof.as_mut().unwrap().as_mut().unwrap();
        for (v, (a, b)) in proposed.values_mut().zip(observed.values_mut()).enumerate() {
            let erase = change(v, a);
            assert_eq!(erase, change(v, &mut b.observed));
            assert_eq!(*a, b.observed);
            // Even the byte witness for an erased operation is absent.
            if let Some(i) = erase {
                b.positions.remove(i);
            }
        }
        // The instruction reader must reject the altered proposal
        // on its own too, even before looking at a page.
        use crate::steps::replay;
        let result = replay::check(
            tcx,
            &file,
            record.def,
            record.written.as_ref().ok().unwrap(),
            proposed,
            record.lowered.as_ref().ok().unwrap(),
        );
        assert!(
            matches!(result, Err(replay::Error::Different { .. })),
            "{function}"
        );
        let error = Member::derive(&file, &grid, record)
            .err()
            .expect("accepted shared mistake");
        assert!(
            format!("{error:#}").contains(message),
            "{function}: {error:#}"
        );
    });
}

const SAMPLE: &str = "43/one_visit";

#[test]
fn recover_which_visits_enter_a_scope_and_where_the_questions_fall() {
    refused(
        SAMPLE,
        "earlier",
        |v, h| {
            if v == 2 {
                let local = 3;
                assert_eq!(h.exit[local], State::Empty);
                h.exit[local] = State::Full(0);
            }
            None
        },
        "wrong exit state",
    );
    refused(
        SAMPLE,
        "earlier",
        |_, h| {
            if h.turns[0].arm == 0 {
                assert_eq!(h.closes.remove(0).slots, [3]);
            }
            None
        },
        "wrong block close",
    );
    refused(
        SAMPLE,
        "two_names",
        |_, h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 7).unwrap();
            g.cut -= 1;
            None
        },
        "wrong permissions at break",
    );
    refused(
        SAMPLE,
        "two_names",
        |_, h| {
            if h.turns[0].arm == 0 {
                let g = h.gaps.iter_mut().find(|g| g.first == 8).unwrap();
                assert_eq!(g.active.pop(), Some(4));
                g.slots.pop();
            }
            None
        },
        "wrong permissions at break",
    );
}

#[test]
fn recover_a_dispatch_even_at_an_empty_arm_and_its_actual_operand() {
    refused(
        SAMPLE,
        "earlier",
        |_, h| {
            if h.turns[1].arm == 1 {
                let t = &mut h.turns[1];
                assert_eq!(t.start, t.end);
                t.start -= 1;
                t.end -= 1;
            }
            None
        },
        "wrong dispatch",
    );
    refused(
        SAMPLE,
        "two_names",
        |_, h| {
            if h.turns.len() == 2 {
                assert!(matches!(h.turns[1].input, history::Input::From(_)));
                h.turns[1].input = history::Input::Constant;
            }
            None
        },
        "wrong dispatch",
    );
}

#[test]
fn every_holder_counts_up_to_its_own_last_dispatch() {
    refused(
        SAMPLE,
        "two_names",
        |_, h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 7).unwrap();
            assert_eq!(g.slots[2].demands.len(), 2);
            g.slots[2].demands.pop();
            None
        },
        "wrong permissions at break",
    );
    refused(
        SAMPLE,
        "two_names",
        |v, h| {
            if v == 1 {
                let End::Entry { turn, departed } = &mut h.shared.ends[0].point else {
                    panic!()
                };
                assert_eq!((*turn, departed.len(), departed[0].slot), (1, 1, 4));
                *turn = 0;
            }
            None
        },
        "wrong last demand",
    );
    refused(
        SAMPLE,
        "earlier",
        |v, h| {
            if v == 3 {
                let End::Entry { turn, departed } = &mut h.shared.ends[0].point else {
                    panic!()
                };
                assert_eq!((*turn, departed.len(), departed[0].slot), (1, 1, 4));
                departed[0].uses.clear();
            }
            None
        },
        "wrong last demand",
    );
}

#[test]
fn even_a_silent_occurrence_has_to_be_on_the_selected_way() {
    refused(
        SAMPLE,
        "earlier",
        |v, h| {
            if v != 0 {
                return None;
            }
            let i = h
                .events
                .iter()
                .position(|e| matches!(e.action, Action::Mention { .. }))
                .unwrap();
            h.events.remove(i);
            Some(i)
        },
        "missing operation on selected way",
    );
    refused(
        SAMPLE,
        "earlier",
        |v, h| {
            if v == 2 {
                let e = h
                    .events
                    .iter_mut()
                    .find(|e| matches!(e.action, Action::Mention { .. }))
                    .unwrap();
                let Action::Mention { receipt, .. } = &mut e.action else {
                    panic!()
                };
                assert!(receipt.take().is_some());
            }
            None
        },
        "wrong mentioned receipt",
    );
    refused(
        "29/replace_a_value",
        "replace",
        |v, h| {
            if v == 0 {
                return None;
            }
            let i = h
                .events
                .iter()
                .position(|e| {
                    matches!(
                        e.action,
                        Action::Drop {
                            cause: history::Cause::Replace(1),
                            ..
                        }
                    )
                })
                .unwrap();
            h.events.remove(i);
            Some(i)
        },
        "missing named destruction",
    );
}
#[test]
fn both_readers_forget_the_break_under_the_join() {
    with_compiler("21/refill", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let good = page::render(&file, &records);
        assert!(good.inventory.iter().all(|e| e.drawn));
        publish(tcx, &file, &records, good).unwrap();

        let r = records.iter_mut().find(|r| r.name == "maybe").unwrap();
        let proposed = r.values.as_mut().unwrap().as_mut().unwrap();
        let observed = r.proof.as_mut().unwrap().as_mut().unwrap();
        assert_eq!(proposed.len(), 2);
        for (a, b) in proposed.values_mut().zip(observed.values_mut()) {
            for h in [a, &mut b.observed] {
                let i = h.gaps.iter().position(|g| g.first == 9).unwrap();
                let g = h.gaps.remove(i);
                assert!(g.active.contains(&2));
            }
        }
        let changed = page::render(&file, &records);
        let err = publish(tcx, &file, &records, changed).unwrap_err();
        assert!(
            format!("{err:#}").contains("missing or extra statement break"),
            "{err:#}"
        );
    });
}

#[test]
fn a_close_owes_the_order_as_well_as_every_receipt() {
    refused(
        "36/which_write",
        "choose",
        |_, h| {
            let mut drops = h.events.iter().enumerate().filter_map(|(i, e)| {
                matches!(
                    e.action,
                    Action::Drop {
                        cause: history::Cause::Exit(_),
                        ..
                    }
                )
                .then_some(i)
            });
            let pair = (drops.next().unwrap(), drops.next().unwrap());
            h.events.swap(pair.0, pair.1);
            None
        },
        "wrong operation or order at close",
    );
    refused(
        "19/swap",
        "local",
        |_, h| {
            let i = h
                .events
                .iter()
                .rposition(|e| matches!(e.action, Action::Retire { .. }))
                .unwrap();
            h.events.remove(i);
            Some(i)
        },
        "wrong operation or order at close",
    );
}

#[test]
fn two_temporary_strings_on_one_row_must_end_in_the_written_order() {
    refused(
        "45/the_semicolon",
        "labels",
        |v, h| {
            if v == 0 {
                let drops: Vec<_> = h
                    .events
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| {
                        matches!(
                            e.action,
                            Action::Drop {
                                cause: history::Cause::Discard,
                                ..
                            }
                        )
                        .then_some(i)
                    })
                    .collect();
                let [one, two, _] = drops[..] else { panic!() };
                assert_eq!(h.events[one].row, h.events[two].row);
                h.events.swap(one, two);
            }
            None
        },
        "wrong occurrence on selected way",
    );
}

#[test]
fn a_bypass_cannot_answer_on_the_closing_brace() {
    with_compiler("47/which_line", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut page = page::render(&file, &records);
        let range = Document::parse(&page.timeline_panel)
            .unwrap()
            .descendants()
            .find(|m| {
                m.attribute("data-rv-kind") == Some("rail")
                    && m.attribute("data-rv-label") == Some("parcel")
                    && m.attribute("data-rv-ways") == Some("2")
            })
            .unwrap()
            .range();
        let ink = &page.timeline_panel[range.clone()];
        let changed = ink.replacen(
            r#"opacity="0.32""#,
            r#"data-rv-state="partial_privilege""#,
            1,
        );
        assert_ne!(changed, ink);
        page.timeline_panel.replace_range(range, &changed);
        assert!(publish(tcx, &file, &records, page).is_err());
    });
}

fn premises<'a>(m: &'a Member<'_>, slot: usize, row: usize) -> Vec<&'a Claim> {
    m.contracts
        .iter()
        .map(|c| {
            &c.columns[slot]
                .intervals
                .iter()
                .find(|i| i.first <= row && row <= i.last)
                .expect("one answer on every visit")
                .word
                .claim
        })
        .collect()
}

#[test]
fn no_visit_can_lend_its_occupant_to_the_join() {
    use crate::steps::words::{Join, Line};
    with_compiler("29/may_have_one", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let record = records.iter().find(|r| r.name == "maybe").unwrap();
        let m = Member::derive(&file, &Grid::new(&file), record).unwrap();
        let slot = 5;
        let b = &m.f.bindings[slot];
        let facts = premises(&m, slot, 9);
        assert_eq!(facts.len(), 4);
        assert_eq!(b.label, "s");
        for &one in &facts {
            speech::check(one, &one.say()).unwrap();
            // Both an unconditional empty and an unconditional full
            // sentence contradict the complete set of visits.
            assert!(conclusion(b, one, &facts).is_err());
        }
        let Claim::AtBreak(_, allowed) = *facts[0] else {
            panic!()
        };
        let mut summary = Claim::AtBreak(
            Line::Joined(Join::MaybeEmpty(b.label.clone()), None),
            allowed,
        );
        assert!(allowed.offers_assignment() && !allowed.read());
        conclusion(b, &summary, &facts).unwrap();
        assert!(speech::check(&summary, "s may have no value yet, so you can’t use s.").is_err());
        // x has moved but is fixed. Transferring that answer would
        // remove the useful offer from s while leaving the ink intact.
        let Claim::AtBreak(_, denied) = *premises(&m, 2, 9)[0] else {
            panic!()
        };
        assert!(denied.refuses_assignment() && !denied.read());
        let Claim::AtBreak(_, rights) = &mut summary else {
            panic!()
        };
        *rights = denied;
        speech::check(&summary, &summary.say()).unwrap();
        assert!(conclusion(b, &summary, &facts).is_err());
    });
}

#[test]
fn a_possible_loan_has_one_actual_date() {
    use crate::steps::words::{Join, Line};
    with_compiler("28/either_owner", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let record = records.iter().find(|r| r.name == "either").unwrap();
        let m = Member::derive(&file, &Grid::new(&file), record).unwrap();
        let facts = premises(&m, 1, 10);
        let Claim::AtBreak(_, rights) = *facts[0] else {
            panic!()
        };
        let claim = |until| {
            Claim::AtBreak(
                Line::Joined(
                    Join::Across(Box::new(crate::steps::words::Across {
                        name: "a".into(),
                        restrictions: vec![crate::steps::words::Restriction {
                            access: history::Access::SHARED,
                            coverage: crate::steps::words::Coverage { arrivals: 3, on: 1 },
                            holders: vec![crate::steps::words::Keeper {
                                by: crate::steps::words::KeptBy::Name(3),
                                name: "r".into(),
                                need: crate::steps::words::Need::Address,
                            }],
                        }],
                        until: vec![until],
                        ..Default::default()
                    })),
                    None,
                ),
                rights,
            )
        };
        // A different single visit would keep the very same
        // sentence. The premises still determine which one it is.
        let expected = claim(10).say();
        for on in [0, 2, 3, 4] {
            let mut altered = claim(10);
            let Claim::AtBreak(Line::Joined(Join::Across(a), _), _) = &mut altered else {
                unreachable!()
            };
            a.restrictions[0].coverage.on = on;
            assert!(conclusion(&m.f.bindings[1], &altered, &facts).is_err());
            assert_eq!(speech::check(&altered, &expected).is_ok(), on == 2);
        }
        for date in [6, 8, 10, 11] {
            let statement = claim(date);
            speech::check(&statement, &statement.say()).unwrap();
            assert_eq!(
                conclusion(&m.f.bindings[1], &statement, &facts).is_ok(),
                date == 10
            );
        }
    });
}

#[test]
fn a_qualified_activation_does_not_qualify_the_next_conflict() {
    with_compiler("67/alternative_loss", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let text = &mut p.timeline_panel;
        let phrase = "once push’s arguments were ready, on L9, or moved on L11";
        assert!(text.contains(phrase));
        *text = text.replace(
            phrase,
            "once push’s arguments were ready, on L9 or moved on L11",
        );
        Document::parse(&p.timeline_panel).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn the_result_cannot_use_the_first_operands_key() {
    with_compiler("57/first_operand", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let render = || page::render(&file, &records);
        publish(tcx, &file, &records, render()).unwrap();
        for (at, s) in ["s.len() < 8", "s.len() + 1", "s.len() + 2"]
            .into_iter()
            .flat_map(|expression| file.text.match_indices(expression))
        {
            let mut p = render();
            let end = at + s.len();
            let result = format!("Calculated&quot;:[{at},{end}]");
            let operand = format!("At&quot;:{at}}}");
            assert!(p.timeline_panel.contains(&result));
            assert!(p.timeline_panel.contains(&operand));
            p.timeline_panel = p.timeline_panel.replace(&result, &format!("At&quot;:{at}"));
            Document::parse(&p.timeline_panel).unwrap();
            assert!(publish(tcx, &file, &records, p).is_err());
        }
    });
}

#[test]
fn a_nested_constructor_cannot_pay_for_the_result_of_the_arm() {
    refused(
        "58/numbering",
        "grouped",
        |_, h| {
            if h.turns[0].arm == 0 {
                let site = h
                    .events
                    .iter()
                    .find_map(|e| match e.action {
                        Action::Build { site, .. } => Some(site),
                        _ => None,
                    })
                    .unwrap();
                let link = h
                    .events
                    .iter_mut()
                    .find_map(|e| e.arm_value.as_mut())
                    .unwrap();
                assert!(link.start < site.start && site.end < link.end);
                *link = site;
            }
            None
        },
        "nested product in place of arm result",
    );
}

#[test]
fn a_correct_diamond_on_the_wrong_legs_is_not_a_payment() {
    with_compiler("58/numbering", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut draft = page::render(&file, &records);
        let xml = &mut draft.timeline_panel;
        let range = Document::parse(xml)
            .unwrap()
            .descendants()
            .find(|n| {
                n.attribute("data-rv-kind") == Some("build")
                    && n.attribute("data-rv-line") == Some("7")
            })
            .unwrap()
            .range();
        let text = &xml[range.clone()];
        assert!(text.contains("data-rv-ways=\"1\""));
        let changed = text.replace("data-rv-ways=\"1\"", "data-rv-ways=\"3\"");
        xml.replace_range(range, &changed);
        let err = publish(tcx, &file, &records, draft).unwrap_err();
        assert!(
            format!("{err:#}").contains("glyph on wrong paths"),
            "{err:#}"
        );
    });
}

#[test]
fn selecting_another_declaration_does_not_empty_the_old_one() {
    use crate::steps::words::{Join, Line};
    refused(
        "59/letters",
        "send",
        |v, h| {
            if v == 0 {
                let g = h.gaps.iter_mut().find(|g| g.first == 10).unwrap();
                assert_eq!(g.slots[1].hidden_by.take(), Some(2));
            }
            None
        },
        "wrong permissions at break",
    );
    with_compiler("59/letters", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let record = records.iter().find(|r| r.name == "send").unwrap();
        let m = Member::derive(&file, &Grid::new(&file), record).unwrap();
        let b = &m.f.bindings[1];
        let facts = premises(&m, 1, 10);
        let Claim::AtBreak(_, rights) = *facts[0] else {
            panic!()
        };
        let summary = |winner, possible| {
            Claim::AtBreak(
                Line::Joined(
                    Join::Unavailable {
                        name: b.label.clone(),
                        lines: vec![7],
                        moved: crate::steps::words::Coverage {
                            arrivals: 3,
                            on: if possible { 1 } else { 3 },
                        },
                        empty: false,
                    },
                    winner,
                ),
                rights,
            )
        };
        let actual = Some(("draft".into(), "draft₂".into()));
        conclusion(b, &summary(actual.clone(), true), &facts).unwrap();
        for claim in [
            summary(None, true),
            summary(Some(("draft".into(), "draft₁".into())), true),
            summary(actual, false),
        ] {
            speech::check(&claim, &claim.say()).unwrap();
            assert!(conclusion(b, &claim, &facts).is_err());
        }
    });
}

#[test]
fn a_carrier_can_be_needed_after_its_bases_storage_ends() {
    use history::{Holder, Requirement};
    refused(
        "70/base_ends",
        "outside",
        |v, h| {
            if v == 1 {
                assert_eq!(h.shared.carried.remove(&7), Some(0));
            }
            None
        },
        "wrong needs at dispatch",
    );
    refused(
        "70/base_ends",
        "outside",
        |v, h| {
            if v == 1 {
                let use_ = h.shared.ends[0].last_mut();
                assert_eq!(use_.after, 8);
                let Holder::Storage { slot: 3, last } = &mut use_.by else {
                    panic!()
                };
                assert_eq!(*last, Requirement::Entrance { turn: 0 });
                *last = Requirement::Use(8);
            }
            None
        },
        "wrong last demand",
    );
}

#[test]
fn a_lifetime_can_survive_a_move_and_a_store_can_change_a_later_read() {
    refused(
        "70/mentioned_pointer",
        "after_move",
        |v, h| {
            if v == 0 {
                let Action::Mention {
                    receipt: None,
                    former,
                    ..
                } = &mut h.events[9].action
                else {
                    panic!()
                };
                assert_eq!(former.take(), Some(3));
            }
            None
        },
        "wrong mentioned receipt",
    );
    refused(
        "70/targets",
        "replace",
        |v, h| {
            if v == 0 {
                let current = h.shared.contents.get_mut(&10).unwrap();
                assert_eq!((current.root, current.since), (1, 9));
                current.since = 1;
            }
            None
        },
        "wrong current contents",
    );
}

fn refuse_phrases(path: &str, changes: &[(&str, &str)]) {
    with_compiler(path, move |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for &(from, to) in changes {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            assert!(text.contains(from), "{from}");
            *text = text.replace(from, to);
            Document::parse(text).unwrap();
            // Refuse the altered evidence or words during the
            // reading, before comparing the final group lengths.
            let err = publish(tcx, &file, &records, p).unwrap_err();
            assert_eq!(err.to_string(), "timeline panel", "{from}: {err:#}");
        }
    });
}

#[test]
fn the_qualification_must_cover_the_claim_it_modifies() {
    for (path, changes) in [
        (
            "67/both_choices",
            [
                ("but b may still be borrowed.", "but b is still borrowed."),
                ("but a is still borrowed.", "but a may still be borrowed."),
                (
                    "In this arm, r isn’t used after L35",
                    "r isn’t used after L35",
                ),
                (
                    "In this arm, r isn’t used any more",
                    "In this branch, r isn’t used any more",
                ),
            ],
        ),
        (
            "67/after_both",
            [
                ("on L4 and b on L5", "on L4 or b on L5"),
                ("on L4 and b on L5", "on L4 and a on L5"),
                ("on L10 and b was read on L11", "on L10 and b on L11"),
                ("on L20, b on L21, and c on L22", "on L20 and c on L22"),
            ],
        ),
    ] {
        refuse_phrases(path, &changes);
    }
}

#[test]
fn continuation_by_lifetime_alone_does_not_promise_a_value_use() {
    for (file, from, to) in [
        (
            "70/base_ends",
            "n stays borrowed for q.",
            "n stays borrowed, because q is still used.",
        ),
        (
            "67/tail_mention",
            "a stays borrowed for p.",
            "a stays borrowed, because p is still used.",
        ),
        (
            "67/retiring_base",
            "a or b stays borrowed, because q is still used.",
            "a stays borrowed, because q is still used.",
        ),
    ] {
        refuse_phrases(file, &[(from, to)]);
    }
}

#[test]
fn an_objection_to_the_new_use_can_belong_to_a_different_arm() {
    // At L14 the only local supplier of r is the borrow of b.
    // The intervening replacement of a on L16 is on visit 2.
    refused(
        "67/the_other_arm",
        "answer",
        |v, h| {
            if v == 1 {
                let g = h.gaps.iter_mut().find(|g| g.first == 14).unwrap();
                let a = &mut g.slots[6];
                assert_eq!(a.interference.take().unwrap().visit, 2);
                a.read = true;
            }
            None
        },
        "wrong permissions at break on L14",
    );
    // Both actions run on both visits through the other arm.
    // Only one prefix connects the two. Even changing both
    // accounts together must fail before drawing.
    refused(
        "69/another_arm",
        "changed",
        |v, h| {
            if v == 1 || v == 4 {
                let g = h.gaps.iter_mut().find(|g| g.first == 15).unwrap();
                let x = g.slots[6].interference.as_mut().unwrap();
                assert_eq!((x.visit, x.witnesses), (5, 1 << 5));
                x.witnesses |= 1 << 2;
            }
            None
        },
        "wrong permissions at break on L15",
    );
    // Keep the refusal and alter only the identity of the witness.
    // The earlier issue exists even on the proposed, wrong visit.
    refused(
        "67/the_other_arm",
        "answer",
        |_, h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 19).unwrap();
            let hit = g.slots[6].interference.as_mut().unwrap();
            assert_eq!((hit.visit, hit.issue, hit.from), (2, 5, 3));
            hit.visit = 0;
            None
        },
        "wrong permissions at break on L19",
    );
    refused(
        "67/two_directions",
        "opposite",
        |_, h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 14).unwrap();
            let left = g.slots[3].interference.take().unwrap();
            let right = g.slots[4].interference.take().unwrap();
            assert!(left.conflict.is_none() && right.conflict.is_none());
            assert_eq!(left.issue, right.issue);
            assert_ne!(left.visit, right.visit);
            g.slots[3].interference = Some(right);
            g.slots[4].interference = Some(left);
            None
        },
        "wrong permissions at break on L14",
    );
}

#[test]
fn the_uninstalled_slot_can_require_a_lifetime_but_cannot_have_the_address() {
    use history::Holder;
    refused(
        "67/carried_out",
        "only_a_mention",
        |v, h| {
            if v == 1 {
                let g = h.gaps.iter_mut().find(|g| g.first == 34).unwrap();
                assert_eq!(g.slots[3].state, State::Empty);
                let d = &mut g.slots[1].demands[0];
                assert!(matches!(
                    d.by,
                    Holder::Lifetime {
                        slot: 3,
                        receipt: None,
                        ..
                    }
                ));
                d.by = Holder::Named {
                    slot: 2,
                    receipt: 3,
                };
            }
            None
        },
        "wrong permissions at break on L34",
    );
    refused(
        "67/carried_out",
        "only_a_mention",
        |v, h| {
            if v == 1 {
                // Pay at the last *use of p* instead of the last demand.
                let End::Use(u) = &mut h.shared.ends[0].point else {
                    panic!()
                };
                assert_eq!(u.after, 8);
                u.after = 7;
                u.by = Holder::Named {
                    slot: 2,
                    receipt: 3,
                };
            }
            None
        },
        "wrong last demand",
    );
}

#[test]
fn the_old_receipt_and_the_demand_past_its_end_are_both_checked() {
    use history::{Holder, Loss, Requirement};
    refused(
        "68/repeated_borrow",
        "second",
        |_, h| {
            let r = h.shared.references.values_mut().next().unwrap();
            assert!(matches!(r.lost.take(), Some(Loss::Borrow(_))));
            None
        },
        "wrong reference or first obstacle",
    );
    refused(
        "68/changed_base",
        "new_address",
        |_, h| {
            let end = h.shared.ends[0].last_mut();
            let Holder::Replaced { last, .. } = &mut end.by else {
                panic!()
            };
            assert!(matches!(*last, Requirement::Use(k) if k > end.after));
            *last = Requirement::Use(end.after);
            None
        },
        "wrong last demand",
    );
    refused(
        "68/caller_lifetime",
        "another_arm",
        |v, h| {
            if v == 1 {
                assert!(h.shared.caller_bound.remove(&3));
            }
            None
        },
        "wrong lifetime bound on a replacement",
    );
}

#[test]
fn trusting_only_the_latest_address_would_allow_the_impossible_read() {
    for name in ["two", "one"] {
        refused(
            "68/two_intervals",
            name,
            |_, h| {
                let a = h
                    .gaps
                    .iter_mut()
                    .find_map(|g| match g.first {
                        16 => Some(&mut g.slots[5]),
                        25 => Some(&mut g.slots[2]),
                        _ => None,
                    })
                    .unwrap();
                assert!(a.interference.take().is_some());
                assert!(a.invalid.is_none() && !a.read && a.assign);
                a.read = true;
                a.exclusive = true;
                None
            },
            "wrong permissions at break",
        );
    }
}

#[test]
fn the_argument_number_belongs_to_the_address() {
    refuse_phrases(
        "69/same_return",
        &[
            ("used to format p and r", "used to format q and r"),
            ("used to format p ends", "used to format q ends"),
            ("used to format q ends", "used to format p ends"),
        ],
    );
    refuse_phrases(
        "69/two_inputs",
        &[
            ("used for argument 1", "used for argument 2"),
            ("used for argument 2", "used for argument 1"),
            ("arguments 1 and 4", "arguments 1 and 3"),
            ("for argument 1 until", "for argument 2 until"),
            ("for argument 2 until", "until"),
        ],
    );
}

#[test]
fn the_end_of_an_operand_has_its_own_link() {
    refuse_phrases(
        "69/whole_initializer",
        &[
            // Another brace or an interior part of the same token
            // would still leave the printed dates intact.
            ("[[6,4,5]]", "[[4,4,5]]"),
            ("[[14,4,5]]", "[[16,0,1]]"),
            ("[[21,4,5]]", "[[21,5,6]]"),
            ("[[34,8,14]]", "[[34,10,14]]"),
            ("[[42,12,16]]", "[[42,13,16]]"),
        ],
    );
}

#[test]
fn every_release_incidence_keeps_its_own_evidence_and_cause() {
    // Swap the order without removing a single highlight, even
    // consistently on both dots and their arrow.
    refuse_phrases(
        "68/teams",
        &[
            ("[1,2,1,3]", "[1,3,1,2]"),
            ("[1,2,1,3]", "[1,2,3]"),
            ("[1,2,1,3]", "[1,2,1,3,1,2]"),
            ("[102,168,1]", "[102,168,4]"),
            ("[102,168,1]", "[127,168,1]"),
        ],
    );
    refuse_phrases(
        "68/several_ends",
        &[
            (
                "what p points to on L7 ends here.",
                "what p points to on L12 ends here.",
            ),
            ("of a on L34 or L37 ends here.", "of a on L34 ends here."),
            (
                "of a on L34 or L37 ends here.",
                "of a on L34 and L37 ends here.",
            ),
        ],
    );
    refuse_phrases(
        "68/changed_base",
        &[
            (
                "p is reassigned, so the mutable borrow made for q",
                "p is reassigned, so the mutable borrow made for p",
            ),
            ("[1,2,3,1,2]", "[1,2,1,2,3]"),
        ],
    );
}

#[test]
fn an_owners_support_does_not_authorize_a_return_on_every_visit() {
    with_compiler("68/same_end", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        publish(tcx, &file, &records, draft()).unwrap();
        for (kind, label, line, old, new) in [
            ("dot", "a", "10", "3", "1"),
            ("arrow", "read", "10", "2", "3"),
            ("fn", "read", "10", "2", "3"),
            ("dot", "x", "21", "2", "a"),
            ("arrow", "x", "21", "2", "8"),
            ("dot", "a", "21", "a", "8"),
        ] {
            let mut p = draft();
            let text = &mut p.timeline_panel;
            let node = Document::parse(text)
                .unwrap()
                .descendants()
                .find(|n| {
                    n.attribute("data-rv-kind") == Some(kind)
                        && n.attribute("data-rv-line") == Some(line)
                        && n.attribute("data-rv-label") == Some(label)
                        && n.attribute("data-rv-ways") == Some(old)
                        && (kind == "fn"
                            || n.attribute("data-rv-details")
                                .unwrap()
                                .contains("ReleaseOn"))
                })
                .unwrap()
                .range();
            let change = |m| format!("data-rv-ways=\"{m}\"");
            let replaced = text[node.clone()].replace(&change(old), &change(new));
            assert_ne!(&text[node.clone()], replaced);
            text.replace_range(node, &replaced);
            Document::parse(text).unwrap();
            assert!(
                publish(tcx, &file, &records, p).is_err(),
                "{kind} {label} on {line}"
            );
        }
    });
}

#[test]
fn a_reservation_and_a_named_reader_have_separate_reasons() {
    refuse_phrases(
        "68/caller_lifetime",
        &[
            ("for the lifetime of p.", "for p."),
            ("for the lifetime of p and r", "for the lifetime of r and p"),
        ],
    );
    refuse_phrases(
        "68/separate_needs",
        &[
            (
                "a may still be borrowed immutably for p and q",
                "a may still be borrowed immutably by p and q",
            ),
            ("push has reserved", "push may have reserved"),
            ("Until push begins", "Until q ends"),
            (
                "Any such borrow ends on L17",
                "The last of these borrows ends on L17",
            ),
            (
                "The last of these borrows ends on L23",
                "This borrow ends on L23",
            ),
        ],
    );
    refuse_phrases(
        "68/changed_base",
        &[
            (
                "a is still borrowed mutably through p and q",
                "a is still borrowed mutably for p and q",
            ),
            (
                "b may still be borrowed mutably for p and q",
                "b may still be borrowed mutably through p and q",
            ),
            (
                "b may still be borrowed mutably for p and q",
                "b is still borrowed mutably for p and q",
            ),
        ],
    );
}

#[test]
fn conjunction_uses_the_witnesses_of_each_name() {
    use crate::steps::words::{Across, Join, Keeper, KeptBy, Line, Need, Restriction};
    with_compiler("68/separate_needs", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for (name, line, joined, several) in [
            ("one", 4, true, false),
            ("both_arms", 17, false, false),
            ("varying", 23, false, true),
        ] {
            let record = records.iter().find(|r| r.name == name).unwrap();
            let m = Member::derive(&file, &Grid::new(&file), record).unwrap();
            let slot = |name: &str| m.f.bindings.iter().position(|v| v.label == name).unwrap();
            let facts = premises(&m, slot("a"), line);
            let Claim::AtBreak(_, rights) = *facts[0] else {
                panic!()
            };
            let keeper = |name: &str| Keeper {
                by: KeptBy::Name(slot(name)),
                name: name.into(),
                need: Need::Address,
            };
            let part = |holders: Vec<Keeper>| {
                let who = &holders[0].name;
                let (arrivals, on) = match name {
                    "one" => (3, 1),
                    "both_arms" => (3, if who == "p" { 1 } else { 2 }),
                    "varying" => (15, if who == "p" { 3 } else { 5 }),
                    _ => unreachable!(),
                };
                Restriction {
                    access: history::Access::SHARED,
                    coverage: crate::steps::words::Coverage { arrivals, on },
                    holders,
                }
            };
            for together in [true, false] {
                let (p, q) = (keeper("p"), keeper("q"));
                let clauses = if together {
                    vec![part(vec![p, q])]
                } else {
                    vec![part(vec![p]), part(vec![q])]
                };
                let say = Claim::AtBreak(
                    Line::Joined(
                        Join::Across(Box::new(Across {
                            name: "a".into(),
                            restrictions: clauses,
                            until: vec![line],
                            several,
                            ..Default::default()
                        })),
                        None,
                    ),
                    rights,
                );
                speech::check(&say, &say.say()).unwrap();
                assert_eq!(
                    conclusion(&m.f.bindings[slot("a")], &say, &facts).is_ok(),
                    joined == together,
                    "{name} {together}"
                );
            }
        }
    });
}

#[test]
fn shared_subjects_and_certain_readers_have_their_own_witnesses() {
    // Change the words together on the arrow, its dot, the
    // visible hover and the machine-readable account.
    refuse_phrases(
        "68/reserving",
        &[
            (
                "for p, and may also need it for q",
                "for q, and may also need it for p",
            ),
            (
                "Rust may still need a for p and q.",
                "Rust may still need a for p or q.",
            ),
            ("for p. Rust may still need a for q.", "for p and q."),
            ("Each immutable borrow ends", "This immutable borrow ends"),
        ],
    );
    refuse_phrases(
        "68/same_line",
        &[
            ("red and blue were borrowed", "red or blue were borrowed"),
            ("red and blue were borrowed", "red was borrowed"),
            ("borrowed immutably on L8", "borrowed immutably on L7"),
            (
                "a may have been borrowed immutably on L24. b may have been",
                "a and b were",
            ),
            ("left or right stays borrowed", "left stays borrowed"),
            ("reference to red or blue.", "reference to blue or red."),
        ],
    );
}

#[test]
fn the_original_issue_can_survive_without_any_payment_on_the_pointer() {
    use history::Holder;
    // Require both the compiler reader and the page reader to
    // reject the same change, including at a close without an end.
    refused(
        "68/on_leaving",
        "vary",
        |v, h| {
            if v == 3 {
                let across = h.shared.at_retirement.remove(&15).unwrap();
                assert_eq!(across.len(), 1);
                assert_eq!(across[&6].len(), 2);
            }
            None
        },
        "wrong demands at storage death",
    );
    refused(
        "68/on_leaving",
        "mixed",
        |v, h| {
            if v == 1 {
                let users = h
                    .shared
                    .at_retirement
                    .get_mut(&13)
                    .unwrap()
                    .get_mut(&5)
                    .unwrap();
                assert!(matches!(users[1], Holder::Lifetime { slot: 4, .. }));
                users[1] = Holder::Named {
                    slot: 4,
                    receipt: 12,
                };
            }
            None
        },
        "wrong demands at storage death",
    );
    refused(
        "68/closing",
        "sibling",
        |v, h| {
            if v == 0 {
                let users = h
                    .shared
                    .at_retirement
                    .get_mut(&13)
                    .unwrap()
                    .get_mut(&3)
                    .unwrap();
                assert!(matches!(users.remove(0), Holder::Named { slot: 3, .. }));
            }
            None
        },
        "wrong demands at storage death",
    );
}

#[test]
fn closing_words_keep_their_own_subject_qualifier_and_links() {
    refuse_phrases(
        "17/surviving",
        &[
            (
                "text stays borrowed, because first and last are still used.",
                "text stays borrowed, because last is still used.",
            ),
            (
                "[2,3,4,5,6],&quot;fact&quot;:{&quot;Storage&quot;:[0,1]",
                "[2,4,5,6],&quot;fact&quot;:{&quot;Storage&quot;:[0,1]",
            ),
        ],
    );
    refuse_phrases(
        "68/on_leaving",
        &[
            (
                "a stays borrowed for x and y.",
                "a may stay borrowed for x and y.",
            ),
            (
                "a stays borrowed for x and y.",
                "a stays borrowed, because x and y are still used.",
            ),
            (
                "StorageAcross&quot;:[6,4,7,15]",
                "StorageAcross&quot;:[6,4,15,7]",
            ),
            (
                "StorageAcross&quot;:[6,4,7,15]",
                "StorageAcross&quot;:[6,4,7,7]",
            ),
            ("StorageAcross&quot;:[6,4,7,15]", "StorageOn&quot;:[6,4,7]"),
            ("StorageOn&quot;:[5,3,3]", "StorageOn&quot;:[5,2,3]"),
            (
                "[2,3,4,5,6,7],&quot;fact&quot;:{&quot;StorageAcross",
                "[2,3,4,5,6],&quot;fact&quot;:{&quot;StorageAcross",
            ),
        ],
    );
    refuse_phrases(
        "68/closing",
        &[
            (
                "Rust may still need that value for left.",
                "Rust still needs that value for left.",
            ),
            (
                "Rust may still need that value for left.",
                "Rust may still need a for left.",
            ),
            (
                "p may have pointed to a value still borrowed for left and x.",
                "a may stay borrowed for left and x.",
            ),
            (
                "read still needs the reference.",
                "read may still need the reference.",
            ),
            ("[[45,34,35]]", "[[45,21,22]]"),
            (
                "a stays borrowed for x.",
                "a stays borrowed, because x is still used.",
            ),
            ("b stays borrowed.", "b stays borrowed for x."),
            ("StorageFor&quot;:[6,2]", "StorageFor&quot;:[6,1]"),
            ("StorageFor&quot;:[5,1]", "StorageAt&quot;:[5,1]"),
            (
                "[2,6,7],&quot;fact&quot;:{&quot;StorageFor",
                "[5,6,7],&quot;fact&quot;:{&quot;StorageFor",
            ),
        ],
    );
}

#[test]
fn an_end_cannot_date_the_next_receipt_by_its_target_or_input() {
    refuse_phrases(
        "18/last_write",
        &[("[[46,4,5]]", "[[47,4,5]]"), ("[[53,4,5]]", "[[54,4,5]]")],
    );
    refuse_phrases(
        "69/later_receipt",
        &[
            ("gets a new value on L6,", "gets a new value on L4,"),
            ("gets a new value on L6,", "gets a new value on L5,"),
            ("gets a new value on L16,", "gets a new value on L14,"),
            ("gets a new value on L26,", "gets a new value on L25,"),
            ("gets a new value on L37,", "gets a new value on L35,"),
            ("[[6,8,9]]", "[[6,9,10]]"),
            ("[[16,4,5]]", "[[16,5,6]]"),
            ("[[26,8,9]]", "[[26,9,10]]"),
            ("[[37,8,9]]", "[[37,9,10]]"),
        ],
    );
}

#[test]
fn the_competing_arm_is_distinct_from_a_later_assignment_on_this_arm() {
    refuse_phrases(
        "68/competing",
        &[
            (
                "In this arm, p isn’t used after L15",
                "In this branch, p isn’t used after L15",
            ),
            (
                "p isn’t used again before it gets a new value on L5",
                "In this branch, p isn’t used again before it gets a new value on L5",
            ),
            (
                "r isn’t used after L32",
                "In this branch, r isn’t used after L32",
            ),
        ],
    );
}

#[test]
fn a_shared_borrow_cannot_explain_a_refused_read() {
    refuse_phrases(
        "68/closing",
        &[
        (
            "What left points to was updated on L108, so you can’t use x.",
            "What left points to was updated on L108 and what left points to was reassigned on L108, so you can’t use x.",
        ),
        (
            "p may have no value yet, so you can’t use p. What p points to may be borrowed immutably by x.",
            "p may have no value yet. What p points to may be borrowed immutably by x, so you can’t use p.",
        )],
    );
    refuse_phrases(
        "68/objections",
        &[
            (
                "book may have moved on L5, so you can’t use book. book may be borrowed immutably by r.",
                "book may have moved on L5. book may be borrowed immutably by r, so you can’t use book.",
            ),
            (
                "so you can’t use p until you assign it a new value.",
                "so you can’t use p.",
            ),
            (
                "n was read on L78 and n was reassigned on L79",
                "n was reassigned on L79",
            ),
            (
                "a and b were borrowed immutably on L65 and c and d on L66",
                "a and c were borrowed immutably on L65 and b and d on L66",
            ),
        ],
    );
}

#[test]
fn an_example_is_no_proof_of_an_unconditional_action() {
    refuse_phrases(
        "69/first_kept",
        &[
            (
                "b may have been borrowed immutably on L8. Using first would make that borrow",
                "Using first would make the immutable borrow of b on L8",
            ),
            (
                "b may have been borrowed immutably on L8",
                "b was borrowed immutably on L8",
            ),
            (
                "conflict with the call on L11",
                "conflict with the call on L10",
            ),
            (
                "b may have been borrowed mutably by the call on L23",
                "b was borrowed mutably by the call on L23",
            ),
            (
                "so you can’t use first here",
                "so you may not be able to use first here",
            ),
        ],
    );
    refuse_phrases("68/several_ends",&[
        ("What q points to may have been borrowed mutably on L11. Using q would conflict with that borrow",
         "Using q would conflict with the mutable borrow of what q points to on L11"),
    ]);
    refuse_phrases(
        "67/the_other_arm",
        &[(
            "in the other branch, where a is reassigned on L16",
            "in the other branch, where a may be reassigned on L16",
        )],
    );
    refuse_phrases(
        "69/another_arm",
        &[
            (
                "Using p here could also keep a borrowed",
                "Using p here would also keep a borrowed",
            ),
            (
                "in another arm, where a may move on L41",
                "in another arm, where a moves on L41",
            ),
            (
                "in another arm, where a may move on L41",
                "in the other branch, where a may move on L41",
            ),
            (
                "Using r here would also keep a borrowed",
                "Using r here could also keep a borrowed",
            ),
            (
                "where a may be reassigned on L63",
                "where a is reassigned on L63",
            ),
        ],
    );
    refuse_phrases(
        "69/which_borrow",
        &[
            (
                "a may have been borrowed immutably on L4, so r may no longer be usable",
                "a was borrowed immutably on L4, so r may no longer be usable",
            ),
            (
                "a was borrowed immutably on L11, so r may no longer be usable",
                "a was borrowed immutably on L11, so r is no longer usable",
            ),
        ],
    );
}
