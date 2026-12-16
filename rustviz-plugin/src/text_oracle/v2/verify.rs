//! Proof boundary. No imports from the drawing model or V1 text checker.
//! Answers are derived from borrowck MIR, typed operands, NLL regions,
//! rustc's dataflow cursors and elaborated drop terminators.
use super::*;
use crate::holders;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, TwoPhaseActivation};
use rustc_middle::{
    mir::*,
    ty::{self, Ty},
};
use rustc_mir_dataflow::{
    impls::{MaybeInitializedPlaces, MaybeLiveLocals, MaybeUninitializedPlaces},
    move_paths::{MoveData, MovePathIndex},
    Analysis, ResultsCursor,
};

mod aggregate;
mod arms;
mod builders;
mod caller;
mod extract;
mod inline;
mod interval;
mod iteration;
mod selection;
mod signature;
mod state;
mod transfer;
mod visits;

#[derive(Clone, Serialize)]
pub(super) struct BothArms {
    #[serde(serialize_with = "location")]
    pub split: Location,
    pub second: Loan,
    pub first_method: ReceiverUse,
    pub second_method: ReceiverUse,
}

#[derive(Serialize)]
pub(super) struct Contrast {
    #[serde(serialize_with = "location")]
    pub other: Location,
    pub ended: Cue,
    pub continues: Cue,
    pub use_at: Option<String>,
}

pub(super) struct Proven {
    pub contrast: Option<Contrast>,
    pub both: Option<BothArms>,
    pub approach: Option<(Location, Location)>,
    node: usize,
    route: Vec<Location>,
    domain: Domain,
    fact: Fact,
    order: (usize, usize, usize),
    evidence: String,
    arm: Option<(Location, Location)>,
    context: Vec<Cut>,
    pub(super) departure: Option<Location>,
    cue: Option<Cue>,
    capture: Option<CaptureProof>,
}
impl Proven {
    pub fn delivery(&self) -> Option<Location> {
        self.route.last().copied()
    }
    pub fn route(&self) -> &[Location] {
        &self.route
    }
    pub fn arm(&self) -> Option<(Location, Location)> {
        self.arm
    }
    pub fn capture(&self) -> Option<&CaptureProof> {
        self.capture.as_ref()
    }
    pub fn cue(&self) -> Option<&Cue> {
        self.cue.as_ref()
    }
    pub fn context(&self) -> &[Cut] {
        &self.context
    }
    pub fn node(&self) -> usize {
        self.node
    }
    pub fn fact(&self) -> &Fact {
        &self.fact
    }
    pub fn domain(&self) -> &Domain {
        &self.domain
    }
    pub fn order(&self) -> (usize, usize, usize) {
        self.order
    }
    pub fn evidence(&self) -> &str {
        &self.evidence
    }
    pub fn key(&self) -> String {
        // Distinct MIR operands and loans keep their multiplicity. Strokes
        // state an interval property, so a second interval is a new fact.
        if matches!(
            self.fact,
            Fact::WriteThrough { .. } | Fact::Store { .. } | Fact::Signature { .. }
        ) {
            // Either the assignment or the immediately following edge
            // can witness the very same store.
            let at = match self.domain.witness {
                MarkWitness::Edge(a, _) => Some(a),
                MarkWitness::Point(c) => Some(c.at()),
                _ => None,
            };
            return format!("{}:{at:?}:{:?}", self.domain.body.def_index(), self.fact);
        }
        // A logical interval can be drawn in several SVG pieces.
        // A transfer can have both a source dot and a precise arrow.
        let id = self.domain.body.def_index();
        let w = &self.domain.witness;
        match &self.fact {
            Fact::Drop { place, exit, .. } => format!("{id}:{w:?}:drop:{place:?}:{exit:?}"),
            Fact::Relay {
                passed, argument, ..
            } => format!("{id}:{w:?}:relay:{passed:?}:{argument}"),
            Fact::Result { dest, .. } => format!("{id}:{w:?}:result:{:?}", dest.id),
            Fact::CallerBoundary { slot, .. } => format!("{id}:{w:?}:caller:{slot}"),
            Fact::End { loan, .. } => format!("{id}:{w:?}:end:{}:{}", loan.region, loan.issue),
            Fact::Borrow { loan, .. } => format!("{id}:{w:?}:borrow:{loan:?}"),
            Fact::Move {
                source, operand, ..
            }
            | Fact::Copy {
                source, operand, ..
            } => format!("{id}:{w:?}:transfer:{source:?}:{operand}"),
            _ => format!("{id}:{w:?}:{:?}", self.fact),
        }
    }
}

fn loc(at: Location) -> holders::Loc {
    (at.block.as_u32(), at.statement_index as u32)
}
fn origin(c: Cut) -> Location {
    if let Cut::OnEdge(a, _) = c {
        a
    } else {
        c.at()
    }
}

struct Compiler<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    mir: &'tcx Body<'tcx>,
    bwf: &'tcx BodyWithBorrowckFacts<'tcx>,
    raw: &'a holders::Body,
    next: BTreeMap<Location, Vec<Location>>,
    prev: BTreeMap<Location, Vec<Location>>,
    reachable: BTreeSet<Location>,
    names: BTreeMap<Local, String>,
    shadowed: BTreeSet<Local>,
    iterators: BTreeSet<Local>,
    inline: Option<Named>,
    formats: Vec<(rustc_span::Span, rustc_hir::def_id::DefId)>,
    issues: BTreeMap<Location, usize>,
    definitions: BTreeMap<Local, Vec<Location>>,
    live: ResultsCursor<'tcx, 'tcx, MaybeLiveLocals>,
}

