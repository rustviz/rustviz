use super::*;

// fn f(mut x: String) {
//     x;
// }
fn discarded() -> History {
    let token = Site {
        first: 2,
        last: 2,
        start: 26,
        end: 27,
    };
    let source = Place::named(0, token);
    History {
        turns: vec![],
        parts: Default::default(),
        shared: Shared::default(),
        events: vec![
            Event {
                arm_value: None,
                row: 1,
                action: Enter { slot: 0 },
            },
            Event {
                arm_value: None,
                row: 2,
                action: Read {
                    source,
                    field: None,
                    receipt: 0,
                    mode: Mode::Move,
                },
            },
            Event {
                arm_value: None,
                row: 2,
                action: Drop {
                    value: 1,
                    cause: Cause::Discard,
                },
            },
        ],
        gaps: vec![
            Gap {
                subjects: Default::default(),
                inline: None,
                first: 2,
                last: 2,
                cut: 1,
                active: vec![0],
                slots: vec![Answer {
                    fields: vec![],
                    through: None,
                    demands: vec![],
                    invalid: None,
                    interference: None,
                    hidden_by: None,
                    state: State::Full(0),
                    read: true,
                    exclusive: true,
                    take: Some(false),
                    assign: true,
                }],
            },
            Gap {
                subjects: Default::default(),
                inline: None,
                first: 3,
                last: 3,
                cut: 3,
                active: vec![0],
                slots: vec![Answer {
                    fields: vec![],
                    through: None,
                    demands: vec![],
                    invalid: None,
                    interference: None,
                    hidden_by: None,
                    state: State::Moved(1),
                    read: false,
                    exclusive: false,
                    take: Some(false),
                    assign: true,
                }],
            },
        ],
        closes: vec![],
        exit: vec![State::Moved(1)],
    }
}

#[test]
fn the_whole_history_is_compared_including_negative_answers() {
    let observed = discarded();
    assert!(agree(&discarded(), &observed).is_ok());
    let changes: &[fn(&mut History)] = &[
        |h| h.events[1].row -= 1,
        |h| h.events[1].action = Enter { slot: 0 },
        |h| {
            h.events[2].action = Drop {
                value: 0,
                cause: Cause::Discard,
            }
        },
        |h| {
            h.events[2].action = Drop {
                value: 1,
                cause: Cause::Exit(0),
            }
        },
        |h| h.events.swap(1, 2),
        |h| {
            h.events.pop();
        },
        |h| h.gaps[0].cut += 1,
        |h| h.gaps[1].last += 1,
        |h| h.gaps[0].slots[0].take = Some(true),
        |h| h.gaps[1].slots[0].assign = false,
        |h| h.gaps[0].slots[0].hidden_by = Some(0),
        |h| h.gaps[0].active[0] += 1,
        |h| h.gaps[1].slots[0].read = true,
        |h| h.gaps[1].slots.clear(),
        |h| h.exit[0] = State::Empty,
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut wrong = discarded();
        change(&mut wrong);
        assert!(
            matches!(agree(&wrong, &observed), Err(Error::Different { .. })),
            "change {i}"
        );
    }
}

// Exercise the actual publication gate. Calling agree() alone cannot
// detect a missing call to agree(), or missing evidence at its input.
#[test]
fn a_real_check_needs_the_proposal_and_the_elaborated_drop_order() {
    use crate::steps::{values, written};
    crate::steps::compiler_test::with_compiler("3/replace", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "fresh")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut h = values::evaluate(&f).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let proof = check(tcx, &file, def, &f, &h, &chain).unwrap();
        assert_eq!(proof.single().unwrap().drops.len(), 3);
        // The compiled order must cover exactly the visited blocks.
        let mut altered = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        altered.normal.single_mut().pop().unwrap();
        assert!(matches!(
            check(tcx, &file, def, &f, &h, &altered),
            Err(Error::RuntimePath)
        ));
        h.single_mut().events[0].row += 1;
        assert!(matches!(
            check(tcx, &file, def, &f, &h, &chain),
            Err(Error::Different {
                section: "events",
                index: 0,
                ..
            })
        ));
        h.single_mut().events[0].row -= 1;
        let mut missing = Machine::load(tcx, &file, def, &f, &chain).unwrap();
        missing.retained.pop_front().unwrap();
        assert!(matches!(
            missing.observe(chain.normal.single().unwrap()),
            Err(Error::RuntimeDrop)
        ));
        let mut swapped = Machine::load(tcx, &file, def, &f, &chain).unwrap();
        swapped.retained.swap(0, 1);
        assert!(matches!(
            swapped.observe(chain.normal.single().unwrap()),
            Err(Error::RuntimeDrop)
        ));
    });
}

#[test]
fn the_instructions_alone_find_the_intervening_write() {
    crate::steps::compiler_test::with_compiler("9/contributions", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "earlier")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        // Enter x, read x, write 5, read x, add, write y.
        let machine = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        assert!(matches!(
            machine.observe(chain.normal.single().unwrap()),
            Err(Error::ChangedOperand { read: 1, at: 5 })
        ));
    });
}

#[test]
fn the_instructions_follow_silent_reads_through_scalar_calls() {
    crate::steps::compiler_test::with_compiler("9/checks/waiting", |tcx, file| {
        // Enter x, read x, add, optionally call id, write 5, call g.
        // Stopping at id in e would miss the write in g's second argument.
        for (name, stop) in [("c", 4), ("e", 5)] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let machine = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            assert!(
                matches!(
                    machine.observe(chain.normal.single().unwrap()),
                    Err(Error::ChangedOperand { read: 1, at }) if at == stop
                ),
                "{name}"
            );
        }
    });
}

