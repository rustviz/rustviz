//! Equal source and replay records still need independent support.
use super::*;
use crate::steps::audit::captions::Fact;
use crate::steps::words::{Claim, ResultForm, ResultUse};

const RETURN: &str = "84/returning_a_title";
const PASS: &str = "84/passing_the_title";

#[test]
fn a_push_and_a_return_use_different_loans_of_the_parameter() {
    reject(
        RETURN,
        "after_push",
        |h| {
            assert!(h.shared.returned.remove(&4));
            h.shared.returned.insert(1);
        },
        "wrong mutable return",
        None,
    );
}

#[test]
fn one_address_can_need_both_parameters() {
    reject(
        RETURN,
        "two_arguments",
        |h| {
            assert_eq!(h.shared.returned.len(), 2);
            assert!(h.shared.returned.remove(&5));
        },
        "wrong mutable return",
        None,
    );
    reject(
        PASS,
        "both_needed",
        |h| {
            assert_eq!(h.shared.results.get_mut(&9).unwrap().pop(), Some(5));
        },
        "wrong issues required by a result",
        None,
    );
}

#[test]
fn a_private_step_between_two_calls_is_required() {
    reject(
        RETURN,
        "borrow_twice",
        |h| {
            assert!(h.shared.forwarded.remove(&3).is_some());
        },
        "wrong or missing final reborrow",
        None,
    );
}

#[test]
fn a_mutable_result_can_be_delivered_immutably() {
    sentences::altered(
        PASS,
        "shared_instead",
        Fact::Event(3),
        |w| {
            let Claim::ReferenceResult { form, .. } = &mut w.claim else {
                panic!()
            };
            assert_eq!(*form, ResultForm::SharedReborrow);
            *form = ResultForm::Mutable;
        },
        "q is assigned the mutable reference that same returns.",
        "wrong kind of returned reference",
    );
    sentences::altered(
        PASS,
        "shared_instead",
        Fact::Event(1),
        |w| {
            let Claim::CallBorrow {
                result: Some(c), ..
            } = &mut w.claim
            else {
                panic!()
            };
            assert_eq!(c.delivery, ResultUse::SharedReborrow);
            c.delivery = ResultUse::Direct;
        },
        "Its result goes to q",
        "wrong conversion of delivered reference",
    );
}
