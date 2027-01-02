//! Check the individual drafts against the schedule.
//! The page reader gets none of these computed premises.
use super::super::super::{describe, Body, Fact, Port as Old};
use super::*;
use marks::{Port, Shape};
use stops::Stop;

pub(super) fn check(file: &File, record: &Record, t: &Table<'_>, f: &Function) {
    let plan = &t.labels;
    for (r, a) in t.rows() {
        let h = a.history;
        projection::row(t, r, file);
        let b = describe::body(file, record.owner, record.heading, f, t.view(r.0));
        let date = |k| t.date(r, Local::Event(k)).unwrap();
        let mut ports = (0..f.bindings.len())
            .map(|s| (s, Port::Binding(s)))
            .collect::<BTreeMap<_, _>>();
        for turn in &h.turns {
            let extent = turn.fork.extent;
            if let Some(place) = plan
                .places
                .get(&extent.bounds())
                .filter(|p| p.slot >= f.bindings.len())
            {
                ports.insert(place.slot, Port::Saved(extent.into()));
            }
            if let Some(s) = plan.tested.get(&extent.bounds()).and_then(|p| p.slot) {
                ports.insert(s, Port::Tested(extent.into()));
            }
        }
        for dot in b.moments.iter().flat_map(|m| &m.dots) {
            if let Some(i) = dot.drop {
                if matches!(
                    h.events[i].action,
                    Action::Drop {
                        cause: history::Cause::Discard,
                        ..
                    }
                ) {
                    ports.insert(dot.slot, Port::Temporary(date(i)));
                } else if let Action::EndTemporary { value, .. } = h.events[i].action {
                    let issue = h.events[..i]
                        .iter()
                        .position(
                            |e| matches!(e.action, Action::Lend { value: j, .. } if j == value),
                        )
                        .unwrap();
                    ports.insert(dot.slot, Port::Temporary(date(issue)));
                }
            }
        }
        let port = |p| match p {
            Old::Column(s) => ports[&s],
            Old::Function(i) => Port::Function(date(i)),
            Old::Build(i, _) => Port::Build(date(i)),
            Old::Caller => Port::Caller,
            Old::Literal => Port::Literal,
        };
        let disputed = changes(t, r, &b, &record.name);
        let mut want = BTreeMap::new();
        for (&at, &shape) in &t.marks.ordinary {
            let Some(&local) = t.columns[at].visits.get(r) else {
                continue;
            };
            let key = match local {
                Local::Event(k) | Local::Literal(k) => Fact::Event(k),
                Local::Element(k, n) => Fact::Element(k, n),
                _ => unreachable!(),
            };
            assert!(want.insert(key, (at, shape)).is_none());
        }
        let mut direct = BTreeMap::new();
        let mut paid = BTreeMap::new();
        let mut positions = BTreeMap::new();
        let mut payments = BTreeMap::new();
        for (j, m) in b.moments.iter().enumerate() {
            let mut seen = BTreeSet::new();
            let mut anchor = None;
            for w in m
                .dots
                .iter()
                .flat_map(|d| &d.words)
                .chain(m.arrow.iter().map(|a| &a.word))
                .chain(m.signs.iter().flat_map(|s| &s.words))
            {
                let k = match w.fact {
                    Fact::Direct(i, id) => {
                        payments.insert(id, j);
                        direct.insert(id, date(i));
                        Fact::Event(i)
                    }
                    Fact::Event(i)
                        if matches!(
                            h.events[i].action,
                            Action::DropThrough { .. }
                                | Action::Drop {
                                    cause: history::Cause::Replace(_),
                                    ..
                                }
                        ) =>
                    {
                        continue
                    }
                    Fact::Event(_) | Fact::Element(..) => w.fact,
                    Fact::Release(id) => {
                        payments.insert(id, j);
                        paid.insert(id, m.arrow.is_some());
                        continue;
                    }
                    Fact::Storage(i, n) => {
                        for id in i..i + n {
                            payments.insert(id, j);
                            paid.insert(id, false);
                        }
                        continue;
                    }
                    Fact::TestEnd(..) => Fact::Event(m.dots[0].drop.unwrap()),
                    Fact::End(_) | Fact::Function(_) | Fact::ResultType(_) => continue,
                    _ => panic!("unexpected evidence {:?}", w.fact),
                };
                if !seen.insert(k) {
                    continue;
                }
                let (at, shape) = want
                    .remove(&k)
                    .unwrap_or_else(|| panic!("extra mark {k:?} on row {r:?} of {}", record.name));
                positions.insert(at, j);
                if !t.packing.products.contains_key(&at) {
                    assert!(
                        anchor.replace((at, shape)).is_none(),
                        "two independent marks combined in {} {r:?}",
                        record.name
                    );
                }
            }
            if seen.is_empty() {
                continue;
            }
            let (at, shape) =
                anchor.unwrap_or_else(|| panic!("no free anchor {seen:?} in {}", record.name));
            assert_eq!(
                m.arrow.as_ref().is_some_and(|a| a.continuation),
                t.packing.chains.contains(&at),
                "call chain in {} {r:?}",
                record.name
            );
            let original = match &m.arrow {
                Some(a) => Shape::Transfer {
                    from: port(a.from),
                    to: port(a.to),
                    moved: a.moved,
                },
                None if !m.dots.is_empty() => Shape::At(ports[&m.dots[0].slot]),
                None => Shape::At(port(m.signs[0].port)),
            };
            assert_eq!(
                shape, original,
                "{}, {:?} {:?}",
                record.name, r, t.columns[at].position
            );
        }
        assert!(want.is_empty(), "missing in {} {r:?} {want:?}", record.name);
        for (&at, &to) in &t.packing.products {
            if t.columns[at].visits.get(r).is_none() {
                continue;
            }
            assert_eq!(
                positions[&at], positions[&to],
                "packing in {} {r:?}",
                record.name
            );
        }
        for (&at, ends) in &t.payments.ends {
            for (n, e) in ends.iter().enumerate() {
                if let Some(&id) = e.debts.get(r) {
                    if let Some(joined) = t.packing.returns.get(&(at, n)) {
                        assert_eq!(direct.remove(&id), Some(joined.argument));
                        assert!(positions[&joined.argument] <= positions[&joined.final_input]);
                    } else {
                        assert_eq!(
                            paid.remove(&id),
                            Some(e.arrows & r.bit() != 0),
                            "arrow in {} {r:?}",
                            record.name
                        );
                    }
                }
            }
        }
        assert!(direct.is_empty() && paid.is_empty());
        levels(t, r, &b, &ports, positions, payments, disputed);
        for ends in t.payments.ends.values() {
            for e in ends {
                if e.arrows & r.bit() != 0 {
                    let id = *e.debts.get(r).unwrap();
                    let actual = b
                        .moments
                        .iter()
                        .filter_map(|m| m.arrow.as_ref())
                        .find(|x| x.word.fact == Fact::Release(id));
                    if let Some(arrow) = actual {
                        assert_eq!(Some(port(arrow.from)), e.from);
                        assert_eq!(port(arrow.to), e.owner);
                    }
                }
            }
        }
    }
}

