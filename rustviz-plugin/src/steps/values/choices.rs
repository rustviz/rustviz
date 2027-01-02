//! An end belongs to an arriving issue, while use of a named
//! carrier is a question about *all* continuations. Do this before
//! equating the answers to one proposed edit on different arrivals.
use super::*;

mod edits;
use std::collections::{BTreeMap, BTreeSet};

type Sites = BTreeMap<usize, super::super::Site>;

/// A transfer of a named address is a constraint on the whole body.
/// This is independent of the actual object selected on one visit.
/// Keep the edge even on a visit supplying a parameter or a literal.
#[derive(Default)]
struct Transfers {
    locals: BTreeMap<Slot, BTreeSet<Slot>>,
    result: BTreeSet<Slot>,
}

impl Transfers {
    fn collect(f: &Function, paths: &Paths<History>) -> Check<Self> {
        let mut graph = Self::default();
        for path in paths.iter() {
            let h = &path.value;
            for (id, event) in h.events.iter().enumerate() {
                let (input, to) = match event.action {
                    Write {
                        input: Input::From(k),
                        ..
                    } => {
                        let Some(r) = h.shared.references.get(&id) else {
                            continue;
                        };
                        // Opening a stored address sheds the outer
                        // index loan. Its inner edges are in enclosed.
                        if r.origin == Origin::Element(k) {
                            continue;
                        }
                        (k, Some(r.slot))
                    }
                    Return {
                        input: Input::From(k),
                    } if f.result.is_reference() => (k, None),
                    _ => continue,
                };
                for operand in h.shared.contributors(input) {
                    let from = match h.events[operand].action {
                        Read { source, .. } => source.slot,
                        Borrow { source, access, .. } if access.through => source.slot,
                        Borrow { .. } => continue,
                        ref a if a.reference_element().is_some() => continue,
                        _ => return Err(Error::Carrier),
                    };
                    if let Some(slot) = to {
                        graph.locals.entry(from).or_default().insert(slot);
                    } else {
                        graph.result.insert(from);
                    }
                }
            }
        }
        Ok(graph)
    }

    // Even a transfer without a public issue can tie a local
    // to the incoming lifetime. Follow the assignments back.
    fn caller_bound(&self, f: &Function) -> BTreeSet<Slot> {
        let mut from = BTreeMap::<_, Vec<_>>::new();
        for (&src, next) in &self.locals {
            for &dst in next {
                from.entry(dst).or_default().push(src);
            }
        }
        let mut pending = (0..f.parameters)
            .filter(|&s| f.bindings[s].ty.is_reference())
            .collect::<Vec<_>>();
        pending.extend(&self.result);
        let mut tied = BTreeSet::new();
        while let Some(s) = pending.pop() {
            if tied.insert(s) {
                pending.extend(from.get(&s).into_iter().flatten().copied());
            }
        }
        tied.retain(|&s| f.bindings[s].ty.is_mutable_reference());
        tied
    }

    // The IDs in this closure belong exclusively to h. Alternative
    // assignments can make cycles, even with no loop in the function.
    fn reaching(&self, shared: &Shared) -> BTreeMap<Slot, BTreeSet<Id>> {
        let mut pending: Vec<_> = shared
            .references
            .values()
            .flat_map(|r| {
                shared
                    .obligations(r.origin)
                    .into_iter()
                    .map(move |i| (r.slot, i))
            })
            .collect();
        let mut reached = BTreeMap::<Slot, BTreeSet<Id>>::new();
        while let Some((slot, i)) = pending.pop() {
            if reached.entry(slot).or_default().insert(i) {
                if let Some(next) = self.locals.get(&slot) {
                    pending.extend(next.iter().map(|&dest| (dest, i)));
                }
            }
        }
        reached
    }
}

// Times at the same cut. An entry is strictly before the first
// event of the new arm. A break on a later line can still be at
// the same cut as the dispatch.
type Date = (Id, usize, usize);

fn insertion(g: &Gap) -> Date {
    (g.cut, g.first, g.inline.unwrap_or(0))
}

fn event(k: Id) -> Date {
    (k, usize::MAX, usize::MAX)
}

fn entrance(turns: &[Turn], turn: usize) -> Date {
    let t = &turns[turn];
    (t.start, t.fork.test.last, t.fork.test.end)
}

