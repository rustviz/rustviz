//! Keep argument identity separate from the regions in a function signature.
use super::*;
use crate::facts::{
    call_relationships::{self, Projection, ReturnSource},
    direct_holders,
    draw_model::release_ends::stored_once,
};
use rustc_span::sym;

#[derive(Default)]
pub(crate) struct References {
    // A read of the result field doesn't use this argument's loan.
    pub other_input: BTreeSet<(PlaceId, Location)>,
    pub selections: BTreeMap<Location, (String, usize, Local)>,
    pub replacements: Vec<Replacement>,
}

pub(crate) struct Replacement {
    pub call: Location,
    pub untouched: Local,
    pub original: (Location, Local),
    pub slot: Local,
    pub before: (Location, Local),
    pub after: (Location, Local, Local),
}

impl Operands {
    // Look through shared reborrows and the standard String -> str coercion.
    // Keep the issue, even when two arguments point at exactly the same place.
    fn argument<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        mut local: Local,
    ) -> Option<(Location, PlaceId)> {
        let mut seen = BTreeSet::new();
        while seen.insert(local) {
            let at = self.unique(local)?;
            if let Some(arg) = direct_holders::std_deref_argument(tcx, b, at) {
                local = arg.as_local()?;
                continue;
            }
            let [(_, p, Kind::Shared, _)] = self[&at].inputs.as_slice() else {
                return None;
            };
            if p.projection != [EndProjection::Deref] || p.local.index() <= b.arg_count {
                return Some((at, p.clone()));
            }
            local = p.local;
        }
        None
    }

    pub(super) fn references_in_calls<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
    ) -> References {
        let mut out = References::default();

        for (block, data) in b.basic_blocks.iter_enumerated() {
            let TerminatorKind::Call {
                func,
                args,
                destination,
                target: Some(_),
                ..
            } = &data.terminator().kind
            else {
                continue;
            };
            let Some((def, _)) = func.const_fn_def() else {
                continue;
            };
            if !def.is_local()
                || tcx.trait_of_assoc(def).is_some()
                || !tcx.is_mir_available(def)
                || args.len() < 2
                || tcx.hir_maybe_body_owned_by(def.expect_local()).is_none()
            {
                continue;
            }
            let at = b.terminator_loc(block);

            let arg = |i: usize| self.argument(tcx, b, args.get(i)?.node.place()?.as_local()?);
            if args.len() == 3
                && args
                    .iter()
                    .filter(|a| a.node.ty(b, tcx).is_mutable_ptr())
                    .count()
                    == 2
            {
                if let Some(rep) = self.replacement(tcx, b, at, def) {
                    out.replacements.push(rep);
                }
            }
            let Some(dst) = destination.as_local() else {
                continue;
            };
            if args.len() != 2 || !args.iter().all(|a| a.node.ty(b, tcx).is_ref()) {
                continue;
            }
            let (Some(x), Some(y)) = (arg(0), arg(1)) else {
                continue;
            };

            if b.local_decls[dst].ty.is_ref() {
                if let Some(i) = self.selection(tcx, b, def, [&x.1, &y.1]) {
                    out.selections.insert(
                        at,
                        (tcx.item_name(def).to_string(), i, [&x.1, &y.1][i].local),
                    );
                }
            } else if x.0 != y.0 && x.1 == y.1 && stored_once(b, dst) {
                let fields: BTreeSet<_> = self
                    .values()
                    .flat_map(|e| &e.inputs)
                    .filter_map(|(_, p, ..)| match p.projection.as_slice() {
                        [EndProjection::Field(f)] if p.local == dst => Some((*f, p)),
                        _ => None,
                    })
                    .collect();
                for (f, p) in fields {
                    let Some(sources) =
                        call_relationships::result_slot_sources(tcx, func, &[Projection::Field(f)])
                    else {
                        continue;
                    };

                    if let [ReturnSource::Input {
                        index, projection, ..
                    }] = sources.into_iter().collect::<Vec<_>>().as_slice()
                    {
                        if *index >= 2
                            || !(projection.is_empty() || projection == &[Projection::Deref])
                        {
                            continue;
                        }
                        out.other_input.insert((p.clone(), [y.0, x.0][*index]));
                    }
                }
            }
        }

        out
    }

    // Both &mut arguments are reborrows of fresh, distinct local slots.
    // Require a straight-line callee with exactly one write, of its shared input.
    fn replacement<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        call: Location,
        def: rustc_hir::def_id::DefId,
    ) -> Option<Replacement> {
        let callee = &crate::portable::get_body_with_borrowck_facts(tcx, def.expect_local()).body;
        if callee.basic_blocks.len() != 1
            || !matches!(
                callee[START_BLOCK].terminator().kind,
                TerminatorKind::Return
            )
        {
            return None;
        }
        let mut assignments = callee[START_BLOCK]
            .statements
            .iter()
            .filter_map(|s| match &s.kind {
                StatementKind::Assign(a)
                    if !(a.0.as_local() == Some(RETURN_PLACE) && callee.return_ty().is_unit()) =>
                {
                    Some(a)
                }
                _ => None,
            });
        let copy = assignments.next()?;
        let write = assignments.next()?;
        let Rvalue::Use(Operand::Copy(src)) = copy.1 else {
            return None;
        };
        let Rvalue::Use(Operand::Move(tmp)) = write.1 else {
            return None;
        };
        if assignments.next().is_some()
            || tmp != copy.0
            || tmp.as_local()?.index() <= callee.arg_count
            || write.0.projection.as_slice() != [ProjectionElem::Deref]
        {
            return None;
        }
        let dest = write.0.local.index().checked_sub(1)?;
        let source = src.as_local()?.index().checked_sub(1)?;
        let other = (0..3).find(|&i| i != dest && i != source)?;
        let argument = |i| {
            self[&call]
                .inputs
                .iter()
                .find(|a| a.0 == i)
                .map(|a| a.1.local)
        };
        let slot = |i| {
            let [(_, p, Kind::Mutable, _)] = self[&self.unique(argument(i)?)?].inputs.as_slice()
            else {
                return None;
            };
            if p.projection != [EndProjection::Deref] {
                return None;
            }
            let [(_, q, Kind::Mutable, _)] = self[&self.unique(p.local)?].inputs.as_slice() else {
                return None;
            };
            if !q.projection.is_empty()
                || q.local.index() <= b.arg_count
                || self
                    .values()
                    .flat_map(|e| &e.inputs)
                    .filter(|(_, a, k, _)| a == q && *k == Kind::Mutable)
                    .count()
                    != 1
            {
                return None;
            }
            Some(q.local)
        };
        let shared = |l| {
            let (at, p) = self.argument(tcx, b, l)?;
            p.projection.is_empty().then_some((at, p.local))
        };
        let untouched = slot(other)?;
        let slot = slot(dest)?;
        let (_, q) = shared(argument(source)?)?;
        let (issue, target) = shared(q)?;
        let (_, init) = shared(slot)?;
        let (before, _) = shared(init)?;
        if !stored_once(b, init) || !stored_once(b, q) || slot == untouched {
            return None;
        }
        Some(Replacement {
            call,
            untouched,
            original: shared(untouched)?,
            slot,
            before: (before, init),
            after: (issue, q, target),
        })
    }

    // Evaluate only a small closed MIR fragment. Unknown input, mutation,
    // other calls or a back edge leave just the checker's candidates.
    fn selection<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        def: rustc_hir::def_id::DefId,
        inputs: [&PlaceId; 2],
    ) -> Option<usize> {
        let length = |p: &PlaceId| {
            if !p.projection.is_empty()
                || b.local_decls[p.local].ty.ty_adt_def()?.did() != tcx.lang_items().string()?
            {
                return None;
            }
            let at = self.unique(p.local)?;
            if !self[&at].call || !stored_once(b, p.local) {
                return None;
            }
            let TerminatorKind::Call { func, args, .. } = &b[at.block].terminator().kind else {
                return None;
            };
            let (from, _) = func.const_fn_def()?;
            if !tcx.is_diagnostic_item(sym::From, tcx.trait_of_assoc(from)?) {
                return None;
            }
            let [arg] = &**args else { return None };
            let Operand::Constant(k) = &arg.node else {
                return None;
            };
            let Const::Val(ConstValue::Slice { meta, .. }, ty) = k.const_ else {
                return None;
            };
            ty.peel_refs().is_str().then_some(meta)
        };
        let lens = [length(inputs[0])?, length(inputs[1])?];

        let body = &crate::portable::get_body_with_borrowck_facts(tcx, def.expect_local()).body;
        if body.arg_count != 2 {
            return None;
        }
        #[derive(Clone, Copy)]
        enum Value {
            Arg(usize),
            Len(u64),
            Test(bool),
        }
        let mut values = BTreeMap::from([
            (Local::from_usize(1), Value::Arg(0)),
            (Local::from_usize(2), Value::Arg(1)),
        ]);
        let mut bb = START_BLOCK;
        let mut seen = BTreeSet::new();
        while seen.insert(bb) {
            for s in &body[bb].statements {
                match &s.kind {
                    StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => {
                        values.remove(l);
                    }
                    StatementKind::Assign(a) => {
                        let val = match &a.1 {
                            Rvalue::Use(op) => *values.get(&op.place()?.as_local()?)?,
                            Rvalue::Ref(_, BorrowKind::Shared, p)
                                if p.projection.as_slice() == [ProjectionElem::Deref] =>
                            {
                                *values.get(&p.local)?
                            }
                            Rvalue::BinaryOp(op, args) => {
                                let Value::Len(x) = *values.get(&args.0.place()?.as_local()?)?
                                else {
                                    return None;
                                };
                                let Value::Len(y) = *values.get(&args.1.place()?.as_local()?)?
                                else {
                                    return None;
                                };
                                Value::Test(match op {
                                    BinOp::Gt => x > y,
                                    BinOp::Ge => x >= y,
                                    BinOp::Lt => x < y,
                                    BinOp::Le => x <= y,
                                    BinOp::Eq => x == y,
                                    BinOp::Ne => x != y,
                                    _ => return None,
                                })
                            }
                            _ => return None,
                        };
                        values.insert(a.0.as_local()?, val);
                    }
                    _ => return None,
                }
            }
            bb = match &body[bb].terminator().kind {
                TerminatorKind::Call {
                    func,
                    args,
                    destination,
                    target: Some(next),
                    ..
                } => {
                    let (len, _) = func.const_fn_def()?;
                    let imp = tcx.impl_of_assoc(len)?;
                    let string = tcx.lang_items().string()?;
                    if imp.krate != string.krate
                        || tcx
                            .type_of(imp)
                            .instantiate_identity()
                            .skip_norm_wip()
                            .ty_adt_def()?
                            .did()
                            != string
                        || tcx.item_name(len) != sym::len
                    {
                        return None;
                    }
                    let [arg] = &**args else { return None };
                    let Value::Arg(i) = *values.get(&arg.node.place()?.as_local()?)? else {
                        return None;
                    };
                    values.insert(destination.as_local()?, Value::Len(lens[i]));
                    *next
                }
                TerminatorKind::SwitchInt { discr, targets } => {
                    let Value::Test(test) = *values.get(&discr.place()?.as_local()?)? else {
                        return None;
                    };
                    targets.target_for_value(test as u128)
                }
                TerminatorKind::Goto { target } => *target,
                TerminatorKind::Return => {
                    return match values.get(&RETURN_PLACE)? {
                        Value::Arg(i) => Some(*i),
                        _ => None,
                    };
                }
                _ => return None,
            };
        }
        None
    }
}
