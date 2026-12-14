//! Extra detail only for places whose entire derivation is visible in MIR.
use super::*;

impl Operands {
    /// Name the actual store in both the result note and its contract.
    pub(crate) fn slice_destination(
        &self,
        model: &BodyModel,
        at: Location,
        style: impl Fn(&str) -> String,
    ) -> Option<String> {
        let (vec, index, field) = self.slice_stores.get(&at)?;
        let name = model.place_wording(&PlaceId::local(*vec))?;
        let element = match index {
            Some(i) => style(&format!("{name}[{i}]")),
            None => format!("the last element of {}", style(name)),
        };
        Some(match field {
            Some(f) => format!("the {} field of {element}", style(f)),
            None => element,
        })
    }

    // Follow a Vec's DerefMut, a slice selection and Option::unwrap.
    // In particular a user-defined method returning &mut T does not
    // establish that its result is inside the receiver.
    fn slice_store<'tcx>(
        &self,
        tcx: TyCtxt<'tcx>,
        b: &Body<'tcx>,
        dst: Place<'tcx>,
    ) -> Option<(Local, Option<u128>, Option<String>)> {
        let call = |l| {
            let at = self.unique(l)?;
            if !self[&at].call {
                return None;
            }
            let TerminatorKind::Call { func, args, .. } = &b[at.block].terminator().kind else {
                return None;
            };
            let (id, _) = func.const_fn_def()?;
            Some((id, args.first()?.node.place()?.as_local()?, args))
        };
        let reborrow = |l| {
            let [(_, p, Kind::Mutable, _)] = self[&self.unique(l)?].inputs.as_slice() else {
                return None;
            };
            Some(p)
        };
        let (unwrap, option, _) = call(dst.local)?;
        if !b.local_decls[option]
            .ty
            .ty_adt_def()
            .is_some_and(|d| Some(d.did()) == tcx.lang_items().option_type())
            || unwrap.is_local()
            || tcx.trait_of_assoc(unwrap).is_some()
            || tcx.item_name(unwrap).as_str() != "unwrap"
        {
            return None;
        }
        let (select, slice, args) = call(option)?;
        if !b.local_decls[slice].ty.peel_refs().is_slice()
            || select.is_local()
            || tcx.trait_of_assoc(select).is_some()
        {
            return None;
        }
        let index = match tcx.item_name(select).as_str() {
            "last_mut" => None,
            "get_mut" => {
                let Operand::Constant(c) = &args.get(1)?.node else {
                    return None;
                };
                if c.const_.ty() != tcx.types.usize {
                    return None;
                }
                Some(c.const_.try_to_scalar_int()?.to_bits_unchecked())
            }
            _ => return None,
        };
        let receiver = reborrow(slice)?;
        if receiver.projection != [EndProjection::Deref] {
            return None;
        }
        let (deref, arg, _) = call(receiver.local)?;
        let tr = tcx.trait_of_assoc(tcx.trait_item_of(deref).unwrap_or(deref))?;
        let vec = reborrow(arg)?;
        if !tcx.is_lang_item(tr, rustc_hir::LangItem::DerefMut)
            || !vec.projection.is_empty()
            || !b.local_decls[vec.local]
                .ty
                .ty_adt_def()
                .is_some_and(|d| tcx.is_diagnostic_item(rustc_span::sym::Vec, d.did()))
        {
            return None;
        }
        let field = match &dst.projection[..] {
            [ProjectionElem::Deref] => None,
            [ProjectionElem::Deref, ProjectionElem::Field(i, _)] => {
                let adt = b.local_decls[dst.local]
                    .ty
                    .builtin_deref(true)?
                    .ty_adt_def()?;
                if !adt.is_struct() {
                    return None;
                }
                Some(adt.non_enum_variant().fields[*i].name.to_string())
            }
            _ => return None,
        };
        Some((vec.local, index, field))
    }

    // The two tests must be a single decision chain. Each success
    // leads through a false edge to one of the two copies into the
    // same binding. The imaginary edge isn't a runtime alternative.
    fn missed_pair<'tcx>(
        &self,
        b: &Body<'tcx>,
        first: BasicBlock,
    ) -> Option<(Local, Local, [u128; 3])> {
        let test = |bb| {
            let TerminatorKind::SwitchInt {
                discr: Operand::Copy(place),
                targets,
            } = &b[bb].terminator().kind
            else {
                return None;
            };
            let [
                ProjectionElem::Field(outer, _),
                ProjectionElem::Field(inner, ty),
            ] = &place.projection[..]
            else {
                return None;
            };
            if !ty.is_integral() || targets.iter().count() != 1 {
                return None;
            }
            let (want, yes) = targets.iter().next()?;
            let TerminatorKind::FalseEdge { real_target, .. } = b[yes].terminator().kind else {
                return None;
            };
            let preds = b.basic_blocks.predecessors();
            if preds[yes].as_slice() != [bb] || preds[real_target].as_slice() != [yes] {
                return None;
            }

            // Both nested tuples are constructed from literals in
            // the testing block. Reject intervening writes or escapes.
            let root = self.unique(place.local)?;
            if root.block != first {
                return None;
            }
            let tuple = |at: Location| {
                let StatementKind::Assign(a) = &b[at.block].statements.get(at.statement_index)?.kind
                else {
                    return None;
                };
                let Rvalue::Aggregate(k, ops) = &a.1 else {
                    return None;
                };
                matches!(**k, AggregateKind::Tuple).then_some(ops)
            };
            let part = tuple(root)?[*outer].place()?.as_local()?;
            let init = self.unique(part)?;
            if init.block != first || init >= root {
                return None;
            }
            let Operand::Constant(c) = &tuple(init)?[*inner] else { return None };
            let x = c.const_.try_to_scalar_int()?;
            let actual = x.to_bits_unchecked();
            if ty.is_signed() && (actual.max(want) >> (x.size().bits() - 1)) != 0 {
                return None;
            }
            if actual == want
                || self.values().any(|e| {
                    e.dest.as_ref().is_some_and(|p| {
                        [part, place.local].contains(&p.local) && !p.projection.is_empty()
                    }) || e.inputs.iter().any(|(_, p, k, _)| {
                        [part, place.local].contains(&p.local) && *k == Kind::Mutable
                    })
                })
            {
                return None;
            }
            let mut copies = self.iter().filter_map(|(at, e)| {
                let [(_, src, Kind::Copy, _)] = e.inputs.as_slice() else {
                    return None;
                };
                let dst = e.dest.as_ref()?;
                (at.block == real_target
                    && src.local == place.local
                    && src.projection.len() == 1
                    && dst.projection.is_empty())
                .then_some(dst.local)
            });
            let local = copies.next()?;
            if copies.next().is_some() {
                return None;
            }
            Some((place.local, local, want, actual, targets.otherwise(), yes))
        };
        let (root, dst, want, x, next, imaginary) = test(first)?;
        let (other, to, n, y, _, _) = test(next)?;
        if first == next
            || (root, dst, want) != (other, to, n)
            || self.defs(dst).count() != 2
            || b.basic_blocks.predecessors()[next]
                .iter()
                .any(|p| *p != first && *p != imaginary)
        {
            return None;
        }
        Some((root, dst, [x, y, want]))
    }

    pub(super) fn places<'tcx>(&mut self, tcx: TyCtxt<'tcx>, b: &Body<'tcx>) {
        for (bb, data) in b.basic_blocks.iter_enumerated() {
            if let Some((src, dst, values)) = self.missed_pair(b, bb) {
                self.missed.insert((src, dst), values);
            }
            for (statement_index, stmt) in data.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &stmt.kind else {
                    continue;
                };
                if a.0.is_indirect()
                    && matches!(a.1, Rvalue::Use(Operand::Move(_)))
                {
                    let Some(place) = self.slice_store(tcx, b, a.0) else { continue };
                    self.slice_stores.insert(
                        Location {
                            block: bb,
                            statement_index,
                        },
                        place,
                    );
                }
            }
        }
    }
}
