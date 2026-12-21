//! Negative evidence for snapshot and provenance arguments. A forward
//! may analysis over rustc MIR, independent of the drawing's exposure
//! graph. An address can remain valid over a reassignment. Never clear a
//! bit, even on a StorageDead, and include back and imaginary edges.
use super::*;
use rustc_middle::mir::visit::{PlaceContext, Visitor};

#[derive(Default)]
struct Inputs(BTreeSet<Local>);
impl<'tcx> Visitor<'tcx> for Inputs {
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, _: Location) {
        if cx.is_use() && !(cx.is_place_assignment() && p.as_local().is_some()) {
            self.0.insert(p.local);
        }
    }
}

#[derive(Default)]
struct Step {
    seeds: Vec<Local>,
    write: Option<Local>,
    deps: Inputs,
}

pub(super) fn escaped<'tcx>(tcx: TyCtxt<'tcx>, mir: &Body<'tcx>) -> BTreeSet<Local> {
    let mut cast = false;
    let mut used = Inputs::default();
    for (bb, block) in mir.basic_blocks.iter_enumerated() {
        for (i, s) in block.statements.iter().enumerate() {
            if matches!(&s.kind,StatementKind::Assign(a) if matches!(a.1,Rvalue::Cast(_,_,t) if t.is_raw_ptr()))
            {
                cast = true
            }
            if !matches!(s.kind, StatementKind::FakeRead(..))
                && !matches!(&s.kind,StatementKind::PlaceMention(p) if p.as_local().is_some())
            {
                used.visit_statement(
                    s,
                    Location {
                        block: bb,
                        statement_index: i,
                    },
                );
            }
        }
        used.visit_terminator(block.terminator(), mir.terminator_loc(bb));
    }
    let carrier = |p: Place<'tcx>| {
        p.ty(mir, tcx).ty.walk().any(|a| {
            a.as_type().is_some_and(|t| t.is_ref() || t.is_raw_ptr()) || a.as_region().is_some()
        })
    };
    let mut steps = BTreeMap::new();
    for (bb, block) in mir.basic_blocks.iter_enumerated() {
        let mut effects = vec![];
        for (i, s) in block.statements.iter().enumerate() {
            let StatementKind::Assign(pair) = &s.kind else {
                continue;
            };
            let (dst, r) = &**pair;
            let mut e = Step::default();
            let visible = dst
                .as_local()
                .is_none_or(|l| l == RETURN_PLACE || used.0.contains(&l));
            match r {
                Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) if !p.is_indirect() => {
                    let ty = p.ty(mir, tcx).ty;
                    if (matches!(r, Rvalue::RawPtr(..))
                        || matches!(r, Rvalue::Ref(_, BorrowKind::Mut { .. }, _)) && visible
                        || matches!(r, Rvalue::Ref(_, BorrowKind::Shared, _)) && cast)
                        && (ty.is_ref()
                            || ty.is_raw_ptr()
                            || ty
                                .ty_adt_def()
                                .is_some_and(|d| d.did().is_local() || d.is_enum() && carrier(*p))
                            || (ty.is_array()
                                || matches!(ty.kind(), ty::Tuple(_))
                                || ty.is_closure())
                                && carrier(*p))
                    {
                        e.seeds.push(p.local)
                    }
                }
                Rvalue::Use(op) | Rvalue::Cast(_, op, _) => {
                    if let Some(p) = op.place() {
                        if p.is_indirect()
                            && mir.local_decls[p.local].ty.is_mutable_ptr()
                            && p.ty(mir, tcx).ty.is_ref()
                        {
                            e.seeds.push(dst.local)
                        }
                        if matches!(r, Rvalue::Cast(..))
                            && dst.ty(mir, tcx).ty.is_raw_ptr()
                            && carrier(p)
                        {
                            e.seeds.push(p.local)
                        }
                    }
                }
                _ => (),
            }
            // Addressing inline storage produces a fresh pointer,
            // independent of any exposed pointer inside the object.
            // A reborrow through *p does depend on its stored value.
            if !dst.is_indirect() && !matches!(r,Rvalue::Ref(_,_,p) if !p.is_indirect()) {
                e.write = Some(dst.local);
                e.deps.visit_rvalue(
                    r,
                    Location {
                        block: bb,
                        statement_index: i,
                    },
                );
            }
            effects.push(e)
        }
        if let TerminatorKind::Call {
            destination, args, ..
        } = &block.terminator().kind
        {
            if !destination.is_indirect() && carrier(*destination) {
                let mut e = Step {
                    write: Some(destination.local),
                    ..Default::default()
                };
                for a in args {
                    e.deps.visit_operand(&a.node, mir.terminator_loc(bb))
                }
                effects.push(e)
            }
        }
        steps.insert(bb, effects);
    }
    let mut input: BTreeMap<BasicBlock, BTreeSet<Local>> = BTreeMap::new();
    let mut queue: BTreeSet<_> = steps.keys().copied().collect();
    let mut any = BTreeSet::new();
    while let Some(bb) = queue.pop_first() {
        let mut state = input.entry(bb).or_default().clone();
        for e in &steps[&bb] {
            state.extend(e.seeds.iter().copied());
            if let Some(l) = e.write {
                if !e.deps.0.is_disjoint(&state) {
                    state.insert(l);
                }
            }
        }
        if state.is_empty() {
            continue;
        }
        any.extend(state.iter().copied());
        for to in mir[bb].terminator().successors() {
            let incoming = input.entry(to).or_default();
            let len = incoming.len();
            incoming.extend(&state);
            if len != incoming.len() {
                queue.insert(to);
            }
        }
    }
    any
}
