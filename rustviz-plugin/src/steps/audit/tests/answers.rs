//! Deliberate errors upstream of the painter. Make the same edit
//! to both accounts and, when the history is drawable, ask the
//! actual publication gate about a page made from that account.
use super::*;
use history::{Demand, Holder, Loss, State, Through};

mod returned;
mod sentences;

fn reject(example: &str, name: &str, edit: fn(&mut History), reason: &str, sentence: Option<&str>) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records.iter_mut().find(|r| r.name == name).unwrap();
        let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap();
        let b = &mut proof.single_mut().observed;
        edit(a);
        edit(b);
        assert_eq!(a, b);
        // A compiler witness can reject the same change earlier at
        // publication. Require the page derivation's own diagnosis.
        let err = Facts::check(tcx, r.def, &file, r.written.as_ref().ok().unwrap(), proof)
            .err()
            .expect("accepted changed history");
        if let Some(text) = sentence {
            let draft = page::render(&file, &records);
            assert!(draft.inventory.iter().any(|e| e.name == name && e.drawn));
            assert!(draft.timeline_panel.contains(text), "{text}");
            publish(tcx, &file, &records, draft).unwrap_err();
        }
        assert!(format!("{err:#}").contains(reason), "{err:#}");
    });
}

#[test]
fn extending_a_child_requires_its_whole_ancestry() {
    reject(
        "17/obstacles",
        "before",
        |h| {
            let q = h.shared.references.get_mut(&5).unwrap();
            assert_eq!((q.lost, q.ancestor), (Some(Loss::Read(7)), Some(1)));
            q.lost = None;
            q.ancestor = None;
            for g in h.gaps.iter_mut().filter(|g| g.cut > 7) {
                let a = &mut g.slots[2];
                assert_eq!(a.invalid.take(), Some(Loss::Read(7)));
                a.read = true;
                a.take = Some(true);
                a.through = Some(Through {
                    read: true,
                    write: true,
                });
            }
        },
        "first obstacle",
        Some("You can read or write through q."),
    );
}

#[test]
fn an_unused_parent_is_not_an_extra_keeper() {
    reject(
        "17/keepers",
        "finish",
        |h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 19).unwrap();
            let owed = &mut g.slots[0].demands;
            assert_eq!(owed.len(), 1);
            owed.insert(
                0,
                Demand {
                    issue: 1,
                    by: Holder::Named {
                        slot: 1,
                        receipt: 2,
                    },
                },
            );
        },
        "wrong permissions at break",
        Some("through pen and view"),
    );
}

#[test]
fn each_waiting_argument_counts_exactly_once() {
    reject(
        "19/braces",
        "local",
        |h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 31).unwrap();
            let owed = &mut g.slots[0].demands;
            assert_eq!(owed.len(), 1);
            owed.push(owed[0]);
        },
        "wrong permissions at break",
        None,
    );
}

#[test]
fn every_statement_break_counts_even_after_the_last_use() {
    reject(
        "17/obstacles",
        "before",
        |h| {
            assert_eq!(h.gaps.pop().unwrap().last, 8);
        },
        "missing or extra statement break",
        Some("q is a mutable reference"),
    );
}

#[test]
fn a_break_has_an_exact_prefix_and_an_exact_set_of_columns() {
    reject(
        "19/braces",
        "local",
        |h| {
            let g = h.gaps.iter_mut().find(|g| g.first == 31).unwrap();
            assert_eq!(g.cut, 6);
            g.cut -= 1;
        },
        "wrong permissions at break",
        None,
    );
    reject(
        "17/obstacles",
        "before",
        |h| {
            let g = h.gaps.last_mut().unwrap();
            g.active.pop().unwrap();
            g.slots.pop().unwrap();
        },
        "wrong permissions at break",
        None,
    );
}

#[test]
fn the_supplier_and_the_final_demand_are_obligations_even_between_breaks() {
    reject(
        "17/obstacles",
        "before",
        |h| {
            h.shared.references.get_mut(&5).unwrap().origin = history::Origin::Issue(1);
        },
        "wrong reference",
        None,
    );
    reject(
        "17/obstacles",
        "before",
        |h| {
            // Installation and inspection are on one line with no gap.
            let end = h.shared.ends[0].last_mut();
            assert_eq!(end.after, 6);
            end.after = 5;
        },
        "wrong last demand",
        None,
    );
    reject(
        "17/obstacles",
        "before",
        |h| {
            *h.exit.last_mut().unwrap() = State::Empty;
        },
        "wrong exit state",
        None,
    );
}

