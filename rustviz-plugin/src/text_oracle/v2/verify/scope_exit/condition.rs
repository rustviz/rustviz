//! Recover the complete condition following one let binding. Each
//! successful ? reaches a boolean switch. A residual must instead
//! reach its own return write and drop of the same local. Follow
//! every false boolean to the same direct end and every true edge
//! to the next test, or to the successful body's end.
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    LangItem,
};
use rustc_span::{hygiene::ExpnKind, DesugaringKind::QuestionMark, Span};

#[derive(PartialEq, Eq, Clone, Debug, Serialize)]
pub(in super::super::super) struct Residual {
    pub expression: u32,
    pub written: String,
    #[serde(serialize_with = "location")]
    pub call: Location,
    #[serde(serialize_with = "location")]
    pub test: Location,
    #[serde(serialize_with = "location")]
    pub exit: Location,
    #[serde(serialize_with = "location")]
    pub success: Location,
    #[serde(serialize_with = "location")]
    pub write: Location,
    #[serde(serialize_with = "location")]
    pub failure: Location,
}

#[derive(PartialEq, Eq, Clone, Debug, Serialize)]
pub(in super::super::super) struct Test {
    #[serde(serialize_with = "location")]
    pub split: Location,
    #[serde(serialize_with = "location")]
    pub yes: Location,
    #[serde(serialize_with = "location")]
    pub no: Location,
    pub question: Option<Residual>,
}

#[derive(PartialEq, Eq, Clone, Debug, Serialize)]
pub(in super::super::super) struct Condition {
    #[serde(serialize_with = "location")]
    pub binding: Location,
    pub tests: Vec<Test>,
    #[serde(serialize_with = "location")]
    pub accepted: Location,
    #[serde(serialize_with = "location")]
    pub storage_end: Location,
    #[serde(serialize_with = "location")]
    pub rejected: Location,
}

#[derive(Clone, Copy)]
struct Part {
    span: Span,
    question: Option<u32>,
}
struct Source {
    pattern: Span,
    found: Vec<Vec<Part>>,
    questions: Vec<Span>,
}

fn parts(e: &hir::Expr<'_>, out: &mut Vec<Part>) -> Option<Span> {
    use hir::ExprKind::*;
    match e.kind {
        DropTemps(inner) => parts(inner, out),
        Let(binding) => Some(binding.pat.span),
        Binary(op, left, right) if op.node == hir::BinOpKind::And => {
            let pattern = parts(left, out)?;
            let span = right.span.source_callsite();
            if span.is_dummy()
                || span.is_empty()
                || span.from_expansion()
                || right
                    .span
                    .macro_backtrace()
                    .any(|x| matches!(x.kind, ExpnKind::Macro(..)))
            {
                return None;
            }
            let question = match right.kind {
                Match(_, _, hir::MatchSource::TryDesugar(_)) => {
                    Some(right.hir_id.local_id.as_u32())
                }
                Path(..) => None,
                Binary(op, ..)
                    if matches!(
                        op.node,
                        hir::BinOpKind::Eq
                            | hir::BinOpKind::Ne
                            | hir::BinOpKind::Gt
                            | hir::BinOpKind::Lt
                            | hir::BinOpKind::Ge
                            | hir::BinOpKind::Le
                    ) =>
                {
                    None
                }
                _ => return None,
            };
            out.push(Part { span, question });
            Some(pattern)
        }
        _ => None,
    }
}
impl<'tcx> Visitor<'tcx> for Source {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        use hir::ExprKind::*;
        if let If(cond, _, _) = e.kind {
            let mut result = vec![];
            if parts(cond, &mut result).is_some_and(|s| s.source_equal(self.pattern)) {
                self.found.push(result);
            }
        }
        if matches!(e.kind, Match(_, _, hir::MatchSource::TryDesugar(_))) {
            self.questions.push(e.span.source_callsite());
        }
        intravisit::walk_expr(self, e);
    }
}

fn only<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let item = it.next()?;
    it.next().is_none().then_some(item)
}

fn assignment<'a, 'tcx>(mir: &'a Body<'tcx>, local: Local) -> Option<(Location, &'a Rvalue<'tcx>)> {
    only(
        mir.basic_blocks
            .iter_enumerated()
            .filter(|(_, data)| !data.is_cleanup)
            .flat_map(|(block, data)| {
                data.statements
                    .iter()
                    .enumerate()
                    .filter_map(move |(statement_index, stmt)| {
                        let StatementKind::Assign(pair) = &stmt.kind else {
                            return None;
                        };
                        (pair.0.as_local() == Some(local)).then_some((
                            Location {
                                block,
                                statement_index,
                            },
                            &pair.1,
                        ))
                    })
            }),
    )
}

