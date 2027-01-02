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
mod enclosed;
mod format;
mod instance;
mod invalidations;
mod observations;
mod pointer_arguments;
pub(in crate::steps) mod pointers;
mod relations;
mod storage;
mod views;

use super::{Check, Error, Kind, Machine, Outline};
use crate::steps::{
    history::{Action::*, *},
    lowered::{Definition, Source},
    written::Slot,
    Site,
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
pub(in crate::steps) struct Evidence {
    /// Compiler locals, uses and dates retained only for publication.
    #[serde(skip)]
    pub(in crate::steps) instructions: pointers::Instructions,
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
    /// Prefix lengths and source dates of storage ends of private bases.
    #[serde(skip)]
    pub(super) private_ends: BTreeMap<usize, crate::steps::Site>,
    /// Exact transition order. Identify the corresponding
    /// public ends by issue, not by position in the two lists.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) ends: Vec<Transition>,
    /// All reborrows by destination, in order of definition.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    reborrows: BTreeMap<usize, Vec<Reborrow>>,
    /// Supplier event -> private Deref call. See flows[output]
    /// for the exact input, method and result region numbers.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    slices: BTreeMap<Id, Slice>,
    /// Issue of a borrow of an unnamed String -> its local and lifetime.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    temporaries: BTreeMap<Id, Temporary>,
    /// Public issue -> compiler index and reserve location.
    pub(in crate::steps) issues: BTreeMap<Id, Witness>,
    /// A temporary has a real issue but no named slot.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::steps) lent: BTreeMap<Id, Witness>,
    /// Address of the private pointer itself, keyed by that local.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::steps) pointer_slots: BTreeMap<usize, Witness>,
    /// Each borrow of *scratch is a loan in its own right.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    forwarded: BTreeMap<Id, Vec<Witness>>,
    /// Actual loan index -> activating location (not its successor).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    activations: BTreeMap<usize, [usize; 2]>,
    /// One region path for each definition of a destination local.
    pub(in crate::steps) flows: BTreeMap<usize, Vec<Vec<usize>>>,
    /// Return slot and the universal it must satisfy.
    #[serde(skip_serializing_if = "Option::is_none")]
    promise: Option<[usize; 2]>,
    /// Declared non-reflexive bounds before adding static and body.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) assumptions: Vec<[usize; 2]>,
    /// Actual item arguments, constraints and output at the terminator.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) instances: Vec<instance::Application>,
    /// For a local with additional obligations on the graph, the
    /// complete borrow indices reaching its region on the graph.
    /// `issues` still describes only this visit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    joint: BTreeMap<usize, BTreeSet<usize>>,
    /// Formal inputs for all shared arguments, including literals.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) formals: Vec<calls::Formal>,
    /// Public argument -> actual operand local used on the return edge.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::steps) arguments: BTreeMap<Id, usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) formatting: Vec<format::Proof>,
}

// A local can be both the source and destination of an assignment.
// Join paths to definitions in instruction order before following the
// returned value backwards. At a store the old value is still the input.
struct Installation<'a> {
    pointer: &'a pointers::Pointer,
    path: &'a [usize],
    through: Option<&'a Reborrow>,
}

fn sole<T>(entries: &[T]) -> Option<&T> {
    let [item] = entries else { return None };
    Some(item)
}

impl Evidence {
    fn installations(&self) -> Option<Vec<Installation<'_>>> {
        use pointers::Source;
        let mut flows = self
            .flows
            .iter()
            .map(|(&l, v)| (l, v.iter()))
            .collect::<BTreeMap<_, _>>();
        let mut reborrows = self
            .reborrows
            .iter()
            .map(|(&l, v)| (l, v.iter()))
            .collect::<BTreeMap<_, _>>();
        let mut result = Vec::new();
        for p in &self.instructions.pointers {
            let path = flows.get_mut(&p.local)?.next()?;
            let through = match p.from {
                Source::Borrow(Some(l)) | Source::Reborrow(l) | Source::Element(l)
                    if !matches!(p.from, Source::Element(_)) || path.len() == 3 =>
                {
                    let link = reborrows.get_mut(&p.local)?.next()?;
                    if link.source != l
                        || self.instructions.path.get(p.defined.checked_sub(1)?) != Some(&link.at)
                    {
                        return None;
                    }
                    Some(link)
                }
                _ => None,
            };
            result.push(Installation {
                pointer: p,
                path,
                through,
            });
        }
        (flows.values().all(|v| v.len() == 0) && reborrows.values().all(|v| v.len() == 0))
            .then_some(result)
    }

    pub(in crate::steps) fn ordered_paths(&self) -> Option<impl Iterator<Item = &[usize]>> {
        Some(self.installations()?.into_iter().map(|v| v.path))
    }

    #[cfg(test)]
    fn path_to_change(&mut self, local: usize) -> &mut [usize] {
        let [path] = self.flows.get_mut(&local).unwrap().as_mut_slice() else {
            panic!("expected a single definition")
        };
        path
    }

    fn single_path(&self, local: usize) -> Option<&[usize]> {
        sole(self.flows.get(&local)?).map(Vec::as_slice)
    }

    fn single_reborrow(&self, local: usize) -> Option<&Reborrow> {
        sole(self.reborrows.get(&local)?)
    }

    // Incoming parameters are MIR locals 1..=arg_count in order.
    // Two of them can have the same universal. Compare their
    // local regions first, before recovering that universal.
    pub(in crate::steps) fn copied_regions(&self, slot: usize) -> Option<(usize, usize)> {
        let (origin, from, to) = self.returned_regions()?;
        (origin == Origin::Parameter(slot)).then_some((from, to))
    }

    // The first region belongs to the supplied value, the second
    // to the declared result. For a call the first one is the
    // instantiated output region at its own terminator.
    pub(in crate::steps) fn returned_regions(&self) -> Option<(Origin, usize, usize)> {
        let [dest, output] = self.promise?;
        // A choice may install its value before the final copy.
        // Check copies and implicit reborrows in actual instruction
        // order, including every unnamed intermediate region.
        let mut local = 0;
        let mut wanted = dest;
        for Installation {
            pointer: p,
            path: edges,
            through,
        } in self.installations()?.into_iter().rev()
        {
            if p.local != local {
                continue;
            }
            match (p.from, edges) {
                (pointers::Source::Local(source), &[base, to])
                    if to == wanted && through.is_none() =>
                {
                    local = source;
                    wanted = base;
                }
                (pointers::Source::Reborrow(source), &[base, _, to]) if to == wanted => {
                    if through?.field.is_some() {
                        return None;
                    }
                    local = source;
                    wanted = base;
                }
                (pointers::Source::Conversion(source), &[base, _, to]) if to == wanted => {
                    let location = self.instructions.path.get(p.defined.checked_sub(1)?)?;
                    let mut conversions = self.slices.values().filter(|s| s.output == local);
                    let slice = conversions.next()?;
                    if conversions.next().is_some()
                        || slice.input != source
                        || location != &slice.at
                    {
                        return None;
                    }
                    local = source;
                    wanted = base;
                }
                (pointers::Source::Parameter, &[input, to]) if to == wanted => {
                    let slot = p.slot?;
                    return (local == slot + 1).then_some((Origin::Parameter(slot), input, output));
                }
                (pointers::Source::Literal, &[from, to]) if to == wanted => {
                    return Some((Origin::Literal, from, output));
                }
                (pointers::Source::Element(address), path) if path.last() == Some(&wanted) => {
                    // This edge starts in the *stored* region of the
                    // index result. The outer lifetime ends at the read.
                    let d = &self.instructions;
                    let &(date, slot, _) = d.elements.get(&address)?;
                    if date != p.defined || slot != p.slot {
                        return None;
                    }
                    let pointer = d.pointers.iter().find(|q| q.local == address)?;
                    if !matches!(pointer.from, pointers::Source::Call) || pointer.defined >= date {
                        return None;
                    }
                    let at = d.path.get(pointer.defined.checked_sub(1)?)?;
                    let mut calls = self.instances.iter().filter(|a| &a.at == at);
                    let a = calls.next()?;
                    if calls.next().is_some()
                        || d.points.get(a.call) != Some(&pointer.defined)
                        || pointer.used != Some(date)
                    {
                        return None;
                    }
                    return Some((Origin::Element(a.call), *path.first()?, output));
                }
                (pointers::Source::Call, &[from, to]) if to == wanted => {
                    let at = self.instructions.path.get(p.defined.checked_sub(1)?)?;
                    let mut calls = self.instances.iter().filter(|a| &a.at == at);
                    let a = calls.next()?;
                    if calls.next().is_some()
                        || a.result != Some(from)
                        || self.instructions.points.get(a.call) != Some(&p.defined)
                    {
                        return None;
                    }
                    return Some((Origin::Result(a.call), from, output));
                }
                _ => return None,
            }
        }
        None
    }

    // Match the result region of the actual call to its first
    // parameter, then walk from that saved operand back to the
    // borrow of *input. A deref conversion and a shared reborrow
    // can stand between the operand and that loan.
    pub(in crate::steps) fn returned_view(&self, slot: Slot, issue: Id, call: Id) -> bool {
        let Some((Origin::Result(k), out, promise)) = self.returned_regions() else {
            return false;
        };
        let [formal] = &self.formals[..] else {
            return false;
        };
        let Some(mut local) = formal.local() else {
            return false;
        };
        let Some(loan) = self.issues.get(&issue) else {
            return false;
        };
        if k != call
            || formal.call != k
            || formal.argument != 0
            || formal.region != out
            || self.arguments.get(&issue) != Some(&local)
            || !matches!(&self.instances[..], [a] if a.at == formal.at && a.call == k)
        {
            return false;
        }
        let mut next = None;
        for p in self
            .instructions
            .pointers
            .iter()
            .rev()
            .filter(|p| p.defined < self.instructions.points[call])
        {
            if p.local != local {
                continue;
            }
            let Some(&[base, _, to]) = self.single_path(local) else {
                return false;
            };
            if next.is_some_and(|r| r != to) || p.defined == 0 {
                return false;
            }
            let Some(at) = self.instructions.path.get(p.defined - 1) else {
                return false;
            };
            let from = |source| {
                self.single_reborrow(local)
                    .is_some_and(|b| b.source == source && b.field.is_none() && b.at == *at)
            };
            match p.from {
                pointers::Source::Borrow(Some(l)) => {
                    return l == slot + 1
                        && self.single_path(l).is_some_and(|v| v == &[promise, base])
                        && self.instructions.points[issue] == p.defined
                        && *at == loan.reserve
                        && from(l)
                }
                pointers::Source::Reborrow(l) if from(l) => local = l,
                pointers::Source::Conversion(l)
                    if self
                        .slices
                        .get(&issue)
                        .is_some_and(|s| s.input == l && s.output == local && s.at == *at) =>
                {
                    local = l
                }
                _ => return false,
            }
            next = Some(base);
        }
        false
    }

    // From _0, follow the actual assignments backwards. Each
    // reborrow is dated by its own issue. Consecutive constraints
    // must meet at that temporary's region, even when all these
    // regions belong to one strongly connected component.
    pub(in crate::steps) fn returned_parameter(&self, slot: Slot, issue: Id) -> bool {
        let Some([mut next, lifetime]) = self.promise else {
            return false;
        };
        let Some(public) = self.issues.get(&issue) else {
            return false;
        };
        let mut local = 0;
        let private = self.forwarded.get(&issue).into_iter().flatten().rev();
        for loan in private.chain(std::iter::once(public)) {
            let Some(r) = self.single_reborrow(local) else {
                return false;
            };
            let Some(&[base, _, result]) = self.single_path(local) else {
                return false;
            };
            if r.at != loan.reserve || result != next || r.field.is_some() {
                return false;
            }
            next = base;
            local = r.source;
        }
        local == slot + 1 && self.single_path(local) == Some(&[lifetime, next])
    }

    // A private call with checked operand types, destinations and
    // region edges for each implicit conversion.
    pub(in crate::steps) fn conversions(&self) -> impl Iterator<Item = Id> + '_ {
        self.slices.keys().copied()
    }

    pub(in crate::steps) fn fields(
        &self,
    ) -> impl Iterator<Item = (usize, usize, rustc_span::Span)> + '_ {
        self.reborrows
            .values()
            .flatten()
            .filter_map(|r| r.field.map(|index| (r.source, index, r.span)))
    }

    pub(in crate::steps) fn temporaries(
        &self,
    ) -> impl Iterator<Item = (Id, rustc_span::Span, rustc_span::Span)> + '_ {
        self.temporaries.iter().map(|(&k, v)| (k, v.span, v.end))
    }

    pub(super) fn empty(&self) -> bool {
        self.temporaries.is_empty()
            && self.slices.is_empty()
            && self.issues.is_empty()
            && self.lent.is_empty()
            && self.pointer_slots.is_empty()
            && self.activations.is_empty()
            && self.forwarded.is_empty()
            && self.flows.is_empty()
            && self.promise.is_none()
            && self.assumptions.is_empty()
            && self.instances.is_empty()
            && self.joint.is_empty()
            && self.formals.is_empty()
            && self.formatting.is_empty()
            && self.arguments.is_empty()
            && self.ends.is_empty()
            && self.reborrows.is_empty()
    }
}