#[test]
fn the_compiler_history_disagrees_with_an_altered_copy_tree() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("10/copies", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "separate")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let wrong: [fn(&mut History); 9] = [
            |h| h.shared.references.get_mut(&8).unwrap().origin = Origin::Issue(4),
            |h| h.shared.references.get_mut(&5).unwrap().lost = None,
            |h| h.shared.ends[0].last_mut().after += 1,
            |h| {
                h.shared.ends[1].last_mut().by = Holder::Named {
                    slot: 1,
                    receipt: 2,
                }
            },
            |h| {
                h.shared.loans.remove(&4);
            },
            |h| {
                h.gaps[2].slots[0].demands.remove(0);
            },
            |h| h.gaps[3].slots[0].exclusive = true,
            |h| h.shared.ends[0].issue = 4,
            |h| h.shared.ends.push(h.shared.ends[0].clone()),
        ];
        for (i, alter) in wrong.into_iter().enumerate() {
            let mut proposal = values::evaluate(&f).unwrap();
            alter(proposal.single_mut());
            let result = check(tcx, &file, def, &f, &proposal, &chain);
            assert!(
                matches!(result, Err(Error::Different { .. })),
                "alteration {i}"
            );
        }
    });
}

#[test]
fn a_format_call_must_preserve_the_records_and_the_loan_behind_a_reference() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("12/borrowed", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "copies")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        for edit in 0..5 {
            let mut paths = values::evaluate(&f).unwrap();
            let h = paths.single_mut();
            let Call {
                format: Some(shape),
                args,
                ..
            } = &mut h.events[10].action
            else {
                panic!()
            };
            match edit {
                0 => shape.records.swap(0, 1),
                1 => shape.records[1].argument = 0,
                2 => args.swap(0, 1),
                3 => h.shared.arguments.get_mut(&7).unwrap().issues.truncate(1),
                _ => {
                    h.shared.ends.remove(0);
                }
            }
            let r = check(tcx, &file, def, &f, &paths, &chain);
            assert!(
                matches!(r, Err(Error::Different { .. })),
                "alteration {edit}"
            );
        }
    });
}

#[test]
fn first_conflict_is_the_destruction_even_when_the_write_is_on_the_same_line() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("13/shelves", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "refill")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut paths = values::evaluate(&f).unwrap();
        let run = |h: &Paths<History>| check(tcx, &file, def, &f, h, &chain);
        assert_eq!(run(&paths).unwrap().single().unwrap().drops.len(), 2);
        let h = paths.single_mut();
        let holder = h.shared.references.values_mut().next().unwrap();
        let Some(Loss::Replace(k)) = holder.lost else {
            panic!("no loss")
        };
        assert!(matches!(
            h.events[k].action,
            Drop {
                value: 0,
                cause: Cause::Replace(0)
            }
        ));
        assert!(matches!(h.events[k + 1].action, Write { .. }));
        holder.lost = Some(Loss::Replace(k + 1));
        for a in h.gaps.iter_mut().flat_map(|g| &mut g.slots) {
            if a.invalid == Some(Loss::Replace(k)) {
                a.invalid = holder.lost;
            }
        }
        assert!(matches!(run(&paths), Err(Error::Different { .. })));
    });
}

fn operands<'a, 'tcx>(body: &'a mut Body<'tcx>) -> &'a mut [Operand<'tcx>] {
    body.basic_blocks
        .as_mut_preserves_cfg()
        .iter_mut()
        .flat_map(|b| &mut b.statements)
        .find_map(|s| match &mut s.kind {
            S::Assign(a) => match &mut a.1 {
                Rvalue::Aggregate(_, args) if !args.is_empty() => Some(args.raw.as_mut_slice()),
                _ => None,
            },
            _ => None,
        })
        .unwrap()
}

// Change real operands independently of the source proposal. Even the
// two Strings from one source column denote different receipts.
#[test]
fn a_field_keeps_its_saved_operand() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("14/fields", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "refill")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let mut h = values::evaluate(&f).unwrap();
        check(tcx, &file, def, &f, &h, &chain).unwrap();
        for duplicate in [false, true] {
            let mut body = facts.body.clone();
            let args = operands(&mut body);
            if duplicate {
                args[1] = args[0].clone();
            } else {
                args.swap(0, 1);
            }
            let mut reader = Machine::load(tcx, &file, def, &f, &chain).unwrap();
            reader.body = &body;
            assert!(reader
                .observe(chain.normal.single().unwrap())
                .and_then(|p| agree(h.single().unwrap(), &p.observed))
                .is_err());
        }
        let fields = h
            .single_mut()
            .events
            .iter_mut()
            .find_map(|e| match &mut e.action {
                Build { fields, .. } => Some(fields),
                _ => None,
            })
            .unwrap();
        let (a, b) = fields.split_at_mut(1);
        std::mem::swap(&mut a[0].field, &mut b[0].field);
        assert!(matches!(
            check(tcx, &file, def, &f, &h, &chain),
            Err(Error::Different { .. })
        ));
    });
}

#[test]
fn even_an_immediate_has_an_origin_a_value_and_a_date() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("14/ingredients", |tcx, file| {
        for name in ["calculate", "divide"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut paths = values::evaluate(&f).unwrap();
            let run = |history: &Paths<History>| check(tcx, &file, def, &f, history, &chain);
            run(&paths).unwrap();
            if name == "divide" {
                let h = paths.single_mut();
                let Some(Element::Constant { cut, .. }) =
                    h.events.iter_mut().find_map(|e| match &mut e.action {
                        Build { fields, .. } => Some(&mut fields[0].element),
                        _ => None,
                    })
                else {
                    panic!()
                };
                *cut += 1;
                assert!(matches!(run(&paths), Err(Error::Different { .. })));
                continue;
            }
            let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
            for origin in [false, true] {
                let mut body = facts.body.clone();
                let Operand::Constant(c) = &mut operands(&mut body)[1] else {
                    panic!()
                };
                if origin {
                    c.span = c.span.shrink_to_lo();
                } else {
                    assert_eq!(c.const_, mir::Const::from_bool(tcx, true));
                    c.const_ = mir::Const::from_bool(tcx, false);
                }
                let mut reader = Machine::load(tcx, &file, def, &f, &chain).unwrap();
                reader.body = &body;
                assert!(reader
                    .observe(chain.normal.single().unwrap())
                    .and_then(|p| agree(paths.single().unwrap(), &p.observed))
                    .is_err());
            }
        }
    });
}

#[test]
fn a_correct_first_loss_does_not_excuse_an_omitted_second_conflict() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("30/longest", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "replace")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut h = values::evaluate(&f).unwrap();
        let run = |h: &_| check(tcx, &file, def, &f, h, &chain);
        run(&h).unwrap();
        let z = h
            .single_mut()
            .shared
            .references
            .values_mut()
            .next()
            .unwrap();
        assert!(matches!(z.lost, Some(Loss::Move(_))));
        assert!(matches!(z.conflicts.remove(0), (2, Loss::Replace(_))));
        assert!(matches!(run(&h), Err(Error::Different { .. })));
    });
}

