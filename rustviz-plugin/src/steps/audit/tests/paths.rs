//! Alter both readings alike. Look for the particular check that
//! refuses the result, including evidence unused by the drawing.
use super::*;
use history::{Action, End, History, State};

mod result_place;

type Change = fn(usize, &mut History) -> Option<usize>;

fn refused(source: &str, function: &'static str, change: Change, message: &'static str) {
    refused_at(source, function, change, message, None);
}

enum Additional {
    Member(&'static str),
    Listing(&'static str),
}

fn refused_at(
    source: &str,
    function: &'static str,
    change: impl Fn(usize, &mut History) -> Option<usize> + Send,
    message: &'static str,
    additional: Option<Additional>,
) {
    with_compiler(source, move |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let grid = Grid::new(&file);
        let record = records.iter_mut().find(|r| r.name == function).unwrap();
        Member::derive(tcx, &file, &grid, record).unwrap();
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
        // Check this derivation even when an earlier compiler
        // comparison also refuses the changed pair of readings.
        let error = Facts::check(
            tcx,
            record.def,
            &file,
            record.written.as_ref().ok().unwrap(),
            observed,
        )
        .err()
        .expect("accepted shared mistake");
        let page = Member::derive(tcx, &file, &grid, record)
            .err()
            .expect("accepted by the page check");
        if let Some(Additional::Member(reason)) = additional {
            assert!(format!("{page:#}").contains(reason), "{function}: {page:#}");
        }
        assert!(
            format!("{error:#}").contains(message),
            "{function}: {error:#}"
        );
        if let Some(Additional::Listing(reason)) = additional {
            let error = listing::inspect(tcx, &file, &records).unwrap_err();
            assert!(
                format!("{error:#}").contains(reason),
                "{function}: {error:#}"
            );
        }
    });
}

#[test]
fn two_ends_at_one_entrance_can_need_different_compiler_edges() {
    with_compiler("68/the_middle_arm", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "punctuate").unwrap();
        let grid = Grid::new(&file);
        Member::derive(tcx, &file, &grid, r).unwrap();
        for later in [true, false] {
            let paths = r.proof.as_mut().unwrap().as_mut().unwrap();
            let p = paths.values_mut().nth(1).unwrap();
            let ends = &mut p.loans.ends[..3];
            let dates = ends.iter().map(|e| (e.after, e.before)).collect::<Vec<_>>();
            assert_eq!(dates[0], dates[1]);
            assert_eq!(dates[1].1, dates[2].0);
            // The middle arm uses neither reference. Move the loss
            // of early onto the real edge or the loss of late onto
            // the dispatch edge. Preserve the order on each edge.
            if later {
                ends[1].after = dates[2].0;
                ends[1].before = dates[2].1;
                ends.swap(1, 2);
            } else {
                ends[2].after = dates[1].0;
                ends[2].before = dates[1].1;
                ends.rotate_right(1);
            }
            let err = Member::derive(tcx, &file, &grid, r)
                .err()
                .expect("moved to the other edge");
            assert!(
                format!("{err:#}").contains("wrong side of empty candidate"),
                "{err:#}"
            );
            let paths = r.proof.as_mut().unwrap().as_mut().unwrap();
            let ends = &mut paths.values_mut().nth(1).unwrap().loans.ends[..3];
            if later {
                ends.swap(1, 2);
            } else {
                ends.rotate_left(1);
            }
            for (e, (after, before)) in ends.iter_mut().zip(dates) {
                e.after = after;
                e.before = before;
            }
            Member::derive(tcx, &file, &grid, r).unwrap();
        }
    });
}

#[test]
fn the_last_load_precedes_the_entrance_even_with_two_call_inputs() {
    refused(
        "68/at_the_switch",
        "announce",
        |v, h| {
            if v == 1 {
                let ends = &mut h.shared.ends;
                assert!(matches!(ends[0].point, End::Use(_)));
                assert!(matches!(ends[1].point, End::Entry { .. }));
                // Put both accounts in the compiler set's enumeration order.
                ends.rotate_left(1);
            }
            None
        },
        "wrong last demand",
    );
    refused(
        "68/at_the_desk",
        "check_in",
        |v, h| {
            if v == 1 {
                let [flag, parent, ..] = h.shared.ends.as_mut_slice() else {
                    panic!()
                };
                assert!(matches!(flag.point, End::Use(_)));
                assert!(matches!(parent.point, End::Entry { .. }));
                // Keep the issues, exchange the reasons.
                std::mem::swap(&mut flag.point, &mut parent.point);
            }
            None
        },
        "wrong last demand",
    );
}

#[test]
fn each_call_has_its_own_instruction_even_at_the_same_destination() {
    with_compiler("68/two_calls", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "scores").unwrap();
        let grid = Grid::new(&file);
        Member::derive(tcx, &file, &grid, r).unwrap();
        let histories = r.proof.as_mut().unwrap().as_mut().unwrap();
        let p = histories.single_mut();
        let local = p.loans.instructions.named[&3];
        let paths = p.loans.flows.get_mut(&local).unwrap();
        assert_eq!(paths.len(), 2);
        assert_ne!(paths[0].first(), paths[1].first());
        assert_eq!(paths[0].last(), paths[1].last());
        paths.swap(0, 1);
        let err = Member::derive(tcx, &file, &grid, r)
            .err()
            .expect("the first installation took the second path");
        assert!(
            format!("{err:#}").contains("wrong path to a reference"),
            "{err:#}"
        );
    });
}

#[test]
fn keeping_the_column_does_not_preserve_the_older_contents() {
    refused(
        "68/two_calls",
        "scores",
        |_, h| {
            let old = h.shared.contents[&17];
            let new = h.shared.contents[&19];
            assert_eq!(old.root, new.root);
            assert_ne!(old.since, new.since);
            h.shared.contents.insert(17, new);
            None
        },
        "wrong current contents",
    );
}

#[test]
fn each_name_has_one_last_read_per_installation() {
    with_compiler("68/old_title", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter_mut().find(|r| r.name == "announce").unwrap();
        let paths = r.proof.as_mut().unwrap().as_mut().unwrap();
        let future = witnesses::Continuations::collect(paths.iter().map(|p| &p.value)).unwrap();
        let p = paths.values_mut().next().unwrap();
        let Ok(f) = &r.written else { panic!() };
        witnesses::verify(&file, f, p, &future).unwrap();
        let mut values = p
            .loans
            .instructions
            .pointers
            .iter_mut()
            .filter(|p| p.slot == Some(4));
        let first = values.next().unwrap();
        let second = values.next().unwrap();
        assert!(first.used.unwrap() <= second.defined && second.defined < second.used.unwrap());
        first.used = second.used;
        let e = witnesses::verify(&file, f, p, &future).unwrap_err();
        assert!(
            format!("{e:#}").contains("wrong last use of a pointer"),
            "{e:#}"
        );
    });
}

