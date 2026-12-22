//! A macro can perform more than one return or be followed by another
//! test. Read the outer invocation from HIR. Starting at the move into
//! the binding, follow every normal MIR edge to its verified destructor.
//! A common sentence requires the entire set of routes on the dot.
use super::*;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
    LangItem,
};
use rustc_span::{
    hygiene::{ExpnKind, MacroKind},
    DesugaringKind::QuestionMark,
    Span,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Fork {
    #[serde(serialize_with = "location")]
    test: Location,
    #[serde(serialize_with = "location")]
    leg: Location,
    question: Option<String>,
    residual: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Route {
    forks: Vec<Fork>,
    write: Option<String>,
    #[serde(serialize_with = "location")]
    end: Location,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in super::super::super) struct Expansion {
    pub written: String,
    pub line: usize,
    pub prior: Option<usize>,
    #[serde(serialize_with = "location")]
    binding: Location,
    routes: Vec<Route>,
    #[serde(serialize_with = "locations", skip_serializing_if = "Vec::is_empty")]
    parameter: Vec<Location>,
    #[serde(serialize_with = "locations", skip_serializing_if = "Vec::is_empty")]
    previous: Vec<Location>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    inputs: Vec<Input>,
}
impl Expansion {
    pub(in super::super::super) fn operand(&self) -> &str {
        &self.inputs[0].name
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(in super::super::super) enum Part {
    Both,
    Complete,
    Resource,
    Early,
    EarlyDrop,
    Parameter,
    When,
    Empty,
    PriorStore,
    LaterExit,
    LaterResult,
    FirstCopy,
    FirstInput,
    NextCopy,
    NextInput,
    FirstResult,
    NextResult,
    GuardedInput,
    GuardedResult,
}

fn unique<T>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let x = it.next()?;
    it.next().is_none().then_some(x)
}

struct Source {
    pattern: Span,
    conditions: Vec<Span>,
    questions: Vec<Span>,
    returns: Vec<Span>,
}

fn pattern(e: &hir::Expr<'_>) -> Option<Span> {
    use hir::ExprKind::*;
    match e.kind {
        DropTemps(x) => pattern(x),
        Binary(op, left, _) if op.node == hir::BinOpKind::And => pattern(left),
        Let(x) => Some(x.pat.span),
        _ => None,
    }
}

impl<'tcx> Visitor<'tcx> for Source {
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        use hir::ExprKind::*;
        match e.kind {
            If(test, ..) if pattern(test).is_some_and(|p| p.source_equal(self.pattern)) => {
                self.conditions.push(test.span.source_callsite())
            }
            Match(_, _, hir::MatchSource::TryDesugar(_)) => {
                self.questions.push(e.span.source_callsite())
            }
            Ret(_) => self.returns.push(e.span.source_callsite()),
            _ => {}
        }
        intravisit::walk_expr(self, e);
    }
}

// Nested expansions have different inner macro_def_ids. Only refer to
// the outermost bang invocation the learner can actually see.
fn bang(at: Span) -> Option<(Span, String)> {
    let outer = at
        .macro_backtrace()
        .filter(|x| matches!(x.kind, ExpnKind::Macro(..)))
        .last()?;
    let ExpnKind::Macro(MacroKind::Bang, name) = outer.kind else {
        return None;
    };
    let span = outer.call_site;
    (outer.macro_def_id.is_some()
        && !span.from_expansion()
        && !span.is_dummy()
        && !span.is_empty()
        && span.source_equal(at.source_callsite()))
    .then(|| (span, name.as_str().to_string()))
}

struct Site {
    condition: Span,
    span: Span,
    name: String,
    count: usize,
    line: usize,
    prior: Option<usize>,
    previous: Option<BasicBlock>,
}
fn site<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    local: Local,
    binding: Location,
) -> Option<Site> {
    let LocalInfo::User(BindingForm::Var(var)) = mir.local_decls[local].local_info() else {
        return None;
    };
    let mut src = Source {
        pattern: var.pat_span,
        conditions: vec![],
        questions: vec![],
        returns: vec![],
    };
    if src.pattern.from_expansion()
        || src.pattern.is_dummy()
        || !src.pattern.contains(mir.source_info(binding).span)
    {
        return None;
    }
    src.visit_body(tcx.hir_maybe_body_owned_by(mir.source.def_id().as_local()?)?);
    let condition = unique(src.conditions.into_iter())?;
    let mut inside = src
        .questions
        .iter()
        .copied()
        .filter(|q| condition.contains(*q));
    let span = inside.next()?;
    let count = 1 + inside.count();
    let map = tcx.sess.source_map();
    let row = |s: Span| map.lookup_char_pos(s.lo()).line;
    let line = row(span);
    if !(1..=2).contains(&count)
        || span.lo() < src.pattern.hi()
        || line != map.lookup_char_pos(span.hi()).line
        || line != row(src.pattern)
    {
        return None;
    }
    let name = map.span_to_snippet(span).ok()?;
    if name.len() > 42
        || !name.ends_with(')')
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || "_!.()".contains(c))
    {
        return None;
    }
    let mut previous = None;
    let prior = if src.questions.len() == count {
        None
    } else {
        let before = unique(
            src.questions
                .iter()
                .copied()
                .filter(|q| !condition.contains(*q)),
        )?;
        if count != 1
            || before.hi() > src.pattern.lo()
            || row(before) >= line
            || name != map.span_to_snippet(before).ok()?
        {
            return None;
        }
        let bb = unique(mir.basic_blocks.iter_enumerated().filter_map(|(bb, b)| {
            let TerminatorKind::Call { func, .. } = &b.terminator().kind else {
                return None;
            };
            let q = mir.source_info(mir.terminator_loc(bb)).span;
            (!b.is_cleanup
                && tcx.is_lang_item(func.const_fn_def()?.0, LangItem::TryTraitBranch)
                && q.is_desugaring(QuestionMark)
                && bang(q)?.0.source_equal(before))
            .then_some(bb)
        }))?;
        if bb == binding.block || !mir.basic_blocks.dominators().dominates(bb, binding.block) {
            return None;
        }
        previous = Some(bb);
        Some(row(before))
    };
    if src
        .questions
        .iter()
        .chain(&src.returns)
        .any(|&s| !s.source_equal(span) && !(prior == Some(row(s)) && src.questions.contains(&s)))
    {
        return None;
    }
    Some(Site {
        condition,
        span,
        name,
        count,
        line,
        prior,
        previous,
    })
}