#[derive(Default, Debug)]
struct Primary {
    before: BTreeSet<usize>,
    after: BTreeSet<usize>,
}

#[derive(Debug, Serialize)]
struct Temporary {
    local: usize,
    created: [usize; 2],
    dropped: [usize; 2],
    #[serde(skip)]
    span: rustc_span::Span,
    #[serde(skip)]
    end: rustc_span::Span,
}

#[derive(Debug, Serialize)]
pub(in crate::steps) struct Witness {
    index: usize,
    pub(in crate::steps) reserve: [usize; 2],
    #[serde(skip)]
    pub(in crate::steps) owner: Option<Slot>,
}

#[derive(Debug, Serialize)]
pub(in crate::steps) struct Transition {
    pub(in crate::steps) issue: Id,
    pub(in crate::steps) after: [usize; 2],
    pub(in crate::steps) before: [usize; 2],
}

#[derive(Debug, Serialize)]
struct Reborrow {
    source: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<usize>,
    #[serde(skip)]
    span: rustc_span::Span,
    at: [usize; 2],
}

fn position(loc: Location) -> [usize; 2] {
    [loc.block.index(), loc.statement_index]
}

fn literal(c: &mir::ConstOperand<'_>, i: usize) -> Check<usize> {
    let mir::Const::Val(mir::ConstValue::Slice { .. }, kind) = c.const_ else {
        return Err(bad(i, "literal constant"));
    };
    let ty::Ref(r, t, mir::Mutability::Not) = *kind.kind() else {
        return Err(bad(i, "literal reference"));
    };
    let ty::ReVar(v) = r.kind() else {
        return Err(bad(i, "literal region"));
    };
    if !t.is_str() {
        return Err(bad(i, "literal type"));
    }
    Ok(v.as_usize())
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
    root: Option<Object>,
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
    /// From just after definition through the last demanded
    /// instruction, possibly a dispatch rather than a use.
    first: usize,
    last: Option<usize>,
}

impl Carrier {
    // A scratch can point at an unnamed result. It has a real
    // compiler loan, but no restriction on a named slot.
    fn issues<'a>(&'a self, results: &'a Results) -> &'a [Id] {
        self.origin.as_ref().map_or(&[], |o| o.issues(results))
    }
    fn live(&self, step: usize) -> bool {
        self.first <= step && self.last.is_some_and(|last| step <= last)
    }
}

#[derive(Debug, Serialize)]
struct Slice {
    input: usize,
    output: usize,
    at: [usize; 2],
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
    tcx: TyCtxt<'tcx>,
    interfaces: &'a crate::steps::Interfaces,
    slices: &'a BTreeMap<usize, Id>,
    file: &'a super::File,
    visits: &'a [super::control::Visit],
    live: relations::Live,
    facts: &'a BodyWithBorrowckFacts<'tcx>,
    outline: &'a Outline,
    formats: &'a crate::steps::formatting::instructions::Program,
    temporaries: &'a crate::steps::lowered::temporaries::Program,
    packed: Vec<format::Held>,
    path: &'a [Location],
    points: &'a [usize],
    observations: observations::Observations,
    carriers: definitions::Definitions,
    /// Compiler loans subject to a whole-body input lifetime.
    /// The map gives the corresponding parameter for each.
    universal: BTreeMap<usize, Slot>,
    // Whole-body requirements, including those with no installation
    // or no corresponding actual ancestor on this visit.
    origins: BTreeMap<Local, BTreeSet<usize>>,
    // The compiler can save an address that carries no local loan.
    contributions: BTreeMap<Local, enclosed::Position>,
    saved: BTreeMap<Local, enclosed::Saved>,
    interior: BTreeMap<Local, BTreeSet<usize>>,
    lifetimes: Vec<enclosed::Period>,
    writes: BTreeMap<Id, Vec<Object>>,
    last_operand: LastOperand,
    /// For a loan of *r only the lifetime of that base matters to a
    /// primary kill. Continue tracking its other ancestors separately.
    killed: BTreeMap<usize, usize>,
    /// First place outside each local's storage on the ordinary path.
    dead: &'a BTreeMap<Local, usize>,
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
    // A definition or call can carry bounds even when every
    // value is ground. Always visit the universal and call edges.
    let input = m
        .facts
        .input_facts
        .as_deref()
        .ok_or(bad(0, "missing facts"))?;
    prove(m, input, h)
}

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
            .chain(loans.lent.values())
            .chain(loans.pointer_slots.values())
            .chain(loans.formatting.iter().flat_map(|proof| proof.private()))
            .chain(loans.forwarded.values().flatten())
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
    if m.program.switches.is_empty() && reserved.len() != map.len() {
        return Err(bad(0, "issue outside the walk"));
    }
    let mut walk = Walk {
        tcx: m.tcx,
        interfaces: &m.program.interfaces,
        slices: &m.slices,
        file: m.file,
        visits: &m.visits,
        live: relations::Live::default(),
        facts: m.facts,
        killed: BTreeMap::new(),
        outline: &m.outline,
        formats: &m.program.formats,
        temporaries: &m.program.temporaries,
        packed: vec![],
        path: &m.path,
        points: &m.points,
        observations: observations::Observations::read(m, h)?,
        carriers: definitions::Definitions::default(),
        universal: BTreeMap::new(),
        origins: BTreeMap::new(),
        contributions: BTreeMap::new(),
        saved: BTreeMap::new(),
        interior: BTreeMap::new(),
        lifetimes: Vec::new(),
        writes: BTreeMap::new(),
        last_operand: LastOperand::default(),
        dead: &m.dead,
        reserved,
        issued: BTreeMap::new(),
        evidence: Evidence::default(),
    };
    walk.suppliers(h, input)?;
    walk.contents(h)?;
    walk.enclosures(h, input, &m.program.vectors)?;
    walk.activations(h)?;
    let first = walk.first_conflicts(h, input)?;
    walk.intervals(m.tcx, h, &first)?;
    walk.losses(h, &first)?;
    walk.questions(m, h)?;
    walk.evidence.instructions = walk.instructions(input, &m.parts, m.program)?;
    walk.evidence
        .departures
        .index(m, h, &walk.live, &walk.observations)?;
    Ok(walk.evidence)
}

