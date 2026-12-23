//! Drop wording inputs for the single renderer. Identities and outcomes
//! come from MIR occurrences and drop elaboration, not the drawn state.

use std::collections::{BTreeMap, BTreeSet};
use rustc_middle::mir::{Body, Local, Location};
use rustc_middle::ty::{TyCtxt};
use crate::facts::schema::{BodyFacts, DropRoute, Fact, };

/// A move into a call's operand temporary (`_5 = move f` for `f(arg?)`)
/// on a path where the call doesn't run: the temporary, not the call,
/// has the value there, and the row its normal drop on that path is on.
#[derive(Clone, Copy)]
struct Staged { dropped: Option<usize> }

pub(crate) struct DropFacts {
    /// The temporaries each temporary is moved into (`TempMove::into`) or
    /// is an operand of (an aggregate, `[x; 1]`), for `temp_chain`.
    next: BTreeMap<Local, BTreeSet<Local>>,
    /// The local each assignment of a value (`Use`, an aggregate) stores
    /// into, by location.
    assigned: BTreeMap<Location, Local>,
    temps: BTreeSet<Local>,
}

/// D49 (lfG2): a value moved into a staged temporary (a tuple, struct,
/// array or enum value still being built, `(((left,), right), tail?)`),
/// and from it into each one that encloses it, that an early exit drops
/// before the value it was staged for exists (the exit's `TempDrop`).
pub(super) struct Residual {
}

/// txfix19: whether the value moved at `at` goes into a struct, tuple, array
/// or enum value MIR builds: the statement there builds it, or moves the
/// value into a compiler temporary (`_2 = move _1`) that the one statement
/// reading it (`_0 = Tag { label: move _2 }`) builds it from.
fn moved_into_aggregate(body: &Body<'_>, at: Location) -> bool {
    use rustc_middle::mir::AggregateKind;
    built_from_move(body, at).is_some_and(|(_, kind)| matches!(kind, AggregateKind::Adt(..) | AggregateKind::Tuple | AggregateKind::Array(_)))
}

/// txfix29: the aggregate (any kind, a closure's captures too) the value
/// moved at `at` goes into, as `moved_into_aggregate` follows it, and the
/// local that statement stores it in.
fn built_from_move<'a, 'tcx>(body: &'a Body<'tcx>, at: Location) -> Option<(Option<Local>, &'a rustc_middle::mir::AggregateKind<'tcx>)> {
    use rustc_middle::mir::{Operand, Rvalue, StatementKind};
    let mut stmt = body[at.block].statements.get(at.statement_index);
    let mut seen = BTreeSet::new();
    while let Some(StatementKind::Assign(a)) = stmt.map(|s| &s.kind) {
        if let Rvalue::Aggregate(kind, _) = &a.1 { return Some((a.0.as_local(), &**kind)); }
        // (A compiler temporary holding the moved value, read by one
        // statement only.)
        let (Rvalue::Use(Operand::Move(_)), Some(temp)) = (&a.1, a.0.as_local()) else { return None };
        if body.local_decls[temp].is_user_variable() || !seen.insert(temp) { return None; }
        let mut readers = body.basic_blocks.iter().flat_map(|d| &d.statements).filter(|s| match &s.kind {
            StatementKind::Assign(b) => match &b.1 {
                Rvalue::Use(op) => matches!(op, Operand::Move(p) if p.as_local() == Some(temp)),
                Rvalue::Aggregate(_, ops) => ops.iter().any(|op| matches!(op, Operand::Move(p) if p.as_local() == Some(temp))),
                _ => false,
            },
            _ => false,
        });
        stmt = readers.next();
        if readers.next().is_some() { return None; }
    }
    None
}

/// txfix29 (C005, C007, C051): what a moved value was built into when that
/// value isn't the destination's own: a closure's captures (the closure is
/// what the call or the binding gets), or the scrutinee a `match` builds
/// (`match (&mut x, y) { (Some(s), c) => .., z => .. }`), whose parts each
/// arm binds differently.
#[derive(Clone, Debug)]
enum IntoBuilt { Closure, Scrutinee(String) }