#[test]
fn the_public_order_cannot_replace_the_order_of_the_compiler_edges() {
    with_compiler("68/at_the_switch", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let record = records.iter_mut().find(|r| r.name == "announce").unwrap();
        let grid = Grid::new(&file);
        Member::derive(tcx, &file, &grid, record).unwrap();
        let paths = record.proof.as_mut().unwrap().as_mut().unwrap();
        let future = witnesses::Continuations::collect(paths.iter().map(|p| &p.value)).unwrap();
        let quiet = paths.values_mut().nth(1).unwrap();
        let Ok(f) = &record.written else { panic!() };
        let ends = &mut quiet.loans.ends;
        assert_eq!(ends.len(), 3);
        assert!(ends
            .windows(2)
            .all(|p| p[0].after == p[1].after && p[0].before == p[1].before));
        ends.rotate_right(1);
        assert!(ends.iter().map(|e| e.issue).eq(quiet
            .observed
            .shared
            .ends
            .iter()
            .map(|e| e.issue)));
        let err = witnesses::verify(&file, f, quiet, &future).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong order of compiler edges"),
            "{err:#}"
        );
        quiet.loans.ends.rotate_left(1);
        witnesses::verify(&file, f, quiet, &future).unwrap();
        let first = &mut quiet.loans.ends[0];
        first.before = first.after;
        let err = witnesses::verify(&file, f, quiet, &future).unwrap_err();
        assert!(
            format!("{err:#}").contains("wrong compiler edge at entrance"),
            "{err:#}"
        );
        assert!(Member::derive(tcx, &file, &grid, record).is_err());
    });
}

#[test]
fn two_borrows_of_the_same_owner_still_need_two_contributions() {
    refused(
        "75/common_input",
        "print_title",
        |visit, h| {
            if visit == 1 {
                let (&call, leaves) = h.shared.contributing.iter_mut().next().unwrap();
                let issues = &h.shared.results[&call];
                assert_eq!(issues.len(), 2);
                assert_eq!(
                    h.shared.loans[&issues[0]].owner,
                    h.shared.loans[&issues[1]].owner
                );
                assert_eq!(leaves.len(), 2);
                leaves.pop_first().unwrap();
            }
            None
        },
        "wrong operands contributing to result",
    );
    reject_word_change(
        "75/common_input",
        "using title keeps b borrowed and may also keep a borrowed.",
        "using title keeps a borrowed and may also keep b borrowed.",
    );
}

#[test]
fn a_result_needs_each_input_at_the_choice_and_on_every_arm() {
    refused(
        "63/one_heading",
        "calendar",
        |_, h| {
            assert_eq!(h.shared.carried.remove(&11), Some(0));
            None
        },
        "wrong needs at dispatch",
    );
    refused(
        "63/one_heading",
        "calendar",
        |v, h| {
            if v == 1 {
                let [a, b] = h.shared.ends.as_mut_slice() else {
                    panic!()
                };
                assert_eq!((a.issue, b.issue), (3, 6));
                let End::Entry { departed, .. } = &mut b.point else {
                    panic!()
                };
                let [last] = departed.as_mut_slice() else {
                    panic!()
                };
                assert_eq!(last.uses.len(), 2);
                last.uses.pop();
            }
            None
        },
        "wrong last demand",
    );
    refused(
        "63/one_heading",
        "calendar",
        |_, h| {
            assert!(h.shared.contributing.get_mut(&10).unwrap().remove(&6));
            None
        },
        "wrong operands contributing to result",
    );
}

const SAMPLE: &str = "43/one_visit";

#[test]
fn a_joined_private_operand_can_witness_only_its_selected_supplier() {
    refused_at(
        "109/already_saved",
        "choose",
        |visit, h| {
            // The first argument always receives p. Only the second
            // visit also sends p in the argument with the choice.
            let last = h.shared.ends[0].last_mut();
            let history::Holder::Argument { operand, .. } = &mut last.by else {
                panic!()
            };
            assert_eq!(*operand, [6, 8][visit]);
            *operand = [8, 6][visit];
            None
        },
        "wrong last demand",
        Some(Additional::Member("wrong last use of a loan")),
    );
    refused_at(
        "109/already_saved",
        "wait",
        |visit, h| {
            if visit == 1 {
                let gap = h.gaps.iter_mut().find(|g| g.first == 15).unwrap();
                let saved = &mut gap.slots[2].demands;
                assert_eq!(saved.len(), 2);
                let first = saved.remove(0);
                assert_eq!(first.issue, saved[0].issue);
                assert_ne!(first.by, saved[0].by);
            }
            None
        },
        "wrong permissions at break",
        Some(Additional::Member("wrong holders at gap")),
    );
}

#[test]
fn a_bypass_can_finish_before_an_edit_with_the_same_event_count() {
    refused_at(
        "108/after_skip",
        "nested",
        |_, h| {
            if h.turns.len() == 2 && h.turns[1].arm == 1 {
                let mut inline = h.gaps.iter_mut().filter(|g| g.inline.is_some());
                let before = inline.next().unwrap();
                let after = inline.next().unwrap();
                assert_eq!(before.first, after.first);
                assert_eq!(after.cut, h.turns[1].start);
                assert_eq!(after.cut, h.turns[1].end);
                assert!(after.slots[2].demands.is_empty());
                after.slots[2].demands.push(before.slots[2].demands[0]);
            }
            None
        },
        "wrong permissions at break",
        Some(Additional::Member("wrong holders at gap")),
    );
    refused_at(
        "108/after_skip",
        "still_needed",
        |_, h| {
            if h.turns[0].arm == 1 {
                let after = h
                    .gaps
                    .iter_mut()
                    .filter(|g| g.inline.is_some())
                    .nth(1)
                    .unwrap();
                assert_eq!(after.cut, h.turns[0].end);
                after.slots[1].demands.pop().unwrap();
            }
            None
        },
        "wrong permissions at break",
        Some(Additional::Member("wrong holders at gap")),
    );
}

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
fn a_waiting_result_survives_the_retirements_of_arm_locals() {
    const CASE: &str = "116/after_the_supply";
    with_compiler(CASE, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let mut intervals = vec![];
        for r in &records {
            let m = Member::derive(tcx, &file, &Grid::new(&file), r).unwrap();
            for v in m.visits {
                for (i, e) in v.events.iter().enumerate() {
                    let (Action::Write {
                        input: history::Input::From(k),
                        ..
                    }
                    | Action::Store {
                        input: history::Input::From(k),
                        ..
                    }) = e.action
                    else {
                        continue;
                    };
                    if matches!(v.events[k].action, Action::Save { .. }) {
                        assert!(v.events[k + 1..i]
                            .iter()
                            .all(|x| matches!(x.action, Action::Retire { .. })));
                        intervals.push(i - k - 1);
                    }
                }
            }
        }
        intervals.sort();
        assert_eq!(intervals, [0, 0, 1, 2]);
    });
    // The row of the store is unchanged. Substituting a constant
    // loses the actual selected operand even on the literal arm.
    refused(
        CASE,
        "assign",
        |_, h| {
            let save = h
                .events
                .iter()
                .position(|e| matches!(e.action, Action::Save { .. }))
                .unwrap();
            let store = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Write { input, .. } if *input == history::Input::From(save) => {
                        Some(input)
                    }
                    _ => None,
                })
                .unwrap();
            *store = history::Input::Constant;
            None
        },
        "wrong assignment supplier",
    );
    refused(
        CASE,
        "through",
        |v, h| {
            if v == 0 {
                let i = h
                    .events
                    .iter()
                    .position(|e| matches!(e.action, Action::Retire { .. }))
                    .unwrap();
                h.events.swap(i, i + 1);
            }
            None
        },
        "wrong operation or order at close",
    );
}

