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

/// One earlier terminator may turn into several projected drops.
/// Preserve their order and check it against the live children.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Group {
    pub candidate: BasicBlock,
    pub fields: Option<Vec<Vec<usize>>>,
}

pub(super) fn drops<'tcx>(tcx: TyCtxt<'tcx>, original: &Body<'tcx>) -> Check<VecDeque<Group>> {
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
    let mut kept = VecDeque::<Group>::new();
    let mut tagged = BTreeSet::new();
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
                let &(source, expected) = labels
                    .get(&term.source_info.scope.index())
                    .ok_or(Error::RuntimeDrop)?;
                if place == expected {
                    if !tagged.insert(source) {
                        return Err(Error::RuntimeDrop);
                    }
                    kept.push_back(Group {
                        candidate: source,
                        fields: None,
                    });
                } else {
                    let (path, _, _) =
                        super::lowered::member(tcx, original, place).ok_or(Error::RuntimeDrop)?;
                    if expected.local != place.local
                        || !place
                            .projection
                            .as_ref()
                            .starts_with(expected.projection.as_ref())
                    {
                        return Err(Error::RuntimeDrop);
                    }
                    if tagged.insert(source) {
                        kept.push_back(Group {
                            candidate: source,
                            fields: Some(Vec::new()),
                        });
                    }
                    let fields = kept
                        .back_mut()
                        .filter(|d| d.candidate == source)
                        .and_then(|d| d.fields.as_mut())
                        .ok_or(Error::RuntimeDrop)?;
                    fields.push(path);
                }
                target
            }
            T::Return => break,
            _ => return Err(Error::RuntimePath),
        };
    }
    // Erasing the private labels after an expansion must leave
    // exactly the ordinary elaboration, including cleanup edges.
    if kept.iter().any(|d| d.fields.is_some()) {
        let mut plain = original.clone();
        rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut plain);
        if plain.basic_blocks.len() != body.basic_blocks.len()
            || plain
                .local_decls
                .iter()
                .map(|d| d.ty)
                .ne(body.local_decls.iter().map(|d| d.ty))
            || plain
                .basic_blocks
                .iter()
                .zip(body.basic_blocks.iter())
                .any(|(a, b)| {
                    a.is_cleanup != b.is_cleanup
                        || a.terminator().kind != b.terminator().kind
                        || a.statements
                            .iter()
                            .map(|s| &s.kind)
                            .ne(b.statements.iter().map(|s| &s.kind))
                })
        {
            return Err(Error::RuntimeDrop);
        }
    }
    Ok(kept)
}