fn in_call(at: Span, site: &Site) -> bool {
    bang(at).is_some_and(|(span, mac)| {
        span.source_equal(site.span) && site.name.starts_with(&format!("{mac}!("))
    })
}

// Each branch result must feed the actual discriminant being tested.
// Derive Continue and Break from their lang items, not successor order.
fn choices<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    bb: BasicBlock,
    result: Local,
) -> Option<(BasicBlock, BasicBlock)> {
    let TerminatorKind::SwitchInt { discr, targets } = &mir[bb].terminator().kind else {
        return None;
    };
    let slot = discr.place()?.as_local()?;
    let from = unique(mir[bb].statements.iter().filter_map(|stmt| {
        let StatementKind::Assign(x) = &stmt.kind else {
            return None;
        };
        (x.0.as_local() == Some(slot)).then_some(&x.1)
    }))?;
    let Rvalue::Discriminant(place) = from else {
        return None;
    };
    if place.as_local() != Some(result) {
        return None;
    }
    let ty::Adt(adt, _) = mir.local_decls[result].ty.kind() else {
        return None;
    };
    let (mut yes, mut no) = (None, None);
    for (index, d) in adt.discriminants(tcx) {
        let to = targets.target_for_value(d.val);
        let id = adt.variant(index).def_id;
        if tcx.is_lang_item(id, LangItem::ControlFlowContinue) {
            yes = Some(to)
        } else if tcx.is_lang_item(id, LangItem::ControlFlowBreak) {
            no = Some(to)
        } else {
            return None;
        }
    }
    (yes != no).then_some((yes?, no?))
}