fn changes(t: &Table<'_>, r: Row, b: &Body, name: &str) -> Vec<(Stop, Slot, Id)> {
    let h = t.history(r);
    let date = |i| t.date(r, Local::Event(i)).unwrap();
    let mut receipts = vec![];
    let mut drops = vec![];
    let mut invalid = BTreeMap::new();
    for (s, col) in b.columns.iter().enumerate() {
        for (&receipt, &k) in &col.invalid {
            invalid.entry(k).or_insert_with(Vec::new).push((receipt, s));
        }
    }
    let mut disputed = vec![];
    let mut covered = vec![];
    let mut all = h
        .shared
        .references
        .iter()
        .filter_map(|(&id, x)| x.lost.map(|loss| (id, (x.slot, loss))))
        .collect::<BTreeMap<_, _>>();
    for dot in b.moments.iter().flat_map(|m| &m.dots) {
        let mut costs = vec![];
        for fact in dot.dates() {
            costs.extend(invalid.remove(&fact).into_iter().flatten());
        }
        if costs.is_empty() && dot.install.is_none() && dot.drop.is_none() {
            continue;
        }
        let stop = match dot.payment() {
            Fact::Direct(k, _) => stops::Stop::Ordinary(date(k)),
            Fact::Event(k) => {
                stops::Stop::Ordinary(*t.dates[r.0].get(&Local::Literal(k)).unwrap_or(&date(k)))
            }
            Fact::End(slot) => t
                .consequences
                .leaving
                .iter()
                .find_map(|(&(d, s), states)| {
                    (s == slot && states.get(r).is_some()).then_some(stops::Stop::Departure(d, s))
                })
                .unwrap(),
            Fact::Release(id) => t
                .payments
                .ends
                .iter()
                .find_map(|(&d, ends)| {
                    ends.iter()
                        .position(|e| e.debts.get(r) == Some(&id))
                        .map(|n| stops::Stop::Payment(d, n))
                })
                .unwrap(),
            Fact::TestEnd(..) => continue,
            other => panic!("unpaid stop {other:?}"),
        };
        let target = if dot.through {
            Place::Through(dot.slot)
        } else {
            Place::Binding(dot.slot)
        };
        for (k, s) in costs {
            assert_eq!(all.remove(&k).unwrap().0, s);
            disputed.push((stop, s, k));
        }
        if let Some(k) = dot.install {
            receipts.push((stop, target, k));
            // Every loss, including one with no cut in the old
            // drawing, needs independent evidence of its date.
            if let Action::Write {
                input: history::Input::From(i),
                ..
            } = h.events[k].action
            {
                if dot.payment() == Fact::Event(i) {
                    if let Some((&old, &(s, cause))) =
                        all.range(..k).rev().find(|(_, (s, _))| *s == dot.slot)
                    {
                        use history::Loss::*;
                        if matches!(cause, Borrow(j) | SharedBorrow(j) if i == j) {
                            assert!(!b.columns[s].invalid.contains_key(&old));
                            all.remove(&old);
                            covered.push((stop, s, old));
                        }
                    }
                }
            }
        }
        if let Some(k) = dot.drop {
            if !matches!(
                h.events[k].action,
                Action::Drop {
                    cause: history::Cause::Discard,
                    ..
                } | Action::EndTemporary { .. }
            ) {
                drops.push((stop, target, k));
            }
        }
    }
    assert!(
        invalid.is_empty() && all.is_empty(),
        "unpaid losses {all:?}"
    );
    covered.sort_unstable();
    receipts.sort_unstable();
    drops.sort_unstable();
    disputed.sort_unstable();
    fn project<T: Copy>(r: Row, m: &BTreeMap<(Stop, T), On<Id>>) -> Vec<(Stop, T, Id)> {
        m.iter()
            .filter_map(|(&(stop, s), o)| o.get(r).map(|&i| (stop, s, i)))
            .collect::<Vec<_>>()
    }
    assert_eq!(
        receipts,
        project(r, &t.stops.installs),
        "installations in {} {r:?}",
        name
    );
    assert_eq!(
        drops,
        project(r, &t.stops.drops),
        "destructions in {} {r:?}",
        name
    );
    assert_eq!(covered, project(r, &t.stops.covered));
    let expected = t
        .stops
        .lost
        .iter()
        .flat_map(|(&(stop, s), o)| o.get(r).into_iter().flatten().map(move |&i| (stop, s, i)))
        .collect::<Vec<_>>();
    assert_eq!(disputed, expected, "obstacles in {} {r:?}", name);

    disputed
}

