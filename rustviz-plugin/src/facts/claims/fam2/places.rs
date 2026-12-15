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

    pub(super) fn places<'tcx>(&mut self, tcx: TyCtxt<'tcx>, b: &Body<'tcx>) {
        for (bb, data) in b.basic_blocks.iter_enumerated() {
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
