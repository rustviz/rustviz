//! Stated transfers. Keep the displayed endpoints separate from the MIR
//! operands used to check them. In particular an aggregate containing a
//! reference isn't itself a reference argument.
use super::{
    stated::{Registry, Request, Template},
    *,
};
use rustc_middle::{mir::*, ty::TyCtxt};
use serde::Serialize;
use std::collections::BTreeMap;

pub type Point = [usize; 2];
pub fn point(at: Location) -> Point {
    [at.block.index(), at.statement_index]
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum P {
    #[serde(skip)]
    SourceMove(TransferId),
    UnusableAfterCall,
    Moved {
        from: PlaceId,
        to: Option<usize>,
        part: bool,
        callee: Option<Point>,
    },
    Copied {
        from: PlaceId,
        to: Option<usize>,
        callee: Option<Point>,
    },
    PassedByRef {
        mutable: bool,
        callee: Point,
        arg: Option<usize>,
    },
    ReturnedRef {
        lender: usize,
    },
    IteratorInput {
        call: Point,
    },
    Returned {
        producer: Option<Point>,
        to: usize,
    },
    StoredInto {
        from: PlaceId,
        place: PlaceId,
        copy: bool,
    },
    WrittenThrough {
        place: usize,
        through: Option<usize>,
        indexed: bool,
    },
    Captured {
        by: Point,
        mutable: bool,
        call: Option<Point>,
    },
    Called {
        callee: Point,
    },
}
impl P {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Moved { .. } => "flow.moved",
            Self::Copied { .. } => "flow.copied",
            Self::PassedByRef { .. } => "flow.passed",
            Self::IteratorInput { .. } => "flow.iterator",
            Self::ReturnedRef { .. } => "flow.return_ref",
            Self::Returned { .. } => "flow.returned",
            Self::StoredInto { .. } => "flow.stored",
            Self::WrittenThrough { .. } => "flow.write",
            Self::Captured { .. } => "flow.capture",
            Self::Called { .. } => "flow.called",
            _ => unreachable!(),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq, Debug)]
enum Kind {
    Move,
    Copy,
    Shared,
    Mutable,
}
#[derive(Default)]
pub(super) struct Event {
    inputs: Vec<(usize, PlaceId, Kind, Option<bool>)>,
    dest: Option<PlaceId>,
    variant: Option<String>,
    aggregate: Option<Vec<EndProjection>>,
    call: bool,
    arity: usize,
    receives_closure: bool,
    closure: bool,
    projected: bool,
}
pub(super) type Operands = BTreeMap<Location, Event>;
pub(super) fn freeze<'tcx>(tcx: TyCtxt<'tcx>, b: &Body<'tcx>) -> Operands {
    let mut map = BTreeMap::new();
    let input = |e: &mut Event, i, op: &Operand<'tcx>| {
        if let Some(p) = op.place() {
            let ty = p.ty(b, tcx).ty;
            let k = if matches!(op, Operand::Copy(_)) {
                Kind::Copy
            } else {
                Kind::Move
            };
            e.inputs
                .push((i, PlaceId::new(tcx, p), k, ty.is_ref().then(|| ty.is_mutable_ptr())));
        }
    };
    for (block, data) in b.basic_blocks.iter_enumerated() {
        for (statement_index, s) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &s.kind else { continue };
            let mut e = Event {
                dest: Some(PlaceId::new(tcx, a.0)),
                projected: !a.0.projection.is_empty(),
                ..Default::default()
            };
            match &a.1 {
                Rvalue::Use(op) => input(&mut e, 0, op),
                Rvalue::Ref(_, k, p) => e.inputs.push((
                    0,
                    PlaceId::new(tcx, *p),
                    if matches!(k, BorrowKind::Mut { .. }) {
                        Kind::Mutable
                    } else {
                        Kind::Shared
                    },
                    None,
                )),
                Rvalue::Aggregate(kind, ops) => {
                    e.closure = matches!(**kind, AggregateKind::Closure(..));
                    e.aggregate = Some(match **kind {
                        AggregateKind::Adt(id, v, ..) if tcx.adt_def(id).is_enum() => {
                            e.variant = Some(tcx.adt_def(id).variant(v).name.to_string());
                            vec![EndProjection::Downcast(v.index())]
                        }
                        _ => vec![],
                    });
                    for (i, op) in ops.iter().enumerate() {
                        input(&mut e, i, op)
                    }
                }
                Rvalue::BinaryOp(_, ops) => {
                    input(&mut e, 0, &ops.0);
                    input(&mut e, 1, &ops.1);
                }
                _ => (),
            }
            map.insert(Location { block, statement_index }, e);
        }
        if let TerminatorKind::Call { args, destination, .. } = &data.terminator().kind {
            let mut e = Event {
                call: true,
                arity: args.len(),
                receives_closure: args
                    .iter()
                    .any(|a| matches!(a.node.ty(b, tcx).kind(), rustc_middle::ty::Closure(..))),
                dest: Some(PlaceId::new(tcx, *destination)),
                ..Default::default()
            };
            for (i, a) in args.iter().enumerate() {
                input(&mut e, i, &a.node)
            }
            map.insert(b.terminator_loc(block), e);
        }
    }
    map
}

