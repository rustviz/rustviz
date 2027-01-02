//! An edited claim can print grammatical English. Require a second
//! check against the visit, even if every copy agrees with that text.
use super::*;
use crate::steps::audit::captions::{Fact, Sentence};

pub(super) fn altered(
    example: &str,
    name: &str,
    selected: Fact,
    edit: impl Fn(&mut Sentence) + Sync,
    text: &str,
    why: &str,
) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter().find(|r| r.name == name).unwrap();
        let mut m = Member::derive(tcx, &file, &Grid::new(&file), r).unwrap();
        assert!(!m.visits.is_empty());
        assert_eq!(m.contracts.len(), m.visits.len());
        for (c, h) in m.contracts.iter_mut().zip(&m.visits) {
            let words = c
                .columns
                .iter_mut()
                .flat_map(|c| &mut c.changes)
                .flat_map(|c| &mut c.words)
                .chain(c.free.values_mut().map(|s| &mut s.word))
                .chain(
                    c.transfers
                        .values_mut()
                        .flat_map(|t| t.sign.iter_mut().chain([&mut t.word])),
                );
            let mut found = false;
            for word in words.filter(|w| {
                w.fact == selected
                    || matches!((w.fact,selected), (Fact::Direct(k,_),Fact::Event(j)) if k==j)
            }) {
                edit(word);
                let shown = word.claim.say();
                assert!(shown.contains(text), "{shown}");
                speech::check(&word.claim, &shown).unwrap();
                found = true;
            }
            assert!(found, "missing fact {selected:?} in {name} of {example}");
            let err = c
                .check_sentences(
                    &file,
                    &Grid::new(&file),
                    m.f,
                    h,
                    &m.reads_through,
                    &m.visits,
                )
                .unwrap_err();
            assert!(format!("{err:#}").contains(why), "{err:#}");
        }
    });
}

#[test]
fn one_reader_can_hold_both_loans_at_a_reservation() {
    let example = "113/two_borrows";
    for (wrong, words) in [
        (1, "this immutable borrow ends"),
        (3, "all 3 immutable borrows end"),
    ] {
        // Change the printed number alone, then change the claim
        // on the arrow and dot to agree with the same wrong words.
        reject_word_change(example, "both immutable borrows end", words);
        altered(
            example,
            "add",
            Fact::Event(11),
            |w| {
                let Claim::CallBorrow {
                    readers: Some(crate::steps::words::Readers::Present { holders, loans, .. }),
                    ..
                } = &mut w.claim
                else {
                    panic!()
                };
                assert_eq!(holders, &["p"]);
                assert_eq!(*loans, 2);
                *loans = wrong;
            },
            words,
            "wrong readers at reservation",
        );
    }
}

#[test]
fn a_lifetime_already_required_when_a_new_loan_begins() {
    use crate::steps::words::BorrowDate;
    altered(
        "112/at_generation",
        "later",
        Fact::Event(12),
        |w| {
            let Claim::CallBorrow {
                result: Some(c), ..
            } = &mut w.claim
            else {
                panic!()
            };
            // The last use through the new address alone misses
            // the obligation for q, which was installed earlier.
            assert_eq!(c.until, BorrowDate::End(17));
            c.until = BorrowDate::End(16);
        },
        "so this borrow ends on L16.",
        "wrong adjustment or date through result",
    );
}

#[test]
fn a_later_print_does_not_prolong_the_restriction_on_the_pointer() {
    use crate::steps::words::BorrowDate;
    altered(
        "68/new_pen",
        "remember",
        Fact::Event(5),
        |w| {
            let Claim::CallBorrow {
                result: Some(c), ..
            } = &mut w.claim
            else {
                panic!()
            };
            assert_eq!(c.until, BorrowDate::Reassigned { assignment: 6 });
            c.until = BorrowDate::Reassigned { assignment: 7 };
        },
        "From the assignment on L7, this borrow no longer restricts pen.",
        "wrong adjustment or date through result",
    );
}

