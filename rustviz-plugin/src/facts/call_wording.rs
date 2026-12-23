//! Evidence for call operands and returned references used in tooltip text.
use super::BodyBindings;
use rustc_middle::mir::{
    Body, Location, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind,
};
use rustc_middle::ty::TyCtxt;
use std::collections::BTreeSet;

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

