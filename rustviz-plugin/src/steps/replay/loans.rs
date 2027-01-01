//! Demand independently reconstructed on the actual analysis MIR.
//! A reaching value tells us which issue a variable holds. A region
//! path and a real use tell us why rustc still requires that issue.
mod activation;
mod calls;
mod conflicts;
mod contents;
mod enclosed;
mod format;
mod invalidations;
mod pointer_arguments;
mod relations;
mod views;

use super::{Check, Error, Machine, Outline};
use crate::steps::{
    history::{Action::*, *},
    words::Ground,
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
    /// Each public end in order, including successor transitions.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ends: Vec<Transition>,
    /// Destination -> actual supplier of an implicit shared reborrow.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    reborrows: BTreeMap<usize, Reborrow>,
    /// Public issue -> compiler index and reserve location.
    issues: BTreeMap<Id, Witness>,
    /// A temporary has a real issue but no named slot.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    temporaries: BTreeMap<Id, Witness>,
    /// Address of the private pointer itself, keyed by that local.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pointer_slots: BTreeMap<usize, Witness>,
    /// Each borrow of *scratch is a loan in its own right.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    forwarded: BTreeMap<Id, Vec<Witness>>,
    /// Actual loan index -> activating location (not its successor).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    activations: BTreeMap<usize, [usize; 2]>,
    /// Destination local -> path from the supplier region to its region.
    flows: BTreeMap<usize, Vec<usize>>,
    /// Formal inputs for all shared arguments, including literals.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    formals: Vec<calls::Formal>,
    /// Public argument -> actual operand local used on the return edge.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    arguments: BTreeMap<Id, usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    formatting: Vec<format::Proof>,
}

impl Evidence {
    pub(super) fn empty(&self) -> bool {
        self.issues.is_empty()
            && self.temporaries.is_empty()
            && self.pointer_slots.is_empty()
            && self.activations.is_empty()
            && self.forwarded.is_empty()
            && self.flows.is_empty()
            && self.formals.is_empty()
            && self.formatting.is_empty()
            && self.arguments.is_empty()
            && self.ends.is_empty()
            && self.reborrows.is_empty()
    }
}

#[derive(Debug, Serialize)]
struct Witness {
    index: usize,
    reserve: [usize; 2],
}

#[derive(Debug, Serialize)]
struct Transition {
    issue: Id,
    after: [usize; 2],
    before: [usize; 2],
}

#[derive(Debug, Serialize)]
struct Reborrow {
    source: usize,
    at: [usize; 2],
}

fn position(loc: Location) -> [usize; 2] {
    [loc.block.index(), loc.statement_index]
}

fn bad(step: usize, reason: &'static str) -> Error {
    Error::Loan { step, reason }
}

#[derive(Default)]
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

struct Carrier {
    /// Origin of the contents, propagated only along actual MIR
    /// places. Literal strings have no named place.
    root: Option<Slot>,
    /// Every tracked ancestor in issuance order, including private
    /// reborrows. Origin names the most recent public supplier.
    trail: Vec<usize>,
    receipt: Option<Id>,
    /// The particular read or loan that put this operand in
    /// flight. Moving r can preserve its old origin while starting
    /// a new series of private reborrows for this operand.
    operand: Option<Id>,
    // None only for a loan of a fresh whole temporary.
    origin: Option<Origin>,
    region: usize,
    /// The definition itself is excluded. The last use is included.
    first: usize,
    last: Option<usize>,
}

impl Carrier {
    fn live(&self, step: usize) -> bool {
        self.first <= step && self.last.is_some_and(|last| step <= last)
    }
}

// Index the actual loans reaching the operand locals, including the
// private formatting storage. Reading the source's list of ancestors
// here could let both histories miss the same final argument.
#[derive(Default)]
struct LastOperand(BTreeMap<(Id, usize), Id>);

impl LastOperand {
    fn record(&mut self, call: Id, operand: Id, trail: &[usize]) {
        for &index in trail {
            self.0
                .entry((call, index))
                .and_modify(|k| *k = (*k).max(operand))
                .or_insert(operand);
        }
    }

    fn at(&self, call: Id, index: usize) -> Option<Holder> {
        let &operand = self.0.get(&(call, index))?;
        Some(Holder::Argument { operand, call })
    }
}

struct Walk<'a, 'tcx> {
    facts: &'a BodyWithBorrowckFacts<'tcx>,
    outline: &'a Outline,
    formats: &'a crate::steps::formatting::instructions::Program,
    temporaries: &'a crate::steps::lowered::temporaries::Program,
    packed: Vec<format::Held>,
    path: &'a [Location],
    points: &'a [usize],
    carriers: BTreeMap<Local, Carrier>,
    saved: BTreeMap<Local, Holder>,
    interior: BTreeMap<Local, BTreeSet<usize>>,
    lifetimes: Vec<enclosed::Period>,
    writes: BTreeMap<Id, Vec<Slot>>,
    last_operand: LastOperand,
    file: &'a super::File,
    /// For a loan of *r only the lifetime of that base matters to a
    /// primary kill. Continue tracking its other ancestors separately.
    killed: BTreeMap<usize, usize>,
    /// First place outside each local's storage on the ordinary path.
    dead: BTreeMap<Local, usize>,
    issued: BTreeMap<usize, Id>,
    evidence: Evidence,
}

