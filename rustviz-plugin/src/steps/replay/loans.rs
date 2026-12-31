//! Demand independently reconstructed on the actual analysis MIR.
//! A reaching value tells us which issue a variable holds. A region
//! path and a real use tell us why rustc still requires that issue.
use super::{Check, Error, Machine, Outline};
use crate::steps::{
    history::{Action::*, *},
    written::Slot,
    Kind,
};
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, PoloniusInput};
use rustc_middle::{
    mir::{self, Local, Location, Operand, Rvalue, StatementKind as S},
    ty::{self, TyCtxt},
};
use rustc_mir_dataflow::Analysis;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Default, Serialize)]
pub(super) struct Evidence {
    /// Public issue -> compiler index and first and last MIR locations.
    issues: BTreeMap<Id, Witness>,
    /// Destination local -> path from the supplier region to its region.
    flows: BTreeMap<usize, Vec<usize>>,
    /// Public argument -> actual operand local used on the return edge.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    arguments: BTreeMap<Id, usize>,
}

impl Evidence {
    pub(super) fn empty(&self) -> bool {
        self.issues.is_empty() && self.flows.is_empty() && self.arguments.is_empty()
    }
}

#[derive(Debug, Serialize)]
struct Witness {
    index: usize,
    reserve: [usize; 2],
    last: [usize; 2],
}

fn position(loc: Location) -> [usize; 2] {
    [loc.block.index(), loc.statement_index]
}

fn bad(step: usize, reason: &'static str) -> Error {
    Error::Loan { step, reason }
}

struct Regions {
    /// The default checker uses global outlives edges. The same pair
    /// can occur at every point in subset_base. Keep each pair once.
    edges: BTreeMap<usize, BTreeSet<usize>>,
    locals: BTreeSet<(Local, usize)>,
}

impl Regions {
    fn new(input: &PoloniusInput) -> Self {
        let mut edges = BTreeMap::<_, BTreeSet<_>>::new();
        for &(sup, sub, _) in &input.subset_base {
            edges
                .entry(sup.as_usize())
                .or_default()
                .insert(sub.as_usize());
        }
        let locals = input
            .use_of_var_derefs_origin
            .iter()
            .map(|&(l, r)| (l, r.as_usize()))
            .collect();
        Self { edges, locals }
    }

    // Keep edges, including within an SCC. Equality of the inferred
    // point sets would not show that one region supplies another.
    fn path(&self, from: usize, to: usize) -> Option<Vec<usize>> {
        let mut parent = BTreeMap::from([(from, from)]);
        let mut queue = VecDeque::from([from]);
        while let Some(node) = queue.pop_front() {
            if node == to {
                let mut result = vec![node];
                let mut n = node;
                while n != from {
                    n = parent[&n];
                    result.push(n);
                }
                result.reverse();
                return Some(result);
            }
            if let Some(adj) = self.edges.get(&node) {
                for &v in adj {
                    if let std::collections::btree_map::Entry::Vacant(e) = parent.entry(v) {
                        e.insert(node);
                        queue.push_back(v);
                    }
                }
            }
        }
        None
    }
}

#[derive(Clone, Copy)]
struct Carrier {
    origin: Origin,
    region: usize,
    /// The definition itself is excluded. The last use is included.
    first: usize,
    last: Option<usize>,
}

impl Carrier {
    fn live(self, step: usize) -> bool {
        self.first <= step && self.last.is_some_and(|last| step <= last)
    }
}

struct Walk<'a, 'tcx> {
    facts: &'a BodyWithBorrowckFacts<'tcx>,
    outline: &'a Outline,
    path: &'a [Location],
    points: &'a [usize],
    carriers: BTreeMap<Local, Carrier>,
    saved: BTreeMap<Local, Holder>,
    /// First place outside each local's storage on the ordinary path.
    dead: BTreeMap<Local, usize>,
    issued: BTreeMap<usize, Id>,
    evidence: Evidence,
}

pub(super) fn check(m: &Machine<'_, '_>, h: &mut History) -> Check<Evidence> {
    if !m.outline.vars.iter().any(|v| v.kind.is_reference())
        && m.facts.borrow_set.location_map().is_empty()
    {
        return Ok(Evidence::default());
    }
    if !matches!(
        m.tcx.sess.opts.unstable_opts.polonius,
        rustc_session::config::Polonius::Off
    ) {
        return Err(bad(0, "requires default NLL"));
    }
    let input = m
        .facts
        .input_facts
        .as_deref()
        .ok_or(bad(0, "missing facts"))?;
    prove(m, input, h)
}