#[test]
fn two_subscripts_on_one_row_cannot_exchange_their_keys_or_dates() {
    use crate::steps::words::BorrowDate;
    let example = "76/two_positions_in_a_row";
    altered(
        example,
        "pair",
        Fact::Event(1),
        |w| {
            let Claim::CallBorrow { call, .. } = &mut w.claim else {
                panic!()
            };
            *call = "items[1]".into();
        },
        "left borrows items immutably through items[1]",
        "wrong borrow for call",
    );
    altered(
        example,
        "pair",
        Fact::Event(6),
        |w| {
            let Claim::CallBorrow {
                result: Some(c), ..
            } = &mut w.claim
            else {
                panic!()
            };
            c.until = BorrowDate::End(6);
        },
        "right borrows items immutably through items[1]. This borrow ends on L6.",
        "wrong adjustment or date through result",
    );
    altered(
        example,
        "pair",
        Fact::Event(8),
        |w| {
            let Claim::ReferenceResult { call, .. } = &mut w.claim else {
                panic!()
            };
            *call = "other[1]".into();
        },
        "right is assigned a reference to other[1].",
        "wrong function returning a reference",
    );
}

#[test]
fn a_definite_date_on_one_arm_cannot_be_printed_above_the_choice() {
    use crate::steps::words::BorrowDate;
    altered(
        "63/optional_print",
        "show",
        Fact::Event(2),
        |w| {
            let Claim::CallBorrow {
                result: Some(c), ..
            } = &mut w.claim
            else {
                panic!()
            };
            assert_eq!(c.until, BorrowDate::AtChoice { line: 9 });
            c.until = BorrowDate::End(10);
        },
        "so this borrow ends on L10.",
        "wrong adjustment or date through result",
    );
    reject_word_change(
        "63/after_change",
        "using text would keep left and right borrowed.",
        "using text would keep left borrowed.",
    );
    reject_word_change(
        "63/after_change",
        "right may have been reassigned on L13",
        "right was reassigned on L13",
    );
    reject_word_change(
        "63/optional_print",
        "The borrow is still active at the test on L9.",
        "The borrow is still active at the test on L10.",
    );
}

#[test]
fn the_result_and_its_reborrows_do_not_identify_a_local() {
    for (example, name, k, owner, phrase) in [
        ("62/write_through", "main", 6, "a", "into a through c"),
        (
            "54/update_count",
            "through",
            9,
            "total",
            "into total through q",
        ),
    ] {
        altered(
            example,
            name,
            Fact::Event(k),
            |w| {
                let Claim::IndirectWrite(p, ..) = &mut w.claim else {
                    panic!()
                };
                assert_eq!(p.owner, None);
                p.owner = Some(owner.into());
            },
            phrase,
            "wrong name or owner behind pointer",
        );
    }
    altered(
        "54/update_count",
        "shared",
        Fact::Event(9),
        |w| {
            let Claim::IndirectCopy(p, ..) = &mut w.claim else {
                panic!()
            };
            assert_eq!(p.owner, None);
            p.owner = Some("size".into());
        },
        "size is copied",
        "wrong name or owner behind pointer",
    );
}

#[test]
fn the_last_use_names_this_reference_this_line_and_this_borrow() {
    let check = |edit: fn(&mut Sentence), words: &str, why: &str| {
        altered(
            "62/write_through",
            "main",
            Fact::Release(0),
            edit,
            words,
            why,
        );
    };
    check(
        |w| {
            let Claim::Release {
                why:
                    crate::steps::words::EndCause::Last {
                        line: Some(line), ..
                    },
                ..
            } = &mut w.claim
            else {
                panic!()
            };
            *line -= 1;
        },
        "after L9",
        "wrong last use line",
    );
    check(
        |w| {
            let Claim::Release {
                why: crate::steps::words::EndCause::Last { names, .. },
                ..
            } = &mut w.claim
            else {
                panic!()
            };
            names[0] = "a".into();
        },
        "a isn’t used",
        "wrong reference at last use",
    );
    check(
        |w| {
            let Claim::Release { owner, .. } = &mut w.claim else {
                panic!()
            };
            *owner = "c".into();
        },
        "borrow of c",
        "wrong owner at end",
    );
    check(
        |w| {
            let Claim::Release { still, .. } = &mut w.claim else {
                panic!()
            };
            *still = Some(crate::steps::words::Remaining {
                place: crate::steps::words::BorrowedPlace::Binding,
                coverage: crate::steps::words::Coverage::LOCAL,
            });
        },
        "but a is still borrowed",
        "wrong continuing borrow at end",
    );
}