fn into_built<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location) -> Option<IntoBuilt> {
    use rustc_middle::mir::{AggregateKind, StatementKind};
    let (local, kind) = built_from_move(body, at)?;
    // (A scrutinee whose parts arms take apart differently: it, or a
    // field of it, is read in more than one block, `_26 = move _4` in one
    // arm and `_9 = move (_4.1)` in another; a `let` pattern's value
    // `let W(a) = W(x)`, read once, is the value being prepared.)
    let scrutinee = |local: Local| !body.local_decls[local].is_user_variable()
        && body.basic_blocks.iter().flat_map(|d| &d.statements)
            .any(|st| matches!(&st.kind, StatementKind::PlaceMention(p) if p.as_local() == Some(local)))
        && body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup && d.statements.iter().any(|st| matches!(&st.kind,
            StatementKind::Assign(a) if matches!(&a.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) if p.local == local))))
            .count() > 1;
    // (Not a closure called where it is written, `(move || drop(s))()`:
    // nothing is passed it; its call takes it, `FnOnce::call_once`.)
    let called_itself = |closure: Local| {
        let moved_on: Vec<Local> = body.basic_blocks.iter().flat_map(|d| &d.statements).filter_map(|st| match &st.kind {
            StatementKind::Assign(a) if matches!(&a.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) if p.as_local() == Some(closure)) => a.0.as_local(),
            _ => None,
        }).chain(std::iter::once(closure)).collect();
        body.basic_blocks.iter().any(|d| matches!(&d.terminator().kind, rustc_middle::mir::TerminatorKind::Call { func, args, .. }
            if crate::facts::draw_model::call_protocol(tcx, func) == Some("closure-call")
                && args.first().and_then(|a| a.node.place()).is_some_and(|p| moved_on.contains(&p.local))))
    };
    match kind {
        AggregateKind::Closure(..) | AggregateKind::Coroutine(..) | AggregateKind::CoroutineClosure(..) if !local.is_some_and(called_itself) => Some(IntoBuilt::Closure),
        AggregateKind::Tuple | AggregateKind::Array(_) | AggregateKind::Adt(..) if local.is_some_and(scrutinee) => {
            let built = match kind {
                AggregateKind::Tuple => crate::facts::draw_model::transfers::Built::Tuple,
                AggregateKind::Array(_) => crate::facts::draw_model::transfers::Built::Array,
                AggregateKind::Adt(def, variant, ..) => crate::facts::draw_model::transfers::Built::Named(tcx.adt_def(*def).variant(*variant).name.to_string()),
                _ => return None,
            };
            Some(IntoBuilt::Scrutinee(built.noun_phrase().to_html()))
        }
        _ => None,
    }
}

