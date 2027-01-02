//! Demand independently reconstructed on the actual analysis MIR.
//! A reaching value tells us which issue a variable holds. A region
//! path and a real use tell us why rustc still requires that issue.
mod activation;
mod calls;
mod conflicts;
mod contents;
mod definitions;
mod departures;
pub(super) mod edits;
mod format;
mod invalidations;
mod items;
mod iteration;
mod relations;

use super::{Check, Error, Kind, Machine, Outline};
use crate::steps::{
    history::{Action::*, *},
    lowered::{Definition, Source},
    written::Slot,
};
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, PoloniusInput};
use rustc_middle::{
    mir::{self, Local, Location, Operand, Rvalue, StatementKind as S},
    ty::{self, TyCtxt},
};
use rustc_mir_dataflow::Analysis;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, PartialEq, Eq, Default, Serialize)]
pub(super) struct Evidence {
    /// Replay of every non-formatting address transfer on this walk.
    #[serde(skip)]
    pub(super) definitions: Vec<Definition>,
    #[serde(skip)]
    edits: edits::Watches,
    /// Early and primary sets on each ordinary prefix. Spend these
    /// in the graph comparison, not in the public trace.
    #[serde(skip)]
    at: BTreeMap<Location, Primary>,
    #[serde(skip)]
    departures: departures::Index,
    /// Prefix lengths through the storage ends of private bases.
    #[serde(skip)]
    pub(super) private_ends: BTreeSet<usize>,
    /// Exact transition order. Identify the corresponding
    /// public ends by issue, not by position in the two lists.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    ends: Vec<Transition>,
    /// All reborrows by destination, in order of definition.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    reborrows: BTreeMap<usize, Vec<Reborrow>>,
    /// Public issue -> compiler index and reserve location.
    issues: BTreeMap<Id, Witness>,
    /// Each borrow of *scratch is a loan in its own right.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    forwarded: BTreeMap<Id, Vec<Witness>>,
    /// Actual loan index -> activating location (not its successor).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    activations: BTreeMap<usize, [usize; 2]>,
    /// One region path for each definition of a destination local.
    flows: BTreeMap<usize, Vec<Vec<usize>>>,
    /// For a local with additional obligations on the graph, the
    /// complete borrow indices reaching its region on the graph.
    /// `issues` still describes only this visit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    joint: BTreeMap<usize, BTreeSet<usize>>,
    /// Formal inputs for all shared arguments, including literals.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    formals: Vec<calls::Formal>,
    /// Public argument -> actual operand local used on the return edge.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    arguments: BTreeMap<Id, usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    formatting: Vec<format::Proof>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    receivers: Vec<items::Receiver>,
}

