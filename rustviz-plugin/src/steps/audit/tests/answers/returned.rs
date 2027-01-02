//! A lifetime, a saved operand and a loan need different keys.
use super::*;
use crate::steps::audit::captions::{Fact, Sentence};
use crate::steps::{
    words::{Line, Referent},
    written,
};
use history::Action::Call;

#[test]
fn a_mutable_result_has_many_requirements_and_one_target() {
    reject(
        "89/the_last_point",
        "play",
        |h| {
            assert_eq!(h.shared.contents[&10].root, 2);
            // Assigning the store to either argument would claim to
            // know which one the callee selected.
            h.shared.contents.get_mut(&10).unwrap().root = 0;
        },
        "wrong current contents",
        None,
    );
    reject(
        "89/same_lifetime",
        "switch",
        |h| {
            let bases = &mut h.shared.loans.get_mut(&13).unwrap().parents;
            assert_eq!(*bases, [3, 4, 5]);
            bases.remove(1);
        },
        "wrong loan ancestry",
        None,
    );
    reject(
        "89/same_lifetime",
        "unused",
        |h| {
            let end = h.shared.ends.iter_mut().find(|e| e.issue == 4).unwrap();
            assert_eq!(end.last().unwrap().after, 6);
            end.last_mut().after = 7;
        },
        "wrong last demand",
        None,
    );
    reject(
        "89/overtime",
        "later",
        |h| {
            let at = h.shared.at_retirement.get_mut(&13).unwrap();
            assert_eq!(at.keys().copied().collect::<Vec<_>>(), [5, 6, 11]);
            at.remove(&6);
        },
        "wrong demands at storage death",
        None,
    );
}

#[test]
fn a_returned_view_has_no_local_end() {
    const CASE: &str = "76/item_then_push";
    reject(
        CASE,
        "first",
        |h| {
            assert_eq!(h.shared.returned.take(), Some(1));
        },
        "wrong shared return",
        None,
    );
    reject(
        CASE,
        "first",
        |h| {
            h.shared.ends.push(history::LoanEnd::used(
                1,
                2,
                Holder::Argument {
                    operand: 1,
                    call: 3,
                },
            ));
        },
        "wrong last demand",
        None,
    );
    wrong_delivery(
        CASE,
        "first",
        1,
        |w| {
            let Claim::CallBorrow {
                result: Some(c), ..
            } = &mut w.claim
            else {
                panic!()
            };
            assert_eq!(c.until, crate::steps::words::BorrowDate::Return);
            c.until = crate::steps::words::BorrowDate::End(11);
            c.to = crate::steps::words::Receipt::Binding("first".into());
        },
        "This borrow ends on L11.",
        "wrong result destination",
    );
    wrong_delivery(
        CASE,
        "first",
        1,
        |w| {
            w.sites.pop().unwrap();
        },
        "This borrow stays active through the return.",
        "wrong evidence of a returned loan",
    );
    wrong_delivery(
        "76/whole_or_trimmed",
        "trimmed",
        3,
        |w| {
            let Claim::ReferenceResult { owners, .. } = &mut w.claim else {
                panic!()
            };
            assert_eq!(owners.pop().unwrap(), "what line points to");
        },
        "goes to the caller.",
        "missing or wrong result owner",
    );
}

#[test]
fn a_shared_view_needs_both_loans_but_they_have_different_jobs() {
    const CASE: &str = "76/through_a_name";
    reject(
        CASE,
        "keep",
        |h| {
            let input = h.shared.results.get_mut(&6).unwrap();
            assert_eq!(input, &[4]);
            // The mutable borrow is earlier and necessary. It is not
            // the immediate operand that supplied this call.
            input[0] = 1;
        },
        "wrong issues required by a result",
        None,
    );
    reject(
        CASE,
        "keep",
        |h| {
            assert_eq!(
                std::mem::take(&mut h.shared.loans.get_mut(&4).unwrap().parents),
                [1]
            );
        },
        "wrong loan ancestry",
        None,
    );
    reject(
        CASE,
        "keep",
        |h| {
            let value = h.shared.references.get_mut(&7).unwrap();
            assert_eq!(value.conflicts, [(1, Loss::Reservation(12))]);
            // The reservation is on scores, even though first came
            // from the call on list. Keep the date and change its cause.
            value.conflicts[0].0 = 4;
        },
        "wrong reference or first obstacle",
        None,
    );
}