impl<'tcx> Walk<'_, 'tcx> {
    fn events(&self, step: usize) -> std::ops::Range<usize> {
        self.points.partition_point(|&p| p <= step)..self.points.partition_point(|&p| p <= step + 1)
    }

    // The assignment to _0 and the return terminator are distinct
    // instructions. Check the particular operand at the former and
    // its continued demand at the latter, even on a path with drops.
    fn returned_loan(&self, h: &History) -> Check<Option<Id>> {
        let b = &self.facts.body;
        let ty::Ref(_, _, mode) = *b.return_ty().kind() else {
            return Ok(None);
        };
        let c = self
            .carriers
            .first(mir::RETURN_PLACE)
            .ok_or(bad(0, "missing return place"))?;
        let at = c
            .first
            .checked_sub(1)
            .ok_or(bad(0, "missing return instruction"))?;
        let mut values = self.events(at).filter_map(|i| match &h.events[i].action {
            Return { input } => Some(input),
            _ => None,
        });
        if values.next() != Some(&c.operand.map_or(Input::Constant, Input::From))
            || values.next().is_some()
            || c.last != Some(self.path.len() - 1)
        {
            return Err(bad(at, "return place supplier"));
        }
        if mode == mir::Mutability::Mut {
            // Trace the public loan to this visit's selected parameter.
            let Some(Origin::Issue(k)) = c.origin else {
                return Err(bad(c.first, "no mutable return loan"));
            };
            if c.operand != Some(k)
                || self.issued.len() != 1
                || !matches!(h.events[k].action, Borrow { source, receipt, access }
                    if access.through && access.kind == BorrowKind::Mutable
                    && source.slot < b.arg_count && c.root == Some(Object::Binding(source.slot))
                    && matches!(h.events[receipt].action, Enter { slot } if slot == source.slot))
            {
                return Err(bad(c.first, "mutable return supplier"));
            }
            Ok(Some(k))
        } else if b.args_iter().any(|l| {
            matches!(
                b.local_decls[l].ty.kind(),
                ty::Ref(_, _, mir::Mutability::Mut)
            )
        }) {
            // A shared result of a standard operation must carry
            // exactly the receiver's loan into the return place.
            let Some(Origin::Result(call)) = c.origin else {
                return Err(bad(c.first, "missing returned operation"));
            };
            let &[k] = h.shared.results[&call].as_slice() else {
                return Err(bad(c.first, "returned loans"));
            };
            if c.operand != Some(call)
                || self.issued.len() != 1
                || !matches!(h.events[k].action, Borrow { source, access, .. }
                    if access.through && access.kind == BorrowKind::Shared && source.slot < b.arg_count)
            {
                return Err(bad(c.first, "shared return supplier"));
            }
            Ok(Some(k))
        } else {
            Ok(None)
        }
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
    // The compiler also reserves a loan of the private array. It
    // needs the same witnesses as a named borrow, but has no event.
    // An unnamed owner has no entry in the map of bindings. Find it
    // by its MIR local on all three instructions. The ordinary edge
    // of the producing call installs it. The final Drop is one that
    // the elaborated path retained.
    fn temporary(
        &mut self,
        h: &History,
        i: usize,
        k: Id,
        slot: Slot,
        receipt: Id,
        local: Local,
    ) -> Check<()> {
        use mir::TerminatorKind as T;
        let wrong = || bad(i, "temporary lifetime");
        let b = &self.facts.body;
        // The slice conversion adds no public event. Completion
        // and delivery of unit immediately precede the disposal.
        let [complete, push, drop, ..] = &h.events[k + 1..] else {
            return Err(wrong());
        };
        let Complete { call } = complete.action else {
            return Err(wrong());
        };
        let Call {
            args,
            result: crate::steps::Kind::UNIT,
            ..
        } = &push.action
        else {
            return Err(wrong());
        };
        if call != k + 2 || !matches!(&args[..], [Input::From(_), Input::From(j)] if *j==k) {
            return Err(wrong());
        }
        let dropped = call + 1;
        if slot < self.outline.vars.len()
            || k.checked_sub(1) != Some(receipt)
            || !matches!(
                h.events[receipt].action,
                Call {
                    result: crate::steps::Kind::STRING,
                    ..
                }
            )
            || !matches!(drop.action, Drop {cause:Cause::Discard,value} if value==receipt)
        {
            return Err(wrong());
        }
        let before = self.points[receipt];
        let after = self.points[dropped];
        if !(0 < before && before <= i && i + 1 < self.points[call] && self.points[call] < after) {
            return Err(wrong());
        }
        let produced = self.path[before - 1];
        let disposed = self.path[after - 1];
        let T::Call {
            func: Operand::Constant(func),
            destination,
            ..
        } = &b[produced.block].terminator().kind
        else {
            return Err(wrong());
        };
        let ty::FnDef(def, _) = *func.const_.ty().kind() else {
            return Err(wrong());
        };
        if self.tcx.lang_items().clone_fn() != Some(def)
            || destination.as_local() != Some(local)
            || produced.statement_index != b[produced.block].statements.len()
            || disposed.statement_index != b[disposed.block].statements.len()
            || !matches!(&b[disposed.block].terminator().kind, T::Drop { place, replace: false, .. }
                if place.as_local()==Some(local))
            || self.dead.get(&local).is_none_or(|&end| end <= after)
        {
            return Err(wrong());
        }
        // relations::locations already compared the complete
        // sets of definitions, uses and drops at these locations.
        self.evidence.temporaries.insert(
            k,
            Temporary {
                local: local.index(),
                created: position(produced),
                dropped: position(disposed),
                span: b.source_info(self.path[i]).span,
                end: b.source_info(disposed).span,
            },
        );
        Ok(())
    }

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
                                owner: None,
                            },
                        )
                        .is_some()
                {
                    return Err(bad(i, "private pointer address"));
                }
            } else if !access.through && self.outline.named(place.local).is_none() {
                let k = self.events(i).find(|&k|
                    matches!(h.events[k].action,Lend{access:actual,value,..} if actual==access && value < k && self.points[value] <= i)
                ).ok_or(bad(i,"temporary receiver"))?;
                if self
                    .evidence
                    .lent
                    .insert(
                        k,
                        Witness {
                            index,
                            reserve: position(loc),
                            owner: None,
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
                    .at(place.local, i)
                    .ok_or(bad(i, "temporary supplier"))?;
                let operand = c.operand.ok_or(bad(i, "private operand"))?;
                let after = self.killed[&index];
                let end = self.storage_end(self.path[after - 1])?;
                self.evidence.private_ends.insert(after, end);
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
                            Some(end)
                        },
                    });
                self.evidence
                    .forwarded
                    .entry(operand)
                    .or_default()
                    .push(Witness {
                        index,
                        reserve: position(loc),
                        owner: self.outline.named(loan.borrowed_place().local),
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
        if public.next().is_some() || seen != access {
            return Err(bad(i, "unexpected loan"));
        }
        match self.outline.named(place.local) {
            Some(s) if s == source.slot => {}
            None if access.direct_shared() => {
                self.temporary(h, i, k, source.slot, receipt, place.local)?
            }
            _ => return Err(bad(i, "wrong owner")),
        }
        // For a returned address each public issue on its MIR
        // trail is a direct input. For a reborrow the last
        // public issue alone is the immediate predecessor.
        // A formatting address borrows the slot, not its referent.
        let parents = if access.through {
            let c = self
                .carriers
                .at(place.local, i)
                .ok_or(bad(i, "missing base"))?;
            if c.receipt != Some(receipt) {
                return Err(bad(i, "base receipt"));
            }
            let mut public = c
                .trail
                .iter()
                .filter_map(|idx| self.issued.get(idx).copied());
            match c.origin {
                // A result trail includes the ancestors of each input.
                // Only its heads are immediate parents. Check the entire
                // trail against their union, even when there is one head.
                Some(origin @ Origin::Result(call)) => {
                    if public.collect::<BTreeSet<_>>() != h.shared.obligations(origin) {
                        return Err(bad(i, "incomplete result ancestry"));
                    }
                    h.shared.results[&call].clone()
                }
                Some(Origin::Issue(k)) if public.next_back() == Some(k) => vec![k],
                Some(Origin::Parameter(_)) if public.next().is_none() => vec![],
                _ => return Err(bad(i, "wrong reborrow base")),
            }
        } else {
            vec![]
        };
        if h.shared
            .loans
            .insert(
                k,
                Loan {
                    owner: source.slot,
                    receipt,
                    parents,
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
                        owner: self.outline.named(loan.borrowed_place().local),
                    },
                )
                .is_some()
        {
            return Err(bad(i, "repeated issue"));
        }
        Ok((index, vid.as_usize(), Some(k)))
    }

    fn suppliers(&mut self, h: &mut History, input: &PoloniusInput) -> Check<()> {
        let tcx = self.tcx;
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
        // Keep the instruction on each edge for the actual transfers.
        // Only the lifetime demand uses the closure over the whole body.
        let mut edges = calls::Edges::new(input, table.all_points().count());
        let entry = table
            .start_index(Location {
                block: mir::START_BLOCK,
                statement_index: 0,
            })
            .as_usize();

        // At definition time the quantifier is universal. The
        // argument locals and _0 are equated with the corresponding
        // signature regions. Two positions can name one universal.
        let parameters = instance::Boundary::read(tcx, b.source.def_id(), input)?;
        let signature = tcx
            .fn_sig(b.source.def_id())
            .instantiate_identity()
            .skip_norm_wip()
            .skip_binder();
        let boundary = b
            .args_iter()
            .zip(signature.inputs().iter().copied())
            .chain([(mir::RETURN_PLACE, signature.output())]);
        for (l, t) in boundary.filter(|&(l, _)| b.local_decls[l].ty.is_ref()) {
            let region = self.region(l, &regions)?;
            let mut sources = input
                .universal_region
                .iter()
                .map(|v| v.as_usize())
                .filter(|v| edges.contains(*v, region, entry) && edges.contains(region, *v, entry));
            let source = sources.next().ok_or(bad(0, "missing boundary region"))?;
            if sources.next().is_some() {
                return Err(bad(0, "ambiguous boundary region"));
            }
            parameters.bind(t, source)?;
            if l == mir::RETURN_PLACE {
                self.evidence.promise = Some([region, source]);
                continue;
            }
            let slot = self.outline.named(l).ok_or(Error::Binding)?;
            let origin = Origin::Parameter(slot);
            let receipt = h
                .events
                .iter()
                .position(|e| matches!(e.action, Enter { slot:s } if s==slot))
                .ok_or(Error::Binding)?;
            self.evidence
                .flows
                .insert(l.index(), vec![vec![source, region]]);
            self.carriers.add(
                l,
                Carrier {
                    root: Some(Object::Binding(slot)),
                    trail: vec![],
                    receipt: Some(receipt),
                    operand: None,
                    origin: Some(origin),
                    region,
                    first: 0,
                    last: None,
                },
            )?;
            h.shared
                .references
                .insert(receipt, Reference::new(slot, origin));
        }

        self.evidence.assumptions = parameters.assumptions;
        let carrier = |i: usize, region, origin, operand| Carrier {
            root: None,
            operand,
            trail: vec![],
            origin,
            region,
            receipt: None,
            first: i + 1,
            last: None,
        };
        self.origins = relations::transfers(self)?;
        for (i, &loc) in self.path.iter().enumerate() {
            let point = table.mid_index(loc).as_usize();
            let Some(s) = b[loc.block].statements.get(loc.statement_index) else {
                if let Some(&(source, dest)) = self.temporaries.views.calls.get(&loc) {
                    if !self.live.uses(source, loc)
                        || self.carriers.at(source, i).and_then(|c| c.last) != Some(i)
                        || !defs.contains(&(dest, point))
                    {
                        return Err(bad(i, "view argument and result"));
                    }
                    self.conversion(h, tcx, i, point, input, &regions, source, dest)?;
                } else if let Some(&supplier) = self.slices.get(&i) {
                    let (dest, origin, path) =
                        self.slice(h, &mut edges, &regions, i, point, supplier)?;
                    if !defs.contains(&(dest, point)) {
                        return Err(bad(i, "slice definition"));
                    }
                    let region = self.region(dest, &regions)?;
                    // A slice preserves the address operand, including
                    // any private reborrows required to keep it valid.
                    let local = Local::from_usize(self.evidence.slices[&supplier].input);
                    let source = self.carriers.at(local, i).ok_or(bad(i, "slice input"))?;
                    let mut c = carrier(i, region, origin, Some(supplier));
                    c.trail.clone_from(&source.trail);
                    c.root = source.root;
                    self.install(h, i, dest, c, path, Source::Call)?;
                } else if let Some(calls::Delivery {
                    dest,
                    call,
                    output,
                    trail,
                }) = self.call(tcx, h, &mut edges, i, point)?
                {
                    if !defs.contains(&(dest, point)) {
                        return Err(bad(i, "call definition"));
                    }
                    let region = self.region(dest, &regions)?;
                    let mut c = carrier(i, region, Some(Origin::Result(call)), Some(call));
                    c.trail = trail;
                    self.install(h, i, dest, c, vec![output, region], Source::Call)?;
                }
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
            if !defs.contains(&(dest, point)) {
                return Err(bad(i, "definition"));
            }
            let region = self.region(dest, &regions)?;
            let mut base = None;
            let mut trail = Vec::new();
            let value;
            // Taking the shared address held in a list may also
            // reborrow it. Each case needs both edges at this point.
            let mut reborrow = |source: Local, from, r: rustc_middle::ty::Region<'_>, field| {
                let ty::ReVar(v) = r.kind() else {
                    return Err(bad(i, "reborrow region"));
                };
                let via = v.as_usize();
                if !edges.contains(from, via, point) || !edges.contains(via, region, point) {
                    return Err(bad(i, "reborrow constraints"));
                }
                self.evidence
                    .reborrows
                    .entry(dest.index())
                    .or_default()
                    .push(Reborrow {
                        source: source.index(),
                        field,
                        span: s.source_info.span,
                        at: position(loc),
                    });
                base = Some(from);
                Ok(via)
            };
            let read = crate::steps::lowered::indexing::read(b, &a.1);
            let (origin, from, root, operand) = match (read, &a.1) {
                (None, Rvalue::Ref(r, kind, p)) if !p.projection.is_empty() => {
                    let field = match p.projection.as_ref() {
                        [mir::ProjectionElem::Deref] => None,
                        [mir::ProjectionElem::Deref, mir::ProjectionElem::Field(index, _)]
                            if (1..=b.arg_count).contains(&p.local.index())
                                && *kind == mir::BorrowKind::Shared =>
                        {
                            Some(index.index())
                        }
                        _ => return Err(bad(i, "reborrow projection")),
                    };
                    value = match field {
                        Some(n) => Source::Field(p.local, n),
                        None => Source::Through(p.local),
                    };
                    // Every reborrow needs its particular pointer and
                    // edge. BorrowSet ignores only the shared base.
                    let source = self
                        .carriers
                        .at(p.local, i)
                        .ok_or(bad(i, "reborrow supplier"))?;
                    let via = reborrow(p.local, source.region, *r, field)?;
                    trail.clone_from(&source.trail);
                    let parent = source.origin;
                    let pending = source.operand;
                    let root = source.root;
                    let ty::Ref(_, _, mutability) = *b.local_decls[p.local].ty.kind() else {
                        return Err(bad(i, "reborrow base"));
                    };
                    if field.is_some()
                        && (mutability.is_mut()
                            || parent != Some(Origin::Parameter(p.local.index() - 1))
                            || !trail.is_empty())
                    {
                        return Err(bad(i, "field parameter"));
                    }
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
                            if let Some(index) = field {
                                let mut reads = self.events(i).filter(|&k| {
                                    matches!(
                                        &h.events[k].action,
                                        Read { source: place, receipt, mode: Mode::Field(field) }
                                        if Some(*receipt) == source.receipt
                                            && Some(place.slot) == self.outline.named(p.local)
                                            && index == field.index
                                    )
                                });
                                let read = reads.next().ok_or(bad(i, "field supplier"))?;
                                if reads.next().is_some() {
                                    return Err(bad(i, "two field transfers"));
                                }
                                Some(read)
                            } else {
                                self.pointer_read(h, i, p.local, Mode::Share)?
                            },
                        )
                    }
                }
                (None, Rvalue::Ref(_, _, p))
                    if self.temporaries.addresses.saved.contains_key(&loc) =>
                {
                    value = Source::Address(p.local);
                    let (index, region, None) = self.reserve(h, i, &issues)? else {
                        return Err(bad(i, "public outer address"));
                    };
                    let inner = self
                        .carriers
                        .at(p.local, i)
                        .ok_or(bad(i, "unsupplied pointer"))?;
                    trail.push(index);
                    (None, region, None, inner.operand)
                }
                (None, Rvalue::Ref(_, _, p)) => {
                    value = Source::Address(p.local);
                    let owner = self.outline.named(p.as_local().ok_or(Error::Operand)?);
                    let (index, region, Some(k)) = self.reserve(h, i, &issues)? else {
                        return Err(bad(i, "missing address"));
                    };
                    let unnamed = self.evidence.lent.contains_key(&k);
                    if owner.is_none() != (unnamed || self.evidence.temporaries.contains_key(&k)) {
                        return Err(bad(i, "different receiver"));
                    }
                    trail.push(index);
                    (
                        (!unnamed).then_some(Origin::Issue(k)),
                        region,
                        owner.map(Object::Binding),
                        Some(k),
                    )
                }
                (None, Rvalue::Use(Operand::Constant(c))) => {
                    value = Source::Literal;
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
                (Some(read), _) => {
                    value = Source::Element(read.local);
                    let address = self
                        .carriers
                        .at(read.local, i)
                        .ok_or(bad(i, "missing element address"))?;
                    let Some(Origin::Result(call)) = address.origin else {
                        return Err(bad(i, "not a returned address"));
                    };
                    let inner = relations::element_region(b.local_decls[read.local].ty)
                        .ok_or(bad(i, "missing element region"))?;
                    if address.last != Some(i)
                        || address.receipt.is_some()
                        || map.contains_key(&loc)
                    {
                        return Err(bad(i, "wrong element address or loan"));
                    }
                    let from = if let Some(r) = read.via {
                        reborrow(read.local, inner, r, None)?
                    } else {
                        if !input.subset_base.iter().any(|&(x, y, at)| {
                            at.as_usize() == point
                                && (x.as_usize(), y.as_usize()) == (inner, region)
                        }) {
                            return Err(bad(i, "missing projected copy edge"));
                        }
                        inner
                    };
                    // A direct initializer takes the address in the
                    // write. A private projection supplies the next user.
                    let input = self
                        .events(i)
                        .find(|&k| h.events[k].action.reference_element() == Some(call));
                    if let Some(k) = input {
                        h.shared.contributing.insert(k, BTreeSet::new());
                    }
                    (
                        Some(Origin::Element(call)),
                        from,
                        None,
                        input.or(Some(call)),
                    )
                }
                (None, Rvalue::Use(o @ (Operand::Copy(p) | Operand::Move(p)))) => {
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
            // The very same pair of regions may occur at a second
            // assignment. A direct edge at this Mid dates the transfer.
            // Rustc omits reflexive edges, as in a self-assignment.
            let mut path = if from == region {
                vec![from]
            } else if edges.contains(from, region, point) {
                vec![from, region]
            } else if dest == mir::RETURN_PLACE {
                return Err(bad(i, "missing return edge"));
            } else {
                return Err(bad(i, "missing assignment edge"));
            };
            if let Some(r) = base {
                path.insert(0, r);
            }
            let mut c = carrier(i, region, origin, operand);
            c.root = root;
            c.trail = trail;
            self.install(h, i, dest, c, path, value)?;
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
        for (&index, &issue) in &self.issued {
            let (_, data) = map.get_index(index).ok_or(bad(0, "unknown reserve"))?;
            let place = data.borrowed_place();
            if place.projection.is_empty() {
                continue;
            }
            let step = self.points[issue]
                .checked_sub(1)
                .ok_or(bad(issue, "no reserve instruction"))?;
            if let Some(next) = self.carriers.next(place.local, step) {
                if !kills.contains(&(index, table.mid_index(self.path[next - 1])))
                    || self
                        .killed
                        .insert(index, next)
                        .is_some_and(|stop| stop <= next)
                {
                    return Err(bad(next, "missing pointer kill"));
                }
            }
        }
        self.carriers.check(self.path, self.outline, &self.live)?;
        let hidden = self.formatting(tcx, h, input, &mut edges, &regions, &issues)?;
        let forwarded: usize = self.evidence.forwarded.values().map(Vec::len).sum();
        if self.evidence.slices.len() != self.slices.len()
            || self.reserved.len()
                != self.issued.len()
                    + hidden
                    + forwarded
                    + self.evidence.lent.len()
                    + self.evidence.pointer_slots.len()
            || issues.len() != map.len()
            || self.evidence.issues.len() != self.issued.len()
            || h.shared.loans.len() != self.issued.len()
        {
            return Err(bad(0, "issue inventory"));
        }
        h.shared.returned = self.returned_loan(h)?;
        h.shared.caller_bound = relations::origins(self, input, &regions, &h.shared)?;
        for (_, c) in self.carriers.all() {
            if let Some(Origin::Issue(k)) = c.origin {
                let public = c
                    .trail
                    .iter()
                    .rev()
                    .filter_map(|i| self.issued.get(i).copied());
                if public.ne(h.shared.lineage(k)) {
                    return Err(bad(c.first, "issue ancestry"));
                }
            }
        }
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

    fn slice(
        &mut self,
        h: &mut History,
        edges: &mut calls::Edges,
        regions: &Regions,
        i: usize,
        mid: usize,
        supplier: Id,
    ) -> Check<(Local, Option<Origin>, Vec<usize>)> {
        let loc = self.path[i];
        let b = &self.facts.body;
        let mir::TerminatorKind::Call {
            call_source: mir::CallSource::OverloadedOperator,
            args,
            destination,
            ..
        } = &b[loc.block].terminator().kind
        else {
            return Err(bad(i, "missing slice conversion"));
        };
        let [arg] = &args[..] else {
            return Err(bad(i, "slice receiver"));
        };
        let Operand::Move(p) = arg.node else {
            return Err(bad(i, "slice receiver temporary"));
        };
        let source = self.carriers.at(p.local, i).ok_or(bad(i, "slice input"))?;
        if self.outline.named(p.local).is_some()
            || self.outline.named(destination.local).is_some()
            || !p.projection.is_empty()
            || !destination.projection.is_empty()
            || source.last != Some(i)
            || source.operand != Some(supplier)
            || self.points[supplier] > source.first
            || !self.events(i).is_empty()
            || !h.shared.slices.insert(supplier)
        {
            return Err(bad(i, "unexpected slice transfer"));
        }
        let origin = match h.events[supplier].action {
            Borrow { .. } => Some(Origin::Issue(supplier)),
            Lend { .. } if self.evidence.lent.contains_key(&supplier) => None,
            Call { .. } => Some(Origin::Result(supplier)),
            Read {
                receipt,
                mode: Mode::Copy | Mode::Share | Mode::Field(_),
                ..
            } => Some(h.shared.references[&receipt].origin),
            ref a @ Compute { .. } => Some(Origin::Element(
                a.reference_element()
                    .ok_or(bad(i, "unexpected slice source"))?,
            )),
            _ => return Err(bad(i, "unexpected slice source")),
        };
        if source.origin != origin {
            return Err(bad(i, "changed slice source"));
        }
        let region = self.region(destination.local, regions)?;
        let path = edges.conversion(source.region, region, mid, i)?;
        self.evidence.slices.insert(
            supplier,
            Slice {
                input: p.local.index(),
                output: destination.local.index(),
                at: position(loc),
            },
        );
        Ok((destination.local, origin, path))
    }

    fn install(
        &mut self,
        h: &mut History,
        i: usize,
        dest: Local,
        mut carrier: Carrier,
        path: Vec<usize>,
        value: Source,
    ) -> Check<()> {
        let receipt = if let Some(slot) = self.outline.named(dest) {
            let id = self
                .events(i)
                .find(|&k| matches!(h.events[k].action,Write{target,..} if target.slot==slot))
                .ok_or(bad(i, "named definition"))?;
            let Write { ref input, .. } = h.events[id].action else {
                unreachable!()
            };
            if *input != carrier.operand.map_or(Input::Constant, Input::From) {
                return Err(bad(i, "wrong operand at installation"));
            }
            let origin = carrier
                .origin
                .ok_or(bad(i, "temporary escaped into a binding"))?;
            // A call supplies a pointer even when no operand can
            // identify its target. Follow compiler copies and moves
            // from the first name, including through temporaries.
            if let (Origin::Result(call) | Origin::Element(call), None) = (origin, carrier.root) {
                carrier.root = Some(Object::Result { call, first: slot });
            }
            h.shared.references.insert(id, Reference::new(slot, origin));
            Some(id)
        } else {
            None
        };
        self.evidence.definitions.push(Definition {
            at: self.path[i],
            target: dest,
            value,
        });
        self.evidence
            .flows
            .entry(dest.index())
            .or_default()
            .push(path);
        carrier.receipt = receipt;
        // Calls read unnamed operands before the full history of each
        // binding is known. Only a named destination can change again.
        if receipt.is_none() {
            carrier.last = self.live.last(self.path, dest, carrier.first)?;
        }
        self.carriers.add(dest, carrier)
    }

    fn alive(&self, index: usize, step: usize) -> bool {
        self.killed.get(&index).is_none_or(|&stop| step < stop)
    }

    // An unnamed address can cross a switch only in the local
    // already prepared for an earlier input to the same operation.
    // call() has checked the MIR operand, its region and last use.
    fn waiting(&self, h: &History, i: usize, local: Local, c: &Carrier) -> bool {
        let Some(last) = c.last.filter(|&end| i < end) else {
            return false;
        };
        let Some(turn) = self.visits.iter().position(|v| v.first == i + 1) else {
            return false;
        };
        let extent = h.turns[turn].fork.extent;
        let contains = |site: Site| site.start <= extent.start && extent.end <= site.end;
        let address = c.operand.map_or(Input::Constant, Input::From);
        if let Some(position) = self.contributions.get(&local) {
            return position.waits_for(h, last, contains);
        }
        self.evidence.formals.iter().any(|f| {
            if f.local() != Some(local.index()) || !self.events(last).contains(&f.call) {
                return false;
            }
            let Call { args, path, .. } = &h.events[f.call].action else {
                return false;
            };
            let Some(sites) = self.outline.inputs.get(&path) else {
                return false;
            };
            args.get(f.argument)
                .is_some_and(|a| a.address(&h.events) == &address)
                && sites
                    .iter()
                    .skip(f.argument + 1)
                    .any(|&site| contains(site))
        })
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
            here.extend(self.packed.iter().filter(|p| p.live(i)).map(|p| p.index));
            for period in self.lifetimes.iter().filter(|p| p.live(i)) {
                here.extend(&self.interior[&period.local]);
            }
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
                if !continuous.insert(index) {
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
            // In addition to named references, admit only the actual
            // operand saved for a later call.
            if statement.is_none()
                && matches!(
                    block.terminator().kind,
                    mir::TerminatorKind::SwitchInt { .. }
                )
                && self
                    .carriers
                    .all()
                    .any(|(l, c)| c.live(i) && c.receipt.is_none() && !self.waiting(h, i, l, c))
            {
                return Err(bad(i, "waiting operand at dispatch"));
            }
            if before != demand {
                return Err(bad(i, "live carriers and loans"));
            }
            self.phases(h, i, &before)?;
            self.retirement(h, i, &before)?;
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
            if self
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
            // Both comparisons include private format loans. Only now can
            // we restrict the transitions to student-visible issues.
            let visible = |set: BTreeSet<usize>| {
                set.into_iter()
                    .filter_map(|index| self.issued.get(&index).copied())
                    .collect::<BTreeSet<_>>()
            };
            let mut primary = before.clone();
            if let Some((index, _, _)) = self.facts.borrow_set.location_map().get_full(&loc) {
                primary.insert(index);
            }
            let primary = visible(primary);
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
                    || self.killed.get(&self.evidence.issues[&issue].index) != Some(&(i + 1))
                {
                    return Err(bad(i, "repeated or premature primary kill"));
                }
                let step = *last
                    .get(&self.evidence.issues[&issue].index)
                    .filter(|&&step| step >= i)
                    .ok_or(bad(i, "primary kill without demand"))?;
                let usage = self.reason(h, issue, step)?.requirement();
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
        if h.shared.returned.is_some_and(|k| !remaining.contains(&k)) {
            return Err(bad(i, "return loan ended before Return"));
        }
        for issue in remaining {
            if Some(issue) == h.shared.returned {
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
        if ended.iter().ne(h
            .shared
            .loans
            .keys()
            .filter(|&&k| Some(k) != h.shared.returned))
        {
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
    fn named_holder(&self, slot: Slot, index: usize, at: usize) -> Holder {
        let l = self.outline.vars[slot].local;
        let installed = self.carriers.at(l, at);
        if let Some(c) = installed {
            if let Some(receipt) = c.receipt.filter(|_| c.trail.contains(&index)) {
                return Holder::Named { slot, receipt };
            }
        }
        Holder::Lifetime {
            slot,
            receipt: installed.and_then(|c| c.receipt),
            argument: None,
        }
    }

    // The very same private address can be waiting across an
    // insertion, a storage end, or both. Only the proven consumer
    // can give this carrier a name.
    fn saved_holder(
        &self,
        shared: &Shared,
        events: &[Event],
        local: Local,
        issue: Id,
    ) -> Option<Holder> {
        match self.saved.get(&local)?.supplier(events) {
            Some(Holder::Argument { operand, call }) => {
                self.argument_holder(shared, events, operand, call, issue)
            }
            Some(by @ Holder::Contribution { operand, .. })
                if shared
                    .enclosed
                    .get(&operand)
                    .is_some_and(|e| e.by == by && e.issues.contains(&issue)) =>
            {
                Some(by)
            }
            _ => None,
        }
    }

    fn product_holder(&self, p: &enclosed::Period) -> Option<Holder> {
        if let Some(slot) = self.outline.named(p.local) {
            Some(Holder::Named {
                slot,
                receipt: p.receipt?,
            })
        } else {
            self.saved.get(&p.local).map(|s| s.position)
        }
    }

    // Keep the contributing names in evaluation order. An unnamed
    // return may gather several lifetimes from its selected inputs.
    fn named_inputs<'b>(
        &'b self,
        shared: &Shared,
        events: &'b [Event],
        operand: Id,
    ) -> impl Iterator<Item = (Slot, Id, &'b BTreeSet<usize>)> + 'b {
        let vars = &self.outline.vars;
        let origins = &self.origins;
        shared
            .contributors(operand)
            .into_iter()
            .filter_map(move |k| {
                let (Read {
                    source, receipt, ..
                }
                | Borrow {
                    source, receipt, ..
                }) = events[k].action
                else {
                    return None;
                };
                let local = vars.get(source.slot)?.local;
                Some((source.slot, receipt, origins.get(&local)?))
            })
    }

    fn argument_holder(
        &self,
        shared: &Shared,
        events: &[Event],
        operand: Id,
        call: Id,
        issue: Id,
    ) -> Option<Holder> {
        if let Some(h) = shared.enclosed.get(&operand) {
            if h.by == (Holder::Argument { operand, call }) && h.issues.contains(&issue) {
                return Some(h.by);
            }
        }
        if let Some(w) = shared.arguments.get(&operand) {
            if w.call != call {
                return None;
            }
            if shared.kept(w).any(|k| k == issue) {
                return Some(Holder::Argument { operand, call });
            }
        }
        // A contributing name can keep a loan alive even when
        // its current value brings no public issue to the call.
        let index = self.evidence.issues.get(&issue)?.index;
        self.named_inputs(shared, events, operand)
            .find(|(_, _, all)| all.contains(&index))
            .map(|(slot, receipt, _)| Holder::Lifetime {
                slot,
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
                if uses.is_empty() || self.live.needed(l, self.path[v.entry]) {
                    return Err(bad(i, "no departing demand"));
                }
                self.evidence.departures.note(turn, slot, uses)?;
                departed.push(Departed {
                    slot,
                    receipt,
                    uses: vec![], // resolved on the paths that take those instructions
                });
            }
            for period in &self.lifetimes {
                let Some(receipt) = period.receipt else {
                    continue;
                };
                let l = period.local;
                if !period.live(switch)
                    || !self.live.across(l, self.path[switch])
                    || !self.interior[&l].contains(&self.evidence.issues[&issue].index)
                {
                    continue;
                }
                let slot = self.outline.named(l).ok_or(Error::Binding)?;
                let uses = self.live.after(l, self.path[switch]);
                if uses.is_empty() || period.live(v.entry) {
                    return Err(bad(i, "no departing use of contents"));
                }
                self.evidence.departures.note(turn, slot, uses)?;
                if !departed
                    .iter()
                    .any(|d| d.slot == slot && d.receipt == Some(receipt))
                {
                    departed.push(Departed {
                        slot,
                        receipt: Some(receipt),
                        uses: vec![],
                    });
                }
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
                let (slot, receipt) = match h.events[after].action {
                    Complete { call } => {
                        let operand = self.last_operand.at(call, index)?;
                        let by =
                            self.argument_holder(&h.shared, &h.events, operand, call, issue)?;
                        return Some(LoanEnd::used(issue, after, by));
                    }
                    ref action
                        if action.installation_or_copy().is_some_and(|k| {
                            h.shared.results.contains_key(&k)
                                && h.shared
                                    .references
                                    .get(&after)
                                    .is_none_or(|r| r.origin == Origin::Element(k))
                        }) =>
                    {
                        let call = action.installation_or_copy()?;
                        let loc = self.path[i];
                        let s = self.facts.body[loc.block]
                            .statements
                            .get(loc.statement_index)?;
                        let mir::StatementKind::Assign(a) = &s.kind else {
                            return None;
                        };
                        let p = crate::steps::lowered::indexing::read(&self.facts.body, &a.1)?;
                        let c = self.carriers.at(p.local, i)?;
                        // The address can keep a lifetime of its
                        // receiver even when the last installation
                        // through that name supplies a different loan.
                        let carried = c.trail.contains(&index);
                        let keeps = carried
                            || self
                                .named_inputs(&h.shared, &h.events, call)
                                .any(|(_, _, all)| all.contains(&index));
                        return (c.last == Some(i)
                            && c.origin == Some(Origin::Result(call))
                            && keeps
                            && self
                                .origins
                                .get(&p.local)
                                .is_some_and(|all| all.contains(&index))
                            && carried
                                == h.shared.required(&Origin::Result(call)).any(|k| k == issue))
                        .then_some(LoanEnd::used(issue, after, Holder::Element { call }));
                    }
                    Write { target, .. } => (target.slot, Some(after)),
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
                    } => (source.slot, Some(receipt)),
                    Mention {
                        source,
                        former,
                        receipt,
                        ..
                    } => (source.slot, former.or(receipt)),
                    InspectResult { call } => {
                        let held = h.shared.enclosed.get(&call)?;
                        return (held.last == after && held.issues.contains(&issue))
                            .then_some(LoanEnd::used(issue, after, held.by));
                    }
                    Inspect { slot, receipt } => (slot, Some(receipt)),
                    Borrow {
                        source, receipt, ..
                    } => (source.slot, Some(receipt)),
                    Build { ref fields, .. } => {
                        let by = fields.iter().rev().find_map(|field| {
                            let Element::Produced(k) = field.element else {
                                return None;
                            };
                            let held = h.shared.enclosed.get(&k)?;
                            held.issues.contains(&issue).then_some(held.by)
                        })?;
                        return Some(LoanEnd::used(issue, after, by));
                    }
                    _ => return None,
                };
                if let Some(held) = receipt.and_then(|id| h.shared.enclosed.get(&id)) {
                    if held.issues.contains(&issue) && held.last == after {
                        return Some(LoanEnd::used(issue, after, held.by));
                    }
                }
                let cut = i + usize::from(matches!(h.events[after].action, Write { .. }));
                let local = self.outline.vars[slot].local;
                self.origins
                    .get(&local)?
                    .contains(&index)
                    .then(|| LoanEnd::used(issue, after, self.named_holder(slot, index, cut)))
            })
            .ok_or(bad(i, "no carrier at last point"))
    }

    // A consequence has only the selected continuation of
    // this switch remaining, for both the address and its contents.
    fn after_test(&self, h: &History, turn: usize, switch: usize, local: Local) -> bool {
        if h.turns[turn].determined {
            self.live.needed(local, self.path[self.visits[turn].entry])
        } else {
            self.live.across(local, self.path[switch])
        }
    }

    fn questions(&self, m: &Machine<'_, '_>, h: &mut History) -> Check<()> {
        for (turn, visit) in self.visits.iter().enumerate() {
            let test = visit.first.checked_sub(1).ok_or(Error::Choices)?;
            for (l, c) in self.carriers.all() {
                if let (Some(id), Some(origin)) = (c.receipt, c.origin) {
                    if !origin.issues(&h.shared.results).is_empty()
                        && c.live(test)
                        && self.after_test(h, turn, test, l)
                    {
                        h.shared.carried.insert(id, turn);
                    }
                }
            }
        }
        let mut last_issue = BTreeMap::new();
        for (&issue, loan) in &h.shared.loans {
            last_issue.insert(loan.receipt, issue);
        }
        for g in &mut h.gaps {
            let bracket = m.bracket(g, &h.events, &h.turns, &self.evidence)?;
            let (mut lo, hi) = (bracket.first, bracket.steady_through);
            // A direct &x can still be forwarded through a private
            // reborrow before the next argument starts. Its final
            // operand has already been saved at the insertion.
            for (&local, saved) in &self.saved {
                let (operand, last) = match saved.position {
                    Holder::Argument { operand, call } => (operand, call - 1),
                    Holder::Contribution { operand, build } => (operand, build),
                    _ => unreachable!(),
                };
                if operand < g.cut && g.cut <= last {
                    if let Some(c) = self.carriers.first(local) {
                        lo = lo.max(c.first);
                    }
                    if let Some(p) = self.lifetimes.iter().find(|p| p.local == local) {
                        lo = lo.max(p.first);
                    }
                }
            }
            if lo > bracket.last {
                return Err(bad(lo, "argument not ready"));
            }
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
                // A private join local can acquire an issue from a
                // different arm in the whole-body transfer graph.
                // On this visit a literal and its private adjustments
                // supply no holder, even if the temporary becomes live
                // inside the bracket. Still account for every live issue.
                if self.carriers.first(local).is_some_and(|c| {
                    c.receipt.is_none()
                        && c.operand.is_none()
                        && c.origin == Some(Origin::Literal)
                        && c.trail.is_empty()
                }) {
                    continue;
                }
                let live = self.live.needed(local, self.path[lo]);
                if (lo..=hi).any(|i| self.live.needed(local, self.path[i]) != live) {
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
                            receipt.is_none() && !self.live.requires_value(local, self.path[lo])
                        }
                        State::Moved(k) => {
                            !self.live.requires_value(local, self.path[lo])
                                && matches!(h.events[k].action, Read {source, receipt: r, mode: Mode::Move}
                                if source.slot == slot && Some(r) == receipt)
                        }
                    };
                    if !supplied {
                        return Err(bad(lo, "wrong reference at gap"));
                    }
                }
                for &index in indices.intersection(&before) {
                    let issue = self.issued[&index];
                    let by = if let Some(slot) = named {
                        self.named_holder(slot, index, lo)
                    } else {
                        let saved = self
                            .saved
                            .get(&local)
                            .ok_or(bad(lo, "anonymous carrier at gap"))?;
                        if !saved.indices.contains(&index) {
                            // This operand supplies no reason on this visit.
                            // The full active set still needs an account below.
                            continue;
                        }
                        self.saved_holder(&h.shared, &h.events, local, issue)
                            .ok_or(bad(lo, "anonymous carrier at gap"))?
                    };
                    let owner = h.shared.loans[&issue].owner;
                    holders.entry(owner).or_default().push(Demand { issue, by });
                    paid.insert(index);
                }
            }
            for &index in &before {
                if let Some(&slot) = self.universal.get(&index) {
                    let issue = self.issued[&index];
                    let owner = h.shared.loans[&issue].owner;
                    holders.entry(owner).or_default().push(Demand {
                        issue,
                        by: Holder::Parameter { slot },
                    });
                    paid.insert(index);
                }
            }
            // A value can carry the same issue in a type
            // position and through the ordinary pointer itself.
            let mut need = |index, by| -> Check<()> {
                if before.contains(&index) {
                    let issue = self.issued[&index];
                    let owner = h.shared.loans[&issue].owner;
                    holders.entry(owner).or_default().push(Demand { issue, by });
                    paid.insert(index);
                }
                Ok(())
            };
            for p in &self.lifetimes {
                if p.first > hi || p.last < lo {
                    continue;
                }
                let Some(by) = self.product_holder(p) else {
                    continue;
                };
                if let Holder::Named { slot, receipt } = by {
                    let pos = g
                        .active
                        .binary_search(&slot)
                        .map_err(|_| bad(lo, "lifetime out of scope"))?;
                    if g.slots[pos].state != State::Full(receipt) {
                        return Err(bad(lo, "wrong whole value at gap"));
                    }
                }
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
            if paid != before {
                return Err(bad(lo, "unaccounted loan at insertion"));
            }
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(mut list) = holders.remove(&slot) {
                    list.sort_by_key(|item| (item.by, std::cmp::Reverse(item.issue)));
                    list.dedup();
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
                            // Look up the activating call by its own issue.
                            // A later holder may itself be another call.
                            if let Some(at) = self.evidence.activations.get(&index) {
                                let saved = h
                                    .shared
                                    .arguments
                                    .get(&demand.issue)
                                    .ok_or(bad(lo, "reservation without argument"))?;
                                let boundary = self.points[saved.call];
                                if *at != position(self.path[boundary - 1]) {
                                    return Err(bad(lo, "wrong activating call"));
                                }
                                if hi < boundary {
                                    if !matches!(demand.by,Holder::Argument {call,..} if call==saved.call)
                                    {
                                        return Err(bad(lo, "reservation holder"));
                                    }
                                } else if lo >= boundary {
                                    a.read = false;
                                } else {
                                    return Err(bad(lo, "activation inside gap"));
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
                                        && self.live.requires_value(
                                            self.outline.vars[slot].local,
                                            self.path[lo],
                                        )
                                })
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
fn the_declared_type_can_require_two_edges_to_deliver_a_title() {
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("84/annotated_title", |tcx, file| {
        for (name, adjusted) in [
            ("inferred", false),
            ("annotated", true),
            ("literal", true),
            ("typed_slice", true),
        ] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let raw = m.facts.input_facts.as_deref().unwrap();
            let proof = prove(&m, raw, &mut h).unwrap();
            let mut reads = proof
                .definitions
                .iter()
                .filter(|d| matches!(d.value, Source::Element(_)));
            let delivery = reads.next().unwrap();
            assert!(reads.next().is_none());
            let title = delivery.target.index();
            let edges = &proof.flows[&title][0];
            assert_eq!(edges.len(), if adjusted { 3 } else { 2 });
            assert_eq!(proof.reborrows.contains_key(&title), adjusted);
            let table = m.facts.location_table.as_ref().unwrap();
            let when = table.mid_index(delivery.at);
            for pair in edges.windows(2) {
                let mut wrong = raw.clone();
                let edge = wrong
                    .subset_base
                    .iter_mut()
                    .find(|(a, b, p)| *p == when && [a.as_usize(), b.as_usize()] == pair)
                    .unwrap();
                edge.2 = table.mid_index(m.path[0]);
                assert_ne!(edge.2, when);
                h.shared = Shared::default();
                let Err(Error::Loan { reason, .. }) = prove(&m, &wrong, &mut h) else {
                    panic!("wrong edge date in {name}");
                };
                assert_eq!(
                    reason,
                    if adjusted {
                        "reborrow constraints"
                    } else {
                        "missing projected copy edge"
                    }
                );
            }
        }
    });
}

#[test]
fn taking_a_slice_needs_both_edges_at_the_implicit_call() {
    require_slice_edges("34/coerced_inputs", "compare", 2);
    require_slice_edges("50/title_slice", "::title", 1);
}

#[cfg(test)]
fn require_slice_edges(case: &str, function: &str, count: usize) {
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler(case, |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).ends_with(function))
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let inspect = |change: &dyn Fn(&mut PoloniusInput)| {
            let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
            let mut h = m.trace().unwrap();
            let mut input = m.facts.input_facts.as_deref().unwrap().clone();
            change(&mut input);
            prove(&m, &input, &mut h)
        };
        let proof = inspect(&|_| {}).unwrap();
        let paths: Vec<_> = proof
            .slices
            .values()
            .map(|a| proof.single_path(a.output).unwrap())
            .collect();
        assert_eq!(paths.len(), count);
        if let [first, second] = &paths[..] {
            assert_ne!(first[1], second[1]);
        }
        for path in paths {
            let [_, formal, _] = path[..] else {
                panic!("expected one method lifetime")
            };
            for edge in path.windows(2) {
                // Move just this edge to a different instruction. The
                // undated graph and both owner lists stay the same.
                let shifted = inspect(&|raw| {
                    let slot = raw
                        .subset_base
                        .iter()
                        .position(|(a, b, _)| [a.as_usize(), b.as_usize()] == edge)
                        .unwrap();
                    let (_, _, at) = raw.subset_base[slot];
                    let (_, _, other) = *raw.subset_base.iter().find(|(_, _, p)| *p != at).unwrap();
                    raw.subset_base[slot].2 = other;
                });
                let Err(Error::Loan { reason, .. }) = shifted else {
                    panic!("required dated edge")
                };
                assert!(
                    matches!(reason, "call constraint" | "missing call constraint"),
                    "{reason}"
                );
            }
            // The method lifetime belongs to this application alone.
            let extra = inspect(&|raw| {
                let (a, b, at) = *raw
                    .subset_base
                    .iter()
                    .find(|(r, _, _)| r.as_usize() == formal)
                    .unwrap();
                raw.subset_base.push((b, a, at));
            });
            assert!(matches!(
                extra,
                Err(Error::Loan {
                    reason: "shared call instance",
                    ..
                })
            ));
        }
    });
}

#[test]
fn a_borrowed_clone_needs_the_right_call_issue_and_retained_drop() {
    use crate::steps::{compiler_test::with_compiler, lowered};

    with_compiler("42/duplicate", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "duplicate")
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let mut h = m.trace().unwrap();
        let facts = m.facts.input_facts.as_deref().unwrap();
        let valid = prove(&m, facts, &mut h).unwrap();
        let (&issue, owner) = valid.temporaries.first_key_value().unwrap();
        assert_eq!(issue, 5);
        let table = m.facts.location_table.as_ref().unwrap();
        let local = Local::from_usize(owner.local);
        let dropped = m.path[m.points[8] - 1];
        assert_eq!(position(dropped), owner.dropped);
        let mut altered = facts.clone();
        altered
            .var_dropped_at
            .retain(|&(l, at)| l != local || at != table.mid_index(dropped));
        assert_eq!(altered.var_dropped_at.len() + 1, facts.var_dropped_at.len());
        h.shared = Shared::default();
        assert!(matches!(
            prove(&m, &altered, &mut h),
            Err(Error::Loan {
                reason: "MIR accesses",
                ..
            })
        ));

        let mut altered = facts.clone();
        let index = valid.issues[&issue].index;
        altered
            .loan_issued_at
            .retain(|&(_, k, _)| k.as_usize() != index);
        assert_eq!(altered.loan_issued_at.len() + 1, facts.loan_issued_at.len());
        h.shared = Shared::default();
        assert!(matches!(
            prove(&m, &altered, &mut h),
            Err(Error::Loan {
                reason: "issue facts",
                ..
            })
        ));

        // The call returns normally. Try ending the temporary
        // with the later drop of the String moved into after.
        let later = m.points[11];
        m.points[8..=11].fill(later);
        assert!(m.points.is_sorted());
        h.shared = Shared::default();
        assert!(matches!(
            prove(&m, facts, &mut h),
            Err(Error::Loan {
                reason: "temporary lifetime",
                ..
            })
        ));
    })
}

#[test]
fn each_mutable_result_edge_must_arrive_at_its_own_instruction() {
    require_reborrows("54/replace_label", "label", true);
}

#[test]
fn index_reborrows_need_both_edges_at_the_right_instruction() {
    require_reborrows("55/first_item", "first", false);
    require_reborrows("55/text_range", "part", false);
}

#[test]
fn the_view_needs_every_edge_and_its_own_saved_operand() {
    require_view("76/item_then_push", "first", 0);
    require_view("76/borrow_the_entry", "lend", 1);
    require_view("76/whole_or_trimmed", "trimmed", 0);
    require_view("76/whole_or_trimmed", "whole", 0);
}

#[cfg(test)]
fn require_view(case: &str, name: &str, slot: usize) {
    use crate::steps::{compiler_test::with_compiler, lowered, replay::runtime::Runtime};
    with_compiler(case, |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).rsplit("::").next() == Some(name))
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let runtime = Runtime::new(tcx, &facts.body).unwrap();
        let mut m = Machine::for_path(tcx, &file, def, &program, &[], &runtime).unwrap();
        let mut h = m.trace().unwrap();
        let original = m.facts.input_facts.as_deref().unwrap();
        let mut proof = prove(&m, original, &mut h).unwrap();
        let k = h.shared.returned.unwrap();
        let call = proof.formals[0].call;
        assert!(proof.returned_view(slot, k, call));
        assert!(!proof.returned_view(slot + 1, k, call));
        assert!(!proof.returned_view(slot, k, call - 1));
        let table = m.facts.location_table.as_ref().unwrap();
        for &local in proof.reborrows.keys() {
            let r = proof.single_reborrow(local).unwrap();
            let here = table.mid_index(*m.path.iter().find(|&&loc| position(loc) == r.at).unwrap());
            let &[base, via, dest] = proof.single_path(local).unwrap() else {
                panic!()
            };
            for expected in [(base, via), (via, dest)] {
                let mut raw = original.clone();
                let n = raw.subset_base.len();
                raw.subset_base
                    .retain(|&(a, b, p)| (a.as_usize(), b.as_usize()) != expected || p != here);
                assert!(raw.subset_base.len() < n);
                h.shared = Shared::default();
                assert!(matches!(
                    prove(&m, &raw, &mut h),
                    Err(Error::Loan {
                        reason: "reborrow constraints",
                        ..
                    })
                ));
            }
        }
        let local = proof.arguments.insert(k, slot + 1).unwrap();
        assert!(!proof.returned_view(slot, k, call));
        proof.arguments.insert(k, local);
        let formal = proof.formals[0].region;
        proof.formals[0].region = proof.promise.unwrap()[1];
        assert!(!proof.returned_view(slot, k, call));
        proof.formals[0].region = formal;
        let base = proof.path_to_change(slot + 1);
        base.swap(0, 1);
        assert!(!proof.returned_view(slot, k, call));
    });
}