#[test]
fn the_instruction_reader_receives_neither_the_access_nor_the_private_chain() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("16/reservations", |tcx, file| {
        for name in ["immediate", "through"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let observed = Machine::from_compiler(tcx, &file, def, &chain)
                .unwrap()
                .observe(chain.normal.single().unwrap())
                .unwrap()
                .observed;
            let mut h = values::evaluate(&f).unwrap();
            let proposed = h.single_mut();
            agree(proposed, &observed).unwrap();
            let Borrow { access, .. } = &mut proposed.events[1].action else {
                panic!("no issue")
            };
            let original = access.kind;
            access.kind = if name == "immediate" {
                BorrowKind::Reserved
            } else {
                BorrowKind::Mutable
            };
            assert!(matches!(
                agree(proposed, &observed),
                Err(Error::Different {
                    section: "events",
                    index: 1,
                    ..
                })
            ));
            let Borrow { access, .. } = &mut proposed.events[1].action else {
                unreachable!()
            };
            access.kind = original;
            if name == "immediate" {
                proposed.shared.forwarded.clear();
                assert!(matches!(
                    agree(proposed, &observed),
                    Err(Error::Different {
                        section: "shared",
                        ..
                    })
                ));
            } else {
                proposed.gaps[1].slots[0].through.as_mut().unwrap().write = true;
                assert!(matches!(
                    agree(proposed, &observed),
                    Err(Error::Different {
                        section: "gaps",
                        index: 1,
                        ..
                    })
                ));
            }
        }
    });
}

#[test]
fn the_consumer_cannot_reach_past_an_opaque_write() {
    crate::steps::compiler_test::with_compiler("16/contents", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "before")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let machine = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        assert!(matches!(
            machine.observe(chain.normal.single().unwrap()),
            Err(Error::ChangedOperand { read: 1, .. })
        ));
    })
}

#[test]
fn a_macro_statement_cannot_end_at_the_invocation() {
    use crate::steps::{values, written};
    crate::steps::compiler_test::with_compiler("15/boundaries", |tcx, file| {
        // In one() the semicolon changes no insertion or event.
        // In first() a truncation would add a spurious insertion.
        for name in ["one", "first"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let mut f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let s = &mut f.body.statements[0].site;
            assert!(file.snippet(*s).ends_with(';'));
            let end = s.start + file.snippet(*s).find(')').unwrap() + 1;
            *s = file.range(s.start, end).unwrap();
            let altered = values::evaluate(&f).unwrap();
            assert!(matches!(
                check(tcx, &file, def, &f, &altered, &chain),
                Err(Error::Different {
                    section: "closes",
                    ..
                })
            ));
        }
    });
}

#[test]
fn neither_a_proposed_arm_nor_a_predecessor_privilege_guides_the_replay() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("21/successive", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "again")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let good = values::evaluate(&f).unwrap();
        let observed = check(tcx, &file, def, &f, &good, &program).unwrap();
        assert_eq!(observed.len(), 8);
        let edits: &[fn(&mut History)] = &[
            |h| h.turns[2].arm = 1,
            |h| h.turns[1].start -= 1,
            |h| h.turns[0].input = Input::Constant,
            |h| h.turns[2].fork.arms.swap(0, 1),
            |h| h.gaps.last_mut().unwrap().slots[1].read = true,
            |h| h.gaps.last_mut().unwrap().slots[1].state = State::Full(1),
            |h| h.gaps.last_mut().unwrap().slots[1].assign = false,
            |h| h.exit[1] = State::Full(1),
            |h| {
                let e = h
                    .events
                    .iter_mut()
                    .find(|e| {
                        matches!(
                            e.action,
                            Drop {
                                cause: Cause::Replace(1),
                                ..
                            }
                        )
                    })
                    .unwrap();
                e.action = Drop {
                    value: 1,
                    cause: Cause::Replace(1),
                };
            },
        ];
        for (i, change) in edits.iter().enumerate() {
            let mut proposed = values::evaluate(&f).unwrap();
            change(proposed.values_mut().next().unwrap());
            assert!(
                matches!(
                    check(tcx, &file, def, &f, &proposed, &program),
                    Err(Error::Different { .. })
                ),
                "edit {i}"
            );
        }
        let mut altered = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        altered.normal.values_mut().nth(3).unwrap().pop().unwrap();
        assert!(matches!(
            check(tcx, &file, def, &f, &good, &altered),
            Err(Error::RuntimePath)
        ));
    });
}

#[test]
fn each_pattern_and_each_tag_read_are_recovered_from_instructions() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("22/order_of_arms", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "choose")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let good = values::evaluate(&f).unwrap();
        assert_eq!(check(tcx, &file, def, &f, &good, &p).unwrap().len(), 3);
        for edit in [
            (|h: &mut History| {
                let Label::Case { selector, .. } = &mut h.turns[0].fork.arms[2].label else {
                    unreachable!()
                };
                *selector = Selector::Rest;
            }) as fn(&mut History),
            |h| h.turns[0].fork.arms.swap(0, 1),
            |h| {
                let Read { mode, .. } = &mut h.events[3].action else {
                    unreachable!()
                };
                *mode = Mode::Move;
            },
            |h| h.turns[0].end -= 1,
            |h| h.gaps[0].slots[0].take = Some(true),
        ] {
            let mut proposed = values::evaluate(&f).unwrap();
            edit(proposed.values_mut().next().unwrap());
            assert!(matches!(
                check(tcx, &file, def, &f, &proposed, &p),
                Err(Error::Different { .. })
            ));
        }
    });
}

#[test]
fn two_results_on_the_same_line_have_distinct_suppliers() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("23/which_number", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "constant")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut h = values::evaluate(&f).unwrap();
        assert_eq!(check(tcx, &file, def, &f, &h, &p).unwrap().len(), 2);
        let mut sites = h.values_mut().map(|v| {
            &mut v
                .events
                .iter_mut()
                .find(|e| matches!(e.action, Write { .. }))
                .unwrap()
                .arm_value
        });
        let first = sites.next().unwrap();
        let second = sites.next().unwrap();
        assert_eq!(file.snippet(first.unwrap()), "4");
        assert_eq!(file.snippet(second.unwrap()), "5");
        std::mem::swap(first, second);
        drop(sites);
        assert!(matches!(
            check(tcx, &file, def, &f, &h, &p),
            Err(Error::Different {
                section: "events",
                ..
            })
        ));
    });
}

