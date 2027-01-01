//! Corrupt both readings alike. Look for the particular check that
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