fn date(turns: &[Turn], at: Requirement) -> Date {
    match at {
        Requirement::Caller => event(usize::MAX),
        Requirement::Use(k) => event(k),
        Requirement::Entrance { turn } => entrance(turns, turn),
    }
}

// Liveness is for a slot, even before its first receipt or
// following a move. A new definition, not a move, cuts it off.
struct Name {
    slot: Slot,
    receipt: Option<Id>,
    uses: Vec<(Id, Site)>,
}

type Names = BTreeMap<Id, Name>;
type Tests = BTreeMap<Vec<usize>, BTreeMap<Id, Sites>>;

fn uses(f: &Function, h: &History, tests: &mut Tests) -> Check<Names> {
    let mut names = Names::new();
    let mut current = BTreeMap::new();
    for (id, e) in h.events.iter().enumerate() {
        let (slot, token) = match e.action {
            Empty { slot }
            | Enter { slot }
            | Write {
                target: Place { slot, .. },
                ..
            } => {
                if f.bindings[slot].ty.has_lifetimes() {
                    let receipt = (!matches!(e.action, Empty { .. })).then_some(id);
                    names.insert(
                        id,
                        Name {
                            slot,
                            receipt,
                            uses: vec![],
                        },
                    );
                    current.insert(slot, id);
                }
                continue;
            }
            Read { source, .. }
            | Borrow { source, .. }
            | Load { source, .. }
            | Store { target: source, .. }
            | DropThrough { target: source, .. }
            | Mention { source, .. } => (source.slot, source.token),
            Inspect { slot, .. } => (slot, f.bindings[slot].token),
            _ => continue,
        };
        if f.bindings.get(slot).is_some_and(|b| b.ty.has_lifetimes()) {
            let birth = current.get(&slot).ok_or(Error::Carrier)?;
            names
                .get_mut(birth)
                .ok_or(Error::Carrier)?
                .uses
                .push((id, token));
        }
    }
    // The local numbering through the dispatch is common to every
    // continuation of this prefix. Later installations must not give
    // liveness to an earlier, empty declaration.
    let mut prefix = Vec::new();
    for t in &h.turns {
        let demand = tests.entry(prefix.clone()).or_default();
        prefix.push(t.arm);
        for (&birth, n) in names.range(..t.start) {
            for &(k, token) in n.uses.iter().rev() {
                if k < t.start {
                    break;
                }
                demand.entry(birth).or_default().insert(token.start, token);
            }
        }
    }
    Ok(names)
}

#[derive(Clone, Copy)]
struct Stretch {
    // (start, until]. The installation itself does not use the
    // incoming lifetime, but its right hand side may do so.
    start: Id,
    until: Requirement,
    by: Holder,
}

type Intervals = BTreeMap<Id, Vec<Stretch>>;
type Supplies = BTreeMap<Slot, BTreeSet<Id>>;

struct Schedule {
    intervals: Intervals,
    entries: BTreeMap<(Id, usize), Vec<Departed>>,
    later: BTreeMap<Id, usize>,
}

fn keeper(h: &History, slot: Slot, receipt: Option<Id>, i: Id) -> Holder {
    if let Some(id) = receipt.filter(|&id| h.shared.carries(id, i)) {
        return Holder::Named { slot, receipt: id };
    }
    Holder::Lifetime {
        slot,
        receipt,
        argument: None,
    }
}

