//! Read lifetime requirements of stored products directly from the
//! compiler's local types and the definition/use relations. An operand
//! appearing in a later position of a list is identified by its actual
//! scratch, even when another operand has exactly the same origin.
use super::*;
use crate::steps::vectors::instructions::{Arm, Program};
use rustc_middle::mir::TerminatorKind as T;

/// A waiting address occupies a field, even for a literal and even
/// on a visit on which its set of local obligations is empty.
pub(super) struct Position {
    build: Id,
    index: usize,
    consume: usize,
}

impl Position {
    pub(super) fn waits_for(
        &self,
        h: &History,
        last: usize,
        contains: impl Fn(Site) -> bool,
    ) -> bool {
        let Build { ref fields, .. } = h.events[self.build].action else {
            return false;
        };
        self.consume == last
            && fields
                .iter()
                .skip(self.index + 1)
                .any(|f| contains(f.field.expression))
    }
}

/// A single private place, even when it both carries a direct loan and
/// has requirements from the lifetime positions of a selected value.
pub(super) struct Saved {
    pub(super) position: Holder,
    // Which indices this particular evaluation can name. Keep the
    // full set of compiler requirements separately for liveness.
    pub(super) indices: BTreeSet<usize>,
}

impl Saved {
    pub(super) fn supplier(&self, events: &[Event]) -> Option<Holder> {
        match self.position {
            Holder::Argument { operand, call } => {
                let Input::From(source) = *Input::From(operand).address(events) else {
                    return None;
                };
                Some(Holder::Argument {
                    operand: source,
                    call,
                })
            }
            other => Some(other),
        }
    }
}

pub(super) struct Period {
    pub local: Local,
    pub first: usize,
    pub last: usize,
    pub receipt: Option<Id>,
}

impl Period {
    pub fn live(&self, step: usize) -> bool {
        self.first <= step && step <= self.last
    }
}

impl Walk<'_, '_> {
    // For each use find the latest reaching definition on the
    // ordinary chain. A drop is in var_dropped_at, never a use.
    fn periods(&mut self, h: &mut History, raw: &PoloniusInput) -> Check<()> {
        let table = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?;
        let steps: BTreeMap<_, _> = self
            .path
            .iter()
            .enumerate()
            .map(|(i, &loc)| (table.mid_index(loc), i))
            .collect();
        let mut definitions = BTreeMap::<Local, BTreeSet<usize>>::new();
        for &(l, p) in &raw.var_defined_at {
            if let Some(&i) = steps.get(&p) {
                definitions.entry(l).or_default().insert(i + 1);
            }
        }
        let mut last = BTreeMap::<(Local, usize), usize>::new();
        for &(l, p) in &raw.var_used_at {
            let Some(&i) = steps.get(&p) else { continue };
            if !self.interior.contains_key(&l) {
                continue;
            }
            let start = definitions
                .get(&l)
                .and_then(|defs| defs.range(..=i).next_back())
                .copied()
                .unwrap_or(0);
            let end = last.entry((l, start)).or_default();
            *end = (*end).max(i);
        }
        let mut receipts = BTreeMap::new();
        for (receipt, event) in h.events.iter().enumerate() {
            let (slot, first) = match event.action {
                Enter { slot } => (slot, 0),
                Write { target, .. } => (target.slot, self.points[receipt]),
                _ => continue,
            };
            let l = self.outline.vars[slot].local;
            let Some(indices) = self.interior.get(&l) else {
                continue;
            };
            if first > 0
                && !definitions
                    .get(&l)
                    .is_some_and(|defs| defs.contains(&first))
                || receipts.insert((l, first), receipt).is_some()
            {
                return Err(bad(first, "definition of held references"));
            }
            let until = match last.get(&(l, first)) {
                Some(&at) => self
                    .events(at)
                    .rev()
                    .find(|&id| match h.events[id].action {
                        Read { receipt: r, .. }
                        | Inspect { receipt: r, .. }
                        | Borrow { receipt: r, .. }
                        | Load { receipt: r, .. }
                        | Store { receipt: r, .. }
                        | DropThrough { receipt: r, .. } => r == receipt,
                        _ => false,
                    })
                    .ok_or(bad(at, "last use of contents"))?,
                None => receipt,
            };
            self.require(
                &mut h.shared,
                receipt,
                Holder::Named { slot, receipt },
                until,
                indices.iter().copied(),
            )?;
        }
        // Keep the use on this walk as the public last use. The
        // compiler can still require the reaching value up to a
        // later dispatch on account of a different continuation.
        for (turn, visit) in self.visits.iter().enumerate() {
            let switch = visit.first.checked_sub(1).ok_or(Error::Choices)?;
            for &local in self.interior.keys() {
                if self.outline.named(local).is_none() || !self.after_test(h, turn, switch, local) {
                    continue;
                }
                let first = definitions
                    .get(&local)
                    .and_then(|d| d.range(..=switch).next_back())
                    .copied()
                    .unwrap_or(0);
                let receipt = *receipts
                    .get(&(local, first))
                    .ok_or(bad(switch, "no arriving lifetime"))?;
                // This is a use of the incoming definition. Its
                // first local loan may be issued by a later push.
                if h.shared.enclosed.contains_key(&receipt) {
                    h.shared.carried.insert(receipt, turn);
                }
                let until = last.entry((local, first)).or_default();
                *until = (*until).max(switch);
            }
        }
        for ((local, first), last) in last {
            let receipt = receipts.get(&(local, first)).copied();
            if self.outline.named(local).is_some() && receipt.is_none() {
                return Err(bad(first, "unmatched product use"));
            }
            self.lifetimes.push(Period {
                local,
                first,
                last,
                receipt,
            });
        }
        Ok(())
    }