#[derive(Clone)]
struct Path {
    block: BasicBlock,
    forks: Vec<Fork>,
    pending: Option<Location>,
    write: Option<Location>,
}
fn routes<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    local: Local,
    binding: Location,
    site: &Site,
) -> Option<Vec<Route>> {
    let mut open = vec![Path {
        block: binding.block,
        forks: vec![],
        pending: None,
        write: None,
    }];
    let mut done = vec![];
    let mut calls = BTreeSet::new();
    let mut steps = 0;
    while let Some(mut path) = open.pop() {
        steps += 1;
        let bb = path.block;
        let data = &mir[bb];
        if steps > 128 || path.forks.len() > 4 || data.is_cleanup {
            return None;
        }
        for (i, s) in data.statements.iter().enumerate() {
            let at = Location {
                block: bb,
                statement_index: i,
            };
            if let StatementKind::Assign(x) = &s.kind {
                if x.0.local == local && at != binding {
                    return None;
                }
                if x.0.as_local() == Some(RETURN_PLACE)
                    && in_call(s.source_info.span, site)
                    && (path.pending.is_some() || path.write.replace(at).is_some())
                {
                    return None;
                }
            }
        }
        let at = mir.terminator_loc(bb);
        let span = mir.source_info(at).span;
        let (split, yes, no, question) = match &data.terminator().kind {
            TerminatorKind::Drop {
                place,
                target,
                replace: false,
                ..
            } => {
                if place.as_local() == Some(local) {
                    if path.pending.is_some() || path.forks.is_empty() {
                        return None;
                    }
                    done.push(Route {
                        forks: path.forks,
                        write: path.write.map(|q| format!("{q:?}")),
                        end: at,
                    });
                } else {
                    if place.local == local {
                        return None;
                    }
                    path.block = *target;
                    open.push(path)
                }
                continue;
            }
            TerminatorKind::Goto { target }
            | TerminatorKind::FalseEdge {
                real_target: target,
                ..
            } => {
                path.block = *target;
                open.push(path);
                continue;
            }
            TerminatorKind::SwitchInt { discr, targets }
                if discr.ty(mir, tcx).is_bool() && targets.all_targets().len() == 2 =>
            {
                (
                    at,
                    targets.target_for_value(1),
                    targets.target_for_value(0),
                    None,
                )
            }
            TerminatorKind::Call {
                func,
                destination,
                target: Some(target),
                ..
            } => {
                let id = func.const_fn_def()?.0;
                if destination.local == local {
                    return None;
                }
                if tcx.is_lang_item(id, LangItem::TryTraitBranch) {
                    if !in_call(span, site)
                        || !span.is_desugaring(QuestionMark)
                        || !calls.insert(at)
                        || mir[*target].is_cleanup
                    {
                        return None;
                    }
                    let (yes, no) = choices(tcx, mir, *target, destination.as_local()?)?;
                    (mir.terminator_loc(*target), yes, no, Some(at))
                } else {
                    if tcx.is_lang_item(id, LangItem::TryTraitFromResidual) {
                        let call = path.pending.take()?;
                        if !span.is_desugaring(QuestionMark)
                            || !in_call(span, site)
                            || !span.source_equal(mir.source_info(call).span)
                            || destination.as_local() != Some(RETURN_PLACE)
                            || path.write.replace(at).is_some()
                        {
                            return None;
                        }
                    } else if path.pending.is_some() || destination.local == RETURN_PLACE {
                        return None;
                    }
                    path.block = *target;
                    open.push(path);
                    continue;
                }
            }
            _ => return None,
        };
        if yes == no
            || path.write.is_some()
            || path.pending.is_some()
            || !site
                .condition
                .contains(mir.source_info(split).span.source_callsite())
        {
            return None;
        }
        for (leg, residual) in [(yes, false), (no, question.is_some())] {
            let mut next = path.clone();
            next.block = leg;
            next.forks.push(Fork {
                test: split,
                leg: leg.start_location(),
                question: question.map(|q| format!("{q:?}")),
                residual,
            });
            if residual {
                next.pending = question
            }
            open.push(next);
        }
    }
    if calls.len() != site.count
        || done
            .iter()
            .any(|r| r.write.is_none() && !r.forks.iter().any(|f| f.question.is_some()))
    {
        return None;
    }
    Some(done)
}

fn clear(p: &Proven) -> Option<Location> {
    let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
        return None;
    };
    (p.capture.is_none()
        && p.expansion.is_none()
        && p.both.is_none()
        && p.contrast.is_none()
        && p.approach.is_none()
        && p.execution.phrase.is_none()
        && p.execution.jump.is_none()
        && p.execution.poll.is_none()
        && p.execution.drop_regions.is_empty()
        && p.execution.definite_drop.is_none()
        && p.execution.binding_case.is_none()
        && p.execution.bound_returns.is_none()
        && p.execution.chain_step.is_none()
        && matches!(
            p.execution.scope_contents.as_deref(),
            None | Some(Contents::Unknown)
        ))
    .then_some(at)
}

fn subject(p: &Proven) -> Option<&Named> {
    let Fact::Drop {
        place,
        decision: DropDecision::Direct,
        scope_resource: Some(true),
        temporary: false,
        flag: false,
        leg: None,
        ..
    } = p.fact()
    else {
        return None;
    };
    clear(p)?;
    (place.id.projection.is_empty() && !p.execution.moved_string && !p.execution.empty_drop)
        .then_some(place)
}

fn covers(p: &Proven, route: &Route, line: usize) -> bool {
    let Fact::Drop { exit, .. } = p.fact() else {
        return false;
    };
    if clear(p) != Some(route.end)
        || p.arm()
            .is_some_and(|(a, b)| route.forks.last().is_none_or(|f| (f.test, f.leg) != (a, b)))
    {
        return false;
    }
    match (exit, &route.write) {
        (None, None) => {
            p.execution.early_exits.is_empty()
                && p.departure.is_none()
                && templates::prefix(p).is_none_or(|s| s == "On this path, ")
        }
        (Some((a, b)), Some(write)) if *write == format!("bb{a}[{b}]") && p.arm().is_some() => {
            match p.execution.early_exits.as_slice() {
                [] => p.departure.is_some_and(|d| format!("{d:?}") == *write),
                [(l, true, at)] => {
                    *l == line
                        && format!("{at:?}") == *write
                        && p.departure.is_none()
                        && route.forks.last().is_some_and(|f| f.residual)
                }
                _ => false,
            }
        }
        _ => false,
    }
}