#[test]
fn the_return_place_has_a_supplier_even_when_owners_die_afterwards() {
    const CASE: &str = "116/return_then_drop";
    with_compiler(CASE, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let mut visits = 0;
        for r in &records {
            let m = Member::derive(tcx, &file, &Grid::new(&file), r).unwrap();
            for v in m.visits {
                let ret = v
                    .events
                    .iter()
                    .position(|e| matches!(e.action, Action::Return { .. }))
                    .unwrap();
                assert!(v.events[ret + 1..]
                    .iter()
                    .any(|e| matches!(e.action, Action::Drop { .. })));
                visits += 1;
            }
        }
        assert_eq!(visits, 8);
    });
    refused_at(
        CASE,
        "either",
        |_, h| {
            let k = h
                .events
                .iter()
                .position(|e| matches!(e.action, Action::Read { .. }))
                .unwrap();
            let out = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Return { input } => Some(input),
                    _ => None,
                })
                .unwrap();
            assert_ne!(*out, history::Input::From(k));
            *out = history::Input::From(k);
            None
        },
        "wrong receiver of chosen reference",
        Some(Additional::Member("wrong supplier of returned reference")),
    );
    refused(
        CASE,
        "maybe",
        |_, h| {
            let n = h.events.len();
            assert!(h.events[n - 2..]
                .iter()
                .all(|e| matches!(e.action, Action::Drop { .. })));
            h.events.swap(n - 2, n - 1);
            None
        },
        "wrong operation or order at close",
    );
}

#[test]
fn the_return_instruction_and_the_exit_are_two_different_dates() {
    with_compiler("116/return_then_drop", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        // Use a literal so that a read of a named operand cannot
        // already disprove the proposed date.
        let r = records.iter_mut().find(|r| r.name == "check").unwrap();
        let Ok(f) = &r.written else { panic!() };
        let paths = r.proof.as_mut().unwrap().as_mut().unwrap();
        let future = witnesses::Continuations::collect(paths.iter().map(|p| &p.value)).unwrap();
        let p = paths.values_mut().next().unwrap();
        witnesses::verify(&file, f, p, &future).unwrap();
        let d = &mut p.loans.instructions;
        let exit = d.path.len();
        let pos = d.pointers.iter().position(|p| p.local == 0).unwrap();
        assert!(d.pointers[pos].defined + 1 < exit);
        d.pointers[pos].defined += 1;
        let e = witnesses::verify(&file, f, p, &future).unwrap_err();
        assert!(
            format!("{e:#}").contains("missing reference operation"),
            "{e:#}"
        );

        // Agree on an earlier last use in both the table of uses
        // and the pointer summary. The caller still needs the value.
        let d = &mut p.loans.instructions;
        d.pointers[pos].defined -= 1;
        assert_eq!(d.uses[&0], [exit]);
        d.uses.get_mut(&0).unwrap()[0] = exit - 1;
        d.pointers[pos].used = Some(exit - 1);
        let e = witnesses::verify(&file, f, p, &future).unwrap_err();
        assert!(
            format!("{e:#}").contains("wrong lifetime of the return place"),
            "{e:#}"
        );
    });
}

#[test]
fn a_read_conflict_needs_its_instruction_on_every_visit() {
    for (file, expected) in [
        ("117/which_variant", 6),
        ("117/reading_twice", 10),
        ("117/test_inputs", 9),
    ] {
        with_compiler(file, move |tcx, mut input| {
            let mut records = read(tcx, &mut input);
            evidence(tcx, &input, &mut records, Trace::Page);
            publish(tcx, &input, &records, page::render(&input, &records)).unwrap();
            let mut count = 0;
            for record in &mut records {
                let paths = record.proof.as_mut().unwrap().as_mut().unwrap();
                let proof = |paths: &crate::steps::Paths<crate::steps::replay::Proof>| {
                    witnesses::compiler_edges(tcx, record.def, paths)
                };
                proof(paths).unwrap();
                let visits = paths.iter().len();
                for v in 0..visits {
                    let p = paths.values_mut().nth(v).unwrap();
                    let Some(k) =
                        p.observed
                            .shared
                            .references
                            .values()
                            .find_map(|r| match r.lost {
                                Some(history::Loss::Read(k)) => Some(k),
                                _ => None,
                            })
                    else {
                        continue;
                    };
                    let d = &mut p.loans.instructions;
                    let at = d.points[k];
                    // A second test can have the same owner,
                    // receipt and a genuine invalidation of its own.
                    let mut wrong = vec![at - 1];
                    if let history::Action::Read {
                        source,
                        mode: history::Mode::Discriminant,
                        ..
                    } = p.observed.events[k].action
                    {
                        wrong.push(at + 1); // switch on the private tag
                        if let Some(i) = (k + 1..p.observed.events.len()).find(|&i| {
                            matches!(p.observed.events[i].action,
                                Action::Read { source: other, mode: history::Mode::Discriminant, .. }
                                if source.slot == other.slot)
                        }) {
                            wrong.push(d.points[i]);
                        }
                    }
                    for date in wrong {
                        paths.values_mut().nth(v).unwrap().loans.instructions.points[k] = date;
                        assert!(
                            format!("{:#}", proof(paths).unwrap_err())
                                .contains("wrong first compiler conflict at read"),
                            "{}",
                            record.name
                        );
                    }
                    paths.values_mut().nth(v).unwrap().loans.instructions.points[k] = at;
                    count += 1;
                }
                proof(paths).unwrap();
            }
            assert_eq!(count, expected, "{file}");
        });
    }
}

#[test]
fn every_column_touched_by_the_test_has_room_before_the_split() {
    with_compiler("117/before_the_split", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        let doc = Document::parse(&page.timeline_panel).unwrap();
        assert_eq!(records.len(), 5);
        for record in &records {
            let visits = record.values.as_ref().unwrap().as_ref().unwrap();
            let test = visits
                .iter()
                .next()
                .unwrap()
                .value
                .turns
                .last()
                .unwrap()
                .fork
                .test;
            let choice = test.start.to_string();
            let row = test.last.to_string();
            let center = |kind: &str, name: &str, key: &str, id: &str| {
                doc.descendants()
                    .find(|m| {
                        m.attribute("data-rv-kind") == Some(kind)
                            && m.attribute("data-rv-label") == Some(name)
                            && m.attribute(key) == Some(id)
                    })
                    .unwrap()
                    .descendants()
                    .find_map(|n| n.attribute("cy"))
                    .unwrap()
                    .parse::<i32>()
                    .unwrap()
            };
            let dot = center("dot", "a", "data-rv-line", &row);
            let ring = center("fork", "p", "data-rv-choice", &choice);
            if record.name == "together" {
                // Disjoint columns can still share a track.
                assert_eq!(ring, dot);
            } else {
                assert!(ring > dot, "{} has no room for the loss", record.name);
            }
        }
        // Keep the two histories, the loss explanation and both
        // rings. Shorten just the intervening stroke by one pixel.
        let line = doc
            .descendants()
            .find(|m| {
                m.attribute("data-rv-kind") == Some("connector")
                    && m.attribute("data-rv-line") == Some("5")
                    && m.attribute("data-rv-label") == Some("p")
            })
            .unwrap();
        let range = line.range();
        let points = line
            .first_element_child()
            .unwrap()
            .attribute("points")
            .unwrap();
        let y = points.rsplit_once(',').unwrap().1.parse::<i32>().unwrap();
        let mut changed = page::render(&file, &records);
        let old = &page.timeline_panel[range.clone()];
        let short = old.replace(&format!(",{y}\""), &format!(",{}\"", y - 1));
        assert_ne!(old, short);
        changed.timeline_panel.replace_range(range, &short);
        publish(tcx, &file, &records, page).unwrap();
        let error = publish(tcx, &file, &records, changed).unwrap_err();
        assert!(
            format!("{error:#}").contains("unexpected line on column"),
            "{error:#}"
        );
    });
}

