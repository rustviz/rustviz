//! One address may require more than one permission.
use super::*;

const CALL: &str = "84/giving_an_input";
const BOUND: &str = "84/the_shorter_loan";

#[test]
fn a_mutable_result_can_need_a_shared_input() {
    reject(
        CALL,
        "a_needed_view",
        |h| {
            assert_eq!(h.shared.results.get_mut(&5).unwrap().pop(), Some(3));
        },
        "wrong issues required by a result",
        None,
    );
    reject(
        CALL,
        "a_free_view",
        |h| {
            let needs = h.shared.results.get_mut(&5).unwrap();
            assert_eq!(needs, &[2]);
            needs.push(3);
        },
        "wrong issues required by a result",
        None,
    );
}

#[test]
fn a_used_input_can_have_a_different_lifetime() {
    reject(
        BOUND,
        "later",
        |h| {
            assert!(h.shared.returned.remove(&2));
        },
        "wrong shared return",
        None,
    );
    reject(
        BOUND,
        "two_mutable",
        |h| {
            assert!(h.shared.contributing.get_mut(&5).unwrap().remove(&2));
        },
        "wrong operands contributing to result",
        None,
    );
}

#[test]
fn an_older_shared_loan_stays_attached_through_a_reborrow() {
    reject(
        "84/keeping_both_inputs",
        "last_input",
        |h| {
            let parents = h
                .shared
                .loans
                .values_mut()
                .find(|l| l.parents.len() == 2)
                .unwrap();
            assert_eq!(parents.parents.remove(0), 2);
        },
        "wrong loan ancestry",
        None,
    );
}