pub(super) fn check(m: &Machine<'_, '_>, h: &mut History) -> Check<Evidence> {
    if !matches!(
        m.tcx.sess.opts.unstable_opts.polonius,
        rustc_session::config::Polonius::Off
    ) {
        return Err(bad(0, "requires default NLL"));
    }
    if !m.body.local_decls.iter().any(|d| d.ty.is_ref())
        && m.facts.borrow_set.location_map().is_empty()
        && m.program.formats.calls.is_empty()
    {
        return Ok(Evidence::default());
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
        file: m.file,
        killed: BTreeMap::new(),
        outline: &m.outline,
        formats: &m.program.formats,
        temporaries: &m.program.temporaries,
        packed: vec![],
        path: &m.path,
        points: &m.points,
        carriers: BTreeMap::new(),
        saved: BTreeMap::new(),
        interior: BTreeMap::new(),
        lifetimes: Vec::new(),
        writes: BTreeMap::new(),
        last_operand: LastOperand::default(),
        dead: BTreeMap::new(),
        issued: BTreeMap::new(),
        evidence: Evidence::default(),
    };
    walk.suppliers(m.tcx, h, input)?;
    walk.arguments(m.tcx, h, input)?;
    walk.contents(h)?;
    walk.enclosures(h, input, &m.program.vectors)?;
    walk.activations(h)?;
    walk.intervals(m.tcx, h)?;
    walk.losses(h, input)?;
    walk.questions(h)?;
    Ok(walk.evidence)
}

