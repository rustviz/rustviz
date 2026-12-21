//! A condition may finish successfully and still encounter another
//! early return or give up the binding's value before the closing brace.
//! Preserve the existing move and all early writes on their own marks.
use super::*;

#[derive(PartialEq, Eq, Clone, Debug, Serialize)]
pub(super) enum Interior {
    Moved {
        #[serde(serialize_with = "location")]
        read: Location,
        #[serde(serialize_with = "location")]
        call: Location,
    },
    Question(Residual),
    Fields {
        test: String,
        #[serde(serialize_with = "location")]
        borrow: Location,
        #[serde(serialize_with = "location")]
        call: Location,
        #[serde(serialize_with = "location")]
        split: Location,
        #[serde(serialize_with = "locations")]
        moves: Vec<Location>,
    },
}

// A common early drop is admissible only with every incoming edge
// accounted for by one of the two distinct from_residual calls.
pub(super) fn shared(mir: &Body<'_>, first: Location, second: Location, end: Location) -> bool {
    let incoming = |write: Location| {
        let TerminatorKind::Call {
            target: Some(to),
            destination,
            ..
        } = mir[write.block].terminator().kind
        else {
            return None;
        };
        let TerminatorKind::Goto { target } = mir[to].terminator().kind else {
            return None;
        };
        (write == mir.terminator_loc(write.block)
            && destination.as_local() == Some(RETURN_PLACE)
            && target == end.block
            && mir.basic_blocks.predecessors()[to].as_slice() == [write.block])
        .then_some(to)
    };
    let (Some(a), Some(b)) = (incoming(first), incoming(second)) else {
        return false;
    };
    a != b
        && first != second
        && mir.basic_blocks.predecessors()[end.block]
            .iter()
            .copied()
            .collect::<BTreeSet<_>>()
            == BTreeSet::from([a, b])
}

// The lexical end on the accepted path is different from a destructor.
// Require the actual consuming call, its unique moved argument and a
// separate fact at that move. StorageDead by itself proves none of this.
fn consumed<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    ends: &Ends<'_>,
    right: &Proven,
    condition: &Condition,
) -> Option<Interior> {
    let last = condition.tests.last()?;
    let arm = Some((last.split, last.yes));
    if right.arm() != arm
        || right.cue().is_some()
        || !matches!(right.fact(),Fact::StorageEnd{place,parameter:false,initialized:Some(true)} if place==ends.place)
        || plain(right)? != condition.storage_end
    {
        return None;
    }
    let read=only(proofs.iter().filter_map(|p|{
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
        (p.domain.body==right.domain.body && p.arm()==arm
          && matches!(p.fact(),Fact::Consumed{source,resource:true,replaced:false,mutable:false,macro_name:None,expansion_input:None,..} if source==ends.place))
         .then_some(at)
    }))?;
    let StatementKind::Assign(pair) = &mir[read.block].statements.get(read.statement_index)?.kind
    else {
        return None;
    };
    let Rvalue::Use(Operand::Move(place)) = pair.1 else {
        return None;
    };
    let carrier = pair.0.as_local()?;
    let call = mir.terminator_loc(read.block);
    let TerminatorKind::Call {
        func,
        args,
        target: Some(back),
        ..
    } = &mir[call.block].terminator().kind
    else {
        return None;
    };
    let [arg] = args.as_ref() else { return None };
    let Operand::Move(input) = arg.node else {
        return None;
    };
    if read.block != last.yes.block
        || *back != condition.accepted.block
        || !tcx.is_diagnostic_item(rustc_span::sym::mem_drop, func.const_fn_def()?.0)
        || input.as_local() != Some(carrier)
        || assignment(mir, carrier)?.0 != read
        || place.as_local() != Some(ends.place.id.local)
        || mir.source_info(read).span.from_expansion()
        || mir.source_info(call).span.from_expansion()
        || mir.basic_blocks.predecessors()[*back].as_slice() != [call.block]
        || !mir
            .basic_blocks
            .dominators()
            .dominates(last.yes.block, condition.accepted.block)
    {
        return None;
    }
    Some(Interior::Moved { read, call })
}

