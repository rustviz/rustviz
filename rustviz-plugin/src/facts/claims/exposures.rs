//! Where a reference local's address can be written through another one.
//! A negative test only. Shared by the two rustc invocations. Never use
//! absence of an exposure as evidence of the identity of a loan.

mod identity;
use rustc_middle::{
    mir::{visit::*, *},
    ty::TyCtxt,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Exposures {
    pub(crate) identity: identity::Identity,
    pub(crate) at: BTreeMap<Local, BTreeSet<Location>>,
    /// Issues used as the RHS of a reference store through a raw
    /// pointer or multiple dereferences. The pointer is not the holder.
    pub(crate) indirect: BTreeMap<Location, Local>,
}

// Ignore a fresh &mut temporary only if no executable operand ever uses
// its value, even indirectly. Neither a ForLet fake read nor a plain
// PlaceMention (let _ = &mut slot) can carry that pointer anywhere.
// PlaceMention still counts as a use in the loan liveness analysis.
#[derive(Default)]
struct Uses(BTreeSet<Local>);
impl<'tcx> Visitor<'tcx> for Uses {
    fn visit_statement(&mut self, s: &Statement<'tcx>, at: Location) {
        if !matches!(s.kind, StatementKind::FakeRead(..))
            && !matches!(&s.kind, StatementKind::PlaceMention(p) if p.as_local().is_some())
        {
            self.super_statement(s, at);
        }
    }
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, _: Location) {
        if cx.is_use() && !(cx.is_place_assignment() && p.as_local().is_some()) {
            self.0.insert(p.local);
        }
    }
}