impl<'tcx> Walk<'_, 'tcx> {
    fn events(&self, step: usize) -> std::ops::Range<usize> {
        self.points.partition_point(|&p| p <= step)..self.points.partition_point(|&p| p <= step + 1)
    }

    // A named pointer starts a new operand. Private steps
    // preserve the operand as well as its (usually older) origin.
    fn pointer_read(
        &self,
        h: &History,
        step: usize,
        local: Local,
        mode: Mode,
    ) -> Check<Option<Id>> {
        let c = self.carriers.get(&local).ok_or(bad(step, "pointer read"))?;
        let Some(slot) = self.outline.named(local) else {
            return Ok(c.operand);
        };
        let mut ids = self.events(step).filter(|&id| {
            matches!(h.events[id].action,
                Read{source,receipt,mode:ref m} if source.slot == slot && Some(receipt)==c.receipt
                && (*m==mode || (mode==Mode::Share && *m==Mode::Copy)))
        });
        let k = ids.next().ok_or(bad(step, "pointer transfer"))?;
        if ids.next().is_some() {
            return Err(bad(step, "ambiguous pointer transfer"));
        }
        Ok(Some(k))
    }

    fn region(&self, l: Local, regions: &Regions) -> Check<usize> {
        let ty::Ref(r, _, _) = *self.facts.body.local_decls[l].ty.kind() else {
            return Err(bad(0, "expected reference local"));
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

    fn storage_end(&self, loc: Location) -> Check<crate::steps::Site> {
        let span = self.facts.body.source_info(loc).span;
        if span.from_expansion()
            && (self.formats.support.contains(&loc) || self.temporaries.support.contains(&loc))
        {
            // The private pointer may belong to a nested call.
            // Its verified storage can end in the enclosing format.
            // Only that invocation supplies a student boundary.
            let invocation = super::site(self.file, span.source_callsite())?;
            if !self.formats.calls.iter().any(|f| f.site == invocation) {
                return Err(Error::Source);
            }
            let last = invocation.end.checked_sub(1).ok_or(Error::Source)?;
            return self.file.range(last, invocation.end).ok_or(Error::Source);
        }
        super::site(self.file, span)
    }

    // The private array and scalar results need the same
    // witnesses as named borrows. They have no borrow event.
    fn reserve(
        &mut self,
        h: &mut History,
        i: usize,
        issues: &BTreeSet<(usize, usize, usize)>,
    ) -> Check<(usize, usize, Option<Id>)> {
        let loc = self.path[i];
        let b = &self.facts.body;
        let Some(S::Assign(a)) = b[loc.block]
            .statements
            .get(loc.statement_index)
            .map(|s| &s.kind)
        else {
            return Err(bad(i, "reserve assignment"));
        };
        let Rvalue::Ref(r, actual, place) = &a.1 else {
            return Err(bad(i, "reserve kind"));
        };
        let access = crate::steps::lowered::access(*actual, *place, b.source_info(loc).span)
            .map_err(|_| bad(i, "borrowed place"))?;
        let point = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?
            .mid_index(loc)
            .as_usize();
        let map = self.facts.borrow_set.location_map();
        let (index, _, loan) = map.get_full(&loc).ok_or(bad(i, "borrow set"))?;
        let ty::ReVar(vid) = r.kind() else {
            return Err(bad(i, "issue region"));
        };
        if !a.0.projection.is_empty()
            || loan.reserve_location() != loc
            || loan.borrowed_place() != *place
            || loan.assigned_place() != a.0
            || loan.region() != vid
            || loan.kind() != *actual
            || !issues.contains(&(vid.as_usize(), index, point))
        {
            return Err(bad(i, "issue facts"));
        }
        if access.through {
            if let Some(&after) = self.dead.get(&place.local) {
                if after <= i + 1 || self.killed.insert(index, after).is_some() {
                    return Err(bad(i, "reborrow base storage"));
                }
            } else if !(1..=b.arg_count).contains(&place.local.index()) {
                return Err(bad(i, "missing base storage"));
            }
        }
        let mut public = self
            .events(i)
            .filter(|&k| matches!(h.events[k].action, Borrow { .. }));
        let Some(k) = public.next() else {
            if self.formats.private.contains_key(&place.local)
                || self.formats.temporaries.contains_key(&place.local)
            {
                if !access.direct_shared() {
                    return Err(bad(i, "private format borrow"));
                }
            } else if let Some(&slot) = self.temporaries.addresses.saved.get(&loc) {
                if !access.direct_shared()
                    || place.as_local() != Some(slot)
                    || self.outline.named(slot).is_some()
                    || !self.events(i).is_empty()
                    || self
                        .evidence
                        .pointer_slots
                        .insert(
                            slot.index(),
                            Witness {
                                index,
                                reserve: position(loc),
                            },
                        )
                        .is_some()
                {
                    return Err(bad(i, "private pointer address"));
                }
            } else if !access.through && self.outline.named(place.local).is_none() {
                let k = self.events(i).find(|&k|
                    matches!(h.events[k].action,Lend{access:actual,value,..} if actual==access && value+1==k)
                ).ok_or(bad(i,"temporary receiver"))?;
                if self
                    .evidence
                    .temporaries
                    .insert(
                        k,
                        Witness {
                            index,
                            reserve: position(loc),
                        },
                    )
                    .is_some()
                {
                    return Err(bad(i, "repeated receiver"));
                }
                return Ok((index, vid.as_usize(), Some(k)));
            } else if access.through && self.outline.named(place.local).is_none() {
                let c = self
                    .carriers
                    .get(&place.local)
                    .ok_or(bad(i, "temporary supplier"))?;
                let operand = c.operand.ok_or(bad(i, "private operand"))?;
                h.shared
                    .forwarded
                    .entry(operand)
                    .or_default()
                    .push(Forward {
                        kind: access.kind,
                        cut: self.events(i).start,
                        storage: if access.kind == BorrowKind::Reserved {
                            None
                        } else {
                            let stop = self.path[self.killed[&index] - 1];
                            Some(self.storage_end(stop)?)
                        },
                    });
                self.evidence
                    .forwarded
                    .entry(operand)
                    .or_default()
                    .push(Witness {
                        index,
                        reserve: position(loc),
                    });
            } else {
                return Err(bad(i, "unmatched issue"));
            }
            return Ok((index, vid.as_usize(), None));
        };
        let Borrow {
            source,
            receipt,
            access: seen,
        } = h.events[k].action
        else {
            unreachable!()
        };
        if public.next().is_some()
            || Some(source.slot) != self.outline.named(place.local)
            || seen != access
        {
            return Err(bad(i, "wrong owner"));
        }
        // The last public issue reaching the base is the parent.
        // A formatting address borrows the slot, not its referent.
        let parent = if access.through {
            let c = self
                .carriers
                .get(&place.local)
                .ok_or(bad(i, "missing base"))?;
            if c.receipt != Some(receipt) {
                return Err(bad(i, "base receipt"));
            }
            c.trail
                .iter()
                .rev()
                .find_map(|idx| self.issued.get(idx).copied())
        } else {
            None
        };
        if h.shared
            .loans
            .insert(
                k,
                Loan {
                    owner: source.slot,
                    receipt,
                    parent,
                },
            )
            .is_some()
            || self.issued.insert(index, k).is_some()
            || self
                .evidence
                .issues
                .insert(
                    k,
                    Witness {
                        index,
                        reserve: position(loc),
                    },
                )
                .is_some()
        {
            return Err(bad(i, "repeated issue"));
        }
        Ok((index, vid.as_usize(), Some(k)))
    }

    fn suppliers(
        &mut self,
        tcx: TyCtxt<'tcx>,
        h: &mut History,
        input: &PoloniusInput,
    ) -> Check<()> {
        let b = &self.facts.body;
        let table = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?;
        relations::locations(self, input, table)?;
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

        // Only require a point-specific edge for a Ref with a pointer
        // base. Other constraints, including universal ties, can occur
        // at every location. Keep only edges to such borrow regions.
        let reborrow_points: BTreeSet<_> = self
            .path
            .iter()
            .filter_map(|&loc| {
                let S::Assign(a) = &b[loc.block].statements.get(loc.statement_index)?.kind else {
                    return None;
                };
                let Rvalue::Ref(r, _, p) = a.1 else {
                    return None;
                };
                if p.projection.is_empty() {
                    return None;
                }
                let ty::ReVar(v) = r.kind() else {
                    return None;
                };
                Some((v.as_usize(), table.mid_index(loc).as_usize()))
            })
            .collect();
        let reborrow_edges: BTreeSet<_> = input
            .subset_base
            .iter()
            .filter(|(_, to, at)| reborrow_points.contains(&(to.as_usize(), at.as_usize())))
            .map(|&(from, to, at)| (from.as_usize(), to.as_usize(), at.as_usize()))
            .collect();

        let mut parameters = BTreeSet::new();
        for l in b.args_iter().filter(|&l| b.local_decls[l].ty.is_ref()) {
            let slot = self.outline.named(l).ok_or(Error::Binding)?;
            let origin = Origin::Parameter(slot);
            let region = self.region(l, &regions)?;
            let receipt = h
                .events
                .iter()
                .position(|e| matches!(e.action,Enter{slot:s} if s==slot))
                .ok_or(Error::Binding)?;
            // The signature ties the local to one fresh universal
            // region in both directions. Never infer the tie from
            // equal live ranges of two unrelated parameters.
            let mut sources = input
                .universal_region
                .iter()
                .map(|v| v.as_usize())
                .filter(|v| {
                    regions.edges.get(v).is_some_and(|s| s.contains(&region))
                        && regions.edges.get(&region).is_some_and(|s| s.contains(v))
                });
            let source = sources.next().ok_or(bad(0, "missing input region"))?;
            if sources.next().is_some() || !parameters.insert(source) {
                return Err(bad(0, "shared input region"));
            }
            self.evidence.flows.insert(l.index(), vec![source, region]);
            self.carriers.insert(
                l,
                Carrier {
                    root: Some(slot),
                    trail: vec![],
                    receipt: Some(receipt),
                    operand: None,
                    origin: Some(origin),
                    region,
                    first: 0,
                    last: None,
                },
            );
            h.shared
                .references
                .insert(receipt, Reference::new(slot, origin));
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
        }
        for (i, &loc) in self.path.iter().enumerate() {
            if let Some(&(source, dest)) = self.temporaries.views.calls.get(&loc) {
                let point = table.mid_index(loc).as_usize();
                if uses.get(&source) != Some(&(i, i)) || !defs.contains(&(dest, point)) {
                    return Err(bad(i, "view argument and result"));
                }
                self.conversion(tcx, i, point, input, &regions, source, dest)?;
                continue;
            }
            let Some(s) = b[loc.block].statements.get(loc.statement_index) else {
                continue;
            };
            let S::Assign(a) = &s.kind else { continue };
            let dest = a.0.local;
            if !a.0.projection.is_empty()
                || !b.local_decls[dest].ty.is_ref()
                || self.formats.private.contains_key(&dest)
            {
                continue;
            }
            let point = table.mid_index(loc).as_usize();
            if !defs.contains(&(dest, point)) {
                return Err(bad(i, "definition"));
            }
            let region = self.region(dest, &regions)?;
            let mut base = None;
            let mut trail = Vec::new();
            let (origin, from, root, operand) = match &a.1 {
                Rvalue::Ref(r, kind, p)
                    if matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]) =>
                {
                    // Every reborrow needs its particular pointer and
                    // edge. BorrowSet ignores only the shared base.
                    let source = self
                        .carriers
                        .get(&p.local)
                        .ok_or(bad(i, "reborrow supplier"))?;
                    let ty::ReVar(v) = r.kind() else {
                        return Err(bad(i, "reborrow region"));
                    };
                    let via = v.as_usize();
                    if !reborrow_edges.contains(&(source.region, via, point)) {
                        return Err(bad(i, "reborrow constraints"));
                    }
                    self.evidence.reborrows.insert(
                        dest.index(),
                        Reborrow {
                            source: p.local.index(),
                            at: position(loc),
                        },
                    );
                    trail.clone_from(&source.trail);
                    base = Some(source.region);
                    let parent = source.origin;
                    let pending = source.operand;
                    let root = source.root;
                    let ty::Ref(_, _, mutability) = *b.local_decls[p.local].ty.kind() else {
                        return Err(bad(i, "reborrow base"));
                    };
                    if mutability.is_mut() {
                        let (index, region, public) = self.reserve(h, i, &issues)?;
                        if region != via
                            || public.is_some() != self.outline.named(p.local).is_some()
                        {
                            return Err(bad(i, "reborrow identity"));
                        }
                        trail.push(index);
                        (
                            public.map(Origin::Issue).or(parent),
                            via,
                            root,
                            public.or(pending),
                        )
                    } else {
                        if map.contains_key(&loc) || *kind != mir::BorrowKind::Shared {
                            return Err(bad(i, "ignored reborrow"));
                        }
                        (
                            parent,
                            via,
                            root,
                            self.pointer_read(h, i, p.local, Mode::Share)?,
                        )
                    }
                }
                Rvalue::Ref(_, _, p) if self.temporaries.addresses.saved.contains_key(&loc) => {
                    let (index, region, None) = self.reserve(h, i, &issues)? else {
                        return Err(bad(i, "public outer address"));
                    };
                    let inner = self
                        .carriers
                        .get(&p.local)
                        .ok_or(bad(i, "unsupplied pointer"))?;
                    trail.push(index);
                    (None, region, None, inner.operand)
                }
                Rvalue::Ref(_, _, p) => {
                    let owner = self.outline.named(p.as_local().ok_or(Error::Operand)?);
                    let (index, region, Some(k)) = self.reserve(h, i, &issues)? else {
                        return Err(bad(i, "missing address"));
                    };
                    if owner.is_none() != self.evidence.temporaries.contains_key(&k) {
                        return Err(bad(i, "different receiver"));
                    }
                    trail.push(index);
                    (owner.map(|_| Origin::Issue(k)), region, owner, Some(k))
                }
                Rvalue::Use(Operand::Constant(c)) => {
                    let ty::Ref(r, t, mir::Mutability::Not) = *c.const_.ty().kind() else {
                        return Err(bad(i, "literal reference"));
                    };
                    let ty::ReVar(v) = r.kind() else {
                        return Err(bad(i, "literal region"));
                    };
                    if !t.is_str() && !self.temporaries.addresses.promotions.contains(&loc) {
                        return Err(bad(i, "literal type"));
                    }
                    (Some(Origin::Literal), v.as_usize(), None, None)
                }
                Rvalue::Use(o @ (Operand::Copy(p) | Operand::Move(p))) => {
                    if !p.projection.is_empty() {
                        return Err(bad(i, "pointer operand"));
                    }
                    let moved = matches!(o, Operand::Move(_));
                    if self.outline.named(p.local).is_some()
                        && moved
                            != matches!(
                                b.local_decls[p.local].ty.kind(),
                                ty::Ref(_, _, mir::Mutability::Mut)
                            )
                    {
                        return Err(bad(i, "pointer operand mode"));
                    }
                    let mode = if moved { Mode::Move } else { Mode::Copy };
                    let source = self
                        .carriers
                        .get(&p.local)
                        .ok_or(bad(i, "missing supplier"))?;
                    trail.clone_from(&source.trail);
                    (
                        source.origin,
                        source.region,
                        source.root,
                        self.pointer_read(h, i, p.local, mode)?,
                    )
                }
                _ => return Err(bad(i, "unsupported supplier")),
            };
            let mut path = regions
                .path(from, region)
                .ok_or(bad(i, "unconnected regions"))?;
            if let Some(r) = base {
                path.insert(0, r);
            }
            let receipt = if let Some(slot) = self.outline.named(dest) {
                let id = self
                    .events(i)
                    .find(|&k| matches!(h.events[k].action,Write{target,..} if target.slot==slot))
                    .ok_or(bad(i, "named definition"))?;
                let Write { ref input, .. } = h.events[id].action else {
                    unreachable!()
                };
                if *input != operand.map_or(Input::Constant, Input::From) {
                    return Err(bad(i, "wrong operand at installation"));
                }
                let source = origin.ok_or(bad(i, "temporary escaped into a binding"))?;
                h.shared.references.insert(id, Reference::new(slot, source));
                Some(id)
            } else {
                None
            };
            self.evidence.flows.insert(dest.index(), path);
            if self
                .carriers
                .insert(
                    dest,
                    Carrier {
                        root,
                        trail,
                        origin,
                        region,
                        receipt,
                        operand,
                        first: i + 1,
                        last: None,
                    },
                )
                .is_some()
            {
                return Err(bad(i, "second value"));
            }
        }
        let hidden = self.formatting(tcx, h, input, &regions, &issues)?;
        let forwarded: usize = self.evidence.forwarded.values().map(Vec::len).sum();
        if map.len()
            != self.issued.len()
                + hidden
                + forwarded
                + self.evidence.temporaries.len()
                + self.evidence.pointer_slots.len()
            || issues.len() != map.len()
            || self.evidence.issues.len() != self.issued.len()
            || h.shared.loans.len() != self.issued.len()
        {
            return Err(bad(0, "issue inventory"));
        }
        self.interior = relations::origins(self, tcx, input, &regions)?;
        for c in self.carriers.values() {
            if let Some(Origin::Issue(k)) = c.origin {
                let public = c
                    .trail
                    .iter()
                    .rev()
                    .filter_map(|i| self.issued.get(i).copied());
                let mut next = Some(k);
                for seen in public {
                    if Some(seen) != next {
                        return Err(bad(c.first, "issue ancestry"));
                    }
                    next = h.shared.loans[&seen].parent;
                }
                if next.is_some() {
                    return Err(bad(c.first, "incomplete issue ancestry"));
                }
            }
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

    fn alive(&self, index: usize, step: usize) -> bool {
        self.killed.get(&index).is_none_or(|&stop| step < stop)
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
        let mut previous: Option<(usize, BTreeSet<Id>)> = None;
        let mut ended = BTreeSet::new();
        // Track the last actual use through each loan, including
        // after StorageDead has removed it from the borrow set.
        let mut last = BTreeMap::<usize, usize>::new();
        let mut note = |index, step| {
            let end = last.entry(index).or_insert(step);
            *end = (*end).max(step);
        };
        for c in self.carriers.values() {
            if let Some(step) = c.last {
                for &index in &c.trail {
                    note(index, step);
                }
            }
        }
        for p in &self.packed {
            note(p.index, p.until);
        }
        for period in &self.lifetimes {
            for &index in &self.interior[&period.local] {
                note(index, period.last);
            }
        }
        // Region liveness can have holes. Only generation can add a
        // loan. A later use of another value of the same type cannot
        // bring a previously ended restriction back.
        let mut continuing = BTreeSet::new();
        for (i, &loc) in self.path.iter().enumerate() {
            // Liveness comes from actual uses, including inspections
            // and saved operands. Compare it to the COMPLETE loan set
            // after early kills, even where no mark will be drawn.
            let mut demand = BTreeSet::new();
            for c in self.carriers.values().filter(|c| c.live(i)) {
                demand.extend(
                    c.trail
                        .iter()
                        .copied()
                        .filter(|index| self.alive(*index, i)),
                );
            }
            demand.extend(
                self.packed
                    .iter()
                    .filter(|p| p.live(i) && self.alive(p.index, i))
                    .map(|p| p.index),
            );
            for period in self.lifetimes.iter().filter(|p| p.live(i)) {
                demand.extend(
                    self.interior[&period.local]
                        .iter()
                        .copied()
                        .filter(|index| self.alive(*index, i) && continuing.contains(index)),
                );
            }
            for p in self
                .packed
                .iter()
                .filter(|p| p.live(i) && !continuing.contains(&p.index))
            {
                demand.remove(&p.index);
            }
            cursor.seek_before_primary_effect(loc);
            let read = |loan: rustc_borrowck::consumers::BorrowIndex| loan.as_usize();
            let before: BTreeSet<_> = cursor.get().iter().map(read).collect();
            if before != demand {
                return Err(bad(i, "live carriers and loans"));
            }
            self.phases(h, i, &before)?;
            if let Some((index, _, _)) = self.facts.borrow_set.location_map().get_full(&loc) {
                demand.insert(index);
            }
            demand.retain(|index| self.alive(*index, i + 1));
            cursor.seek_after_primary_effect(loc);
            let after: BTreeSet<_> = cursor.get().iter().map(read).collect();
            if after != demand {
                return Err(bad(i, "generation or write"));
            }
            continuing.clone_from(&after);
            // Both comparisons include private format loans. Only now can
            // we restrict the transitions to student-visible issues.
            let visible = |set: BTreeSet<usize>| {
                set.into_iter()
                    .filter_map(|index| self.issued.get(&index).copied())
                    .collect::<BTreeSet<_>>()
            };
            let before = visible(before);
            let after = visible(after);
            // First account for early region exits, then for kills
            // by the primary effect at this particular instruction.
            if let Some((at, live)) = &previous {
                if !before.is_subset(live) {
                    return Err(bad(i, "unexplained entry"));
                }
                for &issue in live.difference(&before) {
                    if !ended.insert(issue) {
                        return Err(bad(i, "second end on a chain"));
                    }
                    let end = self.reason(h, issue, *at)?;
                    h.shared.ends.push(end);
                    self.evidence.ends.push(Transition {
                        issue,
                        after: position(self.path[*at]),
                        before: position(loc),
                    });
                }
            } else if !before.is_empty() {
                return Err(bad(i, "issue before entry"));
            }
            for &issue in before.difference(&after) {
                let slot = h.shared.loans[&issue].owner;
                let at = self
                    .events(i)
                    .find(|&k| matches!(h.events[k].action,Retire{slot:s} if s==slot))
                    .ok_or(bad(i, "unmatched primary kill"))?;
                if !ended.insert(issue)
                    || self.killed.get(&self.evidence.issues[&issue].index) != Some(&(i + 1))
                {
                    return Err(bad(i, "repeated or premature storage end"));
                }
                let step = *last
                    .get(&self.evidence.issues[&issue].index)
                    .filter(|&&step| step > i)
                    .ok_or(bad(i, "storage kill without a later use"))?;
                let usage = self.reason(h, issue, step)?;
                h.shared.ends.push(LoanEnd {
                    issue,
                    after: at,
                    by: Holder::Storage {
                        slot,
                        last: usage.after,
                    },
                });
                self.evidence.ends.push(Transition {
                    issue,
                    after: position(loc),
                    before: position(loc),
                });
            }
            previous = Some((i, after));
        }
        if previous.is_some_and(|(_, live)| !live.is_empty())
            || ended.iter().ne(h.shared.loans.keys())
        {
            return Err(bad(0, "missing end"));
        }
        Ok(())
    }

    fn reason(&self, h: &History, issue: Id, i: usize) -> Check<LoanEnd> {
        // A receiving slot can already witness the loan at the copy
        // or issue. A later ForLet inspection can outlast inner drops.
        self.events(i)
            .rev()
            .find_map(|after| {
                let (slot, receipt) = match h.events[after].action {
                    Complete { call } => {
                        let by = self
                            .last_operand
                            .at(call, self.evidence.issues[&issue].index)?;
                        return Some(LoanEnd { issue, after, by });
                    }
                    Write { target, .. } => (target.slot, after),
                    Read {
                        source, receipt, ..
                    }
                    | Load {
                        source, receipt, ..
                    }
                    | Store {
                        target: source,
                        receipt,
                        ..
                    }
                    | DropThrough {
                        target: source,
                        receipt,
                    } => (source.slot, receipt),
                    Inspect { slot, receipt } => (slot, receipt),
                    Borrow {
                        source, receipt, ..
                    } => (source.slot, receipt),
                    Build { ref fields, .. } => {
                        let by = fields.iter().rev().find_map(|field| {
                            let Element::Produced(k) = field.element else {
                                return None;
                            };
                            let held = h.shared.enclosed.get(&k)?;
                            held.issues.contains(&issue).then_some(held.by)
                        })?;
                        return Some(LoanEnd { issue, after, by });
                    }
                    _ => return None,
                };
                if let Some(held) = h.shared.enclosed.get(&receipt) {
                    if held.issues.contains(&issue) && held.last == after {
                        return Some(LoanEnd {
                            issue,
                            after,
                            by: held.by,
                        });
                    }
                }
                let r = h.shared.references.get(&receipt)?;
                let local = self.outline.vars[slot].local;
                let chain = &self.carriers.get(&local)?.trail;
                (r.slot == slot && chain.contains(&self.evidence.issues[&issue].index)).then_some(
                    LoanEnd {
                        issue,
                        after,
                        by: Holder::Named { slot, receipt },
                    },
                )
            })
            .ok_or(bad(i, "no carrier at last point"))
    }

    fn bounds(&self, g: &Gap, events: &[Event]) -> Check<(usize, usize)> {
        let mut lo = g.cut.checked_sub(1).map_or(0, |k| self.points[k]);
        let mut hi = self.path.len() - 1;
        for v in &self.outline.vars {
            if let Some(&dead) = self.dead.get(&v.local) {
                if v.scope.last < g.first {
                    lo = lo.max(dead);
                } else {
                    hi = hi.min(dead - 1);
                }
            }
        }
        // The private base of a reborrow can have died even if a
        // descendant is used again. Pin its side of the insertion
        // independently of the public effects bounding the gap.
        for (&index, &after) in &self.killed {
            if self.issued.contains_key(&index) {
                continue;
            }
            let at = self.path[after - 1];
            let end = self.storage_end(at)?;
            if end.last < g.first {
                lo = lo.max(after)
            } else {
                hi = hi.min(after - 1)
            }
        }
        // A semicolon after a unit tail intercepts delivery to the
        // return place or to a still invisible binding. MIR can write
        // that unit on the call edge or just before temporary cleanup.
        // Account for storage first. Only this unit can already have
        // been delivered. Bound the interval by the next effect as
        // usual, including all of the named and private closes above.
        let mut next = g.cut;
        if self.points.get(next).is_some_and(|&end| end <= lo) {
            match events[next].action {
                Write { target, .. } => {
                    let v = &self.outline.vars[target.slot];
                    if v.kind != Kind::Value(Ground::Unit)
                        || v.uninitialized
                        || v.token.first >= g.first
                        || g.active.contains(&target.slot)
                    {
                        return Err(bad(lo, "a store straddles this gap"));
                    }
                }
                Return { .. } if self.facts.body.return_ty().is_unit() => {}
                _ => return Err(bad(lo, "an operation straddles this gap")),
            }
            next += 1;
        }
        if let Some(&point) = self.points.get(next) {
            hi = hi.min(point.checked_sub(1).ok_or(bad(lo, "empty prefix"))?);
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
                let (operand, last) = match by {
                    Holder::Argument { operand, call } => (operand, call - 1),
                    Holder::Contribution { operand, build } => (operand, build),
                    _ => unreachable!(),
                };
                if operand < g.cut && g.cut <= last {
                    if let Some(c) = self.carriers.get(&local) {
                        lo = lo.max(c.first);
                    }
                    if let Some(p) = self.lifetimes.iter().find(|p| p.local == local) {
                        lo = lo.max(p.first);
                    }
                }
            }
            if lo > hi {
                return Err(bad(lo, "argument not ready"));
            }
            let mut holders = BTreeMap::<Slot, Vec<Demand>>::new();
            let mut need = |index, by| -> Check<()> {
                if self.alive(index, lo) != self.alive(index, hi) {
                    return Err(bad(lo, "base dies inside gap"));
                }
                if let Some(&issue) = self.issued.get(&index) {
                    if self.alive(index, lo)
                        && issue < g.cut
                        && h.shared
                            .ends
                            .iter()
                            .any(|end| end.issue == issue && end.after >= g.cut)
                    {
                        let owner = h.shared.loans[&issue].owner;
                        holders.entry(owner).or_default().push(Demand { issue, by });
                    }
                }
                Ok(())
            };
            for (&local, c) in &self.carriers {
                if !matches!(c.origin, Some(Origin::Issue(_))) {
                    continue;
                }
                if c.first > hi || c.last.is_none_or(|last| last < lo) {
                    continue;
                }
                if !c.live(lo) || !c.live(hi) {
                    return Err(bad(lo, "carrier changes within insertion"));
                }
                let by = if let Some(slot) = self.outline.named(local) {
                    let pos = g
                        .active
                        .binary_search(&slot)
                        .map_err(|_| bad(lo, "carrier is out of scope"))?;
                    let receipt = c.receipt.ok_or(bad(lo, "named carrier"))?;
                    if g.slots[pos].state != State::Full(receipt) {
                        return Err(bad(lo, "wrong reference at gap"));
                    }
                    Holder::Named { slot, receipt }
                } else {
                    *self
                        .saved
                        .get(&local)
                        .ok_or(bad(lo, "anonymous carrier at gap"))?
                };
                for &index in c.trail.iter().rev() {
                    need(index, by)?;
                }
            }
            for p in &self.lifetimes {
                if p.first > hi || p.last < lo {
                    continue;
                }
                let by = if let Some(slot) = self.outline.named(p.local) {
                    let receipt = p.receipt.ok_or(bad(lo, "loan without receipt"))?;
                    let pos = g
                        .active
                        .binary_search(&slot)
                        .map_err(|_| bad(lo, "lifetime out of scope"))?;
                    if g.slots[pos].state != State::Full(receipt) {
                        return Err(bad(lo, "wrong whole value at gap"));
                    }
                    Holder::Named { slot, receipt }
                } else if let Some(&by) = self.saved.get(&p.local) {
                    by
                } else {
                    // A private box cannot be a second public holder.
                    continue;
                };
                if !p.live(lo) || !p.live(hi) {
                    return Err(bad(lo, "product changes within gap"));
                }
                for &index in &self.interior[&p.local] {
                    need(index, by)?;
                }
            }
            // An earlier format argument may already be waiting
            // even while ordinary calls evaluate later arguments.
            // Use the same proven transfers as the loan inventory.
            for p in &self.packed {
                let Some(by) = p.by else { continue };
                if p.start >= hi || p.until < lo {
                    continue;
                }
                if !p.live(lo) || !p.live(hi) {
                    return Err(bad(lo, "format operand changes within insertion"));
                }
                need(p.index, by)?;
            }
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(mut list) = holders.remove(&slot) {
                    if h.shared.enclosed.is_empty() {
                        list.sort_by_key(|item| item.by);
                    } else {
                        list.sort_by_key(|item| (item.by, item.issue));
                        list.dedup();
                    }
                    for demand in &list {
                        let index = self.evidence.issues[&demand.issue].index;
                        let (_, loan) = self
                            .facts
                            .borrow_set
                            .location_map()
                            .get_index(index)
                            .ok_or(bad(lo, "loan at gap"))?;
                        if loan.borrowed_place().projection.is_empty() {
                            a.assign = false;
                        }
                        if matches!(loan.kind(), mir::BorrowKind::Mut { .. }) {
                            // Even immediately before the call, a reservation
                            // has not activated yet.
                            if let Some(at) = self.evidence.activations.get(&index) {
                                let Holder::Argument { call, .. } = demand.by else {
                                    return Err(bad(lo, "reservation holder"));
                                };
                                if *at != position(self.path[self.points[call] - 1])
                                    || hi >= self.points[call]
                                {
                                    return Err(bad(lo, "reservation past call"));
                                }
                            } else {
                                a.read = false;
                            }
                        }
                    }
                    a.demands = list;
                    a.exclusive = false;
                    if let Some(t) = &mut a.take {
                        *t = false;
                    }
                }
                if let State::Full(id) = a.state {
                    if let Some(t) = &mut a.take {
                        // A future dereference uses its pointer even
                        // when no later instruction borrows it.
                        if last_issue.get(&id).is_some_and(|&k| k >= g.cut)
                            || self
                                .carriers
                                .get(&self.outline.vars[slot].local)
                                .is_some_and(|c| c.receipt == Some(id) && c.live(lo))
                        {
                            *t = false;
                        }
                    }
                    let past = |lost| match lost {
                        Loss::Move(k)
                        | Loss::Replace(k)
                        | Loss::Borrow(k)
                        | Loss::Activation(k)
                        | Loss::Read(k)
                        | Loss::Reservation(k)
                        | Loss::SharedBorrow(k)
                        | Loss::Update(k) => self.points[k] <= lo,
                        Loss::Close(s) => self.dead[&self.outline.vars[s].local] <= lo,
                    };
                    let lost = h
                        .shared
                        .blocked
                        .get(&id)
                        .filter(|b| {
                            b.bridge
                                .map_or_else(|| past(b.cause), |k| self.points[k] <= lo)
                        })
                        .map(|b| b.cause)
                        .or_else(|| {
                            h.shared
                                .references
                                .get(&id)
                                .and_then(|r| r.lost)
                                .filter(|&v| past(v))
                        });
                    if let Some(lost) = lost {
                        a.invalid = Some(lost);
                        a.read = false;
                        a.exclusive = false;
                        if let Some(t) = &mut a.take {
                            *t = false;
                        }
                    }
                }
                if let Some(through) = &mut a.through {
                    through.read = a.read;
                    through.write = a.read && a.demands.is_empty();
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
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("10/copies", |tcx, file| {
        for name in ["separate", "layers"] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let attempt = |change: fn(&mut PoloniusInput)| {
                let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
                let mut h = m.trace().unwrap();
                let mut input = m.facts.input_facts.as_deref().unwrap().clone();
                change(&mut input);
                prove(&m, &input, &mut h)
            };
            attempt(|_| {}).unwrap();
            let edits: [fn(&mut PoloniusInput); 5] = [
                |raw| {
                    raw.loan_issued_at.pop().unwrap();
                },
                |raw| raw.var_used_at.clear(),
                |raw| raw.use_of_var_derefs_origin.clear(),
                |raw| raw.var_defined_at.clear(),
                |raw| raw.subset_base.clear(),
            ];
            for (i, change) in edits.into_iter().enumerate() {
                assert!(
                    matches!(attempt(change), Err(Error::Loan { .. })),
                    "{name} alteration {i}"
                );
            }
        }
    });
}

#[test]
fn one_carrier_cannot_stand_in_for_both_call_operands() {
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("11/holders", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "repeated")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        for id in [4, 5] {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            let actual = prove(&m, &input, &mut h).unwrap();
            let lost = actual.arguments[&id];
            let path = &actual.flows[&lost];
            assert!(actual.reborrows.contains_key(&lost));
            let mut broken = input.clone();
            broken
                .subset_base
                .retain(|(sup, sub, _)| (sup.as_usize(), sub.as_usize()) != (path[0], path[1]));
            h.shared = Shared::default();
            assert!(matches!(
                prove(&m, &broken, &mut h),
                Err(Error::Loan {
                    reason: "reborrow constraints",
                    ..
                })
            ));
            // Keep the other use and the compiler's complete live loan
            // set. Only the use of this particular temporary is absent.
            input.var_used_at.retain(|(local, _)| local.index() != lost);
            h.shared = Shared::default();
            assert!(matches!(
                prove(&m, &input, &mut h),
                Err(Error::Loan {
                    reason: "MIR accesses",
                    ..
                })
            ));
        }
    });
}

#[test]
fn equal_origins_cannot_exchange_their_operands() {
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("19/same_place", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "copies")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let inspect = |change: fn(&mut History)| {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            change(&mut h);
            prove(&m, m.facts.input_facts.as_deref().unwrap(), &mut h)
        };
        inspect(|_| {}).unwrap();
        // a and b have the same type and keep the same issue.
        // Event 4 supplied a, event 7 must supply b.
        let earlier = inspect(|h| {
            let Write { input, .. } = &mut h.events[8].action else {
                panic!()
            };
            assert_eq!(*input, Input::From(7));
            *input = Input::From(4);
        });
        assert!(matches!(
            earlier,
            Err(Error::Loan {
                reason: "wrong operand at installation",
                ..
            })
        ));
        // At the second call the saved address must be the one
        // obtained for this occurrence, even with the same formal.
        let reused = inspect(|h| {
            let Call { args, .. } = &mut h.events[15].action else {
                panic!()
            };
            assert_eq!(args[0], Input::From(13));
            args[0] = Input::From(10);
        });
        assert!(matches!(
            reused,
            Err(Error::Loan {
                reason: "argument order",
                ..
            })
        ));
    });
}