fn question<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    part: Part,
    gate: Location,
    early: &Proven,
    failure: Location,
    write: Location,
) -> Option<Residual> {
    let expression = part.question?;
    let written = tcx.sess.source_map().span_to_snippet(part.span).ok()?;
    if written.len() > 42
        || !written.ends_with('?')
        || !written[..written.len() - 1]
            .chars()
            .all(|x| x.is_alphanumeric() || x == '_')
    {
        return None;
    }
    let operation = |at: Location, which| {
        let span = mir.source_info(at).span;
        if span.is_desugaring(QuestionMark)
            && span.source_callsite().source_equal(part.span)
            && !span
                .macro_backtrace()
                .any(|x| matches!(x.kind, ExpnKind::Macro(..)))
        {
            if let TerminatorKind::Call {
                func,
                destination,
                target: Some(target),
                ..
            } = &mir[at.block].terminator().kind
            {
                if tcx.is_lang_item(func.const_fn_def()?.0, which) {
                    return Some((at, destination.as_local()?, *target));
                }
            }
        }
        None
    };
    let (call, result, next) = only(mir.basic_blocks.iter_enumerated().filter_map(|(bb, b)| {
        if b.is_cleanup {
            return None;
        }
        operation(mir.terminator_loc(bb), LangItem::TryTraitBranch)
    }))?;
    let (test, exit) = early.arm()?;
    if mir.terminator_loc(test.block) != test
        || mir.terminator_loc(write.block) != write
        || exit != exit.block.start_location()
        || !recheck::must_visit(mir, next, test.block)
    {
        return None;
    }
    let TerminatorKind::SwitchInt { discr, targets } = &mir[test.block].terminator().kind else {
        return None;
    };
    let (def, Rvalue::Discriminant(place)) = assignment(mir, discr.place()?.as_local()?)? else {
        return None;
    };
    if place.as_local() != Some(result)
        || def.block != test.block
        || def.statement_index >= test.statement_index
    {
        return None;
    }
    let ty::Adt(adt, _) = mir.local_decls[result].ty.kind() else {
        return None;
    };
    let (mut success, mut failed) = (None, None);
    for (variant, d) in adt.discriminants(tcx) {
        let id = adt.variant(variant).def_id;
        let to = targets.target_for_value(d.val).start_location();
        if tcx.is_lang_item(id, LangItem::ControlFlowContinue) {
            success = Some(to)
        } else if tcx.is_lang_item(id, LangItem::ControlFlowBreak) {
            failed = Some(to)
        } else {
            return None;
        }
    }
    let success = success?;
    let (_, dest, back) = operation(write, LangItem::TryTraitFromResidual)?;
    if dest != RETURN_PLACE
        || failed? != exit
        || success == exit
        || !recheck::must_visit(mir, exit.block, write.block)
        || !recheck::must_visit(mir, back, failure.block)
        || !recheck::must_visit(mir, success.block, gate.block)
        || !mir
            .basic_blocks
            .dominators()
            .dominates(write.block, failure.block)
    {
        return None;
    }
    match early.cue()? {
        Cue::Question {
            expression: site,
            call: at,
            written: text,
            line: None,
            success: false,
            ..
        } if *site == expression && *at == call && *text == written => {}
        Cue::All(steps) => {
            let (at, to, cue) = steps.last()?;
            if *at != format!("{test:?}")
                || *to != format!("{exit:?}")
                || !matches!(cue, Cue::Enum{choice:Choice::Residual,source,selected,..}
                    if source.local==result && source.projection.is_empty() && tcx.is_lang_item(*selected,LangItem::ControlFlowBreak))
            {
                return None;
            }
        }
        _ => return None,
    }
    Some(Residual {
        expression,
        written,
        call,
        test,
        exit,
        success,
        write,
        failure,
    })
}

fn boolean<'tcx>(tcx: TyCtxt<'tcx>, mir: &Body<'tcx>, part: Part) -> Option<Test> {
    only(mir.basic_blocks.iter_enumerated().filter_map(|(bb, b)| {
        let TerminatorKind::SwitchInt { discr, targets } = &b.terminator().kind else {
            return None;
        };
        let split = mir.terminator_loc(bb);
        let span = mir.source_info(split).span;
        let yes = targets.target_for_value(1).start_location();
        let no = targets.target_for_value(0).start_location();
        if b.is_cleanup
            || !discr.ty(mir, tcx).is_bool()
            || targets.all_targets().len() != 2
            || yes == no
            || !span.source_callsite().source_equal(part.span)
            || span
                .macro_backtrace()
                .any(|x| matches!(x.kind, ExpnKind::Macro(..)))
        {
            return None;
        }
        Some(Test {
            split,
            yes,
            no,
            question: None,
        })
    }))
}