#[test]
fn a_second_test_cannot_explain_the_first_loss() {
    use history::{Loss, Mode};
    refused_at(
        "117/reading_twice",
        "first_read",
        |_, h| {
            let r = h.shared.references.values_mut().next().unwrap();
            let Some(Loss::Read(first)) = r.lost else {
                panic!()
            };
            if let Some(later) = h
                .events
                .iter()
                .rposition(|e| {
                    matches!(
                        e.action,
                        Action::Read {
                            mode: Mode::Discriminant,
                            ..
                        }
                    )
                })
                .filter(|&i| i > first)
            {
                assert_eq!(r.conflicts.len(), 1);
                r.conflicts[0].1 = Loss::Read(later);
                r.lost = Some(Loss::Read(later));
            }
            None
        },
        "wrong reference or first obstacle",
        Some(Additional::Member("wrong conflicts")),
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
        let m = Member::derive(tcx, &file, &Grid::new(&file), record).unwrap();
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
        let m = Member::derive(tcx, &file, &Grid::new(&file), record).unwrap();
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
                                from: None,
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

fn check_occurrences(path: &'static str, cases: &'static [(&str, &str, &str)]) {
    with_compiler(path, move |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let render = || page::render(&file, &records);
        publish(tcx, &file, &records, render()).unwrap();
        for &(expression, name, role) in cases {
            let size = name.len();
            assert!(expression.starts_with(name));
            assert!(file.text.contains(expression));
            for (at, _) in file.text.match_indices(expression) {
                let key =
                    |len: usize, op: &str| format!("At&quot;:[{at},{},&quot;{op}&quot;]", at + len);
                let value = key(expression.len(), role);
                let operand = key(size, "Read");
                assert!(render().timeline_panel.contains(&operand));
                // All four replacements parse. Having the right links
                // or the right starting byte cannot pay for either event.
                for (before, after) in [
                    (&value, operand.clone()),
                    (&value, key(size, role)),
                    (&value, key(expression.len(), "Read")),
                    (&operand, value.clone()),
                ] {
                    let mut p = render();
                    assert!(p.timeline_panel.contains(before));
                    p.timeline_panel = p.timeline_panel.replace(before, &after);
                    Document::parse(&p.timeline_panel).unwrap();
                    assert!(publish(tcx, &file, &records, p).is_err());
                }
            }
        }
    });
}

#[test]
fn the_result_cannot_use_the_first_operands_key() {
    check_occurrences(
        "57/first_operand",
        &[
            ("s.len() < 8", "s", "Return"),
            ("s.len() + 1", "s", "Save"),
            ("s.len() + 2", "s", "Write"),
        ],
    );
}

#[test]
fn the_receiver_and_the_delivered_call_have_different_evidence() {
    check_occurrences(
        "115/receiver",
        &[
            ("text.len()", "text", "Save"),
            ("word.len()", "word", "Save"),
            ("piece\n            .len()", "piece", "Save"),
        ],
    );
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
        let m = Member::derive(tcx, &file, &Grid::new(&file), record).unwrap();
        let b = &m.f.bindings[1];
        let facts = premises(&m, 1, 10);
        let Claim::AtBreak(_, rights) = *facts[0] else {
            panic!()
        };
        let check = |claim: &Claim| {
            contract::check_conclusion(
                b,
                claim,
                &facts,
                &contract::JointEvidence {
                    arrivals: 3,
                    moved: 1,
                    ..Default::default()
                },
            )
        };
        let summary = |winner, on, vacant| {
            Claim::AtBreak(
                Line::Joined(
                    Join::Unavailable {
                        name: b.label.clone(),
                        moves: crate::steps::words::Movement {
                            earlier: false,
                            lines: vec![7],
                            occurred: crate::steps::words::Coverage { arrivals: 3, on },
                            vacant,
                        },
                        empty: false,
                    },
                    winner,
                ),
                rights,
            )
        };
        let actual = Some(("draft".into(), "draft₂".into()));
        check(&summary(actual.clone(), 1, 1)).unwrap();
        for claim in [
            summary(None, 1, 1),
            summary(Some(("draft".into(), "draft₁".into())), 1, 1),
            summary(actual.clone(), 3, 3),
            summary(actual, 3, 1),
        ] {
            speech::check(&claim, &claim.say()).unwrap();
            assert!(check(&claim).is_err());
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
fn check_the_source_of_a_slice_before_its_destination() {
    refused(
        "95/say_name",
        "x",
        |_, h| {
            if h.turns[0].arm == 0 {
                let k = h.shared.slices.pop_first().unwrap();
                assert!(matches!(h.events[k].action, Action::Read { .. }));
                assert!(matches!(h.events[k + 1].action, Action::Save { .. }));
                assert!(h.shared.slices.insert(k + 1));
            }
            None
        },
        "wrong slice adjustments",
    );
    refused(
        "95/say_word",
        "choose",
        |_, h| {
            if h.turns[0].arm == 0 {
                let k = h.shared.slices.pop_first().unwrap();
                assert!(matches!(h.events[k].action, Action::Call { .. }));
                let input = h.shared.results[&k][0];
                assert!(h.shared.slices.insert(input));
            }
            None
        },
        "wrong slice adjustments",
    );
    refused(
        "95/say_page",
        "choose",
        |_, h| {
            if h.turns[0].arm == 0 {
                let saved = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Save { result, .. } => Some(result),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(*saved, Kind::STR);
                *saved = Kind::Shared(crate::steps::words::Ground::String);
            }
            None
        },
        "wrong receiver of chosen reference",
    );
    refuse_phrases(
        "95/first_word",
        &[
            ("a slice of the String at v[0]", "a reference into v"),
            (
                "to take a slice of v[0] for say",
                "to take a slice of v for say",
            ),
        ],
    );
    refuse_phrases(
        "95/say_word",
        &[(
            "A slice of the String at v[0] is passed",
            "An immutable reference to v[0] is passed",
        )],
    );
}

#[test]
fn converting_the_tail_preserves_the_block_boundary_and_exact_supplier() {
    refused(
        "86/the_last_line",
        "print",
        |_, h| {
            if h.turns[0].arm == 1 {
                let close = h.closes.iter_mut().find(|c| c.block.last == 14).unwrap();
                assert_eq!(close.cut, 12);
                close.cut += 1;
            }
            None
        },
        "wrong block close",
    );
    refused(
        "86/label_or_none",
        "two_flags",
        |_, h| {
            if h.turns.len() == 2 && h.turns[1].arm == 0 {
                assert!(h.shared.slices.remove(&6));
            }
            None
        },
        "wrong slice adjustments",
    );
    refused(
        "86/saved_text",
        "read",
        |_, h| {
            if h.turns[0].arm == 1 {
                let (&call, issues) = h.shared.results.iter().next().unwrap();
                assert!(h.shared.slices.remove(&call));
                assert!(h.shared.slices.insert(issues[0]));
            }
            None
        },
        "wrong slice adjustments",
    );
}

#[test]
fn replacing_group_boundaries_changes_the_claim() {
    refuse_phrases(
        "85/which_names",
        &[
            ("either name and nick, or title", "name and nick or title"),
            (
                "either name and nick, or title",
                "either name, or nick and title",
            ),
            (
                "would keep either name and nick, or title",
                "would keep name and nick",
            ),
        ],
    );
    refuse_phrases(
        "85/three_titles",
        &[
            ("either a, or b and c, or d", "either a, b and c, or d"),
            ("either a, or b and c, or d", "either a, or b, or c, or d"),
            (
                "other borrowed and also keeps",
                "other borrowed or also keeps",
            ),
        ],
    );
    refuse_phrases(
        "85/lost_inputs",
        &[
            ("on L12, and a may have", "on L12. a may have"),
            ("on L12, and a may have", "on L12, and a has"),
            ("on L12, and a may have", "on L12, or a may have"),
        ],
    );
    refuse_phrases(
        "85/printed_or_blank",
        &[
            ("title borrowed on some paths.", "title borrowed."),
            (
                "might also keep heading borrowed",
                "also keep heading borrowed",
            ),
        ],
    );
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
fn a_key_or_bound_uses_the_tail_of_its_own_block() {
    use history::Input;
    const INPUT: &str = "wrong call or operand producer";
    for (file, name, index) in [
        ("99/last_index", "variable", 1),
        ("99/last_bound", "prefix", 2),
    ] {
        refused_at(
            file,
            name,
            move |_, h| {
                // Both reads of i are after the receiver and in the
                // same braces. The earlier read belongs to let j.
                let Action::Call { args, .. } = &mut h.events[7].action else {
                    unreachable!()
                };
                assert_eq!(args[index], Input::From(5));
                args[index] = Input::From(3);
                None
            },
            INPUT,
            Some(Additional::Listing("wrong index source")),
        );
    }
    refused_at(
        "99/last_index",
        "variable",
        |_, h| {
            let Action::Call { args, .. } = &mut h.events[7].action else {
                unreachable!()
            };
            args[1] = Input::Constant;
            None
        },
        INPUT,
        Some(Additional::Listing("expected literal index")),
    );
    refused_at(
        "99/last_bound",
        "empty",
        |_, h| {
            let Action::Call { args, .. } = &mut h.events[6].action else {
                unreachable!()
            };
            args.swap(1, 2);
            None
        },
        INPUT,
        Some(Additional::Listing("wrong index source")),
    );
}

#[test]
fn the_key_is_evaluated_while_the_original_receiver_is_pending() {
    with_compiler("99/same_receiver", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        let [replaced, shadow] = page.inventory.as_slice() else {
            unreachable!()
        };
        assert_eq!(replaced.notice, Some(Notice::ReassignedReference));
        assert!(!replaced.drawn);
        assert!(shadow.drawn && shadow.notice.is_none());
        publish(tcx, &file, &records, page).unwrap();
    });
}

#[test]
fn numbering_cannot_trust_the_proposed_method_set() {
    with_compiler("106/method_inputs", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        for name in ["methods", "at_return", "one_argument", "choose"] {
            let i = records.iter().position(|r| r.name == name).unwrap();
            let dots = std::mem::take(&mut records[i].written.as_mut().ok().unwrap().dot_calls);
            assert!(!dots.is_empty());
            let altered = page::render(&file, &records);
            let error = publish(tcx, &file, &records, altered).unwrap_err();
            assert_eq!(error.to_string(), "timeline panel", "{name}: {error:#}");
            records[i].written.as_mut().ok().unwrap().dot_calls = dots;
        }
    });
}

#[test]
fn a_direct_end_follows_its_argument_even_when_the_other_owner_varies() {
    for (file, name) in [("97/choice_first", "first"), ("97/choice_last", "last")] {
        refused(
            file,
            name,
            |visit, h| {
                if visit == 0 {
                    // Both borrows of a end at the same call. Leave both
                    // issues and their date alone, exchange the suppliers.
                    let [a, b] = h.shared.ends.as_mut_slice() else {
                        unreachable!()
                    };
                    assert_ne!(a.point, b.point);
                    std::mem::swap(&mut a.point, &mut b.point);
                }
                None
            },
            "wrong last demand",
        );
    }
    refuse_phrases(
        "97/choice_first",
        &[
            ("used for argument 1", "used for argument 2"),
            ("for argument 1 until", "for argument 2 until"),
            ("[[6,34,35]]", "[[6,16,17]]"),
        ],
    );
    refuse_phrases(
        "97/choice_last",
        &[
            ("used for argument 2", "used for argument 1"),
            ("for argument 2 until", "for argument 1 until"),
            ("[[6,9,10]]", "[[6,20,21]]"),
        ],
    );
}

#[test]
fn only_a_required_input_ends_because_a_result_is_unused() {
    refused(
        "98/first_input",
        "read",
        |visit, h| {
            if visit == 1 {
                // Both saved inputs keep a borrowed until return. Only
                // the one selected for x can supply the returned address.
                let issues = h.shared.results.get_mut(&15).unwrap();
                assert_eq!(&issues[..], &[5]);
                issues[0] = 2;
            }
            None
        },
        "wrong issues required by a result",
    );
    refused(
        "98/first_input",
        "read",
        |visit, h| {
            if visit == 0 {
                // Changing the required position leaves the issue set
                // unchanged on this visit. The signature still rules it out.
                let Action::Call { requires, .. } = &mut h.events[15].action else {
                    unreachable!()
                };
                assert_eq!(requires[0].position, 0);
                requires[0].position = 1;
            }
            None
        },
        "wrong required input, occurrence",
    );
    refused(
        "98/unused_view",
        "part",
        |_, h| {
            // A parent of an indirect input is kept until return too.
            let issues = h.shared.results.get_mut(&6).unwrap();
            assert_eq!(&issues[..], &[4]);
            issues[0] = 1;
            None
        },
        "wrong issues required by a result",
    );
    refused(
        "98/unused_view",
        "whole",
        |_, h| {
            let Action::Call { result, .. } = &mut h.events[3].action else {
                unreachable!()
            };
            assert!(result.is_mutable_reference());
            *result = Kind::Shared(crate::steps::words::Ground::String);
            None
        },
        "wrong contents delivered by call",
    );
    refuse_phrases(
        "98/first_input",
        &[
            (
                "first has returned, so",
                "The result of first isn’t used, so",
            ),
            (
                "The result of first isn’t used, so",
                "first has returned, so",
            ),
            ("used for argument 2", "used for argument 1"),
            ("[[11,10,11]]", "[[11,13,14]]"),
        ],
    );
    refuse_phrases(
        "98/unused_view",
        &[
            ("The result of trim isn’t used, so", "trim has returned, so"),
            ("trim has returned, so", "The result of trim isn’t used, so"),
            (
                "immutable borrow of what p points to ends",
                "immutable borrow of p ends",
            ),
            (
                "this mutable borrow of a ends",
                "this immutable borrow of a ends",
            ),
            (
                "The mutable reference that identity",
                "The immutable reference that identity",
            ),
        ],
    );
}

#[test]
fn the_selected_body_names_its_own_supply() {
    refuse_phrases(
        "100/which_word",
        &[
            ("The if block supplies", "This arm supplies"),
            ("The else branch supplies", "The if block supplies"),
            (
                "a string literal of type &amp;str to push_str",
                "a String to push_str",
            ),
            ("[[4,22,27]]", "[[4,37,41]]"),
        ],
    );
    refuse_phrases(
        "100/nested_number",
        &[
            ("The if block supplies", "The else branch supplies"),
            ("The else branch supplies", "This arm supplies"),
            ("This arm supplies", "The if block supplies"),
        ],
    );
    refuse_phrases(
        "29/replace_number",
        &[
            ("The if block supplies an i32", "This arm supplies an i32"),
            ("This arm supplies an i8", "The else branch supplies an i8"),
        ],
    );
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
fn one_result_can_need_two_inputs_from_the_same_column() {
    refuse_phrases(
        "77/one_or_two",
        &[
            // Exchange the arm links everywhere, keeping every highlight.
            ("[1,2,3,1,4,3]", "[1,4,3,1,2,3]"),
            // A different input on the same row needs its own end.
            ("[188,240,1]", "[192,240,1]"),
            ("of a on L9 or L11 ends here.", "of a on L9 ends here."),
        ],
    );
    refuse_phrases(
        "77/swapped_titles",
        &[
            ("[1,2,3,1,4,3]", "[1,2,3,1,2,3]"),
            ("[181,230,1]", "[177,230,1]"),
        ],
    );
    refuse_phrases(
        "77/incoming_number",
        &[
            ("[1,2,3,4,1,2,4]", "[1,2,4,1,2,3,4]"),
            ("[346,424,1]", "[346,424,2]"),
            (
                "see has returned, so this immutable borrow of n",
                "pass has returned, so this immutable borrow of n",
            ),
        ],
    );
}

#[test]
fn a_store_uses_the_address_after_evaluating_the_right_operand() {
    refused(
        "78/which_target",
        "write",
        |_, h| {
            if h.turns[0].arm == 0 {
                let first = h
                    .events
                    .iter()
                    .position(|e| matches!(e.action, Action::Write { .. }))
                    .unwrap();
                let receipt = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Store { receipt, .. } => Some(receipt),
                        _ => None,
                    })
                    .unwrap();
                assert!(*receipt > first);
                *receipt = first;
            }
            None
        },
        "wrong reaching receipt",
    );
    refused(
        "78/replace_title",
        "replace_here",
        |_, h| {
            // The moved string supplies the choice. The store
            // must then receive that choice's saved result.
            let mut saved = None;
            for event in &mut h.events {
                use crate::steps::history::Input;
                match &mut event.action {
                    Action::Save {
                        input: Input::From(k),
                        ..
                    } => saved = Some(*k),
                    Action::Store { input, .. } => *input = Input::From(saved.unwrap()),
                    _ => {}
                }
            }
            None
        },
        "wrong assignment supplier",
    );
    refuse_phrases(
        "78/which_target",
        &[
            ("writes through p", "changes p"),
            ("what p points to (a or b)", "a through p"),
        ],
    );
    refuse_phrases(
        "78/replace_title",
        &[
            (
                "The old value of title is dropped. Then",
                "Before the old value is dropped,",
            ),
            (
                "the result of the match expression moves into title",
                "left moves into title",
            ),
        ],
    );
}

#[test]
fn the_reservation_counts_readers_before_the_test() {
    // Each visit sees both names when push reserves c, even though
    // the argument on that visit will read only one of them. The
    // two names can carry either one loan or two distinct loans.
    for function in ["copied", "two"] {
        refused_at(
            "111/push_after_choice",
            function,
            |v, h| {
                let earlier = h.shared.at_reservation.values_mut().next().unwrap();
                assert_eq!(earlier.len(), 2);
                earlier.remove(1 - v);
                None
            },
            "incomplete group of readers at reservation",
            Some(Additional::Member(
                "incomplete group of readers at reservation",
            )),
        );
    }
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
            let m = Member::derive(tcx, &file, &Grid::new(&file), record).unwrap();
            let slot = |name: &str| m.f.bindings.iter().position(|v| v.label == name).unwrap();
            let facts = premises(&m, slot("a"), line);
            let Claim::AtBreak(_, rights) = *facts[0] else {
                panic!()
            };
            let keeper = |name: &str| Keeper {
                by: KeptBy::Name(slot(name)),
                name: name.into(),
                need: Need::Address,
                from: None,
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
                "a may have been borrowed immutably on L24, or b may have been",
                "a and b were",
            ),
            ("left or right stays borrowed", "left stays borrowed"),
            ("reference to red or blue.", "reference to blue or red."),
        ],
    );
}

