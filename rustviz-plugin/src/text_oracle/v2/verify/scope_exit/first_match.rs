//! The first let of a chain binds a reference on Some. A later
//! failure and the end of the body can retire that binding on the
//! same drawn dot. Cover the three possible continuations explicitly.
use super::{
    condition::{assignment, only},
    *,
};
use rustc_hir::{self as hir, ExprKind, LangItem};

fn point(p: &Proven) -> Option<(&Named, Location)> {
    let Fact::StorageEnd {
        place,
        parameter: false,
        initialized: Some(true),
    } = p.fact()
    else {
        return None;
    };
    let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
        return None;
    };
    (place.id.projection.is_empty()
        && place.ty == Category::SharedRef
        && p.execution.phrase.is_none()
        && p.execution.early_exits.is_empty()
        && p.execution.binding_case.is_none()
        && p.execution.bound_returns.is_none()
        && p.both.is_none()
        && p.contrast.is_none()
        && p.capture.is_none()
        && p.expansion.is_none()
        && p.approach.is_none()
        && p.departure.is_none())
    .then_some((place, at))
}

type Split = (Location, BasicBlock, BasicBlock);
fn split<'tcx>(tcx: TyCtxt<'tcx>, mir: &Body<'tcx>, step: &(String, String, Cue)) -> Option<Split> {
    let (start, arrive, cue) = step;
    let (from, discr, targets) = only(mir.basic_blocks.iter_enumerated().filter_map(
        |(bb, block)| {
            let TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else {
                return None;
            };
            let at = mir.terminator_loc(bb);
            (!block.is_cleanup && *start == format!("{at:?}")).then_some((at, discr, targets))
        },
    ))?;
    let (write, op) = assignment(mir, discr.place()?.as_local()?)?;
    if from.block != write.block
        || write.statement_index >= from.statement_index
        || targets.all_targets().len() != 2
    {
        return None;
    }
    let (yes, no) = match (cue, op) {
        (
            Cue::Enum {
                selected,
                source,
                def,
                choice: Choice::Variant(_),
                ..
            },
            Rvalue::Discriminant(v),
        ) if tcx.is_lang_item(*selected, LangItem::OptionSome)
            && source.projection.is_empty()
            && v.as_local() == Some(source.local)
            && *def == format!("{write:?}") =>
        {
            let adt = v.ty(mir, tcx).ty.ty_adt_def()?;
            let target = |kind| {
                adt.discriminants(tcx)
                    .find(|(variant, _)| tcx.is_lang_item(adt.variant(*variant).def_id, kind))
                    .map(|(_, d)| targets.target_for_value(d.val))
            };
            (target(LangItem::OptionSome)?, target(LangItem::OptionNone)?)
        }
        (
            Cue::Comparison {
                value: true,
                definition,
                ..
            },
            Rvalue::BinaryOp(..),
        ) if discr.ty(mir, tcx).is_bool() && *definition == format!("{write:?}") => {
            (targets.target_for_value(1), targets.target_for_value(0))
        }
        _ => return None,
    };
    (yes != no && *arrive == format!("{:?}", yes.start_location())).then_some((from, yes, no))
}

pub(super) fn pair<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    left: &Proven,
    right: &Proven,
    proofs: &[Proven],
) -> Option<templates::Phrase> {
    let (place, end) = point(left)?;
    let (other, failed) = point(right)?;
    let l = place.id.local;
    let Cue::All(steps) = left.cue()? else {
        return None;
    };
    let [first, middle, last] = steps.as_slice() else {
        return None;
    };
    let Cue::Enum { source, .. } = &first.2 else {
        return None;
    };
    if place != other
        || end.block == failed.block
        || right.cue().is_some()
        || right.arm().is_some()
        || !matches!(middle.2, Cue::Comparison { .. })
        || !matches!(last.2, Cue::Enum { .. })
        || storage_ends(mir, l) != BTreeSet::from([end, failed])
        || !mir
            .source_info(end)
            .span
            .source_equal(mir.source_info(failed).span)
    {
        return None;
    }
    let (test, some, _) = split(tcx, mir, first)?;
    let (compare, ok, no) = split(tcx, mir, middle)?;
    let (final_test, matched, missing) = split(tcx, mir, last)?;
    let (bind, rhs) = assignment(mir, l)?;
    let (Rvalue::Use(Operand::Copy(v)) | Rvalue::Use(Operand::Move(v))) = rhs else {
        return None;
    };
    let [ProjectionElem::Downcast(_, variant), ProjectionElem::Field(field, _)] =
        v.projection.as_ref()
    else {
        return None;
    };
    let adt = mir.local_decls[source.local].ty.ty_adt_def()?;
    if v.local != source.local
        || field.index() != 0
        || !tcx.is_lang_item(adt.variant(*variant).def_id, LangItem::OptionSome)
        || !recheck::must_visit(mir, some, bind.block)
        || !condition::before(mir, bind, compare)
        || !recheck::must_visit(mir, no, failed.block)
        || !recheck::must_visit(mir, ok, final_test.block)
        || !recheck::must_visit(mir, missing, failed.block)
        || !recheck::must_visit(mir, matched, end.block)
    {
        return None;
    }
    // Use the spelled receiver only when the method on that local
    // resolves to the same function that supplied the tested Option.
    let (call, method) = only(mir.basic_blocks.iter_enumerated().filter_map(|(k, b)| {
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(target),
            call_source: CallSource::Normal,
            ..
        } = &b.terminator().kind
        else {
            return None;
        };
        (destination.as_local() == Some(source.local) && *target == test.block)
            .then_some((mir.terminator_loc(k), func.const_fn_def()?.0))
    }))?;
    let span = mir.source_info(call).span;
    if !proofs.iter().any(|p| p.domain.body==left.domain.body
        && matches!(p.domain.witness,MarkWitness::Point(Cut::At(q)) if q==bind)
        && matches!(p.fact(),Fact::Store{dest,stored:Some(stored),..} if dest==place && stored.definitions==[call])) {
        return None;
    }
    let owner = mir.source.def_id().as_local()?;
    let sm = tcx.sess.source_map();
    let written = sm.span_to_snippet(span).ok()?;
    let name = written.strip_suffix(".first()")?;
    if name.is_empty()
        || !name.chars().all(|c| c == '_' || c.is_alphanumeric())
        || span.from_expansion()
    {
        return None;
    }
    let e = only(
        tcx.hir_owner_nodes(tcx.local_def_id_to_hir_id(owner).owner)
            .nodes
            .iter()
            .filter_map(|n| {
                let hir::Node::Expr(e) = n.node else {
                    return None;
                };
                let ExprKind::MethodCall(_, recv, [], _) = e.kind else {
                    return None;
                };
                let ExprKind::Path(hir::QPath::Resolved(None, path)) = recv.kind else {
                    return None;
                };
                (matches!(path.res, hir::def::Res::Local(_))
                    && sm.span_to_snippet(e.span).ok()? == written)
                    .then_some(e)
            }),
    )?;
    if !e.span.source_equal(span)
        || tcx.typeck(owner).type_dependent_def_id(e.hir_id) != Some(method)
    {
        return None;
    }
    Some(templates::Phrase::FirstMatch {
        written,
        call,
        test,
        bind,
    })
}
