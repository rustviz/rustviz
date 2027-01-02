use super::*;
use crate::steps::{audit::captions::Fact, words::Claim};

const BOOKS: &str = "84/from_an_option";
const TITLE: &str = "one_or_the_other";

#[test]
fn the_default_and_the_stored_title_are_both_needed() {
    reject(
        BOOKS,
        TITLE,
        |h| {
            assert_eq!(h.shared.opened.remove(&9).unwrap(), [2]);
        },
        "wrong stored loans reaching a result",
        Some("using title keeps blue borrowed."),
    );
    reject(
        BOOKS,
        TITLE,
        |h| {
            let history::Action::Call { requires, .. } = &mut h.events[9].action else {
                panic!()
            };
            assert!(requires.remove(0).stored);
        },
        "wrong required input",
        None,
    );
    reject(
        BOOKS,
        TITLE,
        |h| {
            let history::Action::Call { requires, .. } = &mut h.events[9].action else {
                panic!()
            };
            assert!(requires[0].stored);
            requires[0].stored = false;
        },
        "wrong required input",
        None,
    );
}

#[test]
fn the_address_inside_the_receiver_needs_a_link_and_a_name() {
    sentences::altered(
        BOOKS,
        TITLE,
        Fact::Event(9),
        |word| {
            assert_eq!(word.sites.len(), 4);
            word.sites.remove(2);
        },
        "using title keeps red and blue borrowed.",
        "wrong result links",
    );
    sentences::altered(
        BOOKS,
        TITLE,
        Fact::Event(9),
        |word| {
            let Claim::ReferenceResult { owners, .. } = &mut word.claim else {
                panic!()
            };
            assert_eq!(owners.remove(0), "red");
        },
        "using title keeps blue borrowed.",
        "missing or wrong result owner",
    );
}

#[test]
fn an_earlier_address_can_have_ended_before_the_delivery() {
    sentences::altered(
        BOOKS,
        "already_chosen",
        Fact::Event(11),
        |word| {
            let Claim::ReferenceResult { owners, .. } = &mut word.claim else {
                panic!()
            };
            assert_eq!(owners, &["blue"]);
            owners.push("red".into());
        },
        "using title keeps blue and red borrowed.",
        "extra result owner",
    );
}