#[test]
fn the_argument_lends_the_string_behind_the_pointer() {
    use crate::steps::words::BorrowedPlace;
    wrong_words(
        "76/without_spaces",
        "announce",
        |c| {
            let Line::Invalid {
                borrowed,
                through,
                via: Some(via),
                ..
            } = line(c, "short", |l| matches!(l, Line::Invalid { .. }))
            else {
                panic!()
            };
            assert_eq!(via.owners, ["what title points to"]);
            assert_eq!(*borrowed, BorrowedPlace::Referent);
            assert!(*through);
            // Change both places so the signature clause still
            // agrees with its premise when the grammar reads it.
            *borrowed = BorrowedPlace::Binding;
            *through = false;
            via.owners[0] = "title".into();
        },
        "using short would keep title borrowed.",
        "sentence contradicts the answer",
    );
}

#[test]
fn a_static_result_is_still_supplied_by_this_call() {
    reject(
        "35/literals",
        "send",
        |h| {
            let history::Action::Return { input } = &mut h.events.last_mut().unwrap().action else {
                panic!()
            };
            assert!(matches!(input, history::Input::From(_)));
            *input = history::Input::Constant;
        },
        "different reference supplier",
        None,
    );
}

#[test]
fn neither_copy_of_the_choice_can_replace_the_declaration() {
    with_compiler("56/two_positions", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records.iter_mut().find(|r| r.name == "main").unwrap();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
        let values = r.values.as_mut().unwrap().as_mut().unwrap();
        let f = r.written.as_mut().ok().unwrap();
        // Remove the obligation from 'b: 'a. Both inputs copy
        // name, so the result still requires exactly one loan.
        let written::Action::Let { value: Some(e), .. } = &mut f.body.statements[2].action else {
            panic!()
        };
        let written::Form::Call { selected, .. } = &mut e.form else {
            panic!()
        };
        assert_eq!(selected.remove(0), 0);
        let observed = &mut proof.single_mut().observed;
        for h in [values.single_mut(), &mut *observed] {
            let Call { requires, .. } = &mut h.events[11].action else {
                panic!()
            };
            assert_eq!(requires.remove(0).position, 0);
            assert_eq!(h.shared.results[&11], [2]);
        }
        assert_eq!(values.single_mut(), observed);
        let check = |f: &Function| {
            let error = Facts::check(tcx, r.def, &file, f, proof)
                .err()
                .expect("missing lifetime bound");
            format!("{error:#}")
        };
        let error = check(f);
        assert!(error.contains("wrong written requirement"), "{error}");
        let sig = f
            .interfaces
            .values_mut()
            .find(|s| !s.bounds.is_empty())
            .unwrap();
        assert_eq!(sig.bounds.len(), 1);
        sig.bounds.clear();
        assert_eq!(sig.selected.remove(0), 0);
        let error = check(f);
        assert!(
            error.contains("wrong declared lifetime relation"),
            "{error}"
        );
    });
}

#[test]
fn each_occurrence_needs_its_own_range_and_waiting_copy() {
    const FILE: &str = "56/two_positions";
    reject(
        FILE,
        "main",
        |h| {
            let Call { requires, .. } = &mut h.events[11].action else {
                panic!()
            };
            let (first, second) = (requires[0].site, &mut requires[1].site);
            assert_eq!(second.end - second.start, first.end - first.start + 2);
            second.start += 1;
            second.end -= 1;
        },
        "wrong required input, occurrence",
        None,
    );
    reject(
        FILE,
        "main",
        |h| {
            let left = h.shared.arguments.remove(&7).unwrap();
            let right = &h.shared.arguments[&8];
            assert_eq!((left.call, left.issues), (right.call, right.issues.clone()));
        },
        "wrong held operands",
        None,
    );
    reject(
        FILE,
        "main",
        |h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 11).unwrap();
            let owed = &mut g.slots[0].demands;
            assert_eq!(owed.len(), 2);
            assert_eq!(owed[0].issue, owed[1].issue);
            assert_ne!(owed[0].by, owed[1].by);
            owed.pop();
        },
        "wrong permissions at break",
        Some("card is borrowed immutably by label."),
    );
}

