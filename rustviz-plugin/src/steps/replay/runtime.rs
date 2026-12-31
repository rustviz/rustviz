//! Which potential drops survive elaboration? Attach a distinct child
//! scope to each candidate in a private copy. Source lines alone cannot
//! distinguish variables ending on the same brace, or successive stores
//! on a single row. Follow only ordinary continuations after elaboration.
use super::{Check, Error};
use rustc_middle::{
    mir::{self, BasicBlock, Body, TerminatorKind as T},
    ty::TyCtxt,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) fn drops<'tcx>(tcx: TyCtxt<'tcx>, original: &Body<'tcx>) -> Check<VecDeque<BasicBlock>> {
    let mut body = original.clone();
    let mut labels = BTreeMap::new();
    for (bb, block) in original.basic_blocks.iter_enumerated() {
        if block.is_cleanup {
            continue;
        }
        let term = block.terminator();
        if let T::Drop { place, .. } = term.kind {
            let parent = term.source_info.scope;
            let mut scope = body.source_scopes[parent].clone();
            scope.parent_scope = Some(parent);
            let label = body.source_scopes.push(scope);
            body.basic_blocks.as_mut_preserves_cfg()[bb]
                .terminator_mut()
                .source_info
                .scope = label;
            labels.insert(label.index(), (bb, place));
        }
    }
    rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut body);
    let mut bb = mir::START_BLOCK;
    let mut seen = BTreeSet::new();
    let mut kept = VecDeque::new();
    loop {
        if body[bb].is_cleanup || !seen.insert(bb) {
            return Err(Error::RuntimePath);
        }
        let term = body[bb].terminator();
        bb = match term.kind {
            T::Goto { target }
            | T::Assert { target, .. }
            | T::Call {
                target: Some(target),
                ..
            } => target,
            T::Drop { place, target, .. } => {
                let (source, expected) = labels
                    .remove(&term.source_info.scope.index())
                    .ok_or(Error::RuntimeDrop)?;
                if place != expected {
                    return Err(Error::RuntimeDrop);
                }
                kept.push_back(source);
                target
            }
            T::Return => return Ok(kept),
            _ => return Err(Error::RuntimePath),
        };
    }
}
