//! Drop wording inputs for the single renderer. Identities and outcomes
//! come from MIR occurrences and drop elaboration, not the drawn state.

use crate::row_space::RowOf;
use std::collections::{BTreeMap, BTreeSet};

use rustc_middle::mir::{Body, Local, Location};
use rustc_middle::ty::{TyCtxt, TypeVisitableExt};

use crate::facts::schema::{BodyFacts, DropRoute, Ev, Fact, ScopeEnd, ScopeEnds};
use crate::facts::draw_model::ModelBoundary;

/// A move into a call's operand temporary (`_5 = move f` for `f(arg?)`)
/// on a path where the call doesn't run: the temporary, not the call,
/// has the value there, and the row its normal drop on that path is on.
#[derive(Clone, Copy)]
struct Staged { dropped: Option<usize> }

pub(crate) struct DropFacts {
    ends: ScopeEnds,
    facts: Vec<(usize, Ev)>,
    generic: BTreeSet<Local>,
    moves: BTreeMap<(Local, String, Location), (usize, String, Option<Staged>, bool)>,
    /// txfix19: the moves (by place) whose MIR statement builds a struct,
    /// tuple, array or enum value from the moved operand (`take(Some(m2))`,
    /// `Tag { label: s }` returned): the value becomes part of what the call
    /// or the caller gets, never that value itself.
    into_aggregate: BTreeSet<(Local, String)>,
    /// txfix29: the moves into a closure's captures or a `match`'s
    /// scrutinee (`into_built`).
    into_built: BTreeMap<(Local, String), IntoBuilt>,
    preparing: BTreeSet<(Local, String)>,
    named_columns: BTreeSet<(Local, String)>,
    /// The bindings that share a display name (`same_name_bindings`).
    same_names: BTreeMap<String, Vec<(Local, (usize, usize))>>,
    exit_positions: BTreeMap<crate::facts::Occurrence, (usize, usize)>,
    pub(super) scope_notes: Vec<(Local, String, crate::facts::PlaceId, ScopeEnd)>,
    residuals: Vec<Residual>,
    /// The temporaries each temporary is moved into (`TempMove::into`) or
    /// is an operand of (an aggregate, `[x; 1]`), for `temp_chain`.
    next: BTreeMap<Local, BTreeSet<Local>>,
    /// The local each assignment of a value (`Use`, an aggregate) stores
    /// into, by location.
    assigned: BTreeMap<Location, Local>,
    temps: BTreeSet<Local>,
    /// txfix20: the moves into a call's argument temporary (`_3 = move s`
    /// for `take(s, bar()?)`) that a path drops whole on a normal route
    /// (the `?`'s early return) instead of passing it to the call, by the
    /// move's location: there the call never starts.
    call_skipped: BTreeSet<Location>,
    /// r57k1 A1: the reads whose value reaches a call as the whole
    /// argument (value flow), even through an aggregate MIR builds and
    /// takes apart, `drop((left, right).0)`, by the read's location.
    whole_arguments: BTreeSet<Location>,
}