fn later<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    right: &Proven,
    accepted: Location,
    failed: &Proven,
    at: Location,
    write: Location,
    other: Location,
) -> Option<Residual> {
    let Cue::Question {
        expression,
        call,
        written,
        success: true,
        line: None,
        prior: None,
    } = right.cue()?
    else {
        return None;
    };
    let Cue::Question {
        expression: id,
        call: next,
        written: text,
        success: false,
        line: None,
        prior: None,
    } = failed.cue()?
    else {
        return None;
    };
    let span = mir.source_info(*call).span.source_callsite();
    if expression != id
        || next != call
        || written != text
        || span.from_expansion()
        || templates::prefix(right) != Some(format!("When {written} succeeds, "))
        || templates::prefix(failed) != Some(format!("When {written} fails, "))
        || !shared(mir, write, other, at)
    {
        return None;
    }
    let part = Part {
        question: Some(*expression),
        span,
    };
    let op = question(
        tcx,
        mir,
        part,
        accepted,
        failed,
        at,
        write,
        false,
        Some(other),
    )?;
    (right.arm() == Some((op.test, op.success)) && op.call == *call).then_some(op)
}

pub(super) fn group<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    ids: &[usize],
) -> Option<Vec<(usize, templates::Phrase)>> {
    use Outcome::*;
    let &[i, j] = ids else { return None };
    let (left, right) = (&proofs[i], &proofs[j]);
    let place = direct(left)?;
    let rejected = plain(left)?;
    if left.domain.body != right.domain.body || left.arm().is_some() || left.cue().is_some() {
        return None;
    }
    let moved = matches!(right.fact(), Fact::StorageEnd { .. });
    let (accepted, switch) = if moved {
        let end = plain(right)?;
        let point=only(direct_drops(mir,place.id.local).into_iter().filter(|at|
            matches!(mir[at.block].terminator().kind,TerminatorKind::Drop{target,..} if target.start_location()==end)))?;
        (point, right.arm()?.0)
    } else {
        if direct(right)? != place
            || left.execution.scope_contents != right.execution.scope_contents
        {
            return None;
        }
        let Cue::Question {
            call,
            success: true,
            ..
        } = right.cue()?
        else {
            return None;
        };
        // The boolean just before the body must select this very call.
        let from = only(mir.basic_blocks.predecessors()[call.block].iter().copied())?;
        (named_point(right)?, mir.terminator_loc(from))
    };
    let span = mir.source_info(rejected).span;
    if span.is_dummy()
        || span.from_expansion()
        || !span.source_equal(mir.source_info(accepted).span)
    {
        return None;
    }
    let ends = Ends {
        place,
        resource: true,
        switch,
        points: [rejected, accepted],
    };
    let mut early = Vec::new();
    let mut writes = BTreeMap::new();
    let mut physical = BTreeSet::new();
    for (index, p) in proofs.iter().enumerate() {
        if p.domain.body != left.domain.body {
            continue;
        }
        if let Some((at, write)) = after_question::early(p, &ends) {
            if p.departure != Some(write) || writes.insert(write, index).is_some() {
                return None;
            }
            physical.insert(at);
            early.push((p, at, write));
        }
    }
    if !(1..=2).contains(&physical.len()) || !ends.complete_many(mir, physical.iter().copied()) {
        return None;
    }
    let inside = if moved {
        if early.len() != physical.len() {
            return None;
        }
        None
    } else {
        if early.len() != 3 || physical.len() != 2 {
            return None;
        }
        let k = only(early.iter().enumerate().filter_map(|(n, (p, _, _))| {
            matches!(p.cue(), Some(Cue::Question { success: false, .. })).then_some(n)
        }))?;
        let (p, end, write) = early.remove(k);
        let other = only(
            early
                .iter()
                .filter_map(|(_, x, w)| (*x == end).then_some(*w)),
        )?;
        Some(later(tcx, mir, right, accepted, p, end, write, other)?)
    };
    let mut condition = Condition::check(tcx, mir, &ends, &early, false, inside.as_ref())?;
    if condition.tests.len() != 2 || condition.qualified_line.is_some() {
        return None;
    }
    let repeated = !condition.occurrences.is_empty();
    condition.interior = Some(Box::new(if let Some(op) = inside {
        let last = condition.tests.last()?.question.as_ref()?;
        if !repeated || last.failure != op.failure || last.written == op.written {
            return None;
        }
        Interior::Question(op)
    } else {
        if !repeated && early.len() != 1 {
            return None;
        }
        consumed(tcx, mir, proofs, &ends, right, &condition)?
    }));
    let phrase = |outcome| {
        templates::Phrase::Condition(Box::new(Reading {
            condition: condition.clone(),
            outcome,
        }))
    };
    let mut edits = if moved {
        vec![(i, phrase(Rejected)), (j, phrase(Spent))]
    } else {
        vec![(i, phrase(AfterBody)), (j, phrase(Resource))]
    };
    if repeated {
        let [first, last] = condition.tests.as_slice() else {
            return None;
        };
        let a = *writes.get(&first.question.as_ref()?.write)?;
        let b = *writes.get(&last.question.as_ref()?.write)?;
        let (one, two) = (&proofs[a], &proofs[b]);
        let on = |node| proofs.iter().filter(|p| p.node == node).count();
        if one.node == two.node
            || on(one.node) != 1
            || on(two.node) != if moved { 1 } else { 2 }
            || !matches!(one.cue(), Some(Cue::All(_)))
            || two.cue().is_some()
            || one.execution.early_exits[0].0 != two.execution.early_exits[0].0
        {
            return None;
        }
        if !moved {
            let store = only(proofs.iter().filter(|p| {
                p.node == two.node
                    && matches!(p.fact(),Fact::Store{
                dest,origin:Some(StoreOrigin::OwnedString),stored:Some(value),..
            } if dest==place && value.mode==Pass::Move && value.read==condition.binding)
            }))?;
            if store.domain.body != left.domain.body
                || !matches!(store.cue(),Some(Cue::Enum{selected,..}) if tcx.is_lang_item(*selected,LangItem::OptionSome))
            {
                return None;
            }
        }
        edits.push((a, phrase(if moved { EitherFailure } else { FirstFailure })));
        edits.push((b, phrase(if moved { EitherFailure } else { SecondFailure })));
    }
    Some(edits)
}

