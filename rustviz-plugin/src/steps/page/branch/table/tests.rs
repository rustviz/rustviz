//! Start with the checked histories, never with a laid-out page.
//! Re-expand the incidence columns on each row. Check the
//! individual drafts against the prescribed parts before joining.
use super::*;
use crate::steps::{compiler_test::with_compiler, evidence, read, Record, Trace};
use stops::Place;

mod comparison;
mod projection;

#[test]
fn alignment_is_a_left_inverse_even_at_the_word_limit() {
    let words = (0..Ways::BITS as usize)
        .map(|n| {
            let mut word = vec![(0, n)];
            if n % 2 == 0 {
                word.push((1, n * 2));
            }
            if n % 3 == 0 {
                word.push((2, n * 3));
            }
            word.push((3, n * 4));
            (Row(n), word)
        })
        .collect::<Vec<_>>();
    let out = align(words.clone()).unwrap();
    assert_eq!(out[0].1.ways, Ways::MAX);
    for (r, word) in words {
        let recovered = out
            .iter()
            .filter_map(|(k, x)| x.get(r).map(|&v| (*k, v)))
            .collect::<Vec<_>>();
        assert_eq!(word, recovered);
    }
    assert!(align([(Row(1), vec![(1, 0), (1, 1)])]).is_err());
    assert!(align([
        (Row(0), vec![(1, 1), (2, 2)]),
        (Row(1), vec![(2, 2), (1, 1)])
    ])
    .is_err());
    assert!(out[1]
        .1
        .unanimous(|r, _| (r.0 != 62).then_some(()))
        .is_none());
}

fn inspect(source: &str, mut look: impl FnMut(&Record, &Table<'_>) + Send) {
    with_compiler(source, move |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        for record in &records {
            if let (Ok(f), Some(Ok(paths)), Some(Ok(_))) =
                (&record.written, &record.values, &record.proof)
            {
                let t = Table::ordinary(&file, f, paths)
                    .unwrap_or_else(|e| panic!("{source} {} {e:#}", record.name));
                comparison::check(&file, record, &t, f);
                look(record, &t);
            }
        }
    })
}

#[test]
fn no_arrival_chooses_the_page_for_another() {
    for source in [
        "21/perhaps",
        "28/either_owner",
        "28/same_address",
        "31/previous_address",
        "66/common_reads",
        "68/changed_base",
        "68/several_ends",
        "68/same_end",
        "68/entrances",
        "68/two_intervals",
        "68/separate_needs",
        "68/teams",
        "68/repeated_borrow",
        "68/on_leaving",
        "68/closing",
        "17/surviving",
        "84/borrowing_a_fresh_title",
        "84/a_title_for_a_call",
        "84/printing_a_number",
        "84/printing_a_book",
        "84/printing_a_reference",
        "84/printing_a_constant",
    ] {
        let mut count = 0;
        inspect(source, |_, _| count += 1);
        assert_ne!(count, 0, "{source}");
    }
}

#[test]
fn one_dot_can_end_one_receipt_and_start_another() {
    let mut seen = false;
    inspect("68/repeated_borrow", |record, t| {
        if record.name == "second" {
            let (&stop, loss) = t.stops.covered.first_key_value().unwrap();
            assert_eq!(loss.ways, 1);
            let old = *loss.get(Row(0)).unwrap();
            let new = *t.stops.installs[&(stop.0, Place::Binding(stop.1))]
                .get(Row(0))
                .unwrap();
            assert!(old < new && !t.stops.lost.contains_key(&stop));
            let h = t.history(Row(0));
            let Action::Write {
                input: history::Input::From(i),
                ..
            } = h.events[new].action
            else {
                panic!()
            };
            assert_eq!(
                h.shared.references[&old].lost,
                Some(history::Loss::Borrow(i))
            );
            seen = true;
        }
    });
    assert!(seen);
}

