//! Demand independently reconstructed on the actual analysis MIR.
//! A reaching value tells us which issue a variable holds. A region
//! path and a real use tell us why rustc still requires that issue.
mod activation;
mod calls;
mod format;
mod instance;
pub(in crate::steps) mod pointers;
mod relations;

use super::{Check, Error, Machine, Outline};
use crate::steps::{
    history::{Action::*, *},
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

#[derive(Debug, Default, Serialize)]
pub(in crate::steps) struct Evidence {
    /// Compiler locals, uses and dates retained only for publication.
    #[serde(skip)]
    pub(in crate::steps) instructions: pointers::Instructions,
    /// Each public end in order, including successor transitions.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) ends: Vec<Transition>,
    /// Destination -> actual supplier of an implicit shared reborrow.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    reborrows: BTreeMap<usize, Reborrow>,
    /// Supplier event -> private Deref call. See flows[output]
    /// for the exact input, method and result region numbers.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    slices: BTreeMap<Id, Slice>,
    /// Issue of a borrow of an unnamed String -> its local and lifetime.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    temporaries: BTreeMap<Id, Temporary>,
    /// Public issue -> compiler index and reserve location.
    pub(in crate::steps) issues: BTreeMap<Id, Witness>,
    /// Each borrow of *scratch is a loan in its own right.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    forwarded: BTreeMap<Id, Vec<Witness>>,
    /// Actual loan index -> activating location (not its successor).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    activations: BTreeMap<usize, [usize; 2]>,
    /// Destination local -> path from the supplier region to its region.
    flows: BTreeMap<usize, Vec<usize>>,
    /// Return slot and the universal it must satisfy.
    #[serde(skip_serializing_if = "Option::is_none")]
    promise: Option<[usize; 2]>,
    /// Declared non-reflexive bounds before adding static and body.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    assumptions: Vec<[usize; 2]>,
    /// Actual item arguments, constraints and output at the terminator.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) instances: Vec<instance::Application>,
    /// Formal inputs for all shared arguments, including literals.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) formals: Vec<calls::Formal>,
    /// Public argument -> actual operand local used on the return edge.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(in crate::steps) arguments: BTreeMap<Id, usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(in crate::steps) formatting: Vec<format::Proof>,
}

impl Evidence {
    // A private call with checked operand types, destinations and
    // region edges for each implicit conversion.
    pub(in crate::steps) fn conversions(&self) -> impl Iterator<Item = Id> + '_ {
        self.slices.keys().copied()
    }

    pub(in crate::steps) fn fields(&self) -> impl Iterator<Item = (usize, rustc_span::Span)> + '_ {
        self.reborrows
            .values()
            .filter_map(|r| r.field.map(|index| (index, r.span)))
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
            && self.activations.is_empty()
            && self.forwarded.is_empty()
            && self.flows.is_empty()
            && self.promise.is_none()
            && self.assumptions.is_empty()
            && self.instances.is_empty()
            && self.formals.is_empty()
            && self.formatting.is_empty()
            && self.arguments.is_empty()
            && self.ends.is_empty()
            && self.reborrows.is_empty()
    }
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
    /// Every tracked ancestor in issuance order, including private
    /// reborrows. Origin names the most recent public supplier.
    trail: Vec<usize>,
    receipt: Option<Id>,
    origin: Origin,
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

#[derive(Debug, Serialize)]
struct Slice {
    input: usize,
    output: usize,
    at: [usize; 2],
}

struct Walk<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    slices: &'a BTreeMap<usize, Id>,
    facts: &'a BodyWithBorrowckFacts<'tcx>,
    outline: &'a Outline,
    formats: &'a crate::steps::formatting::instructions::Program,
    packed: Vec<format::Held>,
    path: &'a [Location],
    points: &'a [usize],
    carriers: BTreeMap<Local, Carrier>,
    saved: BTreeMap<Local, Holder>,
    /// First place outside each local's storage on the ordinary path.
    dead: &'a BTreeMap<Local, usize>,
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