// The promised end of the function must really be its tail expression.
pub(super) fn terminal<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    pattern: Span,
    inside: Span,
    id: u32,
) -> bool {
    fn check<'tcx>(
        tcx: TyCtxt<'tcx>,
        mir: &Body<'tcx>,
        pattern: Span,
        inside: Span,
        id: u32,
    ) -> Option<()> {
        let body = tcx.hir_maybe_body_owned_by(mir.source.def_id().as_local()?)?;
        let mut expr = body.value;
        loop {
            match expr.kind {
                hir::ExprKind::Block(b, _) if b.stmts.is_empty() => expr = b.expr?,
                hir::ExprKind::DropTemps(t) => expr = t,
                _ => break,
            }
        }
        let hir::ExprKind::If(cond, yes, Some(_)) = expr.kind else {
            return None;
        };
        if !parts(cond, &mut Vec::new())?.source_equal(pattern) || !yes.span.contains(inside) {
            return None;
        }
        let hir::ExprKind::Block(block, _) = yes.kind else {
            return None;
        };
        let [stmt] = block.stmts else { return None };
        let hir::StmtKind::Let(binding) = stmt.kind else {
            return None;
        };
        let q = binding.init?;
        (matches!(
            q.kind,
            hir::ExprKind::Match(_, _, hir::MatchSource::TryDesugar(_))
        ) && q.span.source_callsite().source_equal(inside)
            && q.hir_id.local_id.as_u32() == id)
            .then_some(())
    }
    check(tcx, mir, pattern, inside, id).is_some()
}