fn before(mir: &Body<'_>, a: Location, b: Location) -> bool {
    if a.block == b.block {
        return a.statement_index < b.statement_index;
    }
    recheck::must_visit(mir, a.block, b.block)
}

impl Condition {
    fn check<'tcx>(
        tcx: TyCtxt<'tcx>,
        mir: &Body<'tcx>,
        ends: &Ends<'_>,
        residuals: &[(&Proven, Location, Location)],
        prior: bool,
    ) -> Option<Self> {
        let [rejected, accepted] = ends.points;
        let local = ends.place.id.local;
        let LocalInfo::User(BindingForm::Var(var)) = mir.local_decls[local].local_info() else {
            return None;
        };
        if var.pat_span.is_dummy() || var.pat_span.from_expansion() {
            return None;
        }
        let mut src = Source {
            pattern: var.pat_span,
            found: vec![],
            questions: vec![],
        };
        src.visit_body(tcx.hir_maybe_body_owned_by(mir.source.def_id().as_local()?)?);
        let [parts] = src.found.as_slice() else {
            return None;
        };
        let count = parts.iter().filter(|p| p.question.is_some()).count();
        if !(1..=2).contains(&parts.len())
            || count == 0
            || count != residuals.len()
            || src.questions.len() != count + usize::from(prior)
            || prior && parts.len() != 1
        {
            return None;
        }
        let (binding, Rvalue::Use(Operand::Move(_))) = assignment(mir, local)? else {
            return None;
        };
        if !var.pat_span.contains(mir.source_info(binding).span) {
            return None;
        }
        let dom = mir.basic_blocks.dominators();
        // A possible other operand must have a distinct spelling and
        // have already continued before this lifetime starts.
        if prior {
            let earlier = only(
                src.questions
                    .iter()
                    .filter(|s| !s.source_equal(parts[0].span)),
            )?;
            let called = only(mir.basic_blocks.iter_enumerated().filter_map(|(bb, b)| {
                let TerminatorKind::Call { func, .. } = &b.terminator().kind else {
                    return None;
                };
                let span = mir.source_info(mir.terminator_loc(bb)).span;
                (!b.is_cleanup
                    && span.is_desugaring(QuestionMark)
                    && !span
                        .macro_backtrace()
                        .any(|x| matches!(x.kind, ExpnKind::Macro(..)))
                    && span.source_callsite().source_equal(*earlier)
                    && tcx.is_lang_item(func.const_fn_def()?.0, LangItem::TryTraitBranch))
                .then_some(bb)
            }))?;
            if called == binding.block || !dom.dominates(called, binding.block) {
                return None;
            }
        }
        let mut tests = Vec::new();
        let mut from = binding;
        for part in parts {
            let mut test = boolean(tcx, mir, *part)?;
            let at = if part.question.is_some() {
                let op = only(residuals.iter().filter_map(|&(p, failed, write)| {
                    question(tcx, mir, *part, test.split, p, failed, write)
                }))?;
                // Do not transfer a label between two copies of b?.
                let sm = tcx.sess.source_map();
                if src
                    .questions
                    .iter()
                    .filter(|&&s| sm.span_to_snippet(s).ok().as_ref() == Some(&op.written))
                    .count()
                    != 1
                {
                    return None;
                }
                let start = op.call;
                test.question = Some(op);
                start
            } else {
                test.split
            };
            if !(from == at || before(mir, from, at))
                || !dom.dominates(binding.block, at.block)
                || !recheck::must_visit(mir, test.no.block, rejected.block)
            {
                return None;
            }
            from = test.yes;
            tests.push(test);
        }
        if tests.last()?.split != ends.switch
            || !recheck::must_visit(mir, from.block, accepted.block)
            || !dom.dominates(tests.last()?.split.block, accepted.block)
            || !dom.dominates(binding.block, rejected.block)
            || !dom.dominates(binding.block, accepted.block)
            || tests
                .iter()
                .filter_map(|t| t.question.as_ref().map(|q| q.failure))
                .collect::<BTreeSet<_>>()
                != residuals.iter().map(|(_, at, _)| *at).collect()
        {
            return None;
        }
        let TerminatorKind::Drop { target, .. } = mir[accepted.block].terminator().kind else {
            return None;
        };
        Some(Self {
            storage_end: target.start_location(),
            binding,
            tests,
            accepted,
            rejected,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(in super::super::super) enum Outcome {
    Success,
    Finished,
    Resource,
    Negative,
    Positive,
    End,
    Failed,
}

#[derive(PartialEq, Eq, Debug, Clone, Serialize)]
pub(in super::super::super) struct Reading {
    pub condition: Condition,
    pub outcome: Outcome,
}

impl Reading {
    // For an ordinary two-term exit no one question controls the
    // whole path. Only invoke this for an outcome of one operator.
    pub(in super::super::super) fn operand(&self) -> &str {
        &self.condition.tests[0].question.as_ref().unwrap().written
    }
}

fn plain(p: &Proven) -> Option<Location> {
    let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
        return None;
    };
    (p.capture.is_none()
        && p.expansion.is_none()
        && p.both.is_none()
        && p.contrast.is_none()
        && p.departure.is_none()
        && p.approach.is_none()
        && p.execution.phrase.is_none()
        && p.execution.jump.is_none()
        && p.execution.poll.is_none()
        && p.execution.drop_regions.is_empty()
        && !p.execution.moved_string
        && !p.execution.empty_drop
        && p.execution.definite_drop.is_none()
        && p.execution.binding_case.is_none()
        && p.execution.early_exits.is_empty()
        && p.execution.bound_returns.is_none()
        && p.execution.chain_step.is_none()
        && matches!(
            p.execution.scope_contents.as_deref(),
            None | Some(Contents::Unknown)
        )
        && templates::prefix(p).is_none_or(|s| s == "On this path, "))
    .then_some(at)
}

fn direct(p: &Proven) -> Option<&Named> {
    let Fact::Drop {
        place,
        decision: DropDecision::Direct,
        scope_resource: Some(true),
        temporary: false,
        flag: false,
        exit: None,
        leg: None,
        ..
    } = p.fact()
    else {
        return None;
    };
    place.id.projection.is_empty().then_some(place)
}

// A partial move names the two exact fields of a pair. Keep existing
// wording for any other product, projected subject or custom Drop.
fn pair<'tcx>(tcx: TyCtxt<'tcx>, mir: &Body<'tcx>, place: &Named, parts: &OpenProduct) -> bool {
    use crate::facts::EndProjection::Field;
    let ty::Tuple(fields) = mir.local_decls[place.id.local].ty.kind() else {
        return false;
    };
    let [Field(gone)] = parts.skipped.id.projection[..] else {
        return false;
    };
    let [Field(kept)] = parts.retained.id.projection[..] else {
        return false;
    };
    parts.moved
        && fields.len() == 2
        && gone != kept
        && gone < 2
        && kept < 2
        && fields
            .iter()
            .all(|t| t.needs_drop(tcx, mir.typing_env(tcx)))
        && parts.skipped.id.local == place.id.local
        && parts.retained.id.local == place.id.local
        && parts.skipped.name == format!("{}.{gone}", place.name)
        && parts.retained.name == format!("{}.{kept}", place.name)
}

fn group<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    ids: &[usize],
) -> Option<Vec<(usize, templates::Phrase)>> {
    use Outcome::*;
    let &[i, j, ..] = ids else { return None };
    let (left, right) = (&proofs[i], &proofs[j]);
    let place = direct(left)?;
    let rejected = plain(left)?;
    let accepted = plain(right)?;
    let span = mir.source_info(rejected).span;
    if rejected == accepted
        || span.is_dummy()
        || span.from_expansion()
        || !span.source_equal(mir.source_info(accepted).span)
        || ids
            .iter()
            .any(|&id| proofs[id].domain.body != left.domain.body)
    {
        return None;
    }
    let mixed = ids.len() == 3;
    let prior = !mixed && left.arm().is_some();
    if mixed {
        let tail = &proofs[ids[2]];
        let end = plain(tail)?;
        let TerminatorKind::Drop { target, .. } = mir[accepted.block].terminator().kind else {
            return None;
        };
        if !matches!(tail.fact(),Fact::StorageEnd{place:other,initialized:Some(true),parameter:false} if other==place)
            || tail.arm() != right.arm()
            || tail.cue() != right.cue()
            || target.start_location() != end
        {
            return None;
        }
        match right.fact() {
            Fact::Drop {
                place: other,
                decision: DropDecision::Partial { parts },
                flag: false,
                scope_resource: None,
                temporary: false,
                exit: None,
                leg: None,
                ..
            } if other == place && pair(tcx, mir, place, parts) => {}
            Fact::Drop {
                place: other,
                decision: DropDecision::Direct,
                flag: true,
                scope_resource: None,
                temporary: false,
                exit: None,
                leg: None,
                ..
            } if other == place => {}
            _ => return None,
        }
    } else if ids.len() != 2
        || direct(right)? != place
        || left.execution.scope_contents != right.execution.scope_contents
    {
        return None;
    }
    let (switch, _) = right.arm().or_else(|| left.arm())?;
    let ends = Ends {
        place,
        resource: true,
        switch,
        points: [rejected, accepted],
    };
    let mut ids_for_failure = BTreeMap::new();
    let residuals = proofs
        .iter()
        .enumerate()
        .filter_map(|(n, p)| {
            if p.domain.body != left.domain.body {
                return None;
            }
            let (at, write) = after_question::early(p, &ends)?;
            ids_for_failure.insert(at, n);
            Some((p, at, write))
        })
        .collect::<Vec<_>>();
    if !(1..=2).contains(&residuals.len())
        || ids_for_failure.len() != residuals.len()
        || !ends.complete_many(mir, ids_for_failure.keys().copied())
    {
        return None;
    }
    let condition = Condition::check(tcx, mir, &ends, &residuals, prior)?;
    let tests = &condition.tests;
    let last = tests.last()?;
    if tests.len() != if mixed || prior { 1 } else { 2 }
        || (left.arm().is_some() && left.arm() != Some((last.split, last.no)))
        || (right.arm().is_some() && right.arm() != Some((last.split, last.yes)))
        || (mixed && left.arm().is_none())
        || (!mixed && right.arm().is_none())
    {
        return None;
    }
    let phrase = |outcome| {
        templates::Phrase::Condition(Box::new(Reading {
            condition: condition.clone(),
            outcome,
        }))
    };
    if mixed {
        return Some(vec![
            (i, phrase(Negative)),
            (j, phrase(Positive)),
            (ids[2], phrase(End)),
        ]);
    }
    if prior {
        // Only replace a pair of generic prefixes when the residual
        // already identifies the same later operand exactly.
        let q = last.question.as_ref()?;
        let p = &proofs[*ids_for_failure.get(&q.failure)?];
        if !matches!(
            p.cue(),
            Some(Cue::Question {
                success: false,
                prior: Some(_),
                ..
            })
        ) || templates::prefix(p) != Some(format!("When {} fails, ", q.written))
        {
            return None;
        }
        return Some(vec![
            (i, phrase(Success)),
            (j, templates::Phrase::EitherOutcome),
        ]);
    }
    let mut changes = vec![(i, phrase(Finished)), (j, phrase(Resource))];
    if let [Test {
        question: Some(a), ..
    }, Test {
        question: Some(b), ..
    }] = tests.as_slice()
    {
        let earlier = *ids_for_failure.get(&a.failure)?;
        let first = &proofs[earlier];
        let second = &proofs[*ids_for_failure.get(&b.failure)?];
        // The other heading is already specific. Do not lose a more
        // precise qualifier or change which operation it refers to.
        if !matches!(first.cue(), Some(Cue::All(_)))
            || !matches!(second.cue(), Some(Cue::Question { success: false, .. }))
            || templates::prefix(second) != Some(format!("When {} fails, ", b.written))
        {
            return None;
        }
        changes.push((earlier, phrase(Failed)));
    }
    Some(changes)
}