fn prove(m: &Machine<'_, '_>, input: &PoloniusInput, h: &mut History) -> Check<Evidence> {
    let mut walk = Walk {
        facts: m.facts,
        outline: &m.outline,
        path: &m.path,
        points: &m.points,
        carriers: BTreeMap::new(),
        saved: BTreeMap::new(),
        dead: BTreeMap::new(),
        issued: BTreeMap::new(),
        evidence: Evidence::default(),
    };
    walk.suppliers(h, input)?;
    walk.arguments(h)?;
    walk.intervals(m.tcx, h)?;
    walk.losses(h)?;
    walk.questions(h)?;
    Ok(walk.evidence)
}

impl<'tcx> Walk<'_, 'tcx> {
    fn events(&self, step: usize) -> std::ops::Range<usize> {
        self.points.partition_point(|&p| p <= step)..self.points.partition_point(|&p| p <= step + 1)
    }

    fn region(&self, l: Local, regions: &Regions) -> Check<usize> {
        let ty::Ref(r, _, mir::Mutability::Not) = *self.facts.body.local_decls[l].ty.kind() else {
            return Err(bad(0, "expected shared local"));
        };
        let ty::ReVar(v) = r.kind() else {
            return Err(bad(0, "unrenumbered reference"));
        };
        let index = v.as_usize();
        if !regions.locals.contains(&(l, index)) {
            return Err(bad(0, "missing use region"));
        }
        Ok(index)
    }

    fn suppliers(&mut self, h: &mut History, input: &PoloniusInput) -> Check<()> {
        let b = &self.facts.body;
        let table = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?;
        let regions = Regions::new(input);
        let map = self.facts.borrow_set.location_map();
        let issues: BTreeSet<_> = input
            .loan_issued_at
            .iter()
            .map(|&(r, l, p)| (r.as_usize(), l.as_usize(), p.as_usize()))
            .collect();
        let defs: BTreeSet<_> = input
            .var_defined_at
            .iter()
            .map(|&(l, p)| (l, p.as_usize()))
            .collect();
        let step_of: BTreeMap<_, _> = self
            .path
            .iter()
            .enumerate()
            .map(|(i, &loc)| (table.mid_index(loc).as_usize(), i))
            .collect();
        let mut uses = BTreeMap::new();
        for &(l, p) in &input.var_used_at {
            if let Some(&i) = step_of.get(&p.as_usize()) {
                let span = uses.entry(l).or_insert((i, i));
                span.0 = span.0.min(i);
                span.1 = span.1.max(i);
            }
        }

        for l in b.args_iter().filter(|&l| b.local_decls[l].ty.is_ref()) {
            let slot = self.outline.named(l).ok_or(Error::Binding)?;
            let origin = Origin::Parameter(slot);
            let region = self.region(l, &regions)?;
            self.carriers.insert(
                l,
                Carrier {
                    origin,
                    region,
                    first: 0,
                    last: None,
                },
            );
            h.shared.references.insert(
                slot,
                Reference {
                    installed: slot,
                    origin,
                    lost: None,
                },
            );
        }

        for (i, &loc) in self.path.iter().enumerate() {
            let Some(s) = b[loc.block].statements.get(loc.statement_index) else {
                continue;
            };
            if let S::StorageDead(l) = s.kind {
                if self.dead.insert(l, i + 1).is_some() {
                    return Err(bad(i, "two storage ends"));
                }
            }
            let S::Assign(a) = &s.kind else { continue };
            let dest = a.0.local;
            if !b.local_decls[dest].ty.is_ref() {
                continue;
            }
            let point = table.mid_index(loc).as_usize();
            if !defs.contains(&(dest, point)) || !a.0.projection.is_empty() {
                return Err(bad(i, "definition"));
            }
            let region = self.region(dest, &regions)?;
            let mut base = None;
            let (origin, from) = match &a.1 {
                Rvalue::Ref(r, mir::BorrowKind::Shared, p)
                    if matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]) =>
                {
                    // ignore_borrow excludes dereferences through shared
                    // references. Check the actual outlives edges through
                    // the compiler reborrow, not just the final type.
                    let source = self
                        .carriers
                        .get(&p.local)
                        .ok_or(bad(i, "reborrow supplier"))?;
                    let ty::ReVar(v) = r.kind() else {
                        return Err(bad(i, "reborrow region"));
                    };
                    let via = v.as_usize();
                    if map.contains_key(&loc)
                        || !regions
                            .edges
                            .get(&source.region)
                            .is_some_and(|targets| targets.contains(&via))
                    {
                        return Err(bad(i, "reborrow constraints"));
                    }
                    base = Some(source.region);
                    (source.origin, Some(via))
                }
                Rvalue::Ref(r, mir::BorrowKind::Shared, place) => {
                    let (index, _, loan) = map.get_full(&loc).ok_or(bad(i, "borrow set"))?;
                    let ty::ReVar(vid) = r.kind() else {
                        return Err(bad(i, "issue region"));
                    };
                    if loan.reserve_location() != loc
                        || loan.borrowed_place() != *place
                        || loan.assigned_place() != a.0
                        || loan.region() != vid
                        || !matches!(loan.kind(), mir::BorrowKind::Shared)
                        || !issues.contains(&(vid.as_usize(), index, point))
                    {
                        return Err(bad(i, "issue facts"));
                    }
                    let k = self
                        .events(i)
                        .find(|&k| matches!(h.events[k].action, Borrow { .. }))
                        .ok_or(bad(i, "unmatched issue"))?;
                    let Borrow { source, .. } = h.events[k].action else {
                        unreachable!()
                    };
                    if Some(source.slot) != self.outline.named(place.local)
                        || !place.projection.is_empty()
                    {
                        return Err(bad(i, "wrong owner"));
                    }
                    self.issued.insert(index, k);
                    self.evidence.issues.insert(
                        k,
                        Witness {
                            index,
                            reserve: position(loc),
                            last: position(loc),
                        },
                    );
                    (Origin::Issue(k), Some(vid.as_usize()))
                }
                Rvalue::Use(Operand::Constant(_)) if matches!(b.local_decls[dest].ty.kind(),ty::Ref(_,t,_) if t.is_str()) => {
                    (Origin::Literal, None)
                }
                Rvalue::Use(o @ (Operand::Copy(p) | Operand::Move(p))) => {
                    if !p.projection.is_empty()
                        || (self.outline.named(p.local).is_some() && !matches!(o, Operand::Copy(_)))
                    {
                        return Err(bad(i, "named references copy"));
                    }
                    let source = self
                        .carriers
                        .get(&p.local)
                        .ok_or(bad(i, "missing supplier"))?;
                    (source.origin, Some(source.region))
                }
                _ => return Err(bad(i, "unsupported supplier")),
            };
            if let Some(from) = from {
                let mut path = regions
                    .path(from, region)
                    .ok_or(bad(i, "unconnected regions"))?;
                if let Some(r) = base {
                    path.insert(0, r);
                }
                self.evidence.flows.insert(dest.index(), path);
            }
            if self
                .carriers
                .insert(
                    dest,
                    Carrier {
                        origin,
                        region,
                        first: i + 1,
                        last: None,
                    },
                )
                .is_some()
            {
                return Err(bad(i, "second value"));
            }
            if let Some(slot) = self.outline.named(dest) {
                let installed = self
                    .events(i)
                    .find(|&k| matches!(h.events[k].action,Write{target,..} if target.slot==slot))
                    .ok_or(bad(i, "named definition"))?;
                h.shared.references.insert(
                    slot,
                    Reference {
                        installed,
                        origin,
                        lost: None,
                    },
                );
            }
        }
        if map.len() != self.issued.len()
            || issues.len() != map.len()
            || self.evidence.issues.len() != map.len()
        {
            return Err(bad(0, "issue inventory"));
        }
        for (&l, a) in &mut self.carriers {
            if let Some(&(first, last)) = uses.get(&l) {
                // No intervening definition is allowed, even a storage
                // instruction. This makes the live interval exact.
                if a.first > first
                    || self.path[a.first..=last]
                        .iter()
                        .any(|&loc| defs.contains(&(l, table.mid_index(loc).as_usize())))
                {
                    return Err(bad(last, "broken reaching value"));
                }
                a.last = Some(last);
            }
        }
        Ok(())
    }

    // The compiler can save a copy (or a reborrow) of r, then
    // destroy r's storage while preparing a later argument. Identify
    // the actual operand by position and its last use at the terminator.
    fn arguments(&mut self, h: &mut History) -> Check<()> {
        let b = &self.facts.body;
        for (i, &loc) in self.path.iter().enumerate() {
            let block = &b[loc.block];
            if loc.statement_index != block.statements.len() {
                continue;
            }
            let mir::TerminatorKind::Call { args, .. } = &block.terminator().kind else {
                continue;
            };
            let Some(end) = self
                .events(i)
                .find(|&k| matches!(h.events[k].action, Complete { .. }))
            else {
                continue;
            };
            let Complete { call } = h.events[end].action else {
                unreachable!()
            };
            if call != end + 1 || !self.events(i).contains(&call) {
                return Err(bad(i, "return edge"));
            }
            let Call { args: inputs, .. } = &h.events[call].action else {
                return Err(bad(i, "missing delivery"));
            };
            if inputs.len() != args.len() {
                return Err(bad(i, "argument count"));
            }
            for (arg, input) in args.iter().zip(inputs) {
                let (Operand::Move(p) | Operand::Copy(p)) = arg.node else {
                    continue;
                };
                let Some(c) = self.carriers.get(&p.local) else {
                    continue;
                };
                let Origin::Issue(issue) = c.origin else {
                    continue;
                };
                let Input::From(operand) = *input else {
                    return Err(bad(i, "lost argument"));
                };
                if !p.projection.is_empty()
                    || self.outline.named(p.local).is_some()
                    || c.last != Some(i)
                    || operand >= end
                    || self.points[operand] > c.first
                {
                    return Err(bad(i, "argument lifetime"));
                }
                match h.events[operand].action {
                    Borrow { .. } if operand == issue => {}
                    Read {
                        source,
                        mode: Mode::Copy,
                        receipt,
                    } if h
                        .shared
                        .references
                        .get(&source.slot)
                        .is_some_and(|r| r.origin == c.origin && r.installed == receipt) => {}
                    _ => return Err(bad(i, "argument supplier")),
                }
                if self
                    .saved
                    .insert(p.local, Holder::Argument { operand, call })
                    .is_some()
                    || h.shared
                        .arguments
                        .insert(operand, Waiting { issue, call })
                        .is_some()
                {
                    return Err(bad(i, "reused argument"));
                }
                self.evidence.arguments.insert(operand, p.local.index());
            }
        }
        Ok(())
    }

    fn intervals(&mut self, tcx: TyCtxt<'tcx>, h: &mut History) -> Check<()> {
        let b = &self.facts.body;
        let flow = Borrows::new(
            tcx,
            b,
            &self.facts.region_inference_context,
            &self.facts.borrow_set,
        );
        let mut cursor = flow
            .iterate_to_fixpoint(tcx, b, None)
            .into_results_cursor(b);
        let mut last = BTreeMap::new();
        for (i, &loc) in self.path.iter().enumerate() {
            // Liveness comes from actual uses, including inspections
            // and saved operands. Compare it to the COMPLETE loan set
            // after early kills, even where no mark will be drawn.
            let mut demand = BTreeSet::new();
            for c in self.carriers.values().filter(|c| c.live(i)) {
                if let Origin::Issue(k) = c.origin {
                    demand.insert(k);
                }
            }
            cursor.seek_before_primary_effect(loc);
            let read = |loan: rustc_borrowck::consumers::BorrowIndex| self.issued[&loan.as_usize()];
            let before: BTreeSet<_> = cursor.get().iter().map(read).collect();
            if before != demand {
                return Err(bad(i, "live carriers and loans"));
            }
            for k in self.events(i) {
                if matches!(h.events[k].action, Borrow { .. }) {
                    demand.insert(k);
                }
            }
            cursor.seek_after_primary_effect(loc);
            let after: BTreeSet<_> = cursor.get().iter().map(read).collect();
            if after != demand {
                return Err(bad(i, "generation or write"));
            }
            for k in after {
                if let Some(previous) = last.insert(k, i) {
                    if previous + 1 != i {
                        return Err(bad(i, "noncontiguous loan"));
                    }
                }
            }
        }
        for (issue, i) in last {
            let Borrow { source, receipt } = h.events[issue].action else {
                return Err(bad(i, "wrong issue"));
            };
            let owner = source.slot;
            // An assignment can coincide with the copy or issue.
            // Count the receiving slot at this instruction. A ForLet
            // can keep it through inner drops right up to inspection.
            let (end, by) = self
                .events(i)
                .rev()
                .find_map(|k| {
                    let slot = match h.events[k].action {
                        Complete { call } => {
                            return h
                                .shared
                                .arguments
                                .iter()
                                .rev()
                                .find(|(_, w)| w.call == call && w.issue == issue)
                                .map(|(&operand, _)| (k, Holder::Argument { operand, call }))
                        }
                        Write { target, .. } => target.slot,
                        Read { source, .. } => source.slot,
                        Inspect { slot, .. } => slot,
                        _ => return None,
                    };
                    let origin = h.shared.references.get(&slot)?.origin;
                    (origin == Origin::Issue(issue)).then_some((k, Holder::Named(slot)))
                })
                .ok_or(bad(i, "no carrier at last point"))?;
            self.evidence
                .issues
                .get_mut(&issue)
                .ok_or(bad(i, "witness"))?
                .last = position(self.path[i]);
            h.shared.loans.insert(
                issue,
                Loan {
                    owner,
                    receipt,
                    end,
                    by,
                },
            );
        }
        if h.shared.loans.len() != self.issued.len() {
            return Err(bad(0, "missing end"));
        }
        Ok(())
    }

    fn losses(&self, h: &mut History) -> Check<()> {
        let vars = &self.outline.vars;
        let mut closed = vec![h.events.len(); vars.len()];
        for close in &h.closes {
            for &slot in &close.slots {
                closed[slot] = close.cut;
            }
        }
        // A later copy could lengthen an otherwise finished loan.
        // Look forward from the issue to the first conflict, even
        // when rustc has no remaining loan on the original program.
        for (&slot, value) in &mut h.shared.references {
            let Origin::Issue(k) = value.origin else {
                continue;
            };
            let owner = h.shared.loans[&k].owner;
            let a = &vars[owner];
            let mut loss = None;
            for j in k + 1..closed[slot].min(closed[owner]) {
                match h.events[j].action {
                    Read {
                        source,
                        mode: Mode::Move,
                        ..
                    } if source.slot == owner => {
                        loss = Some(Loss::Move(j));
                        break;
                    }
                    Write { target, .. } if target.slot == owner => {
                        loss = Some(Loss::Replace(j));
                        break;
                    }
                    _ => {}
                }
            }
            if loss.is_none() && a.scope.end < vars[slot].scope.end {
                let stop = *self
                    .dead
                    .get(&a.local)
                    .ok_or(bad(k, "missing storage end"))?;
                if stop <= self.points[k]
                    || stop
                        >= self
                            .dead
                            .get(&vars[slot].local)
                            .copied()
                            .unwrap_or(self.path.len() + 1)
                {
                    return Err(bad(k, "storage order"));
                }
                loss = Some(Loss::Close(owner));
            }
            value.lost = loss;
        }
        Ok(())
    }

    fn bounds(&self, g: &Gap, events: &[Event]) -> Check<(usize, usize)> {
        let mut lo = g.cut.checked_sub(1).map_or(0, |k| self.points[k]);
        let mut hi = self
            .points
            .get(g.cut)
            .copied()
            .unwrap_or(self.path.len())
            .saturating_sub(1);
        if hi < lo {
            // Inserting a semicolon after a unit tail intercepts
            // delivery. MIR can write that anonymous unit on the
            // very same edge. No reference is received there.
            match events[g.cut].action {
                Write { target, .. }
                    if self.outline.vars[target.slot].kind == Kind::UNIT
                        && !g.active.contains(&target.slot) => {}
                Return { .. } if self.facts.body.return_ty().is_unit() => {}
                _ => return Err(bad(lo, "an operation straddles this gap")),
            }
            hi = lo;
        }
        for v in &self.outline.vars {
            if let Some(&dead) = self.dead.get(&v.local) {
                if v.scope.last < g.first {
                    lo = lo.max(dead);
                } else {
                    hi = hi.min(dead - 1);
                }
            }
        }
        if lo > hi || hi >= self.path.len() {
            return Err(bad(lo, "empty gap interval"));
        }
        Ok((lo, hi))
    }

    fn questions(&self, h: &mut History) -> Check<()> {
        let mut last_issue = BTreeMap::new();
        for (&issue, loan) in &h.shared.loans {
            last_issue.insert(loan.receipt, issue);
        }
        for g in &mut h.gaps {
            let (mut lo, hi) = self.bounds(g, &h.events)?;
            // A direct &x can still be forwarded through a private
            // reborrow before the next argument starts. Its final
            // operand has already been saved at the insertion.
            for (&local, &by) in &self.saved {
                let Holder::Argument { operand, call } = by else {
                    unreachable!()
                };
                if operand < g.cut && g.cut < call {
                    lo = lo.max(self.carriers[&local].first);
                }
            }
            if lo > hi {
                return Err(bad(lo, "argument not ready"));
            }
            let mut holders = BTreeMap::<Slot, Vec<Demand>>::new();
            for (&local, c) in &self.carriers {
                let Origin::Issue(issue) = c.origin else {
                    continue;
                };
                if c.first > hi || c.last.is_none_or(|last| last < lo) {
                    continue;
                }
                if !c.live(lo) || !c.live(hi) {
                    return Err(bad(lo, "carrier changes within insertion"));
                }
                let by = if let Some(slot) = self.outline.named(local) {
                    if g.active.binary_search(&slot).is_err() {
                        return Err(bad(lo, "carrier is out of scope"));
                    }
                    Holder::Named(slot)
                } else {
                    *self
                        .saved
                        .get(&local)
                        .ok_or(bad(lo, "anonymous carrier at gap"))?
                };
                let owner = h.shared.loans[&issue].owner;
                holders.entry(owner).or_default().push(Demand { issue, by });
            }
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(mut list) = holders.remove(&slot) {
                    list.sort_by_key(|item| item.by);
                    a.demands = list;
                    a.exclusive = false;
                    a.assign = false;
                    if let Some(t) = &mut a.take {
                        *t = false;
                    }
                }
                if let State::Full(id) = a.state {
                    if let Some(t) = &mut a.take {
                        if last_issue.get(&id).is_some_and(|&k| k >= g.cut) {
                            *t = false;
                        }
                    }
                    if let Some(lost) = h.shared.references.get(&slot).and_then(|r| r.lost) {
                        let past = match lost {
                            Loss::Move(k) | Loss::Replace(k) => self.points[k] <= lo,
                            Loss::Close(s) => self.dead[&self.outline.vars[s].local] <= lo,
                        };
                        if past {
                            a.invalid = Some(lost);
                            a.read = false;
                            a.exclusive = false;
                        }
                    }
                }
            }
            if !holders.is_empty() {
                return Err(bad(lo, "owner is out of scope"));
            }
        }
        Ok(())
    }
}

