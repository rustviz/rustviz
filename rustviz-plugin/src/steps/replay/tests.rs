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
    let source = Place { slot: 0, token };
    History {
        parts: Default::default(),
        shared: Shared::default(),
        events: vec![
            Event {
                row: 1,
                action: Enter { slot: 0 },
            },
            Event {
                row: 2,
                action: Read {
                    source,
                    field: None,
                    receipt: 0,
                    mode: Mode::Move,
                },
            },
            Event {
                row: 2,
                action: Drop {
                    value: 1,
                    cause: Cause::Discard,
                },
            },
        ],
        gaps: vec![
            Gap {
                first: 2,
                last: 2,
                cut: 1,
                active: vec![0],
                slots: vec![Answer {
                    fields: vec![],
                    through: None,
                    demands: vec![],
                    invalid: None,
                    hidden_by: None,
                    state: State::Full(0),
                    read: true,
                    exclusive: true,
                    take: Some(false),
                    assign: true,
                }],
            },
            Gap {
                first: 3,
                last: 3,
                cut: 3,
                active: vec![0],
                slots: vec![Answer {
                    fields: vec![],
                    through: None,
                    demands: vec![],
                    invalid: None,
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
            |h| h.shared.ends[0].after += 1,
            |h| {
                h.shared.ends[1].by = Holder::Named {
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
            |h| h.shared.ends.push(h.shared.ends[0]),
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
                3 => h.shared.arguments.get_mut(&7).unwrap().through = None,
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
                        .find(|loan| loan.parent.is_some())
                        .unwrap();
                    child.parent = None;
                });
                reject(|h| {
                    let end = h
                        .shared
                        .ends
                        .iter_mut()
                        .find(|end| matches!(end.by, Holder::Storage { .. }))
                        .unwrap();
                    end.after += 1;
                });
                reject(|h| {
                    let child = h
                        .shared
                        .ends
                        .iter()
                        .find(|end| matches!(end.by, Holder::Storage { .. }))
                        .unwrap();
                    let k = h.shared.loans[&child.issue].parent.unwrap();
                    let d = h
                        .gaps
                        .iter_mut()
                        .filter(|g| g.cut > child.after)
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
                let Store { target, .. } = h.events[8].action else {
                    unreachable!()
                };
                h.events[8].action = Write {
                    target,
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