#[cfg(test)]
fn require_reborrows(case: &str, name: &str, mutable: bool) {
    use crate::steps::{compiler_test::with_compiler, lowered, replay::runtime::Runtime};
    with_compiler(case, |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).rsplit("::").next() == Some(name))
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let runtime = Runtime::new(tcx, &facts.body).unwrap();
        let mut m = Machine::for_path(tcx, &file, def, &program, &[], &runtime).unwrap();
        let mut h = m.trace().unwrap();
        let original = m.facts.input_facts.as_deref().unwrap();
        let mut proof = prove(&m, original, &mut h).unwrap();
        let loan = h.shared.returned;
        assert_eq!(loan.is_some(), mutable);
        if let Some(loan) = loan {
            assert!(proof.returned_parameter(0, loan));
        }
        assert_eq!(proof.reborrows.len(), 3);
        for &local in proof.reborrows.keys() {
            let &[source, from, to] = proof.single_path(local).unwrap() else {
                panic!()
            };
            for (from, to) in [(source, from), (from, to)] {
                let mut raw = original.clone();
                let edge = raw
                    .subset_base
                    .iter_mut()
                    .find(|(a, b, _)| (a.as_usize(), b.as_usize()) == (from, to))
                    .unwrap();
                let wrong = m
                    .facts
                    .location_table
                    .as_ref()
                    .unwrap()
                    .mid_index(m.path[0]);
                assert_ne!(edge.2, wrong);
                edge.2 = wrong;
                h.shared = Shared::default();
                assert!(matches!(
                    prove(&m, &raw, &mut h),
                    Err(Error::Loan {
                        reason: "reborrow constraints",
                        ..
                    })
                ));
            }
        }
        if let Some(loan) = loan {
            proof.promise = None;
            assert!(!proof.returned_parameter(0, loan));
        }
    });
}