#[test]
fn each_loan_needs_its_own_compiler_evidence() {
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};
    with_compiler("10/copies", |tcx| {
        let file = File::select(tcx, None).unwrap();
        for name in ["separate", "layers"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let attempt = |change: fn(&mut PoloniusInput)| {
                let mut m = Machine::from_compiler(tcx, &file, def, &chain.arithmetic).unwrap();
                let mut h = m.trace().unwrap();
                let mut input = m.facts.input_facts.as_deref().unwrap().clone();
                change(&mut input);
                prove(&m, &input, &mut h)
            };
            attempt(|_| {}).unwrap();
            let damage: [fn(&mut PoloniusInput); 5] = [
                |raw| {
                    raw.loan_issued_at.pop().unwrap();
                },
                |raw| raw.var_used_at.clear(),
                |raw| raw.use_of_var_derefs_origin.clear(),
                |raw| raw.var_defined_at.clear(),
                |raw| raw.subset_base.clear(),
            ];
            for (i, change) in damage.into_iter().enumerate() {
                assert!(
                    matches!(attempt(change), Err(Error::Loan { .. })),
                    "{name} damage {i}"
                );
            }
        }
    });
}

#[test]
fn one_carrier_cannot_stand_in_for_both_call_operands() {
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};
    with_compiler("11/holders", |tcx| {
        let file = File::select(tcx, None).unwrap();
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "repeated")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        for id in [4, 5] {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain.arithmetic).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            let actual = prove(&m, &input, &mut h).unwrap();
            let lost = actual.arguments[&id];
            // Keep the other use and the compiler's complete live loan
            // set. Only the use of this particular temporary is absent.
            input.var_used_at.retain(|(local, _)| local.index() != lost);
            h.shared = Shared::default();
            assert!(matches!(
                prove(&m, &input, &mut h),
                Err(Error::Loan {
                    reason: "argument lifetime",
                    ..
                })
            ));
        }
    });
}
