//! Restrict the table to a single arrival and compare with
//! the original history, including every demand.
use super::*;

pub(super) fn row(t: &Table<'_>, r: Row, file: &File) {
    continuations(t, r);
    let a = t.arrivals[r.0];
    let h = a.history;
    let actual = t
        .columns
        .iter()
        .filter_map(|c| c.visits.get(r).map(|&l| (c.position, l)))
        .collect::<Vec<_>>();
    assert_eq!(actual, a.positions(file).unwrap());
    for (k, consumer) in t.delivery.consumers[r.0].iter().enumerate() {
        if let delivery::Use::Build(i, n) = *consumer {
            let Action::Build { ref fields, .. } = h.events[i].action else {
                unreachable!()
            };
            let history::Element::Produced(j) = fields[n].element else {
                unreachable!()
            };
            let expected = match h.events[j].action {
                Action::Save {
                    input: history::Input::From(p),
                    ..
                } => p,
                _ => j,
            };
            assert_eq!(k, expected);
        }
    }
    let mut bills = actual
        .iter()
        .filter_map(|(_, l)| match *l {
            Local::Event(i) => Some(i),
            _ => None,
        })
        .collect::<Vec<_>>();
    for (&(date, s), paid) in &t.payments.destroyed {
        if let Some(&k) = paid.get(r) {
            assert!(matches!(h.events[k].action, Action::Drop {
                    cause: history::Cause::Replace(j) | history::Cause::Exit(j), ..
                } if s == j));
            assert_eq!(t.date(r, Local::Event(k)).unwrap(), date);
            bills.push(k);
        }
    }
    bills.sort_unstable();
    assert!(bills.into_iter().eq(a.first..h.events.len()));
    for (&(date, s), states) in &t.consequences.leaving {
        if let Some(state) = states.get(r) {
            assert_eq!(*state, h.exit[s]);
            assert_eq!(
                t.structure.closes[&date]
                    .iter()
                    .filter(|&&slot| slot == s)
                    .count(),
                1
            );
        }
    }
    for (&date, slots) in &t.structure.closes {
        assert!(t.packing.departures[&date].iter().flatten().eq(slots));
    }
    let paid = t
        .payments
        .ends
        .values()
        .flatten()
        .filter_map(|end| end.debts.get(r))
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(paid, t.payments.ordered[r.0]);
    let mut seen = BTreeSet::new();
    let mut previous = None;
    for &k in &paid {
        let end = &h.shared.ends[k];
        let when = end.at(&h.turns);
        assert!(previous.is_none_or(|p| p <= when));
        previous = Some(when);
        let mut ancestors = BTreeSet::from([end.issue]);
        while let Some(child) = ancestors.pop_last() {
            let pending = h.shared.arguments.get(&child);
            for parent in h.shared.loans[&child].parents.iter().copied().chain(
                pending
                    .into_iter()
                    .flat_map(|a| a.issues.iter().copied().skip(1)),
            ) {
                assert!(parent < child);
                let other = t.payments.until[r.0][&parent];
                if h.shared.ends[other].at(&h.turns) == when {
                    assert!(!seen.contains(&other));
                }
                ancestors.insert(parent);
            }
        }
        assert!(seen.insert(k));
    }
    assert_eq!(paid.len(), h.shared.ends.len());
    for (&date, ends) in &t.payments.ends {
        if t.crossing(date) & r.bit() == 0 {
            continue;
        }
        let local = t.columns[date].visits.get(r).unwrap();
        let when = match *local {
            Local::Event(i) => (i, usize::MAX),
            Local::Entrance(i) => (h.turns[i].start, h.turns[i].fork.test.end),
            _ => unreachable!(),
        };
        for e in ends {
            assert_eq!(e.arrows & !e.debts.ways, 0);
            assert_eq!(e.debts.ways & !t.crossing(date), 0);
            let owner = match e.owner {
                marks::Port::Binding(s) => s,
                marks::Port::Temporary(d) => {
                    if let Some(&id) = e.debts.get(r) {
                        let issue = h.shared.ends[id].issue;
                        assert!(matches!(h.events[issue].action, Action::Lend { .. }));
                        assert_eq!(t.date(r, Local::Event(issue)).unwrap(), d);
                    }
                    continue;
                }
                _ => panic!("a release needs a place"),
            };
            for through in [false, true] {
                let covers = |x: &&history::LoanEnd| {
                    let Action::Borrow { source, access, .. } = h.events[x.issue].action else {
                        assert!(matches!(h.events[x.issue].action, Action::Lend { .. }));
                        return false;
                    };
                    (x.issue, usize::MAX) <= when
                        && x.at(&h.turns) > when
                        && source.slot == owner
                        && access.through == through
                };
                let remaining = h
                    .shared
                    .ends
                    .iter()
                    .filter(covers)
                    .map(|x| x.issue)
                    .collect::<BTreeSet<_>>();
                let ids = t
                    .consequences
                    .remaining
                    .get(&(date, owner, through))
                    .and_then(|o| o.get(r));
                assert!(remaining.iter().eq(ids.into_iter().flatten()));
            }
        }
    }
    let losses = h
        .shared
        .references
        .iter()
        .filter_map(|(&k, x)| x.lost.map(|_| k))
        .collect::<Vec<_>>();
    let mut found = t
        .payments
        .lost
        .values()
        .filter_map(|o| o.get(r))
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    found.sort_unstable();
    assert_eq!(losses, found);
    for (i, gap) in h.gaps.iter().enumerate() {
        let at = t.date(r, Local::Question(i)).unwrap();
        for (&s, answer) in gap.active.iter().zip(&gap.slots) {
            let q = &t.questions.0[&(at, s)];
            assert_eq!(q.answers.ways, t.crossing(at));
            assert_eq!(*q.answers.get(r).unwrap(), answer);
            assert_eq!(
                q.empty & r.bit() != 0,
                answer.state == history::State::Empty
            );
            assert_eq!(
                q.rights,
                answer.permissions(h.shared.caller_bound.contains(&s))
            );
            assert_eq!(q.hidden, answer.hidden_by);
            assert_eq!(q.extension.as_ref(), answer.interference.as_deref());
            assert_eq!(
                q.losses.values().filter(|o| o.get(r).is_some()).count(),
                usize::from(answer.invalid.is_some())
            );
            assert_eq!(
                q.last.values().filter(|o| o.get(r).is_some()).count(),
                usize::from(!answer.demands.is_empty())
            );
            let mut demands = answer.demands.clone();
            for support in q.holders.values().filter_map(|o| o.get(r)) {
                for d in &support.witnesses {
                    let i = demands.iter().position(|x| x == d).unwrap();
                    demands.swap_remove(i);
                }
            }
            assert!(demands.is_empty());
        }
    }
}