#[test]
fn the_second_installation_needs_an_edge_at_its_own_assignment() {
    use crate::steps::{compiler_test::with_compiler, lowered, replay::runtime::Runtime};
    with_compiler("68/two_calls", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).ends_with("scores"))
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let runtime = Runtime::new(tcx, &facts.body).unwrap();
        let mut m = Machine::for_path(tcx, &file, def, &program, &[], &runtime).unwrap();
        let mut h = m.trace().unwrap();
        let mut raw = m.facts.input_facts.as_deref().unwrap().clone();
        let evidence = prove(&m, &raw, &mut h).unwrap();
        let best = evidence.instructions.named[&3];
        let [first, last] = evidence.flows[&best].as_slice() else {
            panic!()
        };
        let &[from, to] = last.as_slice() else {
            panic!()
        };
        assert_eq!(first[1], to);
        assert_ne!(first[0], from);
        // Move only the date. The same regions are still connected.
        let earlier = raw
            .subset_base
            .iter()
            .find(|(a, b, _)| (a.as_usize(), b.as_usize()) == (first[0], to))
            .unwrap()
            .2;
        let edge = raw
            .subset_base
            .iter_mut()
            .find(|(a, b, _)| (a.as_usize(), b.as_usize()) == (from, to))
            .unwrap();
        assert_ne!(edge.2, earlier);
        edge.2 = earlier;
        h.shared = Shared::default();
        let err = prove(&m, &raw, &mut h)
            .err()
            .expect("accepted the edge at the earlier assignment");
        assert!(
            matches!(
                err,
                Error::Loan {
                    reason: "missing assignment edge",
                    ..
                }
            ),
            "{err:?}"
        );
    });
}