// A shared drop on two early routes need not have a single named
// origin. Instead require two checked, empty argument drops to be
// exactly the last two predecessors of the only normal return.
fn parameter<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    store: &Proven,
    binding: Location,
) -> Option<([usize; 3], Vec<Location>)> {
    let Cue::Enum {
        source, selected, ..
    } = store.cue()?
    else {
        return None;
    };
    let local = source.local;
    if !tcx.is_lang_item(*selected, LangItem::OptionSome)
        || !source.projection.is_empty()
        || !mir.args_iter().any(|a| a == local)
    {
        return None;
    }
    let (end_index,owner)=unique(proofs.iter().enumerate().filter(|(_,p)|{
        p.domain.body==store.domain.body &&
        matches!(p.fact(),Fact::StorageEnd{place,parameter:true,initialized:Some(true)} if &place.id==source)
    }))?;
    let ids = proofs
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (p.node == owner.node).then_some(i))
        .collect::<Vec<_>>();
    let &[i, j, k] = ids.as_slice() else {
        return None;
    };
    if i != end_index {
        return None;
    }
    let Fact::StorageEnd { place, .. } = owner.fact() else {
        return None;
    };
    let stop = clear(owner)?;
    let returns = mir.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        matches!(data.terminator().kind, TerminatorKind::Return).then_some(mir.terminator_loc(bb))
    });
    if unique(returns)? != stop || stop.statement_index != 0 {
        return None;
    }
    let mut ends = BTreeSet::new();
    for &n in &ids {
        let p = &proofs[n];
        if p.domain.body != store.domain.body
            || p.arm().is_some()
            || p.cue().is_some()
            || p.departure.is_some()
            || templates::prefix(p).is_some()
            || !p.execution.early_exits.is_empty()
        {
            return None;
        }
        if n == i {
            continue;
        }
        let at = clear(p)?;
        let Fact::NoPayload {
            place: subject_place,
            subject,
            boxed: false,
            checked: true,
            known: None,
            variant: None,
            moves,
            ..
        } = p.fact()
        else {
            return None;
        };
        let TerminatorKind::Drop {
            place: here,
            target,
            replace: false,
            ..
        } = mir[at.block].terminator().kind
        else {
            return None;
        };
        if subject_place != place
            || subject != source
            || !p.execution.moved_string
            || moves.len() != 1
            || !moves[0].starts_with(&format!("{binding:?} "))
            || here.as_local() != Some(local)
            || target != stop.block
            || !ends.insert(at)
        {
            return None;
        }
    }
    if ends != direct_drops(mir, local)
        || mir.basic_blocks.predecessors()[stop.block]
            .iter()
            .map(|&bb| mir.terminator_loc(bb))
            .collect::<BTreeSet<_>>()
            != ends
    {
        return None;
    }
    // No access other than choosing the variant, taking its String
    // and the two proved empty drops. Exclude reinitialization or escape.
    use rustc_middle::mir::visit::{PlaceContext, Visitor as MirVisitor};
    struct Access(Local, BTreeSet<Location>);
    impl<'tcx> MirVisitor<'tcx> for Access {
        fn visit_local(&mut self, l: Local, cx: PlaceContext, at: Location) {
            if self.0 == l && cx.is_use() {
                self.1.insert(at);
            }
        }
    }
    let mut uses = Access(local, BTreeSet::new());
    uses.visit_body(mir);
    if !uses.1.remove(&binding) {
        return None;
    }
    for at in uses.1 {
        if ends.contains(&at) || mir[at.block].is_cleanup {
            continue;
        }
        let s = &mir[at.block].statements.get(at.statement_index)?.kind;
        if !matches!(s,StatementKind::Assign(x) if matches!(x.1,Rvalue::Discriminant(root) if root.as_local()==Some(local)))
            && !matches!(s, StatementKind::PlaceMention(_))
        {
            return None;
        }
    }
    Some((
        [i, j, k],
        vec![stop, clear(&proofs[j])?, clear(&proofs[k])?],
    ))
}

// Identify the exact Some move, including a prior successful question.
// A visible String on the same row is insufficient.
fn take_payload<'tcx>(tcx: TyCtxt<'tcx>, mir: &Body<'tcx>, p: &Proven) -> Option<Location> {
    let Fact::Store {
        dest,
        origin: Some(StoreOrigin::OwnedString),
        stored: Some(s),
        ..
    } = p.fact()
    else {
        return None;
    };
    let picked = match p.cue()? {
        Cue::All(steps) => &steps.last()?.2,
        other => other,
    };
    let Cue::Enum {
        source, selected, ..
    } = picked
    else {
        return None;
    };
    let bind = clear(p)?;
    let StatementKind::Assign(x) = &mir[bind.block].statements.get(bind.statement_index)?.kind
    else {
        return None;
    };
    let Rvalue::Use(Operand::Move(input)) = x.1 else {
        return None;
    };
    let [ProjectionElem::Downcast(_, tag), ProjectionElem::Field(field, _)] = input.projection[..]
    else {
        return None;
    };
    let ty::Adt(adt, _) = mir.local_decls[input.local].ty.kind() else {
        return None;
    };
    (s.mode == Pass::Move
        && s.read == bind
        && s.definitions.is_empty()
        && s.input == PlaceId::new(tcx, input)
        && x.0.as_local() == Some(dest.id.local)
        && field.index() == 0
        && adt.variant(tag).def_id == *selected
        && tcx.is_lang_item(*selected, LangItem::OptionSome)
        && source.local == input.local
        && source.projection.is_empty()
        && mir.args_iter().any(|a| a == source.local))
    .then_some(bind)
}

