//! Recover the complete condition following one let binding. Each
//! successful ? reaches a boolean switch. A residual must instead
//! reach its own return write and drop of the same local. Follow
//! every false boolean to the same direct end and every true edge
//! to the next test, or to the successful body's end.
use super::*;
#[path = "body.rs"]
mod body;
#[path = "inner_move.rs"]
mod inner_move;
pub(in super::super::super) use inner_move::GuardedMove;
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
    #[serde(skip_serializing_if = "Option::is_none")]
    interior: Option<Box<body::Interior>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub occurrences: Vec<Occurrence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualified_line: Option<usize>,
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

pub(super) fn only<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let item = it.next()?;
    it.next().is_none().then_some(item)
}

pub(super) fn assignment<'a, 'tcx>(mir: &'a Body<'tcx>, local: Local) -> Option<(Location, &'a Rvalue<'tcx>)> {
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
    repeated: bool,
    second_write: Option<Location>,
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
        || !(mir
            .basic_blocks
            .dominators()
            .dominates(write.block, failure.block)
            || second_write.is_some_and(|other| body::shared(mir, write, other, failure)))
    {
        return None;
    }
    match early.cue() {
        Some(Cue::Question {
            expression: site,
            call: at,
            written: text,
            line,
            success: false,
            ..
        }) if *site == expression
            && *at == call
            && *text == written
            && (repeated || line.is_none()) => {}
        None if repeated => {}
        Some(Cue::All(steps)) => {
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

pub(super) fn before(mir: &Body<'_>, a: Location, b: Location) -> bool {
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
        following: Option<&Residual>,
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
        if let Some(op) = following {
            let inside = src.questions.pop()?;
            if prior
                || !inside.source_equal(mir.source_info(op.call).span.source_callsite())
                || parts.last()?.span.hi() >= inside.lo()
                || !body::terminal(tcx, mir, var.pat_span, inside, op.expression)
            {
                return None;
            }
        }
        let count = parts.iter().filter(|p| p.question.is_some()).count();
        if !(1..=3).contains(&parts.len())
            || parts.len() == 3 && !matches!(count, 1 | 3)
            || count == 0
            || count != residuals.len()
            || src.questions.len() != count + usize::from(prior)
            || prior && parts.len() != 1
        {
            return None;
        }
        let (binding, read) = assignment(mir, local)?;
        if !matches!(
            (ends.resource, read),
            (true, Rvalue::Use(Operand::Move(_))) | (false, Rvalue::Use(Operand::Copy(_)))
        ) {
            return None;
        };
        if !var.pat_span.contains(mir.source_info(binding).span) {
            return None;
        }
        let dom = mir.basic_blocks.dominators();
        // A prior question must have continued before this lifetime began.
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
                let sm = tcx.sess.source_map();
                let name = sm.span_to_snippet(part.span).ok()?;
                let repeated = src
                    .questions
                    .iter()
                    .filter(|&&s| sm.span_to_snippet(s).ok().as_ref() == Some(&name))
                    .count()
                    > 1;
                let op = only(residuals.iter().filter_map(|&(p, failed, write)| {
                    let shared = following
                        .filter(|op| op.failure == failed)
                        .map(|op| op.write);
                    question(
                        tcx, mir, *part, test.split, p, failed, write, repeated, shared,
                    )
                }))?;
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
            || !recheck::must_visit(
                mir,
                from.block,
                following.map_or(accepted.block, |op| op.call.block),
            )
            || following.is_some_and(|op| {
                !dom.dominates(op.success.block, accepted.block)
                    || !dom.dominates(from.block, op.call.block)
            })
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
        let storage_end = if ends.resource {
            let TerminatorKind::Drop { target, .. } = mir[accepted.block].terminator().kind else {
                return None;
            };
            target.start_location()
        } else {
            accepted
        };
        let occurrences = occurrences(tcx, mir, &src.questions, binding, &tests, prior)?;
        let mut qualified_line = None;
        if !occurrences.is_empty() {
            let first = tests.first()?.question.as_ref()?;
            let (_, p) = only(
                residuals
                    .iter()
                    .filter_map(|(p, at, _)| (*at == first.failure).then_some((*at, *p))),
            )?;
            let line = p.execution.early_exits.first()?.0;
            if prior && occurrences[0].operand != occurrences[1].operand {
                let sm = tcx.sess.source_map();
                let row = |x: Span| sm.lookup_char_pos(x.lo()).line;
                if row(src.questions[0]) == row(src.questions[1]) {
                    return None;
                }
                qualified_line = Some(line);
            } else if !prior && tests.len() == 2 {
                let last = tests.last()?.question.as_ref()?;
                let l = only(residuals.iter().filter_map(|(p, at, _)| {
                    (*at == last.failure).then_some(p.execution.early_exits.first()?.0)
                }))?;
                if l != line {
                    qualified_line = Some(line)
                }
            }
        }
        Some(Self {
            interior: None,
            qualified_line,
            occurrences,
            storage_end,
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
    CopyCondition,
    CopyEnd,
    Second,
    LineFailure,
    LaterLine,
    FirstFailure,
    SecondFailure,
    ThirdFailure,
    AfterBody,
    Rejected,
    Spent,
}

#[derive(PartialEq, Eq, Debug, Clone, Serialize)]
pub(in super::super::super) struct Reading {
    pub condition: Condition,
    pub outcome: Outcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guarded_move: Option<Box<GuardedMove>>,
}

impl Reading {
    pub(in super::super::super) fn guard(&self) -> Option<&str> {
        match self.condition.interior.as_deref() {
            Some(body::Interior::Fields { test, .. }) => Some(test),
            _ => None,
        }
    }
    // For an ordinary multi-term exit no one question controls the
    // whole path. Only invoke this for an outcome of one operator.
    pub(in super::super::super) fn operand(&self) -> &str {
        &self
            .condition
            .tests
            .iter()
            .find_map(|t| t.question.as_ref())
            .unwrap()
            .written
    }
}

fn plain(p: &Proven) -> Option<Location> {
    if templates::prefix(p).is_some_and(|s| s != "On this path, ") {
        return None;
    }
    named_point(p)
}
fn named_point(p: &Proven) -> Option<Location> {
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
        ))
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
            Fact::Drop {
                place: other,
                decision: DropDecision::ConditionalFields { .. },
                flag: false,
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
    if !(1..=3).contains(&residuals.len())
        || ids_for_failure.len() != residuals.len()
        || !ends.complete_many(mir, ids_for_failure.keys().copied())
    {
        return None;
    }
    let mut condition = Condition::check(tcx, mir, &ends, &residuals, prior, None)?;
    if mixed
        && matches!(
            right.fact(),
            Fact::Drop {
                decision: DropDecision::ConditionalFields { .. },
                ..
            }
        )
    {
        condition.interior = Some(Box::new(body::field_moves(
            tcx, mir, proofs, right, place, &condition,
        )?));
    }
    let tests = &condition.tests;
    let combined = mixed
        && tests.len() == 2
        && tests.iter().all(|t| t.question.is_some())
        && condition.occurrences.is_empty()
        && left.arm().is_none()
        && right.arm().is_some()
        && matches!(
            right.fact(),
            Fact::Drop {
                decision: DropDecision::Partial { .. },
                ..
            }
        );
    if combined {
        body::partial(mir, proofs, right, &condition)?;
    }
    let last = tests.last()?;
    if if (mixed && !combined) || prior {
        tests.len() != 1
    } else {
        !(2..=3).contains(&tests.len())
    } || (left.arm().is_some() && left.arm() != Some((last.split, last.no)))
        || (right.arm().is_some() && right.arm() != Some((last.split, last.yes)))
        || (mixed && !combined && left.arm().is_none())
        || (!mixed && right.arm().is_none())
    {
        return None;
    }
    let phrase = |outcome| {
        templates::Phrase::Condition(Box::new(Reading {
            condition: condition.clone(),
            outcome,
            guarded_move: None,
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
        if !condition.occurrences.is_empty() {
            let Cue::Question {
                line: Some(line),
                success: false,
                prior: Some(_),
                ..
            } = p.cue()?
            else {
                return None;
            };
            if templates::prefix(p) != Some(format!("When {} on L{} fails, ", q.written, line)) {
                return None;
            }
            let role = if let Some(l) = condition.qualified_line {
                if l != *line {
                    return None;
                }
                LaterLine
            } else {
                Second
            };
            return Some(vec![
                (i, phrase(role)),
                (j, templates::Phrase::EitherOutcome),
            ]);
        }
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
    // A single question in a three-part condition still needs a
    // named failure. With several equal spellings the proof must
    // identify every call and the exact failure dot for each.
    if !condition.occurrences.is_empty() {
        let mut sites = Vec::new();
        let mut nodes = BTreeSet::new();
        for (at, test) in tests.iter().enumerate() {
            let op = test.question.as_ref()?;
            let n = *ids_for_failure.get(&op.failure)?;
            let p = &proofs[n];
            if !nodes.insert(p.node)
                || proofs.iter().filter(|q| q.node == p.node).count() != 1
                || (at == 0 && !matches!(p.cue(), Some(Cue::All(_))))
            {
                return None;
            }
            sites.push((n, p.execution.early_exits.first()?.0));
        }
        let (first, row) = sites[0];
        if let [_, (other, line)] = sites.as_slice() {
            if row != *line {
                // Already-specific second heading on a different line.
                let later = &proofs[*other];
                let Cue::Question {
                    line: Some(named),
                    success: false,
                    ..
                } = later.cue()?
                else {
                    return None;
                };
                if *named != *line
                    || templates::prefix(later)
                        != Some(format!(
                            "When {} on L{} fails, ",
                            condition.occurrences[1].written, line
                        ))
                {
                    return None;
                }
                changes.push((first, phrase(LineFailure)));
                return Some(changes);
            }
        }
        if sites
            .iter()
            .skip(1)
            .any(|&(i, l)| l != row || proofs[i].cue().is_some())
        {
            return None;
        }
        // The operands may have identical spellings. Each drop has
        // its own residual and dot, identified above by its failure
        // site in HIR test order, independently of SVG node order.
        for ((n, _), outcome) in sites.into_iter().zip([FirstFailure, SecondFailure, ThirdFailure]) {
            changes.push((n, phrase(outcome)));
        }
        return Some(changes);
    }
    if tests.len() == 3 {
        let op = only(tests.iter().filter_map(|t| t.question.as_ref()))?;
        let n = *ids_for_failure.get(&op.failure)?;
        if !matches!(proofs[n].cue(), Some(Cue::All(_))) {
            return None;
        }
        changes.push((n, phrase(Failed)));
    }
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

// The plan for one dot with both ends, worded for a dot each.
fn each_alone(mut plan: Vec<(usize, templates::Phrase)>) -> Option<Vec<(usize, templates::Phrase)>> {
    let [(_, templates::Phrase::Condition(a)), (_, templates::Phrase::Condition(b)), ..] = &mut plan[..] else {
        return None;
    };
    (a.outcome, b.outcome) = match (&a.outcome, &b.outcome) {
        (Outcome::Finished, Outcome::Resource) => (Outcome::Rejected, Outcome::Spent),
        (Outcome::Negative, Outcome::Positive) | (Outcome::Rejected, Outcome::Spent) => return Some(plan),
        _ => return None,
    };
    Some(plan)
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
    // The rejected end can have a dot of its own, beside the way that
    // goes on. The two dots then share one checked condition.
    let mut shared: Vec<_> = groups.values().cloned().collect();
    for one in groups.values().filter(|ids| ids.len() == 1) {
        let p = &proofs[one[0]];
        let Some(place) = direct(p).filter(|_| plain(p).is_some()) else {
            continue;
        };
        shared.extend(groups.values().filter(|ids| ids.len() < 3 && *ids != one).filter(|ids| {
            let q = &proofs[ids[0]];
            q.domain.body == p.domain.body
                && matches!(q.fact(), Fact::Drop { place: other, .. } | Fact::StorageEnd { place: other, .. } if other == place)
        }).map(|ids| [&one[..], ids].concat()));
    }
    for ids in &shared {
        if !(2..=3).contains(&ids.len()) {
            continue;
        }
        let apart = proofs[ids[0]].node != proofs[ids[1]].node;
        let first = &proofs[ids[0]];
        let copy = matches!(
            first.fact(),
            Fact::StorageEnd {
                parameter: false,
                initialized: Some(true),
                ..
            }
        ) && ids.len() == 3
            && !first.execution.early_exits.is_empty();
        if !copy && (direct(first).is_none() || plain(first).is_none()) {
            continue;
        }
        let Some(&owner) = owners.get(&proofs[ids[0]].domain.body.def_index()) else {
            continue;
        };
        let mir = &crate::portable::get_body_with_borrowck_facts(tcx, owner).body;
        let plan = if copy {
            copy_ends(tcx, mir, proofs, ids)
        } else {
            group(tcx, mir, proofs, ids).or_else(|| body::group(tcx, mir, proofs, ids))
        };
        // Half of a joint sentence says nothing on a dot of its own.
        let plan = if apart { plan.and_then(each_alone) } else { plan };
        if let Some(plan) = plan {
            for (i, mut phrase) in plan {
                if let templates::Phrase::Condition(reading) = &mut phrase {
                    if reading.outcome == Outcome::Positive {
                        reading.guarded_move =
                            inner_move::qualify(tcx, mir, proofs, i, &reading.condition);
                    }
                }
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

// A Copy binding has no drop on any path. Its three endpoints can
// instead be three StorageDead statements on the same dot. Preserve
// the residual and use one sentence for the two ordinary records.
fn copy_ends<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    ids: &[usize],
) -> Option<Vec<(usize, templates::Phrase)>> {
    let &[a, b, c] = ids else { return None };
    let [early, yes, no] = [a, b, c].map(|i| &proofs[i]);
    let Fact::StorageEnd {
        place,
        initialized: Some(true),
        parameter: false,
    } = early.fact()
    else {
        return None;
    };
    let l = place.id.local;
    if !place.id.projection.is_empty()
        || !mir.local_decls[l].ty.is_integral()
        || mir.local_decls[l].ty.needs_drop(tcx, mir.typing_env(tcx))
        || !direct_drops(mir, l).is_empty()
        || ![yes, no]
            .iter()
            .all(|p| early.domain.body == p.domain.body && p.fact() == early.fact())
        || no.arm().is_some()
        || yes.cue().is_some()
        || no.cue().is_some()
    {
        return None;
    }
    let accepted = plain(yes)?;
    let rejected = plain(no)?;
    let (switch, to) = yes.arm()?;
    let ends = Ends {
        place,
        resource: false,
        switch,
        points: [rejected, accepted],
    };
    let (failure, write) = after_question::early(early, &ends)?;
    let span = mir.source_info(rejected).span;
    if span.is_dummy()
        || span.from_expansion()
        || ![accepted, failure]
            .into_iter()
            .all(|at| span.source_equal(mir.source_info(at).span))
        || !ends.complete(mir, Some(failure))
    {
        return None;
    }
    let condition = Condition::check(tcx, mir, &ends, &[(early, failure, write)], false, None)?;
    if !(2..=3).contains(&condition.tests.len()) || condition.tests.last()?.yes != to {
        return None;
    }
    let make = |outcome| {
        templates::Phrase::Condition(Box::new(Reading {
            condition: condition.clone(),
            outcome,
            guarded_move: None,
        }))
    };
    Some(vec![
        (b, make(Outcome::CopyCondition)),
        (c, make(Outcome::CopyEnd)),
    ])
}

// An ordinal is a claim about two different operations on the same
// variable. Reconstruct each call and success from typed MIR. Names
// alone would confuse a shadowing binding with the first operand.
#[derive(PartialEq, Eq, Clone, Debug, Serialize)]
pub(in super::super::super) struct Occurrence {
    pub written: String,
    pub operand: u32,
    pub input: u32,
    pub flow: u32,
    pub payload: u32,
    #[serde(serialize_with = "location")]
    pub copy: Location,
    #[serde(serialize_with = "location")]
    pub call: Location,
    #[serde(serialize_with = "location")]
    pub test: Location,
    #[serde(serialize_with = "location")]
    pub success: Location,
    #[serde(serialize_with = "location")]
    pub result: Location,
    #[serde(serialize_with = "location")]
    pub read: Location,
}

pub(super) fn occurrence<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    span: Span,
    written: &str,
) -> Option<Occurrence> {
    let call = only(mir.basic_blocks.iter_enumerated().filter_map(|(k, bb)| {
        let call = mir.terminator_loc(k);
        let site = mir.source_info(call).span;
        let TerminatorKind::Call { func, .. } = &bb.terminator().kind else {
            return None;
        };
        (!bb.is_cleanup
            && site.source_callsite().source_equal(span)
            && site.is_desugaring(QuestionMark)
            && !site
                .macro_backtrace()
                .any(|x| matches!(x.kind, ExpnKind::Macro(..)))
            && tcx.is_lang_item(func.const_fn_def()?.0, LangItem::TryTraitBranch))
        .then_some(call)
    }))?;
    let TerminatorKind::Call {
        destination,
        args,
        target: Some(target),
        ..
    } = &mir[call.block].terminator().kind
    else {
        return None;
    };
    let [arg] = args.as_ref() else { return None };
    let Operand::Move(input) = arg.node else {
        return None;
    };
    let input = input.as_local()?;
    let (copy, Rvalue::Use(Operand::Copy(place))) = assignment(mir, input)? else {
        return None;
    };
    let operand = place.as_local()?;
    let ty = mir.local_decls[operand].ty;
    let ty::Adt(adt, sub) = ty.kind() else {
        return None;
    };
    let site = mir.source_info(copy).span;
    if copy.block != call.block
        || copy.statement_index >= call.statement_index
        || !tcx.is_lang_item(adt.did(), LangItem::Option)
        || !sub.type_at(0).is_bool()
        || site.from_expansion()
        || !span.contains(site)
        || format!("{}?", tcx.sess.source_map().span_to_snippet(site).ok()?) != written
    {
        return None;
    }
    let flow = destination.as_local()?;
    let ty::Adt(control, _) = mir.local_decls[flow].ty.kind() else {
        return None;
    };
    let test = mir.terminator_loc(*target);
    let TerminatorKind::SwitchInt { discr, targets } = &mir[*target].terminator().kind else {
        return None;
    };
    let (def, Rvalue::Discriminant(p)) = assignment(mir, discr.place()?.as_local()?)? else {
        return None;
    };
    if def.block != test.block
        || def.statement_index >= test.statement_index
        || p.as_local() != Some(flow)
    {
        return None;
    }
    let (index, tag) = only(control.discriminants(tcx).filter(|(i, _)| {
        tcx.is_lang_item(control.variant(*i).def_id, LangItem::ControlFlowContinue)
    }))?;
    let yes = targets.target_for_value(tag.val);
    let success = yes.start_location();
    let (result, payload) = only(mir[yes].statements.iter().enumerate().filter_map(
        |(statement_index, s)| {
            let StatementKind::Assign(pair) = &s.kind else {
                return None;
            };
            let (slot, Rvalue::Use(Operand::Copy(from))) = pair.as_ref() else {
                return None;
            };
            let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] = from.projection[..]
            else {
                return None;
            };
            (from.local == flow && v == index && f.as_usize() == 0).then_some((
                Location {
                    block: yes,
                    statement_index,
                },
                slot.as_local()?,
            ))
        },
    ))?;
    let read = only(
        mir[yes]
            .statements
            .iter()
            .enumerate()
            .filter_map(|(statement_index, s)| {
                let StatementKind::Assign(pair) = &s.kind else {
                    return None;
                };
                let (_, Rvalue::Use(Operand::Copy(from))) = pair.as_ref() else {
                    return None;
                };
                (from.as_local() == Some(payload) && statement_index > result.statement_index)
                    .then_some(Location {
                        block: yes,
                        statement_index,
                    })
            }),
    )?;
    if !mir.local_decls[payload].ty.is_bool() {
        return None;
    }
    Some(Occurrence {
        written: written.into(),
        operand: operand.as_u32(),
        input: input.as_u32(),
        flow: flow.as_u32(),
        payload: payload.as_u32(),
        copy,
        call,
        test,
        success,
        result,
        read,
    })
}

fn occurrences<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    spans: &[Span],
    binding: Location,
    tests: &[Test],
    prior: bool,
) -> Option<Vec<Occurrence>> {
    let sm = tcx.sess.source_map();
    let mut result = Vec::new();
    let Some(q) = tests.iter().find_map(|t| t.question.as_ref()) else {
        return None;
    };
    let repeated = spans
        .iter()
        .filter(|&&s| sm.span_to_snippet(s).ok().as_ref() == Some(&q.written))
        .count();
    if repeated == 1 {
        return Some(result);
    }
    if !(2..=3).contains(&repeated)
        || spans.len() != repeated
        || tests.len() + usize::from(prior) != repeated
    {
        return None;
    }
    let dom = mir.basic_blocks.dominators();
    for (i, &span) in spans.iter().enumerate() {
        if span.is_dummy() || span.from_expansion() || (i > 0 && spans[i - 1].hi() >= span.lo()) {
            return None;
        }
        let op = occurrence(tcx, mir, span, &q.written)?;
        if let Some(last) = result.last() {
            if !prior && last.operand != op.operand
                || last.call == op.call
                || last.flow == op.flow
                || !dom.dominates(last.success.block, op.call.block)
            {
                return None;
            }
        }
        if prior && i == 0 {
            if op.call.block == binding.block
                || !dom.dominates(op.success.block, binding.block)
                || !dom.dominates(op.call.block, op.success.block)
            {
                return None;
            }
        } else {
            let term = &tests[i - usize::from(prior)];
            let gate = term.question.as_ref()?;
            let StatementKind::Assign(pair) =
                &mir[op.read.block].statements[op.read.statement_index].kind
            else {
                return None;
            };
            let TerminatorKind::SwitchInt { discr, .. } = &mir[term.split.block].terminator().kind
            else {
                return None;
            };
            if gate.call != op.call
                || gate.success != op.success
                || gate.test != op.test
                || term.split.block != op.read.block
                || op.read.statement_index >= term.split.statement_index
                || discr.place()?.as_local() != Some(pair.0.as_local()?)
                || assignment(mir, pair.0.as_local()?)?.0 != op.read
            {
                return None;
            }
        }
        result.push(op);
    }
    Some(result)
}