#[test]
fn contributing_occurrences_cannot_be_recovered_from_the_loan_set() {
    const MISSING: &str = "wrong operands contributing to result";
    // Both reads of name require a single loan of card. Removing
    // one occurrence leaves the set of loan indices unchanged.
    reject(
        "56/two_positions",
        "main",
        |h| {
            let (&call, leaves) = h
                .shared
                .contributing
                .iter_mut()
                .find(|(_, s)| s.len() == 2)
                .unwrap();
            assert_eq!(h.shared.results[&call].len(), 1);
            assert!(leaves
                .iter()
                .all(|&k| matches!(h.events[k].action, history::Action::Read { .. })));
            leaves.pop_first().unwrap();
        },
        MISSING,
        None,
    );
    // The lifetime of s contributes although it carries no local loan.
    reject(
        "38/written_slice",
        "different_path",
        |h| {
            let (&call, leaves) = h.shared.contributing.iter_mut().next().unwrap();
            assert!(h.shared.results[&call].is_empty());
            assert_eq!(leaves.len(), 1);
            leaves.clear();
        },
        MISSING,
        None,
    );
    // fixed(&x) takes an argument, but returns a static value.
    reject(
        "31/permanent",
        "use_it",
        |h| {
            let (&call, leaves) = h.shared.contributing.iter_mut().next().unwrap();
            let Call { ref args, .. } = h.events[call].action else {
                panic!()
            };
            let [history::Input::From(k)] = args[..] else {
                panic!()
            };
            assert!(leaves.is_empty());
            leaves.insert(k);
        },
        MISSING,
        None,
    );
}

#[test]
fn a_result_can_require_two_loans_or_none() {
    reject(
        "56/two_sources",
        "main",
        |h| {
            let need = h.shared.results.get_mut(&11).unwrap();
            assert_eq!(*need, [4, 7]);
            need.pop();
        },
        "wrong issues required by a result",
        None,
    );
    reject(
        "56/two_sources",
        "main",
        |h| {
            let saved = h.shared.arguments.get_mut(&17).unwrap();
            assert_eq!(saved.issues, [17, 4, 7]);
            saved.issues.pop();
        },
        "wrong held operands",
        None,
    );
    reject(
        "31/permanent",
        "use_it",
        |h| {
            let need = h.shared.results.values_mut().next().unwrap();
            assert!(need.is_empty());
            need.push(*h.shared.loans.keys().next().unwrap());
        },
        "wrong issues required by a result",
        None,
    );
}

#[test]
fn a_print_can_borrow_the_pointer_that_supplied_a_reborrow() {
    const CASE: &str = "64/print_pointer";
    reject(
        CASE,
        "change",
        |h| {
            let r = h.shared.references.get_mut(&7).unwrap();
            assert_eq!(r.conflicts, [(6, Loss::SharedBorrow(12))]);
            // The same date and kind, but blame the original argument.
            r.conflicts[0].0 = 1;
            r.ancestor = Some(1);
        },
        "wrong reference or first obstacle",
        Some("a was borrowed immutably on L11, so you can’t use f."),
    );
    wrong_words(
        CASE,
        "change",
        |c| {
            let Line::Invalid { owner, via, .. } =
                line(c, "f", |l| matches!(l, Line::Invalid { .. }))
            else {
                panic!()
            };
            assert_eq!(owner, "e");
            assert!(via.is_none());
            *owner = "a".into();
        },
        "a was borrowed immutably on L11, so you can’t use f.",
        "sentence contradicts the answer",
    );
    wrong_words(
        CASE,
        "change",
        |c| {
            let Line::Invalid { through, .. } = line(c, "f", |l| matches!(l, Line::Invalid { .. }))
            else {
                panic!()
            };
            assert!(!*through);
            *through = true;
        },
        "What e points to was borrowed immutably on L11",
        "sentence contradicts the answer",
    );
}

#[test]
fn reasons_on_different_arms_belong_to_one_conclusion() {
    reject_word_change(
        "64/which_borrow",
        "e may have been borrowed immutably on L12, or a may have been borrowed mutably on L14",
        "a may have been borrowed immutably on L12, or e may have been borrowed mutably on L14",
    );
}