impl Exposures {
    pub(crate) fn collect<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Self {
        let mut uses = Uses::default();
        uses.visit_body(body);
        let mut out = Self::default();
        let mut todo = vec![];
        let mut edges = BTreeMap::<Local, Vec<(Local, Location)>>::new();
        // Exposure of any inline field invalidates the whole container.
        // Borrowing *r alone needn't expose the reference slot r.
        let carries = |p: Place<'tcx>| {
            p.ty(body, tcx).ty.walk().any(|a| {
                a.as_region().is_some() || a.as_type().is_some_and(|t| t.is_ref() || t.is_raw_ptr())
            })
        };
        // Only an address of storage can change the reference in that
        // storage. In particular &mut *p does not let us overwrite p.
        // An opaque iterator's lifetime is not a reference field.
        let slot = |p: Place<'tcx>| {
            let ty = p.ty(body, tcx).ty;
            !p.is_indirect()
                && (ty.is_ref()
                    || ty.is_raw_ptr()
                    || ty
                        .ty_adt_def()
                        .is_some_and(|adt| adt.did().is_local() || adt.is_enum() && carries(p))
                    || (matches!(ty.kind(), rustc_middle::ty::Tuple(_))
                        || ty.is_array()
                        || ty.is_closure())
                        && carries(p))
        };
        // A cast via a shared temporary can also expose an address.
        // Without tracking pointer provenance, include every shared
        // address of a slot in such a body.
        let raw_cast = body.basic_blocks.iter().any(|bb| bb.statements.iter().any(|s|
            matches!(&s.kind, StatementKind::Assign(a) if matches!(a.1, Rvalue::Cast(_, _, ty) if ty.is_raw_ptr()))));
        for (bb, block) in body.basic_blocks.iter_enumerated() {
            // Follow the right-hand side backwards, through compiler
            // copies and reborrows, only as far as this basic block.
            let mut sources = BTreeMap::<Local, Vec<Location>>::new();
            let mut transfer = |at: Location, dst: Place<'tcx>, src: Place<'tcx>| {
                if !dst.is_indirect() {
                    edges.entry(src.local).or_default().push((dst.local, at));
                }
            };
            for (statement_index, s) in block.statements.iter().enumerate() {
                let at = Location {
                    block: bb,
                    statement_index,
                };
                let StatementKind::Assign(a) = &s.kind else {
                    continue;
                };
                let dst = a.0;
                let mut origins = match &a.1 {
                    Rvalue::Ref(_, _, p) if p.is_indirect() => {
                        sources.get(&p.local).cloned().unwrap_or_default()
                    }
                    Rvalue::Use(op) | Rvalue::Cast(_, op, _) => op
                        .place()
                        .and_then(|p| sources.get(&p.local))
                        .cloned()
                        .unwrap_or_default(),
                    _ => vec![],
                };
                if matches!(a.1, Rvalue::Ref(..)) {
                    origins.push(at)
                }
                if let Some(l) = dst.as_local() {
                    sources.insert(l, origins);
                } else if dst.is_indirect()
                    && dst.ty(body, tcx).ty.is_ref()
                    && (body.local_decls[dst.local].ty.is_raw_ptr()
                        || dst
                            .projection
                            .iter()
                            .filter(|p| matches!(p, ProjectionElem::Deref))
                            .count()
                            > 1)
                {
                    for origin in origins {
                        out.indirect.insert(origin, dst.local);
                    }
                }
                match &a.1 {
                    Rvalue::Ref(_, BorrowKind::Mut { .. }, p) => {
                        if slot(*p)
                            && (dst.as_local().is_none()
                                || dst.local == RETURN_PLACE
                                || uses.0.contains(&dst.local))
                        {
                            todo.push((p.local, at));
                        }
                        if p.is_indirect() {
                            transfer(at, dst, *p);
                        }
                    }
                    Rvalue::RawPtr(_, p) => {
                        if slot(*p) {
                            todo.push((p.local, at));
                        }
                    }
                    Rvalue::Ref(_, _, p) if p.is_indirect() => transfer(at, dst, *p),
                    Rvalue::Ref(_, BorrowKind::Shared, p) if raw_cast && slot(*p) => {
                        todo.push((p.local, at))
                    }
                    Rvalue::Use(op) | Rvalue::Cast(_, op, _) => {
                        if let Some(p) = op.place() {
                            if p.is_indirect()
                                && p.ty(body, tcx).ty.is_ref()
                                && body.local_decls[p.local].ty.is_mutable_ptr()
                            {
                                todo.push((dst.local, at));
                            }
                            if matches!(a.1, Rvalue::Cast(..))
                                && dst.ty(body, tcx).ty.is_raw_ptr()
                                && carries(p)
                            {
                                todo.push((p.local, at));
                            }
                            transfer(at, dst, p);
                        }
                    }
                    Rvalue::Aggregate(_, ops) => {
                        for op in ops {
                            if let Some(p) = op.place() {
                                transfer(at, dst, p);
                            }
                        }
                    }
                    _ => (),
                }
            }
            if let TerminatorKind::Call {
                args, destination, ..
            } = &block.terminator().kind
            {
                let at = body.terminator_loc(bb);
                if carries(*destination) {
                    for arg in args {
                        if let Some(p) = arg.node.place() {
                            transfer(at, *destination, p);
                        }
                    }
                }
            }
        }
        // An exposure after a copy cannot affect the earlier snapshot.
        // Include back edges, and deliberately do not kill on overwrite:
        // a raw address can outlive a direct reassignment.
        while let Some((local, at)) = todo.pop() {
            if !out.at.entry(local).or_default().insert(at) {
                continue;
            }
            let Some(next) = edges.get(&local) else {
                continue;
            };
            let mut seen = BTreeSet::new();
            let mut blocks: Vec<_> = crate::facts::graph::borrow_edges(body[at.block].terminator()).collect();
            while let Some(bb) = blocks.pop() {
                if seen.insert(bb) {
                    blocks.extend(crate::facts::graph::borrow_edges(body[bb].terminator()));
                }
            }
            for &(dst, read) in next {
                if read.block == at.block && read >= at || seen.contains(&read.block) {
                    todo.push((dst, read));
                }
            }
        }
        out.identity = identity::Identity::collect(tcx, body, &out);
        out
    }
}
