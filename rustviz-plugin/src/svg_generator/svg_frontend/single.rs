//! The single-source renderer (#1966; the only renderer since the flip, D38).
//!
//! Draws a timeline panel from the fact layer's `DrawModel` (plus the
//! walk's labels and annotations): strokes are the model's intervals,
//! dots its boundaries, arm columns its per-place forks, arrows its
//! arrows, and the text comes from sentence templates over the boundary's
//! effects with the walk's syntax-only ingredients (`annotations.rs`).
//! It runs for every rendering: there is no other renderer to fall back to.
//!
//! It still reads these walk (2.x) inputs, which later rounds retire
//! (CR52):
//! - the RAPs of the walk's registration: a column's name, kind and flags,
//!   and `ResourceAccessPoint::drop_note` where the model has no drop note
//!   for the column's local (`BodyModel::drop_notes`, CR21, comes first);
//! - the function columns (`functions`, over `vd.external_events`);
//! - `vd.row_layout.reference_arguments`, `mem_transfers` and
//!   `call_store_notes`, keyed by the walk's event ids;
//! - the code panel's rows, which `place_external_events`
//!   (`svg_generation.rs`) lays out from the walk's events.
//!
//! It doesn't read `event_order`'s binding, the `end_placement` producers
//! or the anchor lookups.
//!
//! Layout reuses the default's rows (the code panel's row map) and column
//! positions (`compute_column_layout`), and the SVG primitives
//! (`append_line`, the dot and arrow markup, `Rv` attributes), so element
//! ids keep the `col@L{row}:{kind}:{detail}` scheme.

use crate::facts::availability::EmptyCause;
use crate::facts::draw_model::{BranchId, Leg};
use crate::facts::schema::{BodyKind, DropHow, FactBorrowKind, LoanSource};
use rustc_middle::mir::Location;
use crate::row_space::{ModelRow, RowOf, SvgRow, SvgRows};
use std::collections::{BTreeMap, BTreeSet};
use crate::facts::claims::fam2::{point as flow_point, Relation, P as FlowClaim};
use super::*;
use crate::svg_generator::data::BreakAlt;
use crate::facts::syntax_notes::{BodyAnnotation, SyntaxEffectKind as AnnKind, SyntaxIngredient as Ingredient};
use crate::facts::permission::Permission;
use crate::facts::effects::{EffectId, EffectKind as Fx};
use crate::facts::draw_model::{Arrow, Endpoint, BodyModel, CellRef, Lender, ModelBoundary, };
use crate::facts::table::{FunctionStart, ObservedCell, RowPlanColumn, StateTable};
use crate::facts::{SegmentPoint, PlaceId};
use crate::facts::call_relationships::CallId;
use super::titles::{self, ColumnIndex};
use super::super::rv_attrs::{Identity, Stands};
use super::super::statement::{Clause, NoElseKind, PathQualifier, Statement, StmtKind, render_qualifiers_head, strip_html_spans};
use crate::facts::place_wording::PlacePhrase;
use crate::facts::semantics::{BorrowTarget, LoanKind, TransferKind};
use crate::facts::draw_model::sites::{effect_token, EffectIx, PlaceIx, SiteId, SiteOrigin};
use crate::facts::claims::stated::{Registry, Request as ClaimRequest, Template as ClaimTemplate};
use crate::svg_generator::svg_frontend::text_claims;

#[path = "single/arrows.rs"]
mod arrows;
#[path = "single/render.rs"]
mod render;
#[path = "single/dot.rs"]
mod dot;
#[path = "single/joins.rs"]
mod joins;

/// clos1: closures drawn inline in the body they are written in.
#[path = "closure_inline.rs"]
pub(crate) mod closure_inline;

/// The teaching-contract coverage check's model side (`RV3_CONTRACT=1`).
#[path = "contract.rs"]
pub(crate) mod contract;
#[path = "scope.rs"]
pub(crate) mod scope;

/// One function's model with what the renderer needs beside it: the
/// fork and join rows of each branch (by the leg label's branch key) and
/// the walk's annotations for the body.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum CallArgKey {
    Borrow(Location, Location),
    Operand(Location, usize),
}

pub(crate) struct SingleBody {
    /// Its columns from the control-flow graph (`RV3_GRAPH_LINES=1`).
    pub graph: crate::facts::graph_lines::marks::Lines,
    pub(crate) claims: Option<Registry>,
    flow: std::rc::Rc<crate::facts::claims::fam2::Operands>,
    pub(crate) selection: crate::facts::selection::Selection,
    variants: BTreeSet<rustc_middle::mir::Local>,
    named_shared_returns:BTreeSet<Location>,
    /// Places whose MIR type holds only shared references (at least one `&T` and
    /// zero `&mut T`, no `UnsafeCell`/generic/opaque escape hatches), e.g.
    /// `struct H<'a> { v: Vec<&'a str> }`, `Vec<&str>`, `Option<&str>`.
    shared_only_holders: BTreeSet<PlaceId>,
    pub drops: scope::DropFacts,
    pub fn_line: usize,
    pub closing_line: usize,
    pub function: FunctionStart,
    pub model: BodyModel,
    pub branches: BTreeMap<BranchId, (Option<usize>, Option<usize>)>,
    pub branch_hirs: BTreeMap<BranchId, rustc_hir::HirId>,
    pub annotations: Vec<BodyAnnotation>,
    /// Each branch's arm names as the default's arm texts use them
    /// ("If", "Else", a match arm's pattern), by branch key.
    pub arm_labels: BTreeMap<BranchId, Vec<String>>,
    /// Branch identity comes from HIR. A pattern named If is not a keyword.
    pub match_branches: BTreeSet<BranchId>,
    /// MIR item bindings and the loans their yielded references carry.
    pub iterator_items: BTreeMap<rustc_middle::mir::Local, BTreeSet<usize>>,
    /// vfix1 (NC1): the arms (by `arm_labels`' branch key and index)
    /// whose pattern has an or-pattern, each with the MIR locations whose
    /// statement is one alternative's own (rustc's binding of `x` in
    /// `(true, x, y) | (false, y, x)` carries that `x`'s span) and that
    /// alternative as written (`alternative_labels`): the arm's label names
    /// every alternative, and a move only one of them makes is said on its
    /// alternative's path.
    pub alternative_labels: BTreeMap<(BranchId, usize), BTreeMap<rustc_middle::mir::Location, String>>,
    /// Branches (keyed as `arm_labels`) a macro's expansion writes, not the student.
    pub macro_branches: BTreeSet<BranchId>,
    /// Occurrence qualifiers, including compiler-identified `?` outcomes.
    pub path_labels: BTreeMap<BranchId, Vec<String>>,
    /// Committed switch edges dominating each MIR block, outer first.
    pub required_arms: BTreeMap<rustc_middle::mir::BasicBlock, Leg>,
    /// D26: for each MIR block, the `?` operators whose Continue (success)
    /// edge dominates it, as "successful `?` at L:C" labels (rustc's
    /// dominator tree; the Continue block has the switch as its only
    /// predecessor, so dominating the block is dominating the edge).
    pub try_success: BTreeMap<rustc_middle::mir::Location, Vec<String>>,
    /// fx8: for each drawn arm, the MIR blocks that run before any of its
    /// branch's arms is entered and from which a path enters this one
    /// (a let-chain's else arm is entered from every failing test, also
    /// after the earlier tests' bindings moved a payload).
    pub before_arm: BTreeMap<(BranchId, usize), BTreeSet<rustc_middle::mir::BasicBlock>>,
    /// Exclusive arm entries, for identifying which arm executed a call folded onto a join.
    pub committed: Vec<(BranchId, usize, rustc_middle::mir::BasicBlock)>,
    /// Calls to the compiler's Try::branch lang item.
    pub try_calls: BTreeSet<Location>,
    /// lfO (#1884): per MIR location in a let-chain's part, the words of
    /// its path (`release_ends::chain_path`): "`o` matches `Some(x)`".
    /// CR23: also a part of an `if`'s `&&`/`||` condition ("`y.len() < 10`
    /// is true"): it runs before either arm is entered.
    pub chain_parts: BTreeMap<rustc_middle::mir::Location, String>,
    /// CR23: the parts of a plain `if` condition's `&&`/`||` (not a let
    /// chain's), whose effects are said under their part's words; intR12
    /// (D58.3), vfix5: also of any other `&&`/`||`, whatever its value
    /// goes to. By location, the words.
    pub condition_parts: BTreeMap<rustc_middle::mir::Location, String>,
    /// tr3 (D22): the binding a `?` gives its success value to (the
    /// desugaring's `Continue(val)`), by MIR local: the `?`'s operand as
    /// written, and what the value is in the operand's type ("Ok value");
    /// D42: and the call the operand is, as its logo names it (`parse` of
    /// `s.parse::<i32>()?`), when it is one.
    pub try_payloads:
        BTreeMap<rustc_middle::mir::Local, (String, &'static str, Option<String>, Option<Location>, bool)>,
    /// tr3 (sk1 follow-up 1, D23): the loans a `match` or `if let` makes
    /// for its scrutinee (`match v.as_slice()`), by loan id: the construct
    /// that holds the loan wherever an arm's binding doesn't yet, before the
    /// arms and on an arm that binds nothing of it.
    pub scrutinee_loans: BTreeMap<usize, &'static str>,
    /// lfM (R1): loans issued inside a match arm's guard (`Some(x) if {
    /// r = &s; false }`): the value flow can carry one past the guard's
    /// failure into later arms by edges the program may never take.
    pub guard_loans: BTreeSet<usize>,
    /// mf7: each source conditional's keyword as the student wrote it
    /// (`if`, `match`), by its branch.
    pub branch_keywords: std::collections::HashMap<rustc_hir::HirId, &'static str>,
    /// The branches that are a `for` loop's desugared `match` on the
    /// iterator's `next()`, by branch key: the drawing shows one pass of
    /// the loop's body (D13: what the student wrote), so no place forks
    /// there. With each the loop's last line (its closing brace), where
    /// the body's path hands over to the loop's exit, and the index of the
    /// arm that runs the body (`Some(x) =>`; the other one `break`s).
    pub loop_heads: BTreeMap<BranchId, (usize, usize)>,
    /// The HIR ids a boundary's effect sits in, from its MIR location
    /// outward to the statement (`annotations::effect_ancestors`), by
    /// (place, row). An adapter: `ModelBoundary` has the location only.
    pub boundary_hirs: BTreeMap<(String, usize), Vec<rustc_hir::HirId>>,
    /// The ways out on each source row (`break`, `continue`, `return`,
    /// `?`), for the path-conditioned dots of D10.
    pub exits: BTreeMap<usize, Vec<Exit>>,
    /// cn2 F7: an exit written on a row with another of its kind, by its
    /// written position: the words that tell it apart (`exit_words`).
    pub exit_words: BTreeMap<(usize, usize), ExitWords>,
    /// vfix14a2 (NC5): each location of a `break`'s own MIR (the code of
    /// its value, `ExitPoint::own`): that `break`, and the boolean test
    /// inside its value the location is reached by (`break_values`).
    pub break_values: BTreeMap<rustc_middle::mir::Location, BreakValue>,
    /// cx-rv3-lfL K3: the rows an or-pattern is written on (`(Some(x), _) |
    /// (_, Some(x))`): its arm is entered from each alternative.
    pub or_pattern_rows: BTreeSet<usize>,
    /// cx-rv3-lfL K2 (storage ties, #513): a loan passed to a call whose
    /// signature lets it store the reference through another argument,
    /// `point(&mut hold, &t)`: the place it may be stored in, its holder
    /// variable, and whether another field's use can keep it live
    /// (`CallHolders::stores`), by loan.
    pub arg_stores: BTreeMap<(usize, CallId), (PlaceId, crate::svg_generator::data::StoreDestination)>,
    /// The place each such call's result goes to, by the same key: it may
    /// hold the loan too (`_old = mem::replace(&mut r6, &b6)`).
    pub arg_store_results: BTreeMap<(usize, CallId), crate::facts::EndPlace>,
    /// MIR-backed `mem::swap` / `replace` / `take` argument effects and
    /// destination binding names, keyed by `(call_at, borrow_at)` and
    /// `(call_at, arg_index)`.
    pub mem_arg_effects: BTreeMap<CallArgKey, (crate::facts::call_wording::ReferenceArgument, Option<String>)>,
    /// MIR-backed through-argument reference slot transfer notes, keyed by
    /// `(call_at, borrow_at)` and `(call_at, arg_index)`.
    pub call_store_notes: BTreeMap<CallArgKey, (String, String, Option<String>)>,
    /// MIR-backed `ManuallyDrop::take` call argument keys.
    pub take_calls: BTreeSet<CallArgKey>,
    /// What each call can do to a value with interior mutability it is
    /// passed by shared reference, by its argument keys (`mir_interior_calls`).
    pub interior_calls: BTreeMap<CallArgKey, crate::svg_generator::data::InteriorAccess>,
    /// MIR-typed reference locals whose pointee type has interior mutability.
    pub interior_mut_pointee_locals: BTreeSet<rustc_middle::mir::Local>,
    /// s4fix1 (Class 2): `(loan, end.occurrence)` for `LenderOnly` loan ends
    /// whose single `direct_holder` is never assigned on any MIR path through
    /// `end.occurrence` from `info.issue` (e.g. failed `if let` / `let-else`).
    pub unbound_loan_ends: BTreeSet<(usize, crate::facts::schema::Occurrence)>,
    /// s4fix1 (Class 5a): MIR locations inside a match arm's guard (`guarded_arm_attempt`),
    /// and for each guarded arm `(branch, guard_arm_idx)`, the set of other arm
    /// indices of `branch` that can be entered from the match's pattern switches
    /// without ever running that guard (e.g. `_ => ()` in `0 | 1 if { ... } => ..., _ => ()`
    /// when `n = 2`, but NOT `Some(c)` in `Some(c) if ... => ..., Some(c) => ..., None => {}`).
    pub guard_arm: BTreeMap<Location, (BranchId, usize)>,
    pub guard_bypassed_arms: BTreeMap<(BranchId, usize), BTreeSet<usize>>,
    /// txfix2: for each guarded arm, the MIR blocks of its guard (and the
    /// blocks its guard's code leaves to) that run only once the guard has
    /// turned out false (no path from them reaches the arm's own pattern
    /// bindings or body), with the guard's source. An effect of the guard
    /// there (a temporary's drop, a binding's last use) is on the guard's
    /// false path, not its arm's.
    pub guard_false_blocks: BTreeMap<(BranchId, usize), (BTreeSet<rustc_middle::mir::BasicBlock>, Option<String>)>,
    /// cx-rv3-lfL K2: an element store written `v[0] = &u`, by its row and
    /// the indexed variable: the place as written.
    pub index_stores: BTreeMap<(usize, String), String>,
    /// Every loan's typed kind, including incoming and untracked loans.
    /// A release's kind is its loan's, never the binding's mutability.
    pub loan_kinds: BTreeMap<usize, LoanKind>,
    pub writes: Vec<(crate::facts::value_flow::ReferenceWrite, Leg)>,
    /// F3 (cn2): where each part of an operand moved into a temporary
    /// aggregate goes (`ComponentDest`).
    pub component_dests: Vec<crate::facts::ComponentDest>,
    /// F8 (cn2, D46.3): the normal-route drops of the closures written in
    /// this body, which have no panel of their own (set by the driver).
    pub closure_drops: Vec<ClosureDrop>,
    /// clos1: what the code of the closures written in this body (and drawn
    /// inline) does to the variables they capture, drawn on those
    /// variables' columns (set by the driver, `closure_inline::capture_marks`).
    pub capture_marks: Vec<closure_inline::CaptureMark>,
    /// clos1: for a closure drawn inline, the frame around its rows (set by
    /// the driver, `closure_inline::frame`).
    pub closure_frame: Option<closure_inline::ClosureFrame>,
    /// clos1: a closure drawn inline that is created only in code that
    /// never runs: its code never runs either.
    pub never_created: bool,
    pub teaching: crate::facts::teaching::TeachingEffects,
    /// N2: the regions that never run, the `let … else` stores and the
    /// loops, each owed a note (`facts::notes`).
    pub dead_regions: Vec<crate::facts::notes::DeadRegion>,
    pub let_else_stores: Vec<crate::facts::notes::LetElseStore>,
    pub loop_notes: Vec<crate::facts::notes::LoopNote>,
    /// Loans issued while constructing a returned aggregate's operands.
    pub returned_operand_loans: BTreeSet<usize>,
    /// The transfers (by MIR location) whose value is read from a static,
    /// with the static's path.
    pub static_sources: BTreeMap<rustc_middle::mir::Location, String>,
    /// agg3 (D83): each store of a reference into a static, by MIR
    /// location, with the static's path (`static_reference_stores`).
    pub static_reference_stores: BTreeMap<rustc_middle::mir::Location, String>,
    /// tr2: the parameters a `_` pattern takes (`fn consume(_: T)`): the
    /// argument arrives from the caller but binds no name, so no column
    /// draws it. Its position (1-based), what its header note says, and
    /// the argument's event kind (D58.1: for a ƒ drawn for its call).
    pub wild_params: Vec<(usize, String, &'static str)>,
    /// D19: each move into an overloaded operator's call, by the move's MIR
    /// location (`{:?}`): the expression as written (`s1 + &s2`).
    pub operator_moves: BTreeMap<Location, String>,
    /// D19: per borrow (its location and holder) whose holder is an operator's
    /// call (`deref()`, `eq()`, `index()`): the method and the expression
    /// written for it, if any. Likewise per move or copy into such a call.
    pub operator_borrows_at: BTreeMap<(Location, Endpoint), (String, Option<String>)>,
    /// The calls that run and never return (no normal successor), by
    /// location: as written, and whether the callee starts a panic
    /// (`draw_model::starts_panic`). Their cleanup is the only way on,
    /// unless the third is set: a panic decided on its own row (inside its
    /// macro invocation, `assert!`, or by a branch on that row), whose row
    /// also goes on normally, with the verb that says when it happens
    /// (`draw_model::panic_decided_on_its_row`, D41).
    pub diverging: BTreeMap<rustc_middle::mir::Location, (String, bool, Option<&'static str>)>,
    /// rgap (D69.4): the calls of `diverging` that end the process
    /// (`std::process::exit` / `abort`, by their diagnostic items): they run
    /// no destructor and never unwind.
    pub process_exits: BTreeSet<rustc_middle::mir::Location>,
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
    pub array_copies: BTreeMap<(Location, String), String>,
    /// Each temporary the program's expressions create, by MIR local: the
    /// expression as written, for a mark with no fact of its own.
    pub temp_sources: BTreeMap<rustc_middle::mir::Local, String>,
    /// fubatch2 item 3: each of those calls' arguments that is a whole
    /// local moved or copied in (`consume_once(move _2)`), by position.
    pub local_call_args: BTreeMap<Location, Vec<Option<rustc_middle::mir::Local>>>,
    /// Operations on statics, in MIR order.
    static_statements: Vec<StaticStatement>,
    /// agg2 (RESULT-WRAP): a returned call's place inside the returned
    /// value, by the call's location (`ArrowRecord::at`'s spelling), and
    /// whether its result owns a resource (`always_needs_drop`: an `Option`
    /// with a `None` doesn't).
    pub returned_paths: BTreeMap<Location, (Vec<crate::facts::value_flow::ReturnPart>, bool)>,
    /// D58.4: the transfers into an element of a returned `vec!`'s `Vec`
    /// and the returned constants, by index (`returned_parts`).
    pub vec_elements: BTreeSet<usize>,
    pub constant_returns: BTreeSet<usize>,
    pub static_references: BTreeSet<usize>,
    /// home1: the locals each local's whole value is moved into, by MIR,
    /// with the row of the move (`moved_into`): `_1 = Some(move _2)` gives
    /// `_2` → (`_1`, its row).
    pub moved_into: BTreeMap<rustc_middle::mir::Local, Vec<(rustc_middle::mir::Local, usize)>>,
    /// txfix14: the whole locals each local is moved into as an operand of
    /// an aggregate MIR builds (`_18 = Team { names: move _19, .. }` gives
    /// `_19` → `_18`): there the value becomes a part of another.
    pub aggregated_into: BTreeMap<rustc_middle::mir::Local, Vec<rustc_middle::mir::Local>>,
    /// home1: each call's destination local, by the call's location
    /// (`_2 = make()` gives `_2`): where a call's result first lands.
    pub call_destinations: BTreeMap<rustc_middle::mir::Location, rustc_middle::mir::Local>,
    /// D58.4: the words naming the paths each temporary's normal drop
    /// drops something on, by the drop's location (`temp_drop_paths`).
    pub temp_drop_paths: BTreeMap<rustc_middle::mir::Location, Option<String>>,
}

impl SingleBody {
    /// txfix16: how long a caller's loan lasts, as the clauses about a
    /// borrow from the caller say it. A body no `Return` of which runs
    /// (`fn never(r: &String) -> ! { panic!(..) }`) never returns to its
    /// caller: "until the call returns" would say that it does.
    pub fn caller_borrow_lasts(&self) -> &'static str {
        if self.returns { "at least until the call returns" } else { "for the whole call, which never returns" }
    }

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
) -> BTreeMap<(Location, String), String> {
    use crate::svg_generator::hover_messages as hover;
    use rustc_middle::mir::{ProjectionElem, Rvalue, StatementKind};
    let typing_env = body.typing_env(tcx);
    let column = |loan: &crate::facts::LoanInfo| loan.lender_place.as_ref()
        .is_some_and(|p| facts.columns.iter().any(|c| c.place == *p));
    let bare_deref = |l: &crate::facts::LoanInfo| l.issue.and_then(|at| body[at.block].statements.get(at.statement_index))
        .is_some_and(|s| matches!(&s.kind, StatementKind::Assign(a)
            if matches!(a.1, Rvalue::Ref(_, _, p) if p.projection.as_slice() == [ProjectionElem::Deref])));
    let name = |l: &crate::facts::LoanInfo| {
        if let Some(p) = l.payload.as_ref().or(l.projected.as_ref()) { hover::projected_place_html(p) }
        else if let Some(through) = l.through.as_ref().filter(|_| bare_deref(l)) { format!("what {} points to", hover::styled_name_html(through)) }
        else if column(l) { hover::styled_name_html(&l.lender) }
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
        let read_only = if column(loan) {
            crate::facts::type_parts::is_freeze(tcx, typing_env, tcx.erase_and_anonymize_regions(body.local_decls[lender_local].ty))
        } else if bare_deref(loan) && loan.through.is_some() { false } else { continue };
        let active = &bindings[&location];
        let restrictions: BTreeSet<String> = facts.loans.iter().filter(|l| l.runs && l.source == LoanSource::Borrow
            && active.contains(&l.loan) && l.loan != loan.loan
            && !(bare_deref(l) && l.made_through.iter().any(|parent| active.contains(parent)))).map(name).collect();
        out.insert((location, to.clone()),
            hover::array_reference_copy(to, element, &name(loan), loan.kind == FactBorrowKind::Mut, read_only, &restrictions));
    }
    out
}

pub(crate) fn reference_writes(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
) -> Vec<(crate::facts::value_flow::ReferenceWrite, Leg)> {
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
                    // A Result iterator yields its Ok payload. The head
                    // names the Result itself and has no index projection.
                    let ty = body.local_decls[rustc_middle::mir::Local::from_usize(head.place.local)].ty;
                    write.referent = Some(if ty.peel_refs().ty_adt_def()
                        .is_some_and(|d| tcx.is_diagnostic_item(rustc_span::sym::Result, d.did())) {
                        head.place.name.clone()
                    } else {
                        format!("{}[_]", head.place.name)
                    });
                }
            }
        }
        let leg = crate::facts::draw_model::leg_label(&crate::facts::location_arms(tcx, body, facts, write.site.at));
        (write, leg)
    }).collect()
}

/// cx-rv3-lfL K2: where a call's signature lets it store the reference an
/// argument arrow passes (`SingleBody::arg_stores`), for the call's text.
fn stored_in_of(body: &SingleBody, table: &StateTable, recs: &[&crate::facts::draw_model::ArrowRecord]) -> crate::svg_generator::data::StoredIn {
    let calls: BTreeSet<_> = recs.iter().filter(|r| r.loan.is_some()).filter_map(|r| r.consumer_id).collect();
    let Some(callee) = calls.first().copied().filter(|_| calls.len() == 1) else { return Default::default() };
    let mut dests: Vec<&crate::svg_generator::data::StoreDestination> = Vec::new();
    // (Only where the holder keeps the loan to its end: where its value
    // moves on, is copied or cloned, the call's sentence must say so too,
    // which this one can't.)
    let kept_by_holder = |l: usize, holder: &PlaceId| {
        let ends: Vec<_> = body.model.ends.iter().filter(|e| e.loan == l).collect();
        let own = |place: &PlaceId| holder.contains(place);
        !ends.is_empty() && ends.iter().all(|e| e.holders.iter().filter(|h| h.live || h.proven).all(|h| own(&h.place.id())))
            // (Nor a value made from the holder's, `let it = va.iter()`,
            // `let rc = vc[0]`, that the facts list as a holder too.)
            && table.loan(body.function, l).is_none_or(|i| i.holders.iter().all(|h| own(h)
                || body.arg_store_results.get(&(l, callee)).is_some_and(|r| r.id() == *h)))
    };
    for (l, (place, d)) in recs.iter().filter_map(|r| r.loan).filter_map(|l| body.arg_stores.get(&(l, callee)).map(|d| (l, d))) {
        if !kept_by_holder(l, place) { return Default::default(); }
        if !dests.contains(&d) { dests.push(d); }
    }
    match dests.as_slice() {
        [d] => crate::svg_generator::data::StoredIn(Some((*d).clone()), Vec::new(), Vec::new(), false, Vec::new(), false, Vec::new()),
        _ => Default::default(),
    }
}

/// `SingleBody::index_stores`.
pub(crate) fn index_stores(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> BTreeMap<(usize, String), String> {
    struct V<'tcx> { tcx: rustc_middle::ty::TyCtxt<'tcx>, out: BTreeMap<(usize, String), Option<String>> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let rustc_hir::ExprKind::Assign(lhs, _, _) = e.kind {
                if let rustc_hir::ExprKind::Index(base, _, _) = lhs.kind {
                    if let rustc_hir::ExprKind::Path(rustc_hir::QPath::Resolved(None, path)) = base.kind {
                        if let (rustc_hir::def::Res::Local(_), false) = (path.res, lhs.span.from_expansion()) {
                            let sm = self.tcx.sess.source_map();
                            if let (Ok(name), Ok(text)) = (sm.span_to_snippet(base.span), sm.span_to_snippet(lhs.span)) {
                                let row = sm.row_of(lhs.span).0;
                                let e = self.out.entry((row, name)).or_insert_with(|| Some(text.clone()));
                                if e.as_deref() != Some(text.as_str()) { *e = None; }
                            }
                        }
                    }
                }
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, out: BTreeMap::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out.into_iter().filter_map(|(k, t)| Some((k, t?))).collect()
}

/// `SingleBody::or_pattern_rows`.
pub(crate) fn or_pattern_rows(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> BTreeSet<usize> {
    struct V<'tcx> { tcx: rustc_middle::ty::TyCtxt<'tcx>, out: BTreeSet<usize> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_pat(&mut self, p: &'tcx rustc_hir::Pat<'tcx>) {
            if matches!(p.kind, rustc_hir::PatKind::Or(_)) && !p.span.from_expansion() {
                let sm = self.tcx.sess.source_map();
                let (a, b) = (sm.row_of(p.span).0, sm.end_row_of(p.span).0);
                self.out.extend(a..=b);
            }
            rustc_hir::intravisit::walk_pat(self, p);
        }
    }
    let mut v = V { tcx, out: BTreeSet::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}

impl SingleBody {

}

impl SingleBody {
}

/// Each loan's kind by identity, including loans without a displayed Borrow fact.
pub(crate) fn loan_kinds(facts: &crate::facts::BodyFacts) -> BTreeMap<usize, LoanKind> {
    facts.loans.iter().map(|loan| (loan.loan, LoanKind::from(loan.kind))).collect()
}

/// Only a unique compiler local identifies a displayed column unambiguously.

/// A displayed arrow may coalesce MIR occurrences. Only facts agreed by all
/// its loans can describe the borrowed place; display equality is not loan identity.
fn arrow_borrow_facts(
    body: &SingleBody, table: &StateTable, arrow: &Arrow,
    places: &[PlaceId],
) -> (BorrowTarget, Option<crate::facts::semantics::ValueType>) {
    let mut facts = body.model.arrow_records.iter().filter(|r| r.arrow == *arrow)
        .filter(|r| !r.coercion_input)
        .filter_map(|r| r.loan).map(|id| table.loan(body.function, id)
            .map(|loan| (loan.target_for(places), loan.borrowed_type)));
    let Some(Some(first)) = facts.next() else { return (BorrowTarget::Unknown, None) };
    if facts.all(|other| other == Some(first)) { first } else { (BorrowTarget::Unknown, None) }
}

/// A way out of a scope written on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Exit { BreakLoop, BreakBlock, Continue, Return, Try }

impl Exit {

    /// The path condition of a D10 dot ("If the loop ends through the
    /// `break` at L12").
    fn condition(self, row: usize) -> String {
        let row = crate::row_space::shown_line(row);
        match self {
            Exit::BreakLoop => format!("If the loop ends through the `break` at L{row}"),
            Exit::BreakBlock => format!("If the block ends through the `break` at L{row}"),
            Exit::Continue => format!("If the loop goes on through the `continue` at L{row}"),
            Exit::Return => format!("If the function returns through the `return` at L{row}"),
            Exit::Try => "If the `?` here returns early".to_owned(),
        }
    }
}

impl SingleBody {

    /// vfix14a2 (NC5): the D10 condition of a `break` (`exit`, written on
    /// `row`) for a value stored at the locations `at`: which `break` by
    /// its column where its row has another (`exit_words_at`), and the
    /// test inside its value that stores it ("… at L5 when d is true").
    /// Values of several `break`s (one arrow for two calls) name each.
    /// `None` where a location isn't a `break`'s and its row has more than
    /// one: which `break` it is isn't known.
    pub(super) fn break_value_condition(&self, exit: Exit, row: usize, at: impl IntoIterator<Item = rustc_middle::mir::Location>) -> Option<String> {
        let mut values = BTreeSet::new();
        for at in at {
            match self.break_values.get(&at) {
                Some(v) => { values.insert(v); }
                None => return Some(self.row_exit_text(exit, row)),
            }
        }
        let words = |v: &BreakValue| {
            let base = self.exit_words_at(Some(v.written), row).map_or_else(|| self.exit_cond_text(exit, row), |(text, _)| text);
            match &v.test {
                Some((name, value)) => format!("{base} when {} is {value}", styled_name_html(name)),
                None => base,
            }
        };
        match values.len() {
            0 => Some(self.row_exit_text(exit, row)),
            1 => values.first().map(|v| words(v)),
            _ => Some(values.iter().enumerate().map(|(i, v)| {
                let w = words(v);
                if i == 0 { w } else { w.replacen("If ", "or if ", 1) }
            }).collect::<Vec<_>>().join(", ")),
        }
    }

    /// vfix14a2 (NC5): an exit named by its row alone, where which of the
    /// row's exits of its kind it is isn't known (`exit_words` holds the
    /// row's exits when it has several of a kind): "one of the `break`s".
    pub(super) fn row_exit_text(&self, exit: Exit, row: usize) -> String {
        use crate::facts::exits::ExitKind;
        let kind = match exit {
            Exit::BreakLoop | Exit::BreakBlock => ExitKind::Break,
            Exit::Continue => ExitKind::Continue,
            Exit::Return => ExitKind::Return,
            Exit::Try => ExitKind::Try,
        };
        let several = self.exit_words.range((row, 0)..=(row, usize::MAX)).filter(|(_, w)| w.kind == kind).count() > 1;
        match exit {
            Exit::BreakLoop if several => format!("If the loop ends through one of the `break`s at L{}", crate::row_space::shown_line(row)),
            Exit::BreakBlock if several => format!("If the block ends through one of the `break`s at L{}", crate::row_space::shown_line(row)),
            _ => self.exit_cond_text(exit, row),
        }
    }

    fn exit_cond_text(&self, exit: Exit, row: usize) -> String {
        let text = exit.condition(row);
        if self.closure_frame.is_some() { text.replacen("If the function returns", "If the closure returns", 1) } else { text }
    }
}

/// cn2 F7: what tells an exit apart from another of its kind written on
/// its row: its kind, where it goes, and its arm's test where that arm is
/// an `if` on a plain boolean place (the place as written, and its value).
pub(crate) struct ExitWords {
    kind: crate::facts::exits::ExitKind,
    target: crate::facts::exits::ExitTarget,
    test: Option<(String, bool)>,
}

impl SingleBody {
    /// vfix1 (NC1): the or-pattern alternative, as written, whose own
    /// statement is at `at` (`alternative_labels`: a location lies in one
    /// pattern's span, so in at most one arm's).
    pub(crate) fn alternative_of(&self, at: rustc_middle::mir::Location) -> Option<String> {
        self.alternative_labels.values().find_map(|alternatives| alternatives.get(&at).cloned())
    }

    /// cn2 F7: the D10 condition of the exit written at `at`, where its row
    /// has another exit of its kind (`exit_words`), said on `row` (the row
    /// the caller names it on) and its written column.
    fn exit_words_at(&self, at: Option<(usize, usize)>, row: usize) -> Option<(String, Option<(LoopExitKind, usize)>)> {
        use crate::facts::exits::{ExitTarget, ExitKind};
        let at = at?;
        let w = self.exit_words.get(&at)?;
        let col = at.1;
        let shown = crate::row_space::shown_line(row);
        let (how, kind) = match (w.kind, w.target) {
            (ExitKind::Return, _) => (format!("the {} returns through the `return` at L{shown}:C{col}", if self.closure_frame.is_some() { "closure" } else { "function" }), None),
            (ExitKind::Break, ExitTarget::LoopExit(_)) => (format!("the loop ends through the `break` at L{shown}:C{col}"), Some((LoopExitKind::Break, shown))),
            (ExitKind::Break, ExitTarget::BlockEnd(_)) => (format!("the block ends through the `break` at L{shown}:C{col}"), None),
            (ExitKind::Break, _) => (format!("the path leaves through the `break` at L{shown}:C{col}"), None),
            (ExitKind::Continue, _) => (format!("the loop goes on through the `continue` at L{shown}:C{col}"), Some((LoopExitKind::Continue, shown))),
            (ExitKind::Try, _) => (format!("the `?` at L{shown}:C{col} returns early"), None),
            (ExitKind::Diverge, _) => return None,
        };
        Some(match &w.test {
            Some((name, value)) => (format!("If {} is {value} and {how}", styled_name_html(name)), None),
            None => (format!("If {how}"), kind),
        })
    }
}

/// cn2 F7: the D10 condition of each exit that shares its written row with
/// another exit of its kind (`if c { …; return; } else { return; }`), by its
/// written position (`ExitPoint::written`): its column, and the test that
/// selects its innermost arm where that arm is an `if` on a plain boolean
/// place ("If c is true and the function returns through the `return` at
/// L107:C23"). Other exits keep `Exit::condition`'s row-only words.
pub(crate) fn exit_words(tcx: rustc_middle::ty::TyCtxt<'_>, points: &[crate::facts::exits::ExitPoint]) -> BTreeMap<(usize, usize), ExitWords> {
    use crate::facts::exits::ExitKind;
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

/// vfix14a2 (NC5): where a location of a `break`'s value runs: the
/// `break`'s written position (line, 1-based column), and the outcome of a
/// boolean test written inside the value that alone reaches the location
/// (`break 'outer if d { a } else { b }` stores a only when d is true).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct BreakValue {
    pub written: (usize, usize),
    pub test: Option<(String, bool)>,
    /// The number of locations of the `break`'s own MIR: of nested
    /// `break`s (`break 'a loop { break x }`), the innermost is kept.
    size: usize,
}

/// vfix14a2 (NC5): `SingleBody::break_values`, from each `break`'s own MIR
/// (`ExitPoint::own`, every location whose HIR is inside the `break`) and
/// the boolean switch that alone reaches the location (`bool_test`), when
/// that switch is itself inside the `break`.
pub(crate) fn break_values<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts,
    points: &[crate::facts::exits::ExitPoint],
) -> BTreeMap<rustc_middle::mir::Location, BreakValue> {
    let mut out: BTreeMap<rustc_middle::mir::Location, BreakValue> = BTreeMap::new();
    for p in points.iter().filter(|p| p.kind == crate::facts::exits::ExitKind::Break) {
        for &at in &p.own {
            if out.get(&at).is_some_and(|v| v.size <= p.own.len()) { continue; }
            let test = crate::facts::draw_model::bool_test(tcx, body, facts, at.block, true)
                .filter(|(switch, ..)| p.own.contains(switch)).map(|(_, name, value)| (name, value));
            out.insert(at, BreakValue { written: p.written, test, size: p.own.len() });
        }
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
                // (not the `break` a `for` / `while` loop desugars to: no
                // `break` is written there. A `?` in a `try` block breaks
                // out of the block, and stays an exit.)
                ExprKind::Break(..) if matches!(e.span.desugaring_kind(),
                    Some(rustc_span::DesugaringKind::ForLoop | rustc_span::DesugaringKind::WhileLoop)) => None,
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
                // (An exit a macro writes is on the macro call's line.)
                let line = self.tcx.row_of(e.span.source_callsite()).0;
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

/// The permission a cell shows (`draw_model`'s rule, which is private).
fn permission_of(cell: crate::facts::table::RowCell<'_>) -> Permission {
    crate::facts::permission::Drawn::of(cell).permission()
}

/// The adapter for annotation lookup: every boundary's HIR ancestry.
pub(crate) fn boundary_hirs(
    tcx: rustc_middle::ty::TyCtxt<'_>, body: &rustc_middle::mir::Body<'_>, model: &BodyModel,
) -> BTreeMap<(String, usize), Vec<rustc_hir::HirId>> {
    use rustc_utils::BodyExt;
    let mut out: BTreeMap<(String, usize), Vec<rustc_hir::HirId>> = BTreeMap::new();
    for place in model.places.values() {
        let name = &place.name;
        for b in &place.boundaries {
            let Some(at) = b.at else { continue };
            let ancestors = crate::facts::syntax_notes::effect_ancestors(tcx, body.location_to_hir_id(at));
            let entry = out.entry((name.clone(), b.row)).or_default();
            for hir in ancestors {
                if !entry.contains(&hir) { entry.push(hir); }
            }
        }
    }
    out
}

const CHAIN_FAILURE: &str = "a test in the chain fails";

/// The arm names of every branch of a body (`hover_messages`'s arm texts
/// take them: "If", "Else", "If let", a match arm's pattern).
pub(crate) fn arm_labels(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts, compact: bool,
) -> BTreeMap<BranchId, Vec<String>> {
    use rustc_hir::{ExprKind, Node};
    // A let-chain is a series of pattern tests, not a Rust expression
    // that can sensibly be followed by "is false".
    fn let_chain(test: &rustc_hir::Expr<'_>) -> bool {
        match test.kind {
            ExprKind::Let(..) => true,
            ExprKind::Binary(op, a, b) if op.node == rustc_hir::BinOpKind::And =>
                let_chain(a) || let_chain(b),
            _ => false,
        }
    }
    let mut out = BTreeMap::new();
    for switch in &facts.switches {
        let Some(branch) = switch.branch else { continue };
        let key = crate::facts::draw_model::branch_key(branch);
        if out.contains_key(&key) { continue; }
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let labels = match expr.kind {
            ExprKind::If(cond, _, els) => {
                let first = if matches!(cond.kind, ExprKind::Let(..)) { crate::svg_generator::data::IF_LET_ARM } else { "If" };
                // (D71.3: an `if` with no `else` has no written else path:
                // it is where the condition is false, or for an `if let`
                // where the pattern doesn't match.)
                let second = if els.is_some() { "Else" }
                    else if matches!(cond.kind, ExprKind::Let(..)) { crate::svg_generator::data::NO_ELSE_LET_ARM }
                    else { crate::svg_generator::data::NO_ELSE_ARM };
                // The switch identifies the branch; its condition span only
                // supplies the words, never the path's identity.
                let mut test = cond;
                while let ExprKind::DropTemps(inner) = test.kind { test = inner; }
                let literal = matches!(test.kind, ExprKind::Lit(lit) if matches!(lit.node, rustc_ast::LitKind::Bool(_)));
                let second = if second == crate::svg_generator::data::NO_ELSE_ARM && literal {
                    format!("condition false: {}", crate::svg_generator::data::SKIPPED_BODY_CASE)
                } else if compact && second == crate::svg_generator::data::NO_ELSE_ARM
                    && let_chain(test) && matches!(test.kind, ExprKind::Binary(..)) {
                    format!("condition false: {CHAIN_FAILURE}")
                } else if second == crate::svg_generator::data::NO_ELSE_ARM && !cond.span.from_expansion() {
                    tcx.sess.source_map().span_to_snippet(cond.span).ok()
                        .map(|s| format!("condition false: `{}` is false", crate::utils::one_line(&s).replace('`', "&#96;")))
                        .unwrap_or_else(|| second.to_owned())
                } else { second.to_owned() };
                vec![first.to_owned(), second]
            }
            // CR18: an arm by its pattern and guard as written, on one line
            // (`Some(s) if s.len() > 3`); arms that still read alike (two
            // `Some(s)` arms told apart by an inner pattern a snippet can't
            // show, a macro's) by their place in the `match` too.
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => {
                let snippet = |span: rustc_span::Span| tcx.sess.source_map().span_to_snippet(span).map(|t| crate::utils::one_line(&t)).unwrap_or_default();
                let written: Vec<String> = arms.iter().map(|arm| match arm.guard {
                    Some(guard) => format!("{} if {}", snippet(arm.pat.span), snippet(guard.span)),
                    None => snippet(arm.pat.span),
                }).collect();
                written.iter().enumerate().map(|(i, label)| {
                    if written.iter().filter(|other| *other == label).count() > 1 { format!("{label} (arm {})", i + 1) } else { label.clone() }
                }).collect()
            }
            _ => continue,
        };
        out.insert(key, labels);
    }
    out
}

/// vfix1 (NC1): `SingleBody::alternative_labels`. Each `match` arm's
/// pattern (with its guard) and each `if let`'s pattern (its `if` arm) that
/// has an or-pattern; for each MIR location whose span (rustc's own: a
/// binding's statement has the binding's span) lies inside one
/// alternative, the pattern as written with each or-pattern around that
/// span narrowed to the alternative it lies in: `(true, x, y)` for the
/// `x` of `(true, x, y) | (false, y, x)`, `Some(Ok(s))` for the first `s`
/// of `Some(Ok(s) | Err(s))`. A location in no alternative (the arm's
/// body, a test of the whole pattern) has no entry: its arm's label holds.
pub(crate) fn alternative_labels<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts,
) -> BTreeMap<(BranchId, usize), BTreeMap<rustc_middle::mir::Location, String>> {
    use rustc_hir::{ExprKind, Node, PatKind};
    let sm = tcx.sess.source_map();
    let mut out: BTreeMap<(BranchId, usize), BTreeMap<rustc_middle::mir::Location, String>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for branch in facts.switches.iter().filter_map(|s| s.branch) {
        let key = crate::facts::draw_model::branch_key(branch);
        if !seen.insert(key.clone()) { continue; }
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let mut pats: Vec<(usize, &'tcx rustc_hir::Pat<'tcx>, Option<&'tcx rustc_hir::Expr<'tcx>>)> = Vec::new();
        match expr.kind {
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => pats.extend(arms.iter().enumerate().map(|(i, arm)| (i, arm.pat, arm.guard))),
            // (An `if let`'s pattern, also each `let` of a let chain: the
            // `if` arm's, arm 0.)
            ExprKind::If(cond, ..) => {
                let mut stack = vec![cond];
                while let Some(e) = stack.pop() {
                    match e.kind {
                        ExprKind::Let(l) => pats.push((0, l.pat, None)),
                        ExprKind::DropTemps(inner) => stack.push(inner),
                        ExprKind::Binary(op, a, b) if op.node == rustc_hir::BinOpKind::And => { stack.push(a); stack.push(b); }
                        _ => {}
                    }
                }
            }
            _ => continue,
        }
        for (arm, pat, guard) in pats {
            if pat.span.from_expansion() { continue; }
            let mut ors: Vec<(rustc_span::Span, &'tcx [rustc_hir::Pat<'tcx>])> = Vec::new();
            struct Ors<'tcx>(Vec<(rustc_span::Span, &'tcx [rustc_hir::Pat<'tcx>])>);
            impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Ors<'tcx> {
                fn visit_pat(&mut self, p: &'tcx rustc_hir::Pat<'tcx>) {
                    if let PatKind::Or(alts) = p.kind { self.0.push((p.span, alts)); }
                    rustc_hir::intravisit::walk_pat(self, p);
                }
            }
            let mut v = Ors(Vec::new());
            rustc_hir::intravisit::Visitor::visit_pat(&mut v, pat);
            ors.extend(v.0);
            if ors.is_empty() { continue; }
            let entry = out.entry((key.clone(), arm)).or_default();
            let guard = guard.and_then(|g| sm.span_to_snippet(g.span).ok()).map(|g| crate::utils::one_line(&g));
            for (block, data) in body.basic_blocks.iter_enumerated() {
                for statement_index in 0..=data.statements.len() {
                    let at = rustc_middle::mir::Location { block, statement_index };
                    let span = body.source_info(at).span;
                    if span.from_expansion() || !pat.span.contains(span) { continue; }
                    let Some(text) = alternative_text(sm, pat.span, &ors, span) else { continue };
                    let text = crate::utils::one_line(&text);
                    entry.insert(at, match &guard { Some(g) => format!("{text} if {g}"), None => text });
                }
            }
        }
    }
    out
}

/// `pattern` (its span) as written, with each or-pattern of `ors` that
/// holds `span` replaced by its alternative that holds `span`; `None` when
/// no or-pattern holds it, or one does and none of its alternatives do.
fn alternative_text(sm: &rustc_span::source_map::SourceMap, pattern: rustc_span::Span,
    ors: &[(rustc_span::Span, &[rustc_hir::Pat<'_>])], span: rustc_span::Span) -> Option<String> {
    // (Outermost first: each one's chosen alternative holds the next.)
    let mut chain: Vec<(rustc_span::Span, rustc_span::Span)> = Vec::new();
    for (or, alts) in ors.iter().filter(|(or, _)| or.contains(span)) {
        chain.push((*or, alts.iter().find(|alt| alt.span.contains(span))?.span));
    }
    if chain.is_empty() { return None; }
    chain.sort_by_key(|(or, _)| std::cmp::Reverse(or.hi() - or.lo()));
    let snippet = |s: rustc_span::Span| sm.span_to_snippet(s).ok();
    let mut text = snippet(chain.last()?.1)?;
    for k in (0..chain.len()).rev() {
        let parent_span = if k == 0 { pattern } else { chain[k - 1].1 };
        let parent = snippet(parent_span)?;
        let lo = (chain[k].0.lo() - parent_span.lo()).0 as usize;
        let hi = (chain[k].0.hi() - parent_span.lo()).0 as usize;
        text = format!("{}{text}{}", parent.get(..lo)?, parent.get(hi..)?);
    }
    Some(text)
}

fn path_labels(tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts) -> BTreeMap<BranchId, Vec<String>> {
    use rustc_hir::{ExprKind, LangItem, MatchSource, Node, PatKind};
    let mut labels = arm_labels(tcx, facts, false);
    // (bkfix 14: a `?` is named by its column only where its line has
    // another `?`: "the early-return `?` at L2", else "at L2:C13".)
    let tries: BTreeSet<(usize, usize)> = facts.switches.iter().filter_map(|s| s.branch)
        .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch)))
        .filter_map(|branch| match tcx.hir_node(branch) {
            Node::Expr(expr) if matches!(expr.kind, ExprKind::Match(_, _, MatchSource::TryDesugar(_))) => {
                let (row, col) = tcx.row_col_at(expr.span.source_callsite().lo());
                Some((row.0, col))
            }
            _ => None,
        }).collect();
    for branch in facts.switches.iter().filter_map(|s| s.branch)
        .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch))) {
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let ExprKind::Match(scrutinee, arms, MatchSource::TryDesugar(_)) = expr.kind else { continue };
        let typeck = tcx.typeck(expr.hir_id.owner);
        let Some(adt) = typeck.expr_ty(scrutinee).ty_adt_def() else { continue };
        let (row, col) = tcx.start_of(expr.span.source_callsite());
        let names: Option<Vec<_>> = arms.iter().map(|arm| {
            // (The desugaring writes `Continue { 0: val }`, a struct pattern.)
            let (PatKind::TupleStruct(ref path, _, _) | PatKind::Struct(ref path, _, _)) = arm.pat.kind else { return None };
            let variant = adt.variant_of_res(typeck.qpath_res(path, arm.pat.hir_id));
            let outcome = if tcx.is_lang_item(variant.def_id, LangItem::ControlFlowContinue) { "successful" }
                else if tcx.is_lang_item(variant.def_id, LangItem::ControlFlowBreak) { "early-return" }
                else { return None };
            let alone = tries.iter().filter(|(line, _)| *line == row.0).count() == 1;
            let line = crate::row_space::shown_line(row.0);
            Some(if alone { format!("{outcome} `?` at L{line}") } else { format!("{outcome} `?` at L{line}:C{col}") })
        }).collect();
        if let Some(names) = names { labels.insert(crate::facts::draw_model::branch_key(branch), names); }
    }
    // (sp2: a `let … else` is a branch too: arm 0 its `else` block, arm 1
    // the path where its pattern matches. Without labels a leg through it
    // was named by its other arms alone, a wider path: "On the If path"
    // for the path where c is true and the pattern matches.)
    for branch in facts.switches.iter().filter_map(|s| s.branch)
        .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch))) {
        match tcx.hir_node(branch) {
            Node::LetStmt(stmt) if stmt.els.is_some() => {
                labels.insert(crate::facts::draw_model::branch_key(branch),
                    vec![crate::svg_generator::data::NO_ELSE_LET_ARM.to_owned(), crate::svg_generator::data::LET_ELSE_MATCH_ARM.to_owned()]);
            }
            Node::Expr(expr) => {
                if let ExprKind::Binary(op, lhs, _) = expr.kind {
                    if matches!(op.node, rustc_hir::BinOpKind::And | rustc_hir::BinOpKind::Or) && !lhs.span.from_expansion() {
                        if let Ok(snip) = tcx.sess.source_map().span_to_snippet(lhs.span) {
                            let cond = crate::utils::one_line(&snip).replace('`', "&#96;");
                            let (arm0, arm1) = if op.node == rustc_hir::BinOpKind::And {
                                (format!("condition true: `{cond}` is true"), format!("condition false: `{cond}` is false"))
                            } else {
                                (format!("condition false: `{cond}` is false"), format!("condition true: `{cond}` is true"))
                            };
                            labels.entry(crate::facts::draw_model::branch_key(branch)).or_insert_with(|| vec![arm0, arm1]);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    // (A macro's own branch, `assert_eq!`'s `if`, is no path the student
    // wrote: it has no label.)
    for branch in facts.switches.iter().filter_map(|s| s.branch)
        .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch))) {
        if crate::facts::draw_model::is_macro_expansion(tcx.hir_span(branch)) { labels.remove(&crate::facts::draw_model::branch_key(branch)); }
    }
    labels
}

fn before_arm(body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts)
    -> BTreeMap<(BranchId, usize), BTreeSet<rustc_middle::mir::BasicBlock>> {
    use rustc_middle::mir::{BasicBlock, START_BLOCK};
    let mut entries: BTreeMap<BranchId, BTreeMap<usize, BTreeSet<BasicBlock>>> = BTreeMap::new();
    for switch in &facts.switches {
        let (Some(branch), Some(arm)) = (switch.branch, switch.arm) else { continue };
        entries.entry(crate::facts::draw_model::branch_key(branch)).or_default().entry(arm).or_default().insert(switch.edge.successor);
    }
    let mut into = rustc_index::IndexVec::from_elem(Vec::new(), &body.basic_blocks);
    for (b, data) in body.basic_blocks.iter_enumerated() { for n in crate::facts::graph::borrow_edges(data.terminator()) { into[n].push(b); } }
    let mut out = BTreeMap::new();
    for (key, arms) in entries {
        let all: BTreeSet<BasicBlock> = arms.values().flatten().copied().collect();
        // (The blocks before any arm: reached without entering one.)
        let mut pre = BTreeSet::new();
        let mut work = vec![START_BLOCK];
        while let Some(block) = work.pop() {
            if all.contains(&block) || !pre.insert(block) { continue; }
            work.extend(crate::facts::graph::borrow_edges(body.basic_blocks[block].terminator()));
        }
        for (arm, entry) in &arms {
            // (Back from the arm's entries.)
            let mut reaches: BTreeSet<BasicBlock> = BTreeSet::new();
            let mut work: Vec<BasicBlock> = entry.iter().copied().collect();
            while let Some(block) = work.pop() {
                for &b in &into[block] { if pre.contains(&b) && reaches.insert(b) { work.push(b); } }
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
        }).and_then(|i| labels.get(&crate::facts::draw_model::branch_key(branch))?.get(i)) else { continue };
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
    continues.retain(|(c, sw, _, _)| crate::facts::graph::incoming(body, *c).iter().all(|p| p == sw || dom.dominates(*c, *p)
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

/// lfM (R1): `SingleBody::guard_loans`, by the issuing statement's span
/// inside a written arm guard.
fn guard_loans<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts) -> BTreeSet<usize> {
    struct Guards { spans: Vec<rustc_span::Span> }
    impl<'v> rustc_hir::intravisit::Visitor<'v> for Guards {
        fn visit_arm(&mut self, arm: &'v rustc_hir::Arm<'v>) {
            if let Some(g) = arm.guard { if !g.span.from_expansion() { self.spans.push(g.span); } }
            rustc_hir::intravisit::walk_arm(self, arm);
        }
    }
    let Some(local) = body.source.def_id().as_local() else { return BTreeSet::new() };
    let mut guards = Guards { spans: Vec::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut guards, tcx.hir_body_owned_by(local));
    if guards.spans.is_empty() { return BTreeSet::new(); }
    facts.loans.iter().filter_map(|info| {
        let span = body.source_info(info.issue?).span.source_callsite();
        guards.spans.iter().any(|g| g.contains(span)).then_some(info.loan)
    }).collect()
}

/// s4fix1 (Class 2): MIR reachability check for `LenderOnly` loan ends whose
/// single `direct_holder` is never assigned on any MIR path from `info.issue`
/// to `end.occurrence` (e.g. failed `if let Some(a) = &x` or `let-else`).
fn unbound_loan_ends<'tcx>(
    body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts,
    ends: &[crate::facts::draw_model::EndOccurrence],
) -> BTreeSet<(usize, crate::facts::schema::Occurrence)> {
    use rustc_middle::mir::{BasicBlock, StatementKind, TerminatorKind};
    let mut out = BTreeSet::new();
    for end in ends {
        if !matches!(end.endpoint, crate::facts::draw_model::EndEndpoint::LenderOnly)
            || end.reason != crate::facts::draw_model::EndReason::LoanEnds
        {
            continue;
        }
        let Some(info) = facts.loans.iter().find(|i| i.loan == end.loan) else { continue };
        let Some(issue) = info.issue else { continue };
        let Some(holder) = info.direct_holders.first().filter(|one| info.direct_holders.len() == 1 && one.projection.is_empty()) else {
            continue;
        };
        let target_local = holder.local;
        let target_at = end.occurrence.at;
        let target_succ = end.occurrence.successor;
        let target_in_cleanup = body.basic_blocks[target_succ.unwrap_or(target_at).block].is_cleanup;

        let mut seen: BTreeSet<(BasicBlock, bool)> = BTreeSet::new();
        let mut queue: Vec<(BasicBlock, usize, bool)> = vec![(issue.block, issue.statement_index, false)];
        let mut reached_written = false;

        // First: is `target_local` written on a path from `issue` to `end.occurrence`?
        'bfs: while let Some((bb, from_stmt, mut written)) = queue.pop() {
            let data = &body.basic_blocks[bb];
            for idx in from_stmt..data.statements.len() {
                let loc = Location { block: bb, statement_index: idx };
                if loc == issue && !(bb == issue.block && from_stmt == issue.statement_index) {
                    continue 'bfs;
                }
                if matches!(&data.statements[idx].kind, StatementKind::Assign(a) if a.0.local == target_local) {
                    written = true;
                }
                if loc == target_at && target_succ.is_none_or(|ts| ts.block == bb) {
                    if written {
                        reached_written = true;
                        break 'bfs;
                    }
                    continue 'bfs;
                }
            }
            let term_loc = Location { block: bb, statement_index: data.statements.len() };
            if term_loc == issue && !(bb == issue.block && from_stmt == issue.statement_index) {
                continue;
            }
            if target_succ.is_none() && term_loc == target_at {
                if written {
                    reached_written = true;
                    break;
                }
                continue;
            }
            let term = data.terminator();
            let call_writes_dest = matches!(&term.kind, TerminatorKind::Call { destination, .. } if destination.local == target_local);
            let call_return_bb = match &term.kind {
                TerminatorKind::Call { target, .. } => *target,
                _ => None,
            };
            let view = if target_in_cleanup { crate::facts::graph::View::RuntimeWithUnwind } else { crate::facts::graph::View::RuntimeNormal };
            for succ in view.successors(body, bb) {
                let edge_written = written || (call_writes_dest && call_return_bb == Some(succ));
                if let Some(ts) = target_succ {
                    if term_loc == target_at && ts.block == succ {
                        if edge_written {
                            reached_written = true;
                            break 'bfs;
                        }
                        continue;
                    }
                }
                if seen.insert((succ, edge_written)) {
                    queue.push((succ, 0, edge_written));
                }
            }
        }

        // Second: for an unused direct binding (`let y = &x;`), borrowck can end
        // the loan at `issue` itself before `y = move _tmp` executes right after.
        // Check if `target_local` is written continuing forward from `end.occurrence`
        // (without re-entering `issue`). On a failed `if let` / `let-else` path,
        // the match arm's assignment is unreachable from the failure target.
        if !reached_written {
            let start = match target_succ {
                Some(ts) => (ts.block, ts.statement_index),
                None => (target_at.block, target_at.statement_index + 1),
            };
            let mut fseen: BTreeSet<BasicBlock> = BTreeSet::new();
            let mut fqueue: Vec<(BasicBlock, usize)> = vec![start];
            'fwd: while let Some((bb, from_stmt)) = fqueue.pop() {
                let data = &body.basic_blocks[bb];
                for idx in from_stmt..data.statements.len() {
                    let loc = Location { block: bb, statement_index: idx };
                    if loc == issue { continue 'fwd; }
                    if matches!(&data.statements[idx].kind, StatementKind::Assign(a) if a.0.local == target_local) {
                        reached_written = true;
                        break 'fwd;
                    }
                }
                let term_loc = Location { block: bb, statement_index: data.statements.len() };
                if term_loc == issue { continue; }
                let term = data.terminator();
                if matches!(&term.kind, TerminatorKind::Call { destination, .. } if destination.local == target_local) {
                    reached_written = true;
                    break;
                }
                let view = if target_in_cleanup { crate::facts::graph::View::RuntimeWithUnwind } else { crate::facts::graph::View::RuntimeNormal };
                for succ in view.successors(body, bb) {
                    if fseen.insert(succ) { fqueue.push((succ, 0)); }
                }
            }
        }
        if !reached_written {
            out.insert((end.loan, end.occurrence));
        }
    }
    out
}

/// s4fix1 (Class 5a): map each MIR location inside a match arm's guard to its
/// `(BranchId, arm_index)`, and for each guarded arm find every other arm
/// index of the same `match` that can be entered from the match's pattern
/// switches without ever running that guard.
fn guard_arm_info<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts,
) -> (BTreeMap<Location, (BranchId, usize)>, BTreeMap<(BranchId, usize), BTreeSet<usize>>,
      BTreeMap<(BranchId, usize), (BTreeSet<rustc_middle::mir::BasicBlock>, Option<String>)>, BTreeSet<Location>) {
    use rustc_middle::mir::{BasicBlock, TerminatorKind};
    use rustc_utils::BodyExt;
    let in_guard_expr = |id: rustc_hir::HirId, span: rustc_span::Span| -> bool {
        if let rustc_hir::Node::Arm(a) = tcx.hir_node(id) {
            if a.guard.is_some_and(|g| g.span.contains(span)) {
                return true;
            }
        }
        let mut child = id;
        for (parent, node) in tcx.hir_parent_iter(id) {
            match node {
                rustc_hir::Node::Arm(a) => return a.guard.is_some_and(|g| g.hir_id == child),
                rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Closure(..)) => return false,
                _ => child = parent,
            }
        }
        false
    };
    let arm_body_of = |id: rustc_hir::HirId, target_branch: rustc_hir::HirId| -> Option<usize> {
        let mut child = id;
        let mut arm_hir = None;
        for (parent, node) in tcx.hir_parent_iter(id) {
            match node {
                rustc_hir::Node::Arm(a) if a.body.hir_id == child => arm_hir = Some(parent),
                rustc_hir::Node::Arm(_) => arm_hir = None,
                rustc_hir::Node::Expr(e) if parent == target_branch => {
                    if let rustc_hir::ExprKind::Match(_, arms, _) = e.kind {
                        return arm_hir.and_then(|ah| arms.iter().position(|a| a.hir_id == ah));
                    }
                    return None;
                }
                rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Closure(..)) => return None,
                _ => {}
            }
            child = parent;
        }
        None
    };
    let mut guard_arm: BTreeMap<Location, (BranchId, usize)> = BTreeMap::new();
    let mut guard_blocks: BTreeMap<(BranchId, usize), (rustc_hir::HirId, BTreeSet<BasicBlock>)> = BTreeMap::new();
    let mut any_guard_switch: BTreeSet<BasicBlock> = BTreeSet::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        for idx in 0..=data.statements.len() {
            let loc = Location { block: bb, statement_index: idx };
            let hir = body.location_to_hir_id(loc);
            let span = body.source_info(loc).span;
            if let Some(arm) = crate::facts::guarded_arm_attempt(tcx, hir, span) {
                let key = (crate::facts::draw_model::branch_key(arm.branch), arm.index);
                guard_arm.insert(loc, key.clone());
                if in_guard_expr(hir, span) {
                    guard_blocks.entry(key).or_insert_with(|| (arm.branch, BTreeSet::new())).1.insert(bb);
                    if idx == data.statements.len() {
                        any_guard_switch.insert(bb);
                    }
                }
            }
        }
    }
    let real_succs = |bb: BasicBlock| -> Vec<BasicBlock> {
        let term = body.basic_blocks[bb].terminator();
        let raw: Vec<BasicBlock> = match &term.kind {
            TerminatorKind::SwitchInt { discr, targets } => {
                let exhaustive = {
                    let discr_local = discr.place().and_then(|p| p.as_local());
                    let discr_ty = discr.ty(&body.local_decls, tcx);
                    let explicit = targets.iter().count();
                    if discr_ty.is_bool() && explicit >= 2 {
                        true
                    } else if let Some(dl) = discr_local {
                        body.basic_blocks[bb].statements.iter().rev().find_map(|st| {
                            let rustc_middle::mir::StatementKind::Assign(a) = &st.kind else { return None };
                            if a.0.local != dl { return None; }
                            let rustc_middle::mir::Rvalue::Discriminant(src) = a.1 else { return None };
                            let adt = src.ty(&body.local_decls, tcx).ty.ty_adt_def()?;
                            Some(adt.is_enum() && adt.variants().len() <= explicit)
                        }).unwrap_or(false)
                    } else {
                        false
                    }
                };
                if exhaustive {
                    targets.iter().map(|(_, t)| t).collect()
                } else {
                    crate::facts::graph::View::RuntimeNormal.successors(body, bb)
                }
            }
            _ => crate::facts::graph::View::RuntimeNormal.successors(body, bb),
        };
        raw.into_iter().filter(|&succ| {
            !body.basic_blocks[succ].is_cleanup
                && !matches!(body.basic_blocks[succ].terminator().kind, TerminatorKind::Unreachable)
        }).collect()
    };
    let v2 = crate::text_oracle::v2::enabled();
    let mut bypassed_arms: BTreeMap<(BranchId, usize), BTreeSet<usize>> = BTreeMap::new();
    for ((branch_key, arm_idx), (branch_hir, gblocks)) in &guard_blocks {
        let mut past: BTreeSet<BasicBlock> = BTreeSet::new();
        let mut queue = vec![rustc_middle::mir::START_BLOCK];
        while let Some(bb) = queue.pop() {
            if !gblocks.contains(&bb) && past.insert(bb) { queue.extend(real_succs(bb)); }
        }
        let switch_blocks: BTreeSet<BasicBlock> = facts.switches.iter()
            .filter(|s| s.branch == Some(*branch_hir))
            .map(|s| s.edge.switch.block)
            .filter(|bb| !gblocks.contains(bb) && !any_guard_switch.contains(bb))
            // (A test that only a failed guard leads to is no way past it.)
            .filter(|bb| !v2 || past.contains(bb))
            .collect();
        if switch_blocks.is_empty() { continue; }
        // Blocks reachable from this match's pattern switches without entering `gblocks`.
        let mut avoid_guard: BTreeSet<BasicBlock> = BTreeSet::new();
        let mut queue: Vec<BasicBlock> = switch_blocks.iter().copied().collect();
        while let Some(bb) = queue.pop() {
            if !avoid_guard.insert(bb) { continue; }
            for succ in real_succs(bb) {
                if !gblocks.contains(&succ) && !avoid_guard.contains(&succ) {
                    queue.push(succ);
                }
            }
        }
        let mut others: BTreeSet<usize> = BTreeSet::new();
        for s in &facts.switches {
            if s.branch == Some(*branch_hir) && avoid_guard.contains(&s.edge.switch.block)
                && avoid_guard.contains(&s.edge.successor)
                && real_succs(s.edge.switch.block).contains(&s.edge.successor)
            {
                if let Some(other) = s.arm.filter(|&a| a != *arm_idx) {
                    others.insert(other);
                }
            }
        }
        // (`_ => ()` has neither a test nor code of its own. A mismatch
        // that gets past every other arm's entry is on its path.)
        if let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), span, .. }) = tcx.hir_node(*branch_hir) {
            let entry = |a: usize| facts.switches.iter().any(|s| s.branch == Some(*branch_hir) && s.arm == Some(a));
            let last = arms.len() - 1;
            if v2 && last != *arm_idx && !entry(last) {
                let entries: BTreeSet<BasicBlock> = facts.switches.iter()
                    .filter(|s| s.branch == Some(*branch_hir) && s.arm.is_some())
                    .map(|s| s.edge.successor).collect();
                let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
                let mut queue: Vec<BasicBlock> = switch_blocks.iter().copied()
                    .filter(|bb| !entries.contains(bb)).collect();
                while let Some(bb) = queue.pop() {
                    if gblocks.contains(&bb) || entries.contains(&bb) || !seen.insert(bb) { continue; }
                    let data = &body.basic_blocks[bb];
                    let outside = (0..=data.statements.len()).any(|idx| {
                        let at = body.source_info(Location { block: bb, statement_index: idx }).span.source_callsite();
                        !at.is_dummy() && !span.contains(at)
                    });
                    if outside { others.insert(last); break; }
                    queue.extend(real_succs(bb));
                }
            }
        }
        for &bb in &avoid_guard {
            let data = &body.basic_blocks[bb];
            for idx in 0..=data.statements.len() {
                let loc = Location { block: bb, statement_index: idx };
                if let Some(other) = arm_body_of(body.location_to_hir_id(loc), *branch_hir) {
                    if other != *arm_idx {
                        others.insert(other);
                    }
                }
            }
        }
        if !others.is_empty() {
            bypassed_arms.insert((branch_key.clone(), *arm_idx), others);
        }
    }
    // txfix2: the blocks of a guard's code, or the first block past it,
    // that run only once the guard turned out false: no path inside the
    // `match` from them reaches a block of the arm's body.
    let mut false_blocks: BTreeMap<(BranchId, usize), (BTreeSet<BasicBlock>, Option<String>)> = BTreeMap::new();
    for (key, (branch_hir, gblocks)) in &guard_blocks {
        // (By source span: a MIR location's lint-root HIR is coarser than
        // the arm's body, `=> 1`.)
        let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, arms, _), span: match_span, .. }) = tcx.hir_node(*branch_hir) else { continue };
        let Some(arm) = arms.get(key.1) else { continue };
        // (The arm's body's own code: an assignment or a call, not the
        // scope bookkeeping, `StorageDead`s, the guard's false edge carries
        // with the body's span too.)
        // (`=> format!(..)`: the arm's body is the macro's call as written.)
        let body_span = if v2 { arm.body.span.source_callsite() } else { arm.body.span };
        let in_body = |span: rustc_span::Span| { let span = span.source_callsite(); !span.is_dummy() && body_span.contains(span) };
        let own: BTreeSet<BasicBlock> = body.basic_blocks.iter_enumerated()
            .filter(|(_, data)| !data.is_cleanup)
            .filter(|(_, data)| data.statements.iter().any(|st| matches!(st.kind, rustc_middle::mir::StatementKind::Assign(_)) && in_body(st.source_info.span))
                || !matches!(data.terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } | TerminatorKind::FalseUnwind { .. })
                    && in_body(data.terminator().source_info.span))
            .map(|(bb, _)| bb).collect();
        if own.is_empty() { continue; }
        // (A block of the `match` itself: every statement of it written
        // inside the `match`. The walk stops where control leaves it, so a
        // loop around the `match` doesn't bring the false side back to the
        // arm.)
        let in_match = |bb: BasicBlock| {
            let data = &body.basic_blocks[bb];
            (0..=data.statements.len()).all(|idx| {
                let span = body.source_info(Location { block: bb, statement_index: idx }).span.source_callsite();
                span.is_dummy() || match_span.contains(span)
            })
        };
        let reaches_arm = |start: BasicBlock| -> bool {
            let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
            let mut stack = vec![start];
            while let Some(bb) = stack.pop() {
                if own.contains(&bb) { return true; }
                if !seen.insert(bb) || !in_match(bb) { continue; }
                stack.extend(real_succs(bb));
            }
            false
        };
        let candidates: BTreeSet<BasicBlock> = gblocks.iter().copied().chain(gblocks.iter().flat_map(|&bb| real_succs(bb))).collect();
        let falses: BTreeSet<BasicBlock> = candidates.into_iter().filter(|&bb| !reaches_arm(bb)).collect();
        // (The guard's source as a code span, at most 30 characters.)
        let words = arm.guard.filter(|g| !g.span.from_expansion())
            .and_then(|g| tcx.sess.source_map().span_to_snippet(g.span).ok())
            .map(|t| crate::utils::one_line(&t)).filter(|t| t.len() <= 30 && !t.contains('`'))
            .map(|t| format!("`{t}`"));
        if !falses.is_empty() {
            false_blocks.insert(key.clone(), (falses, words));
        }
    }
    // A guard in an or-pattern can compile to several copies of one
    // call. The wildcard does not bypass a call if every normal route
    // from entry reaches one such copy. Least fixed point: successors
    // in cycles without a proven cut give no positive evidence.
    let mut forced = BTreeSet::new();
    if crate::text_oracle::v2::enabled() {
        let mut calls = BTreeMap::<_, BTreeSet<Location>>::new();
        for (&loc, arm) in &guard_arm {
            let block = &body.basic_blocks[loc.block];
            if loc.statement_index != block.statements.len()
                || !matches!(block.terminator().kind, TerminatorKind::Call { .. })
            {
                continue;
            }
            let span = body.source_info(loc).span;
            if !span.is_dummy() && !span.from_expansion() {
                calls.entry((*arm, span.lo(), span.hi())).or_default().insert(loc);
            }
        }
        for sites in calls.values().filter(|s| s.len() > 1) {
            let mut covers: BTreeSet<_> = sites.iter().map(|s| s.block).collect();
            loop {
                let prior = covers.len();
                for bb in body.basic_blocks.indices().rev() {
                    if covers.contains(&bb) || body.basic_blocks[bb].is_cleanup {
                        continue;
                    }
                    let next = real_succs(bb);
                    if !next.is_empty() && next.iter().all(|b| covers.contains(b)) {
                        covers.insert(bb);
                    }
                }
                if covers.len() == prior { break; }
            }
            if covers.contains(&rustc_middle::mir::START_BLOCK) {
                forced.extend(sites.iter().copied());
            }
        }
    }
    (guard_arm, bypassed_arms, false_blocks, forced)
}

/// tr3 (D22): each `?`'s success binding (`SingleBody::try_payloads`):
/// the MIR locals the `?`'s desugaring declares inside its own `match`
/// (`Continue(val) => val`), with the operand the student wrote and the
/// payload's name in the operand's type: the Ok value of a `Result`, the
/// Some value of an `Option`, else the value `?` takes out.
fn try_payloads<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, facts: &crate::facts::BodyFacts)
    -> BTreeMap<rustc_middle::mir::Local, (String, &'static str, Option<String>, Option<Location>, bool)> {
    use rustc_hir::{ExprKind, LangItem, MatchSource, Node, PatKind};
    use rustc_utils::BodyExt;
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
        let callee_is_closure = match operand.kind {
            ExprKind::Call(callee, _) if !operand.span.from_expansion() =>
                typeck.expr_ty(callee).peel_refs().is_closure() && matches!(callee.kind, ExprKind::Path(_)),
            _ => false,
        };
        let call_at = call.as_ref().and_then(|_| {
            let is_non_deref = |bb: rustc_middle::mir::BasicBlock, data: &rustc_middle::mir::BasicBlockData<'tcx>| {
                match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { func, .. }
                        if crate::facts::draw_model::call_protocol(tcx, func) != Some("deref") => Some(body.terminator_loc(bb)),
                    _ => None,
                }
            };
            body.basic_blocks.iter_enumerated().find_map(|(bb, data)| {
                is_non_deref(bb, data).filter(|&at| body.location_to_hir_id(at) == operand.hir_id)
            }).or_else(|| body.basic_blocks.iter_enumerated().find_map(|(bb, data)| {
                is_non_deref(bb, data).filter(|_| operand.span.contains(data.terminator().source_info.span))
            }))
        });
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
                        out.insert(place.local, (written.clone(), payload, call.clone(), call_at, callee_is_closure));
                    }
                }
            }
        }
    }
    out
}

/// bkfix 1: a macro's own call's hand-off that MIR names by the enclosing
/// value (`p` for `p.y` in `println!("{} {}", p.x(), p.y)`), where the place
/// it refers to is a drawn column with its own hand-off to the same call on
/// the row: that column's, drawn there, never as the enclosing value passed.
fn drawn_by_alias(body: &SingleBody, r: &crate::facts::draw_model::ArrowRecord, drawn: &dyn Fn(&PlaceId) -> bool) -> bool {
    let Arrow::Borrow { holder, kind, row, .. } = &r.arrow else { return false };
    r.macro_alias.as_ref().is_some_and(|c| drawn(c) && body.model.arrow_records.iter().any(|other|
        other.from_places.contains(c) && matches!(&other.arrow, Arrow::Borrow { holder: h, kind: k, row: rr, .. }
            if h == holder && k == kind && rr == row)))
}

/// The row a construction's store is drawn on: its place's `Init` there.
fn c_row(body: &SingleBody, c: &crate::facts::draw_model::transfers::Construction) -> usize {
    body.model.place_at(&c.place).and_then(|p| p.boundaries.iter().find(|b| b.at == Some(c.at) && b.effects.contains(&Fx::Init)))
        .map_or(usize::MAX, |b| b.row)
}

/// D42: the whole copies and moves that carry the field column `field`
/// along (`let q = p;` carries `p.0` to `q.0`): (parent, the destination's
/// same field, row, whether a copy), where both fields are drawn columns.
fn whole_part_transfers(body: &SingleBody, cols: &BodyColumns<'_>, field: &PlaceId)
    -> Vec<(PlaceId, PlaceId, usize, bool)> {
    let drawn = |p: &PlaceId| cols.column_for_place(body.function.body, p).is_some();
    // (Only a whole transfer that holds on every path through its row: one
    // an or-pattern's alternative makes, "When t.0 is false: Move from t.1
    // to y", carries its fields only then, and its own arrow says when.)
    // A carried field requires a strict projection. Check the expensive
    // path condition only for transfers that could carry this place.
    if field.projection.is_empty() { return Vec::new(); }
    body.model.arrows.iter().filter_map(|a| match a {
        Arrow::Copy { from, to, row } => Some((a, from, to, *row, true)),
        Arrow::Move { from, to, row } => Some((a, from, to, *row, false)),
        _ => None,
    }).filter_map(|(arrow, from, to, row, copy)| {
        let from_p = body.model.endpoint_column(from)?;
        let to_p = body.model.endpoint_column(to)?;
        if !drawn(from_p) || !drawn(to_p) || from_p == to_p { return None; }
        if field.local != from_p.local || field.projection.len() <= from_p.projection.len() { return None; }
        let suffix = field.projection.strip_prefix(from_p.projection.as_slice())?;
        if !matches!(suffix.first(), Some(crate::facts::schema::EndProjection::Field(_))) { return None; }
        let mut dest = to_p.clone();
        dest.projection.extend_from_slice(suffix);
        (drawn(&dest) && body.model.records_of(arrow).all(|r| r.condition.is_none() && r.alternative.is_none()))
            .then(|| (from_p.clone(), dest, row, copy))
    }).collect()
}

/// D22: whether the transfer `r` goes into the call a `for` loop makes,
/// or into what that call takes (`TempPlaceModel::for_loop_inputs`).
fn into_loop(body: &SingleBody, r: &crate::facts::draw_model::ArrowRecord) -> bool {
    let at: Vec<Location> = call_occurrence(r).into_iter().chain(r.at.clone()).collect();
    body.model.temporaries.values().any(|t| t.for_loop_call.into_iter().chain(t.for_loop_inputs.iter().copied())
        .any(|c| at.contains(&c)))
}

/// The call occurrence a transfer into a call reaches, by its MIR location:
/// the call's (`consumer`), the call whose operand its statement stages
/// (`_3 = move (_1.0)` before `drop(move _3)`), or its own call's.
fn call_occurrence(r: &crate::facts::draw_model::ArrowRecord) -> Option<Location> {
    r.consumer.clone().or_else(|| r.operand_of.first().map(|(o, _)| o.at))
        .or_else(|| r.call.as_ref().and(r.at.clone()))
}

/// S4: a painted stroke buffered as structured data until homing finishes,
/// so homing queries and annotates strokes directly without reading or
/// splicing SVG strings (`stroke_tags` / `append_stroke_note` deleted).
struct PendingLine {
    hash: u64,
    rap: ResourceAccessPoint,
    data: TimelineColumnData,
    state: State,
    line: VerticalLineData,
    display_rows: (usize, usize),
    is_jump: bool,
    kind: &'static str,
    sites: (Option<SiteId>, Option<SiteId>),
}

struct PendingArmSeg {
    seg: layout::BranchSeg,
    is_jump: bool,
    sites: (Option<SiteId>, Option<SiteId>),
}

struct PendingArm {
    owner_key: i64,
    is_member: bool,
    hash: u64,
    rap: ResourceAccessPoint,
    branch: usize,
    arm: usize,
    own_y: Option<(f64, f64)>,
    split_row: f64,
    stop_at: Option<(f64, f64)>,
    group_attrs: String,
    segments: Vec<PendingArmSeg>,
    /// geo7a2: an exit fork's stub (`layout::ArmPaint::decorative`).
    decorative: bool,
}

enum PendingStroke {
    Line(PendingLine),
    Arm(PendingArm),
}

fn flush_pending_strokes(
    strokes: Vec<PendingStroke>,
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    registry: &Handlebars,
    svg_rows: &SvgRows,
    column_ids: &BTreeMap<u64, String>,
    drawing: &rv_attrs::Drawing,
    dots: &[(u64, i64, i64, usize)],
    plain_ends: &BTreeMap<usize, String>,
) {
    let mut trunk = joins::trunk(&strokes, dots);
    let bridges = joins::bridges(&strokes, &mut trunk, dots);
    for (index, stroke) in strokes.into_iter().enumerate() {
        match stroke {
            PendingStroke::Line(mut l) => {
                append_line(&l.state, &mut l.line, &l.rap, &l.data, output, registry, trunk.get(index).copied().unwrap_or_default(), drawing);
            }
            PendingStroke::Arm(arm) => {
                let mut ends = joins::arm(&arm, dots);
                if let Some(links) = bridges.get(&index) {
                    ends.resize(arm.segments.len(), layout::HollowEnds::default());
                    for &(part, offset) in links { ends[part] = offset; }
                }
                // A live branch around an exit can change brush at a
                // free corner. Both edges still form a single hollow
                // rail. Match its sides even at the start of a dash.
                if arm.decorative {
                    if let [p,q]=arm.segments.as_slice() {
                        let (a,b)=(&p.seg,&q.seg);
                        if a.paint_only && b.paint_only && a.p2==b.p1 &&
                            matches!(a.state,State::FullPrivilege{s:LineState::Full}) &&
                            matches!(b.state,State::FullPrivilege{s:LineState::Uninit}) &&
                            matches!(determine_owner_line_styles(&arm.rap,&a.state),OwnerLine::Hollow) &&
                            matches!(determine_owner_line_styles(&arm.rap,&b.state),OwnerLine::Hollow) {
                            if let Some(offset)=layout::hollow_turn(a.p1,a.p2,b.p2) {
                                ends.resize(2,layout::HollowEnds::default());
                                ends[0].end=Some(offset);
                                ends[1].start=Some(offset);
                            }
                        }
                    }
                    // (A small arc over another lane is drawn in short pieces.)
                    if arm.segments.len()>=8 {
                        ends.resize(arm.segments.len(),layout::HollowEnds::default());
                        for i in 1..arm.segments.len() {
                            let (a,b)=(&arm.segments[i-1].seg,&arm.segments[i].seg);
                            if a.p2!=b.p1 { continue; }
                            if let Some(offset)=layout::hollow_turn(a.p1,a.p2,b.p2) {
                                ends[i-1].end=Some(offset);
                                ends[i].start=Some(offset);
                            }
                        }
                    }
                }
                let segs: Vec<layout::BranchSeg> = arm.segments.into_iter().map(|ps| ps.seg).collect();
                let paint = layout::ArmPaint {
                    rap: &arm.rap, hash: arm.hash, branch: arm.branch, arm: arm.arm, own_y: arm.own_y,
                    split_row: arm.split_row, rows: Some(svg_rows), stop_at: arm.stop_at, unreachable: false, decorative: arm.decorative, column_ids, drawing,
                };
                let cap = plain_ends.get(&index).map_or("", String::as_str);
                let svg = layout::paint_arm(&paint, &segs, &arm.group_attrs, cap, &ends);
                let entry = ensure_owner_entry(output, arm.owner_key);
                let panel = if arm.is_member { &mut entry.1 } else { &mut entry.0 };
                panel.timelines.push_str(&svg);
            }
        }
    }
}

/// D41: unwind notes ("if this operation unwinds, x is dropped here") are
/// off unless `RV_UNWIND_NOTES=1`, and then only in tooltips.
pub(crate) fn unwind_notes() -> bool {
    std::env::var_os("RV_UNWIND_NOTES").is_some_and(|v| v == "1")
}

/// lfE (D41.1): whether an end occurs on a macro's own panicking leg
/// (`assert_eq!`'s failure path) is tracked structurally on `LineMeta.panic_leg`
/// instead of wrapping text in control characters.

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

/// F8 (cn2, D46.3): one drop in a closure body that has no panel: stated
/// on the closure expression's row in the enclosing body, "If the closure
/// runs, …", by its census identity.
#[derive(Clone, Debug)]
pub(crate) struct ClosureDrop {
    pub effect: crate::facts::effects::EffectId,
}

/// vfix1 (NC2): a closure body's drop, said with the condition it runs on,
/// as a `fn`'s drops are:
/// - a drop only an early exit runs: "If the `?` at L6 returns early, out
///   is dropped before the closure returns; otherwise out is moved into the
///   closure's return value at L9" (the otherwise where the place's only
///   move is that one and this is its only exit drop);
/// - a scope-end drop that not every run of the closure reaches (MIR: its
///   block doesn't dominate every `return`; an arm's local, a loop's, a
///   place an early exit moved): "If the closure reaches the end of s's
///   scope at L6, s is dropped there";
/// - a drop a drop flag decides: "…, unless its value was moved out first
///   (at L5, into the closure's return value)".
///
/// By the drop's own facts (`early_exit`, `how`, its MIR location), the
/// place's other exit drops and the closure's `Move` facts of the place.
#[allow(clippy::too_many_arguments)]
fn closure_drop_text(label: &str, path: Option<&str>, how: DropHow, early_exit: Option<usize>, row: usize, every_run: bool,
    exits: &BTreeMap<usize, Vec<Exit>>, moves: &[(String, usize, bool)], sole_exit_drop: bool) -> String {
    let moves_of: Vec<&(String, usize, bool)> = path.map(|p| moves.iter().filter(|(m, ..)| m == p).collect()).unwrap_or_default();
    let Some(exit_row) = early_exit else {
        let row = crate::row_space::shown_line(row);
        let text = match (every_run, path) {
            (true, _) => format!("If the closure runs, {label} is dropped before the closure returns"),
            (false, Some(_)) => format!("If the closure reaches the end of {label}'s scope at L{row}, {label} is dropped there"),
            (false, None) => format!("If the closure reaches L{row}, {label} is dropped there"),
        };
        if how != DropHow::DropsIfInit { return text; }
        let mut rows: Vec<String> = moves_of.iter().map(|(_, row, to_return)|
            { let row = crate::row_space::shown_line(row); if *to_return { format!("at L{row}, into the closure's return value") } else { format!("at L{row}") } }).collect();
        rows.dedup();
        return match rows.as_slice() {
            [] => format!("{text}, unless its value was moved out first"),
            _ => format!("{text}, unless its value was moved out first ({})", rows.join("; ")),
        };
    };
    let row = exit_row;
    let shown = crate::row_space::shown_line(row);
    let (cond, there) = match exits.get(&row).map(Vec::as_slice) {
        Some([Exit::Try]) => (format!("the `?` at L{shown} returns early"), false),
        Some([Exit::Return]) => (format!("the closure returns through the `return` at L{shown}"), false),
        Some([Exit::BreakLoop]) => (format!("the loop ends through the `break` at L{shown}"), true),
        Some([Exit::BreakBlock]) => (format!("the block ends through the `break` at L{shown}"), true),
        Some([Exit::Continue]) => (format!("the loop goes on through the `continue` at L{shown}"), true),
        _ => (format!("the closure leaves early at L{shown}"), true),
    };
    let text = if there { format!("If {cond}, {label} is dropped there") } else { format!("If {cond}, {label} is dropped before the closure returns") };
    match moves_of.as_slice() {
        [(_, m, true)] if sole_exit_drop && !there => format!("{text}; otherwise {label} is moved into the closure's return value at L{}", crate::row_space::shown_line(m)),
        _ => text,
    }
}

/// bkfix3 (c9_08): for each parameter of closure `closure` that a call in
/// `parent` hands it a payload of its receiver
/// (`semantics::closure_param_payload`): the callee's name, the variant,
/// and the receiver as written (`r` in `r.unwrap_or_else(|e| ..)`), by the
/// parameter's MIR local in the closure's body.
fn closure_param_sources(tcx: rustc_middle::ty::TyCtxt<'_>, parent: rustc_span::def_id::LocalDefId, closure: rustc_hir::def_id::DefId)
    -> BTreeMap<rustc_middle::mir::Local, (String, String, String)> {
    use rustc_middle::mir::TerminatorKind;
    use rustc_utils::BodyExt;
    let mut out = BTreeMap::new();
    let Some(local) = closure.as_local() else { return out };
    let closure_body = &crate::portable::get_body_with_borrowck_facts(tcx, local).body;
    let body = &crate::portable::get_body_with_borrowck_facts(tcx, parent).body;
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
        let TerminatorKind::Call { func, args, fn_span, .. } = &data.terminator().kind else { continue };
        let Some(k) = args.iter().position(|a| matches!(a.node.ty(body, tcx).kind(), rustc_middle::ty::TyKind::Closure(d, _) if *d == closure)) else { continue };
        let Some((callee, _)) = func.const_fn_def() else { continue };
        let Some(name) = crate::facts::draw_model::callee_name(tcx, func, *fn_span) else { continue };
        // (The receiver as written: a method call's receiver, or a path
        // call's first argument.)
        let at = body.terminator_loc(bb);
        let receiver = match tcx.hir_node(body.location_to_hir_id(at)) {
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::MethodCall(_, recv, ..), .. }) => Some(recv.span),
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Call(_, [first, ..]), .. }) => Some(first.span),
            _ => None,
        };
        let Some(receiver) = receiver.filter(|s| !s.from_expansion()).and_then(|s| tcx.sess.source_map().span_to_snippet(s).ok()) else { continue };
        // (A closure's own MIR: `_1` is its environment, its parameters follow.)
        for param in 0..closure_body.arg_count.saturating_sub(1) {
            if let Some(variant) = crate::facts::semantics::closure_param_payload(tcx, callee, k, param) {
                out.insert(rustc_middle::mir::Local::from_usize(param + 2), (name.clone(), variant, receiver.trim().to_owned()));
            }
        }
    }
    out
}

/// clos1 (bkfix3, c9_08): for a closure drawn inline, what its parameters
/// receive where the signature of the function it is passed to says so
/// (`closure_param_sources`), on each parameter's own column, on the row
/// the closure is written on.
pub(crate) fn closure_param_marks(tcx: rustc_middle::ty::TyCtxt<'_>, closure: rustc_span::def_id::LocalDefId, facts: &crate::facts::BodyFacts) -> Vec<closure_inline::CaptureMark> {
    let Some(parent) = tcx.opt_parent(closure.to_def_id()).and_then(|p| p.as_local()) else { return Vec::new() };
    let row = tcx.sess.source_map().row_of(tcx.def_span(closure)).0;
    closure_param_sources(tcx, parent, closure.to_def_id()).into_iter().filter_map(|(local, (callee, variant, receiver))| {
        let name = facts.bindings.locals.get(&local)?.clone();
        // (A Copy payload is copied in: nothing to own.)
        // (clfix1 class 5: nor a reference, `Option<&mut i32>`'s payload:
        // a reference never owns.)
        let copy = facts.vars.iter().any(|v| v.local == local.as_usize() && v.capture.is_none() && (v.copy || v.kind != crate::facts::schema::VarKind::Owner));
        let verb = if copy { "receives" } else { "takes ownership of" };
        let text = format!("When {} calls the closure, its parameter {} {verb} the {} payload of {}",
            styled_name_html(&callee), styled_name_html(&name), styled_name_html(&variant), styled_name_html(&receiver));
        Some(closure_inline::CaptureMark { source: name, row, event: "closure_param", text, closure: None, occurrences: Vec::new(), tokens: Vec::new(), local: true })
    }).collect()
}

/// F8: the closures written directly in `def_id`'s body (by their MIR
/// facts' def parent), and each normal-route drop that drops something in
/// them. Unwind-only drops stay with `RV_UNWIND_NOTES` (D41).
pub(crate) fn closure_drops(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId, bodies: &[crate::facts::BodyFacts]) -> Vec<ClosureDrop> {
    use crate::facts::effects::{EffectId, EffectKind, EffectSlot};
    let mut out = Vec::new();
    // (A closure the student wrote: not an `async` block's coroutine.)
    // (clos1: of one drawn inline, whose drops its own columns draw, only a
    // temporary's drop on a row where neither its own drawing nor a capture
    // mark has a mark, `closure_inline::capture_marks`.)
    let capture_rows: BTreeSet<(u32, usize)> = closure_inline::capture_marks(tcx, def_id, bodies, &crate::expr_visitor_utils::BindingNameCache::default(), None)
        .iter().filter(|m| !m.local).filter_map(|m| Some((m.closure?.index.as_u32(), m.row))).collect();
    for b in bodies.iter().filter(|b| b.kind == BodyKind::Closure && tcx.coroutine_kind(b.def_id).is_none() && tcx.opt_parent(b.def_id) == Some(def_id.to_def_id())) {
        let inline = b.def_id.as_local().is_some_and(|l| crate::facts::draws_inline(tcx, l));
        let homed: BTreeSet<usize> = if inline { closure_inline::local_rows(b) } else { BTreeSet::new() };
        let exits = b.def_id.as_local().map(|local| exit_rows(tcx, local)).unwrap_or_default();
        // (vfix1: the closure's moves out of its places, by row, and whether
        // into its return value.)
        let moves: Vec<(String, usize, bool)> = b.rows.iter().flat_map(|r| r.facts.iter().map(move |ev| (r.line, ev)))
            .filter_map(|(line, ev)| match &ev.fact {
                crate::facts::Fact::Move { path, to, .. } => Some((path.clone(), line, to == "<return>")),
                _ => None,
            }).collect();
        let normal = |ev: &&crate::facts::schema::Ev| ev.drop_route != crate::facts::schema::DropRoute::Unwind;
        let exit_drops = |p: &str| b.rows.iter().flat_map(|r| &r.facts).filter(normal)
            .filter(|ev| matches!(&ev.fact, crate::facts::Fact::Drop { path, how, early_exit: Some(_), .. } if path == p && *how != DropHow::NothingToDrop)).count();
        // (Whether every run of the closure that returns passes a
        // location: its block dominates each `return` of the closure's MIR.)
        let mir = b.def_id.as_local().map(|local| &crate::portable::get_body_with_borrowck_facts(tcx, local).body);
        // (bkfix3, c9_08: a parameter's value, where the signature of the
        // function the closure is passed to says where it comes from.)
        let param_sources = closure_param_sources(tcx, def_id, b.def_id);
        let every_run = |at: rustc_middle::mir::Location| mir.is_some_and(|mir| {
            let dominators = mir.basic_blocks.dominators();
            mir.basic_blocks.iter_enumerated().filter(|(_, data)| matches!(data.terminator().kind, rustc_middle::mir::TerminatorKind::Return))
                .all(|(block, _)| dominators.dominates(at.block, block))
        });
        for (line, ev) in b.rows.iter().flat_map(|r| r.facts.iter().map(move |ev| (r.line, ev))) {
            if ev.drop_route == crate::facts::schema::DropRoute::Unwind { continue; }
            if inline && (!matches!(ev.fact, crate::facts::Fact::TempDrop { .. }) || homed.contains(&line) || capture_rows.contains(&(b.def_id.index.as_u32(), line))) { continue; }
            let (text, role) = match &ev.fact {
                crate::facts::Fact::Drop { path, how, early_exit, .. } if *how != DropHow::NothingToDrop => {
                    let label = styled_name_html(&crate::expr_visitor_utils::display_text(path));
                    let text = closure_drop_text(&label, Some(path), *how, *early_exit, line,
                        every_run(ev.occurrence.at), &exits, &moves, exit_drops(path) == 1);
                    let source = ev.place.as_ref().filter(|p| p.projection.is_empty()).and_then(|p| param_sources.get(&p.local));
                    let text = match source {
                        Some((callee, variant, receiver)) => format!("When {} calls the closure, its parameter {label} takes ownership of the {} payload of {}. {text}",
                            styled_name_html(callee), styled_name_html(variant), styled_name_html(receiver)),
                        None => text,
                    };
                    (text, EffectKind::Drop)
                }
                crate::facts::Fact::TempDrop { what, remainder, early_exit, .. } if remainder.value != crate::facts::schema::TempValue::Empty =>
                    (closure_drop_text(&format!("the temporary created by {}",
                        crate::svg_generator::hover_messages::escape_tooltip_name(&crate::facts::draw_model::temporary_source_words(what))), None, DropHow::Drops, *early_exit, line,
                        every_run(ev.occurrence.at), &exits, &moves, false), EffectKind::TempDrop),
                _ => continue,
            };
            let slot = match &ev.fact {
                crate::facts::Fact::TempDrop { place, .. } => Some(place.clone()),
                _ => ev.place.clone(),
            };
            let effect = EffectId { body: crate::facts::effects::BodyId::new(b.def_id, tcx.def_path_str(b.def_id)), occurrence: ev.occurrence,
                slot: slot.map_or(EffectSlot::Structural("unresolved drop place"), EffectSlot::Place), role };
            if out.iter().any(|d: &ClosureDrop| d.effect == effect) { continue; }
            out.push(ClosureDrop {   effect });
        }
    }
    out
}

/// A body's model and the renderer's inputs beside it, built once the walk
/// has registered the body's columns (`shared`: the columns that draw
/// several MIR locals, which the model binds exactly).
#[allow(clippy::too_many_arguments)]
pub(crate) fn single_body<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
    bwf: &rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>,
    facts: &crate::facts::BodyFacts,
    table: &StateTable,
    def_id: rustc_span::def_id::LocalDefId,
    fn_line: usize,
    shared: &[(String, Vec<PlaceId>)],
    bindings: &crate::expr_visitor_utils::BindingNameCache,
) -> SingleBody {
    let function = FunctionStart { body: def_id.to_def_id(), line: fn_line };
    let model = BodyModel::build(tcx, body, bwf, facts, table, function, shared, bindings);
    let annotations = crate::facts::syntax_notes::collect(
        tcx, body, tcx.hir_body_owned_by(def_id), bwf, facts, &model, def_id, bindings,
    );
    let branch_hirs = facts.switches.iter().filter_map(|s| s.branch.map(|b| (crate::facts::draw_model::branch_key(b), b))).collect();
    let running = crate::facts::draw_model::running_successors(tcx, body);
    let (guard_arm, guard_bypassed_arms, guard_false_blocks, forced_guard_calls) = guard_arm_info(tcx, body, facts);
    let later_tests = facts.switches.iter().filter_map(|s| {
        let (branch, arm) = (s.branch?, s.arm?);
        // (A `while`'s condition belongs to its loop.)
        let is_if = matches!(tcx.hir_node(branch), rustc_hir::Node::Expr(e) if matches!(e.kind,
            rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _)));
        let is_guard = guard_arm.get(&s.edge.switch).is_some_and(|k| *k != (crate::facts::draw_model::branch_key(branch), arm));
        let first = !facts.switches.iter().any(|o| o.branch == Some(branch) && o.edge.switch != s.edge.switch
            && body.basic_blocks.dominators().dominates(o.edge.switch.block, s.edge.switch.block));
        ((is_if || is_guard) && !first).then_some((crate::facts::draw_model::branch_key(branch), arm, s.edge.switch))
    }).collect::<Vec<_>>();
    let mut last_test_rows: BTreeMap<(BranchId, usize), (usize, Location)> = BTreeMap::new();
    for s in &facts.switches {
        let (Some(branch), Some(arm)) = (s.branch, s.arm) else { continue };
        let (key, at) = (crate::facts::draw_model::branch_key(branch), s.edge.switch);
        let row = tcx.end_row_of(body.source_info(at).span.source_callsite()).0;
        if row <= tcx.row_of(tcx.hir_span(branch)).0 || !later_tests.contains(&(key, arm, at)) || guard_arm.contains_key(&at) { continue; }
        let last = last_test_rows.entry((key, arm)).or_insert((row, at));
        *last = (*last).max((row, at));
    }
    let required = facts.required_arms(body);
    let flow = std::rc::Rc::new(crate::facts::claims::fam2::freeze(tcx, body));
    let mut metadata_copies = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        use rustc_middle::mir::{Operand, Rvalue, StatementKind, UnOp};
        for (statement_index, stmt) in data.statements.iter().enumerate() {
            let StatementKind::Assign(assignment) = &stmt.kind else {
                continue;
            };
            let Rvalue::UnaryOp(UnOp::PtrMetadata, Operand::Copy(p)) = &assignment.1 else {
                continue;
            };
            if p.projection.is_empty() {
                metadata_copies.insert(
                    Location {
                        block,
                        statement_index,
                    },
                    (p.local, matches!(body.local_decls[p.local].ty.kind(),
                        rustc_middle::ty::Ref(_, t, _) if t.is_slice())),
                );
            }
        }
    }
    let mut out = SingleBody {
        graph: Default::default(),
        selection: crate::facts::selection::Selection::collect(tcx, body),
        
        variants: body.local_decls.iter_enumerated().filter_map(|(l,d)| (d.ty.ty_adt_def().is_some_and(|a|a.is_enum()) && d.ty.needs_drop(tcx,body.typing_env(tcx))).then_some(l)).collect(),
        
        named_shared_returns:if crate::text_oracle::v2::enabled(){
            crate::facts::semantics::named_shared_returns(tcx,body)
        }else{BTreeSet::new()},
        
        
        
        shared_only_holders: {
            use crate::facts::EndProjection;
            let mut holders = BTreeSet::new();
            let place_ty = |place: &PlaceId| -> Option<rustc_middle::ty::Ty<'tcx>> {
                let mut ty = body.local_decls.get(place.local)?.ty;
                let mut variant: Option<rustc_abi::VariantIdx> = None;
                for step in &place.projection {
                    match step {
                        EndProjection::Deref => {
                            ty = ty.builtin_deref(true)?;
                            variant = None;
                        }
                        EndProjection::Field(idx) => {
                            let field_idx = rustc_abi::FieldIdx::from_usize(*idx);
                            ty = match ty.kind() {
                                rustc_middle::ty::TyKind::Adt(adt, args) => {
                                    let v = variant.unwrap_or(rustc_abi::FIRST_VARIANT);
                                    crate::facts::type_parts::field_ty(tcx, body, adt.variant(v).fields.get(field_idx)?, args)
                                }
                                rustc_middle::ty::TyKind::Tuple(elems) => *elems.get(*idx)?,
                                rustc_middle::ty::TyKind::Closure(_, args) => *args.as_closure().upvar_tys().get(*idx)?,
                                _ => return None,
                            };
                            variant = None;
                        }
                        EndProjection::Downcast(v) => variant = Some(rustc_abi::VariantIdx::from_usize(*v)),
                        EndProjection::Index(_) | EndProjection::ConstantIndex { .. } => {
                            ty = ty.builtin_index()?;
                            variant = None;
                        }
                        _ => return None,
                    }
                }
                Some(ty)
            };
            let only_shared = |root: rustc_middle::ty::Ty<'tcx>| -> bool {
                let mut stack = vec![(root, 0u8)];
                let mut seen = std::collections::HashSet::new();
                let mut has_shared = false;
                while let Some((cur, depth)) = stack.pop() {
                    if depth > 6 { return false; }
                    let erased = tcx.erase_and_anonymize_regions(cur);
                    if !seen.insert(erased) { continue; }
                    match cur.kind() {
                        rustc_middle::ty::TyKind::Ref(_, inner, mutbl) => {
                            if mutbl.is_mut() { return false; }
                            has_shared = true;
                            stack.push((*inner, depth + 1));
                        }
                        rustc_middle::ty::TyKind::RawPtr(..)
                        | rustc_middle::ty::TyKind::FnPtr(..)
                        | rustc_middle::ty::TyKind::Param(..)
                        | rustc_middle::ty::TyKind::Dynamic(..)
                        | rustc_middle::ty::TyKind::Alias(..) => return false,
                        rustc_middle::ty::TyKind::Tuple(elems) => {
                            for e in elems.iter() { stack.push((e, depth + 1)); }
                        }
                        rustc_middle::ty::TyKind::Array(elem, _) | rustc_middle::ty::TyKind::Slice(elem) => {
                            stack.push((*elem, depth + 1));
                        }
                        rustc_middle::ty::TyKind::Adt(adt, args) => {
                            if adt.is_unsafe_cell() { return false; }
                            for arg in args.types() { stack.push((arg, depth + 1)); }
                            if !adt.is_box() && !tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did()) {
                                for v in adt.variants() {
                                    for f in &v.fields {
                                        stack.push((crate::facts::type_parts::field_ty(tcx, body, f, args), depth + 1));
                                    }
                                }
                            }
                        }
                        rustc_middle::ty::TyKind::Closure(_, args) => {
                            for u in args.as_closure().upvar_tys() { stack.push((u, depth + 1)); }
                        }
                        _ => {}
                    }
                }
                has_shared
            };
            for l in body.local_decls.indices() {
                let p = PlaceId::local(l);
                if place_ty(&p).is_some_and(only_shared) { holders.insert(p); }
            }
            for sp in &model.sites.places {
                for p in &sp.typed {
                    if place_ty(p).is_some_and(only_shared) { holders.insert(p.clone()); }
                }
            }
            holders
        },
        
        
        claims: Registry::new(flow.clone(), body),
        flow,
        drops: scope::DropFacts::new(tcx, body, facts, &model),
        fn_line,
        closing_line: tcx.end_row_of(tcx.hir_body_owned_by(def_id).value.span).0,
        function,
        // (The model's branch rows: the fork is the first test's row, the
        // join where the arms meet, never above the arms' rows.)
        branches: model.branch_rows.clone(),
        branch_hirs,
        arm_labels: arm_labels(tcx, facts, true),
        match_branches: facts.switches.iter().filter_map(|s| s.branch)
            .filter(|branch| matches!(tcx.hir_node(*branch), rustc_hir::Node::Expr(e)
                if matches!(e.kind, rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal))))
            .map(crate::facts::draw_model::branch_key).collect(),
        iterator_items: facts.iterators.iter().flat_map(|i| &i.bindings)
            .filter(|b| body.local_decls[b.local].ty.is_ref())
            .map(|b| (b.local, b.loans.clone())).collect(),
        
        alternative_labels: alternative_labels(tcx, body, facts),
        macro_branches: facts.switches.iter().filter_map(|s| s.branch)
            .filter(|branch| matches!(tcx.hir_node(*branch), rustc_hir::Node::Expr(e) if e.span.from_expansion()))
            .map(|branch| crate::facts::draw_model::branch_key(branch)).collect(),
        path_labels: path_labels(tcx, facts),
        required_arms: required.iter()
            .map(|(&bb, path)| (bb, crate::facts::draw_model::leg_label(path))).collect(),
        try_success: try_success(tcx, body, facts),
        before_arm: before_arm(body, facts),
        
        // An incoming arm's transfer may be attached to a shared join
        // dot. Only exclusive entry edges can identify it there.
        committed: facts.switches.iter().filter_map(|s| {
            let target = s.edge.successor;
            let preds = crate::facts::graph::incoming(body, target);
            (preds.len() == 1 && preds[0] == s.edge.switch.block)
                .then_some((crate::facts::draw_model::branch_key(s.branch?), s.arm?, target))
        }).collect(),
        
        try_calls: body.basic_blocks.iter_enumerated().filter_map(|(block, data)| {
            let rustc_middle::mir::TerminatorKind::Call { func, .. } = &data.terminator().kind else { return None };
            let rustc_middle::ty::FnDef(def, _) = func.ty(&body.local_decls, tcx).kind() else { return None };
            (tcx.lang_items().branch_fn() == Some(*def)).then_some(Location { block, statement_index: data.statements.len() })
        }).collect(),
        
        
        chain_parts: body.basic_blocks.iter_enumerated().flat_map(|(block, data)|
            (0..=data.statements.len()).map(move |statement_index| rustc_middle::mir::Location { block, statement_index }))
            .filter_map(|at| {
                let path = crate::facts::draw_model::release_ends::chain_path(tcx, body, at)?;
                (crate::facts::draw_model::release_ends::in_let_chain(tcx, body, at, &path)
                    || crate::facts::draw_model::release_ends::in_condition(tcx, body, at, &path)).then_some(())?;
                let arms = required.get(&at.block).map(Vec::as_slice).unwrap_or_default();
                Some((at, crate::facts::draw_model::release_ends::chain_effect_words(tcx, path, arms)?))
            }).collect(),
        // (intR12, D58.3: also a part of any other `&&`/`||`: `let _ = stop
        // && { s = … }` assigns s only if `stop` is true, in an arm's body
        // as anywhere. vfix5: every effect of the right side, whatever the
        // chain's value goes to, `let ok = c && consume(s)` or a function's
        // `c && consume(s)`: s moves only if `c` is true. A place the chain's
        // value goes to is written on both paths, so its dot says the
        // condition only where all its effects are in the part, CR23's
        // dot rule below.)
        condition_parts: body.basic_blocks.iter_enumerated().flat_map(|(block, data)|
            (0..=data.statements.len()).map(move |statement_index| rustc_middle::mir::Location { block, statement_index }))
            .filter_map(|at| {
                use crate::facts::draw_model::release_ends as re;
                let path = re::chain_path(tcx, body, at)?;
                (!re::in_let_chain(tcx, body, at, &path) && !re::in_any_let_chain(tcx, body, at, &path)).then_some(())?;
                Some((at, path.words?))
            }).collect(),
        try_payloads: try_payloads(tcx, body, facts),
        
        
        
        
        scrutinee_loans: scrutinee_loans(tcx, body, facts),
        guard_loans: guard_loans(tcx, body, facts),
        branch_keywords: facts.switches.iter().filter_map(|s| s.branch).filter_map(|branch| match tcx.hir_node(branch) {
            rustc_hir::Node::Expr(e) if e.span.from_expansion() => None,
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal), .. }) => Some((branch, "match")),
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::If(..), .. }) => Some((branch, "if")),
            _ => None,
        }).collect(),
        
        
        loop_heads: model.loop_heads.clone(),
        exits: exit_rows(tcx, def_id),
        
        
        exit_words: exit_words(tcx, &model.exit_points),
        break_values: break_values(tcx, body, facts, &model.exit_points),
        
        
        
        or_pattern_rows: or_pattern_rows(tcx, def_id),
        
        index_stores: index_stores(tcx, def_id),
        arg_store_results: facts.call_relationships.calls.iter().filter_map(|c| {
                let call = CallId::at(body, c.location)?;
                let h = c.holders.as_ref()?;
                let dest = h.result.as_ref()?.destination.clone();
                Some(h.stores.iter().flat_map(|st| st.loans.iter().copied()).map(move |l| ((l, call), dest.clone())).collect::<Vec<_>>())
            }).flatten().collect(),
        mem_arg_effects: mem_arg_effects(tcx, body, facts, &model),
        call_store_notes: mir_call_store_notes(body, facts),
        
        take_calls: mir_take_calls(body, facts),
        interior_calls: mir_interior_calls(tcx, body),
        interior_mut_pointee_locals: mir_interior_mut_pointee_locals(tcx, body),
        
        unbound_loan_ends: unbound_loan_ends(body, facts, &model.ends),
        guard_arm,
        
        
        
        guard_bypassed_arms,
        guard_false_blocks,
        arg_stores: {
            let mut out: BTreeMap<(usize, CallId), Option<(PlaceId, crate::svg_generator::data::StoreDestination)>> = BTreeMap::new();
            for (call, st) in facts.call_relationships.calls.iter().filter_map(|c| {
                    Some((CallId::at(body, c.location)?, c.holders.as_ref()?))
                }).flat_map(|(call, h)| h.stores.iter().map(move |st| (call, st)))
                .filter(|(_, st)| st.argument != st.destination_argument && !st.iterator)
            {
                let dest = crate::svg_generator::data::StoreDestination { slot: st.destination.name.clone(), holder: st.holder.clone(), sibling_use: st.sibling_use };
                for &loan in &st.loans {
                    let typed = (st.holder_place.clone(), dest.clone());
                    let e = out.entry((loan, call)).or_insert_with(|| Some(typed.clone()));
                    if e.as_ref() != Some(&typed) { *e = None; }
                }
            }
            out.into_iter().filter_map(|(l, d)| Some((l, d?))).collect()
        },
        
        returned_operand_loans: facts.returned_operand_loans.clone(),
        loan_kinds: loan_kinds(facts),
        writes: reference_writes(tcx, body, facts),
        component_dests: crate::facts::component_dests(tcx, body, facts),
        closure_drops: Vec::new(),
        capture_marks: Vec::new(),
        closure_frame: None,
        never_created: false,
        
        
        
        teaching: crate::facts::teaching::collect(tcx, body, facts, bindings),
        dead_regions: facts.dead_regions.clone(),
        
        let_else_stores: facts.let_else_stores.clone(),
        
        
        loop_notes: crate::facts::notes::loop_notes(tcx, body, facts, def_id),
        
        
        boundary_hirs: BTreeMap::new(),
        static_sources: BTreeMap::new(),
        static_reference_stores: BTreeMap::new(),
        wild_params: Vec::new(),
        
        local_call_args: local_call_args(body),
        static_statements: static_statements(tcx, body),
        
        
        returned_paths: facts.value_flow.returned_paths().into_iter().map(|(at, path)| {
            let resource = (at.statement_index == body[at.block].statements.len()).then(|| match &body[at.block].terminator().kind {
                rustc_middle::mir::TerminatorKind::Call { destination, .. } =>
                    crate::facts::value_flow::always_needs_drop(tcx, destination.ty(body, tcx).ty, body.typing_env(tcx)),
                _ => false,
            }).unwrap_or(false);
            (at, (path, resource))
        }).collect(),
        vec_elements: BTreeSet::new(),
        constant_returns: BTreeSet::new(),
        static_references: BTreeSet::new(),
        
        moved_into: moved_into(tcx, body),
        
        aggregated_into: aggregated_into(body),
        call_destinations: body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| match &data.terminator().kind {
            rustc_middle::mir::TerminatorKind::Call { destination, .. } if destination.projection.is_empty() =>
                Some((body.terminator_loc(bb), destination.local)),
            _ => None,
        }).collect(),
        temp_drop_paths: BTreeMap::new(),
        operator_moves: facts.rows.iter().flat_map(|r| &r.facts).filter_map(|ev| match &ev.fact {
            crate::facts::Fact::Move { to, .. } => crate::facts::draw_model::operator_consumer_at(tcx, body, ev.occurrence.at, to)
                .map(|e| (ev.occurrence.at, e)),
            _ => None,
        }).collect(),
        // (By the arrow record's own effect: a borrow the facts give no
        // `Borrow` of that holder to, a guard's autoderef. And a value moved
        // or copied into such a call, `i` into the `Range` of `s[0..i]`.)
        operator_borrows_at: model.arrow_records.iter().filter_map(|r| match (&r.arrow, r.effect.as_ref()) {
            (Arrow::Borrow { holder, .. } | Arrow::Move { to: holder, .. } | Arrow::Copy { to: holder, .. }, Some(effect)) =>
                crate::facts::draw_model::operator_borrower_at(tcx, body, holder)
                .map(|call| (holder.clone(), r.at.clone(), effect.occurrence.at, call)),
            _ => None,
        }).flat_map(|(holder, at, effect_at, call)| at.into_iter().chain([effect_at]).map(move |at| ((at, holder.clone()), call.clone())).collect::<Vec<_>>()).collect(),
        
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
        process_exits: body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| match &data.terminator().kind {
            rustc_middle::mir::TerminatorKind::Call { target: None, func, .. } => func.const_fn_def()
                .filter(|(id, _)| ["process_exit", "process_abort"].iter().any(|s| tcx.is_diagnostic_item(rustc_span::Symbol::intern(s), *id)))
                .map(|_| body.terminator_loc(bb)),
            _ => None,
        }).collect(),
        
        
        
        never_returns: {
            use rustc_middle::mir::TerminatorKind;
            let blocks = &body.basic_blocks;
            let mut returns: BTreeSet<rustc_middle::mir::BasicBlock> = BTreeSet::new();
            loop {
                let more: Vec<_> = blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && !returns.contains(bb)
                    && (matches!(data.terminator().kind, TerminatorKind::Return)
                        || crate::facts::graph::borrow_edges(data.terminator()).any(|s| !blocks[s].is_cleanup && returns.contains(&s)))).map(|(bb, _)| bb).collect();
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
        
        
        
        
        annotations,
        model,
    };
    out.static_reference_stores = static_reference_stores(tcx, body);
    // (agg3, D83: a reference into a static, `&PRIMES` returned, names it
    // as a copy out of one does.)
    out.static_sources = out.model.transfers.iter()
        .filter_map(|t| Some((t.at, crate::facts::notes::static_source(tcx, body, t.at).map(|d| tcx.def_path_str(d))
            .or_else(|| t.reference.then(|| out.static_reference_stores.get(&t.at).cloned()).flatten())?))).collect();
    out.boundary_hirs = boundary_hirs(tcx, body, &out.model);
    (out.vec_elements, out.constant_returns, out.static_references) = returned_parts(tcx, body, &out.model.transfers);
    out.temp_drop_paths = temp_drop_paths(tcx, body, facts, &out.model, &out.arm_labels, &out.macro_branches);
    out.wild_params = wild_params(tcx, body, def_id, out.caller_borrow_lasts());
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
fn body_notes(body: &SingleBody, dots: &mut [SingleDot], source_to_panel: &BTreeMap<usize, usize>, rows: &SvgRows) {
    let index = body.function.body.index;
    let line = |d: &SingleDot| rows.model_row(SvgRow(d.row)).0;
    for store in &body.let_else_stores {
        // (c6_08: drawn on the `};` row, the binding's dot says where the
        // pattern is.)
        let pattern = (store.pattern_row != store.row).then(|| *source_to_panel.get(&store.pattern_row).unwrap_or(&store.pattern_row));
        let note = titles::DotNote::LetElseSuccess(pattern);
        for d in dots.iter_mut().filter(|d| d.body == index && d.locals.contains(&store.local) && d.at.contains(&store.at)) {
            if !d.notes.iter().any(|n| matches!(n, titles::DotNote::LetElseSuccess(_))) { d.notes.push(note.clone()); }
        }
    }
    for lp in &body.loop_notes {
        let nested = |l: usize| lp.nested.iter().any(|&(h, e)| (h..=e).contains(&l));
        let before: BTreeSet<u64> = dots.iter().filter(|d| d.body == index && line(d) < lp.head).map(|d| d.hash).collect();
        let best = dots.iter().enumerate().filter(|(_, d)| d.body == index).filter_map(|(i, d)| {
            let l = Some(line(d)).filter(|l| (lp.head..=lp.end).contains(l))?;
            let in_pass = (lp.pass.0..=lp.pass.1).contains(&l) || l == lp.head && !d.locals.is_disjoint(&lp.pattern);
            let own = !d.locals.is_disjoint(&lp.declared) || before.contains(&d.hash);
            let tier = if in_pass && own && !nested(l) { 0 } else if !nested(l) { 1 } else { 2 };
            Some(((tier, d.row, d.x), i))
        }).min();
        let Some(((tier, ..), i)) = best else { continue };
        let mut text = if lp.at_most_once && lp.always_enters {
            crate::svg_generator::hover_messages::approx_note_loop_once()
        } else {
            crate::svg_generator::hover_messages::approx_note_loop(lp.declares, lp.at_most_once)
        };
        // (On a row of a loop inside it, the note names its loop.)
        if tier == 2 {
            let Some(head) = source_to_panel.get(&lp.head) else { continue };
            text = text.replacen("this loop", &format!("the loop at L{head}"), 1);
        }
        dots[i].push_note_once(titles::DotNote::Loop(text));
        if lp.iterator_exhaustion {
            dots[i].push_note_once(titles::DotNote::Loop("If the iterator's next() returns None, the loop ends.".to_owned()));
        }
    }
}

/// The marks merged into one dot of a column (`render_with`): their
/// event kinds and sentences, whether it is drawn as a drop, and the
/// fork or join anchor it sits at (`(is a join, branch key)`).
/// G5: "a", "a and b", "a, b and c".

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
fn ordered_lines(lines: Vec<String>, keys: &[Option<LineKey>], metas: Vec<LineMeta>) -> Vec<(String, LineMeta)> {
    let mut latest: Option<LineKey> = None;
    let mut metas_iter = metas.into_iter();
    let mut keyed: Vec<(Option<LineKey>, usize, String, LineMeta)> = lines.into_iter().enumerate().map(|(i, line)| {
        let own = keys.get(i).copied().flatten();
        latest = latest.max(own);
        let meta = metas_iter.next().unwrap_or_default();
        (own.or(latest), i, line, meta)
    }).collect();
    // A signature is context for both paths, not a later event.
    keyed.sort_by_key(|(key, i, _, m)| (!m.signature_note, *key, *i));
    keyed.into_iter().map(|(_, _, line, meta)| (line, meta)).collect()
}

/// S4: structured loop-exit metadata carried on a clause from where
/// `exit_condition` / `scope::exit_text` / `scope::drop_text` builds it,
/// replacing the exit post-pass English parser and drop-flag string scans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoopExitKind {
    Continue,
    Break,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum AcquireKind { Plain { subject: String }, Reassign { subject: String } }

impl AcquireKind {
    fn subsumes(&self, other: &AcquireKind) -> bool {
        matches!((self, other), (AcquireKind::Reassign { subject: r }, AcquireKind::Plain { subject: a }) if r == a || r.trim_start_matches('*') == a.as_str())
    }
}

#[path = "single/concise.rs"]
mod concise;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct LineMeta {
    signature_note: bool,
    loop_back: bool,
    /// Index into this body's MIR transfers, including margin receipts.
    transport: Option<usize>,
    conditional_payload: bool,
    loop_exit: Option<(LoopExitKind, usize)>,
    scope_here: bool,
    scope_detail: scope::ScopeDetail,
    exit_route: Option<(String, String)>,
    bare_exit: Option<String>,
    states_drop: bool,
    definite_drop_here: bool,
    exit_core: Option<String>,
    explicit_break: bool,
    normal_scope_wrapped: bool,
    panic_leg: bool,
    acquire_kind: Option<AcquireKind>,
    trailing_note: bool,
    /// txfix23 (C030): a `ChainFail*` note, on what happens where this row's
    /// `if` condition turns out false: never qualified with that `if`'s own
    /// body path ("On the If path: … turns out false, … the body is skipped").
    fail_path_note: bool,
    /// A long reborrow already names both participants and the restriction.
    /// Use a short branch heading when the arm supplies a path prefix.
    compact_arm: bool,
    unwind_note: bool,
    bare_temp_scope: bool,
    temp_dropped_by_creator: bool,
    qualifiers: Vec<PathQualifier>,
    leg_qualifier: bool,
    /// txfix17: the line before its leg's path was put in front of it
    /// (`lead_with_path`), so a later pass that knows the path more
    /// exactly can say it instead.
    path_led: Option<String>,
    depending_on_path: bool,
    kind: StmtKind,
    clauses: Vec<Clause>,
    /// Additional `LineKey`s from identical deduplicated lines (e.g. duplicated
    /// or-pattern guard copies) so the line's tokens credit every copy's effects.
    extra_keys: Vec<LineKey>,
    /// S5 (`RV3_CONTRACT=1`): what the line states (`statement::StmtTokens`),
    /// carried to its serialized line's `data-rv-stmt` entry.
    tokens: Vec<String>,
}

impl LineMeta {
    fn qual(q: PathQualifier) -> Self { Self { qualifiers: vec![q], ..Default::default() } }
    fn absorb_claims(&mut self, other: &Self) {
        for t in other.tokens.iter().filter(|t| t.starts_with('@')) {
            if !self.tokens.contains(t) {
                self.tokens.push(t.clone());
            }
        }
        for c in &other.clauses {
            if self.clauses.is_empty() {
                self.tokens.extend(c.tokens.0.iter().filter(|t| t.starts_with('@'))
                    .map(|t| crate::svg_generator::svg_frontend::statement::unranged(t)));
            } else {
                crate::svg_generator::svg_frontend::statement::carry_claims(&mut self.clauses, c);
            }
        }
    }
}

fn line_to_statement(text: &str, meta: &LineMeta, bullet: bool) -> Statement {
    let mut clauses = if !meta.clauses.is_empty() { meta.clauses.clone() } else { vec![Clause::new(text)] };
    // (S5: the line's tokens go on each of its clauses that has none of its own.)
    for c in &mut clauses {
        if c.tokens.0.iter().all(|t| t.starts_with('@')) {
            c.tokens.0.extend(meta.tokens.iter().filter(|t| !t.starts_with('@')).cloned());
        }
    }
    if let Some(c) = clauses.first_mut() {
        // Only a raw single line has an implicit one-to-one mapping.
        // An id without clause provenance cannot inherit clause zero.
        c.tokens.0.extend(meta.tokens.iter().filter(|t| t.starts_with('@')).map(|t| {
            if meta.clauses.is_empty() { t.clone() }
            else { crate::svg_generator::svg_frontend::statement::unranged(t) }
        }));
    }
    let mut kind = meta.kind.clone();
    kind.normalize_display();
    Statement { bullet, panic_leg: meta.panic_leg, qualifiers: meta.qualifiers.clone(), leg_qualifier: meta.leg_qualifier, depending_on_path: meta.depending_on_path, kind, clauses,
        tokens: crate::svg_generator::svg_frontend::statement::StmtTokens::default() }
}

fn rendered_line(text: &str, meta: &LineMeta) -> String {
    line_to_statement(text, meta, false).render_unbulleted()
}

fn cond_part_qual(words: &str) -> PathQualifier {
    if let Some(cond) = words.strip_suffix(" is false").filter(|c| !c.starts_with("the guard ") && !c.contains(", if ")) {
        return PathQualifier::NoElse(NoElseKind::CondExprFalse { styled: with_code_spans(cond), plain: cond.replace('`', "") });
    }
    let (text, plain_key) = (with_code_spans(&format!("If {words}")), format!("If {}", words.replace('`', "")));
    if !words.contains(" matches ") && words.ends_with(" is true") { PathQualifier::chain_test(text, plain_key) }
    else { PathQualifier::phrase(text, plain_key, false) }
}

/// Task A: the model identities a painted mark stands for (written as
/// `rv_attrs::IDENTITY_ATTRS`): its sites in the body's arena, the fact
/// effects and loans it states, and, for a clause with no site of its own,
/// where the clause comes from (`origins`: a syntax-only annotation, a
/// release note on the lender). Nothing is filled in from a nearby mark.
#[derive(Default, Clone, Debug)]
struct MarkIdentity {
    // Indices of exact closure-body occurrences carried by an outer
    // dot. These are separate from the enclosing body's effects.
    v2_captures: BTreeSet<usize>,
    // The exact transfers that created a gutter return arrow.
    v2_returns: BTreeSet<usize>,
    sites: Vec<SiteId>,
    effects: Vec<EffectId>,
    loans: BTreeSet<usize>,
    origins: Vec<&'static str>,
    /// S5d (`RV3_CONTRACT=1` only): the mark's contract handles
    /// (`contract::MarkHandle`), as `data-rv-mark` tokens.
    marks: Vec<String>,
}

impl MarkIdentity {
    fn site(&mut self, site: SiteId) {
        if !self.sites.contains(&site) { self.sites.push(site); }
    }

    fn effect(&mut self, token: EffectId) {
        if !self.effects.contains(&token) { self.effects.push(token); }
    }

    fn origin(&mut self, origin: &'static str) {
        if !self.origins.contains(&origin) { self.origins.push(origin); }
    }

    fn extend(&mut self, other: &MarkIdentity) {
        self.v2_captures.extend(&other.v2_captures);
        for s in &other.sites { self.site(*s); }
        for e in &other.effects { self.effect(e.clone()); }
        self.loans.extend(other.loans.iter().copied());
        for o in &other.origins { self.origin(o); }
        for m in &other.marks { if !self.marks.contains(m) { self.marks.push(m.clone()); } }
    }

    /// A boundary's sites, effect occurrences, loans, and the loan ends
    /// and last uses it states.
    fn boundary(&mut self, model: &BodyModel, b: &ModelBoundary) {
        for s in &b.sites {
            self.site(*s);
            // (A structural boundary's site names the fact effect it
            // stands for: a cleanup drawn on its scope's rows.)
            for e in &model.sites.get(*s).effects { self.effect(model.effect_ids[e.0 as usize].0.clone()); }
        }
        for o in &b.occurrences { self.effect(o.id.clone()); }
        // (The drops sampled here, by their own occurrences and, where the
        // fact layer names it, their exact dropped place: one `Drop`
        // terminator can drop several elaborated fields.)
        for d in &b.drops {
            for (id, _) in model.effect_ids.iter().filter(|(id, _)| id.occurrence == d.occurrence && id.role == Fx::Drop
                && d.place.as_ref().is_none_or(|place| matches!(&id.slot, crate::facts::effects::EffectSlot::Place(p) if p == place))) {
                self.effect(id.clone());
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
            && !matches!(&id.slot, crate::facts::effects::EffectSlot::Loan(l) if l.loan != end.loan)) {
            self.effect(id.clone());
        }
    }

    /// The same, as its element carries it.
    fn identity(&self, body: u32) -> Identity {
        let mut i = Identity::default();
        i.sites = self.sites.iter().map(|s| (body, *s)).collect();
        i.effects.clone_from(&self.effects);
        i.loans = self.loans.iter().copied().collect();
        i.origins = self.origins.iter().map(|o| rv_attrs::Origin::Named(o)).collect();
        for m in &self.marks { i.also("mark", m); }
        i
    }
}

/// Task C (S4 structured): drop a bare scope end beside the same exit's full one.
fn exit_scope_subsumed(lines: Vec<(String, LineMeta)>) -> Vec<(String, LineMeta)> {
    let full_routes: BTreeSet<(String, String)> = lines.iter()
        .filter(|(_, m)| m.scope_detail == scope::ScopeDetail::WithSemicolon)
        .filter_map(|(_, m)| m.exit_route.clone()).collect();
    let subsumed = |m: &LineMeta| m.scope_detail == scope::ScopeDetail::Bare && m.exit_route.as_ref().is_some_and(|r| full_routes.contains(r));
    // (S5: the full line states what the bare one did.)
    let gone: Vec<(Option<(String, String)>, Vec<String>)> = lines.iter().filter(|(_, m)| subsumed(m)).map(|(_, m)| (m.exit_route.clone(), m.tokens.clone())).collect();
    let mut kept: Vec<(String, LineMeta)> = lines.into_iter().filter(|(_, m)| !subsumed(m)).collect();
    for (route, tokens) in gone {
        if let Some((_, m)) = kept.iter_mut().find(|(_, m)| m.scope_detail == scope::ScopeDetail::WithSemicolon && m.exit_route == route) {
            absorb_tokens(&mut m.tokens, &tokens);
        }
    }
    kept
}

/// S5: adds `from`'s statement tokens to `into` (a line merged into it).
fn absorb_tokens(into: &mut Vec<String>, from: &[String]) {
    for t in from {
        // Raw absorption (subsumption, notes) has no proposition
        // mapping. Only absorb_claims can preserve a matched range.
        if into.contains(t) { continue; }
        let token = if t.starts_with('@') {
            crate::svg_generator::svg_frontend::statement::unranged(t)
        } else { t.clone() };
        if !into.contains(&token) { into.push(token); }
    }
}

/// S4: merge a single dot's ordered, structured lines via `statement::serialize_tooltip_tagged`.
fn merge_single_dot_lines(
    lines: Vec<(String, LineMeta)>,
    notes: &[titles::DotNote],
    note_tokens: &[String],
    dead: bool,
) -> (String, Vec<crate::svg_generator::svg_frontend::statement::Seg>) {
    let loop_back = lines.iter().any(|(_, meta)| meta.loop_back);
    let mut items: Vec<(String, LineMeta)> = Vec::new();
    for (text, meta) in lines {
        let rendered = rendered_line(&text, &meta);
        if rendered.is_empty() { continue; }
        match items.last_mut() {
            // (S5: a repeated line states the same; its tokens are the kept one's too.)
            Some((p, pm)) if rendered_line(p, pm) == rendered => {pm.absorb_claims(&meta); absorb_tokens(&mut pm.tokens, &meta.tokens)},
            _ => items.push((text, meta)),
        }
    }
    if let Some(by) = items.iter().position(|(_, m)| m.temp_dropped_by_creator) {
        let gone: Vec<String> = items.iter().filter(|(_, m)| m.bare_temp_scope).flat_map(|(_, m)| m.tokens.clone()).collect();
        absorb_tokens(&mut items[by].1.tokens, &gone);
        items.retain(|(_, m)| !m.bare_temp_scope);
    }
    let reassigns: Vec<(AcquireKind, String)> = items.iter().filter_map(|(_, m)| {
        let k = m.acquire_kind.as_ref().filter(|k| matches!(k, AcquireKind::Reassign { .. }))?.clone();
        Some((k, line_to_statement("", m, false).qualifier_key()))
    }).collect();
    if !reassigns.is_empty() {
        let subsumed_by = |m: &LineMeta| m.acquire_kind.as_ref().filter(|k| matches!(k, AcquireKind::Plain { .. })).and_then(|a| {
            let qk = line_to_statement("", m, false).qualifier_key();
            reassigns.iter().find(|(r, rqk)| *rqk == qk && r.subsumes(a)).map(|(r, rqk)| (r.clone(), rqk.clone()))
        });
        let gone: Vec<((AcquireKind, String), Vec<String>)> = items.iter().filter_map(|(_, m)| subsumed_by(m).map(|by| (by, m.tokens.clone()))).collect();
        items.retain(|(_, m)| subsumed_by(m).is_none());
        for ((r, rqk), tokens) in gone {
            if let Some((_, m)) = items.iter_mut().find(|(_, m)| m.acquire_kind.as_ref() == Some(&r) && line_to_statement("", m, false).qualifier_key() == rqk) {
                absorb_tokens(&mut m.tokens, &tokens);
            }
        }
    }
    drop_redundant_held_lines(&mut items);
    if let Some(i) = items.iter().position(|(_, m)| m.trailing_note) {
        let (mut note, nmeta) = items.remove(i);
        if !nmeta.qualifiers.is_empty() {
            if let Some(rest) = note.strip_prefix("On this path ") { note = rest.to_owned(); }
        }
        match items.as_mut_slice() {
            [(only, ometa)] => {
                if ometa.clauses.is_empty() {
                    // The original single clause still owns its proof.
                    // The appended sentence has its own tokens below.
                    let mut first = Clause::new(only.trim_end().trim_end_matches('.'));
                    ometa.tokens.retain(|token| {
                        if token.starts_with("@binding:") {
                            first.tokens.0.push(token.clone());
                            false
                        } else { true }
                    });
                    ometa.clauses.push(first);
                }
                // (S5: the note's clause keeps the note's tokens.)
                let mut note_clause = Clause::new(rendered_line(&note, &nmeta));
                note_clause.tokens.0 = nmeta.tokens.clone();
                ometa.clauses.push(note_clause);
            }
            _ => items.push((note, nmeta)),
        }
    }
    let multi = items.len() > 1;
    let mut stmts: Vec<Statement> = Vec::new();
    if dead {
        stmts.push(Statement::plain(if loop_back {
            "The loop can repeat. Only the exit here is unreachable. Rust still checks that exit."
        } else {
            "This path never runs. Rust's borrow checker still checks it. The following describes the checked path only."
        }));
    }
    let qualifies = |note: &&titles::DotNote| matches!(note, titles::DotNote::LetElseSuccess(_));
    let push_notes = |stmts: &mut Vec<Statement>, filter: bool| {
        for note in notes.iter().filter(|n| qualifies(n) == filter) {
            // (S5: a note of the dot's own, `DotNote::Other`, states the dot's effects.)
            let tokens = if matches!(note, titles::DotNote::Other(_)) { note_tokens.to_vec() } else { Vec::new() };
            for line in note.text().split("&lt;br&gt;").filter(|l| !l.trim().is_empty()) {
                stmts.push(Statement { tokens: crate::svg_generator::svg_frontend::statement::StmtTokens(tokens.clone()), ..Statement::plain(line) });
            }
        }
    };
    push_notes(&mut stmts, true);
    stmts.extend(items.into_iter().map(|(text, meta)| line_to_statement(&text, &meta, multi)));
    push_notes(&mut stmts, false);
    crate::svg_generator::svg_frontend::statement::serialize_tooltip_tagged(&stmts)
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
/// R12 (lfP): the call that ends the process where this boundary is,
/// `process::exit` / `abort`: it runs no destructor and never unwinds, so
/// no scope ends there.
pub(super) fn process_exit_at(body: &SingleBody, b: &ModelBoundary) -> Option<String> {
    segment_location(b.point).or(b.at).and_then(|at| process_exit_call(body, at))
}

/// rgap (D69.4): the call at `at`, as written, if it ends the process
/// (`SingleBody::process_exits`, by diagnostic item, not by its name).
pub(super) fn process_exit_call(body: &SingleBody, at: rustc_middle::mir::Location) -> Option<String> {
    body.process_exits.contains(&at).then(|| body.diverging.get(&at)).flatten()
        .map(|(call, _, _)| call.trim_start_matches("std::").to_owned())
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

/// G3: the words naming the path an end is on (`EndOccurrence::path`).
fn end_path_words(body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence, row: usize) -> Option<String> {
    end_path_qualifier(body, end, row).map(|q| render_qualifiers_head(&[q]))
}

/// An arm path's label (`PathKind::Arm`), after its enclosing arms' where
/// another branch forking on this row uses the same label, or after the
/// leg's innermost labelled arm when the leg doesn't show its branch.
fn end_arm_labels(body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence, _row: usize) -> Option<String> {
    let path = end.path.as_ref().filter(|p| p.kind == crate::facts::draw_model::PathKind::Arm)?;
    let leg: Vec<(BranchId, String)> = leg_arms(&end.leg).into_iter()
        .filter_map(|(branch, arm)| Some((branch.clone(), body.path_labels.get(&branch)?.get(arm)?.clone()))).collect();
    let label = body.path_labels.get(&path.branch)?.get(path.arm)?.clone();
    // Always retain enclosing outer branch arms `leg[..at]` so nested branch
    // ends never drop their enclosing condition/arm (e.g. `Else / If / If`
    // collapsing to bare `If` when an outer `if` skips the inner test).
    let mut labels: Vec<String> = match leg.iter().position(|(branch, _)| *branch == path.branch) {
        Some(at) => leg[..at].iter().enumerate()
            .filter(|(i, (branch, _))| !leg[i + 1..at].iter().any(|(b, _)| b == branch))
            .map(|(_, (_, l))| l.clone()).collect(),
        None => leg.last().map(|(_, l)| l.clone()).into_iter().collect(),
    };
    labels.push(label);
    Some(labels.join(" / "))
}

impl SingleBody {
    /// A loan can be reserved and then abandoned by an argument
    /// returning early, even on the source row of the call.
    fn cancelled_reservation(&self, loan: usize) -> bool {
        self.model.ends.iter().any(|e| e.loan == loan && e.reserved_only)
    }
}

/// S4: structured path qualifier for an end occurrence.
fn end_path_qualifier(body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence, row: usize) -> Option<PathQualifier> {
    use crate::facts::draw_model::PathKind;
    let path = end.path.as_ref()?;
    let leg: Vec<(BranchId, String)> = leg_arms(&end.leg).into_iter()
        .filter_map(|(branch, arm)| Some((branch.clone(), body.path_labels.get(&branch)?.get(arm)?.clone()))).collect();
    let leg_labels: Vec<String> = leg.iter().enumerate()
        .filter(|(i, (branch, _))| !leg[i + 1..].iter().any(|(b, _)| b == branch))
        .map(|(_, (_, l))| l.clone()).collect();
    let esc = crate::svg_generator::hover_messages::escape_tooltip_name;
    let on = |labels: &[String]| crate::svg_generator::hover_messages::on_arm_path(&labels.join(" / "), esc);
    if path.kind == PathKind::Arm {
        // A wildcard can also be entered without binding anything.
        // Only the guard's actual failure edge carries this end.
        let o = &end.occurrence;
        let failed = body.guard_arm.get(&o.at)
            .filter(|key| key.0 == path.branch && key.1 != path.arm
                && body.guard_bypassed_arms.get(*key).is_some_and(|arms| arms.contains(&path.arm)))
            .and_then(|key| Some((key, body.guard_false_blocks.get(key)?)))
            .filter(|(_, (blocks, _))| blocks.contains(&o.successor.unwrap_or(o.at).block));
        let label = end_arm_labels(body, end, row)?;
        if let Some((_, (_, Some(test)))) = failed {
            let name = crate::svg_generator::hover_messages::on_arm_path(&label, esc);
            let text = format!("{name}, if the guard {} is false", with_code_spans(test));
            return Some(PathQualifier::phrase(text.clone(), text, false));
        }
        // Merging an If from one switch with an Else from a
        // different switch must not imply an exhaustive pair.
        if let Some((Some(line), _)) = body.branches.get(&path.branch) {
            if *line > row && matches!(label.as_str(), "If" | "Else")
                && !body.match_branches.contains(&path.branch)
                && row != end.row && body.model.ends.iter().any(|e| e.loan == end.loan
                && e.holders.iter().any(|h| h.last_use == Some(row)) && e.row != end.row
                && e.path.as_ref().is_some_and(|p| p.kind == PathKind::Arm && p.branch != path.branch)) {
                let text = format!("On the {label} path of the later test");
                return Some(PathQualifier::phrase(text.clone(), text, false));
            }
        }
        return Some(PathQualifier::from_arm_label(&label, esc));
    }
    // (sp2: a `let … else` arm has a label: its path is its leg's labels
    // through its own arm, as one path, "On the If path, if the pattern
    // matches", "If neither pattern matches", the leg's own qualifier.)
    if matches!(path.kind, PathKind::LetElseMatches | PathKind::LetElseFails)
        && leg.iter().any(|(branch, _)| *branch == path.branch) {
        return Some(PathQualifier::from_arm_label(&leg_labels.join(" / "), esc));
    }
    let (alone, after, is_branch_on) = match path.kind {
        PathKind::IteratorExhausted => {
            let label = "If the loop's iterator is exhausted";
            return Some(PathQualifier::phrase(label, label, false));
        }
        PathKind::LoopExit => ("On the path that leaves the loop", "where it leaves the loop", true),
        PathKind::LoopPass => ("On the path that runs the loop's body", "where it runs the loop's body", true),
        PathKind::LetElseMatches => ("If the pattern matches", "if the pattern matches", false),
        PathKind::LetElseFails if leg_labels.is_empty() => return Some(PathQualifier::NoElse(NoElseKind::PatternNoMatch)),
        PathKind::LetElseFails => ("If the pattern doesn't match", "if the pattern doesn't match", false),
        PathKind::InMacro if on_panic_leg(body, end)
            && let Some((Some(site), _)) = body.branches.get(&path.branch)
            && *site != row => {
            let when = if *site > row { "later" } else { "earlier" };
            let label = format!("If the {when} macro doesn't return");
            return Some(PathQualifier::phrase(label.clone(), label, false));
        }
        PathKind::InMacro if on_panic_leg(body, end) => ("On the path inside this macro invocation that panics", "on the path inside this macro invocation that panics", true),
        PathKind::InMacro => return (!leg_labels.is_empty()).then(|| PathQualifier::from_arm_label(&leg_labels.join(" / "), esc)),
        PathKind::Chain | PathKind::TestFails | PathKind::LoopBreak => {
            let w = path.words.as_deref()?;
            if let Some(test) = w.strip_prefix("the guard ").and_then(|r| r.strip_suffix(" is false")) {
                return Some(PathQualifier::guard_false(with_code_spans(test)));
            }
            return Some(cond_part_qual(w));
        }
        PathKind::Arm => return None,
    };
    Some(if !leg_labels.is_empty() {
        let joined = leg_labels.join(" / ");
        let text = format!("{}, {after}", on(&leg_labels));
        let plain = format!("{}, {after}", crate::svg_generator::hover_messages::on_arm_path(&joined, |s| s.to_owned()));
        if plain.starts_with("On ") { PathQualifier::branch_on(text, plain, false) } else { PathQualifier::phrase(text, plain, false) }
    } else if is_branch_on {
        PathQualifier::branch_on(alone, alone, false)
    } else {
        PathQualifier::phrase(alone, alone, false)
    })
}

/// One end clause, qualified by its path where the row doesn't show it (G3).
fn on_end_path_meta(body: &SingleBody, table: &StateTable, end: &crate::facts::draw_model::EndOccurrence, row: usize, mut text: String, mut meta: LineMeta) -> (String, LineMeta, bool) {
    if in_macro(end) && on_panic_leg(body, end) {
        if let Some(q) = end_path_qualifier(body, end, row) { meta.qualifiers.push(q); }
        return (text, meta, !unwind_notes());
    }
    if let Some(mac) = table.loan(body.function, end.loan).and_then(|i| i.in_macro.as_deref()).filter(|m| in_macro(end) && m.ends_with('!') && !text.is_empty()) {
        let extra = format!("This was the borrow {} took.", styled_name_html(mac));
        if meta.clauses.is_empty() { meta.clauses.push(Clause::new(format!("{}.", text.trim_end_matches('.')))); }
        meta.clauses.push(Clause::new(extra.clone()));
        text = format!("{}. {extra}", text.trim_end_matches('.'));
    }
    match end_path_qualifier(body, end, row) {
        Some(q) if end.conditional || end.qualify_path || end.path.as_ref().is_some_and(|p| matches!(p.kind, crate::facts::draw_model::PathKind::IteratorExhausted | crate::facts::draw_model::PathKind::Chain | crate::facts::draw_model::PathKind::TestFails | crate::facts::draw_model::PathKind::LoopBreak)) => meta.qualifiers.push(q),
        None if end.conditional && !in_macro(end) => meta.qualifiers.push(PathQualifier::branch_on("On an outgoing branch", "On an outgoing branch", true)),
        _ => {}
    }
    (text, meta, false)
}

/// trim1: drop unprefixed "`h` held this borrow." clauses when another clause on
/// the same tooltip already names `h` as a holder or user of that borrow (or is
/// an earlier identical "`h` held this borrow." on the same path condition),
/// absorbing any statement tokens into the surviving clause so contract checks
/// keep the end's tag.
fn drop_redundant_held_lines(items: &mut Vec<(String, LineMeta)>) {
    fn rsplit_outside_spans<'a>(s: &'a str, needle: &str) -> Option<(&'a str, &'a str)> {
        let span = crate::svg_generator::hover_messages::SPAN_BEGIN;
        let mut i = 0;
        let mut last = None;
        while i < s.len() {
            if s[i..].starts_with(span) {
                i += span.len();
                continue;
            }
            if s[i..].starts_with(needle) { last = Some(i); }
            i += s[i..].chars().next().map_or(1, char::len_utf8);
        }
        let pos = last?;
        Some((&s[..pos], &s[pos + needle.len()..]))
    }

    fn parse_held(text: &str, rendered: &str) -> Option<(String, String)> {
        if text.starts_with("For the ") || rendered.contains("For the ") { return None; }
        let r_before = rendered.strip_suffix(" held this borrow.")
            .or_else(|| rendered.strip_prefix("The borrow checker includes this loan among the possible sources of ")?.strip_suffix('.'))?;
        let (cond, who) = if let Some((q, w)) = rsplit_outside_spans(r_before, ": ") {
            (q, w)
        } else if r_before.starts_with("If ") || r_before.starts_with("On ") {
            rsplit_outside_spans(r_before, ", ")?
        } else {
            ("", r_before)
        };
        if who.is_empty() { return None; }
        let norm_cond = strip_html_spans(cond).trim().trim_end_matches([':', ',']).trim().to_owned();
        Some((norm_cond, who.to_owned()))
    }

    fn names_holder_or_user(other: &str, who: &str) -> bool {
        let h_lc = lower_first(who);
        // Check each holder phrase in `who` (e.g. "`a` or `b`").
        who.split(" or ").all(|part| {
            let p = part.trim();
            let p_lc = lower_first(p);
            if p.is_empty() { return false; }
            other.contains(&format!("while {p_lc} is in use"))
                || other.contains(&format!("while {p} is in use"))
                || other.contains(&format!("{p} was last used at L"))
                || other.contains(&format!(" by {p_lc} on this path"))
                || other.contains(&format!("after {p_lc}'s last use"))
                || other.contains(&format!("until {p_lc}'s last use"))
                || other.contains(&format!("through {p_lc}'s last use"))
                || other.contains(&format!("{p} uses this borrow for the last time here"))
                || other.contains(&format!("its holder {p_lc} doesn't use it again"))
                || other.contains(&format!("its holder, {p_lc}, doesn't use it again"))
                || other.contains(&format!("{p} doesn't use this borrow again"))
                || other.contains(&format!("{p} isn't used while it holds this borrow"))
                || other.contains(&format!("{p} isn't used while it holds a reference derived from this borrow"))
                || other.contains(&format!("{p} is given another reference here"))
                || other.contains(&format!("{p} no longer borrows "))
                || other.contains(&format!("{p_lc} no longer borrows "))
                || other.contains(&format!("borrowed by {p_lc};"))
                || other.contains(&format!("borrowed by {p_lc}."))
                || other.contains(&format!("borrowed by {p_lc} "))
                || other.ends_with(&format!("borrowed by {p_lc}"))
                || other.contains(&format!("{p}'s immutable borrow ends"))
                || other.contains(&format!("{p}'s mutable borrow ends"))
                || other.contains(&format!("{p}'s shared borrow ends"))
        }) && !h_lc.is_empty()
    }

    let rendered: Vec<String> = items.iter().map(|(t, m)| rendered_line(t, m)).collect();
    let parsed: Vec<Option<(String, String)>> = items.iter().zip(&rendered)
        .map(|((t, _), r)| parse_held(t, r))
        .collect();
    let mut absorb_into: Vec<Option<usize>> = vec![None; items.len()];
    for i in 0..items.len() {
        let Some((cond, who)) = &parsed[i] else { continue };
        // 1. Another non-held sentence on this tooltip already names `who` as holder/user.
        let holder_line = (0..items.len()).find(|&j| j != i && parsed[j].is_none() && names_holder_or_user(&rendered[j], who));
        if let Some(j) = holder_line {
            absorb_into[i] = Some(j);
            continue;
        }
        // 2. An earlier kept held-line on this tooltip states the same holder under the same path condition.
        let dup_line = (0..i).find(|&j| absorb_into[j].is_none()
            && parsed[j].as_ref().is_some_and(|(cj, wj)| cj == cond && lower_first(wj) == lower_first(who)));
        if let Some(j) = dup_line {
            absorb_into[i] = Some(j);
        }
    }
    if absorb_into.iter().all(Option::is_none) { return; }
    for i in 0..items.len() {
        if let Some(target) = absorb_into[i] {
            let tokens = items[i].1.tokens.clone();
            absorb_tokens(&mut items[target].1.tokens, &tokens);
        }
    }
    let mut idx = 0usize;
    items.retain(|_| { let keep = absorb_into[idx].is_none(); idx += 1; keep });
}

/// txfix15 C076/C012: what a holder named by an end's reason refers to at
/// `row`, by the model's reference contents, when none of it is the end's
/// lender: `pair.left` of `swapped(&a, &b)` refers to b, yet the type's one
/// lifetime keeps a's loan too; `q.inner.r` after `q.inner = c` refers to f.
/// Such a holder neither "held" nor "uses" this borrow as a reference to the
/// lender; only its lifetime covers the loan. `None` where the contents are
/// unknown, or may be the lender, a caller's value or a constant.
/// Whether `holder` is reassigned later on the same `row` strictly after
/// `end.occurrence.at` (e.g. `r = pick(&a, &b, flag); read(r); r = &c; read(r);`).
/// In that case the end-of-row contents reflect the *later* assignment, not
/// what `holder` held when this borrow ended.
fn holder_reassigned_later_same_row(
    body: &SingleBody,
    end: &crate::facts::draw_model::EndOccurrence,
    holder: &crate::facts::PlaceId,
    row: usize,
) -> bool {
    let Some(place) = body.model.place_at(holder) else { return false };
    place.boundaries.iter().any(|b| {
        b.row == row
            && b.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Repoint))
            && body.model.boundary_pos(b).is_some_and(|at| {
                at != end.occurrence.at.into()
                    && body.model.exec_order.strictly_acyclic_reaches(end.occurrence.at, at)
            })
    })
}

fn holder_points_elsewhere(body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence, holder: &crate::facts::PlaceId, row: usize) -> Option<Vec<String>> {
    let Some(Lender::Column(Endpoint::Place(lender))) = &end.lender else { return None };
    // (txfix23 C046: a holder the facts prove reads this loan's reference
    // at the end, `write(r); r = &mut y; write(r);`, refers to the lender
    // there; the row's contents below are those after a later store on the
    // same row.)
    if end.holders.iter().any(|h| h.place.id() == *holder && h.proven && !h.repointed_away) { return None; }
    if holder_reassigned_later_same_row(body, end, holder, row) { return None; }
    let place = body.model.place_at(holder)?;
    let at = place.contents.keys().filter(|(_, r)| *r <= row).map(|(_, r)| *r).max()?;
    let mut names = BTreeSet::new();
    for (key, contents) in place.contents.iter().filter(|((_, r), _)| *r == at) {
        for t in place.runtime_targets.get(key).or(contents.as_ref())? {
            if t.caller || t.constant || t.place.local == lender.local.index() { return None; }
            // (A target that may itself carry the loan, a temporary or a
            // place that holds references (`let it = &mut v.iter();`), is
            // how the holder still uses this borrow.)
            if body.temp_sources.contains_key(&rustc_middle::mir::Local::from_usize(t.place.local)) { return None; }
            if body.model.places.values().chain(body.model.places_by_local.values())
                .any(|p| p.local == Some(t.place.local) && !p.contents.is_empty()) { return None; }
            // Keep the projection. A loan of a Vec can yield &T and
            // a loan of a String can yield &str.
            names.extend(titles::reference_target_labels(std::slice::from_ref(t)));
        }
    }
    (!names.is_empty()).then(|| names.into_iter().collect())
}

/// A holder as a sentence's subject (the `for` loop's iterator has no name).
/// A phrase whose backticked parts are set in code font (D22's "the `?`
/// operator").
fn with_code_spans(text: &str) -> String {
    text.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { styled_name_html(part) } else { part.to_owned() }).collect()
}

/// Annotations on `body` for `(place, row, kind)` (nearest HIR ancestor first, else row).
fn body_annotations<'a>(body: &'a SingleBody, place: &str, row: usize, kind: AnnKind) -> Vec<&'a BodyAnnotation> {
    let mine = |a: &&BodyAnnotation| a.place == place && a.kind.same_effect(kind);
    if let Some(hirs) = body.boundary_hirs.get(&(place.to_owned(), row)) {
        for hir in hirs {
            let found: Vec<_> = body.annotations.iter().filter(mine).filter(|a| a.hir == *hir).collect();
            if !found.is_empty() { return found; }
        }
    }
    body.annotations.iter().filter(mine).filter(|a| a.line == row).collect()
}

/// Checks whether an annotation targets `callee` (when the annotation names one).
fn ann_matches_callee(ann: &BodyAnnotation, callee_name: Option<&str>) -> bool {
    let Some(target) = callee_name else { return true };
    let mut has_callee = false;
    for ing in &ann.ingredients {
        match ing {
            Ingredient::Callee(c) | Ingredient::Macro(c) => {
                has_callee = true;
                if c == target
                    || c.rsplit("::").next() == target.rsplit("::").next()
                    || (target.ends_with("_assign")
                        && crate::facts::draw_model::operator_symbol_of(target) == Some(c.as_str()))
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    !has_callee
}

/// An arrow's records can refer to a different call from the one its
/// logo depicts. A receiver borrow can go through Deref, a `?` can
/// forward a payload, and a synthetic result arrow has no records.
struct LogoSites {
    records: BTreeSet<Location>,
    endpoint: Option<Location>,
    /// sp1 F6: a reference passed into the call is drawn as a call icon
    /// on the lending column (`println!("{} {}", r, lit(..))`: r's icon),
    /// not as the call's own ƒ. That column's name: the icon is that
    /// column's mark, never the home of a statement about another value.
    column: Option<String>,
}

struct ModelArrows {
    events: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    ends: BTreeMap<(usize, u64), i64>,
    titles: BTreeMap<usize, String>,
    call_titles: BTreeMap<usize, String>,
    call_claims: BTreeMap<usize, String>,
    reference_arguments: BTreeMap<usize, (ReferenceArgument, Option<String>)>,
    call_store_notes: BTreeMap<usize, String>,
    /// D59 (lanerev §3.2): each arrow's instance (`ArrowInstance`), by
    /// arrow id: every arrow is one distinct effect, and its bundle draws
    /// it in its execution order (`render_given_arrows`).
    instances: BTreeMap<usize, InstanceKey>,
    loans: BTreeMap<usize, Vec<usize>>,
    named_ends: BTreeMap<usize, bool>,
    end_ys: BTreeMap<(usize, u64), i64>,
    /// Book c10_06: an arrow to the caller's sub-row on its row, by arrow
    /// id (`one_line_arm_returns`).
    arm_tracks: BTreeMap<usize, i64>,
    /// Task A: each arrow's identity attributes (its effects, loans, and
    /// the sites of its two columns at those effects), by arrow id.
    identities: BTreeMap<usize, Identity>,
    /// G3: a release arrow's path qualifier (`end_path_words`), when every
    /// end it draws is on that one path, by arrow id.
    paths: BTreeMap<usize, String>,
    /// D46: the calls drawn with a mark of their own (the logo on a call's
    /// arrow into a column, the icon beside a column a call takes): body,
    /// source row, arrow id, and the call's MIR locations.
    logos: Vec<(rustc_hir::def_id::DefIndex, usize, usize, LogoSites)>,
    /// d46r1: the logos (by arrow id) of a call's result handed to the
    /// caller: a return's own mark.
    returns: BTreeSet<usize>,
    /// d46r1: each column's arrow to the caller: body, row, arrow id, the
    /// MIR locations of its records, and its column.
    caller_arrows: Vec<(rustc_hir::def_id::DefIndex, usize, usize, BTreeSet<Location>, String)>,
    /// D43: what each call mark says about the calls whose results went
    /// into it, by arrow id (set for the arrow pass once D46 has added
    /// its statements).
    logo_notes: BTreeMap<usize, Vec<crate::svg_generator::svg_frontend::statement::LogoNote>>,
    /// D43/D46: the call-to-call results whose receiving call has no mark
    /// on their row, for D46's homes.
    unhomed: Vec<UnhomedResult>,
    /// D46.4: every call-to-call result by body, as its producing and its
    /// receiving calls' MIR locations: the chain a statement's producing
    /// call is followed back along to the first call with a mark.
    handoffs: Vec<(rustc_hir::def_id::DefIndex, BTreeSet<Location>, BTreeSet<Location>)>,
    /// RV3_CONTRACT: each body's drawn model arrows and why each other one
    /// isn't, for the censuses, which run once every statement has its
    /// home.
    census: Vec<(rustc_hir::def_id::DefIndex, BTreeSet<Arrow>, BTreeMap<Arrow, &'static str>)>,
}

/// bkfix 4: the second hop of a value a staging temporary took, "the value
/// previously taken from size is returned to field width of …", where the
/// first hop already says it ("Copy from size to field width of …", or,
/// into a `for` loop, size's own move or copy into the loop's iterator): no
/// statement of its own, and no census item.
pub(super) fn transport_restated(body: &SingleBody, transfer: &crate::facts::draw_model::transfers::Transfer) -> bool {
    let Some(taken) = transfer.source.strip_prefix("the value previously taken from ").filter(|_| matches!(transfer.how, "return" | "argument")) else { return false };
    body.model.transfers.iter().any(|t| matches!(t.how, "copy" | "move") && t.source == taken && t.destination == transfer.destination)
        || transfer.destination == "the `for` loop" && body.model.arrow_records.iter().any(|r| r.protocol == Some("for-loop")
            && matches!(&r.arrow, Arrow::Move { from, to, row } | Arrow::Copy { from, to, row } if body.model.endpoint_wording(from) == taken && to.is_call() && *row == transfer.row))
}

/// tr3 (D22): a `?`'s success value moved or copied on into a call or to
/// the caller, as the census states it: one transport per fact effect of
/// the arrow's records, by its model arrow (`BodyModel::arrows`). Its
/// statement is the `?`'s note, which carries the effects' tags.
pub(super) fn try_transports(body: &SingleBody) -> Vec<crate::facts::draw_model::transfers::Transfer> {
    try_transports_by_arrow(body).into_iter().flat_map(|(_, ts)| ts).collect()
}

fn try_transports_by_arrow(body: &SingleBody) -> Vec<(usize, Vec<crate::facts::draw_model::transfers::Transfer>)> {
    let mut out = Vec::new();
    for (ai, arrow) in body.model.arrows.iter().enumerate() {
        let (to, row, copy): (Option<&Endpoint>, usize, bool) = match arrow {
            Arrow::Move { to, row, .. } => (Some(to), *row, false),
            Arrow::Copy { to, row, .. } => (Some(to), *row, true),
            Arrow::Return { row, .. } => (None, *row, false),
            _ => continue,
        };
        let recs: Vec<_> = body.model.records_of(arrow).collect();
        let Some((written, payload, _, _, _)) = recs.iter().find_map(|r| r.source_place.as_ref()
            .filter(|p| p.projection.is_empty()).and_then(|p| body.try_payloads.get(&p.local))) else { continue };
        let copy = copy || recs.iter().any(|r| r.transfer_kind() == TransferKind::Copy);
        match to {
            None => {}
            Some(t) if t.is_caller() || t.is_call() => {}
            _ => continue,
        }
        let plain = |s: &str| crate::expr_visitor_utils::display_text(s);
        let source = if *payload == "value" && !copy && to.is_none_or(Endpoint::is_caller) {
            format!("the output of applying `?` to {}", plain(written))
        } else if *payload == "value" {
            format!("the value it takes out of {}", plain(written))
        } else {
            format!("the {payload} of {}", plain(written))
        };
        let destination = match to {
            None => "the caller".to_owned(),
            Some(t) if t.is_caller() => "the caller".to_owned(),
            Some(t) => plain(&endpoint_shown(&body.model, t).unwrap_or_default()),
        };
        let mut tries: Vec<crate::facts::draw_model::transfers::Transfer> = Vec::new();
        for r in &recs {
            let (Some(id), Some(place)) = (&r.effect, &r.source_place) else { continue };
            if tries.iter().any(|t| t.proof.effects.contains(id)) { continue; }
            tries.push(crate::facts::draw_model::transfers::Transfer {
                at: id.occurrence.at, row, leg: Leg::default(), producer: None,
                proof: crate::facts::draw_model::transfers::TransportProof { effects: vec![id.clone()], ..Default::default() },
                local: place.local, column: String::new(),
                source: source.clone(), source_phrase: PlacePhrase::plain(source.clone()),
                destination: destination.clone(), destination_phrase: PlacePhrase::plain(destination.clone()),
                how: if copy { "copy" } else { "move" }, reference: false, returned: to.is_none_or(Endpoint::is_caller),
                source_side: false, alternative: false, staged: false, occurrence: None, copied_reference: None,
                element_target: None, shared_ref_of: None, input: None, input_column: None, made_by: None, pattern_alternative: false,
            });
        }
        out.push((ai, tries));
    }
    out
}

/// D43/D46: a call's result passed straight into another call whose mark
/// isn't on the transfer's row: its statement, for a home on that row.
struct UnhomedResult {
    body: rustc_hir::def_id::DefIndex,
    row: usize,
    /// The producing and the receiving calls' MIR locations.
    producers: BTreeSet<Location>,
    receivers: BTreeSet<Location>,
}

/// Task E: each painted dot's position under every site it stands for,
/// by body and column: its x, its y, the y of its row, and how the dot
/// stands for the site (`tier`): 0, one of its sites or a phase of the same
/// instruction (`FlowRole::Within`); 1, an observation `Derived` from one
/// (a loop exit's copy); 2, the place's site of a fact effect its clauses
/// state (a loan end merged into a holder's dot). An endpoint is the dot
/// of the lowest tier.
// One compiler place can be drawn in more than one registered column.
// Keep the registration as well as the compiler identity so their anchors
// stay separate even when their places or display labels coincide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct DotColumn(PlaceIx, u64);

/// The dots a point of the MIR does something at, per column.
type Doers = BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn), Vec<(rustc_middle::mir::Location, i64, i64, Does)>>;

/// What an instruction does to the column on whose dot it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does { Something, Gets, GetsBack }

type SiteDots = BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn), ColumnDots>;

/// A column's dots under the sites they stand for. All sites at one
/// instruction have the same ones.
struct ColumnDots {
    place: PlaceIx,
    at: BTreeMap<rustc_middle::mir::Location, Vec<(i64, i64, i64, u8)>>,
    /// The painted sites at which an effect happens.
    acting: Vec<SiteId>,
}
impl ColumnDots {
    fn get(&self, model: &BodyModel, site: SiteId) -> Option<&[(i64, i64, i64, u8)]> {
        if model.sites.get(site).place != self.place { return None; }
        self.at.get(&site_location(model, site)?).map(Vec::as_slice)
    }
    fn acting<'a>(&'a self, model: &'a BodyModel) -> impl Iterator<Item = (SiteId, &'a [(i64, i64, i64, u8)])> + 'a {
        self.acting.iter().filter_map(|&s| Some((s, self.get(model, s)?)))
    }
}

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
fn painted_end(model: &BodyModel, painted: Option<&ColumnDots>, tiers: &[Vec<SiteId>], row_y: i64)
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

/// lfJ (D42): where a column that has no painted dot on or above `row_y`
/// first receives a value below it: its one painted receipt (an `Init`, a
/// move, copy or borrow into it) on the nearest row after `row_y`.
fn first_receipt_below(model: &BodyModel, painted: Option<&ColumnDots>, row_y: i64) -> Option<(i64, i64)> {
    use crate::facts::effects::EffectKind;
    let painted = painted?;
    if painted.at.values().flatten().any(|p| p.2 <= row_y) { return None; }
    let receipt = |s: SiteId| model.sites.get(s).effects.iter().any(|e| matches!(model.effect_ids[e.0 as usize].0.role,
        EffectKind::Init | EffectKind::Move | EffectKind::Copy | EffectKind::Borrow));
    let mut at: Vec<(i64, i64, i64)> = painted.acting(model).filter(|(s, _)| receipt(*s)).flat_map(|(_, at)| at.iter())
        .filter(|p| p.3 == 0).map(|p| (p.2, p.0, p.1)).collect();
    at.sort();
    at.dedup();
    let first = at.first()?.0;
    match at.iter().filter(|p| p.0 == first).collect::<Vec<_>>().as_slice() {
        [one] => Some((one.1, one.2)),
        _ => None,
    }
}

/// lfJ (K2): a keeper that a pattern on this row binds, a conditional's
/// scrutinee (`if let Some(x) = v.get(0)`, a `match`) or a `let … else`:
/// it keeps the borrow only if its pattern matches, which its own clause
/// says, so the lend isn't simply "by" it.
/// sp3 (P1): the path on which `receiver` gets, on `row`, what an effect at
/// `from` made: the committed switch edges that dominate its receipt (its
/// `Init` on the row, `required_arms`) and don't dominate `from`. A
/// pattern's binding fed by a scrutinee made on its row, `if let Some(l) =
/// n.leaf.as_mut()`: the call borrows n.leaf on both edges of the test,
/// and l keeps the loan only where `Some(l)` matches. None where every
/// receipt is on all of `from`'s paths, or its receipts' paths differ.
/// The arms of `arms` the student wrote and the paths name (not a macro's
/// branch, nor a loop's head test).
fn labelled_arms(body: &SingleBody, arms: &[(BranchId, usize)]) -> Leg {
    Leg(arms.iter().filter(|(br, _)| body.path_labels.contains_key(br) && !body.macro_branches.contains(br) && !body.loop_heads.contains_key(br))
        .cloned().collect())
}

fn receipt_leg(body: &SingleBody, receiver: &crate::facts::draw_model::PlaceModel, row: usize, from: Location) -> Option<Leg> {
    let trunk = Leg::default();
    let own = body.required_arms.get(&from.block).unwrap_or(&trunk);
    let legs: BTreeSet<Leg> = receiver.boundaries.iter()
        .filter(|o| o.row == row && o.effects.contains(&Fx::Init))
        .filter_map(|o| o.at)
        .map(|at| labelled_arms(body, &body.required_arms.get(&at.block).unwrap_or(&trunk).0.iter()
            .filter(|arm| !own.0.contains(arm)).cloned().collect::<Vec<_>>()))
        .collect();
    let [leg] = &legs.into_iter().collect::<Vec<_>>()[..] else { return None };
    (!leg.0.is_empty() && !leg_path_labels(body, leg).is_empty()).then(|| leg.clone())
}

/// sp3 (P1): `receipt_leg` as words after the receiver's name, "on the If
/// let path" (`path_phrase`'s words, its code as code).
fn receipt_words(body: &SingleBody, receiver: &PlaceId, row: usize, from: Location) -> Option<PlacePhrase> {
    let leg = receipt_leg(body, body.model.place_at(receiver)?, row, from)?;
    let labels = leg_path_labels(body, &leg).join(" / ");
    let words = crate::svg_generator::hover_messages::the_arm_path(&labels, |s| if s.contains('`') { s.to_owned() } else { format!("`{s}`") });
    Some(PlacePhrase::plain("on ").with(PlacePhrase::from_backticks(&words)))
}

/// `painted_end` for one tier of an end's sites.
fn painted_site(model: &BodyModel, painted: Option<&ColumnDots>, sites: &[SiteId], row_y: i64)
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
    let exact: Vec<(i64, i64, i64, u8)> = sites.iter().filter_map(|&s| painted.get(model, s)).flatten().copied().collect();
    if let Some(found) = pick(exact) { return found; }
    let locations: BTreeSet<rustc_middle::mir::Location> = sites.iter().filter_map(|&s| site_location(model, s)).collect();
    let same: Vec<(i64, i64, i64, u8)> = locations.iter().filter_map(|l| painted.at.get(l)).flatten().copied().collect();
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
    lends: bool, table: &StateTable, function: FunctionStart, receipt: Option<SiteId>) -> (Identity, Vec<Vec<SiteId>>, Vec<Vec<SiteId>>) {
    let mut id = MarkIdentity::default();
    let mut occurrences = Vec::new();
    // Attribute tokens historically follow the records' diagnostic-location
    // order. Preserve that presentation order here; identity and site joins
    // below still use the compiler locations and effects.
    let mut emitted = recs.to_vec();
    emitted.sort_by_cached_key(|r| (r.arrow.clone(), r.ends.clone(), r.at.map(|at| format!("{at:?}"))));
    for rec in emitted {
        if let Some(effect) = &rec.effect {
            id.effect(effect.clone());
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
    let source_at: BTreeSet<Location> = occurrences.iter().map(|o| o.at)
        .chain(recs.iter().filter(|r| r.effect.is_none()).filter_map(|r| r.at.clone()))
        .chain(recs.iter().flat_map(|r| r.source_stores.iter().cloned())).collect();
    // (A call's result is received where its value is stored in the
    // destination, `Some(f())`'s aggregate; a value moved through a
    // temporary, `*m = s3`, at the store its value is traced through.)
    // (And the transport's proven final store, `TransportProof::final_at`.)
    let destination_at: BTreeSet<Location> = source_at.iter().cloned()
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
    let staged: Vec<&crate::facts::effects::EffectId> = recs.iter().filter_map(|r| r.effect.as_ref()).filter_map(|e| match e.slot {
        crate::facts::effects::EffectSlot::Operand(i) => Some((e.occurrence, i)),
        _ => None,
    }).flat_map(|operand| model.arrow_records.iter().filter(move |r| r.operand_of.contains(&operand)).filter_map(|r| r.effect.as_ref())).collect();
    // (Each end's sites by how closely they are the arrow's: in order, the
    // place's effect sites of the arrow's own effects, of other effects of
    // the same occurrences, of effects at the instructions above, and the
    // loan's.)
    let sites_at = |place: Option<(&str, &crate::facts::draw_model::PlaceModel)>, locations: &BTreeSet<Location>, source: bool| -> Vec<Vec<SiteId>> {
        let Some((_, place)) = place else { return Vec::new() };
        let mut own: Vec<SiteId> = Vec::new();
        let mut same: Vec<SiteId> = Vec::new();
        let mut at: Vec<SiteId> = Vec::new();
        let mut lent: Vec<SiteId> = Vec::new();
        for site in model.sites.of_place(place.place_ix) {
            let SiteOrigin::Effect { effect, .. } = site.origin else { continue };
            let (eid, _) = &model.effect_ids[effect.0 as usize];
            if recs.iter().any(|r| r.effect.as_ref() == Some(eid)) || source && staged.contains(&eid) { own.push(site.id); }
            else if occurrences.contains(&eid.occurrence) { same.push(site.id); }
            else if locations.contains(&eid.occurrence.at) { at.push(site.id); }
            else if source && eid.role == Fx::Borrow
                && matches!(&eid.slot, crate::facts::effects::EffectSlot::Loan(l) if Some(l.loan) == loan) { lent.push(site.id); }
        }
        let held = match loan {
            Some(loan) if !source => {
                let col = RowPlanColumn { places: &model.sites.places[place.place_ix.0 as usize].typed, synthetic: None };
                let holds = |cref: Option<CellRef>| cref.and_then(|c| resolve_cell(table, function, col, c))
                    .is_some_and(|o| o.cell.is_ok_and(|c| c.holds.contains(&loan)));
                model.sites.of_place(place.place_ix).filter(|s| holds(s.after()) && !holds(s.before())).map(|s| s.id).collect()
            }
            _ => Vec::new(),
        };
        [own, same, at, lent, held].into_iter().filter(|t| !t.is_empty()).collect()
    };
    let from_sites = sites_at(from, &source_at, true);
    let to_sites = receipt.map_or_else(|| sites_at(to, &destination_at, false), |id| vec![vec![id]]);
    let first = |tiers: &[Vec<SiteId>]| tiers.first().cloned().unwrap_or_default();
    let mut identity = id.identity(body);
    if crate::text_oracle::v2::enabled() {
        // Keep every producer occurrence through folding. A title, event
        // label or source line cannot identify an operand.
        let records = recs.iter().filter_map(|r| model.arrow_records.iter()
            .position(|other| std::ptr::eq(*r, other)))
            .map(|i| format!("{body}:{i}")).collect::<Vec<_>>().join(" ");
        identity.also("v2", records);
    }
    identity.from = first(&from_sites).into_iter().map(|s| (body, s)).collect();
    identity.to = first(&to_sites).into_iter().map(|s| (body, s)).collect();
    (identity, from_sites, to_sites)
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

/// D46.4: a call's whole result passed straight into another call, named
/// by its callee and the type MIR gives it: "The `JoinHandle` returned by
/// `thread::spawn` is passed to `join`". `None` where D17's words say more
/// (a `?`, a part of the result, a cast, an operator's or a macro's value).
fn typed_handoff(body: &SingleBody, producer: &Location, from: &crate::svg_generator::data::Function, to: &crate::svg_generator::data::Function) -> Option<String> {
    let written = from.written.as_deref().filter(|w| crate::facts::draw_model::operator_written(w).is_none() && !crate::facts::draw_model::macro_creates(w))?;
    if from.result_try.is_some() || from.inside.is_some() || from.cast_to.is_some() || from.inline_closure || from.operator || !from.result_path.is_empty() { return None; }
    let ty = body.model.result_types.get(producer)?;
    // (D19: into an operator's call, the operator, never as a callee
    // named by its symbol: "is passed to the `+` operator".)
    let to_name = if to.operator { format!("the {} operator", styled_name_html(&to.name)) }
        else if let Some(phrase) = &to.operator_phrase { with_code_spans(phrase) } else { styled_name_html(&to.name) };
    Some(format!("The {} returned by {} is passed to {to_name}", styled_name_html(ty), styled_name_html(written.strip_suffix("()").unwrap_or(written))))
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

fn transfer_title(body: &SingleBody, transfer: &crate::facts::draw_model::transfers::Transfer, leg: &Leg, exit: Option<&str>) -> String {
    let (text, meta) = transfer_title_meta(body, transfer, leg, exit);
    rendered_line(&text, &meta)
}

fn payload_move(source: &str, dest: &str) -> String {
    format!("Rust moves {source} into a temporary and stores a fresh mutable reborrow in {dest}. The data it points to stays in place")
}

// A successful first operand is insufficient for storing into an
// aggregate that needs later Try::branch calls. Use the same typed
// destination cut for the displayed operands and the receipt contract.
pub(super) fn aggregate_successes<'a>(
    body: &'a SingleBody,
    transfer: &crate::facts::draw_model::transfers::Transfer,
) -> Option<&'a [String]> {
    if transfer.alternative || transfer.proof.destination_component.is_empty() { return None; }
    let tests = body.try_success.get(&transfer.proof.final_at?)?;
    (tests.len() > 1).then_some(tests)
}

// Only prose written by PlacePhrase is shortened. Keep the variant,
// original input, field number and destination, including nested payloads.
// The qualifier already names the required successful `?` operations.
pub(super) fn successful_operand(phrase: &str) -> String {
    let short = phrase.replace(" on the successful `?` path", "")
        .replace(" payload of the value previously taken from ", " payload taken from ")
        .replace(" of the argument passed to ", " in the argument to ");
    if let Some((inner, outer)) = short.strip_suffix(" payload of the return value for the caller")
        .and_then(|p| p.rsplit_once(" payload of the ")) {
        return format!("{inner} in returned {outer}");
    }
    short
}

fn try_condition(tests: &[String]) -> PathQualifier {
    if tests.len() > 1 {
        let sites: Vec<_> = tests.iter().map(|s| s.trim_start_matches("successful `?` at ").to_owned()).collect();
        let text = format!("If the `?`s at {} succeed", crate::svg_generator::svg_frontend::statement::and_list(&sites));
        return PathQualifier::phrase(text.clone(), text, false);
    }
    let all: Vec<_> = tests.iter().map(|s| format!("the {}", s.trim_start_matches("successful "))).collect();
    let verb = if tests.len() == 1 { "succeeds" } else { "succeed" };
    let text = format!("If {} {verb}", crate::svg_generator::svg_frontend::statement::and_list(&all));
    PathQualifier::phrase(text.clone(), text, false)
}

fn transfer_title_meta(
    body: &SingleBody,
    transfer: &crate::facts::draw_model::transfers::Transfer,
    leg: &Leg,
    exit: Option<&str>,
) -> (String, LineMeta) {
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
        // (Both as the student writes them, `place_wording`.)
        _ => (transfer.source_phrase.to_html(), transfer.destination_phrase.to_html()),
    };
    let destination = if transfer.staged { format!("the value being prepared for {destination}") } else { destination };
    // (D46.4: a call's result handed to another call, by callee and type.)
    let source = typed_source(body, transfer, &|n: &str| styled_name_html(n)).unwrap_or(source);
    let prepared_copy = transfer.how == "copy" && !leg.is_empty() && transfer.proof.selected_by.is_some()
        && transfer.element_target.is_some() && transfer.proof.read.is_some_and(|at| at != transfer.at);
    // A staged pattern can install a binding from either component.
    // Collect sibling definitions of the same projected destination only.
    let at = transfer.proof.final_at.unwrap_or(transfer.at);
    let component = transfer.proof.store.as_ref().and_then(|place| {
        body.flow.component(at, place, &transfer.proof.destination_component)
    });
    let mut stores = vec![at];
    if transfer.staged && transfer.source_side && matches!(transfer.how, "move" | "copy") {
        stores.extend(
            body.model
                .transfers
                .iter()
                .filter(|t| t.staged && component.is_some() && t.proof.store == component)
                .filter_map(|t| t.proof.final_at),
        );
    }
    let reborrow = transfer.reference
        && transfer.how == "move"
        && transfer.source_side
        && transfer
            .proof
            .source
            .as_ref()
            .is_some_and(|src| body.flow.payload_reborrow(stores[0], src));
    let base_text = match transfer.how {
        "move" if reborrow => payload_move(&source, &transfer.destination_phrase.to_html()),
        "move" if transfer.staged && transfer.source_side && !transfer.alternative && leg.is_empty() && body.flow.alternative_field(&stores) =>
            format!("Move from {source} to {destination} on one pattern alternative"),
        "constant" if body.model.place_at(&PlaceId::local(transfer.local)).is_some_and(|p|
            p.boundaries.iter().any(|b| b.at == Some(transfer.at) && b.reassigned_value)) =>
            format!("{destination} is assigned the constant {source}"),
        "constant" if transfer.alternative => format!("{destination} can be initialized with the constant {source}"),
        "constant" => format!("{destination} is initialized with the constant {source}"),
        "copy" if transfer.copied_reference.is_some() => copied_reference_text(body, &transfer.source,
            transfer.copied_reference.unwrap_or(transfer.local), &transfer.destination, transfer.local, transfer.row),
        // The selected aggregate is installed here. Its elements
        // were copied when the chosen branch built it.
        "copy" if prepared_copy =>
            format!("{destination} receives the copy of {source} made while building the branch result"),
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
    // (sp3 P1: a pattern's binding gets the value only where its pattern
    // matches, `if let (q, (Some(y), _)) = (d, (e, f))`: on the source's
    // side the value moves into the scrutinee on every edge of the test.)
    let base_text = match destination_local.filter(|_| transfer.source_side && matches!(transfer.how, "move" | "copy"))
        .and_then(|d| receipt_words(body, &PlaceId::local(d), transfer.row, transfer.at)) {
        Some(words) => format!("{base_text}; {} gets it only {}", transfer.destination_phrase.to_html(), words.to_html()),
        None if transfer.staged && transfer.source_side && matches!(transfer.how, "move" | "copy") && leg.is_empty() => {
            // When one scrutinee move feeds different bindings on alternative
            // match arms (e.g. `match (&mut x, y) { (Some(s), c) => ..., z => ... }`),
            // name which arm receives each staged destination.
            let alt_arm = transfer.proof.final_at
                .and_then(|fat| body.required_arms.get(&fat.block))
                .filter(|arm_leg| {
                    body.model.transfers.iter().any(|other| {
                        other.staged
                            && other.source_side
                            && other.at == transfer.at
                            && other.proof.final_at
                                .and_then(|ofat| body.required_arms.get(&ofat.block))
                                .is_some_and(|other_leg| other_leg != *arm_leg)
                    })
                })
                .and_then(|arm_leg| path_qualifier(body, arm_leg));
            match alt_arm {
                Some(q) => {
                    let dest_plain = transfer.destination_phrase.to_plain();
                    let cond = match &q {
                        PathQualifier::Arm { plain, styled } => match plain.as_str() {
                            "If" => "in the if branch".to_owned(),
                            "Else" => "in the else branch".to_owned(),
                            "If let" => "if the pattern matches".to_owned(),
                            _ => {
                                // For tuple patterns like `(Some(s), c)` where `c` is the
                                // destination binding itself, name the refutable arm plainly.
                                let arm_html = plain
                                    .strip_prefix('(')
                                    .and_then(|s| s.strip_suffix(')'))
                                    .and_then(|inner| {
                                        let parts: Vec<&str> = inner.split(", ").collect();
                                        if parts.len() == 2 {
                                            if parts[1] == dest_plain && parts[0] != "_" {
                                                return Some(styled_name_html(parts[0]));
                                            }
                                            if parts[0] == dest_plain && parts[1] != "_" {
                                                return Some(styled_name_html(parts[1]));
                                            }
                                        }
                                        None
                                    })
                                    .unwrap_or_else(|| styled.clone());
                                format!("if the {arm_html} arm matches")
                            }
                        },
                        _ => lower_first(&render_qualifiers_head(&[q])),
                    };
                    format!("{base_text}; {} gets it {cond}", transfer.destination_phrase.to_html())
                }
                None => base_text,
            }
        }
        None => base_text,
    };
    let mut meta = LineMeta::default();
    if let (Some(reg), Some(from), Some(place)) = (&body.claims, &transfer.proof.source, &transfer.proof.store) {
        if transfer.source_side && !transfer.alternative && matches!(transfer.how, "copy" | "move")
            && transfer.copied_reference.is_none() && from.local.index()!=0 {
            let copy = transfer.how == "copy";
            let to = Some(place.local.index());
            let place=component.as_ref().unwrap_or(place);
            let p = if !place.projection.is_empty() {
                FlowClaim::StoredInto { from:from.clone(), place:place.clone(), copy, reborrow }
            } else if copy {
                FlowClaim::Copied { from:from.clone(), to, callee:None }
            } else {
                FlowClaim::Moved { from:from.clone(), to, part:!from.projection.is_empty(), callee:None }
            };
            if component.is_some() {
                meta.tokens.push(reg.flow(&body.model,p,from.local,stores,source.clone(),leg));
            }
        }
    }
    let static_item = body.static_sources.get(&transfer.at);
    if transfer.how == "copy" && transfer.copied_reference.is_none() && !transfer.staged && !transfer.reference && static_item.is_none() {
        if let Some((index, base)) = &transfer.element_target {
            if !transfer.source.contains(' ') && !base.contains(' ') && typed_source(body, transfer, &|n: &str| styled_name_html(n)).is_none() {
                meta.kind = StmtKind::ElementCopy { from_html: source.clone(), index: *index, to_plain: crate::expr_visitor_utils::display_text(base), to_html: styled_name_html(base) };
            }
        }
    } else if transfer.how == "shared" && !transfer.returned && !transfer.staged {
        meta.kind = StmtKind::SharedRefPassedToCall { place: crate::expr_visitor_utils::display_text(&transfer.source), call: crate::expr_visitor_utils::display_text(&transfer.destination) };
    } else if transfer.how == "argument" {
        if let Some(ref_of) = &transfer.shared_ref_of {
            meta.kind = StmtKind::SharedRefPassedToCall { place: crate::expr_visitor_utils::display_text(ref_of), call: crate::expr_visitor_utils::display_text(&transfer.destination) };
        }
    } else if transfer.how == "return" && transfer.reference && transfer.destination == "the caller" && !transfer.staged {
        meta.kind = StmtKind::HolderRefReturned { holder: crate::expr_visitor_utils::display_text(&transfer.source) };
    }
    // (lfH, Book c9_05: "Depending on the path" only where no path label
    // says which, below: "On the If path: Depending on the path, …" hedges twice.)
    // Separate assignments to the same place can be on different paths
    // without this occurrence having a choice of source. Only a receipt
    // selected from multiple reaching definitions needs the hedge; the
    // occurrence's execution path is qualified below.
    let hedge = transfer.alternative && transfer.proof.selected_by.is_some() && transfer.how != "constant";
    let mut clauses = vec![Clause::new(base_text.clone())];
    if transfer.reference && !reborrow {
        // An item binding already says it receives a reference to an
        // element. Preserve the distinction from copying that element.
        let note = if body.iterator_items.contains_key(&transfer.local) && matches!(transfer.how, "shared" | "mut") {
            "This transfers the reference without copying the element"
        } else {
            "The reference itself is transferred; the data it points to is not copied"
        };
        clauses.push(Clause::new(note));
    }
    // (A static's value: the static itself stays, for the whole program.)
    if let Some(item) = static_item { clauses.push(Clause::new(format!("{} is a static: it lives for the whole program and is never dropped", styled_name_html(item)))); }
    if reborrow {
        if let (Some(reg), Some(from)) = (&body.claims, &transfer.proof.source) {
            let pred = FlowClaim::Moved {
                from: from.clone(),
                part: !from.projection.is_empty(),
                to: None,
                callee: None,
            };
            meta.tokens.push(reg.flow(&body.model, pred, from.local, [transfer.at], source.clone(), leg));
        }
    }
    if clauses.len() > 1 { meta.clauses = clauses; }
    let direct = matches!(transfer.how, "copy" | "move") && transfer.element_target.is_none()
        && transfer.proof.source.as_ref().is_some_and(|p| p.local.index() != 0 && (text_claims::Binding::fields(p).is_some()
            || matches!(p.projection.as_slice(), [crate::facts::schema::EndProjection::Downcast(_), crate::facts::schema::EndProjection::Field(_)])))
        && transfer.proof.store.as_ref().is_some_and(|p| p.local == transfer.local && p.projection.is_empty())
        && transfer.proof.destination_component.is_empty();
    let component_install = matches!(transfer.how, "move" | "copy" | "constant")
        && !transfer.reference && !transfer.proof.destination_component.is_empty();
    if component_install && !transfer.source_side && !transfer.staged && !transfer.alternative {
        meta.loan_token(text_claims::Binding::Install(at, vec![]).token(body, transfer.local, &transfer.column));
    } else if (transfer.how == "receipt" || direct) && !transfer.source_side && !transfer.staged && !transfer.alternative {
        meta.loan_token(text_claims::Binding::Install(at, vec![]).token(body, transfer.local, &transfer.destination));
    }
    // Only the first clause describes this argument. The explanatory
    // sentence about the data behind the reference is a separate range.
    if transfer.how == "argument" && !transfer.alternative && !transfer.staged {
        if let (Some(input), Some(name)) = (transfer.input, &transfer.shared_ref_of) {
            meta.loan_token(text_claims::Binding::Format(at).token(body, input, name));
        }
    }
    // A staged receipt is stated on the destination at completion,
    // where sibling values meet. Its producer's arm is still essential.
    let inside = |branch: &BranchId, arm: usize| !(transfer.staged && transfer.how == "receipt") && body.model.arm_rows.get(&(branch.clone(), arm)).is_some_and(|&(first, last)| first < transfer.row && transfer.row < last);
    // (intR12, D58.3: a transfer in the right side of a `&&`/`||`, `stop
    // && { s = String::new(); … }`, runs only if the left side allows it:
    // "If `stop` is true: …", as CR23 says for ends. Inside an arm whose
    // label bkfix2 5 drops it is the only thing that qualifies the move.)
    let part_words = body.condition_parts.get(&transfer.at);
    // A single exit may contain a branch of its own (return if ...).
    // Keep the nested arm even when the exit condition is shared.
    let nested_return = leg.0.len() > 1 && body.exits.get(&transfer.row)
        .is_some_and(|exits| exits.contains(&Exit::Return));
    // Two returned statics on the same row can share one arrow.
    // The return place has no lane. Its MIR store still has an arm.
    if static_item.is_some() && transfer.returned && transfer.alternative && leg.is_empty() && exit.is_none() {
        if let Some(q) = body.required_arms.get(&transfer.at.block).and_then(|arm| path_qualifier(body, arm)) {
            meta.qualifiers.push(q);
            return (base_text, meta);
        }
    }
    if transfer.how == "argument" && body.try_calls.contains(&transfer.at) && leg.is_empty() && exit.is_none() {
        if let Some(arm) = body.required_arms.get(&transfer.at.block).filter(|leg| leg.0.iter().any(|(br, arm)|
            body.model.arm_rows.iter().any(|((b, i), &(lo, hi))| b == br && arm != i && lo <= transfer.row && transfer.row <= hi))) {
            if let Some(q) = path_qualifier(body, arm) { meta.qualifiers.push(q); }
        }
    }
    let effective_leg: &Leg = if !leg.is_empty() {
        leg
    } else if (transfer.source_side && !transfer.alternative && !alternative_move_at(body, transfer.at))
        || (transfer.staged && transfer.how == "receipt")
    {
        body.required_arms.get(&transfer.at.block).unwrap_or(leg)
    } else {
        leg
    };
    let label_of = |branch: &BranchId, arm: usize| -> Option<String> {
        body.arm_labels.get(branch).and_then(|l| l.get(arm)).cloned().or_else(|| {
            let p = body.path_labels.get(branch).and_then(|l| l.get(arm))?;
            let extra = p.starts_with("condition true: ")
                || p.starts_with("condition false: ")
                || (transfer.source_side
                    && matches!(
                        p.as_str(),
                        crate::svg_generator::data::LET_ELSE_MATCH_ARM
                            | crate::svg_generator::data::NO_ELSE_LET_ARM
                    ));
            extra.then(|| p.clone())
        })
    };
    if let Some(cond) = exit.filter(|_| !nested_return) {
        meta.qualifiers.push(PathQualifier::phrase(cond, cond, false));
    } else if !effective_leg.is_empty() {
        // (A branch inside a macro, `assert_eq!`'s own `if`, is no path the
        // student wrote: its arm is no label.)
        let arms: Vec<(BranchId, usize)> = leg_arms(effective_leg).into_iter().filter(|(branch, _)| !body.macro_branches.contains(branch))
            // (fx8: not the label of an arm whose entry the transfer's effect
            // comes before, on a path that goes on into the arm: it runs
            // whichever way the later tests go.)
            .filter(|(branch, arm)| !body.before_arm.get(&(branch.clone(), *arm)).is_some_and(|blocks| blocks.contains(&transfer.at.block)))
            .collect();
        // (bkfix2 5: nor the label of an arm whose own rows enclose the
        // transfer's row, strictly inside its braces, Book c10_01's
        // `largest = item;` in the `if` body: that row runs on that arm
        // alone, as the drawing shows. Only where every other arm of the
        // leg has a label of its own: a test on the row with none, `stop &&
        // { s = … }`, keeps the enclosing arm's label as the path's.)
        // (A branch forking on the row itself, `if a { x = 1 } else { … }`
        // on one line, is such an arm.)
        let unlabeled = arms.iter().any(|(branch, arm)| !inside(branch, *arm)
            && label_of(branch, *arm).is_none()
            && body.model.branch_rows.get(branch).is_some_and(|(fork, _)| *fork == Some(transfer.row)));
        // (vfix1, NC1: on an or-pattern's arm, a statement of one
        // alternative is said on that alternative's path, "On the
        // (true, x, y) path"; the arm's label names them all. intR12: that
        // label is kept even where bkfix2 5 drops the arm's, since it says
        // which alternative ran, which the arm's rows don't.)
        // (A statement of the whole pattern, `n` of `(n, (Some(x), _) |
        // (_, Some(x)))`, runs whichever alternative matches: the arm's.)
        let alternative = |branch: &BranchId, arm: usize| body.alternative_labels.get(&(branch.clone(), arm)).and_then(|a| a.get(&transfer.at)).cloned();
        // (txfix3 item 4: but not an arm of a loop test whose path leaves
        // the loop, `if n == 6 { …; break j; }`: its code runs only on the
        // pass that ends the loop, which the column's line doesn't show
        // where the place isn't divided there; its label stays.)
        let stated = |branch: &BranchId, arm: usize| exit.is_some() || unlabeled || !inside(branch, arm) || body.model.loop_exit_arms.contains(&(branch.clone(), arm));
        // (sp3 D2: a path that is stated at all is stated whole: an earlier
        // `if` skipped, `if x > 2 { …; break; }`, and the arm whose rows
        // enclose the transfer, `if x > 1 { let m = x; … }`: "If `x > 2` is
        // false" alone says the copy runs whenever that test fails.)
        let whole = arms.iter().any(|(branch, arm)| alternative(branch, *arm).is_some()
            || stated(branch, *arm) && label_of(branch, *arm).is_some());
        let labels: Vec<_> = arms.iter()
            .filter_map(|(branch, arm)| alternative(branch, *arm).or_else(||
                (whole || stated(branch, *arm))
                    .then(|| label_of(branch, *arm)).flatten()))
            .collect();
        if !labels.is_empty() {
            let joined = labels.join(" / ");
            if let Some(cond) = exit {
                let on = crate::svg_generator::hover_messages::on_arm_path(&joined, styled_name_html);
                let text = format!("{on}, {}", lower_first(cond));
                meta.qualifiers.push(PathQualifier::phrase(text.clone(), text, true));
            } else if let Some(words) = part_words {
                let on = crate::svg_generator::hover_messages::on_arm_path(&joined, styled_name_html);
                let part = with_code_spans(&format!("if {words}"));
                let text_q = format!("{on}, {part}");
                let plain_q = format!("{}, if {}", crate::svg_generator::hover_messages::on_arm_path(&joined, |s| s.to_owned()), words.replace('`', ""));
                meta.qualifiers.push(PathQualifier::phrase(text_q, plain_q, false));
            } else if prepared_copy {
                let on = crate::svg_generator::hover_messages::on_arm_path(&joined, styled_name_html);
                meta.qualifiers.push(PathQualifier::phrase(on.clone(), on, true));
            } else {
                meta.qualifiers.push(PathQualifier::from_arm_label(&joined, styled_name_html));
            }
            if labels.last().is_some_and(|l| l == crate::svg_generator::data::LET_ELSE_MATCH_ARM)
                && alternative_move_at(body, transfer.at)
            {
                let text = format!("{base_text}, depending on which alternative of the pattern matches");
                if let Some(first) = meta.clauses.first_mut() { first.text.clone_from(&text); }
                return (text, meta);
            }
            return (base_text, meta);
        }
        if let Some(cond) = exit {
            meta.qualifiers.push(PathQualifier::phrase(cond, cond, false));
            return (base_text, meta);
        }
        if let Some(words) = part_words {
            meta.qualifiers.push(cond_part_qual(words));
            return (base_text, meta);
        }
        // (Nor "Depending on the path" there: the row is the arm's own,
        // every arm of its leg encloses it.)
        let own_arm = !arms.is_empty() && arms.iter().all(|(branch, arm)| inside(branch, *arm));
        if hedge && !own_arm { meta.depending_on_path = true; }
    } else if let Some(words) = part_words {
        meta.qualifiers.push(cond_part_qual(words));
    } else if hedge {
        meta.depending_on_path = true;
    }
    // (txfix20: one alternative's transport of an or-pattern with no path
    // label of its own, `let ((Some(x), _) | (_, Some(x))) = t else { … }`:
    // it runs only where that alternative matches, as the source's own
    // line says (`with_move_condition`).)
    if meta.qualifiers.is_empty() && !meta.depending_on_path && !transfer.alternative {
        // The operand can be ready before a later ? short-circuits
        // construction of the aggregate. Test the destination as well.
        if transfer.how == "argument" && body.try_calls.contains(&transfer.at) {
            if let Some(tests) = body.try_success.get(&transfer.at) {
                meta.qualifiers.push(try_condition(tests));
            }
        } else if let Some(tests) = aggregate_successes(body, transfer) {
            meta.qualifiers.push(try_condition(tests));
            // Reading an operand and returning it in a nested field
            // can describe the same move twice. Use identical wording
            // for the two obligations so the mark can retain both tags
            // on one statement. The component is at the final store,
            // not at the intermediate extraction by Try::branch.
            let also_moves = transfer.how == "return" && transfer.returned
                && transfer.producer.is_some()
                && body.model.transfers.iter().any(|t| t.how == "move" && t.returned
                    && !t.staged && !t.alternative && !t.reference
                    && t.producer == transfer.producer && t.proof.final_at == transfer.proof.final_at
                    && t.proof.destination_component == transfer.proof.destination_component
                    && t.source == transfer.source && t.destination == transfer.destination);
            let short = if also_moves {
                successful_operand(&format!("Move from {source} to {destination}"))
            } else {
                successful_operand(&base_text)
            };
            if let Some(first) = meta.clauses.first_mut() { first.text.clone_from(&short); }
            return (short, meta);
        }
    }
    if meta.qualifiers.is_empty() && !meta.depending_on_path && alternative_move_at(body, transfer.at) {
        let text = format!("{base_text}, depending on which alternative of the pattern matches");
        if let Some(first) = meta.clauses.first_mut() { first.text.clone_from(&text); }
        return (text, meta);
    }
    (base_text, meta)
}

/// D36: `x = y;` of a shared reference, which MIR reborrows (`&*y`) at a
/// coercion site: "Copy from y to x; x refers to a, like y". The referent
/// is named where y's and x's contents agree on the row (every leg), else
/// "the same data as y".
fn copied_reference_text(body: &SingleBody, y: &str, y_local: rustc_middle::mir::Local, x: &str, x_local: rustc_middle::mir::Local, row: usize) -> String {
    let contents = |local| -> Option<BTreeSet<String>> {
        let place = body.model.place_at(&PlaceId::local(local))?;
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
    match (contents(y_local), contents(x_local)) {
        (Some(a), Some(b)) if a == b => {
            let refers = if a.len() == 1 { "refers to" } else { "can refer to" };
            format!("Copy from {ys} to {xs}; {xs} {refers} {}, like {ys}", a.into_iter().collect::<Vec<_>>().join(" or "))
        }
        _ => format!("Copy from {ys} to {xs}; {xs} refers to the same data as {ys}"),
    }
}

fn path_qualifier(body: &SingleBody, leg: &Leg) -> Option<PathQualifier> {
    let arms = leg_arms(leg);
    let labels: Vec<_> = arms.iter().enumerate()
        .filter(|(i, (branch, _))| !arms[i + 1..].iter().any(|(b, _)| b == branch))
        .filter_map(|(_, (branch, arm))| body.path_labels.get(branch)?.get(*arm).cloned()).collect();
    if labels.is_empty() { None }
    else { Some(PathQualifier::from_arm_label(&labels.join(" / "), styled_name_html)) }
}

fn leg_path_labels(body: &SingleBody, leg: &Leg) -> Vec<String> {
    // (A guarded arm's attempt reached through a sibling's failed test,
    // `k.0/k.1`, is on the later arm's path only: the earlier arm's code
    // never runs there.)
    let arms = leg_arms(leg);
    arms.iter().enumerate()
        .filter(|(i, (branch, _))| !arms[i + 1..].iter().any(|(b, _)| b == branch))
        .filter_map(|(_, (branch, arm))| body.path_labels.get(branch)?.get(*arm).cloned()).collect()
}

fn path_phrase(body: &SingleBody, leg: &Leg) -> String {
    let labels = leg_path_labels(body, leg);
    if labels.is_empty() { "this control-flow path".to_owned() }
    else { crate::svg_generator::hover_messages::the_arm_path(&labels.join(" / "), styled_name_html) }
}

/// txfix17: `leg`'s path as a sentence's lead-in, "On the If let path, if
/// `n == 0` is false" (the prefix form every path statement uses).
fn path_lead(body: &SingleBody, leg: &Leg) -> String {
    let labels = leg_path_labels(body, leg);
    if labels.is_empty() { "On this control-flow path".to_owned() }
    else { crate::svg_generator::hover_messages::on_arm_path(&labels.join(" / "), styled_name_html) }
}

fn on_path(body: &SingleBody, leg: &Leg, text: String) -> String {
    format!("On {}: {text}", path_phrase(body, leg))
}

/// Walk implicit reborrows (`_t2 = &mut (*_t1); _t1 = &mut x`) from a call
/// argument so every MIR borrow statement in the chain matches the model's
/// `ArrowRecord::at` / `LoanInfo::issue`.
fn operand_borrows<'tcx>(
    body: &rustc_middle::mir::Body<'tcx>,
    mut loc: Location,
    mut place: rustc_middle::mir::Place<'tcx>,
) -> Vec<Location> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    while let Some((borrow_at, borrowed)) = crate::facts::call_wording::operand_borrow(body, loc, place) {
        if !seen.insert(borrow_at) { break; }
        out.push(borrow_at);
        if borrowed.projection.first() == Some(&rustc_middle::mir::ProjectionElem::Deref)
            && !body.local_decls[borrowed.local].is_user_variable()
        {
            loc = borrow_at;
            place = rustc_middle::mir::Place::from(borrowed.local);
        } else {
            break;
        }
    }
    out
}

fn mem_arg_effects<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts,
    model: &crate::facts::draw_model::BodyModel,
) -> BTreeMap<CallArgKey, (crate::facts::call_wording::ReferenceArgument, Option<String>)> {
    use crate::facts::call_wording::{self, ReferenceArgument};
    use crate::facts::value_flow::ReturnPart;
    use rustc_middle::mir::TerminatorKind;
    let mut out = BTreeMap::new();
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
        let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind else { continue };
        let Some((def, _)) = func.const_fn_def() else { continue };
        let Some(effect) = call_wording::mem_operation(tcx, def) else { continue };
        let call_at = body.terminator_loc(bb);
        let dest_name = if matches!(effect, ReferenceArgument::Replace | ReferenceArgument::Take) {
            call_wording::binding_place(body, &facts.bindings, *destination).or_else(|| {
                let (local, path) = facts.value_flow.direct_result_binding(call_at)?;
                let mut name = facts.bindings.locals.get(&local)?.clone();
                for part in path {
                    use std::fmt::Write;
                    match part {
                        ReturnPart::Array(i) => write!(name, "[{i}]").ok()?,
                        ReturnPart::Tuple(i) => write!(name, ".{i}").ok()?,
                        ReturnPart::Field(_, _, field) => write!(name, ".{field}").ok()?,
                        ReturnPart::Variant(..) => break,
                    }
                }
                Some(name)
            })
        } else {
            None
        };
        // The operation returns the old value to an initializer if its
        // receiving binding does not yet exist at the call's completion.
        let dest_name = dest_name.map(|name| {
            let target = facts.value_flow.direct_result_binding(call_at).map_or(destination.local, |(l, _)| l);
            let dest = styled_name_html(&name);
            if model.pending_binding(&PlaceId::local(target), tcx.end_row_of(data.terminator().source_info.span.source_callsite()).0) {
                format!("the value being prepared for {dest}")
            } else { dest }
        });
        for (index, arg) in args.iter().enumerate() {
            if !(index == 0 || effect == ReferenceArgument::Swap && index == 1) { continue; }
            out.insert(CallArgKey::Operand(call_at, index), (effect, dest_name.clone()));
            let Some(arg_place) = arg.node.place() else { continue };
            for borrow_at in operand_borrows(body, call_at, arg_place) {
                out.insert(CallArgKey::Borrow(call_at, borrow_at), (effect, dest_name.clone()));
            }
        }
    }
    out
}

fn mir_call_store_notes<'tcx>(
    body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts,
) -> BTreeMap<CallArgKey, (String, String, Option<String>)> {
    use rustc_middle::mir::{TerminatorKind, RETURN_PLACE};
    let mut out = BTreeMap::new();
    for call in &facts.call_relationships.calls {
        let Some(holders) = &call.holders else { continue };
        let TerminatorKind::Call { args, .. } = &body[call.location.block].terminator().kind else { continue };
        for (argument, arg) in args.iter().enumerate() {
            let mut stores = holders.stores.iter().filter(|s|
                s.argument == argument && s.replaces && s.through_source && s.reference_value);
            let Some(store) = stores.next().filter(|_| stores.next().is_none()) else { continue };
            if store.source.name.is_empty() || store.destination.name.is_empty() { continue; }
            let lender = store.effective_loan.and_then(|id| facts.loans.iter().find(|loan| loan.loan == id))
                .filter(|loan| loan.through.is_none()
                    && facts.columns.iter().any(|c| c.local == loan.lender_local.unwrap_or(RETURN_PLACE) && c.name == loan.lender))
                .map(|loan| loan.lender.clone());
            let note = (store.source.name.clone(), store.destination.name.clone(), lender);
            out.insert(CallArgKey::Operand(call.location, argument), note.clone());
            let Some(arg_place) = arg.node.place() else { continue };
            for borrow_at in operand_borrows(body, call.location, arg_place) {
                out.insert(CallArgKey::Borrow(call.location, borrow_at), note.clone());
            }
        }
    }
    out
}

fn mir_take_calls<'tcx>(
    body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts,
) -> BTreeSet<CallArgKey> {
    use rustc_middle::mir::TerminatorKind;
    let mut out = BTreeSet::new();
    if facts.take_calls.is_empty() { return out; }
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        let TerminatorKind::Call { args, .. } = &data.terminator().kind else { continue };
        let call_loc = body.terminator_loc(bb);
        if !facts.take_calls.contains(&body.source_info(call_loc).span.with_parent(None)) { continue; }
        for (i, arg) in args.iter().enumerate() {
            out.insert(CallArgKey::Operand(call_loc, i));
            if let Some(arg_place) = arg.node.place() {
                for borrow_at in operand_borrows(body, call_loc, arg_place) {
                    out.insert(CallArgKey::Borrow(call_loc, borrow_at));
                }
            }
        }
    }
    out
}

/// bkfix3: for each call, what it can do to the contents of a value with
/// interior mutability it is passed by shared reference
/// (`semantics::interior_access`), keyed by its operands and the borrows
/// that make them, followed back through `Deref` calls (`value.borrow_mut()`
/// with `value: Rc<RefCell<T>>` borrows `value` for `Rc`'s `deref`): such a
/// borrow is the final call's. Where keys meet, the strongest access wins
/// (`InteriorAccess`'s order).
fn mir_interior_calls<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
) -> BTreeMap<CallArgKey, crate::svg_generator::data::InteriorAccess> {
    use rustc_middle::mir::{Local, Location, Rvalue, StatementKind, TerminatorKind};
    let mut deref_sources: BTreeMap<Local, (Location, Option<rustc_middle::mir::Place<'tcx>>)> = BTreeMap::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind else { continue };
        let Some((callee_id, _)) = func.const_fn_def() else { continue };
        if tcx.trait_of_assoc(callee_id).is_some_and(|tr| tcx.lang_items().deref_trait() == Some(tr) || tcx.is_diagnostic_item(rustc_span::sym::Deref, tr))
        {
            if let Some(dest) = destination.as_local() {
                deref_sources.insert(dest, (body.terminator_loc(bb), args.first().and_then(|a| a.node.place())));
            }
        }
    }
    let env = body.typing_env(tcx);
    let mut out: BTreeMap<CallArgKey, crate::svg_generator::data::InteriorAccess> = BTreeMap::new();
    let mut put = |key: CallArgKey, access| {
        let e = out.entry(key).or_insert(access);
        *e = (*e).max(access);
    };
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        let TerminatorKind::Call { func, args, .. } = &data.terminator().kind else { continue };
        let Some((callee_id, generics)) = func.const_fn_def() else { continue };
        let access = crate::facts::semantics::interior_access(tcx, env, callee_id, generics);
        let call_loc = body.terminator_loc(bb);
        for (index, arg) in args.iter().enumerate() {
            put(CallArgKey::Operand(call_loc, index), access);
            let mut work: Vec<(Location, rustc_middle::mir::Place<'tcx>)> = arg.node.place().map(|p| (call_loc, p)).into_iter().collect();
            let mut seen: BTreeSet<Local> = BTreeSet::new();
            while let Some((cur_loc, arg_place)) = work.pop() {
                for borrow_at in operand_borrows(body, cur_loc, arg_place) {
                    put(CallArgKey::Borrow(cur_loc, borrow_at), access);
                    put(CallArgKey::Borrow(call_loc, borrow_at), access);
                    if let Some(StatementKind::Assign(a)) = body[borrow_at.block].statements.get(borrow_at.statement_index).map(|s| &s.kind) {
                        if let Rvalue::Ref(_, _, borrowed) = &a.1 {
                            if seen.insert(borrowed.local) {
                                if let Some(&(deref_loc, Some(next_place))) = deref_sources.get(&borrowed.local) {
                                    put(CallArgKey::Operand(deref_loc, 0), access);
                                    work.push((deref_loc, next_place));
                                }
                            }
                        }
                    }
                }
                if seen.insert(arg_place.local) {
                    if let Some(&(deref_loc, Some(next_place))) = deref_sources.get(&arg_place.local) {
                        put(CallArgKey::Operand(deref_loc, 0), access);
                        work.push((deref_loc, next_place));
                    }
                }
            }
        }
    }
    out
}

fn mir_interior_mut_pointee_locals<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
) -> BTreeSet<rustc_middle::mir::Local> {
    let env = body.typing_env(tcx);
    body.local_decls.iter_enumerated().filter_map(|(local, decl)| {
        let referent = decl.ty.is_ref().then(|| decl.ty.builtin_deref(true)).flatten()?;
        (crate::ty_notes::ty_has_interior_mut(tcx, env, referent) == crate::svg_generator::data::InteriorMut::Yes)
            .then_some(local)
    }).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum MadeFnKey {
    InlineClosure(Location),
    Macro(rustc_hir::def_id::DefId),
    Callee(rustc_hir::def_id::DefId, bool),
    ClosureCallee(rustc_hir::def_id::DefId),
    Site(rustc_hir::def_id::DefIndex, Location),
}

fn endpoint_shown(model: &crate::facts::draw_model::BodyModel, ep: &Endpoint) -> Option<String> {
    match ep {
        Endpoint::Place(_) => model.endpoint_column_deref(ep)
            .and_then(|p| model.place_wording(&p).map(str::to_owned)),
        Endpoint::Static(def) => model.static_words.get(def).cloned(),
        Endpoint::Call(_) | Endpoint::CallSite(_) => model.call_info(ep).map(|c| c.name.clone()),
        Endpoint::ClosureCall(_) => model.call_info(ep).map(|c| format!("closure {}", c.name)),
        _ => None,
    }
}

fn endpoint_callee<'a>(model: &'a crate::facts::draw_model::BodyModel, ep: &Endpoint) -> Option<&'a str> {
    model.call_info(ep).map(|c| c.name.as_str())
}

fn endpoint_is_macro(model: &crate::facts::draw_model::BodyModel, ep: &Endpoint) -> bool {
    model.call_info(ep).is_some_and(|c| c.is_macro)
}

fn protocol_of_endpoint(body: &SingleBody, ep: &Endpoint) -> Option<Protocol> {
    if ep.is_closure_call() { return None; }
    body.model.call_info(ep).and_then(|c| Protocol::from_tag(c.protocol))
}

/// The model's arrows as `GivenArrow`s, for the default's arrow pass
/// (`render_given_arrows`): column to column a move, copy, borrow or
/// borrow end; to or from a call, the call's function (the walk's own
/// `Function` place for it); to the caller, `Caller`. Each gets an id
/// no walk event has. Rows are display rows.
fn model_arrow_events(
    bodies: &[SingleBody], vd: &VisualizationData, body_cols: &BodyColumns<'_>,
    y_of: &dyn Fn(usize) -> Option<(usize, i64)>,
    col_dots: &BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn, i64), Vec<(i64, i64)>>,
    site_dots: &SiteDots,
    doers: &Doers,
    contract: &mut contract::ContractState,
) -> ModelArrows {
    arrows::model_arrow_events(bodies, vd, body_cols, y_of, col_dots, site_dots, doers, contract)
}

/// Book c10_06 (walkthrough item 4): `if x.len() > y.len() { x } else { y }`
/// on one line returns x on the If path and y on the Else path, both on that
/// row. Drawn at the row's centre, the two arrows to the caller read as two
/// values returned together. Each arm's arrow goes on its own sub-row: the
/// If arm's on the row's line, the Else arm's one lane below (the track a
/// second arrow of a bundle takes), within the row's height. Only an
/// `if`/`else` that forks on the row, whose two arms are both on that row
/// and both return (by `return_paths`' legs, the MIR paths). Where such
/// conditionals nest on the row (`if a { x } else if b { y } else { z }`),
/// the one whose arms hold the most of these returns, the outer, decides:
/// y and z are both its Else arm's. Returns each such arrow's track, by id.
fn one_line_arm_returns(body: &SingleBody, return_arms: &[(usize, usize, Leg)]) -> BTreeMap<usize, i64> {
    let mut by_branch: BTreeMap<(usize, &BranchId), BTreeMap<usize, BTreeSet<usize>>> = BTreeMap::new();
    for (id, row, leg) in return_arms {
        for (branch, arm) in &leg.0 {
            by_branch.entry((*row, branch)).or_default().entry(*arm).or_default().insert(*id);
        }
    }
    // (Each arrow's track from the qualifying conditional with the most
    // returns, and that count.)
    let mut tracks: BTreeMap<usize, (usize, i64)> = BTreeMap::new();
    for ((row, branch), arms) in by_branch {
        let Some(labels) = body.arm_labels.get(branch).filter(|l| l.len() == 2 && l[1] == "Else") else { continue };
        let forks_here = body.model.branch_rows.get(branch).is_some_and(|(fork, _)| *fork == Some(row));
        let one_line = (0..2).all(|arm| body.model.arm_rows.get(&(branch.clone(), arm)) == Some(&(row, row)));
        if !forks_here || !one_line || arms.len() != 2 {
            continue;
        }
        let size: usize = arms.values().map(BTreeSet::len).sum();
        for (arm, ids) in arms {
            let track = i64::from(labels.get(arm).is_some_and(|l| l == "Else"));
            for id in ids {
                if tracks.get(&id).is_none_or(|&(best, _)| size > best) {
                    tracks.insert(id, (size, track));
                }
            }
        }
    }
    tracks.into_iter().map(|(id, (_, track))| (id, track)).collect()
}

/// RV3_CONTRACT: the transfer and drop censuses of each body, once every
/// statement has its home (D46): a receipt, a drop or a call's result
/// stated away from its own mark is checked where it went.
fn run_censuses(contract: &mut contract::ContractState, bodies: &[SingleBody], vd: &VisualizationData, census: &[(rustc_hir::def_id::DefIndex, BTreeSet<Arrow>, BTreeMap<Arrow, &'static str>)]) {
    // (Source rows as the code panel numbers them, as marks are.)
    let panel = |line: usize| vd.svg_rows().panel_line_of(ModelRow(line)).map(|line| line.0);
    let columns = BodyColumns::from_registration(vd);
    for (index, drawn, skipped) in census {
        let Some(body) = bodies.iter().find(|b| b.function.body.index == *index) else { continue };
        // (fx9: a variable with a model place and no column, which is what
        // `// rustviz: skip` leaves: its transfers have no mark to state them.)
        let undrawn = |id: &PlaceId| body.model.place_at(id).is_some_and(|p| !p.locals.iter().any(|l| body.try_payloads.contains_key(l)))
            && columns.column_for_place(body.function.body, id).is_none();
        contract.stores(body, &panel);
        contract.transfers(body, &vd.state_table, drawn, skipped, &panel, &undrawn);
        contract.body_census(body, &vd.state_table, &panel);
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
    let block = rec.at?.block;
    let written = body.model.written_calls.iter().find(|(at, _)| at.block == block).map(|(_, w)| w)?;
    let method = written.strip_prefix(from)?.strip_prefix('.')?;
    (method == endpoint_callee(&body.model, to)?.rsplit("::").next()? && method.chars().all(|c| c.is_alphanumeric() || c == '_'))
        .then(|| format!("{written}()"))
}

/// One drawn arrow can coalesce alternatives (`A(x) | B(x)`) or several
/// transfers. Name the payload only when all occurrences agree; otherwise
/// keep the true generic partial-transfer clause.
fn payload_source_phrase(body: &SingleBody, arrow: &Arrow) -> Option<PlacePhrase> {
    let labels: BTreeSet<PlacePhrase> = body.model.arrow_records.iter().filter(|r| &r.arrow == arrow)
        .map(|r| r.payload_label.clone()).collect::<Option<_>>()?;
    (labels.len() == 1).then(|| labels.into_iter().next()).flatten()
}

/// D13 presentation of protocol tags established at MIR call occurrences.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
/// (`Pattern`, CR16: the comparison MIR makes for a string literal pattern,
/// `"a" => …`, MIR's `CallSource::MatchCmp`; the student wrote no call.)
enum Protocol { ForLoop, Call, Try, Index, Deref, Pattern }

/// The places of a facts' holder union (`a|b|c`) that hold one of `loans`.
/// A place the facts record as holding another loan, and none of these, holds
/// something else: an older reference to the same lender, `item` when
/// `again.0 = &n` runs (the union names it because its lifetime is the
/// same), or a reference to another named holder, `again` for `&mut maker`.
/// A place they record nothing for stays, and so does the owner a listed
/// holder points into, `refs` for `*e2 = &a1`: say less only where the facts
/// say so.
pub(super) fn current_holder_places(table: &StateTable, function: FunctionStart, all: &[PlaceId], loans: &BTreeSet<usize>) -> Vec<PlaceId> {
    let selected: Vec<_> = loans.iter().filter_map(|&l| table.loan(function, l)).collect();
    let current: BTreeSet<&PlaceId> = selected.iter().flat_map(|i| i.direct_holders.iter().chain(&i.via_call)).collect();
    let candidates: BTreeSet<&PlaceId> = selected.iter().flat_map(|i| &i.holders).collect();
    let lenders: BTreeSet<&PlaceId> = selected.iter().flat_map(|i| i.lender_place.iter()).collect();
    let older: BTreeSet<&PlaceId> = table.loans(function)
        .filter(|(id, i)| !loans.contains(id) && i.lender_place.as_ref().is_some_and(|p| lenders.contains(p) || candidates.contains(p)))
        .flat_map(|(_, i)| i.direct_holders.iter().chain(&i.via_call))
        .filter(|h| !current.contains(h) && !table.loans(function).any(|(_, i)| i.lender_place.as_ref() == Some(*h)
            && i.direct_holders.iter().chain(&i.via_call).any(|p| candidates.contains(p))))
        .collect();
    let kept: Vec<PlaceId> = all.iter().filter(|p| !older.contains(p) || current.contains(p)).cloned().collect();
    if kept.is_empty() { all.to_vec() } else { kept }
}

pub(super) fn current_holders(_body: &SingleBody, table: &StateTable, function: FunctionStart, holder: &str, loans: &BTreeSet<usize>) -> Vec<String> {
    let all: Vec<&str> = holder.split('|').collect();
    let selected: Vec<_> = loans.iter().filter_map(|&l| table.loan(function, l)).collect();
    let current: BTreeSet<_> = selected.iter().flat_map(|i| i.direct_holders.iter().chain(&i.via_call)).collect();
    let candidates: BTreeSet<_> = selected.iter().flat_map(|i| &i.holders).collect();
    let lenders: BTreeSet<_> = selected.iter().flat_map(|i| i.lender_place.iter()).collect();
    let older: BTreeSet<_> = table.loans(function)
        .filter(|(id, i)| !loans.contains(id) && i.lender_place.as_ref().is_some_and(|p| lenders.contains(p) || candidates.contains(p)))
        .flat_map(|(_, i)| i.direct_holders.iter().chain(&i.via_call))
        .filter(|h| !current.contains(h) && !table.loans(function).any(|(_, i)| i.lender_place.as_ref() == Some(*h)
            && i.direct_holders.iter().chain(&i.via_call).any(|p| candidates.contains(p))))
        .collect();
    // Identity has already decided which places are older. Match the display
    // tokens only when emitting the list, retaining any spelling also used by
    // a current holder (distinct locals may deliberately have the same label).
    let words = |places: &BTreeSet<&PlaceId>| -> BTreeSet<String> {
        places.iter().filter_map(|p| table.loans(function).find_map(|(_, i)| i.place_wording(p))).map(str::to_owned).collect()
    };
    let current_words = words(&current);
    let older_words = words(&older);
    let kept: Vec<&str> = all.iter().copied().filter(|h| !older_words.contains(*h) || current_words.contains(*h)).collect();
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

impl Protocol {
    /// D13: the model's tag (`ArrowRecord::protocol`, `from_protocol`).
    fn from_tag(tag: Option<&str>) -> Option<Protocol> {
        match tag? {
            "for-loop" => Some(Protocol::ForLoop),
            "try" => Some(Protocol::Try),
            "closure-call" => Some(Protocol::Call),
            "deref" => Some(Protocol::Deref),
            "index" => Some(Protocol::Index),
            "pattern" => Some(Protocol::Pattern),
            _ => None,
        }
    }
}

/// CR48: the call occurrences (MIR locations, `bb3[4]`) that a callee's
/// name, `deref` or `deref()`, stands for among `records` on `line`, each
/// with its D13 protocol (the model's tag, from the call's lang item and
/// `CallSource`). A record's `call` is the call at its `consumer` (else at
/// its own location), tagged `protocol`; its `from_call` the call at
/// `producer_at`, tagged `from_protocol`. Two calls of one name on a row,
/// the student's `w.deref()` beside `s.trim()`'s implicit `Deref::deref`,
/// are two occurrences.
fn named_calls<'a>(records: impl IntoIterator<Item = &'a crate::facts::draw_model::ArrowRecord>, line: usize, callee: &str)
    -> BTreeMap<&'a Location, Option<Protocol>> {
    let callee = callee.trim_end_matches("()");
    let last = callee.rsplit("::").next().unwrap_or(callee);
    let named = |c: &Option<String>| c.as_deref().is_some_and(|c| c.trim_end_matches("()").rsplit("::").next() == Some(last));
    let mut calls: BTreeMap<&Location, Option<Protocol>> = BTreeMap::new();
    for r in records {
        if arrow_row(&r.arrow) == line && named(&r.call) {
            if let Some(at) = r.consumer.as_ref().or(r.at.as_ref()) {
                let tag = calls.entry(at).or_default();
                *tag = tag.or(Protocol::from_tag(r.protocol));
            }
        }
        if (arrow_row(&r.arrow) == line || r.call_result.as_ref().is_some_and(|o| o.row == line)) && named(&r.from_call) {
            if let Some(at) = r.producer_at() {
                let tag = calls.entry(at).or_default();
                *tag = tag.or(Protocol::from_tag(r.from_protocol));
            }
        }
    }
    calls
}

/// CR48: the one protocol `calls` agree on; `None` when they don't
/// (none, or two occurrences of one name that are different constructs).
fn agreed(calls: &BTreeMap<&Location, Option<Protocol>>) -> Option<Option<Protocol>> {
    let mut tags = calls.values().copied();
    let first = tags.next()?;
    tags.all(|t| t == first).then_some(first)
}

/// D13: the protocol of the call `callee` names on `line`, where every call
/// of that name on the row is the same construct (`named_calls`). CR48: a
/// row with two that differ, `w.deref()` beside an implicit `deref`, can't
/// say which one is meant: a caller with the transfer in hand asks
/// `protocol_in` with its records.
fn protocol(body: &SingleBody, line: usize, callee: &str) -> Option<Protocol> {
    let calls = named_calls(&body.model.arrow_records, line, callee);
    agreed(&calls).unwrap_or_else(|| calls.values().copied().find(Option::is_some).flatten())
}

/// CR48: the protocol of the call `callee` names in `records` (one
/// transfer's, one loan's): by the occurrences those records reach. Records
/// that name no occurrence of it (a borrow statement before its call,
/// `_8 = &v`) leave it to the row (`protocol`).
fn protocol_in<'a>(body: &SingleBody, records: impl IntoIterator<Item = &'a crate::facts::draw_model::ArrowRecord>, line: usize, callee: &str) -> Option<Protocol> {
    let calls = named_calls(records, line, callee);
    match agreed(&calls) {
        Some(tag) => tag,
        None => protocol(body, line, callee),
    }
}

/// `(branch key, arm index)` of each component of a leg label.
fn leg_arms(leg: &Leg) -> Vec<(BranchId, usize)> { leg.0.clone() }

/// Whether `place` can have been given a value on the path `leg`: no Init
/// of it is on another arm of a branch `leg` takes (`x` of `if let Some(x)
/// = v.first()` is never bound on the `else` path).
pub(super) fn bound_place_on_path(body: &SingleBody, slot: &PlaceId, leg: &Leg) -> bool {
    let arms = leg_arms(leg);
    // (txfix2: the column can draw other same-name bindings, #696's
    // reused `a`: only the inits of this binding's local count.)
    let other_local = |b: &ModelBoundary| !b.occurrences.is_empty() && b.occurrences.iter()
        .all(|o| matches!(&o.id.slot, crate::facts::effects::EffectSlot::Place(p) if p.local != slot.local));
    let inits: Vec<_> = body.model.place_model(slot).into_iter().flat_map(|p| &p.boundaries)
        .filter(|b| b.effects.contains(&Fx::Init) && !other_local(b)).collect();
    inits.is_empty() || inits.iter().any(|b| !leg_arms(&b.leg).iter().any(|(branch, arm)| arms.iter().any(|(br, a)| br == branch && a != arm)))
}

/// The borrowed place, preserving typed projections even when several
/// different places share one drawn column.
fn stored_lender_words(info: &crate::facts::schema::LoanInfo) -> String {
    use crate::svg_generator::hover_messages as hm;
    if let Some(place) = info.projected.as_ref().or(info.payload.as_ref()) {
        return hm::projected_place_html(place);
    }
    let name = styled_name_html(&info.lender);
    if info.borrowed_type.is_some_and(|t| t.reference.is_some()) {
        if info.borrow_target == Some(crate::facts::semantics::BorrowTarget::Projected) {
            format!("the reference-valued field {name}")
        } else { format!("the binding {name}") }
    } else { name }
}

/// A receiver's type can retain a loan even when its iterator supplies no
/// elements. State that restriction without claiming it contains a reference.
fn projected_store_title_clauses(body: &SingleBody, table: &StateTable,
    rec: &crate::facts::draw_model::ArrowRecord, holder_places: &[PlaceId], holder: &str) -> Option<(String, Vec<Clause>)> {
    let via = rec.stored_by.as_ref()?;
    let info = table.loan(body.function, rec.loan?)?;
    if rec.stored_shared.is_some() || rec.stored_keeps.is_some()
        || info.projected.is_none() && info.payload.is_none()
            && info.borrow_target != Some(crate::facts::semantics::BorrowTarget::Projected) { return None; }
    let place = stored_lender_words(info);
    let h = styled_name_html(holder);
    let kind = if info.kind == FactBorrowKind::Mut { "mutable" } else { "shared" };
    let value_type = table.place_value_type(body.function, holder_places);
    let via_html = styled_name_html(via);
    if value_type.is_some_and(|t| t.resource) {
        let s1 = format!("After {via_html}, {h} holds a resource that can contain references ({h} isn't a reference itself).");
        let s2 = format!("The borrow checker keeps the {kind} borrow of {place} live while {h} is in use");
        Some((format!("{s1} {s2}"), vec![Clause::new(s1), Clause::new(s2)]))
    } else {
        let s = format!("After {via_html}, the borrow checker keeps the {kind} borrow of {place} live while {h} is in use");
        Some((s, Vec::new()))
    }
}

fn projected_store_title(body: &SingleBody, table: &StateTable,
    rec: &crate::facts::draw_model::ArrowRecord, holder_places: &[PlaceId], holder: &str) -> Option<String> {
    projected_store_title_clauses(body, table, rec, holder_places, holder).map(|(s, _)| s)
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
        let Arrow::Borrow { holder, .. } = &r.arrow else { continue };
        let written = r.at.as_ref().and_then(|at| body.operator_borrows_at.get(&(at.clone(), holder.clone())))
            .and_then(|(method, expression)| expression.as_ref().map(|e| match method.as_str() {
                "index" | "index_mut" => format!("the indexing `{e}`"),
                "deref" | "deref_mut" => format!("the dereference `{e}`"),
                _ => crate::svg_generator::hover_messages::operator_borrower(method, Some(&format!("`{e}`"))),
            }));
        // (CR48: the call by the occurrences this loan's records reach.)
        let construct = written.or_else(|| match protocol_of_endpoint(body, holder) {
            Some(Protocol::Index) => Some("the indexing".to_owned()),
            Some(Protocol::Deref) => Some("the implicit dereference".to_owned()),
            Some(Protocol::Try) => Some("the `?` operator".to_owned()),
            Some(Protocol::ForLoop) => Some("the `for` loop".to_owned()),
            Some(Protocol::Pattern) => Some("the pattern comparison".to_owned()),
            Some(Protocol::Call) | None => None,
        });
        match construct {
            Some(c) => { words.insert(c); }
            // (A call the student wrote took it, `v.first()` through its
            // implicit `deref`: that call names it.)
            None if holder.is_call() => return None,
            None => {}
        }
    }
    // (The indexing's own words over its bare construct.)
    if words.len() > 1 { words.retain(|w| w.contains('`')); }
    (words.len() == 1).then(|| words.into_iter().next()).flatten()
}

pub(super) fn loan_call(body: &SingleBody, loan: usize) -> Option<String> {
    let calls: BTreeSet<String> = body.model.arrow_records.iter().filter(|r| r.loan == Some(loan)).filter_map(|r| match &r.arrow {
        Arrow::Borrow { holder, .. } if holder.is_call()
            && matches!(protocol_of_endpoint(body, holder), None | Some(Protocol::Index)) => endpoint_shown(&body.model, holder),
        _ => None,
    }).collect();
    (calls.len() == 1).then(|| calls.into_iter().next()).flatten()
}

/// Adapt the old sentence-template arguments from the MIR type. This
/// copy is local to the single renderer; it never changes registrations,
/// the default renderer, or the fact that generic drop glue may run.
fn typed_rap(rap: &ResourceAccessPoint, table: &StateTable, body: &SingleBody, place: Option<&crate::facts::draw_model::PlaceModel>) -> ResourceAccessPoint {
    let places = place.map(|p| body.model.sites.places[p.place_ix.0 as usize].typed.as_slice()).unwrap_or(&[]);
    // (A compiler temporary's place has its own type: no column of the facts names it.)
    let ty = table.place_value_type(body.function, places)
        .or_else(|| place.and_then(|p| body.model.sites.places[p.place_ix.0 as usize].synthetic.as_ref().and_then(|id| body.model.synthetic_types.get(id).copied())));
    let copy = ty.is_some_and(|t| t.copy);
    // A conditional payload needs drop glue even when the current
    // variant carries no resource. Keep that distinct from plain data.
    let plain = !copy && !ty.is_some_and(|t| t.needs_drop);
    let conditional = ty.is_some_and(|t| t.needs_drop && !t.resource);
    let mut out = rap.clone();
    match &mut out {
        ResourceAccessPoint::Owner(o) => { o.is_copy = copy; o.is_plain_value = plain; o.conditional_payload = conditional; }
        ResourceAccessPoint::Struct(o) => { o.is_copy = copy; o.is_plain_value = plain; o.conditional_payload = conditional; }
        ResourceAccessPoint::StaticRef(r) => { r.pointee_copy = !ty.and_then(|t| t.referent_resource).unwrap_or(false); }
        ResourceAccessPoint::MutRef(r) => { r.pointee_copy = !ty.and_then(|t| t.referent_resource).unwrap_or(false); }
        _ => {}
    }
    out
}

/// Compiler places already assigned by column registration. Holder consumers
/// receive these places; display labels never become loan identities.
pub(super) fn registered_places(vd: &VisualizationData, def: rustc_hir::def_id::DefId, rap: &ResourceAccessPoint) -> Vec<PlaceId> {
    let _ = def; // The column hash is already registered within this compiler body.
    vd.column_places.get(rap.hash()).cloned().unwrap_or_default()
}

/// Column metadata index per compiler body for `titles::ColumnIndex`
/// (registered columns only; never reads `vd.timelines` history).
struct BodyColumns<'a> {
    columns: BTreeMap<((u32, u32), PlaceId), &'a ResourceAccessPoint>,
    synthetic_columns: std::collections::HashMap<(rustc_hir::def_id::DefId, PlaceId), &'a ResourceAccessPoint>,
    statics: std::collections::HashMap<(rustc_hir::def_id::DefId, rustc_hir::def_id::DefId), &'a ResourceAccessPoint>,
    slots: BTreeMap<u64, Vec<PlaceId>>,
}

impl<'a> BodyColumns<'a> {
    fn from_registration(vd: &'a VisualizationData) -> Self {
        Self::build(vd, None)
    }

    fn from_layout(vd: &'a VisualizationData, layout: &BTreeMap<u64, TimelineColumnData>) -> Self {
        Self::build(vd, Some(layout))
    }

    fn build(vd: &'a VisualizationData, layout: Option<&BTreeMap<u64, TimelineColumnData>>) -> Self {
        let mut columns = BTreeMap::new();
        let mut synthetic_columns = std::collections::HashMap::new();
        let mut statics = std::collections::HashMap::new();
        let mut slots = BTreeMap::new();
        let mut temporary_roots = std::collections::HashMap::new();
        for (hash, timeline) in &vd.timelines {
            if layout.is_some_and(|l| !l.contains_key(hash)) { continue; }
            let Some(start) = vd.fn_source_lines.get(hash) else { continue };
            let rap = &timeline.resource_access_point;
            if rap.is_fn() { continue; }
            if let Some(local) = rap.owner_local().filter(|_| rap.is_temporary()) {
                temporary_roots.entry((start.body, local)).and_modify(|root| *root = None).or_insert(Some(rap));
            }
            if let ResourceAccessPoint::Owner(crate::svg_generator::data::Owner { static_def: Some(def), .. }) = rap {
                statics.insert((start.body, *def), rap);
            }
            if let Some(place) = vd.synthetic_places.get(hash) {
                synthetic_columns.insert((start.body, place.clone()), rap);
            }
            let places = registered_places(vd, start.body, rap);
            let body_key = (start.body.krate.as_u32(), start.body.index.as_u32());
            for place in &places {
                columns.insert((body_key, place.clone()), rap);
            }
            slots.insert(*hash, places);
        }
        Self { columns, synthetic_columns, statics, slots, }
    }

    fn column_for_synthetic(&self, body: rustc_hir::def_id::DefId, place: &PlaceId) -> Option<&'a ResourceAccessPoint> {
        self.synthetic_columns.get(&(body, place.clone())).copied()
    }

    fn column_for_static(&self, body: rustc_hir::def_id::DefId, def: rustc_hir::def_id::DefId) -> Option<&'a ResourceAccessPoint> {
        self.statics.get(&(body, def)).copied()
    }

    fn body_places(&self, body: rustc_hir::def_id::DefId) -> Vec<(PlaceId, &'a ResourceAccessPoint)> {
        let body_key = (body.krate.as_u32(), body.index.as_u32());
        let mut out: Vec<_> = self.columns.iter()
            .filter(|((b, _), _)| *b == body_key)
            .map(|((_, p), &r)| (p.clone(), r))
            .collect();
        out.sort_by(|(p1, r1), (p2, r2)| r1.name().cmp(r2.name()).then_with(|| p1.cmp(p2)));
        out
    }
}

impl ColumnIndex for BodyColumns<'_> {
    fn places(&self, _body: rustc_hir::def_id::DefId, rap: &ResourceAccessPoint) -> Vec<PlaceId> {
        self.slots.get(rap.hash()).cloned().unwrap_or_default()
    }
    fn column_for_place(&self, body: rustc_hir::def_id::DefId, place: &PlaceId) -> Option<&ResourceAccessPoint> {
        self.columns.get(&((body.krate.as_u32(), body.index.as_u32()), place.clone())).copied()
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
    lane: &Leg,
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
/// K3 (lfL): `entry` joins `own` with another alternative's path: it keeps
/// every loan `own` has and adds one (an or-pattern's other alternative's
/// borrow), or, with the same loans, each part's move is joined with the
/// other path's (a definite move becomes a possible one, an unmoved part
/// a possibly moved one), and some part differs.
fn alternatives_join(own: ObservedCell<'_>, entry: ObservedCell<'_>, fields: &[PlaceId]) -> bool {
    let (Ok(oc), Ok(ec)) = (own.cell, entry.cell) else { return false };
    let loans = |c: &crate::facts::table::Cell| c.lent.iter().map(|l| l.loan).collect::<BTreeSet<_>>();
    let (ol, el) = (loans(oc), loans(ec));
    if ol.is_subset(&el) && el.len() > ol.len() { return true; }
    if ol != el { return false; }
    // (0: holds its value; 1: may have been moved; 2: moved.)
    use crate::facts::table::Init;
    let rank = |c: &crate::facts::table::Cell| match c.init {
        Init::Own => 0,
        Init::Maybe => 1,
        Init::Partly if c.may || c.unnamed_maybe => 1,
        _ => 2,
    };
    let mut differs = false;
    for f in fields {
        let (Some(o), Some(e)) = (own.related(f), entry.related(f)) else { continue };
        let (o, e) = (rank(o), rank(e));
        match (o, e) {
            (a, b) if a == b => {}
            (0 | 2, 1) => differs = true,
            _ => return false,
        }
    }
    differs
}

/// lfO (#1880, G5): the cell a stroke of the lane `source` is drawn on
/// states where a branch that doesn't divide the place (`PlaceBranch::forks`
/// false) puts rows on that lane that only one path runs:
/// - a row only an arm runs (the arm's leg is the place's live leg there,
///   `PlaceModel::live`): the arm's latest cell at or before it, not the
///   trunk's from before the branch (`q = Some(&a); break 'outer;` inside
///   an `if`: q holds `&a` on those rows);
/// - a row at or after the row an arm's `break` lands on
///   (`PlaceArm::breaks_to`) with no observation of the trunk's own between:
///   the trunk's next input, which is the joined state (`'outer`'s closing
///   brace, where q may hold `&a`), not the fall-through's cell.
///
/// `None` where neither applies.
fn undivided_arm_cell<'a>(
    body: &SingleBody,
    table: &'a StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    col: RowPlanColumn<'_>,
    source: &Leg,
    row: usize,
    lane_of: &dyn Fn(&Leg, usize) -> Leg,
) -> Option<ObservedCell<'a>> {
    let lane = lane_of(source, row);
    let undivided = || place.plan.branches.values().filter(|b| !b.divides() && b.parent == *source);
    let own_row = place.cell_after.range((source.to_owned(), 0)..=(source.to_owned(), row)).map(|((_, r), _)| *r).next_back();
    // (An arm's own rows.)
    if let Some(live) = place.live.get(&row).map(|l| &l.leg).filter(|l| *l != source && lane_of(l, row) == lane) {
        if undivided().any(|b| b.arms.iter().any(|a| a.legs.iter().any(|l| l == live) && a.leaves_branch() && arm_changes(place, a))) {
            let arm = place.cell_after.range((live.to_owned(), 0)..=(live.to_owned(), row)).next_back()
                .filter(|((_, r), _)| own_row.is_none_or(|o| *r >= o))
                .and_then(|(_, &cref)| resolve_cell(table, body.function, col, cref));
            if arm.is_some() { return arm; }
        }
    }
    // (Past where an arm's `break` lands, before the trunk's next cell.)
    let lands = undivided().flat_map(|b| &b.arms).filter_map(|a| a.breaks_to.filter(|_| arm_gives(body, table, place, col, source, a)))
        .any(|to| to <= row && own_row.is_none_or(|o| o < to));
    if lands {
        let next = place.cell_before.range((source.to_owned(), row + 1)..=(source.to_owned(), usize::MAX)).next()?;
        return table.row_plan_cell(body.function, col, *next.1);
    }
    None
}

/// lfO: whether an arm's legs give the place an effect (a dot): what it
/// holds on them can differ from the rows the other path runs.
fn arm_changes(place: &crate::facts::draw_model::PlaceModel, arm: &crate::facts::draw_model::PlaceArm) -> bool {
    place.boundaries.iter().any(|b| !b.effects.is_empty() && arm.legs.contains(&b.leg))
}

/// lfO (#1880): whether an arm that `break`s out carries the place to
/// where it lands holding other loans than the trunk (`source`) had when
/// the branch was entered: then the trunk's state changes there.
fn arm_gives(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, col: RowPlanColumn<'_>,
    source: &Leg, arm: &crate::facts::draw_model::PlaceArm) -> bool {
    if !arm_changes(place, arm) { return false; }
    let holds = |leg: &Leg, upto: usize| place.cell_after.range((leg.to_owned(), 0)..=(leg.to_owned(), upto)).next_back()
        .and_then(|(_, &cref)| resolve_cell(table, body.function, col, cref)).and_then(|o| o.cell.ok()).map(|c| c.holds.clone());
    let Some(last) = arm.legs.iter().flat_map(|l| place.cell_after.range((l.clone(), 0)..=(l.clone(), usize::MAX))
        .map(move |((_, r), &cref)| (body.model.cell_ref_pos(cref).map(|p| body.model.exec_order.key(p)), *r, l)))
        .max_by_key(|(k, r, _)| (*k, *r)) else { return false };
    let entry = arm.rows.map_or(last.1, |(first, _)| first.saturating_sub(1));
    holds(last.2, last.1) != holds(source, entry)
}

pub(super) fn stroke_cell<'a>(
    body: &SingleBody,
    table: &'a StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    leg: &Leg,
    row: usize,
    state: &Permission,
    lane_of: &dyn Fn(&Leg, usize) -> Leg,
    source: Option<&Leg>,
    entering: bool,
    gives_value: bool,
) -> Option<ObservedCell<'a>> {
    let col = RowPlanColumn { places: &body.model.sites.places[place.place_ix.0 as usize].typed, synthetic: None };
    let matches_state = |obs: ObservedCell<'a>| permission_of(obs.cell) == *state;
    // 0. The leg the model's lane plan draws this row from (D11 per lane,
    //    `LaneSpan::leg`): its latest observation at or before `row`. (Not
    //    the span's first cell, `CoverSpan::origin`: one drawn state can
    //    span cells that differ in what the place holds.)
    // 1. A branch joining at `row` on this leg.
    let joined = body.branches.iter().filter(|(key, (_, join))| *join == Some(row) && !leg_arms(leg).iter().any(|(b, _)| b == *key))
        .filter_map(|(key, _)| body.branch_hirs.get(key))
        .find_map(|&branch| table.row_plan_join(body.function, col, branch).filter(|&o| matches_state(o)));
    // (rtfix1 F6: a place drawn undivided through a conditional one of
    // whose arms moves part of it, `Some(tup.1)` in the `if` arm: its line
    // below that move stands for every path through the conditional, so
    // it says what the branches' join says, "tup.1 may have been moved
    // out", never one path's "tup still owns tup.1".)
    // (The move is the part's: the place's own fields' columns, by the
    // table's field places, carry it.)
    let parts: Vec<&crate::facts::draw_model::PlaceModel> = std::iter::once(place).chain(col.places.iter()
        .flat_map(|p| table.fields_of(body.function, p)).filter_map(|f| body.model.place_at(&f))).collect();
    let moved_inside = body.branches.iter().filter(|(key, (fork, join))| {
        let (Some(fork), Some(join)) = (*fork, *join) else { return false };
        fork <= row && row < join && !leg_arms(leg).iter().any(|(b, _)| b == *key)
            && parts.iter().any(|p| p.boundaries.iter().any(|o| o.row > fork && o.row < join && o.row <= row && o.effects.contains(&Fx::Move)
                // (A move in a conditional nested in this one is that one's:
                // this join would add the outer paths' states to it.)
                && !body.branches.values().any(|(f2, j2)| f2.zip(*j2).is_some_and(|(f2, j2)| f2 > fork && j2 <= join && f2 <= o.row && o.row < j2))))
            // (Not where an arm still moves a part further down: the join
            // would state that move before it runs.)
            && !parts.iter().any(|p| p.boundaries.iter().any(|o| o.row > row && o.row < join && o.effects.contains(&Fx::Move)))
    })
        .filter_map(|(key, _)| body.branch_hirs.get(key))
        .find_map(|&branch| table.row_plan_join(body.function, col, branch).filter(|&o| matches_state(o)));
    if moved_inside.is_some() { return moved_inside; }
    // (rtfix1 F3: a loop's closing brace leaves only by the back edge to
    // the loop's head; the line below it is the paths that leave the loop,
    // `break`, the `for` loop's `None`, the `while` loop's false test,
    // which come into the next row:
    // their state, never the one going round, `target` still `None` there
    // though the `break` path stored `Some(w)`.)
    // (fubatch1 item 3: every loop control can leave, a `while`'s false
    // test and a `loop`'s `break` as a `for`'s `None`.)
    if body.model.loop_ends.contains(&row) {
        let after_loop = place.cell_before.range((leg.to_owned(), row + 1)..).next()
            .filter(|((l, _), _)| l == leg)
            .and_then(|(_, &point)| table.row_plan_cell(body.function, col, point)).filter(|&o| matches_state(o));
        if after_loop.is_some() { return after_loop; }
    }
    // (geo10: nor a stroke below a loop's closing brace whose lane plan
    // draws it from an arm inside the loop, last observed at or above that
    // brace, the path going round, `drop(p.name)` before the back edge:
    // that path never gets here. The paths that leave the loop come into
    // the next row: the cell that row is entered with.)
    if let Some(source) = source.filter(|s| *s != leg) {
        let last = place.cell_after.keys().filter(|(l, r)| l == source && *r <= row).map(|(_, r)| *r).max();
        let crossed = body.model.loop_ends.iter().copied().filter(|&end| end < row && last.is_some_and(|r| r <= end)).max();
        if let Some(end) = crossed {
            let after_loop = place.cell_before.range((leg.to_owned(), end + 1)..).next()
                .filter(|((l, r), _)| l == leg && *r <= row)
                .and_then(|(_, &point)| table.row_plan_cell(body.function, col, point)).filter(|&o| matches_state(o));
            if after_loop.is_some() { return after_loop; }
        }
    }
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
        // (K3, lfK, G5: nor where a holder of a loan the place lends gets
        // another value on some path into the join, `r = &other` in a
        // one-line `if`: the joined cell says what the holder may refer to
        // there, the fall-through edge's only what it held before.)
        // (rgap, #1869: nor where the holder's value moves on some path into
        // the join, taking the loan to another holder, `if c { o4.inner =
        // other; }` on one row: the joined cell names the holder the borrow
        // checker keeps it for, o4; the fall-through edge's names the one it
        // moved out of, other.)
        let holder_joins = |own: ObservedCell<'_>, joined: ObservedCell<'_>| {
            let (Ok(own), Ok(joined)) = (own.cell, joined.cell) else { return false };
            own.lent.iter().any(|l| joined.lent.iter().any(|j| j.loan == l.loan)
                && (l.holder_place.as_ref().and_then(|p| joined.holder_sources.get(p)).is_some_and(|js| l.holder_place.as_ref().and_then(|p| own.holder_sources.get(p)).is_none_or(|os| !js.is_subset(os)))
                    || {
                        // (Only where the holder's value moves out on the
                        // row, taking the loan with it on that path, and the
                        // joined cell's one holder of it is another.)
                        let held: Vec<_> = joined.lent.iter().filter(|j| j.loan == l.loan).collect();
                        let moved = l.current_places.iter().filter_map(|p| body.model.place_at(p)).any(|p| p.boundaries.iter()
                            .any(|b| b.row == row && b.effects.contains(&Fx::Move)));
                        moved && held.len() == 1 && held[0].holder != l.holder
                            && !joined.lent.iter().any(|j| j.holder == l.holder)
                    }))
        };
        // (Only a conditional written on one row: a multi-line one's
        // stroke below its join reads the arms' own lanes.)
        let one_line = body.branches.iter().any(|(key, (fork, join))| *join == Some(row) && *fork == Some(row)
            && !leg_arms(leg).iter().any(|(b, _)| b == key));
        if let (Some(o), Some(j)) = (own, joined) { if part_loan_joins(o, j) || one_line && holder_joins(o, j) { return joined; } }
        // (K3, lfL, G5: an or-pattern's arm is entered from each alternative
        // that can match: the sampled alternative's cell says which part
        // its binding borrows or moved; the arm's entry, where the
        // alternatives join, says what the borrow checker counts, which a
        // possible borrow or move must not be stated as actual.)
        if body.or_pattern_rows.contains(&row) {
            let entry = place.cell_before.iter().filter(|((l, r), _)| l == source && *r > row).min_by_key(|((_, r), _)| *r)
                .and_then(|(_, &pt)| table.row_plan_cell(body.function, col, pt)).filter(|&o| matches_state(o));
            let fields: Vec<PlaceId> = body.model.sites.places[place.place_ix.0 as usize].typed.iter().flat_map(|p| table.fields_of(body.function, p)).collect();
            // (NC9: the sampled alternative's cell can be on the leg above
            // the arm, `if let (x, _) | (_, x) = u` whose arm's leg starts
            // past the pattern's row: the latest one at or before the row
            // on a leg drawn on this lane.)
            let sampled = own.or_else(|| place.cell_after.iter().filter(|((l, r), _)| *r <= row && lane_of(l, *r) == *leg)
                .max_by_key(|((_, r), _)| *r).and_then(|(_, &cref)| resolve_cell(table, body.function, col, cref)).filter(|&o| matches_state(o)));
            if let (Some(o), Some(e)) = (sampled, entry) { if alternatives_join(o, e, &fields) { return entry; } }
        }
        if let Some(arm) = undivided_arm_cell(body, table, place, col, source, row, lane_of).filter(|&o| matches_state(o)) {
            return Some(arm);
        }
        if own.is_some() { return own; }
    }
    if joined.is_some() { return joined; }
    // 2. Observations on legs mapped to `leg` at or before `row`, preferring
    //    exact row and exact leg.
    let mut best: Option<((bool, bool, usize), ObservedCell<'a>)> = None;
    for ((l, r), &cref) in &place.cell_after {
        if *r > row || lane_of(l, *r) != *leg { continue; }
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
    if let Some(source) = source.filter(|_| state.init == crate::facts::table::Init::Maybe) {
        let next = place.cell_after.iter().filter(|((l, r), _)| l == source && *r > row).min_by_key(|((_, r), _)| *r)
            .and_then(|(_, &cref)| resolve_cell(table, body.function, col, cref)).filter(|&o| matches_state(o));
        if next.is_some() { return next; }
    }
    // 3. Entering an arm from its fork, or a dot giving the value on `row`:
    //    first observation after `row` on this leg (or its input at entry).
    if entering || gives_value {
        let mut first: Option<(usize, ObservedCell<'a>)> = None;
        for ((l, r), &pt) in &place.cell_before {
            if *r <= row || lane_of(l, *r) != *leg { continue; }
            let Some(obs) = table.row_plan_cell(body.function, col, pt) else { continue };
            if !matches_state(obs) { continue; }
            if first.as_ref().is_none_or(|(b, _)| *r < *b) { first = Some((*r, obs)); }
        }
        if let Some((_, obs)) = first { return Some(obs); }
        for ((l, r), &cref) in &place.cell_after {
            if *r <= row || lane_of(l, *r) != *leg { continue; }
            let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
            if !matches_state(obs) { continue; }
            if first.as_ref().is_none_or(|(b, _)| *r < *b) { first = Some((*r, obs)); }
        }
        if let Some((_, obs)) = first { return Some(obs); }
    }
    // 4. Ancestor leg at or before `row` (an arm entering with its parent's state).
    let mut prefix = leg.clone();
    while !prefix.is_empty() {
        prefix = prefix.parent();
        let mut anc: Option<((bool, usize), ObservedCell<'a>)> = None;
        for ((l, r), &cref) in &place.cell_after {
            if *r > row || lane_of(l, *r) != prefix { continue; }
            let Some(obs) = resolve_cell(table, body.function, col, cref) else { continue };
            if !matches_state(obs) { continue; }
            let rank = (*l == prefix, *r);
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
    if let Some(obs) = place.checked_loan_cells.iter().filter(|((l, r), _)| *r > row && lane_of(l, *r) == *leg)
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

/// A place's column in the state table (a compiler temporary's: its
/// synthetic cells), as `Ctx::column_key` keys it.
fn place_column<'p>(body: &'p SingleBody, place: &'p crate::facts::draw_model::PlaceModel) -> RowPlanColumn<'p> {
    RowPlanColumn {
        places: &body.model.sites.places[place.place_ix.0 as usize].typed,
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
fn part_transfer_boundaries(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, drawn: &dyn Fn(&PlaceId) -> bool)
    -> Vec<(ModelBoundary, (String, PlacePhrase))> {
    let mut out: Vec<(ModelBoundary, (String, PlacePhrase))> = Vec::new();
    if place.locals.len() != 1 { return out; }
    let column = &body.model.sites.places[place.place_ix.0 as usize].typed;
    for part in body.model.places_by_local.values().filter(|q| q.place_ix != place.place_ix) {
        let part_ids = &body.model.sites.places[part.place_ix.0 as usize].typed;
        if !part_ids.iter().all(|part| column.iter().any(|parent| parent.contains(part))) || part_ids.iter().any(drawn) { continue; }
        // A payload belonging to a separately drawn child (for example
        // `*p.q` inside the Box field `p.q`) is explained on that child.
        // Compiler containment keeps its transfer off the outer column.
        if part_ids.iter().any(|part| body.model.sites.places.iter().flat_map(|p| &p.typed)
            .any(|child| child.contains(part) && part.projection.len() == child.projection.len() + 1
                && part.projection.last() == Some(&crate::facts::EndProjection::Deref)
                && column.iter().any(|parent| parent != child && parent.contains(child)) && drawn(child))) {
            continue;
        }
        for b in part.boundaries.iter().filter(|b| b.selection.is_dot() && b.staged.is_none()) {
            // (The arrows that start at the part on this row, drawn from
            // this column: no call's result, the column's own drawn place.)
            let from_here = |a: &Arrow| body.model.records_of(a).any(|r| r.from_call.is_none()
                && r.from_places.iter().find(|id| drawn(id))
                    .is_some_and(|id| column.contains(id)));
            // (A copy or move goes to a call or a drawn column: one into a
            // compiler temporary an operator reads, `p.x > 0`, has no
            // destination a student sees and carries no fact, D13.)
            let source = |a: &Arrow, kind: Fx| arrow_row(a) == b.row && from_here(a) && match (a, kind) {
                (Arrow::Borrow { .. }, Fx::Borrow) => body.model.records_of(a).any(|r| r.from_places.first().is_some_and(|p| part_ids.contains(p))),
                (Arrow::Copy { to, .. }, Fx::Copy) | (Arrow::Move { to, .. }, Fx::Move) =>
                    body.model.records_of(a).any(|r| r.from_places.first().is_some_and(|p| part_ids.contains(p))) && (to.is_call() || body.model.records_of(a).any(|r| r.to_places.iter().any(drawn))),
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
            let own: BTreeSet<&crate::facts::effects::EffectId> = place.boundaries.iter().filter(|o| o.row == b.row)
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
            let part_phrase = part_ids.iter().find_map(|p| body.model.place_phrase(p)).cloned()
                .unwrap_or_else(|| PlacePhrase::code(part.name.clone()));
            out.push((own, (part.name.clone(), part_phrase)));
        }
    }
    out
}

/// CR48: the protocol of the call `holder` that a lend on `row` goes to,
/// by the occurrences the lend's own records reach: the borrows of a lent
/// place (`lends_here`) by `holder` (of `loans`, when it has any; a call's
/// own record may carry none), and the calls where those loans end.
fn lend_protocol(body: &SingleBody, _row: usize, holder: &Endpoint, _loans: &BTreeSet<usize>, _lends_here: &dyn Fn(&Endpoint) -> bool) -> Option<Protocol> {
    protocol_of_endpoint(body, holder)
}

/// tr3: who a part's loan is lent to, from the transfer's own holder:
/// an operator's expression (D19), the construct a desugared call is
/// (D22), the closure a capture goes into, the call, or the place that
/// keeps the reference. Styled.
fn part_borrower(body: &SingleBody, table: &StateTable, row: usize, holder: &Endpoint, kind: LoanKind, loans: &BTreeSet<usize>, lends_here: &dyn Fn(&Endpoint) -> bool) -> String {
    let records: Vec<&crate::facts::draw_model::ArrowRecord> = body.model.arrow_records.iter().filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row: rr }
        if *rr == row && lends_here(lender) && h == holder && LoanKind::from_fact(k) == kind)).collect();
    // (CR48: the holder's call by the occurrences this lend's records reach.)
    let protocol = lend_protocol(body, row, holder, loans, lends_here);
    let operator: BTreeSet<PlacePhrase> = records.iter().filter_map(|r| r.at.as_ref().and_then(|at| body.operator_borrows_at.get(&(at.clone(), holder.clone()))))
        .map(|(method, expression)| crate::svg_generator::hover_messages::operator_borrower_phrase(method, expression.as_deref())).collect();
    if let (1, Some(phrase)) = (operator.len(), operator.first()) {
        // (D23: an implicit dereference's reference is the place's that
        // keeps it.)
        if phrase.to_plain() != "an implicit dereference" { return phrase.to_html(); }
    }
    // (D23: the places that keep the reference the operation made.)
    let keepers = || -> Vec<String> {
        loans.iter().filter_map(|&l| table.loan(body.function, l))
            .filter_map(|info| info.first_direct_holder().into_iter().chain(&info.via_call).find_map(|p| info.place_phrase(p)))
            .map(PlacePhrase::to_html).collect()
    };
    let joined = |names: Vec<String>| names.join(" or ");
    match protocol {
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
    if holder.is_closure_call() {
        if let Some(call) = endpoint_callee(&body.model, holder) {
            return format!("the closure passed to {}", styled_name_html(call));
        }
    }
    if protocol == Some(Protocol::Deref) || !operator.is_empty() && holder.is_call() && operator.iter().all(|w| w.to_plain() == "an implicit dereference") {
        let names = keepers();
        return if names.is_empty() { String::new() } else { joined(names) };
    }
    if holder.is_call() {
        if let Some(callee) = endpoint_callee(&body.model, holder) {
            return styled_name_html(callee);
        }
    }
    let places: Vec<PlaceId> = match holder {
        Endpoint::Place(p) => current_holder_places(table, body.function, std::slice::from_ref(p), loans),
        Endpoint::Holders(ps) => current_holder_places(table, body.function, ps, loans),
        _ => Vec::new(),
    };
    let names: Vec<String> = places.iter().filter_map(|p| {
        let ep = Endpoint::Place(p.clone());
        let word = body.model.endpoint_wording(&ep);
        body.model.payload_holders.get(word).map(PlacePhrase::to_plain).or_else(|| endpoint_shown(&body.model, &ep))
    }).collect();
    if names.is_empty() { styled_name_html(&endpoint_shown(&body.model, holder).unwrap_or_else(|| body.model.endpoint_wording(holder).to_owned())) }
    else { names.iter().map(|n| styled_name_html(n)).collect::<Vec<_>>().join(" or ") }
}

/// Whether the named column holding an iterator loan (e.g. `it` in
/// `for x in it`) has already been moved into the `for` loop's iterator on
/// `row` along `lane` (`Init::Moved`). Shared by `loan_keeper` and the
/// contract checker (`OWN.C1`) so both name the iterator instead of the
/// moved-from variable.
pub(super) fn iterator_holder_moved(
    body: &SingleBody,
    table: &StateTable,
    lent: &crate::facts::schema::Lent,
    row: usize,
    lane: &Leg,
) -> bool {
    lent.holder_place.as_ref().and_then(|p| body.model.place_at(p)).is_some_and(|pm| {
        let mut lanes = vec![Leg::default()];
        for i in 1..lane.len() { lanes.push(Leg(lane.0[..i].to_vec())); }
        if !lane.is_empty() { lanes.push(lane.to_owned()); }
        let column = RowPlanColumn {
            places: &body.model.sites.places[pm.place_ix.0 as usize].typed, synthetic: None,
        };
        lanes.iter().rev()
            .find_map(|l| pm.cell_after.range((l.clone(), 0)..=(l.clone(), row)).next_back())
            .and_then(|(_, cref)| resolve_cell(table, body.function, column, *cref))
            .and_then(|o| o.cell.ok())
            .is_some_and(|c| c.init == crate::facts::table::Init::Moved)
    })
}

/// rgap2: who keeps `lent`'s loan on `row`, where a conditional written
/// on that one row joins and the holder's value moves out there, taking the
/// loan to another holder on that path (`let Some(f) = p else { return };`):
/// the joined cell's one holder of it, f, as the stroke's own cell says
/// (`stroke_cell`'s K3 rule); the fall-through edge's, p, is the one it
/// moved out of. Elsewhere `lent` itself. (The stroke's text and its
/// contract, OWN.C1, read the same holder.)
pub(super) fn one_row_join_keeper<'a>(body: &SingleBody, table: &'a StateTable, column: RowPlanColumn<'_>,
    lent: &'a crate::facts::schema::Lent, row: usize) -> &'a crate::facts::schema::Lent {
    let moves_on = lent.current_places.iter().filter_map(|p| body.model.place_at(p)).any(|p| p.boundaries.iter()
        .any(|b| b.row == row && b.effects.contains(&Fx::Move)));
    if !moves_on { return lent; }
    let joined = body.branches.iter().find(|(_, (fork, join))| *join == Some(row) && *fork == Some(row))
        .and_then(|(key, _)| body.branch_hirs.get(key))
        .and_then(|&branch| table.row_plan_join(body.function, column, branch)).and_then(|o| o.cell.ok());
    let Some(joined) = joined else { return lent };
    let held: Vec<_> = joined.lent.iter().filter(|j| j.loan == lent.loan).collect();
    match held[..] {
        [one] if one.holder != lent.holder && !joined.lent.iter().any(|j| j.holder == lent.holder) => one,
        _ => lent,
    }
}

/// lv1 item 2: the construct that holds `lent`'s scrutinee loan before its
/// binding takes it (`SingleBody::scrutinee_loans`, D23), for a holder that
/// never reads it, on a stroke that starts above the row the binding is
/// made on (the slant into `Some(x) => drop(o)`): after the binding the
/// loan is dead. None for a `let … else`'s binding.
pub(super) fn unused_holder_construct(body: &SingleBody, lent: &crate::facts::schema::Lent, start: usize) -> Option<&'static str> {
    let holder = lent.holder_place.as_ref()?;
    if body.let_else_stores.iter().any(|s| s.local == holder.local) { return None; }
    let bound = body.model.place_at(holder)?.boundaries.iter()
        .filter(|b| b.binds.is_some() || b.effects.contains(&Fx::Init)).map(|b| b.row).min()?;
    body.scrutinee_loans.get(&lent.loan).copied().filter(|_| bound > start)
}

/// lv1 item 2: the facts end `loan` where `holder` is given it, and
/// `holder` never reads it there or later (`EndWhy::Unused`, and no end of
/// the loan names a read, a last use or a lifetime of `holder`): a
/// pattern's binding nobody uses. The loan ends right after the binding.
pub(super) fn holder_never_uses(body: &SingleBody, loan: usize, holder: &PlaceId) -> bool {
    use crate::facts::draw_model::EndWhy;
    let is = |p: &crate::facts::schema::EndPlace| p.local == holder.local.index() && p.projection == holder.projection;
    let ends = || body.model.ends.iter().filter(|e| e.loan == loan);
    let name = body.model.place_wording(holder);
    ends().any(|e| e.why.iter().any(|w| matches!(w, EndWhy::Unused(p) if is(p))))
        && !ends().any(|e| e.why.iter().any(|w| match w {
            EndWhy::Unused(_) | EndWhy::CallReturns(..) => false,
            EndWhy::Region(r) => name.is_some_and(|n| n.split(['.', '[']).next() == Some(r.as_str())),
            EndWhy::LastUse(p, _) | EndWhy::LastUsedAt(p, _) | EndWhy::Named(p, _) | EndWhy::Replaced(p) | EndWhy::Overwritten(p)
                | EndWhy::Dead(p) | EndWhy::Held(p) | EndWhy::Dropped(p, ..) | EndWhy::Exhausted(p) | EndWhy::TupleWhole(p, ..) | EndWhy::Killed(_, p, ..) => is(p),
        }))
}

/// hfix1 C4: where the variable `loan_keeper` names for `lent` (its region
/// holder, else its holder) is one rustc's facts don't count as used after
/// row `row` (`NllRows`), the variables that keep the loan there instead,
/// by name: those the loan flows into, given a value by `row` and used
/// after it, other than `place` itself (maybe none). `None` where the
/// named holder is used later, or rustc doesn't track the loan.
pub(super) fn nll_stale_keeper(body: &SingleBody, table: &StateTable, lent: &crate::facts::schema::Lent,
    place: &crate::facts::draw_model::PlaceModel, row: usize, on_row: bool) -> Option<Vec<String>> {
    let keeper = table.loan(body.function, lent.loan).and_then(|i| i.region_holder.as_ref()).or(lent.holder_place.as_ref())?;
    Some(nll_keepers_instead(body, lent.loan, keeper, place, row, on_row)?.into_iter().filter_map(|l| body.model.nll_rows.names.get(&l).cloned()).collect())
}

/// hfix1 C4: where rustc's facts don't count `keeper` as using the loan
/// after row `row` (`on_row`: or later on it, for a stroke entering an arm
/// whose code starts on its fork's row), the variables that keep it there
/// instead (see `NllRows::keepers`), other than `place`'s own.
pub(super) fn nll_keepers_instead(body: &SingleBody, loan: usize, keeper: &PlaceId,
    place: &crate::facts::draw_model::PlaceModel, row: usize, on_row: bool) -> Option<Vec<rustc_middle::mir::Local>> {
    let nr = &body.model.nll_rows;
    if !nr.tracks(loan) || !nr.names.contains_key(&keeper.local) || nr.used_after(row, keeper.local, on_row) { return None; }
    Some(nr.keepers(loan, row, on_row, &|l| l == keeper.local || place.locals.contains(&l)))
}

/// The model's value-flow contents of a reference place's cell at `(leg,
/// row)` (a carried row: its cell's): `None` with no observation there,
/// `Some(None)` when the model doesn't know what it contains.
pub(super) fn reference_contents_at<'p>(place: &'p crate::facts::draw_model::PlaceModel, leg: &Leg, row: usize)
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
        && (h.proven || info.is_some_and(|i| i.direct_holders.contains(&h.place.id()) || i.via_call.contains(&h.place.id()))))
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
pub(super) fn deref_store_targets<'a>(body: &'a SingleBody, holders: &[PlaceId], row: usize)
    -> Option<(String, Vec<&'a crate::facts::draw_model::ReferenceTarget>)> {
    let mut candidates = holders.iter().filter_map(|holder| reference_targets(body, holder, row));
    let (base, targets) = candidates.next()?;
    if candidates.any(|other| other.0 != base || other.1.len() != targets.len() || other.1.iter().zip(&targets).any(|(a, b)| a.place != b.place || a.element != b.element || a.within != b.within || a.caller != b.caller || a.constant != b.constant)) { return None; }
    if targets.iter().any(|t| t.caller || t.constant) { return None; }
    Some((base, targets))
}

/// tr2: what the reference `holder` dereferences (`*r`) points to on `row`,
/// by the model's reference contents (a caller's value and a constant
/// included).
pub(super) fn reference_targets<'a>(body: &'a SingleBody, holder: &PlaceId, row: usize)
    -> Option<(String, Vec<&'a crate::facts::draw_model::ReferenceTarget>)> {
    let deref = holder.projection.iter().position(|p| *p == crate::facts::schema::EndProjection::Deref)?;
    let slot = PlaceId { local: holder.local, projection: holder.projection[..deref].to_vec() };
    let place = body.model.place_at(&slot)?;
    let base = place.name.clone();
    // (What it points to on the row, else on its latest row before it.)
    let at = place.contents.iter().filter(|((_, r), c)| *r <= row && c.is_some()).map(|((_, r), _)| *r).max()?;
    let mut targets: Vec<&crate::facts::draw_model::ReferenceTarget> = Vec::new();
    for t in place.contents.iter().filter(|((_, r), _)| *r == at).filter_map(|(_, c)| c.as_ref()).flatten() {
        if t.place.name == base { return None; }
        if !targets.iter().any(|o| o.place == t.place && o.element == t.element && o.within == t.within) { targets.push(t); }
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
pub(super) fn possible_lenders(body: &SingleBody, table: &StateTable, holder: &str, holder_places: &[PlaceId], holder_is_ref: bool, row: usize, flow_only: bool) -> Vec<String> {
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
        let col = RowPlanColumn { places: &[h.place.id()], synthetic: None };
        table.row_plan_cell(body.function, col, point).and_then(|obs| obs.cell.ok())
            .is_some_and(|c| c.holds.iter().filter(|l| ending.contains(l)).count() == 1)
    });
    if held_one { return Vec::new(); }
    // (lfP, G5: a reborrow the holder holds, `v20.push(&*r20)`, made through
    // loans that all end here with it and are the only others ending,
    // `r20 = choose(&mut a20, &b20, f)`: the holder refers to one of their
    // lenders, never to each.)
    let reborrow_sources = ending.iter().find_map(|&id| {
        let info = table.loan(body.function, id)?;
        if !holder_places.iter().any(|p| info.holders.contains(p)) { return None; }
        let made: BTreeSet<usize> = info.made_through.iter().copied().collect();
        // (Every other loan ending here is one of its sources, or another
        // loan of the same place it borrows, `*r20`.)
        let others_ok = ending.iter().filter(|&&l| l != id && !made.contains(&l))
            .all(|&l| table.loan(body.function, l).is_some_and(|o| o.lender == info.lender));
        if made.len() < 2 || !made.is_subset(&ending) || !others_ok { return None; }
        // (Its sources are alternatives one call chose between, each an
        // argument of the call whose result it reborrows through, never a
        // chain of reborrows, `&mut (*q).v` with `q = &mut r.inner`.)
        let through = info.lender_local.map(PlaceId::local);
        let chosen = made.iter().all(|&l| table.loan(body.function, l)
            .is_some_and(|m| through.as_ref().is_some_and(|p| m.via_call.contains(p))));
        if !chosen { return None; }
        let mut lenders: Vec<String> = Vec::new();
        for e in ends.iter().filter(|e| made.contains(&e.loan)) {
            let words = match &e.lender {
                Some(Lender::Column(l @ Endpoint::Place(_)) | Lender::Deref(l @ Endpoint::Place(_))) if l.place().is_none_or(|p| body.model.place_wording(p).is_none()) => return None,
                Some(Lender::Column(l @ Endpoint::Place(_))) => styled_name_html(body.model.endpoint_wording(l)),
                Some(Lender::Deref(l @ Endpoint::Place(_))) => crate::facts::place_wording::data_behind(&styled_name_html(body.model.endpoint_wording(l))),
                _ => return None,
            };
            if !lenders.contains(&words) { lenders.push(words); }
        }
        // (And the reference it was reborrowed through, which it names.)
        if let (Some(last), Some(r)) = (lenders.last_mut(), info.lender.strip_prefix('*')) {
            last.push_str(&format!(" (reborrowed through {})", styled_name_html(r)));
        }
        (lenders.len() > 1).then_some(lenders)
    });
    if let Some(lenders) = reborrow_sources { return lenders; }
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
        // (lfM, R1/G5: the comment's rule, as code: a missing loan issued
        // only on some drawn path, `1 => q = &e` (its `issuance_path`), is an
        // alternative; any missing loan issued on every path means the holder
        // was given another value since, and none is.)
        // (Not a loan a match guard issued, `Some(_) if { r = &s; … }`: it
        // reaches a later arm, `None => …`, only by the borrow checker's
        // imaginary edge past the guard, which the program never takes.)
        if !missing.is_empty() && !missing.iter().all(|&l| !body.guard_loans.contains(&l)
            && table.loan(body.function, l).is_some_and(|i| !i.issuance_path.is_empty())) {
            return Vec::new();
        }
        // (Where the flow reaches every ending loan, a holder the end facts
        // prove holds one, `proven`, holds that one: a match guard's
        // `r = &s` reaches the `None` arm only by the borrow checker's edge
        // past the guard, which the flow follows too.)
        if missing.is_empty() && ends.iter().any(|e| e.holders.iter().any(|h| h.place.name == holder && h.proven)) { return Vec::new(); }
        // (A release arrow's title is hedged only where the flow itself
        // misses a loan issued on one path, `1 => q = &e`, or reaches several
        // by real arms: the flow can also follow a match guard's failure into
        // later arms the program never takes, so a loan issued in a guard
        // isn't an alternative there. lfM, R1/G5: a real arm's repoint, `1 =>
        // q = &e`, is: q can refer to d or e at the read after the match.)
        if flow_only && missing.is_empty() && contents.iter().any(|l| body.guard_loans.contains(l)) { return Vec::new(); }
        let mut lenders: Vec<String> = Vec::new();
        for info in contents.iter().chain(&missing).filter_map(|&l| table.loan(body.function, l)) {
            // (Only a place the student can write: never MIR's `(o as Some).0`.)
            if info.lender.contains(" as ") || info.lender.starts_with('(') { return Vec::new(); }
            let words = match info.lender.strip_prefix('*') {
                Some(r) => crate::facts::place_wording::data_behind(&styled_name_html(r)),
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
        && matches!(&r.arrow, Arrow::Borrow { holder: h, .. }
            if body.model.endpoint_column_deref(h).is_some_and(|p| holder_places.contains(&p))));
    let loans: BTreeSet<usize> = ends.iter().map(|e| e.loan).filter(|&l| given(l)).collect();
    // (A loan the holder reaches through another one's lender, a reference
    // to a reference, `let c = &b` with `b = &a`: c refers to b, not to a.)
    let lenders_held: BTreeSet<usize> = loans.iter().copied().filter(|&l| {
        let Some(info) = table.loan(body.function, l) else { return false };
        loans.iter().filter(|&&o| o != l).filter_map(|&o| table.loan(body.function, o))
            .any(|other| !other.lender.is_empty() && other.lender_local.is_some_and(|local| info.holders.contains(&PlaceId::local(local))))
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
                Some(Lender::Column(l @ Endpoint::Place(_)) | Lender::Deref(l @ Endpoint::Place(_))) if l.place().is_none_or(|p| body.model.place_wording(p).is_none()) => return Vec::new(),
                Some(Lender::Column(l @ Endpoint::Place(_))) => styled_name_html(body.model.endpoint_wording(l)),
                Some(Lender::Deref(l @ Endpoint::Place(_))) => crate::facts::place_wording::data_behind(&styled_name_html(body.model.endpoint_wording(l))),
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
    for (_, info) in table.loans(body.function).filter(|(_, info)| holder_places.iter().any(|p| info.holders.contains(p))) {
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
fn holder_loans(table: &StateTable, function: FunctionStart, places: &[PlaceId]) -> BTreeSet<usize> {
    if places.iter().any(|p| table.may_refer_to_constant(function, &[PlaceId::local(p.local)])) { return BTreeSet::new(); }
    if table.loans(function).any(|(_, info)| info.kind != FactBorrowKind::Shared && info.columns.iter()
        .any(|c| places.iter().any(|p| c.contains(p)))) { return BTreeSet::new(); }
    let all: BTreeSet<usize> = table.loans(function)
        .filter(|(_, info)| places.iter().any(|p| info.holders.contains(p)))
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

/// intK (D36 follow-up): whether a stroke at `row` on `leg` follows an
/// arm's entry join (a let-chain's `else`, entered from each test that
/// fails) where some way in leaves the place whole, with no effect of the
/// place's on the lane in between. A part the arm's cell says was moved out
/// was moved on some ways in only: the arm's cell can't tell its incoming
/// edges apart, the join's own do.
pub(super) fn entry_join_maybe(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel,
    leg: &Leg, row: usize, lane_of: &dyn Fn(&Leg, usize) -> Leg) -> bool {
    place.boundaries.iter().filter(|b| b.entry && b.merge && !b.imaginary && b.row <= row && lane_of(&b.leg, b.row) == *leg)
        .max_by_key(|b| (body.model.boundary_pos(b).map(|p| body.model.exec_order.key(p)), b.row))
        .filter(|b| {
            let b_pos = body.model.boundary_pos(b);
            !place.boundaries.iter().any(|o| !o.effects.is_empty() && lane_of(&o.leg, o.row) == *leg
                && match (b_pos, body.model.boundary_pos(o)) {
                    (Some(bp), Some(op)) => body.model.exec_order.acyclic_reaches(bp, op) && o.row <= row,
                    _ => o.row >= b.row && o.row <= row,
                })
        })
        .is_some_and(|b| entry_keeps_value(body, table, place, b))
}

fn entry_keeps_value(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel,
    b: &ModelBoundary) -> bool {
    let column = place_column(body, place);
    b.entering.iter().any(|p| table.row_plan_cell(body.function, column, *p)
        .and_then(|o| o.cell.ok()).is_some_and(|c| c.init == crate::facts::table::Init::Own && !titles::has_partial_move(c)))
}

/// cn2 F1 (`JoinWhy`, D18's follow-up): why the place may hold nothing on
/// a stroke from `row` in a "maybe" state: the cause its join or merge
/// records (`moved`, `unassigned`, `imaginary`), from the incoming paths'
/// cells there (`ModelBoundary::merge_cause`, or the branch's join cell),
/// where the stroke runs on from that join with no effect of the place in
/// between. The stroke's text and the contract's OWN.C3 both read it.
pub(super) fn join_why(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, rap: &ResourceAccessPoint,
    row: usize, state: &Permission) -> Option<EmptyCause> {
    if state.init != crate::facts::table::Init::Maybe || rap.is_ref() { return None; }
    let join = place.boundaries.iter().filter(|b| b.row <= row && (b.structure == "join" || b.merge)).max_by_key(|b| b.row)?;
    // (Nothing of the place's own happens between the join and the stroke.)
    let join_pos = body.model.boundary_pos(join);
    if place.boundaries.iter().any(|b| {
        let after_join = match (join_pos, body.model.boundary_pos(b)) {
            (Some(jp), Some(bp)) => b.row != join.row && body.model.exec_order.strictly_acyclic_reaches(jp, bp) && b.row <= row,
            _ => b.row > join.row && b.row <= row,
        };
        after_join && b.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Move | Fx::Repoint | Fx::Drop))
    }) { return None; }
    // (A loop's head, where a later time round comes back: maybe moved where
    // the loop's body moves the place, else not yet given a value, as the
    // head's own dot says, `event_dot_loop_head_maybe_*`.)
    if let Some(lp) = join.looped.as_ref().filter(|_| join.structure == "join" && join.changed && join.branch.is_none()) {
        let moves = place.boundaries.iter().any(|o| o.effects.contains(&Fx::Move)
            && match (lp.head_at, body.model.boundary_pos(o)) {
                (Some(head), Some(pos)) => body.model.exec_order.in_loop(head.block, pos),
                _ => o.row >= lp.head && o.row <= lp.end,
            });
        if moves { return Some(EmptyCause::Moved); }
        // (Entered without one: what last left it empty above the loop, a
        // move, or no assignment at all.)
        let above = place.boundaries.iter().filter(|o| o.effects.iter().any(|e| matches!(e, Fx::Move | Fx::Init))
                && match (lp.head_at, body.model.boundary_pos(o)) {
                    (Some(head), Some(pos)) => body.model.exec_order.before_loop(head.block, pos),
                    _ => o.row < lp.head,
                })
            .max_by_key(|o| (body.model.boundary_pos(o).map(|p| body.model.exec_order.key(p)), o.row));
        return match above {
            Some(o) if o.effects.contains(&Fx::Move) => Some(EmptyCause::Moved),
            Some(_) => None,
            None => Some(EmptyCause::Unassigned),
        };
    }
    join.merge_cause.or_else(|| {
        let branch = *body.branch_hirs.get(join.branch.as_ref()?)?;
        let jc = table.join_cell(body.function.body, branch, &body.model.sites.places[place.place_ix.0 as usize].typed)?;
        (jc.cell.init == crate::facts::table::Init::Maybe).then_some(jc.cell.cause).flatten()
    })
}

/// A move at `at` that is one of an or-pattern's alternatives, `(Some(x),
/// _) | (_, Some(x))`: another alternative moves another source into the
/// same destination on the same row and path, and only the one that
/// matches runs.
fn alternative_move_at(body: &SingleBody, at: rustc_middle::mir::Location) -> bool {
    // (r57k1 F10: alternatives of a pattern, never an `if`'s arms, and
    // on separate alternatives, neither running before the other: a move
    // after the alternatives join, `One(x) | Two(x, _) => drop(x)`, runs
    // whichever matches.)
    let transfers = &body.model.transfers;
    let reach = |a: rustc_middle::mir::Location, b: rustc_middle::mir::Location| body.model.exec_order.acyclic_reaches(
        crate::facts::exec::ExecPos::from(a), crate::facts::exec::ExecPos::from(b));
    transfers.iter().any(|t| t.pattern_alternative && t.at == at && transfers.iter()
        .any(|u| u.pattern_alternative && u.at != at && u.row == t.row && u.leg == t.leg && u.destination == t.destination
            && !reach(u.at, t.at) && !reach(t.at, u.at)))
}

/// Display name of a fact place: a call result `f()` reads as `f`. `None`
/// for a place the program never names: none (a loan whose holder the
/// facts dropped), `<temp>`, or a compiler place
/// (`draw_model::compiler_place`, spelled so that no binding can share
/// its name: a binding the student named `_0` is shown).
fn shown(name: &str) -> Option<String> {
    if name.is_empty() || name.starts_with('<') || crate::facts::draw_model::compiler_place(name) {
        return None;
    }
    Some(name.trim_end_matches("()").trim_start_matches('*').to_owned())
}

/// lfQ (R7): the function node of a closure written where it is called.
const INLINE_CLOSURE: &str = "the inline closure";

/// The dot events after which a column holds nothing more to state (the
/// invariant checker's `END`, `PASS_END` and temporary drops).
const COLUMN_ENDS: &[&str] = &[
    "move", "owner_go_out_of_scope", "ref_go_out_of_scope", "manually_drop_by_hand", "loop_exit_move", "or_alt_move",
    "closure_call", "loop_iterator_drop", "owner_drop_unless_returned", "loop_end", "tuple_temp_drop", "temporary_drop", "dead_else_note",
];

#[derive(Clone)]
/// Pending dot collected across all columns so `titles::apply_approx_notes`
/// attaches loop one-pass notes and other `ApproxNote`s before SVG emission.
struct SingleDot {
    /// The unchanged axis and brush of the pending let receiving this input.
    staged_stem: Option<(i64,bool)>,
    // An exit can be drawn beside a continuing lane even when both
    // paths share a leg in the model. This describes layout only.
    exit_spur: bool,
    // The separate terminal within the same pointer target.
    exit_junction: Option<(i64, i64)>,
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
    /// S4: structured exit & drop metadata parallel to `lines`.
    metas: Vec<LineMeta>,
    drop: bool,
    notes: Vec<titles::DotNote>,
    /// Its row is in a region that never runs (N2): it describes the
    /// checked path only.
    dead: bool,
    /// Task A: what the dot stands for (`MarkIdentity`).
    identity: MarkIdentity,
    /// S5d (`RV3_CONTRACT=1`): the dot's contract handle, written as
    /// `data-rv-mark` with the dot (`contract::MarkHandle::Dot`).
    contract_mark: Option<contract::MarkHandle>,
    /// The mark it draws, where the lines come from the graph.
    mark: Option<crate::facts::marks::Mark>,
}

// The SVG pass coalesces coincident copies of a mark. A neighbour's
// explanatory clause must reach each copy or their titles would diverge.
/// agg2 (D82.2): what the code does to each `static` it uses, from MIR:
/// a place reached through the static's address (rustc's static identity,
/// `check_static_ptr`) is read (copied), written (with the old value's
/// drop, a `Drop` of it), or borrowed (into a binding, or passed to a
/// call), and a static's address passed to a call is a shared borrow of
/// it. Statics have no lifetime column.
#[derive(Debug, Clone)]
struct StaticStatement {
    row: usize,
    item: rustc_hir::def_id::DefId,
    name: String,
    text: String,
    holder: Option<rustc_middle::mir::Local>,
}

fn static_statements<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> Vec<StaticStatement> {
    use rustc_middle::mir::{Local, Operand, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
    // (The static a local holds the address of: `_2 = const {alloc: &T}`.)
    let address = |local: Local| -> Option<rustc_hir::def_id::DefId> {
        body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
            StatementKind::Assign(a) if a.0.as_local() == Some(local) => match &a.1 {
                Rvalue::Use(Operand::Constant(c)) => c.check_static_ptr(tcx),
                _ => None,
            },
            _ => None,
        })
    };
    let through = |place: &Place<'tcx>| (place.projection.first() == Some(&ProjectionElem::Deref)).then(|| address(place.local)).flatten();
    let name = |def: rustc_hir::def_id::DefId| tcx.item_name(def).to_string();
    let line = |span: rustc_span::Span| tcx.row_of(span.source_callsite()).0;
    let styled = |n: &str| styled_name_html(n);
    let noun = |ty: rustc_middle::ty::Ty<'tcx>| if crate::facts::value_flow::always_needs_drop(tcx, ty, body.typing_env(tcx)) { "resource" } else { "value" };
    let user = |local: Local| body.local_decls[local].is_user_variable();
    let label = |local: Local| body.var_debug_info.iter().find_map(|v| match v.value {
        rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(local) => Some(v.name.to_string()),
        _ => None,
    });
    // (The call a temporary is passed to, one the student wrote.)
    let callee_of = |local: Local| body.basic_blocks.iter().find_map(|d| match &d.terminator().kind {
        TerminatorKind::Call { func, args, fn_span, .. } if !fn_span.from_expansion()
            && args.iter().any(|a| a.node.place().is_some_and(|p| p.local == local && p.projection.is_empty())) =>
            crate::facts::draw_model::callee_name(tcx, func, *fn_span),
        _ => None,
    });
    // (The binding a temporary reference goes on into, `r = &mut (*_3)`.)
    let holder_of = |local: Local| body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if user(a.0.local) && a.0.projection.is_empty() => match &a.1 {
            Rvalue::Ref(_, _, p) if p.local == local && p.projection.as_slice() == [ProjectionElem::Deref] => Some(a.0.local),
            Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) if p.as_local() == Some(local) => Some(a.0.local),
            _ => None,
        },
        _ => None,
    });
    // (txfix28 C069: what a copy reads, the static's whole value or a
    // part of it, `ORIGIN.x` (MIR `copy ((*_1).0: i32)`), an element,
    // `PRIMES[0]` (`copy (*_1)[_2]`), by the place's projection.)
    let copied_part = |p: &Place<'tcx>, def: rustc_hir::def_id::DefId| -> String {
        let mut path = name(def);
        let mut element = false;
        for j in 1..p.projection.len() {
            let base = Place::ty_from(p.local, &p.projection[..j], body, tcx).ty;
            match p.projection[j] {
                ProjectionElem::Field(f, _) if !element => match base.kind() {
                    rustc_middle::ty::Adt(adt, _) if adt.is_struct() => path = format!("{path}.{}", adt.non_enum_variant().fields[f].name),
                    rustc_middle::ty::Tuple(_) => path = format!("{path}.{}", f.index()),
                    _ => return format!("Part of {}'s value is copied", styled(&name(def))),
                },
                ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } if !element => element = true,
                _ => return format!("Part of {}'s value is copied", styled(&name(def))),
            }
        }
        match (p.projection.len(), element) {
            (1, _) => format!("{}'s value is copied", styled(&name(def))),
            (_, true) => format!("An element of {} is copied", styled(&path)),
            _ => format!("{} is copied", styled(&path)),
        }
    };
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum StaticKind { Held(Local), Other, PlainAssign, Reassign }
    let mut out: Vec<(usize, rustc_hir::def_id::DefId, String, StaticKind)> = Vec::new();
    let mut push = |row: usize, n: rustc_hir::def_id::DefId, text: String, kind: StaticKind| {
        if !out.iter().any(|(r, s, t, _)| *r == row && *s == n && *t == text) { out.push((row, n, text, kind)); }
    };
    for data in body.basic_blocks.iter() {
        // (A write's old value dropped first: `LOG = v` drops LOG's `Vec`.)
        let mut dropped: Option<rustc_hir::def_id::DefId> = None;
        for st in &data.statements {
            let StatementKind::Assign(a) = &st.kind else { continue };
            if st.source_info.span.from_expansion() { continue; }
            let row = line(st.source_info.span);
            let mut reads: Vec<&Place<'tcx>> = Vec::new();
            match &a.1 {
                Rvalue::Use(Operand::Copy(p)) | Rvalue::CopyForDeref(p) => reads.push(p),
                Rvalue::BinaryOp(_, ops) => for op in [&ops.0, &ops.1] { if let Operand::Copy(p) = op { reads.push(p); } },
                Rvalue::UnaryOp(_, Operand::Copy(p)) | Rvalue::Cast(_, Operand::Copy(p), _) => reads.push(p),
                Rvalue::Ref(_, kind, p) => if let Some(def) = through(p) {
                    let mutable = matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. });
                    // (D34, STATIC.F1: no loan keeps a static borrowed; the
                    // reference to it is said, not a borrow.)
                    let kind = if mutable { "mutable" } else { "shared" };
                    let held = if user(a.0.local) && a.0.projection.is_empty() { Some(a.0.local) } else { holder_of(a.0.local) };
                    if let Some((local, by)) = held.and_then(|l| Some((l, label(l)?))) {
                        push(row, def, format!("{} holds a {kind} reference to {}", styled(&by), styled(&name(def))), StaticKind::Held(local));
                    } else if let Some(callee) = callee_of(a.0.local) {
                        push(row, def, format!("A {kind} reference to {} is passed to {}", styled(&name(def)), styled(&callee)), StaticKind::Other);
                    }
                },
                _ => {}
            }
            // (A copy into a binding, `let n = COUNT;`, is its transfer's,
            // stated with the static.)
            for p in reads.into_iter().filter(|_| !(user(a.0.local) && a.0.projection.is_empty())) {
                if let Some(def) = through(p) { push(row, def, copied_part(p, def), StaticKind::Other); }
            }
            if let Some(def) = through(&a.0) {
                let n = name(def);
                let (text, kind) = if dropped == Some(def) {
                    let note = crate::ty_notes::drop_note(tcx, rustc_middle::ty::TypingEnv::post_analysis(tcx, body.source.def_id()), a.0.ty(body, tcx).ty);
                    (format!("{} acquires ownership of a new resource; its previous resource{} is dropped{}", styled(&n), note.holds, note.after), StaticKind::Reassign)
                } else { (format!("{} is assigned a new {}", styled(&n), noun(a.0.ty(body, tcx).ty)), StaticKind::PlainAssign) };
                push(row, def, text, kind);
            }
            dropped = None;
        }
        match &data.terminator().kind {
            TerminatorKind::Drop { place, .. } => dropped = through(place),
            // (A static's own address passed to a call, `HITS.fetch_add(..)`:
            // a shared borrow of it.)
            TerminatorKind::Call { func, args, fn_span, .. } if !fn_span.from_expansion() => {
                let row = line(*fn_span);
                for arg in args {
                    let Some(p) = arg.node.place().filter(|p| p.projection.is_empty()) else { continue };
                    let Some(def) = address(p.local).filter(|def| !tcx.is_mutable_static(*def)) else { continue };
                    let Some(callee) = crate::facts::draw_model::callee_name(tcx, func, *fn_span) else { continue };
                    push(row, def, format!("A shared reference to {} is passed to {}", styled(&name(def)), styled(&callee)), StaticKind::Other);
                }
            }
            _ => {}
        }
        // (A `Drop` ends its block: the write it replaces opens the next.)
        if let Some(def) = dropped {
            if let TerminatorKind::Drop { target, .. } = data.terminator().kind {
                for st in &body.basic_blocks[target].statements {
                    let StatementKind::Assign(a) = &st.kind else { continue };
                    if through(&a.0) != Some(def) { continue; }
                    let n = name(def);
                    let note = crate::ty_notes::drop_note(tcx, rustc_middle::ty::TypingEnv::post_analysis(tcx, body.source.def_id()), a.0.ty(body, tcx).ty);
                    push(line(st.source_info.span), def, format!("{} acquires ownership of a new resource; its previous resource{} is dropped{}", styled(&n), note.holds, note.after), StaticKind::Reassign);
                }
            }
        }
    }
    // (Each static named once per function: what it is.)
    let mut seen = BTreeSet::new();
    let mut with_clause: Vec<(usize, rustc_hir::def_id::DefId, String, StaticKind)> = Vec::new();
    for (row, n, text, kind) in out {
        let first = seen.insert((n.krate.as_u32(), n.index.as_u32()));
        // (A write whose old value's drop gives it its own clause.)
        if kind == StaticKind::PlainAssign && with_clause.iter().any(|(r, m, _, k)| *r == row && *m == n && *k == StaticKind::Reassign) { continue; }
        let text = if first { format!("{text}. {} is a static: it lives for the whole program and is never dropped", styled(&name(n))) } else { text };
        with_clause.push((row, n, text, kind));
    }
    with_clause.into_iter().map(|(row, item, text, kind)| StaticStatement {
        row, item, name: name(item), text,
        holder: if let StaticKind::Held(l) = kind { Some(l) } else { None },
    }).collect()
}

/// fubatch3 item 1: the call that never returns a place's path ends at,
/// with nothing after it on the place's lane: the body of a function or
/// closure that never returns (`if k > 3 { panic!() } else { loop {} }`),
/// a panic in an arm. MIR has no scope end there, only the call's cleanup
/// edge: the place is dropped only as a panic unwinds, if its cleanup drops
/// it. The call is the terminator of the block the path ends in. (Also a
/// macro's own failing path, `assert!`'s: txfix3 item 5 lifted D41.1's
/// exception there, "that's not an end of scope". Not a call that ends the
/// process, which R12 states. Not a temporary, whose exit note says what
/// the call's cleanup does with it.) The renderer also requires that
/// no other account of the end applies (`diverging_exit`, `panic_exit`).
pub(super) fn never_exit_call(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, b: &ModelBoundary) -> Option<rustc_middle::mir::Location> {
    if b.structure != "fn_exit" || b.at.is_some() || b.never_returns.is_some() { return None; }
    if crate::svg_generator::hover_messages::is_temporary_name(&place.name) || place.locals.iter().any(|l| body.temp_sources.contains_key(l))
        || place.locals.first().is_some_and(|l| body.model.temporaries.get(&l.index()).is_some_and(|t| t.name == place.name)) { return None; }
    let at = segment_location(b.point)?;
    let call = body.diverging.keys().copied().find(|d| d.block == at.block && d.statement_index >= at.statement_index)?;
    process_exit_call(body, call).is_none().then_some(call)
}

/// agg5 (1682): the call a path end of a place with nothing to drop is at,
/// where that call never returns and doesn't start a panic (`quit()`, a
/// closure that loops forever): the end of an arm's path whose model
/// boundary rgap2's `never_departures` doesn't give the call (it gives
/// only places with something to drop). No scope ends there.
pub(super) fn quiet_never_return(body: &SingleBody, rap: &ResourceAccessPoint, b: &ModelBoundary) -> Option<(rustc_middle::mir::Location, String)> {
    if b.never_returns.is_some() || b.structure != "fn_exit" || b.leg.is_empty() || !(rap.is_ref() || rap.drops_nothing()) { return None; }
    if !b.route.as_ref().is_some_and(|r| r.kind.is_none() && r.written.is_none()) { return None; }
    let at = segment_location(b.point)?;
    body.diverging.get(&at).filter(|(call, panics, _)| !*panics && !call.is_empty()).map(|(call, ..)| (at, call.clone()))
}

fn append_drop_note(dots: &mut [SingleDot], index: usize, text: &str, identity: &MarkIdentity, line_key: Option<LineKey>) {
    append_drop_note_meta(dots, index, text, identity, line_key, LineMeta::default());
}

fn append_drop_note_meta(dots: &mut [SingleDot], index: usize, text: &str, identity: &MarkIdentity, line_key: Option<LineKey>, meta: LineMeta) {
    let d = &dots[index];
    let key = (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y);
    let want = rendered_line(text, &meta);
    // (S5d, contract mode only: the note's own effects are what this line
    // states, `data-rv-stmt`; not every line of the dot.)
    let tokens: Vec<String> = if contract_mode() { identity.effects.iter().map(crate::facts::draw_model::sites::effect_stmt).collect() } else { Vec::new() };
    for d in dots.iter_mut().filter(|d| (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y) == key) {
        match d.lines.iter().enumerate().position(|(i, line)| rendered_line(line, d.metas.get(i).unwrap_or(&LineMeta::default())) == want) {
            // (S5e: a line of the same words states this one's tags too.)
            Some(i) => if !tokens.is_empty() || !meta.tokens.is_empty() {
                if d.metas.len() <= i { d.metas.resize(i + 1, LineMeta::default()); }
                absorb_tokens(&mut d.metas[i].tokens, &tokens);
                d.metas[i].absorb_claims(&meta);
                absorb_tokens(&mut d.metas[i].tokens, &meta.tokens);
            },
            None => {
                let mut meta = meta.clone();
                absorb_tokens(&mut meta.tokens, &tokens);
                d.lines.push(text.to_owned()); d.keys.push(line_key); d.metas.push(meta);
            }
        }
        d.identity.extend(identity);
    }
}

/// `RV3_CONTRACT=1`: the contract check's statement tags are written.
fn contract_mode() -> bool {
    std::env::var_os("RV3_CONTRACT").is_some_and(|v| v == "1")
}

impl SingleDot {
    fn push_note_once(&mut self, note: titles::DotNote) {
        if !self.notes.contains(&note) { self.notes.push(note); }
    }
}

impl titles::ApproxDot for SingleDot {
    fn hash(&self) -> u64 { self.hash }
    fn row(&self) -> usize { self.row }
    fn is_event(&self) -> bool { true }
    fn events(&self) -> &[&'static str] { &self.events }
    fn projected_access(&self) -> bool { self.projected_access }
    fn push_note(&mut self, note: titles::DotNote) {
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
}

struct Ctx<'a> {
    body: &'a SingleBody,
    table: &'a StateTable,
    rap: &'a ResourceAccessPoint,
    place: &'a crate::facts::draw_model::PlaceModel,
    cols: &'a BodyColumns<'a>,
}

impl<'a> Ctx<'a> {

    fn owns(&self, place: &crate::facts::EndPlace) -> bool {
        self.body.model.sites.places[self.place.place_ix.0 as usize].typed.contains(&place.id())
    }

    /// bkfix 10: on this column's mark at `row`, `h`, another holder of
    /// `end` that is drawn and last used on this row or an earlier one, and
    /// that this column holds a reborrow taken through, states its own last
    /// use on its own mark (c6_11 `s` beside `self`, c9_04 `x` beside `v`).
    /// The renderer says it there only and the contract owes it there only.
    /// (On the holder's own mark, the last use of a reborrow from it,
    /// `raw_pair` from `through`, is why its borrow lasts: not this.) Only
    /// where this column is itself last used on this row, so the mark
    /// states the last use that ends its part (`s`'s, `x`'s); on an exit
    /// or arm after its last use, the other holder's is its reason.
    pub(super) fn holder_states_its_own_end(&self, end: &crate::facts::draw_model::EndOccurrence, lender_side: bool, row: usize,
        row_ends: &[usize], h: &crate::facts::draw_model::EndHolder) -> bool {
        !lender_side && !self.owns(&h.place)
            && end.columns.contains(&h.place.name) && self.cols.column_for_place(self.body.function.body, &h.place.id()).is_some()
            && h.last_at.map_or_else(|| h.last_use.is_some_and(|l| l <= row),
                |last_at| self.body.model.exec_order.can_reach(last_at, end.occurrence.at))
            && row_ends.iter().any(|&i| self.body.model.ends[i].holders.iter().any(|o| self.owns(&o.place) && o.live && o.last_use == Some(row)))
            && self.table.loans(self.body.function).any(|(_, i)| self.body.model.sites.places[self.place.place_ix.0 as usize].typed.iter().any(|p| i.holders.contains(p))
                && i.through.as_deref() == Some(h.place.name.as_str()))
    }

    fn column_key(&self) -> RowPlanColumn<'_> {
        RowPlanColumn {
            places: &self.body.model.sites.places[self.place.place_ix.0 as usize].typed,
            // (A compiler temporary's place: its synthetic cells.)
            synthetic: self.body.model.sites.places.get(self.place.place_ix.0 as usize).and_then(|p| p.synthetic.as_ref()),
        }
    }

    fn cell_before_at(&self, leg: &Leg, row: usize, target_pos: Option<crate::facts::exec::ExecPos>) -> Option<ObservedCell<'a>> {
        let col = self.column_key();
        if let Some(&pt) = self.place.cell_before.get(&(leg.to_owned(), row)) {
            if let Some(obs) = self.table.row_plan_cell(self.body.function, col, pt) {
                return Some(obs);
            }
        }
        self.place.cell_after.iter()
            .filter(|((l, r), &cref)| (l == leg || l.is_empty() || leg.starts_with(l))
                && match (target_pos, self.body.model.cell_ref_pos(cref)) {
                    (Some(tp), Some(cp)) => *r != row
                        && (self.body.model.exec_order.strictly_acyclic_reaches(cp, tp)
                            || (cp.at == tp.at && *r < row)),
                    _ => *r < row,
                })
            .max_by_key(|((l, r), &cref)| (self.body.model.cell_ref_pos(cref).map(|p| self.body.model.exec_order.key(p)), *r, l == leg))
            .and_then(|(_, &cref)| resolve_cell(self.table, self.body.function, col, cref))
    }

    fn cell_after_at(&self, leg: &Leg, row: usize) -> Option<ObservedCell<'a>> {
        let col = self.column_key();
        if let Some(&cref) = self.place.cell_after.get(&(leg.to_owned(), row)) {
            if let Some(obs) = resolve_cell(self.table, self.body.function, col, cref) {
                return Some(obs);
            }
        }
        None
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
    if resource {
        format!("{n} acquires ownership of {}", construction_value(true, c))
    } else {
        format!("{n} is bound to {}", construction_description(false, c, true))
    }
}

/// What `construction_title` says the binding gets: "a new Point value
/// holding …", or "the value inside a new One value: …".
fn construction_value(resource: bool, c: &crate::facts::draw_model::transfers::Construction) -> String {
    construction_description(resource, c, false)
}

fn construction_description(resource: bool, c: &crate::facts::draw_model::transfers::Construction, wrap: bool) -> String {
    use crate::facts::draw_model::transfers::Built;
    let new = match &c.built {
        Built::Tuple => "a new tuple".to_owned(),
        Built::Array => "a new array".to_owned(),
        Built::Named(ctor) => format!("a new {} value", styled_name_html(ctor)),
    };
    // (A whole dereference reads as written, `*r`, not `(*r)`; `(*r).x`
    // keeps its parentheses.)
    let written = |phrase: &PlacePhrase| -> String {
        use crate::facts::place_wording::{PhrasePart, PlacePhrase};
        let mut clean = PlacePhrase::default();
        for part in &phrase.parts {
            match part {
                PhrasePart::Plain(s) => clean.push_plain(s.clone()),
                PhrasePart::Code(code) => {
                    let mut out = code.clone();
                    let mut from = 0;
                    while let Some(start) = out[from..].find("(*").map(|i| from + i) {
                        from = start + 2;
                        let Some(len) = out[from..].find(')') else { break };
                        let inner = out[from..from + len].to_owned();
                        if inner.is_empty() || !inner.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
                            || out[from + len + 1..].starts_with(['.', '[']) { continue; }
                        out.replace_range(start..from + len + 1, &format!("*{inner}"));
                    }
                    clean.push_code(out);
                }
            }
        }
        clean.to_html()
    };
    // Split long descriptions at actual outer operand boundaries,
    // never inside styled code, string literals or nested constructors.
    let list = construction_list(&c.parts, &written, true, &c.fields, wrap && !c.inside);
    if wrap && !c.inside {
        if let Some(parts) = list.as_ref().filter(|l| text_claims::raw(&format!("{new} holding {l}")).split_whitespace().count() > 21) {
            return format!("{new}. It holds {parts}");
        }
    }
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
fn construction_list(parts: &[crate::facts::draw_model::transfers::Part], written: &dyn Fn(&PlacePhrase) -> String, outer: bool, fields: &[Option<String>], wrap: bool) -> Option<String> {
    use crate::facts::draw_model::transfers::{Built, Part};
    let noun = |built: &Built| built.noun_phrase().to_html();
    let values = |n: usize| format!("{n} value{}", if n == 1 { "" } else { "s" });
    let named: Vec<String> = parts.iter().filter_map(|part| Some(match part {
        Part::Moved(place) => format!("{} (moved in)", written(place)),
        Part::Copied(place) => format!("a copy of {}", written(place)),
        // (D17: a callee as written, "returned by make"; a call described
        // in words, "the inline closure call", says what it returns.)
        Part::Returned { callee, resource } if callee.is_prose() =>
            format!("the {} {} returns", if *resource { "resource" } else { "value" }, callee.to_html()),
        Part::Returned { callee, resource } => crate::facts::draw_model::result_noun_words(
            if *resource { "the resource" } else { "the value" }, &callee.to_plain(), &|n: &str| styled_name_html(n)),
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
            let inner = if outer && !deeper { construction_list(parts, written, false, &[], false) } else { None };
            // Count immediate members. A tuple in an array is one element.
            if matches!(built, Built::Array) && matches!(parts.as_slice(), [Part::Nested { built: Built::Tuple, .. }]) {
                "an array containing one tuple".to_owned()
            } else {
                format!("{} (which holds {})", noun(built), inner.unwrap_or_else(|| values(parts.len())))
            }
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
    if wrap && text_claims::raw(&items.join(" and ")).split_whitespace().count() > 23 {
        return Some(items.join(". It also holds "));
    }
    match items.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        [init @ .., last] => Some(format!("{} and {last}", init.join(", "))),
    }
}

fn arrow_row(arrow: &Arrow) -> usize {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. } | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row,
    }
}

/// Preserve the figure's presentation order. Compiler identities decide
/// equality and routing; words decide only display order, as they did before
/// endpoint identities were retained.
fn arrow_presentation_cmp(model: &crate::facts::draw_model::BodyModel, a: &Arrow, b: &Arrow) -> std::cmp::Ordering {
    use crate::facts::draw_model::Lender;
    let lender_order = |l: &Lender| match l {
        Lender::Column(Endpoint::Caller) => (0u8, String::new(), 0usize),
        Lender::Column(Endpoint::Temporary(p)) => (3, String::new(), p.local.index()),
        Lender::Column(p) => (1, model.endpoint_wording(p).to_owned(), 0),
        Lender::Deref(p) => (2, model.endpoint_wording(p).to_owned(), 0),
    };
    let ep_order = |e: &Endpoint, as_to: bool| -> String {
        match e {
            Endpoint::Call(_) | Endpoint::CallSite(_) => {
                let name = if e.call_at().and_then(|at| model.calls.get(&at)).is_some_and(|c| c.protocol == Some("index")) {
                    "[]"
                } else {
                    model.endpoint_wording(e)
                };
                if as_to { format!("{name}()") } else { name.to_owned() }
            }
            Endpoint::ClosureCall(_) => format!("closure {}()", model.endpoint_wording(e)),
            Endpoint::Temporary(p) => crate::facts::draw_model::synthetic_name(p),
            Endpoint::Caller => "<return>".to_owned(),
            Endpoint::Scrutinee(k) => match k {
                crate::facts::schema::ScrutineeKind::Match => "<match>".to_owned(),
                crate::facts::schema::ScrutineeKind::IfLet => "<if let>".to_owned(),
                crate::facts::schema::ScrutineeKind::WhileLet => "<while let>".to_owned(),
            },
            Endpoint::Operand(_) => "<operand>".to_owned(),
            _ => model.endpoint_wording(e).to_owned(),
        }
    };
    let tag = |x: &Arrow| match x {
        Arrow::Move { .. } => 0u8,
        Arrow::Copy { .. } => 1,
        Arrow::Borrow { .. } => 2,
        Arrow::Release { .. } => 3,
        Arrow::Return { .. } => 4,
    };
    tag(a).cmp(&tag(b)).then_with(|| match (a, b) {
        (Arrow::Move { from: f1, to: t1, row: r1 }, Arrow::Move { from: f2, to: t2, row: r2 })
        | (Arrow::Copy { from: f1, to: t1, row: r1 }, Arrow::Copy { from: f2, to: t2, row: r2 }) =>
            (ep_order(f1, false), ep_order(t1, true), r1).cmp(&(ep_order(f2, false), ep_order(t2, true), r2)),
        (Arrow::Borrow { lender: l1, holder: h1, kind: k1, row: r1 }, Arrow::Borrow { lender: l2, holder: h2, kind: k2, row: r2 }) =>
            (ep_order(l1, false), ep_order(h1, true), k1, r1).cmp(&(ep_order(l2, false), ep_order(h2, true), k2, r2)),
        (Arrow::Release { holder: h1, lender: l1, loan: n1, row: r1 }, Arrow::Release { holder: h2, lender: l2, loan: n2, row: r2 }) =>
            (h1.as_ref().map(|p| model.endpoint_wording(p)), l1.as_ref().map(lender_order), n1, r1)
                .cmp(&(h2.as_ref().map(|p| model.endpoint_wording(p)), l2.as_ref().map(lender_order), n2, r2)),
        (Arrow::Return { from: f1, row: r1 }, Arrow::Return { from: f2, row: r2 }) =>
            (ep_order(f1, false), r1).cmp(&(ep_order(f2, false), r2)),
        _ => std::cmp::Ordering::Equal,
    })
}

/// Each column's room left and right of its line, in branch-weight
/// units (`layout::extent` of its place's lane tree), for
/// `compute_column_layout`: the tree `SiteLayout` places the lanes with,
/// so the reserved width and the drawn lanes can't drift.
pub(super) fn column_extents(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeMap<u64, (i64, i64)> {
    bodies.iter().flat_map(|b| &b.graph.columns).map(|c| (c.drawn.hash, (0, c.drawn.lanes.max(1) as i64 - 1))).collect()
}

/// Preserve display labels in ordinary figures. Where two registered
/// columns anywhere in a figure have the same label, serialize their compiler places
/// separately; a scope marker is presentation metadata, not an identity.
pub(super) fn column_identities(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeMap<u64, String> {
        let mut labels: BTreeMap<String, Vec<(u64, rustc_hir::def_id::DefId, String)>> = BTreeMap::new();
        for (&hash, timeline) in &vd.timelines {
            let Some(start) = vd.fn_source_lines.get(&hash) else { continue };
            let Some(body) = bodies.iter().find(|body| body.function.body == start.body) else { continue };
            let rap = &timeline.resource_access_point;
            if rap.is_fn() { continue; }
            let static_def = match rap { ResourceAccessPoint::Owner(owner) => owner.static_def, _ => None };
            let key = if let Some(def) = static_def {
                format!("static{}:{}", def.krate.as_u32(), def.index.as_u32())
            } else {
                let ids = body.model.column_place(vd.column_places.get(&hash).map_or(&[], Vec::as_slice), vd.synthetic_places.get(&hash))
                    .map(|(place, _)| body.model.sites.places[place.place_ix.0 as usize].typed.clone())
                    .unwrap_or_else(|| registered_places(vd, start.body, rap));
                if ids.is_empty() { continue; }
                serde_json::to_string(&ids).unwrap()
            };
            labels.entry(crate::expr_visitor_utils::display_text(rap.name())).or_default().push((hash, start.body, key));
        }
        let mut ids: BTreeMap<u64, String> = labels.into_iter().filter(|(_, columns)| columns.len() > 1).flat_map(|(name, mut columns)| {
            columns.sort_by_key(|(hash, body, places)| (body.krate.as_u32(), body.index.as_u32(), places.clone(), *hash));
            // Compact presentation IDs keep the compiler identity in the
            // registration, without embedding JSON delimiters in SVG IDs.
            columns.into_iter().enumerate().map(move |(index, (hash, body, _))|
                (hash, format!("{name}@b{}_p{index}", body.index.as_u32())))
        }).collect();
        // Preserve the readable field hierarchy in serialization. The
        // parent is selected by compiler-place containment, never by the
        // field's spelling; the suffix below is presentation only.
        let mut registered: Vec<_> = vd.timelines.iter().filter_map(|(&hash, timeline)| {
            let body = vd.fn_source_lines.get(&hash)?.body;
            let places = registered_places(vd, body, &timeline.resource_access_point);
            let depth = places.iter().map(|p| p.projection.len()).min()?;
            Some((depth, hash, body, places, crate::expr_visitor_utils::display_text(timeline.resource_access_point.name())))
        }).collect();
        registered.sort_by_key(|(depth, hash, ..)| (*depth, *hash));
        for (depth, hash, body, places, name) in &registered {
            let parent = registered.iter().filter(|(d, _, b, parents, _)| d < depth && b == body
                && places.iter().all(|p| parents.iter().any(|parent| parent.contains(p))))
                .max_by_key(|(d, ..)| d);
            let Some((_, parent_hash, _, _, parent_name)) = parent else { continue };
            let Some(parent_id) = ids.get(parent_hash) else { continue };
            if let Some(suffix) = name.strip_prefix(parent_name).filter(|suffix| suffix.starts_with('.')) {
                ids.insert(*hash, format!("{parent_id}{suffix}"));
            }
        }
        ids
}

/// lfF: the columns the single renderer draws nothing for because the
/// model has no place for them (a `static` the facts don't name, D40.3/D34:
/// `let g = GREETING;` states the static on g's own mark). They get no
/// layout slot and no header: a label over an empty column reads as a
/// variable that exists and does nothing.
pub(super) fn placeless_columns(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeSet<u64> {
        let drawn: BTreeSet<u64> = bodies.iter().flat_map(|b| &b.graph.columns).filter(|c| !c.drawn.pieces.is_empty() || !c.drawn.dots.is_empty()).map(|c| c.drawn.hash).collect();
        vd.timelines.iter().filter(|(h, t)| !t.resource_access_point.is_fn() && !drawn.contains(h)).map(|(h, _)| *h).collect()
}

/// The model's drawn arrows and dot positions from a side-effect-free pre-pass,
/// used by `timeline_panel::plan_arrow_stack_rows` to compute exact blank-row
/// insertions without running `untangle` or Handlebars rendering.
pub(super) struct PlannedArrows {
    pub(super) events: Vec<(usize, crate::svg_generator::data::GivenArrow)>,
    pub(super) ends: BTreeMap<(usize, u64), i64>,
    pub(super) end_ys: BTreeMap<(usize, u64), i64>,
    pub(super) arm_tracks: BTreeMap<usize, i64>,
    pub(super) instances: BTreeMap<usize, InstanceKey>,
    pub(super) dots: Vec<(u64, i64, i64, usize)>,
}

/// Plans the model's drawn arrows and dot positions on the current provisional
/// `vd.rows`, with contract recording suppressed and no SVG/untangle output.
pub(super) fn plan_arrows(
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    rctx: &mut RenderCtx,
) -> Option<PlannedArrows> {
    if vd.rows.is_none() {
        return None;
    }
    let mut dummy_output = BTreeMap::new();
    let dummy_registry = Handlebars::new();
    let mut planned = None;
    rctx.without_contract_recording(|rctx| {
        let bodies = std::rc::Rc::clone(&rctx.bodies);
        render_with(
            &bodies,
            &mut dummy_output,
            vd,
            layout,
            &dummy_registry,
            0,
            Some(&mut planned),
            rctx,
        );
    });
    planned
}

/// Renders every column from its model. Returns `(lowest painted y, updated width)`.
pub(super) fn render(
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    let bodies = std::rc::Rc::clone(&rctx.bodies);
    render_with(&bodies, output, vd, layout, registry, width, None, rctx)
}

#[allow(clippy::too_many_arguments)]
fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    plan_out: Option<&mut Option<PlannedArrows>>,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    render::render_with(bodies, output, vd, layout, registry, width, plan_out, rctx)
}

/// tr2: what a `_` parameter's header note says (`SingleBody::wild_params`):
/// the argument comes from the caller into a parameter that binds no name,
/// so the function never uses it; a reference's loan goes on in the caller
/// at least until the call returns; a value the parameter owns is dropped
/// when the function returns (a parameter, unlike `let _ = x`, takes the
/// argument).
fn wild_params<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, def_id: rustc_span::def_id::LocalDefId, lasts: &str) -> Vec<(usize, String, &'static str)> {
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
            (format!("The reference the caller passes for the `_` parameter binds no name: {f} never uses it, and the caller's borrow continues {lasts}"),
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

/// fubatch2 item 3: every call's arguments that are whole locals, by
/// position (`SingleBody::local_call_args`).
fn local_call_args(body: &rustc_middle::mir::Body<'_>) -> BTreeMap<Location, Vec<Option<rustc_middle::mir::Local>>> {
    use rustc_middle::mir::{Operand, TerminatorKind};
    body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        let TerminatorKind::Call { args, .. } = &data.terminator().kind else { return None };
        let locals = args.iter().map(|a| match &a.node {
            Operand::Move(p) | Operand::Copy(p) if p.projection.is_empty() => Some(p.local),
            _ => None,
        }).collect();
        Some((body.terminator_loc(bb), locals))
    }).collect()
}

/// A place reached through a static's address: `*_2` with `_2 = const
/// {alloc: &T}`, also through the reborrows and copies MIR stages it in
/// (rustc's static identity, `check_static_ptr`).
fn through_static<'a, 'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, place: rustc_middle::mir::Place<'tcx>,
    assigned: &dyn Fn(rustc_middle::mir::Local) -> Option<&'a rustc_middle::mir::Rvalue<'tcx>>, depth: usize) -> Option<rustc_hir::def_id::DefId> {
    use rustc_middle::mir::{Operand, Rvalue};
    if depth > 8 || place.projection.first() != Some(&rustc_middle::mir::ProjectionElem::Deref) { return None; }
    match assigned(place.local) {
        Some(Rvalue::Use(Operand::Constant(c))) => c.check_static_ptr(tcx),
        Some(Rvalue::Ref(_, _, p)) => through_static(tcx, *p, assigned, depth + 1),
        Some(Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _)) if p.projection.is_empty() =>
            through_static(tcx, tcx.mk_place_deref(*p), assigned, depth + 1),
        _ => None,
    }
}

/// agg3 (D83): the static a reference made or passed on by `rvalue`
/// points into (`&PRIMES`, `&ORIGIN.x`, the `&[i32]` cast of `&PRIMES`).
fn static_reference_read<'a, 'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, rvalue: &rustc_middle::mir::Rvalue<'tcx>,
    assigned: &dyn Fn(rustc_middle::mir::Local) -> Option<&'a rustc_middle::mir::Rvalue<'tcx>>) -> Option<rustc_hir::def_id::DefId> {
    use rustc_middle::mir::{Operand, Rvalue};
    match rvalue {
        Rvalue::Ref(_, _, p) => through_static(tcx, *p, assigned, 0),
        Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) | Rvalue::Cast(_, Operand::Copy(p) | Operand::Move(p), _) if p.projection.is_empty() =>
            through_static(tcx, tcx.mk_place_deref(*p), assigned, 0),
        _ => None,
    }
}

/// agg3 (D83): every store of a reference into a static (`r = &(*_3)` with
/// `_3 = const {alloc: &i32}`), by MIR location: the static's path.
fn static_reference_stores<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> BTreeMap<rustc_middle::mir::Location, String> {
    use rustc_middle::mir::StatementKind;
    let assigned = |local: rustc_middle::mir::Local| body.basic_blocks.iter().flat_map(|data| &data.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(local) => Some(&a.1), _ => None,
    });
    let mut out = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, st) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &st.kind else { continue };
            if !a.0.ty(body, tcx).ty.is_ref() { continue; }
            if let Some(def) = static_reference_read(tcx, &a.1, &assigned) {
                out.insert(rustc_middle::mir::Location { block, statement_index }, tcx.def_path_str(def));
            }
        }
    }
    out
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
    use rustc_middle::mir::{Local, Operand, Rvalue, StatementKind, TerminatorKind, RETURN_PLACE};
    let assigned = |local: Local| body.basic_blocks.iter().flat_map(|data| &data.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(local) => Some(&a.1), _ => None,
    });
    let reads_static = |t: &crate::facts::draw_model::transfers::Transfer| body[t.at.block].statements.get(t.at.statement_index).is_some_and(|s| match &s.kind {
        StatementKind::Assign(a) => match &a.1 {
            // (A field of a returned aggregate: the operand it reads.)
            Rvalue::Aggregate(_, ops) => t.proof.operand.and_then(|o| ops.get(rustc_abi::FieldIdx::from_usize(o)))
                .and_then(Operand::place).is_some_and(|p| p.projection.is_empty() && through_static(tcx, tcx.mk_place_deref(p), &assigned, 0).is_some()),
            rvalue => static_reference_read(tcx, rvalue, &assigned).is_some(),
        },
        _ => false,
    });
    let mut statics = BTreeSet::new();
    let into_vec = |at: &Location| *at == body.terminator_loc(at.block)
        && matches!(&body[at.block].terminator().kind, TerminatorKind::Call { func, .. }
            if func.const_fn_def().is_some_and(|(def, _)| tcx.is_diagnostic_item(rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe"), def)));
    let (mut elements, mut constants) = (BTreeSet::new(), BTreeSet::new());
    for (i, t) in transfers.iter().enumerate() {
        if t.local == RETURN_PLACE && !t.returned && matches!(t.how, "move" | "copy") && t.producer.as_ref().is_some_and(into_vec) {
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

/// txfix14: `SingleBody::aggregated_into`, by MIR.
fn aggregated_into(body: &rustc_middle::mir::Body<'_>) -> BTreeMap<rustc_middle::mir::Local, Vec<rustc_middle::mir::Local>> {
    use rustc_middle::mir::{Operand, Rvalue, StatementKind};
    let mut out: BTreeMap<rustc_middle::mir::Local, Vec<rustc_middle::mir::Local>> = BTreeMap::new();
    for st in body.basic_blocks.iter().flat_map(|d| &d.statements) {
        let StatementKind::Assign(a) = &st.kind else { continue };
        let Rvalue::Aggregate(_, ops) = &a.1 else { continue };
        let Some(dest) = a.0.as_local() else { continue };
        for op in ops {
            let Operand::Move(p) = op else { continue };
            let Some(l) = p.as_local() else { continue };
            let into = out.entry(l).or_default();
            if !into.contains(&dest) { into.push(dest); }
        }
    }
    out
}

/// home1: where each local's whole value is moved into another local
/// (`SingleBody::moved_into`), by MIR: an assignment to a whole local whose
/// operand (of a use or an aggregate) moves the whole of another, with the
/// row it is on. `match Some(make())`: `_2 = make()`, `_1 = Some(move _2)`.
fn moved_into<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> BTreeMap<rustc_middle::mir::Local, Vec<(rustc_middle::mir::Local, usize)>> {
    use rustc_middle::mir::{Operand, Rvalue, StatementKind};
    let mut out: BTreeMap<rustc_middle::mir::Local, Vec<(rustc_middle::mir::Local, usize)>> = BTreeMap::new();
    for data in body.basic_blocks.iter() {
        for st in &data.statements {
            let StatementKind::Assign(a) = &st.kind else { continue };
            if !a.0.projection.is_empty() { continue; }
            let ops: Vec<&Operand<'_>> = match &a.1 {
                Rvalue::Aggregate(_, ops) => ops.iter().collect(),
                Rvalue::Use(op) => vec![op],
                _ => Vec::new(),
            };
            let row = tcx.row_of(st.source_info.span.source_callsite()).0;
            for op in ops {
                let Operand::Move(p) = op else { continue };
                if !p.projection.is_empty() || p.local == a.0.local { continue; }
                let into = out.entry(p.local).or_default();
                if !into.contains(&(a.0.local, row)) { into.push((a.0.local, row)); }
            }
        }
    }
    out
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
    model: &BodyModel, labels: &BTreeMap<BranchId, Vec<String>>, macro_branches: &BTreeSet<BranchId>)
    -> BTreeMap<rustc_middle::mir::Location, Option<String>> {
    use rustc_middle::mir::BasicBlock;
    let drops: Vec<rustc_middle::mir::Location> = model.drop_records.iter()
        .filter(|d| d.temporary && d.route == crate::facts::schema::DropRoute::Normal).map(|d| d.id.occurrence.at).collect();
    if drops.is_empty() { return BTreeMap::new(); }
    // (Each labelled branch's arms: the blocks only that arm reaches.)
    // (Branches by their key, `arm_labels`'.)
    let mut entries: BTreeMap<BranchId, BTreeMap<usize, Vec<BasicBlock>>> = BTreeMap::new();
    let mut hirs: BTreeMap<BranchId, rustc_hir::HirId> = BTreeMap::new();
    for s in &facts.switches {
        let (Some(branch), Some(arm)) = (s.branch, s.arm) else { continue };
        let key = crate::facts::draw_model::branch_key(branch);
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
            work.extend(crate::facts::graph::View::RuntimeNormal.successors(body, b));
        }
        seen
    };
    let mut exclusive: Vec<(BranchId, usize, BTreeSet<BasicBlock>)> = Vec::new();
    for (branch, arms) in &entries {
        let reached: BTreeMap<usize, BTreeSet<BasicBlock>> = arms.iter().map(|(arm, e)| (*arm, reach(e))).collect();
        for (arm, blocks) in &reached {
            let only: BTreeSet<BasicBlock> = blocks.iter().copied().filter(|b| reached.iter().all(|(other, bs)| other == arm || !bs.contains(b))).collect();
            exclusive.push((branch.clone(), *arm, only));
        }
    }
    let arms_of = |block: BasicBlock| -> BTreeSet<(BranchId, usize)> {
        exclusive.iter().filter(|(_, _, only)| only.contains(&block)).map(|(b, a, _)| (b.clone(), *a)).collect()
    };
    let words = |branch: &BranchId, arms: &BTreeSet<usize>| -> Option<String> {
        let names = labels.get(branch)?;
        let named: Vec<&String> = arms.iter().map(|a| names.get(*a)).collect::<Option<_>>()?;
        if named.is_empty() { return None; }
        let is_match = hirs.get(branch).is_some_and(|hir| matches!(tcx.hir_node(*hir), rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(..), .. })));
        // (lfS, R8; D75.4: the failure arm of an `if let` with no `else`
        // written is `arm_labels`' `NO_ELSE_LET_ARM`, which `on_arm_path`
        // says as "If the pattern doesn't match".)
        Some(if is_match {
            with_code_spans(&format!("On the `{}` arm", named.iter().map(|n| n.as_str()).collect::<Vec<_>>().join("` or `")))
        } else {
            let [one] = named.as_slice() else { return None };
            crate::svg_generator::hover_messages::on_arm_path(one, styled_name_html)
        })
    };
    let one_branch = |arms: &BTreeSet<(BranchId, usize)>| -> Option<Option<String>> {
        let branches: BTreeSet<&BranchId> = arms.iter().map(|(b, _)| b).collect();
        match branches.iter().collect::<Vec<_>>().as_slice() {
            [] => Some(None),
            [branch] => Some(words(branch, &arms.iter().map(|(_, a)| *a).collect())),
            _ => None,
        }
    };
    drops.into_iter().map(|at| {
        // (The arms the drop itself is in.)
        let arms_at_drop = arms_of(at.block);
        let mut outer = one_branch(&arms_at_drop);
        // Several failing tests can enter the same else arm. Only
        // qualify a destructor by the tests whose edges reach it.
        if let Some((branch, arm)) = arms_at_drop.first().filter(|_| arms_at_drop.len() == 1) {
            let hir = hirs[branch];
            let tests = crate::facts::draw_model::release_ends::entry_tests(tcx, body, facts,
                crate::facts::SourceArm { branch: hir, index: *arm });
            if !tests.is_empty() {
                let edges: Vec<_> = facts.switches.iter().filter(|s| s.branch == Some(hir) && s.arm == Some(*arm)).collect();
                let reaching: Vec<_> = edges.iter().filter(|s| reach(&[s.edge.successor]).contains(&at.block)).collect();
                if !reaching.is_empty() && reaching.len() < edges.len() {
                    let words: Option<BTreeSet<_>> = reaching.iter().map(|s|
                        tests.iter().find(|(switch, _)| *switch == s.edge.switch).map(|(_, w)| w.as_str())).collect();
                    outer = Some(words.map(|tests| with_code_spans(&format!("If {}",
                        tests.into_iter().collect::<Vec<_>>().join(" or ")))));
                }
            }
        }
        let inputs = facts.temp_drop_inputs.get(&at).map(Vec::as_slice).unwrap_or_default();
        let (dropping, keeping): (Vec<_>, Vec<_>) = inputs.iter().partition(|(_, drops)| *drops);
        let named = if keeping.is_empty() || dropping.is_empty() {
            match outer { Some(None) => Some(String::new()), Some(Some(w)) => Some(w), None => None }
        } else {
            // (The one branch whose arms tell the dropping paths from the others.)
            let arms = |edges: &[&(rustc_middle::mir::Location, bool)]| edges.iter().map(|(from, _)| arms_of(from.block)).collect::<Vec<_>>();
            let (d, k) = (arms(&dropping), arms(&keeping));
            let splits: Vec<&BranchId> = entries.keys().filter(|branch| d.iter().chain(&k).all(|set| set.iter().any(|(b, _)| b == *branch))
                && d.iter().flatten().filter(|(b, _)| b == *branch).all(|da| !k.iter().flatten().any(|ka| ka == da))).collect();
            match (splits.as_slice(), outer) {
                ([branch], Some(None)) => words(branch, &d.iter().flatten().filter(|(b, _)| b == *branch).map(|(_, a)| *a).collect()),
                _ => None,
            }
        };
        (at, named)
    }).collect()
}

/// tr2: the effects a dot's line states: those of the dot's effects whose
/// MIR occurrence its `LineKey` names (an end's phase for an end), else all
/// of the dot's effects.
fn line_tokens(effects: &[EffectId], key: Option<LineKey>, at: &BTreeMap<EffectId, ((usize, usize), bool)>) -> Vec<String> {
    line_effects(effects, key, at).into_iter().map(crate::facts::draw_model::sites::effect_stmt).collect()
}

/// The effects a dot's line states: those at its `LineKey`, else all of the dot's.
fn line_effects<'e>(effects: &'e [EffectId], key: Option<LineKey>, at: &BTreeMap<EffectId, ((usize, usize), bool)>) -> Vec<&'e EffectId> {
    if let Some((x, y, phase)) = key {
        let own: Vec<&EffectId> = effects.iter().filter(|t| at.get(*t).is_some_and(|(k, end)| *k == (x, y) && *end == (phase == 1))).collect();
        if !own.is_empty() { return own; }
    }
    effects.iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_body(index: u32, name: &str) -> crate::facts::effects::BodyId {
        use rustc_hir::def_id::{DefId, DefIndex, LOCAL_CRATE};
        crate::facts::effects::BodyId::new(DefId { krate: LOCAL_CRATE, index: DefIndex::from_u32(index) }, name.to_owned())
    }

    #[test]
    fn body_identity_does_not_depend_on_its_diagnostic_label() {
        assert_eq!(test_body(1, "first"), test_body(1, "renamed"));
        assert_ne!(test_body(1, "value"), test_body(2, "value"));
    }

    #[test]
    fn mark_effects_retain_body_identity() {
        // identity_figure_columns.rs has independent moves of _1 in two
        // bodies. Attribute tokens are body-relative; they cannot be used
        // as the identity of an effect before serialization.
        let effect = |index: u32, name: &str| EffectId {
            body: test_body(index, name),
            occurrence: crate::facts::Occurrence { at: Location::START, exit: None, successor: None },
            slot: crate::facts::effects::EffectSlot::Place(PlaceId {
                local: rustc_middle::mir::Local::from_usize(1), projection: Vec::new(),
            }),
            role: Fx::Move,
        };
        let (first, second) = (effect(1, "first"), effect(2, "second"));
        assert_eq!(effect_token(&first), effect_token(&second));
        let mut a = MarkIdentity::default();
        a.effect(first.clone());
        let mut b = MarkIdentity::default();
        b.effect(second.clone());
        a.extend(&b);
        a.extend(&b);
        assert_eq!(a.effects, vec![first, second]);
    }

    #[test]
    fn line_effects_select_the_exact_occurrence_and_phase() {
        let at = Location { block: rustc_middle::mir::BasicBlock::from_usize(10), statement_index: 2 };
        let effect = |role, successor| EffectId {
            body: test_body(1, "main"),
            occurrence: crate::facts::Occurrence { at, exit: None, successor },
            slot: crate::facts::effects::EffectSlot::Structural("test"), role,
        };
        let input = effect(Fx::Borrow, None);
        let end = effect(Fx::BorrowEnd, Some(Location::START));
        let effects = vec![input.clone(), end.clone()];
        let keys = BTreeMap::from([(input.clone(), ((3, 2), false)), (end.clone(), ((3, 2), true))]);
        assert_eq!(line_effects(&effects, Some((3, 2, 0)), &keys), vec![&input]);
        assert_eq!(line_effects(&effects, Some((3, 2, 1)), &keys), vec![&end]);
        assert_eq!(line_effects(&effects, None, &keys), effects.iter().collect::<Vec<_>>());
    }

    #[test]
    fn leg_arms_retain_compiler_branch_identity() {
        let arms = vec![(BranchId(17), 0), (BranchId(23), 1)];
        assert_eq!(leg_arms(&Leg::default()), vec![]);
        assert_eq!(leg_arms(&Leg(arms.clone())), arms);
    }

    #[test]
    fn fact_names_read_as_written() {
        assert_eq!(shown("as_bytes()").as_deref(), Some("as_bytes"));
        assert_eq!(shown("*s").as_deref(), Some("s"));
        assert_eq!(shown("<operand>"), None);
        // (A compiler place by its MIR local: never shown, whatever the
        // body's bindings are called; a binding the student named `_0` or
        // `_5` is shown, CR20.)
        let temp = |local: usize, projection| crate::facts::draw_model::synthetic_name(&crate::facts::PlaceId { local: rustc_middle::mir::Local::from_usize(local), projection });
        assert_eq!(shown(&temp(0, Vec::new())), None);
        assert_eq!(shown(&temp(5, Vec::new())), None);
        assert_eq!(shown(&temp(5, vec![crate::facts::EndProjection::Deref])), None);
        assert_eq!(shown(&temp(5, vec![crate::facts::EndProjection::Field(0)])), None);
        assert_ne!(temp(5, Vec::new()), "_5");
        assert_eq!(shown("_0").as_deref(), Some("_0"));
        assert_eq!(shown("_5").as_deref(), Some("_5"));
    }

}