    fn require(
        &self,
        h: &mut Shared,
        key: Id,
        by: Holder,
        last: Id,
        indices: impl Iterator<Item = usize>,
    ) -> Check<()> {
        let ids: BTreeSet<_> = indices
            .filter_map(|idx| self.issued.get(&idx).copied())
            .collect();
        if !ids.is_empty() {
            let held = Held {
                by,
                last,
                issues: ids.into_iter().collect(),
            };
            if h.enclosed.insert(key, held).is_some() {
                return Err(bad(key, "two consumers of a held operand"));
            }
        }
        Ok(())
    }

    pub(super) fn enclosures(
        &mut self,
        h: &mut History,
        raw: &PoloniusInput,
        program: &Program,
    ) -> Check<()> {
        self.periods(h, raw)?;
        let b = &self.facts.body;
        let steps: BTreeMap<_, _> = self.path.iter().enumerate().map(|(i, &l)| (l, i)).collect();
        let mut saved = vec![];
        let mut storage = BTreeMap::new();
        for (id, e) in h.events.iter().enumerate() {
            let i = self.points[id].saturating_sub(1);
            let Some(&loc) = self.path.get(i) else {
                continue;
            };
            match &e.action {
                // The returned place is read immediately. There is no
                // saved operand across a gap and no reservation to activate.
                InspectResult { call } => {
                    let Some(S::Assign(pair)) = b[loc.block]
                        .statements
                        .get(loc.statement_index)
                        .map(|s| &s.kind)
                    else {
                        return Err(bad(i, "missing tag read"));
                    };
                    let Rvalue::Discriminant(place) = pair.1 else {
                        return Err(bad(i, "wrong tag read"));
                    };
                    let local = place.as_local().ok_or(bad(i, "projected enum"))?;
                    let first = self.points[*call];
                    let start =
                        self.path[first.checked_sub(1).ok_or(bad(i, "missing enum result"))?];
                    if *call + 1 != id
                        || first > i
                        || self.outline.named(local).is_some()
                        || start.statement_index != b[start.block].statements.len()
                        || !matches!(
                            &b[start.block].terminator().kind,
                            T::Call { destination, .. } if *destination == place
                        )
                    {
                        return Err(bad(i, "wrong enum result"));
                    }
                    if let Some(indices) = self.interior.get(&local).filter(|v| !v.is_empty()) {
                        if !self
                            .lifetimes
                            .iter()
                            .any(|p| p.local == local && p.first == first && p.last == i)
                        {
                            return Err(bad(i, "missing last use of enum"));
                        }
                        self.require(
                            &mut h.shared,
                            *call,
                            Holder::Tested { call: *call },
                            id,
                            indices.iter().copied(),
                        )?;
                    }
                }
                PrepareList { head } => {
                    let op = program
                        .allocating(loc)
                        .ok_or(bad(i, "wrong list allocation"))?;
                    if *head != op.path || storage.insert(loc, id).is_some() {
                        return Err(bad(i, "repeated or misplaced list allocation"));
                    }
                }
                Build { fields, result, .. } if !result.inner_lifetimes().is_empty() => {
                    let at = match program.calls.get(&loc).map(|op| &op.arm) {
                        Some(Arm::List {
                            alloc,
                            store,
                            forward,
                            ..
                        }) => {
                            let operand = storage.remove(alloc).ok_or(bad(i, "no list storage"))?;
                            let T::Call { destination, .. } = &b[alloc.block].terminator().kind
                            else {
                                return Err(bad(i, "no allocation call"));
                            };
                            let local = destination
                                .as_local()
                                .ok_or(bad(i, "projected list storage"))?;
                            let last =
                                *steps.get(forward).ok_or(bad(i, "missing list transfer"))?;
                            if self.lifetimes.iter().any(|p| {
                                p.local == local
                                    && (p.first != self.points[operand] || p.last != last)
                            }) {
                                return Err(bad(i, "wrong list storage interval"));
                            }
                            saved.push((local, last, Holder::Contribution { operand, build: id }));
                            *store
                        }
                        _ => loc,
                    };
                    let consumer = steps[&at];
                    let block = &b[at.block];
                    let args: Vec<_> =
                        match block.statements.get(at.statement_index).map(|s| &s.kind) {
                            Some(S::Assign(a)) => match &a.1 {
                                Rvalue::Aggregate(_, args) => args.iter().collect(),
                                _ => return Err(bad(i, "expected assembly")),
                            },
                            None => match &block.terminator().kind {
                                T::Call { args, .. } => args.iter().map(|a| &a.node).collect(),
                                _ => return Err(bad(i, "expected vector call")),
                            },
                            _ => return Err(bad(i, "missing assembly")),
                        };
                    if args.len() != fields.len() {
                        return Err(bad(i, "assembly arity"));
                    }
                    for (index, part) in fields.iter().enumerate() {
                        let arg = *args.get(part.field.index).ok_or(bad(i, "saved field"))?;
                        let Operand::Move(place) = arg else {
                            if matches!(part.element, Element::Produced(_)) {
                                return Err(bad(i, "saved input"));
                            }
                            continue;
                        };
                        let local = place.as_local().ok_or(bad(i, "position projection"))?;
                        if let Some(c) = self.carriers.first(local) {
                            let supplied = match part.element {
                                Element::Produced(k) => Input::From(k),
                                Element::Constant { .. } if c.origin == Some(Origin::Literal) => {
                                    Input::Constant
                                }
                                _ => return Err(bad(i, "saved literal")),
                            };
                            let position = Position {
                                build: id,
                                index,
                                consume: consumer,
                            };
                            if c.last != Some(consumer)
                                || c.operand.map_or(Input::Constant, Input::From)
                                    != *supplied.address(&h.events)
                                || self.outline.named(local).is_some()
                                || self.contributions.insert(local, position).is_some()
                            {
                                return Err(bad(i, "address in wrong position"));
                            }
                        }
                        if let Element::Produced(operand) = part.element {
                            saved.push((
                                local,
                                consumer,
                                Holder::Contribution { operand, build: id },
                            ));
                        }
                    }
                }
                Call {
                    args, format: None, ..
                } if id > 0 && matches!(h.events[id-1].action,Complete{call} if call==id) => {
                    let T::Call { args: actual, .. } = &b[loc.block].terminator().kind else {
                        return Err(bad(i, "arguments"));
                    };
                    for (input, arg) in args.iter().zip(actual) {
                        if let (Input::From(operand), Operand::Move(place)) = (input, &arg.node) {
                            let local = place
                                .as_local()
                                .ok_or(bad(i, "product argument projection"))?;
                            saved.push((
                                local,
                                i,
                                Holder::Argument {
                                    operand: *operand,
                                    call: id,
                                },
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
        if !storage.is_empty() {
            return Err(bad(0, "unused list storage"));
        }
        for (local, i, by) in saved {
            let mut indices: Vec<_> = self
                .interior
                .get(&local)
                .into_iter()
                .flatten()
                .copied()
                .collect();
            if !indices.is_empty()
                && !self
                    .lifetimes
                    .iter()
                    .any(|p| p.local == local && p.last == i)
            {
                return Err(bad(i, "saved product lifetime"));
            }
            let (operand, last) = match by {
                Holder::Contribution { operand, build } => {
                    if self.contributions.contains_key(&local) {
                        // This position can require an address from
                        // another assignment to the same private place.
                        indices.extend(self.origins.get(&local).into_iter().flatten().copied());
                    }
                    (operand, build)
                }
                Holder::Argument { operand, call } => {
                    self.last_operand.record(call, operand, &indices);
                    (operand, call - 1)
                }
                _ => unreachable!(),
            };
            if indices.is_empty() {
                continue;
            }
            let saved = self.saved.entry(local).or_insert_with(|| Saved {
                position: by,
                indices: BTreeSet::new(),
            });
            if self.outline.named(local).is_some() || saved.position != by {
                return Err(bad(i, "reused saved product"));
            }
            saved.indices.extend(&indices);
            self.require(&mut h.shared, operand, by, last, indices.into_iter())?;
        }
        // The format reader already checked the transfer of every
        // lifetime through the tuple and the formatting machinery.
        for op in &self.formats.calls {
            let Some(&until) = steps.get(&op.sink) else {
                continue;
            };
            let (boundary, call) = self.format_boundary(h, op, &steps)?;
            for (n, arg) in op.addresses.iter().enumerate() {
                let Some(indices) = self.interior.get(&arg.source) else {
                    continue;
                };
                let Call { args, .. } = &h.events[call].action else {
                    unreachable!()
                };
                let Input::From(operand) = args[n] else {
                    return Err(bad(until, "format operand"));
                };
                let by = Holder::Argument { operand, call };
                let start = self.points[operand] - 1;
                self.packed
                    .extend(indices.iter().map(|&index| format::Held {
                        start,
                        until,
                        index,
                        by: Some(by),
                    }));
                self.last_operand.record(
                    call,
                    operand,
                    &indices.iter().copied().collect::<Vec<_>>(),
                );
                self.require(
                    &mut h.shared,
                    operand,
                    by,
                    boundary,
                    indices.iter().copied(),
                )?;
            }
        }
        Ok(())
    }
}

impl Walk<'_, '_> {
    pub(super) fn barriers(
        &self,
        h: &mut History,
        conflicts: &BTreeMap<Id, invalidations::Conflict>,
    ) -> Check<()> {
        if h.shared.enclosed.is_empty() {
            return Ok(());
        }
        let mut ends = BTreeMap::new();
        for e in &h.shared.ends {
            ends.insert(e.issue, e.at(&h.turns).0);
        }
        let mut limits = BTreeMap::new();
        // A type variable can have several separate live intervals.
        // Merge only intervals without a missing MIR point. A use of
        // an earlier value can reconnect to a later one at the exact
        // definition which starts that later interval.
        for (&issue, hit) in conflicts {
            let index = self.evidence.issues[&issue].index;
            let point = hit.at.0 - 1;
            let mut life: Vec<_> = self
                .lifetimes
                .iter()
                .filter(|p| self.interior[&p.local].contains(&index) && p.first <= point)
                .collect();
            life.sort_unstable_by_key(|p| p.first);
            let mut start = point;
            let mut bridge = None;
            for p in life.into_iter().rev() {
                if p.last < start {
                    continue;
                }
                if p.first == 0 || p.first <= self.points[issue] {
                    return Err(bad(point, "conflict inside the issued lifetime"));
                }
                start = p.first - 1;
                bridge = Some(p);
            }
            let bridge = if let Some(period) = bridge {
                let key = if let Some(receipt) = period.receipt {
                    receipt
                } else if let Some(
                    Holder::Argument { operand, .. } | Holder::Contribution { operand, .. },
                ) = self.saved.get(&period.local).map(|s| &s.position)
                {
                    *operand
                } else {
                    self.events(start)
                        .rev()
                        .find(|&id| {
                            matches!(
                                h.events[id].action,
                                Build { .. }
                                    | Call { .. }
                                    | Read { .. }
                                    | Borrow { .. }
                                    | Load { .. }
                            )
                        })
                        .ok_or(bad(start, "lifetime reconnection"))?
                };
                Some(key)
            } else {
                None
            };
            limits.insert(
                issue,
                (
                    start,
                    Barrier {
                        issue,
                        cause: hit.cause,
                        bridge,
                    },
                ),
            );
        }
        for (&receipt, held) in &h.shared.enclosed {
            let Holder::Named { slot, .. } = held.by else {
                continue;
            };
            let var = &self.outline.vars[slot];
            let stop = h
                .events
                .iter()
                .enumerate()
                .skip(receipt + 1)
                .find_map(|(id, e)| match e.action {
                    Read {
                        receipt: r,
                        mode: Mode::Move,
                        ..
                    }
                    | Drop {
                        value: r,
                        cause: Cause::Replace(_),
                    } if r == receipt => Some(self.points[id] - 1),
                    Write { target, .. } if target.slot == slot => Some(self.points[id] - 1),
                    _ => None,
                });
            let mut earliest = None;
            for &issue in &held.issues {
                let Some(&(point, barrier)) = limits.get(&issue) else {
                    continue;
                };
                if ends[&issue] < receipt || stop.is_some_and(|at| point >= at) {
                    continue;
                }
                let due = match (barrier.bridge, barrier.cause) {
                    (None, Loss::Close(owner)) => {
                        self.outline.vars[owner].scope.end < var.scope.end
                    }
                    _ => self.dead.get(&var.local).is_none_or(|&end| point < end),
                };
                if due && earliest.is_none_or(|(other, _)| point < other) {
                    earliest = Some((point, barrier));
                }
            }
            if let Some((at, barrier)) = earliest {
                if h.shared
                    .references
                    .get(&receipt)
                    .and_then(|r| r.obstacle())
                    .and_then(|k| conflicts.get(&k))
                    .is_some_and(|hit| hit.at.0 <= at + 1)
                {
                    continue;
                }
                h.shared.blocked.insert(receipt, barrier);
            }
        }
        Ok(())
    }
}