#[test]
fn a_shared_lifetime_does_not_choose_the_mutable_parameter() {
    use crate::steps::{compiler_test::with_compiler, lowered, replay::runtime::Runtime};
    with_compiler("88/higher_score", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).ends_with("bigger"))
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let runtime = Runtime::new(tcx, &facts.body).unwrap();
        assert_eq!(program.normal.len(), 2);
        for path in program.normal.iter() {
            let mut m = Machine::for_path(tcx, &file, def, &program, &path.via, &runtime).unwrap();
            let mut h = m.trace().unwrap();
            let mut raw = m.facts.input_facts.as_deref().unwrap().clone();
            let mut proof = prove(&m, &raw, &mut h).unwrap();
            let slot = path.via[0].arm;
            let issue = h.shared.returned.unwrap();
            assert!(proof.returned_parameter(slot, issue));
            assert!(!proof.returned_parameter(1 - slot, issue));
            assert!(h.shared.ends.is_empty());

            // Change just the local in the first reborrow. The two
            // inputs have the same universal and different local regions.
            let (&dst, _) = proof
                .reborrows
                .iter()
                .find(|(_, rs)| rs.iter().any(|r| r.source == slot + 1))
                .unwrap();
            proof.reborrows.get_mut(&dst).unwrap()[0].source = 2 - slot;
            for s in [0, 1] {
                assert!(!proof.returned_parameter(s, issue));
            }

            // The same local regions are still connected. Only the
            // instruction supplying the result has been changed.
            let &[_, a, b] = proof.single_path(0).unwrap() else {
                panic!()
            };
            let edge = raw
                .subset_base
                .iter_mut()
                .find(|(from, to, _)| (from.as_usize(), to.as_usize()) == (a, b))
                .unwrap();
            let at = m
                .facts
                .location_table
                .as_ref()
                .unwrap()
                .mid_index(m.path[0]);
            assert_ne!(at, edge.2);
            edge.2 = at;
            h.shared = Shared::default();
            assert!(matches!(
                prove(&m, &raw, &mut h),
                Err(Error::Loan {
                    reason: "reborrow constraints",
                    ..
                })
            ));
        }
    });
}

