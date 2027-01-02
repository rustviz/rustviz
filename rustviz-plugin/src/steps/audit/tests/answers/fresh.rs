use super::*;
use crate::steps::{
    audit::captions::Fact,
    words::{BorrowDate, Claim, EndCause},
};

const LESSON: &str = "84/borrowing_a_fresh_title";
const CALL: &str = "both_fresh";

#[test]
fn each_new_title_has_its_own_receipt() {
    reject(
        LESSON,
        CALL,
        |h| {
            assert_eq!(h.shared.results.get_mut(&5).unwrap().remove(0), 1);
        },
        "wrong issues required by a result",
        None,
    );
    reject(
        LESSON,
        CALL,
        |h| {
            let loan = h.shared.loans.get_mut(&1).unwrap();
            assert_eq!(loan.receipt, 0);
            loan.receipt = 2;
        },
        "wrong loan ancestry",
        None,
    );
}

#[test]
fn the_result_keeps_both_titles_borrowed() {
    sentences::altered(
        LESSON,
        CALL,
        Fact::Event(5),
        |word| {
            let Claim::ReferenceResult { owners, .. } = &mut word.claim else {
                panic!()
            };
            assert_eq!(owners.remove(0), "the temporary String");
        },
        "Using it keeps the temporary String₂ borrowed.",
        "missing or wrong result owner",
    );
    reject(
        LESSON,
        CALL,
        |h| {
            h.shared.ends[0] = history::LoanEnd::used(
                1,
                4,
                Holder::Argument {
                    operand: 1,
                    call: 5,
                },
            );
        },
        "wrong last demand",
        None,
    );
}

#[test]
fn the_last_call_returns_each_loan() {
    sentences::altered(
        LESSON,
        CALL,
        Fact::Release(0),
        |word| {
            let Claim::Release { owner, .. } = &mut word.claim else {
                panic!()
            };
            *owner = "the temporary String₂".into();
        },
        "borrow of the temporary String₂ ends here.",
        "wrong release by call",
    );
    sentences::altered(
        LESSON,
        CALL,
        Fact::Release(0),
        |word| {
            let Claim::Release { why, .. } = &mut word.claim else {
                panic!()
            };
            *why = EndCause::Call("hold".into());
        },
        "hold has returned",
        "wrong release by call",
    );
    sentences::altered(
        LESSON,
        CALL,
        Fact::Event(1),
        |word| {
            let Claim::CallBorrow {
                result: Some(result),
                ..
            } = &mut word.claim
            else {
                panic!()
            };
            result.until = BorrowDate::End(201);
        },
        "this borrow ends on L201.",
        "wrong adjustment or date through result",
    );
}