// Insert the same error in the proposed and expected prose. Passing
// the vocabulary and the grammar is insufficient without the answer.
fn wrong_words(
    example: &str,
    function: &str,
    change: fn(&mut Contract),
    sentence: &str,
    reason: &str,
) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let r = records.iter().find(|r| r.name == function).unwrap();
        let f = r.written.as_ref().ok().unwrap();
        let mut member = Member::derive(tcx, &file, &Grid::new(&file), r).unwrap();
        let h = member.visits.pop().unwrap();
        let mut c = member.contracts.pop().unwrap();
        assert!(member.visits.is_empty() && member.contracts.is_empty());
        change(&mut c);
        let claim = c
            .columns
            .iter()
            .flat_map(|col| &col.intervals)
            .map(|g| &g.word.claim)
            .find(|claim| claim.say().contains(sentence))
            .expect("missing changed sentence");
        speech::check(claim, &claim.say()).unwrap();
        let err = c.statements(&file, f, &h).unwrap_err();
        assert!(format!("{err:#}").contains(reason), "{err:#}");
    });
}

#[test]
fn an_offer_cannot_be_carried_back_under_a_shadow() {
    use crate::steps::words::Line;
    wrong_words(
        "19/one_statement",
        "hidden",
        |c| {
            let lines = &mut c.columns[1].intervals;
            let Claim::AtBreak(Line::Invalid { hidden: None, .. }, later) =
                lines.last().unwrap().word.claim
            else {
                panic!()
            };
            assert!(later.offers_assignment());
            let rights = lines
                .iter_mut()
                .find_map(|g| match &mut g.word.claim {
                    Claim::AtBreak(
                        Line::Invalid {
                            hidden: Some(_), ..
                        },
                        rights,
                    ) => Some(rights),
                    _ => None,
                })
                .unwrap();
            assert!(!rights.offers_assignment());
            *rights = later;
        },
        "until you assign it a new value, and here r means r₂",
        "wrong offer of reassignment",
    );
}

#[test]
fn a_borrow_is_still_due_when_the_intermediate_pointer_leaves() {
    use crate::steps::words::Line;
    // The compilation has a real storage kill at L8. Both readings
    // must also report the later use independently of that kill.
    reject(
        "19/last_use",
        "across",
        |h| {
            let end = h.shared.ends[0].last_mut();
            let Holder::Storage { last, .. } = &mut end.by else {
                panic!()
            };
            let crate::steps::answer::Requirement::Use(k) = last else {
                panic!()
            };
            assert!(end.after < *k);
            *k = end.after;
        },
        "wrong last demand",
        Some("This borrow ends on L8."),
    );
    wrong_words(
        "19/last_use",
        "across",
        |c| {
            let word = &mut c.columns[2].intervals.last_mut().unwrap().word;
            let Claim::AtBreak(Line::Borrowed { until, .. }, _) = &mut word.claim else {
                panic!()
            };
            assert_eq!(*until, [9]);
            until[0] = 8;
        },
        "What r points to is borrowed mutably by q. This borrow ends on L8.",
        "sentence contradicts the answer",
    );
}

#[test]
fn the_line_vocabulary_never_promises_the_same_value() {
    with_compiler("19/one_statement", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        assert!(p.inventory.iter().all(|e| e.drawn));
        assert!(p
            .timeline_panel
            .contains("x₁ has a value, but here x means x₂"));
        p.timeline_panel = p
            .timeline_panel
            .replace("has a value, but here", "still has its value, but here");
        Document::parse(&p.timeline_panel).unwrap();
        assert!(publish(tcx, &file, &records, p).is_err());
    });
}

#[test]
fn the_name_beside_a_pointer_must_name_the_object_it_reaches() {
    use crate::steps::words::{Line, Referent};
    wrong_words(
        "19/one_statement",
        "changed",
        |c| {
            let word = &mut c.columns[1].intervals[0].word;
            let Claim::AtBreak(Line::MutableReference(_, target), _) = &mut word.claim else {
                panic!()
            };
            assert_eq!(*target, Referent::Local("x₁".into()));
            *target = Referent::Local("x₂".into());
        },
        "x₂ is a mutable reference to x₂.",
        "sentence contradicts the answer",
    );
}