// When the accepted body selects between two different moves, keep
// the field checks and distinguish the two arms by the written test.
pub(super) fn field_moves<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    record: &Proven,
    place: &Named,
    condition: &Condition,
) -> Option<Interior> {
    use crate::facts::EndProjection::Field;
    let [outer] = condition.tests.as_slice() else {
        return None;
    };
    let Fact::Drop {
        decision: DropDecision::ConditionalFields { field_flag },
        ..
    } = record.fact()
    else {
        return None;
    };
    let local = place.id.local;
    let ty::Tuple(fields) = mir.local_decls[local].ty.kind() else {
        return None;
    };
    if fields.len() != 2
        || !fields
            .iter()
            .all(|t| t.needs_drop(tcx, mir.typing_env(tcx)))
        || field_flag.local != local
        || !matches!(field_flag.projection[..], [Field(0)])
    {
        return None;
    }
    // Both bits may vary. Each needs its own checked, projected
    // destructor behind the corresponding runtime flag.
    let [zero, one] = record.execution.parts.as_slice() else {
        return None;
    };
    if zero.guard.is_none()
        || one.guard.is_none()
        || zero.guard == one.guard
        || zero.block == one.block
        || zero.place != *field_flag
    {
        return None;
    }
    for (n, p) in [zero, one].into_iter().enumerate() {
        if p.action != PartAction::DropIfSet
            || p.place.local != local
            || !matches!(p.place.projection[..],[Field(i)] if i==n)
            || p.name != format!("{}.{n}", place.name)
        {
            return None;
        }
    }
    let call = mir.terminator_loc(outer.yes.block);
    let TerminatorKind::Call {
        args,
        func,
        destination,
        target: Some(next),
        ..
    } = &mir[call.block].terminator().kind
    else {
        return None;
    };
    let at = mir.source_info(call).span;
    if at.from_expansion()
        || at.is_dummy()
        || tcx.item_name(func.const_fn_def()?.0).as_str() != "is_empty"
    {
        return None;
    }
    let test = tcx.sess.source_map().span_to_snippet(at).ok()?;
    if test != format!("{}.0.is_empty()", place.name) {
        return None;
    }
    let [arg] = args.as_ref() else { return None };
    let (borrow, Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Shared, root)) =
        assignment(mir, arg.node.place()?.as_local()?)?
    else {
        return None;
    };
    let [ProjectionElem::Field(first, _)] = root.projection[..] else {
        return None;
    };
    if first.index() != 0
        || root.local != local
        || borrow.block != call.block
        || borrow.statement_index >= call.statement_index
    {
        return None;
    }
    let split = mir.terminator_loc(*next);
    let TerminatorKind::SwitchInt { discr, targets } = &mir[*next].terminator().kind else {
        return None;
    };
    if split.statement_index != 0
        || !discr.ty(mir, tcx).is_bool()
        || discr.place()?.as_local()? != destination.as_local()?
        || targets.all_targets().len() != 2
        || targets.target_for_value(0) == targets.target_for_value(1)
    {
        return None;
    }
    let arm = Some((outer.split, outer.yes));
    let loan = only(proofs.iter().filter_map(|p| {
        let Fact::Borrow {
            loan,
            to:
                Some(Destination::Call {
                    callee,
                    argument: 1,
                    at,
                    ..
                }),
            ..
        } = p.fact()
        else {
            return None;
        };
        (p.domain.body == record.domain.body
            && p.arm() == arm
            && p.domain.witness == MarkWitness::Point(Cut::At(borrow))
            && loan.kind == LoanKind::Shared
            && loan.source.id == *field_flag
            && loan.issue == format!("{borrow:?}")
            && callee == "is_empty"
            && *at == format!("{call:?}"))
        .then_some(loan)
    }))?;
    only(proofs.iter().filter(|p| {
        p.domain.body == record.domain.body
            && p.arm() == arm
            && p.domain.witness == MarkWitness::Edge(call, split)
            && matches!(p.fact(),Fact::End{loan:x,returning:Some(CallEnd::Named(callee)),..}
                if x==loan && callee=="is_empty")
    }))?;
    let mut moves = vec![];
    for tag in [1, 0] {
        let leg = targets.target_for_value(tag);
        let read = only(
            mir[leg]
                .statements
                .iter()
                .enumerate()
                .filter_map(|(index, stmt)| {
                    let StatementKind::Assign(x) = &stmt.kind else {
                        return None;
                    };
                    let Rvalue::Use(Operand::Move(from)) = x.1 else {
                        return None;
                    };
                    let [ProjectionElem::Field(f, _)] = from.projection[..] else {
                        return None;
                    };
                    (from.local == local && f.index() == tag as usize).then_some(Location {
                        block: leg,
                        statement_index: index,
                    })
                }),
        )?;
        // Only an assignment of the moved temporary to the result,
        // disposal of that temporary and a straight jump may follow.
        let TerminatorKind::Drop {
            place: tmp,
            target,
            replace: false,
            ..
        } = mir[leg].terminator().kind
        else {
            return None;
        };
        let step = mir.terminator_loc(leg);
        let StatementKind::Assign(value) = &mir[leg].statements.get(read.statement_index + 1)?.kind
        else {
            return None;
        };
        let Rvalue::Aggregate(_, args) = &value.1 else {
            return None;
        };
        let Operand::Move(arg) = only(args.iter())? else {
            return None;
        };
        if step.statement_index != read.statement_index + 2
            || value.0.as_local() != Some(RETURN_PLACE)
            || assignment(mir, tmp.as_local()?)?.0 != read
            || *arg != tmp
            || !matches!(mir[target].terminator().kind,TerminatorKind::Goto{target:join} if join==condition.accepted.block)
            || mir[target]
                .statements
                .iter()
                .chain(&mir[condition.accepted.block].statements)
                .any(|s| !matches!(s.kind, StatementKind::StorageDead(_)))
            || !recheck::must_visit(mir, leg, condition.accepted.block)
            || mir.basic_blocks.predecessors()[leg].as_slice() != [split.block]
            || !proofs.iter().any(|p| {
                p.domain.body == record.domain.body
                    && p.domain.witness == MarkWitness::Point(Cut::At(read))
                    && p.arm() == Some((split, leg.start_location()))
                    && matches!(p.fact(),Fact::Move{source,..} if source.id.local==local
                    && matches!(source.id.projection[..],[Field(n)] if n==tag as usize))
            })
        {
            return None;
        }
        moves.extend([leg.start_location(), read]);
    }
    Some(Interior::Fields {
        test,
        borrow,
        call,
        split,
        moves,
    })
}