#[test]
fn the_tested_literal_controls_which_edge_is_the_candidate() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("24/if_bits", |tcx, file| {
        for (name, expected) in [("same_line", 0), ("literal", 1)] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut proposed = values::evaluate(&f).unwrap();
            assert_eq!(check(tcx, &file, def, &f, &proposed, &p).unwrap().len(), 2);
            for h in proposed.values_mut() {
                let Label::Let { selector, .. } = &mut h.turns[0].fork.arms[0].label else {
                    unreachable!()
                };
                assert_eq!(*selector, Selector::Bits(expected));
                *selector = Selector::Bits(1 - expected);
            }
            assert!(matches!(
                check(tcx, &file, def, &f, &proposed, &p),
                Err(Error::Different { .. })
            ));
        }
    });
}

#[test]
fn only_the_actual_waiting_operand_can_hold_the_owner() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("25/wait_in_arm", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "waiting")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mir = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let original = values::evaluate(&f).unwrap();
        assert_eq!(
            check(tcx, &file, def, &f, &original, &mir).unwrap().len(),
            2
        );
        let edits: &[fn(&mut History)] = &[
            |h| h.shared.ends[0].last_mut().after -= 1,
            |h| h.shared.ends.clear(),
            |h| h.shared.loans.clear(),
            |h| h.shared.arguments.clear(),
            |h| h.gaps.iter_mut().find(|g| g.first == 14).unwrap().slots[1].read = true,
            |h| h.gaps.iter_mut().find(|g| g.first == 14).unwrap().slots[1].assign = true,
            |h| {
                h.gaps.iter_mut().find(|g| g.first == 14).unwrap().slots[1]
                    .demands
                    .clear()
            },
            |h| h.gaps.iter_mut().find(|g| g.first == 18).unwrap().slots[1].exclusive = false,
        ];
        for (i, edit) in edits.iter().enumerate() {
            let mut proposed = values::evaluate(&f).unwrap();
            edit(proposed.values_mut().nth(1).unwrap());
            assert!(
                matches!(
                    check(tcx, &file, def, &f, &proposed, &mir),
                    Err(Error::Different { .. })
                ),
                "edit {i}"
            );
        }
    });
}

#[test]
fn an_entrance_has_a_demand_on_another_visit_and_no_final_read_here() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("26/on_skip", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "lesson")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mir = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let original = values::evaluate(&f).unwrap();
        assert_eq!(
            check(tcx, &file, def, &f, &original, &mir).unwrap().len(),
            2
        );
        let changes: &[fn(&mut History)] = &[
            |h| {
                h.shared.ends.remove(0);
            },
            |h| {
                h.shared.ends[0].point = End::Use(LastUse {
                    after: h.turns[0].start - 1,
                    by: Holder::Named {
                        slot: 2,
                        receipt: 0,
                    },
                })
            },
            |h| {
                if let End::Entry { departed, .. } = &mut h.shared.ends[0].point {
                    departed[0].uses[0].end += 1
                }
            },
            |h| {
                h.gaps.iter_mut().find(|g| g.first == 5).unwrap().slots[1]
                    .demands
                    .clear()
            },
            |h| h.gaps.iter_mut().find(|g| g.first == 9).unwrap().slots[2].invalid = None,
            |h| h.shared.references.values_mut().next().unwrap().lost = None,
        ];
        for (i, alter) in changes.iter().enumerate() {
            let mut changed = values::evaluate(&f).unwrap();
            alter(changed.values_mut().nth(1).unwrap());
            assert!(
                matches!(
                    check(tcx, &file, def, &f, &changed, &mir),
                    Err(Error::Different { .. })
                ),
                "alteration {i}"
            );
        }
    });
}

#[test]
fn the_end_can_be_on_either_side_of_a_candidate() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    // Arm zero of last owes its entrance after the candidate.
    // In first both unused arms lose it on the switch itself.
    for (file, names) in [
        (
            "27/arm_entrances",
            &[("last", 0, true), ("first", 1, false), ("first", 2, false)][..],
        ),
        (
            "27/one_of_three",
            &[("where_to", 0, true), ("where_to", 1, true)][..],
        ),
    ] {
        with_compiler(file, |tcx, file| {
            for &(name, leg, candidate) in names {
                let def = tcx
                    .hir_body_owners()
                    .find(|&d| tcx.def_path_str(d) == name)
                    .unwrap();
                let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                let family = values::evaluate(&f).unwrap();
                let proofs = check(tcx, &file, def, &f, &family, &p).unwrap();
                let proof = &proofs.iter().nth(leg).unwrap().value;
                let turn = &proof.observed.turns[0];
                assert_eq!(turn.arm, leg);
                let end = &proof.observed.shared.ends[0];
                assert!(matches!(end.point, End::Entry { turn: 0, .. }));
                let witnesses = serde_json::to_value(&proof.loans).unwrap();
                let e = &witnesses["ends"][0];
                assert_eq!(e["issue"], end.issue);
                let block = |k: &str| BasicBlock::from_usize(e[k][0].as_u64().unwrap() as usize);
                let from = block("after");
                let to = block("before");
                let facts =
                    rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
                let b = &facts.body[from];
                assert_eq!(e["after"][1], b.statements.len());
                assert_eq!(e["before"][1], 0);
                match b.terminator().kind {
                    T::FalseEdge {
                        real_target,
                        imaginary_target,
                    } => {
                        assert!(candidate && b.statements.is_empty());
                        assert_eq!(to, real_target);
                        assert_ne!(to, imaginary_target);
                    }
                    T::SwitchInt { ref targets, .. } => {
                        assert!(!candidate && targets.all_targets().contains(&to));
                    }
                    _ => panic!("an entrance must leave a dispatch or a candidate"),
                }
            }
        });
    }
}