impl Schedule {
    fn named(h: &History, names: Names, tests: &Tests, supply: &Supplies) -> Self {
        let mut later = BTreeMap::new();
        let mut prefix = Vec::new();
        let mut edges = BTreeMap::new();
        for (turn, t) in h.turns.iter().enumerate() {
            for (&birth, sites) in &tests[&prefix] {
                edges.insert(birth, (turn, sites));
                if h.shared
                    .references
                    .get(&birth)
                    .is_some_and(|r| !h.shared.obligations(r.origin).is_empty())
                    || h.shared.enclosed.contains_key(&birth)
                {
                    later.insert(birth, turn);
                }
            }
            prefix.push(t.arm);
        }
        let mut entries = BTreeMap::<_, Vec<_>>::new();
        let mut intervals = Intervals::new();
        for (start, n) in names {
            let last = n.uses.last().map(|&(k, _)| k);
            let edge = edges
                .get(&start)
                .filter(|(turn, _)| last.is_none_or(|k| k < h.turns[*turn].start));
            let mut needed = supply.get(&n.slot).cloned().unwrap_or_default();
            if let Some(held) = h.shared.enclosed.get(&start) {
                needed.extend(&held.issues);
            }
            for i in needed {
                let until = if let Some(&(turn, sites)) = edge {
                    entries.entry((i, turn)).or_default().push(Departed {
                        slot: n.slot,
                        receipt: n.receipt,
                        uses: sites.values().copied().collect(),
                    });
                    Requirement::Entrance { turn }
                } else if let Some(k) = last {
                    Requirement::Use(k)
                } else {
                    continue;
                };
                let by = keeper(h, n.slot, n.receipt, i);
                intervals
                    .entry(i)
                    .or_default()
                    .push(Stretch { start, until, by });
            }
        }
        for v in entries.values_mut() {
            v.sort_by_key(|d| (d.slot, d.receipt));
        }
        Self {
            intervals,
            entries,
            later,
        }
    }

    // A reference result is available as the operation completes.
    // The saved inputs have to meet that exact boundary. Starting
    // the next interval at Call would leave a gap after Complete.
    fn from(h: &History, input: Id) -> Id {
        enclosed::start(&h.events, input)
    }

    // A saved input keeps all its requirements until the call. This
    // remains true when a pointer was copied from a different source
    // here and the inclusion comes from another arm.
    fn operands(&mut self, h: &History, supply: &Supplies) -> Check<()> {
        for (id, e) in h.events.iter().enumerate() {
            if let Some(k) = e.action.installation_or_copy() {
                let place = h
                    .shared
                    .references
                    .get(&id)
                    .filter(|r| r.origin != Origin::Element(k));
                let mut required = if let Some(r) = place {
                    h.shared.obligations(r.origin)
                } else if h.shared.results.contains_key(&k) {
                    // Only the use of the outer address is due here.
                    h.shared.obligations(Origin::Result(k))
                } else {
                    continue;
                };
                for input in h.shared.contributors(k) {
                    if let Read { source, .. } | Borrow { source, .. } = h.events[input].action {
                        if let Some(others) = supply.get(&source.slot) {
                            required.extend(others);
                        }
                    }
                }
                for i in required {
                    let by = match place {
                        Some(r) => keeper(h, r.slot, Some(id), i),
                        None => Holder::Element { call: k },
                    };
                    self.intervals.entry(i).or_default().push(Stretch {
                        start: Self::from(h, k),
                        until: Requirement::Use(id),
                        by,
                    });
                }
            }
            match e.action {
                Complete { call } => {
                    let Call { ref args, .. } = h.events[call].action else {
                        return Err(Error::Carrier);
                    };
                    for arg in args {
                        let Input::From(operand) = *arg.address(&h.events) else {
                            continue;
                        };
                        let actual = h
                            .shared
                            .arguments
                            .get(&operand)
                            .into_iter()
                            .flat_map(|w| h.shared.kept(w))
                            .collect::<BTreeSet<_>>();
                        let mut inputs = BTreeMap::new();
                        for i in actual {
                            inputs.insert(i, Holder::Argument { operand, call });
                        }
                        for input in h.shared.contributors(operand) {
                            if let Read {
                                source, receipt, ..
                            }
                            | Borrow {
                                source, receipt, ..
                            } = h.events[input].action
                            {
                                for &i in supply.get(&source.slot).into_iter().flatten() {
                                    inputs.entry(i).or_insert(Holder::Lifetime {
                                        slot: source.slot,
                                        receipt: Some(receipt),
                                        argument: Some((operand, call)),
                                    });
                                }
                            }
                        }
                        for (i, by) in inputs {
                            self.intervals.entry(i).or_default().push(Stretch {
                                start: Self::from(h, operand),
                                until: Requirement::Use(id),
                                by,
                            });
                        }
                    }
                }
                _ => (),
            }
        }
        // An inner position of a saved value lasts through the
        // same consumer as the value itself. A named receipt was
        // already considered with all its continuations above.
        for (&first, held) in &h.shared.enclosed {
            if matches!(held.by, Holder::Named { receipt, .. } if receipt == first) {
                continue;
            }
            for &issue in &held.issues {
                if issue <= held.last {
                    self.intervals.entry(issue).or_default().push(Stretch {
                        start: enclosed::start(&h.events, first),
                        until: Requirement::Use(held.last),
                        by: held.by,
                    });
                }
            }
        }
        for &issue in &h.shared.returned {
            self.intervals.entry(issue).or_default().push(Stretch {
                start: issue,
                until: Requirement::Caller,
                by: Holder::Result,
            });
        }
        for blocks in self.intervals.values_mut() {
            blocks.sort_by_key(|s| s.start);
        }
        Ok(())
    }