// Use the histories in the forward direction. In particular a
// next assignment is a continuation of a particular end.
fn continuations(t: &Table<'_>, r: Row) {
    use history::{End, Holder};
    let h = t.history(r);
    let date = |k| t.date(r, Local::Event(k)).unwrap();
    let mut pending = BTreeMap::new();
    let mut storage = BTreeSet::new();
    for e in &h.shared.ends {
        let when = e.at(&h.turns);
        let mut follow = |at, slot| {
            let next = h.events.iter().enumerate().find_map(|(i, event)| {
                if let Action::Write { target, .. } = event.action {
                    if (i, usize::MAX) > when && slot == target.slot {
                        return Some(i);
                    }
                }
                None
            });
            pending.insert((at, slot), next);
        };
        match &e.point {
            End::Entry { turn, departed } => {
                for p in departed {
                    follow(t.date(r, Local::Entrance(*turn)).unwrap(), p.slot);
                }
            }
            End::Use(u) => match u.by {
                Holder::Named { slot, .. }
                | Holder::Lifetime {
                    slot,
                    argument: None,
                    ..
                } => follow(date(u.after), slot),
                Holder::Storage { slot, .. } => {
                    storage.insert((slot, e.issue));
                }
                _ => {}
            },
        }
    }
    for (&key, writes) in &t.consequences.next {
        if let Some(&k) = writes.get(r) {
            assert_eq!(pending.remove(&key), Some(k));
        }
    }
    assert!(pending.is_empty());
    for (&(at, s), ends) in &t.consequences.storage {
        retirement(t, r, s, ends);
        if let Some(survives) = ends.runs.get(r) {
            assert!(t.structure.closes[&at].contains(&s));
            for &i in &survives.issues {
                assert!(storage.remove(&(s, i)));
            }
        }
    }
    assert!(storage.is_empty());
    let mut readers = h
        .shared
        .at_reservation
        .iter()
        .flat_map(|(&i, ds)| ds.iter().map(move |d| (date(i), *d)))
        .collect::<Vec<_>>();
    for (&(at, slot), o) in &t.consequences.readers {
        for d in o.get(r).into_iter().flatten() {
            let i = readers.iter().position(|x| *x == (at, *d)).unwrap();
            let (Holder::Named { slot: s, .. } | Holder::Lifetime { slot: s, .. }) =
                readers.swap_remove(i).1.by
            else {
                panic!()
            };
            assert_eq!(s, slot);
        }
    }
    assert!(readers.is_empty());
}

