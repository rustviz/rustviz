//! Change both histories. The obligations for the published column
//! follow from the saved arguments and the last use of the receipt.
use super::*;

const TITLE: &str = "84/borrowing_a_title";

#[test]
fn a_read_while_preparing_the_call_is_allowed() {
    reject(
        TITLE,
        "later",
        |h| {
            let a = &mut h.gaps[1].slots[0];
            assert!(a.read);
            a.read = false;
            a.through.as_mut().unwrap().read = false;
        },
        "wrong permissions at break",
        None,
    );
}

#[test]
fn a_read_after_the_call_needs_the_input_permission() {
    reject(
        TITLE,
        "the_first_line",
        |h| {
            let a = &mut h.gaps[1].slots[0];
            assert!(!a.read);
            a.read = true;
            a.through.as_mut().unwrap().read = true;
        },
        "wrong permissions at break",
        None,
    );
}

#[test]
fn the_earlier_borrow_of_title_still_matters() {
    reject(
        TITLE,
        "your_title",
        |h| {
            let loan = h.shared.loans.get_mut(&4).unwrap();
            assert_eq!(loan.parents, [1]);
            loan.parents.clear();
        },
        "wrong loan ancestry",
        None,
    );
}

#[test]
fn the_second_call_takes_the_reborrow() {
    reject(
        TITLE,
        "sent_on",
        |h| {
            let heads = h.shared.results.get_mut(&8).unwrap();
            assert_eq!(*heads, [6]);
            heads.push(1);
        },
        "wrong issues required by a result",
        None,
    );
}

#[test]
fn a_reference_cannot_end_at_activation() {
    reject(
        TITLE,
        "returned",
        |h| {
            let end = h
                .shared
                .ends
                .iter_mut()
                .find(|loan| loan.issue == 1)
                .unwrap();
            *end = history::LoanEnd::used(
                1,
                2,
                Holder::Argument {
                    operand: 1,
                    call: 3,
                },
            );
        },
        "wrong last demand",
        None,
    );
}