#[test]
fn returned_addresses_keep_the_root_and_private_adjustment_on_their_own_visit() {
    refused(
        "79/after_slot",
        "mixed",
        |v, h| {
            if v == 1 {
                let users = h
                    .shared
                    .at_retirement
                    .get_mut(&18)
                    .unwrap()
                    .remove(&5)
                    .unwrap();
                assert!(matches!(
                    &users[..],
                    [
                        history::Holder::Named { slot: 3, .. },
                        history::Holder::Lifetime { slot: 4, .. }
                    ]
                ));
            }
            None
        },
        "wrong demands at storage death",
    );
    refused(
        "79/after_slot",
        "change",
        |v, h| {
            if v == 1 {
                let link = &mut h.shared.forwarded.get_mut(&8).unwrap()[0];
                assert_eq!(link.cut, 9);
                link.cut += 1;
            } else {
                assert!(!h.shared.forwarded.contains_key(&8));
            }
            None
        },
        "wrong or missing final reborrow",
    );
}

#[test]
fn joint_names_distinguish_a_required_input_from_a_possible_address() {
    refuse_phrases(
        "79/after_slot",
        &[
            ("a stays borrowed for x and y.", "a stays borrowed for x."),
            (
                "using p may keep b borrowed mutably",
                "using p keeps b borrowed mutably",
            ),
            (
                "reborrow of the reference that slot returned, or an immutable reference to b",
                "reborrow of the reference that keep returned, or an immutable reference to b",
            ),
        ],
    );
    refuse_phrases(
        "79/keeping_both",
        &[
            ("for r and s (from keep)", "for r (from keep) and s"),
            ("by s (from keep)", "by s (from r)"),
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
fn a_saved_literal_has_a_source_even_when_the_arm_has_no_read() {
    refused(
        "96/say_number",
        "x",
        |_, h| {
            let t = &mut h.turns[0];
            if t.arm == 0 {
                assert!(matches!(
                    h.events[t.end].action,
                    Action::Save {
                        input: history::Input::Constant,
                        ..
                    }
                ));
                t.end += 1;
            }
            None
        },
        "wrong dispatch, selected body or control cut",
    );
    refused(
        "96/say_number",
        "braced",
        |_, h| {
            let t = &mut h.turns[0];
            if t.arm == 0 {
                assert!(matches!(
                    h.events[t.end - 1].action,
                    Action::Save {
                        input: history::Input::Constant,
                        ..
                    }
                ));
                t.end -= 1;
            }
            None
        },
        "wrong dispatch, selected body or control cut",
    );
    refused(
        "96/say_part",
        "part",
        |_, h| {
            let t = &h.turns[0];
            if t.arm == 0 {
                let save = &mut h.events[t.end];
                assert_ne!(save.row, t.fork.join);
                save.row = t.fork.join;
            }
            None
        },
        "wrong deferred installation",
    );
    refused(
        "96/add_name",
        "append",
        |_, h| {
            let t = &h.turns[0];
            if t.arm == 0 {
                let save = &mut h.events[t.end];
                save.arm_value = t.fork.arms[1].body;
            }
            None
        },
        "wrong receiver of chosen reference",
    );
}

#[test]
fn an_address_argument_keeps_its_saved_value_and_its_actual_supplier() {
    use history::Input;

    refused(
        "83/read_a_number",
        "again",
        |_, h| {
            // The two literals have the same text on the same line.
            // Even replacing the right one by its own block is wrong.
            let turn = &h.turns[0];
            let saved = h
                .events
                .iter_mut()
                .find(|e| matches!(e.action, Action::Save { .. }))
                .unwrap();
            saved.arm_value = turn.fork.arms[turn.arm].body;
            None
        },
        "wrong selected tail",
    );

    refused(
        "83/read_a_page",
        "read",
        |_, h| {
            // Keep the very same address at the call but bypass
            // the receipt that ties it to the selected argument.
            let (i, k) = h
                .events
                .iter()
                .enumerate()
                .find_map(|(i, e)| match e.action {
                    Action::Save {
                        input: Input::From(k),
                        ..
                    } => Some((i, k)),
                    _ => None,
                })
                .unwrap();
            let args = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    Action::Call { args, .. } if args.first() == Some(&Input::From(i)) => {
                        Some(args)
                    }
                    _ => None,
                })
                .unwrap();
            args[0] = Input::From(k);
            None
        },
        "wrong call or operand producer",
    );

    refused(
        "83/give_a_point",
        "play",
        |_, h| {
            let turn = &h.turns[0];
            let receipt = &mut h.events[turn.end];
            assert!(matches!(receipt.action, Action::Save { .. }));
            // The last reborrow belongs to the whole if. Giving it
            // the row of the supplying name would move it into one arm.
            receipt.row = receipt.arm_value.unwrap().last;
            None
        },
        "wrong deferred installation",
    );
}

#[test]
fn an_argument_can_wait_for_the_second_choice_only_until_this_call() {
    refused(
        "84/add_a_word",
        "add",
        |visit, h| {
            if visit == 0 {
                // Move the reservation's last use to the inner len call.
                let len = h.shared.arguments[&4].call;
                h.shared.arguments.get_mut(&2).unwrap().call = len;
            }
            None
        },
        "wrong held operands",
    );
    refused(
        "84/add_a_word",
        "add",
        |_, h| {
            let g = h
                .gaps
                .iter_mut()
                .find(|g| g.first == 5 || g.first == 9)
                .unwrap();
            let note = &mut g.slots[0];
            assert!(note.read && !note.exclusive);
            note.exclusive = true;
            None
        },
        "wrong permissions at break",
    );
    refused(
        "84/two_pages",
        "open",
        |_, h| {
            // Even when both arguments borrow the same page, each
            // requires its own occurrence, selected on this visit.
            if h.turns[0].arm != h.turns[1].arm {
                let Action::Call { args, .. } = &mut h.events[11].action else {
                    unreachable!()
                };
                args.swap(0, 1);
            }
            None
        },
        "wrong call or operand producer",
    );
}

#[test]
fn the_update_reads_the_target_after_the_selected_arm() {
    refused(
        "80/new_total",
        "start_again",
        |_, h| {
            if h.turns[0].arm == 0 {
                let past = h
                    .events
                    .iter()
                    .position(|e| matches!(e.action, Action::Enter { slot: 0 }))
                    .unwrap();
                let read = h
                    .events
                    .iter_mut()
                    .find_map(|e| match &mut e.action {
                        Action::Read {
                            mode: history::Mode::Update,
                            receipt,
                            ..
                        } => Some(receipt),
                        _ => None,
                    })
                    .unwrap();
                assert!(*read > past);
                *read = past;
            }
            None
        },
        "wrong reaching receipt",
    );
    refused(
        "80/change_pencil",
        "write",
        |_, h| {
            if h.turns[0].arm == 0 {
                let old = h
                    .events
                    .iter()
                    .position(|e| matches!(e.action, Action::Write { .. }))
                    .unwrap();
                for event in &mut h.events {
                    if let Action::Load {
                        receipt,
                        implicit: true,
                        ..
                    }
                    | Action::Store { receipt, .. } = &mut event.action
                    {
                        assert!(*receipt > old);
                        *receipt = old;
                    }
                }
            }
            None
        },
        "wrong reaching receipt",
    );
}

#[test]
fn a_selected_number_supplies_the_second_operand_of_the_written_operation() {
    refused(
        "80/new_total",
        "discount",
        |_, h| {
            for event in &mut h.events {
                if let Action::Compute { args, .. } = &mut event.action {
                    args.swap(0, 1);
                }
            }
            None
        },
        "wrong update operands",
    );
    refused(
        "80/dues",
        "add_fee",
        |_, h| {
            for event in &mut h.events {
                if let Action::Compute { operator, .. } = &mut event.action {
                    *operator = history::Operator::Sub;
                }
            }
            None
        },
        "wrong update operands",
    );
    refused(
        "80/new_total",
        "start_again",
        |_, h| {
            if h.turns[0].arm == 0 {
                let previous = h
                    .events
                    .iter()
                    .find_map(|e| match e.action {
                        Action::Write { rhs, .. } => Some(rhs),
                        _ => None,
                    })
                    .unwrap();
                let saved = h
                    .events
                    .iter_mut()
                    .find(|e| matches!(e.action, Action::Save { .. }))
                    .unwrap();
                assert_ne!(saved.arm_value, Some(previous));
                saved.arm_value = Some(previous);
            }
            None
        },
        "wrong selected tail",
    );
}

#[test]
fn a_result_alternative_names_its_supplier_and_preserves_a_reborrow() {
    refuse_phrases(
        "75/pass_on",
        &[
            (
                "that view returned, or one to b",
                "that show returned, or one to b",
            ),
            (
                "that view returned, or one to b",
                "that view returned, or one to a",
            ),
        ],
    );
    refuse_phrases(
        "79/after_slot",
        &[(
            "an immutable reborrow of the reference that slot returned",
            "the immutable reference that slot returned",
        )],
    );
}

#[test]
fn required_together_is_different_from_either_or() {
    refuse_phrases(
        "89/the_last_point",
        &[(
            "keeps home and away borrowed",
            "keeps home or away borrowed",
        )],
    );
    refuse_phrases(
        "89/overtime",
        &[("home and away stay borrowed", "home stays borrowed")],
    );
    refuse_phrases(
        "89/third_player",
        &[
            (
                "Rust keeps either a and b, or c borrowed",
                "Rust keeps a and b or c borrowed",
            ),
            (
                "Rust keeps either a and b, or c borrowed",
                "Rust keeps either a, or b and c borrowed",
            ),
            ("what lead’s result points to", "a"),
            (
                "the mutable reference that lead returned, or one to c. What p points to",
                "a mutable reference to a or c. What p points to",
            ),
        ],
    );
}

#[test]
fn the_mutable_return_keeps_the_chosen_parameter_and_every_adjustment() {
    refused(
        "88/select_score",
        "select",
        |_, h| {
            let other = 1 - h.turns[0].arm;
            h.events.last_mut().unwrap().arm_value = h.turns[0].fork.arms[other].body;
            None
        },
        "wrong receiver of chosen reference",
    );
    refused(
        "88/higher_score",
        "bigger",
        |_, h| {
            let k = h.shared.returned.unwrap();
            h.shared.forwarded.get_mut(&k).unwrap().pop().unwrap();
            None
        },
        "wrong or missing final reborrow",
    );
    refuse_phrases(
        "88/higher_score",
        &[(
            "Rust reborrows what a points to",
            "Rust reborrows what b points to",
        )],
    );
}

#[test]
fn a_return_has_both_a_supplier_and_a_physical_transfer() {
    // Both suppliers reach the caller through the same join.
    refused(
        "87/pick_text",
        "pick",
        |_, h| {
            assert_eq!(h.turns[0].end + 1, h.events.len());
            h.turns[0].end += 1;
            None
        },
        "wrong dispatch, selected body or control cut",
    );
    refused(
        "87/pick_text",
        "reversed",
        |_, h| {
            if h.turns[0].arm == 0 {
                assert_eq!(h.turns[0].end, h.events.len());
                h.turns[0].end -= 1;
            }
            None
        },
        "wrong dispatch, selected body or control cut",
    );
    refused(
        "87/first_two",
        "nested",
        |_, h| {
            if h.turns.len() == 2 && h.turns[1].arm == 0 {
                h.events.last_mut().unwrap().arm_value = h.turns[1].fork.arms[1].body;
            }
            None
        },
        "wrong receiver of chosen reference",
    );
    refused(
        "87/a_short_label",
        "label",
        |_, h| {
            if h.turns[0].arm == 0 {
                let receipt = h.events.last_mut().unwrap();
                assert_eq!(receipt.row, 6);
                receipt.row = receipt.arm_value.unwrap().first;
            }
            None
        },
        "wrong deferred installation",
    );
}

#[test]
fn an_inside_line_needs_each_action_and_its_own_degree_of_certainty() {
    let both = "b was borrowed mutably on L15, and a may have been borrowed mutably on L13. A borrow needed";
    refuse_phrases("101/after_push", &[
        (both, "b may have been borrowed mutably on L15, and a may have been borrowed mutably on L13. A borrow needed"),
        (both, "b was borrowed mutably on L15, and a was borrowed mutably on L13. A borrow needed"),
        (both, "b was borrowed mutably on L15. A borrow needed"),
        (both, "b was borrowed mutably on L13, and a may have been borrowed mutably on L15. A borrow needed"),
        (". A borrow needed to use r can’t extend this far.", ", so r may no longer be usable."),
    ]);
    refuse_phrases(
        "101/before_print",
        &[
            (
                "on L6, so r may no longer be usable.",
                "on L6. A borrow needed to use r can’t extend this far.",
            ),
            (
                "or was reassigned on L16. A borrow needed",
                "or moved on L16. A borrow needed",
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

#[test]
fn a_move_and_a_refill_have_distinct_witnesses() {
    refuse_phrases(
        "71/after_a_move",
        &[(
            "s moved on L7 and may not have a new value, so",
            "s may have moved on L7, so",
        )],
    );
    // Every common interval in again is a statement break.
    // The call show leaves an intervening stretch in borrowed.
    refuse_phrases(
        "71/another_value",
        &[
            (
                "s moved on L7 and may not have a new value.",
                "s moved on L7. It has no value here.",
            ),
            (
                "s moved on L7 and may not have a new value",
                "s may have moved on L7",
            ),
            (
                "s moved on L19 and may not have a new value",
                "s may have moved on L19",
            ),
            ("s may have moved on L19", "s moved on L19"),
            (
                "s moved on L29 or L33 and may not have a new value",
                "s moved on L29 and may not have a new value",
            ),
            ("s may have moved on L41", "s moved on L41"),
        ],
    );
}

#[test]
fn releases_name_the_first_row_of_the_selected_arm() {
    with_compiler("119/entrance_rows", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let page = page::render(&file, &records);
        let grid = Grid::new(&file);
        let panel = Document::parse(&page.timeline_panel).unwrap();
        // In path order. A nested choice can inherit the same
        // release twice. Keep its enclosing else as the reason.
        for (name, dates, words) in [
            ("braces", &[8][..], "L8 or L11"),
            ("after_else", &[20, 20], "L18 or L20"),
            ("skipped", &[29], "L29 or L32"),
            ("patterns", &[41, 43], "L46 or earlier"),
            ("some", &[54], "L54 or L57"),
            ("no_value", &[66], "L64 or L66"),
            ("compact", &[72], "L72"),
            ("grouped", &[81], "L81 or L84"),
        ] {
            let r = records.iter().find(|r| r.name == name).unwrap();
            let mut rows = Vec::new();
            for path in r.values.as_ref().unwrap().as_ref().unwrap().iter() {
                let h = &path.value;
                for end in &h.shared.ends {
                    let End::Entry { turn, .. } = end.point else {
                        continue;
                    };
                    assert_eq!(h.shared.loans[&end.issue].owner, 0);
                    rows.push(end.row(h));
                    let t = &h.turns[turn];
                    arm_label(&file, &grid, &t.fork, t.arm).unwrap();
                    // Keep every byte and every linked token. Propose
                    // a different date to the text reader alone.
                    let mut wrong = t.fork.clone();
                    if let Some(body) = &mut wrong.arms[t.arm].body {
                        body.first += 1;
                    } else {
                        wrong.test.last -= 1;
                    }
                    let error = arm_label(&file, &grid, &wrong, t.arm).unwrap_err();
                    assert!(
                        error.to_string().contains("wrong row on entry"),
                        "{name}: {error}"
                    );
                }
            }
            assert_eq!(rows, dates, "{name}");
            let want = format!("a is borrowed immutably by r. This borrow ends on {words}.");
            assert_eq!(
                panel
                    .descendants()
                    .filter(|n| n
                        .attribute("data-tooltip-text")
                        .is_some_and(|s| s.starts_with(&want)))
                    .count(),
                1,
                "{name}"
            );
        }
        publish(tcx, &file, &records, page).unwrap();
    });
}
