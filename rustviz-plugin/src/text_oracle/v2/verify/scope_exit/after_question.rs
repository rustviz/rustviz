//! A binding can also leave the enclosing function via an earlier
//! residual. In that case neither normal outcome covers the residual.
//! Keep its certificate and sentence separate.
use super::*;
use rustc_hir::LangItem;
use rustc_span::{hygiene::ExpnKind, DesugaringKind::QuestionMark};

/// The third end must itself be a published, unconditional effect
/// on the residual, for the exact binding shown on both normal arms.
pub(super) fn early(p: &Proven, ends: &Ends<'_>) -> Option<(Location, Location)> {
    let &[(_, true, write)] = p.execution.early_exits.as_slice() else {
        return None;
    };
    let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
        return None;
    };
    if p.capture.is_some()
        || p.expansion.is_some()
        || p.contrast.is_some()
        || p.both.is_some()
        || p.execution.phrase.is_some()
        || p.execution.poll.is_some()
        || !p.execution.drop_regions.is_empty()
        || p.execution.binding_case.is_some()
        || p.execution.bound_returns.is_some()
    {
        return None;
    }
    let place = match p.fact() {
        Fact::Drop {
            place,
            decision: DropDecision::Direct,
            scope_resource: Some(true),
            temporary: false,
            flag: false,
            exit: Some(exit),
            leg: None,
            ..
        } if ends.resource && *exit == (write.block.as_u32(), write.statement_index as u32) => {
            place
        }
        Fact::StorageEnd {
            place,
            parameter: false,
            initialized: Some(true),
        } if !ends.resource => place,
        _ => return None,
    };
    (place == ends.place).then_some((at, write))
}

/// Derive the success successor from the type, never the order or
/// numeric spelling of the SwitchInt targets. The third proof already
/// identifies the selected Break edge of a Try::branch discriminant.
fn continued<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    p: &Proven,
    write: Location,
    failure: Location,
) -> Option<(BasicBlock, Location)> {
    let (test, leg) = p.arm()?;
    let cue = match p.cue()? {
        Cue::All(parts) => {
            let (at, to, last) = parts.last()?;
            if *at != format!("{test:?}") || *to != format!("{leg:?}") {
                return None;
            }
            last
        }
        cue => cue,
    };
    let Cue::Enum {
        choice: Choice::Residual,
        source,
        selected,
        ..
    } = cue
    else {
        return None;
    };
    if !source.projection.is_empty()
        || !tcx.is_lang_item(*selected, LangItem::ControlFlowBreak)
        || leg != leg.block.start_location()
        || mir.terminator_loc(test.block) != test
    {
        return None;
    }
    // Only one operator may select the earlier exit in this body.
    let mut calls = mir
        .basic_blocks
        .iter_enumerated()
        .filter_map(|(bb, block)| {
            let TerminatorKind::Call {
                func,
                destination,
                target: Some(next),
                ..
            } = &block.terminator().kind
            else {
                return None;
            };
            tcx.is_lang_item(func.const_fn_def()?.0, LangItem::TryTraitBranch)
                .then_some((mir.terminator_loc(bb), destination, *next))
        });
    let (call, out, next) = calls.next()?;
    let span = mir.source_info(call).span;
    if calls.next().is_some()
        || out.as_local() != Some(source.local)
        || !span.is_desugaring(QuestionMark)
        || !recheck::must_visit(mir, next, test.block)
    {
        return None;
    }
    let TerminatorKind::SwitchInt { targets, .. } = &mir[test.block].terminator().kind else {
        return None;
    };
    let ty::Adt(adt, _) = mir.local_decls[source.local].ty.kind() else {
        return None;
    };
    let mut success = None;
    let mut residual = None;
    for (variant, d) in adt.discriminants(tcx) {
        let id = adt.variant(variant).def_id;
        let to = targets.target_for_value(d.val);
        if tcx.is_lang_item(id, LangItem::ControlFlowContinue) {
            success = Some(to);
        } else if id == *selected {
            residual = Some(to);
        } else {
            return None;
        }
    }
    let success = success?;
    if residual? != leg.block || success == leg.block {
        return None;
    }
    let TerminatorKind::Call {
        func,
        destination,
        target: Some(back),
        ..
    } = &mir[write.block].terminator().kind
    else {
        return None;
    };
    let from = mir.source_info(write).span;
    if mir.terminator_loc(write.block) != write
        || !tcx.is_lang_item(func.const_fn_def()?.0, LangItem::TryTraitFromResidual)
        || destination.as_local() != Some(RETURN_PLACE)
        || !from.is_desugaring(QuestionMark)
        || !span.source_callsite().source_equal(from.source_callsite())
        || !recheck::must_visit(mir, leg.block, write.block)
        || !recheck::must_visit(mir, *back, failure.block)
    {
        return None;
    }
    Some((success,call))
}

pub(super) fn phrase<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    ends: &Ends<'_>,
    left: &Proven,
    proofs: &[Proven],
) -> Option<(templates::Phrase, Vec<(usize, templates::Phrase)>)> {
    // The joined wording covers a scope or a resource, never a
    // separate detail about a known variant or a custom destructor.
    if !matches!(
        left.execution.scope_contents.as_deref(),
        None | Some(Contents::Unknown)
    ) {
        return None;
    }
    let mut rest = proofs.iter().filter_map(|p| {
        if p.domain.body != left.domain.body {
            return None;
        }
        early(p, ends).map(|(at, write)| (p, at, write))
    });
    let (p, failure, write) = rest.next()?;
    if rest.next().is_some() || !ends.complete(mir, Some(failure)) {
        return None;
    }
    let (success, call) = continued(tcx, mir, p, write, failure)?;
    let dom = mir.basic_blocks.dominators();
    let split = ends.switch.block;
    if !dom.dominates(success, split)
        || !recheck::must_visit(mir, success, split)
        || !ends.points.iter().all(|at| dom.dominates(split, at.block))
        || !dom.dominates(write.block, failure.block)
    {
        return None;
    }
    // Do not call it a visible question mark if the source point
    // is an expansion. A single invocation needs its own proof.
    let span = mir.source_info(call).span;
    if span.macro_backtrace().any(|expn| matches!(expn.kind, ExpnKind::Macro(..))) {
        return hidden::labels(tcx, mir, ends, p, proofs, call, write, failure);
    }
    Some((templates::Phrase::ScopeAfterQuestion { failure, write }, Vec::new()))
}