// Pay for every level and each changing column, including a
// return on another input and an undotted loss on another name.
fn levels(
    t: &Table<'_>,
    r: Row,
    b: &Body,
    ports: &BTreeMap<Slot, Port>,
    mut positions: BTreeMap<Date, usize>,
    mut payments: BTreeMap<Id, usize>,
    losses: Vec<(Stop, Slot, Id)>,
) {
    let mut closings = BTreeMap::new();
    for (index, m) in b.moments.iter().enumerate() {
        for dot in &m.dots {
            if let Fact::End(s) = dot.payment() {
                assert!(closings.insert(s, index).is_none());
            }
        }
    }
    let mut touched = BTreeSet::new();
    for (&at, levels) in &t.schedule.at {
        let passing = t.crossing(at);
        if passing & r.bit() == 0 {
            continue;
        }
        for level in levels {
            assert!(level.parts.contains(&level.anchor));
            let mut names = BTreeSet::new();
            let mut index = None;
            for &p in &level.parts {
                let paid = match p {
                    Stop::Ordinary(d) => positions.remove(&d).unwrap(),
                    Stop::Departure(_, s) => {
                        names.insert(s);
                        closings.remove(&s).unwrap()
                    }
                    Stop::Payment(d, n) => {
                        let Some(id) = t.payments.ends[&d][n].debts.get(r) else {
                            continue;
                        };
                        payments.remove(id).unwrap()
                    }
                };
                assert_eq!(*index.get_or_insert(paid), paid, "group {:?}", level.parts);
            }
            let mut dots = BTreeSet::new();
            let mut restores = BTreeSet::new();
            if let Some(i) = index {
                touched.insert(i);
                let m = &b.moments[i];
                for dot in &m.dots {
                    if !names.is_empty() && !names.contains(&dot.slot) {
                        continue;
                    }
                    dots.insert(ports[&dot.slot]);
                }
                if let Some(a) = &m.arrow {
                    restores.extend(a.returns.iter().map(|&(s, _)| ports[&s]));
                }
            }
            let mut cuts = losses
                .iter()
                .filter_map(|&(p, s, _)| level.parts.contains(&p).then_some(Port::Binding(s)))
                .collect::<BTreeSet<_>>();
            for (&p, contact) in &level.columns {
                let dot = dots.remove(&p);
                let lost = cuts.remove(&p);
                let restore = restores.remove(&p);
                assert_eq!(contact.dots & r.bit() != 0, dot, "{p:?} {:?}", level.parts);
                assert_eq!(contact.lost & r.bit() != 0, lost);
                assert_eq!(contact.restored & r.bit() != 0, restore);
                let after = contact
                    .outgoing(passing, |v| (v, false), |v| Ok((v, true)))
                    .unwrap();
                assert_eq!(after.ways, passing);
                assert_eq!(after.get(r), Some(&(r, dot || lost || restore)));
            }
            assert!(
                dots.is_empty() && cuts.is_empty() && restores.is_empty(),
                "unpaid effects {dots:?} {cuts:?} {restores:?} at {:?}",
                level.parts
            );
        }
    }
    assert!(positions.is_empty() && payments.is_empty() && closings.is_empty());
    assert_eq!(touched.len(), b.moments.len());
}