impl Registry {
    pub(crate) fn flow(
        &self,
        m: &BodyModel,
        p: P,
        local: Local,
        marks: impl IntoIterator<Item = Location>,
        slot: String,
        leg: &Leg,
    ) -> String {
        let mut flows = self.flows.borrow_mut();
        let i = flows.len();
        flows.push(p);
        let marks = marks
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(MarkRef::Operand)
            .collect();
        self.record(
            m,
            Request {
                template: Template::Flow(i),
                local,
                marks,
                source_use: None,
                segment: None,
                leg: leg.clone(),
                slot,
                qualifier: Some(String::new()),
            },
        )
    }
    pub(crate) fn single_argument(&self, call: Location) -> Option<usize> {
        (self.transfers.get(&call)?.arity == 1).then_some(0)
    }
    pub(crate) fn stores(&self, l: Local) -> impl Iterator<Item = Location> + '_ {
        self.transfers.iter().filter_map(move |(&at, e)| {
            e.dest
                .as_ref()
                .is_some_and(|p| p.local == l && p.projection.is_empty())
                .then_some(at)
        })
    }
    /// A single direct aggregate store. Component numbering includes
    /// literal arguments, which have no corresponding place.
    pub(crate) fn component(
        &self,
        at: Location,
        base: &PlaceId,
        parts: &[crate::facts::value_flow::ReturnPart],
    ) -> Option<PlaceId> {
        use crate::facts::value_flow::ReturnPart::*;
        let mut place = base.clone();
        if !place.projection.is_empty() || parts.is_empty() {
            return Some(place);
        }
        let [part] = parts else { return None };
        let event = self.transfers.get(&at)?;
        let field = match part {
            Field(i, ..) | Array(i) | Tuple(i) => *i,
            Variant(name, i, _) => {
                if event.variant.as_ref() != Some(name) {
                    return None;
                }
                place.projection.extend_from_slice(event.aggregate.as_ref()?);
                *i
            }
        };
        place.projection.push(EndProjection::Field(field));
        Some(place)
    }
    pub(crate) fn closure_at(&self, issue: Location) -> Option<Location> {
        let tmp = self.transfers.get(&issue)?.dest.as_ref()?;
        let mut defs = self
            .transfers
            .iter()
            .filter(|(_, e)| e.closure && e.inputs.iter().any(|(_, p, ..)| p == tmp));
        let at = *defs.next()?.0;
        defs.next().is_none().then_some(at)
    }
    // fam-2b supplies one typed trace. fam-2a solves it over the final
    // domain, never combining support buckets from separate observations.
    pub(super) fn transfer_provenance(&self, q: &Request, i: usize) -> Option<Trace<'_>> {
        let p = self.flows.borrow().get(i)?.clone();
        let local = match p {
            P::ReturnedRef { lender } => Local::from_usize(lender),
            _ => q.local,
        };
        Some(Trace {
            events: &self.transfers,
            local,
            p,
        })
    }
    pub(super) fn transfer_support(&self, f: &BodyFacts, d: &Domain, t: Trace<'_>) -> Option<Support> {
        Some(solve(f, d, &t, Budget::default()))
    }
}

