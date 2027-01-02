//! Only a full product in declaration order. The receiver can
//! be projected. No implicit field, union or private representation.
use super::*;

pub(in crate::steps) fn check<'tcx>(
    tcx: TyCtxt<'tcx>,
    b: &Body<'tcx>,
    result: Ty<'tcx>,
    kind: &mir::AggregateKind<'tcx>,
    args: &[Operand<'tcx>],
    at: Span,
) -> Check<()> {
    let bad = (UnsupportedValue, at);
    let verify = |arg: &Operand<'tcx>, expected: Ty<'tcx>| {
        match arg {
            // The builder saves every non-immediate operand. Even a
            // copy from a public name arrives by Move of its scratch.
            Operand::Move(p)
                if p.projection.is_empty()
                    && p.local.index() > b.arg_count
                    && !b.local_decls[p.local].is_user_variable() =>
            {
                ()
            }
            Operand::Constant(c)
                if c.user_ty.is_none()
                    && !c.span.from_expansion()
                    && ((scalar(tcx, c.const_.ty()).is_some()
                        && c.const_.try_to_scalar_int().is_some())
                        || matches!(c.const_,mir::Const::Val(mir::ConstValue::Slice{..},t)
                    if matches!(t.kind(),ty::Ref(_,s,m) if !m.is_mut() && s.is_str()))) =>
            {
                ()
            }
            _ => return Err((UnsupportedOperand, at)),
        }
        if !same(tcx, arg.ty(&b.local_decls, tcx), expected) {
            return Err((Type, at));
        }
        Ok(())
    };
    match (kind, *result.kind()) {
        (&mir::AggregateKind::Tuple, ty::Tuple(types)) if args.len() == types.len() => {
            for (arg, ty) in args.iter().zip(types) {
                verify(arg, ty)?;
            }
        }
        (&mir::AggregateKind::Adt(id, index, params, annotation, None), ty::Adt(d, actual))
            if id == d.did()
                && tcx.erase_and_anonymize_regions(actual)
                    == tcx.erase_and_anonymize_regions(params)
                && (d.is_struct() || d.is_enum())
                && (id.is_local()
                    || Some(id) == tcx.lang_items().option_type()
                    || types::result(tcx, d)
                    || indexing::generated(at)
                        && indexing::bounds(tcx, result) == Some(args.len())) =>
        {
            let variant = d.variants().get(index).ok_or(bad)?;
            if variant.fields.len() != args.len() {
                return Err(bad);
            }
            if let Some(i) = annotation {
                let a = b.user_type_annotations.get(i).ok_or(bad)?;
                if !same(tcx, a.inferred_ty, result) || a.span != at {
                    return Err(bad);
                }
            }
            for (field, arg) in variant.fields.iter().zip(args) {
                verify(arg, field.ty(tcx, params))?;
            }
        }
        _ => return Err(bad),
    }
    Ok(())
}

// build_drop_and_replace writes the same value on both successors.
// Compare the actual operands (including spans and field order), then
// account for this exceptional copy without consuming it a second time.
pub(super) fn twin<'tcx>(
    b: &Body<'tcx>,
    normal: mir::BasicBlock,
    cleanup: mir::BasicBlock,
    place: Place<'tcx>,
    at: Span,
) -> bool {
    let first = |bb: mir::BasicBlock| b[bb].statements.first();
    let (Some(left), Some(right)) = (first(normal), first(cleanup)) else {
        return false;
    };
    !b[normal].is_cleanup
        && b[cleanup].is_cleanup
        && left.source_info.span == at
        && right.source_info == left.source_info
        && matches!((&left.kind,&right.kind),(S::Assign(a),S::Assign(b)) if a.0==place && a==b)
}

// The cleanup arm is evidence even when its assignment is never
// reached on the ordinary path.
#[cfg(test)]
#[test]
fn the_other_installation_has_to_match_too() {
    crate::steps::compiler_test::with_compiler("14/replace_whole", |tcx, _| {
        let def = tcx
            .hir_body_owners()
            .find(|&d| tcx.def_path_str(d) == "tuple")
            .unwrap();
        let facts = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        assert!(blocks(&facts.body, &Default::default()).is_ok());
        for arm in [false, true] {
            let mut b = facts.body.clone();
            let pair = b
                .basic_blocks
                .as_mut_preserves_cfg()
                .iter_mut()
                .filter(|block| block.is_cleanup == arm)
                .flat_map(|block| &mut block.statements)
                .find_map(|s| match &mut s.kind {
                    S::Assign(a) => match &mut a.1 {
                        Rvalue::Aggregate(_, args) if args.len() == 2 => Some(args),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap();
            pair.raw.swap(0, 1);
            assert!(matches!(blocks(&b, &Default::default()), Err((Cleanup, _))));
        }
    });
}