// The payment domain can be smaller than the object domain.
// Project the latter and the full relation from user to issues.
pub(super) fn retirement(t: &Table<'_>, r: Row, s: Slot, ends: &storage::Retirement) {
    use crate::steps::words::KeptBy;
    use history::Holder;
    let h = t.history(r);
    let actual = h
        .shared
        .at_retirement
        .range(t.arrivals[r.0].first..)
        .find(|&(&k, _)| matches!(h.events[k].action, Action::Retire{slot} if slot==s));
    let o = ends.objects.get(r);
    let mut users = ends
        .needed
        .iter()
        .filter_map(|(k, ds)| ds.get(r).map(|d| (*k, d.issues.clone())))
        .collect::<BTreeMap<_, _>>();
    if let Some((_, reasons)) = actual {
        let obj = o.unwrap();
        assert!(obj.sources.keys().eq(reasons.keys()));
        let mut places = BTreeSet::new();
        for &k in reasons.keys() {
            for i in h.shared.roots(k) {
                let loan = &h.shared.loans[&i];

                let owner = match h.shared.references.get(&loan.receipt) {
                    Some(reference) => {
                        let history::Origin::Parameter(s) = reference.origin else {
                            panic!()
                        };
                        s
                    }
                    None => loan.owner,
                };

                places.insert((owner, loan.owner));
            }
        }
        assert_eq!(places, obj.bases);
        for (&k, ds) in reasons {
            let Action::Borrow { source, .. } = h.events[k].action else {
                panic!()
            };
            assert_eq!(obj.sources[&k], source.token);
            let names = ds
                .iter()
                .map(|d| match *d {
                    Holder::Named { slot, .. }
                    | Holder::Lifetime {
                        slot,
                        argument: None,
                        ..
                    }
                    | Holder::Parameter { slot } => KeptBy::Name(slot),
                    Holder::Argument { call, .. }
                    | Holder::Lifetime {
                        argument: Some((_, call)),
                        ..
                    } => {
                        let Action::Call { path, .. } = h.events[call].action else {
                            panic!()
                        };
                        KeptBy::Call(path.start)
                    }
                    _ => panic!(),
                })
                .collect::<BTreeSet<_>>();
            for name in names {
                assert!(users.get_mut(&name).unwrap().remove(&k));
            }
        }
    } else {
        assert!(o.is_none());
    }
    assert!(users.values().all(BTreeSet::is_empty));
}