// A preceding macro may have returned before this binding existed.
// Check the successful edge of that call, its other return write,
// and the Some move, in that order. No inference from line order.
fn entered<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    store: &Proven,
    drop: &Proven,
    prior: BasicBlock,
) -> Option<Vec<Location>> {
    let Cue::All(steps) = store.cue()? else {
        return None;
    };
    let Cue::All(failure) = drop.cue()? else {
        return None;
    };
    let [(
        test,
        leg,
        Cue::Enum {
            choice: Choice::Continue,
            selected,
            source,
            def,
            ..
        },
    ), (
        check,
        some,
        Cue::Enum {
            choice: Choice::Variant(name),
            ..
        },
    )] = steps.as_slice()
    else {
        return None;
    };
    let (a, b) = store.arm()?;
    let (last, exit) = drop.arm()?;
    let [_, _, (
        later,
        to,
        Cue::Enum {
            choice: Choice::Residual,
            selected: other,
            source: current,
            ..
        },
    )] = failure.as_slice()
    else {
        return None;
    };
    let TerminatorKind::Call {
        destination,
        target: Some(bb),
        ..
    } = &mir[prior].terminator().kind
    else {
        return None;
    };
    let split = mir.terminator_loc(*bb);
    let (yes, no) = choices(tcx, mir, *bb, destination.as_local()?)?;
    let pass = yes.start_location();
    let stop = no.start_location();
    if !tcx.is_lang_item(*selected, LangItem::ControlFlowContinue)
        || !tcx.is_lang_item(*other, LangItem::ControlFlowBreak)
        || destination.as_local() != Some(source.local)
        || !source.projection.is_empty()
        || failure[..2] != steps[..]
        || current.local == source.local
        || name != "Some"
        || *check != format!("{a:?}")
        || *some != format!("{b:?}")
        || *test != format!("{split:?}")
        || *leg != format!("{pass:?}")
        || *later != format!("{last:?}")
        || *to != format!("{exit:?}")
        || !mir.basic_blocks.dominators().dominates(yes, a.block)
        || !recheck::must_visit(mir, yes, a.block)
        || !recheck::must_visit(mir, b.block, clear(store)?.block)
    {
        return None;
    }
    let write=unique(proofs.iter().filter_map(|p| {
        let MarkWitness::Edge(at,back)=p.domain.witness else{return None};
        let TerminatorKind::Call{func,target:Some(next),destination,..}=&mir[at.block].terminator().kind else{return None};
        (p.domain.body==store.domain.body && p.arm()==Some((split,stop))
          && matches!(p.fact(),Fact::Result{dest,..} if dest.id.local==RETURN_PLACE)
          && matches!(p.cue(),Some(Cue::Enum{choice:Choice::Residual,source:s,def:d,selected:id,..})
              if s==source && d==def && tcx.is_lang_item(*id,LangItem::ControlFlowBreak))
          && at==mir.terminator_loc(at.block) && back==next.start_location()
          && tcx.is_lang_item(func.const_fn_def()?.0,LangItem::TryTraitFromResidual)
          && destination.as_local()==Some(RETURN_PLACE)
          && recheck::must_visit(mir,no,at.block)
          && bang(mir.source_info(at).span)?.0.source_equal(bang(mir.source_info(mir.terminator_loc(prior)).span)?.0))
          .then_some(at)
    }))?;
    Some(vec![split, pass, stop, write])
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Input {
    local: u32,
    name: String,
    #[serde(serialize_with = "location")]
    copy: Location,
    #[serde(serialize_with = "location")]
    call: Location,
    flow: u32,
}

// The result arrow is part of the same return as the destructor, even
// though the two records have different homes. Match both the selected
// edge and the call's return edge, never just its spelling.
fn returned<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    store: &Proven,
    r: &Route,
) -> Option<usize> {
    let fork = r.forks.last()?;
    let write = r.write.as_ref()?;
    if !fork.residual {
        return None;
    }
    unique(proofs.iter().enumerate().filter_map(|(i,p)|{
        let MarkWitness::Edge(at,back)=p.domain.witness else{return None};
        let TerminatorKind::Call{func,destination,target:Some(next),..}=&mir[at.block].terminator().kind else{return None};
        (p.domain.body==store.domain.body && p.arm()==Some((fork.test,fork.leg))
          && p.execution.phrase.is_none() && p.approach.is_none() && p.capture.is_none()
          && p.contrast.is_none() && p.both.is_none() && p.expansion.is_none()
          && matches!(p.fact(),Fact::Result{callee,dest,via:ResultPath::Whole} if
                callee=="FromResidual::from_residual" && dest.id.local==RETURN_PLACE && dest.id.projection.is_empty())
          && at==mir.terminator_loc(at.block) && *write==format!("{at:?}")
          && destination.as_local()==Some(RETURN_PLACE) && next.start_location()==back
          && tcx.is_lang_item(func.const_fn_def()?.0,LangItem::TryTraitFromResidual)).then_some(i)
    }))
}