    fn inputs(&mut self, f: &Function, h: &History, supply: &Supplies) -> Check<()> {
        for (&slot, issues) in supply.range(..f.parameters) {
            let end = h
                .events
                .iter()
                .rposition(|e| matches!(e.action,Retire { slot: s } if s==slot))
                .ok_or(Error::Carrier)?;
            for &issue in issues {
                self.intervals.entry(issue).or_default().push(Stretch {
                    start: issue,
                    until: Requirement::Use(end),
                    by: Holder::Parameter { slot },
                });
            }
        }
        Ok(())
    }

    // A loan starts once. A disjoint later component of the same
    // region does not start it again. Find the rightmost point of
    // the component touching the actual issue. Later arguments at
    // an equal end supersede earlier ones.
    fn ends(&mut self, f: &Function, h: &History) -> Check<Vec<LoanEnd>> {
        let stops = h
            .events
            .iter()
            .enumerate()
            .filter_map(|(k, e)| {
                if let Retire { slot } = e.action {
                    (slot >= f.parameters).then_some((slot, k))
                } else {
                    None
                }
            })
            .collect::<BTreeMap<_, _>>();
        // Replacements cut the *restriction* rooted in this
        // particular receipt. A prior move does not cut demand.
        let mut previous = BTreeMap::new();
        let mut reset = BTreeMap::new();
        for (&k, r) in &h.shared.references {
            if let Some(old) = previous.insert(r.slot, k) {
                reset.insert(old, k);
            }
        }
        let mut ends = vec![];
        for (&issue, loan) in &h.shared.loans {
            let mut through = event(issue);
            let mut last = None;
            for s in self.intervals.get(&issue).ok_or(Error::Carrier)? {
                if event(s.start) > through {
                    break;
                }
                let at = date(&h.turns, s.until);
                if at >= through {
                    through = at;
                    last = Some(s);
                }
            }
            let s = last.ok_or(Error::Carrier)?;
            let slot = loan.owner;
            if let Some(&at) = reset.get(&loan.receipt).filter(|&&k| event(k) <= through) {
                ends.push(LoanEnd::used(
                    issue,
                    at,
                    Holder::Replaced {
                        slot,
                        last: s.until,
                    },
                ));
            } else if let Some(&at) = stops.get(&slot).filter(|&&k| event(k) < through) {
                ends.push(LoanEnd::used(
                    issue,
                    at,
                    Holder::Storage {
                        slot,
                        last: s.until,
                    },
                ));
            } else {
                match s.until {
                    Requirement::Caller => continue,
                    Requirement::Use(k) => ends.push(LoanEnd::used(issue, k, s.by)),
                    Requirement::Entrance { turn } => ends.push(LoanEnd {
                        issue,
                        point: End::Entry {
                            turn,
                            departed: self.entries.remove(&(issue, turn)).ok_or(Error::Carrier)?,
                        },
                    }),
                }
            }
        }
        ends.sort_by_key(|e| (e.at(&h.turns), e.issue));
        Ok(ends)
    }
}

struct Active<'a> {
    turns: &'a [Turn],
    intervals: &'a Intervals,
    shared: &'a Shared,
}