#[test]
fn an_address_can_have_two_departing_names_on_one_way() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("27/pair_of_names", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "one")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        for which in [0, 1] {
            let mut family = values::evaluate(&f).unwrap();
            let h = family.values_mut().nth(1).unwrap();
            let End::Entry { departed, .. } = &mut h.shared.ends[0].point else {
                panic!("missing end")
            };
            assert_eq!(departed.len(), 2);
            departed.remove(which);
            assert!(matches!(
                check(tcx, &file, def, &f, &family, &p),
                Err(Error::Different { .. })
            ));
        }
    });
}

#[test]
fn a_join_needs_both_ancestors_and_the_right_one_on_each_way() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("28/either_owner", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "either")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let family = values::evaluate(&f).unwrap();
        let program = || lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        check(tcx, &file, def, &f, &family, &program()).unwrap();
        use lowered::Source;
        for leg in 0..2 {
            let other = program()
                .definitions
                .iter()
                .nth(1 - leg)
                .unwrap()
                .value
                .clone();
            let this = program().definitions.iter().nth(leg).unwrap().value.clone();
            let [_, ..] = this[..] else { panic!() };
            assert!(matches!(this[0].value, Source::Address(_)));
            assert_ne!(this[0].at, other[0].at);
            assert_ne!(this[0].value, other[0].value);
            for n in 0..10 {
                let mut p = program();
                let row = p.definitions.values_mut().nth(leg).unwrap();
                let last = row.len() - 1;
                match n {
                    0 => row[0].at = other[0].at,
                    1 => row[0].target = row[last].target,
                    2 => row[last].target = row[0].target,
                    3 => row[0].value = other[0].value,
                    4 => row[0] = other[0].clone(),
                    5 => *row = other.clone(),
                    6 => row.swap(0, last),
                    7 => row.clear(),
                    8 => row[last].value = Source::Copy(row[0].target),
                    _ => row.insert(0, row[0].clone()),
                }
                assert!(
                    check(tcx, &file, def, &f, &family, &p).is_err(),
                    "{leg} {n}"
                );
            }
        }
        for way in 0..2 {
            let mut wrong = values::evaluate(&f).unwrap();
            let h = wrong.values_mut().nth(way).unwrap();
            let g = h.gaps.iter_mut().find(|g| g.first == 10).unwrap();
            assert_eq!(g.slots[way + 1].demands.len(), 1);
            g.slots[way + 1].demands.clear();
            assert!(matches!(
                check(tcx, &file, def, &f, &wrong, &program()),
                Err(Error::Different { .. })
            ));
        }
    });
}

fn common_locals(p: &lowered::Program) -> Vec<Local> {
    let mut words = p.definitions.iter();
    let a = &words.next().unwrap().value;
    let b = &words.next().unwrap().value;
    assert!(words.next().is_none());
    let mut suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x.target == y.target)
        .map(|(x, _)| x.target)
        .collect::<Vec<_>>();
    suffix.reverse();
    suffix
}

#[test]
fn a_common_coercion_preserves_the_supplier_and_the_actual_join() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("28/at_match", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "annotated")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut h = values::evaluate(&f).unwrap();
        let mut p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let evidence = check(tcx, &file, def, &f, &h, &p).unwrap();
        let destinations = common_locals(&p);
        let [temporary, holder, _] = destinations[..] else {
            panic!("coercion")
        };
        assert_eq!(holder.index(), p.roots[3].local);
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let join = p.switches.values().next().unwrap().join;
        let S::Assign(a) = &facts.body[join].statements[0].kind else {
            panic!("assignment")
        };
        assert!(
            a.0.as_local() == Some(holder)
                && matches!(a.1,Rvalue::Ref(_,mir::BorrowKind::Shared,l) if l.local==temporary)
        );
        for w in evidence.iter() {
            let o = &w.value.observed;
            let t = &o.turns[0];
            assert!(matches!(o.events[t.end - 1].action, Borrow { .. }));
            assert!(matches!(o.events[t.end].action,Write{target,..} if target.slot==3));
            assert!(matches!(
                o.events[t.end + 1].action,
                Inspect { slot: 3, .. }
            ));
        }
        p.definitions.values_mut().next().unwrap().remove(0);
        assert!(check(tcx, &file, def, &f, &h, &p).is_err());
        let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        h.values_mut().next().unwrap().turns[0].end += 1;
        assert!(matches!(
            check(tcx, &file, def, &f, &h, &p),
            Err(Error::Different { .. })
        ));
    });
}

#[test]
fn a_common_assignment_must_consume_the_value_saved_in_its_own_arm() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("29/close_a_local", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "close")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        for change in 0..4 {
            let mut paths = values::evaluate(&f).unwrap();
            assert_eq!(check(tcx, &file, def, &f, &paths, &p).unwrap().len(), 2);
            let h = paths.values_mut().next().unwrap();
            let post = h.turns[0].end;
            let saved = post - 2;
            let Save {
                input: Input::From(source_id),
                ..
            } = h.events[saved].action
            else {
                panic!()
            };
            assert!(matches!(
                h.events[post - 1].action,
                Drop {
                    cause: Cause::Exit(_),
                    ..
                }
            ));
            assert!(matches!(
                h.events[post].action,
                Drop {
                    cause: Cause::Replace(1),
                    ..
                }
            ));
            match change {
                0 => {
                    let Write { input: source, .. } = &mut h.events[post + 1].action else {
                        panic!()
                    };
                    *source = Input::From(source_id);
                }
                1 => h.events.swap(post - 1, post),
                2 => h.events[saved].arm_value = None,
                _ => h.turns[0].end = post + 2,
            }
            assert!(matches!(
                check(tcx, &file, def, &f, &paths, &p),
                Err(Error::Different { .. })
            ));
        }
    });
}

#[test]
fn a_pair_with_equal_literals_still_consumes_two_distinct_choices() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("30/one_row_arguments", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "equal")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        for change in 0..4 {
            let mut paths = values::evaluate(&f).unwrap();
            assert_eq!(check(tcx, &file, def, &f, &paths, &p).unwrap().len(), 4);
            let h = paths.values_mut().next().unwrap();
            let first = h.turns[0].end - 1;
            let second = h.turns[1].end - 1;
            assert_ne!(h.events[first].arm_value, h.events[second].arm_value);
            let Call { args, .. } = &mut h.events[second + 1].action else {
                panic!()
            };
            assert_eq!(args, [Input::From(first), Input::From(second)].as_slice());
            match change {
                0 => args.swap(0, 1),
                1 => args[1] = Input::From(first),
                2 => h.events[first].arm_value = h.events[second].arm_value,
                _ => h.events.swap(first, second),
            }
            assert!(matches!(
                check(tcx, &file, def, &f, &paths, &p),
                Err(Error::Different { .. })
            ));
        }
    });
}

