//! A call's own argument and another input to its result place
//! can need the same loan on adjacent sides of completion.
use super::*;
use history::{Holder, LoanEnd};

#[test]
fn completion_meets_the_immediate_result_place() {
    const CASE: &str = "119/receiving_place";
    refused_at(
        CASE,
        "direct",
        |v, h| {
            if v == 0 {
                assert_eq!(h.shared.results[&12], [9]);
                let end = &mut h.shared.ends[0];
                assert_eq!((end.issue, end.last().unwrap().after), (3, 16));
                assert!(matches!(
                    end.last().unwrap().by,
                    Holder::Lifetime { slot: 4, .. }
                ));
                // Stop at pick, ignoring the other way of filling shown.
                *end = LoanEnd::used(
                    3,
                    11,
                    Holder::Argument {
                        operand: 10,
                        call: 12,
                    },
                );
            }
            None
        },
        "wrong last demand",
        Some(Additional::Member("wrong last use of a loan")),
    );
    for (name, selected) in [("typed", 0), ("reversed", 1)] {
        refused_at(
            CASE,
            name,
            move |v, h| {
                if v == selected {
                    assert_eq!(h.shared.results[&12], [9]);
                    let end = &mut h.shared.ends[0];
                    assert_eq!((end.issue, end.last().unwrap().after), (3, 11));
                    // Ignore the intervening reborrow and keep title
                    // borrowed all the way through the following print.
                    *end = LoanEnd::used(
                        3,
                        16,
                        Holder::Lifetime {
                            slot: 4,
                            receipt: Some(13),
                            argument: Some((15, 17)),
                        },
                    );
                }
                None
            },
            "wrong last demand",
            Some(Additional::Member("wrong last use of a loan")),
        );
    }
    refused(
        CASE,
        "local",
        |v, h| {
            if v == 0 {
                // A literal has no local issues. Here the receiving
                // temporary still meets t at the return boundary.
                assert!(h.shared.results[&11].is_empty());
                let end = &mut h.shared.ends[0];
                assert_eq!((end.issue, end.last().unwrap().after), (2, 14));
                end.last_mut().after = 10;
            }
            None
        },
        "wrong last demand",
    );
    refuse_phrases(
        CASE,
        &[(
            "By pick’s signature, using shown keeps name borrowed.",
            "By pick’s signature, using shown keeps name and title borrowed.",
        )],
    );
}

#[test]
fn each_move_needs_its_own_private_reborrow() {
    for wrong in [13, 17] {
        refused_at(
            "119/moving_the_result",
            "twice",
            move |v, h| {
                if v == 3 {
                    assert_eq!(h.shared.results[&9], [6, 7]);
                    assert_eq!(h.shared.forwarded[&13][0].cut, 14);
                    assert_eq!(h.shared.forwarded[&17][0].cut, 18);
                    // Keep the same address and both public loans.
                    // File a private adjustment under the original
                    // call instead of under the move it follows.
                    let moved = h.shared.forwarded.remove(&wrong).unwrap();
                    assert!(h.shared.forwarded.insert(9, moved).is_none());
                }
                None
            },
            "wrong or missing final reborrow",
            None,
        );
    }
}

#[test]
fn a_private_place_can_bridge_two_choices_without_receiving_the_address() {
    const CASE: &str = "119/saved_place";
    refused_at(
        CASE,
        "quiet",
        |visit, h| {
            if visit == 0 {
                assert!(h.shared.arguments.values().all(|a| a.call != 15));
                assert!(matches!(
                    h.events[9].action,
                    Action::Save {
                        input: history::Input::Constant,
                        ..
                    }
                ));
                let end = &mut h.shared.ends[0];
                assert_eq!(
                    *end,
                    LoanEnd::used(
                        3,
                        14,
                        Holder::Temporary {
                            operand: 9,
                            call: 15
                        }
                    )
                );
                // Neither argument received t. The first temporary
                // already owed its lifetime across the second test.
                end.last_mut().by = Holder::Temporary {
                    operand: 11,
                    call: 15,
                };
            }
            None
        },
        "wrong last demand",
        Some(Additional::Member("wrong last use of a loan")),
    );
    for (name, row) in [("quiet", 19), ("earlier", 28)] {
        refused_at(
            CASE,
            name,
            move |visit, h| {
                if visit == 0 {
                    let g = h.gaps.iter_mut().find(|g| g.first == row).unwrap();
                    let demands = &mut g.slots[usize::from(row == 28)].demands;
                    assert_eq!(demands.len(), 1);
                    assert_eq!(demands[0].issue, 3);
                    if row == 19 {
                        assert_eq!(
                            demands[0].by,
                            Holder::Temporary {
                                operand: 9,
                                call: 15
                            }
                        );
                        demands.clear();
                    } else {
                        // The later actual is enough here. No second
                        // occurrence is justified by the private local.
                        assert_eq!(
                            demands[0].by,
                            Holder::Argument {
                                operand: 16,
                                call: 20
                            }
                        );
                        demands.push(history::Demand {
                            issue: 3,
                            by: Holder::Temporary {
                                operand: 15,
                                call: 20,
                            },
                        });
                    }
                }
                None
            },
            "wrong permissions at break",
            Some(Additional::Member("wrong holders at gap")),
        );
    }
    refuse_phrases(
        CASE,
        &[(
            "title is still borrowed immutably for wait.",
            "title is borrowed immutably by wait.",
        )],
    );
}

#[test]
fn an_inner_call_cannot_end_the_outer_loan_or_claim_its_operand() {
    const CASE: &str = "119/inner_arguments";
    refused_at(
        CASE,
        "last",
        |visit, h| {
            if visit == 0 {
                let name = &mut h.shared.ends[0];
                assert_eq!((name.issue, name.last().unwrap().after), (3, 23));
                // The instruction for longest is another completion
                // in the same expression. It never received s.
                name.last_mut().after = 21;
            }
            None
        },
        "wrong last demand",
        Some(Additional::Member("wrong last use of a loan")),
    );
    refused_at(
        CASE,
        "last",
        |visit, h| {
            if visit == 0 {
                let g = h.gaps.iter_mut().find(|g| g.first == 26).unwrap();
                let by = &mut g.slots[0].demands[0].by;
                assert_eq!(
                    *by,
                    Holder::Argument {
                        operand: 13,
                        call: 24
                    }
                );
                *by = Holder::Argument {
                    operand: 13,
                    call: 22,
                };
            }
            None
        },
        "wrong permissions at break",
        Some(Additional::Member("wrong holders at gap")),
    );
}