#[test]
fn a_print_can_end_an_earlier_borrow_and_leave_another_live() {
    altered(
        "62/two_readers",
        "main",
        Fact::Release(0),
        |w| {
            let Claim::Release { owner, .. } = &mut w.claim else {
                panic!()
            };
            *owner = "d".into();
        },
        "borrow of d",
        "wrong release by call",
    );
    altered(
        "62/two_readers",
        "main",
        Fact::Release(0),
        |w| {
            let Claim::Release { still, .. } = &mut w.claim else {
                panic!()
            };
            assert!(still.take().is_some());
        },
        "borrow of a ends here.",
        "wrong continuing borrow at end",
    );
    altered(
        "62/two_readers",
        "main",
        Fact::Event(10),
        |w| {
            let Claim::CallBorrow { still, .. } = &mut w.claim else {
                panic!()
            };
            *still = Some(crate::steps::words::Remaining {
                place: crate::steps::words::BorrowedPlace::Binding,
                coverage: crate::steps::words::Coverage::LOCAL,
            });
        },
        "After that, d is still borrowed.",
        "wrong continuing borrow at end",
    );
}

#[test]
fn a_name_a_field_and_a_reservation_have_different_evidence() {
    altered(
        "62/two_readers",
        "main",
        Fact::Event(2),
        |w| {
            let Claim::Borrow { name, .. } = &mut w.claim else {
                panic!()
            };
            *name = "e".into();
        },
        "e borrows a immutably",
        "wrong named borrow",
    );
    altered(
        "57/second_title",
        "title",
        Fact::Event(2),
        |w| {
            let Claim::FieldBorrow { as_slice, .. } = &mut w.claim else {
                panic!()
            };
            *as_slice = false;
        },
        "immutable reference to second.name",
        "wrong field return",
    );
    altered(
        "29/until_its_turn",
        "first",
        Fact::Event(4),
        |w| {
            let Claim::CallBorrow {
                readers: Some(crate::steps::words::Readers::Present { holders, .. }),
                ..
            } = &mut w.claim
            else {
                panic!()
            };
            holders[0] = "v".into();
        },
        "while v borrows v",
        "wrong readers at reservation",
    );
    altered(
        "62/keep_first",
        "print_first",
        Fact::Event(3),
        |w| {
            let Claim::ReferenceResult { brackets, .. } = &mut w.claim else {
                panic!()
            };
            *brackets = false;
        },
        "By v[0]’s signature",
        "wrong function returning a reference",
    );
}

#[test]
fn a_move_and_a_drop_cannot_be_erased_by_changing_the_sentence() {
    altered(
        "57/second_title",
        "display",
        Fact::Event(8),
        |w| {
            let Claim::Move(x, to) = &w.claim else {
                panic!()
            };
            w.claim = Claim::Copy(x.clone(), to.clone());
        },
        "first is copied",
        "wrong copy or move",
    );
    altered(
        "62/two_readers",
        "main",
        Fact::End(0),
        |w| {
            let Claim::Leaves(_, _, why) = &mut w.claim else {
                panic!()
            };
            assert_eq!(*why, crate::steps::words::Exit::Dropped);
            *why = crate::steps::words::Exit::Plain;
        },
        "a goes out of scope.",
        "wrong departure at scope end",
    );
}