fn prove(m: &Machine<'_, '_>, input: &PoloniusInput, h: &mut History) -> Check<Evidence> {
    // A choice may visit a ground function with lifetime bounds.
    // It cannot carry a loan, even on just one of its alternatives.
    let choices = !m.program.switches.is_empty();
    if choices
        && (m.body.local_decls.iter().any(|d| d.ty.is_ref())
            || !m.facts.borrow_set.location_map().is_empty()
            || !m.program.formats.calls.is_empty()
            || !m.slices.is_empty())
    {
        return Err(bad(0, "loan across a choice"));
    }
    let mut walk = Walk {
        tcx: m.tcx,
        slices: &m.slices,
        facts: m.facts,
        outline: &m.outline,
        formats: &m.program.formats,
        packed: vec![],
        path: &m.path,
        points: &m.points,
        carriers: BTreeMap::new(),
        saved: BTreeMap::new(),
        dead: &m.dead,
        issued: BTreeMap::new(),
        evidence: Evidence::default(),
    };
    walk.suppliers(h, input)?;
    if choices {
        // The definition and each application on this visit have
        // been checked. The interval proof needs one continuation.
        return Ok(walk.evidence);
    }
    walk.activations(h)?;
    walk.intervals(m.tcx, h)?;
    walk.losses(h)?;
    walk.questions(m, h)?;
    walk.evidence.instructions = walk.instructions(input, &m.parts)?;
    Ok(walk.evidence)
}