pub(super) struct Trace<'a> {
    events: &'a Operands,
    local: Local,
    p: P,
}
impl Monitor for Trace<'_> {
    // A source can reach several temporaries and individual fields.
    type S = BTreeSet<PlaceId>;
    fn init(&self) -> Self::S {
        BTreeSet::new()
    }
    fn needs_via(&self, _: &Self::S) -> bool {
        false
    }
    fn at_end(&self, _: &Self::S) -> bool {
        false
    }
    fn observes_interruption(&self) -> bool {
        !matches!(self.p, P::Called { .. })
    }
    fn step(&self, cut: Cut, _: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S> {
        let Cut::At(at) = cut else {
            return Step::Continue(s.clone());
        };
        let Some(e) = self.events.get(&at) else {
            return Step::Continue(s.clone());
        };
        if let P::Called { callee } = self.p {
            return if ph != Phase::Before && e.call && point(at) == callee {
                Step::Yes
            } else {
                Step::Continue(s.clone())
            };
        }
        let mut next = s.clone();
        if let Some(d) = &e.dest {
            next.retain(|p| !d.contains(p));
        }
        let mut hit = false;
        let dest = e.dest.as_ref().unwrap();
        if let P::Returned {
            producer: Some(loc), ..
        } = self.p
        {
            if point(at) == loc && e.call {
                next.insert(dest.clone());
            }
        }
        for (i, src, k, reference) in &e.inputs {
            let root = src.local == self.local;
            let carried = s.contains(src);
            let mut target = dest.clone();
            if let Some(base) = &e.aggregate {
                target.projection.extend_from_slice(base);
                target.projection.push(EndProjection::Field(*i));
            }
            let direct = match &self.p {
                P::Moved { from, .. } => src == from && *k == Kind::Move,
                P::Copied { from, .. } => src == from && *k == Kind::Copy,
                P::StoredInto { from, copy, .. } => src == from && *k == if *copy { Kind::Copy } else { Kind::Move },
                P::ReturnedRef { .. } | P::PassedByRef { .. } | P::Captured { .. } | P::WrittenThrough { .. } => root,
                P::Returned { producer, .. } => producer.is_none() && root,
                P::IteratorInput { .. } => root && *k == Kind::Move,
                P::Called { .. } => root,
                _ => false,
            };
            let reaches = direct || carried;
            let reference_flow = matches!(
                self.p,
                P::ReturnedRef { .. } | P::PassedByRef { .. } | P::Captured { .. } | P::WrittenThrough { .. }
            );
            let indirect = reference_flow
                && src.projection.first() == Some(&EndProjection::Deref)
                && s.contains(&PlaceId::local(src.local));
            if (reaches || indirect)
                && !e.call
                && (e.inputs.len() == 1 || e.aggregate.is_some())
                && (reference_flow || matches!(k, Kind::Move | Kind::Copy))
            {
                next.insert(target.clone());
            }
            if *k == Kind::Move {
                next.retain(|p| !src.contains(p) || dest.contains(p));
            }
            if *k == Kind::Move || *k == Kind::Copy {
                for p in s.iter().filter(|p| src.contains(p) && p != &src) {
                    let mut carried = target.clone();
                    carried
                        .projection
                        .extend_from_slice(&p.projection[src.projection.len()..]);
                    if !e.call && carried.projection.len() <= 16 {
                        next.insert(carried);
                    }
                }
            }
            hit |= match &self.p {
                P::Moved { to, callee, .. } | P::Copied { to, callee, .. } => {
                    reaches
                        && to.is_none_or(|l| l == dest.local.index())
                        && callee.is_none_or(|c| e.call && c == point(at))
                }
                P::IteratorInput { call } => e.call && point(at) == *call && reaches,
                P::PassedByRef { mutable, callee, arg } => {
                    e.call
                        && *callee == point(at)
                        && reaches
                        && arg.is_none_or(|a| a == *i)
                        && reference == &Some(*mutable)
                }
                P::StoredInto { place, .. } => reaches && target == *place,
                P::Captured { by, mutable, call } => {
                    *by == point(at)
                        && e.closure
                        && reaches
                        && reference == &Some(*mutable)
                        && call.is_some_and(|c| {
                            self.events
                                .iter()
                                .any(|(loc, ev)| point(*loc) == c && ev.receives_closure)
                        })
                }
                _ => false,
            };
        }
        if let P::StoredInto { place, .. } = &self.p {
            hit |= dest.contains(place) && next.contains(place);
        }
        hit |= match self.p {
            P::ReturnedRef { .. } => dest.local == RETURN_PLACE && next.contains(dest),
            P::Returned { to, .. } => dest.local.index() == to && !e.projected && next.contains(dest),
            P::Called { callee } => e.call && point(at) == callee,
            P::WrittenThrough { through, .. } => {
                e.projected
                    && through.is_none_or(|l| {
                        dest.local.index() == l && dest.projection.first() == Some(&EndProjection::Deref)
                    })
                    && (dest.local == self.local || s.contains(&PlaceId::local(dest.local)))
            }
            _ => false,
        };
        if ph == Phase::Inside {
            if hit {
                Step::Yes
            } else {
                Step::No
            }
        } else {
            Step::Continue(next)
        }
    }
}
