//! Evidence for call operands and returned references used in tooltip text.
use super::BodyBindings;
use rustc_middle::mir::{
    Body, Local, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind,
};
use rustc_middle::ty::{Ty, TyCtxt};
use rustc_span::Span;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReferenceArgument {
    Replace,
    Swap,
    Take,
}

pub(crate) fn mem_operation(tcx: TyCtxt<'_>, def: rustc_hir::def_id::DefId) -> Option<ReferenceArgument> {
    use rustc_span::Symbol;
    let replace = tcx.get_diagnostic_item(Symbol::intern("mem_replace"));
    if Some(def) == replace {
        Some(ReferenceArgument::Replace)
    } else if tcx.is_diagnostic_item(Symbol::intern("mem_swap"), def) {
        Some(ReferenceArgument::Swap)
    } else if replace.is_some_and(|replace|
        tcx.parent(def) == tcx.parent(replace) && tcx.item_name(def) == Symbol::intern("take"))
    {
        // core::mem::take has no diagnostic item.
        Some(ReferenceArgument::Take)
    } else {
        None
    }
}

/// The call's operand, before any renderer column mapping. A nested call
/// on the same row has a different instruction and argument list.
pub(crate) fn call_operand<'tcx>(
    body: &Body<'tcx>,
    span: Span,
    index: usize,
) -> Option<(Location, Place<'tcx>)> {
    let mut calls = body
        .basic_blocks
        .iter_enumerated()
        .filter_map(|(bb, data)| {
            let term = data.terminator();
            let TerminatorKind::Call { args, .. } = &term.kind else {
                return None;
            };
            if !term.source_info.span.source_equal(span) {
                return None;
            }
            Some((body.terminator_loc(bb), args.get(index)?.node.place()?))
        });
    let operand = calls.next()?;
    calls.next().is_none().then_some(operand)
}

/// The reaching borrow for an operand. Stop at joins and instructions
/// that could replace the reference. In particular, do not follow the
/// result of a call back into its arguments.
pub(crate) fn operand_borrow<'tcx>(
    body: &Body<'tcx>,
    loc: Location,
    arg: Place<'tcx>,
) -> Option<(Location, Place<'tcx>)> {
    let (at, Rvalue::Ref(_, _, place)) = operand_assignment(body, loc, arg, false)? else {
        return None;
    };
    Some((at, *place))
}

/// Follow copies and raw-pointer casts to the reaching pointer creation.
pub(crate) fn raw_pointer_origin<'tcx>(
    body: &Body<'tcx>,
    loc: Location,
    arg: Place<'tcx>,
) -> Option<(Location, Place<'tcx>)> {
    let (at, Rvalue::RawPtr(_, place)) = operand_assignment(body, loc, arg, true)? else {
        return None;
    };
    Some((at, *place))
}

fn operand_assignment<'a, 'tcx>(
    body: &'a Body<'tcx>,
    mut loc: Location,
    arg: Place<'tcx>,
    follow_pointer_casts: bool,
) -> Option<(Location, &'a Rvalue<'tcx>)> {
    let mut local = arg.as_local()?;
    let mut seen = BTreeSet::new();
    while seen.insert(loc.block) {
        let block = &body[loc.block];
        for (i, st) in block.statements[..loc.statement_index]
            .iter()
            .enumerate()
            .rev()
        {
            match &st.kind {
                StatementKind::Assign(a) if a.0.is_indirect() => return None,
                StatementKind::Assign(a) if a.0.local == local => {
                    a.0.as_local()?;
                    match a.1 {
                        Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) => local = p.as_local()?,
                        Rvalue::Cast(rustc_middle::mir::CastKind::PtrToPtr, Operand::Move(p) | Operand::Copy(p), _)
                            if follow_pointer_casts => local = p.as_local()?,
                        _ => return Some((Location { block: loc.block, statement_index: i }, &a.1)),
                    }
                }
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l == local => {
                    return None
                }
                _ => {}
            }
        }
        let &[pred] = crate::facts::graph::incoming(body, loc.block) else {
            return None;
        };
        match body[pred].terminator().kind {
            TerminatorKind::Goto { .. } | TerminatorKind::SwitchInt { .. } | TerminatorKind::Assert { .. } => {}
            TerminatorKind::Call { destination, target: Some(target), .. } if target == loc.block
                && destination.local != local && !body.basic_blocks.iter().flat_map(|b| &b.statements).any(|st|
                    matches!(&st.kind, StatementKind::Assign(a) if matches!(a.1,
                        Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Mut { .. }, p) | Rvalue::RawPtr(_, p)
                        if p.local == local && !p.is_indirect()))) => {}
            _ => return None,
        }
        loc = body.terminator_loc(pred);
    }
    None
}

