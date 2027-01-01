//! Deliberate errors upstream of the painter. Make the same edit
//! to both accounts and, when the history is drawable, ask the
//! actual publication gate about a page made from that account.
use super::*;
use history::{Demand, Holder, Loss, State, Through};

fn reject(example: &str, name: &str, edit: fn(&mut History), reason: &str, sentence: Option<&str>) {
    with_compiler(example, |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        publish(tcx, &file, &records, page::render(&file, &records)).unwrap();
        let r = records.iter_mut().find(|r| r.name == name).unwrap();
        let a = r.values.as_mut().unwrap().as_mut().unwrap().single_mut();
        let proof = r.proof.as_mut().unwrap().as_mut().unwrap().single_mut();
        let b = &mut proof.observed;
        edit(a);
        edit(b);
        assert_eq!(a, b);
        let err = if let Some(text) = sentence {
            let draft = page::render(&file, &records);
            assert!(draft.inventory.iter().any(|e| e.name == name && e.drawn));
            assert!(draft.timeline_panel.contains(text), "{text}");
            publish(tcx, &file, &records, draft).unwrap_err()
        } else {
            Facts::check(&file, r.written.as_ref().ok().unwrap(), proof)
                .err()
                .expect("accepted changed history")
        };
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
            let end = &mut h.shared.ends[0];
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
        "wrong format argument",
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