// For a pair reached by two tests, the last true edge must move
// precisely the field that the later open drop omits. The two false
// paths have already been checked against the same whole drop.
pub(super) fn partial(
    mir: &Body<'_>,
    proofs: &[Proven],
    record: &Proven,
    condition: &Condition,
) -> Option<()> {
    let [first, last] = condition.tests.as_slice() else {
        return None;
    };
    if first.split == last.split || first.no == last.no {
        return None;
    }
    let arm = Some((last.split, last.yes));
    let Fact::Drop {
        place,
        decision: DropDecision::Partial { parts },
        ..
    } = record.fact()
    else {
        return None;
    };
    let [run] = record.execution.parts.as_slice() else {
        return None;
    };
    if run.action != PartAction::Drop
        || run.guard.is_some()
        || run.place != parts.retained.id
        || run.name != parts.retained.name
        || record.arm() != arm
    {
        return None;
    }
    let read = only(proofs.iter().filter_map(|p| {
        let MarkWitness::Point(Cut::AfterNormal(at)) = p.domain.witness else {
            return None;
        };
        (p.domain.body == record.domain.body
            && p.arm() == arm
            && matches!(p.fact(),Fact::PartTaken{place:owner,part,temporary:false,..}
                if owner==place && part==&parts.skipped))
        .then_some(at)
    }))?;
    let StatementKind::Assign(pair) = &mir[read.block].statements.get(read.statement_index)?.kind
    else {
        return None;
    };
    let Rvalue::Use(Operand::Move(from)) = pair.1 else {
        return None;
    };
    let [ProjectionElem::Field(f, _)] = from.projection[..] else {
        return None;
    };
    (read.block==last.yes.block && from.local==place.id.local
        && matches!(parts.skipped.id.projection[..],[crate::facts::EndProjection::Field(n)] if n==f.index())
        && !mir.source_info(read).span.from_expansion()
        && recheck::must_visit(mir,read.block,condition.accepted.block)
        && proofs.iter().any(|p|p.domain.body==record.domain.body && p.arm()==arm
            && p.domain.witness==MarkWitness::Point(Cut::At(read))
            && matches!(p.fact(),Fact::Move{source,..} if source==&parts.skipped))).then_some(())
}
