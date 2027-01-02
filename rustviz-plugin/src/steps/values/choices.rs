//! An end belongs to an arriving issue, while use of a named
//! carrier is a question about *all* continuations. Do this before
//! equating the answers to one proposed edit on different arrivals.
use super::*;

mod edits;
pub(super) mod iteration;
use std::collections::{BTreeMap, BTreeSet};

type Sites = BTreeMap<usize, super::super::Site>;

/// A transfer of a named address is a constraint on the whole body.
/// This is independent of the actual object selected on one visit.
/// Keep the edge even on a visit supplying a parameter or a literal.
#[derive(Default)]
struct Transfers(BTreeMap<Slot, BTreeSet<Slot>>);

impl Transfers {
    fn collect(paths: &Paths<History>) -> Check<Self> {
        let mut graph = Self::default();
        for path in paths.iter() {
            graph.observe(&path.value)?;
        }
        Ok(graph)
    }

    fn observe(&mut self, h: &History) -> Check<()> {
        for (&receipt, r) in &h.shared.references {
            let Write {
                input: Input::From(k),
                ..
            } = h.events[receipt].action
            else {
                continue;
            };
            for operand in h.shared.contributors(k) {
                let from = match h.events[operand].action {
                    Read { source, .. } => source.slot,
                    Borrow { source, access, .. } if access.through => source.slot,
                    Borrow { .. } => continue,
                    _ => return Err(Error::Carrier),
                };
                self.0.entry(from).or_default().insert(r.slot);
            }
        }
        Ok(())
    }

