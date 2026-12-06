//! The single-source renderer (#1966, round B2; the only renderer since the flip, D38).
//!
//! Draws a timeline panel from the fact layer's `DrawModel` alone (plus
//! the walk's labels and annotations): strokes are the model's intervals,
//! dots its boundaries, arm columns its per-place forks, arrows its
//! arrows, and the text comes from sentence templates over the boundary's
//! effects with the walk's syntax-only ingredients (`annotations.rs`).
//! Nothing here reads walk events, `event_order`'s binding, the
//! `end_placement` producers or the anchor lookups. The default renderer
//! is untouched; this module only runs when the variable is set.
//!
//! Layout reuses the default's rows (the code panel's row map) and column
//! positions (`compute_column_layout`), and the SVG primitives
//! (`append_line`, the dot and arrow markup, `Rv` attributes), so element
//! ids keep the `col@L{row}:{kind}:{detail}` scheme.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::annotations::{Annotation, EffectKind as AnnKind, Ingredient};
use crate::facts::draw_model::{arm_lane, lane_of, mark_lane, Arrival, Arrow, BodyModel, CellRef, EffectKind as Fx, Interval, Lender, ModelBoundary, Permission, PlaceBranch, Selection};
use crate::facts::table::{FunctionStart, ObservedCell, RowPlanColumn, StateTable};
use crate::facts::SegmentPoint;
use super::titles::{self, ColumnIndex, SideFacts};
use crate::facts::semantics::{BorrowTarget, LoanKind, TransferKind};
use crate::facts::draw_model::sites::{effect_token, sites_token, EffectIx, FlowRole, SiteId, SiteOrigin};

/// The teaching-contract coverage check's model side (`RV3_CONTRACT=1`).
#[path = "contract.rs"]
pub(crate) mod contract;
#[path = "scope.rs"]
pub(crate) mod scope;

/// One function's model with what the renderer needs beside it: the
/// fork and join rows of each branch (by the leg label's branch key) and
/// the walk's annotations for the body.
pub(crate) struct SingleBody {
    pub drops: scope::DropFacts,
    pub fn_line: usize,
    pub function: FunctionStart,
    pub model: BodyModel,
    pub branches: BTreeMap<String, (Option<usize>, Option<usize>)>,
    pub branch_hirs: BTreeMap<String, rustc_hir::HirId>,
    pub annotations: Vec<Annotation>,
    /// Each branch's arm names as the default's arm texts use them
    /// ("If", "Else", a match arm's pattern), by branch key.
    pub arm_labels: BTreeMap<String, Vec<String>>,
    /// Branches (keyed as `arm_labels`) a macro's expansion writes, not the student.
    pub macro_branches: BTreeSet<String>,
    /// Occurrence qualifiers, including compiler-identified `?` outcomes.
    pub path_labels: BTreeMap<String, Vec<String>>,
    /// D26: for each MIR block, the `?` operators whose Continue (success)
    /// edge dominates it, as "successful `?` at L:C" labels (rustc's
    /// dominator tree; the Continue block has the switch as its only
    /// predecessor, so dominating the block is dominating the edge).
    pub try_success: BTreeMap<rustc_middle::mir::Location, Vec<String>>,
    /// fx8: for each drawn arm, the MIR blocks that run before any of its
    /// branch's arms is entered and from which a path enters this one
    /// (a let-chain's else arm is entered from every failing test, also
    /// after the earlier tests' bindings moved a payload).
    pub before_arm: BTreeMap<(String, usize), BTreeSet<rustc_middle::mir::BasicBlock>>,
    /// tr3 (D22): the binding a `?` gives its success value to (the
    /// desugaring's `Continue(val)`), by MIR local: the `?`'s operand as
    /// written, and what the value is in the operand's type ("Ok value");
    /// D42: and the call the operand is, as its logo names it (`parse` of
    /// `s.parse::<i32>()?`), when it is one.
    pub try_payloads: BTreeMap<rustc_middle::mir::Local, (String, &'static str, Option<String>)>,
    /// tr3: each `Deref::deref` / `DerefMut::deref_mut` call in the MIR
    /// (a deref coercion, an implicit or written dereference), by its
    /// location (`bb3[4]`): whether it is `DerefMut`, and the type its
    /// result points to (`str` for a `String`).
    pub deref_calls: BTreeMap<String, (bool, String)>,
    /// tr3 (sk1 follow-up 1, D23): the loans a `match` or `if let` makes
    /// for its scrutinee (`match v.as_slice()`), by loan id: the construct
    /// that holds the loan wherever an arm's binding doesn't yet, before the
    /// arms and on an arm that binds nothing of it.
    pub scrutinee_loans: BTreeMap<usize, &'static str>,
    /// mf7: each source conditional's keyword as the student wrote it
    /// (`if`, `match`), by its branch.
    pub branch_keywords: std::collections::HashMap<rustc_hir::HirId, &'static str>,
    /// The `match` arms whose pattern is a unit variant (`None`), by branch
    /// key and arm: that path's value has no payload to move.
    pub fieldless_arms: BTreeSet<(String, usize)>,
    /// The branches that are a `for` loop's desugared `match` on the
    /// iterator's `next()`, by branch key: the drawing shows one pass of
    /// the loop's body (D13: what the student wrote), so no place forks
    /// there. With each the loop's last line (its closing brace), where
    /// the body's path hands over to the loop's exit, and the index of the
    /// arm that runs the body (`Some(x) =>`; the other one `break`s).
    pub loop_heads: BTreeMap<String, (usize, usize)>,
    /// The HIR ids a boundary's effect sits in, from its MIR location
    /// outward to the statement (`annotations::effect_ancestors`), by
    /// (place, row). An adapter: `ModelBoundary` has the location only.
    pub boundary_hirs: BTreeMap<(String, usize), Vec<rustc_hir::HirId>>,
    /// The ways out on each source row (`break`, `continue`, `return`,
    /// `?`), for the path-conditioned dots of D10.
    pub exits: BTreeMap<usize, Vec<Exit>>,
    /// Storage/drop boundaries keyed by MIR local and projection.
    pub scope_ends: crate::facts::ScopeEnds,
    pub exit_positions: BTreeMap<rustc_span::Span, (usize, usize)>,
    /// cn2 F7: an exit written on a row with another of its kind, by its
    /// written position: the words that tell it apart (`exit_words`).
    pub exit_words: BTreeMap<(usize, usize), ExitWords>,
    pub exit_scope_locals: BTreeMap<rustc_span::Span, BTreeSet<rustc_middle::mir::Local>>,
    /// Every loan's typed kind, including incoming and untracked loans.
    /// A release's kind is its loan's, never the binding's mutability.
    pub loan_kinds: BTreeMap<usize, LoanKind>,
    pub writes: Vec<(crate::facts::value_flow::ReferenceWrite, String)>,
    /// F3 (cn2): where each part of an operand moved into a temporary
    /// aggregate goes (`ComponentDest`).
    pub component_dests: Vec<crate::facts::ComponentDest>,
    /// F8 (cn2, D46.3): the normal-route drops of the closures written in
    /// this body, which have no panel of their own (set by the driver).
    pub closure_drops: Vec<ClosureDrop>,
    pub whole_copies: BTreeSet<(rustc_middle::mir::Location, rustc_middle::mir::Local, String)>,
    pub aggregate_copies: BTreeSet<(rustc_middle::mir::Location, rustc_middle::mir::Local, String)>,
    /// Box writes retain the existing Box replacement wording.
    /// Box payload writes per (column, row): the exact place written, from
    /// the MIR destination's projections (`**b` for `Box<Box<String>>`).
    pub deref_writes: BTreeMap<(String, usize), String>,
    pub teaching: crate::facts::teaching::TeachingEffects,
    /// N2: the regions that never run, the `let … else` stores and the
    /// loops, each owed a note (`facts::notes`).
    pub dead_regions: Vec<crate::facts::notes::DeadRegion>,
    pub let_else_stores: Vec<crate::facts::notes::LetElseStore>,
    /// F4 (cn2): the bindings a `?` gives its success value to (`ValueFlow::try_keepers`).
    pub try_keepers: BTreeSet<rustc_middle::mir::Local>,
    pub loop_notes: Vec<crate::facts::notes::LoopNote>,
    /// The rows of joins only the borrow checker reaches with no region
    /// that never runs beside them, with why.
    pub checked_joins: Vec<(usize, crate::facts::notes::DeadCause)>,
    /// The MIR blocks only the borrow checker's paths run (`BodyFacts::dead_blocks`).
    pub dead_blocks: BTreeSet<rustc_middle::mir::BasicBlock>,
    /// The body's normal end never runs (`BodyFacts::normal_end_dead`).
    pub normal_end_dead: bool,
    /// The rows with code of this body that runs, and how its notes name
    /// it where another body's code shares a row (`inner`, the closure).
    pub run_rows: BTreeSet<usize>,
    pub label: String,
    /// The transfers (by MIR location) whose value is read from a static,
    /// with the static's path.
    pub static_sources: BTreeMap<rustc_middle::mir::Location, String>,
    /// tr2: the parameters a `_` pattern takes (`fn consume(_: T)`): the
    /// argument arrives from the caller but binds no name, so no column
    /// draws it. Its position (1-based), what its header note says, and
    /// the argument's event kind (D58.1: for a ƒ drawn for its call).
    pub wild_params: Vec<(usize, String, &'static str)>,
    /// D19: each move into an overloaded operator's call, by the move's MIR
    /// location (`{:?}`): the expression as written (`s1 + &s2`).
    pub operator_moves: BTreeMap<String, String>,
    /// D19: per borrow (its location and holder) whose holder is an operator's
    /// call (`deref()`, `eq()`, `index()`): the method and the expression
    /// written for it, if any. Likewise per move or copy into such a call.
    pub operator_borrows_at: BTreeMap<(String, String), (String, Option<String>)>,
    /// The outcome of the boolean test a block is reached by (`draw_model::bool_test`:
    /// the test's place as written and the value), where one decides it.
    pub bool_arms: BTreeMap<rustc_middle::mir::BasicBlock, (String, bool)>,
    /// The calls that run and never return (no normal successor), by
    /// location: as written, and whether the callee starts a panic
    /// (`draw_model::starts_panic`). Their cleanup is the only way on,
    /// unless the third is set: a panic decided on its own row (inside its
    /// macro invocation, `assert!`, or by a branch on that row), whose row
    /// also goes on normally, with the verb that says when it happens
    /// (`draw_model::panic_decided_on_its_row`, D41).
    pub diverging: BTreeMap<rustc_middle::mir::Location, (String, bool, Option<&'static str>)>,
    /// The rows a call of `diverging` that starts a panic is written on
    /// (`unreachable!()`): an arm that leaves there panics.
    pub panic_rows: BTreeSet<usize>,
    /// lfE (D41.1): the blocks from which no path reaches the function's
    /// return: an `assert_eq!` failure leg that panics, and the cleanup
    /// blocks its unwind runs.
    pub never_returns: BTreeSet<rustc_middle::mir::BasicBlock>,
    /// Where each local's scope can end at runtime (running blocks, no
    /// cleanup): its `StorageDead`s and `Drop`s, and for a parameter each
    /// `Return`. A call that never returns, or a loop nothing leaves, runs
    /// none of those after it.
    pub scope_end_sites: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>>,
    /// Each local's `StorageLive`s in the blocks that run: where a new
    /// lifetime of it starts.
    pub storage_starts: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>>,
    /// Whether a `Return` runs: the body can return to its caller.
    pub returns: bool,
    /// The blocks that run, with their runtime successors (`running_successors`).
    pub running: BTreeMap<rustc_middle::mir::BasicBlock, Vec<rustc_middle::mir::BasicBlock>>,
    /// The callees of the calls the desugaring makes (D13), by name.
    pub protocol_calls: BTreeSet<String>,
    /// COPY.R2: each shared reference copied out of a fixed array slot, by
    /// the copy's MIR location (`{:?}`) and destination binding, with its
    /// arrow's title (`array_copies`).
    pub array_copies: BTreeMap<(String, String), String>,
    /// Each temporary the program's expressions create, by MIR local: the
    /// expression as written, for a mark with no fact of its own.
    pub temp_sources: BTreeMap<rustc_middle::mir::Local, String>,
    /// D58.1: each call of a function of this crate (a trait method's call
    /// by the impl's method it resolves to), by MIR location (`{:?}`): its
    /// row and the callee, for a statement of a callee that draws nothing.
    pub local_calls: Vec<(String, usize, rustc_span::def_id::DefId)>,
    /// D58.4: the transfers into an element of a returned `vec!`'s `Vec`
    /// and the returned constants, by index (`returned_parts`).
    pub vec_elements: BTreeSet<usize>,
    pub constant_returns: BTreeSet<usize>,
    pub static_references: BTreeSet<usize>,
    /// D58.4: each temporary's operands that are variables, by MIR
    /// (`temp_operands`).
    pub temp_operands: BTreeMap<rustc_middle::mir::Local, Vec<rustc_middle::mir::Local>>,
    /// D58.4: the words naming the paths each temporary's normal drop
    /// drops something on, by the drop's location (`temp_drop_paths`).
    pub temp_drop_paths: BTreeMap<rustc_middle::mir::Location, Option<String>>,
}

impl SingleBody {
    /// The `sites` a runtime path from `from` (after it) reaches before any
    /// of `stops`.
    fn sites_after(&self, from: rustc_middle::mir::Location, sites: &BTreeSet<rustc_middle::mir::Location>,
        stops: &BTreeSet<rustc_middle::mir::Location>) -> BTreeSet<rustc_middle::mir::Location>
    {
        use rustc_middle::mir::Location;
        let mut found = BTreeSet::new();
        // (The first site or stop in `block` at or after `start`.)
        let scan = |block, start: usize, found: &mut BTreeSet<Location>| -> bool {
            let site = sites.range(Location { block, statement_index: start }..).next().filter(|s| s.block == block);
            let stop = stops.range(Location { block, statement_index: start }..).next().filter(|s| s.block == block);
            match (site, stop) {
                (Some(site), Some(stop)) if stop < site => false,
                (Some(site), _) => { found.insert(*site); false }
                (None, Some(_)) => false,
                (None, None) => true,
            }
        };
        if !scan(from.block, from.statement_index + 1, &mut found) { return found; }
        let (mut seen, mut queue) = (BTreeSet::new(), self.running.get(&from.block).cloned().unwrap_or_default());
        while let Some(b) = queue.pop() {
            if !seen.insert(b) { continue; }
            if scan(b, 0, &mut found) { queue.extend(self.running.get(&b).into_iter().flatten().copied()); }
        }
        found
    }
}

/// COPY.R2 (G1, G5): a shared reference copied out of a fixed slot of an
/// array (`let [first, second] = items;`, `let r = slots[0];`) is a copy of
/// that element: it points to what the slot's loan borrows, and the array's
/// common lifetime can keep the other slots' lenders borrowed too. The same
/// facts, and the same sentence, as the default's `array_reference_copy`.
pub(crate) fn array_copies<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts,
) -> BTreeMap<(String, String), String> {
    use crate::svg_generator::hover_messages as hover;
    use rustc_middle::mir::{ProjectionElem, Rvalue, StatementKind};
    let typing_env = body.typing_env(tcx);
    let column = |local: rustc_middle::mir::Local, name: &str| facts.bindings.locals.get(&local).is_some_and(|n| n == name)
        || facts.projected_columns.contains_key(&(local, name.to_owned()));
    let bare_deref = |l: &crate::facts::LoanInfo| l.issue.and_then(|at| body[at.block].statements.get(at.statement_index))
        .is_some_and(|s| matches!(&s.kind, StatementKind::Assign(a)
            if matches!(a.1, Rvalue::Ref(_, _, p) if p.projection.as_slice() == [ProjectionElem::Deref])));
    let name = |l: &crate::facts::LoanInfo| {
        if let Some(p) = l.payload.as_ref().or(l.projected.as_ref()) { hover::projected_place_html(p) }
        else if let Some(through) = l.through.as_ref().filter(|_| bare_deref(l)) { format!("what {} points to", hover::styled_name_html(through)) }
        else if l.lender_local.is_some_and(|local| column(local, &l.lender)) { hover::styled_name_html(&l.lender) }
        else { "another value".to_owned() }
    };
    let mut out = BTreeMap::new();
    for (&local, bindings) in &facts.binding_loans {
        let Some(to) = facts.bindings.locals.get(&local) else { continue };
        let ty = body.local_decls[local].ty;
        if !ty.is_ref() || ty.ref_mutability().is_some_and(|m| m.is_mut()) { continue; }
        let mut sources = facts.binding_sources.iter().filter(|s| s.runs && s.declaration == local && bindings.contains_key(&s.location));
        let Some(source) = sources.next() else { continue };
        if sources.next().is_some() || source.row == 0 { continue; }
        let location = source.location;
        let Some((_, _, element)) = source.fixed_array_copy.as_ref() else { continue };
        let stored = |st: &crate::facts::HolderStore| st.place.local == local.index() && st.place.projection.is_empty() && st.occurrence.at == location;
        let mut installed = facts.loans.iter().filter(|l| l.holder_stores.iter().any(stored));
        let Some(loan) = installed.next() else { continue };
        if installed.next().is_some() || !loan.holder_stores.iter().any(|st| stored(st) && st.complete) { continue; }
        let Some(lender_local) = loan.lender_local else { continue };
        let read_only = if column(lender_local, &loan.lender) {
            body.local_decls[lender_local].ty.is_freeze(tcx, typing_env)
        } else if bare_deref(loan) && loan.through.is_some() { false } else { continue };
        let active = &bindings[&location];
        let restrictions: BTreeSet<String> = facts.loans.iter().filter(|l| l.runs && l.source == "borrow"
            && active.contains(&l.loan) && l.loan != loan.loan
            && !(bare_deref(l) && l.made_through.iter().any(|parent| active.contains(parent)))).map(name).collect();
        out.insert((format!("{location:?}"), to.clone()),
            hover::array_reference_copy(to, element, &name(loan), loan.kind == "mut", read_only, &restrictions));
    }
    out
}

pub(crate) fn reference_writes(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
) -> Vec<(crate::facts::value_flow::ReferenceWrite, String)> {
    facts.value_flow.reference_writes.iter().map(|write| {
        let mut write = write.clone();
        // A standard mutable traversal's item is an element of its
        // collection, provided the reference slot hasn't been repointed.
        if write.referent.is_none() && write.whole_referent {
            let definitions = body.basic_blocks.iter().flat_map(|bb| &bb.statements).filter(|st|
                matches!(&st.kind, rustc_middle::mir::StatementKind::Assign(a) if a.0.as_local() == Some(write.local))).count();
            let address_taken = body.basic_blocks.iter().flat_map(|bb| &bb.statements).any(|st| matches!(&st.kind,
                rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1,
                    rustc_middle::mir::Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Mut { .. }, p)
                    | rustc_middle::mir::Rvalue::RawPtr(_, p) if p.as_local() == Some(write.local))));
            if definitions == 1 && !address_taken {
                let mut heads = facts.iterators.iter().filter(|it| it.borrows_collection && it.collection && !it.moves_references
                        && it.opaque_item_loans.is_empty())
                    .filter(|it| it.bindings.iter().any(|b| b.local == write.local && b.part.as_deref() == Some("")
                        && body.local_decls[b.local].ty.ref_mutability().is_some_and(|m| m.is_mut())))
                    .filter_map(|it| it.head.as_ref().filter(|h| h.access == crate::facts::IteratorInput::Mutable));
                if let Some(head) = heads.next().filter(|_| heads.next().is_none()) {
                    write.referent = Some(format!("{}[_]", head.place.name));
                }
            }
        }
        let leg = crate::facts::draw_model::leg_label(&crate::facts::location_arms(tcx, body, facts, write.site.at));
        (write, leg)
    }).collect()
}

/// Box payload writes are distinct from writes through references. Each
/// names the place written, by its MIR projections.
pub(crate) fn deref_writes<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts,
) -> BTreeMap<(String, usize), String> {
    use rustc_middle::mir::{ProjectionElem, StatementKind, TerminatorKind};
    let mut out = BTreeMap::new();
    for data in body.basic_blocks.iter().filter(|b| !b.is_cleanup) {
        let destinations = data.statements.iter().filter_map(|stmt| match &stmt.kind {
            StatementKind::Assign(a) => Some((a.0, stmt.source_info.span)), _ => None,
        }).chain(match &data.terminator().kind {
            TerminatorKind::Call { destination, .. } => Some((*destination, data.terminator().source_info.span)), _ => None,
        });
        for (place, span) in destinations {
            if body.local_decls[place.local].ty.is_box() && place.projection.first() == Some(&ProjectionElem::Deref) {
                if let Some(name) = facts.bindings.locals.get(&place.local) {
                    let written = crate::facts::draw_model::resolved_place_label(tcx, body, facts, place)
                        .map_or_else(|| format!("*{name}"), |(label, _)| label);
                    out.entry((name.clone(), tcx.sess.source_map().lookup_char_pos(span.source_callsite().lo()).line)).or_insert(written);
                }
            }
        }
    }
    out
}

/// Source positions label exact MIR cleanup sites; they do not decide
/// which local an exit ends. Columns distinguish two `?`s on one row.
pub(crate) fn exit_positions(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts,
) -> BTreeMap<rustc_span::Span, (usize, usize)> {
    facts.columns.iter().flat_map(|c| facts.scope_ends.for_place(c.local, &c.name))
        .filter_map(|end| end.site).map(|site| {
            let pos = tcx.sess.source_map().lookup_char_pos(site.source_callsite().lo());
            (site, (pos.line, pos.col.0 + 1))
        }).collect()
}

/// Each loan's kind by identity, including loans without a displayed Borrow fact.
pub(crate) fn loan_kinds(facts: &crate::facts::BodyFacts) -> BTreeMap<usize, LoanKind> {
    facts.loans.iter().map(|loan| (loan.loan, LoanKind::from_fact(loan.kind))).collect()
}

/// Only a unique compiler local identifies a displayed column unambiguously.

/// A displayed arrow may coalesce MIR occurrences. Only facts agreed by all
/// its loans can describe the borrowed place; display equality is not loan identity.
fn arrow_borrow_facts(
    body: &SingleBody, table: &StateTable, arrow: &Arrow,
    local: Option<rustc_middle::mir::Local>, name: &str,
) -> (BorrowTarget, Option<crate::facts::semantics::ValueType>) {
    let mut facts = body.model.arrow_records.iter().filter(|r| r.arrow == *arrow)
        .filter(|r| !r.coercion_input)
        .filter_map(|r| r.loan).map(|id| table.loan(body.function, id)
            .map(|loan| (loan.target_for(local, name), loan.borrowed_type)));
    let Some(Some(first)) = facts.next() else { return (BorrowTarget::Unknown, None) };
    if facts.all(|other| other == Some(first)) { first } else { (BorrowTarget::Unknown, None) }
}

/// A way out of a scope written on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exit { BreakLoop, BreakBlock, Continue, Return, Try }

impl Exit {
    /// A cleanup the exit runs, stated on another row (the closing brace
    /// where MIR places the shared cleanup): the path by its exit (fx8).
    /// `None` for `?`, which has its own positions.
    fn path_words(self, row: usize) -> Option<String> {
        let word = match self {
            Exit::BreakLoop | Exit::BreakBlock => "break",
            Exit::Continue => "continue",
            Exit::Return => "return",
            Exit::Try => return None,
        };
        Some(format!("On the path through the `{word}` at L{row}"))
    }

    /// The path condition of a D10 dot ("If the loop ends through the
    /// `break` at L12").
    fn condition(self, row: usize) -> String {
        match self {
            Exit::BreakLoop => format!("If the loop ends through the `break` at L{row}"),
            Exit::BreakBlock => format!("If the block ends through the `break` at L{row}"),
            Exit::Continue => format!("If the loop goes on through the `continue` at L{row}"),
            Exit::Return => format!("If the function returns through the `return` at L{row}"),
            Exit::Try => "If the `?` here returns early".to_owned(),
        }
    }
}

/// cn2 F7: what tells an exit apart from another of its kind written on
/// its row: its kind, where it goes, and its arm's test where that arm is
/// an `if` on a plain boolean place (the place as written, and its value).
pub(crate) struct ExitWords {
    kind: crate::facts::draw_model::ExitKind,
    target: crate::facts::draw_model::exits::ExitTarget,
    test: Option<(String, bool)>,
}

impl SingleBody {
    /// cx-rv3-lfC N8: the outcome of the boolean test an exit's scope end
    /// is reached by (its input edge's block, `bool_arms`).
    fn exit_test(&self, end: &crate::facts::ScopeEnd) -> Option<&(String, bool)> {
        end.inputs.iter().find_map(|input| match input {
            crate::facts::schema::ScopeInput::Exit(point) => segment_location(Some(*point)).and_then(|at| self.bool_arms.get(&at.block)),
            _ => None,
        })
    }

    /// Whether one exit's scope ends of a place are reached by different
    /// outcomes of boolean tests (`break if d { a } else { b }` drops a
    /// only when d is false): then each says which.
    fn tests_split<'e>(&self, ends: impl Iterator<Item = &'e crate::facts::ScopeEnd>) -> bool {
        let ends: Vec<_> = ends.collect();
        let outcomes: BTreeSet<_> = ends.iter().map(|end| self.exit_test(end)).collect();
        // (Only where they leave different things: a `Copy` place's ends
        // read alike on every outcome.)
        let leaves = |end: &crate::facts::ScopeEnd| (end.effect, end.moved, end.partial.clone());
        let differ = ends.first().is_some_and(|first| ends.iter().any(|end| leaves(end) != leaves(first)));
        outcomes.len() > 1 && !outcomes.contains(&None) && differ
    }

    /// An exit's words, `cond`, with the test outcome its end is reached by
    /// where `split` (`tests_split`).
    fn with_exit_test(&self, cond: String, end: &crate::facts::ScopeEnd, split: bool) -> String {
        match self.exit_test(end).filter(|_| split) {
            Some((test, value)) => format!("{cond} when {} is {value}", styled_name_html(test)),
            None => cond,
        }
    }

    /// cn2 F7: the D10 condition of the exit written at `at`, where its row
    /// has another exit of its kind (`exit_words`), said on `row` (the row
    /// the caller names it on) and its written column.
    fn exit_words_at(&self, at: Option<(usize, usize)>, row: usize) -> Option<String> {
        use crate::facts::draw_model::{exits::ExitTarget, ExitKind};
        let at = at?;
        let w = self.exit_words.get(&at)?;
        let col = at.1;
        let how = match (w.kind, w.target) {
            (ExitKind::Return, _) => format!("the function returns through the `return` at L{row}:C{col}"),
            (ExitKind::Break, ExitTarget::LoopExit(_)) => format!("the loop ends through the `break` at L{row}:C{col}"),
            (ExitKind::Break, ExitTarget::BlockEnd(_)) => format!("the block ends through the `break` at L{row}:C{col}"),
            (ExitKind::Break, _) => format!("the path leaves through the `break` at L{row}:C{col}"),
            (ExitKind::Continue, _) => format!("the loop goes on through the `continue` at L{row}:C{col}"),
            (ExitKind::Try, _) => format!("the `?` at L{row}:C{col} returns early"),
            (ExitKind::Diverge, _) => return None,
        };
        Some(match &w.test {
            Some((name, value)) => format!("If {} is {value} and {how}", styled_name_html(name)),
            None => format!("If {how}"),
        })
    }
}

/// cn2 F7: the D10 condition of each exit that shares its written row with
/// another exit of its kind (`if c { …; return; } else { return; }`), by its
/// written position (`ExitPoint::written`): its column, and the test that
/// selects its innermost arm where that arm is an `if` on a plain boolean
/// place ("If c is true and the function returns through the `return` at
/// L107:C23"). Other exits keep `Exit::condition`'s row-only words.
pub(crate) fn exit_words(tcx: rustc_middle::ty::TyCtxt<'_>, points: &[crate::facts::draw_model::exits::ExitPoint]) -> BTreeMap<(usize, usize), ExitWords> {
    use crate::facts::draw_model::ExitKind;
    use rustc_hir::{ExprKind, UnOp};
    // (The tested place of an `if`'s arm, as written, and whether that arm
    // runs when it is true.)
    let test = |arm: &crate::facts::SourceArm| -> Option<(String, bool)> {
        let rustc_hir::Node::Expr(e) = tcx.hir_node(arm.branch) else { return None };
        let ExprKind::If(cond, ..) = e.kind else { return None };
        if e.span.from_expansion() || arm.index > 1 { return None; }
        let mut cond = cond;
        let mut negated = false;
        loop {
            match cond.kind {
                ExprKind::DropTemps(inner) => cond = inner,
                ExprKind::Unary(UnOp::Not, inner) => { negated = !negated; cond = inner; }
                _ => break,
            }
        }
        let ExprKind::Path(rustc_hir::QPath::Resolved(None, path)) = cond.kind else { return None };
        if !matches!(path.res, rustc_hir::def::Res::Local(_)) || !tcx.typeck(cond.hir_id.owner.def_id).expr_ty(cond).is_bool() { return None; }
        let name = tcx.sess.source_map().span_to_snippet(cond.span).ok()?;
        Some((name, (arm.index == 0) != negated))
    };
    let mut out = BTreeMap::new();
    for p in points {
        if p.kind == ExitKind::Diverge || !points.iter().any(|q| q.id != p.id && q.kind == p.kind && q.written.0 == p.written.0) { continue; }
        out.insert(p.written, ExitWords { kind: p.kind, target: p.target, test: p.route.last().and_then(test) });
    }
    out
}

/// The exits written in a body (not its closures), by source line.
pub(crate) fn exit_rows(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> BTreeMap<usize, Vec<Exit>> {
    struct V<'tcx> { tcx: rustc_middle::ty::TyCtxt<'tcx>, out: BTreeMap<usize, Vec<Exit>> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::ExprKind;
            let exit = match e.kind {
                ExprKind::Break(dest, _) => Some(match dest.target_id.ok().map(|t| self.tcx.hir_node(t)) {
                    Some(rustc_hir::Node::Expr(rustc_hir::Expr { kind: ExprKind::Loop(..), .. })) => Exit::BreakLoop,
                    _ => Exit::BreakBlock,
                }),
                ExprKind::Continue(_) => Some(Exit::Continue),
                // (not the `return` a `?` desugars to: that exit is the `?`'s)
                ExprKind::Ret(_) if e.span.desugaring_kind().is_none() => Some(Exit::Return),
                ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_)) => Some(Exit::Try),
                _ => None,
            };
            if let Some(exit) = exit {
                let line = self.tcx.sess.source_map().lookup_char_pos(e.span.lo()).line;
                let row = self.out.entry(line).or_default();
                if !row.contains(&exit) { row.push(exit); }
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, out: BTreeMap::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}

/// A break/continue ends only locals whose rustc variable scope is
/// inside its resolved target. Shared MIR cleanup can also include an
/// outer local dropped later after the target, so cleanup alone does not
/// prove that the jump leaves that local's scope.
pub(crate) fn exit_scope_locals(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts,
    def_id: rustc_span::def_id::LocalDefId,
) -> BTreeMap<rustc_span::Span, BTreeSet<rustc_middle::mir::Local>> {
    struct V<'a, 'tcx> {
        tcx: rustc_middle::ty::TyCtxt<'tcx>,
        scopes: BTreeMap<rustc_middle::mir::Local, rustc_hir::HirId>,
        out: &'a mut BTreeMap<rustc_span::Span, BTreeSet<rustc_middle::mir::Local>>,
    }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'_, 'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let rustc_hir::ExprKind::Break(dest, _) | rustc_hir::ExprKind::Continue(dest) = e.kind {
                if let Ok(target) = dest.target_id {
                    let locals = self.scopes.iter().filter(|(_, scope)| **scope == target
                        || self.tcx.hir_parent_iter(**scope).any(|(id, _)| id == target))
                        .map(|(local, _)| *local).collect();
                    self.out.insert(e.span.source_callsite().with_parent(None), locals);
                }
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let tree = tcx.region_scope_tree(def_id);
    let mut scopes = BTreeMap::new();
    #[expect(clippy::iter_over_hash_type, reason = "the declaration map is inverted into a sorted map keyed by MIR local")]
    for (&id, &local) in &facts.bindings.declarations {
        if let Some(scope) = tree.var_scope(id.local_id).and_then(|scope| scope.hir_id(tree)) {
            scopes.insert(local, scope);
        }
    }
    let mut out = BTreeMap::new();
    let mut v = V { tcx, scopes, out: &mut out };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    out
}

/// The permission a cell shows (`draw_model`'s rule, which is private).
fn permission_of(cell: crate::facts::table::RowCell<'_>) -> Permission {
    crate::facts::draw_model::Drawn::of(cell).permission()
}

/// The adapter for annotation lookup: every boundary's HIR ancestry.
pub(crate) fn boundary_hirs(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, model: &BodyModel,
) -> BTreeMap<(String, usize), Vec<rustc_hir::HirId>> {
    use rustc_utils::BodyExt;
    let mut out: BTreeMap<(String, usize), Vec<rustc_hir::HirId>> = BTreeMap::new();
    for (name, place) in &model.places {
        for b in &place.boundaries {
            let Some(at) = b.at else { continue };
            let ancestors = crate::annotations::effect_ancestors(tcx, body.location_to_hir_id(at));
            let entry = out.entry((name.clone(), b.row)).or_default();
            for hir in ancestors {
                if !entry.contains(&hir) { entry.push(hir); }
            }
        }
    }
    out
}

/// The arm names of every branch of a body (`hover_messages`'s arm texts
/// take them: "If", "Else", "If let", a match arm's pattern).
pub(crate) fn arm_labels(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts,
) -> BTreeMap<String, Vec<String>> {
    use rustc_hir::{ExprKind, Node};
    let mut out = BTreeMap::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let key = format!("{:?}", branch.local_id);
        if out.contains_key(&key) { continue; }
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let labels = match expr.kind {
            ExprKind::If(cond, _, _) => {
                let first = if matches!(cond.kind, ExprKind::Let(..)) { crate::svg_generator::data::IF_LET_ARM } else { "If" };
                vec![first.to_owned(), "Else".to_owned()]
            }
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.iter()
                .map(|arm| tcx.sess.source_map().span_to_snippet(arm.pat.span).unwrap_or_default()).collect(),
            _ => continue,
        };
        out.insert(key, labels);
    }
    out
}

fn path_labels(tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts) -> BTreeMap<String, Vec<String>> {
    use rustc_hir::{ExprKind, LangItem, MatchSource, Node, PatKind};
    let mut labels = arm_labels(tcx, facts);
    for branch in facts.switches.iter().filter_map(|s| s.branch)
        .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch))) {
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let ExprKind::Match(scrutinee, arms, MatchSource::TryDesugar(_)) = expr.kind else { continue };
        let typeck = tcx.typeck(expr.hir_id.owner);
        let Some(adt) = typeck.expr_ty(scrutinee).ty_adt_def() else { continue };
        let pos = tcx.sess.source_map().lookup_char_pos(expr.span.source_callsite().lo());
        let names: Option<Vec<_>> = arms.iter().map(|arm| {
            // (The desugaring writes `Continue { 0: val }`, a struct pattern.)
            let (PatKind::TupleStruct(ref path, _, _) | PatKind::Struct(ref path, _, _)) = arm.pat.kind else { return None };
            let variant = adt.variant_of_res(typeck.qpath_res(path, arm.pat.hir_id));
            let outcome = if tcx.is_lang_item(variant.def_id, LangItem::ControlFlowContinue) { "successful" }
                else if tcx.is_lang_item(variant.def_id, LangItem::ControlFlowBreak) { "early-return" }
                else { return None };
            Some(format!("{outcome} `?` at L{}:C{}", pos.line, pos.col.0 + 1))
        }).collect();
        if let Some(names) = names { labels.insert(format!("{:?}", branch.local_id), names); }
    }
    // (A macro's own branch, `assert_eq!`'s `if`, is no path the student
    // wrote: it has no label.)
    for branch in facts.switches.iter().filter_map(|s| s.branch)
        .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch))) {
        if crate::facts::draw_model::is_macro_expansion(tcx.hir_span(branch)) { labels.remove(&format!("{:?}", branch.local_id)); }
    }
    labels
}

/// `SingleBody::before_arm`.
fn before_arm(body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts)
    -> BTreeMap<(String, usize), BTreeSet<rustc_middle::mir::BasicBlock>> {
    use rustc_middle::mir::{BasicBlock, START_BLOCK};
    let mut entries: BTreeMap<String, BTreeMap<usize, BTreeSet<BasicBlock>>> = BTreeMap::new();
    for switch in &facts.switches {
        let (Some(branch), Some(arm)) = (switch.branch, switch.arm) else { continue };
        entries.entry(format!("{:?}", branch.local_id)).or_default().entry(arm).or_default().insert(switch.edge.successor);
    }
    let mut out = BTreeMap::new();
    for (key, arms) in entries {
        let all: BTreeSet<BasicBlock> = arms.values().flatten().copied().collect();
        // (The blocks before any arm: reached without entering one.)
        let mut pre = BTreeSet::new();
        let mut work = vec![START_BLOCK];
        while let Some(block) = work.pop() {
            if all.contains(&block) || !pre.insert(block) { continue; }
            work.extend(body.basic_blocks[block].terminator().successors());
        }
        for (arm, entry) in &arms {
            let mut reaches: BTreeSet<BasicBlock> = pre.iter().copied()
                .filter(|&b| body.basic_blocks[b].terminator().successors().any(|n| entry.contains(&n))).collect();
            loop {
                let more: Vec<_> = pre.iter().copied().filter(|b| !reaches.contains(b)
                    && body.basic_blocks[*b].terminator().successors().any(|n| reaches.contains(&n))).collect();
                if more.is_empty() { break; }
                reaches.extend(more);
            }
            out.insert((key.clone(), *arm), reaches);
        }
    }
    out
}

/// D26/D28: the MIR locations each `?`'s success edge dominates and that
/// are written in the `?`'s own statement (`SingleBody::try_success`): the
/// binding or place that receives the `?`'s value, and the other effects
/// of that statement that run after it. Later statements are not
/// qualified: the `?`'s exit marks already show the early return.
fn try_success<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts)
    -> BTreeMap<rustc_middle::mir::Location, Vec<String>> {
    use rustc_hir::{ExprKind, LangItem, MatchSource, Node, PatKind};
    use rustc_middle::mir::TerminatorKind;
    let labels = path_labels(tcx, facts);
    // (The `?`'s Continue block, its switch's block, and its label.)
    let mut continues: Vec<(rustc_middle::mir::BasicBlock, rustc_middle::mir::BasicBlock, String, Vec<rustc_span::Span>)> = Vec::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let ExprKind::Match(scrutinee, arms, MatchSource::TryDesugar(_)) = expr.kind else { continue };
        let typeck = tcx.typeck(expr.hir_id.owner);
        let Some(adt) = typeck.expr_ty(scrutinee).ty_adt_def() else { continue };
        // The label of the arm whose pattern is `Continue`.
        let Some(label) = arms.iter().enumerate().find_map(|(i, arm)| {
            let (PatKind::TupleStruct(ref path, _, _) | PatKind::Struct(ref path, _, _)) = arm.pat.kind else { return None };
            let variant = adt.variant_of_res(typeck.qpath_res(path, arm.pat.hir_id));
            tcx.is_lang_item(variant.def_id, LangItem::ControlFlowContinue).then_some(i)
        }).and_then(|i| labels.get(&format!("{:?}", branch.local_id))?.get(i)) else { continue };
        // The MIR's own edge: the `ControlFlow` discriminant switch sends
        // `Continue` (variant 0) to its target.
        let switch_block = switch.edge.switch.block;
        let TerminatorKind::SwitchInt { targets, .. } = &body[switch_block].terminator().kind else { continue };
        let Some(continue_idx) = adt.discriminants(tcx).find(|(v, _)| tcx.is_lang_item(adt.variant(*v).def_id, LangItem::ControlFlowContinue))
            .map(|(_, d)| d.val) else { continue };
        let Some((_, block)) = targets.iter().find(|(value, _)| *value == continue_idx) else { continue };
        // The statement the `?` is written in (or, for a block's tail
        // expression, that expression). A `?` in the head of a compound
        // statement (an `if` or `while` condition, a `match` scrutinee, a
        // `for` iterator) has only that head, and the arm patterns that
        // bind from it, never the body's statements (fx5).
        let mut statement = vec![expr.span];
        let mut child = expr.span;
        let mut child_id = expr.hir_id;
        for (_, node) in tcx.hir_parent_iter(expr.hir_id) {
            match node {
                Node::Stmt(stmt) => { statement = vec![stmt.span]; break; }
                Node::LetStmt(local) => { statement = vec![local.span]; break; }
                Node::Expr(parent) => {
                    match parent.kind {
                        ExprKind::Closure(_) => { statement = vec![parent.span]; break; }
                        ExprKind::If(cond, ..) if cond.hir_id == child_id => { statement = vec![cond.span]; break; }
                        // (Another `?`'s operand is part of that `?`'s statement, not a head.)
                        ExprKind::Match(scrutinee, arms, source) if scrutinee.hir_id == child_id && !matches!(source, MatchSource::TryDesugar(_)) => {
                            statement = std::iter::once(scrutinee.span).chain(arms.iter().map(|arm| arm.pat.span)).collect();
                            break;
                        }
                        _ => {}
                    }
                    child = parent.span;
                    child_id = parent.hir_id;
                }
                _ => { statement = vec![child]; break; }
            }
        }
        if !continues.iter().any(|(b, _, l, _)| *b == block && l == label) { continues.push((block, switch_block, label.clone(), statement)); }
    }
    let mut out = BTreeMap::new();
    if continues.is_empty() { return out; }
    let dom = body.basic_blocks.dominators();
    // Dominating the Continue block is dominating the edge into it when the
    // block is reached only from its switch (or from itself, a loop). (A
    // `falseEdge`'s imaginary target is a borrowck-only edge: the Break
    // arm's guard-shaped edge back to the Continue block never runs.)
    continues.retain(|(c, sw, _, _)| body.basic_blocks.predecessors()[*c].iter().all(|p| p == sw || dom.dominates(*c, *p)
        || matches!(body[*p].terminator().kind, TerminatorKind::FalseEdge { imaginary_target, .. } if imaginary_target == *c)));
    for bb in body.basic_blocks.indices() {
        for index in 0..=body[bb].statements.len() {
            let at = rustc_middle::mir::Location { block: bb, statement_index: index };
            let span = body.source_info(at).span.source_callsite();
            let labels: Vec<String> = continues.iter().filter(|(c, _, _, statement)| dom.dominates(*c, bb) && statement.iter().any(|s| s.contains(span)))
                .map(|(_, _, l, _)| l.clone()).collect();
            if !labels.is_empty() { out.insert(at, labels); }
        }
    }
    out
}

/// tr3: the loans a `match` or `if let` scrutinee makes
/// (`SingleBody::scrutinee_loans`): issued inside the scrutinee
/// expression of the switch's construct.
fn scrutinee_loans<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts)
    -> BTreeMap<usize, &'static str> {
    use rustc_hir::{ExprKind, MatchSource, Node};
    let mut scrutinees: Vec<(rustc_span::Span, &'static str)> = Vec::new();
    for branch in facts.switches.iter().filter_map(|s| s.branch) {
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        match expr.kind {
            ExprKind::Match(scrutinee, _, MatchSource::Normal) => scrutinees.push((scrutinee.span, "the match")),
            ExprKind::If(cond, ..) => if let ExprKind::Let(l) = cond.kind { scrutinees.push((l.init.span, "the if let")) },
            _ => {}
        }
    }
    facts.loans.iter().filter_map(|info| {
        let span = body.source_info(info.issue?).span.source_callsite();
        scrutinees.iter().find(|(s, _)| s.contains(span)).map(|(_, w)| (info.loan, *w))
    }).collect()
}

/// tr3: the MIR's `Deref` calls (`SingleBody::deref_calls`), from the
/// resolved callee's trait and the call's result type.
fn deref_calls<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> BTreeMap<String, (bool, String)> {
    use rustc_hir::LangItem;
    body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        let rustc_middle::mir::TerminatorKind::Call { func, destination, .. } = &data.terminator().kind else { return None };
        let (def_id, _) = func.const_fn_def()?;
        let trait_id = tcx.trait_of_assoc(tcx.trait_item_of(def_id).unwrap_or(def_id))?;
        let mutable = if tcx.is_lang_item(trait_id, LangItem::DerefMut) { true }
            else if tcx.is_lang_item(trait_id, LangItem::Deref) { false } else { return None };
        let target = destination.ty(body, tcx).ty.builtin_deref(true)?;
        let target = tcx.erase_and_anonymize_regions(target);
        Some((format!("{:?}", body.terminator_loc(bb)), (mutable, crate::expr_visitor_utils::without_closure_paths(tcx, target, rustc_middle::ty::print::with_forced_trimmed_paths!(target.to_string())))))
    }).collect()
}

/// tr3 (D22): each `?`'s success binding (`SingleBody::try_payloads`):
/// the MIR locals the `?`'s desugaring declares inside its own `match`
/// (`Continue(val) => val`), with the operand the student wrote and the
/// payload's name in the operand's type: the Ok value of a `Result`, the
/// Some value of an `Option`, else the value `?` takes out.
fn try_payloads<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts)
    -> BTreeMap<rustc_middle::mir::Local, (String, &'static str, Option<String>)> {
    use rustc_hir::{ExprKind, LangItem, MatchSource, Node, PatKind};
    let mut out = BTreeMap::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let ExprKind::Match(scrutinee, arms, MatchSource::TryDesugar(_)) = expr.kind else { continue };
        // (`Try::branch(operand)`: the operand as written.)
        let ExprKind::Call(_, [operand]) = scrutinee.kind else { continue };
        let Ok(written) = tcx.sess.source_map().span_to_snippet(operand.span) else { continue };
        // (The call the operand is: a method by its name, a function by its
        // path as written, without a turbofish, D36.)
        let call = match operand.kind {
            ExprKind::MethodCall(segment, ..) if !operand.span.from_expansion() => Some(segment.ident.to_string()),
            ExprKind::Call(callee, _) if !operand.span.from_expansion() => tcx.sess.source_map().span_to_snippet(callee.span).ok()
                .map(|path| path.split("::<").next().unwrap_or_default().to_owned()),
            _ => None,
        };
        let typeck = tcx.typeck(expr.hir_id.owner);
        let payload = match typeck.expr_ty(operand).ty_adt_def().map(|adt| tcx.def_path_str(adt.did())) {
            Some(path) if path == "std::result::Result" || path == "core::result::Result" => "Ok value",
            Some(path) if path == "std::option::Option" || path == "core::option::Option" => "Some value",
            _ => "value",
        };
        // (The `Continue` arm's binding, by its debug info: the MIR local
        // the pattern binds.)
        for arm in arms {
            let (path, inner) = match arm.pat.kind {
                PatKind::Struct(ref path, [field], _) => (path, field.pat),
                PatKind::TupleStruct(ref path, [inner], _) => (path, inner),
                _ => continue,
            };
            let rustc_hir::def::Res::Def(_, variant) = typeck.qpath_res(path, arm.pat.hir_id) else { continue };
            if !tcx.is_lang_item(variant, LangItem::ControlFlowContinue) { continue; }
            let PatKind::Binding(..) = inner.kind else { continue };
            for info in &body.var_debug_info {
                if let rustc_middle::mir::VarDebugInfoContents::Place(place) = info.value {
                    if place.projection.is_empty() && info.source_info.span == inner.span {
                        out.insert(place.local, (written.clone(), payload, call.clone()));
                    }
                }
            }
        }
    }
    out
}

/// The `match` arms whose pattern is a unit variant or unit struct, by the
/// pattern's resolved constructor (`SingleBody::fieldless_arms`).
pub(crate) fn fieldless_arms(tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts) -> BTreeSet<(String, usize)> {
    use rustc_hir::def::{CtorKind, DefKind, Res};
    use rustc_hir::{ExprKind, Node, PatExpr, PatExprKind, PatKind, QPath};
    let mut out = BTreeSet::new();
    for branch in facts.switches.iter().filter_map(|s| s.branch) {
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) = expr.kind else { continue };
        for (index, arm) in arms.iter().enumerate() {
            if let PatKind::Expr(PatExpr { kind: PatExprKind::Path(QPath::Resolved(_, path)), .. }) = arm.pat.kind {
                if matches!(path.res, Res::Def(DefKind::Ctor(_, CtorKind::Const), _)) {
                    out.insert((format!("{:?}", branch.local_id), index));
                }
            }
        }
    }
    out
}

thread_local! {
    static BODIES: RefCell<Vec<SingleBody>> = const { RefCell::new(Vec::new()) };
}

/// A margin entry's place as a column name (`field_username_of_user1`
/// isn't one; the transfer's own column says which).
fn shown_column(name: &str) -> Option<String> {
    (!name.is_empty() && !name.contains(' ')).then(|| name.to_owned())
}

/// The row a construction's store is drawn on: its place's `Init` there.
fn c_row(body: &SingleBody, c: &crate::facts::draw_model::transfers::Construction) -> usize {
    body.model.places.get(&c.column).and_then(|p| p.boundaries.iter().find(|b| b.at == Some(c.at) && b.effects.contains(&Fx::Init)))
        .map_or(usize::MAX, |b| b.row)
}

/// D42: the whole copies and moves that carry the field column `field`
/// along (`let q = p;` carries `p.0` to `q.0`): (parent, the destination's
/// same field, row, whether a copy), where both fields are drawn columns.
fn whole_part_transfers(body: &SingleBody, columns: &BTreeMap<(rustc_hir::def_id::DefIndex, String), (u64, f64)>, field: &str)
    -> Vec<(String, String, usize, bool)> {
    let drawn = |n: &str| columns.contains_key(&(body.function.body.index, n.to_owned()));
    // (Only a whole transfer that holds on every path through its row: one
    // an or-pattern's alternative makes, "When t.0 is false: Move from t.1
    // to y", carries its fields only then, and its own arrow says when.)
    body.model.arrows.iter().filter(|a| body.model.records_of(a).all(|r| r.condition.is_none() && r.alternative.is_none()))
    .filter_map(|a| match a {
        Arrow::Copy { from, to, row } => Some((from, to, *row, true)),
        Arrow::Move { from, to, row } => Some((from, to, *row, false)),
        _ => None,
    }).filter(|(from, to, _, _)| drawn(from) && drawn(to) && from != to)
    .filter_map(|(from, to, row, copy)| {
        let suffix = field.strip_prefix(from.as_str()).filter(|s| s.starts_with('.'))?;
        let dest = format!("{to}{suffix}");
        drawn(&dest).then(|| (from.clone(), dest, row, copy))
    }).collect()
}

fn callee_of(name: &str) -> &str {
    let name = name.trim_end_matches("()");
    name.rsplit("::").next().unwrap_or(name)
}

/// D22: whether the transfer `r` goes into the call a `for` loop makes,
/// or into what that call takes (`TempPlaceModel::for_loop_inputs`).
fn into_loop(body: &SingleBody, r: &crate::facts::draw_model::ArrowRecord) -> bool {
    let at: Vec<String> = call_occurrence(r).into_iter().chain(r.at.clone()).collect();
    body.model.temporaries.values().any(|t| t.for_loop_call.into_iter().chain(t.for_loop_inputs.iter().copied())
        .any(|c| at.contains(&format!("{c:?}"))))
}

/// The call occurrence a transfer into a call reaches, by its MIR location:
/// the call's (`consumer`), the call whose operand its statement stages
/// (`_3 = move (_1.0)` before `drop(move _3)`), or its own call's.
fn call_occurrence(r: &crate::facts::draw_model::ArrowRecord) -> Option<String> {
    r.consumer.clone().or_else(|| r.operand_of.first().map(|(o, _)| format!("{:?}", o.at)))
        .or_else(|| r.call.as_ref().and(r.at.clone()))
}

/// D44: the stroke of `var` painted across display `row` (through it, else
/// starting on it), by its own attributes: its panel and x.
fn stroke_across(output: &BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, var: &str, row: usize) -> Option<(i64, bool, f64)> {
    stroke_tags(output, var, row).into_iter().next().map(|(key, member, _, x)| (key, member, x))
}

/// D44: add `text`, a statement about source line `line`, to the tooltip of
/// `var`'s stroke across `row`. D46.1: a stroke that spans more rows than
/// `row` names the line, "At L<n>: …" ("is dropped here" would be vague),
/// unless the statement names it already ("the `?` expression at L<n>:C<c>").
fn append_stroke_note(output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, var: &str, row: usize, line: usize, text: &str) -> bool {
    let Some((key, member, at, _)) = stroke_tags(output, var, row).into_iter().next() else { return false };
    let Some(entry) = output.get_mut(&key) else { return false };
    let panel = if member { &mut entry.1 } else { &mut entry.0 };
    let tag_end = panel.timelines[at..].find('>').map_or(panel.timelines.len(), |e| at + e);
    let rows: Vec<usize> = panel.timelines[at..tag_end].find("data-rv-row=\"")
        .and_then(|i| panel.timelines[at + i + 13..tag_end].split('"').next())
        .map(|r| r.split(' ').filter_map(|r| r.parse().ok()).collect()).unwrap_or_default();
    let at_line = format!("At L{line}:");
    let text = if rows.iter().any(|&r| r != row) && !text.starts_with(&at_line) && !text.contains(&format!("at L{line}:")) { format!("{at_line} {}", lower_first(text)) } else { text.to_owned() };
    let text = text.as_str();
    const TT: &str = "data-tooltip-text=\"";
    // (Every painted piece of that stroke says it: a branch column's leg,
    // its rails, bevels and hover polygons, so that hovering any of them
    // reads the stroke's one tooltip, cx-rv3-intR4. The pieces are the
    // tags of the same place, kind, state, rows and sites.)
    const KEYS: [&str; 6] = ["data-rv-var=\"", "data-rv-kind=\"", "data-rv-state=\"", "data-rv-row=\"", "data-rv-from-site=\"", "data-rv-to-site=\""];
    let key = |tag: &str| KEYS.map(|k| tag.find(k).and_then(|i| tag[i + k.len()..].split('"').next()).map(str::to_owned));
    let stroke = key(&panel.timelines[at..tag_end]);
    let Some(var_attr) = stroke[0].as_ref().map(|v| format!("{}{v}\"", KEYS[0])) else { return false };
    let mut inserts: Vec<usize> = Vec::new();
    for (pos, _) in panel.timelines.match_indices(var_attr.as_str()) {
        let Some(start) = panel.timelines[..pos].rfind('<') else { continue };
        let end = panel.timelines[pos..].find('>').map_or(panel.timelines.len(), |e| pos + e);
        let tag = &panel.timelines[start..end];
        if key(tag) != stroke { continue; }
        let Some(t) = tag.find(TT) else { continue };
        let value = start + t + TT.len();
        let Some(close) = panel.timelines[value..].find('"') else { continue };
        if !panel.timelines[value..value + close].contains(text) { inserts.push(value + close); }
    }
    if inserts.is_empty() { return panel.timelines[at..tag_end].contains(TT); }
    for insert in inserts.into_iter().rev() {
        panel.timelines.insert_str(insert, &format!(". {}", upper_first(text)));
    }
    true
}

/// The painted strokes of `var` across `row`, best first: (panel key,
/// member panel, tag start, x).
fn stroke_tags(output: &BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>, var: &str, row: usize) -> Vec<(i64, bool, usize, f64)> {
    let attrs = Rv::new(rv_attrs::LINE).var(var).attrs();
    let Some(needle) = attrs.find("data-rv-var=").map(|i| attrs[i..].split_whitespace().next().unwrap_or_default().to_owned()) else { return Vec::new() };
    let mut found: Vec<(bool, i64, bool, usize, f64)> = Vec::new();
    for (&key, (own, member)) in output {
        for (is_member, panel) in [(false, own), (true, member)] {
            let text = &panel.timelines;
            for (pos, _) in text.match_indices(needle.as_str()) {
                let Some(start) = text[..pos].rfind('<') else { continue };
                let end = text[pos..].find('>').map_or(text.len(), |e| pos + e);
                let tag = &text[start..end];
                if !(tag.contains("data-rv-kind=\"line\"") || tag.contains("data-rv-kind=\"branch_line\"")) || !tag.contains("data-tooltip-text=\"") { continue; }
                // (Never a jump stroke, D15: it is a path that runs none of
                // the rows it passes, so a statement about one of them, or
                // about another path from its first row, would be false of it.)
                if tag.contains("data-rv-jump=\"true\"") { continue; }
                // (Painted strokes carry their display rows until the
                // panel's rows become source lines.)
                let Some((a, b)) = tag.find("data-rv-row=\"").and_then(|i| {
                    let mut rows = tag[i + 13..].split('"').next()?.split(' ').map(|r| r.parse::<usize>().ok());
                    let a = rows.next()??;
                    Some((a, rows.next().flatten().unwrap_or(a)))
                }) else { continue };
                if !(a <= row && row < b.max(a + 1)) { continue; }
                // (Its x: the tag's own, else its first `<line>`'s.)
                let x1 = |from: usize| text[from..text.len().min(end + 400)].find("x1=\"")
                    .and_then(|i| text[from + i + 4..].split('"').next()?.parse::<f64>().ok());
                let x = x1(start).unwrap_or(0.0);
                found.push((a == row, key, is_member, start, x));
            }
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|(_, k, m, s, x)| (k, m, s, x)).collect()
}

/// D41: unwind notes ("if this operation unwinds, x is dropped here") are
/// off unless `RV_UNWIND_NOTES=1`, and then only in tooltips.
pub(crate) fn unwind_notes() -> bool {
    std::env::var_os("RV_UNWIND_NOTES").is_some_and(|v| v == "1")
}

/// lfE (D41.1): a note about a macro's own panicking leg (`assert_eq!`'s
/// failure path) is unwind narration: shown only with `RV_UNWIND_NOTES=1`.
/// Wrapped in `PANIC_LEG` marks the D20 join removes (`titles::sentences`).
pub(crate) const PANIC_LEG: (char, char) = ('\u{3}', '\u{4}');

fn panic_leg_note(text: String) -> String {
    if unwind_notes() { text } else { format!("{}{text}{}", PANIC_LEG.0, PANIC_LEG.1) }
}

/// Whether an end is on a leg of a macro's own branch (D41.1).
pub(super) fn in_macro(end: &crate::facts::draw_model::EndOccurrence) -> bool {
    end.path.as_ref().is_some_and(|p| p.kind == crate::facts::draw_model::PathKind::InMacro)
}

/// Whether an end runs where no path reaches the function's return (its
/// edge's target, else its own location).
pub(super) fn on_panic_leg(body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence) -> bool {
    let o = &end.occurrence;
    body.never_returns.contains(&o.successor.unwrap_or(o.at).block)
}

fn is_unwind_note(text: &str) -> bool {
    // (Not a panic the student wrote, `panic!`: its path is ordinary
    // control flow, and its drops are its exit's marks, D41.)
    (text.contains("unwinds") || text.contains("unwind completes")) && !text.starts_with("As the panic unwinds")
}

/// D41: the drops of a panic the student wrote, `panic!`, as its unwinding
/// runs them. A panic in an arm of a branch `column`'s lane doesn't divide
/// (`if v.len() > 100 { panic!(..) }`, one path goes on) happens only on
/// that arm's path, and its mark sits on the lane that goes on: the
/// sentence names the path, so the drop doesn't read as unconditional.
fn panic_unwinds(body: &SingleBody, column: Option<&str>, row: usize, clause: &str) -> String {
    let path = column.and_then(|c| body.model.places.get(c)).and_then(|place| place.plan.branches.iter()
        .filter(|(_, b)| !b.forks).find_map(|(key, b)| b.arms.iter()
            .find(|a| a.leaves.contains(&row) && b.arms.iter().any(|o| o.index != a.index && !o.leaves_branch()))
            .and_then(|a| body.path_labels.get(key)?.get(a.index))));
    match path {
        Some(label) => format!("As the panic unwinds on the {} path, {clause}", crate::svg_generator::hover_messages::escape_tooltip_name(label)),
        None => format!("As the panic unwinds, {clause}"),
    }
}

/// Hands the crate's models to the renderer (called once per crate,
/// before rendering).
pub(crate) fn set_bodies(bodies: Vec<SingleBody>) {
    BODIES.with(|cell| *cell.borrow_mut() = bodies);
}

/// F8 (cn2, D46.3): one drop in a closure body that has no panel: stated
/// on the closure expression's row in the enclosing body, "If the closure
/// runs, …", by its census identity.
#[derive(Clone, Debug)]
pub(crate) struct ClosureDrop {
    /// The closure expression's source row in the enclosing body.
    pub row: usize,
    pub label: String,
    pub effect: crate::facts::draw_model::EffectId,
}

/// F8: the closures written directly in `def_id`'s body (by their MIR
/// facts' def parent), and each normal-route drop that drops something in
/// them. Unwind-only drops stay with `RV_UNWIND_NOTES` (D41).
pub(crate) fn closure_drops(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId, bodies: &[crate::facts::BodyFacts]) -> Vec<ClosureDrop> {
    use crate::facts::draw_model::{EffectId, EffectKind, EffectSlot};
    let mut out = Vec::new();
    // (A closure the student wrote: not an `async` block's coroutine.)
    for b in bodies.iter().filter(|b| b.kind == "closure" && tcx.coroutine_kind(b.def_id).is_none() && tcx.opt_parent(b.def_id) == Some(def_id.to_def_id())) {
        let sm = tcx.sess.source_map();
        let row = sm.lookup_char_pos(tcx.def_span(b.def_id).source_callsite().lo()).line;
        for ev in b.rows.iter().flat_map(|r| &r.facts) {
            if ev.drop_route == crate::facts::schema::DropRoute::Unwind { continue; }
            let (label, role) = match &ev.fact {
                crate::facts::Fact::Drop { path, how, .. } if *how != "nothing_to_drop" => (styled_name_html(&crate::expr_visitor_utils::display_text(path)), EffectKind::Drop),
                crate::facts::Fact::TempDrop { what, remainder, .. } if remainder.value != crate::facts::schema::TempValue::Empty =>
                    (format!("the temporary created by {}", crate::facts::draw_model::temporary_source_words(what)), EffectKind::TempDrop),
                _ => continue,
            };
            let slot = match &ev.fact {
                crate::facts::Fact::TempDrop { place, .. } => Some(place.clone()),
                _ => ev.drop_place.clone(),
            };
            let effect = EffectId { body: tcx.def_path_str(b.def_id), occurrence: ev.occurrence,
                slot: slot.map_or(EffectSlot::Structural("unresolved drop place"), EffectSlot::Place), role };
            if out.iter().any(|d: &ClosureDrop| d.effect == effect) { continue; }
            out.push(ClosureDrop { row, label, effect });
        }
    }
    out
}

/// A body's model and the renderer's inputs beside it, built once the walk
/// has registered the body's columns (`shared`: the columns that draw
/// several MIR locals, which the model binds exactly).
#[allow(clippy::too_many_arguments)]
pub(crate) fn single_body<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>,
    bwf: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>, facts: &crate::facts::BodyFacts,
    table: &StateTable, def_id: rustc_span::def_id::LocalDefId, fn_line: usize,
    shared: &[(String, BTreeSet<rustc_middle::mir::Local>)], annotations: Vec<Annotation>,
) -> SingleBody {
    let function = FunctionStart { body: def_id.to_def_id(), line: fn_line };
    let model = BodyModel::build(tcx, body, bwf, facts, table, function, shared);
    let branch_hirs = facts.switches.iter().filter_map(|s| s.branch.map(|b| (format!("{:?}", b.local_id), b))).collect();
    let running = crate::facts::draw_model::running_successors(tcx, body);
    let mut out = SingleBody {
        drops: scope::DropFacts::new(tcx, body, facts, &model.never_returning),
        fn_line,
        function,
        // (The model's branch rows: the fork is the first test's row, the
        // join where the arms meet, never above the arms' rows.)
        branches: model.branch_rows.clone(),
        branch_hirs,
        arm_labels: arm_labels(tcx, facts),
        macro_branches: facts.switches.iter().filter_map(|s| s.branch)
            .filter(|branch| matches!(tcx.hir_node(*branch), rustc_hir::Node::Expr(e) if e.span.from_expansion()))
            .map(|branch| format!("{:?}", branch.local_id)).collect(),
        path_labels: path_labels(tcx, facts),
        try_success: try_success(tcx, body, facts),
        before_arm: before_arm(body, facts),
        try_payloads: try_payloads(tcx, body, facts),
        deref_calls: deref_calls(tcx, body),
        scrutinee_loans: scrutinee_loans(tcx, body, facts),
        branch_keywords: facts.switches.iter().filter_map(|s| s.branch).filter_map(|branch| match tcx.hir_node(branch) {
            rustc_hir::Node::Expr(e) if e.span.from_expansion() => None,
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal), .. }) => Some((branch, "match")),
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::If(..), .. }) => Some((branch, "if")),
            _ => None,
        }).collect(),
        fieldless_arms: fieldless_arms(tcx, facts),
        loop_heads: model.loop_heads.clone(),
        exits: exit_rows(tcx, def_id),
        scope_ends: facts.scope_ends.clone(),
        exit_positions: exit_positions(tcx, facts),
        exit_words: exit_words(tcx, &model.exit_points),
        exit_scope_locals: exit_scope_locals(tcx, facts, def_id),
        loan_kinds: loan_kinds(facts),
        writes: reference_writes(tcx, body, facts),
        component_dests: crate::facts::component_dests(tcx, body, facts),
        closure_drops: Vec::new(),
        whole_copies: facts.value_flow.whole_copies.clone(),
        aggregate_copies: facts.value_flow.aggregate_copies.clone(),
        deref_writes: deref_writes(tcx, body, facts),
        teaching: crate::facts::teaching::collect(tcx, body, facts),
        dead_regions: facts.dead_regions.clone(),
        let_else_stores: facts.let_else_stores.clone(),
        try_keepers: facts.value_flow.try_keepers.clone(),
        loop_notes: crate::facts::notes::loop_notes(tcx, body, facts, def_id),
        checked_joins: facts.checked_joins.iter().filter_map(|&(hir, cause)| Some((table.join_row(def_id.to_def_id(), hir)?, cause)))
            .filter(|(row, _)| !facts.dead_regions.iter().any(|r| r.rows.0 <= row + 1 && *row <= r.rows.1 + 1)).collect(),
        boundary_hirs: BTreeMap::new(),
        static_sources: BTreeMap::new(),
        wild_params: Vec::new(),
        local_calls: local_calls(tcx, body),
        vec_elements: BTreeSet::new(),
        constant_returns: BTreeSet::new(),
        static_references: BTreeSet::new(),
        temp_operands: temp_operands(body, facts),
        temp_drop_paths: BTreeMap::new(),
        operator_moves: facts.rows.iter().flat_map(|r| &r.facts).filter_map(|ev| match &ev.fact {
            crate::facts::Fact::Move { to, .. } => crate::facts::draw_model::operator_consumer_at(tcx, body, ev.occurrence.at, to)
                .map(|e| (format!("{:?}", ev.occurrence.at), e)),
            _ => None,
        }).collect(),
        // (By the arrow record's own effect: a borrow the facts give no
        // `Borrow` of that holder to, a guard's autoderef. And a value moved
        // or copied into such a call, `i` into the `Range` of `s[0..i]`.)
        operator_borrows_at: model.arrow_records.iter().filter_map(|r| match (&r.arrow, r.effect.as_ref()) {
            (Arrow::Borrow { holder, .. } | Arrow::Move { to: holder, .. } | Arrow::Copy { to: holder, .. }, Some(effect)) =>
                crate::facts::draw_model::operator_borrower_at(tcx, body, effect.occurrence.at, holder)
                .map(|call| (holder.clone(), r.at.clone(), format!("{:?}", effect.occurrence.at), call)),
            _ => None,
        }).flat_map(|(holder, at, effect_at, call)| at.into_iter().chain([effect_at]).map(move |at| ((at, holder.clone()), call.clone())).collect::<Vec<_>>()).collect(),
        bool_arms: body.basic_blocks.indices().filter_map(|bb| crate::facts::draw_model::bool_test(tcx, body, facts, bb, true)
            .map(|(_, name, value)| (bb, (name, value)))).collect(),
        protocol_calls: BTreeSet::new(),
        diverging: {
            let running = crate::facts::draw_model::running_blocks(tcx, body);
            body.basic_blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && running.contains(bb))
                .filter_map(|(bb, data)| match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { target: None, func, fn_span, .. } => Some((body.terminator_loc(bb),
                        (crate::facts::draw_model::written_call(tcx, func, *fn_span), crate::facts::draw_model::starts_panic(tcx, func),
                            crate::facts::draw_model::panic_decided_on_its_row(tcx, body, bb)))),
                    _ => None,
                }).collect()
        },
        panic_rows: {
            let running = crate::facts::draw_model::running_blocks(tcx, body);
            body.basic_blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && running.contains(bb))
                .filter_map(|(bb, data)| match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { target: None, func, .. } if crate::facts::draw_model::starts_panic(tcx, func) =>
                        Some(tcx.sess.source_map().lookup_char_pos(body.source_info(body.terminator_loc(bb)).span.source_callsite().lo()).line),
                    _ => None,
                }).collect()
        },
        never_returns: {
            use rustc_middle::mir::TerminatorKind;
            let blocks = &body.basic_blocks;
            let mut returns: BTreeSet<rustc_middle::mir::BasicBlock> = BTreeSet::new();
            loop {
                let more: Vec<_> = blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && !returns.contains(bb)
                    && (matches!(data.terminator().kind, TerminatorKind::Return)
                        || data.terminator().successors().any(|s| !blocks[s].is_cleanup && returns.contains(&s)))).map(|(bb, _)| bb).collect();
                if more.is_empty() { break; }
                returns.extend(more);
            }
            // (A cleanup block only resumes the unwind: it never returns.)
            blocks.indices().filter(|bb| !returns.contains(bb)).collect()
        },
        scope_end_sites: {
            use rustc_middle::mir::{Location, StatementKind, TerminatorKind};
            let mut sites: BTreeMap<rustc_middle::mir::Local, BTreeSet<Location>> = BTreeMap::new();
            for &bb in running.keys() {
                let data = &body.basic_blocks[bb];
                for (statement_index, st) in data.statements.iter().enumerate() {
                    if let StatementKind::StorageDead(local) = st.kind {
                        sites.entry(local).or_default().insert(Location { block: bb, statement_index });
                    }
                }
                match &data.terminator().kind {
                    TerminatorKind::Drop { place, .. } => { sites.entry(place.local).or_default().insert(body.terminator_loc(bb)); }
                    TerminatorKind::Return => for local in body.args_iter() { sites.entry(local).or_default().insert(body.terminator_loc(bb)); },
                    _ => {}
                }
            }
            sites
        },
        storage_starts: {
            let mut starts: BTreeMap<rustc_middle::mir::Local, BTreeSet<rustc_middle::mir::Location>> = BTreeMap::new();
            for &bb in running.keys() {
                for (statement_index, st) in body.basic_blocks[bb].statements.iter().enumerate() {
                    if let rustc_middle::mir::StatementKind::StorageLive(local) = st.kind {
                        starts.entry(local).or_default().insert(rustc_middle::mir::Location { block: bb, statement_index });
                    }
                }
            }
            starts
        },
        returns: running.keys().any(|&bb| matches!(body.basic_blocks[bb].terminator().kind, rustc_middle::mir::TerminatorKind::Return)),
        running,
        array_copies: array_copies(tcx, body, facts),
        temp_sources: facts.temps.iter().map(|t| (t.local, crate::facts::draw_model::temporary_source_words(&t.what))).collect(),
        run_rows: facts.run_lines.clone(),
        dead_blocks: facts.dead_blocks.clone(),
        normal_end_dead: facts.normal_end_dead,
        label: match tcx.def_kind(def_id) {
            rustc_hir::def::DefKind::Closure => "the closure".to_owned(),
            _ => format!("`{}`", tcx.item_name(def_id.to_def_id())),
        },
        annotations,
        model,
    };
    out.static_sources = out.model.transfers.iter()
        .filter_map(|t| Some((t.at, tcx.def_path_str(crate::facts::notes::static_source(tcx, body, t.at)?)))).collect();
    out.boundary_hirs = boundary_hirs(tcx, body, &out.model);
    (out.vec_elements, out.constant_returns, out.static_references) = returned_parts(tcx, body, &out.model.transfers);
    out.temp_drop_paths = temp_drop_paths(tcx, body, facts, &out.model, &out.arm_labels, &out.macro_branches);
    out.wild_params = wild_params(tcx, body, def_id);
    out.protocol_calls = out.model.arrow_records.iter().filter(|r| r.protocol.is_some() || r.from_protocol.is_some())
        .flat_map(|r| [r.call.as_deref().filter(|_| r.protocol.is_some()), r.from_call.as_deref().filter(|_| r.from_protocol.is_some())])
        .flatten().map(|c| { let c = c.trim_end_matches("()"); c.rsplit("::").next().unwrap_or(c).to_owned() })
        // (Operator calls are named by their symbol, `[]`: the protocol's
        // own trait methods, which a loan's holder names.)
        .chain(out.model.arrow_records.iter().flat_map(|r| [r.protocol, r.from_protocol]).flatten().flat_map(|p| match p {
            "index" => &["index", "index_mut"][..],
            "deref" => &["deref", "deref_mut"][..],
            "for-loop" => &["into_iter", "next"][..],
            "try" => &["branch", "from_residual"][..],
            "closure-call" => &["call", "call_mut", "call_once"][..],
            _ => &[][..],
        }).map(|m| (*m).to_owned())).collect();
    out
}

/// N2: the notes a body's dots carry where the figure draws less than
/// what runs. A `let … else` binding's dot (the store's MIR occurrence on
/// the binding's place) says it applies only if the pattern matched. Each
/// loop's one-pass note goes on the first dot of a pass (as rows go, then
/// left to right), preferring a place the loop declares or that exists
/// before it, then any dot on its rows outside the loops inside it, then
/// any on its rows.
fn body_notes(body: &SingleBody, dots: &mut [SingleDot], source_to_panel: &BTreeMap<usize, usize>, row_lines: &[Option<usize>]) {
    let index = body.function.body.index;
    let line = |d: &SingleDot| rv_attrs::line_of(d.row, row_lines);
    for store in &body.let_else_stores {
        for d in dots.iter_mut().filter(|d| d.body == index && d.locals.contains(&store.local) && d.at.contains(&store.at)) {
            if !d.notes.contains(&titles::DotNote::LetElseSuccess) { d.notes.push(titles::DotNote::LetElseSuccess); }
        }
    }
    for lp in &body.loop_notes {
        let nested = |l: usize| lp.nested.iter().any(|&(h, e)| (h..=e).contains(&l));
        let before: BTreeSet<u64> = dots.iter().filter(|d| d.body == index && line(d).is_some_and(|l| l < lp.head)).map(|d| d.hash).collect();
        let best = dots.iter().enumerate().filter(|(_, d)| d.body == index).filter_map(|(i, d)| {
            let l = line(d).filter(|l| (lp.head..=lp.end).contains(l))?;
            let in_pass = (lp.pass.0..=lp.pass.1).contains(&l) || l == lp.head && !d.locals.is_disjoint(&lp.pattern);
            let own = !d.locals.is_disjoint(&lp.declared) || before.contains(&d.hash);
            let tier = if in_pass && own && !nested(l) { 0 } else if !nested(l) { 1 } else { 2 };
            Some(((tier, d.row, d.x), i))
        }).min();
        let Some(((tier, ..), i)) = best else { continue };
        let mut text = if lp.at_most_once && lp.always_enters {
            crate::svg_generator::hover_messages::approx_note_loop_once()
        } else {
            crate::svg_generator::hover_messages::approx_note_loop(lp.declares, lp.at_most_once, lp.constant_pruned_backedge)
        };
        // (On a row of a loop inside it, the note names its loop.)
        if tier == 2 {
            let Some(head) = source_to_panel.get(&lp.head) else { continue };
            text = text.replacen("this loop", &format!("the loop at L{head}"), 1);
        }
        dots[i].push_note_once(titles::DotNote::Loop(text));
    }
}

/// The body a region's note names: the region's own, where code of
/// another body that runs shares one of its rows.
fn region_owner<'a>(bodies: &[SingleBody], body: &'a SingleBody, region: &crate::facts::notes::DeadRegion) -> Option<&'a str> {
    let (a, b) = region.rows;
    bodies.iter().any(|other| other.function.body != body.function.body && other.run_rows.range(a..=b).next().is_some())
        .then_some(body.label.as_str())
}

/// A dead region's note (N2), its rows as the panel numbers them (none
/// where the panel doesn't show them).
fn dead_region_note(region: &crate::facts::notes::DeadRegion, source_to_panel: &BTreeMap<usize, usize>, rows: bool, within: Option<&str>) -> Option<String> {
    let panel = |row: usize| source_to_panel.get(&row).copied();
    let (lo, hi) = region.rows;
    let rows = if rows { Some((panel(lo)?, panel(hi)?)) } else { None };
    Some(crate::svg_generator::hover_messages::note_dead_region(rows, dead_why(region.cause, source_to_panel), within))
}

/// Why code never runs, its rows as the panel numbers them.
fn dead_why(cause: crate::facts::notes::DeadCause, source_to_panel: &BTreeMap<usize, usize>) -> crate::svg_generator::hover_messages::DeadWhy {
    use crate::facts::notes::DeadCause;
    use crate::svg_generator::hover_messages::DeadWhy;
    let panel = |row: usize| source_to_panel.get(&row).copied();
    match cause {
        DeadCause::Pattern { row } => DeadWhy::Pattern(panel(row)),
        DeadCause::Constant { row, value } => DeadWhy::Constant(panel(row), value),
        DeadCause::Unknown => DeadWhy::Unknown,
    }
}

/// The slant into or out of an arm's column: a third of a row.
const SLANT: i64 = LINE_SPACE / 3;
/// D15: how far beside its lane a jump over rows that never run is drawn.
const JUMP_DX: f64 = 14.0;

/// The branches dividing a place that leave `lane`, in fork order.
/// What a forked branch's arm is entered with on its inactive stretches
/// (its dashed lane beside another arm's code, from the fork): the fork
/// cell, or where the model has none the state the lane the branch leaves
/// has at the fork. Nothing for an arm entered without the value at all,
/// past a guard that moved it, nor where the place is a reference no code
/// past the fork reads. (A reference no longer used on the arm still
/// holds its value.)
fn inactive_entry(place: &crate::facts::draw_model::PlaceModel, branch: &PlaceBranch, arm: &crate::facts::draw_model::PlaceArm) -> Option<Permission> {
    let fork = branch.fork?;
    let parent = branch.lane.clone().unwrap_or_default();
    branch.fork_cell.clone()
        .or_else(|| place.plan.lanes.get(&parent).and_then(|l| l.spans.iter().filter(|s| s.from <= fork).last()).map(|s| s.state.clone()))
        .filter(has_value).filter(|_| arm.entry.as_ref().is_none_or(Permission::has_value))
}

fn dividing<'a>(plan: &'a BTreeMap<String, PlaceBranch>, lane: &str) -> Vec<(&'a String, &'a PlaceBranch)> {
    let mut out: Vec<(&String, &PlaceBranch)> = plan.iter().filter(|(_, b)| b.forks && b.lane.as_deref() == Some(lane)).collect();
    out.sort_by_key(|(key, b)| (b.fork, b.join, (*key).clone()));
    out
}

/// The branch tree of the conditionals dividing a place that leave
/// `lane`, every arm of each (an implicit `else`, an empty arm), for
/// `layout`: one tree reserves the column's width and places its lanes.
fn lane_tree(plan: &BTreeMap<String, PlaceBranch>, lane: &str) -> Vec<layout::BranchTree> {
    dividing(plan, lane).into_iter().map(|(key, b)| layout::BranchTree {
        split: b.fork.unwrap_or(0),
        merge: b.join.or(b.fork).unwrap_or(0),
        arms: b.arms.iter().map(|arm| layout::ArmTree::new(lane_tree(plan, &arm_lane(lane, key, arm.index)))).collect(),
    }).collect()
}

/// Where one place's marks are drawn: the band layout and its registry.
///
/// Each source row owns a band of the column. The ports a place has in a
/// band (the forks and joins of its dividing branches, each arm's column
/// ends, its dots) are placed together from the branch tree, top-down:
/// a branch's fork port comes after (below) the fork port of the arm it
/// is nested in and its join port before (above) that arm's join port, so
/// on a shared row an inner join sits a slant above the outer one and an
/// inner fork a slant below; an arm's column runs from a slant below its
/// fork port to a slant above its join port. Nothing is clamped after it
/// is placed: each port's y is fixed once, from those constraints.
///
/// The registry then holds every painted mark: each dot under every
/// `SiteId` it combines (and its `(lane, row)` mark), each control
/// site at its port. Strokes, entry slants, inactive stretches, stop
/// bars, brackets and the arrows' endpoint tables all read coordinates
/// from here (`port`, `site`).
struct SiteLayout {
    x: BTreeMap<String, f64>,
    /// Per dividing branch: its fork and join ports, on the lane it leaves.
    fork: BTreeMap<String, i64>,
    join: BTreeMap<String, i64>,
    /// Per arm lane: its column's ends (the ends of its slants from the
    /// fork and to the join).
    top: BTreeMap<String, i64>,
    bottom: BTreeMap<String, i64>,
    /// The arm lanes whose path leaves their branch: their column isn't
    /// bounded by the join.
    open: BTreeSet<String>,
    /// The registry: each painted dot's y by its `(lane, row)` mark, and
    /// each site a painted mark stands for, with its lane and y.
    dots: BTreeMap<(String, usize), i64>,
    sites: BTreeMap<SiteId, (String, i64)>,
}

impl SiteLayout {
    fn new(plan: &BTreeMap<String, PlaceBranch>, x0: f64, y: &dyn Fn(usize) -> Option<i64>) -> Self {
        let mut out = Self { x: BTreeMap::new(), fork: BTreeMap::new(), join: BTreeMap::new(), top: BTreeMap::new(),
            bottom: BTreeMap::new(), open: BTreeSet::new(), dots: BTreeMap::new(), sites: BTreeMap::new() };
        out.x.insert(String::new(), x0);
        let tree = lane_tree(plan, "");
        out.place(plan, "", &tree, (None, None), y);
        out
    }

    /// Places the ports of the branches leaving `lane`, inside the column
    /// `(after, before)` of the arm `lane` is (none for the trunk): a fork
    /// port no earlier than `after`, a join port no later than `before`, and
    /// a join never before its own fork.
    fn place(&mut self, plan: &BTreeMap<String, PlaceBranch>, lane: &str, tree: &[layout::BranchTree],
        (after, before): (Option<i64>, Option<i64>), y: &dyn Fn(usize) -> Option<i64>) {
        let not_before = |v: i64, bound: Option<i64>| bound.map_or(v, |b| v.max(b));
        let not_after = |v: i64, bound: Option<i64>| bound.map_or(v, |b| v.min(b));
        for ((key, branch), node) in dividing(plan, lane).into_iter().zip(tree) {
            let parent_x = self.x[lane];
            let fork = branch.fork.and_then(y).map(|f| not_after(not_before(f, after), before));
            // (A branch whose arms all leave has no join.)
            let join = fork.zip(branch.join.and_then(y)).map(|(fork, j)| not_after(j, before).max(fork));
            if let Some(fork) = fork { self.fork.insert(key.clone(), fork); }
            if let Some(join) = join { self.join.insert(key.clone(), join); }
            let xs = layout::arm_xs(node, parent_x as i64);
            for (arm, (x, sub)) in branch.arms.iter().zip(xs.into_iter().zip(&node.arms)) {
                let label = arm_lane(lane, key, arm.index);
                self.x.insert(label.clone(), x as f64);
                let (column_top, column_bottom) = match (fork, join) {
                    (Some(fork), Some(join)) if fork + SLANT <= join - SLANT => (Some(fork + SLANT), Some(join - SLANT)),
                    (Some(fork), Some(join)) => (Some((fork + join) / 2), Some((fork + join) / 2)),
                    (Some(fork), None) => (Some(fork + SLANT), before),
                    _ => (after, before),
                };
                if let Some(t) = column_top { self.top.insert(label.clone(), t); }
                if let Some(b) = column_bottom { self.bottom.insert(label.clone(), b); }
                // (An arm whose path leaves the branch never reaches the
                // join: its column goes on past the join's row.)
                let leaves = arm.leaves_branch() || join.is_none();
                if leaves { self.open.insert(label.clone()); }
                self.place(plan, &label, &sub.nested, (column_top, if leaves { before } else { column_bottom }), y);
            }
        }
    }

    fn x_of(&self, lane: &str) -> f64 {
        self.x.get(lane).copied().unwrap_or_else(|| self.x[""])
    }

    /// The band port of a mark on `lane` at a row drawn at `row_y`: on an
    /// arm's lane, inside its column (a mark on the fork row at the top
    /// port, on the join row at the bottom one).
    fn on_lane(&self, lane: &str, row_y: i64) -> i64 {
        match (self.top.get(lane), self.bottom.get(lane)) {
            (Some(&top), _) if self.open.contains(lane) => row_y.max(top),
            (Some(&top), None) => row_y.max(top),
            (Some(&top), Some(&bottom)) if row_y < top => top.min(bottom.max(top)),
            (Some(&top), Some(&bottom)) if row_y > bottom.max(top) => bottom.max(top),
            _ => row_y,
        }
    }

    /// A dot's port: a fork or join dot at its branch's port, any other at
    /// its lane's band port.
    fn dot_port(&self, lane: &str, row_y: i64, mark: &Option<(bool, String)>) -> i64 {
        match mark {
            Some((true, key)) => self.join.get(key).copied().unwrap_or(row_y),
            Some((false, key)) => self.fork.get(key).copied().unwrap_or(row_y),
            None => self.on_lane(lane, row_y),
        }
    }

    /// Registers a painted dot: its mark and every site it combines.
    fn register(&mut self, lane: &str, row: usize, y: i64, sites: &[SiteId]) {
        self.dots.insert((lane.to_owned(), row), y);
        for s in sites { self.sites.entry(*s).or_insert((lane.to_owned(), y)); }
    }

    /// A registered site's y, where it is painted on `lane`.
    fn site(&self, site: Option<SiteId>, lane: &str) -> Option<i64> {
        self.sites.get(&site?).filter(|(l, _)| l == lane).map(|(_, y)| *y)
    }
}
/// The marks merged into one dot of a column (`render_with`): their
/// event kinds and sentences, whether it is drawn as a drop, and the
/// fork or join anchor it sits at (`(is a join, branch key)`).
/// G5: "a", "a and b", "a, b and c".
/// D27: a temporary's lines without "goes out of scope". Where a line
/// already says the temporary is dropped ("the temporary created by …"), a
/// bare scope-end line is redundant and goes; otherwise the scope-end words
/// become the temporary's own ("ends here").
pub(super) fn temporary_scope_lines(lines: Vec<String>, n: &str, creator: Option<&str>) -> Vec<String> {
    let said = lines.iter().any(|l| l.contains("the temporary created by") && l.contains("dropped"));
    let bare = [format!("{n} goes out of scope"), format!("{n} goes out of scope.")];
    lines.into_iter().filter(|l| !(said && bare.contains(l)))
        .map(|l| temporary_scope_words(&l, n, creator)).collect()
}

/// D27/D28: "N goes out of scope[ here]" as "The temporary created by
/// `X` ends here" (the expression that made it), or, where nothing names
/// its creator, "N, a temporary value, ends here".
pub(super) fn temporary_scope_words(text: &str, n: &str, creator: Option<&str>) -> String {
    let ends = match creator {
        // (A `for` loop's iterator: the loop is named, not an expression.)
        Some(what) if what.starts_with("the for loop over ") => with_code_spans(&format!("The temporary created by the `for` loop over `{}` ends here",
            &what["the for loop over ".len()..])),
        Some(what) => format!("The temporary created by {} ends here", with_code_spans(&format!("`{what}`"))),
        None => format!("{n}, a temporary value, ends here"),
    };
    text.replace(&format!("{n} goes out of scope here"), &ends)
        .replace(&format!("{n} goes out of scope"), &ends)
}

fn and_list(items: &[String]) -> String {
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// G6: where a dot's clause's effect runs: the MIR location's
/// reverse-postorder block and statement (`BodyModel::exec_key`), then 0
/// for the statement itself, 1 for a loan end after it, 2 for what the
/// boundary says after its effects (its scope end). A merged dot lists its
/// clauses in this order (`ordered_lines`).
type LineKey = (usize, usize, u8);

/// A merged dot's clauses in the order their effects run. A clause with no
/// MIR occurrence of its own (`None`: a description of the state, a note)
/// stays after the clauses it was composed after, so it keeps the latest
/// key before it; one before every keyed clause stays first.
fn ordered_lines(lines: Vec<String>, keys: &[Option<LineKey>]) -> Vec<String> {
    let mut latest: Option<LineKey> = None;
    let mut keyed: Vec<(Option<LineKey>, usize, String)> = lines.into_iter().enumerate().map(|(i, line)| {
        let own = keys.get(i).copied().flatten();
        latest = latest.max(own);
        (own.or(latest), i, line)
    }).collect();
    keyed.sort_by_key(|(key, i, _)| (*key, *i));
    keyed.into_iter().map(|(_, _, line)| line).collect()
}

#[derive(Default)]
struct DotEntry {
    events: Vec<&'static str>,
    lines: Vec<String>,
    /// Each line's `LineKey` (`None`: no effect of its own).
    keys: Vec<Option<LineKey>>,
    /// Each line from a loan boundary as the fact layer worded it (before
    /// a loan's position qualifies it), and the loans it states: one
    /// clause per loan, though two loans word it alike.
    loan_lines: Vec<(String, BTreeSet<usize>)>,
    drop: bool,
    /// The port the dot is drawn at (`SiteLayout::dot_port`): the first
    /// fork or join merged into it (`marks` keeps them all). (Geometry D
    /// registers the dot under every site it combines, but the dot map is
    /// still keyed by `(lane, row)`: one port per lane and row, a
    /// follow-up.)
    mark: Option<(bool, String)>,
    /// The MIR locations of the boundaries merged into it: the effects
    /// it states, whichever row their spans have.
    at: BTreeSet<rustc_middle::mir::Location>,
    projected_access: bool,
    /// Task A: what the dot stands for, by model identity.
    identity: MarkIdentity,
    /// Task A: every fork or join identity merged into the dot (a second
    /// control on the row is kept, though the dot has one anchor).
    marks: Vec<(bool, String)>,
    /// The exit scope ends its clauses state (`Ctx::stated_ends`).
    stated_ends: Vec<crate::facts::ScopeEnd>,
    /// Task C: each merged boundary's leg and the lines it gave the dot,
    /// for the boundaries that end the place's scope there.
    scope_legs: Vec<(String, Vec<String>)>,
    /// R3 (lfD): its clauses that state only an early return's scope end of
    /// a place with nothing to drop, each with its exit condition.
    bare_exits: Vec<(String, String)>,
    /// R2 (lfD): the loan ends (`BodyModel::ends`) it states.
    ends: BTreeSet<usize>,
}

/// Task A: the model identities a painted mark stands for (written as
/// `rv_attrs::IDENTITY_ATTRS`): its sites in the body's arena, the fact
/// effects and loans it states, and, for a clause with no site of its own,
/// where the clause comes from (`origins`: a syntax-only annotation, a
/// release note on the lender). Nothing is filled in from a nearby mark.
#[derive(Default, Clone, Debug)]
struct MarkIdentity {
    sites: Vec<SiteId>,
    effects: Vec<String>,
    loans: BTreeSet<usize>,
    origins: Vec<&'static str>,
}

impl DotEntry {
    fn add_line(&mut self, line: String, key: Option<LineKey>) {
        // (A reassignment's "acquires ownership of a new resource" and
        // another boundary's plain acquisition on one dot are one claim:
        // the reassignment's, in the plain one's place.)
        const PLAIN: &str = " acquires ownership of a resource";
        const NEW: &str = " acquires ownership of a new resource";
        if let Some(subject) = line.strip_suffix(PLAIN) {
            if self.lines.iter().any(|l| l.starts_with(&format!("{subject}{NEW}"))) { return; }
        }
        if let Some((subject, _)) = line.split_once(NEW) {
            if let Some(at) = self.lines.iter().position(|l| *l == format!("{subject}{PLAIN}")) {
                if !self.lines.contains(&line) { self.lines[at] = line; }
                return;
            }
        }
        if !self.lines.contains(&line) { self.lines.push(line); self.keys.push(key); }
    }

    /// A clause about `loans` (a loan's lend or end, M5 T085). Two loans
    /// of one place on one mark word their clauses alike (`r = &s;
    /// read(r); s.clear(); r = &s; read(r);` issues two borrows of `s`,
    /// each lent, last used and ended): each is stated, qualified by
    /// where its borrow is written, keyed by loan id, never merged by
    /// text. `position` names a loan's source position.
    fn add_loan_line(&mut self, line: String, key: Option<LineKey>, loans: &BTreeSet<usize>, position: &dyn Fn(usize) -> Option<String>,
        same_holders: &dyn Fn(&BTreeSet<usize>, &BTreeSet<usize>) -> bool) {
        let label = |set: &BTreeSet<usize>| set.iter().next().and_then(|&l| position(l));
        let same: Vec<usize> = (0..self.loan_lines.len()).filter(|&i| self.loan_lines[i].0 == line).collect();
        if same.is_empty() {
            if !self.lines.contains(&line) {
                self.loan_lines.push((line.clone(), loans.clone()));
                self.lines.push(line);
                self.keys.push(key);
            }
            return;
        }
        let Some(new) = label(loans) else { return };
        let others: Vec<Option<String>> = same.iter().map(|&i| label(&self.loan_lines[i].1)).collect();
        if others.iter().any(|o| o.as_ref().is_none_or(|o| *o == new)) || same.iter().any(|&i| !self.loan_lines[i].1.is_disjoint(loans)) { return; }
        // (Only loans that one holder takes in turn: where another holder
        // is the other loan's, the text is not about both.)
        if same.iter().any(|&i| !same_holders(&self.loan_lines[i].1, loans)) { return; }
        for &i in &same {
            // (The first loan's clause gets its qualifier now.)
            if let Some(at) = self.lines.iter().position(|l| *l == line) {
                if let Some(old) = label(&self.loan_lines[i].1) { self.lines[at] = loan_sentence(&old, &line); }
            }
        }
        let qualified = loan_sentence(&new, &line);
        if !self.lines.contains(&qualified) {
            self.loan_lines.push((line, loans.clone()));
            self.lines.push(qualified);
            self.keys.push(key);
        }
    }
}

/// D25: a loan's clause with the loan's source position as its subject
/// ("The borrow written at L109:C9 keeps `s` borrowed while `held` is in
/// use"). Never a prefix and a colon before another full sentence.
fn loan_sentence(at: &str, line: &str) -> String {
    let site = format!("The borrow written at {at}");
    if let Some(rest) = line.strip_prefix("This borrow ends") { return format!("{site} ends{rest}"); }
    if let Some(rest) = line.strip_prefix("The borrow checker keeps ") { return format!("{site} keeps {rest}"); }
    if let Some(who) = line.strip_suffix(" uses this borrow for the last time here.") { return format!("{site} is used by {who} for the last time here."); }
    if let Some((place, rest)) = line.split_once(" is no longer ") { return format!("{site} has ended, so {place} is no longer {rest}"); }
    for kind in ["immutably", "mutably"] {
        if let Some((place, rest)) = line.split_once(&format!(" is {kind} borrowed by ")) {
            let place = place.strip_prefix("The ").map_or(place.to_owned(), |p| format!("the {p}"));
            return format!("{site} makes {place} {kind} borrowed by {rest}");
        }
    }
    let mut chars = line.chars();
    let lowered = match chars.next() {
        Some(c) if ["The ", "This ", "A "].iter().any(|w| line.starts_with(w)) => c.to_lowercase().chain(chars).collect::<String>(),
        _ => line.to_owned(),
    };
    format!("For the borrow written at {at}, {lowered}")
}

impl MarkIdentity {
    fn site(&mut self, site: SiteId) {
        if !self.sites.contains(&site) { self.sites.push(site); }
    }

    fn effect(&mut self, token: String) {
        if !self.effects.contains(&token) { self.effects.push(token); }
    }

    fn origin(&mut self, origin: &'static str) {
        if !self.origins.contains(&origin) { self.origins.push(origin); }
    }

    fn extend(&mut self, other: &MarkIdentity) {
        for s in &other.sites { self.site(*s); }
        for e in &other.effects { self.effect(e.clone()); }
        self.loans.extend(other.loans.iter().copied());
        for o in &other.origins { self.origin(o); }
    }

    /// A boundary's sites, effect occurrences, loans, and the loan ends
    /// and last uses it states.
    fn boundary(&mut self, model: &BodyModel, b: &ModelBoundary) {
        for s in &b.sites {
            self.site(*s);
            // (A structural boundary's site names the fact effect it
            // stands for: a cleanup drawn on its scope's rows.)
            for e in &model.sites.get(*s).effects { self.effect(effect_token(&model.effect_ids[e.0 as usize].0)); }
        }
        for o in &b.occurrences { self.effect(effect_token(&o.id)); }
        // (The drops sampled here, by their own occurrences and, where the
        // fact layer names it, their exact dropped place: one `Drop`
        // terminator can drop several elaborated fields.)
        for d in &b.drops {
            for (id, _) in model.effect_ids.iter().filter(|(id, _)| id.occurrence == d.occurrence && id.role == Fx::Drop
                && d.place.as_ref().is_none_or(|place| matches!(&id.slot, crate::facts::draw_model::EffectSlot::Place(p) if p == place))) {
                self.effect(effect_token(id));
            }
        }
        // (An effect kind the boundary states with no fact effect of its
        // own says why: there is no MIR statement for it, or no `EffectId`
        // was made for it.)
        let mine: BTreeSet<EffectIx> = b.sites.iter().flat_map(|s| model.sites.get(*s).effects.iter().copied())
            .chain(b.occurrences.iter().map(|o| o.ix)).collect();
        let has = |kind: Fx| mine.iter().any(|e| model.effect_ids[e.0 as usize].0.role == kind)
            || (kind == Fx::Drop && !b.drops.is_empty());
        for kind in b.effects.iter().copied().filter(|k| !has(*k)) {
            self.origin(match (kind, b.structure) {
                (Fx::Init, "fn_entry" | "fn_entry_field") => "argument",
                (Fx::ScopeEnd, "fn_exit") => "fn_exit",
                (Fx::ValueTransfer, _) => "value_transfer_without_effect_id",
                _ => "effect_kind_without_occurrence",
            });
        }
        self.loans.extend(b.loans.iter().copied());
        for &i in b.ends.iter().chain(&b.last_uses) { self.end(model, i); }
    }

    /// A loan end (`BodyModel::ends`): its loan and its fact effects (the
    /// `BorrowEnd` / `HoldEnd` at its occurrence, of that loan).
    fn end(&mut self, model: &BodyModel, index: usize) {
        let end = &model.ends[index];
        self.loans.insert(end.loan);
        let role = if end.hold_end { Fx::HoldEnd } else { Fx::BorrowEnd };
        for (id, _) in model.effect_ids.iter().filter(|(id, _)| id.occurrence == end.occurrence && id.role == role
            && !matches!(&id.slot, crate::facts::draw_model::EffectSlot::Loan(l) if l.loan != end.loan)) {
            self.effect(effect_token(id));
        }
    }

    fn attrs(&self, body: u32) -> String {
        rv_attrs::identity_attrs(&[
            ("site", sites_token(body, &self.sites)),
            ("effect", self.effects.join(" ")),
            ("loan", self.loans.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(" ")),
            ("origin", self.origins.join(" ")),
        ])
    }
}

/// Task A: a stroke's identity: the sites its run is drawn from, and the
/// planner rules that placed it. A stroke no site bounds (an arm's
/// untouched stretch between rows with no observation of the place) says
/// so: its origin is its rules.
fn span_identity(body: u32, sites: &crate::facts::draw_model::SpanSites) -> String {
    let unbound = sites.from.is_none() && sites.to.is_none() && sites.through.is_empty();
    rv_attrs::identity_attrs(&[
        ("from-site", sites_token(body, &sites.from.into_iter().collect::<Vec<_>>())),
        ("to-site", sites_token(body, &sites.to.into_iter().collect::<Vec<_>>())),
        ("site", sites_token(body, &sites.through)),
        ("origin", if unbound { format!("unbound_stroke:{}", sites.rules.join("+")) } else { String::new() }),
        ("rule", sites.rules.join(" ")),
    ])
}

/// `RV3_SITE_CENSUS=1`: one line per effect occurrence a drawn column's
/// boundaries carry, with what became of it at the dot map (task A's
/// handoff census), and one per painted mark.
fn site_census() -> bool {
    std::env::var_os("RV3_SITE_CENSUS").is_some()
}

/// Task C: the drop occurrences a boundary stands for: a sample's own
/// (`ModelBoundary::drops`, its `Drop` effect occurrences), else the fact
/// effect a structural cleanup site names.
fn drop_occurrences(model: &BodyModel, b: &ModelBoundary) -> Vec<crate::facts::Occurrence> {
    let mut out: Vec<crate::facts::Occurrence> = b.drops.iter().map(|d| d.occurrence)
        .chain(b.occurrences.iter().filter(|o| o.id.role == Fx::Drop).map(|o| o.id.occurrence))
        .chain(b.sites.iter().flat_map(|s| model.sites.get(*s).effects.iter())
            .map(|e| &model.effect_ids[e.0 as usize].0).filter(|id| id.role == Fx::Drop).map(|id| id.occurrence))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Task C: whether a boundary is the site of a scope end. A normal end is
/// stated where its drop or storage end runs (its `Normal` input's effect
/// is one of the boundary's occurrences). An exit's end is stated at the
/// exit's terminal: the one whose MIR point the end's occurrence leaves
/// through (`Occurrence.exit`), or whose route is the written exit at the
/// end's site; only when the place has neither, where its drop or storage
/// end runs on that exit (a shared cleanup's sample can sit on any row of
/// the paths it joins). A cleanup reached from two exits is two ends, each
/// bound to its own exit; a source row decides nothing.
fn scope_end_binds(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, b: &ModelBoundary, end: &crate::facts::ScopeEnd) -> bool {
    use crate::facts::ScopeInput;
    let model = &body.model;
    // (A field column's scope end is its parent's drop: the boundary is
    // that drop's sample, its own MIR location. A parameter's, where no
    // sample of the place runs it, is the function's return: its
    // structural `fn_exit`, D9.)
    if let Some(ScopeInput::Normal { effect, .. }) = end.inputs.iter().find(|i| matches!(i, ScopeInput::Normal { .. })) {
        let runs = |o: &ModelBoundary| scope_occurrences(model, o).contains(effect) || o.at == Some(effect.at);
        if runs(b) { return true; }
        let returns = |o: &ModelBoundary| o.structure == "fn_exit" && o.sites.iter().any(|s|
            matches!(model.sites.get(*s).origin, SiteOrigin::Structural { what: "fn_exit", .. }));
        if returns(b) && !place.boundaries.iter().any(runs) { return true; }
    }
    if !leaves_scope(body, place, end) { return false; }
    let exits = end_exits(model, end);
    // (A terminal with the exit's MIR point is the exit's own; the written
    // exit's terminal stands for it only when there is none.)
    let pointed = |o: &ModelBoundary| exit_point_binds(o, &exits);
    let terminal = |o: &ModelBoundary| pointed(o) || exit_terminal_binds(body, o, end, &exits) && !place.boundaries.iter().any(pointed);
    // (When every path out of the place's scope is an exit, a terminal
    // whose lane runs on, down its own leg, to a drop or storage end on
    // the exit's path, states the clause at that lane end too: `loop {
    // let w = ..; break; }` drops w in the body's `}` cleanup, which the
    // lane reaches. With a normal end the lane past the terminal is the
    // normal path's too.)
    let normal = place.locals.iter().flat_map(|&local| body.scope_ends.for_place(local, &place.name))
        .any(|e| e.inputs.iter().any(|i| matches!(i, ScopeInput::Normal { .. })));
    let runs = |o: &ModelBoundary| runs_exit_end(body, place, o, end);
    let past = |t: &ModelBoundary| place.boundaries.iter().any(|o| o.leg == t.leg && o.row > t.row && runs(o));
    let lane_end = |o: &ModelBoundary| !normal && runs(o) && !past(o)
        && place.boundaries.iter().any(|t| terminal(t) && t.leg == o.leg && t.row < o.row);
    terminal(b) || lane_end(b) || !place.boundaries.iter().any(terminal) && runs(b)
}

/// Task C: an exit's scope end that leaves the place's scope: a `break` or
/// `continue` ends only the locals declared inside what it leaves
/// (`exit_scope_locals`); past it, the place's scope goes on.
fn leaves_scope(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, end: &crate::facts::ScopeEnd) -> bool {
    use crate::facts::draw_model::point_locations;
    if !end.inputs.iter().any(|i| matches!(i, crate::facts::ScopeInput::Exit(_))) { return false; }
    // (An exit whose terminal leaves the function leaves every scope; the
    // callsite of a macro's `?` is its `break`'s too, so its locals don't
    // decide that.)
    let exits = end_exits(&body.model, end);
    if place.boundaries.iter().any(|o| o.structure == "fn_exit" && o.route.as_ref().is_some_and(|r| r.leaves_fn)
        && o.point.is_some_and(|p| point_locations(p).iter().any(|l| exits.contains(l)))) { return true; }
    end.site.is_some_and(|site| body.exit_scope_locals.get(&site.source_callsite().with_parent(None))
        .is_none_or(|locals| !locals.is_disjoint(&place.locals)))
}

/// Task C: whether a boundary runs a drop or storage end on the path of an
/// exit's scope end (its occurrence is on that exit, or is the exit
/// input's own instruction). Such a boundary is never the normal path's
/// scope end; the exit's own mark says what happens on that exit.
fn runs_exit_end(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, b: &ModelBoundary, end: &crate::facts::ScopeEnd) -> bool {
    use crate::facts::ScopeInput;
    if !leaves_scope(body, place, end) { return false; }
    let exits = end_exits(&body.model, end);
    // (An instruction the normal path runs too is the normal path's.)
    let normal = |o: &crate::facts::Occurrence| place.locals.iter().flat_map(|&l| body.scope_ends.for_place(l, &place.name))
        .any(|e| e.inputs.iter().any(|i| matches!(i, ScopeInput::Normal { effect, .. } if effect.at == o.at)));
    // (A drop or storage end the exit's cleanup runs, `effect_locations`,
    // with no exit of its own: on the exit's path unless the normal path
    // runs it too.)
    scope_occurrences(&body.model, b).iter().any(|o| o.exit.is_some_and(|x| exits.contains(&x))
        || o.exit.is_none() && (exits.contains(&o.at) || end.effect_locations.contains(&o.at)) && !normal(o))
}

/// The drop, scope-end and storage-end occurrences a boundary runs.
fn scope_occurrences(model: &BodyModel, b: &ModelBoundary) -> BTreeSet<crate::facts::Occurrence> {
    drop_occurrences(model, b).into_iter()
        .chain(b.occurrences.iter().filter(|o| matches!(o.id.role, Fx::ScopeEnd | Fx::StorageDead)).map(|o| o.id.occurrence))
        .chain(b.sites.iter().flat_map(|s| model.sites.get(*s).effects.iter()).map(|e| &model.effect_ids[e.0 as usize].0)
            .filter(|id| matches!(id.role, Fx::ScopeEnd | Fx::StorageDead)).map(|id| id.occurrence))
        .collect()
}

/// The MIR exits an exit's scope end runs on: its input names the exit
/// itself, or the input of a drop that runs on that exit alone (then the
/// exit is that drop occurrence's).
fn end_exits(model: &BodyModel, end: &crate::facts::ScopeEnd) -> BTreeSet<rustc_middle::mir::Location> {
    use crate::facts::draw_model::point_locations;
    end.inputs.iter().filter_map(|input| match input {
        crate::facts::ScopeInput::Exit(point) => Some(point_locations(*point)[0]),
        _ => None,
    }).flat_map(|input| std::iter::once(input).chain(model.effect_ids.iter().map(|(id, _)| id.occurrence)
        .filter(move |o| end.effect_locations.contains(&o.at) && o.at == input).filter_map(|o| o.exit))).collect()
}

/// Whether `b` is the terminal of the exit an exit's scope end is on: its
/// MIR point is the exit (`pointed`), or its route is the written exit at
/// the end's site. (One written `return` can be several MIR exits,
/// `return if c { s } else { t }`: `scope_end_binds` takes the written
/// exit only when no terminal has the end's MIR exit.)
fn exit_terminal_binds(body: &SingleBody, b: &ModelBoundary, end: &crate::facts::ScopeEnd, exits: &BTreeSet<rustc_middle::mir::Location>) -> bool {
    b.structure == "fn_exit" && (exit_point_binds(b, exits)
        || b.route.as_ref().and_then(|r| r.written).is_some_and(|at| end.site.and_then(|site| body.exit_positions.get(&site)) == Some(&at)))
}

/// Whether `b`'s own MIR point is one of an exit's locations.
fn exit_point_binds(b: &ModelBoundary, exits: &BTreeSet<rustc_middle::mir::Location>) -> bool {
    b.structure == "fn_exit" && b.point.is_some_and(|p| crate::facts::draw_model::point_locations(p).iter().any(|l| exits.contains(l)))
}

/// Task C: one exit's bare scope end ("If the function returns through
/// the `return` at L9, s goes out of scope here") next to the same exit's
/// full one ("…here; s's resource is dropped here"), from two boundaries
/// of that exit's path merged into one dot, is stated once: the longer
/// clause has the same route and subject and says what is dropped too.
fn exit_scope_subsumed(lines: Vec<String>) -> Vec<String> {
    let full = |bare: &str| lines.iter().any(|l| l.len() > bare.len() && l.starts_with(bare) && l[bare.len()..].starts_with(';'));
    lines.iter().filter(|l| !(l.ends_with("goes out of scope here") && full(l))).cloned().collect()
}

fn has_value(p: &Permission) -> bool {
    matches!(p.init, "own" | "maybe" | "partly") && p.reference_live != Some(false)
}

/// A sentence continued after a leading clause ("On an outgoing branch,
/// this loan …"): its first word in lower case, unless it is a styled name.
/// The MIR location a boundary's point is at (an edge's source).
fn segment_location(point: Option<SegmentPoint>) -> Option<rustc_middle::mir::Location> {
    match point? {
        SegmentPoint::Before(at) | SegmentPoint::After(at) => Some(at),
        SegmentPoint::Edge { from, .. } => Some(from),
    }
}

/// D46.4, D58.1: a call mark's note that is a sentence of its own after
/// the call's name: about another row ("At L<n>: …") or about a function
/// that draws nothing ("Inside `f`: …").
pub(super) fn off_row_note(note: &str) -> bool {
    note.starts_with("At L") || note.starts_with("Inside ")
}

fn upper_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn lower_first(text: &str) -> String {
    // (Only a plain capitalized word: "RustViz" and "Vec::new" are names.)
    let word = text.split_whitespace().next().unwrap_or("").trim_end_matches([',', ':', ';', '.']);
    let mut chars = text.chars();
    match chars.next() {
        Some(c) if c.is_ascii_uppercase() && word.chars().skip(1).all(|c| c.is_ascii_lowercase()) => c.to_ascii_lowercase().to_string() + chars.as_str(),
        _ => text.to_owned(),
    }
}

/// "its holder r" in a lender's end clause (D12). The fact layer's `for`
/// loop iterator has no column and no name the student wrote.
fn its_holder(name: &str) -> String {
    if name == "<iterator>" { format!("its holder, {},", crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER) } else { format!("its holder {}", styled_name_html(name)) }
}

/// G3: the words naming the path an end is on (`EndOccurrence::path`):
/// an arm by its label, with the enclosing arms' labels where another
/// branch forking on this row uses the same label; a loop's test by
/// where its edge goes; a `let … else` by whether its pattern matches.
/// A path whose branch the end's leg doesn't show (a test with no arm
/// label of its own) is placed on the leg's innermost labelled arm.
/// `None` when the model has no path for it.
fn end_path_words(body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence, row: usize) -> Option<String> {
    use crate::facts::draw_model::PathKind;
    let path = end.path.as_ref()?;
    let leg: Vec<(String, String)> = leg_arms(&end.leg).into_iter()
        .filter_map(|(branch, arm)| Some((branch.clone(), body.path_labels.get(&branch)?.get(arm)?.clone()))).collect();
    let on = |labels: &[String]| format!("On the {} path", crate::svg_generator::hover_messages::escape_tooltip_name(&labels.join(" / ")));
    if path.kind == PathKind::Arm { return end_arm_labels(body, end, row).map(|labels| on(&[labels])); }
    // (Each kind's words alone, and after the leg's arm.)
    let (alone, after) = match path.kind {
        PathKind::LoopExit => ("On the path that leaves the loop", "where it leaves the loop"),
        PathKind::LoopPass => ("On the path that runs the loop's body", "where it runs the loop's body"),
        PathKind::LetElseMatches => ("If the pattern matches", "if the pattern matches"),
        PathKind::LetElseFails => ("If the pattern doesn't match", "if the pattern doesn't match"),
        // (D41.1: a macro's own branch divides no place. Its leg that goes
        // on is the path the student sees, with no label; its panicking leg
        // is unwind narration, `on_end_path`.)
        PathKind::InMacro if on_panic_leg(body, end) => ("On the path inside this macro invocation that panics", "on the path inside this macro invocation that panics"),
        PathKind::InMacro => return leg.last().map(|(_, label)| on(std::slice::from_ref(label))),
        // (Said once, where the part's own test is the whole path; a
        // guard's false edge by the guard, F2.)
        PathKind::Chain | PathKind::TestFails => return path.words.as_deref().map(|w| with_code_spans(&format!("If {w}"))),
        // (Named by its labels, above.)
        PathKind::Arm => return None,
    };
    Some(match leg.last() {
        Some((_, label)) => format!("{}, {after}", on(std::slice::from_ref(label))),
        None => alone.to_owned(),
    })
}

/// An arm path's label (`PathKind::Arm`), after its enclosing arms' where
/// another branch forking on this row uses the same label, or after the
/// leg's innermost labelled arm when the leg doesn't show its branch.
fn end_arm_labels(body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence, row: usize) -> Option<String> {
    let path = end.path.as_ref().filter(|p| p.kind == crate::facts::draw_model::PathKind::Arm)?;
    let leg: Vec<(String, String)> = leg_arms(&end.leg).into_iter()
        .filter_map(|(branch, arm)| Some((branch.clone(), body.path_labels.get(&branch)?.get(arm)?.clone()))).collect();
    let label = body.path_labels.get(&path.branch)?.get(path.arm)?.clone();
    let ambiguous = body.path_labels.iter().any(|(other, paths)| *other != path.branch
        && body.model.branch_rows.get(other).is_some_and(|(fork, _)| *fork == Some(row))
        && paths.contains(&label));
    let mut labels: Vec<String> = match leg.iter().position(|(branch, _)| *branch == path.branch) {
        Some(at) if ambiguous => leg[..at].iter().map(|(_, l)| l.clone()).collect(),
        Some(_) => Vec::new(),
        None => leg.last().map(|(_, l)| l.clone()).into_iter().collect(),
    };
    labels.push(label);
    Some(labels.join(" / "))
}

/// One end clause, qualified by its path where the row doesn't show it
/// (G3): the path's words, or for a switch edge that commits to no arm
/// only that it is an outgoing branch.
fn on_end_path(body: &SingleBody, table: &StateTable, end: &crate::facts::draw_model::EndOccurrence, row: usize, text: &str) -> String {
    if in_macro(end) && on_panic_leg(body, end) {
        return panic_leg_note(end_path_words(body, end, row).map_or_else(|| text.to_owned(), |w| format!("{w}: {text}")));
    }
    // (On a macro's leg that goes on, the end of a loan the macro made for
    // its own check names the macro, as "inside this macro invocation" did.)
    let text = match table.loan(body.function, end.loan).and_then(|i| i.in_macro.as_deref()).filter(|m| in_macro(end) && m.ends_with('!') && !text.is_empty()) {
        Some(mac) => format!("{}. This was the borrow {} took.", text.trim_end_matches('.'), styled_name_html(mac)),
        None => text.to_owned(),
    };
    let text = text.as_str();
    match end_path_words(body, end, row) {
        Some(words) if end.conditional || end.qualify_path || end.path.as_ref().is_some_and(|p| matches!(p.kind, crate::facts::draw_model::PathKind::Chain | crate::facts::draw_model::PathKind::TestFails)) => format!("{words}: {text}"),
        None if end.conditional && !in_macro(end) => format!("On an outgoing branch, {}", lower_first(text)),
        _ => text.to_owned(),
    }
}

/// REL.C3's clause for one reason an end is here (`EndWhy`), on a mark of
/// `column`: what the holder did, the call that returned, or the borrow
/// checker's region (D2). Where the loan goes on (a holder stops, a
/// caller's loan), the clause says so instead of an end. A holder's own
/// last use on its own row is its dot's own clause.
fn end_why_line(why: &crate::facts::draw_model::EndWhy, end: &crate::facts::draw_model::EndOccurrence, column: &str, row: usize) -> Option<String> {
    use crate::facts::draw_model::{EndReason, EndWhy};
    let going_on = end.reason != EndReason::LoanEnds;
    let continues = if matches!(end.lender, Some(Lender::Caller)) { "the caller's value stays borrowed" } else { "the borrow continues" };
    // (A last use on another row than this mark's is stated by its line;
    // a named holder's, D12's, the same way.)
    if let EndWhy::LastUse(h, line) | EndWhy::Named(h, line) = why {
        if *line != row || matches!(why, EndWhy::Named(..)) { return end_why_line(&EndWhy::LastUsedAt(h.clone(), *line), end, column, row); }
    }
    Some(match why {
        EndWhy::Region(r) => region_line(r, going_on),
        EndWhy::LastUse(h, _) | EndWhy::Named(h, _) if h.name == column => return None,
        EndWhy::LastUse(h, _) | EndWhy::Named(h, _) => format!("{} uses this borrow for the last time here.", shown_holder(&h.name)),
        // (The holder's last use of this borrow, not of the place: it can
        // be given another value and used again.)
        EndWhy::LastUsedAt(h, line) if going_on => format!("This borrow was last used at L{line} by {} on this path; {continues}.", by_holder(&h.name)),
        EndWhy::LastUsedAt(h, line) if h.name == column => format!("This borrow was last used at L{line} by {} on this path.", styled_name_html(&h.name)),
        EndWhy::LastUsedAt(h, line) => format!("The borrow ended here; it was last used at L{line} by {} on this path.", its_holder(&h.name)),
        EndWhy::Unused(h) => format!("{} isn't used while it holds this borrow, so the borrow ends right away.", shown_holder(&h.name)),
        EndWhy::Replaced(h) => format!("{} is given another reference here, and nothing uses this borrow after that, so it ends.", shown_holder(&h.name)),
        EndWhy::Overwritten(h) => format!("Assigning {} ends this borrow of {}: the borrow checker ends a loan of the data behind a reference when that reference is overwritten.",
            shown_holder(&h.name), styled_name_html(&format!("*{}", h.name))),
        EndWhy::Dead(h) if going_on || h.name == column => format!("{} doesn't use this borrow again on this path{}.", shown_holder(&h.name),
            if going_on { format!("; {continues}") } else { String::new() }),
        EndWhy::Dead(h) => format!("The borrow ended here; {} doesn't use it again on this path.", its_holder(&h.name)),
        // (Where the loan goes on, a caller's, the iterator's last use is
        // its holder's stop, D14: said by its line.)
        EndWhy::Exhausted(_) if going_on => return None,
        EndWhy::Exhausted(_) => {
            let kind = if end.kind.exclusive() { "mutable" } else { "shared" };
            match &end.lender {
                Some(Lender::Column(l)) => format!("When the iterator runs out of items, its {kind} borrow of {l} ends. This borrow no longer restricts access to {l}.", l = styled_name_html(l)),
                Some(Lender::Deref(l)) => format!("When the iterator runs out of items, its {kind} borrow of the data behind {} ends.", styled_name_html(l)),
                _ => format!("When the iterator runs out of items, its {kind} borrow ends."),
            }
        }
        // (mf7: the holder's own drop, or its container's, is its last use.)
        EndWhy::Dropped(h, dropped, reassign, flag) => {
            let (h_name, d) = (styled_name_html(&h.name), styled_name_html(dropped));
            let old = if *reassign { "the old " } else { "" };
            let kind = if end.kind.exclusive() { "mutable" } else { "shared" };
            let of = match &end.lender { Some(Lender::Column(l)) => format!(" of {}", styled_name_html(l)), _ => String::new() };
            let mut text = format!("{}{h_name}'s {kind} borrow{of} ends when {old}{d} is dropped", if *reassign { "The old " } else { "" });
            if *reassign { text.push_str(": its destructor can use this reference before the replacement is installed"); }
            if *flag { text.push_str(&format!(". Rust tracks whether {d} still holds the old value with a runtime drop flag")); }
            if going_on { text.push_str(&format!("; {continues}")); }
            text.push('.');
            text
        }
        // (Where the loan goes on, a call's return ends nothing.)
        EndWhy::CallReturns(..) if going_on => return None,
        // (D19: an operator is evaluated, its expression as written; it has no
        // method the student called.)
        EndWhy::CallReturns(_, Some(operator)) => format!("This borrow ends when {} has been evaluated.", with_code_spans(operator)),
        EndWhy::CallReturns(call, None) => format!("This borrow ends when {} returns.", styled_name_html(call)),
    })
}

/// D2: why a loan outlives its holder's last use: where it ends, or
/// (`going_on`) where a holder stops using it and it goes on.
fn region_line(r: &str, going_on: bool) -> String {
    let r = styled_name_html(r);
    if going_on {
        format!("The borrow checker keeps this loan live until {r}'s last use, because {r}'s single lifetime also covers the reference {r} held before.")
    } else {
        format!("The borrow checker kept it borrowed until {r}'s last use, because {r}'s single lifetime also covered the reference {r} held before.")
    }
}

/// A holder after "by" (the `for` loop's iterator has no name).
fn by_holder(name: &str) -> String {
    if name == "<iterator>" { crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER.to_owned() } else { styled_name_html(name) }
}

/// A holder as a sentence's subject (the `for` loop's iterator has no name).
/// A phrase whose backticked parts are set in code font (D22's "the `?`
/// operator").
fn with_code_spans(text: &str) -> String {
    text.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { styled_name_html(part) } else { part.to_owned() }).collect()
}

fn shown_holder(name: &str) -> String {
    if name == "<iterator>" { upper_first(crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER) } else { styled_name_html(name) }
}

/// Where a loan that ended on one path is lent again: the join where
/// another path that still carries it reaches (`edge_truth::continuations`).
fn rejoin_restriction(end: &crate::facts::draw_model::EndOccurrence, name: &str) -> Option<String> {
    let holders: Vec<String> = end.later_continuing.iter().filter(|h| h.name == "<iterator>" || shown(&h.name).is_some())
        .map(|h| shown_holder(&h.name)).collect();
    if holders.is_empty() { return None; }
    Some(format!("Where the paths join here, {} is borrowed again: on another path that reaches the join, {} still carries this borrow.",
        styled_name_html(name), holders.join(" or ")))
}

/// Annotations on `body` for `(place, row, kind)` (nearest HIR ancestor first, else row).
fn body_annotations<'a>(body: &'a SingleBody, place: &str, row: usize, kind: AnnKind) -> Vec<&'a Annotation> {
    let mine = |a: &&Annotation| a.key.place == place && a.key.kind.same_effect(kind);
    if let Some(hirs) = body.boundary_hirs.get(&(place.to_owned(), row)) {
        for hir in hirs {
            let found: Vec<_> = body.annotations.iter().filter(mine).filter(|a| a.key.hir == *hir).collect();
            if !found.is_empty() { return found; }
        }
    }
    body.annotations.iter().filter(mine).filter(|a| a.line == row).collect()
}

/// Checks whether an annotation targets `callee` (when the annotation names one).
fn ann_matches_callee(ann: &Annotation, callee_name: Option<&str>) -> bool {
    let Some(target) = callee_name else { return true };
    let mut has_callee = false;
    for ing in &ann.ingredients {
        match ing {
            Ingredient::Callee(c) | Ingredient::Macro(c) => {
                has_callee = true;
                if c == target || c.rsplit("::").next() == target.rsplit("::").next() {
                    return true;
                }
            }
            _ => {}
        }
    }
    !has_callee
}

struct ModelArrows {
    events: Vec<(usize, ExternalEvent)>,
    ends: BTreeMap<(usize, u64), i64>,
    titles: BTreeMap<usize, String>,
    /// geo6 (d): the transfers each arrow draws (`transfer_components`),
    /// by arrow id: arrows with the same kind, ends and row are distinct
    /// instances, on parallel tracks, where these don't meet.
    transfers: BTreeMap<usize, BTreeSet<(rustc_hir::def_id::DefIndex, usize)>>,
    loans: BTreeMap<usize, Vec<usize>>,
    named_ends: BTreeMap<usize, bool>,
    end_ys: BTreeMap<(usize, u64), i64>,
    /// Task A: each arrow's identity attributes (its effects, loans, and
    /// the sites of its two columns at those effects), by arrow id.
    identities: BTreeMap<usize, String>,
    /// G3: a release arrow's path qualifier (`end_path_words`), when every
    /// end it draws is on that one path, by arrow id.
    paths: BTreeMap<usize, String>,
    /// D46: the calls drawn with a mark of their own (the logo on a call's
    /// arrow into a column, the icon beside a column a call takes): body,
    /// source row, arrow id, and the call's MIR locations.
    logos: Vec<(rustc_hir::def_id::DefIndex, usize, usize, BTreeSet<String>)>,
    /// D43: what each call mark says about the calls whose results went
    /// into it, by arrow id (set for the arrow pass once D46 has added
    /// its statements).
    logo_notes: BTreeMap<usize, Vec<String>>,
    /// D43/D46: the call-to-call results whose receiving call has no mark
    /// on their row, for D46's homes.
    unhomed: Vec<UnhomedResult>,
    /// D46.4: every call-to-call result by body, as its producing and its
    /// receiving calls' MIR locations: the chain a statement's producing
    /// call is followed back along to the first call with a mark.
    handoffs: Vec<(rustc_hir::def_id::DefIndex, BTreeSet<String>, BTreeSet<String>)>,
    /// D46.4: each callee's hash, by name, for a ƒ drawn for its call (the
    /// code panel highlights the callee's name by it; it sets its colour),
    /// and the first hash no column or callee has.
    fn_hashes: BTreeMap<String, u64>,
    free_hash: u64,
    /// RV3_CONTRACT: each body's drawn model arrows and why each other one
    /// isn't, for the censuses, which run once every statement has its
    /// home.
    census: Vec<(rustc_hir::def_id::DefIndex, BTreeSet<Arrow>, BTreeMap<Arrow, &'static str>)>,
}

/// D46: what a statement states, for the censuses wherever it goes: its
/// note kind, the drops, loan ends (D53) and call results it states, a
/// `?`'s transports, and a `_` parameter's position and event kind.
struct Stated {
    kind: &'static str,
    drops: Vec<crate::facts::draw_model::EffectId>,
    ends: Vec<crate::facts::draw_model::EffectId>,
    results: Vec<Arrow>,
    tries: Vec<crate::facts::draw_model::transfers::Transfer>,
    wild: Option<(usize, &'static str)>,
}

/// D58.1: a statement with no mark of its function on its row and no
/// call's ƒ there (D46.4): its body, display row, panel line,
/// the columns it is about, its text and transfer, and what it states.
struct Unplaced<'b> {
    body: &'b SingleBody,
    display_row: usize,
    line: usize,
    about: Vec<String>,
    text: String,
    transfer: Option<usize>,
    stated: Stated,
}

/// D46: the censuses' record of a statement homed at `homed`: the sentence
/// where it went, tagged with its effects (a dot's own lines are tagged
/// with the dot, D58.1: but not a statement about another row), and each
/// transfer, drop, loan end, call result and note it states.
fn record_home(body: &SingleBody, stated: &Stated, transfer: Option<&crate::facts::draw_model::transfers::Transfer>, text: &str, effects: &[String],
    homed: &contract::Home, result_homes: &mut BTreeMap<(rustc_hir::def_id::DefIndex, Arrow), contract::Home>) {
    let on_row = homed.at.is_none();
    if contract::enabled() && (homed.elem != "dot" || !on_row) {
        contract::statement(body.fn_line, homed.elem, &homed.var, homed.line, effects.to_vec(), text);
    }
    if let Some((position, _)) = stated.wild {
        contract::statement(body.fn_line, homed.elem, &homed.var, homed.line, vec![format!("wild:{position}")], text);
    }
    if !contract::enabled() { return; }
    for transfer in transfer.into_iter().chain(&stated.tries) {
        match homed.elem {
            "dot" | "line" if on_row => contract::transport_homed(body, transfer, &homed.var, homed.line),
            _ => contract::transport_at(body, transfer, homed.clone()),
        }
    }
    for id in &stated.drops {
        match homed.elem {
            "dot" if on_row => contract::drop_target(id, &homed.var, homed.line),
            _ => contract::drop_home(id, homed.clone()),
        }
    }
    for id in &stated.ends { contract::transfer_home(id, homed.clone()); }
    for arrow in &stated.results { result_homes.insert((body.function.body.index, arrow.clone()), homed.clone()); }
    if matches!(stated.kind, "note:unreachable" | "note:loop" | "note:checked") {
        contract::note_home(body.fn_line, stated.kind, homed.clone());
    }
}

/// D46.4, D58.1: the censuses' record of a statement with no home: the
/// census lists what it states, with why.
fn record_no_home(body: &SingleBody, stated: &Stated, transfer: Option<&crate::facts::draw_model::transfers::Transfer>, line: usize, text: &str, why: &'static str) {
    if !contract::enabled() { return; }
    for transfer in transfer.into_iter().chain(&stated.tries) {
        contract::transport(body, transfer, None);
        contract::transport_has_no_home();
    }
    contract::no_home(body.fn_line, line, stated.kind, text, why);
    for id in &stated.drops { contract::drop_has_no_home(id); }
    for id in &stated.ends { contract::transfer_has_no_home(id); }
    for arrow in &stated.results { contract::result_has_no_home(body.fn_line, arrow); }
}

/// D58.4: the censuses' record of a statement left out because the
/// caller's mark `by` for its function's call already states it (the
/// receipt of the returned value, the lend or the copy of the argument):
/// `omitted:implied_by`, with that mark. What it states that `by` can't
/// (a drop, a loan end, a call result) stays listed as `no_home`.
fn record_implied(body: &SingleBody, stated: &Stated, transfer: Option<&crate::facts::draw_model::transfers::Transfer>, line: usize, text: &str,
    class: &'static str, by: &contract::Home) {
    if !contract::enabled() { return; }
    for transfer in transfer.into_iter().chain(&stated.tries) {
        contract::transport(body, transfer, None);
        contract::transport_implied(by.clone());
    }
    contract::implied(body.fn_line, line, stated.kind, class, text, stated.wild.map(|(position, _)| format!("wild:{position}")), by.clone());
    for id in &stated.drops { contract::drop_has_no_home(id); }
    for id in &stated.ends { contract::transfer_has_no_home(id); }
    for arrow in &stated.results { contract::result_has_no_home(body.fn_line, arrow); }
}

/// D43/D46: a call's result passed straight into another call whose mark
/// isn't on the transfer's row: its statement, for a home on that row.
struct UnhomedResult {
    body: rustc_hir::def_id::DefIndex,
    row: usize,
    title: String,
    arrow: Arrow,
    /// The producing and the receiving calls' MIR locations.
    producers: BTreeSet<String>,
    receivers: BTreeSet<String>,
    /// Its arrow's event kind (`move`, `copy`, …), for a ƒ drawn for it.
    event: &'static str,
    /// The columns drawn going into the producing call on that row
    /// (`bytes` for `bytes.iter().enumerate()`): the statement's own.
    columns: Vec<String>,
}

/// Task E: each painted dot's position under every site it stands for,
/// by body and column: its x, its y, the y of its row, and how the dot
/// stands for the site (`tier`): 0, one of its sites or a phase of the same
/// instruction (`FlowRole::Within`); 1, an observation `Derived` from one
/// (a loop exit's copy); 2, the place's site of a fact effect its clauses
/// state (a loan end merged into a holder's dot). An endpoint is the dot
/// of the lowest tier.
type SiteDots = BTreeMap<(rustc_hir::def_id::DefIndex, String), BTreeMap<SiteId, Vec<(i64, i64, i64, u8)>>>;

/// The MIR instruction a site observes or acts at.
fn site_location(model: &BodyModel, site: SiteId) -> Option<rustc_middle::mir::Location> {
    match &model.sites.get(site).origin {
        SiteOrigin::Effect { effect, .. } => Some(model.effect_ids[effect.0 as usize].0.occurrence.at),
        SiteOrigin::Mir { point: SegmentPoint::Before(at) | SegmentPoint::After(at) | SegmentPoint::Edge { from: at, .. }, .. } => Some(*at),
        _ => None,
    }
}

/// Task E: the painted dot an arrow's end is drawn at, as `(x, y)`: the
/// dot of the column standing for one of the end's exact sites, the first
/// of `arrow_identity`'s tiers that is painted, at its lowest `SiteDots`
/// tier; else a dot that
/// stands for the same MIR instruction (a loan end on the edge out of the
/// `c = &mut b` it follows). A site painted on dots of several rows is
/// drawn at the one on the arrow's own row (`row_y`). Never a dot found by
/// the column's name and row alone: an end with no painted site is
/// `Err` with why, for the census (`RV3_ARROW_ENDPOINTS`).
fn painted_end(model: &BodyModel, painted: Option<&BTreeMap<SiteId, Vec<(i64, i64, i64, u8)>>>, tiers: &[Vec<SiteId>], row_y: i64)
    -> Result<(i64, i64), &'static str> {
    if tiers.is_empty() { return Err("no_sites"); }
    let mut why = "unpainted";
    for sites in tiers {
        match painted_site(model, painted, sites, row_y) {
            Ok(at) => return Ok(at),
            Err("ambiguous") => why = "ambiguous",
            Err(_) => {}
        }
    }
    Err(why)
}

/// `painted_end` for one tier of an end's sites.
fn painted_site(model: &BodyModel, painted: Option<&BTreeMap<SiteId, Vec<(i64, i64, i64, u8)>>>, sites: &[SiteId], row_y: i64)
    -> Result<(i64, i64), &'static str> {
    let Some(painted) = painted else { return Err("unpainted") };
    let pick = |all: Vec<(i64, i64, i64, u8)>| -> Option<Result<(i64, i64), &'static str>> {
        let tier = all.iter().map(|p| p.3).min()?;
        let mut at: Vec<(i64, i64, i64)> = all.iter().filter(|p| p.3 == tier).map(|p| (p.0, p.1, p.2)).collect();
        at.sort();
        at.dedup();
        let on_row: Vec<&(i64, i64, i64)> = at.iter().filter(|p| p.2 == row_y).collect();
        Some(match (at.as_slice(), on_row.as_slice()) {
            ([one], _) => Ok((one.0, one.1)),
            (_, [one]) => Ok((one.0, one.1)),
            _ => Err("ambiguous"),
        })
    };
    let exact: Vec<(i64, i64, i64, u8)> = sites.iter().filter_map(|s| painted.get(s)).flatten().copied().collect();
    if let Some(found) = pick(exact) { return found; }
    let locations: BTreeSet<rustc_middle::mir::Location> = sites.iter().filter_map(|&s| site_location(model, s)).collect();
    let same: Vec<(i64, i64, i64, u8)> = painted.iter().filter(|(s, _)| site_location(model, **s).is_some_and(|l| locations.contains(&l)))
        .flat_map(|(_, at)| at.iter().copied()).collect();
    pick(same).unwrap_or(Err("unpainted"))
}

/// Task A: an arrow's identity: the effects its records draw, their loans
/// and loan ends, and the sites of its source and destination columns at
/// the effects' occurrences (a column's own effect site, or another effect
/// of the same MIR occurrence on that column: a move's destination is its
/// `Init`).
#[allow(clippy::too_many_arguments)]
fn arrow_identity(model: &BodyModel, body: u32, recs: &[&crate::facts::draw_model::ArrowRecord],
    from: Option<(&str, &crate::facts::draw_model::PlaceModel)>, to: Option<(&str, &crate::facts::draw_model::PlaceModel)>,
    lends: bool, table: &StateTable, function: FunctionStart) -> (String, Vec<Vec<SiteId>>, Vec<Vec<SiteId>>) {
    let mut id = MarkIdentity::default();
    let mut occurrences = Vec::new();
    for rec in recs {
        if let Some(effect) = &rec.effect {
            id.effect(effect_token(effect));
            if !occurrences.contains(&effect.occurrence) { occurrences.push(effect.occurrence); }
        }
        if let Some(loan) = rec.loan { id.loans.insert(loan); }
        for &end in &rec.ends { if end < model.ends.len() { id.end(model, end); } }
    }
    if id.effects.is_empty() { id.origin("arrow_without_effect"); }
    // (Task E: else an effect of the place at the arrow's MIR instruction:
    // a call result's `Init` on the return edge is drawn at the
    // destination's `Init` of that call, and a record with no effect of its
    // own, a borrow stored by a call, at its location.)
    let source_at: BTreeSet<String> = occurrences.iter().map(|o| format!("{:?}", o.at))
        .chain(recs.iter().filter(|r| r.effect.is_none()).filter_map(|r| r.at.clone()))
        .chain(recs.iter().flat_map(|r| r.source_stores.iter().cloned())).collect();
    // (A call's result is received where its value is stored in the
    // destination, `Some(f())`'s aggregate; a value moved through a
    // temporary, `*m = s3`, at the store its value is traced through.)
    // (And the transport's proven final store, `TransportProof::final_at`.)
    let destination_at: BTreeSet<String> = source_at.iter().cloned()
        .chain(recs.iter().flat_map(|r| r.destination_stores.iter().cloned()))
        .chain(model.transfers.iter()
            .filter(|t| t.proof.effects.iter().any(|e| recs.iter().any(|r| r.effect.as_ref() == Some(e))))
            .filter_map(|t| t.proof.final_at.clone())).collect();
    // (A borrow with no effect of its own, one a call stores in a holder:
    // the lender's `Borrow` of its loan, and the holder's site where its
    // value starts to hold that loan, as the borrow checker counts it.)
    let loan = recs.iter().find_map(|r| r.loan).filter(|_| lends);
    // (A call's operand staged by an earlier statement, `_5 = move s1`
    // before `add(move _5, ..)`: the source acts at that statement.)
    let staged: Vec<&crate::facts::draw_model::EffectId> = recs.iter().filter_map(|r| r.effect.as_ref()).filter_map(|e| match e.slot {
        crate::facts::draw_model::EffectSlot::Operand(i) => Some((e.occurrence, i)),
        _ => None,
    }).flat_map(|operand| model.arrow_records.iter().filter(move |r| r.operand_of.contains(&operand)).filter_map(|r| r.effect.as_ref())).collect();
    // (Each end's sites by how closely they are the arrow's: in order, the
    // place's effect sites of the arrow's own effects, of other effects of
    // the same occurrences, of effects at the instructions above, and the
    // loan's.)
    let sites_at = |place: Option<(&str, &crate::facts::draw_model::PlaceModel)>, locations: &BTreeSet<String>, source: bool| -> Vec<Vec<SiteId>> {
        let Some((name, place)) = place else { return Vec::new() };
        let mut own: Vec<SiteId> = Vec::new();
        let mut same: Vec<SiteId> = Vec::new();
        let mut at: Vec<SiteId> = Vec::new();
        let mut lent: Vec<SiteId> = Vec::new();
        for site in model.sites.sites.iter().filter(|s| s.place == place.place_ix) {
            let SiteOrigin::Effect { effect, .. } = site.origin else { continue };
            let (eid, _) = &model.effect_ids[effect.0 as usize];
            if recs.iter().any(|r| r.effect.as_ref() == Some(eid)) || source && staged.contains(&eid) { own.push(site.id); }
            else if occurrences.contains(&eid.occurrence) { same.push(site.id); }
            else if locations.contains(&format!("{:?}", eid.occurrence.at)) { at.push(site.id); }
            else if source && eid.role == Fx::Borrow
                && matches!(&eid.slot, crate::facts::draw_model::EffectSlot::Loan(l) if Some(l.loan) == loan) { lent.push(site.id); }
        }
        let held = match loan {
            Some(loan) if !source => {
                let col = RowPlanColumn { name, local: place.locals.iter().copied().next().filter(|_| place.locals.len() == 1),
                    locals: (!place.locals.is_empty()).then_some(&place.locals), synthetic: None };
                let holds = |cref: Option<CellRef>| cref.and_then(|c| resolve_cell(table, function, col, c))
                    .is_some_and(|o| o.cell.is_ok_and(|c| c.holds.contains(&loan)));
                model.sites.sites.iter().filter(|s| s.place == place.place_ix && holds(s.after) && !holds(s.before)).map(|s| s.id).collect()
            }
            _ => Vec::new(),
        };
        [own, same, at, lent, held].into_iter().filter(|t| !t.is_empty()).collect()
    };
    let (from_sites, to_sites) = (sites_at(from, &source_at, true), sites_at(to, &destination_at, false));
    let first = |tiers: &[Vec<SiteId>]| tiers.first().cloned().unwrap_or_default();
    let mut attrs = id.attrs(body);
    attrs.push_str(&rv_attrs::identity_attrs(&[
        ("from-site", sites_token(body, &first(&from_sites))),
        ("to-site", sites_token(body, &first(&to_sites))),
    ]));
    (attrs, from_sites, to_sites)
}

/// S2: the destructuring pattern whose bindings a staged value is for
/// (`StagedBinding::pattern`), by its bindings' names.
fn staged_pattern(body: &SingleBody, sb: crate::facts::draw_model::StagedBinding) -> Option<&[String]> {
    sb.pattern.and_then(|p| body.model.let_patterns.get(p.0)).map(Vec::as_slice)
}

/// A binding as a clause names it beside another binding of the same name
/// (`BodyModel::same_names`, a pattern binding named like the `let` it
/// initializes): with where it is declared, where that tells them apart
/// (`told_apart_at`); else as written. `local`: the binding; `None`: the one binding of the
/// name that isn't among `not` (the mark's own place).
pub(super) fn told_apart(body: &SingleBody, name: &str, local: Option<rustc_middle::mir::Local>, not: &BTreeSet<rustc_middle::mir::Local>) -> String {
    let styled = styled_name_html(name);
    match crate::facts::draw_model::told_apart_at(&body.model.same_names, name, local, not) {
        Some(at) => format!("{styled} (declared {at})"),
        None => styled,
    }
}

/// One sentence template for both a transfer dot and its return arrow.
/// t5b (K02): a part that receives its value with the whole moved into its
/// parent (`x => println!("{}", x.0)`: "(*b1).0 travels with the moved
/// value into x.0"), stated on the part's own dot, which states nothing
/// else giving it one: that dot is where the part gets its value.
fn carried_receipt_gives_value(dot: &mut SingleDot, transfer: &crate::facts::draw_model::transfers::Transfer) {
    if transfer.how == "carried" && !transfer.source_side && !transfer.staged && dot.var == transfer.column
        && !dot.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "static_borrow" | "mutable_borrow" | "init_ref_param" | "loop_maybe_init")) {
        dot.events.insert(0, "acquire");
    }
}

/// D46.4: a call's whole result passed straight into another call, named
/// by its callee and the type MIR gives it: "The `JoinHandle` returned by
/// `thread::spawn` is passed to `join`". `None` where D17's words say more
/// (a `?`, a part of the result, a cast, an operator's or a macro's value).
fn typed_handoff(body: &SingleBody, producer: &str, from: &crate::svg_generator::data::Function, to: &crate::svg_generator::data::Function) -> Option<String> {
    let written = from.written.as_deref().filter(|w| crate::facts::draw_model::operator_written(w).is_none() && !crate::facts::draw_model::macro_creates(w))?;
    if from.result_try.is_some() || from.inside.is_some() || from.cast_to.is_some() || from.inline_closure || from.operator || !from.result_path.is_empty() { return None; }
    let ty = body.model.result_types.get(producer)?;
    Some(format!("The {} returned by {} is passed to {}", styled_name_html(ty), styled_name_html(written.strip_suffix("()").unwrap_or(written)), styled_name_html(&to.name)))
}

/// D46.4: a hand-off's source when it is a call's whole result, or a
/// reference to it, named by its callee and its type: "the `String`
/// returned by `String::from`", in code font by `style`.
fn typed_source(body: &SingleBody, transfer: &crate::facts::draw_model::transfers::Transfer, style: &dyn Fn(&str) -> String) -> Option<String> {
    if transfer.how != "argument" { return None; }
    let at = transfer.producer.as_ref()?;
    let written = body.model.written_calls.get(at).filter(|w| crate::facts::draw_model::operator_written(w).is_none() && !crate::facts::draw_model::macro_creates(w))?;
    let ty = body.model.result_types.get(at)?;
    let lead = transfer.source.strip_suffix(&crate::facts::draw_model::result_label(written))?;
    if !matches!(lead, "" | "a shared reference to " | "a mutable reference to ") { return None; }
    Some(format!("{lead}the {} returned by {}", style(ty), style(written.strip_suffix("()").unwrap_or(written))))
}

fn transfer_title(body: &SingleBody, transfer: &crate::facts::draw_model::transfers::Transfer, leg: &str, exit: Option<&str>) -> String {
    // (Two bindings of one name, `Some(n) => n` into `let n`: each said with
    // where it is declared. The receiving side's local is the transfer's,
    // the other end's its proof's.)
    let same = crate::expr_visitor_utils::display_text(&transfer.source) == crate::expr_visitor_utils::display_text(&transfer.destination);
    let (source_local, destination_local) = if transfer.source_side {
        (Some(transfer.local), transfer.proof.store.as_ref().filter(|p| p.projection.is_empty()).map(|p| p.local))
    } else {
        (transfer.proof.source.as_ref().filter(|p| p.projection.is_empty()).map(|p| p.local), Some(transfer.local))
    };
    let (source, destination) = match (same, source_local, destination_local) {
        (true, Some(s), Some(d)) if s != d => (told_apart(body, &transfer.source, Some(s), &BTreeSet::new()),
            told_apart(body, &transfer.destination, Some(d), &BTreeSet::new())),
        // (lfE: a field reached through a reference as the student writes
        // it, `self.n`, not MIR's `(*self).n`: auto-deref is invisible in
        // the source.)
        _ => (styled_name_html(&auto_deref_written(&transfer.source)),
            if transfer.destination.contains('`') { with_code_spans(&transfer.destination) }
            else { styled_name_html(&auto_deref_written(&transfer.destination)) }),
    };
    let destination = if transfer.staged { format!("the value being prepared for {destination}") } else { destination };
    // (D46.4: a call's result handed to another call, by callee and type.)
    let source = typed_source(body, transfer, &|n: &str| styled_name_html(n)).unwrap_or(source);
    let mut text = match transfer.how {
        "constant" if transfer.alternative => format!("{destination} can be initialized with the constant {source}"),
        "constant" => format!("{destination} is initialized with the constant {source}"),
        "copy" if transfer.copied_reference.is_some() => copied_reference_text(body, &transfer.source,
            transfer.copied_reference.unwrap_or(transfer.local), &transfer.destination, transfer.local, transfer.row),
        "copy" => format!("Copy from {source} to {destination}"),
        "shared" => format!("{destination} receives a shared reference to {source}"),
        "mut" => format!("{destination} receives a mutable reference to {source}"),
        "receipt" => format!("{destination} receives {source}"),
        "return" => format!("{source} is returned to {destination}"),
        "argument" => format!("{source} is passed to {destination}"),
        "carried" => format!("{source} travels with the moved value into {destination}"),
        "holds" => format!("The referent, {destination}, holds {source}"),
        _ => format!("Move from {source} to {destination}"),
    };
    // (D46.2: past a call that never returns, `NeverReturning`, the
    // transport never happens; the borrow checker still checks it.)
    if body.model.never_returning.cuts_transfer(transfer) {
        return match transfer.how {
            "receipt" | "return" if !body.model.never_returning.after.contains(&transfer.at.block) =>
                format!("{destination} would receive {source} here, but the call never returns"),
            how => {
                let text = match how {
                    "move" => format!("{source} would be moved to {destination} here"),
                    "copy" => format!("{source} would be copied to {destination} here"),
                    "shared" | "mut" => format!("{destination} would receive a {} reference to {source} here", if how == "mut" { "mutable" } else { "shared" }),
                    _ => format!("If this code ran, {}", lower_first(&text)),
                };
                format!("{text}, but this code never runs; the borrow checker still checks it as if it could run")
            }
        };
    }
    if transfer.alternative && transfer.how != "constant" { text = format!("Depending on the path, {text}"); }
    if transfer.reference { text.push_str(". The reference itself is transferred; the data it points to is not copied"); }
    // (A static's value: the static itself stays, for the whole program.)
    if let Some(item) = body.static_sources.get(&transfer.at) {
        text.push_str(&format!(". {} is a static: it lives for the whole program and is never dropped", styled_name_html(item)));
    }
    if let Some(cond) = exit { text = format!("{cond}: {text}"); }
    else if !leg.is_empty() {
        // (A branch inside a macro, `assert_eq!`'s own `if`, is no path the
        // student wrote: its arm is no label.)
        let labels: Vec<_> = leg_arms(leg).into_iter().filter(|(branch, _)| !body.macro_branches.contains(branch))
            // (fx8: not the label of an arm whose entry the transfer's effect
            // comes before, on a path that goes on into the arm: it runs
            // whichever way the later tests go.)
            .filter(|(branch, arm)| !body.before_arm.get(&(branch.clone(), *arm)).is_some_and(|blocks| blocks.contains(&transfer.at.block)))
            .filter_map(|(branch, arm)|
            body.arm_labels.get(&branch)?.get(arm).cloned()).collect();
        if !labels.is_empty() { text = format!("On the {} path: {text}", styled_name_html(&labels.join(" / "))); }
    }
    text
}

/// D36: `x = y;` of a shared reference, which MIR reborrows (`&*y`) at a
/// coercion site: "Copy from y to x; x refers to a, like y". The referent
/// is named where y's and x's contents agree on the row (every leg), else
/// "the same data as y".
fn copied_reference_text(body: &SingleBody, y: &str, y_local: rustc_middle::mir::Local, x: &str, x_local: rustc_middle::mir::Local, row: usize) -> String {
    let contents = |name: &str, local| -> Option<BTreeSet<String>> {
        let place = body.model.place_at(name, Some(local))?;
        let mut all: Option<BTreeSet<String>> = None;
        for (leg, _) in place.contents.keys().filter(|(_, r)| *r == row) {
            // (What it points to, not the reborrow it came through: x's
            // copy of y's reference is y's own reborrow, D36.)
            let targets: Vec<_> = reference_contents_at(place, leg, row).flatten()?.iter().cloned()
                .map(|mut t| { t.reborrow = None; t }).collect();
            let labels = titles::reference_target_labels(&targets);
            if all.as_ref().is_some_and(|a| *a != labels) { return None; }
            all = Some(labels);
        }
        all.filter(|a| !a.is_empty())
    };
    let (ys, xs) = (styled_name_html(y), styled_name_html(x));
    match (contents(y, y_local), contents(x, x_local)) {
        (Some(a), Some(b)) if a == b => {
            let refers = if a.len() == 1 { "refers to" } else { "can refer to" };
            format!("Copy from {ys} to {xs}; {xs} {refers} {}, like {ys}", a.into_iter().collect::<Vec<_>>().join(" or "))
        }
        _ => format!("Copy from {ys} to {xs}; {xs} refers to the same data as {ys}"),
    }
}

fn path_phrase(body: &SingleBody, leg: &str) -> String {
    // (A guarded arm's attempt reached through a sibling's failed test,
    // `k.0/k.1`, is on the later arm's path only: the earlier arm's code
    // never runs there.)
    let arms = leg_arms(leg);
    let labels: Vec<_> = arms.iter().enumerate()
        .filter(|(i, (branch, _))| !arms[i + 1..].iter().any(|(b, _)| b == branch))
        .filter_map(|(_, (branch, arm))| body.path_labels.get(branch)?.get(*arm).cloned()).collect();
    if labels.is_empty() { "this control-flow path".to_owned() }
    else { format!("the {} path", styled_name_html(&labels.join(" / "))) }
}

fn on_path(body: &SingleBody, leg: &str, text: String) -> String {
    format!("On {}: {text}", path_phrase(body, leg))
}

/// The model's arrows as the walk's event kinds, for the default's
/// arrow pass (`render_given_arrows`): column to column a move, copy,
/// borrow or borrow end; to or from a call, the call's function (the
/// walk's own `Function` place for it); to the caller, `Caller`. Each
/// gets an id no walk event has. Rows are display rows.
fn model_arrow_events(
    bodies: &[SingleBody], vd: &VisualizationData, columns: &BTreeMap<(rustc_hir::def_id::DefIndex, String), (u64, f64)>,
    y_of: &dyn Fn(usize) -> Option<(usize, i64)>,
    col_dots: &BTreeMap<(rustc_hir::def_id::DefIndex, String, i64), Vec<(i64, i64)>>,
    site_dots: &SiteDots,
) -> ModelArrows {
    fn functions(events: &[(usize, ExternalEvent)], out: &mut BTreeMap<String, ResourceAccessPoint>) {
        for (_, ev) in events {
            if let ExternalEvent::Branch { branches, .. } = ev {
                for branch in branches { functions(&branch.e_data, out); }
            }
            let (from, to) = ResourceAccessPoint_extract(ev);
            for ty in [from, to] {
                if let Some(rap @ ResourceAccessPoint::Function(_)) = ty.extract_rap() {
                    out.entry(rap.name().clone()).or_insert_with(|| rap.clone());
                }
            }
        }
    }
    let mut fns = BTreeMap::new();
    functions(&vd.external_events, &mut fns);
    let next_hash = vd.timelines.keys().copied().chain(fns.values().map(|f| *f.hash())).max().unwrap_or(0) + 1;
    let mut made: BTreeMap<String, u64> = BTreeMap::new();
    let mut out = Vec::new();
    let mut ends: BTreeMap<(usize, u64), i64> = BTreeMap::new();
    let mut titles: BTreeMap<usize, String> = BTreeMap::new();
    let mut transfers: BTreeMap<usize, BTreeSet<(rustc_hir::def_id::DefIndex, usize)>> = BTreeMap::new();
    let mut loans: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut named_ends: BTreeMap<usize, bool> = BTreeMap::new();
    let mut paths: BTreeMap<usize, String> = BTreeMap::new();
    let mut end_ys: BTreeMap<(usize, u64), i64> = BTreeMap::new();
    let mut identities: BTreeMap<usize, String> = BTreeMap::new();
    let mut call_titles: BTreeMap<usize, String> = BTreeMap::new();
    let mut reference_arguments = BTreeMap::new();
    let mut call_store_notes = BTreeMap::new();
    // D43: what each drawn arrow out of a call says about the calls whose
    // results went into that call on its row (the logo's tooltip), by id.
    let mut logo_notes: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut logos = Vec::new();
    let mut unhomed = Vec::new();
    let mut handoffs = Vec::new();
    let mut census = Vec::new();
    // (Task E: the ends no painted dot stands for, for the census.)
    let mut unbound: Vec<String> = Vec::new();
    let mut next_id = GIVEN_ARROW_IDS;
    for body in bodies {
        // (A call, `len()`, is never a column, even one its result is
        // bound to: `let len = v.len();` lends `v` to the call.)
        // (An endpoint's column and the place it is bound to, its MIR
        // locals: `column_place`.)
        let bound = |name: &str| (!name.ends_with("()")).then(|| shown(name)).flatten().and_then(|n| columns.get(&(body.function.body.index, n)))
            .and_then(|(hash, _)| {
                let r = &vd.timelines.get(hash)?.resource_access_point;
                let place = body.model.column_place(r.name(), vd.row_layout.column_locals.get(hash), vd.row_layout.synthetic_places.get(hash)).map(|(place, _)| place);
                Some((r, place))
            });
        let column = |name: &str| bound(name).map(|(r, place)|
            ResourceTy::Value(typed_rap(r, &vd.state_table, body, place)));
        let column_local = |name: &str| bound(name).and_then(|(_, place)| place)
            .and_then(|p| p.locals.iter().copied().next().filter(|_| p.locals.len() == 1));
        let is_caller = |name: &str| name == "the caller" || name == "caller" || name == "_0";
        let callee = |name: &str| name.trim_end_matches("()").to_owned();
        let mut function = |name: &str, record_call: Option<&str>, is_result: bool| {
            let name = callee(name);
            let last = |s: &str| s.rsplit("::").next().unwrap_or(s).to_owned();
            if !record_call.is_some_and(|c| last(c) == last(&name)) { return None; }
            let identity = record_call.and_then(|name| body.model.call_kinds.get(name)).copied()
                .unwrap_or(crate::facts::semantics::CallKind::Unknown);
            let named_call = identity == crate::facts::semantics::CallKind::Function;
            let mut rap = fns.get(&name).cloned().unwrap_or_else(|| {
                let next = next_hash + made.len() as u64;
                let hash = *made.entry(name.clone()).or_insert(next);
                ResourceAccessPoint::Function(crate::svg_generator::data::Function {
                    call_kind: Some(identity), mir_result: is_result && named_call, mir_constructor: identity == crate::facts::semantics::CallKind::Constructor, operator: false, call_receiver: None, receiver_has_empty_args: false,
                    inline_closure: false, callable_result: false, result_path: Vec::new(), result_is_resource: false, result_try: None,
                    name, hash, drops_arg: Default::default(), rc_call: None, cast_to: None, inside: None, written: None, operator_phrase: None,
                })
            });
            if let ResourceAccessPoint::Function(ref mut f) = rap {
                f.call_kind = Some(if f.mir_constructor { crate::facts::semantics::CallKind::Constructor } else { identity });
                if is_result && named_call && !f.mir_constructor { f.mir_result = true; }
            }
            Some(ResourceTy::Value(rap))
        };
        // A parameter's value comes from the caller: the default's L into
        // its first dot.
        for (name, place) in &body.model.places {
            let Some(b) = place.boundaries.iter().find(|b| b.structure == "fn_entry" && b.effects.contains(&Fx::Init)) else { continue };
            let Some(param) = shown(name).and_then(|n| columns.get(&(body.function.body.index, n)))
                .and_then(|(hash, _)| vd.timelines.get(hash)).map(|t| t.resource_access_point.clone()) else { continue };
            let Some((r, y)) = y_of(b.row) else { continue };
            let id = next_id;
            next_id += 1;
            match painted_end(&body.model, shown(name).and_then(|n| site_dots.get(&(body.function.body.index, n))), std::slice::from_ref(&b.sites), y) {
                Ok((x, dy)) => {
                    ends.insert((id, *param.hash()), x);
                    if dy != y { end_ys.insert((id, *param.hash()), dy); }
                }
                Err(why) => unbound.push(format!("{}\t(caller)>{name}@{}\tto\t{why}", body.model.function, b.row)),
            }
            if contract::enabled() { contract::param_arrow(body, &param.name(), rv_attrs::line_of(r, &vd.panel_lines).unwrap_or(b.row)); }
            let mut identity = MarkIdentity::default();
            identity.boundary(&body.model, b);
            identity.origin("fn_entry");
            identities.insert(id, identity.attrs(body.function.body.index.as_u32()));
            out.push((r, ExternalEvent::InitRefParam { param, id, own_param: None, in_pattern: None, rest: None }));
        }
        if std::env::var_os("RV3_ARROWS_DUMP").is_some() {
            for arrow in &body.model.arrows { eprintln!("RV3_ARROWS_DUMP fn {} {:?}", body.fn_line, arrow); }
            for rec in &body.model.arrow_records { eprintln!("RV3_RECORD_DUMP fn {} body {} {:?} at {:?} place {:?} label {:?} projected {} transfer {} edge {:?} call {:?} from_call {:?} via {:?} staged_branch_result {} dest {:?} call_result {:?} effect {:?}",
                body.fn_line, rec.body, rec.arrow, rec.at, rec.place, rec.place_label, rec.projected, rec.transfer, rec.edge, rec.call, rec.from_call, rec.via, rec.staged_branch_result, rec.destination_label, rec.call_result, rec.effect); }
            for t in &body.model.transfers { eprintln!("RV3_TRANSFER_DUMP fn {} {:?}", body.fn_line, t); }
            for t in &body.model.transfer_inventory { eprintln!("RV3_INVENTORY_DUMP fn {} {:?}", body.fn_line, t); }
        }
        // A projected result can be extracted on a later arm row. Keep
        // the producer's MIR call row independently of that transfer row.
        let row_calls: BTreeSet<(usize, String)> = body.model.arrow_records.iter().flat_map(|r| {
            let at_transfer = r.call.as_deref().map(|c| (arrow_row(&r.arrow), c.rsplit("::").next().unwrap_or(c).to_owned()));
            let at_producer = r.call_result.as_ref().zip(r.from_call.as_deref())
                .map(|(o, c)| (o.row, c.rsplit("::").next().unwrap_or(c).to_owned()));
            at_transfer.into_iter().chain(at_producer)
        }).collect();
        // (RV3_CONTRACT: the model arrows drawn, and why each other one isn't.)
        let mut drawn: BTreeSet<Arrow> = BTreeSet::new();
        let mut skipped: BTreeMap<Arrow, &'static str> = BTreeMap::new();
        let mut skip = |arrow: &Arrow, why: &'static str| { if std::env::var_os("RV3_SKIP_DUMP").is_some() { eprintln!("RV3_SKIP {why} {:?}", arrow); } skipped.entry(arrow.clone()).or_insert(why); };
        // D43: the transfers from a call into a call (no column at either
        // end), by the MIR locations of the producing calls and of the
        // receiving one, with their titles; and the drawn arrows that leave
        // a call, by its location.
        // (Each with its arrow's event kind, for its receiving call's ƒ.)
        let mut folded: Vec<(BTreeSet<String>, BTreeSet<String>, String, Arrow, &'static str)> = Vec::new();
        let mut from_call: Vec<(usize, BTreeSet<String>)> = Vec::new();
        let mut into_call: Vec<(usize, BTreeSet<String>)> = Vec::new();
        // (D46: the columns drawn going into each call, by row.)
        let mut call_inputs: Vec<(usize, BTreeSet<String>, String)> = Vec::new();
        // (One move, one arrow: the MIR places already drawn moving into a
        // call, by row. `drop(sl.a)` is `_3 = move (_1.0)` then `drop(move
        // _3)`, and the model files the statement and the call's operand as
        // two records of one move; `return s + "?"` likewise, `s>+` beside
        // `s>add`. The first one drawn stands for it. A move is one per call
        // occurrence it reaches, `consumer`: `take(s)` and `drop(s)` on one
        // row, in two arms, are two moves.)
        let mut moved_into_call: BTreeSet<(usize, String, String, Option<String>)> = BTreeSet::new();
        // (The columns each such move into a call is drawn from, and the
        // call, by the same key.)
        let mut call_moves: BTreeMap<(usize, String, String, Option<String>), BTreeSet<(String, String)>> = BTreeMap::new();
        for arrow in &body.model.arrows {
            let Arrow::Move { from, to, .. } = arrow else { continue };
            if !to.ends_with("()") { continue; }
            for r in body.model.records_of(arrow) {
                let Some(p) = r.place.clone() else { continue };
                call_moves.entry((arrow_row(arrow), p, r.place_label.clone().unwrap_or_else(|| from.clone()), call_occurrence(r)))
                    .or_default().insert((from.clone(), to.clone()));
            }
        }
        // (M0: the model arrows drawn, by identity, for the dispositions.)
        // D42: a call's result held by a compiler temporary (`t.summarize()` in
        // `println!`) is drawn into the temporary's column, from the call.
        let synth: Vec<(Arrow, String)> = body.model.temporaries.values()
            .filter_map(|t| t.returned_by.as_ref().filter(|c| !t.iterator && !c.ends_with('!')
                && !crate::facts::draw_model::macro_creates(c) && !c.is_empty()).map(|c| (t, c)))
            .filter(|(t, _)| !body.model.arrows.iter().any(|a| matches!(a, Arrow::Move { to, row, .. } if *to == t.name && *row == t.row)))
            .filter_map(|(t, c)| {
                // (The temporary's column, by the MIR local its place is.)
                let column = columns.keys().filter(|(b, n)| *b == body.function.body.index && n.starts_with("(temporary"))
                    .find(|(_, n)| bound(n).and_then(|(_, p)| p).is_some_and(|p| p.locals.iter().any(|l| l.index() == t.local)))?;
                Some((Arrow::Move { from: c.clone(), to: column.1.clone(), row: t.row }, c.clone()))
            }).collect();
        // D42: a whole copy or move carries each drawn field along
        // (`whole_part_transfers`): an arrow per field, as rv3 drew it.
        let part_arrows: Vec<(Arrow, String)> = columns.keys().filter(|(b, _)| *b == body.function.body.index)
            .flat_map(|(_, c)| whole_part_transfers(body, columns, c).into_iter().map(move |t| (c.clone(), t)))
            .map(|(field, (parent, dest, row, copy))| (if copy { Arrow::Copy { from: field, to: dest, row } } else { Arrow::Move { from: field, to: dest, row } }, parent))
            .collect();
        // geo6 (d), D50: one drawn arrow per instance of a model arrow (one
        // per distinct effect, `ArrowInstance`), with only its records.
        // (Each record's transfer, `transfer_components`: arrows drawn with
        // the same ends are parallel instances where their transfers differ.)
        let components = crate::facts::draw_model::transfer_components(&body.model.arrow_records);
        let instances: Vec<(&Arrow, Vec<usize>, bool)> = body.model.arrow_instances.iter()
            .map(|i| (&body.model.arrows[i.arrow], i.records.clone(), i.folded))
            .chain(synth.iter().chain(&part_arrows).map(|(a, _)| {
                let recs: Vec<&crate::facts::draw_model::ArrowRecord> = body.model.records_of(a).collect();
                (a, (0..body.model.arrow_records.len()).filter(|&i| recs.iter().any(|r| std::ptr::eq(*r, &body.model.arrow_records[i]))).collect(), false)
            }))
            .collect();
        for (arrow, indices, alternatives) in instances {
            let recs: Vec<&crate::facts::draw_model::ArrowRecord> = indices.iter().map(|&i| &body.model.arrow_records[i]).collect();
            // (A reference to a constant holds no loan: nothing is released.)
            // (D34: nor does a holder's reborrow of static data, `*t` of a
            // string literal's reference.)
            if matches!(arrow, Arrow::Release { loan, .. } if vd.state_table.static_data(body.function, *loan)) {
                skip(arrow, "constant");
                continue;
            }
            let record_call = recs.iter().find_map(|r| r.call.clone()).or_else(|| match arrow {
                Arrow::Borrow { holder, row, .. } if holder.ends_with("()") => {
                    let callee = holder.trim_end_matches("()");
                    let last = callee.rsplit("::").next().unwrap_or(callee).to_owned();
                    row_calls.contains(&(*row, last)).then(|| callee.to_owned())
                }
                _ => None,
            });
            // (A call's result exists only where the call returns: a
            // normal return edge, not `std::process::exit`.)
            // D42: a `?`'s success value (the desugaring's `Continue(val)`, no
            // column of its own) comes from the call the student wrote as
            // the `?`'s operand: drawn from that call, as rv3 drew it.
            let try_call = recs.iter().find_map(|r| r.source_place.as_ref().filter(|p| p.projection.is_empty())
                .and_then(|p| body.try_payloads.get(&p.local)).and_then(|(_, _, call)| call.clone()));
            let result_call = recs.iter().filter(|r| r.edge.is_some())
                .find_map(|r| r.from_call.clone().or_else(|| r.call.clone()))
                .or_else(|| synth.iter().find(|(a, _)| a == arrow).map(|(_, c)| c.clone()))
                .or_else(|| try_call.clone());
            let rec = recs.iter().find(|r| r.call_result.as_ref().is_some_and(|o| !o.projection.is_empty() || o.borrow.is_some()))
                .or_else(|| recs.iter().find(|r| r.from_call.is_some() || r.via.is_some() || r.call.is_some() || r.projected))
                .or(recs.first()).copied();
            let via = recs.iter().find_map(|r| r.via.clone());
            // The place the record names, when the column it's drawn on is
            // another (a pointee `*b` drawn on `b`'s column, a field `p.a`
            // moved out of `p`), as the source writes it (`self.n`, not
            // `(*self).n`), compared with the drawn column below. A label
            // with no source form (`arr[_]`, `(opt as Some).0`) isn't named:
            // the title says it's part of the column.
            let named = rec.filter(|r| r.projected && matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. } | Arrow::Borrow { .. } | Arrow::Return { .. }))
                .and_then(|r| payload_source(body, arrow).or_else(|| r.place_label.as_deref().and_then(source_place_label)));
            let to_place = match arrow {
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } if to.starts_with('*') => Some(to.clone()),
                _ => None,
            };

            let unique = rec.is_some_and(|r| r.transfer_kind() == TransferKind::Borrow(LoanKind::Unique))
                || matches!(arrow, Arrow::Borrow { kind, .. } if LoanKind::from_fact(kind) == LoanKind::Unique);
            let (from, to) = match arrow {
                Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => (from.clone(), to.clone()),
                Arrow::Return { from, .. } => (from.clone(), "the caller".to_owned()),
                Arrow::Borrow { lender, holder, .. } => (lender.clone(), holder.clone()),
                Arrow::Release { holder: Some(holder), lender: Some(Lender::Column(l) | Lender::Deref(l)), .. } => {
                    (holder.clone(), l.clone())
                }
                _ => continue,
            };
            // A producer occurrence is a call endpoint even if its spelling
            // is also a binding (`let len = xs.len()` or a function pointer).
            let from = if rec.is_some_and(|r| r.from_call.is_some()) {
                format!("{}()", from.trim_end_matches("()"))
            } else { from };
            let from = match &try_call { Some(call) if column(&from).is_none() => format!("{call}()"), _ => from };
            // D13: an arrow to or from a call the desugaring makes (the
            // `for` loop's `into_iter`/`next`, a closure's `Fn*` dispatch,
            // `?`'s `branch`/`from_residual`, an implicit `index` or `deref`)
            // is folded into the written construct's mark; a `()` handed
            // back to the caller isn't drawn.
            let row = arrow_row(arrow);
            // (A closure call's result is stated on the written call's mark,
            // the called closure's dot, or on its destination's bind.)
            // D42: a column lent through a deref coercion (`largest(&v)`
            // passes `&v` as a `&[T]`): lent to the written call the coerced
            // reference goes to, through the desugaring's `deref` calls.
            // (Hop by hop, by the call occurrence each value goes into, where
            // the facts say: the result of that `deref` call, `producer_at`,
            // goes on into the next. `v.first() && .. v.last()` on one row
            // are two `deref` calls, into two calls. Else the row's first
            // hop out of the call.)
            let to = if matches!(arrow, Arrow::Borrow { .. }) && column(&from).is_some() && column(&to).is_none()
                && protocol(body, row, &to) == Some(Protocol::Deref) {
                let mut next = to.clone();
                let mut into: BTreeSet<String> = recs.iter().filter_map(|r| r.consumer.clone()).collect();
                for _ in 0..4 {
                    let by_occurrence = body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                        Arrow::Move { from: f, to: t, row: r_row } if *r_row == row && callee(f) == callee(&next)
                            && r.producer_at().is_some_and(|at| into.contains(at)) => Some((t.clone(), r.consumer.clone())),
                        _ => None,
                    });
                    let Some((n, consumer)) = by_occurrence.or_else(|| body.model.arrows.iter().find_map(|a| match a {
                        Arrow::Move { from: f, to: t, row: r } if *r == row && callee(f) == callee(&next) && *t != next => Some((t.clone(), None)),
                        _ => None,
                    })) else { break };
                    next = n;
                    into = consumer.into_iter().collect();
                    if protocol(body, row, &next) != Some(Protocol::Deref) { break; }
                }
                if next.ends_with("()") && protocol(body, row, &next).is_none() { next } else { to }
            } else { to };
            // D40.1: a closure call's result is drawn from the closure's
            // column, the way a function call's result is drawn from its
            // callee (the value `f` returns).
            let callable = recs.iter().find_map(|r| r.callable.clone())
                .filter(|c| column(c).is_some() && column(&from).is_none() && protocol(body, row, &from).is_some());
            let from = callable.clone().unwrap_or(from);
            // D42/D22 (Book c8_15): what a `for` loop takes into its iterator
            // goes into the compiler temporary that holds it, a drawn column,
            // by the loop's call occurrence (`TempPlaceModel::for_loop_call`);
            // the call itself (`into_iter`) is the loop's, folded (D13).
            // (Without that column, the transfer folds into the source's
            // dot, "n's value is copied into the `for` loop's iterator".)
            let loop_temps: Vec<&crate::facts::draw_model::TempPlaceModel> = if matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. })
                && column(&from).is_some() && column(&to).is_none() {
                let calls: BTreeSet<String> = recs.iter().filter_map(|r| call_occurrence(r)).chain(recs.iter().filter_map(|r| r.at.clone())).collect();
                body.model.temporaries.values().filter(|t| t.for_loop_call.into_iter().chain(t.for_loop_inputs.iter().copied())
                    .any(|c| calls.contains(&format!("{c:?}")))).collect()
            } else { Vec::new() };
            // (A loan into what the loop takes, `for r in [&e, &g]`: the
            // loop's iterator holds it, its call mark says so, D22.)
            let loan_into_loop = matches!(arrow, Arrow::Borrow { .. }) && recs.iter().any(|r| into_loop(body, r));
            let loop_iterator = loop_temps.iter().find_map(|t| columns.keys().filter(|(b, n)| *b == body.function.body.index && n.starts_with("(temporary"))
                .find(|(_, n)| bound(n).and_then(|(_, p)| p).is_some_and(|p| p.locals.iter().any(|l| l.index() == t.local)))
                .map(|(_, n)| n.clone()));
            if !loop_temps.is_empty() && loop_iterator.is_none() { skip(arrow, "protocol"); continue; }
            let to = loop_iterator.clone().unwrap_or(to);
            if [&from, &to].iter().any(|n| column(n).is_none() && protocol(body, row, n).is_some()) {
                skip(arrow, if recs.iter().any(|r| r.callable.is_some()) { "closure_call_result" } else { "protocol" });
                continue;
            }
            if is_caller(&to) && column(&from).is_none() && body.model.return_is_unit { skip(arrow, "unit_return"); continue; }
            // (G5: what the holder of a result tied to several lenders by its
            // call's signature alone can refer to: the model's typed targets
            // of its reference there, else the lenders.)
            let tied_targets: Option<String> = match arrow {
                Arrow::Borrow { holder, .. } => recs.iter().find(|r| r.tied_lenders.len() > 1).map(|r| {
                    bound(holder).and_then(|(_, p)| p).and_then(|p| p.contents.iter()
                        .filter(|((_, r), _)| *r == row).find_map(|(_, t)| t.as_ref()))
                        .filter(|t| t.len() > 1).map(|t| titles::reference_target_labels(t).into_iter().collect::<Vec<_>>())
                        .unwrap_or_else(|| r.tied_lenders.iter().map(|l| styled_name_html(l)).collect()).join(" or ")
                }),
                _ => None,
            };
            // D42 (cx-rv3-lfC N8): a value MIR stores into a `let` binding's
            // slot before the `let` finishes (`let n = loop { … break if d
            // { a } else { b } }`, S2) goes into the binding where its `let`
            // finishes, the binding's first dot: drawn there, as rv3 draws
            // it, when the binding has no dot on the store's row.
            let dotted = |name: &str, row: usize| y_of(row).is_some_and(|(_, y)| shown(name)
                .is_some_and(|n| col_dots.contains_key(&(body.function.body.index, n, y))));
            let staged_row = recs.first().and_then(|r| r.staged_binding).map(|sb| sb.row)
                .filter(|&finish| recs.iter().all(|r| r.staged_binding.is_some_and(|sb| sb.row == finish)))
                .filter(|&finish| matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. }) && finish != row
                    && column(&to).is_some() && !dotted(&to, row) && dotted(&to, finish)
                    && column(&from).is_some() && dotted(&from, finish));
            let Some((r, y)) = y_of(staged_row.unwrap_or(row)) else { skip(arrow, "no_row"); continue };
            // (A projected place with a column of its own, `p.a`, is drawn
            // from that column; one with no column of its own, `(opt as
            // Some).0` or `o.0`, from the drawn column of its MIR place.)
            // (A pointee, `*b`, is never its reference's own column.)
            let own_column = |l: &str| !l.starts_with('*') && !l.starts_with('(') && column(l).is_some()
                && (rec.is_none_or(|r| r.via.is_none())
                    || shown(l).is_some_and(|n| col_dots.contains_key(&(body.function.body.index, n, y))));
            let mut t2_projected = false;
            let from = match rec.filter(|_| named.is_some()).and_then(|r| r.place_label.as_ref()) {
                Some(l) if own_column(l) => l.clone(),
                _ if column(&from).is_none() => match rec.filter(|r| r.from_call.is_none())
                    .and_then(|r| r.from_columns.iter().find(|c| column(c).is_some()).cloned()) {
                    Some(base) => {
                        t2_projected = rec.is_some_and(|r| r.projected);
                        base
                    }
                    None => from,
                },
                _ => from,
            };
            let named = named.filter(|label| !matches!(arrow, Arrow::Release { .. }) && shown(&from).as_deref() != Some(label.as_str()));
            // D42: a drawn place's value moved or copied into a struct
            // literal's field with a column of its own (`..user1`) goes into
            // that field's column (`Construction::fed`).
            let to = match arrow {
                Arrow::Move { .. } | Arrow::Copy { .. } => body.model.constructions.iter().filter(|c| c.column == to && arrow_row(arrow) == c_row(body, c))
                    .flat_map(|c| &c.fed).find(|(source, _)| *source == from).map_or(to, |(_, field)| field.clone()),
                _ => to,
            };
            // tr3: a copy or move into a part with no column of its own
            // (`h.r = t`, `whole.number = n`) ends on the column that
            // contains it, the part's deepest drawn container among the
            // facts' columns, and says it goes into the part.
            let mut into_part: Option<String> = None;
            // (Or through a reference that is such a part, `*slot.0 = x`.)
            let to = if matches!(arrow, Arrow::Copy { .. } | Arrow::Move { .. }) && column(&to).is_none() && !to.ends_with("()") && !to.starts_with(['<', '(']) {
                let place = to.trim_start_matches('*');
                let mut cut = place.len();
                let mut container = None;
                while let Some(i) = place[..cut].rfind(['.', '[']) {
                    cut = i;
                    if column(&place[..cut]).is_some() { container = Some(place[..cut].to_owned()); break; }
                }
                // (A store into a value that exists: not the `let` or the
                // aggregate that builds it, `let p = (a, b)`, whose own dot
                // says what it is built from.)
                let builds = |c: &str| recs.iter().any(|r| r.staged_binding.is_some()) || bound(c).and_then(|(_, p)| p)
                    .is_some_and(|p| p.boundaries.iter().any(|o| o.row == arrow_row(arrow) && o.effects.contains(&Fx::Init) && o.assigned_part.is_none()
                        && !matches!(o.structure, "fn_entry" | "fn_entry_field")));
                match container.filter(|c| !builds(c)) {
                    Some(c) => { into_part = shown(&to); c }
                    None => to,
                }
            } else { to };
            // D42: a column lent to a macro (`println!("{}", s)`) is drawn as rv3
            // draws it, the call's mark on the lender's dot; the macro's other
            // arrows (its result, its release) stay folded into that mark.
            let lent_to_macro = matches!(arrow, Arrow::Borrow { .. }) && column(&from).is_some() && callee(&to).ends_with('!');
            // D46.1: a macro's value passed straight into a call the student
            // wrote (`RefCell::new(vec![1])`) is a result handed from call to
            // call (D43): stated on the receiving call's mark on its row, else
            // at D46's home there. (D21: `vec!` creates its value.)
            if !lent_to_macro && column(&from).is_none() && callee(&from).ends_with('!') && to.ends_with("()") && !callee(&to).ends_with('!') {
                skip(arrow, "call_to_call");
                let value = crate::facts::draw_model::result_noun_words("value", &callee(&from), &|n: &str| styled_name_html(n));
                folded.push((recs.iter().filter_map(|r| r.at.clone()).collect(), recs.iter().filter_map(|r| r.consumer.clone()).collect(),
                    format!("The {value} is passed to {}", styled_name_html(&callee(&to))), arrow.clone(), rv_attrs::MOVE));
                continue;
            }
            if (callee(&from).ends_with('!') || callee(&to).ends_with('!')) && !lent_to_macro { skip(arrow, "macro"); continue; }
            // (K2, D2: no give-back from a holder that never held the
            // reference, only the signature's tie, `BodyModel::tied_only`.)
            if matches!(arrow, Arrow::Release { holder: Some(h), loan, .. } if body.model.tied_only.contains(&(*loan, h.clone()))) { skip(arrow, "tied_only"); continue; }
            let dots_of = |name: &str| shown(name).and_then(|n| col_dots.get(&(body.function.body.index, n, y)));
            let (from_dots, to_dots) = (dots_of(&from), dots_of(&to));
            if column(&from).is_some() && from_dots.is_none() || column(&to).is_some() && to_dots.is_none() { skip(arrow, if column(&from).is_some() && from_dots.is_none() { "no_source_dot" } else { "no_destination_dot" }); continue; }
            let from_ty = column(&from).or_else(|| function(&from, result_call.as_deref(), true));
            // D42: a column handed to a call the student wrote whose producer record
            // names no callee (`add_one(5)` on a closure, `s1 + &s2`) still gets the
            // call's mark; the callee is the written name.
            let written_callee = || matches!(arrow, Arrow::Borrow { .. } | Arrow::Move { .. } | Arrow::Copy { .. })
                && column(&from).is_some() && to.ends_with("()") && !to.starts_with(['<', '(', '*']) && !callee(&to).ends_with('!')
                && !callee(&to).is_empty();
            let to_ty = if is_caller(&to) { Some(ResourceTy::Caller) } else { column(&to).or_else(|| function(&to, record_call.as_deref(), false))
                .or_else(|| written_callee().then(|| function(&to, Some(callee(&to).as_str()), false)).flatten()) };
            let (from_name, to_name) = (if rec.is_some_and(|r| r.from_call.is_some()) { callee(&from) } else { from.clone() }, to.clone());
            // D17: a call's result, named by its callee as written.
            let written = rec.and_then(|r| r.producer_at())
                .and_then(|at| body.model.written_calls.get(at)).cloned();
            let result_of = |noun: &str| match &written {
                // (D19: an operator's result is named by its expression.)
                Some(w) if crate::facts::draw_model::operator_written(w).is_some() =>
                    crate::facts::draw_model::result_words(w, &|n: &str| styled_name_html(n)),
                Some(w) => crate::facts::draw_model::result_noun_words(noun, w, &|n: &str| styled_name_html(n)),
                None => format!("{noun} {}() returns", styled_name_html(&from_name)),
            };
            let no_source = from_ty.is_none();
            let (Some(mut from_base), Some(mut to_base)) = (from_ty, to_ty) else { skip(arrow, if no_source { "no_source_endpoint" } else { "no_destination_endpoint" }); continue };
            if let ResourceTy::Value(ResourceAccessPoint::Function(f)) = &mut from_base { f.written = written.clone(); }
            // (D19: the call a borrow goes to is, for an operator the student
            // wrote, its expression: `the comparison `a == b``.)
            // (A closure's capture, the fact layer's `closure f()` holder: the
            // closure passed to the call `f`, which is no function of that name.)
            let capture_of = match (arrow, &to_base) {
                (Arrow::Borrow { holder, .. }, ResourceTy::Value(ResourceAccessPoint::Function(_))) =>
                    holder.strip_prefix("closure ").map(|c| c.trim_end_matches("()").to_owned()).filter(|c| !c.is_empty() && !c.contains(' ')),
                _ => None,
            };
            if let (ResourceTy::Value(ResourceAccessPoint::Function(f)), Some(call)) = (&mut to_base, &capture_of) {
                f.operator_phrase = Some(format!("the closure passed to `{call}`"));
            }
            if let (ResourceTy::Value(ResourceAccessPoint::Function(f)), Arrow::Borrow { holder, .. }, None) = (&mut to_base, arrow, &capture_of) {
                let phrase = |method: &String, expression: &Option<String>| match expression {
                    Some(e) => Some(crate::facts::draw_model::operator_phrase(method, e)),
                    // (A string pattern's comparison: no operator is written.)
                    None if matches!(method.as_str(), "eq" | "ne") => Some("the pattern comparison".to_owned()),
                    None => None,
                };
                f.operator_phrase = recs.iter().filter_map(|r| r.at.clone())
                    .chain(recs.iter().filter_map(|r| r.effect.as_ref()).map(|e| format!("{:?}", e.occurrence.at)))
                    .find_map(|at| body.operator_borrows_at.get(&(at, holder.clone())))
                    .and_then(|(method, expression)| phrase(method, expression));
                // (Lent through a deref coercion to an operator, `s1 + &s2`:
                // the operator's expression as written, where the coerced
                // reference goes into it.)
                if f.operator_phrase.is_none() && to != *holder {
                    f.operator_phrase = body.model.arrows.iter().filter(|a| matches!(a, Arrow::Move { to: t, row: r, .. } if *t == to && *r == row))
                        .flat_map(|a| body.model.records_of(a)).flat_map(|r| r.at.iter().chain(r.consumer.iter()))
                        .find_map(|at| body.model.written_calls.get(at)).and_then(|w| crate::facts::draw_model::operator_written(w))
                        .map(|e| format!("the expression `{e}`"));
                }
            }
            // (`Rc::clone`'s result is another owner of the same value, #373:
            // from the producer call's resolved callee.)
            if let Some(rc) = recs.iter().find_map(|r| r.call_result.as_ref()).and_then(|o| body.model.rc_calls.get(&o.at)) {
                if let ResourceTy::Value(rap @ ResourceAccessPoint::Function(_)) = &from_base {
                    from_base = ResourceTy::Value(rap.with_rc_call(*rc));
                }
            }
            if let (ResourceTy::Value(ResourceAccessPoint::Function(f)), true) = (&mut to_base, loan_into_loop) {
                f.operator_phrase = Some(crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER.to_owned());
            }
            // D19/D52: a value moved or copied into an overloaded operator's
            // or a protocol's call the student didn't write by name (`i`
            // into the indexing `s[0..i]`, MIR's `index`), or that call's
            // result: the call is named by the construct as written, its
            // logo and its arrow alike, never by the trait's method.
            let into_construct = match (arrow, &mut to_base) {
                // (One the logo already names by its operator, "The + operator", stays.)
                (Arrow::Move { .. } | Arrow::Copy { .. }, ResourceTy::Value(ResourceAccessPoint::Function(f))) if !f.operator => {
                    let construct = recs.iter().flat_map(|r| r.at.iter().cloned().chain(r.effect.as_ref().map(|e| format!("{:?}", e.occurrence.at))))
                        .find_map(|at| body.operator_borrows_at.get(&(at, to.clone())))
                        .and_then(|(method, expression)| Some(construct_words(method, expression.as_deref()?)));
                    if let Some(c) = &construct { f.operator_phrase = Some(c.clone()); }
                    construct
                }
                _ => None,
            };
            if let ResourceTy::Value(ResourceAccessPoint::Function(f)) = &mut from_base {
                if let Some(e) = f.written.as_deref().and_then(crate::facts::draw_model::operator_written).filter(|_| !f.operator) {
                    f.operator_phrase = Some(construct_words(&f.name, e));
                }
            }
            let from_fn = matches!(from_base, ResourceTy::Value(ResourceAccessPoint::Function(_)));
            let to_fn = matches!(to_base, ResourceTy::Value(ResourceAccessPoint::Function(_)));
            // A shared function icon identifies a callee, not an invocation:
            // `f(f(x))` still transfers between two distinct MIR calls.
            let distinct_calls = from_fn && to_fn && recs.iter().any(|r| r.consumer.is_some() && r.consumer != r.at);
            // D43: every arrow has an end on a drawn column. A call's result
            // handed straight to another call (`spawn(..).join()`) is stated in
            // the transfer's note, not drawn between two marks in the margin.
            // It is not drawn: its title goes into the tooltip of the
            // receiving call's logo, where the chain's last call is drawn
            // into a column (`folded`, below).
            let call_to_call = from_fn && to_fn;
            if call_to_call { skip(arrow, "call_to_call"); }
            if !matches!(arrow, Arrow::Release { .. }) && !distinct_calls
                && from_base.extract_rap().zip(to_base.extract_rap()).is_some_and(|(a, b)| a.hash() == b.hash()) { skip(arrow, "same_endpoint"); continue; }
            let return_reborrow = matches!(arrow, Arrow::Return { .. })
                && rec.is_some_and(|r| matches!(r.transfer_kind(), TransferKind::Borrow(_)));
            let copied = matches!(arrow, Arrow::Move { .. } | Arrow::Return { .. })
                && (return_reborrow || rec.is_some_and(|r| r.transfer_kind() == TransferKind::Copy));
            let staged = recs.iter().any(|r| r.staged_branch_result);
            // S2: every occurrence behind the arrow stores into a `let`
            // binding's slot before the binding exists, for the same `let`.
            let staged_binding = recs.first().and_then(|r| r.staged_binding)
                .filter(|first| recs.iter().all(|r| r.staged_binding == Some(*first)));
            // (One part, when every occurrence behind the arrow names the same.)
            let parts: BTreeSet<&String> = recs.iter().filter_map(|r| r.destination_part.as_ref()).collect();
            let destination_part = (parts.len() == 1 && recs.iter().all(|r| r.destination_part.is_some()))
                .then(|| parts.first().map(|p| (*p).clone())).flatten();

            // Pull syntax flags from `body.annotations` (never walk `external_events`).
            let target_callee = to_fn.then(|| callee(&to_name));
            let src_place = shown(&from_name);
            let dst_place = shown(&to_name);
            let matching_anns = |place: Option<&str>, kind: AnnKind| -> Vec<&Annotation> {
                let Some(place) = place else { return Vec::new() };
                body_annotations(body, place, row, kind)
                    .into_iter()
                    .filter(|a| ann_matches_callee(a, target_callee.as_deref()))
                    .collect()
            };
            let has_flag = |anns: &[&Annotation], field: &str| {
                anns.iter().flat_map(|a| &a.ingredients).any(|i| matches!(i, Ingredient::Syntax { field: f, value } if *f == field && value == "true"))
            };
            let str_field = |anns: &[&Annotation], field: &str| -> Option<String> {
                anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                    Ingredient::Syntax { field: f, value } if *f == field => Some(value.clone()),
                    _ => None,
                })
            };
            let break_alt_of = |anns: &[&Annotation]| -> Option<BreakAlt> {
                anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                    Ingredient::BreakAlt(alt) => Some((**alt).clone()),
                    _ => None,
                })
            };

            let is_partial = rec.and_then(|r| body.model.source_is_part(r, &from_name))
                .unwrap_or(t2_projected || rec.is_some_and(|r| r.projected));
            let (identity, from_sites, to_sites) = arrow_identity(&body.model, body.function.body.index.as_u32(), &recs,
                bound(&from_name).and_then(|(r, p)| Some((r.name().as_str(), p?))), bound(&to_name).and_then(|(r, p)| Some((r.name().as_str(), p?))),
                matches!(arrow, Arrow::Borrow { .. }), &vd.state_table, body.function);
            // (D10: alternatives on exclusive paths folded into one arrow,
            // `ArrowInstance::folded`, cite the decision.)
            let identity = if alternatives { rv_attrs::merge_identity([identity.as_str(), " data-rv-fold=\"D10\""]) } else { identity };
            {
                let (from, to) = (from_base.clone(), to_base.clone());
                // (One move, one arrow, `moved_into_call`: a later record of a
                // move already drawn into a call on this row isn't drawn.)
                // (By row, MIR place and what is moved, the record's place
                // label, else the arrow's source: the two alternatives a
                // block's value passes in one temporary, `take('blk: { ..
                // break 'blk f; .. g })`, are two transfers.)
                let moved: Vec<(usize, String, String, Option<String>)> = match arrow {
                    Arrow::Move { from, to, .. } if to.ends_with("()") && !call_to_call =>
                        recs.iter().filter_map(|r| r.place.clone().map(|p| (row, p, r.place_label.clone().unwrap_or_else(|| from.clone()), call_occurrence(r)))).collect(),
                    _ => Vec::new(),
                };
                // (A record whose call occurrence the model doesn't give is
                // the move into any call occurrence on its row.)
                let drawn_move = |k: &(usize, String, String, Option<String>)| moved_into_call.iter()
                    .any(|m| m.0 == k.0 && m.1 == k.1 && m.2 == k.2 && (m.3 == k.3 || m.3.is_none() || k.3.is_none()));
                if !moved.is_empty() && moved.len() == recs.len() && moved.iter().all(drawn_move) {
                    skip(arrow, "same_move");
                    continue;
                }
                // (intO: of a parent's arrow and its drawn field's for one
                // move into one call, `q>drop` beside `q.a>drop` for
                // `drop(q.a)` (one MIR place), the field's column is the
                // moved place: the parent's isn't drawn.)
                if let Arrow::Move { from, to, .. } = arrow {
                    let same = |m: &(usize, String, String, Option<String>), k: &(usize, String, String, Option<String>)|
                        m.0 == k.0 && m.1 == k.1 && m.2 == k.2 && (m.3 == k.3 || m.3.is_none() || k.3.is_none());
                    if !moved.is_empty() && moved.iter().all(|k| call_moves.iter().filter(|(m, _)| same(m, k)).any(|(_, sources)| sources.iter()
                        .any(|(f, t)| t == to && f.strip_prefix(from.as_str()).is_some_and(|s| s.starts_with('.'))
                            && columns.contains_key(&(body.function.body.index, f.clone()))))) {
                        skip(arrow, "same_move");
                        continue;
                    }
                }
                let id = next_id;
                next_id += 1;
                identities.insert(id, identity.clone());
                if let (Some(part), Some(src)) = (&into_part, shown(&from_name).filter(|_| !from_fn)) {
                    let what = if matches!(arrow, Arrow::Move { .. }) && !copied { "Move" } else { "Copy" };
                    let through = to.extract_rap().is_some_and(|r| r.is_ref());
                    let whose = if through { format!(" (through {})", styled_name_html(&to.name())) } else { String::new() };
                    // (An element MIR doesn't number, `xs[i]`: "an element of xs".)
                    let into = if part.contains("[_]") { format!("an element of {}", styled_name_html(&to.name())) } else { styled_name_html(part) };
                    titles.insert(id, format!("{what} from {} into {into}{whose}", styled_name_html(&src)));
                }
                // tr3: a part with no column of its own passed to a call
                // (`grow(&mut b.name)` drawn on `b`): its icon names the
                // part, never the column as if it were passed.
                if let (Arrow::Borrow { holder, kind, .. }, true, Some(column_name)) = (arrow, to_fn, shown(&from_name)) {
                    if let Some(part) = named.as_ref().filter(|l| column(l).is_none()
                        && l.strip_prefix(column_name.as_str()).is_some_and(|rest| rest.starts_with(['.', '[']))) {
                        let kind = LoanKind::from_fact(kind);
                        let loans: BTreeSet<usize> = recs.iter().filter_map(|r| r.loan).collect();
                        let by = part_borrower(body, &vd.state_table, row, holder, kind, &loans,
                            &|l: &str| shown(l).is_some_and(|l| l == *part || l == column_name));
                        let through = from.extract_rap().is_some_and(|r| r.is_ref());
                        // (A method's receiver, as rustc adjusted it.)
                        let receiver = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: kind.exclusive() }).iter()
                            .flat_map(|a| &a.ingredients).find_map(|i| match i {
                                Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { autoref, .. }) => Some(*autoref),
                                _ => None,
                            });
                        // (A method's receiver keeps its own icon title, which
                        // names the part: `p.a is passed to push_str by mutable
                        // reference (as self, …)`.)
                        if kind != LoanKind::Unique && !by.is_empty() && receiver.is_none() {
                            call_titles.insert(id, crate::svg_generator::hover_messages::call_title_unseen_part(part, &column_name, &by, kind, through, receiver));
                        }
                    }
                }
                // K1 (lfG1): a call given a reference through a reference the
                // column holds but isn't (`k1.push('!')`, `k1: Box<&mut
                // String>`): its icon says so, never that the column is passed.
                if let (Arrow::Borrow { holder, kind, .. }, true, Some(column_name)) = (arrow, to_fn, shown(&from_name)) {
                    let loans: BTreeSet<usize> = recs.iter().filter_map(|r| r.loan).collect();
                    let is_ref = from.extract_rap().is_some_and(|r| r.is_ref());
                    if let Some(held) = held_reference_in(&vd.state_table, body.function, is_ref, &column_name, loans.iter().copied()) {
                        let kind = LoanKind::from_fact(kind);
                        let receiver = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: kind.exclusive() }).iter()
                            .flat_map(|a| &a.ingredients).find_map(|i| match i {
                                Ingredient::Implicit(crate::svg_generator::data::ImplicitRef::Receiver { .. }) => Some(" (as self)"),
                                _ => None,
                            }).unwrap_or("");
                        let callee = styled_name_html(holder.trim_end_matches("()"));
                        let (how, access) = if kind.exclusive() { ("mutable", "read or write") } else { ("shared", "read") };
                        call_titles.insert(id, format!("A {how} reference through {held} is passed to {callee}{receiver}. {callee} may {access} through it"));
                    }
                }
                // Task E: each column end at the dot of its exact sites
                // (`painted_end`).
                for (side, name, rap, sites) in [("from", &from_name, from.extract_rap(), &from_sites), ("to", &to_name, to.extract_rap(), &to_sites)] {
                    // (A call's end is its logo, not a column's dot.)
                    let (Some(n), Some(rap)) = (shown(name).filter(|_| column(name).is_some()), rap.filter(|r| !r.is_fn())) else { continue };
                    // (D42: a call's result prepared for a struct literal's
                    // field, `FieldPrep`, goes into the field's mark on the
                    // call's row, not the store's.)
                    let prepared = side == "to" && body.model.constructions.iter().flat_map(|c| &c.prepared)
                        .any(|p| p.column == n && p.row == row && p.call.is_some());
                    if let (true, Some(&[(x, dy)])) = (prepared, col_dots.get(&(body.function.body.index, n.clone(), y)).map(Vec::as_slice)) {
                        ends.insert((id, *rap.hash()), x);
                        if dy != y { end_ys.insert((id, *rap.hash()), dy); }
                        continue;
                    }
                    match painted_end(&body.model, site_dots.get(&(body.function.body.index, n.clone())), sites, y) {
                        Ok((x, dy)) => {
                            ends.insert((id, *rap.hash()), x);
                            if dy != y { end_ys.insert((id, *rap.hash()), dy); }
                        }
                        Err(why) => {
                            // (No painted dot stands for a site of the end: the
                            // facts give the end no site, the residual the census
                            // lists. Its transfer is still drawn, at the column's
                            // one dot on the arrow's row when it has one, which is
                            // no choice between marks; never at one of several.)
                            if let Some(&[(x, dy)]) = col_dots.get(&(body.function.body.index, n.clone(), y)).map(Vec::as_slice) {
                                ends.insert((id, *rap.hash()), x);
                                if dy != y { end_ys.insert((id, *rap.hash()), dy); }
                            }
                            // (What the end's records name, and what the column's dots on the row stand for.)
                            let rec_ids: Vec<String> = recs.iter().map(|r| format!("{}|at={:?}|loan={:?}|place={:?}",
                                r.effect.as_ref().map_or("-".to_owned(), effect_token), r.at, r.loan, r.place)).collect();
                            let row_dots: BTreeSet<String> = site_dots.get(&(body.function.body.index, n.clone())).into_iter().flatten()
                                .filter(|(_, at)| at.iter().any(|p| p.2 == y && p.3 == 0))
                                .flat_map(|(s, _)| body.model.sites.get(*s).effects.iter().map(|e| effect_token(&body.model.effect_ids[e.0 as usize].0))).collect();
                            let on_row = col_dots.get(&(body.function.body.index, n.clone(), y)).map_or(0, Vec::len);
                            unbound.push(format!("{}\t{from_name}>{to_name}@{row}\t{side}\t{why}\t{}\trow_dots={}\tdots_on_row={on_row}", body.model.function, rec_ids.join(" "), row_dots.into_iter().collect::<Vec<_>>().join(" ")))
                        }
                    }
                }
                let ev = match arrow {
                    Arrow::Move { .. } | Arrow::Return { .. } if copied => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Copy);
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
                        ExternalEvent::Copy {
                            from, to, is_partial,
                            into_closure: has_flag(&anns, "into_closure"),
                            closure_value: has_flag(&anns, "closure_value"),
                            into_ctor: str_field(&anns, "into_ctor").or_else(|| str_field(&dst_anns, "into_ctor")),
                            pointee: None,
                            id,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            of_const: str_field(&anns, "of_const"),
                        }
                    }
                    Arrow::Move { .. } | Arrow::Return { .. } => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Move);
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
                        let carried_with = str_field(&anns, "carried_with")
                            .filter(|_| rec.and_then(|r| body.model.source_is_part(r, &from_name)) != Some(false))
                            .and_then(|s| s.split_once(':').map(|(a, b)| (a.to_owned(), b.to_owned())));
                        let loop_head = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::LoopHead(h) => Some(h.clone()),
                            _ => None,
                        }).unwrap_or_default();
                        let via_try = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::ViaTry(t) => Some(*t),
                            _ => None,
                        });
                        ExternalEvent::Move {
                            carried_with, from, to, is_partial,
                            into_closure: has_flag(&anns, "into_closure"),
                            loop_head,
                            via_try,
                            id,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            break_out: has_flag(&anns, "break_out"),
                            closure_value: has_flag(&anns, "closure_value"),
                        }
                    }
                    Arrow::Copy { .. } => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Copy);
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Init);
                        ExternalEvent::Copy {
                            from, to, is_partial,
                            into_closure: has_flag(&anns, "into_closure"),
                            closure_value: has_flag(&anns, "closure_value"),
                            into_ctor: str_field(&anns, "into_ctor").or_else(|| str_field(&dst_anns, "into_ctor")),
                            pointee: None,
                            id,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            of_const: str_field(&anns, "of_const"),
                        }
                    }
                    Arrow::Borrow { kind, .. } if to_fn && LoanKind::from_fact(kind).exclusive() => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: true });
                        let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                            column_local(&from.name()), &from.name()).0;
                        // The call template's freeze clause concerns the whole referent.
                        // A projected borrow restricts only that projected place.
                        // (A capture is no reborrow passed to a call: the closure
                        // holds it, and no call of the closure returns it.)
                        let is_reborrow = from.is_ref() && target == BorrowTarget::Referent && capture_of.is_none();
                        let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
                        let implicit = capture_implicit(&capture_of, named.as_deref(), &from, kind, false).unwrap_or_else(|| anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Implicit(imp) => Some(imp.clone()),
                            _ => None,
                        }).unwrap_or(crate::svg_generator::data::ImplicitRef::No));
                        let deep = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Deep(d) => Some((**d).clone()),
                            _ => None,
                        });
                        let result_keeps_borrow = has_flag(&anns, "result_keeps_borrow");
                        // A borrow that outlives the call (e.g., `iter_mut` / `deref_mut`
                        // feeding an iterator or returned ref) does NOT end when the call returns.
                        let released_later = body.model.arrows.iter().any(|a| matches!(a,
                            Arrow::Release { lender: Some(Lender::Column(l) | Lender::Deref(l)), row: rr, .. }
                            if *rr > row && l == &from_name));
                        let ends_at_call = !result_keeps_borrow && !released_later;
                        // (`mem::swap` / `replace` / `take`: what the call does
                        // to the borrowed place, as the walk found it.)
                        if let Some(effect) = anns.iter().find_map(|a| vd.row_layout.reference_arguments.get(&a.event).copied()
                            .filter(|e| !matches!(e, crate::facts::call_wording::ReferenceArgument::ByValue { .. }))
                            .map(|e| (e, vd.row_layout.mem_transfers.get(&a.event).cloned())))
                        {
                            reference_arguments.insert(id, effect);
                        }
                        if let Some(note) = anns.iter().find_map(|a| vd.row_layout.call_store_notes.get(&a.event)) {
                            call_store_notes.insert(id, note.clone());
                        }
                        ExternalEvent::PassByMutableReference {
                            manually_takes: has_flag(&anns, "manually_takes"),
                            terminal: None, from, to, is_reborrow, ends_at_call,
                            implicit, stored_in: Default::default(),
                            result_keeps_borrow,
                            break_alt: break_alt_of(&anns),
                            of_ref_var, deep, id,
                        }
                    }
                    Arrow::Borrow { lender, kind, .. } if to_fn => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: false });
                        let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                            column_local(&from.name()), &from.name()).0;
                        let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
                        let implicit = capture_implicit(&capture_of, named.as_deref(), &from, kind, true).unwrap_or_else(|| anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Implicit(imp) => Some(imp.clone()),
                            _ => None,
                        }).unwrap_or(crate::svg_generator::data::ImplicitRef::No));
                        let deep = anns.iter().flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Deep(d) => Some((**d).clone()),
                            _ => None,
                        });
                        ExternalEvent::PassByStaticReference {
                            from, to, implicit,
                            refcell_borrow_mut: has_flag(&anns, "refcell_borrow_mut"),
                            pointee_interior_mut: has_flag(&anns, "pointee_interior_mut"),
                            stored_in: Default::default(),
                            result_keeps_borrow: has_flag(&anns, "result_keeps_borrow"),
                            break_alt: break_alt_of(&anns),
                            still_borrowed_by: Vec::new(),
                            of_ref_var, deep, id,
                        }
                    }
                    Arrow::Borrow { kind, .. } if LoanKind::from_fact(kind).exclusive() => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: true });
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Borrow { mutable: true });
                        let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                            column_local(&from.name()), &from.name()).0;
                        let is_reborrow = from.is_ref() && matches!(target, BorrowTarget::Referent | BorrowTarget::Projected);
                        let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
                        let via = anns.iter().chain(&dst_anns).flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Via(v) => Some((**v).clone()),
                            _ => None,
                        });
                        ExternalEvent::MutableBorrow {
                            from, to, is_partial, is_reborrow,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            via, id, of_ref_var,
                        }
                    }
                    Arrow::Borrow { .. } => {
                        let anns = matching_anns(src_place.as_deref(), AnnKind::Lend { mutable: false });
                        let dst_anns = matching_anns(dst_place.as_deref(), AnnKind::Borrow { mutable: false });
                        let target = arrow_borrow_facts(body, &vd.state_table, arrow,
                            column_local(&from.name()), &from.name()).0;
                        let is_reborrow = from.is_ref() && matches!(target, BorrowTarget::Referent | BorrowTarget::Projected);
                        let of_ref_var = from.is_ref() && target == BorrowTarget::BindingSlot;
                        let via = anns.iter().chain(&dst_anns).flat_map(|a| &a.ingredients).find_map(|i| match i {
                            Ingredient::Via(v) => Some((**v).clone()),
                            _ => None,
                        });
                        ExternalEvent::StaticBorrow {
                            from, to, is_partial, is_reborrow,
                            break_alt: break_alt_of(&anns).or_else(|| break_alt_of(&dst_anns)),
                            via, id, of_ref_var,
                        }
                    }
                    Arrow::Release { lender, loan, .. } => {
                        let ends: Vec<_> = recs.iter().flat_map(|rec| &rec.ends).map(|&i| &body.model.ends[i]).collect();
                        loans.insert(id, ends.iter().map(|end| end.loan).collect());
                        // (G3: the path every end it draws is on, where the row
                        // doesn't show it.)
                        let words: BTreeSet<Option<String>> = ends.iter().map(|end|
                            (end.conditional || end.qualify_path).then(|| end_path_words(body, end, end.row)).flatten()).collect();
                        // (One arrow for ends on several arms of a row, `if c { r.f() }
                        // else { r.g() }`: each arm's path.)
                        let arms: Option<BTreeSet<(&crate::facts::draw_model::PathId, String)>> = ends.iter().map(|end| (end.conditional || end.qualify_path)
                            .then(|| end.path.as_ref().zip(end_arm_labels(body, end, end.row))).flatten()).collect();
                        match (words.len(), words.first(), arms) {
                            (1, Some(Some(words)), _) => { paths.insert(id, words.clone()); }
                            (n, _, Some(arms)) if n > 1 && arms.len() > 1 => {
                                let mut labels: Vec<String> = Vec::new();
                                for (_, label) in &arms { if !labels.contains(label) { labels.push(label.clone()); } }
                                let labels: Vec<_> = labels.iter().map(|l| crate::svg_generator::hover_messages::escape_tooltip_name(l)).collect();
                                if let Some((last, rest)) = labels.split_last().filter(|(_, rest)| !rest.is_empty()) {
                                    paths.insert(id, format!("On the {} and {last} paths", rest.join(", ")));
                                }
                            }
                            _ => {}
                        }
                        let loan_info = vd.state_table.loan(body.function, *loan);
                        // A loan of the reference column itself (its slot), not of
                        // what it points to: the model's `Lender::Column`.
                        let of_ref_var = to.is_ref() && loan_info.is_some_and(|info|
                            info.target_for(column_local(&to.name()), &to.name()) == BorrowTarget::BindingSlot);
                        if let Some(info) = loan_info {
                            // The model proves the end when every loan the arrow
                            // ends has this holder live and holding it there: by
                            // the facts' proof, or (D13 equivalent alternatives)
                            // as the loan's direct holder that holds nothing but
                            // the loans ending here, one per path (`q = &p` in
                            // each arm: on every path q's borrow of p ends).
                            let ended: BTreeSet<usize> = ends.iter().map(|end| end.loan).collect();
                            let direct = |loan: usize| vd.state_table.loan(body.function, loan).is_some_and(|i|
                                i.direct_holder.as_deref() == Some(from_name.as_str()) || i.direct_holders.iter().any(|h| h == &from_name));
                            let holds_only_ended = |h: &crate::facts::draw_model::EndHolder| {
                                let CellRef::Point(point) = h.before else { return false };
                                let col = RowPlanColumn { name: &h.place.name, local: Some(rustc_middle::mir::Local::from_usize(h.place.local)), locals: None, synthetic: None };
                                vd.state_table.row_plan_cell(body.function, col, point)
                                    .and_then(|obs| obs.cell.ok()).is_some_and(|c| !c.holds.is_empty() && c.holds.iter().all(|l| ended.contains(l)))
                            };
                            // (Contract answer 1: or a reference whose value can
                            // hold no other loan there, static data aside (D34):
                            // what it refers to is that loan's, statically.)
                            let holds_only_this = |h: &crate::facts::draw_model::EndHolder, loan: usize| {
                                let CellRef::Point(point) = h.before else { return false };
                                let col = RowPlanColumn { name: &h.place.name, local: Some(rustc_middle::mir::Local::from_usize(h.place.local)), locals: None, synthetic: None };
                                from.is_ref() && vd.state_table.row_plan_cell(body.function, col, point).and_then(|obs| obs.cell.ok())
                                    .is_some_and(|c| c.holds.iter().filter(|&&l| !vd.state_table.static_data(body.function, l)).eq([&loan]))
                            };
                            // (K10, lfG1: or a holder whose value can carry no
                            // other loan, by the facts' holders: a reference
                            // a call returns from this loan alone, `for s in &u`,
                            // `let r = &s[..]`. Issued on every path, so no path
                            // reaches the end without it; a field or a `mut`
                            // binding can be given another value the holders
                            // don't trace, `o.inner = mk(&t)`, so those keep the
                            // hedge.)
                            // (A whole variable bound without `mut`: nothing
                            // but its one initialization gives it a value.)
                            let fixed = !from_name.contains(['.', '[']) && from.extract_rap().is_some_and(|r| !r.is_mut());
                            // (And the end is the holder's own: its last read on
                            // this path is on the end's row, not a row above
                            // while another holder kept the loan, `let r = refs[0]`;
                            // no other holder ends it with it; and the lender is
                            // free after it, as the title says, with no other loan
                            // of it still live.)
                            let carries_only = |h: &crate::facts::draw_model::EndHolder, end: &crate::facts::draw_model::EndOccurrence| fixed
                                && h.last_use == Some(end.row) && !h.through_referent && !h.repointed_away && !h.reassigned_here
                                && end.holders.iter().all(|o| o.place.name == from_name || !o.live)
                                && end.remaining.as_ref().is_some_and(Vec::is_empty)
                                && vd.state_table.loan(body.function, end.loan).is_some_and(|i| i.issuance_path.is_empty())
                                && holder_loans(&vd.state_table, body.function, &from_name) == BTreeSet::from([end.loan])
                                // (The holder's borrow is of the lender as a whole, or
                                // of what it points to, "the data behind v", not a part
                                // the title would leave out: `Some(s)` of `match &opt`
                                // borrows the payload, `(opt as Some).0`.)
                                && body.model.arrow_records.iter().filter(|r| r.loan == Some(end.loan)
                                    && matches!(&r.arrow, Arrow::Borrow { holder, .. } if *holder == from_name))
                                    .all(|r| r.place_label.as_deref().is_none_or(|l| l.trim_start_matches('*') == to.name().as_str()));
                            // (K3, G5: never where the holder's one reference can
                            // refer to one of several lenders ending together,
                            // `possible_lenders`: each lender's end keeps the "If q
                            // holds …" hedge, the holder's dot says which can.)
                            let alternatives = ends.first().is_some_and(|e| !possible_lenders(body, &vd.state_table, &from_name, from.is_ref(), e.row, true).is_empty());
                            let definite = !alternatives && !ends.is_empty() && ends.iter().all(|end|
                                end.holders.iter().any(|h| h.place.name == from_name && h.live
                                    && (h.proven || direct(end.loan) && holds_only_ended(h) || holds_only_this(h, end.loan) || carries_only(h, end))));
                            // The legacy title adapter accepts one loan. For
                            // coalesced occurrences, use their common typed
                            // referent directly instead of dropping the proof.
                            let same_borrowed = ends.first().is_some_and(|first| first.borrowed.is_some()
                                && ends.iter().all(|end| end.borrowed == first.borrowed && end.kind == first.kind));
                            if info.runs && info.whole.contains(&to.name()) && (ends.len() == 1 || !definite) {
                                named_ends.insert(id, definite);
                            } else if let (true, None, Some(kind)) = (definite && (ends.len() == 1 || same_borrowed), &info.projected,
                                crate::svg_generator::hover_messages::loan_kind_word(info)) {
                                let column = styled_name_html(&to.name());
                                let place = if matches!(lender, Some(Lender::Deref(_)))
                                    || to.is_ref() && info.target_for(column_local(&to.name()), &to.name()) == BorrowTarget::Referent {
                                    format!("the data behind {column}")
                                } else if of_ref_var {
                                    format!("the reference slot {column}")
                                } else if info.part_of.contains(&to.name()) {
                                    format!("part of {column}")
                                } else if info.box_payload && info.whole.contains(&to.name()) {
                                    format!("the contents of {column}")
                                } else { column };
                                let plain = of_ref_var || crate::svg_generator::data::holds_copy_value(&to);
                                titles.insert(id, crate::svg_generator::hover_messages::proven_loan_end_title(&from.name(), kind, &place,
                                    if plain { "value" } else { "resource" }, info.issued_on.is_some() || !info.issuance_path.is_empty()));
                            } else if let Some(proj) = info.projected.as_ref().filter(|_| !alternatives) {
                                let kind = crate::svg_generator::hover_messages::loan_kind_word(info)
                                    .map_or(String::new(), |k| format!(" {k}"));
                                titles.insert(
                                    id,
                                    format!(
                                        "{}'s{kind} borrow of {} ends",
                                        styled_name_html(&from.name()),
                                        crate::svg_generator::hover_messages::projected_place_html(proj),
                                    ),
                                );
                            }
                        }
                        if body.loan_kinds.get(loan).is_some_and(|kind| kind.exclusive()) {
                            ExternalEvent::MutableDie {
                                from, to, slot: 0, id, static_lender: None, still_borrowed_by: Vec::new(), of_ref_var, exhaustion: Vec::new(),
                            }
                        } else {
                            ExternalEvent::StaticDie {
                                from, to, slot: 0, id, static_lender: None, still_borrowed_by: Vec::new(), of_ref_var, exhaustion: Vec::new(),
                            }
                        }
                    }
                };
                // A closure's unique capture (`&uniq`, rustc's kind for a
                // closure writing through a `&mut` it captures) isn't an
                // ordinary shared borrow.
                // Never leak MIR downcast syntax like `(opt as Some).0` into tooltips.
                let named = named.clone().filter(|l| !own_column(l) && !l.starts_with('(') && !l.contains(" as "));
                let named = named.or_else(|| to_place.is_some().then(|| ResourceAccessPoint_extract(&ev).0.name()));
                // M0: a part of a call's result (an element, a subslice, a
                // payload, a field) is never described as the whole result.
                let call_part = rec.and_then(|r| r.call_result.as_ref()).filter(|o| !o.projection.is_empty());
                let wrapped_in = recs.iter().find_map(|r| r.wrapped_in.clone());
                // M0: one of a branch's alternative values goes to the call.
                let alternative = to_fn && !staged && !unique && recs.iter().any(|r| r.alternative.is_some());
                // (COPY.R2: a reference copied out of a fixed array slot.)
                let array_copy = matches!(ev, ExternalEvent::Copy { .. }).then(|| recs.iter()
                    .find_map(|r| body.array_copies.get(&(r.at.clone()?, to_name.clone())))).flatten();
                if let Some(title) = array_copy {
                    titles.insert(id, title.clone());
                } else if let (Some(wrapper), ExternalEvent::Move { .. } | ExternalEvent::Copy { .. }, true, false, false) = (&wrapped_in, &ev, from_fn && to_fn && destination_part.is_none(), unique, staged) {
                    // M0: the result is put in a new value first; the call receives that.
                    let (_, to_ty) = ResourceAccessPoint_extract(&ev);
                    let article = if wrapper.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" };
                    let what = match wrapper.as_str() { "tuple" => "a tuple".to_owned(), "array" => "an array".to_owned(), "value" => "a new value".to_owned(),
                        w => format!("{article} {} value", styled_name_html(w)) };
                    let verb = if matches!(ev, ExternalEvent::Copy { .. }) { "copied" } else { "moved" };
                    titles.insert(id, format!("{} is {verb} into {what}, which is passed to {}",
                        result_of("The value"), styled_name_html(&to_ty.name())));
                } else if let (true, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. }) = (alternative, &ev) {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let src = styled_name_html(&named.clone().unwrap_or_else(|| from_ty.name()));
                    let verb = if matches!(ev, ExternalEvent::Copy { .. }) { "copied" } else { "moved" };
                    titles.insert(id, format!("On the path where it is the branch's value, {src} is {verb} into it, and that value is passed to {}",
                        styled_name_html(&to_ty.name())));
                } else if let (true, true, ExternalEvent::Copy { .. }) = (named.is_none() && !from_fn
                    && recs.iter().any(|r| r.projected && r.place_label.as_deref().is_some_and(|l| l != from_name)), to_fn, &ev) {
                    // M0: a copied part of a column with no source form (`(opt
                    // as Some).0` read through a guard's reference) passed to a
                    // call. (A partial move already says so.)
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    titles.insert(id, format!("Copy of part of {} to {}", styled_name_html(&from_ty.name()), styled_name_html(&to_ty.name())));
                } else if let Some(origin) = call_part.filter(|_| !unique && !staged) {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let call = written.as_ref().map_or_else(|| format!("{}()", styled_name_html(&from_ty.name())),
                        |w| styled_name_html(crate::facts::draw_model::operator_written(w).unwrap_or(w)));
                    let to = styled_name_html(&to_place.clone().unwrap_or_else(|| to_ty.name()));
                    let what = if matches!(ev, ExternalEvent::Copy { .. }) { "Copy" } else { "Move" };
                    let title = match (&origin.part, origin.borrow) {
                        (Some(part), Some(kind)) => format!("{to} receives a {} reference to {}",
                            if kind == "mut" { "mutable" } else { "shared" }, part.replace("{call}", &call)),
                        (Some(part), None) if part.ends_with("points to") && what == "Copy" =>
                            format!("{to} receives a copy of {}", part.replace("{call}", &call)),
                        (Some(part), None) => format!("{what} of {} to {to}", part.replace("{call}", &call)),
                        (None, Some(_)) if origin.projection.first() == Some(&crate::facts::draw_model::ResultProjection::Deref) =>
                            format!("{to} receives a reference into what the value returned by {call} points to"),
                        (None, Some(_)) => format!("{to} receives a reference to part of the value returned by {call}"),
                        (None, None) => format!("{what} of part of the value returned by {call} to {to}"),
                    };
                    titles.insert(id, title);
                } else if unique && staged {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let src = named.unwrap_or_else(|| from_ty.name());
                    let dst = to_place.clone().unwrap_or_else(|| to_ty.name());
                    titles.insert(id, format!(
                        "This branch's value uniquely captures {}; it is stored in {} after the branches join",
                        styled_name_html(&src), styled_name_html(&dst)
                    ));
                } else if unique {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    titles.insert(id, crate::svg_generator::hover_messages::unique_closure_capture(from_ty, to_ty));
                } else if let (Some(sb), ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. } | ExternalEvent::Move { .. } | ExternalEvent::Copy { .. })
                    = (staged_binding.filter(|_| !unique && !(matches!(arrow, Arrow::Borrow { .. }) && via.is_some())), &ev) {
                    // S2: this store gives the initializer its value; the
                    // binding gets it only where its `let` finishes.
                    use crate::facts::draw_model::LetInit;
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let src_name = named.unwrap_or_else(|| from_ty.name());
                    let dst_name = to_place.clone().unwrap_or_else(|| to_ty.name());
                    let src = styled_name_html(&src_name);
                    let value = match sb.init {
                        LetInit::Branch => "this branch's value",
                        LetInit::Block => "the block's value",
                        LetInit::Loop => "the loop's value",
                        LetInit::Expr => "the initializer's value",
                    };
                    let when = crate::svg_generator::hover_messages::staged_binding_when(&dst_name, staged_pattern(body, sb), sb.init);
                    // (From a binding into another of the same name, `Some(n) =>
                    // n` into `let n`: each told apart by where it is declared.)
                    let source_local = recs.first().and_then(|r| r.source_place.as_ref()).filter(|p| p.projection.is_empty()).map(|p| p.local);
                    let (src, when) = match source_local.filter(|_| crate::expr_visitor_utils::display_text(&src_name) == crate::expr_visitor_utils::display_text(&dst_name)) {
                        Some(local) => {
                            let other = told_apart(body, &dst_name, None, &BTreeSet::from([local]));
                            (told_apart(body, &src_name, Some(local), &BTreeSet::new()), when.replacen(&styled_name_html(&dst_name), &other, 1))
                        }
                        None => (src, when),
                    };
                    let mut chars = value.chars();
                    let value_cap = chars.next().map(|c| c.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default();
                    // (A `break` value: on the path that leaves through it.)
                    let cond = match (sb.init, body.exits.get(&row).map(Vec::as_slice)) {
                        (LetInit::Block, Some([exit @ Exit::BreakBlock])) | (LetInit::Loop, Some([exit @ Exit::BreakLoop])) => Some(exit.condition(row)),
                        _ => None,
                    };
                    let title = match &ev {
                        ExternalEvent::MutableBorrow { .. } => format!("{value_cap} mutably borrows {src}; {when}"),
                        ExternalEvent::StaticBorrow { .. } => format!("{value_cap} immutably borrows {src}; {when}"),
                        _ if from_fn => format!("The result of the call to {src} is {value}; {when}"),
                        ExternalEvent::Copy { .. } => format!("{src} is copied into {value}; {when}"),
                        _ => format!("{src} is moved into {value}; {when}"),
                    };
                    let title = match cond {
                        Some(cond) => format!("{cond}, {}", title[..1].to_ascii_lowercase() + &title[1..]),
                        None => title,
                    };
                    // (A transfer whose own title says more than its two
                    // ends, a signature's lifetime tie, a payload, keeps it
                    // and says when the binding gets the value; a call's
                    // result is the staged value itself.)
                    let full = crate::svg_generator::hover_messages::arrow_full_title(&ev, &from_ty, &to_ty, false, None);
                    let plain = format!("{} from {} to {}", crate::svg_generator::hover_messages::arrow_title(&ev),
                        styled_name_html(&from_ty.name()), styled_name_html(&to_ty.name()));
                    let title = if full != plain && !(from_fn && !matches!(arrow, Arrow::Borrow { .. })) {
                        format!("{full}. {}", crate::svg_generator::hover_messages::staged_binding_gets(&to_place.clone().unwrap_or_else(|| to_ty.name()), staged_pattern(body, sb), sb.init))
                    } else { title };
                    titles.insert(id, title);
                } else if staged && matches!(&ev, ExternalEvent::StaticBorrow { .. } | ExternalEvent::MutableBorrow { .. } | ExternalEvent::Move { .. } | ExternalEvent::Copy { .. }) {
                    // D1: this arm writes into a staging value; the visible
                    // destination receives the selected value only at the common
                    // MIR assignment after the branches join.
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let src = named.unwrap_or_else(|| from_ty.name());
                    let dst = to_place.clone().unwrap_or_else(|| to_ty.name());
                    let src_html = styled_name_html(&src);
                    let dst_html = styled_name_html(&dst);
                    let what = if to_ty.extract_rap().is_some_and(|r| r.is_ref()) { "reference" } else { "value" };
                    let title = match &ev {
                        ExternalEvent::MutableBorrow { .. } =>
                            format!("This branch's {what} mutably borrows {src_html}; it is stored in {dst_html} after the branches join"),
                        ExternalEvent::StaticBorrow { .. } =>
                            format!("This branch's {what} immutably borrows {src_html}; it is stored in {dst_html} after the branches join"),
                        ExternalEvent::Move { .. } | ExternalEvent::Copy { .. } if from_ty.extract_rap().is_some_and(|r| r.is_fn()) =>
                            format!("The call to {src_html} supplies the branch result. The assignment to {dst_html} takes place after the branches join."),
                        ExternalEvent::Move { .. } =>
                            format!("{src_html} is moved into the branch result. The assignment to {dst_html} takes place after the branches join."),
                        ExternalEvent::Copy { .. } =>
                            format!("{src_html} is copied into the branch result. The assignment to {dst_html} takes place after the branches join."),
                        _ => unreachable!(),
                    };
                    titles.insert(id, title);
                } else if let Some(origin) = rec.and_then(|r| r.call_result.as_ref())
                    .filter(|o| !o.projection.is_empty() || o.borrow.is_some()) {
                    let (_, to_ty) = ResourceAccessPoint_extract(&ev);
                    let to_name = if matches!(to_ty, ResourceTy::Caller) { "the caller".to_owned() } else { to_ty.name() };
                    // One drawn arrow may stand for several MIR transfers.
                    // Do not choose one projection as their definite source.
                    let alternatives: BTreeSet<_> = recs.iter().filter_map(|r| r.call_result.as_ref().map(|o|
                        crate::svg_generator::hover_messages::projected_call_result(
                            o, &body.model.written_calls.get(&o.at).cloned().unwrap_or_else(|| format!("{}()", r.from_call.as_deref().unwrap_or(&from_name))), &to_name,
                            r.copy_value.unwrap_or(copied || matches!(arrow, Arrow::Copy { .. })),
                        ))).collect();
                    let title = if alternatives.len() > 1 {
                        format!("Depending on the transfer, one of the following applies: {}", alternatives.into_iter().collect::<Vec<_>>().join("; or: "))
                    } else {
                        crate::svg_generator::hover_messages::projected_call_result(
                            origin, &body.model.written_calls.get(&origin.at).cloned().unwrap_or_else(|| format!("{}()", result_call.as_deref().unwrap_or(&from_name))), &to_name, copied || matches!(arrow, Arrow::Copy { .. }),
                        )
                    };
                    titles.insert(id, title);
                } else if matches!(arrow, Arrow::Return { .. }) && from_fn && rec.is_some_and(|r| !r.provenance_known) {
                    let kind = match body.model.return_type.reference.or_else(|| rec.and_then(|r| r.value_type).and_then(|t| t.reference)) {
                        Some(LoanKind::Mutable) => "mutable reference",
                        Some(LoanKind::Shared) => "shared reference",
                        _ => "reference",
                    };
                    titles.insert(id, format!("The caller receives a {kind} derived from {}; the data it points to is not copied. The reference remains subject to the call's lifetime constraints; its referent is not established here",
                        written.as_ref().map_or_else(|| format!("{}()'s result", styled_name_html(&from_name)), |w| crate::facts::draw_model::result_words(w, &|n: &str| styled_name_html(n)))));
                } else if return_reborrow || matches!(arrow, Arrow::Return { .. }) && body.model.return_is_ref {
                    let (from_ty, _) = ResourceAccessPoint_extract(&ev);
                    let kind = if rec.is_some_and(|r| r.transfer_kind() == TransferKind::Borrow(LoanKind::Mutable)) { "a mutable reference" } else { "a reference" };
                    let target = styled_name_html(&named.clone().unwrap_or_else(|| from_ty.name()));
                    let through = styled_name_html(&from_ty.name());
                    let title = if !return_reborrow {
                        format!("The reference from {through} is returned to the caller; the data it points to is not copied")
                    } else { match &via {
                        Some(v) => format!("{kind} into {target} (from {}), reborrowed through {through}, is returned to the caller; the data it points to is not copied", styled_name_html(v)),
                        None => format!("{kind} to {target}, reborrowed through {through}, is returned to the caller; the data it points to is not copied"),
                    }
                    };
                    let title = if body.model.return_is_ref {
                        format!("{title}. The caller receives a reference, so the borrow continues.")
                    } else { title };
                    titles.insert(id, title);
                } else if let (Arrow::Borrow { .. }, Some(v)) = (arrow, &via) {
                    let (from_ty, to_ty) = ResourceAccessPoint_extract(&ev);
                    let what = match &ev {
                        ExternalEvent::MutableBorrow { .. } | ExternalEvent::PassByMutableReference { .. } => "Mutable borrow",
                        _ => "Immutable borrow",
                    };
                    let source = styled_name_html(&named.clone().unwrap_or_else(|| from_ty.name()));
                    let to_name = to_place.clone().unwrap_or_else(|| to_ty.name());
                    let tied = rec.map(|r| r.tied_lenders.as_slice()).filter(|t| t.len() > 1).zip(tied_targets.as_ref());
                    let title = if let Some((tied, can)) = tied {
                        // (G5: one of several lenders the result is tied to by
                        // the signature alone: what it can refer to, never
                        // which one it does.)
                        let holder = styled_name_html(&to_name);
                        let lenders: Vec<Option<String>> = tied.iter().map(|l| Some(styled_name_html(l))).collect();
                        let all = if tied.len() == 2 { "both" } else { "all of them" };
                        format!("{what} from {source} to {holder}: {holder} can refer to {can}. {}'s signature ties the reference it returns to {}, so {all} stay borrowed while {holder} is in use",
                            styled_name_html(v), crate::svg_generator::hover_messages::place_list(&lenders, "and"))
                    } else if rec.is_some_and(|r| !r.provenance_known) {
                        let kind = if matches!(arrow, Arrow::Borrow { kind: "mut", .. }) { "mutable" } else { "shared" };
                        format!("The {kind} borrow of {} stays live while {} is in use because of {}'s lifetime constraint; the result's referent, if any, is not established here",
                            source, styled_name_html(&to_name), styled_name_html(v))
                    } else {
                        format!("{what} from {source} to {} (via {})", styled_name_html(&to_name), styled_name_html(v))
                    };
                    titles.insert(id, title);
                } else if let (true, Some(part)) = (from_fn, destination_part.as_ref()) {
                    // T2: the part of its destination a call result goes to
                    // (`IpAddr::V6(String::from(..))`, `Cons(1, Box::new(..))`).
                    let how = if matches!(&ev, ExternalEvent::Copy { .. }) { "copied" } else { "moved" };
                    titles.insert(id, format!("{} is {how} into {}", result_of("The value"), styled_name_html(part)));
                } else if let (true, Some(call)) = (matches!(&ev, ExternalEvent::Move { .. } | ExternalEvent::Copy { .. }),
                    receiver_call(body, rec, &from_name)) {
                    // D17: a value moved in as a method call's receiver goes to
                    // that call as written, `shoes.into_iter()`, not to a bare
                    // method name.
                    let what = if matches!(&ev, ExternalEvent::Copy { .. }) { "Copy" } else { "Move" };
                    titles.insert(id, format!("{what} from {} to {}", styled_name_html(&from_name), styled_name_html(&call)));
                } else if let Some(place) = named {
                    let what = match &ev {
                        ExternalEvent::Copy { .. } => "Copy",
                        ExternalEvent::Move { .. } => "Move",
                        ExternalEvent::MutableBorrow { .. } | ExternalEvent::PassByMutableReference { .. } => "Mutable borrow",
                        _ => "Immutable borrow",
                    };
                    let (_, to_ty) = ResourceAccessPoint_extract(&ev);
                    let to_name = if matches!(to_ty, ResourceTy::Caller) { "the caller".to_owned() } else { to_place.clone().unwrap_or_else(|| to_ty.name()) };
                    titles.insert(id, format!("{what} from {} to {}", styled_name_html(&place), styled_name_html(&to_name)));
                }
                // K2 (lfG1, D23): a reference stored through another one, `*r =
                // &t` with `r = &mut x`: the borrower is the place that keeps
                // it (x, by the model's reference contents of r), never `*r`.
                if let (Arrow::Borrow { holder, lender, kind, row: at_row }, false) = (arrow, from_fn) {
                    // (The borrowed place as the arrow's record writes it,
                    // `**d`, else its lender.)
                    let src = rec.and_then(|r| r.place_label.clone()).filter(|l| !l.starts_with('(') && !l.contains(" as ")).unwrap_or_else(|| lender.clone());
                    if let Some((base, targets)) = deref_store_targets(body, holder, *at_row) {
                        let owned: Vec<crate::facts::draw_model::ReferenceTarget> = targets.into_iter().cloned().collect();
                        let keepers: Vec<String> = titles::reference_target_labels(&owned).into_iter().collect();
                        let k = if LoanKind::from_fact(kind).exclusive() { "Mutable" } else { "Immutable" };
                        titles.insert(id, format!("{k} borrow from {} to {} (stored through {})", styled_name_html(&src), keepers.join(" or "), styled_name_html(&base)));
                    }
                }
                // (D36: `x = y;` of a shared reference reads as the copy it
                // is, where MIR reborrows `*y` at a coercion site.)
                // (An arm's value is staged: it is copied into the branch
                // result, as D1 says of a copy there.)
                if let (Arrow::Borrow { kind: "shared", holder, .. }, Some((y, y_local, x_local))) = (arrow, rec.and_then(|r| r.copied_reference.as_ref())) {
                    titles.insert(id, if staged {
                        format!("{} is copied into the branch result. The assignment to {} takes place after the branches join.", styled_name_html(y), styled_name_html(holder))
                    } else { copied_reference_text(body, y, *y_local, holder, *x_local, row) });
                }
                if let (Some(construct), Arrow::Move { .. } | Arrow::Copy { .. }, false) = (&into_construct, arrow, titles.contains_key(&id)) {
                    let what = if matches!(arrow, Arrow::Copy { .. }) || copied { "Copy" } else { "Move" };
                    titles.insert(id, format!("{what} from {} into {}", styled_name_html(&from_name), with_code_spans(construct)));
                }
                // (S2: a borrow tied through a signature keeps its title and
                // says when the binding gets the value.)
                if let (Some(sb), Arrow::Borrow { .. }, Some(_)) = (staged_binding, arrow, &via) {
                    let (_, to_ty) = ResourceAccessPoint_extract(&ev);
                    let dst = to_place.clone().unwrap_or_else(|| to_ty.name());
                    if let Some(title) = titles.get_mut(&id) {
                        title.push_str(&format!(". {}", crate::svg_generator::hover_messages::staged_binding_gets(&dst, staged_pattern(body, sb), sb.init)));
                    }
                }
                if matches!(arrow, Arrow::Return { .. }) {
                    let (from, _) = ResourceAccessPoint_extract(&ev);
                    let mut clauses = Vec::new();
                    for transfer in body.model.transfers.iter().filter(|t| t.returned && t.column == from.name()) {
                        if !recs.iter().any(|r| r.at.as_deref() == Some(format!("{:?}", transfer.at).as_str())) { continue; }
                        let Some(boundary) = body.model.place_at(&transfer.column, Some(transfer.local)).and_then(|p|
                            p.boundaries.iter().find(|b| b.at == Some(transfer.at))) else { continue; };
                        let text = transfer_title(body, transfer, &boundary.leg, None);
                        if !clauses.contains(&text) { clauses.push(text); }
                    }
                    if !clauses.is_empty() {
                        // (A returned reference keeps the caller's loan: keep
                        // ast-retref's continuation clause with the exact source.)
                        let more = if body.model.return_is_ref { ". The caller receives a reference, so the borrow continues." } else { "" };
                        titles.insert(id, format!("{}{more}", clauses.join("; ")));
                    } else if let Some(title) = titles.get(&id).cloned() {
                        let paths: BTreeSet<_> = body.model.return_paths.iter().filter(|path|
                            recs.iter().any(|r| r.at.as_deref() == Some(format!("{:?}", path.at).as_str())))
                            .map(|path| path.leg.as_str()).collect();
                        if paths.iter().any(|leg| !leg.is_empty()) {
                            titles.insert(id, paths.into_iter().map(|leg| on_path(body, leg, title.clone())).collect::<Vec<_>>().join("; "));
                        }
                    }
                }
                if contract::enabled() && !call_to_call {
                    let (f, t) = ResourceAccessPoint_extract(&ev);
                    let line = rv_attrs::line_of(r, &vd.panel_lines).unwrap_or(row);
                    contract::arrow(body, arrow, rec, &f.name(), &t.name(), line, copied, &vd.state_table);
                    if staged_row.is_some() { for id in recs.iter().filter_map(|r| r.effect.as_ref()) { contract::drawn_line(id, line); } }
                    drawn.insert(arrow.clone());
                }
                // G3: a transfer on one outcome of a boolean test (an
                // or-pattern's alternative) says which.
                if matches!(arrow, Arrow::Move { .. } | Arrow::Copy { .. }) && !paths.contains_key(&id) {
                    let conditions: BTreeSet<_> = recs.iter().map(|r| r.condition.clone()).collect();
                    if let (1, Some(Some((place, value)))) = (conditions.len(), conditions.first()) {
                        paths.insert(id, format!("When {} is {value}", styled_name_html(place)));
                    }
                }
                // D42: a call's result held by a temporary says so, as the
                // temporary's own dot does, and how it gets there (ARROW.R1).
                if let Some((_, call)) = synth.iter().find(|(a, _)| a == arrow) {
                    let how = if copied || matches!(arrow, Arrow::Copy { .. }) { "copied" } else { "moved" };
                    titles.insert(id, format!("The value {} returns is {how} into {}, which holds it", styled_name_html(call), styled_name_html(&to_name)));
                }
                if loop_iterator.is_some() {
                    let how = if copied || matches!(arrow, Arrow::Copy { .. }) { "Copy" } else { "Move" };
                    titles.insert(id, format!("{how} from {} into {}, {}", styled_name_html(&from_name), styled_name_html(&to_name), crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER));
                }
                if let Some((_, parent)) = part_arrows.iter().find(|(a, _)| a == arrow) {
                    let how = if matches!(arrow, Arrow::Copy { .. }) { "Copy" } else { "Move" };
                    titles.insert(id, format!("{how} from {} to {}, as part of {}", styled_name_html(&from_name), styled_name_html(&to_name), styled_name_html(parent)));
                }
                if let Some(f) = &callable {
                    let receiver = if is_caller(&to_name) { "The caller".to_owned() } else { styled_name_html(&to_name) };
                    titles.insert(id, format!("{receiver} receives the value returned by {}", styled_name_html(f)));
                }
                // (A closure moved into its own call, `f()` of an `FnOnce`.)
                // (Not a call's result into a column of the same name, `let
                // len = v.len()` or `let eq = r == &b`: the source is the call,
                // by the record, not the column.)
                if matches!(arrow, Arrow::Move { .. }) && !rec.is_some_and(|r| r.from_call.is_some()) && column(&from_name).is_some()
                    && shown(&from_name).is_some_and(|n| n == callee(&to_name)) {
                    let n = styled_name_html(&from_name);
                    titles.insert(id, format!("{n} is called here. The call takes {n} by value: {n} is moved into the call and can't be used after it"));
                }
                // (A `?`'s success value: as its destination's transport says it.)
                if try_call.is_some() {
                    if let Some(t) = body.model.transfers.iter().find(|t| t.column == to_name && t.row == row && recs.iter().any(|r| r.at.as_deref() == Some(&format!("{:?}", t.at)))) {
                        titles.insert(id, transfer_title(body, t, &t.leg, None));
                    }
                }
                let ats: BTreeSet<String> = recs.iter().filter_map(|r| r.at.clone()).collect();
                moved_into_call.extend(moved.iter().cloned());
                if call_to_call {
                    let consumers: BTreeSet<String> = recs.iter().filter_map(|r| r.consumer.clone()).collect();
                    // (Its title as the renderer would give the arrow: the
                    // model's, else the event's own.)
                    let title = titles.remove(&id).unwrap_or_else(|| match ResourceAccessPoint_extract(&ev) {
                        (ResourceTy::Value(ResourceAccessPoint::Function(f)), ResourceTy::Value(ResourceAccessPoint::Function(t))) =>
                            rec.and_then(|r| r.producer_at()).and_then(|at| typed_handoff(body, at, &f, &t))
                                .unwrap_or_else(|| super::call_into_call_title(&f, &t)),
                        (f, t) => crate::svg_generator::hover_messages::arrow_full_title(&ev, &f, &t, false, None),
                    });
                    folded.push((ats, consumers, title, arrow.clone(), rv_attrs::external_event_name(&ev)));
                    for map in [&mut identities, &mut paths] { map.remove(&id); }
                    call_titles.remove(&id);
                    loans.remove(&id);
                    named_ends.remove(&id);
                    ends.retain(|(i, _), _| *i != id);
                    end_ys.retain(|(i, _), _| *i != id);
                    continue;
                }
                transfers.insert(id, indices.iter().map(|&i| (body.function.body.index, components[i])).collect());
                if from_fn {
                    // (D58.1: and the call whose result it carries, by MIR
                    // location, where the record's own is elsewhere.)
                    let calls: BTreeSet<String> = ats.iter().cloned().chain(recs.iter().filter_map(|r| r.producer_at().map(str::to_owned))).collect();
                    logos.push((body.function.body.index, row, id, calls));
                    from_call.push((id, ats));
                } else if to_fn {
                    let into: BTreeSet<String> = recs.iter().filter_map(|r| r.consumer.clone()).collect();
                    // (D46.4: a capture's logo is the call its closure goes to.)
                    let call: BTreeSet<String> = into.iter().cloned().chain(recs.iter().filter_map(|r| r.capture_call.clone())).collect();
                    logos.push((body.function.body.index, row, id, call));
                    call_inputs.push((row, into.clone(), from_name.clone()));
                    into_call.push((id, into));
                }
                out.push((r, ev));
            }
        }
        if std::env::var_os("RV3_ARROWS_DUMP").is_some() {
            for (arrow, why) in &skipped { eprintln!("RV3_ARROW_SKIP fn {} {:?} {why}", body.fn_line, arrow); }
        }
        // (tr2, D25: two results of one callee passed into one call on one
        // row, `take_each(String::new(), String::new())`, are distinct
        // effects: each is told apart by its call's place in evaluation
        // order, which is the order they are written, never merged by text.)
        {
            let mut groups: BTreeMap<(String, BTreeSet<String>), Vec<usize>> = BTreeMap::new();
            for (i, (_, consumers, title, _, _)) in folded.iter().enumerate() { groups.entry((title.clone(), consumers.clone())).or_default().push(i); }
            const ORDINALS: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
            for (_, mut members) in groups.into_iter().filter(|(_, m)| m.len() > 1) {
                let key = |i: &usize| folded[*i].0.iter().filter_map(|at| at.strip_prefix("bb")).filter_map(|t| {
                    let (b, rest) = t.split_once('[')?; Some((b.parse::<usize>().ok()?, rest.trim_end_matches(']').parse::<usize>().ok()?)) }).min();
                // (Distinct producing calls only: no MIR location shared.)
                let distinct = members.iter().enumerate().all(|(k, i)| members[k + 1..].iter().all(|j| folded[*i].0.is_disjoint(&folded[*j].0)));
                if !distinct || members.iter().any(|i| key(i).is_none()) { continue; }
                members.sort_by_key(key);
                let n = members.len();
                for (k, &i) in members.iter().enumerate() {
                    let Some(ordinal) = ORDINALS.get(k) else { break };
                    let title = &folded[i].2;
                    if let Some((noun, rest)) = title.strip_prefix("The ").and_then(|t| t.split_once(" returned by ")) {
                        if let Some((callee, tail)) = rest.split_once(" is passed to ") {
                            folded[i].2 = format!("The {noun} returned by the {ordinal} of the {n} calls to {callee} here is passed to {tail}");
                        }
                    }
                }
            }
        }
        // D43: each folded transfer is stated by the call its value went
        // into: the logo on that call's arrow into a column, else its icon
        // beside a column it borrows; or, when that call's own result went
        // into another call, by that call's, along the chain (by MIR
        // location: a record's `at` is its producing call's, its
        // `consumer` the receiving call's).
        // (D46: only a call mark on the transfer's own row; one on another
        // row, the chain's last call `.unwrap()` a line below, would tell
        // it on the wrong row: that statement gets D46's home on its row.)
        let row_of = |id: usize| logos.iter().find(|(_, _, i, _)| *i == id).map(|(_, row, _, _)| *row);
        for (ats, consumers, title, arrow, event) in &folded {
            let mut at = consumers.clone();
            let mut homed = false;
            for _ in 0..8 {
                if let Some((id, _)) = from_call.iter().find(|(_, ats)| !ats.is_disjoint(&at))
                    .or_else(|| into_call.iter().find(|(_, into)| !into.is_disjoint(&at))) {
                    if row_of(*id) == Some(arrow_row(arrow)) {
                        let notes = logo_notes.entry(*id).or_default();
                        if !notes.contains(title) { notes.push(title.clone()); }
                        homed = true;
                    }
                    break;
                }
                let Some((_, next, _, _, _)) = folded.iter().find(|(ats, _, _, _, _)| !ats.is_disjoint(&at)) else { break };
                if next.is_empty() || *next == at { break; }
                at = next.clone();
            }
            if !homed {
                let row = arrow_row(arrow);
                let columns = call_inputs.iter().filter(|(r, into, _)| *r == row && !into.is_disjoint(ats)).map(|(_, _, c)| c.clone()).collect();
                unhomed.push(UnhomedResult { body: body.function.body.index, row, title: title.clone(), arrow: arrow.clone(),
                    producers: ats.clone(), receivers: consumers.clone(), columns, event });
            }
        }
        handoffs.extend(folded.iter().map(|(ats, consumers, _, _, _)| (body.function.body.index, ats.clone(), consumers.clone())));
        if contract::enabled() { census.push((body.function.body.index, drawn, skipped)); }
    }
    super::set_given_call_titles(call_titles);
    super::set_given_reference_arguments(reference_arguments);
    super::set_given_call_store_notes(call_store_notes);
    if std::env::var_os("RV3_ARROW_ENDPOINTS").is_some() {
        for u in &unbound { eprintln!("RV3_UNBOUND_ENDPOINT\t{u}"); }
    }
    let free_hash = next_hash + made.len() as u64;
    let fn_hashes = fns.iter().map(|(name, f)| (name.clone(), *f.hash())).chain(made).collect();
    ModelArrows { events: out, ends, titles, transfers, loans, named_ends, end_ys, identities, paths, logos, logo_notes, unhomed, handoffs, fn_hashes, free_hash, census }
}

/// RV3_CONTRACT: the transfer and drop censuses of each body, once every
/// statement has its home (D46): a receipt, a drop or a call's result
/// stated away from its own mark is checked where it went.
fn run_censuses(bodies: &[SingleBody], vd: &VisualizationData, census: &[(rustc_hir::def_id::DefIndex, BTreeSet<Arrow>, BTreeMap<Arrow, &'static str>)],
    result_homes: &BTreeMap<(rustc_hir::def_id::DefIndex, Arrow), contract::Home>) {
    // (Source rows as the code panel numbers them, as marks are.)
    let panel = |line: usize| vd.row_lines.iter().position(|l| *l == Some(line)).and_then(|r| vd.panel_lines.get(r).copied().flatten());
    let columns = BodyColumns::from_registration(vd);
    for (index, drawn, skipped) in census {
        let Some(body) = bodies.iter().find(|b| b.function.body.index == *index) else { continue };
        // (fx9: a variable with a model place and no column, which is what
        // `// rustviz: skip` leaves: its transfers have no mark to state them.)
        let undrawn = |n: &str| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_')
            && body.model.places.get(n).is_some_and(|p| !p.locals.iter().any(|l| body.try_payloads.contains_key(l))) && columns.column_in_body(body.function.body, n).is_none();
        let homes: BTreeMap<&Arrow, &contract::Home> = result_homes.iter().filter(|((b, _), _)| b == index).map(|((_, a), h)| (a, h)).collect();
        contract::transfers(body, &vd.state_table, drawn, skipped, &panel, &undrawn, &homes);
        contract::body_census(body, &vd.state_table, &panel);
    }
}

/// D17: the call as written (`shoes.into_iter()`) that a transfer's record
/// moves `from` into as its receiver: the call's written callee is a method
/// of `from` itself.
fn receiver_call(body: &SingleBody, rec: Option<&crate::facts::draw_model::ArrowRecord>, from: &str) -> Option<String> {
    let rec = rec?;
    let Arrow::Move { to, .. } = &rec.arrow else { return None };
    if rec.projected { return None; }
    // (The move is the operand of its block's call: the record's location
    // is in that block, `bb1[0]`, the call its terminator.)
    let block = format!("{}[", rec.at.as_ref()?.split('[').next()?);
    let written = body.model.written_calls.iter().find(|(at, _)| at.starts_with(&block)).map(|(_, w)| w)?;
    let method = written.strip_prefix(from)?.strip_prefix('.')?;
    (method == to.trim_end_matches("()").rsplit("::").next()? && method.chars().all(|c| c.is_alphanumeric() || c == '_'))
        .then(|| format!("{written}()"))
}

/// A MIR place label as the student writes it: a field reached through a
/// reference, `(*self).n`, is `self.n` (auto-deref). A label with a
/// downcast, `(opt as Some).0`, or an unknown index, `arr[_]`, has no
/// source form; a pointee keeps its label (`*slots[_]` is not part of
/// `slots`).
fn source_place_label(label: &str) -> Option<String> {
    if label.contains("[_]") { return label.starts_with('*').then(|| label.to_owned()); }
    let Some(rest) = label.strip_prefix("(*") else { return (!label.starts_with('(')).then(|| label.to_owned()) };
    let (base, path) = rest.split_once(')')?;
    (!base.is_empty() && base.chars().all(|c| c.is_alphanumeric() || c == '_') && path.starts_with('.') && !path.contains(['(', ' ']))
        .then(|| format!("{base}{path}"))
}

/// lfE: a label with each field reached through a reference written as
/// the student writes it: MIR's `(*self).n` is `self.n` (auto-deref is
/// invisible in the source), also inside a phrase ("a shared reference to
/// `self.n`"). A whole dereference, `(*y)`, keeps its form.
fn auto_deref_written(label: &str) -> String {
    let mut out = label.to_owned();
    let mut from = 0;
    while let Some(start) = out[from..].find("(*").map(|i| from + i) {
        from = start + 2;
        let Some(len) = out[from..].find(')') else { break };
        let base = out[from..from + len].to_owned();
        if base.is_empty() || !base.chars().all(|c| c.is_alphanumeric() || c == '_') || !out[from + len + 1..].starts_with('.') { continue; }
        out.replace_range(start..from + len + 1, &base);
        from = start;
    }
    out
}

/// One drawn arrow can coalesce alternatives (`A(x) | B(x)`) or several
/// transfers. Name the payload only when all occurrences agree; otherwise
/// keep the true generic partial-transfer clause.
fn payload_source(body: &SingleBody, arrow: &Arrow) -> Option<String> {
    let labels: BTreeSet<String> = body.model.arrow_records.iter().filter(|r| &r.arrow == arrow)
        .map(|r| r.payload_label.clone()).collect::<Option<_>>()?;
    let labels: Vec<_> = labels.into_iter().collect();
    match labels.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// D13 presentation of protocol tags established at MIR call occurrences.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Protocol { ForLoop, Call, Try, Index, Deref }

/// The places of a facts' holder union (`a|b|c`) that hold one of `loans`.
/// A place the facts record as holding another loan, and none of these, holds
/// something else: an older reference to the same lender, `item` when
/// `again.0 = &n` runs (the union names it because its lifetime is the
/// same), or a reference to another named holder, `again` for `&mut maker`.
/// A place they record nothing for stays, and so does the owner a listed
/// holder points into, `refs` for `*e2 = &a1`: say less only where the facts
/// say so.
pub(super) fn current_holders(table: &StateTable, function: FunctionStart, holder: &str, loans: &BTreeSet<usize>) -> Vec<String> {
    let all: Vec<&str> = holder.split('|').collect();
    let lenders: BTreeSet<&str> = loans.iter().filter_map(|&l| table.loan(function, l)).map(|i| i.lender.as_str())
        .chain(all.iter().copied()).collect();
    let holds = |info: &crate::facts::LoanInfo, h: &str| info.direct_holders.iter().chain(&info.via_call).any(|d| d == h);
    let older = |h: &str| !loans.iter().filter_map(|&l| table.loan(function, l)).any(|i| holds(i, h))
        && table.loans(function).any(|(id, i)| !loans.contains(&id) && lenders.contains(i.lender.as_str()) && holds(i, h))
        && !table.loans(function).any(|(_, i)| i.lender == h && all.iter().any(|p| holds(i, p)));
    let kept: Vec<&str> = all.iter().copied().filter(|h| !older(h)).collect();
    (if kept.is_empty() { all } else { kept }).into_iter().map(str::to_owned).collect()
}

/// D19/D52: the construct an operator's or a protocol's call is, as the
/// student wrote it: "the indexing `v[0]`", "the dereference `*b`", "the
/// comparison `a == b`", "the expression `a + b`".
fn construct_words(method: &str, expression: &str) -> String {
    match method {
        "index" | "index_mut" => format!("the indexing `{expression}`"),
        "deref" | "deref_mut" => format!("the dereference `{expression}`"),
        _ => crate::facts::draw_model::operator_phrase(method, expression),
    }
}

/// A closure's capture of `from` (the fact layer's `closure f()` holder,
/// `capture`: the call `f` the closure is passed to), as the call mark
/// words it: "the closure passed to `f` captures x by mutable reference".
/// The captured place is the record's (`*r` through a reference).
fn capture_implicit(capture: &Option<String>, named: Option<&str>, from: &ResourceTy, kind: &str, shared: bool)
    -> Option<crate::svg_generator::data::ImplicitRef> {
    capture.as_ref()?;
    Some(crate::svg_generator::data::ImplicitRef::Capture {
        place: named.map_or_else(|| from.name(), str::to_owned),
        unique: LoanKind::from_fact(kind) == LoanKind::Unique,
        interior_mut: shared && from.extract_rap().is_some_and(|r| r.has_interior_mut()),
    })
}

fn protocol(body: &SingleBody, line: usize, callee: &str) -> Option<Protocol> {
    let callee = callee.trim_end_matches("()");
    let last = callee.rsplit("::").next().unwrap_or(callee);
    // The model's tag (A's `ArrowRecord::protocol` / `from_protocol`, from the
    // call's lang item) decides where there is one: a call on this row to this callee.
    let mut tag = None;
    for r in &body.model.arrow_records {
        if arrow_row(&r.arrow) == line && r.call.as_deref().is_some_and(|c| c.rsplit("::").next() == Some(last)) {
            tag = tag.or(match r.protocol {
                Some("for-loop") => Some(Protocol::ForLoop),
                Some("try") => Some(Protocol::Try),
                Some("closure-call") => Some(Protocol::Call),
                Some("deref") => Some(Protocol::Deref),
                Some("index") => Some(Protocol::Index),
                _ => None,
            });
        }
        if (arrow_row(&r.arrow) == line || r.call_result.as_ref().is_some_and(|o| o.row == line))
            && r.from_call.as_deref().is_some_and(|c| c.rsplit("::").next() == Some(last)) {
            tag = tag.or(match r.from_protocol {
                Some("for-loop") => Some(Protocol::ForLoop),
                Some("try") => Some(Protocol::Try),
                Some("closure-call") => Some(Protocol::Call),
                Some("deref") => Some(Protocol::Deref),
                Some("index") => Some(Protocol::Index),
                _ => None,
            });
        }
    }
    tag
}


/// `(branch key, arm index)` of each component of a leg label.
fn leg_arms(leg: &str) -> Vec<(String, usize)> {
    leg.split('/').filter(|c| !c.is_empty()).filter_map(|c| {
        let (branch, index) = c.rsplit_once('.')?;
        Some((branch.to_owned(), index.parse().ok()?))
    }).collect()
}

/// Whether `place` can have been given a value on the path `leg`: no Init
/// of it is on another arm of a branch `leg` takes (`x` of `if let Some(x)
/// = v.first()` is never bound on the `else` path).
pub(super) fn bound_on_path(body: &SingleBody, place: &str, leg: &str) -> bool {
    let arms = leg_arms(leg);
    let places: Vec<&crate::facts::draw_model::PlaceModel> = body.model.places.get(place).into_iter()
        .chain(body.model.places_by_local.values().filter(|p| p.name == place)).collect();
    let inits: Vec<_> = places.iter().flat_map(|p| &p.boundaries).filter(|b| b.effects.contains(&Fx::Init)).collect();
    inits.is_empty() || inits.iter().any(|b| !leg_arms(&b.leg).iter().any(|(branch, arm)| arms.iter().any(|(br, a)| br == branch && a != arm)))
}

/// D53 (intR1 T279): what a loan of a parameter's argument borrows, where
/// the parameter's pattern binds by reference (`fn field(P { ref name, age
/// }: P)`): "field name of the argument passed in for this parameter",
/// never a temporary (the pattern creates none). By the loan's own store
/// (`ParamArrival`, at its issue), never by the lender's spelling.
pub(super) fn argument_lender_words(body: &SingleBody, info: &crate::facts::schema::LoanInfo) -> Option<String> {
    let issue = info.issue?;
    let arrival = body.model.param_arrivals.iter().find(|a| a.at == issue && !a.through_reference && matches!(a.how, "shared" | "mut"))?;
    Some(arrival.part.iter().fold("the argument passed in for this parameter".to_owned(), |words, p| format!("{p} of {words}")))
}

/// D28: a temporary a loan borrows, in words, from its loan's lender
/// (`(String::from("x"))`, `((i, j)).1`): "the temporary created by
/// `String::from("x")`", "field 1 of the temporary created by `(i, j)`".
pub(super) fn temporary_lender_words(lender: &str) -> Option<String> {
    let mut depth = 0usize;
    let close = lender.char_indices().find(|&(_, c)| { match c { '(' => depth += 1, ')' => depth -= 1, _ => {} } depth == 0 })?.0;
    let (inner, rest) = (lender.get(1..close)?, &lender[close + 1..]);
    // (tr2: a downcast, `(X as Some).0`, is a payload of X; X is the place a
    // tuple temporary's reference field points to, `*(&mut left, &mut
    // right).0`, or a `for` loop's item; else a temporary named by the
    // expression that creates it. Text that is none of these, a span cut
    // short, isn't a name: say less.)
    let (base, variant) = match inner.rsplit_once(" as ") {
        Some((b, v)) if !v.is_empty() && v.chars().all(|c| c.is_alphanumeric() || c == '_') => (b, Some(v)),
        _ => (inner, None),
    };
    let mut fields = rest.split('.').skip(1);
    let balanced = |t: &str| { let mut depth = 0i32; t.chars().all(|c| { match c { '(' | '[' | '{' => depth += 1, ')' | ']' | '}' => depth -= 1, _ => {} } depth >= 0 }) && depth == 0 };
    let mut words = if base.starts_with("for ") {
        // (The `for` loop's `Some(item)`: the item, field 0 of the payload.)
        if variant != Some("Some") || fields.next() != Some("0") { return None; }
        "the item the `for` loop takes from its iterator for this pass".to_owned()
    } else if let Some(deref) = base.strip_prefix('*') {
        let place = tuple_field_place(deref)?;
        match variant {
            Some(v) => match fields.next() {
                Some("0") => format!("the {v} payload of {}", styled_name_html(&place)),
                Some(f) => format!("field {f} of the {v} payload of {}", styled_name_html(&place)),
                None => return None,
            },
            None => styled_name_html(&place),
        }
    } else if !base.contains('{') && balanced(base) {
        // (A field of a parenthesized temporary, `(p, q).0`: that field.)
        let (expr, projection) = match base.strip_prefix('(').and_then(|b| {
            let mut depth = 0i32;
            let close = b.char_indices().find(|&(_, c)| { match c { '(' | '[' => depth += 1, ')' | ']' => depth -= 1, _ => {} } depth < 0 })?.0;
            let tail = &b[close + 1..];
            (tail.starts_with('.') && tail[1..].split('.').all(|f| !f.is_empty() && f.chars().all(|c| c.is_ascii_digit()))).then(|| (format!("({})", &b[..close]), tail))
        }) {
            Some((e, t)) => (e, t),
            None => (base.to_owned(), ""),
        };
        let mut temp = format!("the temporary created by {}", styled_name_html(&expr));
        for f in projection.split('.').skip(1) { temp = format!("field {f} of {temp}"); }
        match variant {
            Some(v) => match fields.next() {
                Some("0") => format!("the {v} payload of {temp}"),
                _ => return None,
            },
            None => temp,
        }
    } else { return None };
    for field in fields {
        if field.is_empty() || !field.chars().all(|c| c.is_alphanumeric() || c == '_') { return Some(format!("part of {words}")); }
        words = format!("field {field} of {words}");
    }
    (rest.is_empty() || rest.starts_with('.')).then_some(words)
}

/// tr2: the place a tuple literal's reference field points to:
/// `(&mut left, &mut right).0` is `left`.
fn tuple_field_place(text: &str) -> Option<String> {
    let body = text.strip_prefix('(')?;
    let mut depth = 0i32;
    let close = body.char_indices().find(|&(_, c)| { match c { '(' | '[' => depth += 1, ')' | ']' => depth -= 1, _ => {} } depth < 0 })?.0;
    let index: usize = body[close + 1..].strip_prefix('.')?.parse().ok()?;
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    for (i, c) in body[..close].char_indices() {
        match c { '(' | '[' => depth += 1, ')' | ']' => depth -= 1, ',' if depth == 0 => { parts.push(&body[start..i]); start = i + 1; } _ => {} }
    }
    parts.push(&body[start..close]);
    let element = parts.get(index)?.trim();
    let place = element.strip_prefix("&mut ").or_else(|| element.strip_prefix('&'))?.trim();
    (!place.is_empty() && place.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')).then(|| place.to_owned())
}

/// The call a loan was made for, the borrow fact's own holder (`first`
/// for `v.first()`), when one written call took it.
/// D52: the construct a desugared protocol call that took `loan` is, as
/// the student wrote it: "the indexing `v[0]`", "the dereference `*g`", an
/// operator's expression (D19); else the construct alone ("the indexing",
/// "the implicit dereference"). `None` for a call the student wrote.
pub(super) fn protocol_construct(body: &SingleBody, loan: usize) -> Option<String> {
    let mut words = BTreeSet::new();
    for r in body.model.arrow_records.iter().filter(|r| r.loan == Some(loan)) {
        let Arrow::Borrow { holder, row, .. } = &r.arrow else { continue };
        let written = r.at.as_ref().and_then(|at| body.operator_borrows_at.get(&(at.clone(), holder.clone())))
            .and_then(|(method, expression)| expression.as_ref().map(|e| match method.as_str() {
                "index" | "index_mut" => format!("the indexing `{e}`"),
                "deref" | "deref_mut" => format!("the dereference `{e}`"),
                _ => crate::svg_generator::hover_messages::operator_borrower(method, Some(&format!("`{e}`"))),
            }));
        let construct = written.or_else(|| match protocol(body, *row, holder) {
            Some(Protocol::Index) => Some("the indexing".to_owned()),
            Some(Protocol::Deref) => Some("the implicit dereference".to_owned()),
            Some(Protocol::Try) => Some("the `?` operator".to_owned()),
            Some(Protocol::ForLoop) => Some("the `for` loop".to_owned()),
            Some(Protocol::Call) | None => None,
        });
        match construct {
            Some(c) => { words.insert(c); }
            // (A call the student wrote took it, `v.first()` through its
            // implicit `deref`: that call names it.)
            None if holder.ends_with("()") => return None,
            None => {}
        }
    }
    // (The indexing's own words over its bare construct.)
    if words.len() > 1 { words.retain(|w| w.contains('`')); }
    (words.len() == 1).then(|| words.into_iter().next()).flatten()
}

pub(super) fn loan_call(body: &SingleBody, loan: usize) -> Option<String> {
    let calls: BTreeSet<String> = body.model.arrow_records.iter().filter(|r| r.loan == Some(loan)).filter_map(|r| match &r.arrow {
        Arrow::Borrow { holder, row, .. } if holder.ends_with("()") && protocol(body, *row, holder).is_none() => Some(holder.trim_end_matches("()").to_owned()),
        _ => None,
    }).collect();
    (calls.len() == 1).then(|| calls.into_iter().next()).flatten()
}

fn state_of(rap: &ResourceAccessPoint, p: &Permission) -> State {
    if p.init == "maybe" {
        State::FullPrivilege { s: LineState::Uninit }
    } else if p.mutable {
        State::RevokedPrivilege { to: ResourceTy::Anonymous, borrow_to: ResourceTy::Anonymous, prev_state: Box::new(State::FullPrivilege { s: LineState::Full }) }
    } else if p.shared || matches!(rap, ResourceAccessPoint::StaticRef(_)) {
        // Lent shared, or a shared reference: read-only.
        State::PartialPrivilege { s: LineState::Full }
    } else {
        State::FullPrivilege { s: LineState::Full }
    }
}

/// Adapt the old sentence-template arguments from the MIR type. This
/// copy is local to the single renderer; it never changes registrations,
/// the default renderer, or the fact that generic drop glue may run.
fn typed_rap(rap: &ResourceAccessPoint, table: &StateTable, body: &SingleBody, place: Option<&crate::facts::draw_model::PlaceModel>) -> ResourceAccessPoint {
    let locals = place.map(|p| p.locals.clone()).unwrap_or_default();
    // (A compiler temporary's place has its own type: no column of the facts names it.)
    let ty = table.place_value_type(body.function, rap.name(), &locals)
        .or_else(|| place.and_then(|p| body.model.synthetic_types.get(&p.name).copied()));
    let copy = ty.is_some_and(|t| t.copy);
    let value = !ty.is_some_and(|t| t.resource);
    let mut out = rap.clone();
    match &mut out {
        ResourceAccessPoint::Owner(o) => { o.is_copy = copy; o.is_plain_value = value && !copy; }
        ResourceAccessPoint::Struct(o) => { o.is_copy = copy; o.is_plain_value = value && !copy; }
        ResourceAccessPoint::StaticRef(r) => { r.pointee_copy = !ty.and_then(|t| t.referent_resource).unwrap_or(false); }
        ResourceAccessPoint::MutRef(r) => { r.pointee_copy = !ty.and_then(|t| t.referent_resource).unwrap_or(false); }
        _ => {}
    }
    out
}

/// What a column holds, for the sentences: a resource (a value that
/// needs drop) or a value.
fn noun(rap: &ResourceAccessPoint) -> &'static str {
    if rap.holds_value() { "value" } else { "resource" }
}

/// Column metadata index per compiler body for `titles::ColumnIndex`
/// (registered columns only; never reads `vd.timelines` history).
struct BodyColumns<'a> {
    entries: Vec<(rustc_hir::def_id::DefId, &'a ResourceAccessPoint)>,
}

impl<'a> BodyColumns<'a> {
    fn from_registration(vd: &'a VisualizationData) -> Self {
        let entries = vd
            .timelines
            .iter()
            .filter_map(|(hash, tl)| {
                let start = vd.fn_source_lines.get(hash)?;
                Some((start.body, &tl.resource_access_point))
            })
            .collect();
        Self { entries }
    }
}

impl ColumnIndex for BodyColumns<'_> {
    fn mir_type_words(&self) -> bool { true }
    fn column_in_body(&self, body: rustc_hir::def_id::DefId, name: &str) -> Option<&ResourceAccessPoint> {
        self.entries.iter().find_map(|&(b, r)| (b == body && r.name() == name).then_some(r))
    }

    fn other_column_in_body(&self, body: rustc_hir::def_id::DefId, name: &str, exclude_hash: u64) -> Option<&ResourceAccessPoint> {
        self.entries
            .iter()
            .find_map(|&(b, r)| (b == body && r.name() == name && *r.hash() != exclude_hash).then_some(r))
    }

    fn has_mutref_in_body(&self, body: rustc_hir::def_id::DefId, name: &str) -> bool {
        self.entries
            .iter()
            .any(|&(b, r)| b == body && r.is_mutref() && r.name() == name)
    }

    fn unique_temp_root(&self, body: rustc_hir::def_id::DefId, local: rustc_middle::mir::Local) -> Option<&ResourceAccessPoint> {
        let mut roots = self
            .entries
            .iter()
            .filter_map(|&(b, r)| (b == body && r.is_temporary() && r.owner_local() == Some(local)).then_some(r));
        let root = roots.next()?;
        roots.next().is_none().then_some(root)
    }
}

fn resolve_cell<'a>(
    table: &'a StateTable,
    function: FunctionStart,
    column: RowPlanColumn<'_>,
    cref: CellRef,
) -> Option<ObservedCell<'a>> {
    match cref {
        CellRef::Point(pt) => table.row_plan_cell(function, column, pt),
        CellRef::Join(branch) => table.row_plan_join(function, column, branch),
    }
}

/// cn2 F6: the cell a stroke from `row` on `lane` is drawn from: its lane
/// span's (`LaneSpan::cell_at`, the first site of the row's run), where it
/// is in the drawn `state` (S1, ignoring liveness). The stroke's text and
/// the contract read this one cell; `None` leaves both to their search.
pub(super) fn span_cell<'a, 'p>(
    body: &SingleBody,
    table: &'a StateTable,
    place: &'p crate::facts::draw_model::PlaceModel,
    column: RowPlanColumn<'_>,
    lane: &str,
    row: usize,
    state: &Permission,
) -> Option<(ObservedCell<'a>, &'p crate::facts::draw_model::SpanCell)> {
    let spans = &place.plan.lanes.get(lane)?.spans;
    let span = spans.iter().filter(|s| !s.jump).find(|s| s.cell_at(row).is_some())
        .or_else(|| spans.iter().find(|s| s.cell_at(row).is_some()))?;
    let at = span.cell_at(row)?;
    let obs = resolve_cell(table, body.function, column, at.cell)?;
    let unlive = |p: Permission| Permission { reference_live: None, ..p };
    if unlive(permission_of(obs.cell)) != unlive(state.clone()) {
        if std::env::var_os("RV3_SPAN_CELL_CENSUS").is_some() {
            eprintln!("RV3_SPAN_CELL_MISMATCH\t{}\t{}\t{lane}\t{row}\t{:?}\tsite {}", body.model.function, place.name, at.key, at.site.0);
        }
        return None;
    }
    Some((obs, at))
}

/// cn2 F6: what a reference stroke from `row` on `lane` refers to, at its
/// span cell's own observation (`SpanCell::key`); `None` where the span
/// has no cell in `state` or the model doesn't know the contents there.
fn span_lenders(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    lane: &str,
    row: usize,
    state: &Permission,
) -> Option<BTreeSet<String>> {
    if !rap.is_ref() { return None; }
    let (_, at) = span_cell(body, table, place, place_column(body, place, rap), lane, row, state)?;
    let labels = titles::reference_target_labels(span_contents(place, at)??);
    (!labels.is_empty()).then_some(labels)
}

/// cn2 F6: the model's contents at a span cell's observation, as
/// `reference_contents_at` gives them (`Some(None)`: not known there);
/// `None` where it has none, or where one target is constant data (D34:
/// said by the stroke's own constant wording, not as a loan).
pub(super) fn span_contents<'p>(place: &'p crate::facts::draw_model::PlaceModel, at: &crate::facts::draw_model::SpanCell)
    -> Option<Option<&'p Vec<crate::facts::draw_model::ReferenceTarget>>> {
    let contents = place.contents.get(&at.key)?.as_ref();
    if contents.is_some_and(|ts| ts.iter().any(|t| t.constant)) { return None; }
    Some(contents)
}

/// Resolves the `StateTable` `ObservedCell` matching a stroke's `(leg, row, state)`.
#[allow(clippy::too_many_arguments)]
fn stroke_cell<'a>(
    body: &SingleBody,
    table: &'a StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &str,
    row: usize,
    state: &Permission,
    lane_of: &dyn Fn(&str, usize) -> String,
    source: Option<&str>,
    entering: bool,
    gives_value: bool,
) -> Option<ObservedCell<'a>> {
    let locals = (!place.locals.is_empty()).then_some(&place.locals);
    let col = RowPlanColumn {
        name: rap.name(),
        local: place.locals.iter().copied().next().filter(|_| place.locals.len() == 1),
        locals,
        synthetic: None,
    };
    let matches_state = |obs: ObservedCell<'a>| permission_of(obs.cell) == *state;
    // 0. The leg the model's lane plan draws this row from (D11 per lane,
    //    `LaneSpan::leg`): its latest observation at or before `row`. (Not
    //    the span's first cell, `CoverSpan::origin`: one drawn state can
    //    span cells that differ in what the place holds.)
    // 1. A branch joining at `row` on this leg.
    let joined = body.branches.iter().filter(|(key, (_, join))| *join == Some(row) && !leg_arms(leg).iter().any(|(b, _)| b == *key))
        .filter_map(|(key, _)| body.branch_hirs.get(key))
        .find_map(|&branch| table.row_plan_join(body.function, col, branch).filter(|&o| matches_state(o)));
    if let Some(source) = source {
        let own = place.cell_after.iter().filter(|((l, r), _)| l == source && *r <= row).max_by_key(|((_, r), _)| *r)
            .and_then(|(_, &cref)| resolve_cell(table, body.function, col, cref)).filter(|&o| matches_state(o));
        // (A loan of part of a reference's referent made in an arm keeps
        // the reference's style, so the cell before the join matches it
        // too: the joined cell states what may be lent from here, #1073.)
        let part_loan_joins = |own: ObservedCell<'_>, joined: ObservedCell<'_>| {
            let (Ok(own), Ok(joined)) = (own.cell, joined.cell) else { return false };
            joined.lent.iter().any(|l| l.referent_part && !own.lent.iter().any(|o| o.loan == l.loan))
        };
        if let (Some(o), Some(j)) = (own, joined) { if part_loan_joins(o, j) { return joined; } }
        if own.is_some() { return own; }
    }
    if joined.is_some() { return joined; }
    // 2. Observations on legs mapped to `leg` at or before `row`, preferring
    //    exact row and exact leg.
    let mut best: Option<((bool, bool, usize), ObservedCell<'a>)> = None;
    for ((l, r), &cref) in &place.cell_after {
        if *r > row || lane_of(l, *r) != leg { continue; }
        let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
        if !matches_state(obs) { continue; }
        let rank = (*r == row, l == leg, *r);
        if best.as_ref().is_none_or(|(b, _)| rank > *b) {
            best = Some((rank, obs));
        }
    }
    if let Some((_, obs)) = best { return Some(obs); }
    // 2b. A maybe run the lane plan starts at a merge (`merge`): its state
    //     is the merged cell at the drawn leg's next point, after `row`,
    //     which says why the value may be missing.
    if let Some(source) = source.filter(|_| state.init == "maybe") {
        let next = place.cell_after.iter().filter(|((l, r), _)| l == source && *r > row).min_by_key(|((_, r), _)| *r)
            .and_then(|(_, &cref)| resolve_cell(table, body.function, col, cref)).filter(|&o| matches_state(o));
        if next.is_some() { return next; }
    }
    // 3. Entering an arm from its fork, or a dot giving the value on `row`:
    //    first observation after `row` on this leg (or its input at entry).
    if entering || gives_value {
        let mut first: Option<(usize, ObservedCell<'a>)> = None;
        for ((l, r), &pt) in &place.cell_before {
            if *r <= row || lane_of(l, *r) != leg { continue; }
            let Some(obs) = table.row_plan_cell(body.function, col, pt) else { continue };
            if !matches_state(obs) { continue; }
            if first.as_ref().is_none_or(|(b, _)| *r < *b) { first = Some((*r, obs)); }
        }
        if let Some((_, obs)) = first { return Some(obs); }
        for ((l, r), &cref) in &place.cell_after {
            if *r <= row || lane_of(l, *r) != leg { continue; }
            let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
            if !matches_state(obs) { continue; }
            if first.as_ref().is_none_or(|(b, _)| *r < *b) { first = Some((*r, obs)); }
        }
        if let Some((_, obs)) = first { return Some(obs); }
    }
    // 4. Ancestor leg at or before `row` (an arm entering with its parent's state).
    let mut prefix = leg;
    while !prefix.is_empty() {
        prefix = prefix.rsplit_once('/').map_or("", |(p, _)| p);
        let mut anc: Option<((bool, usize), ObservedCell<'a>)> = None;
        for ((l, r), &cref) in &place.cell_after {
            if *r > row || lane_of(l, *r) != prefix { continue; }
            let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
            if !matches_state(obs) { continue; }
            let rank = (l == prefix, *r);
            if anc.as_ref().is_none_or(|(b, _)| rank > *b) { anc = Some((rank, obs)); }
        }
        if let Some((_, obs)) = anc { return Some(obs); }
    }
    // 5. Any branch join at or before `row` matching the state (e.g. a carried join).
    let mut best_join: Option<(usize, ObservedCell<'a>)> = None;
    for (key, (_, join)) in &body.branches {
        let Some(j) = *join else { continue };
        if j > row { continue; }
        let Some(&branch) = body.branch_hirs.get(key) else { continue };
        let Some(obs) = table.row_plan_join(body.function, col, branch) else { continue };
        if !matches_state(obs) { continue; }
        if best_join.as_ref().is_none_or(|(b, _)| j > *b) { best_join = Some((j, obs)); }
    }
    if let Some((_, obs)) = best_join { return Some(obs); }
    // (t5b: a run that holds the state a loan only borrowck's imaginary
    // edges make arrives with, from the leg's point before it: the cell
    // that keeps that loan, on the next row of the leg with one.)
    if let Some(obs) = place.checked_loan_cells.iter().filter(|((l, r), _)| *r > row && lane_of(l, *r) == leg)
        .min_by_key(|((_, r), _)| *r).and_then(|(_, &cref)| resolve_cell(table, body.function, col, cref)).filter(|&o| matches_state(o)) {
        return Some(obs);
    }
    // 6. Any leg's cell at `row` (or nearest before `row`) matching `state`.
    let mut any: Option<((bool, usize), ObservedCell<'a>)> = None;
    for ((_, r), &cref) in &place.cell_after {
        if *r > row { continue; }
        let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
        if !matches_state(obs) { continue; }
        let rank = (*r == row, *r);
        if any.as_ref().is_none_or(|(b, _)| rank > *b) { any = Some((rank, obs)); }
    }
    any.map(|(_, obs)| obs)
}

/// Fallback stroke sentence from `Permission` alone (no `had_value` cause guess).
fn fallback_permission_title(rap: &ResourceAccessPoint, p: &Permission) -> String {
    use crate::svg_generator::hover_messages as hm;
    let name = rap.name();
    let n = styled_name_html(name);
    if p.init == "moved" {
        return hm::state_value_moved(name, rap.is_mut());
    }
    if p.init == "unassigned" {
        return hm::state_uninitialized(name);
    }
    if p.init == "maybe" {
        return hm::state_maybe(name, None);
    }
    if p.partial || p.init == "partly" {
        return format!("Part of {n} was moved out, so {n} can't be used as a whole");
    }
    if p.mutable {
        let held = if rap.is_ref() { format!("{n} holds a reference") }
            else if rap.holds_value() { hm::state_full_privilege_value(name) }
            else { hm::state_full_privilege(name) };
        return format!("{held}. {n} can't be used here: an exclusive borrow of it is live");
    }
    if p.shared {
        return hm::state_partial_privilege(name, rap.holds_value());
    }
    match rap {
        ResourceAccessPoint::StaticRef(_) => hm::state_static_ref_full_privilege(name, rap.points_to_copy()),
        ResourceAccessPoint::MutRef(_) => hm::state_mut_ref_full_privilege(name, rap.points_to_copy()),
        _ if rap.is_copy_owner() => hm::state_full_privilege_copyable(name),
        _ if rap.is_plain_value() => hm::state_full_privilege_value(name),
        _ => hm::state_full_privilege(name),
    }
}

/// Lender claims require an exact model observation. Permission equality
/// cannot identify a loan: two arms may have the same rights but different
/// referents. Only explicit same-leg carried rows inherit an observation.
fn reference_lenders_at(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &str,
    row: usize,
    _columns: &BodyColumns<'_>,
) -> Option<BTreeSet<String>> {
    if !rap.is_ref() { return None; }
    if let Some(Some(targets)) = reference_contents_at(place, leg, row) {
        let from = place.carried.get(leg).and_then(|rows| rows.iter().find(|c| c.row == row)).map_or(row, |c| c.from);
        let live = |cell: &crate::facts::table::Cell| {
            cell.init == crate::facts::table::Init::Own && cell.reference_live() == Some(true)
        };
        // A trunk observation combines all MIR alternatives on this exact
        // row. The model's individual snapshot is appropriate only for a leg.
        let is_live = leg.is_empty().then(|| table.cell(body.function, rap.name(), row, row))
            .flatten().map(|cell| live(&cell)).or_else(|| {
                let cref = place.cell_after.get(&(leg.to_owned(), from))?;
                let col = RowPlanColumn {
                    name: rap.name(),
                    local: place.locals.iter().copied().next().filter(|_| place.locals.len() == 1),
                    locals: (!place.locals.is_empty()).then_some(&place.locals),
                    synthetic: None,
                };
                Some(live(resolve_cell(table, body.function, col, *cref)?.cell.ok()?))
            })?;
        // (REF.R2, D14: a reference to the caller's value refers to it
        // until the body returns, used again or not: the caller's loan
        // outlives the body.)
        if !is_live && !targets.iter().all(|t| t.caller) { return None; }
        let labels = titles::reference_target_labels(targets);
        return (!labels.is_empty()).then_some(labels);
    }
    // The signature itself has no MIR observation. Only its incoming
    // reference parameter can establish this caller-origin statement.
    if reference_contents_at(place, leg, row).is_some() { return None; }
    let mut boundaries = place.boundaries.iter().filter(|b| b.row == row && b.leg == leg).peekable();
    if boundaries.peek().is_none() || !boundaries.all(|b| b.structure == "fn_entry") { return None; }
    let loan = table.incoming_reference_loan(body.function, rap.ref_local()?)?;
    Some(BTreeSet::from([format!("the caller's value (initially {})", styled_name_html(&loan.lender))]))
}

/// sk1: what a reference stroke over `rows` (the rows it stands for on
/// `leg`) can refer to: every referent the model's value flow gives any of
/// them (several: "can refer to a or b"); nothing where one row's contents
/// aren't known (G5: say less). With no contents, a parameter's
/// signature row (`reference_lenders_at`).
fn reference_lenders_over(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &str,
    rows: std::ops::Range<usize>,
    columns: &BodyColumns<'_>,
) -> Option<BTreeSet<String>> {
    if !rap.is_ref() { return None; }
    let mut all = BTreeSet::new();
    for row in rows.clone() {
        match reference_contents_at(place, leg, row) {
            Some(Some(targets)) => all.extend(titles::reference_target_labels(targets)),
            Some(None) => return None,
            None => {}
        }
    }
    if !all.is_empty() { return Some(all); }
    reference_lenders_at(body, table, place, rap, leg, rows.start, columns)
        .or_else(|| inherited_lenders(body, table, place, rap, leg, rows))
}

/// A reference's stroke whose rows have no contents of their own: what
/// it refers to, as its latest contents on its lane or one it forks from
/// say, where nothing on the arm's path gives it another referent (a
/// store into it, or one through another reference) between that
/// observation and the stroke's last row. (tr3, sk1 follow-up 3: a
/// reference parameter's, the caller's value it was given.) As
/// `reference_lenders_at`, a reference no longer in use is said to refer
/// to nothing, except to the caller's value (D14).
fn inherited_lenders(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, rap: &ResourceAccessPoint,
    leg: &str, rows: std::ops::Range<usize>) -> Option<BTreeSet<String>> {
    // (On the trunk, a store on any arm before it joins back counts.)
    let on_path = |l: &str| leg.is_empty() || l.is_empty() || leg == l || leg.starts_with(&format!("{l}/")) || l.starts_with(&format!("{leg}/"));
    let mut ancestors: Vec<&str> = leg.match_indices('/').map(|(i, _)| &leg[..i]).collect();
    ancestors.reverse();
    if !leg.is_empty() { ancestors.insert(0, leg); }
    ancestors.push("");
    ancestors.dedup();
    for lane in ancestors {
        let latest = place.contents.range((lane.to_owned(), 0)..=(lane.to_owned(), rows.start)).next_back();
        if let Some(((_, from), contents)) = latest {
            let targets = contents.as_ref()?;
            if targets.is_empty() { return None; }
            if place.boundaries.iter().any(|b| b.structure != "fn_entry" && b.row > *from && b.row <= rows.end && on_path(&b.leg)
                && b.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Repoint))) { return None; }
            if !targets.iter().all(|t| t.caller) {
                // (The stroke's own cell on its lane, else the observation's.)
                let col = place_column(body, place, rap);
                let cell = rows.clone().find_map(|r| place.cell_after.get(&(leg.to_owned(), r)))
                    .or_else(|| place.cell_after.get(&(lane.to_owned(), *from)))
                    .and_then(|cref| resolve_cell(table, body.function, col, *cref)).and_then(|o| o.cell.ok());
                if !cell.is_some_and(|c| c.init == crate::facts::table::Init::Own && c.reference_live() == Some(true)) { return None; }
            }
            let labels = titles::reference_target_labels(targets);
            return (!labels.is_empty()).then_some(labels);
        }
    }
    None
}

/// A place's column in the state table (a compiler temporary's: its
/// synthetic cells), as `Ctx::column_key` keys it.
fn place_column<'p>(body: &'p SingleBody, place: &'p crate::facts::draw_model::PlaceModel, rap: &'p ResourceAccessPoint) -> RowPlanColumn<'p> {
    RowPlanColumn {
        name: rap.name(),
        local: place.locals.iter().copied().next().filter(|_| place.locals.len() == 1),
        locals: (!place.locals.is_empty()).then_some(&place.locals),
        synthetic: body.model.sites.places.get(place.place_ix.0 as usize).and_then(|p| p.synthetic.as_ref()),
    }
}

/// tr3: the transfers out of a part of a column that has no column of its
/// own (`p.a` reached through the reference `p`, `b.name` inside a Box,
/// `self.n` a closure captures, `p.x` copied out through `p`): the part's
/// own boundaries where it is lent, copied or moved out, each with the
/// part's name. They are drawn on the column the transfer's arrow starts
/// from (the deepest drawn column containing its MIR place,
/// `ArrowRecord::from_columns`), so the arrow has its source dot. Only the
/// transfer's own effects are kept, and only those the column's own
/// boundaries on that row don't already carry.
fn part_transfer_boundaries(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, name: &str, drawn: &dyn Fn(&str) -> bool)
    -> Vec<(ModelBoundary, String)> {
    let mut out: Vec<(ModelBoundary, String)> = Vec::new();
    if place.locals.len() != 1 { return out; }
    let column = crate::expr_visitor_utils::display_text(name);
    for part in body.model.places_by_local.values().filter(|q| q.locals == place.locals && q.name != name) {
        let Some(rest) = part.name.strip_prefix(name) else { continue };
        if !rest.starts_with(['.', '[']) || drawn(&part.name) { continue; }
        for b in part.boundaries.iter().filter(|b| b.selection.is_dot() && b.staged.is_none()) {
            // (The arrows that start at the part on this row, drawn from
            // this column: no call's result, the column's own drawn place.)
            let from_here = |a: &Arrow| body.model.records_of(a).any(|r| r.from_call.is_none()
                && r.from_columns.iter().find(|c| drawn(c)).is_some_and(|c| crate::expr_visitor_utils::display_text(c) == column));
            // (A copy or move goes to a call or a drawn column: one into a
            // compiler temporary an operator reads, `p.x > 0`, has no
            // destination a student sees and carries no fact, D13.)
            let source = |a: &Arrow, kind: Fx| arrow_row(a) == b.row && from_here(a) && match (a, kind) {
                (Arrow::Borrow { lender, .. }, Fx::Borrow) => lender == &part.name,
                (Arrow::Copy { from, to, .. }, Fx::Copy) | (Arrow::Move { from, to, .. }, Fx::Move) =>
                    from == &part.name && (to.ends_with("()") || drawn(to)),
                _ => false,
            };
            let kinds: BTreeSet<Fx> = [Fx::Borrow, Fx::Copy, Fx::Move].into_iter()
                .filter(|k| b.effects.contains(k) && body.model.arrows.iter().any(|a| source(a, *k))).collect();
            if kinds.is_empty() { continue; }
            // (Not a copy into an operator or a condition, `p.x > 0`: it
            // carries no fact, D13.)
            let occurrences: Vec<_> = b.occurrences.iter().filter(|o| kinds.contains(&o.id.role)
                && !(o.id.role == Fx::Copy && body.model.transfer_exemptions.iter().any(|(at, _)| *at == o.id.occurrence))).cloned().collect();
            let kinds: BTreeSet<Fx> = kinds.into_iter().filter(|k| occurrences.iter().any(|o| o.id.role == *k)).collect();
            // (Already the column's own effect, an occurrence of its own
            // boundary or of one of its sites: stated by its own dot.)
            let own: BTreeSet<&crate::facts::draw_model::EffectId> = place.boundaries.iter().filter(|o| o.row == b.row)
                .flat_map(|o| o.occurrences.iter().map(|x| &x.id).chain(o.sites.iter()
                    .flat_map(|s| body.model.sites.get(*s).effects.iter().map(|e| &body.model.effect_ids[e.0 as usize].0))))
                .collect();
            // (By the MIR instruction and role: a part's slot can be named
            // apart from its column's own record of the same effect.)
            if occurrences.is_empty() || occurrences.iter().any(|x| own.iter().any(|o| o.occurrence == x.id.occurrence && o.role == x.id.role)) { continue; }
            let loans: BTreeSet<usize> = body.model.arrows.iter().filter(|a| kinds.iter().any(|k| source(a, *k)))
                .flat_map(|a| body.model.records_of(a)).filter_map(|r| r.loan).filter(|l| b.loans.contains(l)).collect();
            let mut own = b.clone();
            own.effects = kinds;
            own.occurrences = occurrences;
            own.loans = loans;
            own.sites = Vec::new();
            own.ends = Vec::new();
            own.last_uses = Vec::new();
            own.drops = Vec::new();
            own.binds = None;
            own.reassigned_value = false;
            own.assigned_part = None;
            own.parent_store = false;
            out.push((own, part.name.clone()));
        }
    }
    out
}

/// tr3: who a part's loan is lent to, from the transfer's own holder:
/// an operator's expression (D19), the construct a desugared call is
/// (D22), the closure a capture goes into, the call, or the place that
/// keeps the reference. Styled.
fn part_borrower(body: &SingleBody, table: &StateTable, row: usize, holder: &str, kind: LoanKind, loans: &BTreeSet<usize>, lends_here: &dyn Fn(&str) -> bool) -> String {
    let records = body.model.arrow_records.iter().filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row: rr }
        if *rr == row && lends_here(lender) && h == holder && LoanKind::from_fact(k) == kind));
    let operator: BTreeSet<String> = records.filter_map(|r| r.at.as_ref().and_then(|at| body.operator_borrows_at.get(&(at.clone(), holder.to_owned()))))
        .map(|(method, expression)| crate::svg_generator::hover_messages::operator_borrower(method, expression.as_deref())).collect();
    if let (1, Some(words)) = (operator.len(), operator.first()) {
        // (D23: an implicit dereference's reference is the place's that
        // keeps it.)
        if words != "an implicit dereference" { return styled_name_html(words); }
    }
    let callee = holder.trim_end_matches("()");
    // (D23: the places that keep the reference the operation made.)
    let keepers = || -> Vec<String> {
        loans.iter().filter_map(|&l| table.loan(body.function, l))
            .flat_map(|info| info.direct_holders.iter().chain(&info.via_call)
                .find(|h| !h.ends_with("()") && !h.starts_with('<') && !h.starts_with("closure ")).cloned())
            .filter_map(|h| body.model.payload_holders.get(&h).cloned().or_else(|| shown(&h))).collect()
    };
    let joined = |names: Vec<String>| names.iter().map(|k| styled_name_html(k)).collect::<Vec<_>>().join(" or ");
    match protocol(body, row, holder) {
        Some(Protocol::ForLoop) => return "the `for` loop's iterator".to_owned(),
        Some(Protocol::Try) => return "the `?` operator".to_owned(),
        // (D23: `let x = &mut v[0];`: x keeps the reference the indexing
        // made; with no place keeping it, the indexing is named.)
        Some(Protocol::Index) => {
            let names = keepers();
            // (D52: never the protocol's symbol, `([])`; the expression,
            // when the facts give it, is named above.)
            return if names.is_empty() { "the indexing".to_owned() } else { joined(names) };
        }
        _ => {}
    }
    if let Some(call) = callee.strip_prefix("closure ") { return format!("the closure passed to {}", styled_name_html(call)); }
    if protocol(body, row, holder) == Some(Protocol::Deref) || !operator.is_empty() && holder.ends_with("()") && operator.iter().all(|w| w == "an implicit dereference") {
        let names = keepers();
        return if names.is_empty() { String::new() } else { joined(names) };
    }
    if holder.ends_with("()") { return styled_name_html(callee); }
    let names = current_holders(table, body.function, holder, loans);
    let names: Vec<String> = names.iter().filter_map(|h| body.model.payload_holders.get(h).cloned().or_else(|| shown(h))).collect();
    if names.is_empty() { styled_name_html(&shown(holder).unwrap_or_else(|| holder.to_owned())) }
    else { names.iter().map(|n| styled_name_html(n)).collect::<Vec<_>>().join(" or ") }
}

/// sk1: the rows of `lane` where the loans a stroke states change: who
/// keeps an owner's loans (the holders `loan_keeper` names) or which loans
/// its value keeps borrowed, in the cells after consecutive rows, or what
/// a reference holds (its known contents). A stroke is cut there, so what
/// it states is true of every row it stands for (`x` lent to `y`, then
/// kept by `z = &mut y`, with no dot of `x`'s; `h.r = &t` storing into a
/// field of `h`).
fn loan_seams(body: &SingleBody, table: &StateTable, columns: &BodyColumns<'_>, place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint, lane: &str) -> Vec<usize> {
    let mut seams = Vec::new();
    if rap.is_ref() {
        let mut last: Option<BTreeSet<String>> = None;
        for (row, contents) in place.contents.range((lane.to_owned(), 0)..=(lane.to_owned(), usize::MAX)).map(|((_, r), c)| (*r, c)) {
            let Some(targets) = contents else { last = None; continue };
            let now = titles::reference_target_labels(targets);
            if last.as_ref().is_some_and(|l| *l != now) { seams.push(row); }
            last = Some(now);
        }
        return seams;
    }
    let column = place_column(body, place, rap);
    let mut last: Option<(BTreeSet<String>, BTreeSet<usize>)> = None;
    for ((_, row), cref) in place.cell_after.range((lane.to_owned(), 0)..=(lane.to_owned(), usize::MAX)) {
        let Some(cell) = resolve_cell(table, body.function, column, *cref).and_then(|o| o.cell.ok()) else { continue };
        let keepers: BTreeSet<String> = cell.lent.iter().filter_map(|lent| match loan_keeper(body, table, columns, lent, *row, lane, *row)? {
            Keeper::Place(h) | Keeper::Staged(h) | Keeper::Call(h) => Some(h),
            Keeper::Iterator => Some(String::new()),
            Keeper::Construct(w) => Some(w.to_owned()),
        }).collect();
        let held: BTreeSet<usize> = cell.holds.iter().copied()
            .filter(|&l| table.loan(body.function, l).is_some() && !table.static_data(body.function, l)).collect();
        let now = (keepers, held);
        if last.as_ref().is_some_and(|l| *l != now) { seams.push(*row); }
        last = Some(now);
    }
    seams
}

/// Whether a reference's stroke text says which kind of reference it is,
/// in this renderer's words ("holds an immutable reference", "is a mutable
/// reference to s").
fn states_reference_kind(title: &str, mutable: bool) -> bool {
    if mutable { title.contains(" mutable reference") || title.contains("mutable borrow from") }
    else { ["immutable reference", "shared reference", "immutable borrow from"].iter().any(|k| title.contains(k)) }
}

/// sk1: who keeps a loan of a place on a row: D2's region holder where the
/// loan has one, else the place or call its cell names (`Lent.holder`); the
/// hidden iterator of a `for` loop; the value being prepared for a binding
/// whose `let` hasn't finished on that row (S2); nothing for a compiler
/// temporary, or for a binding the stroke's path (`lane`) hasn't bound by
/// its last row (`until`): an arm's pattern binding before the fork, on
/// the trunk.
enum Keeper { Place(String), Staged(String), Call(String), Iterator, Construct(&'static str) }

fn loan_keeper(body: &SingleBody, table: &StateTable, columns: &BodyColumns<'_>, lent: &crate::facts::schema::Lent, row: usize,
    lane: &str, until: usize) -> Option<Keeper> {
    let info = table.loan(body.function, lent.loan);
    let holder = lent.holder.strip_prefix("closure ").unwrap_or(&lent.holder);
    if lent.iterator.is_some() && columns.column_in_body(body.function.body, holder).is_none() {
        return Some(Keeper::Iterator);
    }
    let holder = info.and_then(|i| i.region_holder.as_deref()).unwrap_or(holder);
    if let Some(callee) = holder.strip_suffix("()") {
        return (!callee.is_empty() && !callee.starts_with('<')).then(|| Keeper::Call(callee.to_owned()));
    }
    let name = body.model.payload_holders.get(holder).cloned().or_else(|| shown(holder))?;
    // (Bound by the stroke's last row: given its value (`Init`, a
    // parameter's entry, a `let`'s completion) on the stroke's path or on
    // an arm inside it, or its own latest cell there, on the lane or a lane
    // it forks from, holds a value on some path. A pattern's binding in a
    // sibling arm, or in an arm the trunk forks into later, isn't.)
    let place = body.model.places.get(holder);
    let mut lanes = vec![String::new()];
    for (i, _) in lane.match_indices('/') { lanes.push(lane[..i].to_owned()); }
    if !lane.is_empty() { lanes.push(lane.to_owned()); }
    let on_path = |leg: &str| lanes.iter().any(|l| l == leg) || lane.is_empty() || leg.starts_with(&format!("{lane}/"));
    let binds = |b: &crate::facts::draw_model::ModelBoundary| b.effects.contains(&crate::facts::draw_model::EffectKind::Init)
        || b.binds.is_some() || b.structure == "fn_entry";
    let holds_value = |p: &crate::facts::draw_model::PlaceModel| {
        let column = RowPlanColumn {
            name: &p.name, local: p.locals.iter().copied().next().filter(|_| p.locals.len() == 1),
            locals: (!p.locals.is_empty()).then_some(&p.locals), synthetic: None,
        };
        lanes.iter().any(|l| p.cell_after.range((l.clone(), 0)..=(l.clone(), until)).next_back()
            .and_then(|(_, cref)| resolve_cell(table, body.function, column, *cref)).and_then(|o| o.cell.ok())
            .is_some_and(|c| matches!(c.init, crate::facts::table::Init::Own | crate::facts::table::Init::Partly | crate::facts::table::Init::Maybe)))
    };
    // (A `let` still being finished holds it in the value it's preparing.)
    if place.is_some_and(|p| p.boundaries.iter().any(|b| b.staged.is_some_and(|sb| b.row <= row && row < sb.row))) {
        return Some(Keeper::Staged(name));
    }
    // (A scrutinee's loan before its arm's binding has it, or on another
    // arm: held by the match, D23.)
    if place.is_some_and(|p| p.boundaries.iter().any(binds)
        && !p.boundaries.iter().any(|b| binds(b) && b.row <= until && on_path(&b.leg)) && !holds_value(p)) {
        // (A `let … else`'s binding, drawn where the `let` finishes (D18):
        // on the lane that carries the loan, the path where the pattern
        // matched, it holds the loan from the match on.)
        let let_else = place.is_some_and(|p| body.let_else_stores.iter().any(|s| p.locals.contains(&s.local)));
        return body.scrutinee_loans.get(&lent.loan).map(|w| Keeper::Construct(w)).or_else(|| let_else.then(|| Keeper::Place(name.clone())));
    }
    Some(Keeper::Place(name))
}

/// sk1: the clauses an owner's stroke over `rows` (the rows it stands for,
/// the cells after each on `lane`) owes the loans live anywhere on it that
/// `title` doesn't state: every holder of a loan of it (OWN.C1) and every
/// place its own value keeps borrowed (OWN.C4), each named once.
#[allow(clippy::too_many_arguments)]
fn stroke_loan_lines(
    body: &SingleBody,
    table: &StateTable,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    lane: &str,
    rows: std::ops::Range<usize>,
    state: &Permission,
    title: &str,
) -> Vec<String> {
    use crate::svg_generator::hover_messages as hm;
    if rap.is_ref() { return Vec::new(); }
    let column = place_column(body, place, rap);
    let cell_at = |r: usize| {
        let cref = place.cell_after.get(&(lane.to_owned(), r))?;
        Some((r, resolve_cell(table, body.function, column, *cref)?.cell.ok()?))
    };
    // (Only cells in the stroke's own state: a stroke titled from its
    // parent's lane, an arm's entry on the path where a `let … else`'s
    // pattern doesn't match, must not take the other path's holders.)
    let in_state = |(_, c): &(usize, &crate::facts::table::Cell)| permission_of(Ok(*c)) == *state;
    let end = rows.end;
    let mut cells: Vec<(usize, &crate::facts::table::Cell)> = rows.filter_map(cell_at).filter(in_state).collect();
    // (A stroke whose rows have no cell on its lane, an arm's rows drawn on
    // the trunk, stands for the next cell in its state: its end row's.)
    if cells.is_empty() {
        cells.extend(cell_at(end).filter(in_state));
    }
    let me = rap.name();
    let mut lines = Vec::new();
    // (Each holder once, by its place: a field `h.r` and its struct `h`
    // are one holder, as the title's own naming of either is.)
    let (mut holders, mut calls, mut seen, mut named, mut some_paths) = (Vec::new(), Vec::new(), Vec::<String>::new(), false, false);
    let mut constructs: Vec<String> = Vec::new();
    for (row, cell) in &cells {
        some_paths |= cell.may_lend && !cell.lent.is_empty();
        for lent in &cell.lent {
            let (list, place, shown) = match loan_keeper(body, table, columns, lent, *row, lane, end) {
                Some(Keeper::Place(h)) => { let s = styled_name_html(&h); (&mut holders, h, s) }
                Some(Keeper::Staged(h)) => { let s = format!("the value being prepared for {}", styled_name_html(&h)); (&mut holders, h, s) }
                Some(Keeper::Call(c)) => { let s = styled_name_html(&c); (&mut calls, c, s) }
                Some(Keeper::Iterator) if title.contains("iterator") => { named = true; continue }
                Some(Keeper::Iterator) => (&mut holders, String::new(), "the `for` loop's iterator".to_owned()),
                Some(Keeper::Construct(w)) => (&mut constructs, String::new(), w.to_owned()),
                None => continue,
            };
            if hm::same_or_part(&place, me) { continue }
            if !place.is_empty() && hm::names_place(title, &place) { named = true; continue }
            if seen.iter().any(|p| hm::same_or_part(p, &place)) || list.contains(&shown) { continue }
            seen.push(place);
            list.push(shown);
        }
    }
    if !holders.is_empty() || !calls.is_empty() || !constructs.is_empty() {
        lines.push(hm::state_stays_borrowed_while(rap.name(), &holders, &calls, &constructs, named, some_paths));
    }
    let (mut lenders, mut named) = (Vec::new(), false);
    for (_, cell) in &cells {
        let infos: Vec<_> = cell.holds.iter().filter_map(|&l| table.loan(body.function, l)).collect();
        // (A reborrow's chain is said through its own lender, as
        // `staged_holds` says it.)
        let through: BTreeSet<usize> = infos.iter().flat_map(|i| i.made_through.iter().copied()).collect();
        // (D34: nor static data reborrowed through a constant's reference.)
        for info in infos.into_iter().filter(|i| !through.contains(&i.loan) && !table.static_data(body.function, i.loan)) {
            let shown = match info.source {
                "caller" => Some("the caller's value".to_owned()),
                // (A reborrow's lender `*r`, all of what r points to: that,
                // not r.)
                "borrow" | "untracked" if info.lender.strip_prefix('*').is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_alphanumeric() || c == '_')) =>
                    Some(format!("the data behind {}", styled_name_html(info.lender.trim_start_matches('*')))),
                _ => titles::display_loan_sources(table, body.function, rap.name(), &BTreeSet::from([info.loan]), columns)
                    .into_iter().next().flatten()
                    .or_else(|| (info.source == "temporary").then(|| argument_lender_words(body, info).or_else(|| temporary_lender_words(&info.lender)).unwrap_or_else(|| "a temporary".to_owned()))),
            };
            let Some(shown) = shown else { continue };
            let lender = info.lender.trim_start_matches('*');
            let place_lender = matches!(info.source, "borrow" | "untracked");
            if place_lender && hm::same_or_part(lender, me) { continue }
            if title.contains(&shown) || place_lender && hm::names_place(title, lender) { named = true }
            else if !lenders.contains(&shown) { lenders.push(shown) }
        }
    }
    if !lenders.is_empty() {
        lines.push(hm::state_value_keeps_borrowed(rap.name(), &lenders, named));
    }
    lines
}

/// sk1: `title` with `stroke_loan_lines`' clauses, as separate sentences (D20).
#[allow(clippy::too_many_arguments)]
fn with_stroke_loans(
    body: &SingleBody,
    table: &StateTable,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    lane: &str,
    rows: std::ops::Range<usize>,
    state: &Permission,
    title: String,
) -> String {
    let lines = stroke_loan_lines(body, table, columns, place, rap, lane, rows, state, &title);
    if lines.is_empty() { return title; }
    let mut title = title.trim_end_matches('.').to_owned();
    for line in lines { title.push_str(". "); title.push_str(&line); }
    title
}

/// The model's value-flow contents of a reference place's cell at `(leg,
/// row)` (a carried row: its cell's): `None` with no observation there,
/// `Some(None)` when the model doesn't know what it contains.
pub(super) fn reference_contents_at<'p>(place: &'p crate::facts::draw_model::PlaceModel, leg: &str, row: usize)
    -> Option<Option<&'p Vec<crate::facts::draw_model::ReferenceTarget>>> {
    let carried_from = place.carried.get(leg).and_then(|c| c.iter().find(|carried| carried.row == row)).map(|c| c.from);
    place.contents.get(&(leg.to_owned(), row))
        .or_else(|| carried_from.and_then(|from| place.contents.get(&(leg.to_owned(), from))))
        .map(Option::as_ref)
}

/// tr2: the holders an end's statement names (the census's holder role
/// and the producers' fallback agree on it): the holder acting at the end,
/// and the end's holders the facts prove held the loan or that its own
/// reference reached first (`direct_holders`, `via_call`), never one whose
/// type merely shares the loan's region.
pub(super) fn end_holder_names(body: &SingleBody, table: &StateTable, end: &crate::facts::draw_model::EndOccurrence) -> Vec<String> {
    let info = table.loan(body.function, end.loan);
    let mut out: Vec<String> = Vec::new();
    if let crate::facts::draw_model::EndEndpoint::Holder(p) = &end.endpoint { out.push(p.name.clone()); }
    out.extend(end.holders.iter().filter(|h| !h.unused_store && !h.through_referent
        && (h.proven || info.is_some_and(|i| i.direct_holders.contains(&h.place.name) || i.via_call.contains(&h.place.name))))
        .map(|h| h.place.name.clone()));
    out.retain(|h| !h.starts_with('<'));
    let mut seen = BTreeSet::new();
    out.retain(|h| seen.insert(h.clone()));
    out
}

/// tr2: a reference stored through another one (`*el = &t1`, `*q = &v`)
/// is kept in what that one points to on the store's row, by the model's
/// reference contents: the reference it is stored through and those
/// targets (`refs`, an element of it; `z`). `None` for a destination that
/// isn't reached through a reference, or whose referent the model doesn't
/// know (a caller's value, a constant).
pub(super) fn deref_store_targets<'a>(body: &'a SingleBody, holder: &str, row: usize)
    -> Option<(String, Vec<&'a crate::facts::draw_model::ReferenceTarget>)> {
    let (base, targets) = reference_targets(body, holder, row)?;
    if targets.iter().any(|t| t.caller || t.constant) { return None; }
    Some((base, targets))
}

/// tr2: what the reference `holder` dereferences (`*r`) points to on `row`,
/// by the model's reference contents (a caller's value and a constant
/// included).
pub(super) fn reference_targets<'a>(body: &'a SingleBody, holder: &str, row: usize)
    -> Option<(String, Vec<&'a crate::facts::draw_model::ReferenceTarget>)> {
    let deref = holder.starts_with('*') || holder.starts_with("(*");
    if !deref { return None; }
    let base = contract::root_of(holder);
    let place = body.model.places.get(&base).or_else(|| body.model.places.values().find(|p| p.name == base))?;
    // (What it points to on the row, else on its latest row before it.)
    let at = place.contents.iter().filter(|((_, r), c)| *r <= row && c.is_some()).map(|((_, r), _)| *r).max()?;
    let mut targets: Vec<&crate::facts::draw_model::ReferenceTarget> = Vec::new();
    for t in place.contents.iter().filter(|((_, r), _)| *r == at).filter_map(|(_, c)| c.as_ref()).flatten() {
        if t.place.name == base { return None; }
        if !targets.iter().any(|o| o.place.name == t.place.name && o.element == t.element && o.within == t.within) { targets.push(t); }
    }
    (!targets.is_empty()).then_some((base, targets))
}

/// K3 (lfG1, G5): the lenders a holder's one reference can refer to where
/// several of its loans end together on `row` (each a `LoanEnds` of a live
/// holder `holder`): a reference holder holds one reference, so loans of
/// distinct lenders ending in it are alternatives (`q = &d; if .. { q = &e }`,
/// `pick(&a, &b)`); so are loans of a non-reference holder that it holds
/// only through one reborrow made from all of them (`v.push(&*r)` with `r`
/// from `choose(&mut a, &b)`, the loan's `made_through`). A loan it holds
/// through another (a reborrow chain) is no alternative. Fewer than two:
/// empty, and each end names its lender. `flow_only`: only where the MIR
/// value flow decides (a release arrow's title keeps its proofs otherwise).
fn possible_lenders(body: &SingleBody, table: &StateTable, holder: &str, holder_is_ref: bool, row: usize, flow_only: bool) -> Vec<String> {
    use crate::facts::draw_model::{EndReason, EndWhy};
    let ends: Vec<&crate::facts::draw_model::EndOccurrence> = body.model.ends.iter()
        .filter(|e| e.row == row && e.reason == EndReason::LoanEnds
            // (Ended by the holder's last use, not by a store into it: `h.r =
            // &t; h.r = &u;` replaces one reference with the next.)
            && e.holders.iter().any(|h| h.place.name == holder && h.live && !h.through_referent && h.last_use.is_none_or(|l| l == row)
                && !h.reassigned_here && !h.repointed_away)
            // (Nor kept by the holder's lifetime alone, D2, after its field
            // was given another value, `o.inner = mk(&t)`: what it refers
            // to then is known.)
            && !e.why.iter().any(|w| matches!(w, EndWhy::Overwritten(_) | EndWhy::Replaced(_) | EndWhy::Unused(_) | EndWhy::Region(_))))
        .collect();
    // (Where the state table says what the holder keeps borrowed just
    // before the end, flow-sensitively, `Cell::holds`, and that is one of
    // the ending loans, the holder holds that one: no alternative.)
    let ending: BTreeSet<usize> = ends.iter().map(|e| e.loan).collect();
    // (Only where the paths have joined: an end inside one arm, the `None`
    // arm of a match whose guard ran `r = &s`, reaches another arm's loan by
    // the borrow checker's edges alone, which the flow follows too.)
    if ends.iter().any(|e| e.path.is_some() || e.conditional) { return Vec::new(); }
    let held_one = ends.iter().flat_map(|e| e.holders.iter().filter(|h| h.place.name == holder)).any(|h| {
        let CellRef::Point(point) = h.before else { return false };
        let col = RowPlanColumn { name: &h.place.name, local: Some(rustc_middle::mir::Local::from_usize(h.place.local)), locals: None, synthetic: None };
        table.row_plan_cell(body.function, col, point).and_then(|obs| obs.cell.ok())
            .is_some_and(|c| c.holds.iter().filter(|l| ending.contains(l)).count() == 1)
    });
    if held_one { return Vec::new(); }
    // (What the holder's slot can contain there, by MIR value flow, where
    // every reaching value is a borrow made in this body: decisive.)
    let contents: BTreeSet<usize> = ends.iter().flat_map(|e| e.holders.iter().filter(|h| h.place.name == holder))
        .filter_map(|h| h.contents.as_ref()).flatten().copied().collect();
    if !contents.is_empty() {
        // (An ending loan the flow didn't reach, issued only on some path,
        // `1 => q = &e`, is one more alternative; one issued on every path
        // is no alternative: the holder was given another value since, `(m1,
        // m2) = (m2, m1)`, and the borrow checker keeps it by lifetime alone.)
        let missing: BTreeSet<usize> = ends.iter().map(|e| e.loan).filter(|l| !contents.contains(l)).collect();
        if !missing.is_empty() { return Vec::new(); }
        // (Where the flow reaches every ending loan, a holder the end facts
        // prove holds one, `proven`, holds that one: a match guard's
        // `r = &s` reaches the `None` arm only by the borrow checker's edge
        // past the guard, which the flow follows too.)
        if missing.is_empty() && ends.iter().any(|e| e.holders.iter().any(|h| h.place.name == holder && h.proven)) { return Vec::new(); }
        // (A release arrow's title is hedged only where the flow itself
        // misses a loan issued on one path, `1 => q = &e`: the flow can also
        // follow a match guard's edge the program never takes.)
        if flow_only && missing.is_empty() { return Vec::new(); }
        let mut lenders: Vec<String> = Vec::new();
        for info in contents.iter().chain(&missing).filter_map(|&l| table.loan(body.function, l)) {
            // (Only a place the student can write: never MIR's `(o as Some).0`.)
            if info.lender.contains(" as ") || info.lender.starts_with('(') { return Vec::new(); }
            let words = match info.lender.strip_prefix('*') {
                Some(r) => format!("the data behind {}", styled_name_html(r)),
                None => styled_name_html(&info.lender),
            };
            if !lenders.contains(&words) { lenders.push(words); }
        }
        return if lenders.len() > 1 { lenders } else { Vec::new() };
    }
    // (Without the flow's contents, a holder the end facts prove holds one
    // of the loans, `proven`, holds that one: in `match y { Some(_) if { r =
    // &s; .. } => .., Some(_) => r }` r refers to s in the second arm, and
    // t's loan reaches it only by the borrow checker's edge past the guard.)
    if ends.iter().any(|e| e.holders.iter().any(|h| h.place.name == holder && h.proven)) { return Vec::new(); }
    if flow_only { return Vec::new(); }
    // (Only loans the holder was given, by a drawn borrow into it: a loan
    // tied to it by a signature alone, `only_return(&mut slot, &b)`, which
    // stores nothing in slot, is no alternative of what it refers to, D2.)
    let given = |l: usize| body.model.arrow_records.iter().any(|r| r.loan == Some(l)
        && matches!(&r.arrow, Arrow::Borrow { holder: h, .. } if h.trim_start_matches('*') == holder));
    let loans: BTreeSet<usize> = ends.iter().map(|e| e.loan).filter(|&l| given(l)).collect();
    // (A loan the holder reaches through another one's lender, a reference
    // to a reference, `let c = &b` with `b = &a`: c refers to b, not to a.)
    let lenders_held: BTreeSet<usize> = loans.iter().copied().filter(|&l| {
        let Some(info) = table.loan(body.function, l) else { return false };
        loans.iter().filter(|&&o| o != l).filter_map(|&o| table.loan(body.function, o))
            .any(|other| !other.lender.is_empty() && info.holders.iter().any(|h| *h == other.lender.trim_start_matches('*')))
    }).collect();
    let through: BTreeSet<usize> = loans.iter().filter_map(|&l| table.loan(body.function, l)).flat_map(|i| i.made_through.iter().copied())
        .chain(lenders_held).collect();
    // (A field's value can be replaced through its parent, `o.inner =
    // mk(&t)`, which no holder records: there only loans issued on
    // exclusive paths are alternatives.)
    let field = holder.contains(['.', '[']);
    let exclusive = |set: &BTreeSet<usize>| set.iter().filter_map(|&a| table.loan(body.function, a).map(|i| (a, i)))
        .all(|(a, i)| set.iter().filter(|&&b| b != a).filter_map(|&b| table.loan(body.function, b)).all(|j| i.alternative_to(j)));
    let lenders_of = |set: &BTreeSet<usize>| -> Vec<String> {
        if field && !exclusive(set) { return Vec::new(); }
        let mut lenders: Vec<String> = Vec::new();
        for e in ends.iter().filter(|e| set.contains(&e.loan)) {
            let projected = table.loan(body.function, e.loan).and_then(|i| i.projected.as_ref());
            let words = match &e.lender {
                _ if projected.is_some() => crate::svg_generator::hover_messages::projected_place_html(projected.expect("checked")),
                Some(Lender::Column(l) | Lender::Deref(l)) if l.contains(" as ") || l.starts_with('(') => return Vec::new(),
                Some(Lender::Column(l)) => styled_name_html(l),
                Some(Lender::Deref(l)) => format!("the data behind {}", styled_name_html(l)),
                _ => return Vec::new(),
            };
            if !lenders.contains(&words) { lenders.push(words); }
        }
        if lenders.len() > 1 { lenders } else { Vec::new() }
    };
    // (A reference holder: the loans it holds directly or through a call.)
    if holder_is_ref {
        let alternatives: BTreeSet<usize> = loans.difference(&through).copied().collect();
        let lenders = lenders_of(&alternatives);
        if !lenders.is_empty() { return lenders; }
    }
    // (Any holder: loans issued on exclusive paths, `if c { out.push(&a[0]) }
    // else { out.push(&b[0]) }`: one of them at most is in it.)
    let direct: BTreeSet<usize> = loans.difference(&through).copied().collect();
    if direct.len() > 1 && exclusive(&direct) {
        let lenders = lenders_of(&direct);
        if !lenders.is_empty() { return lenders; }
    }
    // (Any holder: the loans one reborrow it holds was made from.)
    for (_, info) in table.loans(body.function).filter(|(_, info)| info.holders.iter().any(|h| h == holder)) {
        let made: BTreeSet<usize> = info.made_through.iter().copied().filter(|l| loans.contains(l)).collect();
        if made.len() == info.made_through.len() {
            let lenders = lenders_of(&made);
            if !lenders.is_empty() { return lenders; }
        }
    }
    Vec::new()
}

/// K10/K3 (lfG1): the loans a holder's value can carry, as the fact layer
/// records them (`LoanInfo::holders`: stored in it, copied or moved into it,
/// or given to it by a call's result), less the loans it carries only
/// through another of them (`made_through`, a reborrow chain). Static data
/// counts (`longest(s.as_str(), "xyz")` may refer to either). One loan: whatever the holder refers to is that loan's.
///
/// Empty where the holder may refer to constant data, which has no loan
/// (`longest(s1.as_str(), "xyz")`), or where something other than an
/// assignment the facts trace could change what the holder refers to: a mutable borrow of the holder or of
/// a place it is part of (`point(&mut hold, &t)`, `rh = &mut hold; rh.r =
/// &t`, `o.take()`), whose stores the holders don't list.
fn holder_loans(table: &StateTable, function: FunctionStart, holder: &str) -> BTreeSet<usize> {
    let root = holder.split(['.', '[']).next().unwrap_or(holder);
    if table.may_refer_to_constant(function, root) { return BTreeSet::new(); }
    if table.loans(function).any(|(_, info)| info.kind != "shared" && info.columns.iter().any(|c| c == holder || c == root)) {
        return BTreeSet::new();
    }
    let all: BTreeSet<usize> = table.loans(function)
        .filter(|(_, info)| info.holders.iter().any(|h| h == holder))
        .map(|(id, _)| id).collect();
    let through: BTreeSet<usize> = all.iter().filter_map(|&id| table.loan(function, id)).flat_map(|i| i.made_through.iter().copied()).collect();
    all.difference(&through).copied().collect()
}

/// K1 (lfG1, `reference_held_inside`): the words for the
/// reference a column holds but isn't, when every loan is taken through it
/// (the loans' `through`, from MIR's borrowed place: `*k1` in a Box, `k[_]`
/// in an array). None for a reference column, a field (it has a column of
/// its own), or a loan of the column itself.
fn held_reference_in(table: &StateTable, function: FunctionStart, is_ref: bool, name: &str, loans: impl IntoIterator<Item = usize>) -> Option<String> {
    if is_ref { return None; }
    let mut words = None;
    for id in loans {
        let info = table.loan(function, id)?;
        let through = info.through.as_deref()?;
        if !info.lender.starts_with('*') { return None; }
        let root = through.trim_start_matches('*');
        let element = root.strip_prefix(name).is_some_and(|rest| rest.starts_with('['));
        let w = if element { format!("a reference in {}", styled_name_html(name)) }
            else if root == name && through.starts_with('*') { format!("the reference in {}", styled_name_html(name)) }
            else { return None };
        if words.as_ref().is_some_and(|x| *x != w) { return None; }
        words = Some(w);
    }
    words
}

/// K2 (lfG1, D23): the place that keeps a reference stored into a field
/// reached through another reference, `rh.r = &t` with `rh = &mut hold`:
/// `hold.r`, by the model's reference contents of `rh` on `row` (one target,
/// a whole place, not a caller's value or a constant). None for any other
/// holder.
fn field_keeper(body: &SingleBody, holder: &str, row: usize) -> Option<String> {
    let holder = holder.strip_prefix("(*").and_then(|h| h.split_once(')')).map_or_else(|| holder.to_owned(), |(root, rest)| format!("{root}{rest}"));
    let (root, rest) = holder.split_once('.')?;
    let (_, targets) = reference_targets(body, &format!("*{root}"), row)?;
    let [target] = targets.as_slice() else { return None };
    if target.caller || target.constant || target.element || target.within { return None; }
    Some(format!("{}.{rest}", target.place.name))
}

/// tr2: how a lend names the reference `deref_store_targets` finds: "the
/// reference stored in z through q", "… in an element of refs through el".
fn deref_store_words(body: &SingleBody, holder: &str, row: usize) -> Option<String> {
    let (base, targets) = deref_store_targets(body, holder, row)?;
    let owned: Vec<crate::facts::draw_model::ReferenceTarget> = targets.into_iter().cloned().collect();
    let labels = titles::reference_target_labels(&owned);
    Some(format!("the reference stored in {} through {}", labels.into_iter().collect::<Vec<_>>().join(" or "), styled_name_html(&base)))
}

fn stored_reference_title(place: &crate::facts::draw_model::PlaceModel, leg: &str, row: usize) -> Option<String> {
    let carried = place.carried.get(leg).and_then(|c| c.iter().find(|c| c.row == row)).map(|c| c.from);
    let mut clauses = Vec::new();
    if let Some(targets) = place.iterator_contents.get(&(leg.to_owned(), row))
        .or_else(|| carried.and_then(|from| place.iterator_contents.get(&(leg.to_owned(), from)))) {
        let targets = titles::reference_target_labels(targets);
        clauses.push(format!("{} is an iterator over {}", styled_name_html(&place.name),
            targets.into_iter().collect::<Vec<_>>().join(" or ")));
    }
    if let Some(stored) = place.carried_contents.get(&(leg.to_owned(), row))
        .or_else(|| carried.and_then(|from| place.carried_contents.get(&(leg.to_owned(), from)))) {
        clauses.extend(stored.iter().map(|component| {
            let targets = titles::reference_target_labels(&component.targets);
            format!("{}reference stored in {} {} {}", if component.optional { "When present, the " } else { "The " }, styled_name_html(&component.component.name),
                if targets.len() == 1 { "refers to" } else { "can refer to" },
                targets.into_iter().collect::<Vec<_>>().join(" or "))
        }));
    }
    (!clauses.is_empty()).then(|| clauses.join(". "))
}

/// Cell-driven stroke title via the shared `titles::planned_segment` path.
#[allow(clippy::too_many_arguments)]
/// S2: what a `let` binding's value is, as its staged value says it ("owns
/// a resource"; nothing for a plain value) and as the binding gets it.
fn binding_value(rap: &ResourceAccessPoint, copy: bool) -> (Option<&'static str>, String) {
    let n = styled_name_html(rap.name());
    if rap.is_ref() {
        if rap.is_mutref() { (Some("is a mutable reference"), format!("{n} holds a mutable reference")) }
        else { (Some("is a shared reference"), format!("{n} holds a shared reference")) }
    } else if copy {
        (Some("is a copyable value"), format!("{n} is bound to a copyable value"))
    } else if rap.holds_value() {
        (None, format!("{n} holds a value"))
    } else {
        (Some("owns a resource"), format!("{n} acquires ownership of a resource"))
    }
}

/// S2: what a staged value that holds references (not a reference itself)
/// keeps borrowed, as "holds references to s": its cell's loans, each said
/// by its lender (a reborrow through its own).
fn staged_holds(table: &StateTable, function: FunctionStart, rap: &ResourceAccessPoint, cell: Option<&crate::facts::table::Cell>) -> Option<String> {
    let cell = cell.filter(|c| !rap.is_ref() && !c.holds.is_empty())?;
    let infos: Vec<_> = cell.holds.iter().filter_map(|&l| table.loan(function, l)).collect();
    let through: BTreeSet<usize> = infos.iter().flat_map(|i| i.made_through.iter().copied()).collect();
    let mut names: Vec<String> = Vec::new();
    for info in infos.iter().filter(|i| !through.contains(&i.loan)) {
        let name = match info.source {
            "caller" => "the caller's value".to_owned(),
            "static" => "static data".to_owned(),
            "temporary" => "a temporary".to_owned(),
            // (A reborrow's lender `*r`: what r points to, not r.)
            _ => {
                let root = styled_name_html(info.lender.trim_start_matches('*').split(['.', '[']).next().unwrap_or(&info.lender));
                if info.lender.starts_with('*') { format!("the data behind {root}") } else { root }
            }
        };
        if !names.contains(&name) { names.push(name); }
    }
    // (A value that needs drop owns a resource besides, INIT.R1.)
    let owns = table.place_value_type(function, rap.name(), &BTreeSet::new()).is_some_and(|t| t.resource);
    (!names.is_empty()).then(|| format!("{}holds references to {}", if owns { "owns a resource and " } else { "" }, names.join(" and ")))
}

/// intK (D36 follow-up): whether a stroke at `row` on `leg` follows an
/// arm's entry join (a let-chain's `else`, entered from each test that
/// fails) where some way in leaves the place whole, with no effect of the
/// place's on the lane in between. A part the arm's cell says was moved out
/// was moved on some ways in only: the arm's cell can't tell its incoming
/// edges apart, the join's own do.
fn entry_join_maybe(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, rap: &ResourceAccessPoint,
    leg: &str, row: usize, lane_of: &dyn Fn(&str, usize) -> String) -> bool {
    let column = place_column(body, place, rap);
    place.boundaries.iter().filter(|b| b.entry && b.merge && !b.imaginary && b.row <= row && lane_of(&b.leg, b.row) == leg)
        .max_by_key(|b| b.row)
        .filter(|b| !place.boundaries.iter().any(|o| !o.effects.is_empty() && o.row >= b.row && o.row <= row && lane_of(&o.leg, o.row) == leg))
        .is_some_and(|b| b.entering.iter().any(|p| table.row_plan_cell(body.function, column, *p)
            .and_then(|o| o.cell.ok()).is_some_and(|c| c.init == crate::facts::table::Init::Own && !titles::has_partial_move(c))))
}

/// cn2 F1 (`JoinWhy`, D18's follow-up): why the place may hold nothing on
/// a stroke from `row` in a "maybe" state: the cause its join or merge
/// records (`moved`, `unassigned`, `imaginary`), from the incoming paths'
/// cells there (`ModelBoundary::merge_cause`, or the branch's join cell),
/// where the stroke runs on from that join with no effect of the place in
/// between. The stroke's text and the contract's OWN.C3 both read it.
pub(super) fn join_why(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, rap: &ResourceAccessPoint,
    row: usize, state: &Permission) -> Option<&'static str> {
    if state.init != "maybe" || rap.is_ref() { return None; }
    let join = place.boundaries.iter().filter(|b| b.row <= row && (b.structure == "join" || b.merge)).max_by_key(|b| b.row)?;
    // (Nothing of the place's own happens between the join and the stroke.)
    if place.boundaries.iter().any(|b| b.row > join.row && b.row <= row
        && b.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Move | Fx::Repoint | Fx::Drop))) { return None; }
    // (A loop's head, where a later time round comes back: maybe moved where
    // the loop's body moves the place, else not yet given a value, as the
    // head's own dot says, `event_dot_loop_head_maybe_*`.)
    if let Some(lp) = join.looped.as_ref().filter(|_| join.structure == "join" && join.changed && join.branch.is_none()) {
        let moves = place.boundaries.iter().any(|o| o.row >= lp.head && o.row <= lp.end && o.effects.contains(&Fx::Move));
        if moves { return Some("moved"); }
        // (Entered without one: what last left it empty above the loop, a
        // move, or no assignment at all.)
        let above = place.boundaries.iter().filter(|o| o.row < lp.head && o.effects.iter().any(|e| matches!(e, Fx::Move | Fx::Init)))
            .max_by_key(|o| o.row);
        return match above {
            Some(o) if o.effects.contains(&Fx::Move) => Some("moved"),
            Some(_) => None,
            None => Some("unassigned"),
        };
    }
    join.merge_cause.or_else(|| {
        let branch = *body.branch_hirs.get(join.branch.as_ref()?)?;
        let jc = table.join_cell(body.function.body, branch, rap)?;
        (jc.cell.init == crate::facts::table::Init::Maybe).then_some(jc.cell.cause).flatten()
    })
}

#[allow(clippy::too_many_arguments)]
fn stroke_title(
    body: &SingleBody,
    vd: &VisualizationData,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &str,
    row: usize,
    state: &Permission,
    shown_state: &State,
    lane_of: &dyn Fn(&str, usize) -> String,
    source: Option<&str>,
    entering: bool,
    gives_value: bool,
    through: usize,
) -> String {
    let title = stroke_title_inner(body, vd, columns, place, rap, leg, row, state, shown_state, lane_of, source, entering, gives_value, through);
    // (cn2 F1: a stroke that runs on from a join whose incoming paths say
    // why the place may hold nothing says so, as the join's dot does,
    // instead of only that the borrow checker can't prove it holds one.)
    let vague = crate::svg_generator::hover_messages::state_maybe(rap.name(), None);
    match join_why(body, &vd.state_table, place, rap, row, state).filter(|c| matches!(*c, "moved" | "unassigned")) {
        Some(cause) if title.contains(&vague) =>
            title.replacen(&vague, &crate::svg_generator::hover_messages::state_maybe(rap.name(), Some(cause)), 1),
        _ => title,
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_title_inner(
    body: &SingleBody,
    vd: &VisualizationData,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &str,
    row: usize,
    state: &Permission,
    shown_state: &State,
    lane_of: &dyn Fn(&str, usize) -> String,
    source: Option<&str>,
    entering: bool,
    gives_value: bool,
    through: usize,
) -> String {
    let table = &vd.state_table;
    // (sk1: the rows the stroke stands for, `row..through`, or `row` alone.)
    let rows = row..through.max(row + 1);
    // S2: an arm's lane (and its connector to the join) before the `let`
    // finishes carries the arm's value, which the binding gets at the join
    // (D1's staging); so does the checked path's line over a row inside the
    // initializer that never runs (the only line before a block's or a
    // loop's `let` finishes).
    {
        let dead = table.segment_never_runs(body.function, row);
        let staged = place.boundaries.iter().filter_map(|b| b.staged.map(|sb| (b.row, sb)))
            .find(|(from, sb)| *from <= row && row < sb.row);
        if let Some((_, sb)) = staged {
            let copy = table.place_value_type(body.function, rap.name(), &place.locals).is_some_and(|t| t.copy);
            // (What the arm's reference refers to, as the binding's would say.)
            let kind = if rap.is_mutref() { "mutable" } else { "shared" };
            // (cn2 F6: what the span's own cell refers to first, as the
            // contract reads it.)
            let own_rows = rows.clone().any(|r| reference_contents_at(place, leg, r).is_some());
            let what = match (if own_rows { None } else { span_lenders(body, table, place, rap, leg, row, state) })
                .or_else(|| reference_lenders_over(body, table, place, rap, leg, rows.clone(), columns)) {
                Some(lenders) if lenders.len() == 1 => Some(format!("is a {kind} reference to {}", lenders.first().expect("one"))),
                Some(lenders) => Some(format!("is a {kind} reference to {}", lenders.into_iter().collect::<Vec<_>>().join(" or "))),
                None => staged_holds(table, body.function, rap,
                        stroke_cell(body, table, place, rap, leg, row, state, lane_of, source, entering, gives_value).and_then(|o| o.cell.ok()))
                    .or_else(|| binding_value(rap, copy).0.map(str::to_owned)),
            };
            let title = crate::svg_generator::hover_messages::staged_binding_value(rap.name(), staged_pattern(body, sb), what.as_deref(), sb.init);
            return if dead { titles::unreachable_title(true, &title) } else { title };
        }
    }
    let obs = stroke_cell(body, table, place, rap, leg, row, state, lane_of, source, entering, gives_value);
    let entry_maybe = entry_join_maybe(body, table, place, rap, leg, row, lane_of);
    let hedged: Option<crate::facts::table::Cell> = obs.and_then(|o| o.cell.ok()).filter(|c| entry_maybe && titles::has_partial_move(c)).map(|c| {
        let mut c = c.clone();
        c.may = true;
        c.unnamed_maybe = true;
        if let Some(parts) = c.parts.as_mut() {
            let moved = std::mem::take(&mut parts.moved);
            parts.maybe.extend(moved);
            parts.maybe.sort();
            parts.maybe.dedup();
        }
        c
    });
    let obs = match (&hedged, obs) { (Some(c), Some(o)) => Some(o.with_cell(c)), (_, o) => o };
    let unique_capture = rap.is_ref() && state.mutable
        && obs.and_then(|o| o.cell.ok()).is_some_and(|cell| cell.lent.iter().any(|loan| LoanKind::from_fact(loan.kind) == LoanKind::Unique));
    let mut title = if unique_capture {
        let n = styled_name_html(rap.name());
        format!("{n} is uniquely borrowed by the closure. The closure can write through its captured reference to {n}; other code cannot use {n} while this borrow is live")
    } else if let Some(obs) = obs {
        let unreached = vd
            .approx_notes
            .iter()
            .any(|note| matches!(note, ApproxNote::UnreachedValue { hash } if hash == rap.hash()));
        let captures = table.closure_captures(body.function, rap.name()).unwrap_or(0);
        let cell_opt = obs.cell.ok();
        let fallback = |st: &State, _with_row: bool| {
            titles::model_owner_fallback_title(rap, st, captures, cell_opt)
        };
        let mut side = SideFacts::for_model(unreached, &fallback);
        side.protocol_calls = Some(&body.protocol_calls);
        let arm = !leg.is_empty();
        titles::planned_segment(
            rap,
            table,
            Some(body.function),
            Some(row),
            shown_state.clone(),
            obs.cell,
            arm,
            false,
            columns,
            &side,
            &|name| obs.related(name),
        )
        .map(|(_, t)| t)
        .filter(|t| !t.is_empty())
        .or_else(|| {
            let cell = obs.cell.ok()?;
            (cell.init == crate::facts::table::Init::Partly)
                .then(|| titles::partly_moved_cell_title(rap, table, body.function, row, cell, &|n| obs.related(n)))
                .flatten()
        })
        .unwrap_or_else(|| fallback_permission_title(rap, state))
    } else if state.init == "maybe" && !rap.is_ref() {
        // (OWN.C3, mf7: a stroke with no cell of its own, a connector into
        // or out of an arm, says why the place may hold nothing, from the
        // first cell its leg observes over its rows.)
        let col = place_column(body, place, rap);
        let cause = rows.clone().find_map(|r| place.cell_after.get(&(leg.to_owned(), r))
            .and_then(|cref| resolve_cell(table, body.function, col, *cref)))
            .and_then(|o| o.cell.ok()).filter(|c| c.init == crate::facts::table::Init::Maybe).and_then(|c| c.cause);
        crate::svg_generator::hover_messages::state_maybe(rap.name(), cause)
    } else {
        fallback_permission_title(rap, state)
    };
    // (After an entry join some way into which leaves the place whole, the
    // arm's cell's parts are one way's: a part may have been moved, as the
    // join's mark says, never the definite sentence, D36.)
    if hedged.is_some() { title = crate::svg_generator::hover_messages::state_unnamed_part(rap.name(), true); }
    // (OWN.C3, mf7: a maybe stroke over rows whose leg's cells say every
    // path that runs moved the place, only borrow checking counting one
    // that didn't, says so.)
    if state.init == "maybe" && !rap.is_ref() && !title.contains("borrow checker") {
        let col = place_column(body, place, rap);
        let checked = (row..=through.max(row)).find_map(|r| place.cell_after.get(&(leg.to_owned(), r))
            .and_then(|cref| resolve_cell(table, body.function, col, *cref)))
            .and_then(|o| o.cell.ok()).is_some_and(|c| c.borrowck_maybe && matches!(c.init, crate::facts::table::Init::Maybe | crate::facts::table::Init::Moved) && c.cause != Some("unassigned"));
        if checked {
            let n = styled_name_html(rap.name());
            title = format!("{n} was moved out on every path that runs here, but the borrow checker also counts a path that leaves it holding a value, so {n} can't be used here");
        }
    }
    for branch in place.join_cells.iter().filter(|((l, r), _)| *r == row && lane_of(l, row) == leg).flat_map(|(_, branches)| branches) {
        if let Some(jc) = table.join_cell(body.function.body, *branch, rap) {
            if jc.runtime_init == Some(crate::facts::table::Init::Own) && !titles::has_partial_move(&jc.cell) {
                // (A stroke whose checked state isn't own, the borrow
                // checker's merge with a path that never runs: that path
                // doesn't leave the place initialized.)
                title.push_str(&join_reason(rap.name(), jc, state.init == "own"));
            }
        }
    }
    // OWN.C5: what a closure it owns captured, and how (rustc's capture
    // analysis), not only how many values it holds.
    if rap.is_closure() && state.init == "own" && !state.partial {
        let list = table.closure_capture_list(body.function, rap.name());
        if !list.is_empty() {
            let items: Vec<Option<String>> = list.iter().map(|(place, how)| Some(format!("{} {how}", styled_name_html(place)))).collect();
            title.push_str(&format!(". The closure captures {}", crate::svg_generator::hover_messages::place_list(&items, "and")));
        }
    }
    if !rap.is_ref() && state.init == "own" && !state.partial {
        if let Some(contents) = stored_reference_title(place, leg, row) {
            title.push_str(". ");
            title.push_str(&contents);
        }
    }
    // (A stroke none of whose rows has contents on its lane, an arm's
    // first rows, holds what the observation its state is read from holds:
    // `stroke_cell`'s latest one on its source leg.)
    let observed = || {
        let source = source?;
        if rows.clone().any(|r| reference_contents_at(place, leg, r).is_some()) { return None; }
        let col = place_column(body, place, rap);
        let (key, _) = place.cell_after.iter().filter(|((l, r), _)| l == source && *r <= row).max_by_key(|((_, r), _)| *r)
            .filter(|(_, cref)| resolve_cell(table, body.function, col, **cref).is_some_and(|o| permission_of(o.cell) == *state))?;
        let labels = titles::reference_target_labels(place.contents.get(key)?.as_ref()?);
        (!labels.is_empty()).then_some(labels)
    };
    // (cn2 F6: what its rows' contents say, else what the span's own cell
    // refers to, as the contract reads them.)
    let own_rows = rows.clone().any(|r| reference_contents_at(place, leg, r).is_some());
    let title = match (if own_rows { None } else { span_lenders(body, table, place, rap, leg, row, state) })
        .or_else(|| reference_lenders_over(body, table, place, rap, leg, rows.clone(), columns)).or_else(observed) {
        Some(lenders) => format!("{title}. {}", titles::reference_lender_title(rap, &lenders)),
        // (A reference's stroke says which kind it is, REF.R1, where its
        // other clauses don't: "y is mutably borrowed by z" doesn't.)
        None if rap.is_ref() && !states_reference_kind(&title, rap.is_mutref()) =>
            format!("{}. {}", title.trim_end_matches('.'), binding_value(rap, false).1),
        None => title,
    };
    let title = with_stroke_loans(body, table, columns, place, rap, leg, rows, state, title);
    if table.segment_never_runs(body.function, row) {
        titles::unreachable_title(true, &title)
    } else {
        title
    }
}

/// A move on an exiting path contributes no state to the continuation.
/// `others_init`: the paths into the join without the assignment leave
/// the place initialized in the drawn (checked) state.
fn join_reason(name: &str, jc: &crate::facts::table::JoinCell, others_init: bool) -> String {
    let n = styled_name_html(name);
    let mut reason = if jc.change.replaces_moved {
        format!(". On paths that moved out of {n} and reach here, an assignment provides a replacement")
    } else if jc.change.writes_on_all_paths {
        format!(". An assignment initializes {n} on every path that reaches this point")
    } else if jc.change.wrote && others_init {
        format!(". On a path with an assignment, {n} holds the assigned value; the other incoming paths leave it initialized")
    } else if jc.change.wrote {
        format!(". On a path with an assignment, {n} holds the assigned value")
    } else { String::new() };
    if !jc.leaving_moves.is_empty() {
        // Several move sites can belong to one arm, so their count does
        // not prove how many source branches moved the value.
        reason.push_str(&format!(". A branch that moved {n} {} before this join",
            if jc.leaving_moves.iter().all(|returns| *returns) { "returned" } else { "left" }));
    } else if jc.has_leaving_paths {
        reason.push_str(". A branch exits without reaching this join; it contributes no value here");
    }
    reason
}

/// Display name of a fact place: a call result `f()` reads as `f`.
fn shown(name: &str) -> Option<String> {
    if name.starts_with('<') || name.starts_with('_') && name[1..].chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(name.trim_end_matches("()").trim_start_matches('*').to_owned())
}

/// A transfer's destination as the source writes it: a write through a
/// reference, `**pp = s4`, stores into the place `**pp` points to, not
/// into `pp` (the column `shown` draws it on).
fn destination(name: &str) -> Option<String> {
    let column = shown(name)?;
    Some(if name.starts_with('*') { format!("{}{column}", &name[..name.len() - name.trim_start_matches('*').len()]) } else { column })
}

/// Renders a `Note`-kind annotation's `ExternalEvent` via `hover_messages`.
/// `typed`: the column's MIR-typed sentence arguments (a `ManuallyDrop`
/// or another type without drop glue holds a value: nothing is dropped).
fn note_annotation_text(ev: &ExternalEvent, typed: &ResourceAccessPoint) -> Option<String> {
    use crate::svg_generator::hover_messages as hm;
    Some(match ev {
        // Tied-input notes are attached to resolved MIR return paths below,
        // never to every effect that happens to share their source row.
        ExternalEvent::TiedParamNote { .. } => return None,
        ExternalEvent::ReslicedInPlace { ro, lender, mutable, part, .. } => {
            hm::event_dot_resliced_in_place(ro.name(), lender, *mutable, *part)
        }
        ExternalEvent::DeadElseNote { ro, .. } => hm::event_dot_dead_else_note(ro.name()),
        ExternalEvent::DeadLoanNote { lender, borrower, repoint, .. } => {
            hm::event_dot_dead_loan_note(lender, borrower, *repoint)
        }
        ExternalEvent::ChainFailAssign { ro, place, drops_old, path, .. } => {
            let rc = if place.is_some() { None } else { ro.rc_drop() };
            hm::event_dot_chain_fail_assign(place.as_ref().unwrap_or(ro.name()), *drops_old, rc, *path)
        }
        ExternalEvent::ChainFailUse { ro, uses, definite, path, .. } => {
            hm::event_dot_chain_fail_use(ro.name(), uses, *definite, *path, ro.is_ref(), ro.points_to_copy())
        }
        ExternalEvent::LoopExitKept { ro, reassigned, .. } => {
            hm::event_dot_loop_exit_kept(ro.name(), *reassigned, ro.holds_value())
        }
        ExternalEvent::LoopMaybeInit { ro, nested: true, .. } => {
            let value = if ro.name() == typed.name() { typed.holds_value() } else { ro.holds_value() };
            hm::event_dot_loop_maybe_init_nested(ro.name(), value, ro.is_mut())
        }
        ExternalEvent::LoopMaybeInit { ro, before_loop, prior_assignment, .. } => {
            let value = if ro.name() == typed.name() { typed.holds_value() } else { ro.holds_value() };
            hm::event_dot_loop_maybe_init(ro.name(), value, ro.is_mut(), None, *before_loop, *prior_assignment)
        }
        _ => return None,
    })
}

/// The dot events after which a column holds nothing more to state (the
/// invariant checker's `END`, `PASS_END` and temporary drops).
const COLUMN_ENDS: &[&str] = &[
    "move", "owner_go_out_of_scope", "ref_go_out_of_scope", "manually_drop_by_hand", "loop_exit_move", "or_alt_move",
    "closure_call", "loop_iterator_drop", "owner_drop_unless_returned", "loop_end", "tuple_temp_drop", "temporary_drop", "dead_else_note",
];

/// R2, R3 (lfD): a mark left out because an early exit makes what it
/// states true without anything after it telling (`exit_folds`): what it
/// stated, said once on the exit row's marks, of the return's own column
/// first (D46's homes).
struct ExitFold {
    body: rustc_hir::def_id::DefIndex,
    /// The exit's row (model rows).
    row: usize,
    /// The exit's condition, "If the function returns through the `return` at L5".
    cond: String,
    name: String,
    /// R2: the clause for the loan ends; `None` for an R3 scope end.
    text: Option<String>,
    identity: MarkIdentity,
    /// R3: the scope ends the mark stated, which the scope notes then don't.
    ends: Vec<crate::facts::ScopeEnd>,
}

/// R5 (lfD): a clause said twice, once with its names set as code and once
/// without (or once as a sentence's start), is said once, as code. (The
/// lines are escaped markup: `&lt;span …&gt;`.)
fn without_quoting_repeats(lines: Vec<String>) -> Vec<String> {
    let plain = |line: &str| {
        let line = line.replace("&lt;", "<").replace("&gt;", ">");
        let mut out = String::new();
        let mut tag = false;
        for c in line.chars() {
            match c { '<' => tag = true, '>' if tag => tag = false, '`' => {}, _ if !tag => out.push(c), _ => {} }
        }
        lower_first(out.trim_end_matches(['.', ' ']))
    };
    let mut out: Vec<String> = Vec::new();
    for line in lines {
        match out.iter().position(|o| plain(o) == plain(&line)) {
            Some(i) => if line.len() > out[i].len() { out[i] = line; },
            None => out.push(line),
        }
    }
    out
}

/// R2, R3 (lfD): the column whose value the `return` on source `row`
/// gives the caller (its `Arrow::Return`), as the drawing names it.
fn return_column(body: &SingleBody, row: usize) -> Option<String> {
    body.model.arrows.iter().find_map(|a| match a {
        Arrow::Return { from, row: r } if *r == row => shown(from.trim_start_matches('*')),
        _ => None,
    })
}

/// R2 (lfD): what the loan ends `ends` of `name`'s mark state, as one
/// clause for the exit they lead to: whose borrow of what ends, and for a
/// caller's loan that the caller's borrow goes on (D14). `None` if an end
/// has no lender or holder to name.
fn exit_end_clause(body: &SingleBody, table: &StateTable, name: &str, ends: &BTreeSet<usize>) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let loop_long = table.loop_long_loans(body.function);
    for &i in ends {
        let end = &body.model.ends[i];
        let info = table.loan(body.function, end.loan)?;
        let part = if info.source == "caller" {
            let holder = if end.hold_end { name.to_owned() } else { shown(&end_holder_names(body, table, end).into_iter().next()?)? };
            format!("{} no longer uses the reference it got from the caller; the caller's borrow continues at least until the call returns", styled_name_html(&holder))
        } else {
            let kind = crate::svg_generator::hover_messages::loan_kind_word(info).map_or(String::new(), |k| format!("{k} "));
            let target = match end.lender.as_ref()? {
                Lender::Column(c) => styled_name_html(c),
                Lender::Deref(c) => format!("the data behind {}", styled_name_html(c)),
                _ => return None,
            };
            let held = end_holder_names(body, table, end).iter().filter_map(|h| shown(h)).map(|h| styled_name_html(&h)).collect::<Vec<_>>();
            let by = if loop_long.contains(&end.loan) { format!(" that {} held", crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER) }
                else if !held.is_empty() { format!(" that {} held", held.join(" or ")) }
                else { return None };
            format!("the {kind}borrow of {target}{by} ends on the way out")
        };
        if !parts.contains(&part) { parts.push(part); }
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

#[derive(Clone)]
/// Pending dot collected across all columns so `titles::apply_approx_notes`
/// attaches loop one-pass notes and other `ApproxNote`s before SVG emission.
struct SingleDot {
    /// The body and the place (its MIR locals) the dot is of: the
    /// model's identity, not a first line or a name.
    body: rustc_hir::def_id::DefIndex,
    locals: BTreeSet<rustc_middle::mir::Local>,
    /// The MIR locations of the effects it states (`DotEntry::at`).
    at: BTreeSet<rustc_middle::mir::Location>,
    projected_access: bool,
    hash: u64,
    x: i64,
    y: i64,
    owner_key: i64,
    is_member: bool,
    var: String,
    row: usize,
    events: Vec<&'static str>,
    lines: Vec<String>,
    /// Each line's `LineKey` (`ordered_lines`).
    keys: Vec<Option<LineKey>>,
    drop: bool,
    notes: Vec<titles::DotNote>,
    never_initialized: bool,
    /// Its row is in a region that never runs (N2): it describes the
    /// checked path only.
    dead: bool,
    /// Scope ends this dot already states (`exit_scope_title`), so the
    /// drop census doesn't state them again.
    stated_ends: Vec<crate::facts::ScopeEnd>,
    /// The D10 exit condition its boundaries state, by MIR location.
    exit_conditions: BTreeMap<rustc_middle::mir::Location, String>,
    /// Task A: what the dot stands for (`MarkIdentity`).
    identity: MarkIdentity,
    drops: Vec<crate::facts::draw_model::DropEffect>,
}

// The SVG pass coalesces coincident copies of a mark. A neighbour's
// explanatory clause must reach each copy or their titles would diverge.
fn append_drop_note(dots: &mut [SingleDot], index: usize, text: &str, identity: &MarkIdentity, line_key: Option<LineKey>) {
    let d = &dots[index];
    let key = (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y);
    for d in dots.iter_mut().filter(|d| (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y) == key) {
        if !d.lines.iter().any(|line| line == text) { d.lines.push(text.to_owned()); d.keys.push(line_key); }
        d.identity.extend(identity);
    }
}

/// Task A: a scope end's effects: the drop and scope-end facts of its
/// local at the locations it names.
fn scope_end_identity(model: &BodyModel, local: rustc_middle::mir::Local, end: &crate::facts::ScopeEnd) -> MarkIdentity {
    let mut id = MarkIdentity::default();
    // (The local's drop / scope-end effects at the end's own locations.)
    let candidates: Vec<&crate::facts::draw_model::EffectId> = model.effect_ids.iter().map(|(e, _)| e)
        .filter(|e| end.effect_locations.contains(&e.occurrence.at)
            && matches!(e.role, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead)
            && matches!(&e.slot, crate::facts::draw_model::EffectSlot::Place(p) if p.local == local)).collect();
    // Per location: the end's own occurrence (`scope::same_occurrence`:
    // two exits through one shared cleanup drop are two effects at one
    // location); else, when the location holds one occurrence only, that
    // one. A location two exits share that the end's inputs don't tell
    // apart is refused, not guessed.
    let mut bound = Vec::new();
    let mut refused = false;
    for at in &end.effect_locations {
        let here: Vec<_> = candidates.iter().copied().filter(|e| e.occurrence.at == *at).collect();
        let occurrences: BTreeSet<crate::facts::Occurrence> = here.iter().map(|e| e.occurrence).collect();
        // (Task C: an exit's end is the occurrence that runs on its exit,
        // `end_exits`.)
        let exits = end_exits(model, end);
        let exact: Vec<_> = here.iter().copied().filter(|e| scope::same_occurrence_at(end, &e.occurrence)
            || end.inputs.iter().all(|i| matches!(i, crate::facts::ScopeInput::Exit(_)))
                && e.occurrence.exit.is_some_and(|x| exits.contains(&x))).collect();
        // (An exit's end and the normal path's can run one instruction: an
        // end whose inputs are all exits is the one exit occurrence there,
        // a normal end the one occurrence on no exit.)
        let exit_end = !end.inputs.is_empty() && end.inputs.iter().all(|i| matches!(i, crate::facts::ScopeInput::Exit(_)));
        let normal_end = !end.inputs.is_empty() && end.inputs.iter().all(|i| matches!(i, crate::facts::ScopeInput::Normal { .. }));
        let by_kind: BTreeSet<crate::facts::Occurrence> = occurrences.iter().copied()
            .filter(|o| (exit_end && o.exit.is_some()) || (normal_end && o.exit.is_none())).collect();
        if !exact.is_empty() { bound.extend(exact); }
        else if occurrences.len() == 1 { bound.extend(here); }
        else if by_kind.len() == 1 { bound.extend(here.iter().copied().filter(|e| by_kind.contains(&e.occurrence))); }
        else if !here.is_empty() { refused = true; }
    }
    let origin = if refused { "scope_end_exit_ambiguous" } else if bound.is_empty() { "scope_end_without_effect" } else { "scope_end" };
    let occurrences = candidates.len();
    for effect in bound { id.effect(effect_token(effect)); }
    if id.effects.is_empty() && site_census() {
        eprintln!("RV3_SCOPE_END_UNBOUND\t{}\t{local:?}\t{}\t{origin}\tinputs={:?}\tat={:?}\tcandidates={}", model.function, end.row, end.inputs, end.effect_locations, occurrences);
    }
    id.origin(origin);
    id
}

impl SingleDot {
    fn push_note_once(&mut self, note: titles::DotNote) {
        if !self.notes.contains(&note) { self.notes.push(note); }
    }
}

impl titles::ApproxDot for SingleDot {
    fn hash(&self) -> u64 { self.hash }
    fn x(&self) -> i64 { self.x }
    fn row(&self) -> usize { self.row }
    fn is_event(&self) -> bool { true }
    fn events(&self) -> &[&'static str] { &self.events }
    fn operation_ids(&self) -> &[usize] { &[] }
    fn projected_access(&self) -> bool { self.projected_access }
    fn push_note(&mut self, note: titles::DotNote) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
    fn mark_never_initialized(&mut self) {
        self.never_initialized = true;
    }
}

struct Ctx<'a> {
    source_to_panel: &'a BTreeMap<usize, usize>,
    body: &'a SingleBody,
    table: &'a StateTable,
    rap: &'a ResourceAccessPoint,
    place: &'a crate::facts::draw_model::PlaceModel,
    /// Every exit scope end the last `dot` call's clauses state, taken by
    /// the caller for that boundary's mark (task C: the mark's own ends,
    /// not its row's).
    stated_ends: std::cell::RefCell<Vec<crate::facts::ScopeEnd>>,
    /// The exit condition (D10) a dot's boundary states at its MIR
    /// location: a transport attached there is said on that path too.
    exit_conditions: std::cell::RefCell<BTreeMap<rustc_middle::mir::Location, String>>,
    /// Task A: the fact effects the last `dot` call's clauses state that
    /// its boundary has no occurrence of (a part's move stated on its
    /// parent column), taken by the caller for that boundary's mark.
    stated_effects: std::cell::RefCell<Vec<crate::facts::draw_model::EffectId>>,
    /// Task A: the fact layer's scope-end records (`ScopeEnds::for_place`)
    /// the last `dot` call read for a scope-end clause, with their local:
    /// identity only (`stated_ends` is the drop notes' bookkeeping).
    identity_ends: std::cell::RefCell<Vec<(rustc_middle::mir::Local, crate::facts::ScopeEnd)>>,
    /// R3 (lfD): the clauses the last `dot` call gave that state only a
    /// `return`'s scope end of a place with nothing to drop (a reference
    /// or a value that needs no drop), with the exit's condition. (Not a
    /// `?`'s: its row's marks carry the `?`'s own transports, which the
    /// census reads on the column's dot there.)
    bare_exits: std::cell::RefCell<Vec<(String, String)>>,
    cols: &'a BodyColumns<'a>,
    /// The never-returning calls' cleanup drops (`EffectId` tokens) a dot
    /// states, so the drop reconciliation doesn't state them again.
    stated_cleanup: &'a std::cell::RefCell<BTreeSet<String>>,
    /// Each binding's own drop note, by column name and MIR local (its
    /// registration's scope end), for columns shared by same-named
    /// bindings (#308).
    drop_notes: &'a BTreeMap<(String, rustc_middle::mir::Local), String>,
    /// tr3: the part with no column of its own whose transfer the boundary
    /// `dot` reads is (`part_transfer_boundaries`), drawn on this column.
    part: RefCell<Option<String>>,
}

impl<'a> Ctx<'a> {
    /// The record of a closure call's whole result that this store (at
    /// `at`, into `name`) installs: the call itself, or the assignment that
    /// installs its result (`result_store`). Not a part of it (`Some(c())`).
    fn closure_result_at(&self, at: rustc_middle::mir::Location, name: &str) -> Option<&'a crate::facts::draw_model::ArrowRecord> {
        let at = format!("{at:?}");
        self.body.model.arrow_records.iter().find(|r| r.from_protocol == Some("closure-call") && r.destination_part.is_none()
            && (r.at.as_deref() == Some(at.as_str()) || r.result_store.as_deref() == Some(at.as_str()))
            && matches!(&r.arrow, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name))
    }

    /// The drops a never-returning call's cleanup edge (at `at`) makes of
    /// this column's value: its places' own records and their parts'.
    fn cleanup_drops_at(&self, at: rustc_middle::mir::Location) -> Vec<&'a crate::facts::draw_model::DropRecord> {
        let places = self.body.model.column_places.get(self.rap.name());
        self.body.model.drop_records.iter().filter(|d| d.route == crate::facts::schema::DropRoute::Unwind
            && d.id.occurrence.exit == Some(at) && d.how != "nothing_to_drop" && !d.temporary
            && self.place.locals.contains(&d.place.local)
            && places.is_some_and(|ps| ps.iter().any(|p| p.local == d.place.local && d.place.projection.starts_with(&p.projection))))
            .collect()
    }

    /// A cleanup drop's clause: "s's resource is dropped" for the whole
    /// column's value, else the drop's own wording ("the initialized parts
    /// remaining in p are dropped", "the value held in p.b is dropped").
    fn cleanup_drop_clause(&self, d: &crate::facts::draw_model::DropRecord) -> (String, bool) {
        let n = styled_name_html(self.rap.name());
        let whole = d.how == "drops" && self.body.model.column_places.get(self.rap.name()).is_some_and(|ps| ps.contains(&d.place));
        if whole {
            let mut clause = format!("{n}'s {} is dropped", noun(self.rap));
            if d.frees_box { clause.push_str(" and any Box allocation it still owns is freed"); }
            return (clause, true);
        }
        let normal = crate::facts::draw_model::DropRecord { route: crate::facts::schema::DropRoute::Normal, ..d.clone() };
        let text = scope::drop_text(&normal);
        (lower_first(text.strip_suffix('.').unwrap_or(&text)).replace(" is dropped here", " is dropped").replace(" are dropped here", " are dropped"), false)
    }

    /// A column's MIR type: its cell's own local's when it has one, else
    /// the one the place's locals agree on (the model's identity, geoP1;
    /// never another binding that shares the name).
    /// S2: what a staged reference value (`StagedBinding`) borrows, by the
    /// borrowed place of every borrow into the place on `row`, and when the
    /// binding gets it. The one producer for the store's dot and the
    /// borrow's, so a dot that merges both says it once.
    /// D53: the statement that a binding of a parameter's pattern gets
    /// its part of the caller's argument, at the binding's store there:
    /// "name takes ownership of field name of the argument the caller
    /// passes to name_len"; for a `ref` binding (`fn grow(ref mut v:
    /// Vec<i32>)`), that the function owns the argument and the binding
    /// borrows it.
    fn param_arrival_line(&self, b: &ModelBoundary) -> Option<String> {
        let arrival = self.body.model.param_arrivals.iter().find(|a| self.place.locals.contains(&a.local)
            && (b.at == Some(a.at) || b.occurrences.iter().any(|o| o.id.role == Fx::Init && o.id.occurrence.at == a.at)))?;
        let n = styled_name_html(self.rap.name());
        let f = if arrival.closure { "the closure".to_owned() } else { styled_name_html(fn_name(self.body)) };
        let part = crate::facts::draw_model::transfer_census::argument_part_words(arrival, &f);
        Some(match (arrival.how, arrival.through_reference) {
            ("move", _) => format!("{n} takes ownership of {part}"),
            ("copy", _) => format!("{n} is given a copy of {part}"),
            (how, true) => format!("{n} is a {} reference to {part}", if how == "mut" { "mutable" } else { "shared" }),
            (_, false) => {
                let borrowed = if arrival.part.is_empty() { "it".to_owned() }
                    else { arrival.part.iter().fold("it".to_owned(), |words, p| format!("{p} of {words}")) };
                format!("The caller passes the argument for this parameter to {f} by value, so {f} owns it while {n} borrows {borrowed}")
            }
        })
    }

    fn staged_ref_line(&self, row: usize, sb: crate::facts::draw_model::StagedBinding) -> Option<String> {
        use crate::svg_generator::hover_messages as hm;
        let name = self.rap.name();
        let mut lenders: Vec<String> = Vec::new();
        let mut mutable = false;
        for a in self.arrows_at(row) {
            let Arrow::Borrow { holder, lender, kind, .. } = a else { continue };
            if holder != name { continue; }
            let rec = self.body.model.arrow_records.iter().find(|r| r.arrow == *a);
            let label = styled_name_html(&rec.and_then(|r| r.place_label.clone().filter(|_| r.projected)).unwrap_or_else(|| lender.clone()));
            // (A borrow of a temporary, `&String::from("x")`, says so.)
            let temporary = rec.and_then(|r| r.loan).and_then(|id| self.table.loan(self.body.function, id)).is_some_and(|i| i.source == "temporary");
            let label = if temporary { format!("the temporary {label}") } else { label };
            mutable |= LoanKind::from_fact(kind).exclusive();
            if !lenders.contains(&label) { lenders.push(label); }
        }
        if lenders.is_empty() { return None; }
        let how = if mutable { "mutably" } else { "immutably" };
        // (D1's arm wording, `event_dot_branch_value_borrows`, for a branch.)
        let pattern = staged_pattern(self.body, sb);
        Some(match (sb.init, lenders.as_slice()) {
            (crate::facts::draw_model::LetInit::Branch, [one]) =>
                format!("This branch's value {how} borrows {one}; {}.", hm::staged_binding_when(name, pattern, sb.init)),
            (crate::facts::draw_model::LetInit::Branch, _) =>
                format!("The selected branch's value {how} borrows {}; {}.", lenders.join(" or "), hm::staged_binding_when(name, pattern, sb.init)),
            _ => hm::staged_binding_value(name, pattern, Some(&format!("{how} borrows {}", lenders.join(" or "))), sb.init),
        })
    }

    /// S2: what a `let` binding's value is, as its staged value says it
    /// ("owns a resource") and as the binding gets it.
    /// cn2w3 W2.0b: where a `let` binding's block or loop value comes from,
    /// per path: the moves and copies MIR stages into its slot before the
    /// `let` finishes at `row` (`ArrowRecord::staged_binding`), each named
    /// by the exit that gives it (a `break`, or the block's last
    /// expression). Each clause is conditional on its path, so a source with
    /// no record (a constant) leaves no false "or". `None` for a branch's
    /// value (its join states its arms), a destructuring pattern, or a
    /// source with no plain name.
    fn staged_let_sources(&self, row: usize, local: Option<rustc_middle::mir::Local>) -> Option<String> {
        use crate::facts::draw_model::LetInit;
        let name = self.rap.name();
        let mut init = None;
        let mut clauses: Vec<(usize, String)> = Vec::new();
        let resource = self.binding_value(local).0 == Some("owns a resource");
        for r in &self.body.model.arrow_records {
            let Some(sb) = r.staged_binding.filter(|sb| sb.row == row && sb.pattern.is_none()) else { continue };
            let (from, to, at, copy) = match &r.arrow {
                Arrow::Move { from, to, row } => (from, to, *row, false),
                Arrow::Copy { from, to, row } => (from, to, *row, true),
                _ => continue,
            };
            if to != name || !matches!(sb.init, LetInit::Block | LetInit::Loop) { continue; }
            if init.is_some_and(|i| i != sb.init) { return None; }
            init = Some(sb.init);
            let what = if let Some(call) = &r.from_call {
                let call = r.producer_at().and_then(|at| self.body.model.written_calls.get(at)).unwrap_or(call);
                crate::facts::draw_model::result_words(call, &|n: &str| styled_name_html(n))
            } else if from.starts_with(['(', '<', '_']) || from.contains(' ') {
                return None;
            } else if copy {
                format!("a copy of {}'s value", styled_name_html(from))
            } else {
                format!("{}'s {}", styled_name_html(from), if resource { "resource" } else { "value" })
            };
            let exits = self.body.exits.get(&at).map(Vec::as_slice).unwrap_or(&[]);
            // (Two `break`s written on the row: the one whose code makes
            // this record, by its column (cn2 F7); say nothing if unknown.)
            let breaks: Vec<_> = self.body.model.exit_points.iter()
                .filter(|e| e.kind == crate::facts::draw_model::ExitKind::Break && e.written.0 == at).collect();
            let path = if breaks.len() > 1 {
                let own = |e: &&crate::facts::draw_model::exits::ExitPoint| r.at.as_ref().is_some_and(|x| e.own.iter().chain(e.departure.iter().map(|(f, _)| f))
                    .any(|l| format!("{l:?}") == *x));
                match breaks.iter().copied().find(own) {
                    Some(e) => format!("on the path through the `break` at L{at}:C{}", e.written.1),
                    None => return None,
                }
            } else if exits.iter().filter(|x| matches!(x, Exit::BreakLoop | Exit::BreakBlock)).count() == 1 {
                format!("on the path through the `break` at L{at}")
            } else if exits.is_empty() && sb.init == LetInit::Block {
                format!("on the path that ends with the block's last expression, at L{at}")
            } else { continue };
            let clause = format!("{path}, {what}");
            if !clauses.iter().any(|(_, c)| *c == clause) { clauses.push((at, clause)); }
        }
        let init = init?;
        if clauses.is_empty() { return None; }
        clauses.sort();
        let value = if init == LetInit::Loop { "the loop's value" } else { "the block's value" };
        let list: Vec<String> = clauses.into_iter().map(|(_, c)| c).collect();
        Some(format!("{} gets {value}: {}", styled_name_html(name), list.join("; ")))
    }

    fn binding_value(&self, local: Option<rustc_middle::mir::Local>) -> (Option<&'static str>, String) {
        binding_value(self.rap, self.value_type(self.rap.name(), local).is_some_and(|t| t.copy))
    }

    fn value_type(&self, column: &str, local: Option<rustc_middle::mir::Local>) -> Option<crate::facts::semantics::ValueType> {
        local.and_then(|l| self.table.column_value_type(self.body.function, column, Some(l)))
            .or_else(|| self.table.place_value_type(self.body.function, column, &self.place.locals))
            .or_else(|| self.body.model.synthetic_types.get(&self.place.name).copied())
    }

    /// The compiler temporary whose own place this column draws (not a
    /// part of one): `BodyModel::temporaries`.
    fn temporary(&self) -> Option<&'a crate::facts::draw_model::TempPlaceModel> {
        let local = self.place.locals.first()?;
        self.body.model.temporaries.get(&local.index()).filter(|t| t.name == self.place.name)
    }

    /// TEMP: a temporary's creation, from its MIR assignment: what it
    /// holds, as the call it stores the result of names it.
    fn temporary_init_line(&self, t: &crate::facts::draw_model::TempPlaceModel) -> String {
        match (&t.returned_by, t.iterator) {
            // (D22: not `into_iter`, which the loop calls, not the student.)
            (Some(_), true) if t.for_loop_call.is_some() => format!("A temporary holds {}. The iterator lives through the loop and is dropped when the loop exits",
                crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER),
            (Some(call), true) => format!("A temporary holds the iterator that {} returns. The iterator lives through the loop and is dropped when the loop exits", styled_name_html(call)),
            (Some(call), false) if crate::facts::draw_model::macro_creates(call) => format!("A temporary holds the value that {} creates", styled_name_html(call)),
            (Some(call), false) => format!("A temporary holds the value that {} returns", styled_name_html(call)),
            (None, _) => format!("A temporary holds the value of {}", styled_name_html(&t.what)),
        }
    }

    /// TEMP: the moves out of a temporary at this boundary's MIR locations
    /// (`TempInfo::moves`): what left it, where to, and what it still owns
    /// (when two paths' moves share the dot and leave it different
    /// remainders, that depends on the path).
    fn temporary_move_lines(&self, t: &crate::facts::draw_model::TempPlaceModel, b: &ModelBoundary) -> Vec<String> {
        use crate::facts::schema::TempValue;
        let n = styled_name_html(self.rap.name());
        // (Every move of it this row's dot on the leg shows: two paths'
        // moves can share one, `One(x) | Two(x, _)`.)
        let at: BTreeSet<rustc_middle::mir::Location> = self.place.boundaries.iter().filter(|o| o.row == b.row && o.leg == b.leg)
            .flat_map(|o| &o.occurrences).filter(|o| o.id.role == Fx::Move).map(|o| o.id.occurrence.at).collect();
        type MoveKey = (bool, Option<String>, Option<String>, Option<(String, bool)>);
        let mut moves: Vec<(MoveKey, Vec<TempValue>)> = Vec::new();
        for m in t.moves.iter().filter(|m| at.contains(&m.at)) {
            let key = (m.whole, m.part.clone(), m.to.clone(), m.staged_in.clone());
            match moves.iter_mut().find(|(k, _)| *k == key) {
                Some((_, afters)) => if !afters.contains(&m.after) { afters.push(m.after); },
                None => moves.push((key, vec![m.after])),
            }
        }
        moves.into_iter().map(|((whole, part, to, staged), afters)| {
            // (Into a larger temporary: the value lives on in it, so what
            // it leaves in this one is not its fate.)
            if let Some((noun, dropped_with)) = staged {
                let rest = if dropped_with {
                    let that = noun.split_once(' ').map_or(noun.clone(), |(_, rest)| format!("that {rest}"));
                    format!("; what isn't moved out of it later is dropped with {that}")
                } else { String::new() };
                return format!("{n}'s value is moved into {noun}{rest}");
            }
            let to = to.as_deref().map(|to| format!(" into {}", styled_name_html(to.strip_suffix("()").unwrap_or(to)))).unwrap_or_default();
            let what = match (part, whole) {
                (_, true) => format!("{n}'s value is moved out{to}"),
                (Some(part), false) => format!("{} is moved out of {n}{to}", styled_name_html(&format!("{}{part}", self.rap.name()))),
                (None, false) => format!("Part of {n}'s value is moved out{to}"),
            };
            match afters.as_slice() {
                [TempValue::Empty] => format!("{what}; nothing that needs dropping is left in {n}"),
                [TempValue::Remaining] => format!("{what}; {n} keeps the rest"),
                [TempValue::Whole] => what,
                _ => format!("{what}; what is left in {n} to drop depends on the path"),
            }
        }).collect()
    }

    /// TEMP: a temporary's destructor run, from its drop record (what
    /// elaboration drops of it, its drop flag) and the exit it is on.
    fn temporary_drop_text(&self, t: &crate::facts::draw_model::TempPlaceModel, d: &crate::facts::draw_model::DropRecord, qualified: bool) -> String {
        // (Named as its drop record names it: the code that makes it.)
        let n = styled_name_html(self.rap.name());
        let made = format!("the temporary created by {}", t.what);
        let label = match d.label.strip_suffix(&made) {
            Some(part) => format!("{part}the temporary created by {}", styled_name_html(&t.what)),
            None => styled_name_html(&d.label),
        };
        let subject = if t.iterator { format!("{n}, the `for` loop's iterator ({label})") } else { format!("{n}, {label}") };
        let exit = d.id.occurrence.exit.and_then(|_| self.body.exits.get(&d.row)).and_then(|exits| match exits.as_slice() {
            [exit] => Some(self.body.exit_words_at(self.body.drops.exit_position_of(d.id.occurrence), *self.source_to_panel.get(&d.row).unwrap_or(&d.row))
                .unwrap_or_else(|| exit.condition(*self.source_to_panel.get(&d.row).unwrap_or(&d.row)))),
            _ => None,
        });
        // (Where: the loop's end for its iterator, the end of the statement
        // the region scope tree gives it, when no exit leaves early.)
        let here = match (exit.is_none() && d.id.occurrence.exit.is_none(), t.iterator, t.statement_scope && !d.extended) {
            (true, true, _) => " here, when the `for` loop ends",
            (true, false, true) => " at the end of this statement",
            _ => " here",
        };
        let mut text = match d.how {
            "drops_rest" => format!("{subject}, is dropped{here}, with what is left of its value (the parts not moved out)"),
            "drops_if_init" => format!("{subject}, is dropped{here} if it still holds a value"),
            _ => format!("{subject}, is dropped{here}"),
        };
        if d.flag { text.push_str(if d.how == "drops_rest" { "; a runtime drop flag decides what still needs dropping" } else { " (a runtime drop flag decides)" }); }
        if d.generic { text.push_str(" if its concrete type needs drop"); }
        if d.frees_box { text.push_str("; any Box allocation it still owns is freed"); }
        if d.extended { text.push_str(". A let binding extended its lifetime beyond its statement"); }
        match exit.filter(|_| !qualified) {
            Some(exit) => format!("{exit}, {text}"),
            None => upper_first(&text),
        }
    }

    /// TEMP: the destructor runs of a temporary at this boundary (its own
    /// `TempDrop` effects, by identity), in the drop record's words. A run on
    /// one exit's edge is stated where that exit leaves (`fn_exit`), not at
    /// the drop block several exits share: `None` when that is all of them.
    fn temporary_drop_lines(&self, b: &ModelBoundary, qualified: bool) -> Option<Vec<String>> {
        let mut lines: Vec<String> = Vec::new();
        let t = self.temporary()?;
        let records: Vec<_> = self.body.model.drop_records.iter().filter(|d| d.temporary && d.how != "nothing_to_drop"
            && b.occurrences.iter().any(|o| o.id == d.id)).collect();
        let at_exit = |d: &&crate::facts::draw_model::DropRecord| self.place.boundaries.iter().any(|o| o.structure == "fn_exit"
            && d.id.occurrence.exit.is_some() && segment_location(o.point) == d.id.occurrence.exit);
        if !records.is_empty() && records.iter().all(at_exit) { return None; }
        for d in records.into_iter().filter(|d| !at_exit(d)) {
            let text = self.temporary_drop_text(t, d, qualified);
            self.stated_effects.borrow_mut().push(d.id.clone());
            if !lines.contains(&text) { lines.push(text); }
        }
        Some(lines)
    }

    /// The drop note for a cell of `local`. Same-named bindings of
    /// sibling blocks share one column and one RAP (#308), so its
    /// "(including …)" / reference-count note is that binding's; another
    /// local's is its own registration's, or none if it has none.
    fn drop_note_for(&self, local: Option<rustc_middle::mir::Local>) -> String {
        match (local, self.rap.scope_local()) {
            (Some(local), Some(own)) if local != own && self.place.locals.len() > 1 =>
                self.drop_notes.get(&(self.rap.name().clone(), local)).cloned().unwrap_or_default(),
            _ => self.rap.drop_note(),
        }
    }

    fn column_key(&self) -> RowPlanColumn<'_> {
        let locals = (!self.place.locals.is_empty()).then_some(&self.place.locals);
        RowPlanColumn {
            name: self.rap.name(),
            local: self.place.locals.iter().copied().next().filter(|_| self.place.locals.len() == 1),
            locals,
            // (A compiler temporary's place: its synthetic cells.)
            synthetic: self.body.model.sites.places.get(self.place.place_ix.0 as usize).and_then(|p| p.synthetic.as_ref()),
        }
    }

    fn cell_before_at(&self, leg: &str, row: usize) -> Option<ObservedCell<'a>> {
        let col = self.column_key();
        if let Some(&pt) = self.place.cell_before.get(&(leg.to_owned(), row)) {
            if let Some(obs) = self.table.row_plan_cell(self.body.function, col, pt) {
                return Some(obs);
            }
        }
        self.place.cell_after.iter()
            .filter(|((l, r), _)| *r < row && (l == leg || l.is_empty() || leg.starts_with(&format!("{l}/"))))
            .max_by_key(|((l, r), _)| (*r, l == leg))
            .and_then(|(_, &cref)| resolve_cell(self.table, self.body.function, col, cref))
    }

    /// Task C: whether the column holds a value in use at a compiler point
    /// (its own cell there; a reference no later code reads is dead).
    fn live_at(&self, cref: CellRef) -> Option<bool> {
        resolve_cell(self.table, self.body.function, self.column_key(), cref).map(|o| has_value(&permission_of(o.cell)))
    }

    /// Task C: a holder's own stored reference type in its cell at a loan's
    /// end, and whether it is a shared reference that relies on a loan
    /// issued as `&mut` (`let r: &String = &mut s;`, or `&r` for `r: &mut
    /// T`): its clause then says what it holds, a shared reference, while
    /// the release keeps the loan's kind.
    fn held_reference(&self, holder: &crate::facts::draw_model::EndHolder, loan: LoanKind)
        -> (Option<crate::facts::schema::ReferenceType>, bool) {
        let stored = resolve_cell(self.table, self.body.function, self.column_key(), holder.before)
            .and_then(|o| o.cell.ok()).and_then(|c| c.reference_type);
        (stored, stored.is_some_and(|ty| !ty.mutable) && loan == LoanKind::Mutable)
    }

    fn cell_after_at(&self, leg: &str, row: usize) -> Option<ObservedCell<'a>> {
        let col = self.column_key();
        if let Some(&cref) = self.place.cell_after.get(&(leg.to_owned(), row)) {
            if let Some(obs) = resolve_cell(self.table, self.body.function, col, cref) {
                return Some(obs);
            }
        }
        None
    }

    /// The walk's annotations for this place's effect on `row`: by the
    /// effect's HIR ancestry (nearest first), else by row.
    fn annotations(&self, row: usize, kind: AnnKind) -> Vec<&Annotation> {
        let name = self.rap.name();
        let mine = |a: &&Annotation| a.key.place == *name && a.key.kind.same_effect(kind);
        if let Some(hirs) = self.body.boundary_hirs.get(&(name.clone(), row)) {
            for hir in hirs {
                let found: Vec<_> = self.body.annotations.iter().filter(mine).filter(|a| a.key.hir == *hir).collect();
                if !found.is_empty() { return found; }
            }
        }
        self.body.annotations.iter().filter(mine).filter(|a| a.line == row).collect()
    }

    fn macro_or_callee(&self, row: usize, kind: AnnKind) -> Option<(String, bool)> {
        self.annotations(row, kind).into_iter().flat_map(|a| a.ingredients.iter()).find_map(|i| match i {
            Ingredient::Macro(m) => Some((m.clone(), true)),
            // (D22: the call a `for` loop makes is its iterator's.)
            Ingredient::Callee(c) if self.into_loop_call(row, c) => Some((crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER.to_owned(), false)),
            Ingredient::Callee(c) => Some((c.clone(), false)),
            _ => None,
        })
    }

    /// Whether `callee`'s call on `row` is the one a `for` loop makes
    /// (`TempPlaceModel::for_loop_call`), which the student didn't write.
    fn into_loop_call(&self, row: usize, callee: &str) -> bool {
        protocol(self.body, row, callee) == Some(Protocol::ForLoop) || self.arrows_at(row).any(|a| match a {
            Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } if callee_of(to) == callee_of(callee) =>
                self.body.model.records_of(a).any(|r| into_loop(self.body, r)),
            _ => false,
        })
    }

    /// The move fact behind this boundary's `Move` occurrence, by its MIR
    /// occurrence (the transfer census's inventory): a move of this place,
    /// else of a place it is part of, which takes it along (`drop(value)`
    /// moves `value.0.0`). It names the destination where no arrow record
    /// does, and says whether the move's code runs at all.
    fn fact_move(&self, b: &ModelBoundary) -> Option<&'a crate::facts::draw_model::InventoryTransfer> {
        let name = self.rap.name();
        let occurrences: Vec<_> = b.occurrences.iter().filter(|o| o.id.role == Fx::Move).map(|o| o.id.occurrence).collect();
        let moves = || self.body.model.transfer_inventory.iter().filter(|i| i.how == "move" && i.id.role == Fx::Move
            && occurrences.contains(&i.id.occurrence)
            && matches!(&i.id.slot, crate::facts::draw_model::EffectSlot::Place(p) if self.place.locals.contains(&p.local)));
        moves().find(|i| i.from == *name)
            .or_else(|| moves().filter(|i| name.starts_with(&format!("{}.", i.from))).max_by_key(|i| i.from.len()))
    }

    /// D53: where this boundary's move or copy (`role`) of the column takes
    /// the value when the fact layer names no destination (a compiler
    /// temporary's): the MIR consumer the census types it by, in words, a
    /// static ("the static `LOG`") or an aggregate ("a tuple"). `None` for
    /// any other: say less.
    fn consumer_words(&self, b: &ModelBoundary, role: Fx) -> Option<String> {
        use crate::facts::draw_model::transfer_census::Consumer;
        let occurrences: Vec<_> = b.occurrences.iter().filter(|o| o.id.role == role).map(|o| o.id.occurrence).collect();
        let item = self.body.model.transfer_inventory.iter().find(|i| i.id.role == role && occurrences.contains(&i.id.occurrence)
            && match &i.id.slot {
                crate::facts::draw_model::EffectSlot::Place(p) => self.place.locals.contains(&p.local),
                crate::facts::draw_model::EffectSlot::Loan(_) => true,
                _ => false,
            })?;
        // (A macro the student wrote takes it, `dbg!(x)`: that macro.)
        if let Some(name) = Some(item.to.trim_end_matches("()")).filter(|m| m.ends_with('!')) { return Some(name.to_owned()); }
        // (Plain words: the caller styles them once, `styled_name_html`.)
        match item.consumer.as_ref()? {
            Consumer::Static(name) => Some(format!("the static {name}")),
            Consumer::Aggregate(built) => Some(match built.as_str() {
                "tuple" => "a tuple".to_owned(),
                "array" => "an array".to_owned(),
                name => format!("{} {name} value", crate::facts::draw_model::transfers::article(name)),
            }),
            _ => None,
        }
    }

    /// INIT.R2: where a field column's value comes from when its whole
    /// variable receives a call's result (`let r = make();` for `r.f`):
    /// that receipt's source, by the boundary's MIR location.
    fn parent_receipt(&self, b: &ModelBoundary) -> Option<String> {
        let name = self.rap.name();
        let ats: Vec<_> = b.occurrences.iter().filter(|o| o.id.role == Fx::Init).map(|o| o.id.occurrence.at).chain(b.at).collect();
        self.body.model.transfers.iter().filter(|t| t.how == "receipt" && !t.staged && !t.column.is_empty()
            && name.starts_with(&format!("{}.", t.column)) && self.place.locals.contains(&t.local) && ats.contains(&t.at))
            .min_by_key(|t| t.column.len()).map(|t| styled_name_html(&t.source))
    }

    /// A move fact's destination as a tooltip names it: a call, the caller
    /// for the return place, or a drawn place (`destination`). Nothing for
    /// another spelling (a part of an aggregate temporary's binding).
    fn fact_destination(&self, to: &str) -> Option<String> {
        if matches!(to, "<return>" | "<caller>" | "_0") { return Some("the caller".to_owned()); }
        let shown_to = shown(to)?;
        (to.ends_with("()") || self.body.model.places.contains_key(&shown_to)).then(|| destination(to)).flatten()
    }

    fn arrows_at(&self, row: usize) -> impl Iterator<Item = &Arrow> {
        self.body.model.arrows.iter().filter(move |a| arrow_row(a) == row)
    }

    /// D13: the desugared call (not written on the row) whose result the
    /// place receives on `row`.
    fn init_protocol(&self, row: usize) -> Option<Protocol> {
        let name = self.rap.name();
        self.arrows_at(row).find_map(|a| match a {
            Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if to == name
                && !self.body.model.places.contains_key(from) => protocol(self.body, row, from),
            _ => None,
        })
    }

    /// A change on the place that a fact on one of its parts explains
    /// (`Attachment::Place`) and that leaves it partly moved: a field or
    /// payload moved out of it (`Some(s) =>`). Gives where that part went,
    /// from the arrow record at the boundary's MIR location, if it names it.
    fn part_moved_out(&self, b: &ModelBoundary) -> Vec<(Option<String>, Option<String>)> {
        if !b.effects.is_empty() || b.attachment != Some(crate::facts::draw_model::Attachment::Place) || !b.changed { return Vec::new(); }
        let Some(ivs) = self.place.legs.get(&b.leg) else { return Vec::new() };
        // (A place whose first observation is on this row, a parameter on
        // the body's first line: the state it enters the row in, the row's
        // empty interval before the move.)
        // (Only a row no branch of the body divides: on one an arm moves
        // the part on, `if c { p.a } else { p.b }`, the move is that arm's.)
        let divided = self.body.model.branch_rows.values().any(|(fork, join)| fork.is_some_and(|f| f <= b.row) && join.is_none_or(|j| b.row <= j));
        // (Not on the signature's own row, a one-line body: its mark says
        // the parameter arrives first.)
        let entered = b.leg.is_empty() && !divided && self.place.boundaries.iter().any(|o| o.structure == "fn_entry")
            && !self.place.boundaries.iter().any(|o| o.structure == "fn_entry" && o.row == b.row)
            && self.place.legs.values().flatten().all(|iv| iv.from >= b.row);
        let Some(before) = ivs.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from)
            .or_else(|| ivs.iter().find(|iv| entered && iv.from == b.row && iv.to == b.row && !iv.state.partial)) else { return Vec::new() };
        // (mf7: or a partly moved place that loses another part here, its
        // cells' moved parts growing with its permission unchanged: its
        // interval goes on over the row.)
        let moved_parts = |o: Option<ObservedCell<'_>>| o.and_then(|o| o.cell.ok()).and_then(|c| c.parts.as_ref()).map(|p| p.moved.clone()).unwrap_or_default();
        let further = before.state.partial && {
            let (was, now) = (moved_parts(self.cell_before_at(&b.leg, b.row)), moved_parts(self.cell_after_at(&b.leg, b.row)));
            now.len() > was.len() && was.iter().all(|p| now.contains(p))
        };
        let Some(after) = ivs.iter().filter(|iv| iv.from == b.row).last().or_else(|| further.then_some(before).filter(|iv| iv.to > b.row)) else { return Vec::new() };
        if !(before.state.init == "own" && !before.state.partial || further) || !after.state.partial || !has_value(&after.state) { return Vec::new(); }
        let at = b.at.map(|at| format!("{at:?}"));
        // (PART.R3: the other parts the same statements move, `let (a, b) =
        // pair;`: the projected moves of this place later in the boundary's
        // block, before any other boundary of the place, on its leg.)
        let next = b.at.and_then(|l| self.place.boundaries.iter().filter_map(|o| o.at).filter(|o| o.block == l.block && o.statement_index > l.statement_index)
            .map(|o| o.statement_index).min());
        let later: BTreeSet<String> = b.at.map(|l| (l.statement_index + 1..next.unwrap_or(usize::MAX).min(l.statement_index + 64))
            .map(|i| format!("{:?}", rustc_middle::mir::Location { block: l.block, statement_index: i })).collect()).unwrap_or_default();
        // (Task A: the part's move is the fact effect at the boundary's own
        // location that moves (a projection of) this column's local, also
        // when no `Move` arrow names it: a part returned to the caller. The
        // fact layer can name the whole local for a part, `..user1`.)
        if let Some(location) = b.at {
            for (effect, _) in self.body.model.effect_ids.iter().filter(|(e, _)| e.occurrence.at == location && e.role == Fx::Move
                && matches!(&e.slot, crate::facts::draw_model::EffectSlot::Place(p) if self.place.locals.contains(&p.local))) {
                self.stated_effects.borrow_mut().push(effect.clone());
            }
        }
        let mut out: Vec<(Option<String>, Option<String>)> = Vec::new();
        for r in &self.body.model.arrow_records {
            let own = r.at == at && at.is_some();
            let more = !out.is_empty() && r.at.as_ref().is_some_and(|l| later.contains(l)) && self.body.model.source_is_part(r, self.rap.name()) == Some(true);
            let (to, from) = match &r.arrow {
                Arrow::Move { to, from, .. } => (to.as_str(), from),
                // (A part returned to the caller, `self.name` of `self`; a
                // Copy part, `u.active`, is copied, not moved.)
                Arrow::Return { from, .. } if r.transfer_kind() != TransferKind::Copy => ("<return>", from),
                _ => continue,
            };
            // (A field's column the move starts on, `..user1`'s
            // `user1.username`: a part of this place too.)
            let field = from.strip_prefix(self.rap.name().as_str()).is_some_and(|rest| rest.starts_with('.'));
            if !(r.projected || field) || !(own || more) { continue; }
            if let Some(effect) = &r.effect { self.stated_effects.borrow_mut().push(effect.clone()); }
            // Keep the existing destination clause for parent columns.
            // Only attach the new exact label when this record identifies
            // the displayed source column itself.
            let part = r.from_columns.iter().any(|c| c == self.rap.name()).then(||
                payload_source(self.body, &r.arrow).or_else(|| r.place_label.as_deref().and_then(source_place_label))).flatten()
                .or_else(|| field.then(|| from.clone()));
            // (Where it goes, as the clause says it: D19's expression for
            // an operator, D22's iterator for a `for` loop.)
            let operator = r.at.as_ref().and_then(|at| self.body.operator_moves.get(at));
            let to = if to == "<return>" { Some("to the caller".to_owned()) }
                else if let Some(expression) = operator { Some(format!("into {}", with_code_spans(&format!("`{expression}`")))) }
                else if self.into_loop_call(b.row, to) || into_loop(self.body, r) { Some(format!("into {}", crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER)) }
                else { destination(to).map(|d| format!("to {}", styled_name_html(&d))) };
            let item = (part, to);
            if !out.contains(&item) { out.push(item); }
            if !more && out.len() > 1 { break; }
        }
        if out.is_empty() { out.push((None, None)); }
        out
    }

    /// K1 (lfG1): a loan taken through a reference this column holds but
    /// isn't (`k1.push('!')` with `k1: Box<&mut String>` borrows `**k1`
    /// through `*k1`; `k[0].push('!')` with `k: [&mut String; 1]` borrows
    /// `*k[_]` through `k[_]`): the loan is of what that reference points
    /// to, never of the column's own value. Every loan's `through` must be
    /// rooted at the column by a dereference or an index (fields have
    /// their own columns). The words for that reference: "the reference
    /// in k1", or "a reference in k" for an element MIR doesn't number.
    fn reference_held_inside(&self, loans: impl IntoIterator<Item = usize>) -> Option<String> {
        held_reference_in(self.table, self.body.function, self.rap.is_ref(), self.rap.name(), loans)
    }

    /// The reference a reborrow goes through when it is not this column
    /// but what it points to (`*r` for `r.len()` with `r: &&String`, whose
    /// loan borrows `**r`): every loan's own `through`, F003.
    /// K10: Some(whether it surely owns a heap allocation) for a Box column.
    fn boxed_allocation(&self, name: &str) -> Option<bool> {
        self.table.is_box(self.body.function, name).then(|| self.table.box_allocates(self.body.function, name))
    }

    fn deeper_through(&self, loans: impl IntoIterator<Item = usize>) -> Option<String> {
        let name = self.rap.name();
        let mut throughs = loans.into_iter().map(|id| self.table.loan(self.body.function, id).and_then(|info| info.through.clone()));
        let first = throughs.next()??;
        (first.starts_with('*') && first.trim_start_matches('*') == name.as_str() && throughs.all(|t| t.as_ref() == Some(&first)))
            .then_some(first)
    }

    /// G3: a move out of `from` on `row` that only one outcome of a boolean
    /// test makes (an or-pattern's alternative, the arrow records'
    /// `condition`) says which: "When t.0 is true: ...".
    /// (By the move's MIR location when the mark has one: one statement
    /// runs on one alternative.)
    fn with_move_condition(&self, b: &ModelBoundary, from: &str, line: String) -> String {
        let at = b.at.map(|at| format!("{at:?}"));
        let conditions: BTreeSet<_> = self.body.model.arrow_records.iter()
            .filter(|r| match &r.arrow {
                Arrow::Move { from: f, row, .. } if at.is_some() && r.at == at => *row == b.row && (f == from || r.from_columns.iter().any(|c| c == from)),
                Arrow::Move { from: f, row, .. } => at.is_none() && f == from && *row == b.row,
                _ => false,
            })
            .map(|r| r.condition.clone()).collect();
        match (conditions.len(), conditions.first()) {
            (1, Some(Some((place, value)))) => format!("When {} is {value}: {line}", styled_name_html(place)),
            // (N4: an alternative with no test of its own to name,
            // `(Some(x), _) | (_, Some(x))`: it moves only where it matches.)
            _ if self.alternative_move(b) => format!("{line}, depending on which alternative of the pattern matches"),
            _ => line,
        }
    }

    /// A write into a Box's contents (`*b = ..`, `**b = ..`): the exact
    /// place written drops its old value; the Boxes it is reached through
    /// stay as they are.
    fn box_payload_overwrite(&self, name: &str, row: usize) -> String {
        let star = format!("*{name}");
        let written = self.body.deref_writes.get(&(name.to_owned(), row)).cloned().unwrap_or_else(|| star.clone());
        let mut text = format!("The old value at {} is dropped and the replacement is stored there", styled_name_html(&written));
        if written.starts_with("**") {
            text.push_str(&format!("; the Box at {} itself is not replaced", styled_name_html(&written[1..])));
        }
        text
    }

    /// A holder as the student can read it: an enum payload named without
    /// its variant (`o.0`, E0609) by its typed words; one of several
    /// holders (the facts' `a|b`) as "a or b".
    /// The places that keep the references of `loans`: the loans' direct
    /// holders that are places (not the calls a reference passes through).
    fn keepers(&self, loans: &BTreeSet<usize>) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        for l in loans {
            let info = self.table.loan(self.body.function, *l)?;
            // (The place the reference is first stored in: the places it is
            // copied on to hold it only later.)
            for h in info.direct_holders.iter().chain(&info.via_call).find(|h| !h.ends_with("()") && !h.starts_with('<')) {
                let part = self.body.model.payload_holders.get(h).cloned().or_else(|| shown(h))?;
                if !parts.contains(&part) { parts.push(part); }
            }
        }
        (!parts.is_empty()).then(|| parts.join(" or "))
    }

    fn part_borrower(&self, row: usize, holder: &str, kind: LoanKind, loans: &BTreeSet<usize>, lends_here: &dyn Fn(&str) -> bool) -> String {
        part_borrower(self.body, self.table, row, holder, kind, loans, lends_here)
    }

    fn holder_text(&self, holder: &str, loans: &BTreeSet<usize>) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        // fx1's `current_holders` decides which holders the list has;
        // mf5's construct names decide how a scrutinee part is named.
        let names = current_holders(self.table, self.body.function, holder, loans);
        for h in names.iter().map(String::as_str) {
            // (A `match`'s or `if let`'s scrutinee holds what it was built
            // from while the arms run, `match (&mut x, y)`: the facts'
            // `<match>`, `<if let>`, `<while let>`.)
            // (Set in code font as a holder is: no backticks inside.)
            let construct = match h { "<match>" => Some("the match"), "<if let>" => Some("the if let"),
                "<while let>" => Some("the while let"), _ => None };
            if let Some(construct) = construct {
                if !parts.iter().any(|p| p == construct) { parts.push(construct.to_owned()); }
                continue;
            }
            let part = self.body.model.payload_holders.get(h).cloned().or_else(|| shown(h))?;
            if !parts.contains(&part) { parts.push(part); }
        }
        Some(parts.join(" or "))
    }

    /// G1: an array element a transfer reads, as MIR's constant index names
    /// it (`a[0][0]`, the transfer's own source label for this record's
    /// source place), when the model's place label only says `a[_]`.
    fn exact_element(&self, rec: &crate::facts::draw_model::ArrowRecord) -> Option<String> {
        if !rec.place_label.as_deref().is_some_and(|l| l.contains("[_]")) { return None; }
        let at = rec.at.as_ref()?;
        let labels = self.body.model.transfers.iter().filter(|t| format!("{:?}", t.at) == *at
            && t.proof.source.is_some() && t.proof.source == rec.source_place).map(|t| t.source.clone());
        // (The transfers of one source place: the element, and the parts of
        // it that travel with it, `(*b)[0]` and `(*b)[0].0`.)
        let mut all: Vec<String> = labels.collect();
        all.sort_by_key(String::len);
        let label = all.first()?.clone();
        (all.iter().all(|l| l.starts_with(&label)) && label.contains('[') && !label.contains("[_]") && !label.contains(' ')).then_some(label)
    }

    /// Projected moves out of `name` on `row` (e.g. `*b`, `arr[0]`, `(opt as Some).0`),
    /// from `Cell::why` (`Why::FieldMoved`) and `ArrowRecord.projected`.
    fn projected_moves_at(&self, b: &ModelBoundary, after_cell: Option<&crate::facts::table::Cell>) -> Vec<(String, Option<String>)> {
        use crate::facts::table::Why;
        let row = b.row;
        let at = b.at.map(|at| format!("{at:?}"));
        let name = self.rap.name();
        let mut out: Vec<(String, Option<String>)> = Vec::new();
        if let Some(cell) = after_cell {
            for w in &cell.why {
                if let Why::FieldMoved { field, to } = w {
                    let dest = (!to.is_empty()).then(|| to.clone());
                    let record = self.body.model.arrow_records.iter().filter(|r| r.at == at && at.is_some())
                        .find(|r| r.place_label.as_ref() == Some(field));
                    if let Some(effect) = record.and_then(|r| r.effect.as_ref()) { self.stated_effects.borrow_mut().push(effect.clone()); }
                    let label = record.and_then(|r| payload_source(self.body, &r.arrow).or_else(|| self.exact_element(r))).unwrap_or_else(|| field.clone());
                    if !out.iter().any(|(f, _)| f == &label) {
                        out.push((label, dest));
                    }
                }
            }
        }
        for rec in &self.body.model.arrow_records {
            if arrow_row(&rec.arrow) != row || self.body.model.source_is_part(rec, name) != Some(true) { continue; }
            if rec.payload_label.is_some() && (rec.at != at || at.is_none()) { continue; }
            let Arrow::Move { to, .. } = &rec.arrow else { continue };
            let Some(label) = rec.place_label.as_deref() else { continue };
            let payload = payload_source(self.body, &rec.arrow).or_else(|| self.exact_element(rec));
            let display = payload.as_deref().unwrap_or(label);
            // (A part of a Box's contents, `(*b)[0]`, is a place the student can name;
            // a downcast, `(opt as Some).0`, is not.)
            if (!display.starts_with('(') || display.starts_with("(*")) && !out.iter().any(|(f, _)| f == display) {
                if let Some(effect) = &rec.effect { self.stated_effects.borrow_mut().push(effect.clone()); }
                let dest = if to == "_0" || to == "the caller" { Some("<return>".to_owned()) } else { destination(to) };
                out.push((display.to_owned(), dest));
            }
        }
        out
    }

    /// N4: whether the move at `b` is one of a complete set of alternative
    /// transfers (`Transfer::alternative`): an or-pattern's alternatives,
    /// `(Some(x), _) | (_, Some(x))`, each move a different place into x,
    /// and only the one that matches runs.
    /// (Not alternatives drawn on paths of their own, a branch's arms:
    /// their marks are on their paths. Only ones that share a path.)
    fn alternative_move(&self, b: &ModelBoundary) -> bool {
        let transfers = &self.body.model.transfers;
        b.at.is_some_and(|at| transfers.iter().any(|t| t.alternative && t.at == at && transfers.iter()
            .any(|u| u.alternative && u.at != at && u.row == t.row && u.leg == t.leg && u.destination == t.destination)))
    }

    /// JOIN.R2: why the incoming paths of a join differ for this place, per
    /// arm that reaches it: what the arm moved out of the place (each part,
    /// its destination and row), or that it moved nothing (its pattern's
    /// variant has no payload, or it took a copy).
    fn join_incoming_causes(&self, branch: rustc_hir::HirId) -> Option<String> {
        use crate::svg_generator::hover_messages as hm;
        let key = crate::facts::draw_model::branch_key(branch);
        let name = self.rap.name();
        let n = styled_name_html(name);
        let pb = self.place.plan.branches.get(&key)?;
        let labels = self.body.arm_labels.get(&key)?;
        let mut causes = Vec::new();
        let mut moved_on = 0;
        for arm in pb.arms.iter().filter(|a| a.leaves.is_empty()) {
            let label = hm::escape_tooltip_name(labels.get(arm.index)?);
            let on = |b: &&ModelBoundary| arm.legs.contains(&b.leg);
            // (A move on a branch nested in the arm happens on some of the
            // arm's paths only: no single cause for the arm, say less.)
            let depth = |leg: &str| leg.split('/').filter(|a| !a.is_empty()).count();
            let own = arm.legs.iter().map(|l| depth(l)).min()?;
            if self.place.boundaries.iter().filter(on).any(|b| b.effects.contains(&Fx::Move) && depth(&b.leg) > own) { return None; }
            let mut moves: Vec<String> = Vec::new();
            for mb in self.place.boundaries.iter().filter(on).filter(|b| b.effects.contains(&Fx::Move)) {
                let after = self.cell_after_at(&mb.leg, mb.row).and_then(|o| o.cell.ok());
                // (N4: one of several alternatives, an or-pattern's, moves it.)
                let was = if self.alternative_move(mb) { "may have been" } else { "was" };
                for (part, dest) in self.projected_moves_at(mb, after) {
                    let to = dest.filter(|d| d != "<return>").map_or_else(|| "the caller".to_owned(), |d| styled_name_html(&d));
                    moves.push(format!("{} {was} moved to {to} at L{}", styled_name_html(&part), mb.row));
                }
            }
            // (fx8: a move of this place inside the branch, before any arm is
            // chosen, that a path into this arm runs after: a let-chain's
            // binding moves a payload when the first test passes, and the
            // else arm is entered when a later test fails.)
            let moved_before: Option<usize> = (moves.is_empty()).then(|| {
                let (fork, join) = self.body.branches.get(&key).copied().unwrap_or((None, None));
                let region = self.body.before_arm.get(&(key.clone(), arm.index))?;
                self.place.boundaries.iter().filter(|b| b.effects.contains(&Fx::Move) && Some(b.row) >= fork && Some(b.row) <= join.or(Some(usize::MAX)))
                    .find(|b| b.at.is_some_and(|at| region.contains(&at.block))).map(|b| b.row)
            }).flatten();
            if let Some(row) = moved_before.filter(|_| !self.body.fieldless_arms.contains(&(key.clone(), arm.index))) {
                causes.push(format!("on the {label} path, {n} may already have been partly moved out at L{row}: some routes into this path run after that move"));
            } else if !moves.is_empty() {
                moved_on += 1;
                causes.push(format!("on the {label} path, {}", moves.join(" and ")));
            } else if self.body.fieldless_arms.contains(&(key.clone(), arm.index)) {
                causes.push(format!("on the {label} path, nothing was moved out of {n}: {label} carries no payload"));
            } else {
                let copies: Vec<(String, Option<String>)> = self.place.boundaries.iter().filter(on).filter(|b| b.effects.contains(&Fx::Copy))
                    .flat_map(|b| self.arrows_at(b.row).filter_map(|a| match a {
                        Arrow::Copy { from, to, .. } if from == name => Some((destination(to)?, payload_source(self.body, a))),
                        _ => None,
                    })).collect();
                causes.push(match copies.first() {
                    Some((to, Some(part))) => format!("on the {label} path, {} got a copy of {} and nothing was moved out of {n}",
                        styled_name_html(to), styled_name_html(part)),
                    Some((to, None)) => format!("on the {label} path, {} got a copy and nothing was moved out of {n}", styled_name_html(to)),
                    None => format!("on the {label} path, nothing was moved out of {n}"),
                });
            }
        }
        (moved_on > 0 && causes.len() > moved_on).then(|| {
            let mut text = causes.join("; ");
            text.replace_range(..1, &text[..1].to_ascii_uppercase());
            format!("{text}. The borrow checker treats {n} as partly moved after the branches join, so {n} can't be used as a whole")
        })
    }

    /// intG2 (D37.3): the place's scope end after the join of `branch` on
    /// `row` is stated in that join's dot (`after_join`, the branch's lane)
    /// and drops nothing: no payload is left on any path that reaches it.
    /// intG2 (D37.3), extended in intK: whether every path that reaches
    /// this join holds a value with nothing to drop. The place's first
    /// boundaries after the join on the lane it goes on to (the after-join
    /// end in the join's own dot, else the next row's) are its scope end,
    /// with nothing between, and that scope end drops nothing
    /// (`nothing_to_drop`, or an empty `ScopeDrop`): `o` is `None` on every
    /// path out of `if let Some(b) = o { …; continue; }`.
    /// (The next row's scope end speaks for the join only where every path
    /// into the join runs, `runtime`: a checked-only join's value, on a
    /// path that never runs, isn't what the scope end drops.)
    fn drops_nothing_after_join(&self, branch: Option<&String>, row: usize, runtime: bool) -> bool {
        let Some(lane) = branch.and_then(|key| self.place.plan.branches.get(key)?.lane.clone()) else { return false };
        let (local, name) = (self.column_key().local, self.rap.name());
        let lane_at = |o: &ModelBoundary| crate::facts::draw_model::lane_of(&self.place.plan.branches, &o.leg, o.row, true);
        let here: Vec<&ModelBoundary> = self.place.boundaries.iter().filter(|o| o.row == row && o.after_join.as_ref() == Some(&lane)).collect();
        let nothing = |o: &&ModelBoundary| self.body.drops.how(local, name, o).or_else(|| self.body.drops.end(local, name, o.at)
            .and_then(|e| (e.effect == crate::facts::ScopeDrop::Empty).then_some("nothing_to_drop"))) == Some("nothing_to_drop");
        if !here.is_empty() { return here.iter().any(nothing); }
        if !runtime { return false; }
        let after = |o: &&ModelBoundary| o.row > row && o.after_join.is_none() && lane_at(o) == lane;
        let Some(first) = self.place.boundaries.iter().filter(after).map(|o| o.row).min() else { return false };
        let next: Vec<&ModelBoundary> = self.place.boundaries.iter().filter(after).filter(|o| o.row == first).collect();
        // (Every drop there drops nothing: not where a path that left the
        // join's lane, a `break` that moved the place, has its own drop on
        // that row.)
        let hows: BTreeSet<&str> = next.iter().filter(|o| o.effects.contains(&Fx::Drop) || o.effects.contains(&Fx::ScopeEnd))
            .filter_map(|o| self.body.drops.how(local, name, o).or_else(|| self.body.drops.end(local, name, o.at).and_then(|e| match e.effect {
                crate::facts::ScopeDrop::Empty => Some("nothing_to_drop"),
                effect if effect.runs() => Some("drop"),
                _ => None,
            }))).collect();
        next.iter().all(|o| matches!(o.structure, "cleanup" | "fn_exit") && o.effects.iter().all(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead)))
            && hows == BTreeSet::from(["nothing_to_drop"])
    }

    /// Join text has one producer for structural and deferred bindings.
    fn join_title(&self, branch: Option<rustc_hir::HirId>, row: usize, before: Option<&Permission>) -> String {
        use crate::facts::table::Init;
        use crate::svg_generator::hover_messages as hm;
        let name = self.rap.name();
        let n = styled_name_html(name);
        let join_info = branch.and_then(|branch| self.table.join_cell(self.body.function.body, branch, self.rap));
        if let Some(jc) = join_info {
            let cell = &jc.cell;
            if cell.init == Init::Own && !titles::has_partial_move(cell) {
                // (intG2, D37.3: where the place's scope end after the join
                // is stated in this join's dot and drops nothing, no payload
                // being left on any path that reaches it (`None`), the join
                // says what it holds without the type's "resource".)
                let drops_nothing = self.drops_nothing_after_join(branch.map(crate::facts::draw_model::branch_key).as_ref(), row, jc.runtime_init == Some(Init::Own));
                let what = if self.rap.is_ref() {
                    if self.rap.is_mutref() { "a mutable reference" } else { "a shared reference" }
                } else if self.rap.holds_value() || drops_nothing { "a value" } else { "a resource" };
                let mut text = if jc.runtime_init == Some(Init::Own) {
                    format!("On every path that reaches this point, {n} holds {what}")
                } else {
                    // A join with no executable predecessor is a
                    // borrow-checker observation, not runtime proof.
                    format!("On the paths checked by the borrow checker, {n} holds {what} at this join")
                };
                if jc.runtime_init == Some(Init::Own) {
                    text.push_str(&join_reason(name, jc, true));
                }
                if jc.shared_ref_unchanged.is_some() {
                    text.push_str(". It still holds the same shared reference; no branch assigned it a replacement");
                }
                if self.rap.is_ref() && cell.reference_live() == Some(false) {
                    text.push_str(". The reference is no longer used here; its slot is still initialized");
                }
                text
            } else if !self.rap.is_ref() && cell.init == Init::Maybe && cell.cause == Some("moved")
                && before.is_some_and(has_value)
                && !self.place.legs.values().flatten().any(|iv| iv.from == row && iv.to > row && iv.state.init == "own")
            {
                // (mf7, Join R2: why the paths differ, from the join's own
                // changes. A move in the conditional's test or scrutinee
                // happens before any arm is chosen, never "in a branch"; a
                // path that moved the old value and gave a new one leaves no
                // arm that "didn't move it".)
                let change = &jc.change;
                let by_cond = change.test_moved.then(|| branch.and_then(|b| self.body.branch_keywords.get(&b).copied())).flatten();
                if change.test_moved || change.replaces_moved {
                    let reassigned = cell.reassigned;
                    hm::event_dot_branch_merge_replaced_or_moved(name, self.rap.holds_value(), self.rap.is_mut(), reassigned, by_cond,
                        change.moves_on_all_paths && !change.test_moved, &self.rap.drop_note())
                } else {
                    // (gd2, D18: else what the incoming paths did: an arm's
                    // move or one above the branches; every arm's or not.)
                    // (D41: "if a panic unwinds before the assignment…" is an
                    // unwind note, off unless `RV_UNWIND_NOTES=1`.)
                    let mut cell = cell.clone();
                    cell.unwind_before_write &= unwind_notes();
                    hm::event_dot_branch_merge_move_on_paths(name, self.rap.holds_value(), self.rap.is_mut(), &self.rap.drop_note(), None, Some(&cell),
                        change.moved, change.moves_on_all_paths)
                }
            } else if cell.init == Init::Maybe {
                // `state_maybe_init` distinguishes moved, unassigned,
                // and imaginary paths from the cell's cause.
                hm::state_maybe_init(name, cell)
            } else if cell.init == Init::Unassigned {
                format!("The borrow checker considers {n} unassigned at this join; it cannot be used here")
            } else if cell.init == Init::Partly || titles::has_partial_move(cell) {
                titles::partly_moved_cell_title(
                    self.rap, self.table, self.body.function, row, cell,
                    &|f| self.table.join_field_cell(self.body.function, jc, f),
                )
                .or_else(|| branch.and_then(|branch| self.join_incoming_causes(branch)))
                .unwrap_or_else(hm::event_dot_branch_merge_conditional_ends)
            } else if cell.init == Init::Moved {
                if jc.runtime_init == Some(Init::Moved) {
                    format!("{n}'s value was moved out on every path that reaches this point")
                } else {
                    format!("The borrow checker considers {n} moved at this join; it cannot be used here")
                }
            } else {
                hm::event_dot_branch_merge_conditional_ends()
            }
        } else {
            // Missing join inputs prove no claim about all branches.
            hm::event_dot_branch_merge_conditional_ends()
        }
    }

    /// geoM (M1): a break target's join, from its merged cell: the state
    /// after it, and which `break`s arrive with what (the routes differ).
    fn merge_title(&self, cell: Option<&crate::facts::table::Cell>, b: &ModelBoundary, before: Option<&Permission>) -> String {
        use crate::facts::table::Init;
        use crate::svg_generator::hover_messages as hm;
        let name = self.rap.name();
        let n = styled_name_html(name);
        // (intG2, D37.3: no type-level "its String" beside a scope end in
        // this dot that drops nothing.)
        let res = if self.rap.is_ref() { "reference" } else if self.drops_nothing_after_join(b.branch.as_ref(), b.row, !b.imaginary) { "value" } else { noun(self.rap) };
        // (Without a cell at the target itself, the merged state the model
        // reads from the incoming edges, `merge_permissions`.)
        // (intG2, D37.2: a loop test's own join where the loop's exits
        // meet, with no join cell of its own: the leg's first point after
        // it, where the table's cell is the state the test's false edge and
        // the `break`s merge into. The join's site holds only what its arms'
        // edges agree on, which leaves the `break`s out.)
        let exits_meet = (!b.merge && b.looped_exit.is_some()).then(|| self.place.observations.get(&b.leg)
            .and_then(|ps| ps.iter().find(|o| o.row == b.row && o.state.is_some() && o.at.is_some() && !b.sites.contains(&o.site)))).flatten();
        let cell = cell.or_else(|| exits_meet.and_then(|o| self.table.row_plan_cell(self.body.function, self.column_key(), SegmentPoint::Before(o.at?)))
            .and_then(|o| o.cell.ok()));
        // (The join's own observation, by its site; else the stroke that
        // goes on from it, on the lane a jump into it arrives on.)
        let merged = exits_meet.and_then(|o| o.state.clone())
            .or_else(|| self.place.observations.values().flatten().find(|o| b.sites.contains(&o.site)).and_then(|o| o.state.clone()))
            .or_else(|| self.place.observations.get(&b.leg).and_then(|ps| ps.iter().filter(|o| o.row == b.row && o.state.is_some()).last())
                .and_then(|o| o.state.clone()).filter(|_| !b.sites.iter().any(|s| self.place.observations.values().flatten().any(|o| o.site == *s)) && b.looped_exit.is_none()))
            .or_else(|| self.place.plan.lanes.values().filter(|l| l.spans.iter().any(|sp| sp.jump && sp.to == b.row))
                .flat_map(|l| &l.spans).filter(|sp| !sp.jump && sp.from <= b.row && b.row < sp.to).min_by_key(|sp| b.row - sp.from).map(|sp| sp.state.clone()));
        // (The cell at the target, where it agrees with the merged state.)
        let cell = cell.filter(|c| merged.as_ref().is_none_or(|m| crate::facts::draw_model::Drawn::of(Ok(c)).permission().init == m.init));
        let mut text = match (cell, merged) {
            (Some(cell), _) => match cell.init {
                Init::Maybe => hm::state_maybe_init(name, cell),
                Init::Own if !titles::has_partial_move(cell) => format!("On every path that reaches this point, {n} holds its {res}"),
                Init::Moved => format!("{n}'s value was moved out on every path that reaches this point"),
                Init::Unassigned => format!("The borrow checker considers {n} unassigned here; it cannot be used here"),
                _ => titles::partly_moved_cell_title(self.rap, self.table, self.body.function, b.row, cell, &|_| None)
                    .unwrap_or_else(|| format!("Part of {n} may have been moved out on a path that reaches this point, so {n} can't be used as a whole")),
            },
            (None, Some(m)) => match (m.init, m.partial) {
                // (Without the target's cell the cause, a move or a skipped
                // assignment, isn't known: the hedged sentence.)
                ("maybe", _) => { let _ = before; hm::state_maybe(name, b.merge_cause) }
                ("own", false) if b.imaginary && (m.shared || m.mutable) => format!(
                    "As the borrow checker sees it, {n} may still be {} borrowed here: it also checks a way into this arm through an earlier arm's guard",
                    if m.mutable { "mutably" } else { "immutably" }),
                ("own", false) if b.entry && (m.shared || m.mutable) => format!(
                    "On at least one of the paths into this branch, {n} is still {} borrowed, so the borrow checker treats {n} as borrowed here",
                    if m.mutable { "mutably" } else { "immutably" }),
                ("own", false) => format!("On every path that reaches this point, {n} holds its {res}"),
                ("moved", _) => format!("{n}'s value was moved out on every path that reaches this point"),
                _ => format!("Part of {n} may have been moved out on a path that reaches this point, so {n} can't be used as a whole"),
            },
            // (Nothing goes on from it: no state to state, and no reason.)
            (None, None) => return hm::event_dot_branch_merge_conditional_ends(),
        };
        if b.entry && !b.imaginary {
            text = format!("{}. This branch is entered from more than one place, and the paths leave {n} in different states", text.trim_end_matches('.'));
        }
        let breaks: Vec<String> = self.place.boundaries.iter().filter(|o| o.structure == "break_jump" && o.jumps_to == Some(b.row))
            .map(|o| format!("L{}", o.row)).collect::<BTreeSet<_>>().into_iter().collect();
        if breaks.is_empty() && b.looped_exit.is_some() && b.branch.is_some() {
            text = format!("{}. This is where the paths that leave the loop meet", text.trim_end_matches('.'));
        }
        if !breaks.is_empty() {
            let at = if breaks.len() == 1 { format!("the `break` at {}", breaks[0]) } else { format!("the `break`s at {}", breaks.join(", ")) };
            let head = b.looped_exit.is_some_and(|lp| breaks.contains(&format!("L{}", lp.head)));
            text = if head && breaks.len() == 1 {
                format!("{}. The path that leaves the loop at its head reaches this point without running the loop's body", text.trim_end_matches('.'))
            } else if b.looped_exit.is_some() {
                format!("{}. This is where the loop's exits meet: the path through {at} reaches this point without running the code in between", text.trim_end_matches('.'))
            } else {
                format!("{}. The path through {at} reaches this point without running the code in between", text.trim_end_matches('.'))
            };
        }
        text
    }

    /// The dot's event names (`data-rv-event`), sentences, and whether the drop triangle is drawn.
    #[allow(clippy::too_many_arguments)]
    fn dot(
        &self,
        b: &ModelBoundary,
        starts: bool,
        before: Option<&Permission>,
        continues: bool,
        continues_on_drawing: bool,
        reassigned: bool,
        leaves_undivided: bool,
    ) -> (Vec<&'static str>, Vec<String>, bool, Vec<Option<LineKey>>) {
        use crate::facts::table::{Init, Why};
        use crate::svg_generator::hover_messages as hm;

        // (An exit on a path where the place's `let` never finished: there is
        // no binding there to go out of scope, so nothing is said.)
        if b.unbound { return (Vec::new(), Vec::new(), false, Vec::new()); }
        let name = self.rap.name();
        let reference_store = self.body.writes.iter().any(|(w, _)|
            Some(w.site.at) == b.at && w.column == *name && self.place.locals.contains(&w.local));
        let reference_receipt = b.at.is_some_and(|at| self.body.writes.iter().any(|(w, _)|
            w.inputs.contains(&at) && w.column == *name && self.place.locals.contains(&w.local)));
        let whole_copy = b.at.is_some_and(|at| self.place.locals.iter().any(|local|
            self.body.whole_copies.contains(&(at, *local, name.clone()))));
        let component_copy = b.at.is_some_and(|at| self.place.locals.iter().any(|local|
            self.body.aggregate_copies.contains(&(at, *local, name.clone()))));
        let n = styled_name_html(name);
        let res = noun(self.rap);
        let mut events = Vec::new();
        let mut lines = Vec::new();
        // (The lines an end's own path qualifier already places, G3: an
        // exit's condition doesn't qualify them again.)
        let mut path_placed: BTreeSet<usize> = BTreeSet::new();
        let mut draw_drop = false;
        // (REASSIGN.R2's clause for a store that drops nothing: said with
        // the new value it acquires, below.)
        let mut reassign_clause: Option<usize> = None;
        // G6: where each clause's effect runs (`LineKey`), as the first line
        // index it covers: the boundary's own sample for what isn't one
        // effect's, each effect's MIR occurrence for its clauses.
        let key_at = |at: rustc_middle::mir::Location, phase: u8| { let (block, statement) = self.body.model.exec_key(at); (block, statement, phase) };
        let own_key = b.at.map(|at| key_at(at, 0));
        // (BORROW: the loans a `for` loop's hidden iterator holds until it
        // releases them on its loop's `None` edge.)
        let loop_long = self.table.loop_long_loans(self.body.function);
        let mut checkpoints: Vec<(usize, Option<LineKey>)> = vec![(0, own_key)];
        if !b.last_uses.is_empty() {
            events.push("last_use");
            for &index in &b.last_uses {
                let end = &self.body.model.ends[index];
                // A read before a fork can be the last use on only one
                // successor. Name that route even on the undivided dot.
                let route = if end.leg == b.leg { "this".to_owned() } else {
                    let labels = leg_arms(&end.leg).into_iter().filter_map(|(branch, arm)|
                        self.body.arm_labels.get(&branch)?.get(arm).cloned()).collect::<Vec<_>>();
                    if labels.is_empty() { "one control-flow".to_owned() }
                    else { format!("the {}", hm::escape_tooltip_name(&labels.join(" / "))) }
                };
                lines.push(format!("This is the last use of this {} in {n} on {route} path.", if self.rap.is_ref() { "reference" } else { "value" }));
            }
        }

        let before_obs = self.cell_before_at(&b.leg, b.row);
        let after_obs = self.cell_after_at(&b.leg, b.row);
        let before_cell = before_obs.and_then(|o| o.cell.ok());
        let after_cell = after_obs.and_then(|o| o.cell.ok());
        let drop_local = self.column_key().local;
        let scope_end = self.body.drops.end(drop_local, name, b.at);
        let drop_how = self.body.drops.how(drop_local, name, b).or_else(|| scope_end.as_ref().and_then(|end| {
            use crate::facts::schema::ScopeDrop;
            match end.effect {
                ScopeDrop::Empty => Some("nothing_to_drop"),
                ScopeDrop::Whole => Some("drops"),
                ScopeDrop::Conditional => Some("drops_if_init"),
                ScopeDrop::Remaining => Some("drops_rest"),
                _ => None,
            }
        }));
        let local = after_cell.or(before_cell).and_then(|c| c.local)
            .or_else(|| (self.place.locals.len() == 1).then(|| *self.place.locals.first().unwrap()));
        // (A field whose own type provably owns a resource, `z: String` of
        // a generic `P<F>`, needs no "if its concrete type needs drop".)
        let generic_drop = self.body.drops.generic(drop_local)
            && !(name.contains('.') && self.value_type(name, local).is_some_and(|t| t.resource));
        let destination_copy = self.value_type(name, local).is_some_and(|t| t.copy);
        // (A path that ends at a local closure's call that never returns:
        // no scope ends there; its mark says why the line does. Where the
        // line goes on for another path, it ends nothing, as at any call
        // that never returns.)
        let closure_end = b.structure == "fn_exit" && b.never_returns.is_some_and(|(at, _)| self.body.model.never_returning.calls.contains(&at));
        let closure_mark = closure_end && !continues_on_drawing;

        match if closure_mark { "never_returns" } else { b.structure } {
            "fork" => {
                events.push("branch");
                lines.push(format!("{n} has a separate timeline path for each branch of this conditional"));
            }
            "join" => {
                events.push("branch_join");
                // The model supplies the branch identity. Several nested
                // joins can share a printed row, so the row is not a key.
                let branch = b.branch.as_ref().and_then(|key| self.body.branch_hirs.get(key).copied())
                    .or_else(|| match self.place.cell_after.get(&(b.leg.clone(), b.row)) {
                        Some(CellRef::Join(branch)) => Some(*branch),
                        _ => None,
                    });
                // (A loop entered without the value, given one on its way
                // round: a later time round comes back holding it.)
                let text = if let Some(sb) = b.staged {
                    // S2: a nested branch's join inside the initializer.
                    hm::staged_binding_value(name, staged_pattern(self.body, sb), self.binding_value(local).0, sb.init)
                } else if b.changed && b.branch.is_none() && b.looped.is_some() {
                    if before.is_some_and(|p| !p.has_value()) { hm::event_dot_loop_head_maybe_given(name) } else { hm::event_dot_loop_head_maybe_moved(name) }
                } else if b.merge || b.branch.is_none() && self.place.boundaries.iter().any(|o| o.structure == "break_jump" && o.jumps_to == Some(b.row))
                    // (intG2, D37.2: a loop test's own join where the loop's
                    // exits meet, with no join cell: the merged state there.)
                    || b.looped_exit.is_some() && branch.is_none_or(|br| self.table.join_cell(self.body.function.body, br, self.rap).is_none()) {
                    // geoM (M1): a break target where the routes meet in
                    // different states: the merged cell, and the `break`s
                    // whose paths arrive here beside the code they skip.
                    let cell = b.point.and_then(|p| self.table.row_plan_cell(self.body.function, self.column_key(), p)).and_then(|o| o.cell.ok());
                    self.merge_title(cell, b, before)
                } else { self.join_title(branch, b.row, before) };
                lines.push(text);
                // (A loan that ended on an incoming path and is lent again
                // here, because another incoming path still carries it.)
                if let Some(key) = &b.branch {
                    for end in self.body.model.ends.iter().filter(|end| end.reason == crate::facts::draw_model::EndReason::LoanEnds
                        && (matches!(&end.lender, Some(Lender::Column(l) | Lender::Deref(l)) if l == name) || end.lent_columns.contains(name))) {
                        for _ in end.rejoins.iter().filter(|r| r.branch.as_ref() == Some(key) && end.row != b.row) {
                            if let Some(text) = rejoin_restriction(end, name) {
                                if !lines.contains(&text) { lines.push(text); }
                            }
                        }
                    }
                }
            }
            // A loop's closing brace, where the place's line goes round
            // again, or (in a loop nothing breaks out of) runs on: the code
            // after the loop never runs, so nothing is dropped here (#1057).
            // A call that never returns, where the place's line ends: the
            // code after it never runs, and whether anything is dropped
            // depends on how the call leaves (a panic unwinds and drops it).
            "never_returns" => if let Some(call) = &b.call {
                events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
                let call = styled_name_html(call);
                // TEMP: a temporary's line ends with the call; its cleanup
                // drop is the call's own unwind record, if it has one.
                if let Some(t) = self.temporary() {
                    let mut text = format!("The timeline for {n} ends here because this call never returns.");
                    if t.extended { text.push_str(" A let binding kept this temporary alive past the end of its statement."); }
                    // (A closure call's cleanup is an unwind note, D41, and
                    // without it nothing is said of a drop.)
                    let closure = b.never_returns.is_some_and(|(at, _)| self.body.model.never_returning.calls.contains(&at));
                    let panics = b.never_returns.is_some_and(|(_, panics)| panics);
                    let cleanup: Vec<_> = b.never_returns
                        .map(|(at, _)| self.body.model.drop_records.iter().filter(|d| d.temporary
                        && d.route == crate::facts::schema::DropRoute::Unwind && d.how != "nothing_to_drop"
                        && d.place.local.index() == t.local && d.id.occurrence.exit == Some(at)).collect()).unwrap_or_default();
                    // (D41: a call's cleanup is an unwind note unless the call
                    // starts a panic, `panic!`; a closure's always is.)
                    let stated = !cleanup.is_empty() && (unwind_notes() || panics && !closure);
                    // (The cleanup's own margin note states each drop record.)
                    if stated {
                        text.push_str(if panics { " As the panic unwinds, the temporary is dropped during cleanup." }
                            else { " If the call unwinds, the temporary is dropped during cleanup." });
                    } else if !cleanup.is_empty() && !closure {
                        text.push_str(" If the call never ends or ends the program, the temporary is never dropped.");
                    } else if t.needs_drop && before.is_some_and(has_value) && !closure {
                        text.push_str(" Whatever it holds is never dropped.");
                    }
                    lines.push(text);
                } else {
                // (What its cleanup drops of the place: the call's own
                // unwind drop records, which know a part already moved.)
                let (at, panics) = b.never_returns.map_or((None, false), |(at, panics)| (Some(at), panics));
                // (A local closure whose MIR has no return, `NeverReturning`:
                // MIR goes on past its call, but nothing after it runs. What
                // its cleanup drops is an unwind note, D41.)
                let closure = at.is_some_and(|at| self.body.model.never_returning.calls.contains(&at));
                // (D41: so is a `-> !` call's that may panic, `quit()`; only a
                // panic it starts, `panic!`, is the path's way on.)
                let drops = at.filter(|_| (panics && !closure) || unwind_notes()).map_or_else(Vec::new, |at| self.cleanup_drops_at(at));
                let stated: Vec<(String, bool)> = drops.iter().map(|d| self.cleanup_drop_clause(d)).collect();
                let whole = stated.iter().all(|(_, whole)| *whole);
                let clauses: Vec<String> = stated.into_iter().map(|(clause, _)| clause).collect();
                for d in &drops {
                    self.stated_effects.borrow_mut().push(d.id.clone());
                    self.stated_cleanup.borrow_mut().insert(effect_token(&d.id));
                }
                let called = if b.call.as_deref().is_some_and(|c| !c.is_empty()) { format!("The call {}", styled_name_html(&format!("{}()", b.call.as_deref().unwrap_or_default()))) }
                    else { "This closure call".to_owned() };
                let closure_text = format!("{called} never returns: no path through the closure's body returns, so the code after the call never runs");
                lines.push(if closure && (self.rap.is_ref() || self.rap.drops_nothing()) {
                    format!("{closure_text}. {n} holds no resource to drop")
                } else if closure && drops.is_empty() {
                    format!("{closure_text}, and {n}'s timeline ends here")
                } else if closure {
                    let rest = if whole { "it is never dropped".to_owned() } else { format!("whatever {n} still holds is never dropped") };
                    format!("{closure_text}. If it panics, {} as the panic unwinds; if it never ends or ends the program, {rest}", clauses.join("; "))
                } else if self.rap.is_ref() || self.rap.drops_nothing() {
                    format!("{call} doesn't return here, so the code after it never runs. {n} holds no resource to drop")
                } else {
                    // (Without a record of its own (a cleanup shared with an
                    // earlier call's), say only what the place's state shows.)
                    let owned = before.is_some_and(|p| p.init == "own" && !p.partial);
                    let (clauses, whole) = if !clauses.is_empty() { (clauses.join("; "), whole) }
                        else if owned { (format!("{n}'s {res} is dropped"), true) }
                        else { (format!("whatever {n} still holds is dropped"), false) };
                    if panics {
                        format!("{call} doesn't return here, so the code after it never runs: it starts a panic. As the panic unwinds, {n} goes out of scope here; {clauses} here")
                    } else {
                        let rest = if whole { "it is never dropped".to_owned() } else { format!("whatever {n} still holds is never dropped") };
                        // (D41: the panic case is an unwind note; the program
                        // ending, or the call never ending, is not.)
                        if unwind_notes() {
                            format!("{call} doesn't return here, so the code after it never runs. If it panics, {clauses} as the panic unwinds; if it never ends or ends the program, {rest}")
                        } else {
                            let rest = if whole { format!("{n}'s {res} is never dropped") } else { rest };
                            format!("{call} doesn't return here, so the code after it never runs. If it never ends or ends the program, {rest}")
                        }
                    }
                });
                }
            }
            // Where a loop's exits meet and the place holds its value on
            // every one of them (`draw_model`'s loop exit).
            // geoM (M1): a `break` whose path goes on beside the code it
            // skips, to the join where the block or loop ends.
            "break_jump" => if let Some(to) = b.jumps_to {
                events.push("break_jump");
                let cond = match self.body.exits.get(&b.row).map(Vec::as_slice) {
                    Some([exit @ (Exit::BreakBlock | Exit::BreakLoop)]) => exit.condition(b.row),
                    _ => format!("On the path through the `break` at L{}", b.row),
                };
                // (A loop's head: the path where its condition is false.)
                let head = b.looped.is_some_and(|lp| lp.head == b.row);
                let what = if self.rap.is_ref() { "reference" } else { res };
                let holds = match before.map(|p| (p.init, p.partial)) {
                    Some(("maybe", _)) => format!("{n} may hold its {what}"),
                    Some((_, true)) | Some(("partly", _)) => format!("{n} still holds what is left of its {what}"),
                    _ => format!("{n} still holds its {what}"),
                };
                // (The renderer qualifies a dot on a leaving path with its
                // exit's condition, D10; elsewhere the sentence names it.)
                let prefixed = leaves_undivided && matches!(self.body.exits.get(&b.row).map(Vec::as_slice), Some([_]));
                // (G6: no later row is named; the jump's stroke shows where.)
                let _ = to;
                let target = if b.looped.is_some() || matches!(self.body.exits.get(&b.row).map(Vec::as_slice), Some([Exit::BreakLoop])) { "where the loop ends" } else { "where the block ends" };
                lines.push(if head { format!("On the path that leaves the loop at its head, {holds}: that path skips the loop's body and goes on where the loop ends") }
                    else if prefixed { format!("{holds}: that path skips the code below and goes on {target}") }
                    else { format!("{cond}, {holds}: that path skips the code below and goes on {target}") });
            }
            "loop_exit" => if let Some(lp) = b.looped {
                events.push("loop_exit_kept");
                // (A recorded note for this exit, which knows whether every
                // `break` comes after a new value, says it instead.)
                let noted = self.annotations(b.row, AnnKind::Note).iter().any(|a| a.ingredients.iter()
                    .any(|i| matches!(i, Ingredient::NoteEvent(ev) if matches!(**ev, ExternalEvent::LoopExitKept { .. }))));
                let way = if lp.bare { "the code after the loop is reached only through a `break`, and it holds one at every `break`" }
                    else { "it holds one on every way out of the loop" };
                if !noted {
                    lines.push(if self.rap.is_ref() { format!("{n} holds a reference here: {way}") }
                        else if lp.bare { hm::event_dot_loop_exit_kept(name, false, self.rap.holds_value()) }
                        else { format!("{n} owns a {res} here: it owns one on every way out of the loop") });
                }
            }
            "loop_end" => if let Some(lp) = b.looped {
                if lp.ends {
                    events.push("loop_end");
                    let what = if self.rap.is_ref() { "reference" } else { res };
                    if b.pass_scope {
                        // D31: a binding of the loop body goes out of scope
                        // every pass; say what that drops.
                        let dropped = if self.rap.is_ref() || self.rap.drops_nothing() { "nothing is dropped".to_owned() }
                            else { format!("its {what} is dropped here") };
                        // (D33: not every pass creates it, past a guard.)
                        let pass = if self.place.locals.iter().any(|l| self.body.model.pass_locals_partial.contains(l)) { "each pass that gets this far" } else { "each pass" };
                        lines.push(format!("{n} goes out of scope at the end of {pass}; {dropped}"));
                    } else {
                        lines.push(format!("{n} still holds its {what} where the loop goes back to its start"));
                    }
                } else {
                    use crate::svg_generator::data::LoopExits;
                    events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
                    let owns = !self.rap.is_ref() && !self.rap.drops_nothing();
                    let moved = self.place.boundaries.iter().any(|o| o.row >= lp.head && o.row <= lp.end && o.effects.contains(&Fx::Move));
                    lines.push(hm::event_dot_loop_runs_on(name, owns, if lp.returns { LoopExits::Dropping } else { LoopExits::Other }, moved));
                }
            }
            _ => {}
        }

        // S2: the binding comes into existence here, where its `let`
        // finishes (`BindingCompletion`): before the row's other effects,
        // and before a join's account of the branches.
        if b.binds.is_some() {
            if b.structure != "join" { events.push("acquire"); }
            lines.insert(0, format!("{} here, where its `let` finishes", self.binding_value(local).1));
            // (cn2w3 W2.0b: a block's or loop's value names its source on
            // each path that gives it, a `break`'s or the block's tail's.)
            if let Some(sources) = self.staged_let_sources(b.row, local) { lines.insert(1, sources); }
        }

        let is_projected_move_arrow = |a: &Arrow| -> bool {
            self.body.model.arrow_records.iter().any(|r| {
                r.arrow == *a && self.body.model.source_is_part(r, name).unwrap_or(r.projected)
            })
        };
        let place_source = |a: &Arrow| self.body.model.records_of(a).any(|r| r.from_call.is_none());
        let mine = |a: &&Arrow| place_source(a) && match a {
            Arrow::Move { from, .. } if from == name && !is_projected_move_arrow(a) => true,
            Arrow::Copy { from, .. } | Arrow::Return { from, .. } if from == name => true,
            _ => false,
        };
        let deref_write_here = self.arrows_at(b.row).any(|a| matches!(a,
            Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == &format!("*{name}")))
            || self.body.deref_writes.contains_key(&(name.clone(), b.row))
                && self.table.is_box(self.body.function, name)
                && before.is_some_and(has_value)
                && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name));
        let proj_moves = self.projected_moves_at(b, after_cell);
        let has_whole_move_out = self.arrows_at(b.row).any(|a| mine(&a))
            || before.is_some_and(has_value) && after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Moved { .. })));
        let has_move_out = has_whole_move_out || !proj_moves.is_empty();
        // Checked-only moves have an effect but no runtime arrow. Parent
        // attachment boundaries can instead carry the child's arrow at the
        // same compiler occurrence. Both identify the projected source.
        let projected_move = b.occurrences.iter().any(|occurrence| {
            let crate::facts::draw_model::EffectSlot::Place(source) = &occurrence.id.slot else { return false };
            occurrence.id.role == Fx::Move && self.body.model.column_places.get(name).is_some_and(|columns|
                !columns.contains(source) && columns.iter().any(|p|
                    p.local == source.local && source.projection.starts_with(&p.projection)))
        }) || self.body.model.arrow_records.iter().any(|record| record.effect.as_ref()
            .is_some_and(|effect| b.at == Some(effect.occurrence.at))
            && matches!(&record.arrow, Arrow::Move { .. } | Arrow::Return { .. })
            && self.body.model.source_is_part(record, name) == Some(true));
        if self.table.is_box(self.body.function, name)
            && projected_move {
            lines.push("Moving the contents does not move the Box; any allocation it still owns is freed when the Box is dropped".to_owned());
        }
        let assigned_here = after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { .. })))
            || self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name));
        let gains_value = self.place.legs.iter()
            .filter(|(l, _)| **l == b.leg || l.is_empty() || b.leg.starts_with(&format!("{l}/")))
            .any(|(_, ivs)| ivs.iter().any(|iv| iv.from == b.row && iv.to > b.row && has_value(&iv.state)));
        // Never turn a move out (whole or projected: `*b`, `arr[0]`, `(opt as Some).0`)
        // into an acquisition of ownership! Only treat `Fx::Move` as `Fx::Init` when
        // there is no outgoing move and the place actually received a value here.
        // (cx-rv3-lfC N8: every move the boundary carries is of another
        // place's value, by its MIR effect: this place is where it goes,
        // `n` for `let n = loop { … break if d { a } else { b } }`.)
        let receives_only = b.occurrences.iter().any(|o| o.id.role == Fx::Move)
            && b.occurrences.iter().filter(|o| o.id.role == Fx::Move).all(|o| matches!(&o.id.slot,
                crate::facts::draw_model::EffectSlot::Place(p) if !self.place.locals.contains(&p.local)));
        let moved_in = !has_move_out && !deref_write_here
            && ((!before.is_some_and(has_value) && (gains_value || leaves_undivided))
                || assigned_here || receives_only);

        // A scope end on the row of an exit the leg goes on past (the model
        // puts a returning arm the place isn't divided at on the leg it
        // leaves): the place's scope can't end on the path that goes on,
        // so it ends on the exit's path (D10).
        let exit_scope_end = continues && !b.effects.is_empty()
            && b.effects.iter().all(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
            && self.place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit");
        let leaves_undivided = leaves_undivided || exit_scope_end;
        let exit_cond = leaves_undivided.then(|| match self.body.exits.get(&b.row).map(Vec::as_slice) {
            Some([exit]) => Some(self.body.exit_words_at(b.route.as_ref().and_then(|r| r.written), b.row).unwrap_or_else(|| exit.condition(b.row))),
            _ => None,
        }).flatten();
        let reassigned_val = (reassigned || gains_value && before.is_some_and(has_value)
            || after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { reassign: true, .. }))))
            && exit_cond.is_none();
        // Task C: whether this boundary's drop is a reassignment's is the
        // compiler's: the drop of the old value at the store
        // (`Drop.at_reassign`) or the store's own `Init(reassign)`; never a
        // value the place's intervals keep past the row (`reassigned_val`
        // still words the new value's arrival).
        let drop_reassigns = b.drops.iter().any(|d| d.at_reassign) || b.reassigned_value;
        let moved_here = (b.effects.contains(&Fx::Move) && !moved_in && has_whole_move_out)
            || has_whole_move_out
            || (b.effects.contains(&Fx::Move) && !moved_in && proj_moves.is_empty())
            || ((before.is_some_and(has_value) || has_whole_move_out)
                && self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Move))
                && proj_moves.is_empty() && !moved_in);
        // INIT.R2: a binding given a newly built aggregate says what was
        // built and what it holds (`Construction`), not just "a resource".
        // (A reassignment keeps its account of the old value.)
        let construction = b.at.filter(|_| !(reassigned_val && before.is_some_and(has_value)))
            .and_then(|at| self.body.model.constructions.iter().find(|c| c.at == at && c.column == *name && self.place.locals.contains(&c.local)));
        let resource = self.value_type(name, local).is_some_and(|t| t.resource);
        let constructed = construction.filter(|_| b.staged.is_none()).map(|c| construction_title(name, resource, c));
        let effects = b.effects.iter().filter(|e| !(**e == Fx::Move && moved_in && b.effects.contains(&Fx::Init)))
            .map(|e| if *e == Fx::Move && moved_in { &Fx::Init } else { e });

        let temporary = self.temporary();
        for effect in effects {
            // (A loan end runs after the statement it follows; any other
            // effect at its own occurrence on this boundary.)
            let effect_key = if matches!(effect, Fx::BorrowEnd | Fx::HoldEnd) {
                b.ends.iter().map(|&i| key_at(self.body.model.ends[i].occurrence.at, 1)).min().or(own_key.map(|(x, y, _)| (x, y, 1)))
            } else {
                b.occurrences.iter().find(|o| o.id.role == *effect).map(|o| key_at(o.id.occurrence.at, 0)).or(own_key)
            };
            checkpoints.push((lines.len(), effect_key));
            // D53: a part of a parameter the pattern binds comes from the
            // caller (`ParamArrival`).
            if *effect == Fx::Init { lines.extend(self.param_arrival_line(b)); }
            match effect {
                // TEMP: a compiler temporary's own place, from its MIR facts:
                // its creation, the moves out of it, its destructor.
                Fx::Init if temporary.is_some() => {
                    events.push("acquire");
                    lines.push(self.temporary_init_line(temporary.expect("guarded")));
                }
                Fx::Move if temporary.is_some() => {
                    let moved = self.temporary_move_lines(temporary.expect("guarded"), b);
                    if !moved.is_empty() { events.push("move"); }
                    lines.extend(moved);
                }
                Fx::TempDrop if temporary.is_some() => {
                    // (Its exit's condition qualifies the dot's lines below.)
                    if let Some(dropped) = self.temporary_drop_lines(b, exit_cond.is_some()) {
                        events.push("temporary_drop");
                        // D42: a temporary that holds a resource needing drop gets
                        // the drop marker, as rv3 drew it.
                        if !dropped.is_empty() && self.value_type(name, self.column_key().local).is_some_and(|t| t.needs_drop) { draw_drop = true; }
                        if dropped.is_empty() { lines.push("The temporary value is dropped here".to_owned()); }
                        lines.extend(dropped);
                    }
                }
                // S2: a store into the binding's slot before its `let`
                // finishes: the initializer's value, not yet the binding's.
                // (Before the binding exists nothing moves or copies out of
                // it: a copy or move here is the staged value's receipt too.)
                Fx::Init | Fx::Copy | Fx::Move if b.staged.is_some() => {
                    if events.contains(&"staged_init") { continue; }
                    let staged = b.staged.expect("guarded");
                    events.push("staged_init");
                    // (A reference says what the staged value borrows.)
                    // (The closure called, as written: the result record's
                    // callable at this store.)
                    // (Only a store of the call's own result is that result:
                    // `Some(c())` stored is a Some value, not what c returns.)
                    let result = b.at.and_then(|at| self.closure_result_at(at, name));
                    let call = result.and_then(|r| r.callable.clone()).map_or_else(|| "the closure call".to_owned(), |c| styled_name_html(&c));
                    // (A new aggregate whose every operand is named says
                    // what it holds itself.)
                    let built = construction.filter(|c| c.parts.iter().all(crate::facts::draw_model::transfers::Part::named))
                        .map(|c| if resource { format!("owns a resource: {}", construction_value(resource, c)) }
                            else { format!("is {}", construction_value(resource, c)) });
                    let holds = built.or_else(|| staged_holds(self.table, self.body.function, self.rap, after_cell))
                        .or_else(|| result.is_some().then(||
                            if self.binding_value(local).0 == Some("owns a resource") { format!("is the resource {call} returns") }
                            else { format!("is the value {call} returns") }));
                    // (A reference with no borrow here, a literal's: what it refers to.)
                    let refers = reference_lenders_at(self.body, self.table, self.place, self.rap, &b.leg, b.row, self.cols).filter(|_| self.rap.is_ref())
                        .map(|ls| format!("is a {} reference to {}", if self.rap.is_mutref() { "mutable" } else { "shared" }, ls.into_iter().collect::<Vec<_>>().join(" or ")));
                    lines.push(self.staged_ref_line(b.row, staged).filter(|_| self.rap.is_ref())
                        .unwrap_or_else(|| hm::staged_binding_value(name, staged_pattern(self.body, staged), refers.as_deref().or(holds.as_deref()).or(self.binding_value(local).0), staged.init)));
                }
                // D13: a value the desugaring hands over (the loop's next
                // item, a closure call's result) is stated as the written
                // construct's.
                Fx::Init if matches!(self.init_protocol(b.row), Some(Protocol::ForLoop | Protocol::Call)) => {
                    events.push("acquire");
                    let resource = self.value_type(name, local).is_some_and(|ty| ty.resource);
                    // (The closure called, as written: the result record's
                    // callable at this store.)
                    // (Only a store of the call's own result is that result:
                    // `Some(c())` stored is a Some value, not what c returns.)
                    let result = b.at.and_then(|at| self.closure_result_at(at, name));
                    // (A value built around the call's result is not that
                    // result: st2's construction sentence says what it holds.)
                    if let Some(line) = constructed.clone().filter(|_| result.is_none() && self.init_protocol(b.row) == Some(Protocol::Call)) {
                        lines.push(line);
                        continue;
                    }
                    match (self.init_protocol(b.row), result) {
                        (Some(Protocol::ForLoop), _) => {
                            lines.push(format!("Each pass of the `for` loop gives {n} the iterator's next item"));
                            if resource { lines.push(hm::event_dot_acquire(name)); }
                        }
                        (_, Some(result)) => {
                            let call = result.callable.as_ref().map_or_else(|| "the closure call".to_owned(), |c| styled_name_html(c));
                            lines.push(if resource { format!("{n} acquires ownership of the resource {call} returns") }
                                else { format!("{n} is given the value {call} returns") });
                        }
                        _ => {
                            lines.push(self.binding_value(local).1);
                            // (A part of the new value is the call's result:
                            // `Some((|| 7)())`.)
                            let at = b.at.map(|at| format!("{at:?}"));
                            if let Some(r) = self.body.model.arrow_records.iter().find(|r| r.from_protocol == Some("closure-call") && r.destination_part.is_some()
                                && at.is_some() && (r.at == at || r.result_store == at)
                                && matches!(&r.arrow, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to == name)) {
                                let call = r.callable.as_ref().map_or_else(|| "the closure call".to_owned(), |c| styled_name_html(c));
                                let how = if r.copy_value == Some(true) { "copied" } else { "moved" };
                                lines.push(format!("The value {call} returns is {how} into {}", styled_name_html(r.destination_part.as_deref().unwrap_or_default())));
                            }
                        }
                    }
                }
                Fx::Init if b.structure == "fn_entry" => {
                    events.push("init_ref_param");
                    lines.push(if self.rap.is_ref() {
                        hm::event_dot_ref_init_from_caller(name, self.rap.is_mutref())
                    } else if destination_copy {
                        hm::event_dot_copy_init_from_caller(name)
                    } else if self.rap.is_plain_value() {
                        hm::event_dot_owner_init_from_caller_value(name)
                    } else {
                        hm::event_dot_owner_init_from_caller(name)
                    });
                }
                Fx::Init if b.structure == "fn_entry_field" => {
                    events.push("acquire");
                    let param = self.body.model.params.get(name);
                    lines.push(if self.rap.is_ref() {
                        hm::event_dot_ref_init_from_caller(name, self.rap.is_mutref())
                    } else if let Some(part) = param.filter(|p| !p.whole && !p.copy) {
                        hm::event_dot_param_part_moved_in(name, &part.arg)
                    } else if param.is_some_and(|p| p.copy) {
                        hm::event_dot_copy_init_from_caller(name)
                    } else {
                        // No argument classification: retain only the known origin.
                        format!("{n} comes from the caller")
                    });
                }
                Fx::Init if self.rap.is_closure() => {
                    events.push("acquire");
                    let mut captures: Vec<(String, &'static str)> = Vec::new();
                    for a in self.arrows_at(b.row) {
                        let cap = match a {
                            Arrow::Move { from, to, .. } if to == name => shown(from).map(|f| (f, "moved")),
                            Arrow::Copy { from, to, .. } if to == name => shown(from).map(|f| (f, "copied")),
                            Arrow::Borrow { lender, holder, kind, .. } if holder == name => {
                                let how = match LoanKind::from_fact(kind) {
                                    LoanKind::Mutable => "mutably borrowed",
                                    LoanKind::Unique => "uniquely borrowed",
                                    _ => "immutably borrowed",
                                };
                                shown(lender).map(|f| (f, how))
                            }
                            _ => None,
                        };
                        if let Some(c) = cap {
                            if !captures.contains(&c) { captures.push(c); }
                        }
                    }
                    if self.value_type(name, local).is_some_and(|ty| ty.resource) {
                        lines.push(hm::event_dot_acquire(name));
                    }
                    lines.push(hm::event_dot_closure_bind_with_captures(name, &captures));
                }
                Fx::Init if reference_store => { events.push("acquire"); }
                Fx::Init if self.rap.is_ref() => {
                    events.push("acquire");
                    if b.reassigned_value && before.is_some_and(has_value) {
                        lines.push(format!("{n} is assigned a new reference"));
                    }
                    if !b.effects.contains(&Fx::Borrow) && (!reassigned_val || !before.is_some_and(has_value)) {
                        let pointee_value = self.value_type(name, local).and_then(|t| t.referent_resource).map(|r| !r);
                        // (A reference to a constant, `"hi"` or a promoted
                        // `&5`, borrows nothing: no loan of a place.)
                        let constant = after_cell.is_some_and(|c| !c.holds.is_empty() && c.holds.iter()
                            .all(|&l| self.table.loan(self.body.function, l).is_some_and(|i| i.is_constant())));
                        lines.push(match pointee_value {
                            _ if constant => format!("{n} holds a {} reference to a constant; no variable is borrowed",
                                if self.rap.is_mutref() { "mutable" } else { "shared" }),
                            Some(value) if self.rap.is_mutref() => hm::event_dot_mut_borrow(name, value),
                            Some(value) => hm::event_dot_static_borrow(name, value),
                            None => format!("{n} holds a reference"),
                        });
                    }
                }
                Fx::Init if after_cell.is_some_and(|c| c.holder_type != Some(crate::facts::schema::HolderType::Primitive)
                    && (self.rap.holds_borrow() || c.option_ref_copy().is_some())) => {
                    events.push("acquire");
                    if let Some(cell) = after_cell {
                        if b.reassigned_value {
                            lines.push(format!("{n} is assigned a new value"));
                        }
                        lines.extend(constructed.clone());
                        lines.push(titles::model_holder_title(self.rap, self.table, self.body.function, cell, self.cols));
                    }
                }
                Fx::Init if destination_copy || self.rap.is_plain_value() => {
                    events.push("acquire");
                    let from = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if to == name => {
                            let f = shown(from)?;
                            self.body.model.places.contains_key(&f).then_some(f)
                        }
                        _ => None,
                    });
                    // (A store into a part of the place, `grid[1][0] = 7` or
                    // `*p = 2`, gives that part a new value, not the place.)
                    if let Some(part) = b.assigned_part.as_deref().filter(|_| !b.reassigned_value && before.is_some_and(has_value)) {
                        lines.push(part_assigned_title(name, part));
                    } else if reassigned_val && before.is_some_and(has_value) && (self.rap.is_copy_owner() || assigned_here || b.reassigned_value) {
                        lines.push(match from {
                            Some(f) if destination_copy && whole_copy => hm::event_dot_copyable_assign_copy(name, &f),
                            _ => hm::event_dot_copyable_assign(name),
                        });
                    } else if let Some(line) = constructed.clone() {
                        lines.push(line);
                    } else {
                        let line = if self.rap.is_plain_value() { hm::event_dot_acquire_value(name) } else { hm::event_dot_acquire_copyable(name) };
                        lines.push(match self.parent_receipt(b) { Some(source) => format!("{line}, part of {source}"), None => line });
                    }
                }
                Fx::Init if deref_write_here => {
                    events.push("acquire");
                    let star = format!("*{name}");
                    let maybe = before_cell.and_then(|c| {
                        let p = c.parts.as_ref()?;
                        if p.moved.contains(&star) {
                            None
                        } else if p.maybe.contains(&star) {
                            Some((false, true))
                        } else {
                            None
                        }
                    });
                    let was_empty = before_cell.is_some_and(|c| {
                        c.parts.as_ref().is_some_and(|p| p.moved.contains(&star) || p.maybe.contains(&star))
                    });
                    // (What the store drops is what drop elaboration drops
                    // there, its at-reassign drop records: nothing, where
                    // the parts that need it were moved out.)
                    let reassign_drops: Vec<_> = self.place.boundaries.iter().filter(|o| o.row == b.row && o.leg == b.leg)
                        .flat_map(|o| &o.drops).filter(|d| d.at_reassign && d.how != "nothing_to_drop").collect();
                    let moved_parts: Vec<String> = before_cell.and_then(|c| c.parts.as_ref())
                        .map(|p| p.moved.iter().filter(|m| m.trim_start_matches('*').starts_with(name.as_str()) && m.trim_start_matches('*') != name.as_str())
                            .map(|m| m.trim_start_matches('*').to_owned()).collect()).unwrap_or_default();
                    if was_empty {
                        lines.push(hm::event_dot_box_contents_write_after_move(&star, None, maybe));
                    } else if reassign_drops.is_empty() && !moved_parts.is_empty() {
                        events.push("reassign_no_drop");
                        let moved: Vec<String> = moved_parts.iter().map(|m| styled_name_html(m)).collect();
                        lines.push(format!("{} is given a new value. Its previous {} {} moved out earlier. The previous value needs no further drop at this store",
                            styled_name_html(&star), moved.join(" and "), if moved.len() > 1 { "were" } else { "was" }));
                    } else {
                        if !reassign_drops.is_empty() {
                            events.push("owner_drop_at_reassign");
                            if before.is_some_and(|p| p.init == "own" && !p.partial) { draw_drop = true; }
                        }
                        lines.push(self.box_payload_overwrite(name, b.row));
                    }
                }
                Fx::Init => {
                    events.push("acquire");
                    lines.push(constructed.clone().unwrap_or_else(|| match self.parent_receipt(b) {
                        Some(source) => format!("{}, part of {source}", hm::event_dot_acquire(name)),
                        None => hm::event_dot_acquire(name),
                    }));
                }
                // A receipt attached to a reference store changes its
                // referent. It does not move the reference itself.
                Fx::Move if reference_receipt => {}
                // (tr3: a part with no column of its own moved out,
                // `drop(b.inner.y)`: named as the source writes it.)
                Fx::Move if self.part.borrow().is_some() => {
                    let part = self.part.borrow().clone().unwrap_or_default();
                    let moved = self.arrows_at(b.row).filter(|a| matches!(a, Arrow::Move { from, .. } if *from == part)).collect::<Vec<_>>();
                    let Some(Arrow::Move { to, .. }) = moved.first() else { continue };
                    events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" });
                    let shown_part = crate::expr_visitor_utils::display_text(&part);
                    // (Its column keeps the rest: never worded as the whole moved.)
                    let what = format!("Part of {n}'s {res} ({})", styled_name_html(&shown_part));
                    lines.push(match destination(to).as_deref() {
                        Some("drop") | Some("std::mem::drop") => format!("{what} is moved into drop, which drops it"),
                        // (D22: not `into_iter`, the call the loop makes.)
                        Some(t) if self.into_loop_call(b.row, t) => format!("{what} is moved into {}", hm::LOOP_ITERATOR_HOLDER),
                        Some(t) => format!("{what} is moved to {}", styled_name_html(t)),
                        None => format!("{what} is moved out"),
                    });
                }
                Fx::Move => {
                    events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" });
                    // A copied sibling is not a whole-value move. Keep this
                    // distinction local to the transfer wording: a row's
                    // coalesced transfers do not decide drops on other exits.
                    let moves_whole = self.arrows_at(b.row).any(|a|
                        matches!(a, Arrow::Move { from, .. } | Arrow::Return { from, .. } if from == name)
                            && !is_projected_move_arrow(a));
                    if let Some((dest, passed)) = self.body.teaching.captures.get(&(name.clone(), b.row)) {
                        let dest = styled_name_html(dest);
                        let dest = if *passed { format!("the closure passed to {dest}") } else { format!("closure {dest}") };
                        lines.push(if self.rap.is_ref() {
                            let how = if self.rap.is_mutref() { "mutable" } else { "shared" };
                            format!("{n}'s {how} reference is moved into {dest}; the data it points to is not moved")
                        } else { format!("{n}'s {res} is moved into {dest}") });
                    } else if let Some(fates) = self.body.teaching.calls.get(&(name.clone(), b.row)) {
                        lines.push(hm::event_dot_closure_call_once(name, Some(fates), crate::svg_generator::data::CallTiming::Direct));
                    } else if !proj_moves.is_empty() && !moves_whole {
                        for (field, dest) in &proj_moves {
                            let f_html = styled_name_html(field);
                            // (The parent's noun names the whole; the moved
                            // part's own MIR type, when it has a column, says
                            // whether dropping it frees nothing.)
                            let part_value = self.value_type(field, self.column_key().local).is_some_and(|t| !t.resource);
                            let part = format!("Part of {n}'s {res} ({f_html})");
                            // (G1: an element MIR names exactly, `a[0][0]`, is
                            // named as the moved value.)
                            let element = field.contains('[') && !field.contains("[_]") && !field.contains(' ');
                            let line = match dest.as_deref() {
                                Some(to) if element && !matches!(to, "drop" | "std::mem::drop" | "<return>") => {
                                    let noun = if part_value { "value" } else { "resource" };
                                    format!("{f_html}'s {noun} is moved to {} (part of {n}'s {res})", styled_name_html(to))
                                }
                                Some("drop") | Some("std::mem::drop") => hm::event_dot_move_to_drop(field, &"drop".to_owned(), part_value, ""),
                                Some("<return>") => format!("{part} is moved to the caller"),
                                Some(to) => format!("{part} is moved to {}", styled_name_html(to)),
                                _ => format!("{part} is moved out"),
                            };
                            lines.push(self.with_move_condition(b, field, line));
                        }
                    } else {
                        let exact_transfer = b.at.and_then(|at| {
                            let at = format!("{at:?}");
                            self.body.model.arrow_records.iter().find(|r| r.at.as_ref() == Some(&at)
                                && matches!(&r.arrow, Arrow::Move { from, .. } | Arrow::Return { from, .. } if from == name))
                        });
                        let fact_move = self.fact_move(b);
                        // (Moved whole with the place it is part of, `drop(value)`
                        // for `value.0.0`: that place and where it went.)
                        let with_parent = fact_move.filter(|i| exact_transfer.is_none() && i.from != *name && i.runs).and_then(|i| {
                            let parent = self.body.model.arrow_records.iter().find(|r| r.effect.as_ref() == Some(&i.id)
                                && matches!(&r.arrow, Arrow::Move { from, .. } | Arrow::Return { from, .. } if *from == i.from));
                            // (Where the parent's own dot says it went: into a method
                            // call as written, into an aggregate (`a tuple`), or its
                            // record's destination; else the fact's, where it names a
                            // call or a drawn place.)
                            // (D19: an operator's operand, into the expression as written.)
                            let operator = self.body.operator_moves.get(&format!("{:?}", i.id.occurrence.at))
                                .or_else(|| parent.and_then(|r| r.at.as_ref()).and_then(|at| self.body.operator_moves.get(at)));
                            let to = match (receiver_call(self.body, parent, &i.from).or_else(|| operator.cloned()), parent) {
                                (Some(call), _) => Some(format!("into {}", styled_name_html(&call))),
                                (None, Some(r)) if r.destination_label.is_some() => r.destination_label.as_deref().map(|l| format!("to {}", styled_name_html(l))),
                                (None, Some(r)) => match &r.arrow {
                                    Arrow::Return { .. } => Some("the caller".to_owned()),
                                    Arrow::Move { to, .. } => destination(to),
                                    _ => None,
                                },
                                (None, None) => self.fact_destination(&i.to),
                            }?;
                            Some((i.from.clone(), match to.as_str() {
                                "drop" | "std::mem::drop" | "the caller" => to,
                                _ if to.starts_with("into ") || to.starts_with("to ") => to,
                                _ => format!("to {}", styled_name_html(&to)),
                            }))
                        });
                        let aggregate = exact_transfer.and_then(|r| r.destination_label.clone());
                        let exact_destination = exact_transfer.and_then(|r| match &r.arrow {
                            Arrow::Return { .. } => Some("the caller".to_owned()),
                            Arrow::Move { to, .. } => aggregate.clone().or_else(|| destination(to)),
                            _ => None,
                        });
                        // (The move this boundary makes, at its own MIR
                        // location, first: `take(s)` and `drop(s)` in two arms
                        // of one row are two moves, N5.)
                        let row_to = self.arrows_at(b.row).filter(mine).find_map(|a| match a {
                            Arrow::Return { .. } => Some("<return>".to_owned()),
                            Arrow::Move { to, .. } => destination(to),
                            _ => None,
                        });
                        let to = exact_transfer.and_then(|r| match &r.arrow {
                            Arrow::Return { .. } => Some("<return>".to_owned()),
                            Arrow::Move { to, .. } => destination(to),
                            _ => None,
                        }).or_else(|| row_to.clone()).or_else(|| after_cell.and_then(|c| c.why.iter().find_map(|w| match w {
                            Why::Moved { to } => shown(to),
                            _ => None,
                        }))).or(aggregate).or_else(|| fact_move.filter(|i| i.from == *name).and_then(|i| self.fact_destination(&i.to)))
                            .or_else(|| self.macro_or_callee(b.row, AnnKind::Move).map(|(c, _)| c));
                        let folded = to.as_deref().and_then(|to| protocol(self.body, b.row, to)).or_else(|| row_to.as_deref().and_then(|to| protocol(self.body, b.row, to)))
                            .filter(|p| *p != Protocol::Deref);
                        // (T2: a payload moved out of the place, `(opt as Some).0`,
                        // and where it went.)
                        // (Or a part returned to the caller, `*b` of a Box: the
                        // Box itself stays, so `b` isn't moved, F024.)
                        let partial_move = (!has_whole_move_out || !moves_whole && projected_move).then(|| self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                            Arrow::Move { from, to, row } if self.body.model.source_is_part(r, name) == Some(true)
                                && r.at == b.at.map(|at| format!("{at:?}")) && b.at.is_some()
                                && *row == b.row && from == name => Some((r, destination(to))),
                            Arrow::Return { from, row } if self.body.model.source_is_part(r, name) == Some(true)
                                && r.at == b.at.map(|at| format!("{at:?}")) && b.at.is_some()
                                && *row == b.row && shown(from).as_deref() == Some(name.as_str()) => Some((r, Some("the caller".to_owned()))),
                            _ => None,
                        })).flatten();
                        let via = to.as_deref().map(|to| format!(" ({})", styled_name_html(to))).unwrap_or_default();
                        let to_caller = to.as_deref() == Some("<return>") || to.as_deref() == Some("the caller");
                        // (A moved `&mut` is a reference, never a resource.)
                        let res = if self.rap.is_ref() { "reference" } else { res };
                        // (S2: moved into an initializer's value a `let` binding
                        // gets only where its `let` finishes.)
                        let staged_of = |source: &str| self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                            Arrow::Move { from, to, row } if from == source && *row == b.row => r.staged_binding.zip(shown(to).map(|to| {
                                // (A part in a `let`'s value, `Some(..)` or a
                                // tuple: the binding is what gets the value.)
                                let base = crate::facts::draw_model::payload_base(&to);
                                if base.len() == to.len() { to } else { base.split(['.', '[']).next().unwrap_or(base).to_owned() }
                            })),
                            _ => None,
                        });
                        let staged_to = staged_of(name);
                        // (D19: an operand an overloaded operator takes by value
                        // goes into the expression as written, `s1 + &s2`, not to
                        // the trait's method.)
                        let operator_into = b.at.and_then(|at| self.body.operator_moves.get(&format!("{at:?}")))
                            .filter(|_| exact_destination.as_deref().is_some_and(|d| crate::facts::draw_model::operator_symbol(d).is_some()
                                || matches!(d, "eq" | "ne" | "lt" | "le" | "gt" | "ge")))
                            .cloned();
                        let pointee = || format!("(not the {} it points to)", if self.rap.points_to_copy() { "value" } else { "resource" });
                        let reference = if self.rap.is_mutref() { "mutable reference" } else { "immutable reference" };
                        lines.push(match (to.as_deref(), folded) {
                            // (D46.2: a move in code that never runs, past a
                            // constant switch: the borrow checker still checks
                            // it, but nothing is moved.)
                            _ if fact_move.is_some_and(|i| !i.runs) && exact_transfer.is_none() => {
                                let what = if self.rap.is_ref() { reference } else { res };
                                let into = fact_move.and_then(|i| self.fact_destination(&i.to)).map(|t| format!(" to {}", styled_name_html(&t))).unwrap_or_default();
                                format!("{n}'s {what} would be moved{into} here, but this code never runs; the borrow checker still checks it as if it could run")
                            }
                            // (A part moved with its whole into a `let`'s
                            // staged value, `let (a, b) = loop { .. break p; }`:
                            // where the whole goes, the loop's value, and which
                            // bindings get it, never one of them alone.)
                            (_, None) if with_parent.as_ref().is_some_and(|(parent, _)| staged_of(parent).is_some()) => {
                                let (parent, _) = with_parent.clone().expect("guarded");
                                let (sb, to) = staged_of(&parent).expect("guarded");
                                let what = format!("{n}'s {res} is moved with {} into", styled_name_html(&parent));
                                hm::staged_binding_move(&what, &to, staged_pattern(self.body, sb), sb.init)
                            }
                            (_, None) if with_parent.is_some() => {
                                let (parent, to) = with_parent.clone().expect("guarded");
                                let parent = styled_name_html(&parent);
                                match to.as_str() {
                                    "drop" | "std::mem::drop" if !self.rap.is_ref() => format!("{n}'s {res} is moved into drop with {parent}, which drops it"),
                                    "drop" | "std::mem::drop" => format!("{n}'s {reference} is moved into drop with {parent} {}", pointee()),
                                    "the caller" if self.rap.is_ref() => format!("{n}'s {reference} is moved to the caller with {parent} {}", pointee()),
                                    "the caller" => format!("{n}'s {res} is moved to the caller with {parent}"),
                                    _ if self.rap.is_ref() => format!("{n}'s {reference} is moved {to} with {parent} {}", pointee()),
                                    _ => format!("{n}'s {res} is moved {to} with {parent}"),
                                }
                            }
                            // (D22: not `into_iter` or `branch`, the calls the desugaring makes.)
                            (_, Some(Protocol::ForLoop)) => format!("{n}'s {res} is moved into the `for` loop's iterator"),
                            (_, Some(Protocol::Try)) => format!("{n}'s {res} is moved into the `?` operator"),
                            (_, Some(Protocol::Call)) => format!("{n} is moved into the call {}: a closure called by value (`FnOnce`) is used up by the call", styled_name_html(&format!("{name}()"))),
                            (_, Some(Protocol::Index)) => format!("{n}'s {res} is moved into the indexing{via}"),
                            (_, Some(Protocol::Deref)) => unreachable!("filtered above"),
                            // (Where the reference went, when an arrow record or
                            // its move fact says.)
                            (Some(t), None) if self.rap.is_ref() && !to_caller && (exact_destination.is_some() || fact_move.is_some_and(|i| i.from == *name)) =>
                                match receiver_call(self.body, exact_transfer, name).or_else(|| operator_into.clone()) {
                                    Some(call) => format!("{n}'s {reference} is moved into {} {}", styled_name_html(&call), pointee()),
                                    None => format!("{n}'s {reference} is moved to {} {}", styled_name_html(exact_destination.as_deref().unwrap_or(t)), pointee()),
                                },
                            _ if self.rap.is_ref() => hm::event_dot_ref_moved(name, to_caller, self.rap.points_to_copy(), self.rap.is_mutref()),
                            (Some("drop") | Some("std::mem::drop"), None) => hm::event_dot_move_to_drop(name, &"drop".to_owned(), self.rap.holds_value(), &self.rap.drop_note()),
                            (_, None) if (!to_caller || !moves_whole) && partial_move.is_some() => {
                                let (record, to) = partial_move.unwrap();
                                let source = payload_source(self.body, &record.arrow)
                                    .or_else(|| record.place_label.as_deref().and_then(source_place_label));
                                let what = source.as_deref().map(styled_name_html).unwrap_or_else(|| format!("the value inside {n}"));
                                // (What a Box held, `*b`, leaving it: "*b's resource is
                                // moved", as for `drop(*b)`.)
                                let noun = if record.value_type.is_some_and(|t| t.resource) { "resource" } else { "value" };
                                match to { Some(to) if to == "the caller" && source.as_deref().is_some_and(|l| l.starts_with('*')) =>
                                        format!("{what}'s {noun} is moved to the caller"),
                                    Some(to) if to == "the caller" => format!("Move from {what} to the caller"),
                                    Some(to) => format!("Move from {what} to {}", styled_name_html(&to)),
                                    None => format!("{what} is moved out") }
                            },
                            (_, None) if to_caller => format!("{n}'s {res} is moved to the caller"),
                            (_, None) if staged_to.is_some() => {
                                let (sb, to) = staged_to.expect("guarded");
                                let what = format!("{n}'s {res} is moved into");
                                let text = hm::staged_binding_move(&what, &to, staged_pattern(self.body, sb), sb.init);
                                // (Into a binding of the same name: that one, told apart.)
                                if crate::expr_visitor_utils::display_text(&to) == crate::expr_visitor_utils::display_text(name) {
                                    let other = told_apart(self.body, &to, None, &self.place.locals);
                                    match text.rfind(&styled_name_html(&to)) {
                                        Some(i) => format!("{}{other}{}", &text[..i], &text[i + styled_name_html(&to).len()..]),
                                        None => text,
                                    }
                                } else { text }
                            }
                            (_, None) if operator_into.is_some() && partial_move.is_none() =>
                                format!("{n}'s {res} is moved into {}", styled_name_html(operator_into.as_deref().expect("guarded"))),
                            // (D17: moved in as a method call's receiver: into
                            // that call as written, `shoes.into_iter()`.)
                            (_, None) if receiver_call(self.body, exact_transfer, name).is_some() =>
                                format!("{n}'s {res} is moved into {}", styled_name_html(&receiver_call(self.body, exact_transfer, name).unwrap_or_default())),
                            (_, None) if exact_destination.is_some() => {
                                let to = exact_destination.as_ref().unwrap();
                                let to = if crate::expr_visitor_utils::display_text(to) == crate::expr_visitor_utils::display_text(name) {
                                    told_apart(self.body, to, None, &self.place.locals)
                                } else { styled_name_html(to) };
                                format!("{n}'s {res} is moved to {to}")
                            }
                            // (No arrow record: the move fact's destination.)
                            (Some(t), None) if fact_move.is_some_and(|i| i.from == *name && self.fact_destination(&i.to).as_deref() == Some(t)) =>
                                format!("{n}'s {res} is moved to {}", styled_name_html(t)),
                            // (D53: into a static or an aggregate, by the MIR use
                            // of the temporary the fact layer names.)
                            _ if self.consumer_words(b, Fx::Move).is_some() => {
                                let into = styled_name_html(&self.consumer_words(b, Fx::Move).unwrap_or_default());
                                if self.rap.is_ref() { format!("{n}'s {reference} is moved into {into} {}", pointee()) } else { format!("{n}'s {res} is moved into {into}") }
                            }
                            _ => hm::event_dot_move_to(name, self.rap.holds_value()),
                        });
                        // (G3: a move on one alternative of an or-pattern, `(true,
                        // (x, _), y) | (false, y, (x, _))`, happens only when its
                        // test says so.)
                        if let Some(line) = lines.pop() { lines.push(self.with_move_condition(b, name, line)); }
                    }
                }
                Fx::Copy if self.body.model.transfers.iter().any(|t| t.source_side && t.how == "copy"
                    && b.at == Some(t.at) && self.place.locals.contains(&t.local) && t.column == *name) => {
                    // The exact source/component clause below replaces the
                    // generic whole-column copy sentence, especially for *r.f.
                    events.push("duplicate");
                }
                Fx::Copy => {
                    let is_proj_of = |label: &str| {
                        label == format!("*{name}")
                            || label.starts_with(&format!("{name}["))
                            || label.starts_with(&format!("{name}."))
                    };
                    let proj_copy_label = self.body.model.arrow_records.iter().find_map(|r| {
                        if arrow_row(&r.arrow) != b.row { return None; }
                        let (Arrow::Copy { ref from, .. } | Arrow::Return { ref from, .. }) = r.arrow else { return None };
                        if r.at == b.at.map(|at| format!("{at:?}")) && b.at.is_some() && r.from_columns.contains(name) {
                            if let Some(label) = payload_source(self.body, &r.arrow) { return Some(label); }
                        }
                        if let Some(l) = r.place_label.as_deref().filter(|l| is_proj_of(l)) {
                            return Some(l.to_owned());
                        }
                        if is_proj_of(from) { return Some(from.clone()); }
                        None
                    });
                    let deref_copy = before.is_some_and(has_value) && proj_copy_label.is_some();
                    // (The places this boundary's copies read, by MIR.)
                    let copied: Vec<&crate::facts::schema::TransientPlace> = b.occurrences.iter().filter(|o| o.id.role == Fx::Copy)
                        .filter_map(|o| match &o.id.slot { crate::facts::draw_model::EffectSlot::Place(p) if self.place.locals.contains(&p.local) => Some(p), _ => None }).collect();
                    let source = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Copy { from, .. } | Arrow::Return { from, .. } if from == name));
                    let incoming_copy = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Copy { to, .. } if to == name))
                        || after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { .. })))
                        || !before.is_some_and(has_value);
                    let to_caller = self.arrows_at(b.row).any(|a| place_source(a) && matches!(a, Arrow::Return { from, .. } if from == name));
                    // fx9: a copy into an aggregate (`push((r, &c))`): the
                    // aggregate as written (`a tuple`) and the call it feeds.
                    let aggregate_copy = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Copy { from, to, .. } if from == name && to.ends_with("()") && !to.ends_with("!()") => {
                            let recs: Vec<_> = self.body.model.records_of(a).collect();
                            (!recs.is_empty() && recs.iter().all(|r| r.call.is_none() && r.protocol.is_none() && r.from_protocol.is_none() && r.operand_of.is_empty())
                                && recs.iter().all(|r| r.destination_label.as_ref().is_none_or(|l| !l.contains("returned to the caller"))))
                                .then(|| (recs.iter().find_map(|r| r.destination_label.clone()), to.trim_end_matches("()").to_owned()))
                        }
                        _ => None,
                    });
                    if source || deref_copy {
                        events.push("duplicate");
                        if let Some(label) = proj_copy_label.filter(|_| deref_copy) {
                            lines.push(format!("{}'s value is copied", styled_name_html(&label)));
                        } else if let Some((dest, passed)) = self.body.teaching.copy_captures.get(&(name.clone(), b.row)) {
                            // (A Copy value a `move` closure captures: the copy
                            // is the closure's, T089.)
                            let dest = styled_name_html(dest);
                            let dest = if *passed { format!("the closure passed to {dest}") } else { format!("closure {dest}") };
                            lines.push(format!("{n}'s value is copied into {dest}; {n} can still be used"));
                        } else if self.rap.is_ref() && to_caller {
                            lines.push(hm::event_dot_copy_ref_to_caller(name));
                        } else if let Some(into) = self.body.model.arrow_records.iter().filter(|r| b.at.is_some() && r.at == b.at.map(|at| format!("{at:?}")))
                            // (The copy's own destination is the desugared call,
                            // `into_iter`, `index`: not a read inside the loop.)
                            .filter(|r| matches!(&r.arrow, Arrow::Copy { to, .. } if to.strip_suffix("()")
                                .is_some_and(|callee| self.body.protocol_calls.contains(callee.rsplit("::").next().unwrap_or(callee)))))
                            .find_map(|r| match (&r.arrow, r.protocol) {
                                (Arrow::Copy { from, .. }, Some("for-loop")) if from == name => Some("the `for` loop's iterator"),
                                (Arrow::Copy { from, .. }, Some("index")) if from == name => Some("the indexing"),
                                _ => None,
                            }) {
                            // (D13, G4: a copy into a desugared protocol, folded
                            // into this dot: where it goes, as the student wrote.)
                            lines.push(with_code_spans(&if self.rap.is_ref() {
                                format!("{n}'s reference is copied into {into} (not the {} it points to)", if self.rap.points_to_copy() { "value" } else { "resource" })
                            } else { format!("{n}'s value is copied into {into}") }));
                        } else if let Some((aggregate, callee)) = aggregate_copy.filter(|_| !to_caller) {
                            // (fx9: the copy goes into an aggregate the call's
                            // operand is built from; the aggregate has no
                            // column, so the source's dot says so.)
                            lines.push(hm::event_dot_copy_into_aggregate(name, self.rap.is_ref().then(|| self.rap.points_to_copy()), aggregate.as_deref(), &callee));
                        } else if self.rap.is_ref() && !copied.is_empty() && copied.iter().all(|p| p.projection.first() == Some(&crate::facts::schema::EndProjection::Deref)) {
                            // (N1: the copy MIR makes is of what the reference
                            // points to, `copy (*r)`, not of the reference.)
                            lines.push(if copied.iter().all(|p| p.projection.len() == 1) {
                                format!("{}'s value is copied", styled_name_html(&format!("*{name}")))
                            } else { format!("A value {n} points to is copied") });
                        } else if let Some(into) = self.consumer_words(b, Fx::Copy).filter(|_| !to_caller).map(|into| styled_name_html(&into)) {
                            // (D53: into a static or an aggregate, by the MIR use
                            // of the temporary the fact layer names.)
                            lines.push(if self.rap.is_ref() {
                                format!("{n}'s reference is copied into {into} (not the {} it points to)", if self.rap.points_to_copy() { "value" } else { "resource" })
                            } else { format!("{n}'s value is copied into {into}") });
                        } else if self.rap.is_ref() {
                            lines.push(hm::event_dot_ref_copied(name, self.rap.points_to_copy()));
                        } else if to_caller {
                            lines.push(hm::event_dot_copy_to_caller(name));
                        } else {
                            lines.push(hm::event_dot_copy_to(name));
                        }
                    } else if incoming_copy {
                        // A propagated Copy effect alone does not identify
                        // a value arriving in this column (e.g. a pattern's
                        // discriminant read). Retain only certified receipts.
                        if !destination_copy && !whole_copy && !component_copy { continue; }
                        events.push("copy");
                        let from = self.arrows_at(b.row).find_map(|a| match a {
                            Arrow::Copy { from, to, .. } if to == name => {
                                let f = shown(from)?;
                                self.body.model.places.contains_key(&f).then_some(f)
                            }
                            _ => None,
                        });
                        if let Some(line) = constructed.clone().filter(|_| component_copy) {
                            lines.push(line);
                        } else if component_copy {
                            if destination_copy && !(reassigned_val && before.is_some_and(has_value)) {
                                lines.push(hm::event_dot_acquire_copyable(name));
                            }
                            lines.push(format!("A value is copied for a component of {n}"));
                        } else if destination_copy {
                            if reassigned_val && before.is_some_and(has_value) {
                                lines.push(match from {
                                    Some(f) if whole_copy => hm::event_dot_copyable_assign_copy(name, &f),
                                    _ => hm::event_dot_copyable_assign(name),
                                });
                            } else {
                                lines.push(hm::event_dot_acquire_copyable(name));
                            }
                        } else {
                            // MIR can use Copy while transferring a reference
                            // that isn't language-level Copy. State the receipt.
                            lines.push(format!("{n} is given a value"));
                        }
                    }
                }
                Fx::Borrow => {
                    // (tr3: or the part this boundary stands for, `p.a` drawn on `p`.)
                    let part = self.part.borrow().clone();
                    let lends_here = |lender: &str| match part.as_deref() { Some(part) => part == lender, None => shown(lender).as_deref() == Some(name.as_str()) };
                    if self.body.model.arrow_records.iter().any(|r| r.coercion_input
                        && r.at == b.at.map(|at| format!("{at:?}")) && b.at.is_some()
                        && self.body.model.source_is_part(r, name) == Some(false)) {
                        lines.push(format!("The reference stored in {n} is borrowed briefly to form the coerced reborrow"));
                    }
                    #[allow(clippy::type_complexity)]
                    let mut lends: Vec<(String, LoanKind, BorrowTarget, Option<crate::facts::semantics::ValueType>, Option<LineKey>, BTreeSet<usize>)> = Vec::new();
                    // (G6: each row arrow's clauses at its own MIR effect.)
                    let arrow_key = |a: &Arrow| self.body.model.arrow_records.iter().filter(|r| r.arrow == *a)
                        .filter_map(|r| r.effect.as_ref()).map(|e| key_at(e.occurrence.at, 0)).min();
                    // (A written call names the borrower before an implicit
                    // deref, `deref` for `c.to_lowercase()`, which has no
                    // wording of its own.)
                    // (G3, G6: not an arrow whose every MIR effect is another
                    // borrow boundary of this place on the row, the call in an
                    // `if`'s condition or a sibling arm's borrow, `if t.len() >
                    // 0 { &mut t } else { m }` on one line: that boundary states
                    // it, on its own path.)
                    let own_at = b.at.map(|l| format!("{l:?}"));
                    let elsewhere = |a: &&Arrow| own_at.is_some() && {
                        let ats: Vec<&String> = self.body.model.arrow_records.iter().filter(|r| r.arrow == **a).filter_map(|r| r.at.as_ref()).collect();
                        let other = |at: &String, borrow: bool| self.place.boundaries.iter().any(|o|
                            (!borrow || o.effects.contains(&Fx::Borrow)) && o.at.is_some_and(|l| format!("{l:?}") == *at));
                        !ats.is_empty() && ats.iter().all(|at| Some(*at) != own_at.as_ref() && other(at, false)) && ats.iter().any(|at| other(at, true))
                    };
                    let mut row_arrows: Vec<&Arrow> = self.arrows_at(b.row).filter(|a| !elsewhere(a)).collect();
                    // (tr3: a part's loan is first said as lent to the call it
                    // is passed to, then the place that keeps the result.)
                    row_arrows.sort_by_key(|a| (matches!(a, Arrow::Borrow { holder, .. } if protocol(self.body, b.row, holder) == Some(Protocol::Deref)),
                        part.is_some() && !matches!(a, Arrow::Borrow { holder, .. } if holder.ends_with("()") || holder.starts_with("closure "))));
                    for a in row_arrows {
                        if let Arrow::Borrow { lender, holder, kind, .. } = a {
                            // (Also a field reached through this reference,
                            // `self.items`, that the `for` loop's iterator keeps
                            // borrowed: stated on the reference's column.)
                            let field_through = part.is_none() && self.rap.is_ref() && lender.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.'))
                                && { let loans: BTreeSet<usize> = self.body.model.arrow_records.iter().filter(|r| r.arrow == *a).filter_map(|r| r.loan).collect();
                                     !loans.is_empty() && loans.iter().all(|l| loop_long.contains(l)) };
                            if lends_here(lender) || field_through {
                                let (target, value_type) = arrow_borrow_facts(self.body, self.table, a,
                                    after_cell.or(before_cell).and_then(|c| c.local), name);
                                let kind = LoanKind::from_fact(kind);
                                // (Two loans on the row, two calls' receivers, are each
                                // stated: G6. Arrows of one loan, and the implicit
                                // deref, fold into the first one's clause.)
                                let deref = protocol(self.body, b.row, holder) == Some(Protocol::Deref);
                                // (One drawn arrow can stand for several loans to
                                // calls of one function, `r.len(); … r.len()`:
                                // each loan, at its own effect, is a lend.)
                                let mut per_loan: BTreeMap<Option<usize>, Option<LineKey>> = BTreeMap::new();
                                for r in self.body.model.arrow_records.iter().filter(|r| r.arrow == *a) {
                                    let key = r.effect.as_ref().map(|e| key_at(e.occurrence.at, 0));
                                    let slot = per_loan.entry(r.loan).or_insert(key);
                                    *slot = (*slot).min(key).or(key);
                                }
                                if per_loan.is_empty() { per_loan.insert(None, arrow_key(a)); }
                                if per_loan.len() > 1 { per_loan.remove(&None); }
                                for (loan, key) in per_loan {
                                    let loans: BTreeSet<usize> = loan.into_iter().collect();
                                    // (tr3: a part's loan a `for` loop's iterator keeps is
                                    // stated by the column's own lend, `field_through`.)
                                    if part.is_some() && !loans.is_empty() && loans.is_subset(&loop_long)
                                        && self.place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Borrow)) { continue; }
                                    if !lends.iter().any(|(_, k, t, _, _, l)| *k == kind && *t == target
                                        && (deref || loans.is_empty() || l.is_empty() || !l.is_disjoint(&loans))) {
                                        lends.push((holder.clone(), kind, target, value_type, key, loans));
                                    }
                                }
                            }
                        }
                    }
                    if lends.is_empty() {
                        for a in self.arrows_at(b.row) {
                            if let Arrow::Return { from, .. } = a {
                                if shown(from).as_deref() == Some(name.as_str()) {
                                    let kinds: BTreeSet<_> = self.body.model.arrow_records.iter()
                                        .filter(|r| r.arrow == *a).filter_map(|r| match r.transfer_kind() {
                                            TransferKind::Borrow(kind) => Some(kind), _ => None,
                                        }).collect();
                                    if let Some(&kind) = kinds.first().filter(|_| kinds.len() == 1) {
                                        let (target, ty) = arrow_borrow_facts(self.body, self.table, a, local, name);
                                        if !lends.iter().any(|(_, k, _, _, _, _)| *k == kind)
                                            && (self.rap.is_ref() || target == BorrowTarget::Value) {
                                            lends.push(("the caller".to_owned(), kind, target, ty, arrow_key(a), BTreeSet::new()));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // D1: a loan into an arm's value whose destination gets it
                    // only at the join (the model's `staged_branch_result` record).
                    // (S2: or an arm's value a `let` binding gets at the join.)
                    let staged_branch_result = |a: &Arrow| self.body.model.arrow_records.iter().find(|r| r.arrow == *a
                        && (r.staged_branch_result || r.staged_binding.is_some_and(|sb| sb.init == crate::facts::draw_model::LetInit::Branch)));
                    // (Every arm's lender, when the arms share the row: `(if c
                    // { &x } else { &s }, 1)`.)
                    // (S2: or the value of a block or loop a `let` binding
                    // gets where its `let` finishes.)
                    let staged_value = |a: &Arrow| staged_branch_result(a).or_else(|| self.body.model.arrow_records.iter()
                        .find(|r| r.arrow == *a && r.staged_binding.is_some()));
                    let mut staged: Vec<String> = Vec::new();
                    for a in self.arrows_at(b.row).filter(|a| !elsewhere(a)) {
                        if let (Arrow::Borrow { holder, lender, .. }, Some(r)) = (a, staged_value(a)) {
                            let label = r.place_label.clone().filter(|_| r.projected).unwrap_or_else(|| lender.clone());
                            if holder == name && !staged.contains(&label) { staged.push(label); }
                        }
                    }
                    // (A reborrow through this place that the place doesn't
                    // receive, `*s` returned as `s`'s holder when s isn't
                    // assigned on the row, isn't a loan it holds.)
                    let receives = assigned_here || self.place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Init));
                    // (Two loans into the place on one row, `r = &mut a; r = &b;`
                    // or `v.push((&p.0, &mut p.1))`: each boundary holds the
                    // borrow of its own loans.)
                    let own_loan = |a: &Arrow| self.body.model.arrow_records.iter()
                        .any(|r| r.arrow == *a && r.loan.is_some_and(|l| b.loans.contains(&l)));
                    let held_here: Vec<&Arrow> = self.arrows_at(b.row).filter(|a| !elsewhere(a)).filter(|a| matches!(a, Arrow::Borrow { holder, lender, .. }
                        if holder == name && (receives || shown(lender).as_deref() != Some(name.as_str())))).collect();
                    let own: Vec<&Arrow> = held_here.iter().copied().filter(|a| own_loan(a)).collect();
                    let (mut holds, mut kinds) = (Vec::new(), Vec::new());
                    for a in if own.is_empty() { held_here } else { own } {
                        let Arrow::Borrow { lender, kind, .. } = a else { continue };
                        if kinds.contains(kind) { continue; }
                        kinds.push(*kind);
                        let temporary = self.body.model.arrow_records.iter().filter(|r| r.arrow == *a).filter_map(|r| r.loan)
                            .filter_map(|l| self.table.loan(self.body.function, l)).find(|info| info.source == "temporary")
                            .and_then(|info| argument_lender_words(self.body, info).or_else(|| temporary_lender_words(&info.lender)));
                        holds.push((*kind, staged_value(a).map(|_| staged.clone()).or_else(|| b.staged.map(|_| Vec::new())),
                            arrow_borrow_facts(self.body, self.table, a, None, lender).1, arrow_key(a), temporary));
                    }
                    for (holder, kind, target, value_type, lend_key, lend_loans) in lends.iter().cloned() {
                        if lend_key.is_some() { checkpoints.push((lines.len(), lend_key)); }
                        let mutable = kind.exclusive();
                        let through = target == BorrowTarget::Referent;
                        events.push(if mutable { "mutable_lend" } else { "static_lend" });
                        // (tr3: a part with no column of its own is lent to
                        // its own holder, never to the row's other calls:
                        // `self.n` captured by `map`'s closure beside
                        // `self.items.iter()`. Its call icon says how it is
                        // passed.)
                        // (The call it is passed to, when there is one: a
                        // place that keeps the reference the call returns,
                        // `l` of `let l = pick(&self.items, …)`, holds it
                        // after the call, as its own dot and the strokes say.)
                        if let Some(part) = part.as_deref() {
                            let call = |h: &str| (h.ends_with("()") || h.starts_with("closure ")) && protocol(self.body, b.row, h) != Some(Protocol::Deref);
                            // (Its event only with its clause.)
                            if !call(&holder) && lends.iter().any(|(h, k, ..)| *k == kind && call(h)) { events.pop(); continue; }
                            // (A macro's formatting temporary, `println!("{}", c.x)`:
                            // the macro written; else nothing names it.)
                            let by = if holder.starts_with('<') {
                                match self.macro_or_callee(b.row, AnnKind::Lend { mutable }).filter(|(c, _)| c.ends_with('!')) {
                                    Some((m, _)) => styled_name_html(&m),
                                    None => { events.pop(); continue }
                                }
                            } else { self.part_borrower(b.row, &holder, kind, &lend_loans, &lends_here) };
                            if by.is_empty() { events.pop(); continue; }
                            // (Who keeps the loan after the call: the place its
                            // result is stored in, `it`, or a `for` loop's iterator.)
                            let mut kept: Vec<String> = Vec::new();
                            if call(&holder) {
                                for (h, k, _, _, _, loans) in &lends {
                                    if *k != kind || call(h) || h.starts_with('<') || loans.is_disjoint(&lend_loans) && !loans.is_empty() { continue; }
                                    let w = self.part_borrower(b.row, h, kind, loans, &lends_here);
                                    if !w.is_empty() && !kept.contains(&w) { kept.push(w); }
                                }
                                // (The place the loan's reference is first stored in.)
                                if let Some(k) = self.keepers(&lend_loans) {
                                    let w = k.split(" or ").map(styled_name_html).collect::<Vec<_>>().join(" or ");
                                    if !kept.contains(&w) { kept.push(w); }
                                }
                                if !lend_loans.is_disjoint(&loop_long) || after_cell.is_some_and(|c| c.lent.iter().any(|l| lend_loans.contains(&l.loan) && l.iterator.is_some())) {
                                    let w = hm::LOOP_ITERATOR_HOLDER.to_owned();
                                    if !kept.contains(&w) { kept.push(w); }
                                }
                            }
                            let line = if kind == LoanKind::Unique {
                                let p = styled_name_html(part);
                                format!("{p} is captured by a unique immutable borrow in {by} through {n}; other code cannot use {p} while this capture is live")
                            } else { hm::event_dot_lend_unseen_part(part, name, &by, kind, self.rap.is_ref(), &kept) };
                            if lines.contains(&line) { events.pop(); } else { lines.push(line); }
                            continue;
                        }
                        // (E0501: neither r nor *r can be used while the
                        // capture is live. The typed lend below names the
                        // referent; this names the captured place itself.)
                        if kind == LoanKind::Unique {
                            lines.push(format!("{n} is captured by a unique immutable borrow in {}; other code cannot use {n} while this capture is live", styled_name_html(&holder)));
                        }
                        if self.arrows_at(b.row).any(|a| matches!(a, Arrow::Borrow { lender, holder: h, kind: k, .. }
                            if lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind) && staged_branch_result(a).is_some())
                        {
                            lines.push(hm::event_dot_lend_typed(name, &self.holder_text(&holder, &lend_loans).unwrap_or_else(|| holder.clone()), kind, target, value_type, true));
                            continue;
                        }
                        if kind == LoanKind::Unique {
                            lines.push(hm::event_dot_lend_typed(name, &holder, kind, target, value_type, false));
                            continue;
                        }
                        let macro_by = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).filter(|(c, _)| c.ends_with('!'));
                        if let Some(p) = protocol(self.body, b.row, &holder).filter(|p| macro_by.is_none() && *p != Protocol::Deref) {
                            let how = if mutable { "mutably" } else { "immutably" };
                            // (D52: the indexing as written, `v[0]`, by the
                            // operator call the borrow is passed to.)
                            let written: BTreeSet<String> = self.body.model.arrow_records.iter().filter(|r| matches!(&r.arrow,
                                    Arrow::Borrow { lender, holder: h, kind: k, row } if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind))
                                .filter_map(|r| r.at.as_ref().and_then(|at| self.body.operator_borrows_at.get(&(at.clone(), holder.clone()))))
                                .filter_map(|(method, expression)| expression.as_deref().map(|e| hm::operator_borrower(method, Some(e)))).collect();
                            let what = match p {
                                Protocol::ForLoop => "the `for` loop's iterator".to_owned(),
                                // (D22: the call as written; never the trait
                                // method it desugars to, `call_mut`.)
                                Protocol::Call => format!("the call {}", styled_name_html(&format!("{name}()"))),
                                Protocol::Try => "the `?` operator".to_owned(),
                                Protocol::Index => match (written.len(), written.first()) {
                                    (1, Some(words)) => styled_name_html(words),
                                    _ => "the indexing".to_owned(),
                                },
                                Protocol::Deref => unreachable!("filtered above"),
                            };
                            let borrowed = if self.rap.is_ref() && through { format!("the value reached through {n}") }
                                else { format!("{n}'s {res}") };
                            lines.push(if mutable { format!("{borrowed} is {how} borrowed by {what}; {n} can't be used while the borrow is live") }
                                else { format!("{borrowed} is {how} borrowed by {what}; {n} is read-only while the borrow is live") });
                            continue;
                        }
                        // (Only where the iterator holds it after this boundary:
                        // `LoanMaker(&n)` stores n's loan in maker, though the
                        // loop's iterator releases it later.)
                        let held_by_iterator = after_cell.is_some_and(|c| c.lent.iter().any(|l| lend_loans.contains(&l.loan) && l.iterator.is_some()));
                        let iterated = (!lend_loans.is_empty() && lend_loans.is_subset(&loop_long) && held_by_iterator && matches!(kind, LoanKind::Shared | LoanKind::Mutable))
                            .then(|| if self.rap.is_ref() && through {
                                Some(hm::event_dot_lend_through_ref_to_loop_iterator(name, mutable, self.rap.is_mutref(), value_type.map_or(self.rap.points_to_copy(), |t| !t.resource)))
                            } else if self.rap.is_ref() {
                                // (A field reached through the reference, `self.items`.)
                                lend_loans.iter().find_map(|&id| self.table.loan(self.body.function, id))
                                    .map(|i| i.reference_label.clone().unwrap_or_else(|| i.lender.clone()))
                                    .filter(|l| l.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.')))
                                    .map(|part| hm::event_dot_lend_field_through_ref_to_loop_iterator(&part, mutable, self.rap.is_mutref()))
                            } else {
                                Some(hm::event_dot_lend_to_loop_iterator(name, mutable, self.rap.holds_value()))
                            }).flatten();
                        let calls: BTreeSet<_> = self.body.model.arrow_records.iter().filter(|r|
                            matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                                if *row == b.row && lends_here(lender)
                                    && *h == holder && LoanKind::from_fact(k) == kind))
                            .flat_map(|r| r.call.iter().chain(r.loan
                                .and_then(|id| self.table.loan(self.body.function, id))
                                .and_then(|loan| loan.to_call.as_ref()))).collect();
                        // (BORROW.holder/CALL: the row's lend annotations, except
                        // those naming the call another loan of this place on the
                        // row is passed to: `&o` held by x beside `o.as_mut()`.
                        // An implicit `deref` names no call.)
                        let loan_calls = |r: &crate::facts::draw_model::ArrowRecord| r.call.iter().chain(r.loan
                            .and_then(|id| self.table.loan(self.body.function, id))
                            .and_then(|loan| loan.to_call.as_ref())).cloned().collect::<Vec<_>>();
                        let written = |c: &String| protocol(self.body, b.row, c) != Some(Protocol::Deref);
                        // (A call name as an annotation names it: `closure map`,
                        // the closure passed to map, is map's.)
                        let bare = |c: &str| c.strip_prefix("closure ").unwrap_or(c).trim_end_matches("()").to_owned();
                        let own_calls: BTreeSet<String> = calls.iter().filter(|c| written(c)).map(|c| bare(c)).collect();
                        // (The calls other loans of this place on the row go to:
                        // not this lend's loans, whichever arrow draws them.)
                        let other_calls: BTreeSet<String> = self.body.model.arrow_records.iter().filter(|r|
                            matches!(&r.arrow, Arrow::Borrow { lender, row, .. }
                                if *row == b.row && lends_here(lender))
                                && !r.loan.is_some_and(|l| lend_loans.contains(&l)))
                            .flat_map(loan_calls).filter(|c| written(c)).map(|c| bare(&c)).filter(|c| !own_calls.contains(c)).collect();
                        let about_this = |a: &&Annotation| !other_calls.iter().any(|c|
                            a.ingredients.iter().any(|i| matches!(i, Ingredient::Callee(_))) && ann_matches_callee(a, Some(c)));
                        let mut lend_anns: Vec<&Annotation> = self.annotations(b.row, AnnKind::Lend { mutable }).into_iter().filter(about_this).collect();
                        // (`annotations` gives the first call's on a row with two:
                        // the second call's are the row's others of its MIR call.)
                        if lend_anns.is_empty() && !own_calls.is_empty() {
                            lend_anns = self.body.annotations.iter().filter(|a| a.line == b.row && a.key.place == *name
                                && a.key.kind.same_effect(AnnKind::Lend { mutable }))
                                .filter(|a| own_calls.iter().any(|c| ann_matches_callee(a, Some(c)))).collect();
                        }
                        // (D19: an operator's call is the expression written, never the
                        // trait's method: `the comparison a == b`, not `the call eq()`.)
                        let operator_by: Option<(String, String)> = {
                            let records: Vec<_> = self.body.model.arrow_records.iter().filter(|r|
                                matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                                    if *row == b.row && lends_here(lender)
                                        && *h == holder && LoanKind::from_fact(k) == kind)).collect();
                            let words: BTreeSet<(String, String)> = records.iter()
                                .filter_map(|r| r.at.as_ref().and_then(|at| self.body.operator_borrows_at.get(&(at.clone(), holder.clone()))))
                                .map(|(method, expression)| (method.clone(), hm::operator_borrower(method, expression.as_deref()))).collect();
                            (words.len() == 1).then(|| words.into_iter().next().unwrap_or_default())
                        };
                        let by = lend_anns.iter().flat_map(|a| a.ingredients.iter()).find_map(|i| match i {
                                Ingredient::Macro(m) | Ingredient::Callee(m) => Some(m.clone()),
                                _ => None,
                            })
                            // (An annotation naming the trait's method, `deref`; an operator's
                            // symbol, `==`, stays.)
                            .map(|m| match &operator_by {
                                Some((method, words)) if m.trim_end_matches("()") == method => words.clone(),
                                _ => m,
                            })
                            .or_else(|| (calls.len() == 1).then(|| operator_by.clone().map(|(_, words)| words)
                                .unwrap_or_else(|| {
                                    // (A closure's capture is the closure's: no call of it.)
                                    let call = calls.first().unwrap().trim_end_matches("()");
                                    if call.starts_with("closure ") { call.to_owned() } else { format!("the call {call}()") }
                                })))
                            .or_else(|| self.holder_text(&holder, &lend_loans))
                            // (D53: a reference the program puts into an
                            // aggregate, `let _ = (&e, &f)`: that aggregate.)
                            .or_else(|| self.consumer_words(b, Fx::Borrow).map(|into| format!("a reference in {into}")))
                            .unwrap_or_else(|| "a reference".to_owned());
                        // (lfE: no loan of this place goes to the call, only the
                        // reference another call on the row returned from its loan,
                        // `println!("{}", p.x())`: this place stays borrowed through
                        // that reference, which the call reads, the row's transfer.)
                        if lend_loans.is_empty() && !self.rap.is_ref() && holder.ends_with("()") {
                            let call = holder.trim_end_matches("()");
                            let via: BTreeSet<&str> = self.body.model.transfers.iter().filter(|t| t.row == b.row && t.destination == call)
                                .filter_map(|t| t.source.strip_prefix("a shared reference to the value returned by ").or_else(|| t.source.strip_prefix("a mutable reference to the value returned by "))).collect();
                            let own: BTreeSet<String> = self.body.model.arrow_records.iter().filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, row, .. } if *row == b.row && lends_here(lender)))
                                .filter_map(|r| r.loan).filter_map(|l| self.table.loan(self.body.function, l)).filter_map(|i| i.to_call.clone()).collect();
                            if let [callee] = via.iter().filter(|c| own.iter().any(|o| c.rsplit('.').next() == Some(o.as_str()))).collect::<Vec<_>>()[..] {
                                lines.push(if mutable { format!("{n} stays mutably borrowed through the reference returned by {}, which {} uses; {n} can't be used while the borrow is live", styled_name_html(callee), styled_name_html(call)) }
                                    else { format!("{n} stays borrowed through the reference returned by {}, which {} reads; {n} is read-only while the borrow is live", styled_name_html(callee), styled_name_html(call)) });
                                continue;
                            }
                        }
                        // (D23: a reference an implicit dereference made and a place
                        // keeps is borrowed by that place, `d.a`; the dereference is
                        // named only where nothing keeps its reference.)
                        let by = if by == "an implicit dereference" {
                            self.keepers(&lend_loans).unwrap_or(by)
                        // (A closure lent to its own call, `add_one(5)`: the
                        // borrower is the call, not the closure.)
                        } else if by.trim_end_matches("()") == name.as_str() && holder.ends_with("()") {
                            format!("the call to {by}", by = by.trim_end_matches("()"))
                        } else { by };
                        // (D22: a loan into what a `for` loop takes, `for r in
                        // [&e, &g]`, is held by the loop's iterator, not by the
                        // `into_iter` the loop calls.)
                        let by = if self.body.model.arrow_records.iter().any(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, row, .. }
                            if *row == b.row && lends_here(lender) && *h == holder) && into_loop(self.body, r)) {
                            hm::LOOP_ITERATOR_HOLDER.to_owned()
                        } else { by };
                        let said_iterator = iterated.is_some();
                        // (D36: `x = y;` of a shared reference, which MIR
                        // reborrows, is the copy the student wrote.)
                        let copied = self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                            Arrow::Borrow { lender, holder: h, row, kind: "shared" } if *row == b.row && lends_here(lender) && *h == holder => r.copied_reference.as_ref(),
                            _ => None,
                        });
                        // (F2: the borrow a match guard's binding reads the
                        // scrutinee through, MIR's `RefForGuard`: held by the
                        // binding while the guard runs.)
                        let guards: BTreeSet<(String, Option<String>)> = lend_loans.iter()
                            .filter_map(|&l| self.table.loan(self.body.function, l)).filter_map(|i| i.guard.clone()).collect();
                        let guard = (guards.len() == 1).then(|| guards.into_iter().next()).flatten().filter(|_| !mutable && !self.rap.is_ref());
                        // (tr2: a reference stored through another one,
                        // `*el = &t1`: kept in what that one points to, not
                        // by it.)
                        // (K2, D23: a field reached through a reference, `rh.r =
                        // &t`, is the field of what that reference points to,
                        // `hold.r`, which keeps the loan.)
                        let keeper_via = field_keeper(self.body, &holder, b.row).filter(|_| by == holder || by == styled_name_html(&holder))
                            .map(|keeper| (keeper, holder.trim_start_matches("(*").split(['.', ')']).next().unwrap_or_default().to_owned()));
                        let by = keeper_via.as_ref().map_or(by, |(keeper, _)| keeper.clone());
                        let stored_through = (iterated.is_none() && copied.is_none()).then(|| deref_store_words(self.body, &holder, b.row)).flatten();
                        if let Some(by) = stored_through {
                            if self.rap.is_ref() {
                                // (Through the lender's own reference, `*b = *d`:
                                // what it points to is borrowed.)
                                let what = if value_type.is_none_or(|t| !t.resource) { "value" } else { "resource" };
                                lines.push(format!("The {what} {n} points to is {} borrowed by {by}", if mutable { "mutably" } else { "immutably" }));
                            } else {
                                let what = if self.rap.holds_value() { "value" } else { "resource" };
                                lines.push(if mutable { format!("{n}'s {what} is mutably borrowed by {by}; {n} can't be used while the borrow is live") }
                                    else { format!("{n}'s {what} is immutably borrowed by {by}; {n} is read-only while the borrow is live") });
                            }
                        } else if let Some(text) = iterated {
                            lines.push(text);
                        } else if let Some((binding, test)) = guard {
                            let test = test.map_or_else(|| "the guard".to_owned(), |t| format!("the guard `{t}`"));
                            lines.push(with_code_spans(&format!("{n}'s {what} is immutably borrowed while {test} runs: {x} refers to {n} there; {n} is read-only while the borrow is live",
                                what = if self.rap.holds_value() { "value" } else { "resource" }, x = styled_name_html(&binding))));
                        } else if let Some((y, y_local, x_local)) = copied.filter(|_| self.rap.is_ref()) {
                            // (The loan facts stay: what y refers to stays
                            // borrowed while x is in use, D36.)
                            let how = if mutable { "mutably" } else { "immutably" };
                            let text = format!("{}; what {} points to stays {how} borrowed while {} is in use",
                                copied_reference_text(self.body, y, *y_local, &holder, *x_local, b.row), styled_name_html(y), styled_name_html(&holder));
                            if !lines.contains(&text) { lines.push(text); }
                        } else if self.rap.is_ref() {
                            if matches!(target, BorrowTarget::Unknown | BorrowTarget::Projected) {
                                lines.push(hm::event_dot_lend_typed(name, &by, kind, target, value_type, false));
                            } else if let Some(deep) = through.then(|| self.deeper_through(self.body.model.arrow_records.iter()
                                .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                                    if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind))
                                .filter_map(|r| r.loan))).flatten() {
                                lines.push(hm::event_dot_lend_deep(name, &deep, &deep, &by, mutable, self.rap.is_mutref(), value_type.is_none_or(|t| !t.resource)));
                            } else if through && holder == *name {
                                // (A reborrow through the place that the place
                                // itself receives, `r = &mut *r;`: it goes on
                                // being used through the new reference.)
                                lines.push(hm::event_dot_self_reborrow_lend(name, mutable, value_type.is_none_or(|t| !t.resource)));
                            } else if through && mutable && self.rap.is_mutref() && self.place.boundaries.iter()
                                .any(|o| o.row > b.row && (o.effects.contains(&Fx::Init) || o.effects.contains(&Fx::Repoint))) {
                                // (P01: the loan is of what the reference points to,
                                // not of the variable: `slot = next;` gives slot a
                                // new reference while kept's borrow is live, and
                                // slot is used through it.)
                                let what = if value_type.is_none_or(|t| !t.resource) { "value" } else { "resource" };
                                lines.push(format!("the {what} {n} points to is mutably borrowed by {} through {n}; the reference {n} holds can't be used while the borrow is live, but {n} itself can be given a new reference",
                                    styled_name_html(&by)));
                            } else if through {
                                lines.push(hm::event_dot_lend_through_ref(name, &by, mutable, self.rap.is_mutref(), value_type.is_none_or(|t| !t.resource)));
                            } else if mutable {
                                lines.push(hm::event_dot_mut_lend_ref_var(name, &by));
                            } else {
                                lines.push(hm::event_dot_static_lend_ref_var(name, &by));
                            }
                        } else if let Some(held) = self.reference_held_inside(lend_loans.iter().copied()) {
                            // (K1: through a reference this column holds,
                            // `k1.push('!')` on a `Box<&mut String>`: what
                            // that reference points to is borrowed, not the
                            // column's own value.)
                            let what = if value_type.is_none_or(|t| !t.resource) { "value" } else { "resource" };
                            let by = hm::borrower_html(&by);
                            lines.push(if mutable { format!("The {what} {held} points to is mutably borrowed by {by} through {n}; {n} can't be used while the borrow is live") }
                                else { format!("The {what} {held} points to is immutably borrowed by {by} through {n}") });
                        } else {
                            lines.push(if mutable {
                                hm::event_dot_mut_lend(name, &by, self.rap.holds_value())
                            } else {
                                hm::event_dot_static_lend(name, &by, self.rap.may_have_interior_mut(), self.rap.holds_value())
                            });
                        }
                        // (K2: the keeper, then the reference it was written
                        // through, "borrowed by hold.r (stored through rh)".)
                        if let (Some((keeper, via)), Some(last)) = (&keeper_via, lines.last_mut()) {
                            let named = styled_name_html(keeper);
                            if last.contains(&named) && !via.is_empty() {
                                *last = last.replacen(&named, &format!("{named} (stored through {})", styled_name_html(via)), 1);
                            }
                        }
                        // (LEND.R2: a loan the `for` loop's hidden iterator holds
                        // later, till the loop's end, `for w in text.split_whitespace()`:
                        // who keeps it, where the lend names only the call.)
                        if !said_iterator && !lend_loans.is_empty() && lend_loans.is_subset(&loop_long) && !held_by_iterator {
                            let text = "The `for` loop's iterator keeps this borrow live until the loop ends".to_owned();
                            let text = with_code_spans(&text);
                            if !lines.contains(&text) { lines.push(text); }
                        }
                        // (LEND.R2, P12/D23: a loan a call makes whose result a
                        // `let … else` binding keeps, `let Some(x) = v.first()
                        // else { .. }`: who keeps it on the path that goes on.)
                        // (tr2: only a binding the loan's own reference reaches,
                        // `direct_holders`/`via_call`: a later `let … else`
                        // whose type merely shares the loan's lifetime, `let
                        // Some(e4) = it4.next()` after `*e3 = &t1`, doesn't keep
                        // it; the place the reference is stored in does.)
                        let keepers: BTreeSet<String> = lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l))
                            .flat_map(|info| info.holders.iter().filter(|h| info.direct_holders.contains(h) || info.via_call.contains(h)))
                            .filter(|h| *h != name && self.body.model.places.values().chain(self.body.model.places_by_local.values())
                                .any(|p| p.name == **h && self.body.let_else_stores.iter().any(|s| p.locals.contains(&s.local))))
                            .filter_map(|h| shown(h)).filter(|h| !lines.iter().any(|l| l.contains(&styled_name_html(h)))).collect();
                        if !keepers.is_empty() {
                            let keepers = keepers.iter().map(|k| styled_name_html(k)).collect::<Vec<_>>().join(" or ");
                            let text = format!("If the pattern matches, {keepers} keeps this borrow: {n} stays borrowed while {keepers} is in use");
                            if !lines.contains(&text) { lines.push(text); }
                        }
                        // (F4, cn2 `ResultKeeper`: the binding a call's result
                        // goes to through a `?`, `let r = v.first()?;`, or an
                        // arm's pattern, `if let Some(x) = v.first()`: the first
                        // place whose own value is the loan's reference.)
                        let place_of = |h: &str| self.body.model.places.values().chain(self.body.model.places_by_local.values()).find(|p| p.name == h);
                        let result_keepers: BTreeSet<(&'static str, String)> = lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l).map(|i| (l, i)))
                            .filter_map(|(l, info)| {
                                let keeper = info.direct_holders.iter().chain(&info.via_call).find(|h| !h.ends_with("()") && !h.starts_with('<') && *h != name)?;
                                let place = place_of(keeper)?;
                                let how = if place.locals.iter().any(|x| self.body.try_keepers.contains(x)) { "If the `?` succeeds" }
                                    else if self.body.scrutinee_loans.contains_key(&l) && !self.body.let_else_stores.iter().any(|s| place.locals.contains(&s.local)) { "If the pattern matches" }
                                    else { return None };
                                Some((how, shown(keeper)?))
                            }).filter(|(_, k)| !lines.iter().any(|l| l.contains(&styled_name_html(k)))).collect();
                        for (how, keeper) in &result_keepers {
                            let k = styled_name_html(keeper);
                            // (A reborrow through a reference keeps what it points to borrowed.)
                            let lent = if self.rap.is_ref() { format!("the {} {n} points to", if self.rap.points_to_copy() { "value" } else { "resource" }) } else { n.clone() };
                            let text = with_code_spans(&format!("{how}, {k} keeps this borrow: {lent} stays borrowed while {k} is in use"));
                            if !lines.contains(&text) { lines.push(text); }
                        }
                        // (tr3: a loan made for a `Deref` call, a deref coercion
                        // `Two { a: &s1 }` into `&str`, `hello(&m)`: what the
                        // reference goes to, from the call's result type.)
                        let derefs: BTreeSet<&(bool, String)> = self.arrows_at(b.row).filter(|a|
                            matches!(a, Arrow::Borrow { lender, holder: h, .. } if lends_here(lender) && protocol(self.body, b.row, h) == Some(Protocol::Deref))
                            && self.body.model.records_of(a).any(|r| r.loan.is_some_and(|l| lend_loans.contains(&l))))
                            .flat_map(|a| self.body.model.records_of(a)).filter_map(|r| r.at.as_ref().and_then(|at| self.body.deref_calls.get(at))).collect();
                        if let [(mutable, target)] = derefs.into_iter().collect::<Vec<_>>()[..] {
                            let inside = if self.rap.is_ref() { format!("the value {n} points to") } else { n.clone() };
                            let line = format!("The borrow goes through `{}` to the {} inside {inside}", if *mutable { "DerefMut" } else { "Deref" }, styled_name_html(target));
                            if !lines.contains(&line) { lines.push(line); }
                        } else if protocol(self.body, b.row, &holder) == Some(Protocol::Deref) {
                            // (mf6, D13, G4: where no `Deref` call carries the loan,
                            // a deref coercion the compiler inserts, `&s2` as a
                            // `&str`, folds into this lend: what is passed on.)
                            let text = format!("Through a deref coercion, the reference passed on points to the data {n} dereferences to, not to {n} itself");
                            if !lines.contains(&text) { lines.push(text); }
                        }
                        // (Where the new reference goes: a call that stores
                        // it in its receiver, `rows.push(&row)`, T087.)
                        let stored: BTreeSet<&String> = self.body.model.arrow_records.iter()
                            .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                                if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind))
                            .filter_map(|r| r.loan.and_then(|loan| self.body.model.stored_in_receiver.get(&loan)))
                            .filter(|(receiver, callee)| receiver != name && holder.strip_suffix("()")
                                .is_some_and(|h| h.rsplit("::").next() == Some(callee.as_str())))
                            .map(|(receiver, _)| receiver).collect();
                        if let ([receiver], Some(callee)) = (stored.iter().collect::<Vec<_>>().as_slice(), holder.strip_suffix("()")) {
                            let callee = callee.rsplit("::").next().unwrap_or(callee);
                            lines.push(format!("{} stores the new reference in {}", styled_name_html(callee), styled_name_html(receiver)));
                        }
                        // (tr2: a call whose result keeps the borrow, by its
                        // signature, passed straight to one that stores it in
                        // its receiver: `w.push(first(rx))`.)
                        let passed_on: BTreeSet<(&String, &String)> = self.body.model.arrow_records.iter()
                            .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                                if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind))
                            .filter_map(|r| r.loan.and_then(|loan| self.body.model.stored_in_receiver.get(&loan)))
                            .filter(|(receiver, callee)| receiver != name && holder.strip_suffix("()")
                                .is_some_and(|h| h.rsplit("::").next() != Some(callee.as_str())))
                            .map(|(receiver, callee)| (receiver, callee)).collect();
                        if let ([(receiver, callee)], Some(call)) = (passed_on.iter().collect::<Vec<_>>().as_slice(), holder.strip_suffix("()")) {
                            let call = call.rsplit("::").next().unwrap_or(call);
                            let text = format!("The value {} returns keeps this borrow; {} stores it in {}, so the borrow lasts while {} is in use",
                                styled_name_html(call), styled_name_html(callee), styled_name_html(receiver), styled_name_html(receiver));
                            if !lines.contains(&text) { lines.push(text); }
                        }
                        // (Or a store through another reference that points
                        // into the holder's data, `*refs.get_mut(0).unwrap() = &t1`.)
                        let stored_at: BTreeSet<String> = self.body.model.arrow_records.iter()
                            .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                                if *row == b.row && shown(lender).as_deref() == Some(name.as_str()) && *h == holder && LoanKind::from_fact(k) == kind))
                            .filter_map(|r| r.loan.and_then(|loan| self.body.model.stored_through.get(&loan)))
                            .flat_map(|target| titles::reference_target_labels(std::slice::from_ref(target))).collect();
                        if let [place] = stored_at.iter().collect::<Vec<_>>().as_slice() {
                            lines.push(format!("The new reference is stored in {place}"));
                        }
                        for ann in lend_anns {
                            let callee = ann.ingredients.iter().find_map(|i| match i {
                                Ingredient::Macro(m) => Some(m.clone()),
                                Ingredient::Callee(c) => Some(c.clone()),
                                _ => None,
                            });
                            for ing in &ann.ingredients {
                                if let Ingredient::Implicit(imp) = ing {
                                    match imp {
                                        crate::svg_generator::data::ImplicitRef::FormatArg { .. } => {
                                            if let Some(m) = &callee {
                                                lines.push(format!("{} borrows {n} for formatting through an implicit shared reference, so {n} isn't moved", styled_name_html(m)));
                                            }
                                        }
                                        crate::svg_generator::data::ImplicitRef::Receiver { autoref, .. } => {
                                            if let Some(c) = &callee {
                                                let how = if mutable { "mutable" } else { "shared" };
                                                // (CALL: a loan of the data behind the reference
                                                // column is a reborrow through it, `&*r`, not a
                                                // reference to the column itself: as the default
                                                // says it, with the receiver adjustment rustc made.)
                                                let held = self.reference_held_inside(lend_loans.iter().copied());
                                                lines.push(if self.rap.is_ref() && through || held.is_some() {
                                                    let c = styled_name_html(c);
                                                    let receiver = if *autoref { " (as self, implicitly borrowed)" } else { " (as self)" };
                                                    let access = if mutable { "read or write" } else { "read" };
                                                    // (K1: through the reference the column holds.)
                                                    let via = held.unwrap_or_else(|| n.clone());
                                                    format!("A {how} reference through {via} is passed to {c}{receiver}. {c} may {access} through it")
                                                } else {
                                                    format!("{n} is passed to {} by {how} reference (as self, implicitly borrowed)", styled_name_html(c))
                                                });
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    if !holds.is_empty() {
                        for (kind, staged, borrowed_type, hold_key, temporary) in holds {
                            if hold_key.is_some() { checkpoints.push((lines.len(), hold_key)); }
                            let kind = LoanKind::from_fact(kind);
                            let mutable = kind.exclusive();
                            events.push(if mutable { "mutable_borrow" } else { "static_borrow" });
                            let pointee_value = self.value_type(name, local).and_then(|t| t.referent_resource).map(|r| !r);
                            if !self.rap.is_ref() && !self.rap.is_closure() && staged.is_none() { continue; }
                            lines.push(if let Some(line) = b.staged.and_then(|sb| self.staged_ref_line(b.row, sb)) {
                                line
                            } else if let Some(lenders) = staged {
                                hm::event_dot_branch_value_borrows(name, &lenders, mutable)
                            } else if self.rap.is_closure() {
                                let lenders: BTreeSet<_> = self.arrows_at(b.row).filter_map(|a| match a {
                                    Arrow::Borrow { holder, lender, kind: k, .. } if holder == name && LoanKind::from_fact(k) == kind => shown(lender),
                                    _ => None,
                                }).collect();
                                let how = match kind { LoanKind::Mutable => "mutable", LoanKind::Unique => "unique immutable", _ => "shared" };
                                let from = lenders.iter().map(|l| styled_name_html(l)).collect::<Vec<_>>().join(", ");
                                if from.is_empty() { format!("Closure {n} captures a {how} reference") }
                                else { format!("Closure {n} captures a {how} reference to {from}") }
                            } else {
                                // (HOLD.R2, D28: a borrowed temporary, by its creator.)
                                match (borrowed_type.map(|t| !t.resource).or(pointee_value), temporary) {
                                    (Some(_), Some(t)) => format!("{n} {} borrows {t}", if mutable { "mutably" } else { "immutably" }),
                                    (Some(value), None) if mutable => hm::event_dot_mut_borrow(name, value),
                                    (Some(value), None) => hm::event_dot_static_borrow(name, value),
                                    (None, _) => format!("{n} holds a {} reference", if mutable { "mutable" } else { "shared" }),
                                }
                            });
                        }
                    } else if !reference_receipt && lends.is_empty() && before.is_some_and(has_value)
                        // A loan propagated into a stored value is not a
                        // borrow of this destination. Only the loan's actual
                        // issuance on this lender permits a fallback clause.
                        && b.loans.iter().any(|&loan| self.table.loan(self.body.function, loan)
                            .is_some_and(|info| info.issue == b.at && b.at.is_some()
                                && info.lender_local.is_some_and(|local| self.place.locals.contains(&local)))) {
                        // (The kind of the loans issued here, `&mut self` for
                        // `push_str`: the cell after a call that ended them
                        // lends nothing.)
                        let issued: Vec<_> = b.loans.iter().filter_map(|&loan| self.table.loan(self.body.function, loan))
                            .filter(|info| info.issue == b.at && info.lender_local.is_some_and(|local| self.place.locals.contains(&local))).collect();
                        let exclusive = if issued.is_empty() {
                            after_cell.is_some_and(|c| c.lent.iter().any(|l| LoanKind::from_fact(l.kind).exclusive()))
                        } else { issued.iter().any(|info| LoanKind::from_fact(info.kind).exclusive()) };
                        let is_part = after_cell.is_some_and(|c| {
                            !c.lent.is_empty() && c.lent.iter().all(|l| {
                                self.table.loan(self.body.function, l.loan)
                                    .is_some_and(|info| info.part_of.contains(name) && !info.whole.contains(name))
                            })
                        });
                        events.push(if exclusive { "mutable_lend" } else { "static_lend" });
                        if is_part {
                            lines.push(if exclusive {
                                format!("Part of {n} is mutably borrowed here")
                            } else {
                                format!("Part of {n} is borrowed here")
                            });
                        } else if let Some((callee, _)) = self.macro_or_callee(b.row, AnnKind::Lend { mutable: exclusive }) {
                            if self.rap.is_ref() {
                                lines.push(if exclusive {
                                    hm::event_dot_mut_lend_ref_var(name, &callee)
                                } else {
                                    hm::event_dot_static_lend_ref_var(name, &callee)
                                });
                            } else if exclusive {
                                lines.push(hm::event_dot_mut_lend(name, &callee, self.rap.holds_value()));
                            } else {
                                lines.push(hm::event_dot_static_lend(name, &callee, self.rap.may_have_interior_mut(), self.rap.holds_value()));
                            }
                        } else {
                            lines.push(format!("{n} is borrowed here"));
                        }
                    }
                }
                Fx::BorrowEnd | Fx::HoldEnd => {
                    use crate::facts::draw_model::{EndEndpoint, EndReason, EndWhy};
                    // One mechanism for both kinds: the model's end
                    // occurrences on this sample (`b.ends`), each stated once
                    // in MIR order, with this column's role in it (a holder,
                    // a restricted lender, or neither).
                    if *effect == Fx::HoldEnd && b.effects.contains(&Fx::BorrowEnd) { continue; }
                    // A single drawn holder mark can end loans of different
                    // kinds. Keep each occurrence's teaching clause below,
                    // but retain q-occ's neutral event kind for that mark.
                    let holder_kinds: BTreeSet<_> = b.ends.iter().map(|&i| &self.body.model.ends[i])
                        .filter(|end| end.reason == EndReason::LoanEnds && !(end.folded && b.row == end.row)
                            && end.holders.iter().any(|h| (h.live || h.proven) && h.place.name == *name
                                && self.place.locals.contains(&rustc_middle::mir::Local::from_usize(h.place.local))))
                        .map(|end| end.kind).collect();
                    let holder_end_event = |kind: LoanKind| {
                        if holder_kinds.len() != 1 { "borrow_end" }
                        else if kind.exclusive() { "mutable_die" }
                        else if kind == LoanKind::Shared { "static_die" }
                        else { "borrow_end" }
                    };
                    let stated = lines.len();
                    // (intO §5.2: each end's reasons, by loan, as stated and as
                    // left out where another loan's reason said the same; and
                    // the lines that state them. Named per loan below.)
                    let mut reason_log: Vec<(usize, usize, String)> = Vec::new();
                    let mut placed_reasons: Vec<(usize, usize, usize, String)> = Vec::new();
                    // (Whether the place's line is at the mark: a stroke of
                    // the mark's lane covers its row, or the place gets its
                    // value on it.)
                    let covers = |lane: &str| self.place.plan.lanes.get(lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from <= b.row && sp.to >= b.row));
                    let mark_lane = crate::facts::draw_model::mark_lane(&self.place.plan.branches, b);
                    let line_arrives = covers(&mark_lane)
                        // (An arm's mark on its fork's own row: a slant from
                        // the fork runs into it.)
                        || self.place.plan.lanes.get(&mark_lane).and_then(|l| l.arm.as_ref())
                            .and_then(|a| self.place.plan.branches.get(&a.branch)).is_some_and(|pb| pb.fork == Some(b.row))
                        // (Or the arm's inactive stretch from its fork, which
                        // runs to the arm's first mark.)
                        || self.place.plan.lanes.get(&mark_lane).and_then(|l| l.arm.as_ref())
                            .and_then(|a| self.place.plan.branches.get(&a.branch).filter(|pb| pb.forks).zip(Some(a.index)))
                            .and_then(|(pb, index)| pb.arms.iter().find(|x| x.index == index).map(|arm| (pb, arm)))
                            .is_some_and(|(pb, arm)| pb.fork.is_some_and(|f| f < b.row) && inactive_entry(self.place, pb, arm).is_some())
                        || self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init));
                    // (REL.C2: who keeps a loan a holder hands on: the reference
                    // slots whose origins still carry it past this end, in the
                    // borrow checker's words (G5: what they can refer to isn't
                    // claimed); and the loan by its lender, G1. Not a caller's
                    // loan, which every reference of its lifetime carries.)
                    let goes_on = |end: &crate::facts::draw_model::EndOccurrence| -> Option<String> {
                        let info = self.table.loan(self.body.function, end.loan).filter(|info| info.source != "caller")?;
                        let lender = info.projected.as_ref().map(hm::projected_place_html).or_else(|| match &end.lender {
                            Some(Lender::Column(l)) => Some(styled_name_html(l)),
                            Some(Lender::Deref(l)) => Some(format!("the data behind {}", styled_name_html(l))),
                            _ => None,
                        })?;
                        let holders: Vec<String> = end.continuing.iter().filter_map(|p| shown(&p.name)).map(|p| styled_name_html(&p)).collect();
                        let by = if !holders.is_empty() { holders.join(" or ") } else if end.continuing_iterator { hm::LOOP_ITERATOR_HOLDER.to_owned() } else { return Some(format!("the borrow continues: {lender} stays borrowed")) };
                        Some(format!("the borrow continues: {lender} stays borrowed while {by} is in use"))
                    };
                    for &index in &b.ends {
                        let end = &self.body.model.ends[index];
                        // (A folded end is stated by its note, on the end's own
                        // row. The same sample drawn on another row, a loop exit
                        // drawn at the loop's closing row, still states it.)
                        if end.folded && b.row == end.row { continue; }
                        let mut end_lines = Vec::new();
                        let holder = end.holders.iter().find(|h| h.place.name == *name && self.place.locals.contains(&rustc_middle::mir::Local::from_usize(h.place.local)));
                        // (Also a loan of a field reached through this reference,
                        // `self.a` for `self`: its end is stated on the reference.)
                        let field_through = self.rap.is_ref() && matches!(&end.lender, Some(Lender::Column(l))
                            if l.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.')));
                        let lender_side = matches!(&end.lender, Some(Lender::Column(l) | Lender::Deref(l)) if l == name)
                            || end.lent_columns.contains(name) || field_through;
                        // (bk1 W2: an end on this sample of a loan this column
                        // neither holds, lends nor is attached to, another
                        // parameter's caller loan, is that loan's: its holder's
                        // last use isn't a use of this column's borrow.)
                        if holder.is_none() && !lender_side && !end.columns.contains(name) { continue; }
                        let kind = end.kind;
                        let mutable = kind.exclusive();
                        let info = self.table.loan(self.body.function, end.loan);
                        // A reference to a constant (`let r = "hi";`, a promoted
                        // `&5`): the fact layer's "static" loan lends no place
                        // (MIR stores the constant, `_4 = const "hi"`), so no
                        // borrow ends: said once for the mark, below. (Its
                        // holder's last use is still its last use.)
                        // (D34: nor, for its holder, of static data reached
                        // through one. The lender's side, a call that borrowed
                        // through the reference, still states that end.)
                        let constant = info.is_some_and(|info| info.is_constant());
                        if constant || !lender_side && self.table.static_data(self.body.function, end.loan) {
                            // (Not where the read hands the reference on and the
                            // place gets a value again on this row, as below.)
                            // (A holder of a static-data reborrow stops at its last
                            // use, `HoldEnd`: still its last use.)
                            let stops = end.hold_end && info.is_some_and(|i| !i.is_constant());
                            if holder.is_some_and(|h| h.live && (h.last_use == Some(b.row) || stops)
                                && !(end.reason != EndReason::LoanEnds && h.last_at == Some(end.occurrence.at) && h.reassigned_here)) {
                                let text = format!("This is the last use of this {} in {n} on this path.",
                                    if self.rap.is_ref() { "reference" } else { "value" });
                                let placed = on_end_path(self.body, self.table, end, b.row, &text);
                                // (Static data's holder still stops here: its mark
                                // is the holder's last use, D34.)
                                if !constant && !events.contains(&"hold_end") { events.push("hold_end"); }
                                if !lines.contains(&placed) {
                                    if placed != text && end_path_words(self.body, end, b.row).is_some() { path_placed.insert(lines.len()); }
                                    lines.push(placed);
                                }
                                if stops && !events.contains(&"last_use") { events.push("last_use"); }
                            }
                            continue;
                        }
                        if let Some(holder) = holder.filter(|h| h.live) {
                            // Task C: the reference this holder stops using, by
                            // its own type in its own cell at this end.
                            let (stored, downgraded) = self.held_reference(holder, kind);
                            events.push(match end.reason {
                                // (A referent's loan isn't given back by this reference.)
                                EndReason::LoanEnds if holder.through_referent => "hold_end",
                                EndReason::LoanEnds => holder_end_event(kind),
                                EndReason::Returned => "reference_return",
                                _ => "hold_end",
                            });
                            let what = match stored {
                                Some(ty) if ty.mutable => "its mutable reference",
                                Some(_) => "its shared reference",
                                None => "this reference",
                            };
                            match &end.reason {
                                EndReason::LoanEnds => {
                                    // With no release arrow to name the lender (none drawn:
                                    // no lender column, or folded), the dot names it, when
                                    // the facts prove the holder holds this loan (G5).
                                    let arrow = self.body.model.arrow_records.iter().any(|rec| rec.ends.contains(&index)
                                        && matches!(&rec.arrow, Arrow::Release { lender: Some(Lender::Column(_) | Lender::Deref(_)), .. }));
                                    let lender = info.filter(|_| !arrow && holder.proven)
                                        .and_then(|info| match info.source {
                                            "temporary" => Some(argument_lender_words(self.body, info).or_else(|| temporary_lender_words(&info.lender)).unwrap_or_else(|| "a temporary".to_owned())),
                                            "borrow" | "untracked" => Some(info.projected.as_ref().map(hm::projected_place_html).unwrap_or_else(|| match &end.lender {
                                                Some(Lender::Deref(l)) => format!("the data behind {}", styled_name_html(l)),
                                                Some(Lender::Column(l)) if info.part_of.contains(l) => format!("part of {}", styled_name_html(l)),
                                                Some(Lender::Column(l)) => styled_name_html(l),
                                                _ => String::new(),
                                            })).filter(|l| !l.is_empty()),
                                            _ => None,
                                        });
                                    // (A loan of the data behind the holder that ends
                                    // because the holder is assigned, `slice = &mut
                                    // slice[1..];`: a borrow of *slice, not slice's
                                    // borrow of its lender, which goes on.)
                                    let overwritten = end.why.iter().find_map(|why| match why {
                                        EndWhy::Overwritten(h) if h.name == *name => Some(styled_name_html(&format!("*{}", h.name))),
                                        _ => None,
                                    });
                                    // (K3, G5: a reference that can refer to one of several
                                    // lenders ends them together: one line names them as
                                    // possible, never one as the actual lender.)
                                    let possible = possible_lenders(self.body, self.table, name, self.rap.is_ref(), b.row, false);
                                    let tied = self.body.model.tied_only.contains(&(end.loan, name.to_string()));
                                    if tied && matches!(kind, LoanKind::Mutable | LoanKind::Shared) {
                                        // (K2, D2: a signature's tie, no reference: the
                                        // holder never refers to the lender.)
                                        let lender = match &end.lender {
                                            Some(Lender::Column(l)) => styled_name_html(l),
                                            Some(Lender::Deref(l)) => format!("the data behind {}", styled_name_html(l)),
                                            _ => "the lender".to_owned(),
                                        };
                                        end_lines.push(format!("{n} holds no reference to {lender}, but the borrow checker kept {lender} borrowed while {n} was in use; that ends here"));
                                    } else if !possible.is_empty() && matches!(kind, LoanKind::Mutable | LoanKind::Shared) && !holder.through_referent && overwritten.is_none() {
                                        let text = format!("{} can refer to {}; none of them stays borrowed through {n} after this",
                                            if self.rap.is_ref() { n.clone() } else { format!("The reference in {n}") }, possible.join(" or "));
                                        if !end_lines.contains(&text) && !lines.contains(&text) { end_lines.push(text); }
                                    } else { end_lines.push(match kind {
                                        // (It holds the loan only through its referent, which
                                        // holds the borrow: `it = &mut v.iter()`.)
                                        LoanKind::Mutable | LoanKind::Shared if holder.through_referent => {
                                            let lender = match &end.lender {
                                                Some(Lender::Column(l)) => format!(" of {}", styled_name_html(l)),
                                                Some(Lender::Deref(l)) => format!(" of the data behind {}", styled_name_html(l)),
                                                _ => String::new(),
                                            };
                                            format!("The value {n} points to holds the {} borrow{lender}; that borrow ends with {n}'s last use here",
                                                if mutable { "mutable" } else { "immutable" })
                                        }
                                        LoanKind::Mutable | LoanKind::Shared if overwritten.is_some() && !downgraded =>
                                            format!("The {} borrow of {} ends", if mutable { "mutable" } else { "immutable" }, overwritten.unwrap_or_default()),
                                        LoanKind::Unique => format!("{n}'s unique borrow ends here"),
                                        LoanKind::Mutable if downgraded => match lender {
                                            Some(lender) => format!("{n}'s shared reference is no longer used, so the mutable borrow of {lender} it relies on ends"),
                                            None => format!("{n}'s shared reference is no longer used, so the mutable borrow it relies on ends"),
                                        },
                                        LoanKind::Mutable | LoanKind::Shared => match lender {
                                            Some(lender) => format!("{n}'s {} borrow of {lender} ends", if mutable { "mutable" } else { "immutable" }),
                                            None if mutable => hm::event_dot_mut_return(name),
                                            None => hm::event_dot_static_return(name),
                                        },
                                        // (Unknown or two-phase: no kind claimed.)
                                        _ => format!("{n}'s borrow ends here"),
                                    }); }
                                    if end.fieldless.as_ref().is_some_and(|p| p == &holder.place) {
                                        end_lines.push(format!("On this path {n} has an empty variant and holds no reference."));
                                    }
                                }
                                // (REL.C2: whose borrow goes on, where the facts prove
                                // this holder holds it: `largest`'s, of an element of `*list`.)
                                EndReason::Returned => {
                                    // (fx8: the lender a Returned end names, where the
                                    // facts prove this holder holds it.)
                                    let returned_lender = |end: &crate::facts::draw_model::EndOccurrence, proven: bool| {
                                        self.table.loan(self.body.function, end.loan).filter(|_| proven).and_then(|info|
                                            info.projected.as_ref().map(hm::projected_place_html).or_else(|| match &end.lender {
                                                Some(Lender::Column(l)) => Some(styled_name_html(l)),
                                                Some(Lender::Deref(l)) => Some(format!("the data behind {}", styled_name_html(l))),
                                                _ => None,
                                            }))
                                    };
                                    match returned_lender(end, holder.proven) {
                                        Some(lender) => end_lines.push(format!("{n} passes its reference to the caller; the borrow of {lender} continues in the returned value.")),
                                        // (A sibling end of the same mark that names its
                                        // lender already says it; a second, generic copy
                                        // of the same sentence adds nothing.)
                                        None if b.ends.iter().any(|&other| other != index && {
                                            let other = &self.body.model.ends[other];
                                            other.reason == EndReason::Returned
                                                && other.holders.iter().find(|h| h.place.name == *name
                                                    && self.place.locals.contains(&rustc_middle::mir::Local::from_usize(h.place.local)))
                                                    .is_some_and(|h| h.live && returned_lender(other, h.proven).is_some())
                                        }) => {}
                                        None => end_lines.push(format!("{n} passes its reference to the caller; the borrow continues in the returned value.")),
                                    }
                                }
                                EndReason::ForwardedTo(destinations) => {
                                    let to = destinations.iter().map(|p| styled_name_html(&p.name)).collect::<Vec<_>>().join(" and ");
                                    end_lines.push(format!("{n} stops using {what} after passing it to {to}; the borrow continues."));
                                }
                                // (A caller's loan outlives the body: the holder stops,
                                // the caller's value stays borrowed.)
                                EndReason::HolderStopsUsing if matches!(end.lender, Some(Lender::Caller)) =>
                                    end_lines.push(format!("{n} stops using {what}; the caller's value stays borrowed.")),
                                EndReason::HolderStopsUsing => end_lines.push(format!("{n} stops using {what}; {}.", goes_on(end).unwrap_or_else(|| "the borrow continues".to_owned()))),
                            }
                            // Its last read is on this mark (whatever happens to the
                            // loan): the same clause as an earlier last-use mark.
                            // (Not where that read hands the reference on and the
                            // place is given a value again on this row: it may get
                            // the same reference back, D1.)
                            let handoff = end.reason != EndReason::LoanEnds && holder.last_at == Some(end.occurrence.at)
                                && holder.reassigned_here;
                            if holder.last_use == Some(b.row) && !handoff {
                                end_lines.push(format!("This is the last use of this {} in {n} on this path.",
                                    if self.rap.is_ref() { "reference" } else { "value" }));
                            }
                            // Who keeps the loan live after this holder: the
                            // fact's continuing places, or the loop's iterator.
                            if !matches!(end.reason, EndReason::LoanEnds | EndReason::Returned)
                                && !(end.reason == EndReason::HolderStopsUsing && matches!(end.lender, Some(Lender::Caller))) {
                                if let Some(info) = info {
                                    let lender = info.projected.as_ref().map(hm::projected_place_html).unwrap_or_else(|| match &end.lender {
                                        Some(Lender::Column(name)) if info.part_of.contains(name) => format!("Part of {}", styled_name_html(name)),
                                        Some(Lender::Column(name)) => styled_name_html(name),
                                        Some(Lender::Deref(name)) => format!("The data behind {}", styled_name_html(name)),
                                        Some(Lender::Caller) => "The caller's value".to_owned(),
                                        _ => "The borrowed place".to_owned(),
                                    });
                                    if !end.continuing.is_empty() {
                                        let holders = end.continuing.iter().map(|p| styled_name_html(&p.name)).collect::<Vec<_>>().join(" or ");
                                        end_lines.push(format!("{lender} stays borrowed while {holders} is in use."));
                                    } else if end.continuing_iterator {
                                        end_lines.push(format!("{lender} stays borrowed while {} is in use.", hm::LOOP_ITERATOR_HOLDER));
                                    } else {
                                        end_lines.push(format!("{lender} stays borrowed."));
                                    }
                                }
                            }
                        } else if let Some(holder) = holder.filter(|h| h.proven && self.live_at(h.before) != Some(false) && line_arrives) {
                            // A holder the facts prove holds this loan, that no
                            // longer acts here (D12: its last read is on an
                            // earlier mark, so no release arrow starts from it).
                            // Its line reaches the end (its own cell before the
                            // end still holds the value), so its dot says what
                            // ends and when it was last used, without claiming
                            // a use here. (A slot already dead there says
                            // nothing: the lender's dot explains the end, D12.
                            // Nor one whose line ends above the mark, on the
                            // mark's lane: a let-chain's `else` entered after
                            // the holder's last use has no line of it, and a dot
                            // there would be on a dead holder.)
                            if end.reason == EndReason::LoanEnds {
                                let (_, downgraded) = self.held_reference(holder, kind);
                                events.push(holder_end_event(kind));
                                end_lines.push(match kind {
                                    LoanKind::Mutable if downgraded => format!("{n}'s shared reference relies on a mutable borrow; that borrow ends here"),
                                    LoanKind::Mutable => hm::event_dot_mut_return(name),
                                    LoanKind::Shared => hm::event_dot_static_return(name),
                                    _ => format!("{n}'s borrow ends here"),
                                });
                                end_lines.extend(holder.last_use.map(|last| format!("{n} was last used at L{last} on this path.")));
                            } else if let Some(last) = holder.last_use {
                                // (The loan goes on: say only when this holder
                                // last used it.)
                                events.push("hold_end");
                                end_lines.push(if matches!(end.lender, Some(Lender::Caller)) {
                                    format!("{n} was last used at L{last} on this path; the caller's value stays borrowed.")
                                } else { format!("{n} was last used at L{last} on this path; {}.", goes_on(end).unwrap_or_else(|| "the borrow continues".to_owned())) });
                            }
                        } else if !lender_side && end.columns.contains(name)
                            // (mf7: not on a holder repointed away from the loan, D12.)
                            && !end.holders.iter().any(|h| h.repointed_away && h.place.name == *name)
                            // (Nor on a holder the facts prove held it, whose line
                            // isn't at the mark, above: the lender's dot states it.)
                            && !holder.is_some_and(|h| h.proven && !line_arrives) {
                            // The end is attached to this column (a parameter, a
                            // projected base) with no role the facts prove: state
                            // the exact loan's end or hand-off without inventing
                            // a holder or freeing the place's other loans.
                            if end.reason == EndReason::LoanEnds {
                                let word = info.and_then(hm::loan_kind_word).map_or(String::new(), |k| format!(" {k}"));
                                events.push("loan_end");
                                end_lines.push(format!("This{word} borrow ends here; that loan no longer restricts access. Ending the borrow does not move the borrowed data."));
                            } else {
                                events.push("borrow_end");
                                end_lines.push(format!("A holder stops keeping this loan live; the loan continues through another holder{}",
                                    goes_on(end).and_then(|g| g.split_once(": ").map(|(_, who)| format!(": {who}"))).unwrap_or_default()));
                                // (REL.H1: this column, one of the end's holders, by
                                // its last read on this path, where the facts have one.)
                                if let Some(last) = end.holders.iter().filter(|h| h.place.name == *name).find_map(|h| h.last_use).filter(|&l| l != b.row) {
                                    end_lines.push(format!("{n} was last used at L{last} on this path."));
                                }
                            }
                        }
                        if lender_side && end.reason == EndReason::LoanEnds {
                            events.push(if mutable { "mutable_reacquire" } else if kind == LoanKind::Shared { "static_reacquire" } else { "borrow_reacquire" });
                            let still_lent = end.remaining.as_ref().is_some_and(|loans| !loans.is_empty());
                            let unrestricted = end.remaining.as_ref().is_some_and(Vec::is_empty);
                            if still_lent {
                                end_lines.push(format!("This borrow ends, but another loan of {n} is still live."));
                                // (D22: a loan the `for` loop's iterator holds is
                                // the iterator's, not `into_iter`'s.)
                                let holders: BTreeSet<_> = end.remaining.iter().flatten().filter_map(|l|
                                    if l.iterator.is_some() && l.holder.ends_with("()") { Some(hm::LOOP_ITERATOR_HOLDER.to_owned()) } else { shown(&l.holder) }).collect();
                                if !holders.is_empty() {
                                    let holders = holders.iter().map(|h| if h == hm::LOOP_ITERATOR_HOLDER { h.clone() } else { styled_name_html(h) }).collect::<Vec<_>>().join(" or ");
                                    end_lines.push(format!("The borrow checker keeps {n} borrowed while {holders} is in use."));
                                }
                            } else if !unrestricted && !(self.rap.is_ref() && !self.rap.is_mutref() && end.borrowed.as_ref().is_some_and(|p|
                                self.place.locals.contains(&p.local)
                                    && p.projection.first() == Some(&crate::facts::schema::EndProjection::Deref))) {
                                // (Not a loan of the data behind a shared
                                // reference, which never restricts the reference
                                // itself: that says what it borrowed, below.)
                                end_lines.push(format!("This loan no longer restricts access to {n}."));
                            } else if kind == LoanKind::Unique {
                                end_lines.push(format!("The unique borrow of {n} ends; that loan no longer restricts access."));
                            } else if !matches!(kind, LoanKind::Shared | LoanKind::Mutable) {
                                end_lines.push(format!("A borrow of {n} ends here"));
                            } else if self.rap.is_ref() {
                                // What the loan borrowed of this reference column:
                                // the data behind it, or the reference slot itself.
                                let (target, value_type) = info.map_or((BorrowTarget::Unknown, None), |info|
                                    (info.target_for(local, name), info.borrowed_type));
                                let target = if matches!(&end.lender, Some(Lender::Deref(_))) { BorrowTarget::Referent } else { target };
                                // (Who it was lent to: the holder acting here, else the
                                // one MIR call the loan was passed to.)
                                // (D52: a desugared protocol's call by its construct,
                                // "the indexing v[0]", never the method, `index_mut`.)
                                let borrower = match &end.endpoint {
                                    EndEndpoint::Holder(p) => shown(&p.name),
                                    EndEndpoint::LenderOnly => info.and_then(|info| info.to_call.clone()).map(|c|
                                        protocol_construct(self.body, end.loan).filter(|c| c.starts_with("the indexing") || c.starts_with("the dereference "))
                                            .map_or_else(|| c.trim_end_matches("()").to_owned(), |construct| construct.replace('`', ""))),
                                };
                                let value = value_type.map_or(self.rap.points_to_copy(), |t| !t.resource);
                                // (A loan the `for` loop's iterator held until the loop
                                // ended: the iterator gives it back.)
                                let iterated = loop_long.contains(&end.loan)
                                    && before_cell.is_some_and(|c| c.lent.iter().any(|l| l.loan == end.loan && l.iterator.is_some()));
                                let part = info.map(|info| info.reference_label.clone().unwrap_or_else(|| info.lender.clone()))
                                    .filter(|l| l.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.')));
                                match (target, self.deeper_through([end.loan]), borrower.as_ref()) {
                                    (BorrowTarget::Referent, ..) if iterated => end_lines.push(hm::event_dot_loop_iterator_reacquire_through_ref(name, value)),
                                    _ if iterated && part.is_some() => end_lines.push(hm::event_dot_loop_iterator_reacquire_field_through_ref(part.as_ref().expect("checked"))),
                                    _ if part.is_some() => end_lines.push(format!("{} is no longer {} borrowed", styled_name_html(part.as_ref().expect("checked")),
                                        if mutable { "mutably" } else { "immutably" })),
                                    (BorrowTarget::Referent, Some(deep), Some(borrower)) => end_lines.push(hm::event_dot_reacquire_deep(&deep, borrower, value)),
                                    (BorrowTarget::Referent, ..) => end_lines.push(hm::event_dot_reacquire_through_ref(name, borrower.as_ref(), mutable, self.rap.is_mutref(),
                                        value)),
                                    (BorrowTarget::BindingSlot, ..) if mutable => end_lines.push(hm::event_dot_mut_reacquire_ref_var(name)),
                                    (BorrowTarget::BindingSlot, ..) => end_lines.push(hm::event_dot_static_reacquire_ref_var(name)),
                                    _ => end_lines.push(format!("A borrow of {n} ends here")),
                                }
                            } else if let Some(held) = self.reference_held_inside([end.loan]) {
                                // (K1: the loan was of what a reference this
                                // column holds points to, not of its value.)
                                let what = if info.and_then(|i| i.borrowed_type).is_none_or(|t| !t.resource) { "value" } else { "resource" };
                                let borrower = match &end.endpoint {
                                    EndEndpoint::Holder(p) => shown(&p.name),
                                    EndEndpoint::LenderOnly => info.and_then(|info| info.to_call.clone()).map(|c| c.trim_end_matches("()").to_owned()),
                                };
                                end_lines.push(match borrower {
                                    Some(b) => format!("{} no longer borrows the {what} {held} points to", hm::borrower_html(&b)),
                                    None => format!("The {what} {held} points to is no longer borrowed through {n}"),
                                });
                            } else {
                                end_lines.push(if mutable { hm::event_dot_mut_reacquire(name, self.rap.holds_value()) }
                                    else { hm::event_dot_static_reacquire(name, self.rap.holds_value()) });
                            }
                            // (REL.R2: whose borrow ended, where nothing else on the
                            // mark names it: a closure's capture passed to a call,
                            // `closure apply`, is that closure's, as its lend says.)
                            if let Some(call) = info.and_then(|i| i.to_call.as_deref()).and_then(|c| c.strip_prefix("closure "))
                                .filter(|_| matches!(end.endpoint, EndEndpoint::LenderOnly)) {
                                end_lines.push(format!("The closure passed to {} no longer borrows {n}.", styled_name_html(call)));
                            }
                            // REL.C3: why it ends here, one clause per reason
                            // (D2's region on the end line itself; D12 when no
                            // holder acts here: whose borrow it was).
                            for why in &end.why {
                                if matches!(why, EndWhy::Named(..)) && !matches!(end.endpoint, EndEndpoint::LenderOnly) { continue; }
                                let Some(text) = end_why_line(why, end, name, b.row) else { continue };
                                if !matches!(why, EndWhy::Region(_)) { reason_log.push((end.loan, index, text.clone())); }
                                match why {
                                    EndWhy::Region(_) => match end_lines.last_mut() {
                                        Some(line) => {
                                            if !line.ends_with('.') { line.push('.'); }
                                            line.push(' ');
                                            line.push_str(&text);
                                        }
                                        None => end_lines.push(text),
                                    },
                                    _ => end_lines.push(text),
                                }
                            }
                            // (REL.R2, mf7: where no reason names whose borrow it
                            // was, its holder: the end's, else the loan's one
                            // direct holder, never a guessed one, G5.)
                            // (Its holder acts here with no reason the facts give:
                            // the loan's end is borrowck's, the holder's last use
                            // of it on this path.)
                            // (Not a loan a `match` or `if let` scrutinee makes: on
                            // a path whose pattern doesn't bind the arm's binding,
                            // the construct keeps it, tr3.)
                            // (W1.6: a loan a macro's expansion makes and a binding
                            // keeps, `let vr = vec![&s];`, is that binding's.)
                            if end.why.iter().all(|w| matches!(w, EndWhy::CallReturns(..))) && end.reason == EndReason::LoanEnds
                                && !self.body.scrutinee_loans.contains_key(&end.loan)
                                && info.is_some_and(|i| i.to_call.is_none() && (i.in_macro.is_none() || matches!(end.endpoint, EndEndpoint::Holder(_)))) {
                                // (A holder acting here: its use of the loan ends here.
                                // Else, mf7's judging (#3): the loan's identity only,
                                // never its cause, which another holder's lifetime
                                // may be.)
                                let acting = matches!(end.endpoint, EndEndpoint::Holder(_));
                                let holder = match &end.endpoint {
                                    EndEndpoint::Holder(p) => Some(p.name.clone()),
                                    // (A binding as written: a field name the facts give
                                    // an enum's payload, `y.0`, isn't one, G1.)
                                    EndEndpoint::LenderOnly => info.and_then(|i| match i.direct_holders.as_slice() {
                                        [one] if one.chars().all(|c| c.is_alphanumeric() || c == '_') => Some(one.clone()),
                                        _ => None,
                                    }),
                                };
                                if let Some(h) = holder.filter(|h| h != name && shown(h).is_some()) {
                                    end_lines.push(if acting { format!("The borrow ended here; {} doesn't use it again on this path.", its_holder(&h)) }
                                        else { format!("This is the end of the borrow {} took.", styled_name_html(&h)) });
                                }
                            }
                            // (tr2: whose borrow ended, where no clause names a
                            // holder: the holder acting here, else the end's
                            // holders the facts prove held it.)
                            {
                                let mut held = end_holder_names(self.body, self.table, end);
                                held.retain(|h| h != name);
                                let mut shown_held: Vec<String> = held.iter().filter_map(|h| shown(h)).collect();
                                shown_held.dedup();
                                let named = |l: &String| shown_held.iter().any(|h| l.contains(&styled_name_html(h)))
                                    || l.contains("returns") || l.contains("has been evaluated") || l.contains("took") || l.contains("iterator");
                                if !shown_held.is_empty() && !end_lines.iter().any(named) {
                                    let who = shown_held.iter().map(|h| styled_name_html(h)).collect::<Vec<_>>().join(" or ");
                                    end_lines.push(format!("{who} held this borrow."));
                                } else if shown_held.is_empty() && !end_lines.iter().any(named) && loop_long.contains(&end.loan)
                                    && before_cell.is_some_and(|c| c.lent.iter().any(|l| l.loan == end.loan && l.iterator.is_some())) {
                                    // (A loan the `for` loop's iterator kept until the
                                    // loop ended, as the lend said: the iterator's,
                                    // cx-rv3-intR4. Its last holder through a reference,
                                    // `y` of `zip(v.iter())`, is no column of its own here.)
                                    end_lines.push(format!("{} held this borrow.", upper_first(hm::LOOP_ITERATOR_HOLDER)));
                                }
                            }
                            // (A loan given to a call whose result no binding holds
                            // on this path, the `else` of `if let Some(x) = v.get(0)`:
                            // the call's borrow is the one that ends, REL.R2.)
                            // (W1.6: also where another call returning is the end's
                            // reason, `match b.as_str() { "x" => .. }`'s comparison:
                            // the borrow is the one the loan's own call took.)
                            if end.why.iter().all(|w| matches!(w, EndWhy::CallReturns(c, _) if info.and_then(|i| i.to_call.as_deref()).is_some_and(|t| t.trim_end_matches("()") != c.trim_end_matches("()"))))
                                && end.reason == EndReason::LoanEnds && end.holders.is_empty()
                                && matches!(end.endpoint, EndEndpoint::LenderOnly)
                                && !end_lines.iter().any(|l| l.starts_with("This is the end of the borrow")) {
                                // (A scrutinee's loan no binding holds here is the
                                // construct's, tr3: no binding was bound on this path.)
                                let bound = !self.body.scrutinee_loans.contains_key(&end.loan)
                                    && info.is_some_and(|i| i.holders.iter().any(|h| bound_on_path(self.body, h, &end.leg)));
                                if let Some(call) = info.filter(|i| i.in_macro.is_none() && !bound)
                                    .and_then(|i| i.to_call.as_ref().map(|c| c.trim_end_matches("()").to_owned()).or_else(|| loan_call(self.body, end.loan)))
                                    // (A closure passed to a call is said above: "The closure passed to apply no longer borrows k".)
                                    .filter(|c| !c.starts_with("closure ")) {
                                    // (D52: a desugared protocol's call by its construct,
                                    // "the indexing `v[0]`", never the method.)
                                    let took = match protocol_construct(self.body, end.loan) {
                                        Some(construct) => with_code_spans(&construct),
                                        None => styled_name_html(&call),
                                    };
                                    end_lines.push(format!("This is the end of the borrow {took} took."));
                                }
                            }
                            // (The loan ends on this path but is lent again where
                            // the path joins one that still carries it: it stops
                            // restricting this place only until that join. The
                            // join's own mark says why, else this one does.)
                            // (Each join as this column draws it: its join mark's
                            // row, else the join's own.)
                            let hosts = |r: &crate::facts::draw_model::Rejoin| r.branch.as_ref().and_then(|key| self.place.boundaries.iter()
                                .find(|j| j.structure == "join" && j.branch.as_ref() == Some(key)).map(|j| j.row));
                            // (G6: this mark tells only that the freedom ends at
                            // the join; the join's own mark, else its line, shows
                            // the restriction there. A join on this very row has
                            // no later mark: said here.)
                            if !end.rejoins.is_empty() {
                                // (Whose borrow: the end's written holder, else the
                                // holders the facts prove held it.)
                                let mut whose: Vec<String> = match &end.endpoint {
                                    EndEndpoint::Holder(p) => shown(&p.name).into_iter().collect(),
                                    EndEndpoint::LenderOnly => Vec::new(),
                                };
                                if whose.is_empty() {
                                    whose = end.holders.iter().filter(|h| h.live || h.proven).filter_map(|h| shown(&h.place.name))
                                        .collect::<BTreeSet<_>>().into_iter().collect();
                                }
                                end_lines.push(match whose.as_slice() {
                                    [one] => format!("{}'s borrow stops restricting {n} only until the paths join.", styled_name_html(one)),
                                    _ => format!("This borrow stops restricting {n} only until the paths join."),
                                });
                            }
                            if end.rejoins.iter().any(|r| hosts(r).unwrap_or(r.row) == b.row) {
                                if let Some(text) = rejoin_restriction(end, name) { end_lines.push(text); }
                            }
                        }
                        if info.is_some_and(|info| info.source == "caller") {
                            if end.hold_end {
                                end_lines.push(if end.continuing_iterator { "The borrow stays live in the loop's iterator.".to_owned() }
                                    else { "The loan continues through another holder.".to_owned() });
                            }
                            events.push("hold_end");
                            let kind_word = info.and_then(hm::loan_kind_word).map_or(String::new(), |k| format!("{k} "));
                            let original = info.is_some_and(|info| info.lender_local.is_some() && info.lender_local == local);
                            end_lines.push(if holder.is_some_and(|h| h.last_use == Some(b.row)) && original {
                                format!("{n}'s last use of the caller's {kind_word}reference in this function; the caller's borrow continues at least until the call returns")
                            } else if holder.is_some_and(|h| h.live || h.proven) {
                                format!("{n} stops using its reference derived from the caller's borrow; the caller's borrow continues at least until the call returns")
                            } else { "The caller's borrow continues at least until the call returns".to_owned() });
                        }
                        if end.reason == EndReason::LoanEnds && holder.is_some_and(|h| h.live || h.proven) {
                            if let Some(lender) = info.map(|info| info.projected.as_ref().map(hm::projected_place_html).unwrap_or_else(|| match &end.lender {
                                Some(Lender::Column(l)) => styled_name_html(l),
                                Some(Lender::Deref(l)) => format!("the data behind {}", styled_name_html(l)),
                                _ if info.source == "temporary" => argument_lender_words(self.body, info).or_else(|| temporary_lender_words(&info.lender)).unwrap_or_default(),
                                _ => String::new(),
                            })).filter(|l| !l.is_empty()) {
                                for text in &mut end_lines {
                                    if text.starts_with(&format!("{n}'s")) && text.contains("borrow") && text.contains(" ends")
                                        && !text.contains(&format!(" borrow of {lender} ends")) {
                                        text.push_str(&format!("; this is the borrow of {lender}"));
                                    }
                                }
                            }
                        }
                        // REL.C3: where this mark states the end, each reason
                        // the lines above don't state yet (another holder's last
                        // use, a holder never used, D2's region); the call's
                        // return only when no other reason is stated.
                        if !end_lines.is_empty() {
                            // (This column's own last use, as this end's lines or
                            // another end's on the mark state it.)
                            let own = |l: &String, line: usize| line == b.row && l.contains("he last use of this") && l.contains(&format!(" in {n} on this path"))
                                || l.contains(&format!("{n} was last used at L{line} ")) || l.contains(&format!("at L{line} by {n} on this path"))
                                || l.contains(&format!("{n}'s last use"));
                            let mut told = false;
                            for why in end.why.iter().filter(|why| !matches!(why, EndWhy::CallReturns(..) | EndWhy::Named(..))) {
                                if let EndWhy::LastUse(h, line) | EndWhy::LastUsedAt(h, line) = why {
                                    if h.name == *name && end_lines.iter().chain(&lines).any(|l| own(l, *line)) {
                                        told = true;
                                        continue;
                                    }
                                }
                                let Some(text) = end_why_line(why, end, name, b.row) else { continue };
                                told = true;
                                reason_log.push((end.loan, index, text.clone()));
                                if !end_lines.iter().chain(&lines).any(|l| l.contains(&text)) { end_lines.push(text); }
                            }
                            if !told {
                                for why in end.why.iter().filter(|why| matches!(why, EndWhy::CallReturns(..))) {
                                    let Some(text) = end_why_line(why, end, name, b.row) else { continue };
                                    reason_log.push((end.loan, index, text.clone()));
                                    if !end_lines.iter().chain(&lines).any(|l| l.contains(&text)) { end_lines.push(text); }
                                }
                            }
                        }
                        // Which path the end is on, where the row doesn't show
                        // it (G3): the model's path (`EndOccurrence::path`).
                        for text in end_lines {
                            let placed = on_end_path(self.body, self.table, end, b.row, &text);
                            if placed != text && end_path_words(self.body, end, b.row).is_some() { path_placed.insert(lines.len()); }
                            if reason_log.iter().any(|(loan, i, t)| *loan == end.loan && *i == index && *t == text) {
                                placed_reasons.push((lines.len(), end.loan, index, text.clone()));
                            }
                            lines.push(placed);
                        }
                    }
                    // intO §5.2: a mark that ends several loans for different
                    // reasons (`h.r = longest(&t, &s)` ends the borrows h.r
                    // held and, h unused after, the new ones) says in each
                    // reason which borrow it is about: one sentence per loan,
                    // the loan named by its lender and the line it was made
                    // on (and column, where one line makes two of one place).
                    let mut by_loan: BTreeMap<usize, BTreeSet<&String>> = BTreeMap::new();
                    for (loan, _, text) in &reason_log { by_loan.entry(*loan).or_default().insert(text); }
                    if by_loan.len() > 1 && by_loan.values().collect::<BTreeSet<_>>().len() > 1 {
                        // (The lender as the end's other clauses name it: the
                        // projected place, the column, the data behind a
                        // reference, the caller's value; never a MIR name, G1.)
                        let lender_of = |loan: usize, index: usize| -> Option<(String, usize, usize)> {
                            let info = self.table.loan(self.body.function, loan)?;
                            let lender = info.projected.as_ref().map(hm::projected_place_html).or_else(|| match &self.body.model.ends[index].lender {
                                Some(Lender::Column(name)) => Some(styled_name_html(name)),
                                Some(Lender::Deref(name)) => Some(format!("the data behind {}", styled_name_html(name))),
                                Some(Lender::Caller) => Some("the caller's value".to_owned()),
                                _ => None,
                            })?;
                            Some((lender, info.line, info.col))
                        };
                        let lenders: Vec<(usize, Option<(String, usize, usize)>)> = reason_log.iter().map(|(loan, index, _)| (*loan, lender_of(*loan, *index))).collect();
                        let loan_words = |loan: usize, index: usize| -> Option<String> {
                            let info = self.table.loan(self.body.function, loan)?;
                            let (lender, line, col) = lender_of(loan, index)?;
                            let kind = hm::loan_kind_word(info).map_or(String::new(), |k| format!("{k} "));
                            // (A caller's loan isn't made in this body.)
                            if matches!(self.body.model.ends[index].lender, Some(Lender::Caller)) { return Some(format!("For the caller's {kind}borrow: ")); }
                            let shown = *self.source_to_panel.get(&line).unwrap_or(&line);
                            let twin = lenders.iter().any(|(l, o)| *l != loan && o.as_ref().is_some_and(|(n, at, _)| *n == lender && *at == line));
                            let at = if twin { format!("L{shown}:C{col}") } else { format!("L{shown}") };
                            Some(format!("For the {kind}borrow of {lender} made at {at}: "))
                        };
                        let named = |loan: usize, index: usize, text: &str| {
                            let text = loan_words(loan, index).map_or_else(|| text.to_owned(), |words| format!("{words}{}", lower_first(text)));
                            on_end_path(self.body, self.table, &self.body.model.ends[index], b.row, &text)
                        };
                        // (Only a reason that doesn't name its borrow itself, "this
                        // borrow": "The old h.0's shared borrow of b ends …" does.)
                        let vague = |text: &str| { let t = text.to_lowercase(); t.contains("this borrow") || t.contains("the borrow") || t.contains("so it ends") };
                        for (at, loan, index, text) in &placed_reasons { if vague(text) { lines[*at] = named(*loan, *index, text); } }
                        // (A loan whose reason another loan's line said first: its
                        // own sentence, after that one.)
                        let mut seen: BTreeSet<(usize, String)> = placed_reasons.iter().map(|(_, loan, _, text)| (*loan, text.clone())).collect();
                        for (loan, index, text) in &reason_log {
                            if !vague(text) || !seen.insert((*loan, text.clone())) { continue; }
                            let line = named(*loan, *index, text);
                            if lines.contains(&line) { continue; }
                            let after = placed_reasons.iter().filter(|(_, _, _, t)| t == text).map(|(at, ..)| *at + 1).max().unwrap_or(lines.len());
                            let at = after.min(lines.len());
                            lines.insert(at, line);
                            path_placed = path_placed.into_iter().map(|i| if i >= at { i + 1 } else { i }).collect();
                            for p in placed_reasons.iter_mut() { if p.0 >= at { p.0 += 1; } }
                            if end_path_words(self.body, &self.body.model.ends[*index], b.row).is_some() { path_placed.insert(at); }
                        }
                    }
                    // A reference that only refers to constants here, at its
                    // own last use or where it is given another value: it no
                    // longer uses that reference. (Where it also holds a
                    // real loan, or the reference goes on elsewhere, or the
                    // column is a value holding references, a `Vec<&str>`,
                    // the constant adds nothing.)
                    // (This column's holder role: whether it acts here, and its last use.)
                    let holds = |end: &crate::facts::draw_model::EndOccurrence| end.holders.iter()
                        .find(|h| (h.live || h.proven) && h.place.name == *name && self.place.locals.contains(&rustc_middle::mir::Local::from_usize(h.place.local)))
                        .filter(|_| !(end.folded && b.row == end.row)).map(|h| (h.live, h.last_use));
                    let constant = |end: &crate::facts::draw_model::EndOccurrence| self.table.loan(self.body.function, end.loan)
                        .is_some_and(|info| info.is_constant());
                    let ends: Vec<_> = b.ends.iter().map(|&i| &self.body.model.ends[i]).collect();
                    let constants: Vec<_> = ends.iter().filter(|e| constant(e) && e.reason == EndReason::LoanEnds && holds(e).is_some()).collect();
                    if self.rap.is_ref() && !constants.is_empty() && !ends.iter().any(|e| !constant(e) && holds(e).is_some()) {
                        let mut referents: Vec<String> = Vec::new();
                        for end in &constants {
                            let label = self.table.loan(self.body.function, end.loan).map(|info| info.lender.clone()).unwrap_or_default();
                            if !label.is_empty() && !referents.contains(&label) { referents.push(label); }
                        }
                        let to = if referents.is_empty() { String::new() }
                            else { format!(" to {}", referents.iter().map(|l| styled_name_html(l)).collect::<Vec<_>>().join(" or ")) };
                        let live = constants.iter().any(|e| holds(e).is_some_and(|(live, _)| live));
                        let earlier = constants.iter().find_map(|e| holds(e).and_then(|(_, last)| last)).filter(|_| !live);
                        events.push("hold_end");
                        let text = match earlier {
                            Some(last) => format!("{n} no longer uses its reference{to}; it was last used at L{last} on this path"),
                            None => format!("{n} no longer uses its reference{to}"),
                        };
                        let placed = on_end_path(self.body, self.table, constants[0], b.row, &text);
                        if placed != text && end_path_words(self.body, constants[0], b.row).is_some() { path_placed.insert(lines.len()); }
                        if !lines.contains(&placed) { lines.push(placed); }
                    }
                    if lines.len() == stated && b.ends.is_empty() {
                        // The model attached an end effect but no occurrence:
                        // keep the endpoint without guessing a role.
                        events.push("borrow_end");
                        lines.push("A borrow ends here".to_owned());
                    }
                }
                Fx::Repoint => { events.push("acquire"); lines.push(format!("{n} is given another reference")); }
                // REASSIGN.R2: a reassignment whose old value is already
                // gone, moved out whole or part by part, drops nothing (the
                // facts' `nothing_to_drop` at the store), never "the
                // initialized parts" (mf7). (A move on this row says where the
                // old value went.)
                // (D5: the facts' `how` decides, never the place's partial
                // state: a value moved out on some paths and absent, `None`,
                // on the others has nothing left to drop either.)
                Fx::Drop if b.drops.iter().any(|d| d.at_reassign) && b.drops.iter().filter(|d| d.at_reassign).all(|d| d.how == "nothing_to_drop")
                    && drop_reassigns && !deref_write_here && !has_whole_move_out && !events.contains(&"move")
                    // (A place moved out whole has its clause on its acquiring
                    // mark, below.)
                    && before.is_some_and(has_value) && !self.rap.is_ref() && !self.rap.holds_value() =>
                {
                    let moved: Vec<String> = before_cell.and_then(|c| c.parts.as_ref()).map(|p| p.moved.iter().map(|m| styled_name_html(m)).collect()).unwrap_or_default();
                    // (Its parts the right-hand side moves out on this row,
                    // before the store runs: `t = (t.1, t.0)`.)
                    let read_out: Vec<String> = b.at.map(|at| self.body.model.transfer_inventory.iter().filter(|i| i.how == "move" && i.runs
                        && i.from.starts_with(&format!("{name}.")) && i.row == b.row && self.body.model.exec_key(i.id.occurrence.at) < self.body.model.exec_key(at)
                        && matches!(&i.id.slot, crate::facts::draw_model::EffectSlot::Place(p) if self.place.locals.contains(&p.local)))
                        .map(|i| styled_name_html(&i.from)).fold(Vec::new(), |mut v, p| { if !v.contains(&p) { v.push(p); } v })).unwrap_or_default();
                    events.push("owner_drop_at_reassign");
                    let text = if !read_out.is_empty() {
                        format!("The right-hand side moved {} out of {n}'s previous value before this assignment, so the assignment drops nothing", and_list(&read_out))
                    } else if !moved.is_empty() {
                        format!("Its previous value's parts were all moved out ({}), so nothing is dropped", and_list(&moved))
                    } else {
                        "Its previous value has nothing left to drop here, so nothing is dropped".to_owned()
                    };
                    if !lines.contains(&text) { reassign_clause = Some(lines.len()); lines.push(text); }
                }
                Fx::Drop if !b.drops.iter().any(|d| d.at_reassign) || moved_here || deref_write_here || !before.is_some_and(has_value) || events.contains(&"move") => {}
                Fx::Drop if self.rap.is_ref() => {}
                Fx::Drop => {
                    let is_box = self.table.is_box(self.body.function, name);
                    let box_deref_overwrite = is_box
                        && !b.effects.contains(&Fx::Init)
                        && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } if to == name))
                        && proj_moves.is_empty();
                    let moved_star_here = proj_moves.iter().any(|(f, _)| f == &format!("*{name}"));
                    if box_deref_overwrite {
                        events.push("owner_drop_at_reassign");
                        lines.push(self.box_payload_overwrite(name, b.row));
                        if before.is_some_and(|p| p.init == "own" && !p.partial) {
                            draw_drop = true;
                        }
                    } else if moved_star_here {
                        // `b = Box::new(*b)`: `*b` moved out on this row; only the Box shell is freed.
                        lines.push(hm::event_dot_owner_drop_at_reassign_box_contents_moved(name, self.table.box_allocates(self.body.function, name)));
                    } else {
                        events.push("owner_drop_at_reassign");
                        let how = b.drops.iter().find(|d| d.at_reassign).map(|d| d.how);
                        let flagged = b.drops.iter().any(|d| d.at_reassign && d.flag);
                        let box_emptied = before_cell.is_some_and(|c| {
                            c.parts.as_ref().is_some_and(|p| p.moved.contains(&format!("*{name}")))
                        });
                        let partly = before_cell.is_some_and(|c| c.init == Init::Partly || titles::has_partial_move(c));
                        let can_draw_drop = before.is_some_and(|p| p.init == "own" && !p.partial);
                        // (Every part moved out: the facts' `nothing_to_drop`,
                        // the REASSIGN.R2 arm above.)
                        if self.rap.holds_value() {
                            let condition = if flagged { " if initialized (a runtime drop flag decides)" } else { "" };
                            lines.push(format!("{n} gets a new value. Its previous value is dropped{condition}; any drop glue for its type runs here"));
                            if can_draw_drop { draw_drop = true; }
                        } else if box_emptied {
                            lines.push(hm::event_dot_owner_drop_at_reassign_box_contents_moved(name, self.table.box_allocates(self.body.function, name)));
                            if can_draw_drop { draw_drop = true; }
                        } else if partly || how == Some("drops_rest") {
                            let flag = if flagged {
                                " A runtime drop flag tracks which parts still need to be dropped."
                            } else { "" };
                            lines.push(format!("{n} acquires ownership of a new resource. Rust drops the initialized parts of its previous value.{flag}"));
                            if can_draw_drop { draw_drop = true; }
                        } else if how == Some("drops_if_init") || before.is_some_and(|p| p.init == "maybe") {
                            let mut text = hm::event_dot_owner_drop_at_reassign_if_initialized(name, &self.drop_note_for(local));
                            if flagged { text.push_str(" Rust tracks this with a runtime drop flag."); }
                            lines.push(text);
                            if can_draw_drop { draw_drop = true; }
                        } else if how != Some("nothing_to_drop") {
                            lines.push(hm::event_dot_owner_drop_at_reassign(name, &self.drop_note_for(local)));
                            if can_draw_drop { draw_drop = true; }
                        }
                    }
                }
                Fx::ScopeEnd | Fx::StorageDead => {}
                Fx::ValueTransfer => { events.push("value_transfer"); }
                Fx::TempDrop => { events.push("temporary_drop"); lines.push("The temporary value is dropped here".to_owned()); }
            }
        }
        // A loan of a part of this place that has a column of its own
        // (`println!`'s `&holder.r` for `holder`) is lent on the part's
        // column. Where this place's own mark gives the loan back (it has a
        // boundary at the loan's end for another reason), the lend is stated
        // here as well, so the release isn't of a loan this column never made.
        // (A reference column's part is behind it, and is said so where
        // its loans end; a part reached through a reference field, `*p.r`,
        // isn't part of the place. Nor on a row several arms share, where
        // the boundary's path, with no effect of its own, can't be named.)
        let shared_row = !b.arms.is_empty() && self.place.boundaries.iter().any(|other| other.row == b.row
            && b.arms.iter().any(|a| other.arms.iter().any(|o| a.branch == o.branch && a.index != o.index)));
        if b.effects.is_empty() && b.at.is_some() && !self.rap.is_ref() && !shared_row {
            use crate::facts::draw_model::EndReason;
            for (_, info) in self.table.loans(self.body.function)
                .filter(|(_, info)| info.issue == b.at && info.part_of.contains(name) && info.through.is_none()) {
                let released_here = self.place.boundaries.iter().any(|o| o.effects.iter().any(|e| matches!(e, Fx::BorrowEnd | Fx::HoldEnd))
                    && o.ends.iter().any(|&i| self.body.model.ends.get(i).is_some_and(|end| end.loan == info.loan
                        && end.reason == EndReason::LoanEnds && end.lent_columns.contains(name))));
                if !released_here { continue; }
                let mutable = LoanKind::from_fact(info.kind).exclusive();
                events.push(if mutable { "mutable_lend" } else { "static_lend" });
                // (The call as named, when it has a plain name.)
                let by = info.in_macro.as_deref().or(info.to_call.as_deref()).map(|c| c.trim_end_matches("()"))
                    .filter(|c| c.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | ':' | '!')))
                    .map(|c| format!(" by {}", styled_name_html(c))).unwrap_or_default();
                // (The part as the student names it: `holder.r`, the Some
                // payload of `v`; never a MIR downcast.)
                let part = info.projected.as_ref().or(info.payload.as_ref()).map(hm::projected_place_html)
                    .or_else(|| (!info.lender.contains(" as ") && !info.lender.contains("[_]")).then(|| styled_name_html(&info.lender)))
                    .map_or(String::new(), |part| format!(" ({part})"));
                // (F2: a match guard's binding reads the part through this
                // borrow while the guard runs.)
                let line = match &info.guard {
                    Some((binding, test)) if !mutable => with_code_spans(&format!("Part of {n}{part} is immutably borrowed while {} runs: {} refers to it there",
                        test.as_ref().map_or_else(|| "the guard".to_owned(), |t| format!("the guard `{t}`")), styled_name_html(binding))),
                    _ => format!("Part of {n}{part} is {} borrowed{by}", if mutable { "mutably" } else { "immutably" }),
                };
                if !lines.contains(&line) { lines.push(line); }
            }
        }
        // F3 (cn2): a part of an operand moved into a temporary aggregate,
        // `u.0` of `match (s, u)`: where it goes from there, the binding
        // that takes it at runtime or the temporary's drop.
        if b.effects.contains(&Fx::Move) {
            for c in self.body.component_dests.iter().filter(|c| c.part == *name && c.part != c.source
                && b.occurrences.iter().any(|o| o.id.occurrence.at == c.at)) {
                let temp = crate::facts::draw_model::temporary_source_words(&c.what);
                let line = if !c.dests.is_empty() && !c.around && c.dests.len() == 1 {
                    format!("{n} goes into the temporary created by {temp}, and {} takes it from there",
                        c.dests.iter().map(|d| styled_name_html(d)).collect::<Vec<_>>().join(" or "))
                } else if c.residue_line.is_some() {
                    format!("{n} goes into the temporary created by {temp}; no binding takes it, so it is dropped with the temporary")
                } else { continue };
                if !lines.contains(&line) { lines.push(line); }
            }
        }
        // (What the boundary says after its effects, a scope end or an exit,
        // follows them.)
        checkpoints.push((lines.len(), own_key.map(|(x, y, _)| (x, y, 2))));

        let early_exit = continues && (b.structure == "fn_exit" || b.effects.contains(&Fx::ScopeEnd))
            && !b.effects.contains(&Fx::StorageDead)
            || leaves_undivided;
        // Scope identity comes from the fact layer's MIR local and cleanup
        // edges. A declaration sharing a source row with a loop is still
        // outside that loop; source-line containment proves nothing.
        // (Task C: the boundary states the scope ends whose input is its own
        // MIR occurrence (`scope_end_binds`), never the ends of its row.)
        let scope_ends: Vec<_> = self.place.locals.iter().flat_map(|&local|
            self.body.scope_ends.for_place(local, name)).filter(|end| scope_end_binds(self.body, self.place, b, end))
            // (Not an end on a path where the binding's `let` never
            // finished: there it never existed, `Err(_) => continue`.)
            .filter(|end| !self.place.boundaries.iter().any(|u| u.unbound && u.at.is_some_and(|at| end.effect_locations.contains(&at))))
            .collect();
        let exit_ends: Vec<_> = scope_ends.iter().copied().filter(|end| {
            let Some(site) = end.site else { return false };
            !end.optional_unwind
                && (end.inputs.iter().any(|input| matches!(input, crate::facts::ScopeInput::Exit(_)))
                    || self.body.exit_scope_locals.contains_key(&site.source_callsite().with_parent(None)))
                && !(end.unassigned && !end.has_value)
                && self.body.exit_scope_locals.get(&site.source_callsite().with_parent(None))
                    .is_none_or(|locals| !locals.is_disjoint(&self.place.locals))
        }).collect();
        let on_exit_row = self.body.exits.contains_key(&b.row);
        let path_end_only = b.structure == "fn_exit" && b.effects.is_empty()
            && on_exit_row && exit_ends.is_empty();
        // (A scope's own drop, not a reassignment's (`drop_reassigns`), ends
        // the place even on the row that gave it its value: a one-row
        // block, P002.)
        // (Or a path end the model derives for a written exit whose scope
        // ends another terminal of the place states: the exit's own.)
        let exit_path = self.place.locals.iter().flat_map(|&local| self.body.scope_ends.for_place(local, name))
            .any(|end| runs_exit_end(self.body, self.place, b, end)
                || b.structure == "fn_exit" && b.point.is_none() && leaves_scope(self.body, self.place, end)
                    && b.route.as_ref().and_then(|r| r.written).is_some_and(|at| end.site.and_then(|site| self.body.exit_positions.get(&site)) == Some(&at)));
        // (bk1 W1: a path that leaves the function through a call that never
        // returns, `assert_eq!`'s `assert_failed`, folded onto a lane where
        // the place's own scope ends later: that later end, MIR's
        // `StorageDead`, is the place's scope end. The leaving path's
        // cleanup, if any, is the call's own unwind record.)
        // (Only where the row is shared with a path that goes on: the
        // diverging path forks off on this very row, inside the macro. A
        // `panic!` in an arm the student wrote, on a row of its own, is
        // where that path's line ends, and its scope end is said there.)
        let lane_of_b = crate::facts::draw_model::lane_of(&self.place.plan.branches, &b.leg, b.row, true);
        let diverging_exit = b.structure == "fn_exit" && b.at.is_none()
            && segment_location(b.point).is_some_and(|at| self.body.diverging.contains_key(&at))
            && leg_arms(&b.leg).iter().any(|(branch, _)| self.body.model.branch_rows.get(branch).is_some_and(|(fork, _)| *fork == Some(b.row)))
            && self.place.boundaries.iter().any(|o| o.row > b.row
                && o.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
                && crate::facts::draw_model::lane_of(&self.place.plan.branches, &o.leg, o.row, true) == lane_of_b);
        let ends = !early_exit && !path_end_only && exit_ends.is_empty() && !exit_path && !diverging_exit && !closure_end
            && (b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
                || b.effects.contains(&Fx::Drop) && !drop_reassigns);
        if ends && !events.iter().any(|e| *e == "owner_drop_at_reassign") {
            let had_own_whole = before.is_some_and(|p| p.init == "own" && !p.partial) || before.is_none() && starts;
            // (A drop elaboration tests a flag at, `drops_if_init`, isn't
            // after a move on every path: a move on this row is on one of
            // its arms, `if c { a } else { b }` on one line. MIR drops a
            // place every path moved out of not at all, `nothing_to_drop`.)
            // (Nor where the drawn state, the borrow checker's, has the
            // place moved but MIR drops it under a flag on this exit: a move
            // only checked code makes, or one on another path, leaves the
            // value here at runtime.)
            let flag_drop = b.effects.contains(&Fx::Drop) && !before.is_some_and(has_value) && b.drops.iter().any(|d|
                d.flag && d.how != "nothing_to_drop" && !d.at_reassign && d.route == crate::facts::schema::DropRoute::Normal);
            let moved_here = moved_here && !(b.effects.contains(&Fx::Drop) && drop_how == Some("drops_if_init")) && !flag_drop;
            let dropped_fact = b.effects.contains(&Fx::Drop) && !moved_here && drop_how != Some("nothing_to_drop");
            let needs_drop = self.value_type(name, self.column_key().local).is_some_and(|t| t.needs_drop);
            events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });

            let init_here = b.effects.contains(&Fx::Init) || events.iter().any(|e| matches!(*e, "acquire" | "init_ref_param"));
            // The scope end this mark states: its occurrence's, or for a
            // structural boundary with no MIR location (a path end), the
            // place's one normal scope end on this row.
            let row_end = scope_end.clone().or_else(|| b.at.is_none().then(|| {
                let ends: Vec<_> = self.place.locals.iter().flat_map(|&l| self.body.scope_ends.for_place(l, name))
                    .filter(|e| e.row == b.row && e.inputs.iter().any(|i| matches!(i, crate::facts::ScopeInput::Normal { .. }))).collect();
                (ends.len() == 1).then(|| ends[0].clone())
            }).flatten());
            // (Or the place gets its value on this row and loses it here, an
            // arm's binding dropped where its arm ends on its own row.)
            let can_draw_drop = before.is_some_and(|p| p.init == "own" && !p.partial)
                || before.is_none_or(|p| !has_value(p)) && starts && proj_moves.is_empty()
                    && (init_here || self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init)));
            // (A path end with no MIR location whose one scope end another
            // boundary of this place on the same row and leg is the MIR
            // occurrence of, a parameter's drop at the function's end: that
            // boundary states it, with what it knows of the place there.)
            // (Item 5: a scope end MIR has only on blocks that never run,
            // the normal end of a body an always-taken `return` leaves
            // first, is the checked path's: said so. The exit's dot states
            // the scope end that runs.)
            let scope_lines_from = lines.len();
            let checked_only_end = match b.at {
                Some(at) => self.body.dead_blocks.contains(&at.block),
                // (A path end with no MIR location: the body's normal end,
                // where it never runs.)
                None => self.body.normal_end_dead && b.structure == "fn_exit"
                    && b.route.as_ref().is_some_and(|r| r.written.is_none() && r.kind.is_none() && r.leaves_fn),
            };
            // (Only where its own account is that the place was moved out:
            // the boundary with the occurrence names where.)
            let restated = b.at.is_none() && scope_end.is_none() && row_end.as_ref().is_some_and(|end| self.place.boundaries.iter().any(|o|
                o.leg == b.leg && o.row == b.row && o.at.is_some_and(|at| end.inputs.iter().any(|i|
                    matches!(i, crate::facts::ScopeInput::Normal { effect, .. } if effect.at == at)))
                    && o.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead))
                    && !o.drops.iter().any(|d| d.at_reassign) && !o.reassigned_value));
            if self.rap.is_static() {
                lines.push(hm::event_dot_static(name));
            } else if self.rap.is_ref() {
                lines.push(hm::event_dot_ref_go_out_of_scope(name));
            } else if self.table.is_box(self.body.function, name) && (projected_move
                || before_cell.is_some_and(|c| c.parts.as_ref().is_some_and(|p| p.moved.contains(&format!("*{name}"))))
                || proj_moves.iter().any(|(f, _)| f == &format!("*{name}"))
                || self.body.model.arrow_records.iter().any(|r| arrow_row(&r.arrow) == b.row
                    && matches!(&r.arrow, Arrow::Move { from, .. } | Arrow::Return { from, .. } if shown(from).as_deref() == Some(name.as_str()))
                    && self.body.model.source_is_part(r, name) == Some(true))) {
                // (Its contents left, earlier or on this row, `return *b;`:
                // the Box itself wasn't moved, and its allocation is freed
                // here, F024.)
                lines.push(hm::event_dot_box_contents_moved_go_out_of_scope(name, true));
                if dropped_fact && can_draw_drop { draw_drop = true; }
            // An array some elements of which were moved out (the scope
            // end's `ScopeArray`): what each element still drops. (Whether
            // a maybe-moved element still holds its value is a drop flag's
            // to decide: "only if it still holds it".)
            } else if let Some((_, parts)) = row_end.clone().filter(|e| e.array.is_some())
                // (A column several bindings share has no one local: the
                // end whose normal input is this boundary's occurrence.)
                .or_else(|| b.at.and_then(|at| self.place.locals.iter().flat_map(|&l| self.body.scope_ends.for_place(l, name))
                    .find(|e| e.array.is_some() && e.inputs.iter().any(|i| matches!(i, crate::facts::ScopeInput::Normal { effect, .. } if effect.at == at)))
                    .cloned()))
                .and_then(|e| e.array.clone().map(|a| (e, a))).filter(|_| needs_drop) {
                let parts = &parts;
                let base = hm::event_dot_owner_go_out_of_scope(name);
                let drops = !parts.conditional.is_empty() || !parts.left.is_empty();
                lines.push(if !parts.empty_payload.is_empty() {
                    hm::array_payload_scope_drop(format!("{base}."), parts)
                } else if drops {
                    hm::event_dot_struct_partial_go_out_of_scope(name, &parts.moved, &parts.conditional, &parts.left, false, false, true, None)
                } else {
                    format!("{base}{}", hm::event_dot_no_resource_dropped_suffix())
                });
                // (The scope note still says the initialized parts remaining
                // are dropped: these clauses name which.)
                if drops && dropped_fact && can_draw_drop { draw_drop = true; }
            // Every payload the place still had was moved out on each path
            // that reaches here (the scope end's refined effect is empty).
            } else if let Some(split) = row_end.as_ref().filter(|e| e.effect == crate::facts::ScopeDrop::Empty && e.has_value && needs_drop)
                .and(local).and_then(|l| self.table.partial_drop(self.body.function, name, b.row, l, None)).filter(|p| p.drops_resource) {
                let mut text = format!("{}. No payload remains to drop. Rust drops its remaining parts, which hold nothing that needs dropping.", hm::event_dot_owner_go_out_of_scope(name));
                if split.variant_drops.iter().any(|v| v.variant == "None" && matches!(v.payload, crate::facts::VariantPayload::Empty)) {
                    text.push_str(" None carries no payload.");
                }
                lines.push(text);
                if let Some(end) = &row_end { self.stated_ends.borrow_mut().push(end.clone()); }
            } else if drop_how == Some("nothing_to_drop") && needs_drop {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                let reason = if scope_end.as_ref().is_some_and(|e| e.moved) || moved_here || before.is_some_and(|p| p.init == "moved") {
                    self.body.drops.moved(local, name, scope_end.as_ref().filter(|e| e.row == b.row).and(b.at), self.source_to_panel)
                } else if scope_end.as_ref().is_some_and(|e| e.unassigned) {
                    ": it is unassigned on this path".to_owned()
                } else {
                    ": no initialized payload remains on this path".to_owned()
                };
                if let Some(split) = local.and_then(|l| self.table.partial_drop(self.body.function, name, b.row, l, None)).filter(|p| !p.drops_resource) {
                    lines.push(hm::event_dot_partial_scope_drop(name, split, self.rap.drops_nothing(), self.boxed_allocation(name)));
                } else if !restated {
                    lines.push(format!("{base}. No resource is dropped{reason}."));
                }
            } else if generic_drop && dropped_fact {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                let held = match drop_how {
                    Some("drops_rest") => "Any initialized part remaining here",
                    Some("drops_if_init") => "Any value still held here",
                    _ => "Its value",
                };
                let flag = if drop_how == Some("drops_if_init") { " A runtime drop flag allows the drop only if a value remains initialized." } else { "" };
                let note = self.drop_note_for(local);
                let (holds, rest) = hm::split_drop_note(&note);
                lines.push(format!("{base}. {held}{holds} is dropped{rest} here if its concrete type needs drop.{flag}"));
                if can_draw_drop { draw_drop = true; }
            // (needs_drop without a resource proof: a trait object or an
            // unresolved alias may hold a no-drop value, G2.)
            } else if dropped_fact && needs_drop && self.rap.holds_value() && before.is_some_and(has_value) {
                let condition = if before.is_some_and(|p| p.init == "maybe") { " if it is initialized (a runtime drop flag decides)" } else { "" };
                lines.push(format!("{n} goes out of scope. Its value is dropped{condition}; any drop glue for its type runs here"));
                if can_draw_drop { draw_drop = true; }
            } else if self.rap.is_closure() {
                let captures = self.table.closure_captures(self.body.function, name).unwrap_or(0);
                if captures > 0 && dropped_fact && before.is_some_and(|p| p.init == "maybe") {
                    lines.push(hm::event_dot_closure_go_out_of_scope_maybe_moved(name, captures, false, true));
                    if can_draw_drop { draw_drop = true; }
                } else if captures > 0 && dropped_fact && (had_own_whole || init_here && proj_moves.is_empty()) {
                    lines.push(hm::event_dot_closure_go_out_of_scope(name, captures));
                    if can_draw_drop { draw_drop = true; }
                } else if captures > 0 && (moved_here || before.is_some_and(|p| p.init == "moved")) {
                    if !restated { lines.push(format!("{}. No resource is dropped{}.", hm::event_dot_owner_go_out_of_scope(name), self.body.drops.moved(local, name, scope_end.as_ref().filter(|e| e.row == b.row).and(b.at), self.source_to_panel))); }
                } else {
                    lines.push(hm::event_dot_owner_go_out_of_scope(name));
                }
            } else if let Some(split) = local.and_then(|l| self.table.partial_drop(self.body.function, name, b.row, l, None)) {
                lines.push(hm::event_dot_partial_scope_drop(
                    name, split, self.rap.drops_nothing(), self.boxed_allocation(name),
                ));
                // (D42: a partly moved place whose remaining parts are
                // dropped here, `user1` after `..user1` took `username`: the
                // split proves a resource is dropped, so its mark shows it,
                // as rv3 drew it. Its line, partly moved, reaches the dot.)
                let partly_owned = before.is_some_and(|p| p.init == "partly");
                if split.drops_resource && dropped_fact && (can_draw_drop || partly_owned) {
                    draw_drop = true;
                }
            // (A place only the borrow checker sees as maybe-moved, through a
            // path that never runs (`(x, _) | (_, x)`), whose drop needs no
            // runtime flag: its drop is definite.)
            } else if dropped_fact && (drop_how == Some("drops_if_init") || before.is_some_and(|p| p.init == "maybe") && drop_how != Some("drops") || flag_drop) {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                let flag = if drop_how == Some("drops_if_init") || flag_drop { "; a runtime drop flag allows the drop only if a value remains initialized" } else { "" };
                let note = self.drop_note_for(local);
                let (holds, rest) = hm::split_drop_note(&note);
                lines.push(format!("{base}. Any initialized resource{holds} still held here is dropped{rest}{flag}."));
                // Only set the drop triangle when a stroke reaches this dot or the wording
                // names a runtime drop flag (matching `drop-without-value`'s rule).
                if can_draw_drop { draw_drop = true; }
            } else if dropped_fact && (had_own_whole || init_here && proj_moves.is_empty()
                || drop_how == Some("drops") && !flag_drop && before.is_some_and(|p| p.init == "maybe")) {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                // (Drop elaboration tests a runtime flag at this drop: the
                // borrow checker also considers a path that moved it.)
                let flagged = b.at.is_some_and(|at| self.body.model.drop_records.iter().any(|d| d.route == crate::facts::schema::DropRoute::Normal
                    && d.flag && d.how == "drops" && d.id.occurrence.at == at && self.place.locals.contains(&d.place.local)
                    && self.body.model.column_places.get(name).is_some_and(|ps| ps.contains(&d.place))));
                let flag = if flagged { " Rust tracks this with a runtime drop flag." } else { "" };
                if self.rap.holds_borrow() {
                    lines.push(format!("{base}{}{flag}", hm::event_dot_holder_drop_suffix()));
                } else {
                    lines.push(format!("{base}{}{flag}", hm::event_dot_resource_dropped_suffix(&self.drop_note_for(local))));
                }
                if self.table.is_box(self.body.function, name) {
                    let hedge = hm::box_allocation_hedge(self.table.box_allocates(self.body.function, name));
                    lines.push(format!("The Box's heap allocation{hedge} is freed here"));
                }
                if can_draw_drop { draw_drop = true; }
                // (Maybe-moved only on a checked path that never runs: this
                // dot states the definite drop; its stroke stays the borrow
                // checker's maybe, so no triangle.)
                if drop_how == Some("drops") && !flag_drop && before.is_some_and(|p| p.init == "maybe") {
                    if let Some(end) = &row_end { self.stated_ends.borrow_mut().push(end.clone()); }
                }
            } else {
                let base = hm::event_dot_owner_go_out_of_scope(name);
                // (a recorded move wins over the row's pre-binding Unassigned
                // state: a same-row binding then move is not "never assigned")
                // (With no drop glue in its MIR type, nothing would be
                // dropped anyway; the move is still why it holds nothing. A
                // Copy value is never moved out.)
                // (Only this boundary's actual MIR input can prove that no
                // value was assigned: an earlier ancestor cell can predate
                // the initialization.)
                let unassigned_at_end = b.at.and_then(|at| self.table.row_plan_cell(
                    self.body.function, self.column_key(), SegmentPoint::Before(at)))
                    .is_some_and(|obs| obs.cell.is_ok_and(|c| c.init == Init::Unassigned));
                if (moved_here || before.is_some_and(|p| p.init == "moved")) && (needs_drop || !self.rap.is_copy_owner()) {
                    if restated { /* stated by the located boundary */ } else {
                    let reason = self.body.drops.moved(local, name, scope_end.as_ref().filter(|e| e.row == b.row).and(b.at), self.source_to_panel);
                    lines.push(if needs_drop { format!("{base}. No resource is dropped{reason}.") } else { format!("{base}. Nothing is dropped{reason}.") });
                    }
                } else if needs_drop && !init_here && unassigned_at_end
                    && before_cell.is_some_and(|c| c.init == Init::Unassigned) {
                    lines.push(format!("{base}. No resource is dropped: {n} was never assigned a value."));
                } else {
                    lines.push(base);
                }
            }
            if checked_only_end {
                for line in &mut lines[scope_lines_from..] {
                    *line = format!("On the path only the borrow checker checks, which never runs: {}", lower_first(line));
                }
            } else if b.structure == "cleanup" && !b.drops.is_empty() && b.drops.iter().all(|d| d.occurrence.exit.is_some()) {
                // (Item 9: a cleanup only an exit on this row runs, `let …
                // else { return; }`'s: its scope end is that exit's, said so.)
                if let Some([exit]) = self.body.exits.get(&b.row).map(Vec::as_slice) {
                    let cond = exit.condition(*self.source_to_panel.get(&b.row).unwrap_or(&b.row));
                    for line in &mut lines[scope_lines_from..] {
                        if !line.starts_with("If ") && !line.starts_with("On ") { *line = format!("{cond}, {}", lower_first(line)); }
                    }
                }
            }
        }
        // Render any `Note` annotations recorded for this place on `b.row`
        // (`TiedParamNote`, `ReslicedInPlace`, `DeadElseNote`, `DeadLoanNote`,
        // `ChainFail*`, `LoopMaybeInit`, `LoopExitKept`).
        // (geoM: a `break`'s jump mark and a merge join state their own
        // path and merged state; the row's notes stay on the row's other marks.)
        let own_account = b.structure == "break_jump" || b.merge;
        for ann in self.annotations(b.row, AnnKind::Note).into_iter().filter(|_| !own_account) {
            for ing in &ann.ingredients {
                if let Ingredient::NoteEvent(ev) = ing {
                    if let Some(text) = note_annotation_text(ev, self.rap) {
                        if !lines.contains(&text) {
                            lines.push(text);
                        }
                    }
                }
            }
        }
        let parts = self.part_moved_out(b);
        if !parts.is_empty() { events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" }); }
        // (COPY.R1/R3: a Copy field the same statement copies out, `..user1`'s
        // `user1.active`: copied, not moved; the place keeps it.)
        if !parts.is_empty() {
            let at = b.at.map(|at| format!("{at:?}"));
            for r in self.body.model.arrow_records.iter().filter(|r| at.is_some() && r.at == at) {
                let Arrow::Copy { from, to, .. } = &r.arrow else { continue };
                if !from.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.')) { continue; }
                let Some(to) = destination(to) else { continue };
                let line = format!("{}'s value is copied into {}; {n} still holds it", styled_name_html(from), styled_name_html(&to));
                if !lines.contains(&line) { lines.push(line); }
            }
        }
        for (part, to) in parts {
            // (On a leaving arm's exit path its clause is conditioned below,
            // as a whole move's is.)
            let part = part.map(|p| format!("Part of {n}'s {res} ({})", styled_name_html(&p)))
                .unwrap_or_else(|| format!("Part of {n}'s {res}"));
            let line = match to {
                Some(to) => format!("{part} is moved {to}"),
                None => format!("{part} is moved out"),
            };
            lines.push(self.with_move_condition(b, name, line));
        }
        // An aggregate's fields receive their call results at its MIR store,
        // even when the calls appear on other rows of a multiline literal.
        // Anchor to that exact assignment; never search adjacent source rows.
        // (A macro's result has no arrow (`let v = vec![1];`, T2): its
        // bind states where the value comes from on its own row too.)
        if let Some(at) = b.at.map(|at| format!("{at:?}")) {
            for r in &self.body.model.arrow_records {
                let macro_result = r.from_call.as_deref().is_some_and(|c| c.ends_with('!'));
                if r.result_store.as_ref() != Some(&at) || arrow_row(&r.arrow) == b.row && !macro_result { continue; }
                let Arrow::Move { to, .. } = &r.arrow else { continue };
                if to != name || r.from_protocol.is_some() || r.staged_branch_result { continue; }
                // (One receipt clause per transfer: tr1's transport states
                // this one on this column's mark, with its path. A staged
                // transport, with no column, is the call row's note, and
                // this mark the store's.)
                if self.body.model.transfers.iter().any(|t| t.how == "receipt" && !t.column.is_empty() && t.producer.is_some() && t.producer == r.at
                    && t.proof.final_at == r.result_store && self.place.locals.contains(&t.local)) { continue; }
                if let Some(call) = &r.from_call {
                    // (S2: stored before the binding's `let` finishes, the
                    // result is the initializer's value, not yet the binding's,
                    // as the transport's own `staged` says.)
                    let receiver = if r.staged_binding.is_some() { format!("the value being prepared for {n}") } else { n.clone() };
                    let call = r.producer_at().and_then(|at| self.body.model.written_calls.get(at)).unwrap_or(call);
                    lines.push(format!("{receiver} receives {}", crate::facts::draw_model::result_words(call, &|n: &str| styled_name_html(n))));
                }
            }
            for receipt in &self.body.model.payload_borrows {
                if receipt.at == at && &receipt.column == name
                    && self.body.model.payload_borrows.iter().filter(|r| r.column == receipt.column).all(|r| r.label == receipt.label)
                {
                    let kind = if receipt.mutable { "mutably" } else { "immutably" };
                    lines.push(format!("{n} {kind} borrows {}", styled_name_html(&receipt.label)));
                }
            }
        }
        if b.selection == Selection::Unexplained && b.effects.is_empty() {
            // (A part's access changes with the place that contains it: say
            // which, and what happens to it on this line. The unexplained
            // clause alone gives no reason; it stays for a mark with nothing
            // else to say. A reason given tags the mark as what it states:
            // the part's move or scope end, the temporary's scope end.)
            let parent = name.rfind('.').map(|i| &name[..i])
                .and_then(|parent| self.body.model.places.get(parent).map(|place| (parent, place)))
                .and_then(|(parent, place)| place.boundaries.iter().find(|pb| pb.row == b.row && pb.leg == b.leg
                    && (pb.effects.contains(&Fx::Move) || pb.effects.contains(&Fx::Drop))).map(|pb| (parent, pb.effects.contains(&Fx::Move))));
            match parent {
                Some((parent, true)) => {
                    events.push("move");
                    lines.push(format!("{n} is part of {}, which is moved on this line, so {n} is moved with it", styled_name_html(parent)));
                }
                Some((parent, false)) => {
                    events.push("owner_go_out_of_scope");
                    lines.push(format!("{n} is part of {}, which is dropped on this line, so {n} is dropped with it", styled_name_html(parent)));
                }
                // (A temporary's storage ends with its scope, and a
                // value that needs a drop has a drop fact of its own: this
                // one has nothing left in it to drop.)
                // (mf7: a ManuallyDrop whose taken contents are written
                // again, by a store the facts' contents analysis follows
                // through a raw pointer, `ptr::write`.)
                None if before_cell.is_some_and(|c| c.manually_taken.is_some()) && after_cell.is_some_and(|c| c.manually_taken.is_none() && c.init == Init::Own) => {
                    events.push("acquire");
                    let inner = before_cell.and_then(|c| c.manually_taken.as_ref()).map(|t| styled_name_html(&t.inner)).unwrap_or_default();
                    lines.push(format!("New contents are written into {n}'s ManuallyDrop wrapper here, so it holds a usable {inner} again"));
                }
                None => match self.place.locals.iter().find_map(|l| self.body.temp_sources.get(l)).filter(|_| b.structure == "cleanup") {
                    // (geoR, geoF1: a true scope end, tagged as one.)
                    Some(what) => {
                        events.push("owner_go_out_of_scope");
                        lines.push(format!("The temporary created by {} goes out of scope here; nothing is left in it to drop", with_code_spans(&format!("`{what}`"))));
                    }
                    None => {
                        events.push("unexplained");
                        lines.push(format!("{n}'s access changes here"));
                    }
                },
            }
        }
        // (geoB: a two-phase reservation the row's `?` can abandon before
        // the call starts. On a place the `?` doesn't divide, that reserved
        // stretch has no stroke of its own (it was the early-return path's),
        // so the lend's mark states it.)
        if events.contains(&"mutable_lend") && self.body.exits.get(&b.row).is_some_and(|e| e.contains(&Exit::Try)) {
            if let Some(info) = b.loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)).find(|info| info.two_phase) {
                let line = hm::state_reserved(name, info.to_call.as_deref());
                if !lines.contains(&line) { lines.push(line); }
            }
        }
        if let Some(cond) = &exit_cond {
            if let Some(at) = b.at { self.exit_conditions.borrow_mut().insert(at, cond.clone()); }
            // (A line that states its end's path isn't qualified again,
            // except by a loop's or block's `break` or `continue`: which
            // way the loop or block ends is more than the arm's path.)
            let loop_exit = matches!(self.body.exits.get(&b.row).map(Vec::as_slice), Some([Exit::BreakLoop | Exit::BreakBlock | Exit::Continue]));
            for (i, line) in lines.iter_mut().enumerate() {
                if !loop_exit && path_placed.contains(&i) { continue; }
                let lower = line.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    .then(|| line[..1].to_ascii_lowercase() + &line[1..]);
                *line = format!("{cond}, {}", lower.unwrap_or_else(|| line.clone()));
            }
        }
        // TEMP: an exit's own destructor run of a temporary (the drop
        // elaboration puts on that exit's edge, `Occurrence::exit`), stated
        // where the path leaves.
        let mut temporary_exit = false;
        if let Some(t) = self.temporary().filter(|_| b.structure == "fn_exit") {
            // (Every exit this row's dot on the leg stands for.)
            let exits: BTreeSet<rustc_middle::mir::Location> = self.place.boundaries.iter()
                .filter(|o| o.structure == "fn_exit" && o.row == b.row && o.leg == b.leg)
                .filter_map(|o| segment_location(o.point)).collect();
            for d in self.body.model.drop_records.iter().filter(|d| d.temporary && d.route != crate::facts::schema::DropRoute::Unwind
                && d.how != "nothing_to_drop" && d.place.local.index() == t.local && d.id.occurrence.exit.is_some_and(|e| exits.contains(&e))) {
                let text = self.temporary_drop_text(t, d, false);
                self.stated_effects.borrow_mut().push(d.id.clone());
                if !lines.contains(&text) { lines.push(text); }
                if !temporary_exit {
                    events.push(if early_exit || continues_on_drawing { "exit_path_drop" } else { "owner_go_out_of_scope" });
                }
                temporary_exit = true;
                draw_drop |= d.how == "drops";
            }
        }
        // Each exit has its own elaborated drop input. In particular, a
        // None edge has no payload, and two `?` operators on one row can
        // leave different resources to destroy. Do not use the merged
        // before-row permission to claim an unconditional destructor.
        if !exit_ends.is_empty() && !temporary_exit && (b.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead))
            || b.structure == "fn_exit") {
            for end in &exit_ends {
                let moved = end.moved.then(|| self.body.drops.moved_site(drop_local, name,
                    end.effect_locations.iter().next().copied().or(b.at), self.source_to_panel)).flatten();
                let needs_drop = self.value_type(name, self.column_key().local).is_some_and(|t| t.needs_drop);
                let (text, drops) = exit_scope_title(self.rap, &self.drop_note_for(local), end, needs_drop, generic_drop, moved);
                self.stated_ends.borrow_mut().push((*end).clone());
                let cond = match self.body.exits.get(&end.row).map(Vec::as_slice) {
                    Some([Exit::Try]) => match end.site.and_then(|site| self.body.exit_positions.get(&site)) {
                        Some((row, col)) => format!("On the early-return path through the `?` expression at L{row}:C{col}"),
                        None => "On an early-return path through `?` here".to_owned(),
                    },
                    Some([exit]) => self.body.exit_words_at(end.site.and_then(|s| self.body.exit_positions.get(&s).copied()), end.row)
                        .unwrap_or_else(|| exit.condition(end.row)),
                    _ => "On this exit path".to_owned(),
                };
                // (cx-rv3-lfC N8: the place's ends at one exit reached by
                // different arms of a boolean test, `break if d { a } else
                // { b }`, drop different things: each says which outcome.)
                let split = self.body.tests_split(self.place.locals.iter().flat_map(|&local| self.body.scope_ends.for_place(local, name))
                    .filter(|e| e.row == end.row && e.site == end.site));
                let cond = self.body.with_exit_test(cond, end, split);
                let text = format!("{cond}, {text}");
                if (self.rap.is_ref() || !needs_drop) && matches!(self.body.exits.get(&end.row).map(Vec::as_slice), Some([Exit::Return])) {
                    self.bare_exits.borrow_mut().push((text.clone(), cond.clone()));
                }
                if !lines.contains(&text) { lines.push(text); }
                events.push(if !early_exit && !continues_on_drawing {
                    if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" }
                } else if drops { "exit_path_drop" } else { "exit_path_scope_end" });
                // A shared cleanup can also anchor a later model row.
                // Its repeated explanation is not another destruction:
                // keep the triangle on the source exit's own mark.
                draw_drop |= end.row == b.row && drops && end.definitely_initialized && !end.payload_moved && !moved_here;
            }
        }
        // A call that never returns (`panic!`, `process::exit`): its cleanup
        // edge is the only way on, so its drops aren't an optional unwind.
        // A panic unwinds through them; another such call reaches them only
        // if it panics. (The drop's own record, by the call's location.)
        if let Some(((call, panics, checked), at)) = b.at.and_then(|at| self.body.diverging.get(&at).zip(Some(at))) {
            let mut stated = false;
            // (D41: a call that only may panic, `stop()`, reaches them as an
            // unwind note, off unless `RV_UNWIND_NOTES=1`; without it, only
            // that the code after the call never runs. D41.1: so does a
            // panic decided inside its macro invocation, `assert!`'s.)
            let drops = self.cleanup_drops_at(at);
            if !*panics && !unwind_notes() && !drops.is_empty() {
                let text = format!("{} doesn't return here, so the code after it never runs. If it never ends or ends the program, nothing is dropped", styled_name_html(call));
                if !lines.contains(&text) { lines.push(text); }
            }
            let written = *panics && *checked != Some("panics");
            for d in drops.into_iter().filter(|_| written || unwind_notes()) {
                let (clause, whole) = self.cleanup_drop_clause(d);
                let clause = format!("{clause} here");
                let text = if *panics && checked.is_none() {
                    panic_unwinds(self.body, Some(self.rap.name().as_str()).filter(|_| b.leg.is_empty()), b.row, &format!("{n} goes out of scope here; {clause}"))
                } else if let (true, Some(verb)) = (*panics, checked) {
                    // (A panic decided on its row, `assert!`: the row also goes on.)
                    format!("If {} {verb}, then as the panic unwinds, {n} goes out of scope here; {clause}", styled_name_html(call))
                } else {
                    format!("{} doesn't return here. If it panics, {n} goes out of scope here as the panic unwinds; {clause}. If it never ends or ends the program, nothing is dropped",
                        styled_name_html(call))
                };
                if !lines.contains(&text) { lines.push(text); }
                self.stated_effects.borrow_mut().push(d.id.clone());
                self.stated_cleanup.borrow_mut().insert(effect_token(&d.id));
                draw_drop |= *panics && checked.is_none() && whole && !continues_on_drawing;
                stated = true;
            }
            if stated && !events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_drop")) {
                events.push(if continues_on_drawing { "exit_path_drop" } else { "owner_go_out_of_scope" });
            }
        }
        if exit_ends.is_empty() && !temporary_exit && self.body.exits.get(&b.row).is_some_and(|exits|
            exits.as_slice() == [Exit::Return])
            && (b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead)))
            && before.is_some_and(|p| p.init != "unassigned")
        {
            let cond = Exit::Return.condition(b.row);
            let text = format!("{cond}, {n} goes out of scope here");
            if self.rap.is_ref() || !self.value_type(name, self.column_key().local).is_some_and(|t| t.needs_drop) {
                self.bare_exits.borrow_mut().push((text.clone(), cond.clone()));
            }
            lines.push(text);
            events.push(if early_exit || continues_on_drawing { "exit_path_scope_end" }
                else if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
        }
        // D13/T2: a closure call's result, where it has no bind of its own
        // (returned, or passed to another call), is stated on the written
        // call's mark: the dot of the closure called.
        for r in &self.body.model.arrow_records {
            if r.callable.as_deref() != Some(name.as_str())
                || !r.callable_local.is_some_and(|local| self.place.locals.contains(&local))
                || !b.at.is_some_and(|at| r.at.as_deref() == Some(format!("{at:?}").as_str())) { continue; }
            let how = if r.transfer_kind() == TransferKind::Copy { "copied" } else { "moved" };
            // (D17: the call as written, `f` of `f(x)`.)
            let value = match r.at.as_ref().and_then(|at| self.body.model.written_calls.get(at)) {
                Some(call) => crate::facts::draw_model::result_words(call, &|n: &str| styled_name_html(n)),
                None => format!("the value {n}() returns"),
            };
            let text = match &r.arrow {
                Arrow::Return { .. } => format!("The caller receives {value}"),
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to.ends_with("()") =>
                    format!("{} is {how} to {}", upper_first(&value), styled_name_html(to.trim_end_matches("()"))),
                _ => continue,
            };
            if !lines.contains(&text) { lines.push(text); }
        }
        // An unused reference still has a model liveness boundary (D9).
        // There is no read occurrence to name; state only that no use follows,
        // without claiming that the caller's loan ends.
        // BORROW (lender dot): a change of what the place has lent with no
        // fact effect on the place itself (a loan of `self.items` through
        // `self` that the `for` loop's iterator holds): say which loan
        // begins or ends, from the cells on each side and the loans' facts.
        // (The iterator is used on every pass, so its loan lasts until the
        // loop ends.)
        if events.is_empty() && b.changed {
            if let (Some(bc), Some(ac)) = (before_cell, after_cell) {
                // (Only a loan of this column or of a part of it, `self.items`
                // or `*self` for `self`: a loan of the place containing a
                // member column is its parent's to state.)
                let within = |l: &str| l == name.as_str() || l.strip_prefix('*') == Some(name.as_str())
                    || l.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with(['.', '[']));
                let label = |loan: usize| self.table.loan(self.body.function, loan)
                    .map(|i| i.reference_label.clone().unwrap_or_else(|| i.lender.clone()))
                    .filter(|l| !l.is_empty() && shown(l).is_some() && within(l));
                // (Only the `for` loop's hidden iterator's loans: a loan some
                // written holder takes has that holder's own effects to say
                // who borrows and why it ends.)
                // (A loan the iterator releases on its loop's `None` edge,
                // not one a call such as `collect` ends on the loop's head
                // row before the loop runs.)
                let loop_long = self.table.loop_long_loans(self.body.function);
                let by = |l: &crate::facts::schema::Lent| (l.iterator.is_some() && loop_long.contains(&l.loan)).then(|| hm::LOOP_ITERATOR_HOLDER.to_owned());
                // (A loan another boundary of the row states, by its own
                // effect, isn't stated twice.)
                let stated: BTreeSet<usize> = self.place.boundaries.iter().filter(|o| o.row == b.row && !o.effects.is_empty())
                    .flat_map(|o| o.loans.iter().copied()).collect();
                let pointee_copy = self.rap.points_to_copy();
                for l in ac.lent.iter().filter(|l| !bc.lent.iter().any(|o| o.loan == l.loan) && l.kind != "reserved" && !stated.contains(&l.loan)) {
                    let (Some(place), Some(_)) = (label(l.loan), by(l)) else { continue };
                    let mutable = matches!(l.kind, "mut" | "unique");
                    events.push(if mutable { "mutable_lend" } else { "static_lend" });
                    // (A loan a closure captures, the closure being passed to a
                    // call whose result is the iterator, `map(|x| x + self.n)`.)
                    let via = self.table.loan(self.body.function, l.loan).and_then(|i| i.to_call.as_deref()?.strip_prefix("closure ").map(str::to_owned));
                    lines.push(if let Some(call) = via {
                        let p = styled_name_html(&place);
                        let by = format!("the closure passed to {}, which {} holds,", styled_name_html(&call), hm::LOOP_ITERATOR_HOLDER);
                        if mutable { format!("{p} is mutably borrowed by {by} until the loop ends; {p} can't be used until then") }
                        else { format!("{p} is immutably borrowed by {by} until the loop ends") }
                    } else if place == *name { hm::event_dot_lend_to_loop_iterator(name, mutable, self.rap.holds_value()) }
                        else if place.starts_with('*') { hm::event_dot_lend_through_ref_to_loop_iterator(name, mutable, self.rap.is_mutref(), pointee_copy) }
                        else { hm::event_dot_lend_field_through_ref_to_loop_iterator(&place, mutable, !self.rap.is_ref() || self.rap.is_mutref()) });
                }
                for l in bc.lent.iter().filter(|l| !ac.lent.iter().any(|o| o.loan == l.loan) && l.kind != "reserved" && !stated.contains(&l.loan)) {
                    let (Some(place), Some(by)) = (label(l.loan), by(l)) else { continue };
                    events.push(if matches!(l.kind, "mut" | "unique") { "mutable_reacquire" } else { "static_reacquire" });
                    lines.push(if place.starts_with('*') { hm::event_dot_loop_iterator_reacquire_through_ref(name, pointee_copy) }
                        else { format!("{by} no longer borrows {}", styled_name_html(&place)) });
                }
            }
        }
        if events.is_empty() && b.effects.is_empty() && b.last_uses.is_empty()
            && b.attachment == Some(crate::facts::draw_model::Attachment::LivenessEnd)
            && self.rap.is_ref() && !continues_on_drawing
        {
            events.push("ref_last_use");
            lines.push(format!("The reference {n} holds is not used after this point"));
        }
        // (Task A: a scope-end clause's records, for its mark's identity.)
        if events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_scope_end" | "exit_path_drop" | "exit_path_move")) {
            let mut ends = self.identity_ends.borrow_mut();
            for &local in &self.place.locals {
                for end in self.body.scope_ends.for_place(local, name).iter().filter(|end| scope_end_binds(self.body, self.place, b, end)) {
                    ends.push((local, end.clone()));
                }
            }
        }
        // (REASSIGN.R2, mf7: a reassignment of a place whose old value was
        // moved out earlier, by the drop the store's row runs at the
        // reassignment (the facts' `nothing_to_drop`): nothing is dropped.
        // Said on the acquiring mark; a first assignment of a `let x;` has
        // no old value.)
        if events.contains(&"acquire") && !self.rap.is_ref() && !self.rap.holds_value()
            && before_cell.is_some_and(|c| c.init == Init::Moved)
            && self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && !o.drops.is_empty()
                && o.drops.iter().all(|d| d.at_reassign && d.how == "nothing_to_drop"))
            && !lines.iter().any(|l| l.contains("nothing is dropped") || l.contains("Nothing is dropped"))
        {
            let text = format!("{n} acquires ownership of a new resource. Its previous value was moved out earlier, so nothing is dropped");
            // (In place of the plain acquisition, which it says too.)
            match lines.iter().position(|l| *l == hm::event_dot_acquire(name)) {
                Some(i) => lines[i] = text,
                None => lines.push(text),
            }
        }
        // (The store's acquisition and its drop clause, in place of the
        // plain acquisition where there is one.)
        if let Some(i) = reassign_clause {
            match lines.iter().position(|l| *l == hm::event_dot_acquire(name)) {
                Some(j) => lines[j] = format!("{n} acquires ownership of a new resource"),
                None => lines[i] = format!("{n} acquires ownership of a new resource. {}", lines[i]),
            }
        }
        // (REASSIGN.R2: `o = None` stores a value with no payload; it isn't
        // a new resource, as the default says it.)
        if self.table.assigned_none(self.body.function, name, b.row) {
            lines = lines.into_iter().map(|line| hm::reassign_to_none(name, line)).collect();
        }
        // D31 (b): a binding of a loop body goes out of scope at the end of
        // every pass (its storage ends with nothing after it in the pass but other
        // scope ends: `Routes::pass_locals`), so its ordinary scope-end
        // sentence says so.
        if events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope"))
            && b.structure != "loop_end" && b.structure != "fn_exit"
            && b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead | Fx::Drop))
            && self.place.locals.iter().any(|l| self.body.model.pass_locals.contains(l))
        {
            let head = format!("{n} goes out of scope");
            // (D33: a pass that skips its declaration, past a `continue` or
            // `break` guard, never creates it.)
            let pass = if self.place.locals.iter().any(|l| self.body.model.pass_locals_partial.contains(l)) { "each pass that gets this far" } else { "each pass" };
            // (D31: with nothing else said, what the pass's end drops:
            // nothing, for a reference or a value with no drop glue.)
            let nothing = self.rap.is_ref() || self.rap.drops_nothing();
            if let Some(line) = lines.iter_mut().find(|l| l.strip_prefix(head.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))) {
                let rest = &line[head.len()..];
                let rest = if rest.is_empty() && nothing { "; nothing is dropped" } else { rest };
                *line = format!("{n} goes out of scope at the end of {pass}{rest}");
            }
        }
        // (bk1 W6: the move that takes the last field out of a struct or
        // tuple says what its line no longer shows: it is partially moved,
        // and nothing in it is usable or left to drop.)
        // (The cell is the stroke's that would start here: the one W6
        // drops in `place_marks`.)
        // (intN: with mf7's content boundaries, `let (a, b) = pair;` moves
        // one part per boundary on the row; the sentence states the row's
        // outcome, so it follows the last of them, after every part's own
        // move clause: no later boundary of the row and leg moves a part of
        // this place at its MIR location.)
        let later_part_move = self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.rank > b.rank
            && o.at.is_some_and(|at| self.body.model.effect_ids.iter().any(|(e, _)| e.occurrence.at == at && e.role == Fx::Move
                && matches!(&e.slot, crate::facts::draw_model::EffectSlot::Place(p) if self.place.locals.contains(&p.local)))));
        if matches!(self.rap, ResourceAccessPoint::Struct(s) if !s.is_box) && events.contains(&"move") && !later_part_move {
            let lane_of_cell = |leg: &str, row: usize| crate::facts::draw_model::lane_of(&self.place.plan.branches, leg, row, true);
            let all_moved = self.place.plan.lanes.values().flat_map(|l| &l.spans)
                .filter(|sp| !sp.jump && sp.from == b.row && sp.state.init == "partly")
                .find_map(|sp| stroke_cell(self.body, self.table, self.place, self.rap, &sp.leg, sp.from, &sp.state, &lane_of_cell, Some(&sp.leg), false, false)
                    .filter(|obs| obs.cell.ok().is_some_and(|c| c.init == crate::facts::table::Init::Partly)
                        && titles::trunk_ends_at_fields(self.table, self.body.function, name, &|n| obs.related(n))));
            if let Some(cell) = all_moved.and_then(|obs| obs.cell.ok()) {
                let moved = cell.parts.as_ref().map(|p| p.moved.clone()).unwrap_or_default();
                if !moved.is_empty() { lines.push(hm::state_fields_all_moved(name, &moved)); }
            }
        }
        let keys = (0..lines.len()).map(|i| checkpoints.iter().rev().find(|(start, _)| *start <= i).and_then(|(_, key)| *key)).collect();
        (events, lines, draw_drop, keys)
    }
}

/// A store into a part of `name` (`part` as the model writes it: `grid[_][_]`,
/// `*p`, `b.f`): that part gets the new value, the rest is unchanged.
/// INIT.R2: "p acquires ownership of a new Point value holding s (moved
/// in) and a copy of n": what was built (its constructor as written) and
/// from what, each operand moved, copied, returned by a call, a constant or
/// a reference. More than three operands: the first two, then a count.
fn construction_title(name: &str, resource: bool, c: &crate::facts::draw_model::transfers::Construction) -> String {
    let n = styled_name_html(name);
    let what = construction_value(resource, c);
    if resource { format!("{n} acquires ownership of {what}") } else { format!("{n} is bound to {what}") }
}

/// What `construction_title` says the binding gets: "a new Point value
/// holding …", or "the value inside a new One value: …".
fn construction_value(resource: bool, c: &crate::facts::draw_model::transfers::Construction) -> String {
    use crate::facts::draw_model::transfers::Built;
    let new = match &c.built {
        Built::Tuple => "a new tuple".to_owned(),
        Built::Array => "a new array".to_owned(),
        Built::Named(ctor) => format!("a new {} value", styled_name_html(ctor)),
    };
    // (A whole dereference reads as written, `*r`, not `(*r)`; `(*r).x`
    // keeps its parentheses.)
    let written = |label: &str| {
        let mut out = label.to_owned();
        let mut from = 0;
        while let Some(start) = out[from..].find("(*").map(|i| from + i) {
            from = start + 2;
            let Some(len) = out[from..].find(')') else { break };
            let inner = out[from..from + len].to_owned();
            if inner.is_empty() || !inner.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
                || out[from + len + 1..].starts_with(['.', '[']) { continue; }
            out.replace_range(start..from + len + 1, &format!("*{inner}"));
        }
        styled_name_html(&out)
    };
    let list = construction_list(&c.parts, &written, true, &c.fields);
    // (A pattern's binding gets one operand of the new value.)
    match (c.inside, list) {
        (true, list) => format!("the {} inside {new}{}", if resource { "resource" } else { "value" }, list.map(|l| format!(": {l}")).unwrap_or_default()),
        (false, Some(list)) => format!("{new} holding {list}"),
        (false, None) => new,
    }
}

/// INIT.R2 / D21: a construction's operands as a list ("v (moved in), a
/// copy of x and 2 more values"): more than three, the first two and a
/// count. A nested aggregate names one inner level, "a P value (which
/// holds 6)"; below that its operands are counted, "(which holds 2
/// values)". `None`: nothing nameable.
fn construction_list(parts: &[crate::facts::draw_model::transfers::Part], written: &dyn Fn(&str) -> String, outer: bool, fields: &[Option<String>]) -> Option<String> {
    use crate::facts::draw_model::transfers::{Built, Part};
    let noun = |built: &Built| match built {
        Built::Named(ctor) => format!("{} {} value", crate::facts::draw_model::transfers::article(ctor), styled_name_html(ctor)),
        Built::Tuple => "a tuple".to_owned(),
        Built::Array => "an array".to_owned(),
    };
    let values = |n: usize| format!("{n} value{}", if n == 1 { "" } else { "s" });
    let named: Vec<String> = parts.iter().filter_map(|part| Some(match part {
        Part::Moved(place) => format!("{} (moved in)", written(place)),
        Part::Copied(place) => format!("a copy of {}", written(place)),
        // (D17: a callee as written, "returned by make"; a call described
        // in words, "the inline closure call", says what it returns.)
        Part::Returned { callee, resource } if callee.contains(' ') =>
            format!("the {} {} returns", if *resource { "resource" } else { "value" }, styled_name_html(callee)),
        Part::Returned { callee, resource } => crate::facts::draw_model::result_noun_words(
            if *resource { "the resource" } else { "the value" }, callee, &|n: &str| styled_name_html(n)),
        Part::Constant(text) => styled_name_html(text),
        Part::Empty(built) => match built {
            Built::Named(_) => noun(built),
            // (A nested tuple with no operands is the unit value `()`.)
            Built::Tuple => "the unit value ()".to_owned(),
            Built::Array => "an empty array".to_owned(),
        },
        Part::Nested { built, parts } => {
            // (One inner level is named; deeper ones, or operands we can't
            // name, are counted.)
            let deeper = parts.iter().any(|p| matches!(p, Part::Nested { .. }) || !p.named());
            let inner = if outer && !deeper { construction_list(parts, written, false, &[]) } else { None };
            format!("{} (which holds {})", noun(built), inner.unwrap_or_else(|| values(parts.iter().map(Part::leaves).sum())))
        }
        Part::Other(label) => written(label),
        Part::Unknown => return None,
    })).collect();
    // (lfE: two operands said alike, "the resource returned by
    // `String::from`" twice, are told apart by the field each goes into.)
    let alike = named.iter().enumerate().any(|(i, a)| named[i + 1..].contains(a));
    let named: Vec<String> = if alike && fields.len() == parts.len() && !parts.iter().any(|p| matches!(p, Part::Unknown)) {
        named.into_iter().zip(fields).map(|(text, field)| match field {
            Some(f) if f.chars().all(|c| c.is_alphanumeric() || c == '_') && !f.chars().all(|c| c.is_ascii_digit()) => format!("{text} for field {}", styled_name_html(f)),
            _ => text,
        }).collect()
    } else { named };
    let total = parts.len();
    let mut items: Vec<String> = if total > 3 { named.into_iter().take(2).collect() } else { named };
    // (Nothing nameable: say what was built, not a bare count.)
    let more = if items.is_empty() { 0 } else { total - items.len() };
    if more > 0 { items.push(format!("{more} more {}", if more == 1 { "value" } else { "values" })); }
    match items.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        [init @ .., last] => Some(format!("{} and {last}", init.join(", "))),
    }
}

fn part_assigned_title(name: &str, part: &str) -> String {
    let n = styled_name_html(name);
    if part.starts_with('*') && !part[1..].contains(['[', '.', '(']) {
        format!("The value {n} points to is assigned a new value; {n} itself still points to the same place")
    } else if part.contains("[_]") {
        format!("An element of {n} is assigned a new value; the rest of {n} is unchanged")
    } else {
        format!("{} is assigned a new value; the rest of {n} is unchanged", styled_name_html(part))
    }
}

/// Describe the value on this cleanup edge, after drop elaboration.
/// `needs_drop`: the place's MIR type has drop glue (the noun is the
/// typed rap's resource proof). `generic`: the place's type has a type
/// parameter, so whether a destructor runs depends on the concrete type.
/// `moved`: where the value was moved to, when that is known
/// (`DropFacts::moved_site`).
fn exit_scope_title(rap: &ResourceAccessPoint, note: &str, end: &crate::facts::ScopeEnd, needs_drop: bool, generic: bool, moved: Option<String>) -> (String, bool) {
    use crate::facts::ScopeDrop;
    let n = styled_name_html(rap.name());
    let scope = format!("{n} goes out of scope here");
    if rap.is_ref() || !needs_drop {
        return (scope, false);
    }
    if end.fieldless_on_exit {
        return (format!("{scope}; no payload remains to drop (the selected variant has no fields)"), false);
    }
    if end.empty_after_refinement {
        return (format!("{scope}; no initialized resource remains to drop on this path"), false);
    }
    if matches!(end.effect, ScopeDrop::Remaining | ScopeDrop::Empty) {
        if let Some(partial) = &end.partial {
            let mut text = crate::svg_generator::hover_messages::event_dot_partial_scope_drop(
                rap.name(), partial, false, end.box_contents_need_drop.is_some().then_some(end.box_has_allocation));
            if end.effect == ScopeDrop::Empty && end.has_value {
                // (One scope end: the exit's clause, then what the drop finds,
                // without saying again that the place goes out of scope, which
                // would read as a second, unconditioned scope end.)
                let rest = text.strip_prefix(&format!("{n} goes out of scope. ")).map(str::to_owned).unwrap_or(text);
                text = format!("{scope}; no payload remains to drop. {rest}");
            }
            return (text, end.effect.runs());
        }
    }
    if generic && end.effect.runs() {
        let held = match end.effect {
            ScopeDrop::Remaining => format!("any initialized part remaining in {n}"),
            _ => format!("any value still held by {n}"),
        };
        let flag = if end.flag { " (a runtime drop flag decides)" } else { "" };
        return (format!("{scope}; {held} is dropped here if its concrete type needs drop{flag}"), true);
    }
    // (A Box whose contents left earlier, `return *b;`: the Box itself
    // wasn't moved; only its allocation is freed, F024. Never the drop
    // note's "(including the String it holds)": that String was moved.)
    if end.payload_moved && end.effect.runs() && end.box_contents_need_drop.is_some() {
        let hedge = crate::svg_generator::hover_messages::box_allocation_hedge(end.box_has_allocation);
        return (format!("{scope}. Its contents were moved out earlier, so the Box doesn't drop them; only its heap allocation{hedge} is freed"), true);
    }
    let (holds, rest) = crate::svg_generator::hover_messages::split_drop_note(note);
    let res = noun(rap);
    let detail = match end.effect {
        ScopeDrop::Whole if end.may_have_empty_variant => format!("{scope}; any {res}{holds} in its active variant is dropped here{rest}"),
        ScopeDrop::Whole => format!("{scope}; {n}'s {res}{holds} is dropped here{rest}"),
        ScopeDrop::Conditional => format!("{scope}; {n}'s {res}{holds} is dropped here if it is initialized (a runtime drop flag decides){rest}"),
        // (Only what is left: the drop note's "(including …)" names the
        // whole value, and part of it is gone.)
        ScopeDrop::Remaining => format!("{scope}; the initialized parts remaining in {n} are dropped here{rest}"),
        ScopeDrop::ByPath => format!("{scope}; any {res}{holds} still held by {n} is dropped here{rest}"),
        ScopeDrop::Empty if end.unassigned => format!("{scope}; no {res} is dropped because it has no initialized value"),
        ScopeDrop::Empty if end.moved => match moved {
            Some(reason) => format!("{scope}; no {res} is dropped{reason}"),
            None => format!("{scope}; no {res} is dropped because its value was moved out"),
        },
        ScopeDrop::Empty => format!("{scope}; no payload remains to drop"),
        ScopeDrop::Storage | ScopeDrop::ExitStorage => scope,
    };
    (detail, end.effect.runs())
}

fn arrow_row(arrow: &Arrow) -> usize {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. } | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row,
    }
}

/// Each column's room left and right of its line, in branch-weight
/// units (`layout::extent` of its place's lane tree), for
/// `compute_column_layout`: the tree `SiteLayout` places the lanes with,
/// so the reserved width and the drawn lanes can't drift.
pub(super) fn column_extents(vd: &VisualizationData) -> BTreeMap<u64, (i64, i64)> {
    BODIES.with(|cell| {
        let bodies = cell.borrow();
        vd.timelines.iter().filter(|(_, t)| !t.resource_access_point.is_fn()).filter_map(|(&hash, t)| {
            let start = vd.fn_source_lines.get(&hash)?;
            let body = bodies.iter().find(|b| b.function.body == start.body)?;
            let (place, _) = body.model.column_place(t.resource_access_point.name(), vd.row_layout.column_locals.get(&hash), vd.row_layout.synthetic_places.get(&hash))?;
            Some((hash, layout::extent(&lane_tree(&place.plan.branches, ""))))
        }).collect()
    })
}

/// lfF: the columns the single renderer draws nothing for because the
/// model has no place for them (a `static` the facts don't name, D40.3/D34:
/// `let g = GREETING;` states the static on g's own mark). They get no
/// layout slot and no header: a label over an empty column reads as a
/// variable that exists and does nothing.
pub(super) fn placeless_columns(vd: &VisualizationData) -> BTreeSet<u64> {
    BODIES.with(|cell| {
        let bodies = cell.borrow();
        vd.timelines.iter().filter(|(_, t)| !t.resource_access_point.is_fn()).filter_map(|(&hash, t)| {
            let start = vd.fn_source_lines.get(&hash)?;
            let body = bodies.iter().find(|b| b.function.body == start.body)?;
            body.model.column_place(t.resource_access_point.name(), vd.row_layout.column_locals.get(&hash), vd.row_layout.synthetic_places.get(&hash))
                .is_none().then_some(hash)
        }).collect()
    })
}

/// The columns of bindings that never get a value because every write of
/// them lies past a call that never returns (`never_initialized`): they
/// have no line and no mark, so no column; their rows' marks say why.
pub(super) fn hidden_columns(vd: &VisualizationData) -> BTreeSet<u64> {
    BODIES.with(|cell| {
        let bodies = cell.borrow();
        vd.timelines.iter().filter(|(_, t)| !t.resource_access_point.is_fn()).filter_map(|(&hash, t)| {
            let start = vd.fn_source_lines.get(&hash)?;
            let body = bodies.iter().find(|b| b.function.body == start.body)?;
            let name = t.resource_access_point.name();
            if !body.model.never_initialized.contains_key(name) { return None; }
            let (place, _) = body.model.column_place(name, vd.row_layout.column_locals.get(&hash), vd.row_layout.synthetic_places.get(&hash))?;
            place.observations.values().flatten().all(|o| o.state.as_ref().is_none_or(|p| !p.has_value())).then_some(hash)
        }).collect()
    })
}

/// Renders every column from its model. Returns `(lowest painted y, updated width)`.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
) -> (i64, i32) {
    BODIES.with(|cell| render_with(&cell.borrow(), output, vd, layout, registry, width))
}

fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
) -> (i64, i32) {
    // Source line -> display row (the first row showing it).
    let body_cols = BodyColumns::from_registration(vd);
    let drop_notes: BTreeMap<(String, rustc_middle::mir::Local), String> = vd.external_events.iter()
        .filter_map(|(_, e)| e.is_gos_ev())
        .filter_map(|r| Some(((r.name().clone(), r.scope_local()?), r.drop_note())))
        .collect();
    let mut display: BTreeMap<usize, usize> = BTreeMap::new();
    for (row, line) in vd.row_lines.iter().enumerate() {
        if let Some(line) = line { display.entry(*line).or_insert(row); }
    }
    let source_to_panel: BTreeMap<usize, usize> = display.iter()
        .filter_map(|(line, row)| Some((*line, rv_attrs::line_of(*row, &vd.panel_lines)?))).collect();
    let y_of = |line: usize| display.get(&line).map(|&row| (row, get_y_axis_pos(row)));
    let mut bottom = 0i64;
    // Every dot drawn, by (function line, column) and its row's y, with its
    // x and y: whether an arrow's column has a dot on its row at all.
    // (Arrows end at the dots of their exact sites, `site_dots`.)
    let mut painted = PaintedMarks::default();
    let mut col_dots: BTreeMap<(rustc_hir::def_id::DefIndex, String, i64), Vec<(i64, i64)>> = BTreeMap::new();
    let mut site_dots: SiteDots = BTreeMap::new();
    let mut col_lanes: BTreeMap<u64, BTreeSet<i64>> = BTreeMap::new();
    let mut dot_points: Vec<(i64, i64)> = Vec::new();
    let mut pending_dots: Vec<SingleDot> = Vec::new();
    // R2, R3 (lfD): marks an early exit makes redundant, left out; their
    // statements go on the exit row's marks (`ExitFold`).
    let mut exit_folds: Vec<ExitFold> = Vec::new();
    // lfF: the clauses of exit-path scope ends not drawn as dots (they would
    // float below their column's line), by body, row and column.
    let mut floating_ends: Vec<(rustc_hir::def_id::DefIndex, usize, String, Vec<String>, MarkIdentity)> = Vec::new();
    let stated_cleanup: std::cell::RefCell<BTreeSet<String>> = Default::default();
    // (N2: the regions that never run whose note a column's stroke carries.)
    let mut noted_regions: BTreeSet<(rustc_hir::def_id::DefIndex, (usize, usize))> = BTreeSet::new();
    // The column strokes drawn (centre lines), for the arrow pass's
    // clearance: slanted legs and vertical stretches.
    let mut strokes: Vec<((f64, f64), (f64, f64))> = Vec::new();
    // `fn_start_lines` are rows after the layout's inserted blank rows;
    // the models know source lines.
    let source_line = |row: usize| vd.row_lines.get(row).copied().flatten().unwrap_or(row);
    // Column x by (body, name), for arrows (the body by its compiler id:
    // two functions can start on one line).
    let mut columns: BTreeMap<(rustc_hir::def_id::DefIndex, String), (u64, f64)> = BTreeMap::new();
    for (&hash, timeline) in &vd.timelines {
        if timeline.resource_access_point.is_fn() { continue; }
        let (Some(data), Some(start)) = (layout.get(&hash), vd.fn_source_lines.get(&hash)) else { continue };
        columns.insert((start.body.index, timeline.resource_access_point.name().clone()), (hash, data.x_val as f64));
    }
    for (&hash, timeline) in &vd.timelines {
        let rap = &timeline.resource_access_point;
        if rap.is_fn() { continue; }
        let (Some(data), Some(&fn_row), Some(start)) = (layout.get(&hash), vd.fn_start_lines.get(&hash), vd.fn_source_lines.get(&hash)) else { continue };
        let fn_line = source_line(fn_row);
        let debug = std::env::var_os("RV3_SINGLE_DEBUG").is_some();
        let Some(body) = bodies.iter().find(|b| b.function.body == start.body) else {
            if debug { eprintln!("RV3_SINGLE_DEBUG no body for {} at fn line {fn_line}; bodies {:?}", rap.name(), bodies.iter().map(|b| b.fn_line).collect::<Vec<_>>()); }
            continue;
        };
        // The column's place: the one registration binds it to, by its MIR
        // locals or compiler temporary (same-name bindings are separate
        // places unless one column draws them, D10's precondition).
        let bound = body.model.column_place(rap.name(), vd.row_layout.column_locals.get(&hash), vd.row_layout.synthetic_places.get(&hash));
        if std::env::var_os("RV3_PLAN_CENSUS").is_some() {
            // (The column's binding, and what its plan leaves open.)
            let cause = match (vd.row_layout.synthetic_places.get(&hash), vd.row_layout.column_locals.get(&hash)) {
                (Some(_), _) => "a temporary the model doesn't track",
                (None, Some(_)) => "locals the facts give no column of this name",
                (None, None) => "no compiler local (a parameter or temporary label, a static the facts don't name)",
            };
            match bound {
                Some((place, binding)) => {
                    eprintln!("RV3_PLAN\tbinding\t{binding:?}\t{}", rap.name());
                    for (class, why, at) in crate::facts::draw_model::plan_gaps(place) { eprintln!("RV3_PLAN\t{class}\t{why}\t{}\t{at}", rap.name()); }
                    for (key, b) in &place.plan.branches { eprintln!("RV3_PLAN\tfork\t{}\t{}\t{key}\t{:?}-{:?}", b.why, rap.name(), b.fork, b.join); }
                }
                None => eprintln!("RV3_PLAN\tidentity\t{cause}\t{}", rap.name()),
            }
        }
        let Some((place, _)) = bound else {
            if debug { eprintln!("RV3_SINGLE_DEBUG no place {} in fn line {fn_line}; places {:?}", rap.name(), body.model.places.keys().collect::<Vec<_>>()); }
            continue;
        };
        if std::env::var("RV3_SINGLE_DUMP").is_ok_and(|n| n == "*" || n == *rap.name()) {
            eprintln!("RV3_SINGLE_DUMP {} fn {fn_line} branches {:?} loops {:?} JSON {}", rap.name(), body.branches, body.loop_heads,
                serde_json::to_string(place).unwrap_or_else(|e| format!("unserializable: {e}")));
        }
        let typed = typed_rap(rap, &vd.state_table, body, Some(place));
        let rap = &typed;
        let ctx = Ctx { body, table: &vd.state_table, rap, place, source_to_panel: &source_to_panel, stated_ends: Default::default(), exit_conditions: Default::default(), stated_effects: Default::default(), identity_ends: Default::default(), bare_exits: Default::default(), cols: &body_cols, stated_cleanup: &stated_cleanup, drop_notes: &drop_notes, part: Default::default() };
        let x0 = data.x_val as f64;
        // This place's branches and lanes: the model's plan decides which
        // branches divide it and which leg owns each row of each lane, in
        // which state (D11, `draw_model::plan_branches`, `lane_plan`); the
        // renderer doesn't rank them.
        let plan = &place.plan.branches;
        let forked: BTreeSet<&String> = plan.iter().filter(|(_, b)| b.forks).map(|(key, _)| key).collect();
        // (A place given its value in the arms, `deferred`.)
        let deferred = |key: &String| plan.get(key).is_some_and(|b| b.deferred);
        // The lane a leg's mark at a row is drawn on (`draw_model::lane_of`).
        let lane_at = |leg: &str, row: usize| lane_of(plan, leg, row, true);
        // Every lane's x and every fork, join and column end, from one
        // branch tree (the one `column_extents` reserved the width with).
        let mut anchors = SiteLayout::new(plan, x0, &|row| y_of(row).map(|(_, y)| y));
        col_lanes.entry(hash).or_default().extend(anchors.x.values().map(|x| *x as i64));
        // Dots: every boundary the selection rule draws, and the
        // structural ones, merged per (lane, row). A fork or join dot sits
        // on the lane its branch leaves, at the branch's anchor.
        let mut at: BTreeMap<(String, usize), DotEntry> = BTreeMap::new();
        let mut slot_stores: BTreeMap<(String, usize), Vec<String>> = BTreeMap::new();
        // Task C: the exit ends whose drop a boundary runs on its exit's own
        // row, by the mark it is drawn on: the exit's terminal states the
        // clause, the drop's own mark keeps the triangle (when they are one
        // mark).
        let mut exit_drops: BTreeMap<(String, usize), Vec<crate::facts::ScopeEnd>> = BTreeMap::new();
        // tr3: transfers out of parts drawn on this column.
        let parts = part_transfer_boundaries(body, place, rap.name(),
            &|n: &str| shown(n).is_some_and(|n| columns.contains_key(&(body.function.body.index, n))));
        // (RV3_CONTRACT: each dot's boundaries, for the coverage check.)
        let recording = contract::enabled();
        let mut members: BTreeMap<(String, usize), Vec<&ModelBoundary>> = BTreeMap::new();
        let body_ix = body.function.body.index.as_u32();
        // (RV3_SITE_CENSUS: a boundary the dot map doesn't paint, and why.)
        let census = site_census();
        let skipped = |b: &ModelBoundary, why: &str| if census {
            let mut id = MarkIdentity::default();
            id.boundary(&body.model, b);
            let tokens = if id.effects.is_empty() { vec![format!("structure:{}", b.structure)] } else { id.effects.clone() };
            for t in tokens {
                eprintln!("RV3_ORIGIN\t{}\t{}\t{}\t{}\t{t}\tskipped:{why}\t{}", body.model.function, rap.name(), b.row, b.leg, sites_token(body_ix, &b.sites));
            }
        };
        // (geoR: an end after a join, `after_join`, is stated after the
        // join's clause in the join's dot: the join comes first in its band.)
        // (tr3: then the parts' transfers drawn on this column, before
        // those after-join ends.)
        for (b, part) in place.boundaries.iter().filter(|b| b.after_join.is_none()).map(|b| (b, None))
            .chain(parts.iter().map(|(b, p)| (b, Some(p))))
            .chain(place.boundaries.iter().filter(|b| b.after_join.is_some()).map(|b| (b, None))) {
            *ctx.part.borrow_mut() = part.cloned();
            // (RV3_SITE_CENSUS: an effect kind the boundary states with no
            // occurrence of it, before the dot map reads the boundary.)
            if census {
                let mut id = MarkIdentity::default();
                id.boundary(&body.model, b);
                let roles: BTreeSet<&str> = id.effects.iter().filter_map(|t| t.split('@').next()).collect();
                for kind in &b.effects {
                    let name = format!("{kind:?}");
                    if !roles.contains(name.as_str()) {
                        eprintln!("RV3_KIND_WITHOUT_ORIGIN\t{}\t{}\t{}\t{}\t{name}\t{}\t{}", body.model.function, rap.name(), b.row, b.leg, b.structure, sites_token(body_ix, &b.sites));
                    }
                }
            }
            if !b.selection.is_dot() && !matches!(b.structure, "fork" | "join" | "fn_entry" | "fn_entry_field" | "fn_exit" | "cleanup" | "loop_end" | "loop_exit" | "never_returns" | "break_jump") {
                skipped(b, "selection");
                continue;
            }
            // (geoR: `painted`, the model's notion of a drawn mark: a storage
            // boundary with nothing to state draws no dot. Forks and joins
            // are placed below.)
            if !matches!(b.structure, "fork" | "join") && !crate::facts::draw_model::painted(b, plan) { skipped(b, "silent"); continue; }
            // A join no arm reaches, that leaves the place no value: every
            // arm's lane ended inside the branch (moved in each arm), and no
            // arm's edge into the join holds a value (nor is an arm with no
            // rows of its own drawn inactive up to it); nothing meets there.
            if b.structure == "join" && !b.changed && b.branch.as_ref().and_then(|key| Some((key, plan.get(key)?))).is_some_and(|(key, pb)|
                !pb.join_cell.as_ref().is_some_and(Permission::has_value) && pb.join.is_some_and(|j| pb.arms.iter().all(|a| {
                    let lane = arm_lane(pb.lane.as_deref().unwrap_or(""), key, a.index);
                    // (geoR: where the place has no value at the join and was
                    // never moved there, no cell or an unassigned one, an arm
                    // that leaves the branch, a `return`, a `break`, brings
                    // nothing to it, nor one whose own path ends the place
                    // inside the branch, at a drop or scope end on its leg.)
                    let nothing_there = pb.join_cell.as_ref().is_none_or(|c| c.init == "unassigned");
                    let ends_in_arm = place.boundaries.iter().any(|o| o.leg == lane && pb.fork.is_some_and(|f| o.row >= f) && o.row <= j
                        && o.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::TempDrop | Fx::StorageDead | Fx::ScopeEnd)));
                    nothing_there && (a.leaves_branch() || a.exit.as_ref().is_none_or(|e| !e.has_value()) && ends_in_arm) ||
                    // (An arm with no cell at its exit: the place's storage
                    // ended inside it, so it brings nothing either.)
                    // (An arm whose exit cell has no value brings none, though
                    // its lane reaches the join's row: its line ends at a drop
                    // on that row, before the paths meet.)
                    // (Both only where the place has no cell at the join at
                    // all: a join cell that holds no value is a state the
                    // join's mark states.)
                    (a.exit.as_ref().is_some_and(|e| !e.has_value()) || a.exit.is_none() && pb.join_cell.is_none())
                        && (a.exit.is_some() && pb.join_cell.is_none() && place.boundaries.iter().any(|o| o.row == j && o.leg == lane
                                && o.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::TempDrop | Fx::StorageDead | Fx::ScopeEnd)))
                            || (a.rows.is_some() || !pb.fork_cell.as_ref().is_some_and(Permission::has_value))
                                && !place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.to >= j)))
                }))) { skipped(b, "join_nothing_meets"); continue; }
            // The model can name one path with its arms in either order
            // ("65.0/58.1", "58.1/65.0"): read the boundary's path from both.
            let canon = |l: &str| { let mut c: Vec<String> = l.split('/').filter(|c| !c.is_empty()).map(str::to_owned).collect(); c.sort_unstable(); c };
            let path: Vec<&Interval<Permission>> = place.legs.iter().filter(|(l, _)| canon(l) == canon(&b.leg)).flat_map(|(_, ivs)| ivs).collect();
            let starts = path.iter().any(|iv| iv.from == b.row && has_value(&iv.state));
            // Before the row: on the boundary's path, else (an arm that
            // starts on this row) on the legs it branches from.
            let enclosing: Vec<&Interval<Permission>> = place.legs.iter()
                .filter(|(l, _)| { let c = canon(l); c.len() < canon(&b.leg).len() && c.iter().all(|x| canon(&b.leg).contains(x)) })
                .flat_map(|(_, ivs)| ivs).collect();
            // (The model's cover first: the boundary's path's span reaching
            // the row from above, `PlacePlan::cover`; the path's intervals
            // only where the cover cuts the row, an arm's region.)
            let covered = place.plan.cover.iter().filter(|c| canon(&c.leg) == canon(&b.leg) && c.from < b.row && b.row <= c.to)
                .max_by_key(|c| c.from).map(|c| &c.state);
            let before = covered.or_else(|| path.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from)
                .or_else(|| enclosing.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| (iv.from, iv.to)))
                // A place given its value on an earlier row and first
                // observed on this one (a parameter's last use on the row
                // after its signature): it enters the row in the row's
                // first observed state, before the row's effects. (Only on
                // a leg drawn as itself: an undivided arm's point is one
                // path's, not the drawn line's.)
                .or_else(|| (lane_at(&b.leg, b.row) == b.leg && place.boundaries.iter().any(|o| o.row < b.row && o.effects.contains(&Fx::Init)
                        && canon(&o.leg).iter().all(|x| canon(&b.leg).contains(x)))
                    ).then(|| path.iter().find(|iv| iv.from == b.row)).flatten())
                .map(|iv| &iv.state));
            // The place keeps a value on this leg past the row (a point
            // observed after it), not just at the row itself.
            // (A scope end or drop no stroke of its lane arrives at, after
            // the path ran on a deeper leg the boundary's leg doesn't name
            // (an arm the place isn't divided at): the place's state before
            // it is the table's cell right before the boundary's statement,
            // when that holds no value. Not at a reassignment.)
            let lane = mark_lane(plan, b);
            let arrives = place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from < b.row && sp.to >= b.row));
            let reassigns = place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Init));
            let exact_before = (!arrives && !reassigns && b.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead)))
                .then(|| b.at.or_else(|| b.point.map(|p| match p {
                    crate::facts::schema::SegmentPoint::Before(at) | crate::facts::schema::SegmentPoint::After(at) => at,
                    crate::facts::schema::SegmentPoint::Edge { from, .. } => from,
                }))).flatten()
                .and_then(|at| vd.state_table.row_plan_cell(body.function, ctx.column_key(), crate::facts::schema::SegmentPoint::Before(at)))
                .map(|o| permission_of(o.cell));
            let before = match &exact_before { Some(p) if !p.has_value() => Some(p), _ => before };
            let continues = path.iter().any(|iv| has_value(&iv.state) && iv.to > b.row);
            // A boundary on an arm the place isn't divided at, drawn on the
            // lane the branch leaves: when that arm leaves (a `break`, a
            // `return`) and the lane keeps a value past the row on another
            // leg, the arm's scope end is the leaving path's, not the
            // drawn line's.
            // (Or a boundary on the leg itself at a written exit: a loop's
            // returning arm the model counts as the leg it leaves going on,
            // `return i;` inside a `for`, whose path ends there by its route.)
            let written_exit = place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit"
                && o.route.as_ref().is_some_and(|r| r.kind.is_some()));
            let lane = mark_lane(plan, b);
            let leaves_undivided = (lane != b.leg || written_exit) && !continues
                && place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit")
                && (place.legs.iter().any(|(l, ivs)| *l != b.leg && lane_at(l, b.row) == lane
                    && ivs.iter().any(|iv| has_value(&iv.state) && iv.to > b.row))
                    // (or the plan strokes the lane on past the row for
                    // another route: a pass going round, task B2's latch)
                    || place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter()
                        .any(|sp| sp.leg != b.leg && sp.from <= b.row && sp.to > b.row && has_value(&sp.state))));
            // A new value's arrival on the row (the wording of the value a
            // reassignment gives; whether a drop is the reassignment's is
            // `Drop.at_reassign`'s, in `dot`): a value before the row and a
            // store on it, or one the place keeps past the row on this path
            // (`v = (v.1, v.0)`; the plan's cover: a leg the place's own fork
            // divides doesn't own the arms' rows).
            let reassigned = before.is_some_and(has_value) && place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init))
                || place.plan.cover.iter().filter(|c| { let (l, own) = (canon(&c.leg), canon(&b.leg));
                        l.iter().all(|x| own.contains(x)) || own.iter().all(|x| l.contains(x)) })
                    .any(|c| c.from <= b.row && c.to > b.row && has_value(&c.state));
            // Several MIR paths can share one drawn lane. A cleanup on one
            // leaving path must not terminate that lane's continuing path
            // (including a successful `?` or the next loop step): a path
            // the model draws on this lane (`lane_of`) observes a value past
            // the row. (Not the lane's carried fills: a `for` pass's rows
            // past a `break` hold no observation.)
            let continues_on_drawing = place.legs.iter().any(|(leg, ivs)| ivs.iter().any(|iv|
                iv.to > b.row && has_value(&iv.state) && lane_at(leg, iv.from) == lane));
            if b.effects.contains(&Fx::Drop) && before.is_some_and(|p| p.init == "own" && !p.partial) {
                for end in place.locals.iter().flat_map(|&local| body.scope_ends.for_place(local, rap.name())) {
                    if end.row == b.row && end.effect.runs() && runs_exit_end(body, place, b, end) {
                        exit_drops.entry((lane.clone(), b.row)).or_default().push(end.clone());
                    }
                }
            }
            ctx.stated_effects.borrow_mut().clear();
            ctx.identity_ends.borrow_mut().clear();
            ctx.stated_ends.borrow_mut().clear();
            ctx.bare_exits.borrow_mut().clear();
            let (events, mut lines, draw_drop, keys) = ctx.dot(b, starts, before, continues, continues_on_drawing,
                reassigned, leaves_undivided);
            let stated_effects = std::mem::take(&mut *ctx.stated_effects.borrow_mut());
            let identity_ends = std::mem::take(&mut *ctx.identity_ends.borrow_mut());
            let stated_ends = std::mem::take(&mut *ctx.stated_ends.borrow_mut());
            let bare_exits = std::mem::take(&mut *ctx.bare_exits.borrow_mut());
            if events.is_empty() { skipped(b, "no_clause"); continue; }
            // M0 (W1): a reference slot given a value by a store into the
            // place that contains it (`o.inner = other;` for `o.inner.r`)
            // gets its new referent from the model's value flow at this
            // boundary. Keep that fact alongside a reassignment clause.
            let mut slot_store = Vec::new();
            if rap.is_ref() && events.contains(&"acquire") {
                if let Some(targets) = reference_contents_at(place, &b.leg, b.row).flatten() {
                    let lenders = titles::reference_target_labels(targets);
                    let another = before.is_some_and(has_value);
                    if b.parent_store && lines.is_empty() { slot_store.push(format!("{} is given {} reference", styled_name_html(rap.name()), if another { "another" } else { "a" })); }
                    slot_store.push(titles::reference_lender_title(rap, &lenders));
                }
                if let Some(cell) = ctx.cell_after_at(&b.leg, b.row).and_then(|c| c.cell.ok()) {
                    let mut ids: BTreeSet<_> = cell.holds.iter().copied().collect();
                    // (Alternatives that each store the reference on this row,
                    // an or-pattern's: the cell after is one of them; each
                    // keeps its own loan, G5, where the one sampled still
                    // holds its loan after the row.)
                    if !ids.is_empty() && place.alternative_stores.contains(&(b.leg.clone(), b.row)) {
                        ids.extend(place.boundaries.iter().filter(|o| o.leg == b.leg && o.row == b.row && o.at.is_some()
                                && (o.effects.contains(&Fx::Init) || o.effects.contains(&Fx::Repoint)))
                            .flat_map(|o| o.loans.iter().copied().filter(|&l| vd.state_table.loan(body.function, l)
                                .is_some_and(|i| i.issue == o.at && i.lender_local.is_none_or(|lender| !place.locals.contains(&lender))))));
                    }
                    let names: BTreeSet<_> = ids.iter().filter_map(|&id| {
                        // (No loan keeps a constant borrowed: `display_loan_sources`.)
                        let loan = vd.state_table.loan(body.function, id).filter(|_| !vd.state_table.static_data(body.function, id))?;
                        loan.payload.as_ref().map(crate::svg_generator::hover_messages::projected_place_html)
                            .or_else(|| titles::display_loan_sources(&vd.state_table, body.function,
                                rap.name(), &BTreeSet::from([id]), &body_cols).into_iter().flatten().next())
                    }).collect();
                    if !names.is_empty() {
                        slot_store.push(format!("The borrow checker keeps {} borrowed while {} is in use",
                            and_list(&names.into_iter().collect::<Vec<_>>()), styled_name_html(rap.name())));
                    }
                }
            }
            if !rap.is_ref() && events.contains(&"acquire") {
                if let Some(contents) = stored_reference_title(place, &b.leg, b.row) { slot_store.push(contents); }
            }
            // A cleanup sample can share the normal scope's brace even
            // though it runs only for an earlier MIR exit. Keep both true
            // destructor outcomes, with their occurrence conditions.
            let exit_positions: BTreeSet<_> = b.drops.iter().filter_map(|d|
                body.drops.exit_position_of(d.occurrence)).collect();
            if !exit_positions.is_empty() && b.drops.iter().all(|d| d.occurrence.exit.is_some()) {
                let sites = exit_positions.iter().map(|(row, col)| format!("L{row}:C{col}")).collect::<Vec<_>>().join(" or ");
                lines = lines.into_iter().map(|line| format!("On the exit path from {sites}: {line}")).collect();
            } else if !b.drops.is_empty() && b.drops.iter().all(|d| d.occurrence.exit.is_none())
                && place.boundaries.iter().any(|other| other.row == b.row && lane_at(&other.leg, other.row) == lane
                    && other.drops.iter().any(|d| d.occurrence.exit.is_some())) {
                lines = lines.into_iter().map(|line| format!("On normal completion of this scope: {line}")).collect();
            }
            // Distinct MIR arms may occupy one dot. Qualify each occurrence
            // before composition, so a return and a non-return never become
            // two unconditional claims about the same execution.
            // (Or the row is one a sibling arm's code is written on too, `if
            // c { a } else { b }` on one line: G3.)
            let shared_path = !b.arms.is_empty() && (place.boundaries.iter().any(|other|
                other.row == b.row && lane_at(&other.leg, other.row) == lane
                    && b.arms.iter().any(|a| other.arms.iter().any(|o| a.branch == o.branch && a.index != o.index)))
                || b.arms.iter().any(|a| plan.get(&a.branch).is_some_and(|pb| {
                    let on = |rows: Option<(usize, usize)>| rows.is_some_and(|(lo, hi)| lo <= b.row && b.row <= hi);
                    let sibling_code = |rows: Option<(usize, usize)>| rows.is_some_and(|(lo, hi)| lo == b.row && hi == b.row || lo < b.row && b.row < hi);
                    pb.arms.iter().any(|x| x.index == a.index && on(x.rows)) && pb.arms.iter().any(|x| x.index != a.index && sibling_code(x.rows))
                })));
            if shared_path && b.effects.iter().any(|e| !matches!(e,
                crate::facts::draw_model::EffectKind::ScopeEnd | crate::facts::draw_model::EffectKind::StorageDead)) {
                // (Not a line that names its path already, "On the If path: …".)
                lines = lines.into_iter().map(|line| if line.starts_with("On the ") && line.contains(" path: ") { line }
                    else { format!("{} (on {})", line.trim_end_matches('.'), path_phrase(body, &b.leg)) }).collect();
            }
            // D26: an effect that runs only after a `?` succeeded says so:
            // its MIR location is dominated by that `?`'s Continue edge.
            // Effects before the `?` (the call's own borrow) are not.
            if !shared_path {
                use crate::facts::draw_model::EffectKind as K;
                let acting: Vec<_> = b.occurrences.iter().filter(|o| !matches!(o.id.role, K::ScopeEnd | K::StorageDead)).collect();
                // (Only a dot of effects that give a place a value or a
                // loan, and no loan end or last use: those clauses name a
                // use that came before, which this path qualifier would
                // misplace.)
                let labels: Option<Vec<&String>> = (!acting.is_empty() && b.ends.is_empty() && b.last_uses.is_empty() && acting.iter().all(|o|
                    matches!(o.id.role, K::Init | K::Move | K::Copy | K::Borrow | K::Repoint | K::ValueTransfer)
                    && o.edge == crate::facts::draw_model::EdgeKind::Runtime && o.id.occurrence.exit.is_none()))
                    .then(|| acting.iter().map(|o| {
                        let at = o.id.occurrence.successor.unwrap_or(o.id.occurrence.at);
                        body.try_success.get(&at)
                    }).collect::<Option<Vec<_>>>()).flatten()
                    .map(|sets| sets.into_iter().flatten().collect());
                if let Some(mut labels) = labels {
                    // (Only the `?`s that dominate every effect of the dot.)
                    labels.retain(|l| acting.iter().all(|o| {
                        let at = o.id.occurrence.successor.unwrap_or(o.id.occurrence.at);
                        body.try_success.get(&at).is_some_and(|ls| ls.contains(*l))
                    }));
                    // (In source order: "successful `?` at L4:C18", then each
                    // later one as "`?` at L5:C18".)
                    let position = |l: &str| l.rsplit_once(" at L").and_then(|(_, p)| p.split_once(":C"))
                        .and_then(|(r, c)| Some((r.parse::<usize>().ok()?, c.parse::<usize>().ok()?))).unwrap_or_default();
                    labels.sort_by_key(|l| position(l)); labels.dedup();
                    if !labels.is_empty() {
                        let parts: Vec<String> = labels.iter().enumerate()
                            .map(|(i, l)| if i == 0 { (*l).clone() } else { l.trim_start_matches("successful ").to_owned() }).collect();
                        // (fx5: all words, with the `?` in backticks as elsewhere in
                        // the tooltips; no code font around the sentence's words.)
                        let phrase = format!("the {} path", and_list(&parts));
                        lines = lines.into_iter().map(|line| if line.contains("successful `?`") { line } else { format!("{} (on {phrase})", line.trim_end_matches('.')) }).collect();
                    }
                }
            }
            let (lane, mark) = if matches!(b.structure, "fork" | "join") {
                // The lane its own branch leaves (the boundary names the
                // branch: two can fork or join on one row).
                match b.branch.as_ref().filter(|key| forked.contains(key)).and_then(|key| Some((key, plan.get(key)?.lane.clone()?))) {
                    Some((key, lane)) => (lane, Some((b.structure == "join", key.clone()))),
                    // (A join that changes a place the branch doesn't
                    // divide: a dot on the lane it is on.)
                    None if b.structure == "join" && b.changed => (lane, None),
                    // (Or one whose paths include one that left before it,
                    // where a stroke arrives and none goes on from it to
                    // carry that, P5's continuing-stroke explanation: the
                    // place's line ends there, a scope end on the join's
                    // row. Not where no line arrives: no loose dot.)
                    // (Or one on the row of another mark of the lane, the
                    // leaving path's own exit dot: the explanation joins it.)
                    None if b.structure == "join" && (place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.to == b.row)
                            && !l.spans.iter().any(|sp| sp.from == b.row))
                            || place.boundaries.iter().any(|o| o.row == b.row && !std::ptr::eq(o, b) && !o.effects.is_empty()
                                && o.selection.is_dot() && lane_at(&o.leg, o.row) == lane))
                        && b.branch.as_ref().and_then(|key| body.branch_hirs.get(key)).and_then(|h| vd.state_table.join_cell(body.function.body, *h, rap))
                            .is_some_and(|jc| !jc.leaving_moves.is_empty() || jc.has_leaving_paths) => (lane, None),
                    None => { skipped(b, "branch_not_dividing"); continue }
                }
            } else { (lane, None) };
            if recording { members.entry((lane.clone(), b.row)).or_default().push(b); }
            if !slot_store.is_empty() { slot_stores.entry((lane.clone(), b.row)).or_insert(slot_store); }
            let entry = at.entry((lane, b.row)).or_default();
            if events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope")) {
                entry.scope_legs.push((b.leg.clone(), lines.clone()));
            }
            for e in events { if !entry.events.contains(&e) { entry.events.push(e); } }
            for bare in bare_exits { if !entry.bare_exits.contains(&bare) { entry.bare_exits.push(bare); } }
            entry.ends.extend(b.ends.iter().copied());
            // (A loan clause is per loan, by id: the text alone never says
            // two loans are one. A clause's loan is the loan effect at its
            // own MIR occurrence (its `LineKey`) that restricts this
            // column; a clause with no single such loan stays as it is.)
            let position = |loan: usize| vd.state_table.loan(body.function, loan).filter(|l| l.line > 0).map(|l| format!("L{}:C{}", l.line, l.col));
            let holders = |set: &BTreeSet<usize>| -> Option<Vec<String>> {
                let mut all = set.iter().map(|&loan| vd.state_table.loan(body.function, loan).map(|info| info.direct_holders.clone()));
                let first = all.next()??;
                all.all(|h| h.as_ref() == Some(&first)).then_some(first).filter(|h| !h.is_empty())
            };
            let same_holders = |a: &BTreeSet<usize>, b: &BTreeSet<usize>| holders(a).is_some() && holders(a) == holders(b);
            for (l, key) in lines.into_iter().zip(keys) {
                let loans: BTreeSet<usize> = key.filter(|_| l.contains("borrow")).into_iter().flat_map(|(x, y, phase)|
                    body.model.effect_ids.iter().filter(move |(id, _)| body.model.exec_key(id.occurrence.at) == (x, y)
                        && match phase {
                            0 => id.role == crate::facts::draw_model::EffectKind::Borrow,
                            1 => matches!(id.role, crate::facts::draw_model::EffectKind::BorrowEnd | crate::facts::draw_model::EffectKind::HoldEnd),
                            _ => false,
                        }).filter_map(|(id, _)| match &id.slot { crate::facts::draw_model::EffectSlot::Loan(l) => Some(l.loan), _ => None }))
                    .filter(|&loan| vd.state_table.loan(body.function, loan).is_some_and(|info| info.columns.iter().any(|c| c == rap.name())))
                    .collect();
                if loans.len() == 1 { entry.add_loan_line(l, key, &loans, &position, &same_holders); } else { entry.add_line(l, key); }
            }
            entry.drop |= draw_drop;
            entry.at.extend(b.at);
            entry.projected_access |= b.assigned_part.is_some();
            entry.identity.boundary(&body.model, b);
            for effect in &stated_effects { entry.identity.effect(effect_token(effect)); }
            for (local, end) in &identity_ends { entry.identity.extend(&scope_end_identity(&body.model, *local, end)); }
            for end in stated_ends { if !entry.stated_ends.contains(&end) { entry.stated_ends.push(end); } }
            if let Some(m) = &mark { if !entry.marks.contains(m) { entry.marks.push(m.clone()); } }
            if entry.mark.is_none() { entry.mark = mark; }
        }
        // An arm whose place's scope ends on its branch's join row (a
        // binding a let-chain's condition makes, dropped as the arm or the
        // failed condition leaves): its lane ends at that dot, with no
        // slant to the join. A join every arm's lane ends before, or at
        // such a dot, joins nothing: no join dot either.
        let ends_at = |at: &BTreeMap<(String, usize), DotEntry>, lane: &str, row: usize| at.get(&(lane.to_owned(), row))
            .is_some_and(|e| e.events.iter().any(|ev| matches!(*ev, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "temporary_drop")));
        let empty_joins: Vec<(String, usize)> = at.iter().filter(|(_, e)| e.events == ["branch_join"])
            .filter_map(|((lane, row), e)| {
                let key = e.mark.as_ref().filter(|(join, _)| *join)?.1.clone();
                let pb = plan.get(&key)?;
                let reaches = pb.arms.iter().any(|a| {
                    let arm = arm_lane(pb.lane.as_deref().unwrap_or(""), &key, a.index);
                    place.plan.lanes.get(&arm).is_some_and(|l| l.spans.iter().any(|sp| sp.to >= *row)) && !ends_at(&at, &arm, *row)
                });
                let all_end = pb.arms.iter().any(|a| ends_at(&at, &arm_lane(pb.lane.as_deref().unwrap_or(""), &key, a.index), *row));
                (!reaches && all_end && !pb.join_cell.as_ref().is_some_and(has_value)).then(|| (lane.clone(), *row))
            }).collect();
        for k in empty_joins {
            if let Some(e) = at.remove(&k) {
                if census {
                    for t in &e.identity.effects { eprintln!("RV3_ORIGIN\t{}\t{}\t{}\t{}\t{t}\tskipped:empty_join\t{}", body.model.function, rap.name(), k.1, k.0, sites_token(body_ix, &e.identity.sites)); }
                }
            }
        }
        // The negative return clause belongs to the particular MIR return
        // operand. The signature note supplies wording only; it cannot choose
        // an arm, an input identity, or a same-row effect to attach to.
        for path in &body.model.return_paths {
            for ann in &body.annotations {
                for ingredient in &ann.ingredients {
                    let Ingredient::NoteEvent(note) = ingredient else { continue };
                    let ExternalEvent::TiedParamNote { ro, lifetime, inputs, .. } = note.as_ref() else { continue };
                    let Some(local) = ro.scope_local().filter(|l| place.locals.contains(l)) else { continue };
                    if ro.name() != rap.name() || path.arguments.contains(&Some(local)) { continue; }
                    let line = on_path(body, &path.leg,
                        crate::svg_generator::hover_messages::event_dot_tied_param_note(ro.name(), lifetime, *inputs));
                    let entry = at.entry((lane_at(&path.leg, path.row), path.row)).or_default();
                    if !entry.events.contains(&"tied_input") { entry.events.push("tied_input"); }
                    entry.add_line(line, Some({ let (x, y) = body.model.exec_key(path.at); (x, y, 0) }));
                    entry.at.insert(path.at);
                    // (Task A: the place's own observation where this return
                    // statement runs, on its path.)
                    let arms = leg_arms(&path.leg);
                    let own: Vec<SiteId> = body.model.sites.sites.iter().filter(|site| site.place == place.place_ix
                        && matches!(site.origin, SiteOrigin::Mir { point, phase: crate::facts::draw_model::sites::Phase::Output, .. } if point == SegmentPoint::After(path.at))
                        && body.model.sites.routes[site.route.0 as usize].raw.iter().map(|a| (a.branch.clone(), a.index)).eq(arms.iter().cloned()))
                        .map(|site| site.id).collect();
                    if own.is_empty() { entry.identity.origin("teaching:tied_param_note"); }
                    for site in own { entry.identity.site(site); }
                }
            }
        }
        // D49 (lfG2): a staged temporary holding this place's moved value
        // that an exit drops before the value it was staged for is built
        // (`scope::Residual`), stated on this place's mark on the exit's
        // row (its exit mark, where it has one). The exit drops what was
        // moved there, not this place: no triangle for it.
        for r in place.locals.iter().flat_map(|&l| body.drops.residuals_of(l, rap.name())) {
            let Some(b) = place.boundaries.iter().filter(|o| o.row == r.row && crate::facts::draw_model::painted(o, plan))
                .max_by_key(|o| (o.drops.iter().any(|d| d.occurrence.exit == Some(r.exit)), !matches!(o.structure, "fork" | "join"))) else { continue };
            let Some(entry) = at.get_mut(&(mark_lane(plan, b), r.row)) else { continue };
            // (Not where the mark states the temporary's drop itself.)
            let drops: Vec<_> = body.model.drop_records.iter().filter(|d| d.temporary && d.place.local == r.temp && d.id.occurrence.exit == Some(r.exit)).collect();
            if drops.iter().any(|d| entry.identity.effects.contains(&effect_token(&d.id))) { continue; }
            let noun = if r.resource { "resource" } else { "value" };
            let n = styled_name_html(rap.name());
            let text = if body.exits.get(&r.row).is_some_and(|exits| exits.iter().any(|e| matches!(e, Exit::Try))) {
                format!("If the `?` here returns early, it drops the {noun} moved from {n} into the temporary. If the `?` succeeds, that {noun} isn't dropped by the `?`.")
            } else {
                format!("On the early exit here, the temporary holding the {noun} moved from {n} is dropped.")
            };
            if !entry.lines.contains(&text) { entry.add_line(text, None); }
            if !entry.events.contains(&"owner_drop_if_try_returns") { entry.events.push("owner_drop_if_try_returns"); }
            for d in drops { entry.identity.effect(effect_token(&d.id)); }
        }
        // D10/D12: an end on an alternative path is stated on the lender,
        // without an arrow that would claim the live holder acts here.
        for note in &body.model.release_notes {
            let Arrow::Release { lender: Some(Lender::Column(lender) | Lender::Deref(lender)), loan, row, .. } = &note.arrow else { continue };
            if lender != rap.name() { continue; }
            let info = vd.state_table.loan(body.function, *loan);
            let kind = info.and_then(crate::svg_generator::hover_messages::loan_kind_word)
                .map_or(String::new(), |kind| format!(" {kind}"));
            let target = if matches!(&note.arrow, Arrow::Release { lender: Some(Lender::Deref(_)), .. }) {
                format!("the data behind {}", styled_name_html(lender))
            } else { styled_name_html(lender) };
            let target = info.and_then(|info| info.projected.as_ref().or(info.payload.as_ref().filter(|_| info.guard.is_some())))
                .map(crate::svg_generator::hover_messages::projected_place_html).unwrap_or_else(|| {
                    if info.is_some_and(|info| info.part_of.contains(lender)) { format!("a part of {target}") }
                    else { target }
                });
            // The holder the facts prove holds this loan where it ends is
            // named even when it is no longer live there: the note is on the
            // lender and claims nothing of the holder's own row (D12).
            let proven: BTreeSet<&str> = note.ends.iter().flat_map(|&i| &body.model.ends[i].holders)
                .filter(|h| h.proven).map(|h| h.place.name.as_str()).collect();
            let named = match &note.arrow {
                Arrow::Release { holder: Some(holder), .. } if note.holder_proven => Some(holder.as_str()),
                _ => (proven.len() == 1 && note.ends.iter().all(|&i| body.model.ends[i].holders.iter().any(|h| h.proven)))
                    .then(|| proven.first().copied()).flatten(),
            };
            // (G3: each end's own path, else its leg's innermost written
            // arm; a macro's own branch has no label.)
            let paths: BTreeSet<Option<String>> = note.ends.iter().map(|&i| {
                let end = &body.model.ends[i];
                end_path_words(body, end, end.row).or_else(|| leg_arms(&end.leg).into_iter().rev()
                    .find_map(|(branch, arm)| body.path_labels.get(&branch)?.get(arm).cloned())
                    .map(|label| format!("On the {} path", crate::svg_generator::hover_messages::escape_tooltip_name(&label))))
            }).collect();
            use crate::facts::draw_model::ReleaseCondition;
            let condition = match (note.condition, paths.first()) {
                // (F2: the guard by its source, where the loan is its binding's.)
                (ReleaseCondition::MatchGuardFails, _) => match info.and_then(|i| i.guard.as_ref()) {
                    Some((_, Some(test))) => with_code_spans(&format!("If the guard `{test}` is false")),
                    _ => "If this match guard fails".to_owned(),
                },
                (ReleaseCondition::MacroAlternative, _) => "On an alternative path inside this macro invocation".to_owned(),
                (ReleaseCondition::Alternative, Some(Some(words))) if paths.len() == 1 => words.clone(),
                (ReleaseCondition::Alternative, _) => "On an alternative control-flow path from this row".to_owned(),
            };
            // (D41.1: a macro's own panicking leg, `assert_eq!`'s failure
            // path, is unwind narration.)
            // The unwind a failed check starts runs its cleanup blocks.)
            let panic = matches!(note.condition, ReleaseCondition::MacroAlternative)
                && !note.ends.is_empty() && note.ends.iter().all(|&i| on_panic_leg(body, &body.model.ends[i]));
            // (A loan that ends on this row on the leg that goes on too: what
            // the note says holds on every path, with no condition.)
            // (Both the loan's end, not a holder's stop with the loan going on
            // through another holder.)
            use crate::facts::draw_model::EndReason as Why;
            let ends_too = |end: &crate::facts::draw_model::EndOccurrence, o: &crate::facts::draw_model::EndOccurrence|
                o.loan == end.loan && o.row == end.row && !on_panic_leg(body, o) && o.reason == Why::LoanEnds && end.reason == Why::LoanEnds;
            let everywhere = panic && note.ends.iter().all(|&i| body.model.ends.iter().any(|o| ends_too(&body.model.ends[i], o)));
            let hide = |t: String| if everywhere { t.strip_prefix(&format!("{condition}, ")).map_or(t.clone(), upper_first) }
                else if panic { panic_leg_note(t) } else { t };
            let whose = named.map_or_else(|| "the".to_owned(), |holder| format!("{}'s", styled_name_html(holder)));
            let line = format!("{}, {whose}{kind} borrow of {target} ends, so that loan no longer restricts access. Ending the borrow does not move the borrowed data.", condition);
            // R1 (lfD): an end another mark of this place states, by its
            // effect (the same MIR edge, so the same path; a `for` loop's
            // exit row for its `None` edge), gets no second mark; nor, for
            // the iterator's ends there, a second statement on the release
            // mark of its own row, which says the iterator ran out.
            let mut own = MarkIdentity::default();
            for &index in &note.ends { own.end(&body.model, index); }
            let exhausted = note.ends.iter().all(|&i| body.model.ends[i].why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Exhausted(_))));
            if !own.effects.is_empty() && at.iter().any(|((_, r), e)| (r != row || exhausted && e.events.iter().any(|ev| ev.ends_with("_reacquire")))
                && !e.events.contains(&"conditional_release")
                && own.effects.iter().all(|t| e.identity.effects.contains(t))) { continue; }
            let leg = lane_at(&note.leg, *row);
            let entry = at.entry((leg, *row)).or_default();
            // (Its identity: the loan ends it states, and the lender's own
            // observation of each end's sample.)
            for &index in &note.ends {
                entry.identity.end(&body.model, index);
                let sample = body.model.ends[index].sample;
                if let Some(&out) = body.model.sites.sample_sites(place.place_ix, sample).last() { entry.identity.site(out); }
            }
            // (Said with no condition, the note states the same loan's end on
            // the leg that goes on too.)
            if everywhere {
                for &index in &note.ends {
                    let end = &body.model.ends[index];
                    for (other, o) in body.model.ends.iter().enumerate() {
                        if ends_too(end, o) { entry.identity.end(&body.model, other); }
                    }
                }
            }
            if !entry.events.contains(&"conditional_release") { entry.events.push("conditional_release"); }
            entry.ends.extend(note.ends.iter().copied());
            // (An end runs after the statement it follows, `LineKey`.)
            let key = note.ends.iter().map(|&i| { let (x, y) = body.model.exec_key(body.model.ends[i].occurrence.at); (x, y, 1) }).min();
            entry.add_line(hide(line), key);
            for &index in &note.ends {
                let end = &body.model.ends[index];
                if end.remaining.as_ref().is_some_and(|loans| !loans.is_empty()) {
                    let text = format!("{}, another loan of {target} is still live.", condition);
                    entry.add_line(hide(text), None);
                }
                // (REL.C3: whose last use or store ends it, `EndWhy`.)
                use crate::facts::draw_model::EndWhy;
                let mut said_holder = named.is_some();
                for why in end.why.iter().filter(|why| matches!(why, EndWhy::LastUse(..) | EndWhy::LastUsedAt(..) | EndWhy::Named(..) | EndWhy::Unused(_) | EndWhy::Replaced(_) | EndWhy::Overwritten(_) | EndWhy::Dead(_) | EndWhy::Dropped(..))) {
                    let Some(text) = end_why_line(why, end, rap.name(), *row) else { continue };
                    let text = format!("{}, {}", condition, lower_first(&text));
                    said_holder = true;
                    entry.add_line(hide(text), None);
                }
                // (tr2: whose borrow it was, where nothing above says: the
                // end's holders the facts prove held it.)
                if !said_holder {
                    let mut held: Vec<String> = end_holder_names(body, &vd.state_table, end).iter()
                        .filter_map(|h| shown(h)).filter(|h| h != rap.name()).collect();
                    held.dedup();
                    if !held.is_empty() {
                        let who = held.iter().map(|h| styled_name_html(h)).collect::<Vec<_>>().join(" or ");
                        entry.add_line(hide(format!("{}, {who} held this borrow.", condition)), None);
                    } else if end.holders.is_empty() {
                        // (A loan a call took, `b.len()`: that call's, D52's
                        // construct for a desugared one.)
                        let call = vd.state_table.loan(body.function, end.loan).and_then(|i| i.to_call.as_ref().map(|c| c.trim_end_matches("()").to_owned()))
                            .or_else(|| loan_call(body, end.loan)).filter(|c| !c.starts_with("closure "));
                        if let Some(call) = call {
                            let took = protocol_construct(body, end.loan).map_or_else(|| styled_name_html(&call), |c| with_code_spans(&c));
                            entry.add_line(hide(format!("{}, this was the borrow {took} took.", condition)), None);
                        }
                    }
                }
                // (Lent again where this path joins one that still carries
                // it: free only until that join, said where it is.)
                if !end.rejoins.is_empty() {
                    entry.add_line(hide(format!("{}, this borrow stops restricting {target} only until the paths join.", condition)), None);
                    if end.rejoins.iter().any(|r| r.row == *row) {
                        if let Some(text) = rejoin_restriction(end, rap.name()) { entry.add_line(hide(text), None); }
                    }
                }
            }
        }
        // Effects of values without columns, anchored to the proven source
        // place on the model's live leg. A closure-body mark explicitly
        // describes its capture, never the outer binding (D8).
        let mut extra = Vec::new();
        for (name, row, how) in &body.teaching.writes {
            if name != rap.name() { continue; }
            let n = styled_name_html(name);
            let text = match how {
                crate::facts::teaching::CaptureWrite::Value =>
                    format!("When this assignment in the closure body runs, it changes the closure's captured {n}"),
                crate::facts::teaching::CaptureWrite::Reference =>
                    format!("When this assignment in the closure body runs, it writes through the closure's captured reference to {n}"),
                crate::facts::teaching::CaptureWrite::ThroughValue =>
                    format!("When this assignment in the closure body runs, it changes the value reached through the closure's captured {n}; the capture itself is not reassigned"),
            };
            extra.push((*row, "closure_write", text, "teaching:closure_write"));
        }
        for (name, row, how) in &body.teaching.guards {
            if name != rap.name() { continue; }
            use crate::facts::teaching::GuardEffect;
            let n = styled_name_html(name);
            let (event, text) = match how {
                GuardEffect::Write => ("guard_write", format!("This assignment changes the value reached through {n} using the RefMut guard's mutable reference; {n} itself is not reassigned")),
                GuardEffect::Drop => ("temporary_drop", format!("The temporary RefMut guard is dropped here, releasing its runtime mutable borrow obtained through {n}")),
                GuardEffect::ConditionalDrop => ("temporary_drop", format!("If initialized on this path, the temporary RefMut guard is dropped here, releasing its runtime mutable borrow obtained through {n}")),
            };
            extra.push((*row, event, text, "teaching:refmut_guard"));
        }
        for (row, event, text, origin) in extra {
            let leg = place.live.get(&row).map(|live| lane_at(&live.leg, row)).or_else(|| {
                let mut keys = at.keys().filter(|(_, r)| *r == row);
                let (leg, _) = keys.next()?;
                keys.next().is_none().then(|| leg.clone())
            });
            let Some(leg) = leg else { continue };
            let entry = at.entry((leg, row)).or_default();
            // (A clause the facts have no effect of this place for: its
            // source is named, no site is borrowed from the dot.)
            entry.identity.origin(origin);
            if !entry.events.contains(&event) { entry.events.push(event); }
            entry.add_line(text, None);
        }
        // Every MIR reference store gets its own clause, including Copy
        // stores and compound updates whose only old mark was a read.
        for (write, leg) in body.writes.iter().filter(|(w, _)|
            w.column == *rap.name() && place.locals.contains(&w.local)) {
            // Use the model's path at the exact store occurrence. Its leg
            // may have been canonicalized differently from the source arm.
            let mut sites: BTreeSet<_> = place.boundaries.iter().filter(|b| b.at == Some(write.site.at))
                .map(|b| (b.leg.as_str(), b.row)).collect();
            let exact: Vec<&ModelBoundary> = place.boundaries.iter().filter(|b| b.at == Some(write.site.at)).collect();
            if sites.is_empty() { sites.insert((leg.as_str(), write.site.row)); }
            for (leg, row) in sites {
                let drawn = lane_at(leg, row);
                let conditional = leg_arms(leg).iter().any(|(branch, _)| !body.loop_heads.contains_key(branch));
                let entry = at.entry((drawn, row)).or_default();
                entry.at.insert(write.site.at);
                entry.projected_access = true;
                // (The store's own boundaries' sites; with none, the clause's
                // source is named.)
                let own: Vec<&&ModelBoundary> = exact.iter().filter(|b| b.leg == leg && b.row == row).collect();
                if own.is_empty() { entry.identity.origin("reference_store"); }
                for b in own { for s in &b.sites { entry.identity.site(*s); } }
                let text = crate::svg_generator::hover_messages::event_dot_reference_store(write, conditional);
                if !entry.events.contains(&"write_through_ref") { entry.events.push("write_through_ref"); }
                entry.add_line(text, Some({ let (x, y) = body.model.exec_key(write.site.at); (x, y, 0) }));
            }
        }
        let mut neutral_marks: BTreeSet<(String, usize)> = BTreeSet::new();
        // WRITE.R2: a store through another column's reference into data
        // this column lent it (`*e += 1` with e from `self.items.iter_mut()`).
        // The write lands in what the writing reference's own mutable
        // loans borrow (not what those places hold in turn: `*w = &d`
        // changes o, not what o points to); with several, it lands here
        // only when the reference points here.
        for (write, _) in body.writes.iter().filter(|(w, _)| w.column != *rap.name()) {
            let row = write.site.row;
            // (The loans the writing reference holds as the row begins: its
            // last use can be this write, so nothing after the row.)
            // (What this column lends as the row begins, too: the write can be
            // the reference's last use, which ends the loan on this row.)
            let Some(own) = vd.state_table.cell(body.function, rap.name(), row, 0) else { continue };
            let lent_before = vd.state_table.cell(body.function, rap.name(), row.saturating_sub(1), 0);
            let held: BTreeSet<usize> = vd.state_table.cell(body.function, &write.column, row.saturating_sub(1), 0)
                .map(|c| c.holds.iter().copied().collect()).unwrap_or_default();
            let exclusive: Vec<&crate::facts::LoanInfo> = held.iter().filter_map(|&id| vd.state_table.loan(body.function, id))
                .filter(|info| matches!(info.source, "borrow" | "caller") && matches!(info.kind, "mut" | "unique")).collect();
            // (Where the value flow resolves the written place to a named
            // place, the write lands there alone: `alias = &mut item;
            // *alias = …` changes item, never what item's loans borrow,
            // which alias's type also carries, cn2.)
            if !rap.is_ref() && write.referent.as_deref().is_some_and(|target| !target.starts_with(['*', '(']) && !target.contains("[_]")
                && contract::root_of(target) != contract::root_of(rap.name())) { continue; }
            // (Likewise a store the value flow resolves to the caller's value
            // a repointed parameter was passed: it lands there, never in
            // what another column points to now, whatever loans their
            // shared lifetime makes the writer hold, cx-rv3-lfC W1.)
            if write.passed_as.is_some() { continue; }
            let Some(mine) = exclusive.iter().find(|info| own.lent.iter().chain(lent_before.iter().flat_map(|c| &c.lent))
                .any(|l| l.loan == info.loan)) else { continue };
            // (A loan of data reached through a reference, `&mut *h.r`: the
            // write lands in that reference's referent, which this column
            // doesn't own; only a reference column says what it points to.)
            if mine.through.is_some() && !rap.is_ref() { continue; }
            let lender_of = |info: &crate::facts::LoanInfo| info.part_of.first().cloned().or_else(|| shown(&info.lender));
            let lenders: BTreeSet<String> = exclusive.iter().filter_map(|info| lender_of(info)).collect();
            if !lenders.contains(rap.name()) { continue; }
            // (A reborrow made through another of these loans, `&mut *r`
            // with `r = &mut s`, borrows the same data: one possible place
            // per chain of loans, named by its first lender.)
            let roots: BTreeSet<String> = exclusive.iter()
                .filter(|info| !info.made_through.iter().any(|parent| exclusive.iter().any(|o| o.loan == *parent)))
                .filter_map(|info| lender_of(info)).collect();
            let lenders = if roots.len() > 1 { roots } else { BTreeSet::from([rap.name().clone()]) };
            let Some(lane) = place.live.get(&row).map(|live| lane_at(&live.leg, row)) else { continue };
            // (A dot of its own that changes nothing of this place's state:
            // the place's stroke runs on through it.)
            if !at.contains_key(&(lane.clone(), row)) { neutral_marks.insert((lane.clone(), row)); }
            let n = styled_name_html(rap.name());
            let reference = write.column.clone();
            let r = styled_name_html(&reference);
            let label = mine.reference_label.clone().unwrap_or_else(|| mine.lender.clone());
            let holds_value = if rap.is_ref() { rap.points_to_copy() } else { rap.holds_value() };
            // (An assignment, `*x = v`, says what it does to the old value.)
            let place_html = styled_name_html(&write.place);
            // (The lender's own value isn't replaced: what changes is the
            // place the reference reaches, so the sentence's subject is
            // that place, never the lender column.)
            let assignment = if write.drops_old { format!("{place_html} is assigned a new value through {r}; the old value at {place_html} is dropped first") }
                else { format!("{place_html} is assigned a new value through {r}") };
            let what = if rap.is_ref() { format!("the {} {n} points to", if holds_value { "value" } else { "resource" }) }
                else { format!("{n}'s {}", if holds_value { "value" } else { "resource" }) };
            let text = if lenders.len() > 1 {
                if rap.is_ref() && label == *rap.name() { continue; }
                let alts: Vec<(String, bool, bool)> = lenders.iter().map(|l| {
                    let other = body_cols.column_in_body(body.function.body, l);
                    (l.clone(), other.is_some_and(|r| r.is_ref()), other.is_some_and(|r| if r.is_ref() { r.points_to_copy() } else { r.holds_value() }))
                }).collect();
                if write.update {
                    crate::svg_generator::hover_messages::event_dot_write_element_one_of(rap.name(), &reference, rap.is_ref(), holds_value, &reference, &alts)
                } else {
                    crate::svg_generator::hover_messages::event_dot_write_one_of(assignment, rap.name(), rap.is_ref(), holds_value, &reference, &alts)
                }
            } else if !write.update && !(rap.is_ref() && label == *rap.name()) {
                format!("{assignment}; this changes {what}")
            } else if rap.is_ref() && label == *rap.name() {
                // (The reference slot itself: `*z = &c` with `z = &mut y`.)
                if write.update { format!("{n} is modified through {r}") } else { format!("The reference in {n} is replaced through {r}") }
            } else if rap.is_ref() {
                crate::svg_generator::hover_messages::event_dot_write_through_deref(rap.name(), &reference, holds_value)
            } else {
                format!("{n}'s {} is modified through {r}", if holds_value { "value" } else { "resource" })
            };
            let entry = at.entry((lane, row)).or_default();
            entry.identity.origin("lender_write");
            if !entry.events.contains(&"write_through_ref") { entry.events.push("write_through_ref"); }
            entry.add_line(text, Some({ let (x, y) = body.model.exec_key(write.site.at); (x, y, 0) }));
        }
        // A store through a reference no variable holds (a call's result,
        // `*v.get_mut(0).unwrap() = ..`, `v[0] = ..`) into what this column
        // owns: the place as written, and whether the old value there is
        // dropped (`OwnerWrite`).
        for write in body.model.owner_writes.iter().filter(|w| w.columns.iter().any(|c| c == rap.name())) {
            let Some(lane) = place.live.get(&write.row).map(|live| lane_at(&live.leg, write.row)) else { continue };
            let written = styled_name_html(&write.place);
            let text = if write.update {
                format!("{}'s {} is modified through {written}", styled_name_html(rap.name()),
                    if rap.holds_value() { "value" } else { "resource" })
            } else if write.drops_old {
                // (tr2: the replacement named as written, where it has a name.)
                match &write.value {
                    Some(value) => format!("The old value at {written} is dropped and {} is stored there", value_words(value)),
                    None => format!("The old value at {written} is dropped and the replacement is stored there"),
                }
            } else {
                match &write.value {
                    Some(value) => format!("{written} is assigned {}", value_words(value)),
                    None => format!("{written} is assigned a new value"),
                }
            };
            let text = if write.indexed { format!("{text}, only if indexing succeeds") } else { text };
            let entry = at.entry((lane, write.row)).or_default();
            entry.identity.origin("lender_write");
            if !entry.events.contains(&"write_through_ref") { entry.events.push("write_through_ref"); }
            entry.add_line(text, Some({ let (x, y) = body.model.exec_key(write.at); (x, y, 0) }));
        }
        // D42: a part that a call or macro borrows along with its parent and
        // gives back on one row (`c.get()` lends `c`, and so `c.n`) gets its
        // own mark there, as rv3 drew it, from the loan's facts: the part is
        // wholly covered by the borrow, which is issued on the row and ends
        // on it, on a lane the place holds a value on.
        for (index, end) in body.model.ends.iter().enumerate().filter(|(_, e)| !e.hold_end && e.lent_columns.contains(rap.name())) {
            let Some(loan) = vd.state_table.loan(body.function, end.loan) else { continue };
            if loan.lender == *rap.name() || !loan.whole.contains(rap.name()) || loan.line != end.row { continue; }
            let Some(to) = loan.to_call.as_deref().or(loan.in_macro.as_deref()) else { continue };
            let lane = lane_at(&end.leg, end.row);
            if at.get(&(lane.clone(), end.row)).is_some_and(|e| !e.events.is_empty()) { continue; }
            if !place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from <= end.row && end.row <= sp.to && has_value(&sp.state))) { continue; }
            let line = crate::svg_generator::hover_messages::event_dot_lent_with_parent(rap.name(), &loan.lender,
                to.trim_end_matches("()"), loan.kind != "shared");
            let entry = at.entry((lane, end.row)).or_default();
            entry.identity.end(&body.model, index);
            if !entry.events.contains(&"lent_with_parent") { entry.events.push("lent_with_parent"); }
            let (x, y) = body.model.exec_key(end.occurrence.at);
            entry.add_line(line, Some((x, y, 1)));
        }
        // D42: a field whose parent is copied or moved whole into another
        // place with the same field drawn (`let q = p;` for `p.0`, `q.0`) is
        // copied or moved with it: its own mark, as rv3 drew it.
        for (from, to, row, copy) in whole_part_transfers(body, &columns, rap.name()) {
            let lane = lane_at("", row);
            if at.get(&(lane.clone(), row)).is_some_and(|e| !e.events.is_empty()) { continue; }
            if !place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from <= row && row <= sp.to && has_value(&sp.state))) { continue; }
            let entry = at.entry((lane, row)).or_default();
            entry.identity.origin("part_of_whole_transfer");
            entry.events.push(if copy { "duplicate" } else { "move" });
            let (what, how) = if copy { ("value", "copied") } else { ("resource", "moved") };
            entry.add_line(format!("{}'s {what} is {how} to {}, as part of {}", styled_name_html(rap.name()), styled_name_html(&to), styled_name_html(&from)), None);
        }
        // D42: an operand of a struct or tuple literal evaluated above its
        // store (`username: String::from(..),` in `let user1 = User { .. };`,
        // `FieldPrep`): the field's mark on that row says what is prepared
        // for it, and a stroke in the no-value style runs to the store,
        // where the field gets the value (its dot there says so).
        // (A constant operand, `active: true`, too, as rv3 drew it (D42,
        // lfG2): what is prepared is the constant; the field gets it at the
        // store, whose dot says so.)
        let mut prep_strokes: Vec<(String, usize, usize, String)> = Vec::new();
        for c in body.model.constructions.iter().filter(|c| place.locals.contains(&c.local)) {
            for prep in c.prepared.iter().filter(|p| p.column == *rap.name()) {
                let Some(store) = place.boundaries.iter().find(|b| b.at == Some(c.at) && b.effects.contains(&Fx::Init)) else { continue };
                if prep.row >= store.row { continue; }
                let dest = crate::svg_generator::hover_messages::escape_tooltip_name(&prep.destination);
                let text = match &prep.part {
                    crate::facts::draw_model::transfers::Part::Returned { callee, .. } =>
                        format!("The value being prepared for {dest} receives the value returned by {}", styled_name_html(callee)),
                    crate::facts::draw_model::transfers::Part::Unknown => format!("The value being prepared for {dest} is computed here"),
                    crate::facts::draw_model::transfers::Part::Constant(value) => format!("The value being prepared for {dest} is {}", styled_name_html(value)),
                    _ => continue,
                };
                let lane = lane_at(&store.leg, prep.row);
                let entry = at.entry((lane.clone(), prep.row)).or_default();
                entry.identity.origin("field_prep");
                if !entry.events.contains(&"field_prepared") { entry.events.push("field_prepared"); }
                entry.add_line(text, None);
                let title = format!("{} has no value yet: the value being prepared for it is held until {} gets its value at L{}",
                    styled_name_html(rap.name()), styled_name_html(&c.column), store.row);
                prep_strokes.push((lane, prep.row, store.row, title));
            }
        }
        // lfF: a staged value's mark (a `break` value, an arm's or a block's
        // value stored before its `let` finishes, S2) that no stroke of its
        // lane leaves runs to where its `let` finishes in the no-value style,
        // as a field's prepared value does: its line reaches the landing
        // mark on the same lane, never a dot floating above it.
        for b in place.boundaries.iter() {
            let Some(sb) = b.staged else { continue };
            if sb.row <= b.row { continue; }
            let lane = mark_lane(plan, b);
            if !at.get(&(lane.clone(), b.row)).is_some_and(|e| e.events.contains(&"staged_init")) || !at.contains_key(&(lane.clone(), sb.row)) { continue; }
            if place.plan.lanes.get(&lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from < sb.row && sp.to > b.row)) { continue; }
            if prep_strokes.iter().any(|(l, from, _, _)| *l == lane && *from == b.row) { continue; }
            let title = crate::svg_generator::hover_messages::staged_binding_held(rap.name(), staged_pattern(body, sb), sb.init, sb.row);
            prep_strokes.push((lane, b.row, sb.row, title));
        }
        // The join of a branch whose arms give the place its value: where
        // the lanes meet, the place holds the value the arm that ran gave
        // it (the model has no join boundary for a place it doesn't divide).
        for key in forked.iter().filter(|key| !place.arm_forks.contains(&body.branches[**key].1) && deferred(key)) {
            let Some(join) = body.branches[*key].1 else { continue };
            let leaves = plan.get(*key).and_then(|b| b.lane.clone()).unwrap_or_default();
            // (S2: a branch inside a staged `let` initializer joins the
            // arms' values, which the binding gets where its `let` finishes.)
            let line = match place.staged_branches.get(*key) {
                Some(sb) => crate::svg_generator::hover_messages::staged_binding_value(rap.name(), staged_pattern(body, *sb),
                    binding_value(rap, vd.state_table.place_value_type(body.function, rap.name(), &place.locals).is_some_and(|t| t.copy)).0, sb.init),
                None => ctx.join_title(body.branch_hirs.get(*key).copied(), join, None),
            };
            let join_site = body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some((*key).clone()), role: "join", point: None },
                &crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: String::new() });
            let entry = at.entry((leaves, join)).or_default();
            match join_site { Some(site) => entry.identity.site(site), None => entry.identity.origin("deferred_join") }
            if !entry.events.contains(&"branch_join") { entry.events.push("branch_join"); }
            entry.add_line(line, None);
            if entry.mark.is_none() { entry.mark = Some((true, (*key).clone())); }
        }
        // R2, R3 (lfD): a mark that only states what an early `return`
        // makes true, on a row where none of the place's
        // drawn runs starts or ends (D29), is left out, and its statement
        // goes on the exit row's marks (`ExitFold`):
        // - R3: the exit's scope end of a place with nothing to drop, where
        //   the column goes on (a later mark): "returning ends the scope of
        //   …" is one clause on the return's own mark;
        // - R2: loan ends on the exit's way out that nothing after them can
        //   observe (`EndOccurrence::unblocked_exit`).
        // (Nor a mark that carries a transport of its column: its exact dot,
        // or the column's mark on the transport's row, D46's first home.)
        let run_bound = |row: usize| place.plan.lanes.values().any(|l| l.spans.iter().any(|sp| sp.from == row || sp.to == row));
        let carries = |e: &DotEntry, row: usize| body.model.transfers.iter().any(|t| t.column == *rap.name() && (t.row == row || e.at.contains(&t.at)));
        let last_row = at.keys().map(|(_, r)| *r).max();
        let folds: Vec<((String, usize), ExitFold)> = at.iter().filter(|((_, row), e)| !run_bound(*row) && !carries(e, *row)).filter_map(|((lane, row), e)| {
            let key = (lane.clone(), *row);
            let mut identity = e.identity.clone();
            for end in &e.stated_ends { for &local in &place.locals { identity.extend(&scope_end_identity(&body.model, local, end)); } }
            let fold = |cond: String, text: Option<String>, identity: MarkIdentity, ends: Vec<crate::facts::ScopeEnd>| ExitFold {
                body: body.function.body.index, row: *row, cond, name: rap.name().clone(), text, identity, ends };
            let scope_only = !e.drop && !e.bare_exits.is_empty() && last_row.is_some_and(|last| last > *row)
                && e.events.iter().all(|ev| matches!(*ev, "exit_path_scope_end" | "owner_go_out_of_scope" | "ref_go_out_of_scope"))
                && e.lines.iter().all(|l| e.bare_exits.iter().any(|(t, _)| t == l))
                && e.bare_exits.iter().all(|(_, c)| *c == e.bare_exits[0].1);
            if scope_only {
                return Some((key, fold(e.bare_exits[0].1.clone(), None, identity, e.stated_ends.clone())));
            }
            let ends_only = !e.drop && !e.ends.is_empty()
                && e.events.iter().all(|ev| matches!(*ev, "static_reacquire" | "mutable_reacquire" | "hold_end" | "conditional_release"))
                && !e.identity.effects.is_empty() && e.identity.effects.iter().all(|t| t.starts_with("BorrowEnd@") || t.starts_with("HoldEnd@"));
            if !ends_only { return None; }
            let exits: BTreeSet<Option<usize>> = e.ends.iter().map(|&i| body.model.ends[i].unblocked_exit).collect();
            let [Some(exit)] = exits.into_iter().collect::<Vec<_>>()[..] else { return None };
            // (The exit's written row: its departure's drawn row can be a
            // closing brace below it.)
            let x = body.model.exit_points.get(exit)?;
            let exit_row = x.written.0;
            if exit_row < *row { return None; }
            let cond = Exit::Return.condition(exit_row);
            let text = exit_end_clause(body, &vd.state_table, rap.name(), &e.ends)?;
            Some((key, ExitFold { row: exit_row, ..fold(cond, Some(text), identity, Vec::new()) }))
        }).collect();
        for (key, fold) in folds {
            if census {
                for t in &fold.identity.effects { eprintln!("RV3_ORIGIN\t{}\t{}\t{}\t{}\t{t}\tskipped:exit_fold\t{}", body.model.function, rap.name(), key.1, key.0, sites_token(body_ix, &fold.identity.sites)); }
            }
            at.remove(&key);
            exit_folds.push(fold);
        }
        // The registry (`SiteLayout`), filled before anything is painted:
        // every dot at its band port, under its mark and every site it
        // combines (a fork or join dot at its branch's port, any other on
        // its lane's column), and each dividing branch's control sites at
        // their ports.
        // (A dot stands for the whole instruction it states: its sites and
        // the input, effect and output phases joined to them by `Within`
        // edges, and the observations `Derived` from them.)
        let mut phases: BTreeMap<SiteId, Vec<SiteId>> = BTreeMap::new();
        let mut within: BTreeMap<SiteId, Vec<SiteId>> = BTreeMap::new();
        for e in body.model.sites.edges.iter().filter(|e| matches!(e.role, FlowRole::Within | FlowRole::Derived)) {
            phases.entry(e.from).or_default().push(e.to);
            phases.entry(e.to).or_default().push(e.from);
            if e.role == FlowRole::Within {
                within.entry(e.from).or_default().push(e.to);
                within.entry(e.to).or_default().push(e.from);
            }
        }
        let closure = |seed: &[SiteId], edges: &BTreeMap<SiteId, Vec<SiteId>>| -> Vec<SiteId> {
            let mut sites = seed.to_vec();
            let mut i = 0;
            while i < sites.len() {
                for s in edges.get(&sites[i]).into_iter().flatten() { if !sites.contains(s) { sites.push(*s); } }
                i += 1;
            }
            sites
        };
        // (Task E: the place's site of each fact effect a dot states, a
        // loan end merged into the holder's dot among them: an arrow drawing
        // that effect ends at that dot.)
        let mut effect_sites: BTreeMap<String, Vec<SiteId>> = BTreeMap::new();
        for site in body.model.sites.sites.iter().filter(|s| s.place == place.place_ix) {
            if let SiteOrigin::Effect { effect, .. } = site.origin {
                effect_sites.entry(effect_token(&body.model.effect_ids[effect.0 as usize].0)).or_default().push(site.id);
            }
        }
        for ((lane, row), entry) in &at {
            let Some((_, row_y)) = y_of(*row) else { continue };
            let y = anchors.dot_port(lane, row_y, &entry.mark);
            let sites = closure(&entry.identity.sites, &phases);
            anchors.register(lane, *row, y, &sites);
            let x = anchors.x_of(lane) as i64;
            let column = site_dots.entry((body.function.body.index, rap.name().clone())).or_default();
            let stated = entry.identity.effects.iter().filter_map(|t| effect_sites.get(t)).flatten();
            for (s, tier) in closure(&entry.identity.sites, &within).iter().map(|s| (s, 0)).chain(sites.iter().map(|s| (s, 1))).chain(stated.map(|s| (s, 2))) {
                let at = column.entry(*s).or_default();
                if !at.iter().any(|p| (p.0, p.1) == (x, y) && p.3 <= tier) { at.push((x, y, row_y, tier)); }
            }
        }
        for (key, branch) in plan.iter().filter(|(_, b)| b.forks) {
            let lane = branch.lane.clone().unwrap_or_default();
            let route = crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: String::new() };
            for (role, port) in [("fork", anchors.fork.get(key).copied()), ("join", anchors.join.get(key).copied())] {
                let (Some(port), Some(site)) = (port, body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some(key.clone()), role, point: None }, &route)) else { continue };
                anchors.sites.entry(site).or_insert((lane.clone(), port));
            }
        }
        let anchors = anchors;
        // A stroke's end: a stroke leaving a join of a branch that leaves
        // its lane starts at that join's port, and one reaching such a
        // branch's fork ends at the fork's; any other ends at the mark on
        // its row, else at its run's own end site where that is painted on
        // the lane in the row's band, else at the lane's band port.
        let stroke_end_y = |lane: &str, row: usize, row_y: i64, start: bool, site: Option<SiteId>| -> i64 {
            let branch = dividing(plan, lane).into_iter().find(|(_, b)| if start { b.join == Some(row) } else { b.fork == Some(row) });
            match branch {
                Some((key, _)) => (if start { anchors.join.get(key) } else { anchors.fork.get(key) }).copied().unwrap_or(row_y),
                None => anchors.dots.get(&(lane.to_owned(), row)).copied()
                    .or_else(|| anchors.site(site, lane).filter(|y| (y - row_y).abs() < LINE_SPACE / 2))
                    .unwrap_or_else(|| anchors.on_lane(lane, row_y)),
            }
        };
        let lane_of_cell = |leg: &str, row: usize| lane_at(leg, row);
        // Strokes: each lane's runs of rows (`lane_plan`), each in its
        // resolved state, drawn between two marks of the lane (its dots,
        // and for an arm the fork it leaves and the join it reaches, drawn
        // as the slanted ends, and the forks and joins of the branches
        // that leave it); a run before the first mark or after the last
        // is left undrawn.
        // (The arm lanes a stroke slants into from its fork.)
        let mut fork_slanted: BTreeSet<String> = BTreeSet::new();
        // (With the source rows each stroke stands for.)
        let mut trunk_runs: Vec<(usize, i64, usize, i64, State, std::ops::Range<usize>, crate::facts::draw_model::SpanSites)> = Vec::new();
        // The trunk's strokes with their rows, painted once the notes they
        // carry are known (N2).
        let mut trunk_lines: Vec<(State, VerticalLineData, (usize, usize))> = Vec::new();
        // The rows each lane's strokes cover, for the inactive arm
        // segments below.
        let mut drawn_spans: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
        let mut arm_segments: BTreeMap<String, Vec<layout::BranchSeg>> = BTreeMap::new();
        for (lane, lane_plan) in &place.plan.lanes {
            let x = anchors.x_of(lane);
            let arm = lane_plan.arm.as_ref().and_then(|a| Some((a, plan.get(&a.branch)?)));
            let (fork, join) = arm.map_or((None, None), |(_, b)| (b.fork, b.join));
            let mut marks: BTreeSet<usize> = at.keys().filter(|(l, _)| l == lane).map(|(_, row)| *row).collect();
            marks.extend(fork);
            marks.extend(join);
            for (_, b) in dividing(plan, lane) {
                marks.extend(b.fork);
                marks.extend(b.join);
            }
            // A field's line starts where it gets its value, which its
            // struct's dot on that row states (`let user1 = User { … }`):
            // the field has no dot of its own there.
            if rap.name().contains('.') {
                let mut last_end = None;
                for span in &lane_plan.spans {
                    if last_end != Some(span.from) { marks.insert(span.from); }
                    last_end = Some(span.to);
                }
            }
            // A lane holding a value past its last mark (the dot of its
            // scope end sits on an arm the place isn't divided at, or has
            // nothing to say) runs to its last row.
            if let Some(end) = lane_plan.spans.iter().map(|s| s.to).max() {
                if !marks.is_empty() && marks.iter().all(|m| *m < end) { marks.insert(end); }
            }
            let (Some(&first), Some(&last)) = (marks.first(), marks.last()) else { continue };
            let parent = lane_plan.parent.clone().unwrap_or_default();
            let parent_x = anchors.x_of(&parent);
            let label = arm.and_then(|(a, _)| body.arm_labels.get(&a.branch)?.get(a.index).cloned());
            // (Strokes are also cut where an interval of a leg drawn on the
            // lane starts or ends, as each observation's stretch.)
            // (And at the join of a branch the lane's legs pass, where the
            // join cell is observed.)
            let seams: BTreeSet<usize> = place.legs.iter().flat_map(|(leg, ivs)| ivs.iter().flat_map(|iv| [iv.from, iv.to])
                .filter(move |&r| lane_at(leg, r) == *lane))
                .chain(plan.values().filter_map(|b| b.join.filter(|&j| lane_at(&b.parent, j) == *lane)))
                // (and where the place's live state on the lane changes, D11)
                .chain(place.live.iter().filter(|(r, live)| lane_at(&live.leg, **r) == *lane
                    && place.live.get(&(**r - 1)).is_some_and(|prev| prev.state != live.state)).map(|(r, _)| *r))
                // (and where the loans it states change, sk1)
                .chain(loan_seams(body, &vd.state_table, &body_cols, place, rap, lane)).collect();
            // geoR (M2): the run-end contract, on what is painted. A stroke
            // ends at a mark of its lane (a dot, a fork or join port), or
            // goes on (another span from its row). A reference's stroke
            // that ends at no mark where the reference is dead on the lane
            // (its loan end said nowhere, D12) ends at its last use, the
            // lane's last mark before (D30.2: no stub past the last use).
            // Any other end at no mark is reported (`RV3_UNDRAWN_END`).
            let mut spans: Vec<crate::facts::draw_model::LaneSpan> = lane_plan.spans.clone();
            // (bk1 W6: a struct or tuple every field of which was moved out
            // holds nothing usable and nothing to drop (`let (a, b) = pair;`,
            // E0382 on any use of `pair`; MIR never drops it): its line ends
            // at the move, as 2.x's `trunk_ends_at_fields` ends it (D15/D29:
            // a line ends where its value ends). Its scope end is still a
            // dot.)
            if matches!(rap, ResourceAccessPoint::Struct(s) if !s.is_box) {
                spans.retain(|sp| sp.jump || sp.state.init != "partly"
                    || !stroke_cell(body, &vd.state_table, place, rap, &sp.leg, sp.from, &sp.state, &lane_of_cell, Some(&sp.leg), false, false)
                        .is_some_and(|obs| obs.cell.ok().is_some_and(|c| c.init == crate::facts::table::Init::Partly)
                            && titles::trunk_ends_at_fields(&vd.state_table, body.function, rap.name(), &|n| obs.related(n))));
            }
            {
                let dead_at = |row: usize| place.observations.iter().any(|(l, ps)| lane_at(l, row) == *lane
                    && ps.iter().find(|o| o.row >= row).is_some_and(|o| o.row == row && o.state.as_ref().is_some_and(|s| s.reference_live == Some(false))));
                let mut i = 0;
                while i < spans.len() {
                    let sp = spans[i].clone();
                    let goes_on = spans.iter().any(|n| n.from == sp.to) || marks.contains(&sp.to);
                    if !goes_on && !sp.jump && rap.is_ref() && sp.state.reference_live == Some(true) && dead_at(sp.to) {
                        // (Back along the stroke: the spans that run into it.)
                        let mut start = sp.from;
                        while let Some(p) = spans.iter().find(|p| !p.jump && p.to == start && p.state == sp.state && !marks.contains(&start)) { start = p.from; }
                        let cut = marks.range(start..sp.to).next_back().copied().unwrap_or(start);
                        if std::env::var_os("RV3_UNDRAWN_END").is_some() {
                            eprintln!("RV3_UNDRAWN_END\t{}\t{}\t{lane}\t{}\ttrimmed_to_last_use:{cut}", body.model.function, rap.name(), sp.to);
                        }
                        for p in spans.iter_mut().filter(|p| !p.jump && p.state == sp.state && p.from >= start && p.to <= sp.to) { p.to = p.to.min(cut); p.from = p.from.min(p.to); }
                        spans.retain(|p| p.from < p.to);
                        i = 0;
                        continue;
                    }
                    i += 1;
                }
                if std::env::var_os("RV3_UNDRAWN_END").is_some() {
                    // (An arm lane's stroke also meets its inactive stretch
                    // where a sibling arm's rows begin or end.)
                    let ports: BTreeSet<usize> = arm.map(|(_, b)| b.arms.iter().filter_map(|a| a.rows).flat_map(|(lo, hi)| [lo, hi]).collect()).unwrap_or_default();
                    let marks: BTreeSet<usize> = marks.union(&ports).copied().collect();
                    for sp in spans.iter().filter(|sp| !sp.jump && sp.from >= first && sp.to <= last) {
                        if !marks.contains(&sp.to) && !spans.iter().any(|n| n.from == sp.to) {
                            eprintln!("RV3_UNDRAWN_END\t{}\t{}\t{lane}\t{}\tend\t{}", body.model.function, rap.name(), sp.to, sp.sites.rules.join(","));
                        }
                        if !marks.contains(&sp.from) && !spans.iter().any(|n| n.to == sp.from) {
                            eprintln!("RV3_UNDRAWN_END\t{}\t{}\t{lane}\t{}\tstart\t{}", body.model.function, rap.name(), sp.from, sp.sites.rules.join(","));
                        }
                    }
                }
            }
            for span in &spans {
                let (from, to) = (span.from.max(first), span.to.min(last));
                if from >= to { continue; }
                // (Task A: every stroke of the run names the sites it is drawn from.)
                let span_ident = span_identity(body_ix, &span.sites);
                // D15: a runtime path's jump over rows that never run is drawn
                // beside them, not on them: out of the lane below the row it
                // leaves from, down past the rows, and back in above the row
                // it comes back on, in the state it carries.
                if span.jump {
                    // (Not from a dot that ends the place's scope.)
                    if at.get(&(lane.clone(), from)).is_some_and(|e| e.events.iter().any(|e| e.ends_with("go_out_of_scope"))
                        && !e.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param"))) { continue; }
                    let (Some((r1, row_y1)), Some((r2, row_y2))) = (y_of(from), y_of(to)) else { continue };
                    // (An arm's jump that starts at its fork or ends at its
                    // join leaves or rejoins the lane its branch leaves.)
                    let key = arm.map(|(a, _)| a.branch.clone()).unwrap_or_default();
                    let from_fork = arm.is_some() && fork == Some(from);
                    let to_join = arm.is_some_and(|(a, b)| b.arms.iter().any(|pa| pa.index == a.index && !pa.leaves_branch())) && join == Some(to);
                    // (geoR, D35 a: a `break` from an arm nested in a loop
                    // test's arm slants into that test's join port, on the
                    // lane the test leaves.)
                    let port = (span.sites.rules == ["break_port"]).then(|| plan.iter()
                        .find(|(k, b)| b.forks && b.join == Some(to) && leg_arms(lane).iter().any(|(bk, _)| bk == *k))).flatten()
                        .and_then(|(k, b)| Some((anchors.join.get(k).copied()?, anchors.x_of(b.lane.as_deref().unwrap_or("")))));
                    let y1 = if from_fork { anchors.fork.get(&key).copied().unwrap_or(row_y1) } else { stroke_end_y(lane, from, row_y1, true, span.sites.from.filter(|_| from == span.from)) };
                    let y2 = if let Some((py, _)) = port { py } else if to_join { anchors.join.get(&key).copied().unwrap_or(row_y2) } else { stroke_end_y(lane, to, row_y2, false, span.sites.to.filter(|_| to == span.to)) };
                    if y2 <= y1 + 2 * SLANT { continue; }
                    let (x_in, x_out) = (if from_fork { parent_x } else { x }, if let Some((_, px)) = port { px } else if to_join { parent_x } else { x });
                    if from_fork { fork_slanted.insert(lane.clone()); }
                    bottom = bottom.max(y2);
                    let state = &span.state;
                    let shown_state = state_of(rap, state);
                    // (D20: the state and the note are separate sentences.)
                    let base = stroke_title(body, vd, &body_cols, place, rap, lane, from, state, &shown_state, &lane_of_cell, Some(&span.leg), false, false, from + 1);
                    // (The rows it goes around are the dead regions' rows
                    // between its ends, not every row there: a block's
                    // closing row, where its `let` finishes, runs.)
                    let jumped: Vec<(usize, usize)> = body.dead_regions.iter()
                        .map(|r| (r.rows.0.max(from + 1), r.rows.1.min(to - 1))).filter(|(lo, hi)| lo <= hi)
                        .filter_map(|(lo, hi)| Some((*source_to_panel.get(&lo)?, *source_to_panel.get(&hi)?))).collect();
                    // (geoM: a `break`'s path, beside the code it skips.)
                    let note = if span.sites.rules == ["break"] || span.sites.rules == ["loop_exit"] || span.sites.rules == ["break_port"] {
                        if body.exits.get(&from).is_some_and(|e| e.iter().any(|x| matches!(x, Exit::BreakLoop | Exit::BreakBlock))) {
                            format!("This path leaves through the `break` at L{from} and goes on where the {} ends, without running the code in between.",
                                if span.sites.rules != ["break"] { "loop" } else { "block" })
                        } else { "This path leaves the loop at its head and goes on where the loop ends, without running the loop's body.".to_owned() }
                    } else if jumped.is_empty() { crate::svg_generator::hover_messages::jump_stroke_note(&[(from + 1, to - 1)]) }
                    else { crate::svg_generator::hover_messages::jump_stroke_note(&jumped) };
                    let title = format!("{}. {}", base.trim_end_matches('.'), note);
                    // (geoM: a `break`'s path is one path of a conditional,
                    // drawn beside the lane: a branch line, on the trunk too.)
                    let kind = if lane.is_empty() && span.sites.rules != ["break"] && span.sites.rules != ["loop_exit"] && span.sites.rules != ["break_port"] { rv_attrs::LINE } else { rv_attrs::BRANCH_LINE };
                    let jx = x + JUMP_DX;
                    for (x1, y1, x2, y2) in [(x_in, y1, jx, y1 + SLANT), (jx, y1 + SLANT, jx, y2 - SLANT), (jx, y2 - SLANT, x_out, y2)] {
                        if recording {
                            let lines = (rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(from), rv_attrs::line_of(r2, &vd.panel_lines).unwrap_or(to));
                            contract::stroke(&ctx, kind, lane, from, to, Some(state), &shown_state, lines, hash, None);
                        }
                        strokes.push(((x1, y1 as f64), (x2, y2 as f64)));
                        let rv = Rv::new(kind).state(&shown_state).var(rap.name()).rows(r1, r2).identity(&span_ident).attrs();
                        let mut line = VerticalLineData {
                            line_class: String::new(), hash, x1, x2, y1, y2,
                            title: title.clone(), opacity: 1.0, dasharray: "none".to_owned(),
                            rv: format!(" data-rv-leg=\"{lane}\" data-rv-jump=\"true\"{rv}"),
                        };
                        if lane.is_empty() {
                            append_line(&shown_state, &mut line, rap, data, output, registry);
                        } else {
                            arm_segments.entry(lane.clone()).or_default().push(layout::BranchSeg {
                                p1: (x1, y1 as f64), p2: (x2, y2 as f64), state: shown_state.clone(), title: line.title,
                                inactive_arm: None, own_row: false, rows: (r1, r2), provenance: format!(" data-rv-leg=\"{lane}\" data-rv-jump=\"true\"{span_ident}"),
                            });
                        }
                    }
                    drawn_spans.entry(lane.clone()).or_default().push((from, to));
                    continue;
                }
                let mut cuts: Vec<usize> = vec![from, to];
                // (A lender-write dot changes nothing of the place: its
                // stroke runs on through it, one stroke with one account.)
                let neutral = |m: usize| !seams.contains(&m) && neutral_marks.contains(&(lane.clone(), m))
                    && at.get(&(lane.clone(), m)).is_some_and(|e| e.events == ["write_through_ref"]);
                cuts.extend(marks.iter().copied().filter(|&m| !neutral(m)).chain(seams.iter().copied()).filter(|&m| m > from && m < to));
                cuts.sort_unstable();
                cuts.dedup();
                for piece in cuts.windows(2) {
                    let (p, q) = (piece[0], piece[1]);
                    // A line doesn't go on from a dot that ends its scope
                    // (unless the same dot gives it a new value).
                    if at.get(&(lane.clone(), p)).is_some_and(|e| e.events.iter().any(|e| e.ends_with("go_out_of_scope"))
                        && !e.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param"))) { continue; }
                    // (A dot that gives the place its value starts the line.)
                    let gives_value = at.get(&(lane.clone(), p)).is_some_and(|e|
                        e.events.iter().any(|e| matches!(*e, "acquire" | "copy" | "init_ref_param")));
                    let entering = span.arrival == Arrival::Fork && p == span.from;
                    let state = &span.state;
                    let (Some((r1, row_y1)), Some((r2, row_y2))) = (y_of(p), y_of(q)) else { continue };
                    // An arm's ends at its fork and join are slanted back to
                    // the lane it leaves.
                    // (Not where the run starts at its own port on the fork
                    // row: an effect on the arm's lane at the split, a pattern
                    // binding or a staged arm value. The stroke starts at that
                    // mark; the slant into it is the arm's entry edge, drawn
                    // in the state the arm is entered with, `entry_slants`.)
                    // (The run arrives at an observation of the arm's own
                    // route, `Arrival::Boundary`, on the arm's port in the
                    // fork row's band: not at the fork, `Arrival::Fork`.)
                    let own_port = p == span.from && span.arrival == Arrival::Boundary && anchors.dots.contains_key(&(lane.clone(), p));
                    let from_fork = arm.is_some() && fork == Some(p) && !own_port;
                    if from_fork { fork_slanted.insert(lane.clone()); }
                    // (An arm whose path leaves the branch never reaches the join.)
                    let to_join = arm.is_some_and(|(a, b)| b.arms.iter().any(|pa| pa.index == a.index && !pa.leaves_branch())) && join == Some(q);
                    let key = arm.map(|(a, _)| a.branch.clone()).unwrap_or_default();
                    let y1 = if from_fork { anchors.fork.get(&key).copied().unwrap_or(row_y1) } else { stroke_end_y(lane, p, row_y1, true, span.sites.from.filter(|_| p == span.from)) };
                    let y2 = if to_join { anchors.join.get(&key).copied().unwrap_or(row_y2) } else { stroke_end_y(lane, q, row_y2, false, span.sites.to.filter(|_| q == span.to)) };
                    if y2 <= y1 { continue; }
                    bottom = bottom.max(y2);
                    let shown_state = state_of(rap, state);
                    let kind = if lane.is_empty() { rv_attrs::LINE } else { rv_attrs::BRANCH_LINE };
                    // An arm's stroke is a branch line's `line` part, as the
                    // default draws it (the checks read arms by it).
                    // (Only where the stroke is one `<line>` carrying the
                    // attributes; a hollow or lent stroke's are on its group.)
                    let rv_in = |shown: &State, part: Option<&'static str>| {
                        let rv = Rv::new(kind).state(shown).var(rap.name()).rows(r1, r2).identity(&span_ident);
                        match part { Some(part) => rv.part(part).attrs(), None => rv.attrs() }
                    };
                    // The slants into and out of an arm's column end at its
                    // column's top and bottom; the column runs straight
                    // between them (and through each row's middle).
                    let mut parts: Vec<(f64, i64, f64, i64, String, Permission)> = Vec::new();
                    let mut top = y1;
                    let seg_title = || stroke_title(body, vd, &body_cols, place, rap, lane, p, state, &shown_state, &lane_of_cell, Some(&span.leg), entering, gives_value, q);
                    if from_fork {
                        // (S2: inside a staged `let` initializer the binding
                        // doesn't exist yet: the slant states the arm's value
                        // as the stroke does, never that the binding owns it.)
                        let staged = place.boundaries.iter().any(|o| o.staged.is_some_and(|sb| o.row <= p && p < sb.row));
                        // (A reference's slant says what its stroke says: its
                        // kind, what it allows and what it can refer to; an
                        // owner's, who keeps it borrowed on the stroke, sk1.)
                        let title = label.as_deref().map_or_else(&seg_title, |label| {
                            let path = crate::svg_generator::hover_messages::state_arm_split(label);
                            // (OWN.C3, OWN.C2, mf7: a maybe or partly moved state says
                            // why, or which part left, as its stroke does.)
                            // (OWN.C5: a closure's, what it captures, as its stroke does.)
                            if staged || rap.is_ref() || rap.is_closure() || state.init == "maybe" || state.partial { return format!("{path} {}", seg_title()); }
                            with_stroke_loans(body, &vd.state_table, &body_cols, place, rap, lane, p..q, state,
                                format!("{path} {}", fallback_permission_title(rap, state)))
                        });
                        top = anchors.top.get(lane).copied().unwrap_or(y1 + SLANT).clamp(y1, y2);
                        parts.push((parent_x, y1, x, top, title, state.clone()));
                    }
                    let bottom_y = if to_join { anchors.bottom.get(lane).copied().unwrap_or(y2 - SLANT).clamp(top, y2) } else { y2 };
                    // (G3: an arm's stroke beside a sibling arm's code, the
                    // stretch into a one-row arm from the row above it,
                    // names its path: the row doesn't show it.)
                    // (A sibling's code on the row: a one-row arm's, or a row
                    // inside its rows, not the brace row one arm ends and the
                    // next begins on.)
                    let beside_sibling = arm.is_some_and(|(a, b)| (p..q).any(|r| b.arms.iter()
                        .any(|s| s.index != a.index && s.rows.is_some_and(|(lo, hi)| lo == r && hi == r || lo < r && r < hi))));
                    let vertical_title = || match label.as_deref().filter(|l| beside_sibling && !l.is_empty()) {
                        Some(label) => format!("On the {} path: {}", styled_name_html(label), seg_title()),
                        None => seg_title(),
                    };
                    if bottom_y > top { parts.push((x, top, x, bottom_y, vertical_title(), state.clone())); }
                    // An arm's dot on its join row sits where the slant to
                    // the join starts: the slant shows the state that dot
                    // leaves, and there is none where it leaves no value
                    // (a one-line `else { take(s); }` moves s there).
                    let left = at.contains_key(&(lane.clone(), q)).then(|| place.legs.get(&span.leg)
                            .and_then(|ivs| ivs.iter().filter(|iv| iv.from == q).last()))
                        .flatten().map(|iv| iv.state.clone());
                    if to_join && left.as_ref().is_none_or(has_value) && !ends_at(&at, lane, q) {
                        let out = left.filter(has_value).unwrap_or_else(|| state.clone());
                        let out_title = || if out == *state { seg_title() } else {
                            stroke_title(body, vd, &body_cols, place, rap, lane, q, &out, &state_of(rap, &out), &lane_of_cell, None, false, false, q)
                        };
                        let title = match label.as_deref() {
                            // (with the state the dot left, where it changed)
                            Some(label) if out != *state => format!("{} {}", crate::svg_generator::hover_messages::state_arm_join(label), out_title()),
                            Some(label) => {
                                let path = crate::svg_generator::hover_messages::state_arm_join(label);
                                // (S2: not the binding's value or reference yet, before its `let` finishes:
                                // the arm's value, as its stroke says it.)
                                let staged = place.boundaries.iter().any(|b| b.staged.is_some_and(|sb| b.row <= p && p < sb.row));
                                let unnamed = out.partial && entry_join_maybe(body, &vd.state_table, place, rap, lane, p, &lane_of_cell);
                                if staged || rap.is_ref() || rap.is_closure() || out.init == "maybe" || out.partial && !unnamed { format!("{path} {}", seg_title()) } else {
                                    // (intK: after an entry join some way into which
                                    // leaves the place whole, a part may have been moved.)
                                    let held = if out.partial && entry_join_maybe(body, &vd.state_table, place, rap, lane, p, &lane_of_cell) {
                                        crate::svg_generator::hover_messages::state_unnamed_part(rap.name(), true)
                                    } else { fallback_permission_title(rap, &out) };
                                    with_stroke_loans(body, &vd.state_table, &body_cols, place, rap, lane, p..q, &out, format!("{path} {held}"))
                                }
                            },
                            None => out_title(),
                        };
                        parts.push((x, bottom_y, parent_x, y2, title, out));
                    }
                    // (An enum whose payload may have been moved out, `opt` after
                    // a `match` that moves it on one arm, is drawn as a value
                    // that may have been moved is: never in the owner's style,
                    // which says it holds its resource. A struct a field of
                    // which may have been moved keeps the owner's: it still
                    // owns its other fields; so does one whose stroke ends in
                    // a drop of what may be left, D5's drop flag.)
                    let maybe_part = !rap.is_ref() && !at.get(&(lane.clone(), q)).is_some_and(|e| e.drop) && stroke_cell(body, &vd.state_table, place, rap, lane, p, state, &lane_of_cell, Some(&span.leg), entering, gives_value)
                        .and_then(|o| o.cell.ok()).is_some_and(|c| c.init == crate::facts::table::Init::Partly && c.unnamed_maybe
                            || c.init == crate::facts::table::Init::Partly && c.parts.as_ref().is_none_or(|parts| parts.moved.is_empty() && parts.maybe.is_empty())
                                && entry_join_maybe(body, &vd.state_table, place, rap, lane, p, &lane_of_cell));
                    for (x1, y1, x2, y2, title, part_state) in parts {
                        let shown_part = if maybe_part && part_state == *state && part_state.partial { State::FullPrivilege { s: LineState::Uninit } } else { state_of(rap, &part_state) };
                        if recording {
                            let lines = (rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(p), rv_attrs::line_of(r2, &vd.panel_lines).unwrap_or(q));
                            contract::stroke(&ctx, kind, lane, p, q, Some(&part_state), &shown_part, lines, hash, None);
                        }
                        strokes.push(((x1, y1 as f64), (x2, y2 as f64)));
                        let line = VerticalLineData {
                            line_class: String::new(), hash, x1, x2, y1, y2,
                            title, opacity: 1.0, dasharray: "none".to_owned(),
                            rv: format!(" data-rv-leg=\"{lane}\"{}", rv_in(&shown_part, None)),
                        };
                        if lane.is_empty() {
                            trunk_lines.push((shown_part, line, (p, q)));
                        } else {
                            arm_segments.entry(lane.clone()).or_default().push(layout::BranchSeg {
                                p1: (x1, y1 as f64), p2: (x2, y2 as f64), state: shown_part, title: line.title,
                                inactive_arm: None, own_row: false, rows: (r1, r2), provenance: format!(" data-rv-leg=\"{lane}\"{span_ident}"),
                            });
                        }
                    }
                    drawn_spans.entry(lane.clone()).or_default().push((p, q));
                    if lane.is_empty() && rap.is_ref() {
                        trunk_runs.push((r1, y1, r2, y2, shown_state.clone(), p..q, span.sites.clone()));
                    }
                }
            }
        }
        // An arm with a dot on its fork row (a loan that ends on the switch
        // edge, ArmEntry) is entered in the branch's fork cell: the slant from
        // the fork to the top of the arm's lane, where that dot sits, when
        // the arm's own strokes don't start there.
        let mut entry_slants: BTreeSet<String> = BTreeSet::new();
        for (lane, row) in at.keys() {
            let Some(lane_plan) = place.plan.lanes.get(lane) else { continue };
            let Some(arm) = &lane_plan.arm else { continue };
            let Some(branch) = plan.get(&arm.branch) else { continue };
            if branch.fork != Some(*row) || fork_slanted.contains(lane) { continue; }
            // (What the slant carries: the route into this exact arm before
            // its first effect, else the branch's fork cell. A condition can
            // change the place after the fork's incoming snapshot, notably a
            // let-chain: on the switch edge that change has happened (y2).
            // The slant's state and its title come from this one cell.)
            let arm_entry = branch.arms.iter().find(|a| a.index == arm.index).and_then(|a| a.entry.as_ref());
            // (Drawn where the place enters the branch with a value. Where
            // the condition moved it before this arm's switch edge, the
            // slant's title says so and its stroke keeps the fork cell's
            // style, as before: a follow-up is a moved-state slant style.)
            let Some(fork_cell) = branch.fork_cell.clone().filter(has_value) else { continue };
            let entry = arm_entry.cloned().filter(has_value).unwrap_or(fork_cell);
            let (Some((r1, _)), Some(&y1), Some(&y2)) = (y_of(*row), anchors.fork.get(&arm.branch), anchors.top.get(lane)) else { continue };
            let parent = lane_plan.parent.clone().unwrap_or_default();
            let (px, x) = (anchors.x_of(&parent), anchors.x_of(lane));
            let shown_state = state_of(rap, &entry);
            let label = body.arm_labels.get(&arm.branch).and_then(|l| l.get(arm.index).cloned());
            // (S2: a branch inside a staged `let` initializer: the binding
            // doesn't exist yet, so the slant says what the arm's value is,
            // never that the binding owns it.)
            let staged = place.boundaries.iter().any(|o| o.staged.is_some_and(|sb| o.row <= *row && *row < sb.row))
                .then(|| stroke_title(body, vd, &body_cols, place, rap, lane, *row, &entry, &shown_state, &lane_of_cell, None, false, false, *row));
            let title = if let Some(staged) = staged {
                match label.as_deref() {
                    Some(label) => format!("{} {staged}", crate::svg_generator::hover_messages::state_arm_split(label)),
                    None => staged,
                }
            } else { label.as_deref().map_or_else(
                || arm_entry.filter(|state| !rap.is_ref() && matches!(state.init, "moved" | "unassigned")).map_or_else(
                    || stroke_title(body, vd, &body_cols, place, rap, &parent, *row, &entry, &shown_state, &lane_of_cell, None, false, false, *row),
                    |state| fallback_permission_title(rap, state),
                ),
                |label| {
                    let path = crate::svg_generator::hover_messages::state_arm_split(label);
                    // (sk1: a reference's slant says what its stroke says, with
                    // what the fork's reference refers to where the arm has no
                    // contents of its own yet.)
                    if rap.is_ref() {
                        let own = stroke_title(body, vd, &body_cols, place, rap, lane, *row, &entry, &shown_state, &lane_of_cell, None, false, false, *row);
                        let at_fork = reference_lenders_over(body, &vd.state_table, place, rap, lane, *row..*row + 1, &body_cols).is_none()
                            .then(|| reference_lenders_over(body, &vd.state_table, place, rap, &parent, *row..*row + 1, &body_cols)).flatten();
                        return match at_fork {
                            Some(ls) => format!("{path} {}. {}", own.trim_end_matches('.'), titles::reference_lender_title(rap, &ls)),
                            None => format!("{path} {own}"),
                        };
                    }
                    let path = match arm_entry {
                        Some(state) => format!("{path} {}", fallback_permission_title(rap, state)),
                        None => path,
                    };
                    // (The cell after the fork row alone, as the slant's own.)
                    with_stroke_loans(body, &vd.state_table, &body_cols, place, rap, lane, *row..*row, &entry, path)
                },
            ) };
            strokes.push(((px, y1 as f64), (x, y2 as f64)));
            if recording {
                let l = rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(*row);
                contract::stroke(&ctx, rv_attrs::BRANCH_LINE, lane, *row, *row, arm_entry.or(Some(&entry)), &shown_state, (l, l), hash, None);
            }
            // (From the branch's fork to the arm's dot on the fork row.)
            let fork_site = body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some(arm.branch.clone()), role: "fork", point: None },
                &crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: String::new() });
            let to = at.get(&(lane.clone(), *row)).and_then(|e| e.identity.sites.first().copied());
            let ident = span_identity(body_ix, &crate::facts::draw_model::SpanSites { from: fork_site, to, through: Vec::new(), rules: vec!["fork_cell"] });
            arm_segments.entry(lane.clone()).or_default().push(layout::BranchSeg {
                p1: (px, y1 as f64), p2: (x, y2 as f64), state: shown_state, title,
                inactive_arm: None, own_row: false, rows: (r1, r1), provenance: format!(" data-rv-leg=\"{lane}\" data-rv-incoming=\"true\"{ident}"),
            });
            entry_slants.insert(lane.clone());
        }
        // A forked arm whose path leaves (`return`, `break`, `?`) ends at its
        // exit row. Where nothing is said there (a `break` the place lives
        // on past), a stop bar marks that this arm never reaches the join.
        let mut exits_at: BTreeMap<String, usize> = BTreeMap::new();
        for b in place.boundaries.iter().filter(|b| b.structure == "fn_exit") {
            let lane = lane_at(&b.leg, b.row);
            if lane.is_empty() || b.leg.rsplit('/').next() != lane.rsplit('/').next() { continue; }
            let exit = exits_at.entry(lane).or_insert(b.row);
            *exit = (*exit).min(b.row);
        }
        // (And an arm that leaves through a `continue` or `break` written in
        // it, whose exit path's drops the model draws on the exit's row.
        // Not an arm another of whose paths reaches the join, a `?`'s
        // Continue path: the exit is the leaving path's, not the arm's.)
        // (D41: and an arm that leaves through a panic the student wrote,
        // `_ => unreachable!()`, with no exit keyword: where its path first
        // ends. Where the place has no stroke on that arm, the value a
        // `let` gets from its arms, the bar is the arm's only mark: the arm
        // runs, and never gives the place a value.)
        let mut bare_exits: BTreeSet<String> = BTreeSet::new();
        for (key, branch) in plan.iter().filter(|(key, _)| forked.contains(key)) {
            for arm in branch.arms.iter().filter(|a| a.leaves_branch()) {
                let lane = arm_lane(branch.lane.as_deref().unwrap_or(""), key, arm.index);
                let Some(row) = arm.exits.iter().min().or_else(|| arm.leaves.iter().min()).copied() else { continue };
                if arm.exits.is_empty() && drawn_spans.get(&lane).is_none_or(|spans| spans.is_empty()) { bare_exits.insert(lane.clone()); }
                let exit = exits_at.entry(lane).or_insert(row);
                *exit = (*exit).min(row);
            }
        }
        for (lane, &row) in &exits_at {
            if at.contains_key(&(lane.clone(), row)) { continue; }
            if !bare_exits.contains(lane) && !drawn_spans.get(lane).is_some_and(|spans| spans.iter().any(|&(_, q)| q == row)) { continue; }
            let Some((r, y)) = y_of(row) else { continue };
            let y = anchors.on_lane(lane, y);
            // (An arm that leaves through a panic, `unreachable!()`: it panics.)
            let other = body.exits.get(&row).is_none_or(|e| e.is_empty()) && !(bare_exits.contains(lane) && body.panic_rows.contains(&row));
            let title = crate::svg_generator::hover_messages::branch_never_reaches_merge(other);
            if recording { contract::stop_bar(&ctx, rv_attrs::line_of(r, &vd.panel_lines).unwrap_or(row), hash); }
            let entry = ensure_owner_entry(output, if data.is_struct_group { data.owner as i64 } else { -1 });
            let panel = if data.is_struct_group && data.is_member { &mut entry.1 } else { &mut entry.0 };
            // (Its identity: the path ends the arm leaves by, on this row.)
            let mut identity = MarkIdentity::default();
            for b in place.boundaries.iter().filter(|b| b.structure == "fn_exit" && b.row == row && lane_at(&b.leg, b.row) == *lane) {
                for s in &b.sites { identity.site(*s); }
            }
            if identity.sites.is_empty() { identity.origin("arm_exit"); }
            panel.dots.push_str(&render_stop_bar(rap.name(), hash, r, anchors.x_of(lane), y as f64, &title, &identity.attrs(body_ix)));
            painted.bars.push((anchors.x_of(lane), y as f64));
            bottom = bottom.max(y);
        }
        // The inactive stretches of each arm of a forked branch: between
        // the fork and the join, beside another arm's code (outside the
        // arm's own rows, and the branches nested in it, whose lanes own
        // their rows), where the arm's own strokes don't run, its column
        // is drawn dashed (the default's inactive arm segment). Before
        // the arm's own rows it holds what it enters the arm with, after
        // them what it leaves the arm with (nothing, where the arm moved
        // the value out or never gave it one).
        for key in &forked {
            let branch = &plan[*key];
            // (A branch whose arms all leave has no join: its region ends
            // with its arms' rows.)
            let end = branch.join.or_else(|| branch.arms.iter().filter_map(|a| a.rows.map(|(_, hi)| hi)).max());
            let (Some(fork), Some(join)) = (branch.fork, end) else { continue };
            let Some(&fork_y) = anchors.fork.get(*key) else { continue };
            let join_y = anchors.join.get(*key).copied();
            let parent = branch.lane.clone().unwrap_or_default();
            let parent_x = anchors.x_of(&parent);
            let labels = body.arm_labels.get(*key).cloned().unwrap_or_default();
            for arm in &branch.arms {
                let lane = arm_lane(&parent, key, arm.index);
                let x = anchors.x_of(&lane);
                let drawn = drawn_spans.get(&lane).cloned().unwrap_or_default();
                let mut covered = drawn.clone();
                // (An arm no path runs, `if true`'s `else`, runs none of its
                // rows: it is inactive throughout.)
                let rows = arm.rows.filter(|_| arm.observed);
                covered.extend(rows.map(|(lo, hi)| (lo.max(fork), hi.min(join))).filter(|(lo, hi)| lo < hi));
                covered.extend(dividing(plan, &lane).into_iter().filter_map(|(_, n)| Some((n.fork?, n.join?))));
                covered.sort_unstable();
                let mut gaps = Vec::new();
                let mut at_row = fork;
                for (p, q) in covered.iter().copied().filter(|&(_, q)| q > fork) {
                    if p > at_row { gaps.push((at_row, p.min(join))); }
                    at_row = at_row.max(q);
                }
                if at_row < join { gaps.push((at_row, join)); }
                // (An arm that leaves never reaches the join: nothing is
                // drawn for it past its own last stroke; its line ends at
                // its last dot or at its exit's stop bar.)
                if exits_at.contains_key(&lane) {
                    if let Some(done) = drawn.iter().map(|&(_, q)| q).filter(|&q| q > fork).max() {
                        gaps.retain(|&(from, _)| from < done);
                    }
                }
                // Where the arm's own rows are: HIR's, else its strokes'.
                let own = rows.or_else(|| Some((drawn.iter().map(|&(p, _)| p).min()?, drawn.iter().map(|&(_, q)| q).max()?)));
                let entry = inactive_entry(place, branch, arm);
                // (Where the table has no cell on the arm's edge into the
                // join, the model's run along that edge says what it holds,
                // task B2's `exit`.)
                let exit = arm.exit.clone().filter(has_value).or_else(|| place.plan.lanes.get(&lane)
                    .and_then(|l| l.spans.iter().rfind(|sp| sp.sites.rules.contains(&"exit"))).map(|sp| sp.state.clone()).filter(has_value));
                let label = labels.get(arm.index).cloned().unwrap_or_default();
                // (A stretch around the arm's own rows, a one-row arm's:
                // before them, and after.)
                let stretches: Vec<(usize, usize, Option<Permission>)> = gaps.into_iter().flat_map(|(p, q)| match own {
                    Some((lo, hi)) => vec![(p, q.min(lo), entry.clone()), (p.max(hi), q, exit.clone())],
                    // (An arm with no rows of its own, an implicit `else`:
                    // past its edge's effects, at its top.)
                    None => vec![(p, q, arm.entry.clone().filter(has_value).or_else(|| entry.clone()))],
                }).filter(|(p, q, _)| p < q).collect();
                // geoR (M2): inactive padding starts and ends only at a
                // registered port: the branch's fork or join, or the arm's
                // own stroke or dot on that row. Nothing is padded past a
                // dot that ends the place on the arm's path (its drop, its
                // scope end): the place has no value there.
                let ended_at = (fork..=join).find(|&r| ends_at(&at, &lane, r));
                // (Or another such stretch of the arm's that it meets: kept
                // until every one left reaches ports at both ends.)
                let mut kept: Vec<(usize, usize, Option<Permission>)> = stretches.into_iter()
                    .filter(|(p, _, state)| state.is_some() && ended_at.is_none_or(|e| *p < e)).collect();
                loop {
                    let port = |r: usize, start: bool, kept: &[(usize, usize, Option<Permission>)]| at.contains_key(&(lane.clone(), r))
                        || drawn.iter().any(|&(a, b)| if start { b == r } else { a == r })
                        || kept.iter().any(|&(a, b, _)| if start { b == r } else { a == r });
                    let before = kept.len();
                    let snapshot = kept.clone();
                    kept.retain(|(p, q, _)| {
                        let ok = (*p == fork || port(*p, true, &snapshot)) && (*q == join || port(*q, false, &snapshot));
                        if !ok && std::env::var_os("RV3_UNDRAWN_END").is_some() {
                            eprintln!("RV3_UNDRAWN_END\t{}\t{}\t{lane}\t{p}..{q}\tinactive_stretch", body.model.function, rap.name());
                        }
                        ok
                    });
                    if kept.len() == before { break; }
                }
                for (p, q, state) in kept {
                    let Some(state) = state else { continue };
                    let gray = match state_of(rap, &state) {
                        State::PartialPrivilege { .. } => State::PartialPrivilege { s: LineState::Gray },
                        _ => State::FullPrivilege { s: LineState::Gray },
                    };
                    let (Some((r1, y1)), Some((r2, y2))) = (y_of(p), y_of(q)) else { continue };
                    if y2 <= y1 { continue; }
                    if recording {
                        let lines = (rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(p), rv_attrs::line_of(r2, &vd.panel_lines).unwrap_or(q));
                        let inactive = (!label.is_empty()).then_some(label.as_str());
                        contract::stroke(&ctx, rv_attrs::BRANCH_LINE, &lane, p, q, Some(&state), &gray, lines, hash, inactive);
                    }
                    let title = if label.is_empty() {
                        let entry_state = state_of(rap, &state);
                        stroke_title(body, vd, &body_cols, place, rap, &parent, fork, &state, &entry_state, &lane_of_cell, None, false, false, fork)
                    }
                        // Single mode draws no hover underlines, so the
                        // stroke never points at "the underlined code".
                        else { crate::svg_generator::hover_messages::state_inactive_arm_unlit(&label) };
                    // Slanted in from the fork, out to the join, vertical on
                    // the arm's column between.
                    let top = if p == fork { anchors.top.get(&lane).copied().unwrap_or(fork_y) } else { anchors.on_lane(&lane, y1) };
                    // (Not into a join the arm's scope end on the join row
                    // ends it before.)
                    let to_join = join_y.filter(|_| q == join && !ends_at(&at, &lane, join));
                    let low = match to_join { Some(join_y) => anchors.bottom.get(&lane).copied().unwrap_or(join_y), None => anchors.on_lane(&lane, y2) };
                    let mut segments = Vec::new();
                    // (An arm entered on a dot of its own already has its
                    // entry slant, in the state it entered with.)
                    if p == fork && !entry_slants.contains(&lane) { segments.push((parent_x, fork_y, x, top)); }
                    if low > top { segments.push((x, top, x, low)); }
                    if let Some(join_y) = to_join { segments.push((x, low, parent_x, join_y)); }
                    // (An inactive stretch renders the branch's control edges:
                    // from its fork, into its join, where it reaches them.)
                    let route = crate::facts::draw_model::sites::Route { raw: Vec::new(), drawn: String::new() };
                    let control = |role| body.model.sites.find(place.place_ix, SiteOrigin::Control { branch: Some((*key).clone()), role, point: None }, &route);
                    let ident = span_identity(body_ix, &crate::facts::draw_model::SpanSites {
                        from: (p == fork).then(|| control("fork")).flatten(), to: to_join.and_then(|_| control("join")), through: Vec::new(), rules: vec!["inactive_arm"] });
                    for (sx, sy, ex, ey) in segments {
                        strokes.push(((sx, sy as f64), (ex, ey as f64)));
                        arm_segments.entry(lane.clone()).or_default().push(layout::BranchSeg {
                            p1: (sx, sy as f64), p2: (ex, ey as f64), state: gray.clone(), title: title.clone(),
                            inactive_arm: None, own_row: false, rows: (r1, r2), provenance: format!(" data-rv-leg=\"{lane}\"{ident}"),
                        });
                    }
                    bottom = bottom.max(y2);
                }
            }
        }
        // N2 (answer 4): each region of code that never runs gets one note
        // on this column, on the stroke beside it: one that runs past the
        // region's last row (overlapping it most), else one that ends on
        // the row above it. (A mark names no row past its own, G6: the
        // latter says "the code just below". A stroke already describing
        // the checked path says it never runs.)
        for region in &body.dead_regions {
            let (a, b) = region.rows;
            let overlap = |(p, q): (usize, usize)| q.min(b) as i64 - p.max(a) as i64;
            // (trunk stroke index, or arm lane and display rows)
            let mut best: Option<((bool, i64, usize), Result<usize, (String, (usize, usize))>)> = None;
            let mut consider = |rows: (usize, usize), target: Result<usize, (String, (usize, usize))>| {
                let (p, q) = rows;
                let past = p <= b + 1 && q >= b;
                if !past && q + 1 != a { return; }
                let key = (!past, -overlap(rows), p);
                if best.as_ref().is_none_or(|(k, _)| key < *k) { best = Some((key, target)); }
            };
            for (i, (_, _, rows)) in trunk_lines.iter().enumerate() { consider(*rows, Ok(i)); }
            for (lane, segs) in &arm_segments {
                for seg in segs { consider((source_line(seg.rows.0), source_line(seg.rows.1)), Err((lane.clone(), seg.rows))); }
            }
            let Some(((below, ..), target)) = best else { continue };
            let Some(note) = dead_region_note(region, &source_to_panel, !below, region_owner(bodies, body, region)) else { continue };
            noted_regions.insert((body.function.body.index, region.rows));
            let add = |title: &mut String| if !title.starts_with(titles::CHECKED_PATH_TOOLTIP) && !title.contains(&note) {
                title.push_str(&format!("&lt;br&gt;{note}"));
            };
            match target {
                Ok(i) => add(&mut trunk_lines[i].1.title),
                Err((lane, rows)) => for seg in arm_segments.get_mut(&lane).into_iter().flatten().filter(|s| s.rows == rows) { add(&mut seg.title); },
            }
        }
        for (shown, mut line, _) in trunk_lines {
            append_line(&shown, &mut line, rap, data, output, registry);
        }
        let prep_ends: Vec<(String, usize, usize)> = prep_strokes.iter().map(|(l, p, q, _)| (l.clone(), *p, *q)).collect();
        for (lane, from, to, title) in prep_strokes {
            let (Some((r1, row_y1)), Some((r2, row_y2))) = (y_of(from), y_of(to)) else { continue };
            let (y1, y2) = (stroke_end_y(&lane, from, row_y1, true, None), stroke_end_y(&lane, to, row_y2, false, None));
            if y2 <= y1 { continue; }
            let x = anchors.x_of(&lane);
            let shown = State::FullPrivilege { s: LineState::Uninit };
            strokes.push(((x, y1 as f64), (x, y2 as f64)));
            let rv = Rv::new(rv_attrs::LINE).state(&shown).var(rap.name()).rows(r1, r2).attrs();
            let mut line = VerticalLineData { line_class: String::new(), hash, x1: x, x2: x, y1, y2, title,
                opacity: 1.0, dasharray: "none".to_owned(), rv: format!(" data-rv-leg=\"{lane}\" data-rv-prep=\"true\"{rv}") };
            append_line(&shown, &mut line, rap, data, output, registry);
            bottom = bottom.max(y2);
        }
        // Paint complete arm runs with the shared geometry primitive. All
        // pieces keep their model cell and title; contiguous hollow pieces
        // receive bevels at their corners and share a hover region.
        for (lane, mut segments) in arm_segments {
            painted.branch_cols.extend(segments.iter().filter(|s| (s.p1.0 - s.p2.0).abs() <= 0.5).map(|s| (s.p1, s.p2)));
            let arm = place.plan.lanes[&lane].arm.as_ref().expect("an arm lane");
            let branch = &plan[&arm.branch];
            let own = branch.arms.iter().find(|a| a.index == arm.index).expect("a reserved arm");
            segments.sort_by(|a, b| a.p1.1.total_cmp(&b.p1.1).then(a.p2.1.total_cmp(&b.p2.1)));
            let own_y = own.rows.and_then(|(lo, hi)| Some((y_of(lo)?.1 as f64, y_of(hi)?.1 as f64)));
            let stop_at = exits_at.get(&lane).filter(|&&row| !at.contains_key(&(lane.clone(), row)))
                .and_then(|&row| Some((anchors.x_of(&lane), anchors.on_lane(&lane, y_of(row)?.1) as f64)));
            let paint = layout::ArmPaint {
                rap, hash, branch: arm.branch.parse().expect("model HIR local id"), arm: arm.index, own_y,
                split_row: branch.fork.and_then(|row| y_of(row)).map_or(0.0, |(_, y)| y as f64),
                row_lines: Some(&vd.row_lines), stop_at, unreachable: false,
            };
            let svg = layout::paint_arm(&paint, &segments, &format!(" data-rv-leg=\"{lane}\""), "");
            let entry = ensure_owner_entry(output, if data.is_struct_group { data.owner as i64 } else { -1 });
            let panel = if data.is_struct_group && data.is_member { &mut entry.1 } else { &mut entry.0 };
            panel.timelines.push_str(&svg);
        }
        // A reference's bracket spans each run of its live trunk strokes.
        type Run = (usize, i64, usize, i64, State, std::ops::Range<usize>, crate::facts::draw_model::SpanSites);
        let mut run: Option<Run> = None;
        let mut flush = |run: Option<Run>, output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>| {
            let Some((r1, y1, r2, y2, state, rows, sites)) = run else { return };
            if y2 - y1 < LINE_SPACE as i64 { return; }
            // A bracket describes its entire run, including repoints: what
            // the reference can refer to on any of its strokes' rows
            // (unknown on any row: unknown for the span).
            let lenders = reference_lenders_over(body, &vd.state_table, place, rap, "", rows, &body_cols);
            if recording {
                let lines = (rv_attrs::line_of(r1, &vd.panel_lines).unwrap_or(r1), rv_attrs::line_of(r2, &vd.panel_lines).unwrap_or(r2));
                let rows = (source_line(r1), source_line(r2));
                contract::stroke(&ctx, rv_attrs::BRACKET, "", rows.0, rows.1, None, &state, lines, hash, None);
            }
            append_reference_bracket(output, registry, &mut painted.brackets, vd, &[], rap, data, (r1, r2), (y1, y2), &state,
                lenders.as_ref().map(|ls| titles::reference_lender_title(rap, ls)).as_deref(), &span_identity(body_ix, &sites));
        };
        for (r1, y1, r2, y2, state, rows, sites) in std::mem::take(&mut trunk_runs) {
            match &mut run {
                Some((_, _, end_r, end_y, st, sources, all_sites)) if *end_y == y1 && std::mem::discriminant(st) == std::mem::discriminant(&state) => {
                    *end_r = r2; *end_y = y2;
                    // (A bracket runs from its first stroke's site to its last's.)
                    for s in all_sites.to.into_iter().chain(sites.from).chain(sites.through.iter().copied()) {
                        if Some(s) != all_sites.from && !all_sites.through.contains(&s) { all_sites.through.push(s); }
                    }
                    all_sites.to = sites.to;
                    all_sites.through.retain(|s| Some(*s) != all_sites.to);
                    for r in &sites.rules { if !all_sites.rules.contains(r) { all_sites.rules.push(r); } }
                    sources.end = rows.end;
                }
                _ => { flush(run.take(), output); run = Some((r1, y1, r2, y2, state, rows, sites)); }
            }
        }
        flush(run.take(), output);
        // lfF: a scope end on a path that leaves early (a `return`, a `?`),
        // with nothing dropped, that no stroke of its lane reaches and that
        // isn't its lane's last mark (the lane goes on below it, on the
        // path that didn't leave): a dot there would float in the column
        // between its line's end and its last mark. It isn't drawn; what it
        // says goes on the lane's mark above it, the line's end, "At L<n>:
        // …" (D46.1). (A column's own last mark, its scope end after its
        // line ended at a last use, stays a lone dot, as rv3 draws it.)
        let scope_only = |e: &DotEntry| !e.drop && e.mark.is_none() && !e.events.is_empty()
            && e.events.iter().all(|ev| matches!(*ev, "ref_go_out_of_scope" | "owner_go_out_of_scope" | "exit_path_scope_end"));
        let reached = |lane: &String, row: usize| drawn_spans.get(lane).is_some_and(|spans| spans.iter().any(|&(p, q)| p <= row && row <= q))
            || prep_ends.iter().any(|(l, p, q)| l == lane && (*p == row || *q == row));
        // (The scope end is on a written exit's route, a `return`, `?`,
        // `break` or `continue` leaving on that row; and the lane's later
        // mark is on a row that runs: where code after the exit never runs,
        // the exit's dot is the column's last mark at runtime.)
        let exit_route = |lane: &String, row: usize| place.boundaries.iter().any(|o| o.row == row && o.structure == "fn_exit"
            && o.route.as_ref().is_some_and(|r| r.kind.is_some()) && mark_lane(plan, o) == *lane);
        let dead = |row: usize| body.dead_regions.iter().any(|region| (region.rows.0..=region.rows.1).contains(&row));
        // (And the row has another home for what it says, D46: a mark of
        // another drawn column that acts there, or that column's line across
        // the row; never a new function-header label.)
        let ix = body.function.body.index;
        let other_home = |row: usize| body.model.places.iter().any(|(name, p)| name != rap.name()
            && shown(name).is_some_and(|n| columns.contains_key(&(ix, n)))
            && (p.boundaries.iter().any(|o| o.row == row && o.selection.is_dot()
                    && o.effects.iter().any(|e| !matches!(e, Fx::ScopeEnd | Fx::StorageDead | Fx::Drop)))
                // (a drop where its line arrives, or its line drawn on through
                // the row: a stroke runs between two marks of its own)
                || p.plan.lanes.values().any(|l| l.spans.iter().any(|sp| has_value(&sp.state) && sp.from < row && row <= sp.to
                    && p.boundaries.iter().any(|o| o.row == sp.from && o.selection.is_dot())
                    && p.boundaries.iter().any(|o| o.row == sp.to && o.selection.is_dot()
                        && (row < sp.to || !o.drops.is_empty() || o.effects.contains(&Fx::Drop)))))));
        let floating: Vec<((String, usize), (String, usize))> = at.iter()
            .filter(|((lane, row), e)| scope_only(e) && !reached(lane, *row) && exit_route(lane, *row) && other_home(*row)
                && at.keys().any(|(l, r)| l == lane && r > row && !(*row + 1..=*r).any(&dead)))
            .filter_map(|((lane, row), _)| {
                let above = at.keys().filter(|(l, r)| l == lane && r < row).map(|(_, r)| *r).max()?;
                Some(((lane.clone(), *row), (lane.clone(), above)))
            }).collect();
        for (from, to) in floating {
            let Some(moved) = at.remove(&from) else { continue };
            if census {
                for t in &moved.identity.effects { eprintln!("RV3_ORIGIN\t{}\t{}\t{}\t{}\t{t}\tmoved:floating_exit_scope_end\t{}", body.model.function, rap.name(), from.1, from.0, sites_token(body_ix, &moved.identity.sites)); }
            }
            // (Its clauses are statements about its own row, G6: they take
            // D44/D46's homes there, `floating_ends`, as a temporary's drop
            // does. The column's mark above keeps the exit ends they state,
            // so they aren't stated twice.)
            floating_ends.push((body.function.body.index, from.1, rap.name().clone(), moved.lines, moved.identity));
            let Some(target) = at.get_mut(&to) else { continue };
            for end in moved.stated_ends { if !target.stated_ends.contains(&end) { target.stated_ends.push(end); } }
        }
        let (owner_key, is_member) = if data.is_struct_group { (data.owner as i64, data.is_member) } else { (-1, false) };
        for (key, store) in std::mem::take(&mut slot_stores) {
            if let Some(entry) = at.get_mut(&key) {
                // An existing init/reassignment sentence already states
                // the store; it does not state the new reference's lender.
                for line in store { entry.add_line(line, None); }
            }
        }
        for ((leg, row), DotEntry { mut events, mut lines, mut keys, drop, mark, at: locations, projected_access, identity, marks, stated_ends, scope_legs, .. }) in at {
            let drop = drop || exit_drops.get(&(leg.clone(), row)).is_some_and(|ends| ends.iter().any(|e| stated_ends.contains(e)));
            // Task C: scope ends of two arms the dot's lane doesn't divide
            // (an `if let` chain's failed test and its body, both drawn on
            // the trunk) that say different things: each is stated on its
            // own path (G3), by its leg's arm.
            if scope_legs.iter().map(|(l, _)| l).collect::<BTreeSet<_>>().len() > 1 && scope_legs.iter().all(|(l, _)| !l.is_empty()) {
                for (leg, own) in &scope_legs {
                    let label = leg_arms(leg).into_iter().rev().find_map(|(branch, arm)| body.arm_labels.get(&branch)?.get(arm).cloned());
                    let Some(label) = label else { continue };
                    for text in own {
                        let shared = scope_legs.iter().any(|(other, theirs)| other != leg && theirs.contains(text));
                        if shared || text.starts_with("If ") || text.starts_with("On ") { continue; }
                        if let Some(line) = lines.iter_mut().find(|l| *l == text) {
                            // (The prefix names the path: a shared dot's "(on
                            // the Else path)" suffix would say it twice.)
                            let bare = text.rsplit_once(" (on ").filter(|(_, tail)| tail.ends_with(')')).map_or(text.as_str(), |(head, _)| head);
                            *line = format!("On the {} path, {}", crate::svg_generator::hover_messages::escape_tooltip_name(&label), lower_first(bare));
                        }
                    }
                }
            }
            if census && y_of(row).is_none() {
                for t in &identity.effects { eprintln!("RV3_ORIGIN\t{}\t{}\t{row}\t{leg}\t{t}\tskipped:no_display_row\t{}", body.model.function, rap.name(), sites_token(body_ix, &identity.sites)); }
            }
            let x = anchors.x_of(&leg) as i64;
            // A change the facts don't explain is only stated on a dot
            // that has nothing else to say.
            if events.len() > 1 {
                if let Some(i) = events.iter().position(|e| *e == "unexplained") {
                    events.remove(i);
                    let unexplained = format!("{}'s access changes here", styled_name_html(rap.name()));
                    if let Some(i) = lines.iter().position(|l| *l == unexplained) { lines.remove(i); keys.remove(i); }
                    // (Said with its reason, the part's own clause stays.)
                }
            }
            // A clause another clause of the mark already states in full
            // (two boundaries' "s goes out of scope", one of which says
            // what is dropped) is a repeat (G4).
            // (Each kept clause keeps its `LineKey`.)
            let full = lines.clone();
            let repeat = |l: &String| full.iter().any(|m| m.len() > l.len() && m.starts_with(l.as_str())
                && matches!(m.as_bytes()[l.len()], b'.' | b';'));
            keys = lines.iter().zip(keys).filter(|(l, _)| !repeat(l)).map(|(_, k)| k).collect();
            lines.retain(|l| !repeat(l));
            let Some((r, row_y)) = y_of(row) else { continue };
            if recording {
                let line = rv_attrs::line_of(r, &vd.panel_lines).unwrap_or(row);
                contract::dot(&ctx, &leg, row, line, hash, &events, &locations,
                    members.get(&(leg.clone(), row)).map_or(&[][..], Vec::as_slice));
            }
            // A fork or join dot at its branch's anchor; an arm's other dot
            // on its fork row at the top of the arm's column (the end of
            // the slant from the fork), on its join row at the bottom.
            let y = anchors.dots.get(&(leg.clone(), row)).copied().unwrap_or_else(|| anchors.dot_port(&leg, row_y, &mark));
            bottom = bottom.max(y + 5);
            col_dots.entry((body.function.body.index, rap.name().clone(), row_y)).or_default().push((x, y));
            dot_points.push((x, y));
            painted.dots.push((hash, x, y));
            let exit_conditions = ctx.exit_conditions.borrow().iter().filter(|(at, _)| locations.contains(*at)).map(|(at, c)| (*at, c.clone())).collect();
            // (Task A: the scope ends the dot's clauses state, by their
            // own MIR occurrences.)
            let mut identity = identity;
            for end in &stated_ends {
                for &local in &place.locals { identity.extend(&scope_end_identity(&body.model, local, end)); }
            }
            if census {
                for t in &identity.effects { eprintln!("RV3_ORIGIN\t{}\t{}\t{row}\t{leg}\t{t}\tpainted\t{}", body.model.function, rap.name(), sites_token(body_ix, &identity.sites)); }
                eprintln!("RV3_MARK\tdot\t{}\t{}\t{row}\t{leg}\tsites={}\teffects={}\tloans={}\tmarks={}\torigins={}\tevents={}\ttokens={}\tlocals={}", body.model.function, rap.name(),
                    identity.sites.len(), identity.effects.len(), identity.loans.len(), marks.len(), identity.origins.join(","),
                    events.join(","), identity.effects.join(" "), place.locals.iter().map(|l| l.as_usize().to_string()).collect::<Vec<_>>().join(","));
            }
            pending_dots.push(SingleDot {
                projected_access,
                body: body.function.body.index,
                locals: place.locals.clone(),
                at: locations,
                hash,
                x,
                y,
                owner_key,
                is_member,
                var: rap.name().clone(),
                row: r,
                events,
                lines,
                keys,
                drop,
                notes: Vec::new(),
                never_initialized: false,
                dead: body.dead_regions.iter().any(|region| (region.rows.0..=region.rows.1).contains(&row)),
                stated_ends,
                exit_conditions,
                identity,
                drops: members.get(&(leg.clone(), row)).into_iter().flatten().flat_map(|b| b.drops.iter().cloned()).collect(),
            });
        }
    }
    // The model's arrows, before the statements are homed: D46 puts a
    // statement on a call's mark on its row (`logos`), and D43's results
    // with no receiving mark on their row (`unhomed`) take D46's homes.
    // (Arrows end at dots and the columns' strokes, both drawn by now.)
    let mut arrows = model_arrow_events(bodies, vd, &columns, &|row| y_of(row), &col_dots, &site_dots);
    let mut logo_notes = std::mem::take(&mut arrows.logo_notes);
    // D58.1: the statements no mark of their function's row and no call's
    // ƒ there carries, for homes once every body's marks are placed.
    let mut unplaced: Vec<Unplaced> = Vec::new();
    // (RV3_CONTRACT: where each such call result went.)
    let mut result_homes: BTreeMap<(rustc_hir::def_id::DefIndex, Arrow), contract::Home> = BTreeMap::new();
    // A temporary has a MIR identity but usually no displayed column (D7).
    // G4 permits its destructor on a neighbouring mark at the fact's row.
    // If the row has no dot, give the statement its own note in the margin;
    // do not manufacture an owner or extend any variable's lifetime.
    for body in bodies {
        let mut scope_notes: BTreeMap<(usize, String), Vec<String>> = BTreeMap::new();
        // (D44: the drop records each note statement states, so their
        // census targets follow the statement to the mark it goes on.)
        let mut note_drops: BTreeMap<(usize, String, String), Vec<crate::facts::draw_model::EffectId>> = BTreeMap::new();
        // (D53: the transfers each statement note states.)
        let mut d53_statements: BTreeMap<(usize, String, String), Vec<crate::facts::draw_model::EffectId>> = BTreeMap::new();
        // (tr3: the transfers a `?`'s statement states, by row and text.)
        let mut try_transports: BTreeMap<(usize, String), Vec<crate::facts::draw_model::transfers::Transfer>> = BTreeMap::new();
        // (Task A: each margin note's effects.)
        let mut note_identity: BTreeMap<(usize, String), MarkIdentity> = BTreeMap::new();
        let mut scope_targets = Vec::new();
        for (local, name, end) in &body.drops.scope_notes {
            let Some((display_row, _)) = y_of(end.row) else { continue };
            // (R3: an end a left-out mark stated is its exit fold's.)
            if exit_folds.iter().any(|f| f.body == body.function.body.index && f.name == *name && f.ends.contains(end)) { continue; }
            // (An exit taken before the binding's `let` finishes, `let n =
            // match … { Err(_) => continue }`: the binding never existed
            // on that path, so it has no scope to leave there.)
            if body.model.places.get(name).is_some_and(|p| p.boundaries.iter()
                .any(|b| b.unbound && b.at.is_some_and(|at| end.effect_locations.contains(&at)))) { continue; }
            // The place's dot stating this end's MIR effect, else its dot
            // on the end's row.
            let column = |d: &&SingleDot| d.body == body.function.body.index && d.locals.contains(local) && d.var == *name;
            let dot = pending_dots.iter().position(|d| column(&d) && end.effect_locations.iter().any(|l| d.at.contains(l)))
                .or_else(|| pending_dots.iter().position(|d| column(&d) && d.row == display_row));
            // The existing triangle already states a whole-value drop, and
            // an exit dot states its own scope end, also when a shared
            // cleanup anchors it on another row.
            if let Some(d) = pending_dots.iter().filter(column).find(|d| d.stated_ends.contains(end)
                || (d.row == display_row || end.effect_locations.iter().any(|l| d.at.contains(l))) && d.drop
                    && end.effect == crate::facts::schema::ScopeDrop::Whole) {
                scope_targets.push((*local, name.clone(), end.clone(), rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(end.row), None));
                continue;
            }
            let text = scope::scope_text(name, end, body.drops.generic(Some(*local)));
            let split = body.tests_split(body.drops.scope_notes.iter().filter(|(l, n, e)| l == local && n == name && e.row == end.row && e.site == end.site).map(|(_, _, e)| e));
            let text = match end.site.and_then(|_| body.exits.get(&end.row)).map(Vec::as_slice) {
                Some([exit]) => format!("{}, {}", body.with_exit_test(body.exit_words_at(end.site.and_then(|s| body.exit_positions.get(&s).copied()), *source_to_panel.get(&end.row).unwrap_or(&end.row))
                    .unwrap_or_else(|| exit.condition(*source_to_panel.get(&end.row).unwrap_or(&end.row))), end, split), lower_first(&text)),
                // (fx8: the cleanup of an exit written on another row.)
                _ => match end.site.and_then(|site| body.exit_positions.get(&site)).and_then(|(row, _)| match body.exits.get(row).map(Vec::as_slice) {
                    Some([exit]) => exit.path_words(*source_to_panel.get(row).unwrap_or(row)),
                    _ => None,
                }) {
                    Some(path) => format!("{path}, {}", lower_first(&text)),
                    None => format!("{ON_THIS_PATH}{}", lower_first(&text)),
                },
            };
            let identity = scope_end_identity(&body.model, *local, end);
            let line_key = end.effect_locations.iter().map(|&at| { let (x, y) = body.model.exec_key(at); (x, y, 2) }).min();
            if let Some(index) = dot {
                append_drop_note(&mut pending_dots, index, &text, &identity, line_key);
                let d = &pending_dots[index];
                if contract::enabled() {
                    // (Each coincident copy the note reached, `append_drop_note`.)
                    let key = (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y);
                    for c in pending_dots.iter().filter(|c| (c.body, c.locals.clone(), c.hash, c.row, c.x, c.y) == key) {
                        contract::scope_end_stated(&c.var, rv_attrs::line_of(c.row, &vd.panel_lines).unwrap_or(end.row), c.hash, &c.at);
                    }
                }
                scope_targets.push((*local, name.clone(), end.clone(), rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(end.row), None));
            } else {
                let lines = scope_notes.entry((end.row, name.clone())).or_default();
                if !lines.contains(&text) { lines.push(text.clone()); }
                note_identity.entry((end.row, name.clone())).or_default().extend(&identity);
                // (The statement's own text: the drops it folds follow it
                // to its home, `note_drops`.)
                scope_targets.push((*local, name.clone(), end.clone(), rv_attrs::line_of(display_row, &vd.panel_lines).unwrap_or(end.row), Some(text)));
            }
        }
        // One reconciliation path for named, projected and temporary drops.
        // The selected column is a compiler-place prefix; a hidden subject
        // gets its own statement note. No same-row variable lends identity.
        for drop in &body.model.drop_records {
            if drop.how == "nothing_to_drop" { continue; }
            // (Task A: the mark stating this drop carries its own effect.)
            let mut identity = MarkIdentity::default();
            identity.effect(effect_token(&drop.id));
            let Some((display_row, _)) = y_of(drop.row) else { continue };
            // (A temporary's drop is its own place's: no column names it.)
            let column = |d: &&SingleDot| d.body == body.function.body.index
                && (drop.column.as_ref().is_some_and(|name| d.var == *name) || drop.temporary && drop.column.is_none())
                && d.locals.contains(&drop.place.local);
            // TEMP: the temporary's own dot already states this destructor
            // run, or (at a call that never returns) its cleanup.
            if let Some(d) = pending_dots.iter().filter(column).find(|d| drop.temporary && d.identity.effects.contains(&effect_token(&drop.id))) {
                contract::drop_target(&drop.id, &d.var, rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(drop.row));
                continue;
            }
            let own = |d: &SingleDot| d.drops.iter().any(|effect| effect.occurrence == drop.id.occurrence
                    && effect.place.as_ref() == Some(&drop.place) && effect.route == drop.route)
                || d.at.contains(&drop.id.occurrence.at)
                || drop.id.occurrence.exit.is_some_and(|at| d.at.contains(&at));
            let dot = pending_dots.iter().position(|d| column(&d) && own(d))
                .or_else(|| drop.scope.as_ref().and_then(|end| pending_dots.iter().position(|d|
                    column(&d) && d.stated_ends.contains(end))));
            // A RefMut guard's exact destructor occurrence is already folded
            // onto its RefCell explanation by the shared teaching model.
            if drop.temporary && drop.route != crate::facts::schema::DropRoute::Unwind {
                if let Some((name, row)) = body.teaching.guard_drops.get(&drop.id.occurrence.at) {
                    if let Some(index) = pending_dots.iter().position(|d| d.body == body.function.body.index
                        && d.var == *name && Some(d.row) == y_of(*row).map(|p| p.0) && d.events.contains(&"temporary_drop")) {
                        let d = &mut pending_dots[index];
                        contract::drop_target(&drop.id, &d.var, rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(*row));
                        d.identity.extend(&identity);
                        continue;
                    }
                }
            }
            let normal = drop.route != crate::facts::schema::DropRoute::Unwind;
            // (A never-returning call's cleanup drop that the place's dot at
            // the call already states, `Ctx::dot`.)
            let token = effect_token(&drop.id);
            if let Some(d) = pending_dots.iter().filter(|d| column(d)).find(|d| !normal && stated_cleanup.borrow().contains(&token) && d.identity.effects.contains(&token)) {
                contract::drop_target(&drop.id, &d.var, rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(drop.row));
                continue;
            }
            let drop_key = Some({ let (x, y) = body.model.exec_key(drop.id.occurrence.at); (x, y, 0) });
            if let Some(index) = dot.filter(|_| normal) {
                if drop.frees_box {
                    let text = format!("On this path, any Box allocation still owned by {} is freed here", styled_name_html(&drop.label));
                    append_drop_note(&mut pending_dots, index, &text, &identity, drop_key);
                }
                pending_dots[index].identity.extend(&identity);
                let d = &pending_dots[index];
                contract::drop_target(&drop.id, &d.var, rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(drop.row));
                if drop.scope.as_ref().is_some_and(|end| d.stated_ends.contains(end))
                    || d.drop && drop.how == "drops" && drop.column.as_deref() == Some(drop.label.as_str())
                    || drop.at_reassign && drop.column.as_deref() == Some(drop.label.as_str()) && d.events.contains(&"owner_drop_at_reassign") {
                    continue;
                }
            }
            // A containing scope note is a semantic G4 fold target too.
            if let Some((_, name, end, line, text)) = normal.then(|| drop.scope.as_ref()).flatten().and_then(|end|
                scope_targets.iter().find(|(local, name, e, _, _)| *local == drop.place.local && drop.column.as_ref() == Some(name) && e == end)) {
                contract::drop_target(&drop.id, name, *line);
                if let Some(text) = text { note_drops.entry((end.row, name.clone(), text.clone())).or_default().push(drop.id.clone()); }
                continue;
            }
            // (1743: a drop on one exit's path that MIR files at the scope's
            // closing row, the `return` at L5's cleanup at the closing brace,
            // is stated where the column's own exit mark states it, at the
            // exit: not again at the brace.)
            if normal {
                let at = drop.id.occurrence.at;
                let exit_rows: BTreeSet<usize> = body.scope_ends.for_place(drop.place.local, drop.column.as_deref().unwrap_or_default()).iter()
                    .filter(|end| end.effect_locations.contains(&at)).filter_map(|end| end.site)
                    .filter_map(|site| body.exit_positions.get(&site).map(|(row, _)| *row)).collect();
                let stated = match exit_rows.iter().collect::<Vec<_>>().as_slice() {
                    [row] if **row != drop.row => y_of(**row).and_then(|(exit_row, _)| pending_dots.iter()
                        .find(|d| column(d) && d.row == exit_row && d.drop && d.events.contains(&"exit_path_drop"))),
                    _ => None,
                };
                if let Some(d) = stated {
                    contract::drop_target(&drop.id, &d.var, rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(drop.row));
                    continue;
                }
            }
            let mut text = scope::drop_text(drop);
            if let Some((call, panics, checked)) = drop.id.occurrence.exit.filter(|_| !normal).and_then(|at| body.diverging.get(&at)) {
                let normal = crate::facts::draw_model::DropRecord { route: crate::facts::schema::DropRoute::Normal, ..drop.clone() };
                // (The whole value of a column: its scope ends with it.)
                let whole = drop.how == "drops" && drop.column.as_ref().is_some_and(|c| body.model.column_places.get(c).is_some_and(|ps| ps.contains(&drop.place)));
                let rap = drop.column.as_ref().filter(|_| whole).and_then(|c| BodyColumns::from_registration(vd).column_in_body(body.function.body, c).cloned());
                let clause = match &rap {
                    Some(rap) => {
                        let n = styled_name_html(rap.name());
                        format!("{n} goes out of scope here; {n}'s {} is dropped here", noun(rap))
                    }
                    None => { let text = lower_first(&scope::drop_text(&normal)); text.strip_suffix('.').unwrap_or(&text).to_owned() }
                };
                text = if *panics && checked.is_none() { panic_unwinds(body, drop.column.as_deref(), drop.row, &clause) }
                    // (A panic decided on its row, `assert!`: the row also goes
                    // on normally, so this is a "might panic here" note, D41.)
                    else if let (true, Some(verb)) = (*panics, checked) { format!("If {} {verb}, then as the panic unwinds, {clause}.", styled_name_html(call)) }
                    else { format!("If {} panics, {clause} as the panic unwinds. If it never ends or ends the program, it is never dropped.", styled_name_html(call)) };
            }
            if normal {
                text = match drop.id.occurrence.exit.and_then(|_| body.exits.get(&drop.row)).map(Vec::as_slice) {
                    Some([Exit::Try]) => match body.drops.exit_position_of(drop.id.occurrence) {
                        Some((row, col)) => format!("On the early-return path through the `?` expression at L{row}:C{col}, {}", lower_first(&text)),
                        None => format!("On an early-return path through `?`, {}", lower_first(&text)),
                    },
                    Some([exit]) => format!("{}, {}", body.exit_words_at(body.drops.exit_position_of(drop.id.occurrence), *source_to_panel.get(&drop.row).unwrap_or(&drop.row))
                        .unwrap_or_else(|| exit.condition(*source_to_panel.get(&drop.row).unwrap_or(&drop.row))), lower_first(&text)),
                    // (fx8: the cleanup of an exit written on another row: the
                    // one exit whose scope end this drop's MIR location is.)
                    _ => {
                        let at = drop.id.occurrence.at;
                        // (Only where every scope end that runs this drop is an exit's:
                        // a normal end sharing the cleanup makes the path no one exit's.)
                        let ends: Vec<_> = body.scope_ends.for_place(drop.place.local, drop.column.as_deref().unwrap_or_default()).iter()
                            .filter(|end| end.effect_locations.contains(&at)).collect();
                        let rows: BTreeSet<usize> = ends.iter().filter_map(|end| end.site)
                            .filter_map(|site| body.exit_positions.get(&site).map(|(row, _)| *row)).collect();
                        match rows.iter().collect::<Vec<_>>().as_slice().iter().filter(|_| ends.iter().all(|end| end.site.is_some())).copied().collect::<Vec<_>>().as_slice() {
                            [row] => match body.exits.get(row).map(Vec::as_slice) {
                                Some([exit]) => exit.path_words(*source_to_panel.get(row).unwrap_or(row)),
                                _ => None,
                            },
                            _ => None,
                        }.map_or_else(|| format!("{ON_THIS_PATH}{}", lower_first(&text)),
                            |path| format!("{path}, {}", lower_first(&text)))
                    }
                };
            }
            // A never-returning call's cleanup is the path's only way on: its
            // drop belongs on the place's one dot on the call's row, if any.
            let certain = !normal && drop.id.occurrence.exit.and_then(|at| body.diverging.get(&at)).is_some_and(|(_, _, checked)| checked.is_none());
            // (D41: a cleanup only a possible panic reaches, `never()`'s, is an
            // unwind note, off unless `RV_UNWIND_NOTES=1`, on a dot as in
            // the margin.)
            if !normal && is_unwind_note(&text) && !unwind_notes() { continue; }
            let row_dots: Vec<usize> = pending_dots.iter().enumerate().filter(|(_, d)| column(d) && d.row == display_row).map(|(i, _)| i).collect();
            if let (true, [index]) = (certain, row_dots.as_slice()) {
                let index = *index;
                append_drop_note(&mut pending_dots, index, &text, &identity, drop_key);
                let d = &mut pending_dots[index];
                if !d.events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_drop")) {
                    d.events.push("exit_path_drop");
                }
                contract::drop_target(&drop.id, &d.var, rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(drop.row));
                continue;
            }
            // Cleanup text belongs to the initiating operation, never a later
            // normal scope dot. The route qualifier is mandatory.
            if let Some(index) = dot.filter(|_| normal) {
                let d = &pending_dots[index];
                contract::drop_target(&drop.id, &d.var, rv_attrs::line_of(d.row, &vd.panel_lines).unwrap_or(drop.row));
                append_drop_note(&mut pending_dots, index, &text, &identity, drop_key);
            } else {
                let name = drop.column.clone().unwrap_or_default();
                note_drops.entry((drop.row, name.clone(), text.clone())).or_default().push(drop.id.clone());
                let lines = scope_notes.entry((drop.row, name.clone())).or_default();
                if !lines.contains(&text) { lines.push(text); }
                contract::drop_target(&drop.id, &name, rv_attrs::line_of(display_row, &vd.panel_lines).unwrap_or(drop.row));
                note_identity.entry((drop.row, name)).or_default().extend(&identity);
            }
        }
        // N2: a region that never runs with no stroke beside it: its note on
        // each column's dot on the row below it (else on the row above),
        // else on the fork dot on the row above it; with nothing drawn
        // there, in the margin on its last row.
        let mut margin_kinds: BTreeMap<String, &'static str> = BTreeMap::new();
        for region in body.dead_regions.iter().filter(|r| !noted_regions.contains(&(body.function.body.index, r.rows))) {
            let (a, b) = region.rows;
            let within = region_owner(bodies, body, region);
            let (Some(exact), Some(below)) = (dead_region_note(region, &source_to_panel, true, within), dead_region_note(region, &source_to_panel, false, within)) else { continue };
            let line = |d: &SingleDot| rv_attrs::line_of(d.row, &vd.row_lines);
            let mut columns: BTreeMap<u64, (bool, usize)> = BTreeMap::new();
            for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| d.body == body.function.body.index) {
                let after = match line(d) { Some(l) if l == b + 1 => true, Some(l) if l + 1 == a => false, _ => continue };
                let e = columns.entry(d.hash).or_insert((after, i));
                if after && !e.0 { *e = (after, i); }
            }
            if columns.is_empty() {
                if let Some(i) = pending_dots.iter().position(|d| d.body == body.function.body.index && d.events.contains(&"branch") && line(d).is_some_and(|l| l + 1 == a)) {
                    columns.insert(pending_dots[i].hash, (false, i));
                }
            }
            for (after, i) in columns.into_values() {
                pending_dots[i].push_note_once(titles::DotNote::Other(if after { exact.clone() } else { below.clone() }));
            }
            if !pending_dots.iter().any(|d| d.body == body.function.body.index && d.notes.iter().any(|n| n.text() == exact || n.text() == below)) {
                scope_notes.entry((b, String::new())).or_default().push(exact.clone());
                margin_kinds.insert(exact, "note:unreachable");
                // (Task A: no fact effect states it; its source is the region.)
                note_identity.entry((b, String::new())).or_default().origin("unreachable_region");
            }
        }
        // geoX: a loop with code that never runs in it, none of whose rows
        // has a dot of any column (with its checked-only rows, no fork or
        // join is drawn there): its one-pass note in the margin on its head
        // row (the dots' own placement, `body_notes`, has nothing to put it
        // on). (D58.4: a loop that draws nothing else gets no note; the
        // contract exempts its NOTE.LOOP.)
        // (Not one whose body may never run, `while false`: no pass of it
        // happens to draw.)
        for lp in body.loop_notes.iter().filter(|lp| lp.always_enters) {
            let line = |d: &SingleDot| rv_attrs::line_of(d.row, &vd.row_lines);
            if pending_dots.iter().any(|d| d.body == body.function.body.index && line(d).is_some_and(|l| (lp.head..=lp.end).contains(&l))) { continue; }
            if !body.dead_regions.iter().any(|r| lp.head <= r.rows.0 && r.rows.1 <= lp.end) {
                contract::loop_draws_nothing(body.fn_line, lp.head);
                continue;
            }
            let text = if lp.at_most_once && lp.always_enters {
                crate::svg_generator::hover_messages::approx_note_loop_once()
            } else {
                crate::svg_generator::hover_messages::approx_note_loop(lp.declares, lp.at_most_once, lp.constant_pruned_backedge)
            };
            let text = text.trim().trim_start_matches('(').trim_end_matches(')').to_owned();
            scope_notes.entry((lp.head, String::new())).or_default().push(text.clone());
            margin_kinds.insert(text, "note:loop");
            note_identity.entry((lp.head, String::new())).or_default().origin("loop_note");
        }
        // A join only the borrow checker reaches, with nothing that never
        // runs drawn beside it: its note on each column's dot on its row,
        // else in the margin.
        for &(row, cause) in &body.checked_joins {
            let Some((display_row, _)) = y_of(row) else { continue };
            let note = crate::svg_generator::hover_messages::note_checked_join(dead_why(cause, &source_to_panel));
            let mut columns: BTreeMap<u64, usize> = BTreeMap::new();
            for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| d.body == body.function.body.index && d.row == display_row) {
                columns.entry(d.hash).or_insert(i);
            }
            if columns.is_empty() {
                scope_notes.entry((row, String::new())).or_default().push(note.clone());
                margin_kinds.insert(note.clone(), "note:checked");
                note_identity.entry((row, String::new())).or_default().origin("checked_join");
            }
            for i in columns.into_values() { pending_dots[i].push_note_once(titles::DotNote::Other(note.clone())); }
        }
        // A statement note has no ownership stroke. Keep each named place's
        // identity and allocate margin space rather than overlapping a column.
        let mut margin: BTreeMap<usize, Vec<(String, Vec<String>, Option<usize>, MarkIdentity)>> = BTreeMap::new();
        for (_, row, name, lines, identity) in floating_ends.iter().filter(|(ix, ..)| *ix == body.function.body.index) {
            for line in lines { margin_kinds.insert(line.clone(), "note:scope_end"); }
            margin.entry(*row).or_default().push((name.clone(), lines.clone(), None, identity.clone()));
        }
        for ((row, name), texts) in scope_notes {
            let identity = note_identity.remove(&(row, name.clone())).unwrap_or_default();
            margin.entry(row).or_default().push((name, texts, None, identity));
        }
        // R2, R3 (lfD): what the left-out marks stated, once per exit, on
        // the exit row's marks: the return's own column's first (its
        // `Arrow::Return`), else D46's homes on the row. One clause names
        // every place whose scope the exit ends with nothing to drop.
        let folds: Vec<&ExitFold> = exit_folds.iter().filter(|f| f.body == body.function.body.index).collect();
        let mut scopes: BTreeMap<(usize, String), (Vec<String>, MarkIdentity)> = BTreeMap::new();
        for f in &folds {
            match &f.text {
                Some(text) => {
                    let text = format!("{}, {text}", f.cond);
                    let home = return_column(body, f.row).unwrap_or_else(|| f.name.clone());
                    margin.entry(f.row).or_default().push((home, vec![text.clone()], None, f.identity.clone()));
                    margin_kinds.insert(text, "note:exit_fold");
                }
                None => {
                    let (names, identity) = scopes.entry((f.row, f.cond.clone())).or_default();
                    if !names.contains(&f.name) { names.push(f.name.clone()); }
                    identity.extend(&f.identity);
                }
            }
        }
        for ((row, cond), (names, identity)) in scopes {
            let styled: Vec<String> = names.iter().map(|n| styled_name_html(n)).collect();
            let (verb, nothing) = if styled.len() == 1 { ("goes", "it has nothing to drop") } else { ("go", "they have nothing to drop") };
            let text = format!("{cond}, {} {verb} out of scope here; {nothing}", and_list(&styled));
            margin.entry(row).or_default().push((return_column(body, row).unwrap_or_default(), vec![text.clone()], None, identity));
            margin_kinds.insert(text, "note:exit_fold");
        }
        // One attachment mechanism for every transport: its exact dot, else
        // a statement note anchored at the actual MIR occurrence. A note
        // has no ownership stroke and never borrows a nearby column's identity.
        for (index, transfer) in body.model.transfers.iter().enumerate() {
            let text = transfer_title(body, transfer, &transfer.leg, None);
            // (A same-row occurrence among several is said where it is.)
            let text = match transfer.occurrence { Some((line, col)) => format!("At L{line}:C{col}: {text}"), None => text };
            let targets: Vec<_> = pending_dots.iter().enumerate().filter(|(_, d)| d.body == body.function.body.index
                && d.locals.contains(&transfer.local) && d.var == transfer.column && d.at.contains(&transfer.at))
                .map(|(i, _)| i).collect();
            // (Task A: the clause stands for the transport's own fact effects.)
            let mut identity = MarkIdentity::default();
            for effect in &transfer.proof.effects { identity.effect(effect_token(effect)); }
            if identity.effects.is_empty() { identity.origin("value_transfer_without_effect_id"); }
            if targets.is_empty() {
                margin.entry(transfer.row).or_default().push((transfer.destination.clone(), vec![text], Some(index), identity));
            } else {
                for index in targets {
                    // (On a dot whose boundary is said on an exit's path, D10,
                    // its transport is that path's too.)
                    let text = pending_dots[index].exit_conditions.get(&transfer.at)
                        .map_or_else(|| text.clone(), |cond| transfer_title(body, transfer, &transfer.leg, Some(cond)));
                    append_drop_note(&mut pending_dots, index, &text, &identity, Some({ let (x, y) = body.model.exec_key(transfer.at); (x, y, 0) }));
                    carried_receipt_gives_value(&mut pending_dots[index], transfer);
                    if contract::enabled() {
                        let dot = &pending_dots[index];
                        let line = rv_attrs::line_of(dot.row, &vd.panel_lines).unwrap_or(transfer.row);
                        contract::transport(body, transfer, Some((&dot.var, line, Some(dot.hash), &dot.events)));
                    }
                }
            }
        }
        // tr3 (D22): a `?`'s success value moved or copied on (`take(s,
        // bar()?)`, `return c()?`) is said on the `?`'s note, as the
        // construct written: never the desugaring's binding (`val`).
        for arrow in &body.model.arrows {
            let (to, row, copy) = match arrow {
                Arrow::Move { to, row, .. } => (Some(to.as_str()), *row, false),
                Arrow::Copy { to, row, .. } => (Some(to.as_str()), *row, true),
                Arrow::Return { row, .. } => (None, *row, false),
                _ => continue,
            };
            let recs: Vec<_> = body.model.records_of(arrow).collect();
            let Some((written, payload, _)) = recs.iter().find_map(|r| r.source_place.as_ref()
                .filter(|p| p.projection.is_empty()).and_then(|p| body.try_payloads.get(&p.local))) else { continue };
            let copy = copy || recs.iter().any(|r| r.transfer_kind() == TransferKind::Copy);
            // (Into a call or to the caller, which have no dot of their
            // own; a binding's dot says what it receives, D28.)
            let into = match to {
                None | Some("<return>" | "<caller>") => "to the caller".to_owned(),
                Some(t) if t.ends_with("()") => format!("into {}", styled_name_html(t.trim_end_matches("()"))),
                _ => continue,
            };
            let mut identity = MarkIdentity::default();
            for r in &recs { if let Some(e) = &r.effect { identity.effect(effect_token(e)); } }
            if identity.effects.is_empty() { identity.origin("value_transfer_without_effect_id"); }
            let value = if *payload == "value" { format!("the value it takes out of {}", styled_name_html(written)) }
                else { format!("the {payload} of {}", styled_name_html(written)) };
            let text = match to {
                // (A copy goes in, the `?`'s value stays where it is.)
                _ if copy => {
                    let receiver = match to { None | Some("<return>" | "<caller>") => "the caller".to_owned(), Some(t) => styled_name_html(t.trim_end_matches("()")) };
                    format!("If the `?` succeeds, {receiver} receives a copy of {value}")
                }
                _ => format!("If the `?` succeeds, {value} is moved {into}"),
            };
            // (The census's transfer of that value into the call or to
            // the caller, by its fact effects: stated where this goes.)
            if contract::enabled() {
                let plain = |s: &str| crate::expr_visitor_utils::display_text(s);
                let source = if *payload == "value" { format!("the value it takes out of {}", plain(written)) } else { format!("the {payload} of {}", plain(written)) };
                let destination = match to { None | Some("<return>" | "<caller>") => "the caller".to_owned(), Some(t) => plain(t.trim_end_matches("()")) };
                for r in &recs {
                    let (Some(id), Some(place)) = (&r.effect, &r.source_place) else { continue };
                    let carried = try_transports.entry((row, text.clone())).or_default();
                    if carried.iter().any(|t: &crate::facts::draw_model::transfers::Transfer| t.proof.effects.contains(id)) { continue; }
                    carried.push(crate::facts::draw_model::transfers::Transfer {
                        at: id.occurrence.at, row, leg: String::new(), producer: None,
                        proof: crate::facts::draw_model::transfers::TransportProof { effects: vec![id.clone()], ..Default::default() },
                        local: place.local, column: String::new(), source: source.clone(), destination: destination.clone(),
                        how: if copy { "copy" } else { "move" }, reference: false, returned: to.is_none_or(|t| t.starts_with('<')),
                        source_side: false, alternative: false, staged: false, occurrence: None, copied_reference: None,
                    });
                }
            }
            margin.entry(row).or_default().push(("the `?` operator".to_owned(), vec![text], None, identity));
        }
        // F8 (cn2, D46.3): a closure body with no panel states its drops on
        // the closure expression's row, by D46's homes there; nothing claims
        // that the closure runs.
        for cd in &body.closure_drops {
            let text = format!("If the closure runs, {} is dropped before the closure returns", cd.label);
            let mut identity = MarkIdentity::default();
            identity.effect(effect_token(&cd.effect));
            margin.entry(cd.row).or_default().push(("(closure)".to_owned(), vec![text.clone()], None, identity));
            note_drops.entry((cd.row, "(closure)".to_owned(), text)).or_default().push(cd.effect.clone());
        }
        // A binding whose every write lies past a call that never returns
        // (`never_initialized`) has no line: its row's marks say why.
        // (Only a binding the drawing names: not `?`'s `val`.)
        let registered = BodyColumns::from_registration(vd);
        for (row, name) in body.model.never_initialized.iter().filter(|(name, _)| registered.column_in_body(body.function.body, name).is_some())
            .flat_map(|(name, rows)| rows.iter().map(move |row| (row, name))) {
            let text = format!("A preceding closure call never returns, so {} is never initialized and holds no value", styled_name_html(name));
            let mut identity = MarkIdentity::default();
            identity.origin("never_initialized");
            margin.entry(*row).or_default().push((name.clone(), vec![text.clone()], None, identity));
            margin_kinds.insert(text, "note:unreachable");
        }
        // D53: a loan's end no mark stands for (no dot's or arrow's effect
        // identity carries it) is stated where D46's homes put a statement
        // on its row, of the column it is about first.
        let carried: BTreeSet<&String> = pending_dots.iter().filter(|d| d.body == body.function.body.index).flat_map(|d| &d.identity.effects)
            .chain(folds.iter().flat_map(|f| &f.identity.effects)).collect();
        for item in body.model.transfer_inventory.iter().filter(|i| i.how == "end" && i.runs) {
            let token = effect_token(&item.id);
            if carried.contains(&token) || arrows.identities.values().any(|attrs| attrs.split(['"', ' ']).any(|t| t == token)) { continue; }
            let Some((column, text)) = d53_end_statement(body, &vd.state_table, item) else { continue };
            let mut identity = MarkIdentity::default();
            identity.effect(token);
            margin.entry(item.row).or_default().push((column.clone(), vec![text.clone()], None, identity));
            margin_kinds.insert(text.clone(), "note:transfer_end");
            d53_statements.entry((item.row, column, text)).or_default().push(item.id.clone());
        }
        // D46: a call's result passed straight into another call whose
        // mark isn't on its row (D43) takes the same homes as any other
        // statement on that row.
        let mut result_texts: BTreeMap<(usize, String), Vec<Arrow>> = BTreeMap::new();
        for u in arrows.unhomed.iter().filter(|u| u.body == body.function.body.index) {
            // (A name of its own: it is no drop of a nameless temporary.)
            margin.entry(u.row).or_default().push(("(call result)".to_owned(), vec![u.title.clone()], None, MarkIdentity::default()));
            margin_kinds.insert(u.title.clone(), "note:result");
            result_texts.entry((u.row, u.title.clone())).or_default().push(u.arrow.clone());
        }
        // tr2: a `_` parameter's argument, which no column draws, is stated
        // on its signature's row (tagged `wild:<position>` for the census).
        let mut wild_texts: BTreeMap<(usize, String), (usize, &'static str)> = BTreeMap::new();
        for (position, text, event) in &body.wild_params {
            margin.entry(body.fn_line).or_default().push(("_".to_owned(), vec![text.clone()], None, MarkIdentity::default()));
            margin_kinds.insert(text.clone(), "note:wild");
            wild_texts.insert((body.fn_line, text.clone()), (*position, event));
        }
        for (row, entries) in margin {
            // D25: a mark stands for an effect or an edge, never for a
            // spelling. Notes that state different fact effects keep their
            // own diamonds even when their destinations read alike (two
            // producers that spell a "caller" part the same); clauses of
            // one effect, and clauses with no effect of their own (an
            // argument passed to a call, a statement note), share the
            // diamond of their name.
            // (Each clause keeps the transport it states, D44.)
            let mut grouped: BTreeMap<(String, String), (Vec<String>, Vec<usize>, MarkIdentity, Vec<Option<usize>>)> = BTreeMap::new();
            for (name, texts, transfer, identity) in entries {
                let key = identity.effects.join(" ");
                let (clauses, transfers, merged, of) = grouped.entry((name, key)).or_default();
                for text in texts { if !clauses.contains(&text) { clauses.push(text); of.push(transfer); } }
                transfers.extend(transfer);
                merged.extend(&identity);
            }
            let Some((display_row, y)) = y_of(row) else {
                if contract::enabled() { for (_, (_, transfers, _, _)) in grouped { for index in transfers { contract::transport(body, &body.model.transfers[index], None); } } }
                continue;
            };
            for ((name, effects), (texts, transfers, identity, of)) in grouped.iter() {
                if contract::enabled() {
                    let line = rv_attrs::line_of(display_row, &vd.panel_lines).unwrap_or(row);
                    let kind = if !transfers.is_empty() { "note:transfer" } else { texts.iter().find_map(|t| margin_kinds.get(t).copied()).unwrap_or("note:drop") };
                    contract::statement_note(body.fn_line, line, name, kind, effects);
                }
                // D41: unwind notes are off by default; with RV_UNWIND_NOTES=1
                // they go where the rest of the note goes, below.
                // D44: no margin glyphs. D46: a statement goes on a mark of
                // its function on its row: of the column it is about first
                // (its transport's column, the field a struct literal's
                // operand is prepared for, the note's place, the columns a
                // call's result's producing call takes), else that column's
                // stroke across the row (a drop of a drawn column with no
                // mark there gets the column's own drop mark), else any mark
                // on the row; else the logo of a call on the row; else its
                // function's header, "At L<n>: …".
                let ix = body.function.body.index;
                let line = rv_attrs::line_of(display_row, &vd.panel_lines).unwrap_or(row);
                let drop_note = transfers.is_empty() && !texts.iter().any(|t| margin_kinds.contains_key(t));
                // (A row that never runs, D15: what happens there happens only
                // in the borrow checker's view. It goes on that row's own
                // marks, which say so, or nowhere: never on a mark of code
                // that runs.)
                // (The region's own note, that its code never runs, is
                // homed as any note.)
                let dead_row = body.dead_regions.iter().any(|r| (r.rows.0..=r.rows.1).contains(&row));
                for (text, transfer) in texts.iter().zip(of) {
                    // (Likewise a transport past a call that never returns.)
                    let dead_row = dead_row || transfer.is_some_and(|t| body.model.never_returning.cuts_transfer(&body.model.transfers[t]));
                    if is_unwind_note(text) && !unwind_notes() { continue; }
                    // (A column as the drawing names it, `data-rv-var`.)
                    let at_home = |elem: &'static str, var: &str| contract::Home { elem, var: crate::expr_visitor_utils::display_text(var), line, at: None, inside: None };
                    let mut no_home = false;
                    // (D58.1: the columns it is about, for a mark of another row.)
                    let mut about: Vec<String> = Vec::new();
                    let homed: Option<contract::Home> = 'place: {
                    let mut candidates: Vec<String> = Vec::new();
                    if let Some(transfer) = transfer.map(|t| &body.model.transfers[t]) {
                        if !transfer.column.is_empty() { candidates.push(transfer.column.clone()); }
                        candidates.extend(body.model.constructions.iter().flat_map(|c| &c.prepared)
                            .filter(|p| p.call == Some(transfer.at)).map(|p| p.column.clone()));
                    }
                    if let Some(n) = shown_column(name) { candidates.push(n); }
                    // (A call's result: the columns its producing call takes.)
                    candidates.extend(arrows.unhomed.iter().filter(|u| u.body == ix && u.row == row && u.title == *text).flat_map(|u| u.columns.iter().cloned()));
                    candidates.dedup();
                    let on_row = |d: &SingleDot| d.body == ix && d.row == display_row;
                    // (Else the mark on the row of the place the transport
                    // reads or writes, by its MIR local: `other` for `other.r`.)
                    // (A transport's places: its own local, and the places its
                    // proof reads: `other.r` passed to `println!` by reference.)
                    let locals: Vec<rustc_middle::mir::Local> = transfer.map(|t| &body.model.transfers[t]).into_iter()
                        .flat_map(|t| [Some(t.local), t.proof.source.as_ref().map(|p| p.local), t.proof.selected.as_ref().map(|p| p.local)])
                        .flatten().collect();
                    let own_local = locals.iter().find_map(|l| pending_dots.iter().position(|d| on_row(d) && d.locals.contains(l)));
                    let home = candidates.iter().find_map(|c| pending_dots.iter().position(|d| on_row(d) && d.var == *c)).or(own_local);
                    // (A reference passed to a macro, `println!("{}", other.r)`,
                    // with no place of its own on the row: the mark of the
                    // place the macro borrows there, `Arrow::Borrow` into it,
                    // the one its transport names, else the one lender.)
                    let home = home.or_else(|| {
                        let t = transfer.map(|t| &body.model.transfers[t]).filter(|t| t.destination.ends_with('!'))?;
                        let into = format!("{}()", t.destination);
                        let lenders: Vec<usize> = body.model.arrows.iter().filter_map(|a| match a {
                            Arrow::Borrow { lender, holder, row: r, .. } if *holder == into && *r == t.row => shown(lender),
                            _ => None,
                        }).filter_map(|l| pending_dots.iter().position(|d| on_row(d) && d.var == l)).collect();
                        // (The lender the transport names, by a whole word or a
                        // field path of it: "a shared reference to s" names s,
                        // never t through "to"; "… to p.a" names p.)
                        lenders.iter().copied().filter(|&i| t.source.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
                                .any(|w| w == pending_dots[i].var.as_str() || w.strip_prefix(pending_dots[i].var.as_str()).is_some_and(|rest| rest.starts_with('.'))))
                            .max_by_key(|&i| pending_dots[i].var.len()).or((lenders.len() == 1).then(|| lenders[0]))
                    });
                    if let Some(index) = home {
                        let var = pending_dots[index].var.clone();
                        append_drop_note(&mut pending_dots, index, text, identity, None);
                        if let Some(transfer) = transfer.map(|t| &body.model.transfers[t]) { carried_receipt_gives_value(&mut pending_dots[index], transfer); }
                        break 'place Some(at_home("dot", &var));
                    }
                    if dead_row && !matches!(margin_kinds.get(text), Some(&("note:unreachable" | "note:loop" | "note:checked"))) {
                        let Some(index) = pending_dots.iter().enumerate().filter(|(_, d)| on_row(d)).min_by_key(|(_, d)| d.x).map(|(i, _)| i) else { break 'place None };
                        let var = pending_dots[index].var.clone();
                        append_drop_note(&mut pending_dots, index, text, identity, None);
                        break 'place Some(at_home("dot", &var));
                    }
                    // (The stroke of the transport's place, by its MIR local.)
                    for l in &locals {
                        for d in pending_dots.iter().filter(|d| d.body == ix && d.locals.contains(l)) {
                            if !candidates.contains(&d.var) { candidates.push(d.var.clone()); }
                        }
                    }
                    if let Some((column, (owner_key, is_member, x))) = candidates.iter().find_map(|c| stroke_across(output, c, display_row).map(|at| (c.clone(), at))) {
                        // (A drop needs a visible mark: the column's own, there.)
                        let model = pending_dots.iter().filter(|d| d.body == ix && d.var == column)
                            .min_by_key(|d| (d.row as i64 - display_row as i64).abs()).cloned();
                        // (B1: on the centre line of the stroke's lane, from the
                        // column's layout: the stroke's x is its first rail's,
                        // which on a hollow stroke is left of the centre.)
                        let lane_x = columns.get(&(ix, column.clone())).and_then(|(hash, _)| col_lanes.get(hash))
                            .and_then(|lanes| lanes.iter().copied().min_by(|a, b| (*a as f64 - x).abs().total_cmp(&(*b as f64 - x).abs())));
                        // (D41: an unwind note adds no mark, only tooltip text.)
                        match model.zip(lane_x).filter(|_| drop_note && !is_unwind_note(text)) {
                            Some((mut dot, lane_x)) => {
                                dot.row = display_row;
                                dot.x = lane_x;
                                dot.y = y;
                                dot.owner_key = owner_key;
                                dot.is_member = is_member;
                                dot.events = vec!["exit_path_drop"];
                                dot.lines = vec![text.clone()];
                                dot.keys = vec![None];
                                dot.drop = !text.contains("drop flag");
                                dot.notes = Vec::new();
                                dot.at = BTreeSet::new();
                                dot.stated_ends = Vec::new();
                                dot.exit_conditions = BTreeMap::new();
                                dot.drops = Vec::new();
                                dot.identity = identity.clone();
                                dot.never_initialized = false;
                                pending_dots.push(dot);
                                break 'place Some(at_home("dot", &column));
                            }
                            // (D41: an unwind note on a stroke, which spans rows,
                            // names its row, as any statement there, D46.1.)
                            None => { append_stroke_note(output, &column, display_row, line, text); }
                        }
                        break 'place Some(at_home("line", &column));
                    }
                    // (A drop of another place is no clause of a neighbour's
                    // dot, which states its own lend or fork: it goes on a
                    // stroke across the row first.)
                    let any_stroke = || columns.keys().filter(|(b, _)| *b == ix).find(|(_, c)| stroke_across(output, c, display_row).is_some()).map(|(_, c)| c.clone());
                    if drop_note {
                        if let Some(column) = any_stroke() { append_stroke_note(output, &column, display_row, line, text); break 'place Some(at_home("line", &column)); }
                    }
                    if let Some(index) = pending_dots.iter().enumerate().filter(|(_, d)| on_row(d)).min_by_key(|(_, d)| d.x).map(|(i, _)| i) {
                        let var = pending_dots[index].var.clone();
                        append_drop_note(&mut pending_dots, index, text, identity, None);
                        break 'place Some(at_home("dot", &var));
                    }
                    // (A stroke of any column across the row.)
                    if let Some(column) = any_stroke() {
                        append_stroke_note(output, &column, display_row, line, text);
                        break 'place Some(at_home("line", &column));
                    }
                    // D46.4: with no mark of the function on the row, the ƒ of a
                    // call on the row, the statement's own call first; else its
                    // producing call's ƒ, and where that call has none and took
                    // its input straight from another call, that call's, back
                    // along the chain (by MIR location); else its receiving
                    // call's on another row. Only an ƒ the drawing has (lfG1,
                    // the D46.4 correction: no new ƒ in a margin or an empty
                    // panel). Off its row it reads "At L<n>: …".
                    // Never a mark of another function: with none, the
                    // statement has no home, and the census lists it
                    // (`no_home`).
                    let own = transfer.map(|t| &body.model.transfers[t]);
                    let results: Vec<&UnhomedResult> = arrows.unhomed.iter().filter(|u| u.body == ix && u.row == row && u.title == *text).collect();
                    let producers: BTreeSet<String> = own.and_then(|t| t.producer.clone()).into_iter()
                        .chain(results.iter().flat_map(|u| u.producers.iter().cloned())).collect();
                    let receivers: BTreeSet<String> = own.filter(|t| t.how == "argument").map(|t| format!("{:?}", t.at)).into_iter()
                        .chain(results.iter().flat_map(|u| u.receivers.iter().cloned())).collect();
                    let calls: BTreeSet<String> = own.map(|t| format!("{:?}", t.at)).into_iter()
                        .chain(producers.iter().cloned()).chain(receivers.iter().cloned()).collect();
                    let logos: Vec<_> = arrows.logos.iter().filter(|(b, r, _, _)| *b == ix && *r == row).collect();
                    let row_logo = logos.iter().find(|(_, _, _, at)| !at.is_disjoint(&calls)).or(logos.first()).map(|&&(_, r, id, _)| (r, id));
                    // (A call's ƒ: the logo of an arrow it gives or takes,
                    // nearest the row.)
                    let mark_of = |calls: &BTreeSet<String>| arrows.logos.iter().filter(|(b, _, _, at)| *b == ix && !at.is_disjoint(calls))
                        .min_by_key(|(_, r, _, _)| (r.abs_diff(row), *r)).map(|&(_, r, id, _)| (r, id));
                    let producing = || {
                        let mut at = producers.clone();
                        for _ in 0..8 {
                            if let Some(found) = mark_of(&at) { return Some(found); }
                            let next: BTreeSet<String> = arrows.handoffs.iter().filter(|(b, _, into)| *b == ix && !into.is_disjoint(&at))
                                .flat_map(|(_, from, _)| from.iter().cloned()).collect();
                            if next.is_empty() || next == at { break; }
                            at = next;
                        }
                        None
                    };
                    // (D46.4 correction, lfG1: only an ƒ the drawing already
                    // has, one rv3 draws; never a new one in the margin or in an
                    // empty panel. With none, the statement has no home and the
                    // census lists it.)
                    let found = row_logo.or_else(producing).or_else(|| mark_of(&receivers));
                    match found {
                        Some((logo_row, id)) => {
                            let notes = logo_notes.entry(id).or_default();
                            let logo_line = y_of(logo_row).and_then(|(d, _)| rv_attrs::line_of(d, &vd.panel_lines)).unwrap_or(logo_row);
                            let at_line = format!("At L{line}:");
                            let (text, at) = if logo_row == row { (upper_first(text), None) }
                                else if text.starts_with(&at_line) { (text.clone(), Some(line)) }
                                else { (format!("{at_line} {}", lower_first(text)), Some(line)) };
                            if !notes.contains(&text) { notes.push(text); }
                            break 'place Some(contract::Home { elem: "fn", var: String::new(), line: logo_line, at, inside: None });
                        }
                        None => {}
                    }
                    no_home = true;
                    about = candidates;
                    break 'place None;
                    };
                    // (What it states, for the censuses wherever it goes.)
                    let stated = Stated {
                        kind: margin_kinds.get(text).copied().unwrap_or(if transfer.is_some() { "note:transfer" } else { "note:drop" }),
                        drops: note_drops.get(&(row, name.clone(), text.clone())).cloned().unwrap_or_default(),
                        ends: d53_statements.get(&(row, name.clone(), text.clone())).cloned().unwrap_or_default(),
                        results: result_texts.get(&(row, text.clone())).cloned().unwrap_or_default(),
                        tries: try_transports.get(&(row, text.clone())).cloned().unwrap_or_default(),
                        wild: wild_texts.get(&(row, text.clone())).copied(),
                    };
                    // (The transport's receipt is on the mark that states
                    // it, the census's target: D46 put it there.)
                    // (A statement about a row that never runs with no mark of
                    // that row is stated nowhere, N2.)
                    let Some(homed) = homed else {
                        // (D58.1: no mark of its function on its row and no
                        // call's ƒ there: homed once every body's marks are
                        // placed, `unplaced`.)
                        if no_home {
                            unplaced.push(Unplaced { body, display_row, line, about, text: text.clone(), transfer: *transfer, stated });
                            continue;
                        }
                        if contract::enabled() { if let Some(transfer) = transfer.map(|t| &body.model.transfers[t]) { contract::transport(body, transfer, None); } }
                        continue;
                    };
                    record_home(body, &stated, transfer.map(|t| &body.model.transfers[t]), text, &identity.effects, &homed, &mut result_homes);
                }
                let _ = effects;
            }
        }
    }
    // D58.4 (D58.1's homes, restricted): a statement with no mark of its
    // function on its row. Five classes are homed: where an owned argument
    // moved into a `_` parameter dies, code that never runs, a reference
    // to a `static` returned, a value moved into an element of a returned
    // `vec!`'s `Vec`, and a temporary's drop where paths merge. Each goes
    // on the nearest mark of its function, "At L<n>: …" (the closest row,
    // then the column it is about first; a temporary's drop only on a
    // column of its operands, with its path named, G3). A function that
    // draws nothing states it on each of its calls' marks in its callers,
    // "Inside `f`: …": the call's ƒ, else the caller's dot that stands for
    // the call (never a new ƒ, D46.4). Five classes the caller's mark for
    // the call implies are recorded as omitted, with that mark; the rest
    // are listed, with why.
    for u in unplaced {
        let ix = u.body.function.body.index;
        let line_of_row = |display_row: usize| rv_attrs::line_of(display_row, &vd.panel_lines).unwrap_or(display_row);
        let transfer = u.transfer.map(|t| &u.body.model.transfers[t]);
        let class = no_home_class(u.body, &u.stated, u.transfer);
        let name = u.body.label.trim_matches('`').to_owned();
        // (The function's calls in this crate, by MIR location, and each
        // call's mark in its caller: the call's ƒ, the logo of an arrow it
        // gives or takes, nearest its row; else the caller's dot standing
        // for the call's effect, the column its result goes into.)
        enum CallMark { Logo(usize), Dot(usize) }
        let mut calls: Vec<(CallMark, contract::Home)> = Vec::new();
        for caller in bodies {
            let cx = caller.function.body.index;
            for (call, call_row, _) in caller.local_calls.iter().filter(|(_, _, callee)| *callee == u.body.function.body) {
                let logo = arrows.logos.iter().filter(|(b, _, _, at)| *b == cx && at.contains(call)).min_by_key(|(_, r, _, _)| (r.abs_diff(*call_row), *r));
                if let Some(&(_, r, id, _)) = logo {
                    calls.push((CallMark::Logo(id), contract::Home { elem: "fn", var: String::new(), line: y_of(r).map_or(r, |(d, _)| line_of_row(d)), at: None, inside: None }));
                } else if let Some(i) = pending_dots.iter().position(|d| d.body == cx && !d.dead && d.at.iter().any(|at| format!("{at:?}") == *call)) {
                    calls.push((CallMark::Dot(i), contract::Home { elem: "dot", var: crate::expr_visitor_utils::display_text(&pending_dots[i].var), line: line_of_row(pending_dots[i].row), at: None, inside: None }));
                }
            }
        }
        let called = bodies.iter().any(|b| b.local_calls.iter().any(|(_, _, callee)| *callee == u.body.function.body));
        if class.implied() {
            match calls.first() {
                Some((_, by)) => record_implied(u.body, &u.stated, transfer, u.line, &u.text, class.code(), by),
                None if called => record_no_home(u.body, &u.stated, transfer, u.line, &u.text,
                    "the caller's mark for the call would imply it (D58.4), but no call of its function has a mark in its caller: no ƒ and no dot of the call (D46.4's correction: no new ƒ)"),
                None => record_no_home(u.body, &u.stated, transfer, u.line, &u.text,
                    "the caller's mark for the call would imply it (D58.4), but no function in this crate calls it (`main`, a function only called through a pointer or by the standard library, or one never called)"),
            }
            continue;
        }
        if class == NoHomeClass::Other {
            let why = if u.stated.kind == "note:result" {
                "a call's result passed straight into another call on a row where its function draws no mark and neither call has a ƒ (D46.4's correction: no new ƒ); D58.4 homes no such statement"
            } else {
                "D58.4 homes no statement of this class (only an owned argument of a `_` parameter, code that never runs, a reference to a static returned, an element of a returned `vec!`, and a temporary's drop)"
            };
            record_no_home(u.body, &u.stated, transfer, u.line, &u.text, why);
            continue;
        }
        // (A temporary's drop: on its operands' columns, its path named.)
        let mut text = u.text.clone();
        let mut operands: Option<BTreeSet<rustc_middle::mir::Local>> = None;
        if class == NoHomeClass::TempDrop {
            let records: Vec<&crate::facts::draw_model::DropRecord> = u.stated.drops.iter()
                .filter_map(|id| u.body.model.drop_records.iter().find(|d| d.id == *id)).collect();
            let locals: BTreeSet<rustc_middle::mir::Local> = records.iter()
                .flat_map(|d| u.body.temp_operands.get(&d.place.local).into_iter().flatten().copied()).collect();
            if locals.is_empty() {
                record_no_home(u.body, &u.stated, transfer, u.line, &u.text, "a temporary's drop, none of whose operands is a variable RustViz draws (a call's result, a constant)");
                continue;
            }
            if let Some(rest) = u.text.strip_prefix(ON_THIS_PATH) {
                let words: BTreeSet<Option<String>> = records.iter().map(|d| u.body.temp_drop_paths.get(&d.id.occurrence.at).cloned().flatten()).collect();
                let words: Vec<Option<String>> = words.into_iter().collect();
                let [Some(words)] = words.as_slice() else {
                    record_no_home(u.body, &u.stated, transfer, u.line, &u.text,
                        "a temporary's drop on paths no branch the student wrote names: \"On this path\" would read as another mark's path (G3)");
                    continue;
                };
                text = if words.is_empty() { upper_first(rest) } else { format!("{words}, {rest}") };
            }
            operands = Some(locals);
        }
        // (Another row's "here" is not this one's: "is dropped here" reads
        // "is dropped" after "At L<n>:".)
        let plain = text.trim_end_matches('.');
        let plain = plain.strip_suffix(" here").unwrap_or(plain);
        let at_line = format!("At L{}:", u.line);
        let at_text = if plain.starts_with(&at_line) { plain.to_owned() } else { format!("{at_line} {}", lower_first(plain)) };
        // (Its function's marks: dots of code that runs and calls' logos,
        // by distance from its row, then its own column's first, then the
        // earlier row, then left to right. A temporary's drop: only its
        // operands' dots.)
        enum Near { Dot(usize), Logo(usize, usize) }
        let mut near: Vec<((usize, bool, usize, u8, i64), Near)> = Vec::new();
        for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| d.body == ix && !d.dead) {
            if operands.as_ref().is_some_and(|ops| !d.locals.iter().any(|l| ops.contains(l))) { continue; }
            near.push(((d.row.abs_diff(u.display_row), !u.about.contains(&d.var), d.row, 0, d.x), Near::Dot(i)));
        }
        if operands.is_none() {
            for &(_, r, id, _) in arrows.logos.iter().filter(|(b, _, _, _)| *b == ix) {
                let Some((d, _)) = y_of(r) else { continue };
                near.push(((d.abs_diff(u.display_row), true, d, 1, 0), Near::Logo(r, id)));
            }
        }
        near.sort_by_key(|(key, _)| *key);
        let homed = match near.first().map(|(_, n)| n) {
            Some(&Near::Dot(i)) => {
                append_drop_note(&mut pending_dots, i, &at_text, &MarkIdentity::default(), None);
                Some(contract::Home { elem: "dot", var: crate::expr_visitor_utils::display_text(&pending_dots[i].var), line: line_of_row(pending_dots[i].row), at: Some(u.line), inside: None })
            }
            Some(&Near::Logo(r, id)) => {
                let notes = logo_notes.entry(id).or_default();
                if !notes.contains(&at_text) { notes.push(at_text.clone()); }
                Some(contract::Home { elem: "fn", var: String::new(), line: y_of(r).map_or(r, |(d, _)| line_of_row(d)), at: Some(u.line), inside: None })
            }
            None => None,
        };
        if let Some(homed) = homed {
            record_home(u.body, &u.stated, transfer, &at_text, &[], &homed, &mut result_homes);
            continue;
        }
        if operands.is_some() {
            record_no_home(u.body, &u.stated, transfer, u.line, &u.text, "a temporary's drop, and no column of its operands has a mark in code that runs");
            continue;
        }
        // (A function that draws nothing, no mark of code that runs: each
        // of its calls' marks in its callers.)
        let inside_text = format!("Inside {}: {}", with_code_spans(&u.body.label), lower_first(plain));
        let mut homes: Vec<contract::Home> = Vec::new();
        for (mark, home) in &calls {
            match *mark {
                CallMark::Logo(id) => {
                    let notes = logo_notes.entry(id).or_default();
                    if !notes.contains(&inside_text) { notes.push(inside_text.clone()); }
                }
                CallMark::Dot(i) => append_drop_note(&mut pending_dots, i, &inside_text, &MarkIdentity::default(), None),
            }
            homes.push(contract::Home { at: Some(u.line), inside: Some(name.clone()), ..home.clone() });
        }
        if let Some(homed) = homes.first() {
            record_home(u.body, &u.stated, transfer, &inside_text, &[], homed, &mut result_homes);
            continue;
        }
        let why = if called {
            "its function draws nothing, and its calls have no mark in their callers: no ƒ and no dot of the call (D46.4's correction: no new ƒ)"
        } else {
            "its function draws nothing, and no function in this crate calls it (`main`, a function only called through a pointer or by the standard library, or one never called)"
        };
        record_no_home(u.body, &u.stated, transfer, u.line, &u.text, why);
    }
    // Task C: scope ends of one column that land on one spot (each exit of
    // a row with two `?`s, drawn on lanes that share an x) are one painted
    // mark: each states every exit's clause, each with its own route. (Any
    // other marks sharing a spot are distinct phases the band layout doesn't
    // separate yet, a geometry D follow-up.)
    let spot = |d: &SingleDot| (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y);
    let terminal = |d: &SingleDot| d.events.iter().all(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_scope_end" | "exit_path_drop"));
    let mut groups: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| terminal(d)) { groups.entry(spot(d)).or_default().push(i); }
    for group in groups.into_values().filter(|g| g.len() > 1) {
        let (mut lines, mut events): (Vec<String>, Vec<&'static str>) = (Vec::new(), Vec::new());
        for &i in &group {
            for line in &pending_dots[i].lines { if !lines.contains(line) { lines.push(line.clone()); } }
            for event in &pending_dots[i].events { if !events.contains(event) { events.push(event); } }
        }
        for &i in &group { pending_dots[i].lines = lines.clone(); pending_dots[i].events = events.clone(); }
    }
    // Attach `ApproxNote`s (loop one-pass notes, unreached value/exit notes,
    // source-row notes) via the shared `titles::apply_approx_notes`, then emit SVGs.
    // (The single renderer places its loop notes from the model, below.)
    let approx: Vec<_> = vd.approx_notes.iter().filter(|n| !matches!(n, ApproxNote::Loop { .. })).cloned().collect();
    titles::apply_approx_notes(&mut pending_dots, &approx, &vd.row_lines);
    // An operation's note goes on its column's dot that states an effect
    // at the operation's MIR location (the walk's event ids aren't ours).
    for note in &approx {
        let ApproxNote::Operation { hash, at: Some(at), text, .. } = note else { continue };
        for dot in pending_dots.iter_mut().filter(|d| d.hash == *hash && d.at.contains(at)) {
            dot.push_note_once(titles::DotNote::Other(text.clone()));
        }
    }
    for body in bodies {
        body_notes(body, &mut pending_dots, &source_to_panel, &vd.row_lines);
    }
    // A column whose last mark neither moves it nor ends its scope still
    // has its end stated when, by MIR, no scope end of its place runs after
    // that mark (`runs_no_further`: its last use before a call that never
    // returns or a loop nothing leaves), or when the mark is an exit's scope
    // end and every scope end of the place that runs is an exit's, stated on
    // its marks (`exits_only`: no normal path reaches the scope end). The
    // tags tell the invariant checker so; they add no text.
    {
        let effect_at = |token: &str| token.split_once('@').map(|(_, rest)| rest.split(['~', '^', '/']).next().unwrap_or(rest).to_owned());
        let mut columns: BTreeMap<(rustc_hir::def_id::DefIndex, u64), Vec<usize>> = BTreeMap::new();
        for (i, d) in pending_dots.iter().enumerate() { columns.entry((d.body, d.hash)).or_default().push(i); }
        for ((index, _), dots) in columns {
            let Some(body) = bodies.iter().find(|b| b.function.body.index == index) else { continue };
            let Some(last_y) = dots.iter().map(|&i| pending_dots[i].y).max() else { continue };
            let last: Vec<usize> = dots.iter().copied().filter(|&i| pending_dots[i].y == last_y).collect();
            if last.iter().any(|&i| pending_dots[i].events.iter().any(|e| COLUMN_ENDS.contains(e))) { continue; }
            let locals = pending_dots[last[0]].locals.clone();
            if locals.is_empty() { continue; }
            let sites: BTreeSet<rustc_middle::mir::Location> = locals.iter().flat_map(|l| body.scope_end_sites.get(l).into_iter().flatten().copied()).collect();
            let none = BTreeSet::new();
            // (A place with no scope end that runs at all: only in a body
            // that never returns; elsewhere its MIR may simply mark none.)
            let tag = if sites.is_empty() && !body.returns || !sites.is_empty() && last.iter().all(|&i| !pending_dots[i].at.is_empty()
                && pending_dots[i].at.iter().all(|&at| body.sites_after(at, &sites, &none).is_empty())) {
                Some("runs_no_further")
            } else if last.iter().all(|&i| pending_dots[i].events.iter().any(|e| e.starts_with("exit_path_")))
                && !dots.iter().any(|&i| pending_dots[i].events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope")))
                // (A parameter's scope end at the closing brace is drawn
                // wherever a path reaches it, gd1: with none drawn, its
                // ends are its exits'.)
                {
                // (A scope end the marks state, and the rest of that exit's
                // scope end after it: its storage ending, up to the place's
                // next lifetime.)
                let stated: BTreeSet<String> = dots.iter().flat_map(|&i| {
                    let d = &pending_dots[i];
                    d.at.iter().map(|at| format!("{at:?}")).chain(d.identity.effects.iter().filter_map(|t| effect_at(t))).collect::<Vec<_>>()
                }).collect();
                let starts: BTreeSet<_> = locals.iter().flat_map(|l| body.storage_starts.get(l).into_iter().flatten().copied()).collect();
                let stated_sites: Vec<_> = sites.iter().copied().filter(|at| stated.contains(&format!("{at:?}"))).collect();
                let mut covered: BTreeSet<_> = stated_sites.iter().copied().collect();
                for &at in &stated_sites { covered.extend(body.sites_after(at, &sites, &starts)); }
                (sites == covered).then_some("exits_only")
            } else { None };
            if let Some(tag) = tag {
                for i in last { pending_dots[i].events.push(tag); }
            }
        }
    }
    // tr2: each sentence a dot states, tagged with the effects it states:
    // a line keyed to an effect's MIR occurrence (`LineKey`) with that
    // dot's effects there, any other with the dot's effects.
    let effect_keys: BTreeMap<rustc_hir::def_id::DefIndex, BTreeMap<String, ((usize, usize), bool)>> = if contract::enabled() {
        bodies.iter().map(|b| (b.function.body.index, b.model.effect_ids.iter().map(|(id, _)| (effect_token(id),
            (b.model.exec_key(id.occurrence.at), matches!(id.role, Fx::BorrowEnd | Fx::HoldEnd)))).collect())).collect()
    } else { BTreeMap::new() };
    for dot in pending_dots {
        if let (true, Some(body), Some(keys)) = (contract::enabled() && !dot.never_initialized, bodies.iter().find(|b| b.function.body.index == dot.body), effect_keys.get(&dot.body)) {
            let line = rv_attrs::line_of(dot.row, &vd.panel_lines).unwrap_or(dot.row);
            // (A parameter's entry dot: its arrival from the caller, which
            // has no fact effect, `param:<name>`.)
            let arrival = dot.identity.origins.contains(&"argument").then(|| format!("param:{}", crate::expr_visitor_utils::display_text(&dot.var)));
            for (i, text) in dot.lines.iter().enumerate() {
                let mut tokens = line_tokens(&dot.identity.effects, dot.keys.get(i).copied().flatten(), keys);
                tokens.extend(arrival.clone());
                contract::statement(body.fn_line, "dot", &dot.var, line, tokens, text);
            }
            for note in &dot.notes {
                if let titles::DotNote::Other(text) = note { contract::statement(body.fn_line, "dot", &dot.var, line, dot.identity.effects.clone(), text); }
            }
        }
        let title = if dot.never_initialized {
            let name = styled_name_html(&dot.var);
            format!("A preceding closure call never returns, so {name} is never initialized and has no value to drop")
        } else {
            let mut lines = without_quoting_repeats(exit_scope_subsumed(ordered_lines(dot.lines, &dot.keys)));
            // D27: a temporary has no scope the student can see.
            if dot.var == "(temporary)" || (dot.var.starts_with("(temporary ") && dot.var.ends_with(')')) {
                let creator = bodies.iter().find(|b| b.function.body.index == dot.body)
                    .and_then(|b| dot.locals.iter().find_map(|l| b.temp_sources.get(l)));
                lines = temporary_scope_lines(lines, &styled_name_html(&dot.var), creator.map(String::as_str));
            }
            let base = merged_dot_title(&lines.into_iter().map(|l| (None, l)).collect::<Vec<_>>());
            titles::with_approx_notes(base, &dot.notes)
        };
        // (A checked-only effect is never told as what happens.)
        let title = if dot.dead && !title.starts_with(titles::CHECKED_PATH_TOOLTIP) { titles::unreachable_title(true, &title) } else { title };
        let rv = Rv::new(rv_attrs::DOT).events(&dot.events).var(&dot.var).row(dot.row).drop(dot.drop)
            .identity(&dot.identity.attrs(dot.body.as_u32())).attrs();
        // (Written out with the calls' icons, `DotLayer::flush`: a call's
        // `f` on this dot is painted over it, D42.1.)
        ensure_owner_entry(output, dot.owner_key);
        painted.glyphs.push(PaintedGlyph { hash: dot.hash, x: dot.x, y: dot.y, owner_key: dot.owner_key,
            is_member: dot.is_member, drop: dot.drop, title, rv });
    }
    if contract::enabled() { run_censuses(bodies, vd, &arrows.census, &result_homes); }
    // Arrows: the model's, drawn by the default's arrow pass (lanes, logo lanes, clearance and route
    // repair: `render_arrows_string_external_events_version`), run on the
    // model's arrows as the walk's event kinds, against these dots and
    // strokes.
    super::set_given_logo_notes(logo_notes);
    painted.positions = dot_points.iter().copied().collect();
    (painted.legs, painted.cols) = strokes.iter().copied().partition(|((x1, _), (x2, _))| (x1 - x2).abs() > 0.5);
    let (painted, width) = render_given_arrows(output, vd, layout, registry, arrows.events, arrows.ends, arrows.titles, &arrows.transfers, arrows.loans, arrows.named_ends, arrows.end_ys, arrows.identities, arrows.paths, col_lanes, painted, width);
    (bottom.max(painted.ceil() as i64), width)
}

/// tr2: what a `_` parameter's header note says (`SingleBody::wild_params`):
/// the argument comes from the caller into a parameter that binds no name,
/// so the function never uses it; a reference's loan goes on in the caller
/// at least until the call returns; a value the parameter owns is dropped
/// when the function returns (a parameter, unlike `let _ = x`, takes the
/// argument).
fn wild_params<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, def_id: rustc_span::def_id::LocalDefId) -> Vec<(usize, String, &'static str)> {
    use rustc_hir::def::DefKind;
    use rustc_middle::ty::TypeVisitableExt;
    if !matches!(tcx.def_kind(def_id), DefKind::Fn | DefKind::AssocFn) { return Vec::new(); }
    let Some(hir) = tcx.hir_maybe_body_owned_by(def_id) else { return Vec::new() };
    let f = format!("`{}`", tcx.item_name(def_id.to_def_id()));
    let env = body.typing_env(tcx);
    hir.params.iter().enumerate().filter(|(_, p)| matches!(p.pat.kind, rustc_hir::PatKind::Wild)).filter_map(|(i, _)| {
        let local = rustc_middle::mir::Local::from_usize(i + 1);
        let ty = tcx.erase_and_anonymize_regions(body.local_decls.get(local)?.ty);
        let (text, event) = if ty.is_ref() {
            (format!("The reference the caller passes for the `_` parameter binds no name: {f} never uses it, and the caller's borrow continues at least until the call returns"),
                if ty.is_mutable_ptr() { "pass_by_mutable_reference" } else { "pass_by_static_reference" })
        } else if ty.has_param() {
            (format!("The value the caller passes for the `_` parameter goes into a parameter that binds no name: {f} never uses it, and it is dropped when {f} returns"), rv_attrs::MOVE)
        } else if tcx.type_is_copy_modulo_regions(env, ty) {
            (format!("The value the caller passes for the `_` parameter is copied into a parameter that binds no name: {f} never uses it"), "copy")
        } else if ty.needs_drop(tcx, env) {
            (format!("The value the caller passes for the `_` parameter is moved into a parameter that binds no name: {f} never uses it, and it is dropped when {f} returns"), rv_attrs::MOVE)
        } else {
            (format!("The value the caller passes for the `_` parameter is moved into a parameter that binds no name: {f} never uses it"), rv_attrs::MOVE)
        };
        Some((i + 1, with_code_spans(&text), event))
    }).collect()
}

/// D58.1: the calls `body` makes to functions of this crate
/// (`SingleBody::local_calls`): a trait method's call by the method of the
/// impl it resolves to, the function whose body runs.
fn local_calls<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> Vec<(String, usize, rustc_span::def_id::DefId)> {
    use rustc_hir::def::DefKind;
    body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        let rustc_middle::mir::TerminatorKind::Call { func, .. } = &data.terminator().kind else { return None };
        let (def, args) = func.const_fn_def()?;
        let callee = rustc_middle::ty::Instance::try_resolve(tcx, body.typing_env(tcx), def, tcx.erase_and_anonymize_regions(args)).ok().flatten()
            .filter(|instance| matches!(instance.def, rustc_middle::ty::InstanceKind::Item(_))).map_or(def, |instance| instance.def_id());
        if !callee.is_local() || !matches!(tcx.def_kind(callee), DefKind::Fn | DefKind::AssocFn) { return None; }
        let at = body.terminator_loc(bb);
        let row = tcx.sess.source_map().lookup_char_pos(body.source_info(at).span.source_callsite().lo()).line;
        Some((format!("{at:?}"), row, callee))
    }).collect()
}

/// D58.4: what kind of statement one with no mark of its function on its
/// row is, by its facts (never its text): the classes cx-rv3-nhprop sorted
/// the `no_home` statements into. D58.4 homes `WildOwned`, `Never`,
/// `StaticRef`, `VecElement` and `TempDrop`; the caller's mark for the call
/// implies `WildRef`, `WildCopy`, `Constant`, `StaticCopy` and `CallResult`;
/// the rest are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoHomeClass {
    /// An owned argument moved into a `_` parameter (dropped when the call returns).
    WildOwned,
    /// A reference passed for a `_` parameter.
    WildRef,
    /// A `Copy` value passed for a `_` parameter.
    WildCopy,
    /// The note that code never runs.
    Never,
    /// A reference to a `static` returned.
    StaticRef,
    /// A value copied out of a `static`, returned.
    StaticCopy,
    /// A constant returned (`1` into a field of the return value).
    Constant,
    /// A call's whole result returned (`vec![…]` as the tail).
    CallResult,
    /// A value moved into an element of the `Vec` `vec!` creates, returned.
    VecElement,
    /// A temporary's drop where paths merge ("On this path, …").
    TempDrop,
    /// Anything else (D58.4 doesn't home it).
    Other,
}

impl NoHomeClass {
    /// Its name in nhprop's classification (`W-owned`, `T-sref`, …).
    fn code(self) -> &'static str {
        match self {
            NoHomeClass::WildOwned => "W-owned", NoHomeClass::WildRef => "W-ref", NoHomeClass::WildCopy => "W-copy",
            NoHomeClass::Never => "U-never", NoHomeClass::StaticRef => "T-sref", NoHomeClass::StaticCopy => "T-scopy",
            NoHomeClass::Constant => "T-const", NoHomeClass::CallResult => "T-vec", NoHomeClass::VecElement => "T-elem",
            NoHomeClass::TempDrop => "D-temp", NoHomeClass::Other => "other",
        }
    }

    /// The classes the caller's mark for the call already states (D58.4):
    /// recorded as omitted, implied by that mark.
    fn implied(self) -> bool {
        matches!(self, NoHomeClass::WildRef | NoHomeClass::WildCopy | NoHomeClass::Constant | NoHomeClass::StaticCopy | NoHomeClass::CallResult)
    }
}

/// The statement text of a drop on a path its own mark stands for ("On
/// this path, x is dropped here."): read with the mark's own path.
pub(super) const ON_THIS_PATH: &str = "On this path, ";

/// D58.4: a statement's class (`NoHomeClass`), from what it states: a `_`
/// parameter's event, its note kind, the drop records and the transfer.
fn no_home_class(body: &SingleBody, stated: &Stated, transfer: Option<usize>) -> NoHomeClass {
    if let Some((_, event)) = stated.wild {
        return match event {
            "copy" => NoHomeClass::WildCopy,
            e if e.starts_with("pass_by") => NoHomeClass::WildRef,
            _ => NoHomeClass::WildOwned,
        };
    }
    match stated.kind {
        "note:unreachable" => return NoHomeClass::Never,
        "note:drop" if transfer.is_none() && !stated.drops.is_empty() && stated.drops.iter().all(|id|
            body.model.drop_records.iter().any(|d| d.id == *id && d.temporary && d.route == crate::facts::schema::DropRoute::Normal)) =>
            return NoHomeClass::TempDrop,
        _ => {}
    }
    let Some(index) = transfer else { return NoHomeClass::Other };
    let t = &body.model.transfers[index];
    if t.reference && body.static_references.contains(&index) { return NoHomeClass::StaticRef; }
    if body.static_sources.contains_key(&t.at) { return NoHomeClass::StaticCopy; }
    if body.vec_elements.contains(&index) { return NoHomeClass::VecElement; }
    if body.constant_returns.contains(&index) { return NoHomeClass::Constant; }
    if t.returned && t.how == "return" && t.producer.is_some() { return NoHomeClass::CallResult; }
    NoHomeClass::Other
}

/// D58.4: the transfers into an element of the `Vec` a returned `vec!`
/// creates (`SingleBody::vec_elements`), the returned constants
/// (`SingleBody::constant_returns`) and the references to a `static`
/// (`SingleBody::static_references`), by index in the model's transfers:
/// from the producing call's callee, the operand MIR reads, and the
/// static's address that reference is taken through (rustc's static
/// identity, `check_static_ptr`).
fn returned_parts<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>,
    transfers: &[crate::facts::draw_model::transfers::Transfer]) -> (BTreeSet<usize>, BTreeSet<usize>, BTreeSet<usize>) {
    use rustc_middle::mir::{Local, Operand, Place, Rvalue, StatementKind, TerminatorKind, RETURN_PLACE};
    let assigned = |local: Local| body.basic_blocks.iter().flat_map(|data| &data.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(local) => Some(&a.1), _ => None,
    });
    // (A place reached through a static's address: `*_2` with `_2 = const
    // {alloc: &T}`, also through the reborrows and copies MIR stages it in.)
    fn through_static<'a, 'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, place: Place<'tcx>, assigned: &dyn Fn(Local) -> Option<&'a Rvalue<'tcx>>, depth: usize) -> bool {
        if depth > 8 || place.projection.first() != Some(&rustc_middle::mir::ProjectionElem::Deref) { return false; }
        match assigned(place.local) {
            Some(Rvalue::Use(Operand::Constant(c))) => c.check_static_ptr(tcx).is_some(),
            Some(Rvalue::Ref(_, _, p)) => through_static(tcx, *p, assigned, depth + 1),
            Some(Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _)) if p.projection.is_empty() =>
                through_static(tcx, tcx.mk_place_deref(*p), assigned, depth + 1),
            _ => false,
        }
    }
    let reads_static = |t: &crate::facts::draw_model::transfers::Transfer| body[t.at.block].statements.get(t.at.statement_index).is_some_and(|s| match &s.kind {
        StatementKind::Assign(a) => match &a.1 {
            Rvalue::Ref(_, _, p) => through_static(tcx, *p, &assigned, 0),
            Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _) if p.projection.is_empty() =>
                through_static(tcx, tcx.mk_place_deref(*p), &assigned, 0),
            // (A field of a returned aggregate: the operand it reads.)
            Rvalue::Aggregate(_, ops) => t.proof.operand.and_then(|o| ops.get(rustc_abi::FieldIdx::from_usize(o)))
                .and_then(Operand::place).is_some_and(|p| p.projection.is_empty() && through_static(tcx, tcx.mk_place_deref(p), &assigned, 0)),
            _ => false,
        },
        _ => false,
    });
    let mut statics = BTreeSet::new();
    let into_vec = |at: &str| body.basic_blocks.indices().map(|bb| body.terminator_loc(bb)).find(|l| format!("{l:?}") == at)
        .is_some_and(|l| matches!(&body[l.block].terminator().kind, TerminatorKind::Call { func, .. }
            if func.const_fn_def().is_some_and(|(def, _)| tcx.is_diagnostic_item(rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe"), def))));
    let (mut elements, mut constants) = (BTreeSet::new(), BTreeSet::new());
    for (i, t) in transfers.iter().enumerate() {
        if t.local == RETURN_PLACE && !t.returned && matches!(t.how, "move" | "copy") && t.producer.as_deref().is_some_and(into_vec) {
            elements.insert(i);
        }
        if t.returned {
            let read = body[t.at.block].statements.get(t.at.statement_index).and_then(|s| match &s.kind {
                StatementKind::Assign(a) => match &a.1 {
                    Rvalue::Use(op) => Some(op),
                    Rvalue::Aggregate(_, ops) => t.proof.operand.and_then(|o| ops.get(rustc_abi::FieldIdx::from_usize(o))),
                    _ => None,
                },
                _ => None,
            });
            if matches!(read, Some(Operand::Constant(_))) { constants.insert(i); }
        }
        if t.reference && reads_static(t) { statics.insert(i); }
    }
    (elements, constants, statics)
}

/// D58.4: each temporary's operands that are variables (`SingleBody::
/// temp_operands`): the named locals its value is built from, by MIR (the
/// aggregate's or the assignment's operands, followed back through the
/// moves and copies of unnamed locals they were staged in): `x` and `y`
/// for the `(x, y)` of `match (x, y)`.
fn temp_operands(body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts) -> BTreeMap<rustc_middle::mir::Local, Vec<rustc_middle::mir::Local>> {
    use rustc_middle::mir::{Local, Operand, Rvalue, StatementKind};
    let mut assigned: BTreeMap<Local, Vec<&Rvalue<'_>>> = BTreeMap::new();
    for data in body.basic_blocks.iter() {
        for st in &data.statements {
            if let StatementKind::Assign(a) = &st.kind {
                if a.0.projection.is_empty() { assigned.entry(a.0.local).or_default().push(&a.1); }
            }
        }
    }
    let named = |l: Local| facts.bindings.locals.contains_key(&l);
    let root = |mut local: Local| -> Option<Local> {
        for _ in 0..8 {
            if named(local) { return Some(local); }
            let [Rvalue::Use(Operand::Move(p) | Operand::Copy(p))] = assigned.get(&local)?.as_slice() else { return None };
            if !p.projection.is_empty() { return None; }
            local = p.local;
        }
        None
    };
    facts.temps.iter().filter_map(|t| {
        let mut out = Vec::new();
        for rvalue in assigned.get(&t.local).into_iter().flatten() {
            let ops: Vec<&Operand<'_>> = match rvalue {
                Rvalue::Aggregate(_, ops) => ops.iter().collect(),
                Rvalue::Use(op) => vec![op],
                _ => Vec::new(),
            };
            for op in ops {
                let Some(p) = op.place().filter(|p| p.projection.is_empty()) else { continue };
                if let Some(l) = root(p.local) { if !out.contains(&l) { out.push(l); } }
            }
        }
        (!out.is_empty()).then_some((t.local, out))
    }).collect()
}

/// D58.4 (G3): for each temporary's drop on the normal path, the words
/// naming the paths it drops something on (`SingleBody::temp_drop_paths`),
/// for its statement on another row's mark, where "On this path" would
/// read as that mark's path:
/// - after a merge that some incoming paths leave nothing to drop on
///   (`BodyFacts::temp_drop_inputs`), the arms of the one branch that tells
///   them apart: "On the `_` arm";
/// - else the arms the drop itself is in, or `""` where it is in none
///   (every path that reaches the row drops it).
///
/// `None` where no branch the student wrote names them.
fn temp_drop_paths(tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
    model: &BodyModel, labels: &BTreeMap<String, Vec<String>>, macro_branches: &BTreeSet<String>)
    -> BTreeMap<rustc_middle::mir::Location, Option<String>> {
    use rustc_middle::mir::BasicBlock;
    let drops: Vec<rustc_middle::mir::Location> = model.drop_records.iter()
        .filter(|d| d.temporary && d.route == crate::facts::schema::DropRoute::Normal).map(|d| d.id.occurrence.at).collect();
    if drops.is_empty() { return BTreeMap::new(); }
    // (Each labelled branch's arms: the blocks only that arm reaches.)
    // (Branches by their key, `arm_labels`'.)
    let mut entries: BTreeMap<String, BTreeMap<usize, Vec<BasicBlock>>> = BTreeMap::new();
    let mut hirs: BTreeMap<String, rustc_hir::HirId> = BTreeMap::new();
    for s in &facts.switches {
        let (Some(branch), Some(arm)) = (s.branch, s.arm) else { continue };
        let key = format!("{:?}", branch.local_id);
        if !labels.contains_key(&key) || macro_branches.contains(&key) { continue; }
        hirs.insert(key.clone(), branch);
        entries.entry(key).or_default().entry(arm).or_default().push(s.edge.successor);
    }
    // (What runs: borrowck's imaginary edges, `FalseEdge`'s from one arm's
    // candidate into the next, are no path.)
    let reach = |from: &[BasicBlock]| {
        let mut seen = BTreeSet::new();
        let mut work = from.to_vec();
        while let Some(b) = work.pop() {
            if body[b].is_cleanup || !seen.insert(b) { continue; }
            match body[b].terminator().kind {
                rustc_middle::mir::TerminatorKind::FalseEdge { real_target, .. }
                | rustc_middle::mir::TerminatorKind::FalseUnwind { real_target, .. } => work.push(real_target),
                ref kind => work.extend(kind.successors()),
            }
        }
        seen
    };
    let mut exclusive: Vec<(String, usize, BTreeSet<BasicBlock>)> = Vec::new();
    for (branch, arms) in &entries {
        let reached: BTreeMap<usize, BTreeSet<BasicBlock>> = arms.iter().map(|(arm, e)| (*arm, reach(e))).collect();
        for (arm, blocks) in &reached {
            let only: BTreeSet<BasicBlock> = blocks.iter().copied().filter(|b| reached.iter().all(|(other, bs)| other == arm || !bs.contains(b))).collect();
            exclusive.push((branch.clone(), *arm, only));
        }
    }
    let arms_of = |block: BasicBlock| -> BTreeSet<(String, usize)> {
        exclusive.iter().filter(|(_, _, only)| only.contains(&block)).map(|(b, a, _)| (b.clone(), *a)).collect()
    };
    let words = |branch: &str, arms: &BTreeSet<usize>| -> Option<String> {
        let names = labels.get(branch)?;
        let named: Vec<&String> = arms.iter().map(|a| names.get(*a)).collect::<Option<_>>()?;
        if named.is_empty() { return None; }
        let is_match = hirs.get(branch).is_some_and(|hir| matches!(tcx.hir_node(*hir), rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(..), .. })));
        Some(if is_match {
            with_code_spans(&format!("On the `{}` arm", named.iter().map(|n| n.as_str()).collect::<Vec<_>>().join("` or `")))
        } else {
            let [one] = named.as_slice() else { return None };
            format!("On the {} path", styled_name_html(one))
        })
    };
    let one_branch = |arms: &BTreeSet<(String, usize)>| -> Option<Option<String>> {
        let branches: BTreeSet<&String> = arms.iter().map(|(b, _)| b).collect();
        match branches.iter().collect::<Vec<_>>().as_slice() {
            [] => Some(None),
            [branch] => Some(words(branch, &arms.iter().map(|(_, a)| *a).collect())),
            _ => None,
        }
    };
    drops.into_iter().map(|at| {
        // (The arms the drop itself is in.)
        let outer = one_branch(&arms_of(at.block));
        let inputs = facts.temp_drop_inputs.get(&at).map(Vec::as_slice).unwrap_or_default();
        let (dropping, keeping): (Vec<_>, Vec<_>) = inputs.iter().partition(|(_, drops)| *drops);
        let named = if keeping.is_empty() || dropping.is_empty() {
            match outer { Some(None) => Some(String::new()), Some(Some(w)) => Some(w), None => None }
        } else {
            // (The one branch whose arms tell the dropping paths from the others.)
            let arms = |edges: &[&(rustc_middle::mir::Location, bool)]| edges.iter().map(|(from, _)| arms_of(from.block)).collect::<Vec<_>>();
            let (d, k) = (arms(&dropping), arms(&keeping));
            let splits: Vec<&String> = entries.keys().filter(|branch| d.iter().chain(&k).all(|set| set.iter().any(|(b, _)| b == *branch))
                && d.iter().flatten().filter(|(b, _)| b == *branch).all(|da| !k.iter().flatten().any(|ka| ka == da))).collect();
            match (splits.as_slice(), outer) {
                ([branch], Some(None)) => words(branch, &d.iter().flatten().filter(|(b, _)| b == *branch).map(|(_, a)| *a).collect()),
                _ => None,
            }
        };
        (at, named)
    }).collect()
}

/// tr2: a replacement's words with its code in code font: "the value
/// `String::from` returns", or a variable's name.
fn value_words(value: &str) -> String {
    match value.strip_prefix("the value ").and_then(|v| v.strip_suffix(" returns")) {
        Some(callee) => format!("the value {} returns", styled_name_html(callee)),
        None => match value.strip_prefix("a copy of ") {
            Some(place) => format!("a copy of {}", styled_name_html(place)),
            None => styled_name_html(value),
        },
    }
}

/// tr2: the effects a dot's line states: those of the dot's effects whose
/// MIR occurrence its `LineKey` names (an end's phase for an end), else all
/// of the dot's effects.
fn line_tokens(effects: &[String], key: Option<LineKey>, at: &BTreeMap<String, ((usize, usize), bool)>) -> Vec<String> {
    if let Some((x, y, phase)) = key {
        let own: Vec<String> = effects.iter().filter(|t| at.get(*t).is_some_and(|(k, end)| *k == (x, y) && *end == (phase == 1))).cloned().collect();
        if !own.is_empty() { return own; }
    }
    effects.to_vec()
}

/// A function's own name, as its signature writes it (`from_residual`
/// for `<Pending as FromResidual<..>>::from_residual`).
fn fn_name(body: &SingleBody) -> &str {
    body.model.function.rsplit("::").next().unwrap_or(&body.model.function)
}

/// D53: the statement of a loan's end (a `BorrowEnd` fact) that no mark
/// stands for, and the column it is about, where the end's own facts make
/// it true on its row: a caller's loan that the parameter holding it never
/// uses (D14: the caller's borrow goes on), and one a call took, which ends
/// when the call returns (D52: a desugared one named by its construct).
/// `None` otherwise: an end on a loop's exit edge, or where no column of
/// the program takes part, is not said this way.
fn d53_end_statement(body: &SingleBody, table: &StateTable, item: &crate::facts::draw_model::InventoryTransfer) -> Option<(String, String)> {
    let crate::facts::draw_model::EffectSlot::Loan(loan) = &item.id.slot else { return None };
    let info = table.loan(body.function, loan.loan)?;
    let end = body.model.ends.iter().find(|e| e.occurrence == item.id.occurrence && e.loan == loan.loan);
    let kind = crate::svg_generator::hover_messages::loan_kind_word(info).map_or(String::new(), |k| format!("{k} "));
    let holder = shown(&item.to).filter(|_| !item.to.ends_with("()") && !item.to.ends_with('!'));
    if info.source == "caller" {
        let h = holder?;
        let unused = body.model.places.get(&h).is_some_and(|p| p.locals.iter().any(|l| body.model.unused_args.contains(l)));
        let n = styled_name_html(&h);
        return unused.then(|| (h, format!("{n} isn't used in this function; the caller's borrow continues at least until the call returns")));
    }
    let lender_column = match end.and_then(|e| e.lender.as_ref()) {
        Some(Lender::Column(c) | Lender::Deref(c)) => Some(c.clone()),
        _ => shown(&item.from),
    };
    let lender = info.projected.as_ref().map(crate::svg_generator::hover_messages::projected_place_html).or_else(|| match end.and_then(|e| e.lender.as_ref()) {
        Some(Lender::Column(c)) => Some(styled_name_html(c)),
        Some(Lender::Deref(c)) => Some(format!("the data behind {}", styled_name_html(c))),
        _ => None,
    }).or_else(|| lender_column.as_deref().map(styled_name_html))?;
    let call = end.and_then(|e| e.call_return.as_deref())?;
    // (D19: an operator is named by its expression and is evaluated; D52: a
    // desugared call by its construct.)
    let operator = end.and_then(|e| e.why.iter().find_map(|w| match w {
        crate::facts::draw_model::EndWhy::CallReturns(_, Some(operator)) => Some(operator.clone()),
        _ => None,
    }));
    let text = match (protocol_construct(body, loan.loan).or(operator), call) {
        (Some(construct), _) => format!("The {kind}borrow of {lender} that {0} took ends once it has been evaluated", with_code_spans(&construct)),
        (None, call) => format!("The {kind}borrow of {lender} that {0} took ends when {0} returns", styled_name_html(call.rsplit("::").next().unwrap_or(call))),
    };
    Some((lender_column?, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leg_labels_split_into_branch_and_arm() {
        assert_eq!(leg_arms(""), vec![]);
        assert_eq!(leg_arms("17.0/23.1"), vec![("17".to_owned(), 0), ("23".to_owned(), 1)]);
    }

    #[test]
    fn fact_names_read_as_written() {
        assert_eq!(shown("as_bytes()").as_deref(), Some("as_bytes"));
        assert_eq!(shown("*s").as_deref(), Some("s"));
        assert_eq!(shown("_0"), None);
        assert_eq!(shown("<operand>"), None);
    }

    #[test]
    fn only_values_in_use_are_stroked() {
        let p = |init, live| Permission { init, partial: false, shared: false, mutable: false, reference_live: live };
        assert!(has_value(&p("own", None)));
        assert!(has_value(&p("maybe", None)));
        assert!(!has_value(&p("moved", None)));
        assert!(!has_value(&p("own", Some(false))));
    }
}