pub(super) fn prove<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: rustc_hir::def_id::LocalDefId,
    requests: &[Request],
    gaps: &mut Vec<Value>,
) -> Vec<Proven> {
    if requests.is_empty() {
        return vec![];
    }
    let Some(raw) = holders::Body::read_regions(tcx, body, true) else {
        return vec![];
    };
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, body);
    let mir = &bwf.body;
    let mut names = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for (&id, name) in &raw.mir.names {
        let l = Local::from_u32(id);
        if !raw.mir.bindings.contains_key(&id)
            || mir.local_decls[l].source_info.span.from_expansion()
        {
            continue;
        }
        let display = raw.mir.numbered.get(&id).unwrap_or(name).clone();
        *counts.entry(display.clone()).or_insert(0) += 1;
        names.insert(l, display);
    }
    names.retain(|_, name| counts[name] == 1);
    let mut next = BTreeMap::new();
    let mut prev: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut reachable = BTreeSet::new();
    let mut queue = vec![START_BLOCK.start_location()];
    let mut definitions: BTreeMap<_, Vec<_>> = BTreeMap::new();
    while let Some(at) = queue.pop() {
        if !reachable.insert(at) {
            continue;
        }
        let block = &mir[at.block];
        let mut edges = vec![];
        if let Some(stmt) = block.statements.get(at.statement_index) {
            if let StatementKind::Assign(a) = &stmt.kind {
                if let Some(l) = a.0.as_local() {
                    definitions.entry(l).or_default().push(at)
                }
            }
            edges.push(at.successor_within_block());
        } else {
            let term = block.terminator();
            if let TerminatorKind::Call {
                destination,
                target: Some(_),
                ..
            } = &term.kind
            {
                if let Some(l) = destination.as_local() {
                    definitions.entry(l).or_default().push(at)
                }
            }
            // Preserve imaginary edges for restrictions. Normal statements
            // have no cleanup home in this version.
            edges.extend(
                term.successors()
                    .filter(|&bb| !mir[bb].is_cleanup)
                    .map(|b| b.start_location()),
            );
            edges.sort();
            edges.dedup();
        }
        for &to in &edges {
            prev.entry(to).or_default().push(at);
            queue.push(to)
        }
        next.insert(at, edges);
    }
    // A real path is necessary to narrate an operation. Keep the
    // complete graph above for restrictions, joins and liveness.
    reachable.clear();
    queue.push(START_BLOCK.start_location());
    while let Some(at) = queue.pop() {
        if !reachable.insert(at) {
            continue;
        }
        if mir.terminator_loc(at.block) == at {
            match mir[at.block].terminator().kind {
                TerminatorKind::FalseEdge { real_target, .. }
                | TerminatorKind::FalseUnwind { real_target, .. } => {
                    queue.push(real_target.start_location());
                    continue;
                }
                _ => {}
            }
        }
        queue.extend(&next[&at]);
    }
    let issues = bwf
        .borrow_set
        .location_map()
        .keys()
        .enumerate()
        .map(|(k, &at)| (at, k))
        .collect();
    // Debug names for the internal bindings introduced by ? are
    // compiler implementation details, not names the student can use.
    // Identify them from the desugaring and the actual lang-item tag.
    for info in &mir.var_debug_info {
        let VarDebugInfoContents::Place(place) = info.value else {
            continue;
        };
        if !mir.source_scopes[info.source_info.scope]
            .span
            .is_desugaring(rustc_span::DesugaringKind::QuestionMark)
        {
            continue;
        }
        let Some(l) = place.as_local() else { continue };
        names.remove(&l);
        let Some(&[at]) = definitions.get(&l).map(Vec::as_slice) else {
            continue;
        };
        let Some(stmt) = mir[at.block].statements.get(at.statement_index) else {
            continue;
        };
        let StatementKind::Assign(a) = &stmt.kind else {
            continue;
        };
        let Rvalue::Use(op) = &a.1 else { continue };
        let Some(src) = op.place() else { continue };
        let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] = &src.projection[..]
        else {
            continue;
        };
        if f.index() != 0 {
            continue;
        }
        let ty::Adt(adt, _) = mir.local_decls[src.local].ty.kind() else {
            continue;
        };
        let Some(&[call]) = definitions.get(&src.local).map(Vec::as_slice) else {
            continue;
        };
        if mir.terminator_loc(call.block) != call {
            continue;
        }
        let TerminatorKind::Call { func, .. } = &mir[call.block].terminator().kind else {
            continue;
        };
        let Some((id, _)) = func.const_fn_def() else {
            continue;
        };
        if !tcx.is_lang_item(id, rustc_hir::LangItem::TryTraitBranch) {
            continue;
        }
        if tcx.is_lang_item(
            adt.variant(*v).def_id,
            rustc_hir::LangItem::ControlFlowContinue,
        ) {
            names.insert(l, "the success value from ?".into());
        } else if tcx.is_lang_item(
            adt.variant(*v).def_id,
            rustc_hir::LangItem::ControlFlowBreak,
        ) {
            names.insert(l, "the residual from ?".into());
        }
    }
    let mut iterators = BTreeSet::new();
    for (&(bb, i), s) in &raw.mir.steps {
        if !s.for_next {
            continue;
        }
        let at = Location {
            block: BasicBlock::from_u32(bb),
            statement_index: i as usize,
        };
        let TerminatorKind::Call { args, .. } = &mir[at.block].terminator().kind else {
            continue;
        };
        let Some(l) = args
            .first()
            .and_then(|a| a.node.place())
            .and_then(|p| p.as_local())
        else {
            continue;
        };
        if let Some(iter) = transfer::iterator(mir, at, l) {
            // This local is the synthetic binding in for-loop lowering.
            names.insert(iter, "this iterator".to_owned());
            iterators.insert(iter);
        }
    }
    let mut collisions = BTreeMap::new();
    for name in raw.mir.names.values() {
        *collisions.entry(name).or_insert(0) += 1;
    }
    let shadowed = raw
        .mir
        .names
        .iter()
        .filter(|(_, s)| collisions[*s] > 1)
        .map(|(&id, _)| Local::from_u32(id))
        .collect();
    let mut c = Compiler {
        shadowed,
        inline: None,
        formats: if raw.mir.steps.values().any(|s| s.format_macro.is_some()) {
            builders::formats(tcx, mir)
        } else {
            Vec::new()
        },
        iterators,
        tcx,
        mir,
        bwf,
        raw: &raw,
        next,
        prev,
        reachable,
        names,
        issues,
        definitions,
        live: MaybeLiveLocals
            .iterate_to_fixpoint(tcx, mir, None)
            .into_results_cursor(mir),
    };
    let md = MoveData::gather_moves(mir, tcx, |_| true);
    let mut state = state::State::new(tcx, bwf, &md);
    let mut out = vec![];
    let trace = std::env::var_os("RV3_TOOLTIP_LOG").is_some();
    let mut omit = |r: &Request, why: &str, at: Option<Location>| {
        if !trace {
            return;
        }
        gaps.push(json!({"node":r.node,"body":r.domain.body.def_index(),"home":format!("{:?}",r.domain.mark),
          "question":format!("{:?}",r.question),"witness":format!("{:?}",r.domain.witness),
          "reason":why,"context":format!("{:?}+{:?}",r.folded,r.anchors),
          "selected":format!("{:?}",r.arm_edge),"join":format!("{:?}",r.after_join),"statement":at.and_then(|p|raw.mir.steps.get(&loc(p))).map(|s|&s.stmt)}));
    };
    for r in requests {
        if r.domain.body.def_index() != body.local_def_index.as_u32()
            || r.domain.view != View::Borrowck
        {
            continue;
        }
        // Derive the start of the common suffix before admitting
        // any individual operation (including a replacement drop).
        let mut resolved;
        let (r, merge) = if let Some(JoinInput::Split(split)) = r.after_join {
            let Some(join) = c.merge_after(split) else {
                omit(r, "no unique common continuation", None);
                continue;
            };
            resolved = r.clone();
            resolved.after_join = Some(JoinInput::Point(join));
            resolved.anchors.push(Cut::Before(join));
            (&resolved, Some((split, join)))
        } else {
            (r, None)
        };
        let Some((at, order, departure)) = c.home(r) else {
            if let Some((fact, witness, evidence, slot)) = c.frontier(r) {
                let mut domain = r.domain.clone();
                domain.witness = witness;
                out.push(Proven {
                    contrast: None,
                    both: None,
                    approach: None,
                    node: r.node,
                    domain,
                    departure: None,
                    route: vec![],
                    arm: None,
                    cue: None,
                    capture: None,
                    fact,
                    evidence,
                    order: (r.folded.len() + 1, 5, slot),
                    context: r.folded.iter().chain(&r.anchors).copied().collect(),
                });
            } else if let Some(pair) = c.contrast(r) {
                out.push(pair)
            } else {
                omit(r, "no common normal path", None);
            }
            continue;
        };
        let before = out.len();
        let arm = if mir[at.block].is_cleanup
            || matches!(
                r.question,
                Question::Access(_) | Question::Join(_) | Question::Entry(_)
            ) {
            None
        } else {
            c.selected(r)
                .or_else(|| c.branch(at))
                .or_else(|| departure.and_then(|x| c.branch(x)))
        };
        let capture = match &r.question {
            Question::Inline { outer, local, loan } if arm.is_none() => {
                c.capture(*outer, *local, *loan, at)
            }
            _ => None,
        };
        let approach = c.approach(r, at).map(|(_, x, y)| (x, y));
        let cue = arm.and_then(|(a, b)| c.cue(a, b));
        let mut answer = |fact: Fact, stage: usize, slot: usize, evidence: String| {
            out.push(Proven {
                contrast: None,
                both: None,
                approach,
                node: r.node,
                departure,
                route: match &fact {
                    Fact::Store {
                        origin:
                            Some(StoreOrigin::Vector {
                                list: Some(list), ..
                            }),
                        ..
                    } => vec![list.build, list.pass, at],
                    Fact::Store {
                        origin: Some(StoreOrigin::StaticRead { address, .. }),
                        ..
                    } => vec![*address, at],
                    Fact::Store {
                        origin: Some(_), ..
                    } => vec![at],
                    Fact::Borrow {
                        usage:
                            Some(BorrowUse::Assertion {
                                packed,
                                unpacked,
                                read,
                                comparison,
                                ..
                            }),
                        ..
                    } => vec![at, *packed, *unpacked, *read, *comparison],
                    Fact::Borrow {
                        usage: Some(BorrowUse::Loop { into, .. }),
                        ..
                    } => vec![at, *into],
                    Fact::Borrow {
                        formatting: Some(f),
                        ..
                    } => vec![at, f.packed, f.reborrow, f.builder],
                    _ => vec![],
                },
                domain: r.domain.clone(),
                fact,
                order: (order, stage, slot),
                evidence,
                arm,
                cue: cue.clone(),
                capture: capture.clone(),
                context: r.folded.iter().chain(&r.anchors).copied().collect(),
            });
        };

        match &r.question {
            Question::CallBoundary => continue, // reserve transfers with precise arrows first
            Question::ReturnOperand(slot) => {
                if let Some((fact, route, edge)) = c.return_operand(at, *slot) {
                    let evidence = route
                        .iter()
                        .map(|&x| format!("{x:?} {}", raw.mir.steps[&loc(x)].stmt))
                        .collect::<Vec<_>>()
                        .join(" → ");
                    answer(fact, 0, slot.unwrap_or_default(), evidence);
                    if let Some(normal) = edge {
                        out[before].domain.witness = MarkWitness::Edge(route[0], normal);
                    }
                    out[before].route = route;
                }
            }
            Question::Temporary(l) => {
                if let Some((dest, callee, after)) = c.temporary_result(at, *l) {
                    let mut route = vec![at];
                    let via = if let Some((issue, loan, formatting)) =
                        c.formatted_temporary(after, &dest)
                    {
                        route.extend([
                            issue,
                            formatting.packed,
                            formatting.reborrow,
                            formatting.builder,
                        ]);
                        ResultPath::ForFormatting { loan, formatting }
                    } else {
                        ResultPath::Temporary
                    };
                    let evidence = route
                        .iter()
                        .map(|&x| format!("{x:?} {}", raw.mir.steps[&loc(x)].stmt))
                        .collect::<Vec<_>>()
                        .join(" → ");
                    answer(Fact::Result { dest, callee, via }, 0, 0, evidence);
                    out[before].route = route;
                    out[before].domain.witness = MarkWitness::Edge(at, after);
                }
            }
            Question::Transfer {
                from, to, operand, ..
            } => {
                if let Some((fact, index, route)) = c.transfer(at, from, to, *operand, r) {
                    let evidence = route
                        .iter()
                        .map(|&at| format!("{at:?} {}", raw.mir.steps[&loc(at)].stmt))
                        .collect::<Vec<_>>()
                        .join(" → ");
                    answer(fact, 0, index, evidence);
                    out[before].route = route;
                } else if let Some((fact, route, normal)) = c.relay(at, from, to, *operand, r) {
                    let mut result = r.clone();
                    result.domain.witness = MarkWitness::Edge(at, normal);
                    if let Some((_, rank, _)) = c.home(&result) {
                        let evidence = route
                            .iter()
                            .map(|&x| format!("{x:?} {}", raw.mir.steps[&loc(x)].stmt))
                            .collect::<Vec<_>>()
                            .join(" → ");
                        answer(fact, 1, 0, evidence);
                        out[before].route = route;
                        out[before].domain = result.domain;
                        out[before].order.0 = rank;
                    }
                } else if let Some((fact, route, arm, cue)) = c.payload(at, from, to, r) {
                    let evidence = route
                        .iter()
                        .map(|&x| format!("{x:?} {}", raw.mir.steps[&loc(x)].stmt))
                        .collect::<Vec<_>>()
                        .join(" → ");
                    answer(fact, 0, 0, evidence);
                    out[before].route = route;
                    out[before].arm = Some(arm);
                    out[before].cue = Some(cue);
                } else if matches!(r.domain.witness, MarkWitness::Point(Cut::At(_)))
                    && operand.is_none()
                {
                    if let Some((fact, route, arm, cue)) = c.yielded(at, from, to, r) {
                        let Fact::Yielded { setup, .. } = &fact else {
                            unreachable!()
                        };
                        let evidence = setup
                            .iter()
                            .chain(&route)
                            .map(|&x| format!("{x:?} {}", raw.mir.steps[&loc(x)].stmt))
                            .collect::<Vec<_>>()
                            .join(" → ");
                        let store = *route.last().expect("checked binding");
                        answer(fact, 0, 0, evidence);
                        out[before].route = route;
                        out[before].arm = Some(arm);
                        out[before].cue = Some(cue);
                        out[before].domain.witness = MarkWitness::Point(Cut::At(store));
                    } else if let Some((fact, route, call, normal)) = c.selection(at, from, to) {
                        let mut result = r.clone();
                        result.domain.witness = MarkWitness::Edge(call, normal);
                        if let Some((_, rank, _)) = c.home(&result) {
                            let evidence = route
                                .iter()
                                .map(|&x| format!("{x:?} {}", raw.mir.steps[&loc(x)].stmt))
                                .collect::<Vec<_>>()
                                .join(" → ");
                            answer(fact, 0, 0, evidence);
                            out[before].route = route;
                            out[before].domain = result.domain;
                            out[before].order.0 = rank;
                        }
                    }
                }
            }
            Question::ReplaceThrough { column, place } => {
                if column.contains(place) {
                    if let Some(TerminatorKind::Drop {
                        place: old,
                        target,
                        replace: true,
                        ..
                    }) = c.term(at)
                    {
                        let next = target.start_location();
                        if r.folded.contains(&Cut::At(next))
                            && PlaceId::new(tcx, *old) == *place
                            && c.run(at, next) == Some(1)
                            && c.assignment(next).is_some_and(|(q, _)| q == old)
                        {
                            if let Some((
                                drop @ Fact::Drop {
                                    decision: DropDecision::Replacement { .. },
                                    ..
                                },
                                evidence,
                            )) = state.destruction(&c, place, at, false, None, &r.domain.witness)
                            {
                                answer(drop, 2, 0, evidence)
                            }
                        }
                    }
                }
            }
            Question::GuardDrop { column, guard } => {
                if let Some(proof) = c.guard_drop(r, column, guard, at) {
                    if let Some((mut drop, mut evidence)) =
                        state.destruction(&c, guard, at, true, None, &r.domain.witness)
                    {
                        if let Fact::Drop {
                            decision: decision @ DropDecision::Direct,
                            flag: false,
                            ..
                        } = &mut drop
                        {
                            evidence.push_str(&format!("; typed guard {proof:?}"));
                            *decision = DropDecision::Guard { guard: proof };
                            answer(drop, 2, 0, evidence)
                        }
                    }
                }
            }
            Question::Destruction {
                place,
                temporary,
                exit,
            } => {
                if exit.is_none_or(|x| {
                    c.reachable.contains(&x)
                        && (mir[at.block].is_cleanup
                            || departure == Some(x)
                            || c.straight(x, at).is_some())
                }) {
                    if let Some((mut drop, mut evidence)) =
                        state.destruction(&c, place, at, *temporary, *exit, &r.domain.witness)
                    {
                        if let Fact::Drop {
                            decision: decision @ DropDecision::Direct,
                            temporary: true,
                            flag: false,
                            ..
                        } = &mut drop
                        {
                            if let Some((_, call, guard)) = c.guard_route(place, at) {
                                if r.folded.contains(&Cut::AfterNormal(call)) {
                                    evidence.push_str(&format!("; typed guard {guard:?}"));
                                    *decision = DropDecision::Guard { guard };
                                }
                            }
                        }
                        // When an enum column is shared with the
                        // payload, the discriminant test precedes the
                        // conditional drop on its selected arm.
                        let slot = usize::from(matches!(
                            drop,
                            Fact::Drop {
                                decision: DropDecision::Variant { .. },
                                flag: true,
                                ..
                            }
                        ));
                        answer(drop, 2, slot, evidence)
                    }
                }
            }
            Question::Inline { loan, .. } => {
                if let Some(proof) = &capture {
                    c.inline = Some(proof.source.clone());
                    c.changes(r, at, &proof.source.id, Some(*loan), &mut answer);
                    c.inline = None;
                }
            }
            Question::CallerAlias {
                parameter,
                alias,
                slot,
            } => {
                if let Some((f, proof)) = c.caller_alias(parameter, alias, *slot, &r.domain.witness)
                {
                    answer(f, 6, *slot, proof);
                }
            }
            Question::CallerCopy(p, slot) => {
                if let Some((call, ret, fact, evidence)) = c.staged_caller(at, p, *slot) {
                    let mut end = r.clone();
                    end.domain.witness = MarkWitness::Edge(call, ret);
                    if let Some((_, rank, _)) = c.home(&end) {
                        answer(fact, 6, *slot, evidence);
                        out[before].domain = end.domain;
                        out[before].order.0 = rank;
                    }
                }
            }
            Question::Caller(p, slot) => {
                if let Some((mut f, mut proof)) = c.caller_boundary(p, *slot, &r.domain.witness) {
                    if arm.is_none() {
                        if let Fact::CallerBoundary {
                            boundary: boundary @ Boundary::Direct,
                            ..
                        } = &mut f
                        {
                            if let Some(duration) = c.try_duration(r, p, requests) {
                                proof.push_str(&format!("; both outcomes {duration:?}"));
                                *boundary = Boundary::ThroughTry(Box::new(duration))
                            }
                        }
                    }
                    answer(f, 6, *slot, proof);
                }
            }
            Question::Change(p, k, operand) => {
                if let Some(req) = operand {
                    if let Some((event, index)) = c.outgoing(at, p, req) {
                        answer(event, 1, index, raw.mir.steps[&loc(at)].stmt.clone());
                    }
                }
                c.changes(r, at, p, *k, &mut answer);
                if let (Some(k), MarkWitness::Edge(a, b)) = (k, &r.domain.witness) {
                    if let Some((fact, evidence)) = state.split_end(&c, p, *k, *a, *b) {
                        answer(fact, 5, k.slot, evidence);
                    }
                    // A loan can expire on the normal return edge
                    // of a RefCell guard drop. Verify the guard, its
                    // release and its input separately from the NLL exit.
                    if let Some(TerminatorKind::Drop { place, target, .. }) = c.term(at) {
                        if target.start_location() == *b {
                            let id = PlaceId::new(c.tcx, *place);
                            if let Some((issue, _, guard)) = c.guard_route(&id, at) {
                                if let Some((
                                    Fact::Drop {
                                        decision: DropDecision::Direct,
                                        block,
                                        flag: false,
                                        ..
                                    },
                                    _,
                                )) = state.destruction(
                                    &c,
                                    &id,
                                    at,
                                    true,
                                    None,
                                    &MarkWitness::Point(Cut::At(at)),
                                ) {
                                    for result in &mut out[before..] {
                                        if let Fact::End {
                                            loan,
                                            guard_end,
                                            possible: None,
                                            link: None,
                                            ..
                                        } = &mut result.fact
                                        {
                                            if loan.issue == format!("{issue:?}")
                                                && loan.source.id == guard.input.id
                                            {
                                                result.evidence.push_str(&format!(
                                                    "; guard drop in bb{block} after {issue:?}"
                                                ));
                                                *guard_end = Some(GuardEnd {
                                                    guard,
                                                    local: id,
                                                    block,
                                                });
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Question::Access(p) => {
                if let Some((fact, proof)) = state.access(&mut c, p, &r.domain.witness) {
                    answer(fact, 0, 0, proof);
                }
            }
            Question::Entry(p) => {
                if matches!(r.domain.witness, MarkWitness::Point(Cut::Before(_)))
                    && at == START_BLOCK.start_location()
                    && p.projection.is_empty()
                    && mir.args_iter().any(|l| l == p.local)
                {
                    if let Some(dest) = c.parameter(p.local) {
                        answer(
                            Fact::Parameter { dest, part: None },
                            0,
                            0,
                            format!("argument {:?}: {:?}", p.local, mir.local_decls[p.local].ty),
                        );
                    }
                }
            }
            Question::Join(p) => {
                if let Some((fact, proof)) = state.join(&c, p, at) {
                    answer(fact, 0, 0, proof);
                }
            }
        }
        if let Some((split, join)) = merge {
            for item in &mut out[before..] {
                item.evidence
                    .push_str(&format!("; all legs of {split:?} rejoin at {join:?}"));
            }
        }
        if before == out.len() {
            omit(
                r,
                "predicate unproved",
                (!matches!(r.question, Question::Access(_))).then_some(at),
            )
        }
    }
    c.paired_calls(requests, &mut out);
    c.alias_arguments(requests, &mut out);
    c.end_operands(&mut out);
    c.result_inputs(&mut out);
    let mut spoken = Compiler::result_calls(&out);
    for r in requests
        .iter()
        .filter(|r| matches!(r.question, Question::CallBoundary))
    {
        if !c.call_boundary(r, &mut out, &mut spoken) {
            omit(r, "no additional direct handoff", None);
        }
    }
    c.protocol_outputs(requests, &mut out, &mut spoken);
    for result in &mut out {
        state.reassignment(&c, result);
    }
    // If the parameter's last direct use was already proved on
    // this operation's output edge, don't print it again on input.
    let direct: BTreeSet<_> = out
        .iter()
        .filter_map(|p| match (&p.fact, &p.domain.witness) {
            (
                Fact::CallerBoundary {
                    holder,
                    boundary: Boundary::Direct | Boundary::ThroughTry(_),
                    ..
                },
                MarkWitness::Edge(a, _),
            ) => Some((holder.id.local, *a)),
            _ => None,
        })
        .collect();
    out.retain(|p|!matches!((&p.fact,&p.domain.witness),(Fact::LastUse{holder,..},MarkWitness::Point(Cut::At(at))) if direct.contains(&(holder.id.local,*at))));
    out
}

impl<'a, 'tcx> Compiler<'a, 'tcx> {
    // A run of statements with one successor and one predecessor across
    // each boundary. This deliberately cannot order two arms of a switch.
    fn straight(&self, a: Location, z: Location) -> Option<usize> {
        let mut at = a;
        for i in 0..=self.next.len() {
            if at == z {
                return Some(i);
            }
            let [b] = self.next.get(&at)?.as_slice() else {
                return None;
            };
            if *b == START_BLOCK.start_location() || self.prev.get(b)?.len() != 1 {
                return None;
            }
            at = *b;
        }
        None
    }
    // Qualify an event only with an actual MIR switch edge dominating
    // this occurrence. No source labels or evaluation of the condition.
    fn branch(&self, at: Location) -> Option<(Location, Location)> {
        let mut entry = at.block.start_location();
        let mut seen = BTreeSet::new();
        while entry.block != START_BLOCK && seen.insert(entry.block) {
            // Only an edge that actually enters the arm can select an
            // event. FalseEdge still participates in all state proofs.
            let mut incoming=self.prev.get(&entry)?.iter().filter(|&&a|self.reachable.contains(&a) &&
                !matches!(self.term(a),Some(TerminatorKind::FalseEdge{real_target,..}) if *real_target!=entry.block));
            let pred = incoming.next()?;
            if incoming.next().is_some() {
                return None;
            }
            if matches!(self.term(*pred), Some(TerminatorKind::SwitchInt { .. }))
                && self.next.get(pred)?.len() > 1
            {
                return Some((*pred, entry));
            }
            entry = pred.block.start_location();
        }
        None
    }
    // The imaginary target of a FalseEdge is a restriction on the
    // analysis, not a second way to complete the operation.
    fn real_edge(&self, a: Location, b: Location) -> bool {
        self.reachable.contains(&a)
            && self.next.get(&a).is_some_and(|v| v.contains(&b))
            && !matches!(self.term(a),Some(TerminatorKind::FalseEdge{real_target,..}|TerminatorKind::FalseUnwind{real_target,..}) if real_target.start_location()!=b)
    }
    fn only_return(&self, a: Location, b: Location) -> bool {
        match self.term(a) {
            Some(
                TerminatorKind::FalseEdge { real_target, .. }
                | TerminatorKind::FalseUnwind { real_target, .. },
            ) => real_target.start_location() == b,
            _ => self.next.get(&a).is_some_and(|v| v.as_slice() == [b]),
        }
    }
    fn home(&self, r: &Request) -> Option<(Location, usize, Option<Location>)> {
        if matches!(r.question, Question::Access(_)) {
            return (r.domain.window == Window::Throughout).then_some((
                START_BLOCK.start_location(),
                0,
                None,
            ));
        }
        if r.domain.window != Window::At {
            return None;
        }
        let at = match r.domain.witness {
            MarkWitness::Point(c) => origin(c),
            MarkWitness::Edge(a, _) => a,
            _ => return None,
        };
        if !self.reachable.contains(&at) {
            return Some((at, self.cleanup_visit(r, at)?, None));
        }
        if let Some(input) = r.after_join {
            let JoinInput::Point(start) = input else {
                return None;
            };
            self.straight(start, at)?;
        }
        if let Some((exit, order)) = self.departure_visit(r, at) {
            return Some((at, order, Some(exit)));
        }
        let order = self
            .ordered(r, at)
            .or_else(|| self.approach(r, at).map(|v| v.0))
            .or_else(|| self.common_suffix(r, at))?;
        Some((at, order, None))
    }

    fn category(&self, ty: Ty<'tcx>) -> Category {
        match ty.kind() {
            ty::Ref(_, _, m) if m.is_mut() => Category::MutRef,
            ty::Ref(..) => Category::SharedRef,
            _ => Category::Value,
        }
    }
    fn named(&self, p: Place<'tcx>) -> Option<Named> {
        if let Some(n) = self
            .inline
            .as_ref()
            .filter(|n| n.id == PlaceId::new(self.tcx, p))
        {
            return Some(n.clone());
        }
        let mut name = self.names.get(&p.local)?.clone();
        let mut variant = None;
        for (base, e) in p.iter_projections() {
            if self.iterators.contains(&p.local) {
                return None;
            }
            let ty = base.ty(self.mir, self.tcx).ty;
            match e {
                ProjectionElem::Deref if ty.is_ref() || ty.is_box() => {
                    name = if name.contains(' ') {
                        format!("*({name})")
                    } else {
                        format!("*{name}")
                    };
                }
                // The index local is retained in PlaceId. Giving it the
                // value of a literal or a user's index variable would be a
                // data-flow prediction. Only describe the projection.
                ProjectionElem::Index(_) if !name.contains(' ') => {
                    name = format!("the indexed element of {name}")
                }
                ProjectionElem::Field(f, _) => {
                    let field = match ty.kind() {
                        ty::Tuple(_) => f.index().to_string(),
                        ty::Adt(adt, _) if adt.is_struct() => {
                            adt.non_enum_variant().fields[f].name.to_string()
                        }
                        ty::Adt(adt, _) if adt.is_enum() => {
                            let v = adt.variant(variant.take()?);
                            name = if v.fields.len() == 1 {
                                format!("the {} payload of {name}", v.name)
                            } else {
                                format!(
                                    "field {} of the {} variant of {name}",
                                    v.fields[f].name, v.name
                                )
                            };
                            continue;
                        }
                        _ => return None,
                    };
                    if name.contains(' ') {
                        return None;
                    }
                    if name.starts_with('*') {
                        name = format!("({name})")
                    }
                    name = format!("{name}.{field}");
                }
                ProjectionElem::Downcast(_, v) => variant = Some(v),
                ProjectionElem::ConstantIndex {
                    offset,
                    from_end: false,
                    ..
                } if !name.contains(' ') => {
                    if name.starts_with('*') {
                        name = format!("({name})")
                    }
                    name = format!("{name}[{offset}]");
                }
                _ => return None,
            }
        }
        if variant.is_some() {
            return None;
        }
        Some(Named {
            components: vec![],
            id: PlaceId::new(self.tcx, p),
            name,
            ty: self.category(p.ty(self.mir, self.tcx).ty),
        })
    }
    fn assignment(&self, at: Location) -> Option<&(Place<'tcx>, Rvalue<'tcx>)> {
        let StatementKind::Assign(a) = &self.mir[at.block].statements.get(at.statement_index)?.kind
        else {
            return None;
        };
        Some(a)
    }
    fn term(&self, at: Location) -> Option<&TerminatorKind<'tcx>> {
        (self.mir.terminator_loc(at.block) == at).then(|| &self.mir[at.block].terminator().kind)
    }
    fn kind(&self, k: usize) -> Option<Loan> {
        let (&at, bd) = self.bwf.borrow_set.location_map().get_index(k)?;
        if !self.raw.issued.contains(&(k as u32, loc(at))) {
            return None;
        }
        let kind = match bd.kind() {
            BorrowKind::Shared => LoanKind::Shared,
            BorrowKind::Mut {
                kind: MutBorrowKind::Default | MutBorrowKind::TwoPhaseBorrow,
            } => LoanKind::Mutable,
            _ => return None,
        };
        let source = self.named(bd.borrowed_place())?;
        let receiver = self.named(bd.assigned_place());
        if let Some(h) = &receiver {
            if !matches!(
                (kind, h.ty),
                (LoanKind::Shared, Category::SharedRef) | (LoanKind::Mutable, Category::MutRef)
            ) {
                return None;
            }
        }
        Some(Loan {
            index: Some(k),
            source,
            receiver,
            kind,
            region: bd.region().as_u32(),
            issue: format!("{at:?}"),
        })
    }
    // BorrowSet excludes harmless shared reborrows. Their MIR Ref,
    // with its *own* inference variable, can still prove formation
    // and region exit. Never promote a synthetic slot to a BorrowIndex.
    fn at_issue(&self, at: Location) -> Option<Loan> {
        if let Some(&k) = self.issues.get(&at) {
            return self.kind(k);
        }
        let (dest, Rvalue::Ref(region, BorrowKind::Shared, p)) = self.assignment(at)? else {
            return None;
        };
        let ty::ReVar(vid) = region.kind() else {
            return None;
        };
        if !matches!(dest.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,_,m) if !m.is_mut()) {
            return None;
        }
        let source = self.named(*p)?;
        Some(Loan {
            index: None,
            region: vid.as_u32(),
            source,
            receiver: self.named(*dest),
            kind: LoanKind::Shared,
            issue: format!("{at:?}"),
        })
    }
    fn issued(&self, site: LoanSite) -> Option<(Location, Loan)> {
        let at = site.issue?;
        let loan = self.at_issue(at)?;
        if loan.index.is_some_and(|i| i != site.slot) {
            return None;
        }
        Some((at, loan))
    }
    fn place_matches(&self, t: &Target, p: Place<'tcx>) -> bool {
        match t {
            Target::Place(id) => *id == PlaceId::new(self.tcx, p),
            Target::Return => p.as_local() == Some(RETURN_PLACE),
            _ => false,
        }
    }
    fn callee(&self, at: Location, func: &Operand<'tcx>) -> Option<String> {
        let (id, _) = func.const_fn_def()?;
        if let Some(TerminatorKind::Call { args, .. }) = self.term(at) {
            if let Some(kind) = self.invocation_kind(at, func) {
                let p = args.first()?.node.place()?;
                if let Some(h) = self.named(p) {
                    return Some(h.name);
                }
                if let Some(l) = p.as_local() {
                    if let Some(&[def]) = self.definitions.get(&l).map(Vec::as_slice) {
                        if self.consumer(def, p) == Some(at) {
                            let (_, rv) = self.assignment(def)?;
                            let source = match rv {
                                Rvalue::Use(op) => op.place()?,
                                Rvalue::Ref(_, _, q) => *q,
                                _ => return None,
                            };
                            if let Some(source) = self.named(source) {
                                return Some(source.name);
                            }
                        }
                    }
                }
                return Some(
                    match kind {
                        InvocationKind::Closure => "the closure",
                        InvocationKind::Fn => "Fn::call",
                        InvocationKind::FnMut => "FnMut::call_mut",
                        InvocationKind::FnOnce => "FnOnce::call_once",
                    }
                    .to_owned(),
                );
            }
        }
        self.raw.mir.steps[&loc(at)]
            .constructor
            .clone()
            .or_else(|| self.tcx.opt_item_name(id).map(|s| s.to_string()))
    }
    // Walk *every* incoming edge backwards until this issue. An expired
    // loan cannot spring back to life at a merge or on a loop back edge.
    // The visited set closes cycles, but a positive answer still needs a
    // reachable issue and no path from function entry without one.
    fn continuous(&self, k: usize, at: Location) -> bool {
        let Some((&issue, bd)) = self.bwf.borrow_set.location_map().get_index(k) else {
            return false;
        };
        self.live_since(issue, Some(k), bd.region().as_u32(), at)
    }
    fn live_since(&self, issue: Location, k: Option<usize>, vid: u32, at: Location) -> bool {
        let Some(region) = self.raw.regions.get(&vid) else {
            return false;
        };
        let mut seen = BTreeSet::new();
        let mut stack = vec![at];
        let mut found = false;
        while let Some(p) = stack.pop() {
            if !seen.insert(p) {
                continue;
            }
            if p == issue {
                found = true;
                continue;
            }
            if p == START_BLOCK.start_location() || !region.contains(&loc(p)) {
                return false;
            }
            for &prev in self.prev.get(&p).into_iter().flatten() {
                if prev != issue
                    && k.is_some_and(|i| self.raw.killed.contains(&(i as u32, loc(prev))))
                {
                    return false;
                }
                stack.push(prev);
            }
        }
        found
    }

    fn ends(&self, issue: Location, loan: &Loan, at: Location, to: Location) -> bool {
        let Some(region) = self.raw.regions.get(&loan.region) else {
            return false;
        };
        self.next.get(&at).is_some_and(|v| v.contains(&to))
            && self.reachable.contains(&issue)
            && !region.contains(&loc(to))
            && self.live_since(issue, loan.index, loan.region, at)
    }

    fn last_use(&mut self, at: Location, p: &PlaceId) -> Option<Fact> {
        if !p.projection.is_empty() {
            return None;
        }
        let l = p.local;
        let holder = self.named(Place::from(l))?;
        if holder.ty == Category::Value {
            return None;
        }
        let s = &self.raw.mir.steps[&loc(at)];
        // A direct MIR operand, not FakeRead, storage bookkeeping or
        // the synthetic drop of a reference.
        if !s.uses.contains(&l.as_u32()) || !s.inputs.iter().any(|i| i.local == l.as_u32()) {
            return None;
        }
        if self.raw.mir.exposed.contains_key(&l.as_u32())
            || self.mir.local_decls[l].mutability.is_mut()
        {
            return None;
        }
        let definition = match self
            .definitions
            .get(&l)
            .map(Vec::as_slice)
            .unwrap_or_default()
        {
            [] if l.index() <= self.mir.arg_count => "parameter".to_owned(),
            [d] if *d != at => format!("{d:?}"),
            _ => return None,
        };
        // Backwards analysis. Before applying the use is the live-out set.
        self.live.seek_before_primary_effect(at);
        if self.live.get().contains(l) {
            return None;
        }
        Some(Fact::LastUse { holder, definition })
    }

    // A mutable binding can be repointed in a loop. Its current
    // reference still has a last direct use. This proof says nothing
    // about *which* definition reached the use or when any loan ends.
    // Keep it separate from the single-definition signature proof.
    fn final_reference_read(&mut self, at: Location, p: &PlaceId) -> Option<Fact> {
        let l = p.local;
        if !p.projection.is_empty()
            || !self.mir.local_decls[l].mutability.is_mut()
            || self.raw.mir.exposed.contains_key(&l.as_u32())
        {
            return None;
        }
        let holder = self.named(Place::from(l))?;
        let s = &self.raw.mir.steps[&loc(at)];
        if holder.ty == Category::Value
            || !s.uses.contains(&l.as_u32())
            || !s.inputs.iter().any(|i| i.local == l.as_u32())
            || s.defs.contains(&l.as_u32())
        {
            return None;
        }
        self.live.seek_before_primary_effect(at);
        if self.live.get().contains(l) {
            return None;
        }
        // Reassignment can make the current value dead even when
        // the variable is used again. Exclude both, including along
        // imaginary continuations and back edges.
        let mut seen = BTreeSet::new();
        let mut pending = self.next.get(&at)?.clone();
        while let Some(x) = pending.pop() {
            if !seen.insert(x) {
                continue;
            }
            let step = &self.raw.mir.steps[&loc(x)];
            if matches!(self.mir[x.block].statements.get(x.statement_index).map(|s|&s.kind),Some(StatementKind::StorageDead(v)) if *v==l)
            {
                pending.extend(self.next.get(&x)?);
                continue;
            }
            if seen.len() > 4096
                || step.uses.contains(&l.as_u32())
                || step.defs.contains(&l.as_u32())
                || self.definitions.get(&l).is_some_and(|v| v.contains(&x))
            {
                return None;
            }
            pending.extend(self.next.get(&x)?)
        }
        Some(Fact::LastUse {
            holder,
            definition: "current".into(),
        })
    }

    fn changes(
        &mut self,
        r: &Request,
        at: Location,
        p: &PlaceId,
        k: Option<LoanSite>,
        answer: &mut impl FnMut(Fact, usize, usize, String),
    ) {
        let s = &self.raw.mir.steps[&loc(at)];
        let point = matches!(r.domain.witness, MarkWitness::Point(Cut::At(_)));
        if !point
            && matches!(r.domain.witness,MarkWitness::Edge(a,z)
            if a==at && a.block==z.block && z.statement_index==a.statement_index+1)
        {
            // A holder endpoint can coincide with a write through it.
            // The edge itself witnesses completion of that statement.
            if let Some((dest, _)) = self.assignment(at) {
                if let Some(dest) = self.named(*dest).filter(|d| {
                    p.contains(&d.id)
                        && d.id
                            .projection
                            .contains(&crate::facts::EndProjection::Deref)
                }) {
                    answer(Fact::WriteThrough { dest }, 2, 0, s.stmt.clone());
                }
            }
        }
        if point {
            if let Some(f) = self
                .last_use(at, p)
                .or_else(|| self.final_reference_read(at, p))
            {
                answer(f, 0, 0, format!("{}; dead after use", s.stmt));
            }
            if let Some((dest, rv)) = self.assignment(at) {
                if let Rvalue::Ref(..) = rv {
                    if let Some(site) = k {
                        if let Some((_, loan)) = self
                            .issued(site)
                            .filter(|(a, l)| *a == at && p.contains(&l.source.id))
                        {
                            let phase = loan
                                .index
                                .and_then(|i| self.bwf.borrow_set.location_map().get_index(i))
                                .map(|(_, bd)| bd.activation_location());
                            match phase {
                                Some(TwoPhaseActivation::ActivatedAt(call))
                                    if matches!(
                                        self.term(call),
                                        Some(TerminatorKind::Call { .. })
                                    ) =>
                                {
                                    answer(
                                        Fact::Reserve {
                                            loan,
                                            slice_coercion: false,
                                        },
                                        1,
                                        site.slot,
                                        format!("{} activation {call:?}", s.stmt),
                                    )
                                }
                                Some(TwoPhaseActivation::ActivatedAt(active))
                                    if self.straight(at, active).is_some()
                                        && matches!(self.assignment(active),Some((_,Rvalue::Cast(CastKind::PointerCoercion(..),op,target)))
                                     if op.place()==Some(*dest)
                                     && matches!(target.kind(),ty::Ref(_,t,m) if m.is_mut() && t.is_slice())
                                     && matches!(dest.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,t,m) if m.is_mut() && t.is_array())) =>
                                {
                                    answer(
                                        Fact::Reserve {
                                            loan,
                                            slice_coercion: true,
                                        },
                                        1,
                                        site.slot,
                                        format!(
                                            "{} activation {active:?} {}",
                                            s.stmt,
                                            self.raw.mir.steps[&loc(active)].stmt
                                        ),
                                    );
                                }
                                None | Some(TwoPhaseActivation::NotTwoPhase) => answer(
                                    Fact::Borrow {
                                        formatting: self.formatting(at, &loan),
                                        usage: self
                                            .loop_input(at, *dest)
                                            .or_else(|| self.assertion(at, &loan)),
                                        loan,
                                        to: None,
                                    },
                                    1,
                                    site.slot,
                                    s.stmt.clone(),
                                ),
                                _ => {}
                            }
                        }
                    }
                }
                if let Some(fact) = self.member_store(p, *dest, rv) {
                    answer(fact, 2, 0, s.stmt.clone())
                }
                if let Some(dest) = self.named(*dest).filter(|d| p.contains(&d.id)) {
                    let pattern = self.pattern(at, &dest, rv);
                    let origin = self.item_read(at, rv).or_else(|| self.construction(rv));
                    if let Some(call) = self.from_result(at, rv) {
                        self.signatures(call, at, &dest, answer);
                    }
                    let fact = if let Some(part) = pattern {
                        Fact::Parameter {
                            dest,
                            part: Some(part),
                        }
                    } else if dest
                        .id
                        .projection
                        .contains(&crate::facts::EndProjection::Deref)
                    {
                        Fact::WriteThrough { dest }
                    } else {
                        Fact::Store {
                            iterator: self.iterators.contains(&dest.id.local),
                            origin,
                            dest,
                        }
                    };
                    answer(fact, 2, 0, s.stmt.clone());
                }
            }
            if let Some(Statement {
                kind: StatementKind::StorageDead(l),
                ..
            }) = self.mir[at.block].statements.get(at.statement_index)
            {
                if let Some(place) = self.named(Place::from(*l)).filter(|d| &d.id == p) {
                    answer(Fact::StorageEnd { place }, 3, 0, s.stmt.clone());
                }
            }
        }
        let call = self.term(at);
        if let Some(TerminatorKind::Call {
            destination,
            target: Some(target),
            ..
        }) = call
        {
            if matches!(r.domain.witness, MarkWitness::Point(Cut::AfterNormal(_)))
                || matches!(r.domain.witness,MarkWitness::Edge(_,z) if z==target.start_location())
            {
                if let Some(dest) = self.named(*destination).filter(|d| &d.id == p) {
                    answer(
                        Fact::Store {
                            iterator: self.iterators.contains(&dest.id.local),
                            origin: self.store_origin(at).or_else(|| {
                                self.string_origin(destination.ty(self.mir, self.tcx).ty)
                            }),
                            dest: dest.clone(),
                        },
                        3,
                        0,
                        s.stmt.clone(),
                    );
                    self.signatures(at, at, &dest, answer);
                }
            }
        }
        if let (Some(k), MarkWitness::Edge(a, to)) = (k, &r.domain.witness) {
            let call = self.term(at);
            let Some((issue, mut loan)) = self.issued(k) else {
                return;
            };
            let link = if p.contains(&loan.source.id) {
                None
            } else {
                let Some(tie) = self
                    .linked_end(p, issue, at, *to)
                    .or_else(|| self.alias_end(p, issue, at, *to))
                else {
                    return;
                };
                Some(tie)
            };
            if *a != at || !self.ends(issue, &loan, at, *to) {
                return;
            }
            let activation = loan
                .index
                .and_then(|i| self.bwf.borrow_set.location_map().get_index(i))
                .map(|(_, b)| b.activation_location());
            if matches!(activation,Some(TwoPhaseActivation::ActivatedAt(active)) if active==at)
                && matches!(call, Some(TerminatorKind::Call { .. }))
            {
                answer(
                    Fact::Activate {
                        method: self.activation_method(issue, at),
                        loan: loan.clone(),
                    },
                    1,
                    k.slot,
                    format!("{at:?} {}", s.stmt),
                );
            }
            if loan.receiver.is_none() {
                loan.receiver = self.recipient(issue, at, loan.kind);
            }
            // A macro expansion contains several calls. Only identify
            // which expansion contains this edge, never call the edge
            // the end of the macro itself.
            let returning = match call {
                Some(TerminatorKind::Call {
                    func,
                    target: Some(t),
                    ..
                }) if t.start_location() == *to => {
                    let actor = if let Some(mac) = &s.format_macro {
                        CallEnd::InMacro(mac.clone())
                    } else if !self.mir[at.block]
                        .terminator()
                        .source_info
                        .span
                        .from_expansion()
                    {
                        self.callee(at, func)
                            .map_or(CallEnd::Anonymous, CallEnd::Named)
                    } else {
                        CallEnd::Anonymous
                    };
                    Some(actor)
                }
                _ => None,
            };
            let evidence = format!("region '?{} leaves scope on {at:?} -> {to:?}", loan.region);
            let purpose = if loan.receiver.is_none() {
                self.index_purpose(issue, at)
            } else {
                None
            };
            answer(
                Fact::End {
                    loan,
                    returning,
                    link,
                    possible: None,
                    purpose,
                    guard_end: None,
                    secondary: None,
                    operand: None,
                },
                5,
                k.slot,
                evidence,
            );
        }
    }
}