// Read the actual Option<bool> argument of Try::branch through its
// sole definition. The student sees two copies only if both the copies
// and the transfers survived on precisely the expected dots.
fn supplied<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    store: &Proven,
    route: &Route,
) -> Option<(usize, usize, Input)> {
    let step = route.forks.last()?;
    let question = step.question.as_ref()?;
    let h = unique(proofs.iter().enumerate().filter_map(|(i, p)| {
        (p.domain.body == store.domain.body
            && matches!(p.fact(),Fact::Handoff{delivery:d} if format!("{:?}",d.read)==*question))
        .then_some(i)
    }))?;
    let hand = &proofs[h];
    let Fact::Handoff { delivery: d } = hand.fact() else {
        return None;
    };
    let ItemOrigin::Binding {
        place,
        mode: Pass::Copy,
    } = &d.origin
    else {
        return None;
    };
    let [copy] = d.definitions.as_slice() else {
        return None;
    };
    let call = clear(hand)?;
    let TerminatorKind::Call {
        args,
        destination,
        target: Some(next),
        ..
    } = &mir[call.block].terminator().kind
    else {
        return None;
    };
    let [arg] = args.as_ref() else { return None };
    let Operand::Move(input) = arg.node else {
        return None;
    };
    let local = place.id.local;
    let ty::Adt(adt, sub) = mir.local_decls[local].ty.kind() else {
        return None;
    };
    let StatementKind::Assign(x) = &mir[copy.block].statements.get(copy.statement_index)?.kind
    else {
        return None;
    };
    let Rvalue::Use(Operand::Copy(from)) = x.1 else {
        return None;
    };
    if !tcx.is_lang_item(adt.did(), LangItem::Option)
        || !sub.type_at(0).is_bool()
        || !place.id.projection.is_empty()
        || !mir.args_iter().any(|a| a == local)
        || d.read != call
        || !matches!(d.mode, Pass::ByValue)
        || d.source_side
        || d.receipt
        || d.parcel.is_some()
        || d.reborrow.is_some()
        || !matches!(&d.destination,Recipient::Argument{callee,slot:0} if callee=="the ? operator")
        || copy.block != call.block
        || copy.statement_index + 1 != call.statement_index
        || from.as_local() != Some(local)
        || x.0.as_local() != Some(input.as_local()?)
        || d.input.as_ref() != Some(&PlaceId::new(tcx, input))
        || mir.terminator_loc(*next) != step.test
        || !step.residual
    {
        return None;
    }
    let c=unique(proofs.iter().enumerate().filter_map(|(i,p)|
        (p.domain.body==store.domain.body && p.arm()==hand.arm() && p.cue()==hand.cue()
         && matches!(p.fact(),Fact::Copy{source,operand:0,to:Destination::Unspecified} if source==place)
         && clear(p)==Some(*copy)).then_some(i)))?;
    Some((
        c,
        h,
        Input {
            local: local.as_u32(),
            name: place.name.clone(),
            copy: *copy,
            call,
            flow: destination.as_local()?.as_u32(),
        },
    ))
}