impl Active<'_> {
    fn reasons(&self, issue: Id, cut: Date) -> impl Iterator<Item = Holder> + '_ {
        self.intervals[&issue].iter().filter_map(move |s| {
            (event(s.start) < cut && cut <= date(self.turns, s.until)).then_some(s.by)
        })
    }

    /// At retirement a restriction on *p and a restriction on
    /// the object it denotes can have different carriers. A loan
    /// of the latter can even be live without a reborrow here.
    fn retirements(&self, f: &Function, events: &[Event]) -> BTreeMap<Id, AcrossStorage> {
        let mut out = BTreeMap::new();
        let ends = self
            .shared
            .ends
            .iter()
            .map(|e| (e.issue, e.at(self.turns)))
            .collect::<BTreeMap<_, _>>();
        let mut latest = BTreeMap::new();
        for (id, e) in events.iter().enumerate() {
            if let Some(r) = self.shared.references.get(&id) {
                latest.insert(r.slot, r.origin);
            }
            let Retire { slot } = e.action else { continue };
            if slot < f.parameters {
                continue;
            }
            let mut alive = BTreeSet::new();
            // A returned address can keep several fresh inputs
            // borrowed. A later reborrow retains the whole set.
            if let Some(origin) = latest.get(&slot) {
                for &head in origin.issues(&self.shared.results) {
                    for root in self.shared.roots(head) {
                        if ends.get(&root).is_none_or(|&end| end >= (id, usize::MAX)) {
                            alive.insert(root);
                        }
                    }
                }
            }
            for end in &self.shared.ends {
                if matches!(end.last(), Some(u) if u.after == id && matches!(u.by, Holder::Storage { .. }))
                {
                    alive.insert(end.issue);
                }
            }
            for issue in alive {
                let mut users = self
                    .reasons(issue, event(id))
                    .filter(|by| {
                        // A block tail in flight is a reason for the
                        // issue but cannot name a future installation.
                        !matches!(*by, Holder::Named { receipt, .. }
                        | Holder::Lifetime { receipt: Some(receipt), argument: None, .. }
                        if receipt >= id)
                    })
                    .collect::<Vec<_>>();
                users.sort_unstable();
                out.entry(id)
                    .or_insert_with(BTreeMap::new)
                    .insert(issue, users);
            }
        }
        out
    }

    // All reasons for each active restriction. A definition in
    // flight has no break until its delivery.
    fn at(&self, cut: Date) -> Check<BTreeMap<Slot, Vec<Demand>>> {
        let mut seen = BTreeMap::<_, Vec<_>>::new();
        let end = self
            .shared
            .ends
            .iter()
            .map(|e| (e.issue, e.at(self.turns)))
            .collect::<BTreeMap<_, _>>();
        for &issue in self.shared.loans.keys() {
            if event(issue) >= cut || end.get(&issue).is_some_and(|&at| (cut.0, cut.2) > at) {
                continue;
            }
            let owner = self.shared.loans[&issue].owner;
            for by in self.reasons(issue, cut) {
                if matches!(by,Holder::Named{receipt,..}
                        |Holder::Lifetime{receipt:Some(receipt),argument:None,..} if event(receipt)>=cut)
                {
                    return Err(Error::Carrier);
                }
                seen.entry(owner).or_default().push(Demand { issue, by });
            }
        }
        for list in seen.values_mut() {
            list.sort_by_key(|d| (d.by, std::cmp::Reverse(d.issue)));
            list.dedup();
        }
        Ok(seen)
    }
}

