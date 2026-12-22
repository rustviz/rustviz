//! With two tests of the same place, a binding from the first
//! successful test can have a single closing dot whichever way the
//! second test goes. Keep both witnesses. Only the words are shared.
use super::*;

pub(super) fn candidate(left: &Proven, right: &Proven) -> bool {
    matches!(
        left.fact(),
        Fact::StorageEnd {
            parameter: false,
            initialized: Some(true),
            ..
        }
    ) && left.fact() == right.fact()
        && [left, right].iter().all(|p| {
            matches!(p.cue(), Some(Cue::All(terms)) if terms.len()==2)
                && p.execution.guard_exits.is_none()
                && p.execution.jump.is_none()
                && p.execution.jump_origin.is_none()
                && p.execution.jump_here.is_none()
                && p.execution.chain_step.is_none()
                && p.execution.bound_returns.is_none()
                && p.execution.bound_exit.is_none()
                && p.execution.branch_description.is_none()
                && p.execution.pattern_choice.is_none()
                && !p.execution.continuation
                && !p.execution.while_pass
                && !p.execution.while_exit
        })
}

pub(super) fn pair<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    left: &Proven,
    right: &Proven,
    proofs: &[Proven],
) -> Option<templates::Phrase> {
    let (Cue::All(a), Cue::All(b)) = (left.cue()?, right.cue()?) else {
        return None;
    };
    let ([first, one], [other, two]) = (a.as_slice(), b.as_slice()) else {
        return None;
    };
    let Cue::Enum {
        choice: Choice::Variant(variant),
        tested: Some(input),
        ..
    } = &first.2
    else {
        return None;
    };
    if first != other
        || input.place().is_none()
        || input.mismatch
        || left.node() != right.node()
        || left.domain.body != right.domain.body
    {
        return None;
    }
    let ends = complementary(mir, left, right, checked_end)?;
    if ends.resource || !ends.complete(mir, None) || input.other != ends.switch {
        return None;
    }
    for (term, p) in [(one, left), (two, right)] {
        let Cue::Enum {
            choice: Choice::Variant(_),
            tested: Some(next),
            ..
        } = &term.2
        else {
            return None;
        };
        let (split, leg) = p.arm()?;
        if split != next.split
            || next.other != input.split
            || input.place()? != next.place()?
            || term.0 != format!("{split:?}")
            || term.1 != format!("{leg:?}")
        {
            return None;
        }
    }
    let end = mir.source_info(ends.points[0]).span;
    if !tcx
        .sess
        .source_map()
        .span_to_snippet(end)
        .is_ok_and(|s| s == "}")
    {
        return None;
    }
    // The common first edge must actually bind this local and reach
    // the second switch. In particular it cannot leave early.
    let test = input.split;
    let TerminatorKind::SwitchInt { targets, .. } = &mir[test.block].terminator().kind else {
        return None;
    };
    if first.0 != format!("{test:?}")
        || targets.all_targets().len() != 2
        || mir.terminator_loc(test.block) != test
        || mir[test.block].is_cleanup
    {
        return None;
    }
    let leg = only(
        targets
            .all_targets()
            .iter()
            .copied()
            .filter(|bb| first.1 == format!("{:?}", bb.start_location())),
    )?;
    let (bind, _) = condition::assignment(mir, ends.place.id.local)?;
    if !proofs.iter().any(|p| {
        p.domain.body == left.domain.body
            && matches!(p.domain.witness,MarkWitness::Point(Cut::At(q)) if q==bind)
            && p.arm() == Some((test, leg.start_location()))
            && p.cue() == Some(&first.2)
            && matches!(p.fact(),Fact::Store{dest,..} if dest==ends.place)
    }) {
        return None;
    }
    if mir[leg].is_cleanup
        || !recheck::must_visit(mir, leg, bind.block)
        || !condition::before(mir, bind, ends.switch)
        || !mir.basic_blocks.dominators().dominates(leg, bind.block)
        || !mir
            .basic_blocks
            .dominators()
            .dominates(bind.block, ends.switch.block)
    {
        return None;
    }
    Some(templates::Phrase::SharedPattern {
        subject: input.place()?.name.clone(),
        variant: variant.clone(),
        test,
        bind,
        split: ends.switch,
    })
}