// The second operator requires true, not just Continue. Check the two
// scalar assignments from that exact Continue payload to the switch.
fn on_true<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    flow: u32,
    gate: &Fork,
    next: Location,
) -> Option<()> {
    let bb = gate.test.block;
    let TerminatorKind::SwitchInt { discr, targets } = &mir[bb].terminator().kind else {
        return None;
    };
    let tested = discr.place()?.as_local()?;
    if gate.question.is_some()
        || targets.target_for_value(1) != next.block
        || gate.leg != next.block.start_location()
        || targets.target_for_value(0) == next.block
        || !mir.local_decls[tested].ty.is_bool()
    {
        return None;
    }
    let writes = mir[bb]
        .statements
        .iter()
        .filter_map(|s| match &s.kind {
            StatementKind::Assign(a) => Some(a),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [payload, check] = writes.as_slice() else {
        return None;
    };
    let (Rvalue::Use(Operand::Copy(root)), Rvalue::Use(Operand::Copy(slot))) =
        (&payload.1, &check.1)
    else {
        return None;
    };
    let [ProjectionElem::Downcast(_, variant), ProjectionElem::Field(field, _)] =
        root.projection[..]
    else {
        return None;
    };
    let ty::Adt(adt, _) = mir.local_decls[root.local].ty.kind() else {
        return None;
    };
    (tcx.is_lang_item(adt.variant(variant).def_id, LangItem::ControlFlowContinue)
        && field.index() == 0
        && root.local.as_u32() == flow
        && payload.0.as_local() == Some(slot.as_local()?)
        && check.0.as_local() == Some(tested))
    .then_some(())
}

fn operations<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    store: usize,
    early: &BTreeSet<usize>,
    previous: Option<BasicBlock>,
    proof: &mut Expansion,
) -> Option<Vec<(usize, Part)>> {
    use self::Part::*;
    let start = &proofs[store];
    let entries = |k: usize| {
        proofs
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p.node == proofs[k].node).then_some(i))
            .collect::<Vec<_>>()
    };
    let mut failures = proof
        .routes
        .iter()
        .filter(|r| r.forks.last().is_some_and(|f| f.residual))
        .collect::<Vec<_>>();
    failures.sort_by_key(|r| r.forks.len());
    let mut out = Vec::new();
    if let Some(before) = previous {
        let [r] = failures.as_slice() else {
            return None;
        };
        let k = unique(early.iter().copied())?;
        let result = returned(tcx, mir, proofs, start, r)?;
        if entries(store) != [store, k] || entries(result) != [result] {
            return None;
        }
        proof.previous = entered(tcx, mir, proofs, start, &proofs[k], before)?;
        out.extend([(store, PriorStore), (k, LaterExit), (result, LaterResult)]);
    } else if early.len() == 2 {
        match failures.as_slice() {
            [one, two] => {
                let [first] = one.forks.as_slice() else {
                    return None;
                };
                let [pass, gate, last] = two.forks.as_slice() else {
                    return None;
                };
                let (a, b, left) = supplied(tcx, mir, proofs, start, one)?;
                let (c, d, right) = supplied(tcx, mir, proofs, start, two)?;
                let x = returned(tcx, mir, proofs, start, one)?;
                let y = returned(tcx, mir, proofs, start, two)?;
                // Before captions are grouped, a shared dot can list
                // both copies before both handoffs. Every member must
                // still be present on that dot, in order within kind.
                let ids = entries(a);
                if (ids != [a, b, c, d] && ids != [a, c, b, d])
                    || entries(x) != [x, y]
                    || left.local != right.local
                    || left.name != right.name
                    || left.flow == right.flow
                    || pass.test != first.test
                    || pass.leg == first.leg
                    || pass.residual
                    || pass.question != first.question
                    || pass.leg.block != gate.test.block
                    || last.test == first.test
                    || proofs[a].arm() != start.arm()
                    || proofs[a].cue() != start.cue()
                    || start.arm().is_none()
                    || !recheck::must_visit(mir, proof.binding.block, left.call.block)
                    || proofs[c].arm() != Some((gate.test, gate.leg))
                    || proofs[c].cue().is_some()
                {
                    return None;
                }
                on_true(tcx, mir, left.flow, gate, right.call)?;
                proof.inputs = vec![left, right];
                out.extend([
                    (a, FirstCopy),
                    (b, FirstInput),
                    (c, NextCopy),
                    (d, NextInput),
                    (x, FirstResult),
                    (y, NextResult),
                ]);
            }
            [r] => {
                let [test, _] = r.forks.as_slice() else {
                    return None;
                };
                let (a, b, input) = supplied(tcx, mir, proofs, start, r)?;
                let x = returned(tcx, mir, proofs, start, r)?;
                if entries(b) != [b]
                    || entries(x) != [x]
                    || proofs[a].node == proofs[b].node
                    || proofs[b].arm() != Some((test.test, test.leg))
                    || test.question.is_some()
                    || !recheck::must_visit(mir, test.leg.block, input.call.block)
                {
                    return None;
                }
                proof.inputs = vec![input];
                out.extend([(b, GuardedInput), (x, GuardedResult)]);
            }
            _ => return None,
        }
    }
    Some(out)
}