impl Evidence {
    pub(super) fn empty(&self) -> bool {
        self.issues.is_empty()
            && self.activations.is_empty()
            && self.forwarded.is_empty()
            && self.flows.is_empty()
            && self.joint.is_empty()
            && self.formals.is_empty()
            && self.formatting.is_empty()
            && self.receivers.is_empty()
            && self.arguments.is_empty()
            && self.ends.is_empty()
            && self.reborrows.is_empty()
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Primary {
    before: BTreeSet<usize>,
    after: BTreeSet<usize>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Witness {
    index: usize,
    reserve: [usize; 2],
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Transition {
    issue: Id,
    after: [usize; 2],
    before: [usize; 2],
}

#[derive(Debug, PartialEq, Eq, Serialize)]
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
    origin: Origin,
    region: usize,
    /// From just after definition through the last demanded
    /// instruction, possibly a dispatch rather than a use.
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
    fn record<'a>(&mut self, call: Id, operand: Id, trail: impl IntoIterator<Item = &'a usize>) {
        for &index in trail {
            self.0
                .entry((call, index))
                .and_modify(|k| *k = (*k).max(operand))
                .or_insert(operand);
        }
    }

    fn at(&self, call: Id, index: usize) -> Option<Id> {
        self.0.get(&(call, index)).copied()
    }
}

struct Walk<'a, 'tcx> {
    file: &'a super::File,
    visits: &'a [super::control::Visit],
    live: relations::Live,
    facts: &'a BodyWithBorrowckFacts<'tcx>,
    outline: &'a Outline,
    formats: &'a crate::steps::formatting::instructions::Program,
    iterator: Option<&'a crate::steps::loops::compiler::items::Protocol>,
    packed: Vec<format::Held>,
    path: &'a [Location],
    // Exact next block for a proper prefix of the normal walk.
    continuation: Option<mir::BasicBlock>,
    points: &'a [usize],
    carriers: definitions::Definitions,
    /// Compiler loans subject to a whole-body input lifetime.
    /// The map gives the corresponding parameter for each.
    universal: BTreeMap<usize, Slot>,
    // Whole-body requirements, including those with no installation
    // or no corresponding actual ancestor on this visit.
    origins: BTreeMap<Local, BTreeSet<usize>>,
    saved: BTreeMap<Local, Holder>,
    writes: BTreeMap<Id, Vec<Slot>>,
    last_operand: LastOperand,
    /// For a loan of *r only the lifetime of that base matters to a
    /// primary kill. Continue tracking its other ancestors separately.
    killed: BTreeMap<(usize, usize), usize>,
    // Multiple instances of a static loan can share its bit.
    starts: BTreeMap<usize, Vec<usize>>,
    paid: usize,
    active: Vec<BTreeMap<usize, BTreeSet<Id>>>,
    /// One end per occurrence of a local's storage, in walk order.
    deaths: BTreeMap<Local, Vec<usize>>,
    /// The compiler's public and private issues on this ordinary walk.
    reserved: BTreeSet<usize>,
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

// Every entry of BorrowSet must have a witness on an ordinary
// visit. Each walk also accounts for its exact subset in suppliers.
// A record array has its own issue even on just one arm.
pub(super) fn coverage<'tcx>(
    tcx: TyCtxt<'tcx>,
    facts: &BodyWithBorrowckFacts<'tcx>,
    paths: &mut super::Paths<super::Proof>,
) -> Check<()> {
    departures::complete(paths)?;
    let map = facts.borrow_set.location_map();
    let mut covered = BTreeSet::new();
    let mut all = BTreeMap::<Location, Primary>::new();
    for path in paths.iter() {
        let loans = &path.value.loans;
        for (&loc, sets) in &loans.at {
            let visit = all.entry(loc).or_default();
            visit.before.extend(&sets.before);
            visit.after.extend(&sets.after);
        }
        for w in loans
            .issues
            .values()
            .chain(loans.forwarded.values().flatten())
            .chain(
                loans
                    .receivers
                    .iter()
                    .flat_map(|r| [&r.address, &r.reservation]),
            )
            .chain(
                loans
                    .formatting
                    .iter()
                    .filter_map(|call| call.array.as_ref()),
            )
        {
            let (loc, _) = map.get_index(w.index).ok_or(bad(0, "unknown issue"))?;
            if position(*loc) != w.reserve {
                return Err(bad(0, "wrong issue site"));
            }
            covered.insert(w.index);
        }
    }
    if covered.len() != map.len() {
        return Err(bad(0, "unvisited issue"));
    }
    if all.is_empty() && map.is_empty() {
        return Ok(());
    }
    // Compare the *union* of actual arrivals with the fixed point
    // on the entire graph. No cursor from after a join has been
    // used to decide the earlier end on any one incoming edge.
    let b = &facts.body;
    let mut cursor = Borrows::new(tcx, b, &facts.region_inference_context, &facts.borrow_set)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let read = |loan: rustc_borrowck::consumers::BorrowIndex| loan.as_usize();
    for (loc, joint) in all {
        cursor.seek_before_primary_effect(loc);
        if cursor.get().iter().map(read).ne(joint.before) {
            return Err(bad(
                loc.statement_index,
                "joined loans before primary effect",
            ));
        }
        cursor.seek_after_primary_effect(loc);
        if cursor.get().iter().map(read).ne(joint.after) {
            return Err(bad(
                loc.statement_index,
                "joined loans after primary effect",
            ));
        }
    }
    Ok(())
}

fn prove(m: &Machine<'_, '_>, input: &PoloniusInput, h: &mut History) -> Check<Evidence> {
    let map = m.facts.borrow_set.location_map();
    let reserved: BTreeSet<_> = m
        .path
        .iter()
        .filter_map(|loc| map.get_full(loc).map(|(i, _, _)| i))
        .collect();
    // A loop without a test still has distinct entry and body walks.
    // Only a single whole walk has to contain every issue by itself.
    if m.program.normal.single().is_some() && reserved.len() != map.len() {
        return Err(bad(0, "issue outside the walk"));
    }
    let mut walk = Walk {
        file: m.file,
        visits: &m.visits,
        live: relations::Live::default(),
        facts: m.facts,
        killed: BTreeMap::new(),
        starts: BTreeMap::new(),
        paid: m.beginning(),
        active: vec![],
        outline: &m.outline,
        formats: &m.program.formats,
        iterator: m.program.iteration.as_ref().and_then(|p| p.items.as_ref()),
        packed: vec![],
        path: &m.path,
        continuation: h
            .piece
            .as_ref()
            .and_then(|p| p.to)
            .and_then(|_| m.program.iteration.as_ref().map(|p| p.header())),
        points: &m.points,
        carriers: definitions::Definitions::default(),
        universal: BTreeMap::new(),
        origins: BTreeMap::new(),
        saved: BTreeMap::new(),
        writes: BTreeMap::new(),
        last_operand: LastOperand::default(),
        deaths: BTreeMap::new(),
        reserved,
        issued: BTreeMap::new(),
        evidence: Evidence::default(),
    };
    for (i, loc) in m.path.iter().enumerate() {
        if let Some(S::StorageDead(l)) = m.body[loc.block]
            .statements
            .get(loc.statement_index)
            .map(|s| &s.kind)
        {
            walk.deaths.entry(*l).or_default().push(i + 1);
        }
        if let Some((index, _, _)) = map.get_full(loc) {
            walk.starts.entry(index).or_default().push(i);
        }
    }
    walk.suppliers(m.tcx, h, input)?;
    walk.arguments(m.tcx, h, input)?;
    walk.contents(h)?;
    walk.activations(h)?;
    let first = walk.first_conflicts(h, input)?;
    walk.intervals(m.tcx, h, &first)?;
    walk.check_receivers()?;
    walk.losses(h, &first)?;
    walk.questions(m, h)?;
    walk.evidence.departures.index(m, h, &walk.live)?;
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
        let c = self
            .carriers
            .at(local, step)
            .ok_or(bad(step, "pointer read"))?;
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
        if !regions
            .locals
            .range((l, 0)..=(l, usize::MAX))
            .copied()
            .eq([(l, index)])
        {
            return Err(bad(0, "missing use region"));
        }
        Ok(index)
    }

    // The compiler also reserves a loan of the private array. It
    // needs the same witnesses as a named borrow, but has no event.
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
            if let Some(after) = self.death(place.local, i) {
                if after <= i + 1 || self.killed.insert((index, i), after).is_some() {
                    return Err(bad(i, "reborrow base storage"));
                }
            } else if !(1..=b.arg_count).contains(&place.local.index())
                && h.piece.as_ref().is_none_or(|p| p.to.is_none())
            {
                return Err(bad(i, "missing base storage"));
            }
        }
        let mut public = self
            .events(i)
            .filter(|&k| matches!(h.events[k].action, Borrow { .. }));
        let Some(k) = public.next() else {
            if self
                .iterator
                .is_some_and(|it| it.direct.0 == loc || it.reservation.0 == loc)
            {
                return Ok((index, vid.as_usize(), None));
            }
            if self.formats.private.contains_key(&place.local) {
                if !access.direct_shared() {
                    return Err(bad(i, "private array kind"));
                }
            } else if access.through && self.outline.named(place.local).is_none() {
                let c = self
                    .carriers
                    .at(place.local, i)
                    .ok_or(bad(i, "temporary supplier"))?;
                let operand = c.operand.ok_or(bad(i, "private operand"))?;
                let until = *self
                    .killed
                    .get(&(index, i))
                    .ok_or(bad(i, "private reborrow at header"))?;
                if i >= self.paid {
                    self.evidence.private_ends.insert(until);
                }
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
                            let stop = self.path[until - 1];
                            Some(super::site(self.file, b.source_info(stop).span)?)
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
                .at(place.local, i)
                .ok_or(bad(i, "missing base"))?;
            if c.receipt != Some(receipt) {
                return Err(bad(i, "base receipt"));
            }
            match c.origin {
                Origin::Issue(k) => Some(k),
                _ => None,
            }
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
            || (self.issued.insert(index, k).is_some() && h.piece.is_none())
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
        self.live = relations::locations(self, input, table)?;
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
            self.evidence
                .flows
                .insert(l.index(), vec![vec![source, region]]);
            self.carriers.add(
                l,
                Carrier {
                    root: Some(slot),
                    trail: vec![],
                    receipt: Some(receipt),
                    operand: None,
                    origin,
                    region,
                    first: 0,
                    last: None,
                },
            )?;
            h.shared
                .references
                .insert(receipt, Reference::new(slot, origin));
        }

        for (i, &loc) in self.path.iter().enumerate() {
            let Some(s) = b[loc.block].statements.get(loc.statement_index) else {
                continue;
            };
            let S::Assign(a) = &s.kind else { continue };
            let dest = a.0.local;
            if !a.0.projection.is_empty()
                || !b.local_decls[dest].ty.is_ref()
                || self.formats.private.contains_key(&dest)
                || self.iterator.is_some_and(|it| it.receiver(dest))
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
            let value;
            let (origin, from, root, operand) = match &a.1 {
                Rvalue::Ref(r, kind, p)
                    if matches!(p.projection.as_ref(), [mir::ProjectionElem::Deref]) =>
                {
                    value = Source::Through(p.local);
                    // Every reborrow needs its particular pointer and
                    // edge. BorrowSet ignores only the shared base.
                    let source = self
                        .carriers
                        .at(p.local, i)
                        .ok_or(bad(i, "reborrow supplier"))?;
                    let ty::ReVar(v) = r.kind() else {
                        return Err(bad(i, "reborrow region"));
                    };
                    let via = v.as_usize();
                    if !reborrow_edges.contains(&(source.region, via, point)) {
                        return Err(bad(i, "reborrow constraints"));
                    }
                    self.evidence
                        .reborrows
                        .entry(dest.index())
                        .or_default()
                        .push(Reborrow {
                            source: p.local.index(),
                            at: position(loc),
                        });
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
                            public.map_or(parent, Origin::Issue),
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
                Rvalue::Ref(_, _, p) => {
                    value = Source::Address(p.local);
                    let owner = self
                        .outline
                        .named(p.as_local().ok_or(Error::Operand)?)
                        .ok_or(Error::Binding)?;
                    let (index, region, Some(k)) = self.reserve(h, i, &issues)? else {
                        return Err(bad(i, "missing public issue"));
                    };
                    trail.push(index);
                    (Origin::Issue(k), region, Some(owner), Some(k))
                }
                Rvalue::Use(Operand::Constant(c)) => {
                    let ty::Ref(r, t, mir::Mutability::Not) = *c.const_.ty().kind() else {
                        return Err(bad(i, "literal reference"));
                    };
                    let ty::ReVar(v) = r.kind() else {
                        return Err(bad(i, "literal region"));
                    };
                    if !t.is_str() {
                        return Err(bad(i, "literal type"));
                    }
                    value = Source::Literal;
                    (Origin::Literal, v.as_usize(), None, None)
                }
                Rvalue::Use(o @ (Operand::Copy(p) | Operand::Move(p))) => {
                    if !p.projection.is_empty() {
                        return Err(bad(i, "pointer operand"));
                    }
                    let moved = matches!(o, Operand::Move(_));
                    value = if moved {
                        Source::Move(p.local)
                    } else {
                        Source::Copy(p.local)
                    };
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
                        .at(p.local, i)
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
                h.shared.references.insert(id, Reference::new(slot, origin));
                Some(id)
            } else {
                None
            };
            self.evidence.definitions.push(Definition {
                at: loc,
                target: dest,
                value,
            });
            self.evidence
                .flows
                .entry(dest.index())
                .or_default()
                .push(path);
            self.carriers.add(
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
            )?;
        }
        // The primary effect of a shallow write kills loans of
        // *the old pointer*. Hold on to the through-demand for
        // the object. A later use through the new pointer is no
        // evidence for or against this restriction.
        let kills: BTreeSet<_> = input
            .loan_killed_at
            .iter()
            .map(|&(index, p)| (index.as_usize(), p))
            .collect();
        for (&issue, w) in &self.evidence.issues {
            let index = w.index;
            let (_, data) = map.get_index(index).ok_or(bad(0, "unknown reserve"))?;
            let place = data.borrowed_place();
            if place.projection.is_empty() {
                continue;
            }
            let step = self.points[issue]
                .checked_sub(1)
                .ok_or(bad(issue, "no reserve instruction"))?;
            // A definition in a later storage lifetime cannot kill
            // this dereference again. The earlier of the two stops
            // determines which subsequent conflicts concern the base.
            let replacement = self.carriers.next(place.local, step);
            let stop = self.killed.get(&(index, step)).copied();
            if let Some(next) = stop.into_iter().chain(replacement).min() {
                if !kills.contains(&(index, table.mid_index(self.path[next - 1]))) {
                    return Err(bad(next, "missing pointer kill"));
                }
                self.killed.insert((index, step), next);
            }
        }
        h.shared.caller_bound = relations::origins(self, input, &regions)?;
        let hidden = self.formatting(tcx, h, input, &regions, &issues)?
            + self.receivers(h, input, &regions, &issues)?;
        let forwarded: usize = self.evidence.forwarded.values().map(Vec::len).sum();
        if self.starts.values().map(Vec::len).sum::<usize>()
            != self.evidence.issues.len() + hidden + forwarded
            || issues.len() != map.len()
            || h.shared.loans.len() != self.evidence.issues.len()
        {
            return Err(bad(0, "issue inventory"));
        }
        for (_, c) in self.carriers.all() {
            if let Origin::Issue(k) = c.origin {
                let public = c.trail.iter().rev().filter(|i| self.issued.contains_key(i));
                let mut next = Some(k);
                for index in public {
                    let seen = next.ok_or(bad(c.first, "extra issue in trail"))?;
                    if self.evidence.issues[&seen].index != *index {
                        return Err(bad(c.first, "issue ancestry"));
                    }
                    next = h.shared.loans[&seen].parent;
                }
                if next.is_some() {
                    return Err(bad(c.first, "incomplete issue ancestry"));
                }
            }
        }
        self.carriers.check(self.path, self.outline, &self.live)?;
        for v in &self.outline.vars {
            if v.kind.is_reference() && v.entered && v.uninitialized {
                let stop = self
                    .carriers
                    .first(v.local)
                    .map_or(self.path.len(), |c| c.first - 1);
                self.live.declared(b, self.path, v.local, stop)?;
            }
        }
        Ok(())
    }

    fn alive(&self, index: usize, step: usize) -> bool {
        self.starts
            .get(&index)
            .and_then(|times| {
                let end = times.partition_point(|&i| i < step);
                times.get(..end)?.last()
            })
            .and_then(|&at| self.killed.get(&(index, at)))
            .is_none_or(|&stop| step < stop)
    }

    fn intervals(
        &mut self,
        tcx: TyCtxt<'tcx>,
        h: &mut History,
        first: &BTreeMap<Id, invalidations::Conflict>,
    ) -> Check<()> {
        self.evidence.edits = edits::Watches::new(self, first)?;
        let b = &self.facts.body;
        let flow = Borrows::new(
            tcx,
            b,
            &self.facts.region_inference_context,
            &self.facts.borrow_set,
        );
        let mut state = flow.bottom_value(b);
        flow.initialize_start_block(b, &mut state);
        let inputs = self.formal_seeds(tcx, h)?;
        let mut previous: Option<(usize, BTreeSet<Id>)> = None;
        let mut ended = BTreeSet::new();
        // At a location live variables (even empty ones) and the
        // formal inputs give independent reasons. Take their images
        // under the global constraint relation. Keep the continuous
        // part from generation, *then* apply the primary kill. A
        // later island of membership cannot regenerate a loan.
        let mut last = BTreeMap::<usize, usize>::new();
        let mut need = Vec::with_capacity(self.path.len());
        let mut continuous = BTreeSet::new();
        for (i, &loc) in self.path.iter().enumerate() {
            let mut here = self.universal.keys().copied().collect::<BTreeSet<_>>();
            for (&l, all) in &self.origins {
                if !self.formats.private.contains_key(&l) && self.live.needed(l, loc) {
                    here.extend(all);
                }
            }
            for l in inputs.get(&i).into_iter().flatten() {
                if let Some(indices) = self.origins.get(l) {
                    here.extend(indices);
                }
            }
            here.extend(
                self.packed
                    .iter()
                    .filter(|p| p.start < i && i <= p.until)
                    .map(|p| p.index),
            );
            self.evidence.edits.observe(i, loc, &here);
            continuous.retain(|k| here.contains(k));
            need.push(
                continuous
                    .iter()
                    .copied()
                    .filter(|&k| self.alive(k, i))
                    .collect::<BTreeSet<_>>(),
            );
            if let Some((index, _, _)) = self.facts.borrow_set.location_map().get_full(&loc) {
                if !continuous.insert(index) && h.piece.is_none() {
                    return Err(bad(i, "second generation"));
                }
            }
            for &k in &continuous {
                last.insert(k, i);
            }
        }
        for (i, (&loc, mut demand)) in self.path.iter().zip(need).enumerate() {
            let block = &b[loc.block];
            let statement = block.statements.get(loc.statement_index);
            if let Some(s) = statement {
                flow.apply_early_statement_effect(&mut state, s, loc);
            } else {
                flow.apply_early_terminator_effect(&mut state, block.terminator(), loc);
            }
            let read = |loan: rustc_borrowck::consumers::BorrowIndex| loan.as_usize();
            let before: BTreeSet<_> = state.iter().map(read).collect();
            // Only installed names can carry demand over dispatch.
            if statement.is_none()
                && matches!(
                    block.terminator().kind,
                    mir::TerminatorKind::SwitchInt { .. }
                )
                && self
                    .carriers
                    .all()
                    .any(|(_, c)| c.live(i) && c.receipt.is_none())
            {
                return Err(bad(i, "waiting operand at dispatch"));
            }
            if before != demand {
                return Err(bad(i, "live carriers and loans"));
            }
            let mut generations = self.active.last().cloned().unwrap_or_default();
            if let Some((j, live)) = &previous {
                if let Some((k, _, _)) = self
                    .facts
                    .borrow_set
                    .location_map()
                    .get_full(&self.path[*j])
                {
                    if let Some(issue) = self.occurrence(k, *j).filter(|id| live.contains(id)) {
                        generations.entry(k).or_default().insert(issue);
                    }
                }
            }
            generations.retain(|index, _| before.contains(index));
            self.active.push(generations);
            self.phases(h, i, &before)?;
            if let Some((index, _, _)) = self.facts.borrow_set.location_map().get_full(&loc) {
                demand.insert(index);
            }
            demand.retain(|index| self.alive(*index, i + 1));
            if let Some(s) = statement {
                flow.apply_primary_statement_effect(&mut state, s, loc);
            } else {
                // Borrows has no edge effect on this vocabulary.
                let _ = flow.apply_primary_terminator_effect(&mut state, block.terminator(), loc);
            }
            let after: BTreeSet<_> = state.iter().map(read).collect();
            if i >= self.paid
                && self
                    .evidence
                    .at
                    .insert(
                        loc,
                        Primary {
                            before: before.clone(),
                            after: after.clone(),
                        },
                    )
                    .is_some()
            {
                return Err(bad(i, "repeated location"));
            }
            if after != demand {
                return Err(bad(i, "generation or write"));
            }
            // Both comparisons include the array loan. Only now can
            // we restrict the transitions to student-visible issues.
            let before = self.active[i]
                .values()
                .flatten()
                .copied()
                .collect::<BTreeSet<_>>();
            let mut primary = before.clone();
            if let Some((index, _, _)) = self.facts.borrow_set.location_map().get_full(&loc) {
                if let Some(issue) = self.occurrence(index, i) {
                    primary.insert(issue);
                }
            }
            let after = primary
                .iter()
                .copied()
                .filter(|issue| after.contains(&self.evidence.issues[issue].index))
                .collect::<BTreeSet<_>>();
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
                    if i < self.paid {
                        continue;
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
            for &issue in primary.difference(&after) {
                let slot = h.shared.loans[&issue].owner;
                let at = self
                    .events(i)
                    .find(|&k| match h.events[k].action {
                        Retire { slot: s } => s == slot,
                        Write { target, .. } => target.slot == slot,
                        _ => false,
                    })
                    .ok_or(bad(i, "unmatched primary kill"))?;
                if !ended.insert(issue)
                    || self
                        .killed
                        .get(&(self.evidence.issues[&issue].index, self.points[issue] - 1))
                        != Some(&(i + 1))
                {
                    return Err(bad(i, "repeated or premature primary kill"));
                }
                if i < self.paid {
                    continue;
                }
                let step = *last
                    .get(&self.evidence.issues[&issue].index)
                    .filter(|&&step| step >= i)
                    .ok_or(bad(i, "primary kill without demand"))?;
                let usage = if step + 1 == self.path.len()
                    && h.piece.as_ref().is_some_and(|p| p.to.is_some())
                {
                    Requirement::Across {
                        cut: h.events.len(),
                    }
                } else {
                    self.reason(h, issue, step)?.requirement()
                };
                let by = match h.events[at].action {
                    Retire { .. } if step > i => Holder::Storage { slot, last: usage },
                    Write { .. } if step > i || usage == Requirement::Use(at) => {
                        Holder::Replaced { slot, last: usage }
                    }
                    _ => return Err(bad(i, "missing use at primary kill")),
                };
                h.shared.ends.push(LoanEnd::used(issue, at, by));
                self.evidence.ends.push(Transition {
                    issue,
                    after: position(loc),
                    before: position(loc),
                });
            }
            previous = Some((i, after));
        }
        // A reborrow reaching its input lifetime can remain
        // live even *after* the last primary effect. Its public
        // boundary is the Return we just checked. Never project a
        // disappearance at Return onto an earlier location.
        let (i, remaining) = previous.ok_or(bad(0, "missing Return"))?;
        for issue in remaining {
            if h.piece.as_ref().is_some_and(|p| p.to.is_some()) {
                self.suspend(h, issue, i)?;
                if !ended.insert(issue) {
                    return Err(bad(i, "already released"));
                }
                continue;
            }
            let end = self.reason(h, issue, i)?;
            if !ended.insert(issue)
                || !matches!(end.last().map(|u| u.by), Some(Holder::Parameter { .. }))
            {
                return Err(bad(i, "outstanding loan at Return"));
            }
            h.shared.ends.push(end);
            let point = position(self.path[i]);
            self.evidence.ends.push(Transition {
                issue,
                after: point,
                before: point,
            });
        }
        if ended.iter().ne(h.shared.loans.keys()) {
            return Err(bad(0, "missing end"));
        }
        // An instruction loses a SET of issues. In a switch the
        // last load and departure can share that transition. An
        // empty candidate's FalseEdge can split the same departure
        // in two. The public account puts the load first, then
        // the entrance, then breaks ties by issue. Apply that order
        // only within one instruction (including its empty edge).
        // The evidence above keeps every actual transition.
        // Both indices are prefix lengths including that instruction.
        let step = |e: &LoanEnd| match e.point {
            End::Use(u) => self.points[u.after],
            End::Entry { turn, .. } => self.visits[turn].first,
        };
        if !h.shared.ends.iter().map(step).is_sorted() {
            return Err(bad(0, "unordered loan ends"));
        }
        for group in h.shared.ends.chunk_by_mut(|a, b| step(a) == step(b)) {
            group.sort_by_key(|e| (e.at(&h.turns), e.issue));
        }
        Ok(())
    }

    // Recover what *kind* of reason this is from the selected
    // operand chain. Mere membership in the global set never says
    // that a name actually contains a particular address.
    fn named_holder(&self, shared: &Shared, slot: Slot, issue: Id, at: usize) -> Holder {
        let l = self.outline.vars[slot].local;
        let installed = self.carriers.at(l, at);
        if let Some(c) = installed {
            if let Some(receipt) = c
                .receipt
                .filter(|_| shared.obligations(c.origin).contains(&issue))
            {
                return Holder::Named { slot, receipt };
            }
        }
        Holder::Lifetime {
            slot,
            receipt: installed.and_then(|c| c.receipt),
            argument: None,
        }
    }

    fn argument_holder(
        shared: &Shared,
        events: &[Event],
        operand: Id,
        call: Id,
        issue: Id,
    ) -> Option<Holder> {
        if let Some(&w) = shared.arguments.get(&operand) {
            if w.call != call {
                return None;
            }
            if shared.kept(w).any(|k| k == issue) {
                return Some(Holder::Argument { operand, call });
            }
        }
        let (Read {
            source, receipt, ..
        }
        | Borrow {
            source, receipt, ..
        }) = events[operand].action
        else {
            return None;
        };
        Some(Holder::Lifetime {
            slot: source.slot,
            receipt: Some(receipt),
            argument: Some((operand, call)),
        })
    }

    fn reason(&mut self, h: &History, issue: Id, i: usize) -> Check<LoanEnd> {
        if let Some(&slot) = self.universal.get(&self.evidence.issues[&issue].index) {
            let at = self
                .events(i)
                .find(|&k| matches!(h.events[k].action,Retire{slot:s} if s==slot))
                .filter(|_| i + 1 == self.path.len())
                .ok_or(bad(i, "missing input boundary"))?;
            return Ok(LoanEnd::used(issue, at, Holder::Parameter { slot }));
        }
        // A decision can remove the remaining use-live reasons.
        // A real walk can lose the loan at either edge of an empty
        // candidate. Audit the precise transition above; the common
        // visible point on this word is the entrance to its body.
        for (turn, v) in self.visits.iter().enumerate() {
            if !(v.first..=v.entry).contains(&(i + 1)) {
                continue;
            }
            let switch = v.first.checked_sub(1).ok_or(Error::Choices)?;
            let mut departed = Vec::new();
            for (&l, indices) in &self.origins {
                if !indices.contains(&self.evidence.issues[&issue].index)
                    || !self.live.needed(l, self.path[switch])
                    || !self.live.across(l, self.path[switch])
                {
                    continue;
                }
                let slot = self.outline.named(l).ok_or(Error::Binding)?;
                let receipt = self.carriers.at(l, switch).and_then(|c| c.receipt);
                if receipt.is_none() && self.live.requires_value(l, self.path[switch]) {
                    return Err(bad(i, "missing incoming value"));
                }
                let uses = self.live.after(l, self.path[switch]);
                let entry = self
                    .path
                    .get(v.entry)
                    .copied()
                    .or_else(|| {
                        self.continuation
                            .filter(|_| v.entry == self.path.len())
                            .map(|b| b.start_location())
                    })
                    .ok_or(bad(i, "no selected successor"))?;
                if uses.is_empty() || self.live.needed(l, entry) {
                    return Err(bad(i, "no departing demand"));
                }
                self.evidence.departures.note(turn, slot, uses)?;
                departed.push(Departed {
                    slot,
                    receipt,
                    uses: vec![], // resolved on the paths that take those instructions
                });
            }
            if departed.is_empty() {
                // A switch can itself copy through a pointer. Its
                // final use is then on the test, before the fork.
                if i == switch
                    && matches!(h.turns[turn].input, Input::From(k)
                    if self.events(i).contains(&k) && matches!(h.events[k].action, Load{..}))
                {
                    break;
                }
                return Err(bad(i, "missing entrance witness"));
            }
            departed.sort_by_key(|a| (a.slot, a.receipt));
            return Ok(LoanEnd {
                issue,
                point: End::Entry { turn, departed },
            });
        }
        // A receiving slot can already witness the loan at the copy
        // or issue. A later ForLet inspection can outlast inner drops.
        self.events(i)
            .rev()
            .find_map(|after| {
                let index = self.evidence.issues[&issue].index;
                let (slot, cut) = match h.events[after].action {
                    Complete { call } => {
                        let operand = self.last_operand.at(call, index)?;
                        let by = Self::argument_holder(&h.shared, &h.events, operand, call, issue)?;
                        return Some(LoanEnd::used(issue, after, by));
                    }
                    Write { target, .. } => (target.slot, i + 1),
                    Read { source, .. }
                    | Load { source, .. }
                    | Borrow { source, .. }
                    | Store { target: source, .. }
                    | DropThrough { target: source, .. }
                    | Mention { source, .. } => (source.slot, i),
                    Inspect { slot, .. } => (slot, i),
                    _ => return None,
                };
                let local = self.outline.vars[slot].local;
                self.origins.get(&local)?.contains(&index).then(|| {
                    LoanEnd::used(issue, after, self.named_holder(&h.shared, slot, issue, cut))
                })
            })
            .ok_or(bad(i, "no carrier at last point"))
    }

    fn questions(&self, m: &Machine<'_, '_>, h: &mut History) -> Check<()> {
        for (turn, visit) in self.visits.iter().enumerate() {
            let test = visit.first.checked_sub(1).ok_or(Error::Choices)?;
            for (l, c) in self.carriers.all() {
                if let (Some(id), Origin::Issue(_)) = (c.receipt, c.origin) {
                    if c.live(test) && self.live.across(l, self.path[test]) {
                        h.shared.carried.insert(id, turn);
                    }
                }
            }
        }
        let mut last_issue = BTreeMap::new();
        for (&issue, loan) in &h.shared.loans {
            last_issue.insert(loan.receipt, issue);
        }
        let structural = h
            .piece
            .iter_mut()
            .flat_map(|p| p.cuts.iter_mut().map(|b| (Some(b.before), &mut b.gap)));
        for (before, g) in h.gaps.iter_mut().map(|g| (None, g)).chain(structural) {
            let bracket = m.bound(g, &h.events, &h.turns, &self.evidence, self.paid, before)?;
            let (mut lo, hi) = (bracket.first, bracket.steady_through);
            // A direct &x can still be forwarded through a private
            // reborrow before the next argument starts. Its final
            // operand has already been saved at the insertion.
            for (&local, &by) in &self.saved {
                let Holder::Argument { operand, call } = by else {
                    unreachable!()
                };
                if operand < g.cut && g.cut < call {
                    lo = lo.max(
                        self.carriers
                            .first(local)
                            .ok_or(bad(lo, "missing saved operand"))?
                            .first,
                    );
                }
            }
            if lo > bracket.last {
                return Err(bad(lo, "argument not ready"));
            }
            // For a continue directly on the decision edge no
            // generation, move of a reference or write intervenes.
            // Use the carriers crossing that edge and ask liveness
            // at its actual destination, before executing it.
            let terminal = lo == self.path.len();
            let (lo, hi, point) = if terminal {
                let head = self.continuation.ok_or(bad(lo, "no returning successor"))?;
                let last = lo.checked_sub(1).ok_or(bad(lo, "missing selection"))?;
                let crossing = &self.evidence.at[&self.path[last]];
                if crossing.before != crossing.after
                    || self.active[last]
                        .values()
                        .flatten()
                        .any(|issue| !h.shared.suspended.contains_key(issue))
                {
                    return Err(bad(last, "loan changes on edge into header"));
                }
                (last, last, head.start_location())
            } else {
                (lo, hi, self.path[lo])
            };
            let mut holders = BTreeMap::<Slot, Vec<Demand>>::new();
            let mut paid = BTreeSet::new();
            let active = |step| {
                self.evidence.at[&self.path[step]]
                    .before
                    .iter()
                    .filter(|k| self.issued.contains_key(k))
                    .copied()
                    .collect::<BTreeSet<_>>()
            };
            let before = active(lo);
            if (lo..=hi).any(|i| active(i) != before) {
                return Err(bad(lo, "loan changes within insertion"));
            }
            for (&local, indices) in &self.origins {
                if self.formats.private.contains_key(&local) || indices.is_disjoint(&before) {
                    continue;
                }
                let live = self.live.needed(local, point);
                if !terminal && (lo..=hi).any(|i| self.live.needed(local, self.path[i]) != live) {
                    return Err(bad(lo, "carrier changes within insertion"));
                }
                if !live {
                    continue;
                }
                let named = self.outline.named(local);
                if let Some(slot) = named {
                    let pos = g
                        .active
                        .binary_search(&slot)
                        .map_err(|_| bad(lo, "carrier is out of scope"))?;
                    let receipt = self.carriers.at(local, lo).and_then(|c| c.receipt);
                    let supplied = match g.slots[pos].state {
                        State::Full(id) => Some(id) == receipt,
                        State::Empty => {
                            receipt.is_none() && !self.live.requires_value(local, point)
                        }
                        State::Moved(k) => {
                            !self.live.requires_value(local, point)
                                && matches!(h.events[k].action, Read {source, receipt: r, mode: Mode::Move}
                                if source.slot == slot && Some(r) == receipt)
                        }
                    };
                    if !supplied {
                        return Err(bad(lo, "wrong reference at gap"));
                    }
                }
                for &index in indices.intersection(&before) {
                    for &issue in self.active[lo]
                        .get(&index)
                        .ok_or(bad(lo, "no active public loan"))?
                    {
                        let by = if let Some(slot) = named {
                            self.named_holder(&h.shared, slot, issue, lo)
                        } else {
                            let Some(&Holder::Argument { operand, call }) = self.saved.get(&local)
                            else {
                                return Err(bad(lo, "anonymous carrier at gap"));
                            };
                            Self::argument_holder(&h.shared, &h.events, operand, call, issue)
                                .ok_or(bad(lo, "unidentified operand"))?
                        };
                        let owner = h.shared.loans[&issue].owner;
                        holders.entry(owner).or_default().push(Demand { issue, by });
                        paid.insert(index);
                    }
                }
            }
            for &index in &before {
                if let Some(&slot) = self.universal.get(&index) {
                    for &issue in self.active[lo]
                        .get(&index)
                        .ok_or(bad(lo, "missing universal loan"))?
                    {
                        let owner = h.shared.loans[&issue].owner;
                        holders.entry(owner).or_default().push(Demand {
                            issue,
                            by: Holder::Parameter { slot },
                        });
                        paid.insert(index);
                    }
                }
            }
            if paid != before {
                return Err(bad(lo, "unaccounted loan at insertion"));
            }
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(mut list) = holders.remove(&slot) {
                    list.sort_by_key(|item| (item.by, std::cmp::Reverse(item.issue)));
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
                                .at(self.outline.vars[slot].local, lo)
                                .is_some_and(|c| {
                                    c.receipt == Some(id)
                                        && c.live(lo)
                                        && self
                                            .live
                                            .requires_value(self.outline.vars[slot].local, point)
                                })
                        {
                            *t = false;
                        }
                    }
                    if let Some(lost) = h.shared.references.get(&id).and_then(|r| r.lost) {
                        let past = match lost {
                            Loss::Move(k)
                            | Loss::Replace(k)
                            | Loss::Borrow(k)
                            | Loss::Activation(k)
                            | Loss::Read(k)
                            | Loss::Reservation(k)
                            | Loss::SharedBorrow(k)
                            | Loss::Update(k) => self.points[k] <= lo,
                            Loss::Close(s) => {
                                let r = &h.shared.references[&id];
                                let Origin::Issue(head) = r.origin else {
                                    return Err(bad(id, "closing a base without an issue"));
                                };
                                let issue = r.ancestor.unwrap_or(head);
                                self.death(self.outline.vars[s].local, self.points[issue])
                                    .ok_or(bad(issue, "no end of borrowed local"))?
                                    <= lo
                            }
                        };
                        if past {
                            a.invalid = Some(lost);
                            a.read = false;
                            a.exclusive = false;
                            if let Some(t) = &mut a.take {
                                *t = false;
                            }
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
            let [path] = &actual.flows[&lost][..] else {
                panic!("one formal transfer")
            };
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