#[test]
fn the_first_loss_does_not_prove_the_other_one() {
    reject(
        "56/old_label",
        "change",
        |h| {
            let r = h.shared.references.get_mut(&8).unwrap();
            assert_eq!(
                r.conflicts,
                [(4, Loss::Replace(14)), (5, Loss::Replace(11))]
            );
            r.conflicts.remove(0);
            assert_eq!(r.lost, Some(Loss::Replace(11)));
        },
        "wrong reference or first obstacle",
        Some("date was reassigned on L9"),
    );
}

#[test]
fn the_two_objects_have_different_last_writes() {
    reject(
        "56/next_count",
        "count",
        |h| {
            // The write through next updates what the result points
            // to. The later read of total still sees an unknown value.
            let c = h.shared.contents[&12];
            assert_eq!((c.root, c.since), (1, 11));
            let total = h.shared.contents.get_mut(&14).unwrap();
            assert_eq!((total.root, total.since), (0, 3));
            total.since = c.since;
        },
        "wrong current contents",
        None,
    );
}

fn line<'a>(c: &'a mut Contract, label: &str, select: fn(&Line) -> bool) -> &'a mut Line {
    c.columns
        .iter_mut()
        .find(|col| col.label == label)
        .unwrap()
        .intervals
        .iter_mut()
        .find_map(|g| match &mut g.word.claim {
            Claim::AtBreak(l, _) if select(l) => Some(l),
            _ => None,
        })
        .unwrap()
}

#[test]
fn requiring_an_owner_never_proves_that_the_result_points_into_it() {
    wrong_words(
        "32/namesake",
        "separate",
        |c| {
            let Line::Reference(_, p) = line(c, "b", |l| matches!(l, Line::Reference(..))) else {
                panic!()
            };
            assert_eq!(*p, Referent::Result("as_str".into()));
            *p = Referent::LocalSlice("s".into());
        },
        "b is an immutable reference into s.",
        "sentence contradicts the answer",
    );
    wrong_words(
        "34/after_call",
        "later",
        |c| {
            let Line::Reference(_, p) = line(c, "z", |l| matches!(l, Line::Reference(..))) else {
                panic!()
            };
            assert_eq!(*p, Referent::ResultSlice("id".into()));
            *p = Referent::Result("id".into());
        },
        "z holds the immutable reference returned by id.",
        "sentence contradicts the answer",
    );
    wrong_words(
        "34/first",
        "direct",
        |c| {
            let Line::Reference(_, p) = line(c, "v", |l| matches!(l, Line::Reference(..))) else {
                panic!()
            };
            assert_eq!(*p, Referent::LocalSlice("x".into()));
            *p = Referent::Local("x".into());
        },
        "v is an immutable reference to x.",
        "sentence contradicts the answer",
    );
}

#[test]
fn the_first_holder_and_the_reborrow_make_different_claims() {
    const FILE: &str = "56/next_count";
    wrong_words(
        FILE,
        "count",
        |c| {
            let Line::MutableReference(_, p) =
                line(c, "next", |l| matches!(l, Line::MutableReference(..)))
            else {
                panic!()
            };
            assert_eq!(*p, Referent::Reborrow("slot".into()));
            *p = Referent::Result("slot".into());
        },
        "next holds the mutable reference returned by slot.",
        "sentence contradicts the answer",
    );
    wrong_words(
        FILE,
        "count",
        |c| {
            let Line::Borrowed { restrictions, .. } =
                line(c, "total", |l| matches!(l, Line::Borrowed { .. }))
            else {
                panic!()
            };
            let r = &mut restrictions[0].holders[0];
            assert_eq!(
                r.from,
                Some(crate::steps::words::Supplier::Call("slot".into()))
            );
            r.from = Some(crate::steps::words::Supplier::Call("count".into()));
        },
        "By count’s signature, using current keeps total borrowed mutably",
        "wrong borrow explanation",
    );
    wrong_words(FILE,"count",|c|{
        let Line::Borrowed{until,..}=line(c,"total",|l|matches!(l,Line::Borrowed{..})) else{panic!()};
        assert_eq!(*until,[11]);
        until[0]=10;
    },"By slot’s signature, using current keeps total borrowed mutably, so you can’t use total here. This borrow ends on L10.","sentence contradicts the answer");
}

