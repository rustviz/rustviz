//! Keep the supplier, the generated address and the print separate.
use super::super::paths::refused;
use super::*;
use history::Action;

const BOOKS: &str = "84/printing_a_book";

#[test]
fn the_printer_borrows_the_saved_book() {
    refused(
        BOOKS,
        "a_choice",
        |_, h| {
            let Action::Lend { value, .. } = &mut h.events[6].action else {
                panic!()
            };
            assert_eq!(*value, 5);
            *value = 4;
            None
        },
        "wrong occurrence on selected way at 6",
    );
}

#[test]
fn the_address_belongs_to_both_arms() {
    refused(
        BOOKS,
        "a_choice",
        |visit, h| {
            if visit == 1 {
                let chosen = h.events[5].arm_value.unwrap();
                let Action::Lend { address, .. } = &mut h.events[6].action else {
                    panic!()
                };
                assert!(address.start < chosen.start);
                *address = chosen;
            }
            None
        },
        "temporary loan",
    );
}

#[test]
fn the_book_must_be_dropped_on_either_way() {
    refused(
        BOOKS,
        "a_choice",
        |visit, h| {
            if visit == 0 {
                let Action::EndTemporary { dropped, .. } = &mut h.events[8].action else {
                    panic!()
                };
                assert!(*dropped);
                *dropped = false;
            }
            None
        },
        "wrong temporary end",
    );
    refused(
        BOOKS,
        "a_choice",
        |_, h| {
            h.events.swap(7, 8);
            None
        },
        "temporary ended before consumer",
    );
}

#[test]
fn a_saved_address_is_needed_before_the_first_let() {
    refused(
        "84/printing_a_reference",
        "the_name",
        |visit, h| {
            let before = h.gaps.iter_mut().find(|g| g.first == 40).unwrap();
            let owed = &mut before.slots[visit + 1].demands;
            assert_eq!(
                owed.remove(0),
                Demand {
                    issue: 4,
                    by: Holder::Argument {
                        operand: 4,
                        call: 9
                    },
                }
            );
            None
        },
        "wrong permissions at break",
    );
}

#[test]
fn the_copy_precedes_the_next_argument() {
    reject(
        "84/printing_a_number",
        "a_copy",
        |h| {
            let before = h.gaps.iter_mut().find(|g| g.first == 9).unwrap();
            assert_eq!(before.cut, 2);
            before.cut = 1;
        },
        "break",
        None,
    );
}
