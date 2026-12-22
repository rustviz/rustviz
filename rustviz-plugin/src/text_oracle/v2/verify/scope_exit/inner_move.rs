//! A conditional drop on the successful side of `if let ... && b?`
//! does not mean the preceding move happened on every successful visit.
//! Join the proof of that test to the inner switch and its actual operand.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(in super::super::super::super) struct GuardedMove {
    pub question: String,
    pub tested: Named,
    pub value: bool,
    pub condition: Condition,
    #[serde(serialize_with = "location")]
    copied: Location,
    #[serde(serialize_with = "location")]
    split: Location,
    #[serde(serialize_with = "location")]
    taken: Location,
}

fn inner_test<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    drop: &Proven,
    condition: &Condition,
    p: &Proven,
) -> Option<GuardedMove> {
    let [test] = condition.tests.as_slice() else {
        return None;
    };
    let question = test.question.as_ref()?;
    let Fact::Drop {
        place, flag: true, ..
    } = drop.fact()
    else {
        return None;
    };
    let Fact::Consumed { source, .. } = p.fact() else {
        return None;
    };
    if p.domain.body != drop.domain.body
        || source != place
        || !condition.occurrences.is_empty()
        || p.cue().is_some()
        || p.execution.guarded_move.is_some()
        || templates::prefix(p).as_deref() != Some("On this path, ")
    {
        return None;
    }
    let at = named_point(p)?;
    let (split, taken) = p.arm()?;
    let block = &mir[split.block];
    let TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else {
        return None;
    };
    if split != mir.terminator_loc(split.block)
        || split.block != test.yes.block
        || taken != at.block.start_location()
        || taken.block == split.block
        || test.no.block == taken.block
        || test.yes.block == test.no.block
        || !mir
            .basic_blocks
            .dominators()
            .dominates(split.block, taken.block)
        || block.is_cleanup
        || mir[taken.block].is_cleanup
        || !discr.ty(mir, tcx).is_bool()
    {
        return None;
    }
    let value = targets.target_for_value(1) == taken.block;
    if (targets.target_for_value(0) == taken.block) == value {
        return None;
    }
    // rustc implements `if !c` by selecting the zero edge. Read the
    // switch itself and the proved source copy, never the text of the if.
    let copied = Location {
        block: split.block,
        statement_index: split.statement_index.checked_sub(1)?,
    };
    let StatementKind::Assign(a) = &block.statements[copied.statement_index].kind else {
        return None;
    };
    let Rvalue::Use(Operand::Copy(src)) = a.1 else {
        return None;
    };
    if Some(a.0) != discr.place()
        || a.0.as_local().is_none()
        || src.as_local().is_none()
        || !src.ty(mir, tcx).ty.is_bool()
        || mir.source_info(copied).span.from_expansion()
    {
        return None;
    }
    let id = PlaceId::new(tcx, src);
    let tested = only(proofs.iter().filter_map(|copy| {
        if copy.domain.body != p.domain.body
            || !matches!(copy.domain.witness,
            MarkWitness::Point(Cut::At(here)) if here==copied)
        {
            return None;
        }
        let Fact::Copy { source, .. } = copy.fact() else {
            return None;
        };
        (source.id == id).then_some(source)
    }))?;
    Some(GuardedMove {
        question: question.written.clone(),
        tested: tested.clone(),
        value,
        condition: condition.clone(),
        copied,
        split,
        taken,
    })
}

pub(super) fn qualify<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &mut [Proven],
    drop: usize,
    condition: &Condition,
) {
    if !matches!(proofs[drop].fact(), Fact::Drop { flag: true, .. }) {
        return;
    }
    for i in 0..proofs.len() {
        let Some(inner) = inner_test(tcx, mir, proofs, &proofs[drop], condition, &proofs[i]) else {
            continue;
        };
        let p = &mut proofs[i];
        p.execution.guarded_move = Some(Box::new(inner));
        let (full, short) = templates::render(p);
        if [full, short]
            .iter()
            .any(|s| s.split_whitespace().count() > 25)
        {
            p.execution.guarded_move = None;
        }
    }
}