#[test]
fn each_part_of_a_sentence_has_its_own_arrivals() {
    let mut waiting = false;
    inspect("68/separate_needs", |record, t| {
        if record.name != "waiting" {
            return;
        }
        let (date, q) = t
            .questions
            .0
            .iter()
            .find_map(|(&(date, _), q)| {
                q.holders
                    .keys()
                    .any(|k| k.access.kind == history::BorrowKind::Reserved)
                    .then_some((date, q))
            })
            .expect("no question during argument evaluation");
        let rows = t.crossing(date);
        assert_eq!(rows, 3);
        for (k, holders) in &q.holders {
            match k.access.kind {
                history::BorrowKind::Reserved => assert_eq!(holders.ways, rows),
                history::BorrowKind::Shared => assert_eq!(holders.ways, 1),
                _ => unreachable!(),
            }
        }
        let clauses = q.clauses();
        assert_eq!(clauses.len(), 2);
        let read = clauses
            .iter()
            .find(|c| c.mode.kind == history::BorrowKind::Shared)
            .unwrap();
        assert_eq!(read.support, 1);
        assert_eq!(read.names.len(), 2);
        assert_eq!(read.names[1].1, crate::steps::words::Need::Lifetime);
        waiting = true;
    });
    assert!(waiting);

    let mut arrows = false;
    inspect("68/changed_base", |record, t| {
        if record.name == "maybe" {
            arrows = t
                .payments
                .ends
                .values()
                .flatten()
                .any(|e| e.arrows != 0 && e.arrows != e.debts.ways);
        }
    });
    assert!(arrows);

    let mut ordered = false;
    inspect("68/longer", |record, t| {
        if record.name == "choose" {
            use questions::Target::Name;
            ordered = t.questions.0.values().any(|q| {
                q.targets.keys().copied().eq([Name(0), Name(1)])
                    && q.targets[&Name(0)].ways == 2
                    && q.targets[&Name(1)].ways == 1
            });
        }
    });
    assert!(ordered);

    let mut read = false;
    inspect("66/common_reads", |record, t| {
        if record.name == "score" {
            read = t.marks.charged_reads.iter().any(|&d| {
                let ways = t.crossing(d);
                ways == 3
                    && t.marks.ordinary.contains_key(&d)
                    && t.payments
                        .lost
                        .iter()
                        .any(|(&(at, _), o)| d == at && o.ways != ways)
            });
        }
    });
    assert!(read);
}

#[test]
fn an_entry_can_supply_a_receipt_without_repeating_the_write() {
    with_compiler("68/longer", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let record = records.iter().find(|r| r.name == "choose").unwrap();
        let f = record.written.as_ref().ok().unwrap();
        let paths = record.values.as_ref().unwrap().as_ref().unwrap();
        let mut arrivals = vec![];
        for entry in 0..2 {
            for p in paths.iter() {
                let h = &p.value;
                let first = *h.shared.references.first_key_value().unwrap().0 + 1;
                arrivals.push(Arrival {
                    entry,
                    history: h,
                    first,
                });
            }
        }
        let t = Table::new(&file, f, arrivals).unwrap();
        assert_eq!(t.arrivals.len(), 4);
        let mut bits = 0;
        for (r, a) in t.rows() {
            assert!(t.date(r, Local::Event(a.first - 1)).is_err());
            for e in t.payments.ends.values().flatten() {
                if let Some(&id) = e.debts.get(r) {
                    if a.history.shared.ends[id].issue < a.first {
                        bits |= r.bit();
                    }
                }
            }
        }
        assert_eq!(bits, 15);
        assert!(t
            .columns
            .iter()
            .any(|c| matches!(c.position.role, Operation::Join(_)) && c.visits.ways == 15));
    })
}

#[test]
fn old_issues_from_one_written_site_can_be_due_together() {
    with_compiler("68/several_ends", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let record = records.iter_mut().find(|r| r.name == "duplicate").unwrap();
        let f = record.written.as_ref().ok().unwrap();
        let paths = record.values.as_mut().unwrap().as_mut().unwrap();
        // Model two earlier executions of one borrowing expression.
        // Site identity in a prefix has no bearing on how many
        // obligations it supplies on the way to the call.
        let mut site = None;
        for h in paths.values_mut() {
            for &issue in h.shared.loans.keys() {
                let Action::Borrow { ref mut source, .. } = h.events[issue].action else {
                    unreachable!()
                };
                source.token = *site.get_or_insert(source.token);
            }
        }
        let arrivals = paths
            .iter()
            .enumerate()
            .map(|(entry, p)| Arrival {
                entry,
                first: p.value.turns[0].end,
                history: &p.value,
            })
            .collect();
        let t = Table::new(&file, f, arrivals).unwrap();
        assert!(t
            .columns
            .iter()
            .all(|c| !matches!(c.position.role, Operation::Borrow(_))));
        let [a, b] = t.payments.ends.values().next().unwrap().as_slice() else {
            panic!()
        };
        assert_eq!(a.debts.ways, 3);
        assert_eq!(b.debts.ways, 3);
        assert_eq!(a.owner, b.owner);
        for (r, arrival) in t.rows() {
            let ids = [a.debts.get(r), b.debts.get(r)]
                .map(|x| arrival.history.shared.ends[*x.unwrap()].issue);
            assert!(ids[0] < ids[1] && ids[1] < arrival.first);
        }
    })
}