#[test]
fn the_compiler_reader_checks_the_move_and_the_position_of_each_argument() {
    use crate::steps::compiler_test::with_compiler;
    with_compiler("30/one_row_arguments", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "equal")
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let runtime = runtime::Runtime::new(tcx, &facts.body).unwrap();
        for edit in 0..5 {
            let mut body = facts.body.clone();
            let args = body
                .basic_blocks
                .as_mut_preserves_cfg()
                .iter_mut()
                .find_map(|bb| match &mut bb.terminator_mut().kind {
                    T::Call { args, .. } if args.len() == 2 => Some(args),
                    _ => None,
                })
                .unwrap();
            match edit {
                0 => {}
                1 => args.swap(0, 1),
                2 => {
                    let (a, b) = args.split_at_mut(1);
                    std::mem::swap(&mut a[0].node, &mut b[0].node);
                }
                3 => args[1].node = args[0].node.clone(),
                _ => {
                    let Operand::Move(p) = args[0].node else {
                        panic!()
                    };
                    args[0].node = Operand::Copy(p);
                }
            }
            for path in program.normal.iter() {
                let mut m =
                    Machine::for_path(tcx, &file, def, &program, &path.via, &runtime).unwrap();
                m.body = &body;
                let observed =
                    Outline::read(tcx, &file, def, &body, &program, &path.via).and_then(|o| {
                        m.outline = o;
                        m.trace()
                    });
                assert_eq!(observed.is_ok(), edit == 0, "edit {edit}");
            }
        }
    });
}

#[test]
fn the_common_chain_still_needs_its_last_move_and_its_named_destination() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("31/common_address", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "give")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let history = values::evaluate(&f).unwrap();
        let program = || lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let p = program();
        let destinations = common_locals(&p);
        let [supply, temp, holder, _] = destinations[..] else {
            panic!("expected a common reborrow and a move")
        };
        assert_eq!(holder.index(), p.roots[3].local);
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let join = p.switches.values().next().unwrap().join;
        let stmts = &facts.body[join].statements;
        let S::Assign(a) = &stmts[0].kind else {
            panic!("expected a reborrow")
        };
        assert!(
            a.0.as_local() == Some(temp)
                && matches!(a.1,Rvalue::Ref(_,mir::BorrowKind::Shared,b) if b.local==supply)
        );
        let S::Assign(b) = &stmts[1].kind else {
            panic!("expected a move")
        };
        assert!(
            b.0.as_local() == Some(holder)
                && matches!(b.1,Rvalue::Use(Operand::Move(src)) if src.as_local()==Some(temp))
        );
        check(tcx, &file, def, &f, &history, &p).unwrap();
        for (n, way) in p.definitions.iter().enumerate() {
            for i in 0..way.value.len() {
                let mut short = program();
                short.definitions.values_mut().nth(n).unwrap().remove(i);
                assert!(
                    check(tcx, &file, def, &f, &history, &short).is_err(),
                    "{n} {i}"
                );
            }
        }
        for leg in 0..2 {
            let mut earlier = values::evaluate(&f).unwrap();
            let h = earlier.values_mut().nth(leg).unwrap();
            let i = h.turns[0].end;
            let Write { ref mut target, .. } = h.events[i].action else {
                panic!("expected delivery")
            };
            target.token = f.bindings[3].token;
            assert!(matches!(
                check(tcx, &file, def, &f, &earlier, &p),
                Err(Error::Different { .. })
            ));
        }
    });
}

#[test]
fn the_scrutinee_and_its_own_end_are_identified_by_the_compiler() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    for (page, name) in [
        ("32/two_endings", "first"),
        ("32/one_ending", "second"),
        ("32/two_temporaries", "within"),
    ] {
        with_compiler(page, move |tcx, file| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let good = values::evaluate(&f).unwrap();
            let count = check(tcx, &file, def, &f, &good, &p).unwrap().len();
            assert_eq!(count, if name == "within" { 3 } else { 2 });
            for v in 0..count {
                for change in 0..6 {
                    let mut proposed = values::evaluate(&f).unwrap();
                    let h = proposed.values_mut().nth(v).unwrap();
                    let id = h
                        .events
                        .iter()
                        .position(|e| {
                            matches!(
                                e.action,
                                Drop {
                                    cause: Cause::Test { turn: 0, .. },
                                    ..
                                }
                            )
                        })
                        .unwrap();
                    let e = &mut h.events[id];
                    let Drop {
                        value,
                        cause: Cause::Test { turn, completed },
                    } = &mut e.action
                    else {
                        unreachable!()
                    };
                    match change {
                        0 => *turn += 1,
                        1 => *value -= 1,
                        2 => completed.end -= 1,
                        3 => e.row -= 1,
                        4 => h.turns[0].end += 1,
                        _ => h.turns[0].input = Input::Constant,
                    }
                    assert!(matches!(
                        check(tcx, &file, def, &f, &proposed, &p),
                        Err(Error::Different { .. })
                    ));
                }
            }
        })
    }
}