#[test]
fn each_parameter_needs_its_own_return_edge_at_the_copy() {
    use crate::steps::{compiler_test::with_compiler, lowered, replay::runtime::Runtime};
    with_compiler("53/larger_number", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).ends_with("larger"))
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let runtime = Runtime::new(tcx, &facts.body).unwrap();
        assert_eq!(program.normal.len(), 2);
        for path in program.normal.iter() {
            let mut m = Machine::for_path(tcx, &file, def, &program, &path.via, &runtime).unwrap();
            let mut h = m.trace().unwrap();
            let mut raw = m.facts.input_facts.as_deref().unwrap().clone();
            let evidence = prove(&m, &raw, &mut h).unwrap();
            let slot = path.via[0].arm;
            assert_eq!(evidence.copied_regions(slot), Some((1, 1)));
            assert_eq!(evidence.copied_regions(1 - slot), None);
            let &[from, to] = evidence.single_path(0).unwrap() else {
                panic!()
            };
            // The same two regions are still connected, but at
            // the wrong instruction. Leave every other edge intact.
            let edge = raw
                .subset_base
                .iter_mut()
                .find(|(a, b, _)| (a.as_usize(), b.as_usize()) == (from, to))
                .unwrap();
            let loc = m
                .facts
                .location_table
                .as_ref()
                .unwrap()
                .mid_index(m.path[0]);
            assert_ne!(loc, edge.2);
            edge.2 = loc;
            h.shared = Shared::default();
            assert!(matches!(
                prove(&m, &raw, &mut h),
                Err(Error::Loan {
                    reason: "missing return edge",
                    ..
                })
            ));
        }
    });
}