#[test]
fn a_holder_needs_the_call_that_returned_this_reference() {
    wrong_words(
        "52/trim_receivers",
        "check",
        |c| {
            let Line::Borrowed { restrictions, .. } =
                line(c, "title", |l| matches!(l, Line::Borrowed { .. }))
            else {
                panic!()
            };
            let holder = &mut restrictions[0].holders[0];
            assert_eq!(holder.name, "view");
            assert_eq!(
                holder.from,
                Some(crate::steps::words::Supplier::Call("trim".into()))
            );
            holder.from = Some(crate::steps::words::Supplier::Call("as_str".into()));
        },
        "title is borrowed immutably by view (from as_str).",
        "wrong or missing holder",
    );
    wrong_words(
        "56/old_label",
        "change",
        |c| {
            let Line::Invalid { via, .. } = line(c, "label", |l| matches!(l, Line::Invalid { .. }))
            else {
                panic!()
            };
            let owners = &mut via.as_mut().unwrap().owners;
            assert_eq!(*owners, ["name", "date"]);
            owners.remove(0);
        },
        "using that value would keep date borrowed.",
        "sentence contradicts the answer",
    );
}

fn wrong_delivery(
    example: &str,
    name: &str,
    id: Id,
    edit: fn(&mut Sentence),
    text: &str,
    why: &str,
) {
    super::sentences::altered(example, name, Fact::Event(id), edit, text, why);
}

#[test]
fn a_static_result_does_not_extend_the_input_borrow() {
    use crate::steps::words::{Continuation, Receipt};
    wrong_delivery(
        "31/permanent",
        "use_it",
        1,
        |w| {
            let Claim::CallBorrow { result, joined, .. } = &mut w.claim else {
                panic!()
            };
            assert!(result.is_none() && *joined);
            *joined = false;
            *result = Some(Continuation {
                slice_result: false,
                to: Receipt::Binding("a".into()),
                until: crate::steps::words::BorrowDate::End(10),
            });
        },
        "Its result goes to a, so this borrow ends on L10.",
        "wrong continuation of argument",
    );
    wrong_delivery(
        "35/literals",
        "show",
        1,
        |w| {
            let Claim::ReferenceResult { to, .. } = &mut w.claim else {
                panic!()
            };
            assert_eq!(*to, Receipt::Unused);
            *to = Receipt::Caller;
        },
        "goes to the caller.",
        "wrong result destination",
    );
}

#[test]
fn a_result_arrow_must_prove_the_destination_and_each_owner() {
    use crate::steps::words::Receipt;
    wrong_delivery(
        "56/two_sources",
        "main",
        6,
        |w| {
            let Claim::ReferenceResult { to, .. } = &mut w.claim else {
                panic!()
            };
            *to = Receipt::Argument("Index::index".into());
        },
        "is passed to Index::index",
        "wrong result destination",
    );
    wrong_delivery(
        "56/two_sources",
        "main",
        11,
        |w| {
            let Claim::ReferenceResult { owners, .. } = &mut w.claim else {
                panic!()
            };
            assert_eq!(owners.pop().unwrap(), "month");
        },
        "using heading keeps day borrowed.",
        "missing or wrong result owner",
    );
    wrong_delivery(
        "56/two_positions",
        "main",
        11,
        |w| {
            let x = w.sites.last_mut().unwrap();
            x.start += 1;
            x.end -= 1;
        },
        "using text keeps card borrowed.",
        "wrong result links",
    );
}

#[test]
fn a_namesake_with_the_same_signature_cannot_supply_the_guarantee() {
    use crate::steps::words::ResultForm;
    wrong_delivery(
        "32/namesake",
        "separate",
        8,
        |w| {
            let Claim::ReferenceResult { form, .. } = &mut w.claim else {
                panic!()
            };
            *form = ResultForm::Into("s".into());
        },
        "b is assigned an immutable reference into s.",
        "wrong kind of returned reference",
    );
}

#[test]
fn the_incoming_arrow_needs_the_last_use_through_the_result() {
    wrong_delivery(
        "56/next_count",
        "count",
        1,
        |w| {
            let Claim::CallBorrow { result, .. } = &mut w.claim else {
                panic!()
            };
            let c = result.as_mut().unwrap();
            use crate::steps::words::BorrowDate;
            assert_eq!(c.until, BorrowDate::End(11));
            c.until = BorrowDate::End(10);
        },
        "goes to current, so this borrow ends on L10.",
        "wrong adjustment or date through result",
    );
    wrong_delivery(
        "56/next_count",
        "count",
        1,
        |w| {
            let Claim::CallBorrow { result, .. } = &mut w.claim else {
                panic!()
            };
            *result = None;
        },
        "until it returns.",
        "wrong continuation of argument",
    );
}