    // Even a transfer without a public issue can tie a local
    // to the incoming lifetime. Follow the assignments back.
    fn caller_bound(&self, f: &Function) -> BTreeSet<Slot> {
        let mut from = BTreeMap::<_, Vec<_>>::new();
        for (&src, next) in &self.0 {
            for &dst in next {
                from.entry(dst).or_default().push(src);
            }
        }
        let mut pending = (0..f.parameters)
            .filter(|&s| f.bindings[s].ty.is_mutable_reference())
            .collect::<Vec<_>>();
        let mut tied = BTreeSet::new();
        while let Some(s) = pending.pop() {
            if tied.insert(s) {
                pending.extend(from.get(&s).into_iter().flatten().copied());
            }
        }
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
                if let Some(next) = self.0.get(&slot) {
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
        Requirement::Use(k) | Requirement::Across { cut: k } => event(k),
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

fn uses(
    f: &Function,
    h: &History,
    tests: &mut Tests,
    future: Option<&BTreeMap<Slot, Sites>>,
) -> Check<Names> {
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
                if f.bindings[slot].ty.is_reference() {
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
        if f.bindings.get(slot).is_some_and(|b| b.ty.is_reference()) {
            let birth = current.get(&slot).ok_or(Error::Carrier)?;
            names
                .get_mut(birth)
                .ok_or(Error::Carrier)?
                .uses
                .push((id, token));
        }
    }
    // A suspension is a right boundary of this word. In the
    // interval calculation only, it sorts after every real use.
    // Nothing at that index is ever paid as a use or an end.
    if let Some(future) = future {
        for (slot, sites) in future {
            if let Some(n) = current.get(slot).and_then(|k| names.get_mut(k)) {
                n.uses
                    .extend(sites.values().map(|&site| (h.events.len(), site)));
            }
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
    if let Some(id) = receipt {
        if h.shared
            .obligations(h.shared.references[&id].origin)
            .contains(&i)
        {
            return Holder::Named { slot, receipt: id };
        }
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
                if let Some(r) = h.shared.references.get(&birth) {
                    if !h.shared.obligations(r.origin).is_empty() {
                        later.insert(birth, turn);
                    }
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
            for &i in supply.get(&n.slot).into_iter().flatten() {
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
        if matches!(h.events[input].action, Call { .. })
            && input > 0
            && matches!(h.events[input-1].action, Complete { call } if call == input)
        {
            input - 1
        } else {
            input
        }
    }

    // A saved input keeps all its requirements until the call. This
    // remains true when a pointer was copied from a different source
    // here and the inclusion comes from another arm.
    fn operands(&mut self, f: &Function, h: &History, supply: &Supplies) -> Check<()> {
        for (id, e) in h.events.iter().enumerate() {
            match e.action {
                Write {
                    input: Input::From(k),
                    ..
                } => {
                    let place = h.shared.references.get(&id);
                    let mut required = if let Some(r) = place {
                        h.shared.obligations(r.origin)
                    } else if h.shared.results.contains_key(&k) {
                        // A scalar access through the Index result.
                        h.shared.obligations(Origin::Result(k))
                    } else {
                        continue;
                    };
                    // Returning into a place and completing the arguments
                    // touch at one instruction. Its other region inputs
                    // can continue an existing loan without contributing
                    // to the address returned by this signature.
                    if let Call { path, .. } = h.events[k].action {
                        for slot in f.result_places.inputs(path) {
                            required.extend(supply.get(&slot).into_iter().flatten());
                        }
                    }
                    for input in h.shared.contributors(k) {
                        if let Read { source, .. } | Borrow { source, .. } = h.events[input].action
                        {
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
                Complete { call } => self.arguments(f, h, supply, id, call)?,
                _ => (),
            }
        }
        for blocks in self.intervals.values_mut() {
            blocks.sort_by_key(|s| s.start);
        }
        Ok(())
    }

    // Only actual suppliers can justify an arrow. A separate reason
    // covers the interval that a saved place needs on this path.
    fn arguments(
        &mut self,
        f: &Function,
        h: &History,
        supply: &Supplies,
        id: Id,
        call: Id,
    ) -> Check<()> {
        let Call { ref args, .. } = h.events[call].action else {
            return Err(Error::Carrier);
        };
        let mut accounted = BTreeSet::new();
        for arg in args {
            let Input::From(saved) = *arg else { continue };
            // A literal in a choice supplies no address. Its
            // temporary still has a lifetime on the way out.
            let operand = match *arg.address(&h.events) {
                Input::From(k) => k,
                Input::Constant => saved,
                _ => continue,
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
            accounted.extend(inputs.keys().copied());
            for (i, by) in inputs {
                self.intervals.entry(i).or_default().push(Stretch {
                    start: Self::from(h, operand),
                    until: Requirement::Use(id),
                    by,
                });
            }
            // Only supply a missing reason. A private join
            // never takes the credit from an earlier input.
            let mut temporary = |slot, start| {
                for &i in supply.get(&slot).into_iter().flatten() {
                    if accounted.insert(i) {
                        self.intervals.entry(i).or_default().push(Stretch {
                            start,
                            until: Requirement::Use(id),
                            by: Holder::Temporary {
                                operand: saved,
                                call,
                            },
                        });
                    }
                }
            };
            if let Call { path, .. } = h.events[operand].action {
                for slot in f.result_places.inputs(path) {
                    temporary(slot, Self::from(h, operand));
                }
            }
            if let Save { choice, .. } = h.events[saved].action {
                for slot in f.result_places.choice(choice) {
                    temporary(slot, saved);
                }
            }
        }
        Ok(())
    }

    fn inputs(&mut self, f: &Function, h: &History, supply: &Supplies) -> Check<()> {
        for (&slot, issues) in supply.range(..f.parameters) {
            let end = h
                .events
                .iter()
                .rposition(|e| matches!(e.action,Retire { slot: s } if s==slot))
                .or_else(|| {
                    h.piece
                        .as_ref()
                        .filter(|p| p.to.is_some())
                        .map(|_| h.events.len())
                })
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
    fn ends(&mut self, h: &History, incoming: Option<&BTreeSet<Id>>) -> Check<Vec<LoanEnd>> {
        let stops = h
            .events
            .iter()
            .enumerate()
            .filter_map(|(k, e)| {
                if let Retire { slot } = e.action {
                    Some((slot, k))
                } else {
                    None
                }
            })
            .collect::<BTreeSet<_>>();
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
            if h.shared.returned == Some(issue) {
                continue;
            }
            // The prefix already established uninterrupted demand
            // through its last edge, including alternatives of old
            // tests that are absent from this suffix.
            let mut through = if incoming.is_some_and(|open| open.contains(&issue)) {
                (h.first(), 0, 0)
            } else {
                event(issue)
            };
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
            let last = if s.until == Requirement::Use(h.events.len()) {
                Requirement::Across {
                    cut: h.events.len(),
                }
            } else {
                s.until
            };
            let death = stops
                .range((slot, issue + 1)..=(slot, usize::MAX))
                .next()
                .map(|&(_, k)| k);
            if let Some(&at) = reset
                .get(&loan.receipt)
                .filter(|&&k| event(k) <= through && death.is_none_or(|d| k < d))
            {
                ends.push(LoanEnd::used(issue, at, Holder::Replaced { slot, last }));
            } else if let Some(at) = death.filter(|&k| event(k) < through) {
                ends.push(LoanEnd::used(issue, at, Holder::Storage { slot, last }));
            } else {
                match s.until {
                    Requirement::Across { .. } => return Err(Error::Carrier),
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
    fn retirements(
        &self,
        f: &Function,
        events: &[Event],
        first: Id,
    ) -> BTreeMap<Id, AcrossStorage> {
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
            if id < first || slot < f.parameters {
                continue;
            }
            let mut alive = BTreeSet::new();
            // A returned address can keep several fresh inputs
            // borrowed. A later reborrow retains the whole set.
            if let Some(origin) = latest.get(&slot) {
                for &head in origin.issues(&self.shared.results) {
                    for root in self.shared.roots(head) {
                        if ends.get(&root).is_some_and(|&d| d >= (id, usize::MAX)) {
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
        for end in &self.shared.ends {
            let issue = end.issue;
            if event(issue) >= cut || (cut.0, cut.2) > end.at(self.turns) {
                continue;
            }
            let owner = self.shared.loans[&issue].owner;
            // A temporary lifetime can keep the chain connected,
            // but adds no occurrence of a named or passed address.
            let visible = self
                .reasons(issue, cut)
                .any(|by| !matches!(by, Holder::Temporary { .. }));
            for by in self.reasons(issue, cut) {
                if visible && matches!(by, Holder::Temporary { .. }) {
                    continue;
                }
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
        }
        Ok(seen)
    }
}

fn pay(
    f: &Function,
    h: &mut History,
    names: Names,
    tests: &Tests,
    transfers: &Transfers,
    incoming: Option<&BTreeSet<Id>>,
) -> Check<(Intervals, Supplies)> {
    h.shared.caller_bound = transfers.caller_bound(f);
    let supply = transfers.reaching(&h.shared);
    let mut schedule = Schedule::named(h, names, tests, &supply);
    schedule.inputs(f, h, &supply)?;
    schedule.operands(f, h, &supply)?;
    h.shared.ends = schedule.ends(h, incoming)?;
    if let Some(arrived) = incoming {
        let prefix = h.first();
        h.shared
            .ends
            .retain(|end| end.issue >= prefix || arrived.contains(&end.issue));
        if h.shared.ends.iter().any(|end| end.at(&h.turns).0 < prefix) {
            return Err(Error::Carrier);
        }
    }
    h.shared.carried = schedule.later;
    let active = Active {
        turns: &h.turns,
        intervals: &schedule.intervals,
        shared: &h.shared,
    };
    let access = |d: &Demand| match h.events[d.issue].action {
        Borrow { access, .. } => access,
        _ => unreachable!(),
    };
    let structural = h
        .piece
        .iter_mut()
        .flat_map(|p| p.cuts.iter_mut().map(|b| &mut b.gap));
    for g in h.gaps.iter_mut().chain(structural) {
        let mut held = active.at(insertion(g))?;
        for (&slot, a) in g.active.iter().zip(&mut g.slots) {
            let Some(demands) = held.remove(&slot) else {
                continue;
            };
            a.exclusive = false;
            if let Some(t) = &mut a.take {
                *t = false
            }
            a.read &= demands
                .iter()
                .all(|d| access(d).kind != BorrowKind::Mutable);
            a.assign &= demands.iter().all(|d| access(d).through);
            if let Some(t) = &mut a.through {
                t.read = a.read;
                t.write = false;
            }
            a.demands = demands;
        }
        if !held.is_empty() {
            return Err(Error::Carrier);
        }
    }
    let mut earlier = BTreeMap::new();
    for (id, e) in h.events.iter().enumerate().skip(h.first()) {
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
    h.shared.at_retirement = active.retirements(f, &h.events, h.first());
    h.shared.at_reservation = earlier;
    Ok((schedule.intervals, supply))
}

pub(super) fn resolve(
    f: &Function,
    paths: &mut Paths<History>,
    hits: Vec<carriers::Hits>,
) -> Check<()> {
    let transfers = Transfers::collect(paths)?;
    let mut tests = Tests::new();
    let mut names = Vec::new();
    for p in paths.iter() {
        names.push(uses(f, &p.value, &mut tests, None)?);
    }
    let mut checks = Vec::new();
    for ((h, names), obstacles) in paths.values_mut().zip(names).zip(hits) {
        let (intervals, supply) = pay(f, h, names, &tests, &transfers, None)?;
        checks.push(edits::required(f, h, &obstacles, &intervals, supply, None)?);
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
    let arcs = Transfers(BTreeMap::from([
        (2, BTreeSet::from([3, 8])),
        (3, BTreeSet::from([2])),
        (9, BTreeSet::from([2])),
    ]));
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