impl DropFacts {
    pub(crate) fn new<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, model: &crate::facts::draw_model::BodyModel) -> Self {
        let mut moves: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for row in &facts.rows {
            for ev in &row.facts {
                if let (Some(local), Fact::Move { path, to, .. }) = (ev.changed_local(), &ev.fact) {
                    let sites = moves.entry((local, path.clone())).or_default();
                    let site = (ev.occurrence.at, row.line, to.clone());
                    if !sites.contains(&site) { sites.push(site); }
                }
            }
        }
        let dominators = body.basic_blocks.dominators();
        let whole_arguments: BTreeSet<Location> = facts.value_flow.transfers.iter().filter_map(|(read, destinations)| {
            let whole = destinations.iter().filter_map(|d| match d {
                crate::facts::value_flow::ResultDestination::Argument(_, _, _, path) => Some(path.as_ref().is_some_and(Vec::is_empty)),
                _ => None,
            }).reduce(|a, b| a && b)?;
            whole.then_some(read.site.at)
        }).collect();
        let mut known_moves = BTreeMap::new();
        let mut into_aggregate = BTreeSet::new();
        let mut into_built_moves = BTreeMap::new();
        let mut preparing = BTreeSet::new();
        for ((local, name), sites) in moves {
            let [(moved_at, row, to)] = sites.as_slice() else { continue };
            // An operand can leave scope before its eventual destination
            // is initialized. Reuse the source transfer's staging proof.
            let aggregate = moved_into_aggregate(body, *moved_at);
            if model.transfers.iter().any(|t| t.source_side && t.staged && t.at == *moved_at && t.local == local
                && t.proof.argument.is_none()
                && (model.later_store(t)
                    || t.proof.destination_component.is_empty() && (aggregate || model.arrow_records.iter().any(|r|
                        r.at == Some(*moved_at) && (r.staged_binding.is_some() || r.staged_branch_result))))) {
                preparing.insert((local, name.clone()));
            }
            // (r57k1 A1: a value moved into an aggregate and taken back
            // out whole for the call, `drop((left, right).0)`: value flow
            // traces it to the argument itself, not a part of it.)
            if aggregate && !whole_arguments.contains(moved_at) { into_aggregate.insert((local, name.clone())); }
            if let Some(built) = into_built(tcx, body, *moved_at) { into_built_moves.insert((local, name.clone()), built); }
            // (D19: an operand an overloaded operator takes by value moves
            // into the expression as written, not into its trait method.)
            // (D17: moved in as a method call's receiver, into that call
            // as written: `shoes.into_iter()`.)
            let receiver_call = || crate::facts::draw_model::written_callee_at(tcx, body, *moved_at, &facts.bindings.locals)
                .filter(|w| w.strip_prefix(name.as_str()).and_then(|m| m.strip_prefix('.'))
                    .is_some_and(|m| !m.is_empty() && m.chars().all(|c| c.is_alphanumeric() || c == '_')))
                .filter(|w| to.strip_suffix("()").is_some_and(|callee| w.rsplit('.').next() == callee.rsplit("::").next()))
                .map(|w| format!("`{w}()`"));
            let to = crate::facts::draw_model::operator_consumer_at(tcx, body, *moved_at, to).map(|e| format!("`{e}`"))
                .or_else(receiver_call).unwrap_or_else(|| to.clone());
            // (A move into the temporary a call later takes, `_5 = move f`
            // before `f(arg?)`'s `?`: the call, its MIR terminator.)
            let staged_into = to.ends_with("()").then(|| body[moved_at.block].statements.get(moved_at.statement_index)).flatten()
                .and_then(|st| match &st.kind {
                    rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Move(_))) => a.0.as_local(),
                    _ => None,
                })
                .and_then(|temp| body.basic_blocks.iter_enumerated().find_map(|(bb, data)| match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { func, args, .. }
                        if std::iter::once(func).chain(args.iter().map(|a| &a.node)).any(|op| matches!(op, rustc_middle::mir::Operand::Move(p) if p.as_local() == Some(temp))) =>
                        Some((temp, bb)),
                    _ => None,
                }));
            // (D22: a move into the call a `for` loop makes, `into_iter`,
            // which the student didn't write: into the loop's iterator.)
            let into_call = if moved_at.statement_index == body[moved_at.block].statements.len() { Some(*moved_at) }
                else { staged_into.map(|(_, bb)| Location { block: bb, statement_index: body[bb].statements.len() }) };
            let to = if let Some(call) = into_call.filter(|&call| crate::facts::draw_model::occurrence_protocol(tcx, body, call) == Some("for-loop")) {
                let local_into_iter = matches!(
                    &body[call.block].terminator().kind,
                    rustc_middle::mir::TerminatorKind::Call { func, .. }
                        if func.const_fn_def().is_some_and(|(id, types)| {
                            tcx.is_lang_item(id, rustc_hir::LangItem::IntoIterIntoIter)
                                && rustc_middle::ty::Instance::try_resolve(
                                    tcx,
                                    body.typing_env(tcx),
                                    id,
                                    tcx.erase_and_anonymize_regions(types),
                                )
                                .ok()
                                .flatten()
                                .is_some_and(|i| i.def_id().is_local())
                        })
                );
                if local_into_iter {
                    "the call to `into_iter` for the `for` loop".to_owned()
                } else {
                    crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER.to_owned()
                }
            } else { to };
            let dominates = |from: Location, at: Location| dominators.is_reachable(from.block) && dominators.is_reachable(at.block) && dominators.dominates(from.block, at.block)
                && (from.block != at.block || from.statement_index <= at.statement_index);
            let normal_reaches_call = |from: rustc_middle::mir::BasicBlock, call: rustc_middle::mir::BasicBlock, temp: Local| -> bool {
                if from == call { return true; }
                let mut stack = vec![from];
                let mut visited = BTreeSet::new();
                while let Some(bb) = stack.pop() {
                    if !visited.insert(bb) { continue; }
                    let data = &body.basic_blocks[bb];
                    if data.is_cleanup { continue; }
                    if bb == call { return true; }
                    if matches!(data.terminator().kind, rustc_middle::mir::TerminatorKind::Drop { place, .. } if place.local == temp) {
                        continue;
                    }
                    match data.terminator().kind {
                        rustc_middle::mir::TerminatorKind::FalseEdge { real_target, .. } | rustc_middle::mir::TerminatorKind::FalseUnwind { real_target, .. } => {
                            stack.push(real_target);
                        }
                        _ => {
                            for succ in crate::facts::graph::borrow_edges(data.terminator()) {
                                if !body.basic_blocks[succ].is_cleanup {
                                    stack.push(succ);
                                }
                            }
                        }
                    }
                }
                false
            };
            // An early exit can bypass the store even on the same
            // source row. The component is then still in a temporary.
            let stores: BTreeSet<_> = model.transfers.iter().filter(|t| t.source_side && t.staged
                && t.at == *moved_at && t.local == local && t.proof.argument.is_none() && !t.proof.destination_component.is_empty())
                .filter_map(|t| t.proof.final_at).collect();
            for at in facts.rows.iter().flat_map(|r| &r.facts).flat_map(|e|
                [Some(e.occurrence.at), e.occurrence.exit, e.occurrence.successor].into_iter().flatten()) {
                if dominates(*moved_at, at) {
                    // (Where the call doesn't run on the way here, its
                    // temporary is dropped instead: the elaborated drop of
                    // it that this path runs. If `call` is still reachable on
                    // normal edges without dropping `temp` — e.g. `z` going out
                    // of scope on `break z` inside `take(loop { break z; })` —
                    // the call DOES run on this path.)
                    let staged = staged_into.filter(|&(temp, call)| !dominators.dominates(call, at.block) && !normal_reaches_call(at.block, call, temp)).map(|(temp, call)| Staged {
                        dropped: facts.rows.iter().find_map(|r| r.facts.iter().any(|ev| ev.drop_route != DropRoute::Unwind
                            && ev.changed_local() == Some(temp) && matches!(ev.fact, Fact::Drop { .. } | Fact::TempDrop { .. })
                            && dominates(*moved_at, ev.occurrence.at) && !dominators.dominates(call, ev.occurrence.at.block)
                            && (dominators.dominates(ev.occurrence.at.block, at.block) || dominators.dominates(at.block, ev.occurrence.at.block)))
                            .then_some(r.line)),
                    });
                    known_moves.insert((local, name.clone(), at), (*row, to.clone(), staged, !stores.is_empty() && stores.iter().all(|&store| !dominates(store, at))));
                }
            }
        }
        // (The temporaries each one is moved into, `TempMove::into`.)
        let mut next: BTreeMap<Local, BTreeSet<Local>> = BTreeMap::new();
        for t in &facts.temps {
            for m in t.moves.iter().filter(|m| m.from.local == t.local && m.from.projection.is_empty()) {
                if let Some(into) = &m.into { next.entry(t.local).or_default().insert(into.local); }
            }
        }
        let temps: BTreeSet<Local> = facts.temps.iter().map(|t| t.local).collect();
        // (And the aggregates each is an operand of, `[x; 1]` too; a
        // temporary anything borrows can be emptied through the borrow,
        // `Some(s).take()`: its drop proves nothing about what it holds.)
        let mut borrowed: BTreeSet<Local> = BTreeSet::new();
        let mut assigned = BTreeMap::new();
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, st) in data.statements.iter().enumerate() {
                let rustc_middle::mir::StatementKind::Assign(a) = &st.kind else { continue };
                // (A value moved or copied whole into a local, or built into
                // one: not an operator's or a test's result, D51.)
                if let (Some(local), rustc_middle::mir::Rvalue::Use(_) | rustc_middle::mir::Rvalue::Aggregate(..) | rustc_middle::mir::Rvalue::Repeat(..))
                    = (a.0.as_local(), &a.1) {
                    assigned.insert(Location { block: bb, statement_index }, local);
                }
                use rustc_middle::mir::{Operand, Rvalue};
                let operands: Vec<&Operand<'_>> = match &a.1 {
                    Rvalue::Aggregate(_, ops) => ops.iter().collect(),
                    Rvalue::Repeat(op, _) => vec![op],
                    Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) => { borrowed.insert(p.local); Vec::new() }
                    _ => Vec::new(),
                };
                if !temps.contains(&a.0.local) { continue; }
                for op in operands {
                    if let Operand::Move(p) = op { if temps.contains(&p.local) { next.entry(p.local).or_default().insert(a.0.local); } }
                }
            }
        }
        let temp_drops: Vec<(usize, Location, Local)> = facts.rows.iter().flat_map(|r| r.facts.iter().map(move |ev| (r.line, ev)))
            .filter_map(|(line, ev)| match &ev.fact {
                // (Whole: nothing was moved out of it, so it still holds what
                // each source moved in.)
                Fact::TempDrop { place, remainder, .. } if ev.drop_route != DropRoute::Unwind && place.projection.is_empty()
                    && remainder.value == crate::facts::schema::TempValue::Whole =>
                    Some((line, ev.occurrence.exit?, place.local)),
                _ => None,
            }).collect();
        let mut residuals = Vec::new();
        let mut call_skipped = BTreeSet::new();
        for ev in facts.rows.iter().flat_map(|r| &r.facts) {
            let (Some(source), Fact::Move { path, .. }) = (ev.changed_local(), &ev.fact) else { continue };
            let at = ev.occurrence.at;
            let Some(rustc_middle::mir::StatementKind::Assign(assign)) = body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { continue };
            let Some(first) = Some(assign.0.local).filter(|l| temps.contains(l)) else { continue };
            // (txfix20: a call's argument, moved whole into it, that a
            // normal route drops whole after the move: that route never
            // starts the call.)
            let argument = matches!(assign.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Move(_)))
                && body.basic_blocks.iter().any(|data| matches!(&data.terminator().kind, rustc_middle::mir::TerminatorKind::Call { args, .. }
                    if args.iter().any(|a| matches!(&a.node, rustc_middle::mir::Operand::Move(p) if p.as_local() == Some(first)))));
            if argument && temp_drops.iter().any(|&(_, exit, temp)| temp == first
                && dominators.is_reachable(exit.block) && dominators.dominates(at.block, exit.block)) {
                call_skipped.insert(at);
            }
            // (A value being built: the move is an aggregate's operand, or
            // its temporary is moved into one. A call's operand temporary,
            // which the call consumes, is `Staged`'s.)
            let aggregate = matches!(assign.1, rustc_middle::mir::Rvalue::Aggregate(..) | rustc_middle::mir::Rvalue::Repeat(..));
            let chain: BTreeSet<Local> = temp_chain(&next, first).into_iter().collect();
            if !aggregate && chain.len() == 1 || chain.iter().any(|t| borrowed.contains(t)) { continue; }
            for &(row, exit, temp) in temp_drops.iter().filter(|(_, exit, temp)| chain.contains(temp)
                && dominators.is_reachable(exit.block) && dominators.dominates(at.block, exit.block)) {
                residuals.push(Residual {      });
            }
        }
        Self {
            
            
            
            next,
            assigned,
            temps,
            
            
            
            
            
            
            
            
            
            
            
        }
    }

    /// D42 (K9, lanerev §3.3): the temporaries a value the statement at
    /// `at` stores into a temporary goes on into: that temporary, then each
    /// one it is moved into or is an operand of, nearest first
    /// (`temp_chain`). Empty where `at` stores into no temporary.
    pub(super) fn temps_from(&self, at: Location) -> Vec<Local> {
        self.assigned.get(&at).filter(|l| self.temps.contains(l)).map_or_else(Vec::new, |&l| temp_chain(&self.next, l))
    }

    /// Whether `local` is a compiler temporary.
    pub(super) fn is_temp(&self, local: Local) -> bool {
        self.temps.contains(&local)
    }

}