#[test]
fn a_move_and_the_loan_it_prevents_have_separate_places() {
    use crate::steps::words::BorrowedPlace;
    const CASE: &str = "119/moving_the_pointer";
    wrong_words(
        CASE,
        "pointer",
        |c| {
            let Line::Invalid {
                through, borrowed, ..
            } = line(c, "t", |l| matches!(l, Line::Invalid { .. }))
            else {
                panic!()
            };
            assert!(!*through);
            assert_eq!(*borrowed, BorrowedPlace::Referent);
            *through = true;
        },
        "What m points to moved on L10",
        "sentence contradicts the answer",
    );
    wrong_words(
        CASE,
        "pointer",
        |c| {
            let Line::Invalid {
                borrowed,
                via: Some(call),
                ..
            } = line(c, "t", |l| matches!(l, Line::Invalid { .. }))
            else {
                panic!()
            };
            // Even a self-consistent statement about a move of m
            // and a loan of m would cite the wrong input place.
            assert_eq!(call.owners, ["what m points to"]);
            call.owners[0] = "m".into();
            *borrowed = BorrowedPlace::Binding;
        },
        "m moved on L10, so you can’t use t. By as_str’s signature, using t would keep m borrowed.",
        "sentence contradicts the answer",
    );
    reject_word_change(
        CASE,
        "m may have moved on L43, or what m points to may have been reassigned on L45",
        "m may have moved on L43, or m may have been reassigned on L45",
    );
}

#[test]
fn the_old_name_cannot_be_put_back_in_both_copies_of_the_caption() {
    use crate::steps::words::BorrowedPlace;

    wrong_words(
        "121/addresses",
        "through",
        |c| {
            let Line::Invalid { borrowed, .. } = line(c, "t", |l| {
                matches!(
                    l,
                    Line::Invalid {
                        borrowed: BorrowedPlace::Earlier(3),
                        ..
                    }
                )
            }) else {
                panic!()
            };
            *borrowed = BorrowedPlace::Referent;
        },
        "What m points to was reassigned on L4",
        "sentence contradicts the answer",
    );
    wrong_words(
        "121/addresses",
        "through",
        |c| {
            let Line::Invalid { borrowed, .. } = line(c, "t", |l| {
                matches!(
                    l,
                    Line::Invalid {
                        borrowed: BorrowedPlace::Earlier(3),
                        ..
                    }
                )
            }) else {
                panic!()
            };
            *borrowed = BorrowedPlace::Earlier(4);
        },
        "What m pointed to on L4 was reassigned on L4",
        "sentence contradicts the answer",
    );
    wrong_words(
        "121/addresses",
        "either",
        |c| {
            let Line::Invalid { via, .. } = line(c, "t", |l| matches!(l, Line::Invalid { .. }))
            else {
                panic!()
            };
            let owners = &mut via.as_mut().unwrap().owners;
            assert_eq!(*owners, ["b", "what m pointed to on L24"]);
            owners[1] = "what m points to".into();
        },
        "using t would keep b and what m points to borrowed.",
        "sentence contradicts the answer",
    );
    wrong_words(
        "121/subscripts",
        "shadow",
        |c| {
            let Line::Reference(_, value) = line(c, "first", |l| {
                matches!(l, Line::Reference(_, Referent::Selection { .. }))
            }) else {
                panic!()
            };
            *value = Referent::Result("names[i]".into());
        },
        "first holds an immutable reference to names[i].",
        "sentence contradicts the answer",
    );
    wrong_words(
        "121/subscripts",
        "pointer",
        |c| {
            let Line::Reference(_, Referent::Selection { line: date, .. }) =
                line(c, "first", |l| {
                    matches!(l, Line::Reference(_, Referent::Selection { .. }))
                })
            else {
                panic!()
            };
            *date = 55;
        },
        "first holds the immutable reference from names[i] on L55.",
        "sentence contradicts the answer",
    );
}