pub(super) fn resolve(
    f: &Function,
    paths: &mut Paths<History>,
    hits: Vec<carriers::ConflictsAt>,
) -> Check<()> {
    enclosed::requirements(f, paths)?;
    let transfers = Transfers::collect(f, paths)?;
    let caller_bound = transfers.caller_bound(f);
    let mut tests = Tests::new();
    let mut names = Vec::new();
    for p in paths.iter() {
        names.push(uses(f, &p.value, &mut tests)?);
    }
    let mut checks = Vec::new();
    for ((h, names), obstacles) in paths.values_mut().zip(names).zip(hits) {
        h.shared.caller_bound.clone_from(&caller_bound);
        let supply = transfers.reaching(&h.shared);
        for slot in &transfers.result {
            if let Some(issues) = supply.get(slot) {
                h.shared.returned.extend(issues);
            }
        }
        let mut schedule = Schedule::named(h, names, &tests, &supply);
        schedule.inputs(f, h, &supply)?;
        schedule.operands(h, &supply)?;
        h.shared.ends = schedule.ends(f, h)?;
        h.shared.carried = schedule.later;
        enclosed::obstructions(
            f,
            &h.turns,
            &h.events,
            &mut h.shared,
            &h.closes,
            &obstacles.hits,
            &obstacles.removed,
        );
        // The intermediate value before its installation never
        // occupies a slot at an editable break.
        h.shared
            .enclosed
            .retain(|&k, held| !matches!(held.by, Holder::Named {receipt,..} if receipt!=k));
        let active = Active {
            turns: &h.turns,
            intervals: &schedule.intervals,
            shared: &h.shared,
        };
        let access = |d: &Demand| match h.events[d.issue].action {
            Borrow { access, .. } => access,
            _ => unreachable!(),
        };
        for g in &mut h.gaps {
            let mut held = active.at(insertion(g))?;
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                a.invalid = invalidation(f, &h.shared, a.state, g.cut, g.first, g.inline);
                if a.invalid.is_some() {
                    a.exclusive = false;
                    a.read = false;
                    if let Some(t) = &mut a.take {
                        *t = false;
                    }
                    if let Some(t) = &mut a.through {
                        t.read = false;
                        t.write = false;
                    }
                }
                let Some(demands) = held.remove(&slot) else {
                    continue;
                };
                a.exclusive = false;
                if let Some(t) = &mut a.take {
                    *t = false
                }
                a.read &= demands.iter().all(|d| {
                    h.shared.at_cut(access(d), d.issue, g.cut).kind != BorrowKind::Mutable
                });
                a.assign &= demands.iter().all(|d| access(d).through);
                if let Some(t) = &mut a.through {
                    t.read = a.read;
                    t.write = false;
                }
                a.demands = demands;
            }
            // A fresh place can still have a saved argument here.
            // Its address has no spelling at this insertion point.
            held.retain(|_, ds| {
                !ds.iter()
                    .all(|d| matches!(h.events[d.issue].action, Lend { .. }))
            });
            if !held.is_empty() {
                return Err(Error::Carrier);
            }
        }
        let mut earlier = BTreeMap::new();
        for (id, e) in h.events.iter().enumerate() {
            if let Borrow {
                source,
                access:
                    Access {
                        kind: BorrowKind::Reserved,
                        ..
                    },
                ..
            } = e.action
            {
                if let Some(readers) = active.at(event(id))?.remove(&source.slot) {
                    if readers.iter().any(|d| {
                        access(d).kind != BorrowKind::Shared
                            || !matches!(
                                d.by,
                                Holder::Named { .. } | Holder::Lifetime { argument: None, .. }
                            )
                    }) {
                        return Err(Error::Carrier);
                    }
                    earlier.insert(id, readers);
                }
            }
        }
        h.shared.at_retirement = active.retirements(f, &h.events);
        h.shared.at_reservation = earlier;
        checks.push(edits::required(
            f,
            h,
            &obstacles.hits,
            &schedule.intervals,
            supply,
        )?);
    }
    meet(paths);
    edits::check(paths, &checks)
}

#[test]
fn global_transfers_preserve_both_directions_even_when_only_one_value_has_a_loan() {
    // Both p→q and q→p are written. On this visit p is installed
    // from an input and q has two public issues on its actual path.
    let mut shared = Shared::default();
    let plain = Origin::Parameter(1);
    shared.references.insert(2, Reference::new(2, plain));
    let later = Origin::Issue(6);
    shared.loans.insert(
        4,
        Loan {
            owner: 0,
            receipt: 0,
            parents: vec![],
        },
    );
    shared
        .references
        .insert(5, Reference::new(5, Origin::Issue(4)));
    shared.loans.insert(
        6,
        Loan {
            owner: 5,
            receipt: 5,
            parents: vec![4],
        },
    );
    shared.references.insert(7, Reference::new(3, later));
    let arcs = Transfers {
        locals: BTreeMap::from([
            (2, BTreeSet::from([3, 8])),
            (3, BTreeSet::from([2])),
            (9, BTreeSet::from([2])),
        ]),
        ..Transfers::default()
    };
    let reaching = arcs.reaching(&shared);
    let both = BTreeSet::from([4, 6]);
    assert_eq!(reaching[&2], both);
    assert_eq!(reaching[&3], both);
    assert_eq!(reaching[&8], both);
    assert_eq!(reaching[&5], BTreeSet::from([4]));
    assert!(!reaching.contains_key(&9));
    assert!(shared.obligations(plain).is_empty());
    assert_eq!(shared.obligations(later), both);
}