/// A resolved Deref implementation that only returns a borrow of a
/// field of *self. A second dereference could leave the receiver entirely.
pub(crate) fn returns_self_field<'tcx>(
    tcx: TyCtxt<'tcx>,
    caller: &Body<'tcx>,
    func: &Operand<'tcx>,
) -> bool {
    let Some(def) = super::call_stores::resolved_callee(tcx, caller, func.const_fn_def()) else { return false };
    if !def.as_local().is_some_and(|d| crate::portable::has_body(tcx, d)) { return false; }
    let body = &crate::portable::get_body_with_borrowck_facts(tcx, def.expect_local()).body;
    if body.basic_blocks.len() != 1 { return false; }
    let block = &body[Location::START.block];
    if !matches!(block.terminator().kind, TerminatorKind::Return) { return false; }
    // In borrowck MIR the local impl can reborrow a temporary:
    // _2 = &((*_1).0); _0 = &(*_2). Require a single chain of borrows.
    let mut borrowed = None;
    for st in &block.statements {
        match &st.kind {
            StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => continue,
            StatementKind::Assign(assign) => {
                let Some(dest) = assign.0.as_local() else { return false };
                let Rvalue::Ref(_, _, place) = assign.1 else { return false };
                match (&place.projection[..], borrowed) {
                    ([ProjectionElem::Deref, ProjectionElem::Field(..), rest @ ..], None)
                        if Some(place.local) == body.args_iter().next()
                            && rest.iter().all(|e| matches!(e, ProjectionElem::Field(..))) => {}
                    ([ProjectionElem::Deref], Some(prev)) if place.local == prev => {}
                    _ => return false,
                }
                borrowed = Some(dest);
            }
            _ => return false,
        }
    }
    borrowed == Some(rustc_middle::mir::RETURN_PLACE)
}

/// The index of the argument returned directly by this function's MIR.
/// A signature or an indirect callee cannot prove that value transfer.
pub(super) fn returned_argument(tcx: TyCtxt<'_>, def: rustc_hir::def_id::DefId) -> Option<usize> {
    if tcx.trait_of_assoc(def).is_some() || !def.as_local().is_some_and(|d| crate::portable::has_body(tcx, d)) {
        return None;
    }
    let body = &crate::portable::get_body_with_borrowck_facts(tcx, def.expect_local()).body;
    let block = &body[Location::START.block];
    let [statement] = block.statements.as_slice() else { return None };
    let StatementKind::Assign(assign) = &statement.kind else { return None };
    let Rvalue::Use(Operand::Move(source) | Operand::Copy(source)) = assign.1 else { return None };
    let argument = source.as_local()?.index().checked_sub(1)?;
    // Before drop elaboration even an argument moved out in full
    // can have a syntactic drop. Accept only that very place and an
    // immediate return on its normal successor, never a switch.
    let returns = match block.terminator().kind {
        TerminatorKind::Return => true,
        TerminatorKind::Drop { place, target, .. }
            if place == source && matches!(assign.1, Rvalue::Use(Operand::Move(_))) =>
        {
            body[target].statements.is_empty()
                && matches!(body[target].terminator().kind, TerminatorKind::Return)
        }
        _ => false,
    };
    (assign.0.as_local() == Some(rustc_middle::mir::RETURN_PLACE)
        && returns && argument < body.arg_count).then_some(argument)
}

/// Follow a reference back through direct stores and aggregate operands.
/// A control-flow join or an indirect write leaves the source unproved.
pub(super) fn reaching_borrow<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    mut loc: Location,
    mut place: Place<'tcx>,
    address_taken: &[Place<'tcx>],
    returned_argument: impl Fn(rustc_hir::def_id::DefId) -> Option<usize>,
) -> Option<(Location, bool)> {
    use rustc_middle::mir::AggregateKind;

    let mut seen = BTreeSet::new();
    let mut forwarded = false;
    while seen.insert(loc.block) {
        let block = &body[loc.block];
        for (index, stmt) in block.statements[..loc.statement_index].iter().enumerate().rev() {
            match &stmt.kind {
                StatementKind::Assign(assign) if assign.0.is_indirect() => return None,
                StatementKind::Assign(assign) if assign.0.local == place.local
                    && place.projection.starts_with(assign.0.projection) =>
                {
                    let suffix = &place.projection[assign.0.projection.len()..];
                    let (source, rest) = match &assign.1 {
                        Rvalue::Ref(..) if suffix.is_empty() =>
                            return Some((Location { block: loc.block, statement_index: index }, forwarded)),
                        Rvalue::Use(Operand::Copy(source) | Operand::Move(source)) => (*source, suffix),
                        Rvalue::Aggregate(kind, operands) => {
                            let [ProjectionElem::Field(field, _), rest @ ..] = suffix else { return None };
                            match &**kind {
                                AggregateKind::Tuple => {}
                                AggregateKind::Adt(def, _, _, _, None) if tcx.adt_def(*def).is_struct() => {}
                                _ => return None,
                            }
                            (operands.get(*field)?.place()?, rest)
                        }
                        _ => return None,
                    };
                    if source.is_indirect() { return None; }
                    place = source.project_deeper(rest, tcx);
                    if address_taken.iter().any(|&address| super::places::place_under(place, address)) {
                        return None;
                    }
                }
                StatementKind::StorageLive(local) | StatementKind::StorageDead(local) if *local == place.local =>
                    return None,
                _ => {}
            }
        }
        let preds = super::rows::real_predecessors(body, loc.block);
        let pred = *preds.first().filter(|_| preds.len() == 1)?;
        match &body[pred].terminator().kind {
            TerminatorKind::Call { func, args, destination, target, .. } if destination.local == place.local => {
                if place != *destination || *target != Some(loc.block) { return None; }
                let (def, _) = func.const_fn_def()?;
                let source = args.get(returned_argument(def)?)?.node.place()?;
                if source.is_indirect() || address_taken.iter().any(|&address| super::places::place_under(source, address)) {
                    return None;
                }
                place = source;
                forwarded = true;
            }
            TerminatorKind::InlineAsm { .. } => return None,
            _ => {}
        }
        loc = body.terminator_loc(pred);
    }
    None
}