#[test]
fn a_paid_prefix_does_not_repeat_a_release_or_a_loss() {
    with_compiler("68/repeated_borrow", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let record = records.iter().find(|r| r.name == "second").unwrap();
        let f = record.written.as_ref().ok().unwrap();
        let h = record
            .values
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .single()
            .unwrap();
        let first = *h.shared.references.last_key_value().unwrap().0 + 1;
        let arrivals = vec![Arrival {
            entry: 0,
            first,
            history: h,
        }];
        let t = Table::new(&file, f, arrivals).unwrap();
        assert_eq!(h.shared.ends.len(), 2);
        assert_eq!(t.payments.ends.values().flatten().count(), 1);
        assert!(t.payments.lost.is_empty() && t.stops.covered.is_empty());
        // The new operation is *p += 1. This writes the
        // referent and reads the prefix receipt of p.
        assert_eq!(t.stops.installs.len(), 1);
        let (&(_, place), on) = t.stops.installs.first_key_value().unwrap();
        let id = *on.get(Row(0)).unwrap();
        let Action::Store {
            receipt, target, ..
        } = h.events[id].action
        else {
            panic!()
        };
        assert_eq!(place, Place::Through(target.slot));
        assert!(receipt < first && id >= first);
        assert!(h.shared.references.values().any(|r| r.lost.is_some()));
    })
}

#[test]
fn unrelated_earlier_costs_do_not_decide_a_tie_below_the_join() {
    let mut seen = false;
    inspect("67/retiring_base", |r, t| {
        if r.name != "some" {
            return;
        }
        // The four visits send q to a, t, b, t. A debt to t
        // must wait for both t visits, but that wait belongs
        // to the preceding position. It cannot put b ahead of t.
        let payments = t
            .payments
            .ends
            .values()
            .find(|v| v.len() == 3 && v.iter().all(|e| e.arrows != 0))
            .expect("three alternative returns");
        let debts = payments.iter().map(|e| e.debts.ways).collect::<Vec<_>>();
        assert_eq!(debts, [1, 10, 4]);
        seen = true;
    });
    assert!(seen);
}

#[test]
fn a_shortened_return_still_orders_its_neighbours() {
    use stops::Stop::*;
    let mut seen = 0;
    inspect("68/direct_order", |r, t| {
        if r.name == "pair" {
            return;
        }
        seen += 1;
        let (&at, ends) = t.payments.ends.first_key_value().unwrap();
        let support = ends.iter().map(|e| e.debts.ways).collect::<Vec<_>>();
        // In one row the direct loan precedes the one from b.
        // In the other, the loan of a to p precedes that same
        // direct loan. Neither row alone fixes both orders.
        assert_eq!(support, [2, 3, 1]);
        assert_eq!(ends[0].owner, ends[1].owner);
        assert_ne!(ends[1].owner, ends[2].owner);
        let d = t.packing.returns[&(at, 1)];
        assert_eq!(t.schedule.carrier[&Payment(at, 1)], Ordinary(d.argument));
        assert_eq!(d.argument == d.final_input, r.name == "last");
        let level = t.schedule.at[&d.final_input]
            .iter()
            .find(|l| l.anchor == Ordinary(d.final_input))
            .unwrap();
        let c = &level.columns[&ends[1].owner];
        assert_eq!(c.restored, 3);
        assert_eq!(c.dots, if r.name == "last" { 3 } else { 0 });
    });
    assert_eq!(seen, 2);
}

#[test]
fn at_a_new_entry_a_prefix_issue_can_have_users_without_a_new_payment() {
    with_compiler("68/on_leaving", |tcx, mut file| {
        let mut records = read(tcx, &mut file);
        evidence(tcx, &file, &mut records, Trace::Page);
        let record = records.iter().find(|r| r.name == "vary").unwrap();
        let f = record.written.as_ref().ok().unwrap();
        let paths = record.values.as_ref().unwrap().as_ref().unwrap();
        let arrivals = paths
            .iter()
            .enumerate()
            .map(|(entry, p)| Arrival {
                entry,
                history: &p.value,
                first: *p.value.shared.at_retirement.keys().next().unwrap(),
            })
            .collect();
        let t = Table::new(&file, f, arrivals).unwrap();
        assert_eq!(t.consequences.storage.len(), 1);
        let (&(date, slot), retirement) = t.consequences.storage.first_key_value().unwrap();
        assert_eq!(t.crossing(date), 15);
        assert_eq!(retirement.objects.ways, 15);
        assert_eq!(retirement.runs.ways, 7);
        assert_eq!(retirement.needed.len(), 2);
        for column in retirement.needed.values() {
            assert_eq!(column.ways, 15);
            assert!(!column.get(Row(3)).unwrap().value);
        }
        for (r, a) in t.rows() {
            projection::retirement(&t, r, slot, retirement);
            assert!(retirement
                .objects
                .get(r)
                .unwrap()
                .sources
                .keys()
                .all(|&i| i < a.first));
        }
    })
}