#[test]
fn even_identical_answers_belong_to_one_statement_boundary() {
    reject(
        "19/strokes",
        "same_cut",
        |h| {
            let mut inline = h.gaps.iter_mut().filter(|g| g.inline.is_some());
            let left = inline.next().unwrap();
            let right = inline.next().unwrap();
            assert_eq!((left.cut, &left.slots), (right.cut, &right.slots));
            assert_ne!(left.inline, right.inline);
            std::mem::swap(&mut left.inline, &mut right.inline);
        },
        "wrong permissions at break",
        None,
    );
    reject(
        "4/order",
        "swap",
        |h| {
            let i = h.gaps.iter().position(|g| g.inline.is_some()).unwrap();
            h.gaps.remove(i);
        },
        "missing or extra statement break",
        Some("t owns a String"),
    );
}

#[test]
fn a_value_restored_below_a_stroke_does_not_pay_for_its_hover() {
    with_compiler("4/order", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let draft = || page::render(&file, &records);
        let good = draft();
        let xml = &good.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let m = doc
            .descendants()
            .find(|n| {
                n.attribute("data-rv-kind") == Some("connector")
                    && n.attribute("data-rv-label") == Some("x")
                    && n.attribute("data-rv-line") == Some("26")
            })
            .unwrap();
        let text = m.attribute("data-tooltip-text").unwrap();
        assert_eq!(text, "x moved into keep on L26. It has no value here.");
        let group = &xml[m.range()];
        let reject = |bad: &str, why: &str| {
            let mut p = draft();
            assert_ne!(bad, group);
            p.timeline_panel.replace_range(m.range(), bad);
            Document::parse(&p.timeline_panel).unwrap();
            let err = publish(tcx, &file, &records, p).unwrap_err();
            assert!(format!("{err:#}").contains(why), "{err:#}");
        };
        // Both the title and the structured sentence agree.
        reject(&group.replace(text, "x owns a String."), "wrong sentence");
        reject(&group.replace(text, "You can read x."), "wrong sentence");
        reject(&group.replace("Between", "Gap"), "wrong fact");
        reject(&group.replace("tooltip-trigger", ""), "class");
        reject(
            &group.replace("stroke-width=\"13\"", "stroke-width=\"1\""),
            "lines of column",
        );
        reject(
            &group.replace("data-rv-line-end=\"26\"", "data-rv-line-end=\"27\""),
            "lines of column",
        );
    });
}

#[test]
fn two_identical_sentences_on_one_row_cannot_trade_evidence() {
    with_compiler("19/strokes", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let mut p = page::render(&file, &records);
        let xml = &p.timeline_panel;
        let doc = Document::parse(xml).unwrap();
        let lines: Vec<_> = doc
            .descendants()
            .filter(|n| {
                n.attribute("data-rv-kind") == Some("line")
                    && n.attribute("data-rv-line") == Some("17")
                    && n.attribute("data-rv-line-end") == Some("17")
            })
            .collect();
        let [l, r] = lines[..] else {
            panic!("two inline edits")
        };
        assert_eq!(
            l.attribute("data-tooltip-text"),
            r.attribute("data-tooltip-text")
        );
        let a = l.attribute_node("data-rv-details").unwrap().range();
        let b = r.attribute_node("data-rv-details").unwrap().range();
        let other = xml[b].to_owned();
        assert_ne!(&xml[a.clone()], other);
        p.timeline_panel.replace_range(a, &other);
        let err = publish(tcx, &file, &records, p).unwrap_err();
        assert!(format!("{err:#}").contains("wrong fact"), "{err:#}");
    });
}

#[test]
fn equal_scalar_formats_cannot_exchange_their_producers() {
    reject(
        "everyday/printing_calls",
        "label",
        |h| {
            // Both inputs are usize. Only the format tuple sees
            // them directly, so the two histories can still draw
            // all the same arrows after exchanging them.
            let args = h
                .events
                .iter_mut()
                .find_map(|e| match &mut e.action {
                    history::Action::Call {
                        args,
                        format: Some(_),
                        ..
                    } => Some(args),
                    _ => None,
                })
                .unwrap();
            assert_eq!(args.len(), 3);
            args.swap(0, 1);
        },
        "wrong formatting call",
        Some("len borrows data immutably until it returns."),
    );
}