#[test]
fn the_instruction_supplies_the_actual_mention_even_without_a_value() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("33/already_gone", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "sometimes")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let history = values::evaluate(&f).unwrap();
        assert_eq!(check(tcx, &file, def, &f, &history, &p).unwrap().len(), 2);
        for arm in 0..2 {
            for change in 0..4 {
                let mut proposed = values::evaluate(&f).unwrap();
                let h = proposed.values_mut().nth(arm).unwrap();
                let e = h
                    .events
                    .iter_mut()
                    .find(|e| matches!(e.action, Mention { .. }))
                    .unwrap();
                let Mention {
                    source,
                    pattern,
                    receipt,
                    ..
                } = &mut e.action
                else {
                    unreachable!()
                };
                match change {
                    0 => source.slot = 0,
                    1 => pattern.start -= 1,
                    2 => *receipt = if arm == 0 { Some(1) } else { None },
                    _ => {
                        e.action = Read {
                            source: *source,
                            field: None,
                            receipt: 1,
                            mode: Mode::Copy,
                        }
                    }
                }
                assert!(matches!(
                    check(tcx, &file, def, &f, &proposed, &p),
                    Err(Error::Different { .. })
                ));
            }
        }
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let mut count = 0;
        for (block, bb) in facts.body.basic_blocks.iter_enumerated() {
            for (statement_index, s) in bb.statements.iter().enumerate() {
                if matches!(s.kind, S::PlaceMention(_)) {
                    count += 1;
                    assert!(p.controls.insert(mir::Location {
                        block,
                        statement_index
                    }));
                }
            }
        }
        assert_eq!(count, 1);
        assert!(matches!(
            check(tcx, &file, def, &f, &history, &p),
            Err(Error::Choices)
        ));
    })
}

#[test]
fn follow_the_entire_pointer_path_and_date_each_individual_kill() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("17/surviving", |tcx, file| {
        for name in ["across", "bridge", "earlier", "later"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let run = |paths: &Paths<History>| check(tcx, &file, def, &f, paths, &chain);
            run(&values::evaluate(&f).unwrap()).unwrap();
            let reject = |edit: fn(&mut History)| {
                let mut paths = values::evaluate(&f).unwrap();
                edit(paths.single_mut());
                assert!(
                    matches!(run(&paths), Err(Error::Different { .. })),
                    "{name}"
                );
            };
            if matches!(name, "across" | "bridge") {
                reject(|h| {
                    let child = h
                        .shared
                        .loans
                        .values_mut()
                        .find(|loan| !loan.parents.is_empty())
                        .unwrap();
                    child.parents.clear();
                });
                reject(|h| {
                    let end = h
                        .shared
                        .ends
                        .iter_mut()
                        .find(|end| {
                            end.last()
                                .is_some_and(|u| matches!(u.by, Holder::Storage { .. }))
                        })
                        .unwrap();
                    end.last_mut().after += 1;
                });
                reject(|h| {
                    let child = h
                        .shared
                        .ends
                        .iter()
                        .find(|end| {
                            end.last()
                                .is_some_and(|u| matches!(u.by, Holder::Storage { .. }))
                        })
                        .unwrap();
                    let [k] = h.shared.loans[&child.issue].parents[..] else {
                        panic!()
                    };
                    let d = h
                        .gaps
                        .iter_mut()
                        .filter(|g| g.cut > child.last().unwrap().after)
                        .flat_map(|g| &mut g.slots)
                        .find(|a| a.demands.iter().any(|d| d.issue == k))
                        .unwrap();
                    d.demands.retain(|d| d.issue != k);
                });
            } else {
                reject(|h| {
                    let end = h
                        .shared
                        .forwarded
                        .values_mut()
                        .flatten()
                        .find_map(|f| f.storage.as_mut())
                        .unwrap();
                    end.first += 1;
                    end.last += 1;
                });
            }
        }
    });
}

#[test]
fn an_indirect_access_has_a_pointer_a_target_and_a_reaching_value() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("18/filling", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "reset")
            .unwrap();
        let source = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let run = |h: &Paths<History>| check(tcx, &file, def, &source, h, &chain);
        run(&values::evaluate(&source).unwrap()).unwrap();
        let refuse = |edit: fn(&mut History), part| {
            let mut fresh = values::evaluate(&source).unwrap();
            edit(fresh.single_mut());
            assert!(matches!(run(&fresh),Err(Error::Different{section,..}) if section==part));
        };
        refuse(
            |h| {
                let DropThrough { receipt, .. } = &mut h.events[7].action else {
                    unreachable!()
                };
                *receipt = 0;
            },
            "events",
        );
        refuse(
            |h| {
                let Store { target, rhs, .. } = h.events[8].action else {
                    unreachable!()
                };
                h.events[8].action = Write {
                    target,
                    rhs,
                    input: Input::From(6),
                };
            },
            "events",
        );
        refuse(
            |h| {
                h.shared.writable.clear();
            },
            "shared",
        );
        refuse(
            |h| {
                h.shared.contents.get_mut(&7).unwrap().since = 0;
            },
            "shared",
        );
        refuse(
            |h| {
                h.shared.contents.get_mut(&8).unwrap().object.root = 1;
            },
            "shared",
        );
        refuse(
            |h| {
                h.shared.contents.get_mut(&10).unwrap().since = 6;
            },
            "shared",
        );
    });
}

#[test]
fn a_named_copy_can_finish_at_the_access_itself() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("18/copy_out", |tcx, file| {
        for name in ["first", "give", "out"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let source = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut h = values::evaluate(&source).unwrap();
            check(tcx, &file, def, &source, &h, &chain).unwrap();
            let Load { direct, .. } = &mut h.single_mut().events[4].action else {
                unreachable!()
            };
            *direct = if direct.is_none() { Some(0) } else { None };
            assert!(matches!(
                check(tcx, &file, def, &source, &h, &chain),
                Err(Error::Different {
                    section: "events",
                    index: 4,
                    ..
                })
            ));
        }
    });
}

#[test]
fn one_target_name_even_for_a_replacing_drop_and_its_store() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("70/targets", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "replace")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mir = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let original = values::evaluate(&f).unwrap();
        let proofs = check(tcx, &file, def, &f, &original, &mir).unwrap();
        let here = &proofs.iter().next().unwrap().value.observed;
        let Store { target, .. } = here.events[9].action else {
            panic!()
        };
        assert!(matches!(here.events[8].action, DropThrough{target: p,..} if p==target));
        for extra in [false, true] {
            let mut changed = values::evaluate(&f).unwrap();
            let skip = changed.values_mut().nth(1).unwrap();
            let End::Entry { departed, .. } = &mut skip.shared.ends[0].point else {
                panic!()
            };
            let uses = &mut departed[0].uses;
            assert_eq!(uses, &[target.token]);
            if extra {
                uses.push(target.token);
            } else {
                uses.clear();
            }
            assert!(matches!(
                check(tcx, &file, def, &f, &changed, &mir),
                Err(Error::Different { .. })
            ));
        }
    });
}