/// `first`, then each temporary its value goes on into (`next`: moved
/// into, or an operand of an aggregate), breadth first: the nearest
/// enclosing value before the outer ones.
fn temp_chain(next: &BTreeMap<Local, BTreeSet<Local>>, first: Local) -> Vec<Local> {
    let mut chain = vec![first];
    let mut i = 0;
    while let Some(&t) = chain.get(i) {
        for &n in next.get(&t).into_iter().flatten() {
            if !chain.contains(&n) { chain.push(n); }
        }
        i += 1;
    }
    chain
}

/// Describe the value on this cleanup edge, after drop elaboration.
/// `needs_drop`: the place's MIR type has drop glue (the noun is the
/// typed rap's resource proof). `generic`: the place's type has a type
/// parameter, so whether a destructor runs depends on the concrete type.
/// S4: how an `exit_text` clause ends structurally, replacing English string
/// matching in `exit_scope_subsumed` (`ends_with("goes out of scope here")`,
/// `starts_with(';')`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ScopeDetail {
    #[default]
    None,
    /// Bare `"{n} goes out of scope here"` with no trailing detail.
    Bare,
    /// `"{n} goes out of scope here; ..."` (subsumes `Bare` on the same route).
    WithSemicolon,
    /// `"{n} goes out of scope here. ..."` (period-separated detail).
    WithPeriod,
}
