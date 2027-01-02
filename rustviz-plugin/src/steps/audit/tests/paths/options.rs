//! An address in the graph is no proof of which edge was taken.
use super::*;

#[test]
fn a_different_hit_of_the_same_arm_with_the_same_instructions() {
    refused_at(
        "142/postage",
        "pair",
        |i, h| {
            if i < 2 {
                let trial = h.turns[0].trial.as_mut().unwrap();
                assert_eq!(trial.member, Some(i));
                trial.member = Some(1 - i);
            }
            None
        },
        "wrong dispatch",
        Some(Additional::Listing("wrong comparison sequence")),
    );
}

#[test]
fn a_shared_destination_still_has_two_written_alternatives() {
    refused_at(
        "142/signals",
        "alternatives",
        |_, h| {
            h.turns[0].fork.arms[1].options.swap(0, 1);
            None
        },
        "wrong dispatch",
        Some(Additional::Listing("different option")),
    );
    refused_at(
        "142/signals",
        "order",
        |i, h| {
            if i == 1 {
                h.turns[0].trial.as_mut().unwrap().member = None;
            }
            None
        },
        "wrong dispatch",
        Some(Additional::Listing("wrong member label")),
    );
}

#[test]
fn an_eliminated_switch_is_still_needed_for_loan_dates() {
    refused_at(
        "142/folds",
        "ending",
        |i, h| {
            if i == 3 {
                let t = h.turns[0].trial.as_mut().unwrap();
                assert_eq!(t.tests.len(), 3);
                t.tests.pop();
            }
            None
        },
        "wrong dispatch",
        Some(Additional::Listing("missing lower bound")),
    );
}

#[test]
fn the_other_possible_tag_can_have_a_different_bill() {
    refused(
        "142/outstanding",
        "pending",
        |i, h| {
            if i == 2 {
                let bill = &mut h.parts.ladders.get_mut(&0).unwrap().0;
                assert_eq!(bill.len(), 1);
                bill.insert(1, history::Payment::Fields(vec![]));
            }
            None
        },
        "wrong remainder",
    );
}