#[test]
fn two_calls_on_string_named_clear_must_keep_their_selected_items() {
    crate::steps::compiler_test::with_compiler("methods/resolution", |tcx, file| {
        let observe = |name: &str, replacement| {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut machine = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let call = machine.outline.calls.values_mut().next().unwrap();
            let item = call.definition.unwrap();
            if let Some(other) = replacement {
                call.definition = Some(other);
            }
            (item, machine.observe(chain.normal.single().unwrap()))
        };
        let (inherent, first) = observe("erase", None);
        let (selected, second) = observe("measuring::measure", None);
        first.unwrap();
        second.unwrap();
        assert_eq!(tcx.item_name(inherent), tcx.item_name(selected));
        assert_ne!(inherent, selected);
        assert!(matches!(
            observe("measuring::measure", Some(inherent)).1,
            Err(Error::Operand)
        ));
        assert!(matches!(
            observe("previous", None).1,
            Err(Error::ChangedOperand { read: 1, .. })
        ));
    });
}

#[test]
fn the_second_reader_checks_the_projection_of_the_field_address() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("60/field_prints", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "point")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        for edit in 0..3 {
            let mut paths = values::evaluate(&f).unwrap();
            let h = paths.single_mut();
            let Borrow { field, .. } = &mut h.events[1].action else {
                panic!()
            };
            match edit {
                0 => *field = None,
                1 => field.as_mut().unwrap().index = 1,
                _ => field.as_mut().unwrap().spelling = "y".into(),
            }
            assert!(
                matches!(
                    check(tcx, &file, def, &f, &paths, &chain),
                    Err(Error::Different { .. })
                ),
                "alteration {edit}"
            );
        }
    });
}

#[test]
fn a_whole_drop_means_all_and_only_the_glue_in_declaration_order() {
    use crate::steps::{compiler_test::with_compiler, written};
    with_compiler("61/records", |tcx, file| {
        for (name, expected) in [("label", None), ("first", Some(vec![vec![2], vec![3]]))] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let machine = || Machine::load(tcx, &file, def, &f, &chain).unwrap();
            let good = machine();
            assert_eq!(good.retained.back().unwrap().fields, expected);
            good.observe(chain.normal.single().unwrap()).unwrap();
            for change in [
                Some(vec![vec![3], vec![2]]),
                Some(vec![vec![0], vec![2], vec![3]]),
                Some(vec![vec![1], vec![2], vec![3]]),
                Some(vec![vec![2]]),
                None,
            ] {
                if change == expected
                    || (name == "label" && change == Some(vec![vec![0], vec![2], vec![3]]))
                {
                    continue;
                }
                let mut wrong = machine();
                wrong.retained.back_mut().unwrap().fields = change;
                assert!(matches!(
                    wrong.observe(chain.normal.single().unwrap()),
                    Err(Error::RuntimeDrop)
                ));
            }
        }
    })
}

#[test]
fn a_whole_replacement_and_a_field_replacement_owe_distinct_drops() {
    use crate::steps::{compiler_test::with_compiler, written};
    with_compiler("71/mail", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "twice")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let machine = || Machine::load(tcx, &file, def, &f, &chain).unwrap();
        let path = chain.normal.single().unwrap();
        let good = machine();
        assert_eq!(good.retained.len(), 3);
        // Both drops in the assignment reach p.name. Only the
        // first is a surviving part of an earlier whole candidate.
        assert_eq!(good.retained[0].fields, Some(vec![vec![0]]));
        assert_eq!(good.retained[1].fields, None);
        good.observe(path).unwrap();
        for edit in 0..4 {
            let mut wrong = machine();
            match edit {
                0 => wrong.retained.swap(0, 1),
                1 => wrong.retained[0].fields = Some(vec![vec![1]]),
                2 => wrong.retained[1].fields = Some(vec![vec![0]]),
                _ => {
                    wrong.retained.remove(1).unwrap();
                }
            }
            assert!(
                matches!(wrong.observe(path), Err(Error::RuntimeDrop)),
                "{edit}"
            );
        }
    })
}

#[test]
fn mir_supplies_its_own_destination_of_a_field_copy() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("71/destinations", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "columns")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut paths = values::evaluate(&f).unwrap();
        check(tcx, &file, def, &f, &paths, &chain).unwrap();
        let h = paths.single_mut();
        // The two members have identical types. Give the left side
        // the right member's identity and spelling at its own token.
        let Read {
            field: Some(right), ..
        } = &h.events[2].action
        else {
            panic!()
        };
        let mut other = right.clone();
        let WriteField { field, .. } = &mut h.events[3].action else {
            panic!()
        };
        assert_ne!(field.index, other.index);
        other.token = field.token;
        *field = other;
        assert!(matches!(
            check(tcx, &file, def, &f, &paths, &chain),
            Err(Error::Different { .. })
        ));
    })
}

#[test]
fn the_private_ladder_and_the_pattern_path_have_separate_witnesses() {
    use crate::steps::{compiler_test::with_compiler, values, written};
    with_compiler("113/tariff", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "one")
            .unwrap();
        let f = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let p = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let good = values::evaluate(&f).unwrap();
        assert_eq!(check(tcx, &file, def, &f, &good, &p).unwrap().len(), 2);
        for edit in [
            (|h: &mut History| {
                h.parts
                    .ladders
                    .get_mut(&0)
                    .unwrap()
                    .0
                    .insert(0, Payment::Whole);
            }) as fn(&mut History),
            |h| {
                h.parts
                    .ladders
                    .get_mut(&0)
                    .unwrap()
                    .0
                    .insert(0, Payment::Fields(vec![1]));
            },
            |h| {
                h.parts
                    .ladders
                    .get_mut(&0)
                    .unwrap()
                    .0
                    .insert(2, Payment::Fields(vec![]));
            },
            |h| {
                let Read { field: Some(m), .. } = &mut h.events[2].action else {
                    panic!()
                };
                m.path = vec![1, 0];
            },
        ] {
            let mut proposed = values::evaluate(&f).unwrap();
            edit(proposed.values_mut().next().unwrap());
            assert!(matches!(
                check(tcx, &file, def, &f, &proposed, &p),
                Err(Error::Different { .. })
            ));
        }
    });
}