/// D49 (lfG2): a value moved into a staged temporary (a tuple, struct,
/// array or enum value still being built, `(((left,), right), tail?)`),
/// and from it into each one that encloses it, that an early exit drops
/// before the value it was staged for exists (the exit's `TempDrop`).
pub(super) struct Residual {
    pub source: Local,
    pub name: String,
    /// The `TempDrop`'s row and exit.
    pub row: usize,
    pub exit: Location,
    /// The temporary dropped there.
    pub temp: Local,
    /// Every value of the source's type owns a resource (G2's noun).
    pub resource: bool,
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
        let never_returning = &model.never_returning;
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
            let to = if into_call.is_some_and(|call| crate::facts::draw_model::occurrence_protocol(tcx, body, call) == Some("for-loop")) {
                crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER.to_owned()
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
                            for succ in data.terminator().successors() {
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
            let ty = tcx.erase_and_anonymize_regions(body.local_decls[source].ty);
            let resource = crate::facts::value_flow::always_needs_drop(tcx, ty, body.typing_env(tcx));
            for &(row, exit, temp) in temp_drops.iter().filter(|(_, exit, temp)| chain.contains(temp)
                && dominators.is_reachable(exit.block) && dominators.dominates(at.block, exit.block)) {
                residuals.push(Residual { source, name: path.clone(), row, exit, temp, resource });
            }
        }
        Self {
            residuals,
            call_skipped,
            whole_arguments,
            next,
            assigned,
            temps,
            ends: facts.scope_ends.clone(),
            facts: facts.rows.iter().flat_map(|r| r.facts.iter()
                .filter(|ev| ev.drop_route != DropRoute::Unwind && matches!(ev.fact, Fact::Drop { .. } | Fact::TempDrop { .. }))
                .map(move |ev| (r.line, ev.clone()))).collect(),
            generic: body.local_decls.iter_enumerated().filter_map(|(l, d)| {
                let ty = tcx.erase_and_anonymize_regions(d.ty);
                ty.has_non_region_param().then_some(l)
            }).collect(),
            moves: known_moves,
            preparing,
            into_aggregate,
            into_built: into_built_moves,
            named_columns: facts.columns.iter().filter(|c| c.needs_drop).map(|c| (c.local, c.name.clone())).collect(),
            same_names: crate::facts::draw_model::same_name_bindings(tcx, body, facts),
            exit_positions: facts.rows.iter().flat_map(|r| &r.facts).filter_map(|ev| {
                let at = ev.occurrence.exit?;
                let span = body.source_info(at).span.source_callsite();
                let (row, col) = tcx.start_of(span);
                Some((ev.occurrence, (row.0, col)))
            }).collect(),
            scope_notes: facts.columns.iter().flat_map(|c| facts.scope_ends.for_place(c.local, &c.name).iter()
                // (Not one only a call that never returns leads to.)
                .filter(|end| end.effect.runs() && !end.optional_unwind && end.input().is_some() && !never_returning.cuts_all(&end.effect_locations))
                .map(move |end| (c.local, c.name.clone(), c.place.clone(), end.clone()))).collect(),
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

    /// The staged temporaries holding `name`'s moved value that an exit
    /// drops (`Residual`).
    pub(super) fn residuals_of<'a>(&'a self, local: Local, name: &'a str) -> impl Iterator<Item = &'a Residual> + 'a {
        self.residuals.iter().filter(move |r| r.source == local && r.name == name)
    }

    /// Whether `at` is on an exit that drops a staged temporary holding
    /// `name`'s moved value: there, the value it was staged for is never
    /// built.
    fn staged_on_exit(&self, local: Local, name: &str, at: Location) -> bool {
        self.residuals.iter().any(|r| r.source == local && r.name == name && self.facts.iter()
            .any(|(_, ev)| ev.occurrence.at == at && ev.occurrence.exit == Some(r.exit)))
    }

    pub(super) fn generic(&self, local: Option<Local>) -> bool {
        local.is_some_and(|l| self.generic.contains(&l))
    }

    pub(super) fn exit_position_of(&self, occurrence: crate::facts::Occurrence) -> Option<(usize, usize)> {
        self.exit_positions.get(&occurrence).copied()
    }

    /// Only name a destination when this place has one move site. Multiple
    /// reaching moves need path provenance; the shorter explanation stays true.
    pub(super) fn moved(&self, local: Option<Local>, name: &str, at: Option<Location>, source_to_panel: &BTreeMap<usize, usize>) -> String {
        self.moved_site(local, name, at, source_to_panel).unwrap_or_else(|| ": its value was moved out earlier".to_owned())
    }

    /// The panel row of the place's one known move site (`moved_site`).
    pub(super) fn moved_row(&self, local: Option<Local>, name: &str, at: Option<Location>, source_to_panel: &BTreeMap<usize, usize>) -> Option<usize> {
        let (row, ..) = local.zip(at).and_then(|(l, at)| self.moves.get(&(l, name.to_owned(), at)))?;
        source_to_panel.get(row).copied()
    }

    /// txfix20: the move at `at` is into a call's argument that some
    /// normal route drops before the call starts (`call_skipped`).
    pub(super) fn call_may_not_start(&self, at: Location) -> bool {
        self.call_skipped.contains(&at)
    }

    /// r57k1 A1: the value read at `at` reaches its call as the whole
    /// argument, `drop((left, right).0)` (`whole_arguments`).
    pub(super) fn whole_argument(&self, at: Location) -> bool {
        self.whole_arguments.contains(&at)
    }

    /// `moved`, when the place's one move site is known.
    pub(super) fn moved_site(&self, local: Option<Local>, name: &str, at: Option<Location>, source_to_panel: &BTreeMap<usize, usize>) -> Option<String> {
        use crate::svg_generator::hover_messages::styled_name_html;
        let (row, to, staged, before_store) = local.zip(at).and_then(|(l, at)| self.moves.get(&(l, name.to_owned(), at)))?;
        let line = source_to_panel.get(row).map(|row| format!(" at L{row}")).unwrap_or_default();
        // (On an exit that drops the temporary it was staged in, the value
        // it was moved toward is never built: no destination is named. It
        // went into the temporary, as cx-rv3-lfL's K5 says.)
        let staged_exit = local.zip(at).is_some_and(|(l, at)| self.staged_on_exit(l, name, at));
        let reason = if staged_exit {
            format!("its value was moved into a temporary{line}")
        } else if let Some(staged) = staged {
            let dropped = staged.dropped.and_then(|r| source_to_panel.get(&r))
                .map(|r| format!("; the temporary holding it is dropped at L{r}")).unwrap_or_default();
            format!("its value was moved out{line} for the call {}, which doesn't start on this path{dropped}", styled_name_html(to))
        } else if let Some(IntoBuilt::Scrutinee(built)) = local.and_then(|l| self.into_built.get(&(l, name.to_owned())))
            .filter(|_| self.named_columns.iter().any(|(_, name)| name == to)) {
            // (txfix29 C005: the scrutinee holds it, not the one arm's
            // binding the facts followed it to; what each arm binds out of
            // it differs, as the move's own dot says.)
            format!("its value was moved into {built}{line}")
        } else if let Some(call) = to.strip_suffix("()").filter(|call| !call.is_empty() && !self.named_columns.iter().any(|(_, name)| name == call)
            && local.is_some_and(|l| matches!(self.into_built.get(&(l, name.to_owned())), Some(IntoBuilt::Closure)))) {
            // (txfix29 C007, C051: into the captures of a closure passed to a
            // call, as the move's arrow says; the call gets the closure.)
            format!("its value was moved into the closure passed to {}{line}", styled_name_html(call))
        } else if to == "<return>" && local.is_some_and(|l| self.into_aggregate.contains(&(l, name.to_owned()))) {
            format!("its value became part of the value returned to the caller{line}")
        } else if to == "<return>" {
            format!("its value was moved to the caller{line}")
        } else if to == crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER {
            format!("its value was moved into {to}{line}")
        } else if let Some(expression) = crate::facts::draw_model::operator_written(to) {
            format!("its value was moved into {}{line}", styled_name_html(expression))
        } else if self.named_columns.iter().any(|(_, name)| name == to) || to.ends_with("()") {
            // (Into another binding of the same name: told apart.)
            let told = (crate::expr_visitor_utils::display_text(to) == crate::expr_visitor_utils::display_text(name))
                .then(|| crate::facts::draw_model::told_apart_at(&self.same_names, to, None, &local.into_iter().collect())).flatten();
            // (bkfix2 10: a call by its name, as the move arrow names it,
            // "moved to `push` at L4", not `push()`; a closure called
            // through a binding of that name keeps its call, `f()`.)
            let shown = to.strip_suffix("()").filter(|call| !call.is_empty() && !self.named_columns.iter().any(|(_, name)| name == call)).unwrap_or(to);
            let part = to.ends_with("()") && local.is_some_and(|l| self.into_aggregate.contains(&(l, name.to_owned())));
            match told {
                None if !part && (*before_store || local.is_some_and(|l| self.preparing.contains(&(l, name.to_owned())))) =>
                    format!("its value was moved into the value being prepared for {}{line}", styled_name_html(shown)),
                _ if part => format!("its value became part of the value passed to {}{line}", styled_name_html(shown)),
                Some(declared) => format!("its value was moved to {} (declared {declared}){line}", styled_name_html(shown)),
                None => format!("its value was moved to {}{line}", styled_name_html(shown)),
            }
        } else {
            format!("its value was moved out{line}")
        };
        Some(format!(": {reason}"))
    }

    pub(super) fn end(&self, local: Option<Local>, name: &str, at: Option<Location>) -> Option<ScopeEnd> {
        let at = at?;
        let ends: Vec<_> = self.ends.for_place(local?, name).iter().filter(|end| {
            end.inputs.iter().any(|input| match input {
                crate::facts::schema::ScopeInput::Normal { effect, .. } => effect.at == at,
                crate::facts::schema::ScopeInput::Exit(point) => match point {
                    crate::facts::schema::SegmentPoint::Before(l) | crate::facts::schema::SegmentPoint::After(l) => *l == at,
                    crate::facts::schema::SegmentPoint::Edge { from, .. } => *from == at,
                },
                crate::facts::schema::ScopeInput::Unlocated => false,
            })
        }).collect();
        ScopeEnd::across(&ends)
    }

    pub(super) fn how(&self, local: Option<Local>, name: &str, boundary: &ModelBoundary) -> Option<crate::facts::schema::DropHow> {
        let local = local?;
        let at = boundary.at?;
        let how: BTreeSet<_> = self.facts.iter().filter_map(|(_, ev)| {
            if ev.changed_local() != Some(local) || ![Some(ev.occurrence.at), ev.occurrence.exit, ev.occurrence.successor].contains(&Some(at)) { return None; }
            match &ev.fact { Fact::Drop { path, how, .. } if path == name => Some(*how), _ => None }
        }).collect();
        how.first().copied().filter(|_| how.len() == 1)
    }

}

pub(super) fn scope_text(name: &str, end: &ScopeEnd, generic: bool) -> String {
    use crate::facts::schema::ScopeDrop;
    use crate::svg_generator::hover_messages::styled_name_html;
    let n = styled_name_html(name);
    let mut text = match end.effect {
        ScopeDrop::Whole => format!("{n}'s value is dropped here"),
        ScopeDrop::Remaining => format!("The initialized parts remaining in {n} are dropped here"),
        _ => format!("Any initialized value still held by {n} is dropped here"),
    };
    if generic { text.push_str(" if its concrete type needs drop"); }
    if end.box_has_allocation { text.push_str("; any Box allocation it still owns is freed"); }
    text.push('.');
    text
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

/// S4: structured result of `exit_text` so callers never parse English back
/// for "goes out of scope here", "is dropped here", or "drop flag".
pub(super) struct ExitText {
    pub text: String,
    pub clauses: Vec<crate::svg_generator::svg_frontend::statement::Clause>,
    pub drops: bool,
    pub scope_here: bool,
    pub scope_detail: ScopeDetail,
    pub definite_drop_here: bool,
    pub has_drop_flag: bool,
}

/// Wording for a place's scope end at an early exit (`return`, `break`,
/// `continue`, `?`), plus whether its drop runs (`drops`) and structured
/// scope/drop flags. `moved`: where the value was moved to, when that is
/// known (`DropFacts::moved_site`). Shared by the exit's dot and its note.
#[allow(clippy::too_many_arguments)]
pub(super) fn exit_text(
    name: &str,
    res: &str,
    note: &crate::svg_generator::hover_messages::DropNote,
    end: &crate::facts::ScopeEnd,
    needs_drop: bool,
    generic: bool,
    moved: Option<String>,
    temp_creator: Option<&str>,
) -> ExitText {
    use crate::facts::ScopeDrop;
    use crate::svg_generator::hover_messages::{scope_end_lead, styled_name_html};
    use crate::svg_generator::svg_frontend::statement::{render_clauses, Clause, ClauseTag};
    let n = styled_name_html(name);
    let scope = scope_end_lead(name, temp_creator, true);
    let simple = |text: String, tag: ClauseTag, drops: bool, scope_here: bool, scope_detail: ScopeDetail, definite_drop_here: bool, has_drop_flag: bool| {
        let clauses = vec![Clause::tagged(text.clone(), tag)];
        ExitText { text, clauses, drops, scope_here, scope_detail, definite_drop_here, has_drop_flag }
    };
    if !needs_drop {
        return simple(scope, ClauseTag::Normal, false, true, ScopeDetail::Bare, false, false);
    }
    if end.fieldless_on_exit {
        return simple(format!("{scope}; no payload remains to drop (the selected variant has no fields)"), ClauseTag::NoPayloadRemains, false, true, ScopeDetail::WithSemicolon, false, false);
    }
    if end.empty_after_refinement {
        // (r57k4 C714: nothing remains on any path that runs, but the
        // compiled drop still tests a flag: the compiler also checks a path
        // that never runs (`if flag { if flag {…} else { p = …; } }`), on
        // which the place holds a value, as the scope ends say elsewhere.)
        let flag = if end.flag {
            format!(". Rust still tests a runtime drop flag here: the compiler also considers a path that never runs, on which {n} would hold a value")
        } else { String::new() };
        return simple(format!("{scope}; no initialized resource remains to drop on this path{flag}"), ClauseTag::Normal, false, true, ScopeDetail::WithSemicolon, false, false);
    }
    if matches!(end.effect, ScopeDrop::Remaining | ScopeDrop::Empty) {
        if let Some(partial) = &end.partial {
            let scope_here = end.effect == ScopeDrop::Empty && end.has_value;
            let (lead, lead_tag) = if scope_here {
                (format!("{scope}; no payload remains to drop"), ClauseTag::NoPayloadRemains)
            } else {
                (scope_end_lead(name, temp_creator, false), ClauseTag::Normal)
            };
            let clauses = crate::svg_generator::hover_messages::event_dot_partial_scope_drop_clauses(
                &name.to_owned(), &lead, lead_tag, partial, false, end.box_contents_need_drop.is_some().then_some(end.box_has_allocation));
            let text = render_clauses(&clauses);
            let has_drop_flag = end.flag || !partial.conditional.is_empty();
            let scope_detail = if scope_here { ScopeDetail::WithSemicolon } else { ScopeDetail::None };
            return ExitText { text, clauses, drops: end.effect.runs(), scope_here, scope_detail, definite_drop_here: false, has_drop_flag };
        }
    }
    if generic && end.effect.runs() {
        let held = match end.effect {
            ScopeDrop::Remaining => format!("any initialized part remaining in {n}"),
            _ => format!("any value still held by {n}"),
        };
        let flag = if end.flag { " (a runtime drop flag decides)" } else { "" };
        return simple(format!("{scope}; {held} is dropped here if its concrete type needs drop{flag}"), ClauseTag::Normal, true, true, ScopeDetail::WithSemicolon, !end.flag, end.flag);
    }
    // (A Box whose contents left earlier, `return *b;`: the Box itself
    // wasn't moved; only its allocation is freed, F024. Never the drop
    // note's "(including the String it holds)": that String was moved.)
    if end.payload_moved && end.effect.runs() && end.box_contents_need_drop.is_some() {
        let hedge = crate::svg_generator::hover_messages::box_allocation_hedge(end.box_has_allocation);
        return simple(format!("{scope}. Its contents were moved out earlier, so the Box doesn't drop them; only its heap allocation{hedge} is freed"), ClauseTag::Normal, true, true, ScopeDetail::WithPeriod, false, false);
    }
    let (holds, rest) = (note.holds.as_str(), note.after.as_str());
    let flag = if end.flag { " (a runtime drop flag decides)" } else { "" };
    let (detail, tag, scope_detail, definite_drop_here, has_drop_flag) = match end.effect {
        ScopeDrop::Whole if end.may_have_empty_variant && res == "value" =>
            (format!("{scope}. Any value{holds} in its active variant is dropped here{rest}"), ClauseTag::Normal, ScopeDetail::WithPeriod, true, false),
        ScopeDrop::Conditional if res == "value" && !holds.is_empty() =>
            (format!("{scope}. Its value{holds} is dropped here if initialized{flag}{rest}"), ClauseTag::Normal, ScopeDetail::WithPeriod, !end.flag, end.flag),
        ScopeDrop::Whole if end.may_have_empty_variant => (format!("{scope}; any {res}{holds} in its active variant is dropped here{rest}"), ClauseTag::Normal, ScopeDetail::WithSemicolon, true, false),
        ScopeDrop::Whole => (format!("{scope}; {n}'s {res}{holds} is dropped here{rest}"), ClauseTag::Normal, ScopeDetail::WithSemicolon, true, false),
        ScopeDrop::Conditional => (format!("{scope}; {n}'s {res}{holds} is dropped here if it is initialized{flag}{rest}"), ClauseTag::Normal, ScopeDetail::WithSemicolon, !end.flag, end.flag),
        // (Only what is left: the drop note's "(including …)" names the
        // whole value, and part of it is gone.)
        ScopeDrop::Remaining => (format!("{scope}; the initialized parts remaining in {n} are dropped here{rest}"), ClauseTag::Normal, ScopeDetail::WithSemicolon, false, false),
        ScopeDrop::ByPath => (format!("{scope}; any initialized {res}{holds} still held by {n} is dropped here{rest}"), ClauseTag::Normal, ScopeDetail::WithSemicolon, true, false),
        ScopeDrop::Empty if end.unassigned => (format!("{scope}; no {res} is dropped because it has no initialized value"), ClauseTag::Normal, ScopeDetail::WithSemicolon, false, false),
        ScopeDrop::Empty if end.moved && res == "value" => (match moved {
            Some(reason) => format!("{scope}. No value is dropped{reason}"),
            None => format!("{scope}. No value is dropped because its value was moved out"),
        }, ClauseTag::Normal, ScopeDetail::WithPeriod, false, false),
        ScopeDrop::Empty if end.moved => (match moved {
            Some(reason) => format!("{scope}; no {res} is dropped{reason}"),
            None => format!("{scope}; no {res} is dropped because its value was moved out"),
        }, ClauseTag::Normal, ScopeDetail::WithSemicolon, false, false),
        ScopeDrop::Empty => (format!("{scope}; no payload remains to drop"), ClauseTag::NoPayloadRemains, ScopeDetail::WithSemicolon, false, false),
        ScopeDrop::Storage => (scope, ClauseTag::Normal, ScopeDetail::Bare, false, false),
    };
    simple(detail, tag, end.effect.runs(), true, scope_detail, definite_drop_here, has_drop_flag)
}

/// A scope input and an effect occurrence (an `EffectId`'s, task A)
/// describe the same compiler occurrence. Sharing a source row is
/// insufficient (two exits may be on that row).
pub(super) fn same_occurrence_at(end: &ScopeEnd, occurrence: &crate::facts::Occurrence) -> bool {
    use crate::facts::schema::{ScopeInput, SegmentPoint};
    end.inputs.iter().any(|input| match input {
        ScopeInput::Normal { effect, .. } => occurrence.exit.is_none() && effect.at == occurrence.at,
        ScopeInput::Exit(SegmentPoint::Before(at) | SegmentPoint::After(at)) => occurrence.exit == Some(*at),
        ScopeInput::Exit(SegmentPoint::Edge { from, to }) => occurrence.exit == Some(*from) && occurrence.successor == Some(*to),
        ScopeInput::Unlocated => false,
    })
}

pub(super) fn iterator_remainder_text(drop: &crate::facts::draw_model::DropRecord) -> Option<String> {
    if drop.generic || drop.route == DropRoute::Unwind || drop.id.occurrence.exit.is_some() { return None; }
    let fields = drop.iterator_rest.as_ref()?;
    let names: Vec<_> = fields.iter().map(|f| format!("`{f}`")).collect();
    let (last, rest) = names.split_last()?;
    let names_joined = if rest.is_empty() { last.clone() } else { format!("{} and {last}", rest.join(", ")) };
    let (verb, object) = if names.len() == 1 { ("is", "it") } else { ("are", "them") };
    Some(format!("At the end of each pass, the {} of that pass's element {verb} dropped: the pattern doesn't move {object} out.",
        names_joined))
}

/// Wording for one model drop; its type and route belong to the projected
/// value, never to the column that carries the explanation.
pub(super) fn drop_text(drop: &crate::facts::draw_model::DropRecord) -> String {
    use crate::svg_generator::hover_messages::styled_name_html;
    let n = drop.label_phrase.as_ref().map_or_else(|| styled_name_html(&drop.label), crate::facts::place_wording::PlacePhrase::to_html);
    let value = if drop.at_reassign { format!("the previous value of {n}") } else { n };
    use crate::facts::schema::DropHow;
    let mut text = if let Some(has_allocation) = drop.box_emptied {
        // (txfix4 item 2: a Box whose contents were moved out on every
        // path here: only its allocation is freed.)
        let hedge = crate::svg_generator::hover_messages::box_allocation_hedge(has_allocation);
        if drop.at_reassign { format!("The Box allocation{hedge} of {value} is freed here; its contents were moved out earlier") }
        else { format!("{value}'s Box allocation{hedge} is freed here; its contents were moved out earlier") }
    } else {
        let mut text = match drop.how {
            DropHow::NothingToDrop => return String::new(),
            DropHow::DropsRest => format!("The initialized parts remaining in {value} are dropped here"),
            DropHow::DropsIfInit => format!("Any initialized parts still held in {value} are dropped here"),
            DropHow::Drops if drop.temporary => format!("{value} is dropped here"),
            DropHow::Drops => format!("The value held in {value} is dropped here"),
        };
        if drop.generic { text.push_str(" if its concrete type needs drop"); }
        if drop.flag && drop.how == DropHow::DropsIfInit { text.push_str(" (a runtime drop flag decides)"); }
        if drop.frees_box { text.push_str("; any Box allocation it still owns is freed"); }
        text
    };
    text.push('.');
    if drop.extended { text.push_str(" A let binding extended this temporary's lifetime beyond its statement."); }
    if drop.route == DropRoute::Unwind {
        let mut chars = text.chars();
        let text = chars.next().map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect());
        format!("If this operation unwinds and cleanup completes, {text} Execution does not continue along the normal path.")
    } else if let Some(rest) = iterator_remainder_text(drop) {
        format!("{rest} {text}")
    } else { text }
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