#[test]
fn a_format_address_before_a_block_cannot_wait_for_the_closing_row() {
    reject(
        "everyday/measure",
        "waiting",
        |h| {
            assert_eq!(h.events[5].row, 20);
            h.events[5].row = 25;
        },
        "wrong address or borrow dot",
        None,
    );
}

// Same type, owner, invocation, row and end. Neither address can
// pay for the other, even when the accounts and the page agree.
#[test]
fn a_field_selection_needs_its_own_operand_and_definition() {
    use crate::steps::written;
    for (change, reason) in [
        (0, "wrong count of field selections"),
        (1, "wrong field identity, spelling or type"),
        (2, "wrong field identity, spelling or type"),
        (3, "wrong format position for field"),
    ] {
        with_compiler("60/field_prints", move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let r = records.iter_mut().find(|r| r.name == "point").unwrap();
            let f = r.written.as_mut().ok().unwrap();
            let written::Action::Evaluate(x) = &mut f.body.statements[0].action else {
                panic!()
            };
            let written::Form::Format { args, .. } = &mut x.form else {
                panic!()
            };
            let alter = |field: &mut Option<history::Selection>| match change {
                0 => *field = None,
                1 => field.as_mut().unwrap().index = 1,
                2 => field.as_mut().unwrap().spelling = "y".into(),
                _ => (),
            };
            let written::FormatInput::Address { field, .. } = &mut args[0] else {
                panic!()
            };
            alter(field);
            let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
            let b = &mut r
                .proof
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .single_mut()
                .observed;
            for h in [a, b] {
                let history::Action::Borrow { field, .. } = &mut h.events[1].action else {
                    panic!()
                };
                alter(field);
                if change == 3 {
                    let history::Action::Call { args, .. } = &mut h.events[4].action else {
                        panic!()
                    };
                    args.swap(0, 1);
                }
            }
            let p = page::render(&file, &records);
            let err = publish(tcx, &file, &records, p).unwrap_err();
            assert!(format!("{err:#}").contains(reason), "{err:#}");
        });
    }
}

#[test]
fn the_whole_loan_does_not_make_a_sibling_the_conflicting_field() {
    use crate::steps::words::Line;
    wrong_words(
        "60/field_prints",
        "expires",
        |c| {
            let member = c.columns[1]
                .intervals
                .iter_mut()
                .find_map(|g| match &mut g.word.claim {
                    Claim::AtBreak(
                        Line::Invalid {
                            cause: crate::steps::words::Change::Formatting(Some(name)),
                            ..
                        },
                        _,
                    ) => Some(name),
                    _ => None,
                })
                .unwrap();
            assert_eq!(member, "name");
            *member = "age".into();
        },
        "user.age was borrowed immutably by the call that ended on L40",
        "sentence contradicts the answer",
    );
}

#[test]
fn the_declaration_supplies_even_the_fields_neither_reader_mentioned() {
    use crate::steps::words::Transfer;
    for change in 0..4 {
        with_compiler("61/records", move |tcx, mut file| {
            let mut records = read(tcx, &mut file);
            evidence(tcx, &file, &mut records, Trace::Page);
            let r = records.iter_mut().find(|r| r.name == "untouched").unwrap();
            assert!(matches!(r.decision, Decision::Inside));
            let a = &mut r.written.as_mut().ok().unwrap().bindings[0].members;
            let b = &mut r.lowered.as_mut().ok().unwrap().roots[0].members;
            assert_eq!(a, b);
            for members in [a, b] {
                match change {
                    0 => {
                        members.remove(1);
                    }
                    1 => members.swap(0, 1),
                    2 => members[2].transfer = Some(Transfer::Copy),
                    _ => members[3].visible = false,
                }
            }
            let p = page::render(&file, &records);
            let err = publish(tcx, &file, &records, p).unwrap_err();
            assert!(
                format!("{err:#}").contains(if change == 0 {
                    "family cost understated"
                } else {
                    "wrong list of children"
                }),
                "{err:#}"
            );
        });
    }
}

