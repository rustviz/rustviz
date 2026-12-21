//! Refinements to the runtime CFG used for initialization and drops.

use rustc_middle::mir::{BasicBlock, Body, Location, Place, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::{TyCtxt, TyKind};
use rustc_mir_dataflow::move_paths::MoveData;

/// Check whether every incoming path supplies None or an already moved
/// value. The distinction matters even though neither path has a payload
/// to drop.
pub(super) fn previous_option<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &Body<'tcx>,
    at: Location,
    place: Place<'tcx>,
    reachable: &std::collections::BTreeSet<BasicBlock>,
    moves: &MoveData<'tcx>,
) -> Option<super::schema::PreviousOption> {
    let Some(local) = place.as_local() else { return None };
    let TyKind::Adt(def, _) = *body.local_decls[local].ty.kind() else { return None };
    if !tcx.is_lang_item(def.did(), rustc_hir::LangItem::Option) {
        return None;
    }
    let Some(none) = def.variants().iter_enumerated().find_map(|(index, variant)|
        tcx.is_lang_item(variant.def_id, rustc_hir::LangItem::OptionNone).then_some(index))
    else { return None };
    if body.basic_blocks.iter().flat_map(|block| &block.statements).any(|stmt|
        matches!(&stmt.kind, StatementKind::Assign(a) if matches!(a.1,
            Rvalue::RawPtr(_, p) | Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Mut { .. }, p)
                if p.local == local && !p.is_indirect())))
    {
        return None;
    }
    let tag = def.discriminant_for_variant(tcx, none).val;
    let moves_value = |at: Location| moves.loc_map[at].iter()
        .any(|&out| moves.move_paths[moves.moves[out].path].place == place);
    let mut work = vec![(at, None)];
    let mut fuel = 128;
    let mut saw_none = false;
    let mut saw_move = false;
    while let Some((at, successor)) = work.pop() {
        if fuel == 0 { return None; }
        fuel -= 1;
        let block = &body[at.block];
        if successor.is_some() && matches!(&block.terminator().kind,
            TerminatorKind::Call { destination, .. } if *destination == place)
        {
            return None;
        }
        if successor.is_some() && moves_value(at) {
            saw_move = true;
            continue;
        }
        let decision = successor.and_then(|successor| match &block.terminator().kind {
            TerminatorKind::Drop { place: dropped, .. } if *dropped == place => Some(Err(())),
            TerminatorKind::SwitchInt { discr, targets } => {
                let discr = discr.place()?;
                let is_tag = block.statements.iter().enumerate().rev().find_map(|(index, stmt)| match &stmt.kind {
                    StatementKind::Assign(a) if a.0 == discr =>
                        Some(matches!(a.1, Rvalue::Discriminant(p) if p == place)
                            && !block.statements[index + 1..].iter().enumerate().any(|(offset, stmt)| {
                                moves_value(Location { statement_index: index + 1 + offset, ..at })
                                    || match &stmt.kind {
                                        StatementKind::Assign(a) => a.0.local == local,
                                        StatementKind::SetDiscriminant { place, .. } => place.local == local,
                                        StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => *l == local,
                                        _ => false,
                                    }
                            })),
                    _ => None,
                }) == Some(true);
                if !is_tag { return None; }
                let selected = def.discriminants(tcx).filter(|(_, d)| targets.target_for_value(d.val) == successor)
                    .map(|(_, d)| d.val).collect::<Vec<_>>();
                (selected.as_slice() == [tag]).then_some(Ok(()))
            }
            _ => None,
        });
        match decision {
            Some(Ok(())) => { saw_none = true; continue; },
            Some(Err(())) => return None,
            None => {}
        }
        enum Previous { None, Moved, Unknown }
        let none_if = |none| if none { Previous::None } else { Previous::Unknown };
        let initialized = block.statements[..at.statement_index].iter().enumerate().rev().find_map(|(statement_index, st)| match &st.kind {
            StatementKind::Assign(a) if a.0 == place =>
                Some(none_if(super::body::assigned_none(tcx, body, Location { statement_index, ..at }, place, &a.1))),
            StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l == local => Some(Previous::Unknown),
            StatementKind::SetDiscriminant { place: p, variant_index } if **p == place =>
                Some(none_if(*variant_index == none)),
            _ if moves_value(Location { statement_index, ..at }) => Some(Previous::Moved),
            _ => None,
        });
        match initialized {
            Some(Previous::None) => { saw_none = true; continue; },
            Some(Previous::Moved) => { saw_move = true; continue; },
            Some(Previous::Unknown) => return None,
            None => {}
        }
        let size = work.len();
        work.extend(crate::facts::graph::incoming(body, at.block).iter()
            .filter(|pred| reachable.contains(pred) && !body[**pred].is_cleanup)
            .map(|&pred| (body.terminator_loc(pred), Some(at.block))));
        if work.len() == size { return None; }
    }
    use super::schema::PreviousOption;
    saw_none.then_some(if saw_move { PreviousOption::NoneOrMoved } else { PreviousOption::NoneOnAllPaths })
}
