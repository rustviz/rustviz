//! A result can require a loan that did not supply its current address.
use super::*;
use crate::steps::audit::captions::Fact;
use crate::steps::words::{BorrowDate, Claim};

const SAVED: &str = "84/keeping_the_title";

#[test]
fn the_other_title_is_still_required() {
    // In the first arm the returned value is red. Both calls
    // occurred before the split. The second issue is for blue.
    super::super::paths::refused(
        SAVED,
        "two_names",
        |visit, h| {
            if visit == 0 {
                assert!(h.shared.returned.remove(&8));
            }
            None
        },
        "wrong shared return",
    );
    super::super::paths::refused(
        SAVED,
        "two_names",
        |visit, h| {
            if visit == 0 {
                let last = h.gaps.last_mut().unwrap();
                let due = &mut last.slots[2].demands;
                let i = due.iter().position(|d| d.by == Holder::Result).unwrap();
                assert_eq!(due.remove(i).issue, 8);
            }
            None
        },
        "wrong permissions at break",
    );
}

#[test]
fn an_assignment_changes_the_address_but_preserves_the_demand() {
    reject(
        SAVED,
        "another_name",
        |h| {
            assert!(h.shared.returned.remove(&3));
        },
        "wrong mutable return",
        None,
    );
    reject(
        "84/changing_a_saved_pointer",
        "new_input",
        |h| {
            let release = h.shared.ends.pop().unwrap();
            assert_eq!(release.issue, 4);
            assert!(h.shared.returned.contains(&4));
        },
        "wrong last demand",
        None,
    );
}

#[test]
fn a_result_can_keep_the_root_after_both_names_die() {
    reject(
        SAVED,
        "through_two_names",
        |h| {
            let last = h.shared.at_retirement.get_mut(&13).unwrap();
            assert_eq!(last.remove(&1).unwrap(), [Holder::Result]);
        },
        "wrong demands at storage death",
        None,
    );
    reject(
        SAVED,
        "through_two_names",
        |h| {
            assert!(h.shared.caller_bound.remove(&1));
        },
        "wrong lifetime bound on a replacement",
        None,
    );
}

#[test]
fn a_shared_lifetime_does_not_identify_the_returned_input() {
    reject(
        "84/two_ends",
        "independent",
        |h| {
            assert!(h.shared.returned.insert(3));
        },
        "wrong shared return",
        None,
    );
}

#[test]
fn printing_a_saved_result_does_not_end_its_borrow() {
    sentences::altered(
        SAVED,
        "saved_after_use",
        Fact::Event(1),
        |word| {
            let Claim::CallBorrow {
                result: Some(note), ..
            } = &mut word.claim
            else {
                panic!()
            };
            assert_eq!(note.until, BorrowDate::Return);
            note.until = BorrowDate::End(25);
        },
        "this borrow ends on L25",
        "wrong evidence of a returned loan",
    );
}

#[test]
fn the_only_row_of_a_named_borrow_needs_its_duration() {
    sentences::altered(
        "84/finishing_a_borrow",
        "one_line",
        Fact::Event(1),
        |word| {
            let Claim::Borrow { through_return, .. } = &mut word.claim else {
                panic!()
            };
            assert!(*through_return);
            *through_return = false;
        },
        "name mutably reborrows what p points to.",
        "wrong named borrow",
    );
}