pub(super) fn qualify(
    tcx: TyCtxt<'_>,
    owners: &BTreeMap<u32, hir::def_id::LocalDefId>,
    proofs: &mut [Proven],
) {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (i, p) in proofs.iter().enumerate() {
        groups.entry(p.node).or_default().push(i);
    }
    for ids in groups.values() {
        if !(2..=3).contains(&ids.len())
            || direct(&proofs[ids[0]]).is_none()
            || plain(&proofs[ids[0]]).is_none()
        {
            continue;
        }
        let Some(&owner) = owners.get(&proofs[ids[0]].domain.body.def_index()) else {
            continue;
        };
        let mir = &crate::portable::get_body_with_borrowck_facts(tcx, owner).body;
        if let Some(plan) = group(tcx, mir, proofs, ids) {
            for (i, phrase) in plan {
                proofs[i].execution.phrase = Some(phrase);
            }
        }
    }
}

// The dot on a separate field column is a child of the full drop on
// rejection. Keep its own checked header and scope end. Do not reuse
// the sibling's partial-move sentence on that field.
pub(in super::super) fn component_parent(p: &Proven) -> bool {
    let Some(templates::Phrase::Condition(reading)) = &p.execution.phrase else {
        return false;
    };
    reading.outcome == Outcome::Negative
        && p.execution.scope_end.is_some()
        && direct(p).is_some()
        && p.domain.witness == MarkWitness::Point(Cut::At(reading.condition.rejected))
}