fn group<'tcx>(
    tcx: TyCtxt<'tcx>,
    mir: &Body<'tcx>,
    proofs: &[Proven],
    ids: &[usize],
) -> Option<Vec<(usize, Part, Expansion)>> {
    let &[i, j] = ids else { return None };
    let left = &proofs[i];
    let place = subject(left)?;
    let local = place.id.local;
    let same = |p: &Proven| p.domain.body == left.domain.body;
    let store = unique(proofs.iter().enumerate().filter_map(|(k, p)| {
        (same(p) && matches!(p.fact(),Fact::Store{dest,..} if dest==place)).then_some(k)
    }))?;
    let binding = take_payload(tcx, mir, &proofs[store])?;
    let site = site(tcx, mir, local, binding)?;
    let cases = routes(tcx, mir, local, binding, &site)?;
    let mut drops = vec![];
    for (k, p) in proofs.iter().enumerate() {
        if same(p) && matches!(p.fact(),Fact::Drop{place:x,..} if x.id==place.id) {
            if subject(p)? != place {
                return None;
            }
            drops.push(k)
        }
    }
    // The return write distinguishes two reasons to reach one Drop.
    // Count those proofs separately while checking the physical ends once.
    let mut seen = BTreeSet::new();
    let mut early = BTreeSet::new();
    let mut ordinary = BTreeSet::new();
    for r in &cases {
        let k = unique(
            drops
                .iter()
                .copied()
                .filter(|&k| covers(&proofs[k], r, site.line)),
        )?;
        seen.insert(k);
        if r.write.is_some() {
            early.insert(k);
        } else {
            ordinary.insert(k);
        }
    }
    if seen.len() != drops.len()
        || ordinary != BTreeSet::from([i, j])
        || !(1..=2).contains(&early.len())
        || early.iter().any(|&k| proofs[k].node != proofs[store].node)
    {
        return None;
    }
    let ends = Ends {
        place,
        resource: true,
        switch: proofs[j].arm()?.0,
        points: [clear(left)?, clear(&proofs[j])?],
    };
    let failures = cases
        .iter()
        .filter(|r| r.write.is_some())
        .map(|r| r.end)
        .collect::<BTreeSet<_>>();
    let span = mir.source_info(ends.points[0]).span;
    if span.is_dummy()
        || span.from_expansion()
        || !span.source_equal(mir.source_info(ends.points[1]).span)
        || !ends.complete_many(mir, failures.iter().copied())
    {
        return None;
    }
    let single =
        early.len() == 1 && cases.len() == 3 && shared_switch(mir, left, &proofs[j]).is_some();
    if site.prior.is_some() && !single {
        return None;
    }
    let tests = cases
        .iter()
        .flat_map(|r| r.forks.iter().map(|f| f.test))
        .collect::<BTreeSet<_>>();
    if !(3..=5).contains(&cases.len())
        || single != (cases.len() == 3)
        || tests.len() + 1 != cases.len()
        || cases.iter().filter(|r| r.write.is_some()).count() != early.len()
    {
        return None;
    }
    let mut proof = Expansion {
        parameter: vec![],
        inputs: vec![],
        previous: vec![],
        written: site.name,
        line: site.line,
        prior: site.prior,
        binding,
        routes: cases,
    };
    let first = if single { Part::Both } else { Part::Complete };
    let mut parts = vec![(i, first), (j, Part::Resource)];
    if early.len() == 2 {
        let node = proofs[store].node;
        let entries = proofs
            .iter()
            .enumerate()
            .filter_map(|(k, p)| (p.node == node).then_some(k))
            .collect::<Vec<_>>();
        let &[start, a, b] = entries.as_slice() else {
            return None;
        };
        if start != store
            || early != BTreeSet::from([a, b])
            || !matches!(proofs[start].cue(),
            Some(Cue::Enum{selected,..}) if tcx.is_lang_item(*selected,LangItem::OptionSome))
        {
            return None;
        }
        parts.extend([(a, Part::Early), (b, Part::EarlyDrop)]);
        if failures.len() == 1 {
            if let Some(([end, first, second], sites)) =
                parameter(tcx, mir, proofs, &proofs[store], binding)
            {
                proof.parameter = sites;
                parts.extend([
                    (end, Part::Parameter),
                    (first, Part::When),
                    (second, Part::Empty),
                ]);
            }
        }
    }
    parts.extend(operations(
        tcx,
        mir,
        proofs,
        store,
        &early,
        site.previous,
        &mut proof,
    )?);
    Some(
        parts
            .into_iter()
            .map(|(id, part)| (id, part, proof.clone()))
            .collect(),
    )
}

pub(super) fn qualify(
    tcx: TyCtxt<'_>,
    owners: &BTreeMap<u32, hir::def_id::LocalDefId>,
    proofs: &mut [Proven],
) {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (i, p) in proofs.iter().enumerate() {
        groups.entry(p.node).or_default().push(i)
    }
    for ids in groups.values() {
        if ids.len() != 2 || ids.iter().any(|&k| subject(&proofs[k]).is_none()) {
            continue;
        }
        let Some(&id) = owners.get(&proofs[ids[0]].domain.body.def_index()) else {
            continue;
        };
        let mir = &crate::portable::get_body_with_borrowck_facts(tcx, id).body;
        if let Some(parts) = group(tcx, mir, proofs, ids) {
            // Keep the same slots on this one dot and preserve the
            // compiler witness on each proof. Join each copy with the
            // operator that consumes its temporary before assigning ranges.
            let slot = |part| {
                parts
                    .iter()
                    .find_map(|(i, p, _)| (*p == part).then_some(*i))
            };
            let reorder = slot(Part::NextCopy).zip(slot(Part::FirstInput));
            for (index, part, proof) in parts {
                proofs[index].execution.phrase = Some(templates::Phrase::MacroExit {
                    part,
                    proof: Box::new(proof),
                })
            }
            if let Some((second, first)) = reorder {
                if second < first {
                    proofs.swap(second, first);
                }
            }
        }
    }
}