impl<'tcx> Walk<'_, 'tcx> {
    fn events(&self, step: usize) -> std::ops::Range<usize> {
        self.points.partition_point(|&p| p <= step)..self.points.partition_point(|&p| p <= step + 1)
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
        let mut public = self
            .events(i)
            .filter(|&k| matches!(h.events[k].action, Borrow { .. }));
        let Some(k) = public.next() else {
            if self.formats.private.contains_key(&place.local) {
                if !access.direct_shared() {
                    return Err(bad(i, "private array kind"));
                }
            } else if access.through && self.outline.named(place.local).is_none() {
                let c = self
                    .carriers
                    .get(&place.local)
                    .ok_or(bad(i, "temporary supplier"))?;
                let Origin::Issue(operand) = c.origin else {
                    return Err(bad(i, "private root"));
                };
                h.shared
                    .forwarded
                    .entry(operand)
                    .or_default()
                    .push(Forward {
                        kind: access.kind,
                        cut: self.events(i).start,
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
        if h.shared
            .loans
            .insert(
                k,
                Loan {
                    owner: source.slot,
                    receipt,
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
                .filter(|v| {
                    regions.edges.get(v).is_some_and(|s| s.contains(&region))
                        && regions.edges.get(&region).is_some_and(|s| s.contains(v))
                });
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
            self.evidence.flows.insert(l.index(), vec![source, region]);
            self.carriers.insert(
                l,
                Carrier {
                    trail: vec![],
                    receipt: Some(receipt),
                    origin,
                    region,
                    first: 0,
                    last: None,
                },
            );
            h.shared.references.insert(
                receipt,
                Reference {
                    slot,
                    origin,
                    lost: None,
                    conflicts: vec![],
                },
            );
        }

        self.evidence.assumptions = parameters.assumptions;
        let mut edges = calls::Edges::new(input, table.all_points().count());
        let carrier = |dest, i: usize, region, origin| Carrier {
            trail: vec![],
            origin,
            region,
            receipt: None,
            first: i + 1,
            last: uses.get(&dest).map(|&(_, n)| n),
        };
        for (i, &loc) in self.path.iter().enumerate() {
            let point = table.mid_index(loc).as_usize();
            let Some(s) = b[loc.block].statements.get(loc.statement_index) else {
                if let Some(&supplier) = self.slices.get(&i) {
                    let (dest, origin, path) =
                        self.slice(h, &mut edges, &regions, i, point, supplier)?;
                    if !defs.contains(&(dest, point)) {
                        return Err(bad(i, "slice definition"));
                    }
                    let region = self.region(dest, &regions)?;
                    let mut c = carrier(dest, i, region, origin);
                    c.trail = origin
                        .issues(&h.shared.results)
                        .iter()
                        .map(|k| self.evidence.issues[k].index)
                        .collect();
                    self.install(h, i, dest, c, path)?;
                } else if let Some((dest, call, output)) =
                    self.call(tcx, h, &mut edges, i, point)?
                {
                    if !defs.contains(&(dest, point)) {
                        return Err(bad(i, "call definition"));
                    }
                    let region = self.region(dest, &regions)?;
                    let mut c = carrier(dest, i, region, Origin::Result(call));
                    c.trail = h.shared.results[&call]
                        .iter()
                        .map(|k| self.evidence.issues[k].index)
                        .collect();
                    self.install(h, i, dest, c, vec![output, region])?;
                }
                continue;
            };
            let S::Assign(a) = &s.kind else { continue };
            let dest = a.0.local;
            if !b.local_decls[dest].ty.is_ref() || self.formats.private.contains_key(&dest) {
                continue;
            }
            if !defs.contains(&(dest, point)) || !a.0.projection.is_empty() {
                return Err(bad(i, "definition"));
            }
            let region = self.region(dest, &regions)?;
            let mut base = None;
            let mut trail = Vec::new();
            let (origin, from) = match &a.1 {
                Rvalue::Ref(r, kind, p) if !p.projection.is_empty() => {
                    let field = match p.projection.as_ref() {
                        [mir::ProjectionElem::Deref] => None,
                        [mir::ProjectionElem::Deref, mir::ProjectionElem::Field(index, _)]
                            if p.local.index() == 1 && *kind == mir::BorrowKind::Shared =>
                        {
                            Some(index.index())
                        }
                        _ => return Err(bad(i, "reborrow projection")),
                    };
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
                            field,
                            span: s.source_info.span,
                            at: position(loc),
                        },
                    );
                    trail.clone_from(&source.trail);
                    base = Some(source.region);
                    let parent = source.origin;
                    let ty::Ref(_, _, mutability) = *b.local_decls[p.local].ty.kind() else {
                        return Err(bad(i, "reborrow base"));
                    };
                    if field.is_some()
                        && (mutability.is_mut()
                            || parent != Origin::Parameter(0)
                            || !trail.is_empty())
                    {
                        return Err(bad(i, "field receiver"));
                    }
                    if mutability.is_mut() {
                        let (index, region, public) = self.reserve(h, i, &issues)?;
                        if region != via
                            || public.is_some() != self.outline.named(p.local).is_some()
                        {
                            return Err(bad(i, "reborrow identity"));
                        }
                        trail.push(index);
                        (public.map_or(parent, Origin::Issue), via)
                    } else {
                        if map.contains_key(&loc) || *kind != mir::BorrowKind::Shared {
                            return Err(bad(i, "ignored reborrow"));
                        }
                        (parent, via)
                    }
                }
                Rvalue::Ref(..) => {
                    let (index, region, Some(k)) = self.reserve(h, i, &issues)? else {
                        return Err(bad(i, "missing public issue"));
                    };
                    trail.push(index);
                    (Origin::Issue(k), region)
                }
                Rvalue::Use(Operand::Constant(c)) => (Origin::Literal, literal(c, i)?),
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
                    trail.clone_from(&source.trail);
                    (source.origin, source.region)
                }
                _ => return Err(bad(i, "unsupported supplier")),
            };
            let mut path = regions
                .path(from, region)
                .ok_or(bad(i, "unconnected regions"))?;
            if let Some(r) = base {
                path.insert(0, r);
            }
            let mut c = carrier(dest, i, region, origin);
            c.trail = trail;
            self.install(h, i, dest, c, path)?;
        }
        let hidden = self.formatting(tcx, h, input, &regions, &issues)?;
        let forwarded: usize = self.evidence.forwarded.values().map(Vec::len).sum();
        if self.evidence.slices.len() != self.slices.len()
            || map.len() != self.issued.len() + hidden + forwarded
            || issues.len() != map.len()
            || self.evidence.issues.len() != self.issued.len()
            || h.shared.loans.len() != self.issued.len()
        {
            return Err(bad(0, "issue inventory"));
        }
        relations::origins(self, input, &regions, &h.shared.results)?;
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

    fn slice(
        &mut self,
        h: &mut History,
        edges: &mut calls::Edges,
        regions: &Regions,
        i: usize,
        mid: usize,
        supplier: Id,
    ) -> Check<(Local, Origin, Vec<usize>)> {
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
        let source = self.carriers.get(&p.local).ok_or(bad(i, "slice input"))?;
        if self.outline.named(p.local).is_some()
            || self.outline.named(destination.local).is_some()
            || !p.projection.is_empty()
            || !destination.projection.is_empty()
            || source.last != Some(i)
            || self.points[supplier] > source.first
            || !self.events(i).is_empty()
            || !h.shared.slices.insert(supplier)
        {
            return Err(bad(i, "unexpected slice transfer"));
        }
        let origin = match h.events[supplier].action {
            Borrow { .. } => Origin::Issue(supplier),
            Call { .. } => Origin::Result(supplier),
            Read {
                receipt,
                mode: Mode::Copy,
                ..
            } => h.shared.references[&receipt].origin,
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
    ) -> Check<()> {
        let origin = carrier.origin;
        let receipt = if let Some(slot) = self.outline.named(dest) {
            let id = self
                .events(i)
                .find(|&k| matches!(h.events[k].action,Write{target,..} if target.slot==slot))
                .ok_or(bad(i, "named definition"))?;
            h.shared.references.insert(
                id,
                Reference {
                    slot,
                    origin,
                    lost: None,
                    conflicts: vec![],
                },
            );
            Some(id)
        } else {
            None
        };
        self.evidence.flows.insert(dest.index(), path);
        carrier.receipt = receipt;
        if self.carriers.insert(dest, carrier).is_some() {
            return Err(bad(i, "second value"));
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
        let mut previous: Option<(usize, BTreeSet<Id>)> = None;
        let mut ended = BTreeSet::new();
        for (i, &loc) in self.path.iter().enumerate() {
            // Liveness comes from actual uses, including inspections
            // and saved operands. Compare it to the COMPLETE loan set
            // after early kills, even where no mark will be drawn.
            let mut demand = BTreeSet::new();
            for c in self.carriers.values().filter(|c| c.live(i)) {
                demand.extend(c.trail.iter().copied());
            }
            demand.extend(
                self.packed
                    .iter()
                    .filter(|p| p.start < i && i <= p.until)
                    .map(|p| p.index),
            );
            cursor.seek_before_primary_effect(loc);
            let read = |loan: rustc_borrowck::consumers::BorrowIndex| loan.as_usize();
            let before: BTreeSet<_> = cursor.get().iter().map(read).collect();
            if before != demand {
                return Err(bad(i, "live carriers and loans"));
            }
            if let Some((index, _, _)) = self.facts.borrow_set.location_map().get_full(&loc) {
                demand.insert(index);
            }
            cursor.seek_after_primary_effect(loc);
            let after: BTreeSet<_> = cursor.get().iter().map(read).collect();
            if after != demand {
                return Err(bad(i, "generation or write"));
            }
            // Both comparisons include the array loan. Only now can
            // we restrict the transitions to student-visible issues.
            let visible = |set: BTreeSet<usize>| {
                set.into_iter()
                    .filter_map(|index| self.issued.get(&index).copied())
                    .collect::<BTreeSet<_>>()
            };
            let before = visible(before);
            let after = visible(after);
            // In this fragment only the reserve generates a loan and
            // no primary write may kill a live one. Record departures
            // across each transition before looking at an owner.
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
                        return h
                            .shared
                            .arguments
                            .iter()
                            .rev()
                            .find(|(_, w)| w.call == call && w.issues.contains(&issue))
                            .map(|(&operand, _)| LoanEnd {
                                issue,
                                after,
                                by: Holder::Argument { operand, call },
                            })
                    }
                    Write { target, .. } => (target.slot, after),
                    Read {
                        source, receipt, ..
                    } => (source.slot, receipt),
                    Inspect { slot, receipt } => (slot, receipt),
                    _ => return None,
                };
                let r = h.shared.references.get(&receipt)?;
                (r.slot == slot && r.origin.issues(&h.shared.results).contains(&issue)).then_some(
                    LoanEnd {
                        issue,
                        after,
                        by: Holder::Named { slot, receipt },
                    },
                )
            })
            .ok_or(bad(i, "no carrier at last point"))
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
        for value in h.shared.references.values_mut() {
            let slot = value.slot;
            let mut first = None;
            for &k in value.origin.issues(&h.shared.results) {
                let owner = h.shared.loans[&k].owner;
                let a = &vars[owner];
                let mut loss = None;
                for j in k + 1..closed[slot].min(closed[owner]) {
                    match h.events[j].action {
                        Borrow { source, .. } if source.slot == owner => {
                            let reserve = self.path[self.points[j] - 1];
                            let data = self
                                .facts
                                .borrow_set
                                .location_map()
                                .get(&reserve)
                                .ok_or(bad(j, "missing later issue"))?;
                            if matches!(
                                data.kind(),
                                mir::BorrowKind::Mut {
                                    kind: mir::MutBorrowKind::Default
                                }
                            ) {
                                loss = Some(Loss::Borrow(j));
                                break;
                            }
                        }
                        Call { .. } => {
                            let loc = self.path[self.points[j] - 1];
                            let set = &self.facts.borrow_set;
                            if set.activation_map().get(&loc).is_some_and(|activated| {
                                activated
                                    .iter()
                                    .any(|&l| set[l].borrowed_place().local == a.local)
                            }) {
                                loss = Some(Loss::Activation(j));
                                break;
                            }
                        }
                        Read {
                            source,
                            mode: Mode::Move,
                            ..
                        } if source.slot == owner => {
                            loss = Some(Loss::Move(j));
                            break;
                        }
                        Drop {
                            value: old,
                            cause: Cause::Replace(s),
                        } if s == owner => {
                            let at = self.points[j] - 1;
                            let loc = self.path[at];
                            let block = &self.facts.body[loc.block];
                            if old != h.shared.loans[&k].receipt
                                || loc.statement_index != block.statements.len()
                                || !matches!(block.terminator().kind,
                                mir::TerminatorKind::Drop {place,replace: true, ..}
                                if place.as_local() == Some(a.local))
                            {
                                return Err(bad(at, "missing first conflict at replacing drop"));
                            }
                            loss = Some(Loss::Replace(j));
                            break;
                        }
                        Write { target, .. } if target.slot == owner => {
                            if a.kind.needs_drop() {
                                return Err(bad(j, "write without replacing live value"));
                            }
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
                if let Some(cause) = loss {
                    value.conflicts.push((k, cause));
                    // Compare by the instruction that spoils this use.
                    // Several storage ends can share a written brace.
                    let at = match cause {
                        Loss::Move(j)
                        | Loss::Replace(j)
                        | Loss::Borrow(j)
                        | Loss::Activation(j) => self.points[j],
                        Loss::Close(_) => self.dead[&a.local],
                    };
                    if first.is_none_or(|(old, _)| at < old) {
                        first = Some((at, cause));
                    }
                }
            }
            value.lost = first.map(|(_, loss)| loss);
        }
        Ok(())
    }

    fn questions(&self, m: &Machine<'_, '_>, h: &mut History) -> Check<()> {
        for g in &mut h.gaps {
            let bracket = m.bracket(g, &h.events, &h.turns)?;
            let (mut lo, hi) = (bracket.first, bracket.last);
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
                let issues = c.origin.issues(&h.shared.results);
                if issues.is_empty() {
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
                for &issue in issues {
                    let owner = h.shared.loans[&issue].owner;
                    holders.entry(owner).or_default().push(Demand { issue, by });
                }
            }
            for (&slot, a) in g.active.iter().zip(&mut g.slots) {
                if let Some(mut list) = holders.remove(&slot) {
                    list.sort_by_key(|item| (item.by, item.issue));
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
                    if let Some(lost) = h.shared.references.get(&id).and_then(|r| r.lost) {
                        let past = match lost {
                            Loss::Move(k)
                            | Loss::Replace(k)
                            | Loss::Borrow(k)
                            | Loss::Activation(k) => self.points[k] <= lo,
                            Loss::Close(s) => self.dead[&self.outline.vars[s].local] <= lo,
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
                    "{name} edit {i}"
                );
            }
        }
    });
}

#[test]
fn taking_a_slice_needs_both_edges_at_the_implicit_call() {
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};
    with_compiler("34/coerced_inputs", |tcx| {
        let file = File::select(tcx, None).unwrap();
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "compare")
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
            .map(|a| &proof.flows[&a.output])
            .collect();
        assert_eq!(paths.len(), 2);
        assert_ne!(paths[0][1], paths[1][1]);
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
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};

    with_compiler("42/duplicate", |tcx| {
        let file = File::select(tcx, None).unwrap();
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
fn a_field_reborrow_needs_the_edge_from_the_shared_receiver() {
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};
    with_compiler("41/named_fields", |tcx| {
        let file = File::select(tcx, None).unwrap();
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d).ends_with("::right"))
            .unwrap();
        let chain = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
        let mut m = Machine::from_compiler(tcx, &file, def, &chain).unwrap();
        let mut h = m.trace().unwrap();
        let mut facts = m.facts.input_facts.as_deref().unwrap().clone();
        let actual = prove(&m, &facts, &mut h).unwrap();
        let (&dst, field) = actual
            .reborrows
            .iter()
            .find(|(_, v)| v.field.is_some())
            .unwrap();
        assert_eq!(field.source, 1);
        assert_eq!(field.field, Some(1));
        assert!(actual.issues.is_empty());
        let path = &actual.flows[&dst];
        let at = field.at;
        let table = m.facts.location_table.as_ref().unwrap();
        let loc = m
            .path
            .iter()
            .copied()
            .find(|loc| position(*loc) == at)
            .unwrap();
        let mid = table.mid_index(loc);
        let before = facts.subset_base.len();
        facts
            .subset_base
            .retain(|(a, b, p)| (a.as_usize(), b.as_usize()) != (path[0], path[1]) || *p != mid);
        assert!(facts.subset_base.len() < before);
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
    use crate::steps::{compiler_test::with_compiler, file::File, lowered};
    with_compiler("11/holders", |tcx| {
        let file = File::select(tcx, None).unwrap();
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