#[test]
fn a_chosen_reference_keeps_each_edge_to_the_call_or_literal() {
    use crate::steps::{compiler_test::with_compiler, lowered, replay::runtime::Runtime};
    with_compiler("75/saved_title", |tcx, file| {
        for (name, arm) in [("preview", 0), ("label", 2)] {
            let def = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d).ends_with(name))
                .unwrap();
            let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
            let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
            let runtime = Runtime::new(tcx, &facts.body).unwrap();
            let path = program.normal.iter().find(|p| p.via[0].arm == arm).unwrap();
            let mut m = Machine::for_path(tcx, &file, def, &program, &path.via, &runtime).unwrap();
            let mut h = m.trace().unwrap();
            let raw = m.facts.input_facts.as_deref().unwrap();
            let mut proof = prove(&m, raw, &mut h).unwrap();
            let (origin, from, to) = proof.returned_regions().unwrap();
            assert_eq!(to, 1);
            assert!(proof.copied_regions(0).is_none());
            if name == "preview" {
                let k = h
                    .events
                    .iter()
                    .find_map(|e| match e.action {
                        Return {
                            input: Input::From(k),
                        } => Some(k),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(origin, Origin::Result(k));
                let call = proof.instances.iter_mut().find(|v| v.call == k).unwrap();
                assert_eq!(call.result.take(), Some(from));
                assert!(proof.returned_regions().is_none());
                proof
                    .instances
                    .iter_mut()
                    .find(|v| v.call == k)
                    .unwrap()
                    .result = Some(from);
            } else {
                assert_eq!(origin, Origin::Literal);
            }
            assert_eq!(proof.returned_regions(), Some((origin, from, to)));
            let helper = proof.single_reborrow(0).unwrap().source;
            let edge = proof.path_to_change(helper).last_mut().unwrap();
            *edge = usize::MAX;
            assert!(proof.returned_regions().is_none());
        }
    });
}

#[test]
fn both_reborrows_need_their_constraints_on_the_chosen_way() {
    use crate::steps::{compiler_test::with_compiler, lowered, replay::runtime::Runtime};
    with_compiler("62/choose_title", |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).ends_with("title"))
            .unwrap();
        let program = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let runtime = Runtime::new(tcx, &facts.body).unwrap();
        for path in program.normal.iter() {
            let mut m = Machine::for_path(tcx, &file, def, &program, &path.via, &runtime).unwrap();
            let mut h = m.trace().unwrap();
            let raw = m.facts.input_facts.as_deref().unwrap();
            let mut proof = prove(&m, raw, &mut h).unwrap();
            let slot = usize::from(path.via[0].arm == 2);
            assert_eq!(proof.copied_regions(slot), Some((2 - slot, 1)));
            assert_eq!(proof.copied_regions(1 - slot), None);
            let helper = proof.single_reborrow(0).unwrap().source;
            assert_eq!(proof.single_reborrow(helper).unwrap().source, slot + 1);
            let table = m.facts.location_table.as_ref().unwrap();
            for dst in [helper, 0] {
                let step = proof.single_reborrow(dst).unwrap();
                let here = table.mid_index(
                    *m.path
                        .iter()
                        .find(|&&loc| position(loc) == step.at)
                        .unwrap(),
                );
                for edge in proof.single_path(dst).unwrap().windows(2) {
                    let mut changed = raw.clone();
                    let mut found = false;
                    for (x, y, p) in &mut changed.subset_base {
                        if *p == here && edge == [x.as_usize(), y.as_usize()] {
                            *p = table.mid_index(m.path[0]);
                            assert_ne!(*p, here);
                            found = true;
                        }
                    }
                    assert!(found);
                    h.shared = Shared::default();
                    assert!(matches!(
                        prove(&m, &changed, &mut h),
                        Err(Error::Loan {
                            reason: "reborrow constraints",
                            ..
                        })
                    ));
                }
            }
            // The name of the helper alone cannot bridge two paths.
            proof.path_to_change(helper)[2] = usize::MAX;
            assert_eq!(proof.copied_regions(slot), None);
        }
    });
}

#[test]
fn a_field_reborrow_needs_the_edge_from_the_selected_parameter() {
    require_field_edge("41/named_fields", "::right", 1, 1);
    require_field_edge("50/title_slice", "::title", 1, 1);
    require_field_edge("57/second_title", "title", 2, 0);
    require_field_edge("57/other_title", "::other_title", 2, 0);
    require_field_edge("57/pair_number", "::number", 1, 1);
    require_field_edge("57/last_flag", "kind", 3, 1);
}

#[cfg(test)]
fn require_field_edge(case: &str, name: &str, parameter: usize, index: usize) {
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler(case, |tcx, file| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).ends_with(name))
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let mut h = m.trace().unwrap();
        let mut facts = m.facts.input_facts.as_deref().unwrap().clone();
        let actual = prove(&m, &facts, &mut h).unwrap();
        let (&dst, field) = actual
            .reborrows
            .iter()
            .map(|(l, rs)| (l, sole(rs).unwrap()))
            .find(|(_, v)| v.field.is_some())
            .unwrap();
        assert_eq!(field.source, parameter);
        assert_eq!(field.field, Some(index));
        assert!(actual.issues.is_empty());
        let path = actual.single_path(dst).unwrap();
        assert_eq!(
            Some(&path[0]),
            actual.single_path(parameter).unwrap().last()
        );
        let at = field.at;
        let table = m.facts.location_table.as_ref().unwrap();
        let loc = m
            .path
            .iter()
            .copied()
            .find(|loc| position(*loc) == at)
            .unwrap();
        let mid = table.mid_index(loc);
        let needed = |a: usize, b: usize| (a, b) == (path[0], path[1]);
        let before = facts.subset_base.len();
        if parameter > 1 {
            // Even two inputs declared with 'a have distinct local regions.
            // Keep the instruction date and take the edge from the first input.
            let other = *actual.single_path(1).unwrap().last().unwrap();
            assert_ne!(other, path[0]);
            let region = facts
                .subset_base
                .iter()
                .map(|(_, b, _)| *b)
                .find(|b| b.as_usize() == other)
                .unwrap();
            let mut changed = false;
            for (a, b, p) in &mut facts.subset_base {
                if needed(a.as_usize(), b.as_usize()) && *p == mid {
                    *a = region;
                    changed = true;
                }
            }
            assert!(changed);
        } else {
            facts
                .subset_base
                .retain(|(a, b, p)| !needed(a.as_usize(), b.as_usize()) || *p != mid);
            assert!(facts.subset_base.len() < before);
        }
        h.shared = Shared::default();
        assert!(matches!(
            prove(&m, &facts, &mut h),
            Err(Error::Loan {
                reason: "reborrow constraints",
                ..
            })
        ));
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