/// CR11: an operand as the source writes it (`a`, `a.x`, `*r`), with its
/// root binding named as that binding's column is labelled (`a₂` where a
/// later `let` shadows `a`). `column` is the column name of the operand's
/// root MIR local (`BodyBindings::locals`), so the binding is identified by
/// MIR, not by its spelling; only its label replaces the written name.
pub(crate) fn with_column_root(source: &str, column: &str) -> String {
    let shown = crate::expr_visitor_utils::display_text(column);
    let written = crate::expr_visitor_utils::written_name(column);
    if shown == written {
        return source.to_owned();
    }
    let lead = source.len() - source.trim_start_matches(['*', '&', '(']).len();
    match source[lead..].strip_prefix(written) {
        Some(after) if !after.starts_with(|c: char| c.is_alphanumeric() || c == '_') => {
            format!("{}{shown}{after}", &source[..lead])
        }
        _ => source.to_owned(),
    }
}

pub(crate) fn binding_place<'tcx>(
    body: &Body<'tcx>,
    bindings: &BodyBindings,
    place: Place<'tcx>,
) -> Option<String> {
    if place
        .projection
        .iter()
        .any(|p| matches!(p, ProjectionElem::Downcast(..)))
    {
        return None;
    }
    let root = bindings.locals.get(&place.local)?.clone();
    let mut ty = body.local_decls[place.local].ty;
    Some(super::places::name_projections(
        root,
        &mut ty,
        place.projection,
    ))
}

/// Prefer the compiler's place name. An indexed receiver can be a field
/// of an unnamed IndexMut result. The MIR borrow's own source expression
/// names it only if its unadjusted type also matches the place.
pub(crate) fn operand_label<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    bindings: &BodyBindings,
    call: Span,
    index: usize,
    operand: Span,
    expr_ty: Ty<'tcx>,
) -> Option<String> {
    let (call, arg) = call_operand(body, call, index)?;
    let (issue, place) = operand_borrow(body, call, arg)?;
    let site = body.source_info(issue).span;
    let resolved = super::body::resolve_temp_deref(tcx, body, place);
    let ty = |t| tcx.erase_and_anonymize_regions(t);
    let pointee = ty(place.ty(&body.local_decls, tcx).ty);
    if site.source_equal(operand) {
        if let Ok(source) = tcx.sess.source_map().span_to_snippet(operand) {
            // (CR11: the root binding as its column is labelled.)
            let source = match bindings.locals.get(&resolved.local) {
                Some(column) => with_column_root(&source, column),
                None => source,
            };
            if pointee == ty(expr_ty) {
                return Some(source);
            }
            if resolved.projection.iter().any(|e| {
                matches!(
                    e,
                    ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. }
                )
            }) && resolved.projection.last() == Some(&ProjectionElem::Deref)
                && matches!(expr_ty.kind(), rustc_middle::ty::Ref(_, inner, _) if ty(*inner) == pointee)
            {
                return Some(format!("*{source}"));
            }
        }
    }
    binding_place(body, bindings, resolved)
}

/// The expansion can borrow an operand twice, once for the formatting
/// tuple and once through the tuple. Both denote the user's expression.
/// Only a direct borrow of the resolved HIR binding borrows its slot.
pub(crate) fn macro_operand<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    borrow: Span,
    operand: Span,
    ty: Ty<'tcx>,
    binding: Option<Local>,
) -> Option<bool> {
    let ty = tcx.erase_and_anonymize_regions(ty);
    let mut slot = None;
    for st in body.basic_blocks.iter().flat_map(|bb| &bb.statements) {
        if st.source_info.span != borrow && !st.source_info.span.source_equal(operand) {
            continue;
        }
        let StatementKind::Assign(a) = &st.kind else {
            continue;
        };
        let Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Shared, p) = a.1 else {
            continue;
        };
        if tcx.erase_and_anonymize_regions(p.ty(&body.local_decls, tcx).ty) == ty {
            *slot.get_or_insert(false) |=
                ty.is_ref() && binding.is_some() && p.as_local() == binding;
        }
    }
    slot
}