#[test]
fn matching_accounts_still_owe_the_actual_occupant_of_each_field() {
    // Omit the intervening installation in the charge for a
    // field, and in the account of a subsequent whole drop.
    reject(
        "71/mail",
        "twice",
        |h| {
            let history::Action::Drop { value, .. } = &mut h.events[7].action else {
                panic!()
            };
            assert_eq!(*value, 5);
            *value = 0;
            h.parts.drops.get_mut(&7).unwrap()[0].receipt = 0;
        },
        "wrong old field",
        None,
    );
    reject(
        "71/mail",
        "below",
        |h| {
            let email = &mut h.parts.drops.get_mut(&5).unwrap()[1];
            assert_eq!(email.receipt, 4);
            email.receipt = 0;
        },
        "wrong remainder",
        None,
    );
    // Both receipts have the same type, declaration and owner.
    reject(
        "71/mail",
        "replace",
        |h| {
            let history::Action::Read { receipt, .. } = &mut h.events[6].action else {
                panic!()
            };
            assert_eq!(*receipt, 5);
            *receipt = 0;
        },
        "wrong or already destroyed field",
        None,
    );
}

#[test]
fn a_field_repair_cannot_release_the_owner_for_a_move() {
    reject(
        "71/mail",
        "below",
        |h| {
            let user = &mut h.gaps[0].slots[0];
            assert_eq!(user.take, Some(false));
            assert_eq!(user.fields[1].take, Some(true));
            user.take = Some(true);
        },
        "wrong permissions at break",
        None,
    );
    reject(
        "71/mail",
        "empty",
        |h| {
            let before = h.parts.remaining[&10].clone();
            assert_eq!(before.len(), 2);
            // Claim both fields present after filling just the email.
            h.parts.remaining.insert(8, before);
        },
        "wrong remainder",
        None,
    );
}

#[test]
fn an_opaque_write_can_change_a_field_without_a_new_local_receipt() {
    reject(
        "71/versions",
        "send",
        |h| {
            let title = h.shared.loans.get_mut(&5).unwrap();
            assert_eq!(title.receipt, 4);
            title.receipt = 0;
        },
        "wrong loan ancestry",
        None,
    );
    reject(
        "71/versions",
        "send",
        |h| {
            let c = h.shared.contents.get_mut(&14).unwrap();
            assert_eq!(c.since, 13);
            c.since = 4;
        },
        "wrong current contents",
        None,
    );
    reject(
        "71/versions",
        "erase",
        |h| {
            let c = h.shared.contents.get_mut(&15).unwrap();
            assert_eq!(c.object.path, vec![1]);
            c.object.path = vec![0];
        },
        "wrong current contents",
        None,
    );
}

#[test]
fn a_sibling_cannot_discharge_an_obligation_on_a_field() {
    fn substitute(h: &mut History) {
        let readers = h.shared.at_reservation.get_mut(&10).unwrap();
        assert!(matches!(
            readers.as_slice(),
            [
                Demand {
                    by: Holder::Named { receipt: 2, .. },
                    ..
                },
                Demand {
                    by: Holder::Named { receipt: 8, .. },
                    ..
                },
            ]
        ));
        readers[1].by = Holder::Named {
            slot: 2,
            receipt: 5,
        };
    }
    reject(
        "72/field_calls",
        "waiting",
        substitute,
        "incomplete group of readers",
        None,
    );
    // Also try a drawable substitution. Here both siblings are
    // really used in the arguments, but only one must release
    // its borrow for activation.
    reject(
        "100/earlier_readers",
        "waiting",
        |h| {
            substitute(h);
            // The proposed supply chain really does reach old.
            // It keeps a different field borrowed.
            h.shared.at_reservation.get_mut(&10).unwrap()[1].issue = 4;
        },
        "incomplete group of readers",
        Some("all borrows p immutably. old borrows p.old immutably."),
    );
    reject(
        "72/side_by_side",
        "direct",
        |h| h.shared.writable.get_mut(&4).unwrap()[1].object.path = vec![0],
        "wrong mutable arguments",
        None,
    );
    reject(
        "72/side_by_side",
        "split",
        |h| h.shared.contents.get_mut(&9).unwrap().since = 7,
        "wrong current contents",
        None,
    );
    reject(
        "72/contacts",
        "send",
        |h| {
            let row = h.gaps.iter_mut().find(|g| g.first == 10).unwrap();
            assert!(!row.slots[0].fields[1].read);
            row.slots[0].fields[1].read = true;
        },
        "wrong permissions at break",
        None,
    );
}
