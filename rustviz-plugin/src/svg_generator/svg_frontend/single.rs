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
use crate::facts::schema::{BodyKind, DropHow, FactBorrowKind, LentKind, LoanSource};
use rustc_middle::mir::Location;
use crate::row_space::{ModelRow, RowOf, SvgRow, SvgRows};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use crate::facts::claims::fam2::{point as flow_point, Relation, P as FlowClaim};
#[path = "single/arrows.rs"]
mod arrows;
#[path = "single/render.rs"]
mod render;
#[path = "single/dot.rs"]
mod dot;
#[path = "single/joins.rs"]
mod joins;
use super::*;
use crate::svg_generator::data::BreakAlt;
use crate::svg_generator::data::ApproxNote;
use crate::facts::syntax_notes::{BodyAnnotation, BodyNote, SyntaxEffectKind as AnnKind, SyntaxIngredient as Ingredient};
use crate::facts::permission::Permission;
use crate::facts::effects::{EffectId, EffectKind as Fx};
use crate::facts::draw_model::{arm_lane, lane_of, mark_lane, Arrival, Arrow, Endpoint, BodyModel, CellRef, Interval, Lender, ModelBoundary, PlaceBranch, Selection};
use crate::facts::table::{FunctionStart, ObservedCell, RowPlanColumn, StateTable};
use crate::facts::{SegmentPoint, PlaceId};
use crate::facts::call_relationships::CallId;
use super::titles::{self, ColumnIndex, SideFacts};
use super::super::rv_attrs::{Identity, Provenance, Stands};
use super::super::statement::{Clause, ClauseTag, NoElseKind, PathQualifier, Statement, StmtKind, render_clauses, render_qualifiers_head, strip_html_spans};
use crate::facts::place_wording::PlacePhrase;
use crate::facts::semantics::{BorrowTarget, LoanKind, TransferKind};
use crate::facts::draw_model::sites::{effect_token, sites_token, EffectIx, PlaceIx, SiteId, SiteOrigin};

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

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum DerefTarget {
    BuiltinContents,
    SelfField,
    Indirect,
}

use crate::facts::claims::stated::{Registry, Request as ClaimRequest, SourceUse, Template as ClaimTemplate};
use crate::svg_generator::svg_frontend::text_claims;
pub(crate) struct SingleBody {
    /// Its columns from the control-flow graph (`RV3_GRAPH_LINES=1`).
    pub graph: crate::facts::graph_lines::marks::Lines,
    pub(crate) claims: Option<Registry>,
    flow: std::rc::Rc<crate::facts::claims::fam2::Operands>,
    pub(crate) selection: crate::facts::selection::Selection,
    binding_mutability: BTreeMap<rustc_middle::mir::Local, bool>,
    variants: BTreeSet<rustc_middle::mir::Local>,
    closures: BTreeSet<rustc_middle::mir::Local>,
    named_shared_returns:BTreeSet<Location>,
    fallback_bounds: BTreeMap<Location, Location>,
    metadata_copies: BTreeMap<Location, (rustc_middle::mir::Local, bool)>,
    // A signature can keep a container borrowed while the receiving
    // reference has an entirely different referent type.
    shared_ref_slots: BTreeSet<PlaceId>,
    /// Places whose MIR type holds only shared references (at least one `&T` and
    /// zero `&mut T`, no `UnsafeCell`/generic/opaque escape hatches), e.g.
    /// `struct H<'a> { v: Vec<&'a str> }`, `Vec<&str>`, `Option<&str>`.
    shared_only_holders: BTreeSet<PlaceId>,
    different_pointee: BTreeSet<(usize, rustc_middle::mir::Local)>,
    item_constructors: BTreeMap<rustc_middle::mir::Local, Location>,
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
    /// Iterator item bindings whose `Iterator::next` ties the item's lifetime
    /// opaquely to the loan without proving the yielded reference points into
    /// the collection (e.g. a custom iterator returning a leaked or external ref).
    pub opaque_iterator_items: BTreeMap<rustc_middle::mir::Local, BTreeSet<usize>>,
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
    /// Every switch edge into an arm: `"a" | "b"` has one for each part.
    pub arm_entries: Vec<(BranchId, usize, rustc_middle::mir::BasicBlock)>,
    /// Calls to the compiler's Try::branch lang item.
    pub try_calls: BTreeSet<Location>,
    /// Standard Result::Err payloads, by MIR place. A user enum can
    /// use the same spelling for an unrelated variant.
    pub errors: BTreeSet<PlaceId>,
    /// lv1 item 5: the locations of the body's `SwitchInt` and `FalseEdge`
    /// terminators: an edge from one enters an arm (or a match's next
    /// test); an edge from any other terminator (a call's return) runs
    /// inside the code it is in.
    pub switch_terminators: BTreeSet<rustc_middle::mir::Location>,
    /// lv1 item 4: the body's one way out is one written `return`: no
    /// other `return` or `?`, and no path reaches the function's end
    /// without passing through that `return`'s own code. Its exit lines
    /// need no "If the function returns through" prefix for its value.
    pub sole_return: bool,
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
    /// tr3: each `Deref::deref` / `DerefMut::deref_mut` call in the MIR
    /// (a deref coercion, an implicit or written dereference), by its
    /// location (`bb3[4]`): whether it is `DerefMut`, and the type its
    /// result points to (`str` for a `String`), and how the
    /// target relates to the receiver.
    pub deref_calls: BTreeMap<Location, (bool, String, DerefTarget)>,
    /// Local calls returning a constant or selecting an input component.
    /// These need not return every loan tied to the result's lifetime.
    pub constant_ref_calls: BTreeSet<Location>,
    pub component_returns: BTreeSet<Location>,
    /// A variant without fields can carry no reference at all.
    pub possibly_empty: BTreeSet<rustc_middle::mir::Local>,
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
    /// The rows a written `if` or `match` ends on (its last line), as HIR
    /// spans give them: where "The conditional above ends here" is true.
    pub conditional_ends: BTreeSet<usize>,
    /// The `match` arms whose pattern is a unit variant (`None`), by branch
    /// key and arm: that path's value has no payload to move.
    pub fieldless_arms: BTreeSet<(BranchId, usize)>,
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
    /// Storage/drop boundaries keyed by MIR local and projection.
    pub scope_ends: crate::facts::ScopeEnds,
    pub exit_positions: BTreeMap<rustc_span::Span, (usize, usize)>,
    /// cn2 F7: an exit written on a row with another of its kind, by its
    /// written position: the words that tell it apart (`exit_words`).
    pub exit_words: BTreeMap<(usize, usize), ExitWords>,
    /// vfix14a2 (NC5): each location of a `break`'s own MIR (the code of
    /// its value, `ExitPoint::own`): that `break`, and the boolean test
    /// inside its value the location is reached by (`break_values`).
    pub break_values: BTreeMap<rustc_middle::mir::Location, BreakValue>,
    pub exit_scope_locals: BTreeMap<rustc_span::Span, BTreeSet<rustc_middle::mir::Local>>,
    /// CR15: the exits to a loop outside the innermost one they are
    /// written in (`labeled_exits`).
    pub labeled_exits: BTreeMap<(usize, usize), LabeledExit>,
    /// cx-rv3-lfL K5: the half-built values a `?` early return drops
    /// (`staged_residuals`).
    pub staged_residuals: Vec<StagedResidual>,
    /// cx-rv3-lfL K3: the rows an or-pattern is written on (`(Some(x), _) |
    /// (_, Some(x))`): its arm is entered from each alternative.
    pub or_pattern_rows: BTreeSet<usize>,
    /// cx-rv3-lfL K5 (REASSIGN.R2): `rhs_moved_stores`.
    pub rhs_moved_stores: BTreeSet<(rustc_middle::mir::Location, String)>,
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
    /// MIR/signature-backed tied reference parameters (for negative return-path
    /// clauses where the parameter's lifetime is tied to the return type).
    pub tied_ref_params: BTreeMap<rustc_middle::mir::Local, (String, crate::svg_generator::data::TiedInputs)>,
    /// MIR-backed `ManuallyDrop::take` call argument keys.
    pub take_calls: BTreeSet<CallArgKey>,
    /// What each call can do to a value with interior mutability it is
    /// passed by shared reference, by its argument keys (`mir_interior_calls`).
    pub interior_calls: BTreeMap<CallArgKey, crate::svg_generator::data::InteriorAccess>,
    /// MIR-typed reference locals whose pointee type has interior mutability.
    pub interior_mut_pointee_locals: BTreeSet<rustc_middle::mir::Local>,
    /// s4fix1 (Class 1): for a pattern binding declared in a `let`-chain
    /// condition or guarded `match` arm, `(words, is_guard_false)` naming when
    /// the binding was bound and then left scope because a later test failed.
    pub binding_chain_condition: BTreeMap<rustc_middle::mir::Local, (String, bool)>,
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
    pub forced_guard_calls: BTreeSet<Location>,
    /// The tests of an `if` or `while` condition after its first (`a && b`,
    /// a let chain), and those of a `match` guard, each with an arm it decides for: a path on another arm's
    /// lane goes over to that arm there.
    pub later_tests: Vec<(BranchId, usize, Location)>,
    /// The last test of a condition that goes on below the row of its fork,
    /// by the arm it goes over to, with its row: the `else` of `a && b`, the
    /// body of `a || b`.
    pub last_test_rows: BTreeMap<(BranchId, usize), (usize, Location)>,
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
    /// lfI (K13): `BodyFacts::partly_dead`.
    pub partly_dead: Vec<crate::facts::notes::DeadRegion>,
    pub let_else_stores: Vec<crate::facts::notes::LetElseStore>,
    /// sp2: the `let … else` statements among the body's branches (HIR
    /// `LetStmt` with an `else`). Their arms have no path label (arm 0 is
    /// the `else` block, arm 1 the path where the pattern matches).
    pub let_else_branches: BTreeSet<BranchId>,
    /// F4 (cn2): the bindings a `?` gives its success value to (`ValueFlow::try_keepers`).
    pub try_keepers: BTreeSet<rustc_middle::mir::Local>,
    pub loop_notes: Vec<crate::facts::notes::LoopNote>,
    /// Receiver loans carried by an existing reference, with no new borrow arrow.
    pub stored_projection_notes: Vec<(rustc_middle::mir::Location, crate::facts::schema::EndPlace, String)>,
    /// Two-phase loans activated while assembling an aggregate, rather than by a call.
    pub aggregate_reservations: BTreeSet<usize>,
    /// Loans issued while constructing a returned aggregate's operands.
    pub returned_operand_loans: BTreeSet<usize>,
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
    /// rgap (D69.4): the calls of `diverging` that end the process
    /// (`std::process::exit` / `abort`, by their diagnostic items): they run
    /// no destructor and never unwind.
    pub process_exits: BTreeSet<rustc_middle::mir::Location>,
    /// rgap (#1884): the loans a never-returning call's cleanup releases,
    /// by the call's location: each in MIR order, with its lender's local,
    /// the place that held it (`guard.0`) and the value whose drop ends it
    /// (`guard`). A panic the student wrote unwinds through them before the
    /// lender's own drop.
    pub unwind_releases: BTreeMap<rustc_middle::mir::Location, Vec<(usize, rustc_middle::mir::Local, String, String)>>,
    /// agg4 (NEVER-FN): how each call of `diverging` leaves where the
    /// called body says so and nothing unwinds (`callee_divergence`): it
    /// loops forever, or ends the process. Nothing in scope is dropped.
    pub never_kinds: BTreeMap<rustc_middle::mir::Location, crate::facts::Divergence>,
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
    pub array_copies: BTreeMap<(Location, String), String>,
    /// Each temporary the program's expressions create, by MIR local: the
    /// expression as written, for a mark with no fact of its own.
    pub temp_sources: BTreeMap<rustc_middle::mir::Local, String>,
    /// D58.1: each call of a function of this crate (a trait method's call
    /// by the impl's method it resolves to), by MIR location (`{:?}`): its
    /// row and the callee, for a statement of a callee that draws nothing.
    pub local_calls: Vec<(Location, usize, rustc_span::def_id::DefId)>,
    /// fubatch2 item 3: each of those calls' arguments that is a whole
    /// local moved or copied in (`consume_once(move _2)`), by position.
    pub local_call_args: BTreeMap<Location, Vec<Option<rustc_middle::mir::Local>>>,
    /// Operations on statics, in MIR order.
    static_statements: Vec<StaticStatement>,
    /// agg3 (MD-DROP): each `ManuallyDrop::drop(&mut place)` call, from
    /// MIR: (source line, the place as written, sentence), homed on the
    /// place's own mark on that row (`manual_drops`).
    pub manual_drops: Vec<(usize, String, String)>,
    /// agg4 (NEVER-FN): each column in scope at a call that never returns
    /// because its body loops forever or ends the process (`never_kinds`),
    /// with what that means for it, by the call's unwind drop records:
    /// nothing of it is ever dropped. A place whose line goes on past the
    /// call's row (the call in a branch that leaves the place alone) has
    /// no mark there to say it: the line, the column, the statement.
    pub never_drops: Vec<(usize, String, String)>,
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
    /// D58.4: each temporary's operands that are variables, by MIR
    /// (`temp_operands`).
    pub temp_operands: BTreeMap<rustc_middle::mir::Local, Vec<rustc_middle::mir::Local>>,
    /// home1: the locals each local's whole value is moved into, by MIR,
    /// with the row of the move (`moved_into`): `_1 = Some(move _2)` gives
    /// `_2` → (`_1`, its row).
    pub moved_into: BTreeMap<rustc_middle::mir::Local, Vec<(rustc_middle::mir::Local, usize)>>,
    /// sp1 F6: the whole locals a part of each local is copied or moved
    /// into, by MIR, with the row (`parts_into`): `let (b, _) = if c { (1,
    /// mk()) } else { .. }` gives `_7` → (`_6`, its row) for `_6 = copy
    /// (_7.0)`.
    pub parts_into: BTreeMap<rustc_middle::mir::Local, Vec<(rustc_middle::mir::Local, usize)>>,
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
                    out.entry((name.clone(), tcx.row_of(span.source_callsite()).0)).or_insert(written);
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
            let (row, col) = tcx.start_of(site.source_callsite());
            (site, (row.0, col))
        }).collect()
}

/// cx-rv3-lfL K5: a value moved from a column into a temporary that a
/// later operand's `?` drops when it returns early: the temporary is part of
/// a value still being built (`((left,), right)` of `(((left,), right),
/// tail?)`, `Box::new(s)`, a `vec!` element), and that value never gets
/// it on the early-return path. From MIR: the drop of that exact temporary
/// on the `?`'s residual edge, and the moves that filled it
/// (`BodyFacts::residual_drops` with `staged`, `staged_temp`).
#[derive(Clone, Debug)]
pub(crate) struct StagedResidual {
    /// The `?`'s written position (row, column), as `exit_positions`.
    pub pos: (usize, usize),
    /// The moved-from place's local and column.
    pub source: rustc_middle::mir::Local,
    pub column: String,
    /// The temporary the residual edge drops.
    pub temp: rustc_middle::mir::Local,
    pub kind: crate::facts::StagedDrop,
}

/// cx-rv3-lfL K5 (REASSIGN.R2): the stores into a whole place (`Init` with
/// `reassign`) whose old value a move in the same statement took out
/// first, `(left, right) = (right, left)` or `z = take(z)`, by the store's
/// MIR location and place: the smallest statement holding the store holds
/// the move too (not `drop(d.a); d.a = …;`).
pub(crate) fn rhs_moved_stores<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts, def_id: rustc_span::def_id::LocalDefId) -> BTreeSet<(rustc_middle::mir::Location, String)> {
    struct V { out: Vec<rustc_span::Span> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V {
        fn visit_stmt(&mut self, st: &'tcx rustc_hir::Stmt<'tcx>) {
            if !st.span.from_expansion() { self.out.push(st.span); }
            rustc_hir::intravisit::walk_stmt(self, st);
        }
    }
    let mut v = V { out: Vec::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    // (Strictly larger than the store: a destructuring assignment's
    // lowered `left = lhs.0` is a statement spanning `left` alone, inside
    // the statement that holds its right-hand side.)
    let stmt_of = |sp: rustc_span::Span| v.out.iter().filter(|s| s.contains(sp) && **s != sp).min_by_key(|s| s.hi() - s.lo()).copied();
    let mut out = BTreeSet::new();
    for row in &facts.rows {
        for ev in &row.facts {
            let crate::facts::Fact::Init { path, reassign: true, .. } = &ev.fact else { continue };
            let store = body.source_info(ev.occurrence.at).span;
            let Some(stmt) = stmt_of(store) else { continue };
            let moved_in_stmt = row.facts.iter().any(|m| matches!(&m.fact, crate::facts::Fact::Move { path: p, .. } if p == path)
                && m.occurrence.at != ev.occurrence.at && stmt.contains(body.source_info(m.occurrence.at).span)
                && stmt_of(body.source_info(m.occurrence.at).span) == Some(stmt));
            if moved_in_stmt { out.insert((ev.occurrence.at, path.clone())); }
        }
    }
    out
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

pub(crate) fn staged_residuals(tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts) -> Vec<StagedResidual> {
    let mut out: Vec<StagedResidual> = Vec::new();
    for d in &facts.residual_drops {
        let (Some((staging, kind)), Some(column), Some(temp)) = (&d.staged, &d.path, d.staged_temp) else { continue };
        if d.how == DropHow::NothingToDrop { continue; }
        // (Only a value being built: a temporary that is the moved value
        // itself, an argument of `take(s, bar()?)`, is stated by its own
        // drop statement, "the temporary created by s is dropped here".)
        if *staging != crate::facts::ResidualStaging::Constructed { continue; }
        let (row, col) = tcx.start_of(d.site.source_callsite());
        let pos = (row.0, col);
        if out.iter().any(|s| s.pos == pos && s.source == d.local && s.column == *column && s.temp == temp) { continue; }
        out.push(StagedResidual { pos, source: d.local, column: column.clone(), temp, kind: kind.clone() });
    }
    out
}

impl SingleBody {
    /// cx-rv3-lfL K5: how a dot on the `?`'s row names it: "If the `?`
    /// here returns early", or by its position where its row has another
    /// exit.
    fn staged_lead(&self, pos: (usize, usize), source_to_panel: &BTreeMap<usize, usize>) -> String {
        match self.exits.get(&pos.0).map(Vec::as_slice) {
            Some([Exit::Try]) => "If the `?` here returns early".to_owned(),
            _ => format!("If the `?` at L{}:C{} returns early", source_to_panel.get(&pos.0).unwrap_or(&pos.0), pos.1),
        }
    }

    /// The residual edge's drops of a staged temporary (`StagedResidual`).
    fn staged_drops<'b>(&'b self, s: &'b StagedResidual) -> impl Iterator<Item = &'b crate::facts::draw_model::DropRecord> + 'b {
        self.model.drop_records.iter().filter(move |d| d.temporary && d.place.local == s.temp
            && d.route != crate::facts::schema::DropRoute::Unwind && d.how != DropHow::NothingToDrop
            && self.drops.exit_position_of(d.id.occurrence) == Some(s.pos))
    }
}

/// cx-rv3-lfL K5: what a `?` early return drops of a value moved from
/// `name` into a temporary that is part of a value still being built:
/// "it drops the resource moved from left into the temporary". The value
/// being built never gets it on that path.
fn staged_drop_words(name: &str, kind: &crate::facts::StagedDrop) -> (String, &'static str) {
    use crate::facts::StagedDrop;
    let n = styled_name_html(name);
    match kind {
        StagedDrop::Resource => (format!("it drops the resource moved from {n} into the temporary"), "resource"),
        StagedDrop::VariantPayload { variant, payload } => (format!(
            "it drops the value moved from {n} into the temporary, including its {payload} field if the staged value was {variant}"), "value"),
        StagedDrop::Value => (format!("it drops the value moved from {n} into the temporary"), "value"),
    }
}

/// `Ctx::stated_staged`.
#[derive(Default)]
pub(crate) struct StatedStaged {
    effects: BTreeSet<EffectId>,
    sources: BTreeSet<(rustc_hir::def_id::DefIndex, (usize, usize), rustc_middle::mir::Local, String)>,
}

fn staged_drop_clause(lead: &str, name: &str, kind: &crate::facts::StagedDrop, temp: Option<&str>) -> String {
    let (words, what) = staged_drop_words(name, kind);
    let temp = temp.map(|t| format!(" On early return, {}", lower_first(t))).unwrap_or_default();
    format!("{lead}, {words}. If the `?` succeeds, that {what} isn't dropped by the `?`.{temp}")
}

impl SingleBody {
    /// The residual edge's drop statement of a staged temporary, naming it
    /// ("The temporary created by ((left,), right) is dropped here.").
    fn staged_temp_text(&self, s: &StagedResidual) -> Option<String> {
        self.staged_drops(s).map(scope::drop_text).find(|t| !t.is_empty())
    }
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
        Some(format!("On the path through the `{word}` at L{}", crate::row_space::shown_line(row)))
    }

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
    /// D10's path condition of an exit of this body: a `return` in a
    /// closure drawn inline returns from the closure (clos1).
    /// lv2 item 3: `exit` is the function's only way out, a sole `return`
    /// (`sole_return`) and no call that never returns (a `panic!`, D47): its
    /// path is every path, so its D10 condition ("If the function returns
    /// through the `return` at L20") says nothing and no line is qualified
    /// by it. Beside `else { panic!(..) }` the condition tells the return's
    /// path from the panic's, and stays.
    pub(super) fn vacuous_exit(&self, exit: Exit) -> bool {
        self.sole_return && exit == Exit::Return
            && !self.model.exit_points.iter().any(|e| e.kind == crate::facts::exits::ExitKind::Diverge)
    }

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

/// Whether scope ends leave different things (what they drop, whether the
/// value was moved, what part remains).
fn ends_differ(ends: &[&crate::facts::ScopeEnd]) -> bool {
    let leaves = |end: &crate::facts::ScopeEnd| (end.effect, end.moved, end.partial.clone());
    ends.first().is_some_and(|first| ends.iter().any(|end| leaves(end) != leaves(first)))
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
        outcomes.len() > 1 && !outcomes.contains(&None) && ends_differ(&ends)
    }

    /// vfix6: the scope ends of a place, `name` of `locals`, at the exit
    /// `end` is one of (its row and site): one per MIR edge into the
    /// exit's cleanup, also those that drop nothing. `return c ||
    /// consume(t);` reaches its drop of t from the short-circuit, where t
    /// still holds its value, and from the call, where t was moved.
    fn exit_group<'e>(&'e self, locals: impl IntoIterator<Item = &'e rustc_middle::mir::Local>, name: &str,
        end: &'e crate::facts::ScopeEnd) -> Vec<&'e crate::facts::ScopeEnd> {
        // (An end with no exit site is its own: a scope's normal end.)
        if end.site.is_none() { return vec![end]; }
        let group: Vec<_> = locals.into_iter().flat_map(|&local| self.scope_ends.for_place(local, name))
            .filter(|e| e.row == end.row && e.site == end.site).collect();
        if group.is_empty() { vec![end] } else { group }
    }

    /// vfix6: one exit's ends that drop differently (one drops the value,
    /// another finds it moved) where no boolean test tells them apart
    /// (`split` false, `tests_split`), as one end (`ScopeEnd::across`): the
    /// exit drops the value on some of its paths only, so none of them is
    /// stated alone. `None` where they drop alike (ends that differ only
    /// in what part was moved keep their own words), or a test tells them
    /// apart.
    fn exit_merged(&self, group: &[&crate::facts::ScopeEnd], split: bool) -> Option<crate::facts::ScopeEnd> {
        (!split && group.iter().any(|e| e.effect != group[0].effect)).then(|| crate::facts::ScopeEnd::across(group)).flatten()
    }

    /// An exit's words, `cond`, with the test outcome its end is reached by
    /// where `split` (`tests_split`).
    fn with_exit_test(&self, cond: String, end: &crate::facts::ScopeEnd, split: bool) -> String {
        match self.exit_test(end).filter(|_| split) {
            Some((test, value)) => format!("{cond} when {} is {value}", styled_name_html(test)),
            None => cond,
        }
    }

    /// The D10 condition of `exit`, written on source row `src_row` (at
    /// `at`, when known), said on `row`, for a place of `locals`. CR15: an
    /// exit to an outer loop (`continue 'rows`) is worded by its target
    /// for the places of a loop it leaves (`LabeledExit`).
    fn exit_condition(&self, exit: Exit, src_row: usize, at: Option<(usize, usize)>, row: usize, locals: &BTreeSet<rustc_middle::mir::Local>) -> ExitCond {
        let leaves = |l: &&LabeledExit| l.exit == exit && !l.left.is_disjoint(locals);
        let labeled = match at {
            Some(at) => self.labeled_exits.get(&at).filter(leaves),
            None => {
                let mut on_row = self.labeled_exits.range((src_row, 0)..=(src_row, usize::MAX)).map(|(_, l)| l).filter(leaves);
                on_row.next().filter(|_| on_row.next().is_none())
            }
        };
        if let Some(l) = labeled {
            let col = at.filter(|at| self.exit_words.contains_key(at)).map(|at| at.1);
            let loop_exit = match l.exit {
                Exit::Continue => Some((LoopExitKind::Continue, crate::row_space::shown_line(row))),
                Exit::BreakLoop => Some((LoopExitKind::Break, crate::row_space::shown_line(row))),
                _ => None,
            };
            return ExitCond { text: l.condition(row, col), loop_exit };
        }
        if let Some((text, loop_exit)) = self.exit_words_at(at, row) {
            return ExitCond { text, loop_exit };
        }
        let loop_exit = match exit {
            Exit::Continue => Some((LoopExitKind::Continue, crate::row_space::shown_line(row))),
            Exit::BreakLoop => Some((LoopExitKind::Break, crate::row_space::shown_line(row))),
            _ => None,
        };
        ExitCond { text: self.exit_cond_text(exit, row), loop_exit }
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

/// The rows on which a written `if` or `match` ends (the line of its last
/// character): not one a macro writes, nor the `if` a `while` loop or the
/// `match` a `for` loop or `?` desugars to.
pub(crate) fn conditional_end_rows(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> BTreeSet<usize> {
    struct V<'tcx> { tcx: rustc_middle::ty::TyCtxt<'tcx>, out: BTreeSet<usize> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::ExprKind;
            let written = !e.span.from_expansion() && e.span.desugaring_kind().is_none() && match e.kind {
                ExprKind::If(..) => true,
                ExprKind::Match(_, _, source) => source == rustc_hir::MatchSource::Normal,
                _ => false,
            };
            if written { self.out.insert(self.tcx.end_row_of(e.span).0); }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, out: BTreeSet::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}

/// CR15: a `break` or `continue` whose target is a loop outside the
/// innermost loop it is written in (`continue 'rows;` inside an inner
/// `for`): the target's label, and the locals whose rustc variable scope
/// is inside a loop it leaves (the inner loop's bindings). For those, the
/// exit isn't "the loop" going on or ending: it ends their loop and goes
/// on in, or ends, the outer one.
#[derive(Clone, Debug)]
pub(crate) struct LabeledExit {
    pub exit: Exit,
    pub label: String,
    pub left: BTreeSet<rustc_middle::mir::Local>,
}

impl LabeledExit {
    /// The D10 condition for a place of a loop the exit leaves.
    fn condition(&self, row: usize, col: Option<usize>) -> String {
        let row = crate::row_space::shown_line(row);
        let at = match col { Some(c) => format!("L{row}:C{c}"), None => format!("L{row}") };
        let label = &self.label;
        match self.exit {
            Exit::Continue => format!("If the outer loop `{label}` goes on through the `continue` at {at} (leaving this loop)"),
            _ => format!("If the outer loop `{label}` ends through the `break` at {at} (leaving this loop too)"),
        }
    }
}

/// The labeled exits of a body (`LabeledExit`), by written position (line,
/// 1-based column, as `exit_positions`).
pub(crate) fn labeled_exits(
    tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts,
    def_id: rustc_span::def_id::LocalDefId,
) -> BTreeMap<(usize, usize), LabeledExit> {
    struct V<'a, 'tcx> {
        tcx: rustc_middle::ty::TyCtxt<'tcx>,
        scopes: BTreeMap<rustc_middle::mir::Local, rustc_hir::HirId>,
        mir_locals: Vec<(rustc_middle::mir::Local, rustc_span::Span)>,
        out: &'a mut BTreeMap<(usize, usize), LabeledExit>,
    }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'_, 'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::ExprKind;
            let is_loop = |id: rustc_hir::HirId| matches!(self.tcx.hir_node(id), rustc_hir::Node::Expr(rustc_hir::Expr { kind: ExprKind::Loop(..), .. }));
            if let ExprKind::Break(dest, _) | ExprKind::Continue(dest) = e.kind {
                if let (Ok(target), Some(label)) = (dest.target_id, dest.label) {
                    // (The loops between the exit and its target: the
                    // outermost of them is the one it leaves.)
                    let left = is_loop(target).then(|| self.tcx.hir_parent_id_iter(e.hir_id)
                        .take_while(|id| *id != target).filter(|id| is_loop(*id)).last()).flatten();
                    if let Some(left) = left {
                        let mut locals: BTreeSet<_> = self.scopes.iter().filter(|(_, scope)| **scope == left
                            || self.tcx.hir_parent_id_iter(**scope).any(|id| id == left))
                            .map(|(local, _)| *local).collect();
                        // Also include compiler temporaries scoped to the left loop
                        // (e.g. an inner `for` loop's iterator temporary created by the
                        // enclosing `MatchSource::ForLoopDesugar`).
                        let left_outer = self.tcx.hir_parent_id_iter(left)
                            .take_while(|&id| id != target)
                            .find(|&id| matches!(
                                self.tcx.hir_node(id),
                                rustc_hir::Node::Expr(rustc_hir::Expr {
                                    kind: ExprKind::Match(_, _, rustc_hir::MatchSource::ForLoopDesugar),
                                    ..
                                })
                            ))
                            .unwrap_or(left);
                        let left_span = self.tcx.hir_span(left_outer).source_callsite();
                        for &(local, span) in &self.mir_locals {
                            if !self.scopes.contains_key(&local)
                                && !span.is_dummy()
                                && left_span.contains(span)
                            {
                                locals.insert(local);
                            }
                        }
                        let (row, col) = self.tcx.start_of(e.span.source_callsite());
                        let exit = if matches!(e.kind, ExprKind::Continue(_)) { Exit::Continue } else { Exit::BreakLoop };
                        self.out.insert((row.0, col), LabeledExit { exit, label: label.ident.to_string(), left: locals });
                    }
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
    let mir = &crate::portable::get_body_with_borrowck_facts(tcx, def_id).body;
    let mir_locals: Vec<_> = mir.local_decls.iter_enumerated()
        .map(|(local, decl)| (local, decl.source_info.span.source_callsite()))
        .collect();
    let mut out = BTreeMap::new();
    let mut v = V { tcx, scopes, mir_locals, out: &mut out };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    out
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

/// `SingleBody::before_arm`.
/// lv1 item 4 (`SingleBody::sole_return`): the body's exits are one
/// `return` (no other `return`, no `?`), and the MIR's `Return` terminator
/// can't be reached from the start without running that `return`'s own
/// code (its `_0 = …` store): `fn f(b: Box<String>) -> String { return *b; }`.
fn sole_return(body: &rustc_middle::mir::Body<'_>, model: &BodyModel) -> bool {
    use crate::facts::exits::ExitKind;
    use rustc_middle::mir::{TerminatorKind, START_BLOCK};
    let mut exits = model.exit_points.iter().filter(|e| matches!(e.kind, ExitKind::Return | ExitKind::Try));
    let (Some(only), None) = (exits.next(), exits.next()) else { return false };
    if only.kind != ExitKind::Return || only.own.is_empty() { return false; }
    let own: BTreeSet<rustc_middle::mir::BasicBlock> = only.own.iter().map(|l| l.block).collect();
    let (mut seen, mut work) = (BTreeSet::new(), vec![START_BLOCK]);
    while let Some(block) = work.pop() {
        if own.contains(&block) || !seen.insert(block) { continue; }
        let data = &body.basic_blocks[block];
        if matches!(data.terminator().kind, TerminatorKind::Return) { return false; }
        work.extend(crate::facts::graph::borrow_edges(data.terminator()));
    }
    true
}

fn before_arm(body: &rustc_middle::mir::Body<'_>, facts: &crate::facts::BodyFacts)
    -> BTreeMap<(BranchId, usize), BTreeSet<rustc_middle::mir::BasicBlock>> {
    use rustc_middle::mir::{BasicBlock, START_BLOCK};
    let mut entries: BTreeMap<BranchId, BTreeMap<usize, BTreeSet<BasicBlock>>> = BTreeMap::new();
    for switch in &facts.switches {
        let (Some(branch), Some(arm)) = (switch.branch, switch.arm) else { continue };
        entries.entry(crate::facts::draw_model::branch_key(branch)).or_default().entry(arm).or_default().insert(switch.edge.successor);
    }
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
            let mut reaches: BTreeSet<BasicBlock> = pre.iter().copied()
                .filter(|&b| crate::facts::graph::borrow_edges(body.basic_blocks[b].terminator()).any(|n| entry.contains(&n))).collect();
            loop {
                let more: Vec<_> = pre.iter().copied().filter(|b| !reaches.contains(b)
                    && crate::facts::graph::borrow_edges(body.basic_blocks[*b].terminator()).any(|n| reaches.contains(&n))).collect();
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

/// tr3: the MIR's `Deref` calls (`SingleBody::deref_calls`), from the
/// resolved callee's trait and the call's result type.
fn deref_calls<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> BTreeMap<Location, (bool, String, DerefTarget)> {
    use rustc_hir::LangItem;
    body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        let rustc_middle::mir::TerminatorKind::Call { func, destination, args, .. } = &data.terminator().kind else { return None };
        let (def_id, _) = func.const_fn_def()?;
        let trait_id = tcx.trait_of_assoc(tcx.trait_item_of(def_id).unwrap_or(def_id))?;
        let mutable = if tcx.is_lang_item(trait_id, LangItem::DerefMut) { true }
            else if tcx.is_lang_item(trait_id, LangItem::Deref) { false } else { return None };
        let target = destination.ty(body, tcx).ty.builtin_deref(true)?;
        // Deref promises access, not containment (e.g. Ref and RefMut).
        let self_ty = args.first()?.node.ty(body, tcx).builtin_deref(true)?;
        let relation = if self_ty.is_box() || self_ty.ty_adt_def().is_some_and(|d|
            tcx.is_lang_item(d.did(), LangItem::String) || tcx.is_diagnostic_item(rustc_span::sym::Vec, d.did())) {
            DerefTarget::BuiltinContents
        } else if self_ty.ty_adt_def().is_some_and(|d| d.is_manually_drop())
            || crate::facts::call_wording::returns_self_field(tcx, body, func) {
            DerefTarget::SelfField
        } else {
            DerefTarget::Indirect
        };
        let target = tcx.erase_and_anonymize_regions(target);
        Some((body.terminator_loc(bb), (mutable, crate::expr_visitor_utils::without_closure_paths(tcx, target, rustc_middle::ty::print::with_forced_trimmed_paths!(target.to_string())), relation)))
    }).collect()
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

/// The `match` arms whose pattern is a unit variant or unit struct, by the
/// pattern's resolved constructor (`SingleBody::fieldless_arms`).
pub(crate) fn fieldless_arms(tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::BodyFacts) -> BTreeSet<(BranchId, usize)> {
    use rustc_hir::def::{CtorKind, DefKind, Res};
    use rustc_hir::{ExprKind, Node, PatExpr, PatExprKind, PatKind, QPath};
    let mut out = BTreeSet::new();
    for branch in facts.switches.iter().filter_map(|s| s.branch) {
        let Node::Expr(expr) = tcx.hir_node(branch) else { continue };
        let ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) = expr.kind else { continue };
        for (index, arm) in arms.iter().enumerate() {
            if let PatKind::Expr(PatExpr { kind: PatExprKind::Path(QPath::Resolved(_, path)), .. }) = arm.pat.kind {
                if matches!(path.res, Res::Def(DefKind::Ctor(_, CtorKind::Const), _)) {
                    out.insert((crate::facts::draw_model::branch_key(branch), index));
                }
            }
        }
    }
    out
}



/// A margin entry's place as a column name (`field_username_of_user1`
/// isn't one; the transfer's own column says which).
fn shown_column(name: &str) -> Option<String> {
    // (lfT, D75.5: a `(parameter N)` column is a column; a part of one, which
    // has no column of its own, is about that column.)
    if name.starts_with("(parameter ") {
        return name.find(')').map(|end| name[..=end].to_owned());
    }
    (!name.is_empty() && !name.contains(' ')).then(|| name.to_owned())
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

fn callee_of(name: &str) -> &str {
    let name = name.trim_end_matches("()");
    name.rsplit("::").next().unwrap_or(name)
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
    owner_key: i64,
    is_member: bool,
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

fn line_panel_key(rap: &ResourceAccessPoint, data: &TimelineColumnData) -> (i64, bool) {
    match rap {
        ResourceAccessPoint::Owner(_) | ResourceAccessPoint::Struct(_) if data.is_struct_group => (data.owner as i64, data.is_member),
        ResourceAccessPoint::StaticRef(_) | ResourceAccessPoint::MutRef(_) if data.is_struct_group && data.is_member => (data.owner as i64, true),
        _ => (-1, false),
    }
}

fn arm_panel_key(data: &TimelineColumnData) -> (i64, bool) {
    if data.is_struct_group { (data.owner as i64, data.is_member) } else { (-1, false) }
}

fn line_is_visible(rap: &ResourceAccessPoint, state: &State) -> bool {
    match rap {
        ResourceAccessPoint::Function(_) => false,
        ResourceAccessPoint::Owner(_) | ResourceAccessPoint::Struct(_) =>
            !matches!(determine_owner_line_styles(rap, state), OwnerLine::Empty),
        ResourceAccessPoint::StaticRef(_) | ResourceAccessPoint::MutRef(_) => matches!(
            state,
            State::FullPrivilege { .. }
                | State::PartialPrivilege { .. }
                | State::RevokedPrivilege
        ),
    }
}

fn state_is_gray(state: &State) -> bool {
    matches!(state, State::FullPrivilege { s: LineState::Gray } | State::PartialPrivilege { s: LineState::Gray })
}

#[derive(Clone, Copy)]
enum StrokeTarget {
    Line(usize),
    Arm(usize, usize),
}

/// Find the best eligible pending stroke of `hash` across display `row`
/// (passing through `row` first, else starting on `row`), matching the
/// panel order `(owner_key, is_member, paint_index)`.
fn best_stroke_across(strokes: &[PendingStroke], hash: u64, row: usize, paths: &StrokePaths) -> Option<(i64, bool, f64, StrokeTarget)> {
    // (NC14: where the only stroke across the row is another arm's, the
    // stated path's own arm stroke ending on the row.)
    best_stroke_across_with(strokes, hash, row, paths, false).or_else(|| {
        let rejected = best_stroke_across_with(strokes, hash, row, &StrokePaths::default(), false).is_some();
        rejected.then(|| best_stroke_across_with(strokes, hash, row, paths, true)).flatten()
    })
}

fn best_stroke_across_with(strokes: &[PendingStroke], hash: u64, row: usize, paths: &StrokePaths, ending: bool) -> Option<(i64, bool, f64, StrokeTarget)> {
    let mut best: Option<((bool, i64, bool, usize, usize), (i64, bool, f64, StrokeTarget))> = None;
    for (idx, stroke) in strokes.iter().enumerate() {
        match stroke {
            PendingStroke::Line(l) => {
                if l.hash != hash || l.is_jump || state_is_gray(&l.state) || !line_is_visible(&l.rap, &l.state) { continue; }
                let (a, b) = l.display_rows;
                if !(a <= row && row < b.max(a + 1)) { continue; }
                let key = (a == row, l.owner_key, l.is_member, idx, 0);
                if best.as_ref().is_none_or(|(k, _)| key < *k) {
                    best = Some((key, (l.owner_key, l.is_member, l.line.x1, StrokeTarget::Line(idx))));
                }
            }
            PendingStroke::Arm(arm) => {
                if arm.hash != hash || !paths.allows(arm.branch, arm.arm) { continue; }
                for (si, ps) in arm.segments.iter().enumerate() {
                    // A connector has no statement home of its own.
                    if ps.seg.paint_only && ps.seg.provenance.is_none() { continue; }
                    if ps.is_jump || state_is_gray(&ps.seg.state) { continue; }
                    if (ps.seg.p2.0 - ps.seg.p1.0).abs() < 1e-6 && (ps.seg.p2.1 - ps.seg.p1.1).abs() < 1e-6 { continue; }
                    let (a, b) = ps.seg.rows;
                    // (NC14: a statement of one arm's path may go on that
                    // arm's own stroke ending on its row.)
                    let ends_here = ending && paths.on_arm(arm.branch, arm.arm) && b == row && a < row;
                    if !(a <= row && row < b.max(a + 1)) && !ends_here { continue; }
                    let key = (a == row, arm.owner_key, arm.is_member, idx, si);
                    if best.as_ref().is_none_or(|(k, _)| key < *k) {
                        best = Some((key, (arm.owner_key, arm.is_member, ps.seg.p1.0, StrokeTarget::Arm(idx, si))));
                    }
                }
            }
        }
    }
    best.map(|(_, hit)| hit)
}

/// NC14: the paths a statement is about, as the raw legs of the effects it
/// states (`EffectOccurrence::raw_leg`): an arm's stroke of a branch those
/// legs all enter by another arm isn't its home. Empty: any stroke.
#[derive(Default)]
struct StrokePaths(Vec<Leg>);

impl StrokePaths {
    /// The legs of `effects` in `body`'s model, when each has one.
    fn of(body: &SingleBody, effects: &[crate::facts::effects::EffectId]) -> Self {
        let legs: Option<Vec<Leg>> = effects.iter().map(|id| body.model.places.values()
            .flat_map(|p| p.occurrences.values().flatten().chain(p.boundaries.iter().flat_map(|b| &b.occurrences)))
            .find(|o| o.id == *id).map(|o| o.raw_leg.clone())).collect();
        Self(legs.unwrap_or_default())
    }
    /// Whether arm `arm` of branch `branch` is on every stated path, or
    /// says nothing of their branch.
    fn allows(&self, branch: usize, arm: usize) -> bool {
        self.0.iter().all(|leg| leg.0.iter().find(|(b, _)| b.0 as usize == branch).is_none_or(|(_, i)| *i == arm))
    }
    /// Whether every stated path goes through arm `arm` of branch `branch`.
    fn on_arm(&self, branch: usize, arm: usize) -> bool {
        !self.0.is_empty() && self.0.iter().all(|leg| leg.0.iter().any(|(b, i)| b.0 as usize == branch && *i == arm))
    }
}

/// D44: the stroke of `hash` across display `row` (through it, else
/// starting on it): its panel and x.
fn stroke_across(strokes: &[PendingStroke], hash: u64, row: usize, paths: &StrokePaths) -> Option<(i64, bool, f64)> {
    best_stroke_across(strokes, hash, row, paths).map(|(key, member, x, _)| (key, member, x))
}

/// D44: add `text`, a statement about source line `line`, to the tooltip of
/// `hash`'s pending stroke across `row`. D46.1: a stroke that spans more
/// rows than `row` names the line, "At L<n>: …", unless the statement names
/// it already.
#[allow(clippy::too_many_arguments)]
fn add_stroke_note(
    strokes: &mut [PendingStroke],
    hash: u64,
    row: usize,
    line: usize,
    text: &str,
    clauses: &[Clause],
    tokens: &[String],
    contract_enabled: bool,
    paths: &StrokePaths,
) -> bool {
    let Some((owner_key, is_member, _, target)) = best_stroke_across(strokes, hash, row, paths) else { return false };
    let (kind, state_key, rows, sites) = match target {
        StrokeTarget::Line(idx) => {
            let PendingStroke::Line(l) = &strokes[idx] else { return false };
            (l.kind, rv_attrs::state_name(&l.state), l.display_rows, l.sites)
        }
        StrokeTarget::Arm(idx, si) => {
            let PendingStroke::Arm(a) = &strokes[idx] else { return false };
            let ps = &a.segments[si];
            (rv_attrs::BRANCH_LINE, rv_attrs::state_name(&ps.seg.state), ps.seg.rows, ps.sites)
        }
    };
    let at_line = format!("At L{line}:");
    let prefix_at = (rows.0 != row || rows.1 != row) && !text.starts_with(&at_line) && !text.contains(&format!("at L{line}:"));
    let format_one = |raw: &str| {
        if prefix_at { format!("{at_line} {}", lower_first(raw)) } else { raw.to_owned() }
    };
    let full_note = format_one(text);
    let full_cap = upper_first(&full_note);
    // (S5: each clause as it goes into the title, with what it states.)
    let segs: Vec<crate::svg_generator::svg_frontend::statement::Seg> = {
        let texts: Vec<String> = if clauses.len() > 1 {
            clauses.iter().enumerate().map(|(k, c)| if k == 0 { upper_first(&format_one(&c.text)) } else { upper_first(c.text.trim()) }).collect()
        } else { vec![full_cap.clone()] };
        texts
            .into_iter()
            .enumerate()
            .map(|(i, text)| {
                let mut tokens: Vec<_> = tokens.iter().filter(|t| i == 0 || !t.starts_with('@')).map(|t| {
                    if !clauses.is_empty() && t.starts_with('@') {
                        crate::svg_generator::svg_frontend::statement::unranged(t)
                    } else { t.clone() }
                }).collect();
                if let Some(c) = clauses.get(i) {
                    tokens.extend(c.tokens.0.iter().filter(|t| t.starts_with('@')).cloned());
                }
                crate::svg_generator::svg_frontend::statement::Seg { tokens, qualifier: String::new(), text }
            })
            .collect()
    };
    let append = |title: &mut String| {
        if clauses.len() > 1 {
            let mut kept: Vec<String> = Vec::new();
            for (k, c) in clauses.iter().enumerate() {
                let s = if k == 0 { upper_first(&format_one(&c.text)) } else { upper_first(c.text.trim()) };
                let s_norm = s.trim_end_matches('.');
                if k > 0 && title.contains(s_norm) { continue; }
                kept.push(s);
            }
            if kept.is_empty() { return; }
            let joined = kept.iter().map(|s| s.trim_end_matches('.')).collect::<Vec<_>>().join(". ") + ".";
            if !title.contains(joined.trim_end_matches('.')) {
                let sep = if title.trim_end().ends_with('.') { " " } else { ". " };
                title.push_str(sep);
                title.push_str(&joined);
            }
            return;
        }
        if !title.contains(full_note.as_str()) && !title.contains(full_cap.as_str()) {
            let sep = if title.trim_end().ends_with('.') { " " } else { ". " };
            title.push_str(sep);
            title.push_str(&full_cap);
        }
    };
    for stroke in strokes.iter_mut() {
        match stroke {
            PendingStroke::Line(l) if l.owner_key == owner_key && l.is_member == is_member && l.hash == hash
                && l.kind == kind && l.display_rows == rows && l.sites == sites && rv_attrs::state_name(&l.state) == state_key => {
                append(&mut l.line.title);
                l.line.of.identity_mut().stmts(&segs, contract_enabled);
            }
            PendingStroke::Arm(a) if a.owner_key == owner_key && a.is_member == is_member && a.hash == hash && kind == rv_attrs::BRANCH_LINE && !a.decorative => {
                for ps in &mut a.segments {
                    // A connector has no statement home of its own.
                    if ps.seg.paint_only && ps.seg.provenance.is_none() { continue; }
                    if ps.seg.rows == rows && ps.sites == sites && rv_attrs::state_name(&ps.seg.state) == state_key {
                        append(&mut ps.seg.title);
                        ps.seg.provenance.get_or_insert_default().identity.stmts(&segs, contract_enabled);
                    }
                }
            }
            _ => {}
        }
    }
    true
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

/// A cleanup drop's clause (`cleanup_drop_clause`): `text` comes before
/// the "here" a caller places, `after` (txfix4: why only a Box's
/// allocation is freed) after it. `whole`: the column's whole value.
pub(super) struct CleanupClause {
    text: String,
    after: Option<String>,
    whole: bool,
}

impl CleanupClause {
    /// "b's Box allocation is freed here; its contents were moved out earlier".
    fn here(&self) -> String {
        match &self.after {
            Some(after) => format!("{} here; {after}", self.text),
            None => format!("{} here", self.text),
        }
    }

    /// Several clauses, with "here" once after them all unless one carries
    /// its own reason.
    fn join_here(clauses: &[Self]) -> String {
        if clauses.iter().all(|c| c.after.is_none()) {
            format!("{} here", clauses.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("; "))
        } else {
            clauses.iter().map(Self::here).collect::<Vec<_>>().join("; ")
        }
    }

    /// Without "here", for "If it panics, … as the panic unwinds".
    fn join_bare(clauses: &[Self]) -> String {
        clauses.iter().map(|c| match &c.after {
            Some(after) => format!("{} ({after})", c.text),
            None => c.text.clone(),
        }).collect::<Vec<_>>().join("; ")
    }
}

/// The label of the arm of one of `column`'s branches whose path leaves on
/// `row` while another arm of that branch goes on (`panic_unwinds`): the
/// path a statement about that leaving is on.
fn leaving_arm_label<'b>(body: &'b SingleBody, column: Option<&PlaceId>, row: usize) -> Option<&'b String> {
    column.and_then(|c| body.model.place_at(c)).and_then(|place| place.plan.branches.iter()
        .find_map(|(key, b)| b.arms.iter()
            .find(|a| a.leaves.contains(&row) && b.arms.iter().any(|o| o.index != a.index && (!o.leaves_branch() || o.cut)))
            .and_then(|a| body.path_labels.get(key)?.get(a.index))))
}

/// D41: the drops of a panic the student wrote, `panic!`, as its unwinding
/// runs them. A panic in an arm of a branch (`if v.len() > 100 {
/// panic!(..) }`) happens only on that arm's path: the sentence names the
/// path, so the drop doesn't read as unconditional, whether the mark sits
/// on the lane that goes on or (D59: the place divided there, the arm
/// departing with it dropped) at the end of the arm's own lane.
fn panic_unwinds(body: &SingleBody, column: Option<&PlaceId>, row: usize, clause: &str) -> String {
    match leaving_arm_label(body, column, row) {
        // (An implicit arm's label, "the path where the pattern doesn't
        // match", by its case: `the_arm_path`.)
        Some(label) => format!("As the panic unwinds on {}, {clause}",
            crate::svg_generator::hover_messages::the_arm_path(label, crate::svg_generator::hover_messages::escape_tooltip_name)),
        None => format!("As the panic unwinds, {clause}"),
    }
}



/// F8 (cn2, D46.3): one drop in a closure body that has no panel: stated
/// on the closure expression's row in the enclosing body, "If the closure
/// runs, …", by its census identity.
#[derive(Clone, Debug)]
pub(crate) struct ClosureDrop {
    /// The closure expression's source row in the enclosing body.
    pub row: usize,
    /// The statement, with the drop's path condition (`closure_drop_text`).
    pub text: String,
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
        let sm = tcx.sess.source_map();
        let row = sm.row_of(tcx.def_span(b.def_id).source_callsite()).0;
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
            out.push(ClosureDrop { row, text, effect });
        }
    }
    out
}

/// The two comparisons for a remaining range can fall on different
/// model legs. A false edge to the lower test does not execute. Group
/// the reads only when both misses go straight to the same unreachable
/// block and the upper comparison is the lower one's success edge.
fn fallback_bounds(body: &rustc_middle::mir::Body<'_>, switch: Location) -> Option<(Location, Location)> {
    use rustc_middle::mir::{BinOp, Operand, Rvalue, StatementKind, TerminatorKind};
    let lower = Location { statement_index: switch.statement_index.checked_sub(1)?, ..switch };
    let StatementKind::Assign(first) = &body[lower.block].statements.get(lower.statement_index)?.kind else { return None };
    let Rvalue::BinaryOp(BinOp::Le | BinOp::Lt, args) = &first.1 else { return None };
    let (Operand::Constant(_), Operand::Copy(place)) = &**args else { return None };
    let TerminatorKind::SwitchInt { discr, targets } = &body[lower.block].terminator().kind else { return None };
    let miss = targets.target_for_value(0);
    if discr.place()? != first.0 || !matches!(body[miss].terminator().kind, TerminatorKind::Unreachable) {
        return None;
    }
    let upper = targets.target_for_value(1).start_location();
    let [test] = body[upper.block].statements.as_slice() else { return None };
    if test.source_info.span != body.source_info(lower).span { return None; }
    let StatementKind::Assign(second) = &test.kind else { return None };
    let Rvalue::BinaryOp(BinOp::Le | BinOp::Lt, args) = &second.1 else { return None };
    let (Operand::Copy(other), Operand::Constant(_)) = &**args else { return None };
    let TerminatorKind::SwitchInt { discr, targets } = &body[upper.block].terminator().kind else { return None };
    (place == other && discr.place()? == second.0 && targets.target_for_value(0) == miss).then_some((lower, upper))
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
        binding_mutability: body.local_decls.iter_enumerated()
            .filter(|(_, d)| d.is_user_variable())
            .map(|(l, d)| (l, d.mutability.is_mut())).collect(),
        variants: body.local_decls.iter_enumerated().filter_map(|(l,d)| (d.ty.ty_adt_def().is_some_and(|a|a.is_enum()) && d.ty.needs_drop(tcx,body.typing_env(tcx))).then_some(l)).collect(),
        closures: body.local_decls.iter_enumerated().filter_map(|(l,d)| d.ty.is_closure().then_some(l)).collect(),
        named_shared_returns:if crate::text_oracle::v2::enabled(){
            crate::facts::semantics::named_shared_returns(tcx,body)
        }else{BTreeSet::new()},
        fallback_bounds: facts.switches.iter().filter(|s| s.arm.is_some())
            .filter_map(|s| fallback_bounds(body, s.edge.switch)).collect(),
        metadata_copies,
        shared_ref_slots: {
            use crate::facts::EndProjection;
            let mut slots = BTreeSet::new();
            let is_shared_ref_slot = |place: &PlaceId| -> bool {
                let Some(decl) = body.local_decls.get(place.local) else { return false };
                let mut ty = decl.ty;
                let mut variant: Option<rustc_abi::VariantIdx> = None;
                for step in &place.projection {
                    match step {
                        EndProjection::Deref => {
                            let Some(inner) = ty.builtin_deref(true) else { return false };
                            ty = inner;
                            variant = None;
                        }
                        EndProjection::Field(idx) => {
                            let field_idx = rustc_abi::FieldIdx::from_usize(*idx);
                            ty = match ty.kind() {
                                rustc_middle::ty::TyKind::Adt(adt, args) => {
                                    let v = variant.unwrap_or(rustc_abi::FIRST_VARIANT);
                                    let Some(f) = adt.variant(v).fields.get(field_idx) else { return false };
                                    crate::facts::type_parts::field_ty(tcx, body, f, args)
                                }
                                rustc_middle::ty::TyKind::Tuple(elems) => {
                                    let Some(t) = elems.get(*idx) else { return false };
                                    *t
                                }
                                rustc_middle::ty::TyKind::Closure(_, args) => {
                                    let Some(t) = args.as_closure().upvar_tys().get(*idx) else { return false };
                                    *t
                                }
                                _ => return false,
                            };
                            variant = None;
                        }
                        EndProjection::Downcast(v) => {
                            variant = Some(rustc_abi::VariantIdx::from_usize(*v));
                        }
                        EndProjection::Index(_) | EndProjection::ConstantIndex { .. } => {
                            let Some(inner) = ty.builtin_index() else { return false };
                            ty = inner;
                            variant = None;
                        }
                        _ => return false,
                    }
                }
                ty.is_mutable_ptr() && ty.builtin_deref(true).is_some_and(|t| t.is_ref() && !t.is_mutable_ptr())
            };
            for l in body.local_decls.indices() {
                let p = PlaceId::local(l);
                if is_shared_ref_slot(&p) {
                    slots.insert(p);
                }
            }
            for sp in &model.sites.places {
                for p in &sp.typed {
                    if is_shared_ref_slot(p) {
                        slots.insert(p.clone());
                    }
                }
            }
            slots
        },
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
        different_pointee: facts.loans.iter().flat_map(|info| {
            let src = info.issue.and_then(|at| body[at.block].statements.get(at.statement_index))
                .and_then(|st| match &st.kind {
                    rustc_middle::mir::StatementKind::Assign(a) if matches!(a.1, rustc_middle::mir::Rvalue::Ref(..)) =>
                        a.0.ty(body,tcx).ty.builtin_deref(true),
                    _=>None,
                });
            info.holders.iter().filter_map(move |h| {
                let dst = body.local_decls[h.local].ty.builtin_deref(true)?;
                (h.projection.is_empty() && tcx.erase_and_anonymize_regions(src?) != tcx.erase_and_anonymize_regions(dst))
                    .then_some((info.loan,h.local))
            })
        }).collect(),
        item_constructors: facts.iterators.iter().flat_map(|it|it.bindings.iter().map(move |b|(b.local,it.constructor))).collect(),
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
        opaque_iterator_items: facts.iterators.iter()
            .flat_map(|i| i.bindings.iter()
                .filter(|b| body.local_decls[b.local].ty.is_ref())
                .map(move |b| (b.local, i.opaque_item_loans.clone())))
            .filter(|(_, loans)| !loans.is_empty())
            .collect(),
        alternative_labels: alternative_labels(tcx, body, facts),
        macro_branches: facts.switches.iter().filter_map(|s| s.branch)
            .filter(|branch| matches!(tcx.hir_node(*branch), rustc_hir::Node::Expr(e) if e.span.from_expansion()))
            .map(|branch| crate::facts::draw_model::branch_key(branch)).collect(),
        path_labels: path_labels(tcx, facts),
        required_arms: required.iter()
            .map(|(&bb, path)| (bb, crate::facts::draw_model::leg_label(path))).collect(),
        try_success: try_success(tcx, body, facts),
        before_arm: before_arm(body, facts),
        errors: model.arrow_records.iter().filter_map(|r| {
            use crate::facts::EndProjection::{Downcast, Field};
            let place = r.source_place.as_ref()?;
            let [Downcast(v), Field(0)] = place.projection.as_slice() else { return None };
            let adt = body.local_decls[place.local].ty.ty_adt_def()?;
            let variant = adt.variants().get(rustc_abi::VariantIdx::from_usize(*v))?;
            (tcx.lang_items().result_err_variant() == Some(variant.def_id)).then(|| place.clone())
        }).collect(),
        // An incoming arm's transfer may be attached to a shared join
        // dot. Only exclusive entry edges can identify it there.
        committed: facts.switches.iter().filter_map(|s| {
            let target = s.edge.successor;
            let preds = crate::facts::graph::incoming(body, target);
            (preds.len() == 1 && preds[0] == s.edge.switch.block)
                .then_some((crate::facts::draw_model::branch_key(s.branch?), s.arm?, target))
        }).collect(),
        arm_entries: facts.switches.iter().filter_map(|s| {
            Some((crate::facts::draw_model::branch_key(s.branch?), s.arm?, s.edge.successor))
        }).collect(),
        try_calls: body.basic_blocks.iter_enumerated().filter_map(|(block, data)| {
            let rustc_middle::mir::TerminatorKind::Call { func, .. } = &data.terminator().kind else { return None };
            let rustc_middle::ty::FnDef(def, _) = func.ty(&body.local_decls, tcx).kind() else { return None };
            (tcx.lang_items().branch_fn() == Some(*def)).then_some(Location { block, statement_index: data.statements.len() })
        }).collect(),
        switch_terminators: body.basic_blocks.iter_enumerated()
            .filter(|(_, data)| matches!(data.terminator().kind, rustc_middle::mir::TerminatorKind::SwitchInt { .. } | rustc_middle::mir::TerminatorKind::FalseEdge { .. }))
            .map(|(block, data)| rustc_middle::mir::Location { block, statement_index: data.statements.len() }).collect(),
        sole_return: sole_return(body, &model),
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
        deref_calls: deref_calls(tcx, body),
        constant_ref_calls: facts.call_relationships.calls.iter().filter_map(|c| {
            use crate::facts::call_relationships::ReturnSource;
            let sources = c.return_sources.as_ref()?;
            (sources.len() == 1 && sources.contains(&ReturnSource::Constant)).then_some(c.location)
        }).collect(),
        component_returns: facts.call_relationships.calls.iter().filter_map(|c| {
            use crate::facts::call_relationships::ReturnSource;
            let sources = c.return_sources.as_ref()?;
            (sources.len() == 1 && matches!(sources.first(), Some(ReturnSource::Input { projection, .. })
                if projection.iter().any(|p| matches!(p, crate::facts::call_relationships::Projection::Field(_))))).then_some(c.location)
        }).collect(),
        possibly_empty: body.local_decls.iter_enumerated().filter_map(|(l, d)|
            d.ty.ty_adt_def().is_some_and(|a| a.is_enum() && a.variants().iter().any(|v| v.fields.is_empty())).then_some(l)).collect(),
        scrutinee_loans: scrutinee_loans(tcx, body, facts),
        guard_loans: guard_loans(tcx, body, facts),
        branch_keywords: facts.switches.iter().filter_map(|s| s.branch).filter_map(|branch| match tcx.hir_node(branch) {
            rustc_hir::Node::Expr(e) if e.span.from_expansion() => None,
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal), .. }) => Some((branch, "match")),
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::If(..), .. }) => Some((branch, "if")),
            _ => None,
        }).collect(),
        conditional_ends: conditional_end_rows(tcx, def_id),
        fieldless_arms: fieldless_arms(tcx, facts),
        loop_heads: model.loop_heads.clone(),
        exits: exit_rows(tcx, def_id),
        scope_ends: facts.scope_ends.clone(),
        exit_positions: exit_positions(tcx, facts),
        exit_words: exit_words(tcx, &model.exit_points),
        break_values: break_values(tcx, body, facts, &model.exit_points),
        exit_scope_locals: exit_scope_locals(tcx, facts, def_id),
        labeled_exits: labeled_exits(tcx, facts, def_id),
        staged_residuals: staged_residuals(tcx, facts),
        or_pattern_rows: or_pattern_rows(tcx, def_id),
        rhs_moved_stores: rhs_moved_stores(tcx, body, facts, def_id),
        index_stores: index_stores(tcx, def_id),
        arg_store_results: facts.call_relationships.calls.iter().filter_map(|c| {
                let call = CallId::at(body, c.location)?;
                let h = c.holders.as_ref()?;
                let dest = h.result.as_ref()?.destination.clone();
                Some(h.stores.iter().flat_map(|st| st.loans.iter().copied()).map(move |l| ((l, call), dest.clone())).collect::<Vec<_>>())
            }).flatten().collect(),
        mem_arg_effects: mem_arg_effects(tcx, body, facts, &model),
        call_store_notes: mir_call_store_notes(body, facts),
        tied_ref_params: mir_tied_ref_params(tcx, body, facts, def_id),
        take_calls: mir_take_calls(body, facts),
        interior_calls: mir_interior_calls(tcx, body),
        interior_mut_pointee_locals: mir_interior_mut_pointee_locals(tcx, body),
        binding_chain_condition: {
            let mut decls: Vec<(rustc_hir::HirId, rustc_middle::mir::Local)> = Vec::new();
            #[expect(clippy::iter_over_hash_type, reason = "entries are sorted before building the BTreeMap")]
            for (&h, &l) in &facts.bindings.declarations {
                decls.push((h, l));
            }
            decls.sort_by_key(|(h, l)| (l.as_usize(), h.local_id.as_usize()));
            decls.into_iter().filter_map(|(hir, local)| {
                let cond = crate::facts::draw_model::release_ends::binding_chain_condition(tcx, hir)?;
                Some((local, cond))
            }).collect()
        },
        unbound_loan_ends: unbound_loan_ends(body, facts, &model.ends),
        guard_arm,
        forced_guard_calls,
        later_tests,
        last_test_rows,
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
        aggregate_reservations: bwf.borrow_set.location_map().iter().enumerate().filter_map(|(loan, (&issue, borrow))| {
            use rustc_middle::mir::{Location, StatementKind, TerminatorKind};
            let rustc_borrowck::consumers::TwoPhaseActivation::ActivatedAt(at) = borrow.activation_location() else { return None };
            let aggregate = matches!(body[at.block].statements.get(at.statement_index).map(|s| &s.kind),
                Some(StatementKind::Assign(a)) if matches!(a.1, rustc_middle::mir::Rvalue::Aggregate(..)));
            // (rtfix1 F2: only a reservation that something runs inside, the
            // remaining operands, `Pair::Values(r, *r)`. `Some(w)` reborrows
            // `*w` and builds the value at once: nothing can read in between.)
            let doms = body.basic_blocks.dominators();
            let runs_between = body.basic_blocks.iter_enumerated().any(|(block, data)| (0..=data.statements.len()).any(|statement_index| {
                let loc = Location { block, statement_index };
                loc != issue && issue.dominates(loc, doms) && !at.dominates(loc, doms) && match data.statements.get(statement_index) {
                    Some(st) => matches!(st.kind, StatementKind::Assign(_)),
                    None => matches!(data.terminator().kind, TerminatorKind::Call { .. }),
                }
            }));
            (aggregate && runs_between).then_some(loan)
        }).collect(),
        returned_operand_loans: facts.returned_operand_loans.clone(),
        loan_kinds: loan_kinds(facts),
        writes: reference_writes(tcx, body, facts),
        component_dests: crate::facts::component_dests(tcx, body, facts),
        closure_drops: Vec::new(),
        capture_marks: Vec::new(),
        closure_frame: None,
        never_created: false,
        whole_copies: facts.value_flow.whole_copies.clone(),
        aggregate_copies: facts.value_flow.aggregate_copies.clone(),
        deref_writes: deref_writes(tcx, body, facts),
        teaching: crate::facts::teaching::collect(tcx, body, facts, bindings),
        dead_regions: facts.dead_regions.clone(),
        partly_dead: facts.partly_dead.clone(),
        let_else_stores: facts.let_else_stores.clone(),
        let_else_branches: facts.switches.iter().filter_map(|s| s.branch)
            .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch)))
            .filter(|&branch| matches!(tcx.hir_node(branch), rustc_hir::Node::LetStmt(stmt) if stmt.els.is_some()))
            .map(crate::facts::draw_model::branch_key).collect(),
        try_keepers: facts.value_flow.try_keepers.clone(),
        loop_notes: crate::facts::notes::loop_notes(tcx, body, facts, def_id),
        stored_projection_notes: facts.call_relationships.calls.iter().flat_map(|call| {
            let Some(recv) = call.holders.as_ref().and_then(|h| h.receiver.as_ref()).filter(|r| !r.unchanged) else { return Vec::new() };
            let rustc_middle::mir::TerminatorKind::Call { func, fn_span, args, .. } = &body[call.location.block].terminator().kind else { return Vec::new() };
            let Some(via) = crate::facts::draw_model::callee_name(tcx, func, *fn_span) else { return Vec::new() };
            recv.loans.iter().filter(|rl| rl.newly_held).filter_map(|rl| {
                let info = facts.loans.iter().find(|l| l.loan == rl.loan)?;
                if info.projected.is_none() && info.payload.is_none() { return None; }
                // The new-borrow path already carries this exact stored loan.
                // (The receiver by its compiler place.)
                let receiver = recv.place.id();
                if model.arrow_records.iter().any(|r| r.loan == Some(rl.loan) && r.stored_by.as_ref() == Some(&via)
                    && matches!(&r.arrow, Arrow::Borrow { row, .. } if *row == call.row)
                    && r.to_places.iter().any(|p| p.contains(&receiver))) { return None; }
                let place = stored_lender_words(info);
                let h = styled_name_html(&recv.place.name);
                let kind = if info.kind == FactBorrowKind::Mut { "mutable" } else { "shared" };
                let shared = args.get(rl.argument).is_some_and(|a| a.node.ty(body, tcx).ref_mutability() == Some(rustc_middle::mir::Mutability::Not));
                let text = if shared {
                    crate::svg_generator::hover_messages::stored_shared_reference(Some(&via), &h, kind, &place)
                } else {
                    format!("After {}, the borrow checker keeps the {kind} borrow of {place} live while {h} is in use", styled_name_html(&via))
                };
                Some((call.location, recv.place.clone(), text))
            }).chain(recv.operands.iter().filter_map(|operand| {
                let info = facts.loans.iter().find(|l| l.loan == operand.loan)?;
                let place = stored_lender_words(info);
                let holder = styled_name_html(&recv.place.name);
                let kind = if info.kind == FactBorrowKind::Mut { "mutable" } else { "shared" };
                let condition = if operand.conditional { format!("If the argument borrows {place}, ") } else { String::new() };
                Some((call.location, recv.place.clone(), format!("{condition}the borrow checker keeps the {kind} borrow of {place} live while {holder} is in use")))
            })).collect::<Vec<_>>()
        }).collect(),
        checked_joins: facts.checked_joins.iter().filter_map(|&(hir, cause)| Some((table.join_row(def_id.to_def_id(), hir)?, cause)))
            .filter(|(row, _)| !facts.dead_regions.iter().any(|r| r.rows.0 <= row + 1 && *row <= r.rows.1 + 1)).collect(),
        boundary_hirs: BTreeMap::new(),
        static_sources: BTreeMap::new(),
        static_reference_stores: BTreeMap::new(),
        wild_params: Vec::new(),
        local_calls: local_calls(tcx, body),
        local_call_args: local_call_args(body),
        static_statements: static_statements(tcx, body),
        manual_drops: manual_drops(tcx, body).into_iter().chain(op_assign_index_writes(tcx, body)).collect(),
        never_drops: never_drops(tcx, body, &model, facts),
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
        temp_operands: temp_operands(body, facts),
        moved_into: moved_into(tcx, body),
        parts_into: parts_into(tcx, body),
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
        process_exits: body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| match &data.terminator().kind {
            rustc_middle::mir::TerminatorKind::Call { target: None, func, .. } => func.const_fn_def()
                .filter(|(id, _)| ["process_exit", "process_abort"].iter().any(|s| tcx.is_diagnostic_item(rustc_span::Symbol::intern(s), *id)))
                .map(|_| body.terminator_loc(bb)),
            _ => None,
        }).collect(),
        unwind_releases: {
            let mut out: BTreeMap<rustc_middle::mir::Location, Vec<(usize, rustc_middle::mir::Location, rustc_middle::mir::Local, String, String)>> = BTreeMap::new();
            for ev in facts.rows.iter().flat_map(|r| &r.facts).filter(|ev| ev.drop_route == crate::facts::schema::DropRoute::Unwind) {
                let (crate::facts::Fact::BorrowEnd { loan, holder, .. }, Some(exit)) = (&ev.fact, ev.occurrence.exit) else { continue };
                let Some(lender) = facts.loans.iter().find(|l| l.loan == *loan).and_then(|l| l.lender_local) else { continue };
                let place = ev.end_places.first().map_or_else(|| holder.clone(), |p| p.name.clone());
                out.entry(exit).or_default().push((*loan, ev.occurrence.at, lender, place, holder.clone()));
            }
            out.into_iter().map(|(exit, mut ends)| {
                ends.sort_by_key(|e| e.1);
                (exit, ends.into_iter().map(|(loan, _, lender, place, holder)| (loan, lender, place, holder)).collect())
            }).collect()
        },
        never_kinds: {
            let running = crate::facts::draw_model::running_blocks(tcx, body);
            body.basic_blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && running.contains(bb))
                .filter_map(|(bb, data)| match &data.terminator().kind {
                    // (A function or closure of the student's crate, whose body
                    // says how it leaves: a call of `process::exit` itself keeps
                    // R12's and the never-returning call's own words.)
                    rustc_middle::mir::TerminatorKind::Call { target: None, func, .. } if func.const_fn_def().is_some_and(|(def, args)| def.is_local()
                        || args.types().next().is_some_and(|t| matches!(t.kind(), rustc_middle::ty::TyKind::Closure(id, _) if id.is_local()))) =>
                        crate::facts::callee_divergence(tcx, func)
                        .filter(|k| *k != crate::facts::Divergence::Panics).map(|k| (body.terminator_loc(bb), k)),
                    _ => None,
                }).collect()
        },
        panic_rows: {
            let running = crate::facts::draw_model::running_blocks(tcx, body);
            body.basic_blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && running.contains(bb))
                .filter_map(|(bb, data)| match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { target: None, func, .. } if crate::facts::draw_model::starts_panic(tcx, func) =>
                        Some(tcx.row_of(body.source_info(body.terminator_loc(bb)).span.source_callsite()).0),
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

/// The body a region's note names: the region's own, where code of
/// another body that runs shares one of its rows.
fn region_owner<'a>(bodies: &[SingleBody], body: &'a SingleBody, region: &crate::facts::notes::DeadRegion) -> Option<&'a str> {
    let (a, b) = region.rows;
    bodies.iter().any(|other| other.function.body != body.function.body && other.run_rows.range(a..=b).next().is_some())
        .then_some(body.label.as_str())
}

/// A dead region's note (N2), its rows as the panel numbers them (none
/// where the panel doesn't show them).
fn dead_region_note_clauses(region: &crate::facts::notes::DeadRegion, source_to_panel: &BTreeMap<usize, usize>, rows: bool, within: Option<&str>) -> Option<(String, Vec<Clause>)> {
    let panel = |row: usize| source_to_panel.get(&row).copied();
    let (lo, hi) = region.rows;
    let rows = if rows { Some((panel(lo)?, panel(hi)?)) } else { None };
    let unreachable = panel_runs(&region.unreachable, source_to_panel);
    Some(crate::svg_generator::hover_messages::note_dead_region_clauses(rows, dead_why(region.cause, source_to_panel), within, &unreachable))
}

/// Source-row runs as the panel numbers them (a run the panel doesn't
/// show both ends of is left out).
fn panel_runs(runs: &[(usize, usize)], source_to_panel: &BTreeMap<usize, usize>) -> Vec<(usize, usize)> {
    runs.iter().filter_map(|(lo, hi)| Some((*source_to_panel.get(lo)?, *source_to_panel.get(hi)?))).collect()
}

/// Why code never runs, its rows as the panel numbers them.
fn dead_why(cause: crate::facts::notes::DeadCause, source_to_panel: &BTreeMap<usize, usize>) -> crate::svg_generator::hover_messages::DeadWhy {
    use crate::facts::notes::DeadCause;
    use crate::svg_generator::hover_messages::DeadWhy;
    let panel = |row: usize| source_to_panel.get(&row).copied();
    match cause {
        DeadCause::Pattern { row } => DeadWhy::Pattern(panel(row)),
        DeadCause::Unreachable => DeadWhy::Unreachable,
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

fn dividing<'a>(plan: &'a BTreeMap<BranchId, PlaceBranch>, lane: &Leg) -> Vec<(&'a BranchId, &'a PlaceBranch)> {
    let mut out: Vec<(&BranchId, &PlaceBranch)> = plan.iter().filter(|(_, b)| b.forks && b.lane.as_ref() == Some(lane)).collect();
    out.sort_by_key(|(key, b)| (b.fork, b.join, (*key).clone()));
    out
}

/// The branch tree of the conditionals dividing a place that leave
/// `lane`, every arm of each (an implicit `else`, an empty arm), for
/// `layout`: one tree reserves the column's width and places its lanes.
fn lane_tree(plan: &BTreeMap<BranchId, PlaceBranch>, lane: &Leg) -> Vec<layout::BranchTree> {
    dividing(plan, lane).into_iter().map(|(key, b)| layout::BranchTree {
        arms: drawn_arms(b).map(|arm| layout::ArmTree::new(lane_tree(plan, &arm_lane(lane, key, arm.index)))).collect(),
        // (On the side of the lane it leaves away from that lane's sibling
        // arms, so they keep their places: to the left on the trunk and in a
        // left arm, to the right in a right arm.)
        stub_left: crate::facts::draw_model::cells::stub_fork(b.why) && lane.0.last().is_none_or(|(pk, pi)| plan.get(pk).is_none_or(|pb| {
            let drawn: Vec<usize> = drawn_arms(pb).map(|a| a.index).collect();
            drawn.iter().position(|i| i == pi).is_none_or(|at| 2 * at + 1 <= drawn.len())
        })),
        // (geo9: an exit fork's stubs that each leave on their own row and
        // nest nothing, `PlaceArm::stub_row`: one x for them all.)
        stacked: b.why == crate::facts::draw_model::cells::EXIT_FORK && {
            let rows: Vec<Option<usize>> = drawn_arms(b).filter(|a| a.nested.is_empty()).map(|a| a.stub_row.or(b.fork)).collect();
            rows.len() > 1 && rows.len() == drawn_arms(b).count() && rows.iter().collect::<BTreeSet<_>>().len() == rows.len()
        },
    }).collect()
}

/// The arms of a dividing branch that have lanes of their own: every arm,
/// except for an exit fork (`cells::EXIT_FORK`), whose arms that go on stay
/// on the lane it leaves and take no room beside it: only its stubs.
fn drawn_arms(b: &PlaceBranch) -> impl Iterator<Item = &crate::facts::draw_model::PlaceArm> {
    b.arms.iter().filter(move |a| !crate::facts::draw_model::cells::stub_fork(b.why) || a.exit_stub)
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
    x: BTreeMap<Leg, f64>,
    /// Per dividing branch: its fork and join ports, on the lane it leaves.
    fork: BTreeMap<BranchId, i64>,
    join: BTreeMap<BranchId, i64>,
    /// geo9: per exit stub lane leaving on its own row
    /// (`PlaceArm::stub_row`), its own fork port, a slant above that row.
    stub_fork: BTreeMap<Leg, i64>,
    /// Per arm lane: its column's ends (the ends of its slants from the
    /// fork and to the join).
    top: BTreeMap<Leg, i64>,
    bottom: BTreeMap<Leg, i64>,
    /// The arm lanes whose path leaves their branch: their column isn't
    /// bounded by the join.
    open: BTreeSet<Leg>,
    /// The registry: each painted dot's y by its `(lane, row)` mark, and
    /// each site a painted mark stands for, with its lane and y.
    dots: BTreeMap<(Leg, usize), i64>,
    sites: BTreeMap<SiteId, (Leg, i64)>,
}

impl SiteLayout {
    fn new(plan: &BTreeMap<BranchId, PlaceBranch>, x0: f64, y: &dyn Fn(usize) -> Option<i64>) -> Self {
        let mut out = Self { x: BTreeMap::new(), fork: BTreeMap::new(), join: BTreeMap::new(), stub_fork: BTreeMap::new(), top: BTreeMap::new(),
            bottom: BTreeMap::new(), open: BTreeSet::new(), dots: BTreeMap::new(), sites: BTreeMap::new() };
        out.x.insert(Leg::default(), x0);
        let tree = lane_tree(plan, &Leg::default());
        out.place(plan, &Leg::default(), &tree, (None, None), y);
        out
    }

    /// Places the ports of the branches leaving `lane`, inside the column
    /// `(after, before)` of the arm `lane` is (none for the trunk): a fork
    /// port no earlier than `after`, a join port no later than `before`, and
    /// a join never before its own fork.
    fn place(&mut self, plan: &BTreeMap<BranchId, PlaceBranch>, lane: &Leg, tree: &[layout::BranchTree],
        (after, before): (Option<i64>, Option<i64>), y: &dyn Fn(usize) -> Option<i64>) {
        let not_before = |v: i64, bound: Option<i64>| bound.map_or(v, |b| v.max(b));
        let not_after = |v: i64, bound: Option<i64>| bound.map_or(v, |b| v.min(b));
        for ((key, branch), node) in dividing(plan, lane).into_iter().zip(tree) {
            let parent_x = self.x[lane];
            // (geo7a2: an exit fork's stub leaves the line a slant above the
            // exit's row and ends at the exit's mark on the row.)
            let exit_fork = branch.why == crate::facts::draw_model::cells::EXIT_FORK;
            let fork = branch.fork.and_then(y).map(|f| if exit_fork { f - SLANT } else { f }).map(|f| not_after(not_before(f, after), before));
            // (A branch whose arms all leave has no join.)
            let join = fork.zip(branch.join.and_then(y)).map(|(fork, j)| not_after(j, before).max(fork));
            if let Some(fork) = fork { self.fork.insert(key.clone(), fork); }
            if let Some(join) = join { self.join.insert(key.clone(), join); }
            let xs = layout::arm_xs(node, parent_x as i64);
            for (arm, (x, sub)) in drawn_arms(branch).zip(xs.into_iter().zip(&node.arms)) {
                let label = arm_lane(lane, key, arm.index);
                self.x.insert(label.clone(), x as f64);
                // (geo9: a stub leaving on its own exit's row, below the
                // branch's first, `PlaceArm::stub_row`: its own port.)
                let own = arm.stub_row.filter(|r| exit_fork && Some(*r) != branch.fork).and_then(y)
                    .map(|f| not_after(not_before(f - SLANT, after), before));
                if let Some(f) = own { self.stub_fork.insert(label.clone(), f); }
                let (column_top, column_bottom) = match (own.or(fork), join) {
                    // (geo7a2: an exit fork's stub slants down from the line
                    // to the exit's mark on the exit's row, as a `?`'s does,
                    // whatever row the branch joins on.)
                    (Some(fork), _) if exit_fork => (Some(fork + SLANT), Some(fork + SLANT)),
                    // (geo7b: an edge fork's stub, `EDGE_FORK`, ends at its
                    // end's mark on the row, the join's for an implicit
                    // `else`: it never slants back into the join.)
                    (Some(fork), Some(join)) if branch.why == crate::facts::draw_model::cells::EDGE_FORK && fork + SLANT <= join => (Some(fork + SLANT), Some(join)),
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

    /// Where the slant into the arm lane `lane` of the branch leaves.
    fn fork_y(&self, lane: &Leg, key: &BranchId) -> Option<i64> {
        self.stub_fork.get(lane).or_else(|| self.fork.get(key)).copied()
    }

    fn x_of(&self, lane: &Leg) -> f64 {
        self.x.get(lane).copied().unwrap_or_else(|| self.x[&Leg::default()])
    }

    /// The band port of a mark on `lane` at a row drawn at `row_y`: on an
    /// arm's lane, inside its column (a mark on the fork row at the top
    /// port, on the join row at the bottom one).
    fn on_lane(&self, lane: &Leg, row_y: i64) -> i64 {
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
    fn dot_port(&self, lane: &Leg, row_y: i64, mark: &Option<(bool, BranchId)>) -> i64 {
        match mark {
            Some((true, key)) => self.join.get(key).copied().unwrap_or(row_y),
            Some((false, key)) => self.fork.get(key).copied().unwrap_or(row_y),
            None => self.on_lane(lane, row_y),
        }
    }

    /// Registers a painted dot: its mark and every site it combines.
    fn register(&mut self, lane: &Leg, row: usize, y: i64, sites: &[SiteId]) {
        self.dots.insert((lane.to_owned(), row), y);
        for s in sites { self.sites.entry(*s).or_insert((lane.to_owned(), y)); }
    }

    /// A registered site's y, where it is painted on `lane`.
    fn site(&self, site: Option<SiteId>, lane: &Leg) -> Option<i64> {
        self.sites.get(&site?).filter(|(l, _)| l == lane).map(|(_, y)| *y)
    }
}
/// The marks merged into one dot of a column (`render_with`): their
/// event kinds and sentences, whether it is drawn as a drop, and the
/// fork or join anchor it sits at (`(is a join, branch key)`).
/// G5: "a", "a and b", "a, b and c".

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

#[derive(Clone, Debug)]
struct ExitCond {
    text: String,
    loop_exit: Option<(LoopExitKind, usize)>,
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
#[path = "single/examples.rs"]
mod examples;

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
    fn kind(kind: StmtKind) -> Self { Self { kind, ..Default::default() } }
    fn qual(q: PathQualifier) -> Self { Self { qualifiers: vec![q], ..Default::default() } }
    fn trailing() -> Self { Self { trailing_note: true, ..Default::default() } }
    fn acquire(a: AcquireKind) -> Self { Self { acquire_kind: Some(a), ..Default::default() } }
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
    fn flatten_into(&mut self, line: &mut String, new_line: String) {
        // A single intact statement prefixed with the matching-path
        // condition still has exactly one home. Do not extend this to
        // combined or rewritten clauses.
        let intact = self.clauses.is_empty() && self.qualifiers.is_empty()
            && new_line.strip_prefix("If the pattern matches: ")
                .is_some_and(|body| body.trim_end_matches('.') == line.trim_end_matches('.'));
        *line = new_line;
        self.qualifiers.clear();
        self.leg_qualifier = false;
        self.path_led = None;
        for c in &self.clauses {
            self.tokens.extend(c.tokens.0.iter().filter(|t| t.starts_with('@'))
                    .map(|t| crate::svg_generator::svg_frontend::statement::unranged(t)));
        }
        for token in self.tokens.iter_mut().filter(|t| !intact && t.starts_with('@')) {
            *token = crate::svg_generator::svg_frontend::statement::unranged(token);
        }
        self.clauses.clear();
        self.kind = StmtKind::Plain;
        self.acquire_kind = None;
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

fn early_return_site(text: &str) -> String {
    strip_html_spans(text).split_whitespace()
        .find(|w| w.strip_prefix('L').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())))
        .map_or("", |w| w.trim_end_matches(|c: char| !c.is_ascii_digit())).to_owned()
}

fn cond_part_qual(words: &str) -> PathQualifier {
    if let Some(cond) = words.strip_suffix(" is false").filter(|c| !c.starts_with("the guard ") && !c.contains(", if ")) {
        return PathQualifier::NoElse(NoElseKind::CondExprFalse { styled: with_code_spans(cond), plain: cond.replace('`', "") });
    }
    let (text, plain_key) = (with_code_spans(&format!("If {words}")), format!("If {}", words.replace('`', "")));
    if !words.contains(" matches ") && words.ends_with(" is true") { PathQualifier::chain_test(text, plain_key) }
    else { PathQualifier::phrase(text, plain_key, false) }
}

#[derive(Default)]
struct DotEntry {
    events: Vec<&'static str>,
    lines: Vec<String>,
    /// Each line's `LineKey` (`None`: no effect of its own).
    keys: Vec<Option<LineKey>>,
    /// S4: structured exit & drop metadata parallel to `lines`.
    metas: Vec<LineMeta>,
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
    mark: Option<(bool, BranchId)>,
    /// The MIR locations of the boundaries merged into it: the effects
    /// it states, whichever row their spans have.
    at: BTreeSet<rustc_middle::mir::Location>,
    projected_access: bool,
    /// Task A: what the dot stands for, by model identity.
    identity: MarkIdentity,
    /// Task A: every fork or join identity merged into the dot (a second
    /// control on the row is kept, though the dot has one anchor).
    marks: Vec<(bool, BranchId)>,
    /// The exit scope ends its clauses state (`Ctx::stated_ends`).
    stated_ends: Vec<crate::facts::ScopeEnd>,
    /// Task C: each merged boundary's leg and the lines it gave the dot,
    /// for the boundaries that end the place's scope there.
    scope_legs: Vec<(Leg, Vec<String>, BTreeSet<rustc_middle::mir::Local>)>,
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

impl DotEntry {
    fn add_line(&mut self, line: String, key: Option<LineKey>) {
        self.add_line_meta(line, key, LineMeta::default());
    }

    fn add_line_meta(&mut self, line: String, key: Option<LineKey>, meta: LineMeta) {
        let rendered = rendered_line(&line, &meta);
        if let Some(kind) = &meta.acquire_kind {
            let same_q = |m: &LineMeta| m.qualifiers == meta.qualifiers && m.leg_qualifier == meta.leg_qualifier;
            if matches!(kind, AcquireKind::Plain { .. }) {
                if let Some(m) = self.metas.iter_mut().find(|m| same_q(m) && m.acquire_kind.as_ref().is_some_and(|r| r.subsumes(kind))) {
                    m.absorb_claims(&meta);
                    return;
                }
            }
            if matches!(kind, AcquireKind::Reassign { .. }) {
                if let Some(at) = self.metas.iter().position(|m| same_q(m) && m.acquire_kind.as_ref().is_some_and(|a| kind.subsumes(a))) {
                    if let Some(i) = self.lines.iter().zip(&self.metas).position(|(l, m)| rendered_line(l, m) == rendered) {
                        self.metas[i].absorb_claims(&meta);
                    } else {
                        let mut meta = meta;
                        meta.absorb_claims(&self.metas[at]);
                        self.lines[at] = line;
                        self.metas[at] = meta;
                    }
                    return;
                }
            }
        }
        if let Some(pos) = self.lines.iter().zip(&self.metas).position(|(l, m)| rendered_line(l, m) == rendered) {
            self.metas[pos].absorb_claims(&meta);
            if let Some(k) = key {
                if self.keys.get(pos).copied().flatten() != Some(k) && !self.metas[pos].extra_keys.contains(&k) {
                    self.metas[pos].extra_keys.push(k);
                }
            }
        } else {
            self.lines.push(line); self.keys.push(key); self.metas.push(meta);
        }
    }

    /// A clause about `loans` (a loan's lend or end, M5 T085). Two loans
    /// of one place on one mark word their clauses alike (`r = &s;
    /// read(r); s.clear(); r = &s; read(r);` issues two borrows of `s`,
    /// each lent, last used and ended): each is stated, qualified by
    /// where its borrow is written, keyed by loan id, never merged by
    /// text. `position` names a loan's source position.
    fn add_loan_line(
        &mut self,
        line: String,
        key: Option<LineKey>,
        mut meta: LineMeta,
        loans: &BTreeSet<usize>,
        position: &dyn Fn(usize) -> Option<String>,
        same_holders: &dyn Fn(&BTreeSet<usize>, &BTreeSet<usize>) -> bool,
        alternative: &dyn Fn(&BTreeSet<usize>) -> bool,
    ) {
        let rendered = rendered_line(&line, &meta);
        let label = |set: &BTreeSet<usize>| set.iter().next().and_then(|&l| position(l));
        let same: Vec<usize> = (0..self.loan_lines.len()).filter(|&i| self.loan_lines[i].0 == rendered).collect();
        if same.is_empty() {
            if let Some(pos) = self.lines.iter().zip(&self.metas).position(|(l, m)| rendered_line(l, m) == rendered) {
                self.metas[pos].absorb_claims(&meta);
                if let Some(k) = key {
                    if self.keys.get(pos).copied().flatten() != Some(k) && !self.metas[pos].extra_keys.contains(&k) {
                        self.metas[pos].extra_keys.push(k);
                    }
                }
            } else {
                self.loan_lines.push((rendered, loans.clone()));
                self.lines.push(line);
                self.keys.push(key);
                self.metas.push(meta);
            }
            return;
        }
        let Some(new) = label(loans) else { return };
        let others: Vec<Option<String>> = same.iter().map(|&i| label(&self.loan_lines[i].1)).collect();
        if others.iter().any(|o| o.as_ref().is_none_or(|o| *o == new)) || same.iter().any(|&i| !self.loan_lines[i].1.is_disjoint(loans)) {
            if let (Some(k), Some(pos)) = (key, self.lines.iter().zip(&self.metas).position(|(l, m)| rendered_line(l, m) == rendered)) {
                if self.keys.get(pos).copied().flatten() != Some(k) && !self.metas[pos].extra_keys.contains(&k) {
                    self.metas[pos].extra_keys.push(k);
                }
            }
            return;
        }
        // (Only loans that one holder takes in turn: where another holder
        // is the other loan's, the text is not about both.)
        if same.iter().any(|&i| !same_holders(&self.loan_lines[i].1, loans)) { return; }
        let conditional = same.iter().any(|&i| alternative(&self.loan_lines[i].1));
        for &i in &same {
            // (The first loan's clause gets its qualifier now.)
            if let Some(at) = self.lines.iter().zip(&self.metas).position(|(l, m)| rendered_line(l, m) == rendered) {
                if let Some(old) = label(&self.loan_lines[i].1) {
                    let body = if !self.metas[at].clauses.is_empty() {
                        render_clauses(&self.metas[at].clauses)
                    } else {
                        self.lines[at].clone()
                    };
                    self.lines[at] = loan_sentence(&old, &body, conditional);
                    self.metas[at].clauses.clear();
                    self.metas[at].kind = StmtKind::Plain;
                }
            }
        }
        let body = if !meta.clauses.is_empty() {
            render_clauses(&meta.clauses)
        } else {
            line
        };
        let qualified = loan_sentence(&new, &body, conditional);
        meta.clauses.clear();
        meta.kind = StmtKind::Plain;
        let qualified_rendered = rendered_line(&qualified, &meta);
        if !self.lines.iter().zip(&self.metas).any(|(l, m)| rendered_line(l, m) == qualified_rendered) {
            self.loan_lines.push((rendered, loans.clone()));
            self.lines.push(qualified);
            self.keys.push(key);
            self.metas.push(meta);
        }
    }
}

/// D25: a loan's clause with the loan's source position as its subject
/// ("The borrow written at L109:C9 keeps `s` borrowed while `held` is in
/// use"). Never a prefix and a colon before another full sentence.
fn loan_sentence(at: &str, line: &str, conditional: bool) -> String {
    let site = format!("The borrow written at {at}");
    if let Some(rest) = line.strip_prefix("This is the last use of this ") { return format!("For the borrow written at {at}, this is the last use of this {rest}"); }
    if let Some(rest) = line.strip_prefix("This borrow ends") { return format!("{site} ends{rest}"); }
    if let Some(rest) = line.strip_prefix("The borrow checker keeps ") { return format!("{site} keeps {rest}"); }
    if let Some(who) = line.strip_suffix(" uses this borrow for the last time here.") { return format!("{site} is used by {who} for the last time here."); }
    if let Some((place, rest)) = line.split_once(" is no longer ") { return format!("{site} has ended, so {place} is no longer {rest}"); }
    for kind in ["immutably", "mutably"] {
        if let Some((place, rest)) = line.split_once(&format!(" is {kind} borrowed by ")) {
            let place = place.strip_prefix("The ").map_or(place.to_owned(), |p| format!("the {p}"));
            if conditional {
                return format!("If the borrow written at {at} is taken, {place} is {kind} borrowed by {rest}");
            }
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

    fn effect_tokens(&self) -> Vec<String> {
        self.effects.iter().map(effect_token).collect()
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

/// S5d: a stroke's contract handle, for contract recording and V2 binding.
#[allow(clippy::too_many_arguments)]
fn stroke_mark(recording: bool, body: u32, hash: u64, lane: &Leg, row: usize, end: usize, state: Option<&Permission>, inactive: Option<&str>) -> Option<contract::MarkHandle> {
    (recording || crate::text_oracle::v2::enabled()).then(|| contract::MarkHandle::Stroke { body, hash, leg: lane.clone(), row, end,
        state: state.cloned(), inactive: inactive.map(str::to_owned) })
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
    // Layout: `runs(o)` already proves MIR exit-path membership (`runs_exit_end`);
    // `o.row > t.row` checks whether the visual lane continues downward below
    // `t` to a lower drop/storage-end row (in MIR, `StorageDead` at a closing
    // brace executes before `return`, even though it is drawn below `return`).
    let past = |t: &ModelBoundary| place.boundaries.iter().any(|o| o.leg == t.leg && o.row > t.row && runs(o));
    let lane_end = |o: &ModelBoundary| !normal && runs(o) && !past(o)
        && place.boundaries.iter().any(|t| terminal(t) && t.leg == o.leg && o.row > t.row);
    terminal(b) || lane_end(b) || !place.boundaries.iter().any(terminal) && runs(b)
}

/// Task C: an exit's scope end that leaves the place's scope: a `break` or
/// `continue` ends only the locals declared inside what it leaves
/// (`exit_scope_locals`); past it, the place's scope goes on.
fn leaves_scope(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, end: &crate::facts::ScopeEnd) -> bool {
    use crate::facts::point_locations;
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
    use crate::facts::point_locations;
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
    b.structure == "fn_exit" && b.point.is_some_and(|p| crate::facts::point_locations(p).iter().any(|l| exits.contains(l)))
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

fn has_value(p: &Permission) -> bool {
    p.init.has_value() && p.reference_live != Some(false)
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

/// "its holder r" in a lender's end clause (D12). The fact layer's `for`
/// loop iterator has no column and no name the student wrote.
fn holder_possessive(name: &str) -> String {
    if name == "<iterator>" { format!("{}'s", crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER) } else { format!("{}'s", styled_name_html(name)) }
}

fn its_holder(name: &str) -> String {
    if name == "<iterator>" { format!("its holder, {},", crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER) } else { format!("its holder {}", styled_name_html(name)) }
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

fn end_why_stmt(body: &SingleBody, table: &StateTable, why: &crate::facts::draw_model::EndWhy, end: &crate::facts::draw_model::EndOccurrence, column: &[crate::facts::PlaceId], row: usize) -> Option<(String, StmtKind)> {
    use crate::facts::draw_model::{EndReason, EndWhy};
    let text = end_why_line(body, table, why, end, column, row)?;
    // Two reasons for the same loan end, at the same mark. Keep the
    // call and the last use together only for the short capture note,
    // never when the holder has an additional source or path caveat.
    // A compound reason does not earn an endpoint-only credit.
    if end.reason == EndReason::LoanEnds && end.why.iter().any(|r| matches!(r, EndWhy::CallReturns(_, None))) {
        let mut last = end.why.iter().filter_map(|r| match r {
            EndWhy::LastUse(h, at) | EndWhy::Named(h, at) | EndWhy::LastUsedAt(h, at)
                if *at == row && h.projection.is_empty() && body.closures.contains(&h.id().local) => Some((r, h)),
            _ => None,
        });
        if let Some((reason, h)) = last.next() {
            let holder = shown_holder(&h.name);
            let short = format!("Rust tracks the borrow through {holder}'s last use here.");
            if last.all(|(_, p)| h.id() == p.id()) {
                if let EndWhy::CallReturns(call, None) = why {
                    if end_why_line(body, table, reason, end, column, row).as_ref() == Some(&short) {
                        return Some((format!("This borrow ends when {} returns (last use of {holder}).", styled_name_html(call)), StmtKind::Plain));
                    }
                } else if matches!(why, EndWhy::LastUse(p, _) | EndWhy::LastUsedAt(p, _) | EndWhy::Named(p, _) if p.id()==h.id()) && text == short {
                    return None;
                }
            }
        }
    }
    let kind = match why {
        crate::facts::draw_model::EndWhy::CallReturns(call, None) if end.reason == crate::facts::draw_model::EndReason::LoanEnds =>
            StmtKind::BorrowEndsWhenCallReturns { place: None, call: call.clone() },
        _ => StmtKind::Plain,
    };
    Some((text, kind))
}

/// Holder (or region owner) named by `why` in its rendered sentence, if any.
fn end_why_holder(why: &crate::facts::draw_model::EndWhy) -> Option<String> {
    use crate::facts::draw_model::EndWhy;
    match why {
        EndWhy::LastUse(h, _) | EndWhy::Named(h, _) | EndWhy::LastUsedAt(h, _)
        | EndWhy::Unused(h) | EndWhy::Replaced(h) | EndWhy::Overwritten(h)
        | EndWhy::Dead(h) | EndWhy::Held(h) | EndWhy::Dropped(h, ..) | EndWhy::Killed(_, h, ..) => Some(h.name.clone()),
        EndWhy::TupleWhole(_, tuple, _) => Some(tuple.clone()),
        EndWhy::Region(r) => Some(r.clone()),
        EndWhy::Exhausted(_) => Some("<iterator>".to_owned()),
        EndWhy::CallReturns(..) => None,
    }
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

/// Whether `holder` carried `end`'s loan at some point in the body, by MIR
/// value flow (`EndHolder::ever_carried`): then "{holder} held this borrow"
/// is true even where it refers elsewhere by now (`x = &b; x = y;`).
fn holder_ever_held(end: &crate::facts::draw_model::EndOccurrence, holder: &crate::facts::PlaceId) -> bool {
    end.holders.iter().filter(|h| h.place.id() == *holder).all(|h| h.ever_carried || h.proven || !h.proofs.is_empty())
}

// A mutable slot argument may be unchanged even when its lifetime
// includes another argument's loan. Use the actual store, including
// the shared reference through which the old slot reached its lender.
fn slot_reason(body: &SingleBody, at: Location, issue: Location, h: &crate::facts::schema::EndPlace, held: bool) -> Option<String> {
    let name = |l| body.model.place_wording(&PlaceId::local(l)).map(styled_name_html);
    for r in &body.flow.references.replacements {
        if !h.projection.is_empty() || !body.model.exec_order.dominates(r.call, at) { continue; }
        // The two slots can escape independently. Keep the proven
        // store even if the other slot may have changed through an alias.
        let local = h.id().local;
        if (local == r.untouched && !r.original_stable) || (local == r.slot && !r.slot_stable) {
            let mut reason = format!("The borrow checker tracks this borrow until here, even if the reference in {} has changed.", name(local)?);
            if r.slot_stable && !held && [r.before.0, r.after.0].contains(&issue) {
                reason.push_str(&format!(" The call stores a reference to {} in {}. {} points to {}.", name(r.after.1)?, name(r.slot)?, name(r.after.1)?, name(r.after.2)?));
            }
            return Some(reason);
        }
        if held && h.id().local == r.slot && issue == r.before.0 {
            return Some(format!("{} held this borrow through {} before the call.", name(r.slot)?, name(r.before.1)?));
        }
        if !held && h.id().local == r.untouched && issue == r.original.0 {
            return Some(format!("The borrow checker tracks the borrow of {} until {}'s last use here.", name(r.original.1)?, name(r.untouched)?));
        }
        if !held && h.id().local == r.untouched && (issue == r.before.0 || issue == r.after.0) {
            if !r.slot_stable {
                return Some(format!("The call leaves {} unchanged. The borrow checker tracks this borrow until here.", name(r.untouched)?));
            }
            return Some(format!("The call leaves {} unchanged and stores a reference to {} in {}. {} points to {}.",
                name(r.untouched)?, name(r.after.1)?, name(r.slot)?, name(r.after.1)?, name(r.after.2)?));
        }
    }
    None
}

/// REL.C3's clause for one reason an end is here (`EndWhy`), on a mark of
/// `column`: what the holder did, the call that returned, or the borrow
/// checker's region (D2). Where the loan goes on (a holder stops, a
/// caller's loan), the clause says so instead of an end. A holder's own
/// last use on its own row is its dot's own clause.
fn end_why_line(body: &SingleBody, table: &StateTable, why: &crate::facts::draw_model::EndWhy, end: &crate::facts::draw_model::EndOccurrence, column: &[crate::facts::PlaceId], row: usize) -> Option<String> {
    use crate::facts::draw_model::{EndReason, EndWhy};
    if let Some(issue) = table.loan(body.function, end.loan).and_then(|i| i.issue) {
        if let EndWhy::LastUse(h, _) | EndWhy::Held(h) = why {
            if let Some(text) = slot_reason(body, end.occurrence.at, issue, h, matches!(why, EndWhy::Held(_))) {
                return Some(text);
            }
        }
        if let EndWhy::LastUse(h, _) | EndWhy::LastUsedAt(h, _) | EndWhy::Named(h, _) | EndWhy::Held(h) = why {
            let refs = &body.flow.references;
            let at = end.occurrence.at;
            let local = h.id().local;
            if body.flow.later_than_result(&body.model,local,issue) && !refs.exposure.at.contains_key(&local) {
                return Some(format!("The borrow checker keeps this loan live through {}'s last use here. This loan began after the call returned.", shown_holder(&h.name)));
            }
            let direct_history = matches!(why, EndWhy::Held(_)) && table.loan(body.function,end.loan)
                .is_some_and(|l| l.direct_holders.contains(&h.id()));
            if refs.exposed(&body.model, local, at) && !direct_history
                && !(matches!(why, EndWhy::LastUse(..)) && end.raw_slots.contains(&local))
                && !refs.exact_writes.contains(&local) {
                let holder = shown_holder(&h.name);
                if matches!(why, EndWhy::Held(_)) {
                    return Some(format!("The borrow checker includes this loan among the possible sources of {holder}."));
                }
                let when = match why {
                    EndWhy::LastUsedAt(_, line) | EndWhy::LastUse(_, line) | EndWhy::Named(_, line) if *line != row =>
                        format!("at L{line} on this path"),
                    _ => "here".to_owned(),
                };
                if let Some(source) = body.flow.reference_source(&body.model, local, at) {
                    return Some(format!("The borrow checker keeps this loan live through {holder}'s last use {when}. {source}."));
                }
                if body.closures.contains(&local) {
                    return Some(format!("Rust tracks the borrow through {holder}'s last use {when}."));
                }
                return Some(format!("The borrow checker keeps this loan live through {holder}'s last use {when}, even if the reference in {holder} has changed."));
            }
            if !matches!(why, EndWhy::Held(_)) && refs.other_input.contains(&(h.id(), issue)) {
                return Some(format!("The read of {} uses the other argument's reference. The borrow checker tracks both argument loans until here.", shown_holder(&h.name)));
            }

        }
    }
    let proved = |place: &crate::facts::PlaceId| table.loan(body.function, end.loan)
        .and_then(|i| i.issue).is_some_and(|issue| {
            let read = end.holders.iter().find(|x| x.place.id() == *place).and_then(|x| x.last_at);
            body.flow.references.proves_read(place, issue, read)
        });
    let going_on = end.reason != EndReason::LoanEnds;
    let continues = if end.lender.as_ref().is_some_and(Lender::is_caller) { "the caller's value stays borrowed" } else { "the borrow continues" };
    // (A last use on another row than this mark's is stated by its line;
    // a named holder's, D12's, the same way.)
    if let EndWhy::LastUse(h, line) | EndWhy::Named(h, line) = why {
        if *line != row || matches!(why, EndWhy::Named(..)) { return end_why_line(body, table, &EndWhy::LastUsedAt(h.clone(), *line), end, column, row); }
    }
    Some(match why {
        EndWhy::Region(r) if !going_on && end.region_replaced =>
            format!("The borrow checker tracks this borrow until the last use of the replacement value in {} here.", shown_holder(r)),
        EndWhy::Region(r) if !going_on && end.region_holder.as_ref().is_some_and(|p| end.raw_slots.contains(&p.local)) =>
            format!("The borrow checker tracks this loan through this read of {r}.", r = shown_holder(r)),
        // A common lifetime can also arrive via a different local
        // (e.g. an argument to replace). Only a direct installation
        // supports explaining the constraint with this holder's history.
        EndWhy::Region(r) if table.loan(body.function, end.loan).is_some_and(|l| {
            let target = end.region_holder.as_ref().map(|p|p.local)
                .or_else(||end.holders.iter().find(|h|h.rewritten).map(|h|h.place.id().local));
            target.is_some_and(|p| l.direct_holders.iter().any(|q| q.local == p)
                || l.via_call.iter().any(|q| q.local == p)
                || l.direct_holders.is_empty() && l.via_call.is_empty()
                    && l.holders.iter().any(|q| q.local == p && q.projection.is_empty())
                || l.holder_stores.iter().any(|s| s.complete && s.place.local == p.index())
                || table.loans(body.function).any(|(_, outer)| outer.lender_place.as_ref().is_some_and(|inner|
                    l.direct_holders.contains(inner)) && outer.direct_holders.iter().any(|q| q.local == p)))
        }) =>
            region_line(r, going_on),
        EndWhy::Region(r) if !going_on =>
            format!("The borrow checker kept it borrowed until {}'s last use.", shown_holder(r)),
        EndWhy::Region(r) => format!("The borrow checker keeps this loan live through {}'s last use.", shown_holder(r)),
        EndWhy::LastUse(h, _) | EndWhy::Named(h, _) if column.contains(&h.id()) => return None,
        EndWhy::LastUse(h, _) | EndWhy::Named(h, _) if end.lender.as_ref().is_some_and(Lender::is_caller)
            && table.loans(body.function).any(|(_, i)| i.source == LoanSource::Untracked && !i.issuance_path.is_empty()
                && i.holders.contains(&h.id())) =>
            format!("If {} holds a reference derived from the caller's borrow, this is its last use of that reference.", shown_holder(&h.name)),
        // The raw slot's region clause already explains this last use.
        EndWhy::LastUse(h, _) if !going_on && end.raw_slots.contains(&h.id().local)
            && end.region_holder.as_ref() == Some(&h.id())
            && end.why.iter().any(|w| matches!(w, EndWhy::Region(_))) => return None,
        EndWhy::LastUse(h, _) | EndWhy::Named(h, _) if end.raw_slots.contains(&h.id().local) =>
            format!("The borrow checker tracks this borrow until the last use of the current reference in {} here.", shown_holder(&h.name)),
        EndWhy::LastUse(h, _) | EndWhy::Named(h, _)
            if holder_reassigned_later_same_row(body, end, &h.id(), row)
                && !end.holders.iter().any(|eh| eh.place.id() == h.id() && eh.proven && !eh.repointed_away) =>
        {
            let holder = shown_holder(&h.name);
            format!("This borrow ends at this use of {holder}, before {holder} is reassigned on this line.")
        }
        EndWhy::LastUse(h, _) | EndWhy::Named(h, _) => match holder_points_elsewhere(body, end, &h.id(), row) {
            Some(targets) => {
                let holder = shown_holder(&h.name);
                let refers = if targets.len() == 1 { "refers to" } else { "can refer to" };
                format!("{holder} {refers} {}. The lifetime of {holder} also covers this borrow, which ends at {holder}'s last use here.", targets.join(" or "))
            }
            // The elements share a region. A read of one slot can
            // end another slot's loan without reading that reference.
            None if table.loan(body.function, end.loan).is_some_and(|l| l.holder_stores.iter().any(|s|
                s.place.local == h.local && s.place.projection.iter().any(|p| matches!(p,
                    crate::facts::schema::EndProjection::ConstantIndex { .. } | crate::facts::schema::EndProjection::Index(_))))) =>
                format!("The borrow checker keeps this borrow live through the last use of the current value of {}.", shown_holder(&h.name)),
            // Reading a sibling keeps the aggregate's loans live. It
            // need not read this reference. An uncertain return has the
            // same distinction between a possible loan and a runtime use.
            None if body.flow.references.uncertain_result(&body.model, &h.id(), end.occurrence.at)
                || h.projection.is_empty() && body.flow.copied_value(h.id().local)
                    && end.why.iter().any(|w| matches!(w, EndWhy::TupleWhole(field, _, _) if field.local == h.local)) => {
                let selected = end.why.iter().any(|w| matches!(w,
                    EndWhy::TupleWhole(field, _, _) if field.local == h.local
                        && end.holders.iter().any(|x| x.place == *field && x.carried_on_some_paths)));
                if selected {
                    format!("If this borrow is selected, the borrow checker tracks it until {}'s last use here.", shown_holder(&h.name))
                } else {
                    format!("The borrow checker tracks this borrow until {}'s last use here.", shown_holder(&h.name))
                }
            }
            // (r57k2 B1: a holder whose value here carries this loan on
            // some paths only, `let mut r = &t; if c { r = &s; }`: it uses
            // the borrow on those paths. On the others the borrow checker
            // keeps the loan from the join on only: `drop(t)` right after
            // `r = &s` in the arm compiles, so no clause says it lasted
            // through r there.)
            None if end.holders.iter().any(|x| x.place.id() == h.id() && x.carried_on_some_paths) =>
                format!("{} uses this borrow for the last time here on the paths where it holds it.", shown_holder(&h.name)),
            None if !proved(&h.id()) => {
                let source = if end.issued_on_some_paths && table.option_ref_copy(body.function, &h.id(), Some(row)).is_some() {
                    let source = table.loan(body.function, end.loan)
                        .and_then(|l| l.lender_place.as_ref())
                        .and_then(|p| body.model.place_wording(p))
                        .map_or(String::new(), |s| format!(" to {}", styled_name_html(s)));
                    format!(" A branch can store a reference{source} in {} as Some.", shown_holder(&h.name))
                } else if let Some((call, input)) = body.flow.references.field_inputs.get(&h.id()) {
                    format!(" {call} fills this field from its {} argument.", if *input == 0 { "first" } else { "second" })
                } else {
                    body.flow.reference_source(&body.model, h.id().local, end.occurrence.at)
                        .map(|s| format!(" {s}.")).unwrap_or_default()
                };
                format!("The borrow checker tracks this loan through {}'s last use here.{source}", by_holder(&h.name))
            }
            None => format!("{} uses this borrow for the last time here.", shown_holder(&h.name)),
        },
        // (The holder's last use of this borrow, not of the place: it can
        // be given another value and used again.)
        EndWhy::LastUsedAt(h, line) if (going_on || column.contains(&h.id())) && !proved(&h.id()) =>
            format!("The borrow checker tracks this loan through {} last use at L{} on this path{}.", holder_possessive(&h.name), crate::row_space::shown_line(line),
                if going_on { format!("; {continues}") } else { String::new() }),
        EndWhy::LastUsedAt(h, line) if going_on => format!("This borrow was last used at L{} by {} on this path; {continues}.", crate::row_space::shown_line(line), by_holder(&h.name)),
        EndWhy::LastUsedAt(h, line) if column.contains(&h.id()) => format!("This borrow was last used at L{} by {} on this path.", crate::row_space::shown_line(line), styled_name_html(&h.name)),
        // (bkfix 13: when it ended, after its holder's last use, never
        // "ended here" of a row where nothing used it.)
        EndWhy::LastUsedAt(h, line) => format!("The borrow ended after {} last use at L{} on this path.", holder_possessive(&h.name), crate::row_space::shown_line(line)),
        // (txfix29 C060: a holder whose own reference isn't this loan's, a
        // copy of a shared reborrow made through the mutable reference that
        // holds it, `let _r2 = r;` with `r = &*m`: it holds a reference
        // derived from this borrow, not the borrow, whose kind can differ.)
        EndWhy::Unused(h) if table.loan(body.function, end.loan).is_some_and(|l| !l.direct_holders.is_empty() && !l.direct_holders.contains(&h.id())) =>
            format!("{} isn't used while it holds a reference derived from this borrow, so the borrow ends right away.", shown_holder(&h.name)),
        EndWhy::Unused(h) if table.loan(body.function, end.loan).is_some_and(|l|
            !h.projection.is_empty() && l.via_call.contains(&h.id())
            && l.issue.is_some_and(|issue| body.flow.installs_call_loan(end.occurrence.at, issue))) =>
            format!("No one reads the new reference in {}, so this borrow ends here.", shown_holder(&h.name)),
        EndWhy::Unused(h) => format!("{} isn't used while it holds this borrow, so the borrow ends right away.", shown_holder(&h.name)),
        EndWhy::Replaced(h) => format!("{} is given another reference here, and nothing uses this borrow after that, so it ends.", shown_holder(&h.name)),
        EndWhy::Overwritten(h) => format!("Assigning {} ends this borrow of {}: the borrow checker ends a loan of the data behind a reference when that reference is overwritten.",
            shown_holder(&h.name), styled_name_html(&format!("*{}", h.name))),
        EndWhy::Dead(h) if going_on || column.contains(&h.id()) => format!("{} doesn't use this borrow again on this path{}.", shown_holder(&h.name),
            if going_on { format!("; {continues}") } else { String::new() }),
        EndWhy::Dead(h) if !h.projection.is_empty() && end.holders.iter().any(|x|
            x.place == *h && x.carried_on_some_paths) =>
            format!("If this borrow is still live, it ends here. If {} held this borrow, it doesn't use it again on this path.", shown_holder(&h.name)),
        EndWhy::Dead(h) => format!("The borrow ended here; {} doesn't use it again on this path.", its_holder(&h.name)),
        // (hfix1 C3: the loan of *r is killed, the reborrow's holder goes on.)
        EndWhy::Killed(r, h, scope) => {
            let alternatives = body.flow.defs(h.id().local).nth(1).is_some() || end.issued_on_some_paths;
            let (r, h) = (styled_name_html(&r.name), shown_holder(&h.name));
            let cause = if *scope { format!("{r} goes out of scope here, which ends") } else { format!("Giving {r} another reference ends") };
            if alternatives {
                let event = if *scope { format!("{r} leaving scope") } else { format!("reassigning {r}") };
                return Some(format!("If {h} borrowed through {r}, {event} ends that loan while {h}'s reborrow still protects the original target."));
            }
            format!("{cause} the borrow checker's loan of the data behind {r}, but {h} still holds its reference and uses it later: what {r} pointed to stays borrowed through {h}.")
        }
        // (txfix8 item 3: its last read isn't the borrow's last use.)
        EndWhy::Held(h) if holder_points_elsewhere(body, end, &h.id(), row).is_some() && !holder_ever_held(end, &h.id()) => return None,
        EndWhy::Held(h) if body.model.shared_vectors.contains(&h.id().local)
            && body.model.stored_in_receiver.get(&end.loan).is_some_and(|stores|
                stores.iter().any(|s| !s.straight && s.place == h.id())) =>
            format!("The borrow checker ties this loan to {}'s lifetime even if execution skips the store.", shown_holder(&h.name)),
        EndWhy::Held(h) if table.loan(body.function, end.loan).is_some_and(|l|
            !l.direct_holders.is_empty() && !l.direct_holders.contains(&h.id()) && l.via_call.contains(&h.id())) =>
            format!("The borrow checker includes this loan among the possible sources of {}.", by_holder(&h.name)),
        EndWhy::Held(h) if end.holders.iter().any(|x| x.place.id() == h.id() && x.carried_on_some_paths) =>
            format!("Rust tracks this loan through {} on some paths.", shown_holder(&h.name)),
        EndWhy::Held(h) if !proved(&h.id()) =>
            format!("The borrow checker includes this loan among the possible sources of {}.", by_holder(&h.name)),
        EndWhy::Held(h) => format!("{} held this borrow.", shown_holder(&h.name)),
        // (fubatch2 item 2: NLL keeps the loan while any part of the tuple
        // is used, not only the field that holds it.)
        // (hfix1 C1: a struct's or array's field the same way.)
        EndWhy::TupleWhole(h, tuple, is_tuple) if body.flow.copied_value(h.id().local)
            && end.why.iter().any(|w| matches!(w, EndWhy::LastUse(p, _) if p.local == h.local && p.projection.is_empty()))
            && !column.iter().any(|p| p.local == h.id().local) =>
            format!("Reading another field can keep this borrow live because the borrow checker tracks {}{} as a whole.",
                if *is_tuple { "the tuple " } else { "" }, styled_name_html(tuple)),
        EndWhy::TupleWhole(h, tuple, is_tuple) => format!("{} borrow checker keeps this borrow while {t} is in use, because it tracks {}{t} as a whole.",
            if end.holders.iter().any(|x| x.place == *h && x.carried_on_some_paths) { "If this borrow is selected, the" } else { "The" },
            if *is_tuple { "the tuple " } else { "" }, t = styled_name_html(tuple)),
        // (Where the loan goes on, a caller's, the iterator's last use is
        // its holder's stop, D14: said by its line.)
        EndWhy::Exhausted(_) if going_on => return None,
        EndWhy::Exhausted(_) => {
            match &end.lender {
                Some(Lender::Column(l @ Endpoint::Place(_))) => format!("When the iterator runs out of items, the `for` loop's borrow of {l} ends. This borrow no longer restricts access to {l}.", l = body.model.endpoint_phrase(l).to_html()),
                Some(Lender::Deref(l @ Endpoint::Place(_))) => format!("When the iterator runs out of items, the `for` loop's borrow of the data behind {} ends.", body.model.endpoint_phrase(l).to_html()),
                _ => format!("When the iterator runs out of items, the `for` loop's borrow ends."),
            }
        }
        // (mf7: the holder's own drop, or its container's, is its last use.)
        EndWhy::Dropped(h, dropped, reassign, flag) => {
            let (h_name, d) = (styled_name_html(&h.name), styled_name_html(dropped));
            let old = if *reassign { "the old " } else { "" };
            let kind = if end.kind.exclusive() { "mutable" } else { "shared" };
            let of = match &end.lender { Some(Lender::Column(l @ Endpoint::Place(_))) => format!(" of {}", body.model.endpoint_phrase(l).to_html()), _ => String::new() };
            // Dropping the container does not identify the reaching
            // reference, including when the drop precedes replacement.
            let mut text = if end.issued_on_some_paths || end.holders.iter().any(|x| x.place == *h && x.carried_on_some_paths) {
                format!("On paths where {h_name} holds this {kind} borrow{of}, it ends when {old}{d} is dropped")
            } else if !h.projection.is_empty() && !*reassign {
                format!("The borrow checker tracks the {kind} borrow{of} through {h_name} until {d} is dropped")
            } else {
                format!("{}{h_name}'s {kind} borrow{of} ends when {old}{d} is dropped", if *reassign { "The old " } else { "" })
            };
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
        // Do not merge an outer loan on one path with a different
        // receiver loan on another just because both calls have the
        // same label.
        EndWhy::CallReturns(call, None) if end.path.is_some()
            && body.model.ends.iter().any(|other| other.kind != end.kind && other.lender == end.lender
                && other.why.iter().any(|w| matches!(w, EndWhy::CallReturns(c, None) if c == call))) => {
            let kind = table.loan(body.function, end.loan)
                .and_then(crate::svg_generator::hover_messages::loan_kind_word)
                .map(|k| format!("{k} ")).unwrap_or_default();
            format!("This {kind}borrow ends when {} returns.", styled_name_html(call))
        }
        EndWhy::CallReturns(call, None) => format!("This borrow ends when {} returns.", styled_name_html(call)),
    })
}

/// D2: why a loan outlives its holder's last use: where it ends, or
/// (`going_on`) where a holder stops using it and it goes on.
fn region_line(r: &str, going_on: bool) -> String {
    let r = styled_name_html(r);
    if going_on {
        format!("The borrow checker keeps this loan live through {r}'s last use, because {r}'s single lifetime also covers the reference {r} held before.")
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
/// `here`: the mark it is said on is that join's (txfix23 C026: a mark on
/// the end's own row, where no join is drawn, says only "where the paths
/// join").
fn rejoin_restriction(end: &crate::facts::draw_model::EndOccurrence, name: &str, here: bool) -> Option<String> {
    let holders: Vec<String> = end.later_continuing.iter().filter(|h| h.name == "<iterator>" || shown(&h.name).is_some())
        .map(|h| shown_holder(&h.name)).collect();
    if holders.is_empty() { return None; }
    Some(format!("Where the paths join{}, {} is borrowed again: on another path that reaches the join, {} still carries this borrow.",
        if here { " here" } else { "" }, styled_name_html(name), holders.join(" or ")))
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

/// S4: structured kind of a homed statement note (replaces the text-keyed
/// `margin_kinds` map).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarginKind {
    Drop,
    Transfer,
    Unreachable,
    Loop,
    Checked,
    ScopeEnd,
    ExitFold,
    TransferEnd,
    Result,
    Wild,
}

impl MarginKind {
    fn as_str(self) -> &'static str {
        match self {
            MarginKind::Drop => "note:drop",
            MarginKind::Transfer => "note:transfer",
            MarginKind::Unreachable => "note:unreachable",
            MarginKind::Loop => "note:loop",
            MarginKind::Checked => "note:checked",
            MarginKind::ScopeEnd => "note:scope_end",
            MarginKind::ExitFold => "note:exit_fold",
            MarginKind::TransferEnd => "note:transfer_end",
            MarginKind::Result => "note:result",
            MarginKind::Wild => "note:wild",
        }
    }
}

/// S4: a statement awaiting a D46/D58.4 home, carrying its own structured
/// metadata instead of looking it back up in six text-keyed maps.
#[derive(Clone)]
struct MarginClause {
    text: String,
    kind: MarginKind,
    transfer: Option<usize>,
    drops: Vec<crate::facts::effects::EffectId>,
    ends: Vec<crate::facts::effects::EffectId>,
    results: Vec<Arrow>,
    tries: Vec<crate::facts::draw_model::transfers::Transfer>,
    /// Calls receiving a successful `?` payload, even outside contract mode.
    try_receivers: BTreeSet<Location>,
    wild: Option<(usize, &'static str)>,
    unhomed_indices: Vec<usize>,
    /// S4: true when this clause mentions a runtime drop flag (replaces `!text.contains("drop flag")`).
    has_drop_flag: bool,
    /// S4: structured exit & drop metadata for clauses appended onto dots.
    meta: LineMeta,
    /// S4: when `text` starts with `ON_THIS_PATH`, the unprefixed lowercase body
    /// so temp-drop path naming reads it directly instead of parsing the prefix.
    on_this_path_body: Option<String>,
}

impl MarginClause {
    fn new(kind: MarginKind, text: String) -> Self {
        Self {
            text, kind, transfer: None, drops: Vec::new(), ends: Vec::new(),
            results: Vec::new(), tries: Vec::new(), try_receivers: BTreeSet::new(), wild: None, unhomed_indices: Vec::new(),
            has_drop_flag: false, meta: LineMeta::default(), on_this_path_body: None,
        }
    }

    fn with_meta(mut self, meta: LineMeta) -> Self {
        self.meta = meta;
        self
    }

    fn merge_from(&mut self, other: MarginClause) {
        if self.kind == MarginKind::Drop && other.kind != MarginKind::Drop { self.kind = other.kind; }
        for id in other.drops { if !self.drops.contains(&id) { self.drops.push(id); } }
        for id in other.ends { if !self.ends.contains(&id) { self.ends.push(id); } }
        self.results.extend(other.results);
        self.try_receivers.extend(other.try_receivers);
        for t in other.tries {
            if !t.proof.effects.iter().all(|id| self.tries.iter().any(|e| e.proof.effects.contains(id))) {
                self.tries.push(t);
            }
        }
        if self.wild.is_none() { self.wild = other.wild; }
        // (S5e: and the statement tags it carries, a transport's.)
        absorb_tokens(&mut self.meta.tokens, &other.meta.tokens);
        for idx in other.unhomed_indices { if !self.unhomed_indices.contains(&idx) { self.unhomed_indices.push(idx); } }
        self.has_drop_flag |= other.has_drop_flag;
        self.meta.unwind_note |= other.meta.unwind_note;
        if self.on_this_path_body.is_none() { self.on_this_path_body = other.on_this_path_body; }
        if self.meta.loop_exit.is_none() && other.meta.loop_exit.is_some() { self.meta.loop_exit = other.meta.loop_exit; }
        if self.meta.scope_detail == scope::ScopeDetail::None && other.meta.scope_detail != scope::ScopeDetail::None {
            self.meta.scope_detail = other.meta.scope_detail;
            self.meta.scope_here |= other.meta.scope_here;
        }
        if self.meta.exit_route.is_none() && other.meta.exit_route.is_some() { self.meta.exit_route = other.meta.exit_route; }
        if self.meta.bare_exit.is_none() && other.meta.bare_exit.is_some() { self.meta.bare_exit = other.meta.bare_exit; }
        self.meta.states_drop |= other.meta.states_drop;
        self.meta.definite_drop_here |= other.meta.definite_drop_here;
        if self.meta.exit_core.is_none() && other.meta.exit_core.is_some() { self.meta.exit_core = other.meta.exit_core; }
        if self.meta.qualifiers.is_empty() && !other.meta.qualifiers.is_empty() {
            self.meta.qualifiers = other.meta.qualifiers;
            self.meta.leg_qualifier = other.meta.leg_qualifier;
        }
        self.meta.depending_on_path |= other.meta.depending_on_path;
        if matches!(self.meta.kind, StmtKind::Plain) && !matches!(other.meta.kind, StmtKind::Plain) {
            self.meta.kind = other.meta.kind;
        }
        if self.meta.clauses.is_empty() && !other.meta.clauses.is_empty() {
            self.meta.clauses = other.meta.clauses;
        }
        self.meta.normal_scope_wrapped |= other.meta.normal_scope_wrapped;
        self.meta.panic_leg |= other.meta.panic_leg;
    }
}

/// D46: what a statement states, for its home class (`no_home_class`): its
/// note kind, the drops and call results it states, and a `_` parameter's
/// position and event kind. (S5e: the census finds what it states by its
/// tags, `Unplaced::tokens`.)
struct Stated {
    kind: &'static str,
    drops: Vec<crate::facts::effects::EffectId>,
    results: Vec<Arrow>,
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
    clauses: Vec<Clause>,
    on_this_path_body: Option<String>,
    transfer: Option<usize>,
    stated: Stated,
    /// S5: the drops and loan ends it states and a `_` parameter's
    /// `wild:<position>` (`StmtTokens`), wherever it goes.
    tokens: Vec<String>,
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

/// S5e (D46.4, D58.4): a statement the drawing leaves out on purpose, with
/// no home or implied by a caller's mark `by`, declared in the final SVG
/// (`data-rv-unplaced` on the timeline, contract mode only): its body, its
/// line, its note kind, why (or its nhprop class), the tags of what it
/// states (`Unplaced::tokens`), the implying mark and its text. The
/// contract check reads the declaration there (`homes_from_svg`); where a
/// statement went is no record: the check finds its tags.
#[allow(clippy::too_many_arguments)]
fn declare_unplaced(decl: &mut Vec<String>, body: &SingleBody, kind: &str, line: usize, html: &str, tokens: &[String], why: &str, by: Option<&contract::Home>) {
    let enc = |s: &str| s.replace('%', "%25").replace(' ', "%20").replace(',', "%2C").replace(';', "%3B").replace('|', "%7C").replace('"', "%22")
        .replace('&', "%26").replace('<', "%3C").replace('>', "%3E").replace('\'', "%27").replace('\n', "%0A");
    // A binding request only applies to displayed text. It is not
    // a statement tag for the unplaced transport census.
    let tokens = tokens.iter().filter(|t| !t.starts_with("@binding:")).map(|t| enc(t)).collect::<Vec<_>>().join(",");
    let (elem, var, by_line, at, inside) = by.map_or(Default::default(), |h| (h.elem.to_owned(), h.var.clone(), h.line.to_string(),
        h.at.map(|a| a.to_string()).unwrap_or_default(), h.inside.clone().unwrap_or_default()));
    let fields = [if by.is_some() { "implied" } else { "nohome" }.to_owned(), body.function.body.index.as_u32().to_string(), line.to_string(),
        kind.to_owned(), why.to_owned(), tokens, elem, var, by_line, at, inside, contract::plain_text(html)];
    decl.push(fields.iter().enumerate().map(|(i, f)| if i == 5 { f.clone() } else { enc(f) }).collect::<Vec<_>>().join(";"));
}

/// `declare_unplaced` for an `Unplaced` statement with no home, with why.
fn declare(decl: &mut Vec<String>, enabled: bool, u: &Unplaced, why: &str) {
    if enabled { declare_unplaced(decl, u.body, u.stated.kind, u.line, &u.text, &u.tokens, why, None); }
}

/// `declare_unplaced` for an `Unplaced` statement left out, implied by the
/// caller's mark `by` (D58.4), with its nhprop class.
fn declare_implied(decl: &mut Vec<String>, enabled: bool, u: &Unplaced, class: &str, by: &contract::Home) {
    if enabled { declare_unplaced(decl, u.body, u.stated.kind, u.line, &u.text, &u.tokens, class, Some(by)); }
}

/// D43/D46: a call's result passed straight into another call whose mark
/// isn't on the transfer's row: its statement, for a home on that row.
struct UnhomedResult {
    body: rustc_hir::def_id::DefIndex,
    row: usize,
    title: String,
    qualifier: Option<PathQualifier>,
    arrow: Arrow,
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

type SiteDots = BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn), BTreeMap<SiteId, Vec<(i64, i64, i64, u8)>>>;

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

/// lfJ (D42): where a column that has no painted dot on or above `row_y`
/// first receives a value below it: its one painted receipt (an `Init`, a
/// move, copy or borrow into it) on the nearest row after `row_y`.
fn first_receipt_below(model: &BodyModel, painted: Option<&BTreeMap<SiteId, Vec<(i64, i64, i64, u8)>>>, row_y: i64) -> Option<(i64, i64)> {
    use crate::facts::effects::EffectKind;
    let painted = painted?;
    if painted.values().flatten().any(|p| p.2 <= row_y) { return None; }
    let receipt = |s: &SiteId| model.sites.get(*s).effects.iter().any(|e| matches!(model.effect_ids[e.0 as usize].0.role,
        EffectKind::Init | EffectKind::Move | EffectKind::Copy | EffectKind::Borrow));
    let mut at: Vec<(i64, i64, i64)> = painted.iter().filter(|(s, _)| receipt(s)).flat_map(|(_, at)| at.iter())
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

fn pattern_row(body: &SingleBody, row: usize, keeper: &PlaceId) -> bool {
    body.branches.values().any(|(fork, _)| *fork == Some(row))
        || body.let_else_stores.iter().any(|s| body.model.place_at(keeper).is_some_and(|p| p.locals.contains(&s.local)))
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
                model.sites.of_place(place.place_ix).filter(|s| holds(s.after) && !holds(s.before)).map(|s| s.id).collect()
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

/// Translate only a uniquely committed MIR outcome. An intermediate
/// guard in legs_and_rows::guard_edges is still evaluating the
/// condition. Its successor must have its own condition wording.
pub(crate) fn guard_words(body: &SingleBody, facts: &crate::facts::BodyFacts, guard: crate::facts::claims::Guard, home: &crate::facts::claims::MarkWitness) -> Option<String> {
    use crate::facts::claims::{BranchValue, Epoch, Guard, View};
    let Guard::Edge { epoch: Epoch::Outside, at, value: value @ (BranchValue::Case(_) | BranchValue::Otherwise) } = guard else { return None };
    let cfg = facts.cfgs[View::Runtime as usize].as_ref()?;
    if cfg.loop_at(at).is_some() {return None}
    let (_,target) = cfg.successors(at).find(|e| e.0 == value)?;
    if cfg.successors(at).filter(|e| e.1 == target).count() != 1 {return None}
    let mut choices = facts.switches.iter().filter(|x| x.edge.switch == at && x.edge.successor == target.block);
    let exit = choices.next()?;
    if choices.next().is_some() {return None}
    let branch = crate::facts::draw_model::branch_key(exit.branch?);
    if body.macro_branches.contains(&branch) { return None }
    let qualifier = if facts.claim_guards.contains(&(exit.edge,branch)) {
        // A chain part is nameable only at its exclusive entry.
        if facts.switches.iter().filter(|x| x.edge.successor == target.block).count() != 1 {return None}
        cond_part_qual(body.condition_parts.get(&target).or_else(||body.chain_parts.get(&target))?)
    } else {
        let index = exit.arm?;
        if facts.switches.iter().filter(|x| x.branch == exit.branch && x.arm == Some(index)).count() != 1 {return None}
        let label = body.path_labels.get(&branch)?.get(index)?;
        // Reused arm labels cannot distinguish different tests.
        if body.path_labels.values().flatten().filter(|l| *l == label).count() != 1 {return None}
        PathQualifier::from_arm_label(label, styled_name_html)
    };
    // Check the exact displayed slot against the MIR binding at every
    // home of the dot. Do not extract identifiers from compound tests.
    let printed = match &qualifier {
        PathQualifier::NoElse(NoElseKind::CondExprFalse { plain, .. }) => Some(plain.as_str()),
        PathQualifier::Phrase { plain_key, kind: super::super::statement::PhraseKind::ChainTest, .. } =>
            Some(plain_key.strip_prefix("If ")?.strip_suffix(" is true")?),
        PathQualifier::Phrase { plain_key, .. } if plain_key != "If the pattern matches"
            && plain_key != "If the pattern doesn't match" => return None,
        _ => None,
    };
    cfg.nameable(at, home, printed).then(|| render_qualifiers_head(&[qualifier]))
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

/// txfix17: `line` (already rendered) said on `leg`'s path, the path first
/// (`statement::prefix_path`).
fn lead_with_path(body: &SingleBody, leg: &Leg, line: &str) -> String {
    crate::svg_generator::svg_frontend::statement::prefix_path(&path_lead(body, leg), line)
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

fn mir_tied_ref_params<'tcx>(
    tcx: rustc_middle::ty::TyCtxt<'tcx>,
    body: &rustc_middle::mir::Body<'tcx>,
    facts: &crate::facts::BodyFacts,
    def_id: rustc_span::def_id::LocalDefId,
) -> BTreeMap<rustc_middle::mir::Local, (String, crate::svg_generator::data::TiedInputs)> {
    use rustc_hir::PatKind;
    use rustc_middle::ty;
    if !matches!(tcx.def_kind(def_id), rustc_hir::def::DefKind::Fn | rustc_hir::def::DefKind::AssocFn) {
        return BTreeMap::new();
    }
    let sig = tcx.liberate_late_bound_regions(
        def_id.to_def_id(),
        tcx.fn_sig(def_id).instantiate_identity().skip_norm_wip(),
    );
    let ty::Ref(result, ..) = sig.output().kind() else { return BTreeMap::new() };
    let name = result.to_string();
    if result.is_static() || name == "'_" || !name.starts_with('\'') || !name[1..].chars().all(|c| c.is_alphanumeric() || c == '_') {
        return BTreeMap::new();
    }
    let mut regions = vec![*result];
    let outlives: Vec<(ty::Region<'tcx>, ty::Region<'tcx>)> = tcx.predicates_of(def_id.to_def_id()).predicates.iter()
        .filter_map(|(clause, _)| clause.as_region_outlives_clause())
        .map(|pred| { let ty::OutlivesPredicate(a, b) = pred.skip_binder(); (a, b) })
        .collect();
    let mut grew = true;
    while grew {
        grew = false;
        for (a, b) in &outlives {
            if regions.contains(b) && !a.is_static() && !regions.contains(a) {
                regions.push(*a);
                grew = true;
            }
        }
    }
    let tied_input = |t: ty::Ty<'tcx>| t.walk().any(|g| g.as_region().is_some_and(|r| regions.contains(&r)));
    let outer_tied = |t: ty::Ty<'tcx>| matches!(t.kind(), ty::Ref(r, ..) if regions.contains(r));
    // (txp2: the tied parameters by name, where each is a plain binding.)
    let names: Vec<String> = tcx.hir_body_owned_by(def_id).params.iter().zip(sig.inputs()).filter(|(_, t)| tied_input(**t))
        .map(|(p, _)| match p.pat.kind { PatKind::Binding(_, _, ident, None) => Some(ident.to_string()), _ => None })
        .collect::<Option<Vec<_>>>().unwrap_or_default();
    let base_inputs = crate::svg_generator::data::TiedInputs {
        count: sig.inputs().iter().filter(|t| tied_input(**t)).count(),
        total: sig.inputs().len(),
        reassigned: false,
        nested: sig.inputs().iter().any(|t| tied_input(*t) && !outer_tied(*t)),
        names,
    };
    let mut out = BTreeMap::new();
    for (param, ty) in tcx.hir_body_owned_by(def_id).params.iter().zip(sig.inputs()) {
        if !outer_tied(*ty) { continue; }
        let PatKind::Binding(_, id, ..) = param.pat.kind else { continue };
        let Some(&local) = facts.bindings.declarations.get(&id) else { continue };
        let reassigned = body.basic_blocks.iter().flat_map(|b| &b.statements).any(|s| {
            matches!(&s.kind, rustc_middle::mir::StatementKind::Assign(a) if a.0.as_local() == Some(local))
        });
        out.insert(local, (name.clone(), crate::svg_generator::data::TiedInputs { reassigned, ..base_inputs.clone() }));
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

fn endpoint_destination_phrase(model: &crate::facts::draw_model::BodyModel, ep: &Endpoint) -> Option<PlacePhrase> {
    match ep {
        Endpoint::Place(p) => model.place_phrase(p).cloned(),
        Endpoint::Static(def) => model.static_words.get(def).cloned().map(PlacePhrase::code),
        Endpoint::Call(_) | Endpoint::CallSite(_) => model.call_info(ep).map(|c| PlacePhrase::code(c.name.clone())),
        Endpoint::ClosureCall(_) => model.call_info(ep).map(|c| PlacePhrase::closure_passed_to(c.name.clone())),
        _ => None,
    }
}

fn endpoint_destination(model: &crate::facts::draw_model::BodyModel, ep: &Endpoint) -> Option<String> {
    match ep {
        Endpoint::Place(p) => model.place_wording(p).map(str::to_owned),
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


/// CR24: the MIR locals among `locals` (a column's) that the boundary's own
/// effects act on (its occurrences' places and drops), not every same-name
/// binding the column draws; for a boundary that names none (a structural
/// mark), the bindings a loop's pass declares, or the column's local when
/// it has one. Empty: say less.
pub(super) fn boundary_own_locals(locals: &BTreeSet<rustc_middle::mir::Local>, b: &ModelBoundary) -> BTreeSet<rustc_middle::mir::Local> {
    let own: BTreeSet<_> = b.occurrences.iter()
        .filter_map(|o| match &o.id.slot { crate::facts::effects::EffectSlot::Place(p) if locals.contains(&p.local) => Some(p.local), _ => None })
        .chain(b.drops.iter().filter_map(|d| d.place.as_ref()).map(|p| p.local).filter(|l| locals.contains(l)))
        .collect();
    if !own.is_empty() { return own; }
    // (A loop's closing brace: the bindings its pass declares, D31.)
    if b.pass_scope { return b.pass_scope_locals.clone(); }
    if locals.len() == 1 { locals.clone() } else { BTreeSet::new() }
}

/// txfix2 (#696's reused name): the typed places of a column that a
/// boundary's own effects act on. A column can draw several same-name
/// bindings (`a` of two `if let Some(a)`s); whether the binding is bound on
/// a path is a question about the one whose scope ends there, not the
/// others. All of them when the boundary names none.
fn boundary_typed<'p>(typed: &'p [PlaceId], locals: &BTreeSet<rustc_middle::mir::Local>) -> Vec<&'p PlaceId> {
    let own: Vec<&PlaceId> = typed.iter().filter(|p| locals.contains(&p.local)).collect();
    if own.is_empty() { typed.iter().collect() } else { own }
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

/// D53 (intR1 T279): what a loan of a parameter's argument borrows, where
/// the parameter's pattern binds by reference (`fn field(P { ref name, age
/// }: P)`): "field name of the argument passed in for this parameter",
/// never a temporary (the pattern creates none). By the loan's own store
/// (`ParamArrival`, at its issue), never by the lender's spelling.
pub(super) fn argument_lender_words(body: &SingleBody, info: &crate::facts::schema::LoanInfo) -> Option<String> {
    let issue = info.issue?;
    let arrival = body.model.param_arrivals.iter().find(|a| a.at == issue && !a.through_reference && matches!(a.how, "shared" | "mut"))?;
    Some(arrival.part.iter().fold("the argument passed in for this parameter".to_owned(), |words, p| {
        format!("{} of {words}", p.words(&styled_name_html))
    }))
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
                Some(f) => format!("field {} of the {v} payload of {}", styled_name_html(f), styled_name_html(&place)),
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
        for f in projection.split('.').skip(1) { temp = format!("field {} of {temp}", styled_name_html(f)); }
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
        words = format!("field {} of {words}", styled_name_html(field));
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

/// CR26: a loan passed to one call occurrence (`v.iter()`) that doesn't
/// end where that call returns: the call's result keeps it (`.map(..)`
/// and `.sum()` use it on), so that result holds the borrow, named by its
/// callee (D46.4): "the `Iter` returned by `v.iter`". By MIR location: the
/// arrow record's call occurrence and the end's.
fn loan_call_result(body: &SingleBody, loan: usize) -> Option<String> {
    let calls: BTreeSet<&Location> = body.model.arrow_records.iter()
        .filter(|r| r.loan == Some(loan) && matches!(&r.arrow, Arrow::Borrow { holder, .. } if holder.is_call()))
        .filter_map(|r| r.consumer.as_ref()).collect();
    let [mut at] = calls.into_iter().collect::<Vec<_>>()[..] else { return None };
    // (Through the desugaring's `deref` calls, a deref coercion `v.iter()`
    // on a `Vec`: hop by hop, the call occurrence each result goes into.)
    for _ in 0..4 {
        let protocol = body.model.arrow_records.iter().any(|r| r.at.as_ref() == Some(at) && r.consumer.as_ref() == Some(at) && r.protocol == Some("deref"));
        if !protocol { break; }
        let next: BTreeSet<&Location> = body.model.arrow_records.iter()
            .filter(|r| matches!(r.arrow, Arrow::Move { .. }) && r.at.as_ref() == Some(at)).filter_map(|r| r.consumer.as_ref()).collect();
        let [n] = next.into_iter().collect::<Vec<_>>()[..] else { return None };
        at = n;
    }
    let ends: Vec<_> = body.model.ends.iter().filter(|e| e.loan == loan).collect();
    if ends.is_empty() || ends.iter().any(|e| e.call_return.is_some() && e.occurrence.at == *at) { return None; }
    let ty = body.model.result_types.get(at)?;
    let written = body.model.written_calls.get(at)?;
    Some(format!("the {} returned by {}", styled_name_html(ty), styled_name_html(written.strip_suffix("()").unwrap_or(written))))
}

pub(super) fn loan_call(body: &SingleBody, loan: usize) -> Option<String> {
    let calls: BTreeSet<String> = body.model.arrow_records.iter().filter(|r| r.loan == Some(loan)).filter_map(|r| match &r.arrow {
        Arrow::Borrow { holder, .. } if holder.is_call()
            && matches!(protocol_of_endpoint(body, holder), None | Some(Protocol::Index)) => endpoint_shown(&body.model, holder),
        _ => None,
    }).collect();
    (calls.len() == 1).then(|| calls.into_iter().next()).flatten()
}

/// K7 (lfH): the stroke's permission over `rows` on `lane`, with the
/// two-phase reservation its cells there carry (`Permission::reserved`, no
/// part of the span's identity, so the span's own state may predate it):
/// one source for the stroke's style and its title, which reads the same
/// cells' loans.
#[allow(clippy::too_many_arguments)]
fn stroke_permission(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel,
    lane: &Leg, rows: std::ops::Range<usize>, state: &Permission) -> Permission {
    let column = place_column(body, place);
    let reserved: Vec<bool> = rows.filter_map(|r| {
        let cref = place.cell_after.get(&(lane.to_owned(), r))?;
        let cell = resolve_cell(table, body.function, column, *cref)?.cell.ok()?;
        Some(permission_of(Ok(cell)).reserved)
    }).collect();
    Permission { reserved: state.reserved || !reserved.is_empty() && reserved.iter().all(|r| *r), ..state.clone() }
}

fn state_of(rap: &ResourceAccessPoint, p: &Permission) -> State {
    if p.init == crate::facts::table::Init::Maybe {
        State::FullPrivilege { s: LineState::Uninit }
    } else if p.mutable {
        State::RevokedPrivilege
    } else if p.shared || p.reserved || matches!(rap, ResourceAccessPoint::StaticRef(_)) {
        // Lent shared, or a shared reference: read-only. (K7, lfH: so is a
        // place reserved for a two-phase mutable borrow, until the call
        // starts, as its title says.)
        State::PartialPrivilege { s: LineState::Full }
    } else {
        State::FullPrivilege { s: LineState::Full }
    }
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

/// What a column holds, for the sentences: a resource (a value that
/// needs drop) or a value.
fn noun(rap: &ResourceAccessPoint) -> &'static str {
    if rap.holds_value() { "value" } else { "resource" }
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
    temporary_roots: std::collections::HashMap<(rustc_hir::def_id::DefId, rustc_middle::mir::Local), Option<&'a ResourceAccessPoint>>,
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
        Self { columns, synthetic_columns, statics, slots, temporary_roots }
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
    fn unique_temp_root(&self, body: rustc_hir::def_id::DefId, local: rustc_middle::mir::Local) -> Option<&ResourceAccessPoint> {
        self.temporary_roots.get(&(body, local)).copied().flatten()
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

/// cn2 F6: what a reference stroke from `row` on `lane` refers to, at its
/// span cell's own observation (`SpanCell::key`); `None` where the span
/// has no cell in `state` or the model doesn't know the contents there.
fn span_lenders(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    lane: &Leg,
    row: usize,
    state: &Permission,
) -> Option<BTreeSet<String>> {
    if !rap.is_ref() { return None; }
    let (_, at) = span_cell(body, table, place, place_column(body, place), lane, row, state)?;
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

// A connector uses a permission without an owner title. Use the same
// loan evidence as its holder clauses, preferring the actual entry edge
// on the way into an arm (the arm itself can end the loan).
#[allow(clippy::too_many_arguments)]
fn connector_title(
    body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint, lane: &Leg, rows: std::ops::Range<usize>, state: &Permission, entering: bool,
) -> String {
    if state.shared && !state.mutable && state.init == crate::facts::table::Init::Own && !state.partial && !rap.is_ref() {
        let entry = entering.then(|| arm_entry_cell(body, table, place, lane)).flatten();
        let ended = entry.map_or_else(|| {
            let StrokeCells { cells, dead, live, .. } = stroke_cells(body, table, place, lane, rows, state, entering);
            cells.iter().any(|(_, c)| c.lend_ended && c.lent.iter().any(|l|
                !dead.contains(&l.loan) && live.as_ref().is_none_or(|ids| ids.contains(&l.loan))))
        }, |cell| cell.lend_ended);
        if ended {
            return crate::svg_generator::hover_messages::state_maybe_shared(
                rap.name(), None, rap.holds_value(), !rap.may_have_interior_mut(), true);
        }
    }
    fallback_permission_title(rap, state)
}

/// Fallback stroke sentence from `Permission` alone (no `had_value` cause guess).
fn fallback_permission_title(rap: &ResourceAccessPoint, p: &Permission) -> String {
    use crate::svg_generator::hover_messages as hm;
    let name = rap.name();
    let n = styled_name_html(name);
    if p.init == crate::facts::table::Init::Moved {
        return hm::state_value_moved(name, rap.is_mut());
    }
    if p.init == crate::facts::table::Init::Unassigned {
        return hm::state_uninitialized(name);
    }
    if p.init == crate::facts::table::Init::Maybe {
        return hm::state_maybe(name, None);
    }
    if p.partial || p.init == crate::facts::table::Init::Partly {
        return format!("Part of {n} was moved out, so {n} can't be used as a whole");
    }
    if p.mutable {
        let held = if rap.is_ref() { format!("{n} holds a reference") }
            else if rap.holds_value() { hm::state_full_privilege_value(name) }
            else { hm::state_full_privilege(name) };
        return format!("{held}. You can't use {n} as a whole during this exclusive borrow");
    }
    if p.shared {
        // (txfix29 C081: a reference's own value needs no drop: "s's value".)
        return hm::state_partial_privilege(name, rap.holds_value() || rap.is_ref());
    }
    match rap {
        ResourceAccessPoint::StaticRef(_) => hm::state_static_ref_full_privilege(name, rap.points_to_copy()),
        ResourceAccessPoint::MutRef(_) => hm::state_mut_ref_full_privilege(name, rap.points_to_copy()),
        _ if rap.is_copy_owner() => hm::state_full_privilege_copyable(name),
        _ if rap.holds_value() => hm::state_full_privilege_value(name),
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
    leg: &Leg,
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
        let is_live = leg.is_empty().then(|| body.model.sites.places[place.place_ix.0 as usize].typed.iter().find_map(|p| table.cell(body.function, p, row, row)))
            .flatten().map(|cell| live(&cell)).or_else(|| {
                let cref = place.cell_after.get(&(leg.to_owned(), from))?;
                let col = RowPlanColumn {
                    places: &body.model.sites.places[place.place_ix.0 as usize].typed,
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
    let mut boundaries = place.boundaries.iter().filter(|b| b.row == row && b.leg == *leg).peekable();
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
    leg: &Leg,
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
        .or_else(|| inherited_lenders(body, table, place, leg, rows))
}

/// A reference's stroke whose rows have no contents of their own: what
/// it refers to, as its latest contents on its lane or one it forks from
/// say, where nothing on the arm's path gives it another referent (a
/// store into it, or one through another reference) between that
/// observation and the stroke's last row. (tr3, sk1 follow-up 3: a
/// reference parameter's, the caller's value it was given.) As
/// `reference_lenders_at`, a reference no longer in use is said to refer
/// to nothing, except to the caller's value (D14).
fn inherited_lenders(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel,
    leg: &Leg, rows: std::ops::Range<usize>) -> Option<BTreeSet<String>> {
    // (On the trunk, a store on any arm before it joins back counts.)
    let on_path = |l: &Leg| leg.starts_with(l) || l.starts_with(leg);
    let mut ancestors: Vec<Leg> = (1..leg.len()).map(|i| Leg(leg.0[..i].to_vec())).collect();
    ancestors.reverse();
    if !leg.is_empty() { ancestors.insert(0, leg.clone()); }
    ancestors.push(Leg::default());
    ancestors.dedup();
    for lane in ancestors {
        let latest = place.contents.range((lane.to_owned(), 0)..=(lane.to_owned(), rows.start)).next_back();
        if let Some(((_, from), contents)) = latest {
            let targets = contents.as_ref()?;
            if targets.is_empty() { return None; }
            let from_pos = place.cell_after.get(&(lane.to_owned(), *from)).and_then(|&c| body.model.cell_ref_pos(c));
            let end_pos = place.cell_after.get(&(leg.to_owned(), rows.end)).and_then(|&c| body.model.cell_ref_pos(c))
                .or_else(|| place.cell_before.get(&(leg.to_owned(), rows.end)).copied().map(crate::facts::exec::ExecPos::from));
            if place.boundaries.iter().any(|b| b.structure != "fn_entry" && on_path(&b.leg)
                && match (from_pos, body.model.boundary_pos(b)) {
                    (Some(fp), Some(bp)) => b.row != *from && body.model.exec_order.strictly_acyclic_reaches(fp, bp)
                        && end_pos.map_or(b.row <= rows.end, |ep| body.model.exec_order.acyclic_reaches(bp, ep)),
                    _ => b.row > *from && b.row <= rows.end,
                }
                && b.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Repoint))) { return None; }
            if !targets.iter().all(|t| t.caller) {
                // (The stroke's own cell on its lane, else the observation's.)
                let col = place_column(body, place);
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

/// sk1: the rows of `lane` where the loans a stroke states change: who
/// keeps an owner's loans (the holders `loan_keeper` names) or which loans
/// its value keeps borrowed, in the cells after consecutive rows, or what
/// a reference holds (its known contents). A stroke is cut there, so what
/// it states is true of every row it stands for (`x` lent to `y`, then
/// kept by `z = &mut y`, with no dot of `x`'s; `h.r = &t` storing into a
/// field of `h`).
/// True when MIR value-flow (the model's reference contents) proves the
/// reference `holder_places` holds on `leg` at `row` points to something
/// other than `place` (and not to the caller's value): `*w = &t` has
/// repointed `o` away from `s`, though the borrow checker keeps `s`
/// borrowed while `o` is in use (o's single lifetime).
/// (txfix15 C067: `loans`, the lender's loans the stroke is about. When
/// given, one of them must be older than a row where the holder still
/// pointed to the place: `t = first(&y, &x)` after `t = &x` makes a new loan
/// of x, which t's single lifetime holds; the reference t held before was
/// last used earlier and its loan has ended, so the repoint is no reason.)
fn holder_points_away(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, holder_places: &[PlaceId], loans: &[usize], leg: &Leg, row: usize) -> bool {
    let Some(hp) = body.model.places.get(holder_places) else { return false };
    let Some(Some(targets)) = reference_contents_at(hp, leg, row)
        // While the arms run the trunk may show a sibling's value.
        // Do not infer a repoint from that, or from a later assignment.
        .or_else(|| (!leg.is_empty()).then(|| hp.contents.range((leg.clone(), 0)..=(leg.clone(), row))
            .next_back().map(|(_, c)| c.as_ref())).flatten())
    else { return false };
    let to_place = |t: &crate::facts::draw_model::ReferenceTarget| !t.caller && place.locals.contains(&rustc_middle::mir::Local::from_usize(t.place.local));
    // (txfix14: and it pointed to the place before, on this path: a holder
    // that keeps the place borrowed through another reference, `z = &mut y`
    // with `y = &x`, never pointed to it and isn't "repointed away".)
    let issued: Vec<usize> = loans.iter().filter_map(|&l| table.loan(body.function, l).map(|i| i.line)).collect();
    // (txfix28 C048: an enclosing leg's contents count only above the
    // first row of this arm's branch: while the arms run, the trunk may
    // show a sibling arm's value, `r = first(&v)` in an earlier arm's
    // guard, which never reaches the `None` arm when it runs.)
    let arm_start = leg.0.split_last().and_then(|(last, outer)| hp.contents.keys()
        .filter(|(l, _)| l.0.len() > outer.len() && l.0[..outer.len()] == *outer && l.0[outer.len()].0 == last.0)
        .map(|(_, r)| *r).min());
    let before = hp.contents.iter().any(|((l, r), c)| *r < row && (l == leg || (l.is_empty() || leg.0.starts_with(&l.0)) && arm_start.is_none_or(|start| *r < start))
        && (loans.is_empty() || issued.iter().any(|&line| line <= *r))
        && c.as_ref().is_some_and(|ts| ts.iter().any(to_place)));
    before && !targets.is_empty() && targets.iter().all(|t| !t.caller && !to_place(t))
}

fn loan_seams(body: &SingleBody, table: &StateTable, columns: &BodyColumns<'_>, place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint, lane: &Leg) -> Vec<usize> {
    let mut seams = Vec::new();
    if rap.is_ref() {
        let mut last: Option<BTreeSet<String>> = None;
        for (row, contents) in place.contents.range((lane.to_owned(), 0)..=(lane.to_owned(), usize::MAX)).map(|((_, r), c)| (*r, c)) {
            let Some(targets) = contents else { last = None; continue };
            let now = titles::reference_target_labels(targets);
            if last.as_ref().is_some_and(|l| *l != now) { seams.push(row); }
            last = Some(now);
        }
        // (txfix15 C044: and where what it refers to is moved out.)
        // (Rows of arms inside the lane too: a stroke on the lane spans them.)
        let rows: BTreeSet<usize> = place.cell_after.keys().filter(|(l, _)| l.0.starts_with(&lane.0)).map(|(_, r)| *r).collect();
        let mut last_gone: Option<bool> = None;
        for row in &rows {
            let gone = reference_targets_moved(body, table, place, lane, *row).is_some();
            if last_gone.is_some_and(|g| g != gone) { seams.push(*row); }
            last_gone = Some(gone);
        }
        // (K2, lfK: and where the place that keeps a loan through the
        // reference changes: a reborrow's holder is last used and a later
        // holder keeps the loan live, `Cell::reference_carriers`, the
        // holders live at each boundary. A stroke names only a holder that
        // keeps the loan on every row it spans.)
        let column = place_column(body, place);
        let mut last: Option<BTreeMap<usize, Option<PlaceId>>> = None;
        for ((_, row), cref) in place.cell_after.range((lane.to_owned(), 0)..=(lane.to_owned(), usize::MAX)) {
            let Some(cell) = resolve_cell(table, body.function, column, *cref).and_then(|o| o.cell.ok()) else { last = None; continue };
            // (Only the loans whose holder a reference's title names: an
            // exclusive loan through it, or a shared loan of the binding.)
            let named = |l: &&crate::facts::schema::Lent| {
                use crate::facts::schema::ReferenceTarget::*;
                let target = table.reference_target(body.function, cell, l.loan);
                if l.kind.is_exclusive() { !matches!(target, Some(Part | NestedReferent | VariantPayload)) }
                // (A shared reference's own binding names no holder unless
                // the binding is mutable or holds a `&mut`.)
                else { l.kind == LentKind::Shared && target == Some(Binding) && (rap.is_mutref() || rap.is_mut()) }
            };
            // (The one carrier other than the reference itself, as the
            // title's `holder` reads it: none where there are several.)
            let now: BTreeMap<usize, Option<PlaceId>> = cell.lent.iter().filter(named)
                .filter_map(|l| {
                    let mut others = cell.reference_carriers.get(&l.loan)?.iter().filter(|c| **c != cell.place);
                    Some((l.loan, others.next().filter(|_| others.next().is_none()).cloned()))
                }).collect();
            if last.as_ref().is_some_and(|l| *l != now && !l.is_empty() && !now.is_empty()) { seams.push(*row); }
            last = Some(now);
        }
        seams.sort_unstable();
        seams.dedup();
        return seams;
    }
    let column = place_column(body, place);
    let mut last: Option<(BTreeSet<String>, BTreeSet<usize>, BTreeSet<usize>, BTreeSet<String>)> = None;
    let mut last_out: Option<BTreeSet<String>> = None;
    for ((_, row), cref) in place.cell_after.range((lane.to_owned(), 0)..=(lane.to_owned(), usize::MAX)) {
        let Some(cell) = resolve_cell(table, body.function, column, *cref).and_then(|o| o.cell.ok()) else { continue };
        // (txfix14: and where a loan's holder stops pointing to the place,
        // `*w = &t` repointing `o` from `s`: the borrow goes on, said
        // otherwise, `titles::planned_segment`'s `holder_repointed_away`.)
        let away: BTreeSet<usize> = cell.lent.iter().filter(|l| !l.current_places.is_empty()
            && holder_points_away(body, table, place, &l.current_places.iter().cloned().collect::<Vec<_>>(), &[l.loan], lane, *row)).map(|l| l.loan).collect();
        let keepers: BTreeSet<String> = cell.lent.iter().filter_map(|lent| match loan_keeper(body, table, columns, lent, *row, lane, *row)? {
            Keeper::Place(h, _) | Keeper::Staged(h, _) | Keeper::Call(h) => Some(h),
            Keeper::Iterator => Some(String::new()),
            Keeper::Construct(w) => Some(w.to_owned()),
        }).collect();
        let held: BTreeSet<usize> = cell.holds.iter().copied()
            .filter(|&l| table.loan(body.function, l).is_some() && !table.static_data(body.function, l)).collect();
        // (txfix14: and where data a stored reference refers to is moved
        // out, `stored_moved_components`.)
        let gone = stored_moved_components(body, table, place, lane, *row);
        // (txfix28 C072: and where a part moved out is given a value again,
        // `t.1 = String::new()` after `drop(t.1)`: what is moved out of the
        // place shrinks, and with it the stroke's text. A part moved out
        // has a dot of its own there already.)
        let out: BTreeSet<String> = cell.parts.iter().flat_map(|p| p.moved.iter().chain(&p.maybe).cloned()).collect();
        let restored = last_out.as_ref().is_some_and(|l: &BTreeSet<String>| l.iter().any(|p| !out.contains(p)));
        let now = (keepers, held, away, gone);
        if last.as_ref().is_some_and(|l| *l != now) || restored { seams.push(*row); }
        last = Some(now);
        last_out = Some(out);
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
enum Keeper {
    Place(String, PlacePhrase),
    Staged(String, PlacePhrase),
    Call(String),
    Iterator,
    Construct(&'static str),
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

fn loan_keeper(body: &SingleBody, table: &StateTable, columns: &BodyColumns<'_>, lent: &crate::facts::schema::Lent, row: usize,
    lane: &Leg, until: usize) -> Option<Keeper> {
    let info = table.loan(body.function, lent.loan);
    let holder = lent.holder.strip_prefix("closure ").unwrap_or(&lent.holder);
    if lent.iterator.is_some()
        && (lent.holder_place.as_ref().and_then(|p| columns.column_for_place(body.function.body, p)).is_none()
            || iterator_holder_moved(body, table, lent, row, lane))
    {
        return Some(Keeper::Iterator);
    }
    let region_phrase = info.and_then(|i| i.region_holder.as_ref().and_then(|p| i.place_phrase(p)).cloned());
    let holder = info.and_then(|i| i.region_holder.as_ref().and_then(|p| i.place_wording(p))).unwrap_or(holder);
    if let Some(callee) = holder.strip_suffix("()") {
        return (!callee.is_empty() && !callee.starts_with('<')).then(|| Keeper::Call(callee.to_owned()));
    }
    let id = info.and_then(|i| i.region_holder.as_ref()).or(lent.holder_place.as_ref());
    let (name, phrase) = if let Some(ph) = body.model.payload_holders.get(holder).cloned() {
        (ph.to_plain(), ph)
    } else if let Some(name) = shown(holder) {
        let ph = region_phrase
            .or_else(|| id.and_then(|p| info.and_then(|i| i.place_phrase(p)).or_else(|| body.model.place_phrase(p))).cloned())
            .filter(|ph| ph.to_plain() == name)
            .unwrap_or_else(|| PlacePhrase::code(name.clone()));
        (name, ph)
    } else {
        return None;
    };
    let place = id.and_then(|p| body.model.place_at(p));
    let mut lanes = vec![Leg::default()];
    for i in 1..lane.len() { lanes.push(Leg(lane.0[..i].to_vec())); }
    if !lane.is_empty() { lanes.push(lane.to_owned()); }
    let on_path = |leg: &Leg| lanes.iter().any(|l| l == leg) || lane.is_empty() || leg.starts_with(lane);
    let binds = |b: &crate::facts::draw_model::ModelBoundary| b.effects.contains(&crate::facts::effects::EffectKind::Init)
        || b.binds.is_some() || b.structure == "fn_entry";
    let holds_value = |p: &crate::facts::draw_model::PlaceModel| {
        let column = RowPlanColumn {
            places: &body.model.sites.places[p.place_ix.0 as usize].typed, synthetic: None,
        };
        lanes.iter().any(|l| p.cell_after.range((l.clone(), 0)..=(l.clone(), until)).next_back()
            .and_then(|(_, cref)| resolve_cell(table, body.function, column, *cref)).and_then(|o| o.cell.ok())
            .is_some_and(|c| c.init.has_value()))
    };
    // (A `let` still being finished holds it in the value it's preparing.)
    if place.is_some_and(|p| staged_on_leg(p, lane, row)) {
        return Some(Keeper::Staged(name, phrase));
    }
    // (txfix29 C019: so does a part of a binding that has no value yet on
    // any lane and gets one on a later row, the Some payload of `kc` in
    // `let kc = Some(if c { &mut m1 } else { &mut m2 });` on the arms'
    // rows: MIR stores into kc only where the `let` finishes, so nothing
    // marks kc staged, but the binding doesn't exist yet.)
    // (A scrutinee's loan, held by the match until an arm binds it, is
    // said below, D23.)
    if !body.scrutinee_loans.contains_key(&lent.loan)
        && id.filter(|p| !p.projection.is_empty()).and_then(|p| body.model.place_at(&PlaceId::local(p.local))).is_some_and(|p| unbound_yet(p, row)) {
        return Some(Keeper::Staged(name, phrase));
    }
    // (A scrutinee's loan before its arm's binding has it, or on another
    // arm: held by the match, D23.)
    if place.is_some_and(|p| p.boundaries.iter().any(binds)
        && !p.boundaries.iter().any(|b| binds(b) && b.row <= until && on_path(&b.leg)) && !holds_value(p)) {
        // (A `let … else`'s binding, drawn where the `let` finishes (D18):
        // on the lane that carries the loan, the path where the pattern
        // matched, it holds the loan from the match on.)
        let let_else = place.is_some_and(|p| body.let_else_stores.iter().any(|s| p.locals.contains(&s.local)));
        return body.scrutinee_loans.get(&lent.loan).map(|w| Keeper::Construct(w)).or_else(|| let_else.then(|| Keeper::Place(name.clone(), phrase.clone())));
    }
    Some(Keeper::Place(name, phrase))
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

/// lv3: the arm's own entry observation for `lane` (`ArmBoundaries::
/// real_entry`): the place's cell on the real edge into the arm's own first
/// block, where the lane is an arm's that the place's entry observation
/// covers. `None` for an exit's stub (`cells::stub_fork`): it leaves by its
/// exit, `exit_departure`.
pub(super) fn arm_entry_cell<'t>(
    body: &SingleBody,
    table: &'t StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    lane: &Leg,
) -> Option<&'t crate::facts::table::Cell> {
    let arm = place.plan.lanes.get(lane)?.arm.as_ref()?;
    if place.plan.branches.get(&arm.branch).is_some_and(|b| crate::facts::draw_model::cells::stub_fork(b.why)) { return None; }
    let hir = place.arm_real.get(&(arm.branch.clone(), arm.index))?;
    let source = crate::facts::SourceArm { branch: *hir, index: arm.index };
    table.row_plan_arm_real(body.function, place_column(body, place), source)?.cell.ok()
}

/// lv3: the loans live on the way into `lane`'s arm and in its own code:
/// those of its entry observation (`arm_entry_cell`) and those the arm's
/// own bindings and guard issue (`StateTable::arm_own_loans`). Any other
/// loan a cell of the arm's first row lends was observed where only an
/// imaginary edge keeps it, a match's dispatch block.
pub(super) fn arm_live_loans(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    lane: &Leg,
) -> Option<BTreeSet<usize>> {
    let cell = arm_entry_cell(body, table, place, lane)?;
    let arm = place.plan.lanes.get(lane)?.arm.as_ref()?;
    let hir = place.arm_real.get(&(arm.branch.clone(), arm.index))?;
    let own = table.arm_own_loans(body.function, crate::facts::SourceArm { branch: *hir, index: arm.index })?;
    Some(cell.lent.iter().map(|l| l.loan).chain(own.iter().copied()).collect())
}

/// lv3: the state an exit's stub leaves in: the place's cell entering the
/// exit's own path on its departure row (`cells::PathKey::exit`), the
/// state the exit's code finds, on the stub's arm's path.
pub(super) fn exit_departure(place: &crate::facts::draw_model::PlaceModel, lane: &Leg, row: usize) -> Option<Permission> {
    let arm = place.plan.lanes.get(lane)?.arm.as_ref()?;
    let own = crate::facts::draw_model::cells::exit_of_arm_key(&arm.branch);
    let mut found = place.cells.cells.iter().filter(|((p, r), _)| *r == row && p.exit.is_some_and(|e|
        place.cells.exits.get(&e).is_some_and(|x| x.row == row) && (own == Some(e) || p.route.0.contains(&(arm.branch.clone(), arm.index)))))
        .filter_map(|(_, c)| c.before.clone());
    let first = found.next()?;
    found.all(|other| other == first).then_some(first)
}

/// lv1: the cells a stroke over `rows` on `lane` in `state` stands for
/// (`stroke_loan_lines`' choice), the row of a carried one, and the loans
/// the facts end on the way from a parent lane's cell into `lane` (dead on
/// this path: rustc no longer keeps them there).
pub(super) struct StrokeCells<'t> {
    /// A reference passed on exactly at the far boundary.
    pub(super) handoff: Option<PlaceId>,
    pub(super) cells: Vec<(usize, &'t crate::facts::table::Cell)>,
    pub(super) carried_from: Option<usize>,
    pub(super) dead: BTreeSet<usize>,
    /// lv3: the loans of the arm's own entry observation (`arm_entry_cell`)
    /// for a stroke from the lane's own fork row, where there is one: the
    /// loans live on the real edge into the arm. They decide which of the
    /// cells' loans the stroke states, and `dead` is empty.
    pub(super) live: Option<BTreeSet<usize>>,
}

pub(super) fn stroke_cells<'t>(
    body: &SingleBody,
    table: &'t StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    lane: &Leg,
    rows: std::ops::Range<usize>,
    state: &Permission,
    slant: bool,
) -> StrokeCells<'t> {
    let column = place_column(body, place);
    let arm = place.plan.lanes.get(lane).and_then(|l| l.arm.as_ref());
    let branch = arm.and_then(|a| place.plan.branches.get(&a.branch));
    let fork = branch.and_then(|b| b.fork);
    let arm_first = arm.zip(branch).and_then(|(a, b)| b.arms.iter().find(|pa| pa.index == a.index)?.rows).map(|(lo, _)| lo);
    let at_entry = fork == Some(rows.start) || arm_first.is_some_and(|lo| rows.start < lo && rows.end <= lo);
    // (A slant stands for the way into the arm only: the arm's own loans
    // are issued after it, by the arm's first mark.)
    let own = if slant {
        arm_entry_cell(body, table, place, lane).map(|c| c.lent.iter().map(|l| l.loan).collect::<BTreeSet<_>>())
    } else { arm_live_loans(body, table, place, lane) }.filter(|_| at_entry);
    let cell_at = |r: usize| {
        let cref = place.cell_after.get(&(lane.to_owned(), r))?;
        Some((r, resolve_cell(table, body.function, column, *cref)?.cell.ok()?))
    };
    // (Only cells in the stroke's own state: a stroke titled from its
    // parent's lane, an arm's entry on the path where a `let … else`'s
    // pattern doesn't match, must not take the other path's holders.)
    let in_state = |(_, c): &(usize, &crate::facts::table::Cell)| permission_of(Ok(*c)) == *state;
    let mut handoff = None;
    let end = rows.end;
    let start = rows.start;
    let mut cells: Vec<(usize, &crate::facts::table::Cell)> = rows.filter_map(cell_at).filter(in_state).collect();
    // (A stroke whose rows have no cell on its lane, an arm's rows drawn on
    // the trunk, stands for the next cell in its state: its end row's.)
    if cells.is_empty() {
        // When `end` assigns/repoints this place, prefer the cell arriving at
        // `end` rather than pulling post-assignment holds onto the preceding
        // stroke (txfix11: C002 q@L17-19).
        let assigned_at_end = end > start && place.boundaries.iter().any(|b| b.leg == *lane && b.row == end
            && (b.effects.contains(&Fx::Init) || b.effects.contains(&Fx::Repoint)));
        if assigned_at_end {
            if let Some(c) = place.cell_before.get(&(lane.to_owned(), end))
                .and_then(|pt| Some((end, table.row_plan_cell(body.function, column, *pt)?.cell.ok()?)))
                .filter(in_state)
            {
                cells.push(c);
            }
        } else {
            // A move at the far boundary changes the keeper even
            // though the lender's permission is unchanged.
            let before = place.cell_before.get(&(lane.clone(), end))
                .and_then(|pt| table.row_plan_cell(body.function, column, *pt)?.cell.ok());
            let after = cell_at(end).filter(in_state);
            let changing = |c: &crate::facts::table::Cell| {
                let (_, a) = after?;
                body.model.ends.iter().find(|e| e.row == end && e.leg == *lane && e.hold_end && !e.conditional
                    && c.lent.iter().any(|old| old.loan == e.loan
                        && e.holders.iter().any(|h| (h.proven || h.held_before) && old.current_places.iter().any(|p|
                            p.local == h.place.id().local && h.place.projection.starts_with(&p.projection)))
                        && a.lent.iter().any(|new| new.loan == old.loan
                            && new.current_places.iter().any(|p| !old.current_places.contains(p)))))
            };
            if let Some((c, change)) = before.filter(|c| in_state(&(start, c))).and_then(|c| Some((c, changing(c)?))) {
                if let crate::facts::draw_model::EndReason::ForwardedTo(to) = &change.reason {
                    if let [to] = to.as_slice() { handoff = Some(to.id()); }
                }
                cells.push((start, c));
            } else { cells.extend(after); }
        }
    }
    // (txfix7 D: an arm's stroke whose rows have no cell of its own, the
    // slant from the arm to the join below its last row, stands for the
    // state the arm leaves: its lane's latest cell at or above the stroke's
    // end, `guard_refs` after the guard's call stored `&guard_t` in it,
    // never the cell above the fork the lane began from. That cell is
    // from an earlier row: a holder it names is one only if it is still
    // used below the stroke's first row (the stroke is the state after
    // that row), never `q` after `let q = &b; vec![q]` handed the loan on
    // to the value being built, nor a loop's `n` after its last use.)
    let mut carried_from: Option<usize> = None;
    if cells.is_empty() && !lane.is_empty() {
        let found = (0..=end).rev().find_map(cell_at).filter(in_state);
        carried_from = found.map(|(r, _)| r);
        cells.extend(found);
    }
    // (txp1 class 3, OWN.C4: an arm's entry slant, whose lane's cells are
    // already the arm's (`if let Some(q) = y` moved y's payload), stands for
    // the state it leaves the fork in: the latest cell in its state on the
    // lane it forks from, at or above its first row.)
    let mut parent = lane.clone();
    // (lv3: the rules below infer what an arm's own entry observation
    // states; they apply only to an arm without one, `arm_entry_cell`: a
    // let chain's or `&&`'s arm, whose lane starts at its first test, an
    // or-pattern's, or one entered by several edges.)
    // (txfix7 A: that cell is the state where it was observed, on the
    // parent lane above the fork. A loan whose end rustc's facts put on the
    // way from there into this lane is dead on this path, and the borrow
    // checker no longer keeps it: the slant names no holder of it. Such an
    // end is one on the lanes above this one by the slant's first row
    // (inside a let chain's earlier test, `x2.is_empty() && let …`), or one
    // on this lane's edge into its first block (`"hi" => {}` after `let x =
    // b.as_str()` with x used only in another arm) or before it, in a let
    // chain's tests (x3 bound and never used). An end inside the
    // arm's own code, after its pattern's bindings or a use read the value
    // (`else { let x = ra; break; }` on the fork's row), is not one: the
    // loan is live until then.)
    // (The lane's entry: its first sample at or below the stroke's first
    // row.)
    let entry = place.boundaries.iter().filter(|b| b.leg == *lane && b.row >= start).map(|b| b.row).min().unwrap_or(start).min(end);
    // (lv1 item 5: an edge from a `SwitchInt` or `FalseEdge` terminator,
    // the one that enters the arm: never a call's return edge inside the
    // arm, `l.push('!')` in `if take_left { l.push('!'); }`, whose loan
    // rustc keeps into the arm's first block, bb1, and ends after the
    // call.)
    let block_entry = |b: &&crate::facts::draw_model::ModelBoundary| matches!(b.point,
        Some(SegmentPoint::Edge { from, to }) if to.statement_index == 0 && body.switch_terminators.contains(&from));
    // (Or in the code that runs before the arm is entered, a let chain's
    // later test after `let Some(x3) = v.first()` bound x3, `fx8`'s
    // blocks.)
    let before = |b: &&crate::facts::draw_model::ModelBoundary| lane.0.last().zip(segment_location(b.point))
        .is_some_and(|((branch, arm), at)| body.before_arm.get(&(branch.clone(), *arm)).is_some_and(|blocks| blocks.contains(&at.block)));
    let own_ends = |b: &&crate::facts::draw_model::ModelBoundary| b.leg == *lane && b.row >= start && b.row <= entry && (block_entry(b) || before(b));
    // (A loan's own end, not one holder's: `if let Some(x) = o` hands o's
    // loan on to x, which keeps it live.)
    let loan_ends = |b: &crate::facts::draw_model::ModelBoundary| b.ends.iter().map(|&i| &body.model.ends[i]).filter(|e| !e.hold_end).map(|e| e.loan).collect::<Vec<_>>();
    let mut dead: BTreeSet<usize> = BTreeSet::new();
    while cells.is_empty() && !parent.is_empty() {
        parent = parent.parent();
        let found = (0..=start).rev().find_map(|r| {
            let cref = place.cell_after.get(&(parent.clone(), r))?;
            Some((r, resolve_cell(table, body.function, column, *cref)?.cell.ok()?))
        }).filter(in_state);
        if let Some((from, _)) = found {
            dead.extend(place.boundaries.iter()
                .filter(|b| lane.starts_with(&b.leg) && if b.leg == *lane {
                    own_ends(b)
                } else if b.leg.len() > parent.len() {
                    b.row >= from && b.row <= start
                } else { from < b.row && b.row <= start })
                .flat_map(loan_ends));
        }
        cells.extend(found);
    }
    // (lv3: the arm's own entry observation, where there is one, decides
    // which loans are live on the way in: no inferred dead set.)
    if let Some(live) = own {
        return StrokeCells { cells, handoff, carried_from, dead: BTreeSet::new(), live: Some(live) };
    }
    StrokeCells { cells, handoff, carried_from, dead, live: None }
}

/// lv1: the state an arm's entry slant draws, from the loans live on the
/// path into that arm: `state` without the loans `stroke_cells` finds dead
/// on the way in. With none left, the owner's own state (no loan restricts
/// it there): `"hi" => {}` after `let x = b.as_str()` with x used only on
/// another arm, whose loan rustc ends on the edge into the `"hi"` arm.
pub(super) fn slant_permission(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    lane: &Leg,
    rows: std::ops::Range<usize>,
    state: &Permission,
) -> Permission {
    // (lv3: the arm's own entry observation, both ways: a loan rustc keeps
    // on the real edge into the arm restricts the slant, one it doesn't
    // never does.)
    let fork = place.plan.lanes.get(lane).and_then(|l| l.arm.as_ref()).and_then(|a| place.plan.branches.get(&a.branch)).and_then(|b| b.fork);
    if let Some(cell) = arm_entry_cell(body, table, place, lane).filter(|_| fork == Some(rows.start) && state.has_value()) {
        let own = crate::facts::permission::Drawn::of(Ok(cell)).permission();
        return Permission { shared: own.shared, mutable: own.mutable, reserved: own.reserved, ..state.clone() };
    }
    if !(state.shared || state.mutable) { return state.clone(); }
    let StrokeCells { cells, dead, .. } = stroke_cells(body, table, place, lane, rows, state, false);
    if dead.is_empty() || cells.is_empty() { return state.clone(); }
    let live: Vec<Permission> = cells.iter().map(|(_, c)| {
        let mut drawn = crate::facts::permission::Drawn::of(Ok(c));
        drawn.lent.retain(|(loan, _)| !dead.contains(loan));
        drawn.permission()
    }).collect();
    Permission {
        shared: live.iter().any(|p| p.shared), mutable: live.iter().any(|p| p.mutable),
        reserved: live.iter().any(|p| p.reserved), ..state.clone()
    }
}

/// lv3: the state of the stroke from an arm's fork down to its first mark:
/// `state` (its cells') less the loans neither live on the way into the arm
/// nor issued by its own code (`arm_live_loans`). `None` where the arm has
/// no entry observation.
pub(super) fn arm_stroke_permission(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    lane: &Leg,
    rows: std::ops::Range<usize>,
    state: &Permission,
) -> Option<Permission> {
    let StrokeCells { cells, live, .. } = stroke_cells(body, table, place, lane, rows, state, false);
    let live = live?;
    if !(state.shared || state.mutable) || cells.is_empty() { return Some(state.clone()); }
    let kept: Vec<Permission> = cells.iter().map(|(_, c)| {
        let mut drawn = crate::facts::permission::Drawn::of(Ok(c));
        drawn.lent.retain(|(loan, _)| live.contains(loan));
        drawn.permission()
    }).collect();
    Some(Permission {
        shared: kept.iter().any(|p| p.shared), mutable: kept.iter().any(|p| p.mutable),
        reserved: kept.iter().any(|p| p.reserved), ..state.clone()
    })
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

/// hfix1 C4: `holder` is a variable rustc's facts carry the loan into but
/// never use on or after `row` (`z` of a `z => {}` arm): it keeps nothing
/// borrowed there.
pub(super) fn nll_unused_keeper(body: &SingleBody, loan: usize, holder: &PlaceId, row: usize) -> bool {
    let nr = &body.model.nll_rows;
    nr.tracks(loan) && nr.names.contains_key(&holder.local) && !nr.used_after(row, holder.local, true)
}

/// sk1: the clauses an owner's stroke over `rows` (the rows it stands for,
/// the cells after each on `lane`) owes the loans live anywhere on it that
/// `title` doesn't state: every holder of a loan of it (OWN.C1) and every
/// place its own value keeps borrowed (OWN.C4), each named once.
#[allow(clippy::too_many_arguments)]
/// A binding whose `let` is still being finished on `row`: MIR may already
/// store into its slot (`let mut r = if c { &a } else { &b };` writes r in
/// each arm), but the binding doesn't exist until the `let` finishes; the
/// value being prepared for it holds what it will get.
fn staged_at(place: &crate::facts::draw_model::PlaceModel, row: usize) -> bool {
    place.boundaries.iter().any(|b| b.staged.is_some_and(|sb| b.row <= row && row < sb.row))
}

/// txfix29 C019: `place` has a value on no lane on `row` and gets one on a
/// later row: a binding whose `let` hasn't finished (or not started).
pub(super) fn unbound_yet(place: &crate::facts::draw_model::PlaceModel, row: usize) -> bool {
    let valued = |iv: &&crate::facts::draw_model::Interval<crate::facts::permission::Permission>| iv.state.init.has_value();
    !place.legs.values().flatten().filter(valued).any(|iv| iv.from <= row && row <= iv.to)
        && place.legs.values().flatten().filter(valued).any(|iv| iv.from > row)
}

/// `staged_at` on `leg`: also an arm's leg on the row where the `let`
/// finishes (`} else { &other };`), where the arm's value is stored in the
/// binding's slot but the binding is only made after the arms join.
fn staged_on_leg(place: &crate::facts::draw_model::PlaceModel, leg: &Leg, row: usize) -> bool {
    // (An arm of the same branch as a staged store: the branch's arms are
    // the initializer's, `} else { &other };` stores into r's slot on the
    // `let`'s last row, and only the join after them makes r.)
    let same_branch = |b: &Leg| b.0.split_last().is_some_and(|(last, outer)|
        leg.0.len() > outer.len() && leg.0[..outer.len()] == *outer && leg.0[outer.len()].0 == last.0);
    staged_at(place, row) || place.boundaries.iter().any(|b| b.staged.is_some_and(|sb|
        sb.init == crate::facts::draw_model::LetInit::Branch && b.row <= row && row == sb.row && same_branch(&b.leg)))
}

fn stroke_loan_lines(
    body: &SingleBody,
    table: &StateTable,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    lane: &Leg,
    rows: std::ops::Range<usize>,
    state: &Permission,
    title: &str,
    slant: bool,
) -> Vec<String> {
    use crate::svg_generator::hover_messages as hm;
    if rap.is_ref() { return Vec::new(); }
    let column = place_column(body, place);
    let (end, start) = (rows.end, rows.start);
    let StrokeCells { cells, handoff, carried_from, dead, live } = stroke_cells(body, table, place, lane, rows, state, slant);
    let gone = |loan: usize| dead.contains(&loan) || live.as_ref().is_some_and(|l| !l.contains(&loan));
    // (Used: a read, a move or copy of it, a borrow through it, or the
    // end of this loan where it is held, `*cursor = …` at the loan's end.)
    let used_from_start = |holder: Option<&PlaceId>, loan: usize| holder.and_then(|h| body.model.place_at(h)).is_some_and(|p| p.boundaries.iter()
        .any(|o| o.row > start && (!o.last_uses.is_empty() || o.loans.contains(&loan)
            || o.effects.iter().any(|e| matches!(e, Fx::Move | Fx::Copy | Fx::Borrow | Fx::HoldEnd | Fx::BorrowEnd)))));
    let me = rap.name();
    let mut lines = Vec::new();
    if let Some(to) = handoff.as_ref().and_then(|p| table.column_name(body.function, p)) {
        lines.push(format!("At L{}, {} takes over the borrow of {}", crate::row_space::shown_line(end), styled_name_html(to), styled_name_html(me)));
    }
    // (Each holder once, by its place: a field `h.r` and its struct `h`
    // are one holder, as the title's own naming of either is.)
    let (mut holders, mut calls, mut seen, mut named, mut some_paths) = (Vec::new(), Vec::new(), Vec::<String>::new(), false, false);
    let mut constructs: Vec<String> = Vec::new();
    let mut drops: Vec<crate::facts::schema::DropLoanHolder> = Vec::new();
    for (row, cell) in &cells {
        some_paths |= cell.may_lend && cell.lent.iter().any(|l| !gone(l.loan));
        for lent in cell.lent.iter().filter(|l| !gone(l.loan)) {
            if carried_from == Some(*row) && !used_from_start(lent.holder_place.as_ref(), lent.loan) { continue; }
            let lent = one_row_join_keeper(body, table, column, lent, *row);
            let (list, place, shown) = match loan_keeper(body, table, columns, lent, *row, lane, end) {
                // (lv1 item 2: never a holder that never reads the loan,
                // `x2` in `if let Some(x2) = &o2 {}`: rustc's region for
                // the loan stops where x2 gets it, so the loan doesn't
                // last while x2 is in use, nor while it is alive. A
                // scrutinee's loan is the construct's until then, D23:
                // "o stays borrowed while the match uses it"; a `let …
                // else`'s, none.)
                Some(Keeper::Place(..)) if lent.holder_place.as_ref().is_some_and(|h| holder_never_uses(body, lent.loan, h)) => {
                    match unused_holder_construct(body, lent, start) {
                        Some(w) => (&mut constructs, String::new(), w.to_owned()),
                        None => continue,
                    }
                }
                // (hfix1 C4: a holder rustc doesn't count as used after
                // the stroke's first row keeps nothing borrowed there:
                // `pair` once `let Some((x, y)) = pair` copied its
                // references out. The variables rustc's facts carry the
                // loan into that are used after it keep it; with none,
                // no holder is named. A slant into an arm starts within
                // its fork's row, so uses later on that row count.)
                Some(Keeper::Place(..)) if nll_stale_keeper(body, table, lent, place, start, slant).is_some() => {
                    let mut keepers = nll_stale_keeper(body, table, lent, place, start, slant).unwrap_or_default().into_iter();
                    let Some(first) = keepers.next() else { continue };
                    for other in keepers {
                        let s = styled_name_html(&other);
                        if !seen.contains(&other) && !holders.contains(&s) { seen.push(other); holders.push(s); }
                    }
                    let s = styled_name_html(&first);
                    (&mut holders, first, s)
                }
                Some(Keeper::Place(h, ph)) => {
                    let s = ph.to_html();
                    // The item can keep the reborrow live after the hidden
                    // iterator's last use (a loop that always breaks). Name
                    // its proven origin without claiming the iterator is
                    // still in use on that stroke.
                    // (The keeper by its compiler place, as `loan_keeper`
                    // finds it: the loan's region holder, else the holder.)
                    let keeper = table.loan(body.function, lent.loan).and_then(|i| i.region_holder.as_ref())
                        .or(lent.holder_place.as_ref()).and_then(|p| body.model.place_at(p));
                    if !title.contains("iterator") && keeper.is_some_and(|p|
                        p.locals.iter().any(|local| body.iterator_items.get(local)
                            .is_some_and(|loans| loans.contains(&lent.loan)))) {
                        let opaque = keeper.is_some_and(|p|
                            p.locals.iter().any(|local| body.opaque_iterator_items.get(local)
                                .is_some_and(|loans| loans.contains(&lent.loan))));
                        let origin = if opaque {
                            if cell.may_lend {
                                format!("On paths where this borrow was taken, {s}'s lifetime is tied to it through the `for` loop's iterator")
                            } else {
                                format!("{s}'s lifetime is tied to this borrow through the `for` loop's iterator")
                            }
                        } else if cell.may_lend {
                            format!("On paths where this borrow was taken, {s} received it through the `for` loop's iterator")
                        } else {
                            format!("{s} received this borrow through the `for` loop's iterator")
                        };
                        if !lines.contains(&origin) { lines.push(origin); }
                    }
                    (&mut holders, h, s)
                }
                Some(Keeper::Staged(h, ph)) => {
                    let copied = lent.holder_place.as_ref().filter(|p| p.projection.is_empty()).and_then(|p| {
                        let loan = table.loan(body.function, lent.loan)?;
                        let issue = loan.issue?;
                        let target = body.model.place_at(p)?;
                        let mut sources = target.boundaries.iter().filter(|b| b.leg == *lane && b.staged.is_some() && b.row <= *row)
                            .filter_map(|b| b.at).filter_map(|at| {
                                let src = body.flow.shared_copy(at, p.local)?;
                                (body.flow.references.proves_read(src, issue, Some(at)) && loan.direct_holders.contains(src))
                                    .then(|| body.model.place_wording(src)).flatten()
                            });
                        let source = sources.next()?;
                        sources.next().is_none().then_some(source)
                    });
                    let s = match copied {
                        Some(src) => format!("the copy of {} this arm supplies to {}", styled_name_html(src), ph.to_html()),
                        None => format!("the value being prepared for {}", ph.to_html()),
                    };
                    (&mut holders, h, s)
                }
                // (CR26: a call whose result keeps the loan once it has
                // returned: that result holds it while it is in use.)
                Some(Keeper::Call(_)) if loan_call_result(body, lent.loan).is_some_and(|r| title.contains(r.strip_prefix("the ").unwrap_or(&r))) => { named = true; continue }
                Some(Keeper::Call(c)) => match loan_call_result(body, lent.loan) {
                    Some(result) => (&mut holders, String::new(), result),
                    // (D19/D52: a desugared call by its construct, "while
                    // the indexing `slots[0]` uses it", never "until index
                    // returns".)
                    None => match protocol_construct(body, lent.loan) {
                        Some(w) => (&mut constructs, String::new(), with_code_spans(&w)),
                        None => { let s = styled_name_html(&c); (&mut calls, c, s) }
                    },
                },
                Some(Keeper::Iterator) if title.contains("iterator") => { named = true; continue }
                Some(Keeper::Iterator) => (&mut holders, String::new(), "the `for` loop's iterator".to_owned()),
                Some(Keeper::Construct(w)) => (&mut constructs, String::new(), w.to_owned()),
                None => continue,
            };
            if hm::same_or_part(&place, me) { continue }
            // (rtfix1 F16: a holder the loan isn't in where the row leaves,
            // `target` after `if let Some(found) = target` moved its
            // reference to `found`: the borrow checker keeps the loan for
            // the holders whose origins still contain it, `current`.)
            // (D2 still names a holder used later, whose single lifetime
            // keeps the loan though its value moved on, `rb` in
            // `borrow_end_nll`: only one never used again is left out.)
            let used = |p: &crate::facts::draw_model::PlaceModel| p.boundaries.iter()
                .any(|o| o.row >= end && (!o.last_uses.is_empty() || o.effects.iter().any(|e| matches!(e, Fx::Move | Fx::Copy | Fx::Borrow | Fx::HoldEnd))));
            let used_later = |holder: &PlaceId| body.model.place_at(holder).is_some_and(|p| used(p))
                || table.fields_of(body.function, holder).iter().filter_map(|f| body.model.place_at(f)).any(used);
            if !place.is_empty() && !lent.current.is_empty() && !lent.current.iter().any(|c| hm::same_or_part(c, &place))
                && lent.holder_place.as_ref().is_some_and(|h| body.model.place_at(h).is_some() && !used_later(h)) { continue }
            // (K2, lfH, D23: a holder whose loan ends when its value is
            // dropped, a `Drop` type's old value, `h = …` after `H(&b)`,
            // keeps it until that drop, not while the place is in use: its
            // new value holds no loan of this (1916). As the whole stroke's
            // title says it, `titles::append_drop_holder`.)
            if let Some(dh) = lent.drop_holder.as_ref().filter(|dh| hm::same_or_part(&dh.name, &place)) {
                if !drops.iter().any(|d: &crate::facts::schema::DropLoanHolder| d.name == dh.name) { drops.push(dh.clone()); }
                continue;
            }
            if !place.is_empty() && hm::names_place(title, &place) { named = true; continue }
            if seen.iter().any(|p| hm::same_or_part(p, &place)) || list.contains(&shown) { continue }
            seen.push(place);
            list.push(shown);
        }
    }
    if !holders.is_empty() || !calls.is_empty() || !constructs.is_empty() {
        lines.push(hm::state_stays_borrowed_while(rap.name(), &holders, &calls, &constructs, named, some_paths));
    }
    for dh in &drops {
        let mut with = title.to_owned();
        super::titles::append_drop_holder(&mut with, me, dh);
        if let Some(clause) = with.strip_prefix(title).and_then(|c| c.strip_prefix(". ")).filter(|c| !c.is_empty()) { lines.push(clause.to_owned()); }
    }
    let (mut lenders, mut named) = (Vec::new(), false);
    let no_ref_here = title.contains("It holds no reference here");
    for (row, cell) in &cells {
        if matches!(cell.occupancy, crate::facts::semantics::Occupancy::Empty) { continue; }
        // (rtfix1 F16: not a loan the borrow checker now keeps for other
        // holders only, where the lender's own cell names them, `found`
        // after `if let Some(found) = target` moved target's reference.)
        // (A use of one of its fields, `o2.n` after `o2.inner` moved out, is
        // a use of the value whose single lifetime keeps the loan, D2.)
        let used_later = std::iter::once(place).chain(column.places.iter()
            .flat_map(|p| table.fields_of(body.function, p)).filter_map(|f| body.model.place_at(&f)))
            .any(|p| p.boundaries.iter().any(|o| o.row >= end && (!o.last_uses.is_empty()
                || o.effects.iter().any(|e| matches!(e, Fx::Move | Fx::Copy | Fx::Borrow | Fx::HoldEnd)))));
        let held_elsewhere = |info: &&crate::facts::LoanInfo| !used_later && info.columns.iter()
            .filter_map(|c| table.cell(body.function, c, *row, *row))
            .any(|c| c.lent.iter().any(|l| l.loan == info.loan && !l.current.is_empty() && !l.current.iter().any(|h| hm::same_or_part(h, me))));
        let infos: Vec<_> = cell.holds.iter().filter(|&&l| !dead.contains(&l)).filter_map(|&l| table.loan(body.function, l)).filter(|i| !held_elsewhere(i)).collect();
        // (A reborrow's chain is said through its own lender, as
        // `staged_holds` says it.)
        let through: BTreeSet<usize> = infos.iter().flat_map(|i| i.made_through.iter().copied()).collect();
        // (D34: nor static data reborrowed through a constant's reference.)
        for info in infos.into_iter().filter(|i| !through.contains(&i.loan) && !table.static_data(body.function, i.loan)) {
            let shown = match info.source {
                LoanSource::Caller => Some("the caller's value".to_owned()),
                // (A reborrow's lender `*r`, all of what r points to: that,
                // not r.)
                LoanSource::Borrow | LoanSource::Untracked if info.lender.strip_prefix('*').is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_alphanumeric() || c == '_')) =>
                    Some(crate::facts::place_wording::data_behind(&styled_name_html(info.lender.trim_start_matches('*')))),
                _ => titles::display_loan_sources(table, body.function, rap.name(), &BTreeSet::from([info.loan]), columns)
                    .into_iter().next().flatten()
                    .or_else(|| (info.source == LoanSource::Temporary).then(|| argument_lender_words(body, info).or_else(|| temporary_lender_words(&info.lender)).unwrap_or_else(|| "a temporary".to_owned()))),
            };
            let Some(shown) = shown else { continue };
            let lender = info.lender.trim_start_matches('*');
            let place_lender = matches!(info.source, LoanSource::Borrow | LoanSource::Untracked);
            if place_lender && hm::same_or_part(lender, me) { continue }
            if title.contains(&shown) || place_lender && hm::names_place(title, lender) { named = true }
            else if !lenders.contains(&shown) { lenders.push(shown) }
        }
    }
    if !lenders.is_empty() {
        lines.push(if no_ref_here {
            hm::state_lifetime_tracks_lenders(rap.name(), &lenders, named)
        } else {
            hm::state_value_keeps_borrowed(rap.name(), &lenders, named)
        });
    }
    lines
}

/// sk1: `title` with `stroke_loan_lines`' clauses, as separate sentences (D20).
#[allow(clippy::too_many_arguments)]
// The named loan explains who has the shared access. Keep the
// checker restriction, omitting the preceding "one or more variables".
fn stroke_with_details(rap:&ResourceAccessPoint,title:String,lines:Vec<String>)->String{
    if lines.is_empty(){return title;}
    let mut title=title.trim_end_matches('.').to_owned();
    if rap.conditional_payload() && lines.len()==1 && lines[0].ends_with(" is in use") {
        use crate::svg_generator::hover_messages as hm;
        let old=hm::state_partial_privilege(rap.name(),true);
        let n=styled_name_html(rap.name());
        if let Some(prefix)=title.strip_suffix(&old) {
            if let Some(rest)=lines[0].strip_prefix(&format!("{n} stays borrowed while ")) {
                let holds=hm::state_full_privilege_value(rap.name());
                if prefix.trim_end().trim_end_matches('.')==holds {
                    return format!("{holds}, shared and read-only while {rest}");
                }
                return format!("{prefix}{n}'s value stays shared and read-only while {rest}");
            }
        }
    }
    for line in lines {title=crate::svg_generator::svg_frontend::statement::then_sentence(&format!("{title}."), &line);}
    title
}

fn with_stroke_loans(
    body: &SingleBody,
    table: &StateTable,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    lane: &Leg,
    rows: std::ops::Range<usize>,
    state: &Permission,
    title: String,
) -> String {
    let lines = stroke_loan_lines(body, table, columns, place, rap, lane, rows, state, &title, false);
    stroke_with_details(rap,title,lines)
}

/// lv3: `with_stroke_loans` for an arm's entry slant: only the loans of the
/// arm's entry observation, never one its own first mark issues.
fn with_slant_loans(
    body: &SingleBody,
    table: &StateTable,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    lane: &Leg,
    rows: std::ops::Range<usize>,
    state: &Permission,
    title: String,
) -> String {
    let lines = stroke_loan_lines(body, table, columns, place, rap, lane, rows, state, &title, true);
    stroke_with_details(rap,title,lines)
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

/// K2 (lfG1, D23): the place that keeps a reference stored into a field
/// reached through another reference, `rh.r = &t` with `rh = &mut hold`:
/// `hold.r`, by the model's reference contents of `rh` on `row` (one target,
/// a whole place, not a caller's value or a constant). None for any other
/// holder.
fn field_keeper(body: &SingleBody, holder: &str, places: &[PlaceId], row: usize) -> Option<String> {
    let holder = holder.strip_prefix("(*").and_then(|h| h.split_once(')')).map_or_else(|| holder.to_owned(), |(root, rest)| format!("{root}{rest}"));
    let (_, rest) = holder.split_once('.')?;
    let (_, targets) = deref_store_targets(body, places, row)?;
    let [target] = targets.as_slice() else { return None };
    if target.caller || target.constant || target.element || target.within { return None; }
    Some(format!("{}.{rest}", target.place.name))
}

/// tr2: how a lend names the reference `deref_store_targets` finds: "the
/// reference stored in z through q", "… in an element of refs through el".
fn deref_store_words(body: &SingleBody, holders: &[PlaceId], row: usize, indirect: bool) -> Option<String> {
    // A field reached through a reference is named by field_keeper. This
    // sentence describes replacing the whole referent, e.g. `*el = &t`.
    if !holders.iter().all(|p| p.projection.last() == Some(&crate::facts::EndProjection::Deref)) { return None; }
    let (base, targets) = deref_store_targets(body, holders, row)?;
    let owned: Vec<crate::facts::draw_model::ReferenceTarget> = targets.into_iter().cloned().collect();
    let labels = titles::reference_target_labels(&owned);
    let label = labels.into_iter().collect::<Vec<_>>().join(" or ");
    if indirect {
        return Some(format!("the reference written through {} using the pointer in {label}", styled_name_html(&base)));
    }
    Some(format!("the reference stored in {label} through {}", styled_name_html(&base)))
}

/// txfix14: whether the data a stored reference refers to has been moved
/// out of its place on every path to `row`, by the state table (`drop(z)`
/// after `p = Pair { y: z.as_str(), .. }`): the loan the reference holds
/// was live across that move, so any later use of it is E0505. A move on
/// only some paths says nothing: the loan and the move can be on different
/// paths, and rustc accepts the later use. A caller's value or a constant
/// is never moved here.
fn stored_target_moved(body: &SingleBody, table: &StateTable, target: &crate::facts::draw_model::ReferenceTarget, row: usize) -> bool {
    if target.caller || target.constant { return false; }
    let id = PlaceId { local: rustc_middle::mir::Local::from_usize(target.place.local), projection: target.place.projection.clone() };
    table.cell(body.function, &id, row, 0).is_some_and(|c| matches!(c.init, crate::facts::table::Init::Moved))
}

/// txfix15 C044: for a reference column, the targets its reference refers
/// to at `row` (its latest contents on `leg` or an enclosing leg), when
/// every one has been moved out on every path to `row` (`stored_target_moved`):
/// `s5 = s` after `let mut r = &s;`. Reading r after that move is E0505, so
/// r "can read the borrowed resource" no longer.
fn reference_targets_moved(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, leg: &Leg, row: usize) -> Option<Vec<String>> {
    let (_, targets) = place.contents.iter()
        .filter(|((l, r), _)| *r <= row && (l == leg || leg.0.starts_with(&l.0)))
        .max_by_key(|((l, r), _)| (*r, l.0.len()))?;
    let targets = targets.as_ref()?;
    // (Each target's own cells after `row`: a move inside a branch arm
    // shows there, not in the row's merged cell.)
    let moved = |t: &crate::facts::draw_model::ReferenceTarget| {
        if t.caller || t.constant { return false; }
        let id = PlaceId { local: rustc_middle::mir::Local::from_usize(t.place.local), projection: t.place.projection.clone() };
        let Some(tp) = body.model.places.get(std::slice::from_ref(&id)) else { return stored_target_moved(body, table, t, row) };
        let col = place_column(body, tp);
        // (The latest row at or before `row` with a cell on this leg, an
        // enclosing one or an arm inside it (a trunk stroke spans arms that
        // run between its ends); every cell there must say moved.)
        let related = |l: &Leg| leg.0.starts_with(&l.0) || l.0.starts_with(&leg.0)
            && !l.0[leg.0.len()..].iter().any(|(id, arm)| tp.plan.branches.get(id)
                .and_then(|b| b.arms.iter().find(|a| a.index == *arm)).is_some_and(|a| !a.leaves.is_empty()));
        let Some(at) = tp.cell_after.keys().filter(|(l, r)| *r <= row && related(l)).map(|(_, r)| *r).max() else { return false };
        let cells: Vec<_> = tp.cell_after.iter().filter(|((l, r), _)| *r == at && related(l))
            .map(|(_, cref)| resolve_cell(table, body.function, col, *cref).and_then(|o| o.cell.ok()).map(|c| c.init)).collect();
        !cells.is_empty() && cells.iter().all(|c| matches!(c, Some(crate::facts::table::Init::Moved)))
    };
    (!targets.is_empty() && targets.iter().all(moved))
        .then(|| targets.iter().map(|t| styled_name_html(&t.place.name)).collect::<BTreeSet<_>>().into_iter().collect())
}

/// txfix14: the components of `place` whose stored reference refers to data
/// moved out on every path to `row` (`stored_target_moved`).
fn stored_moved_components(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, leg: &Leg, row: usize) -> BTreeSet<String> {
    let carried = place.carried.get(leg).and_then(|c| c.iter().find(|c| c.row == row)).map(|c| c.from);
    place.carried_contents.get(&(leg.to_owned(), row))
        .or_else(|| carried.and_then(|from| place.carried_contents.get(&(leg.to_owned(), from))))
        .into_iter().flatten()
        .filter(|c| c.targets.iter().any(|t| stored_target_moved(body, table, t, row)))
        .map(|c| c.component.name.clone()).collect()
}

/// r57k2 B5a: what a stored reference `component` refers to after each row
/// strictly inside a stroke (`row` < r < `through`) on `leg` or a leg
/// enclosing it, by the value-flow contents any place model records there
/// for that component (a parent's `carried_contents`, the component's own
/// column's `contents`): a store inside the stroke's rows (`o.inner.r =
/// &b`, `rh.r = &t` through a reference to the holder) that splits no
/// stroke of this column. Arms inside the stroke are `in_arms`'.
fn stored_targets_within(body: &SingleBody, component: &crate::facts::schema::EndPlace, leg: &Leg, row: usize, through: usize) -> BTreeMap<usize, BTreeSet<String>> {
    let on_leg = |l: &Leg| l == leg || leg.0.starts_with(&l.0);
    // (Not a row inside a branch that opens within the stroke, `if c {
    // o.inner.r = &t; }` on a column that doesn't fork: that store runs on
    // one path only, `in_arms`' union.)
    let in_branch = |r: usize| body.branches.values().any(|(fork, join)|
        fork.is_some_and(|f| f >= row && f <= r && join.is_none_or(|j| r <= j)));
    let mut out: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for p in body.model.places.values().chain(body.model.places_by_local.values()) {
        for ((l, r), stored) in &p.carried_contents {
            if *r <= row || *r >= through || !on_leg(l) || in_branch(*r) { continue; }
            for c in stored.iter().filter(|c| c.component.local == component.local && c.component.projection == component.projection && !c.optional) {
                out.entry(*r).or_default().extend(titles::reference_target_labels(&c.targets));
            }
        }
        let own = body.model.sites.places.get(p.place_ix.0 as usize).is_some_and(|d| d.typed.iter()
            .any(|t| t.local.index() == component.local && t.projection == component.projection));
        if own {
            for ((l, r), targets) in &p.contents {
                if *r <= row || *r >= through || !on_leg(l) || in_branch(*r) { continue; }
                if let Some(targets) = targets { out.entry(*r).or_default().extend(titles::reference_target_labels(targets)); }
            }
        }
    }
    out.retain(|_, t| !t.is_empty());
    out
}

// A span may cross an indirect write. Use the compiler points of
// its observations, including the sites of a whole bracket.
fn exposed_span(body: &SingleBody, local: rustc_middle::mir::Local, sites: &crate::facts::draw_model::SpanSites) -> bool {
    if body.flow.references.exact_writes.contains(&local) {return false}
    let Some(aliases) = body.flow.references.exposure.at.get(&local) else { return false };
    sites.from.iter().chain(&sites.through).chain(&sites.to).any(|&id|
        body.model.sites.resolved_point(id).is_none_or(|pt|
            aliases.iter().any(|&at| body.model.exec_order.can_reach(at, pt))))
}

fn exposed_rows(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, leg: &Leg, rows: std::ops::Range<usize>) -> bool {
    let typed = &body.model.sites.places[place.place_ix.0 as usize].typed;
    typed.iter().any(|p| {
        if body.flow.references.exact_writes.contains(&p.local) {return false}
        let Some(aliases) = body.flow.references.exposure.at.get(&p.local) else {return false};
        let Some(lane) = place.plan.lanes.get(leg) else {return true};
        lane.spans.iter().filter(|s| s.from < rows.end && s.to > rows.start).any(|span|
            rows.clone().filter_map(|row| span.cell_at(row)).any(|cell|
                body.model.sites.resolved_point(cell.site).is_none_or(|pt|
                    aliases.iter().any(|&at| body.model.exec_order.can_reach(at, pt)))))
    })
}

fn uncertain_lender(rap: &ResourceAccessPoint, lenders: &BTreeSet<String>) -> String {
    format!("{} may hold a {} reference to {} or to another target after an indirect write",
        styled_name_html(rap.name()), if rap.is_mutref() { "mutable" } else { "shared" },
        lenders.iter().cloned().collect::<Vec<_>>().join(" or "))
}

fn stored_reference_title(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, leg: &Leg, row: usize, through: usize) -> Option<String> {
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
        // (txfix15 C039: a stroke that spans a branch, on a column that
        // doesn't fork there (`o` while `if c { o.inner.r = &t; }` runs):
        // what an arm inside its rows stores in a component is what the
        // component can refer to here too, as at the join.)
        let in_arms = |component: &crate::facts::draw_model::StoredReference| -> Vec<crate::facts::draw_model::ReferenceTarget> {
            place.carried_contents.iter()
                .filter(|((l, r), _)| l != leg && l.0.starts_with(&leg.0) && *r > row && *r < through)
                .flat_map(|(_, v)| v.iter().filter(|c| c.component.local == component.component.local
                    && c.component.projection == component.component.projection))
                .flat_map(|c| c.targets.iter().cloned()).collect()
        };
        clauses.extend(stored.iter().map(|component| {
            let mut targets = titles::reference_target_labels(&component.targets);
            targets.extend(titles::reference_target_labels(&in_arms(component)));
            if component.optional && place.locals.iter().any(|id|
                body.flow.references.exposure.at.contains_key(id)
                || table.loans(body.function).any(|(_,i)| i.kind.is_exclusive() && i.lender_place.as_ref().is_some_and(|p| p.local==*id))) {
                return format!("A write through a mutable reference can change whether {} points to {}", component.component.to_html(),targets.into_iter().collect::<Vec<_>>().join(" or "));
            }
            if exposed_rows(body, place, leg, row..through) {
                return format!("An indirect write may have changed the source of {}", component.component.to_html());
            }
            // (txfix14: data moved out since the reference was stored,
            // `drop(z)`: the reference no longer refers to it; using it
            // would be an error, E0505.)
            let moved: Vec<&crate::facts::draw_model::ReferenceTarget> = component.targets.iter()
                .filter(|t| stored_target_moved(body, table, t, row)).collect();
            if !moved.is_empty() {
                let names: Vec<String> = moved.iter().map(|t| styled_name_html(&t.place.name)).collect::<BTreeSet<_>>().into_iter().collect();
                let several = names.len() > 1;
                return format!("{}reference stored in {} {} {}, but {} {} been moved out since, so this reference can't be used",
                    if component.optional { "When present, the " } else { "The " }, component.component.to_html(),
                    if targets.len() == 1 { "referred to" } else { "could refer to" },
                    targets.into_iter().collect::<Vec<_>>().join(" or "),
                    crate::svg_generator::hover_messages::place_list(&names.into_iter().map(Some).collect::<Vec<_>>(), "and"),
                    if several { "have" } else { "has" });
            }
            // (r57k2 B5a: a store inside the stroke's rows gives the
            // component other targets: what it refers to from that row
            // on, in order.)
            let mut later: Vec<(usize, BTreeSet<String>)> = Vec::new();
            if !component.optional {
                let mut last = titles::reference_target_labels(&component.targets);
                for (r, t) in stored_targets_within(body, &component.component, leg, row, through) {
                    if t != last { later.push((r, t.clone())); last = t; }
                }
            }
            if !component.optional && later.is_empty() && component.targets.iter().any(|t| t.within
                && table.loans(body.function).any(|(_,loan)|loan.kind.is_exclusive() && loan.lender_local.is_some_and(|l|l.index()==t.place.local))) {
                return format!("The reference in {} came from {}",component.component.to_html(), targets.into_iter().collect::<Vec<_>>().join(" or "));
            }
            let refers = |t: &BTreeSet<String>| format!("{} {}", if t.len() == 1 { "refers to" } else { "can refer to" },
                t.iter().cloned().collect::<Vec<_>>().join(" or "));
            let then: String = later.iter().map(|(r, t)| format!("; from L{} it {}", crate::row_space::shown_line(*r), refers(t))).collect();
            format!("{}reference stored in {} {}{then}", if component.optional { "When present, the " } else { "The " }, component.component.to_html(),
                refers(&targets))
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
/// geo11 item 5 (C070): whether every reference the place stores at `row`
/// on `leg` is in an optional component (a `Some` payload): a value whose
/// variant the facts don't give, `break choice` after `let choice = if flag
/// { Some(child) } else { None }`, holds those references only when present.
/// (Not a value built here, `Some(&s)`: its variant is the one written; the
/// caller doesn't ask then.)
pub(super) fn stored_only_when_present(place: &crate::facts::draw_model::PlaceModel, leg: &Leg, row: usize) -> bool {
    let carried = place.carried.get(leg).and_then(|c| c.iter().find(|c| c.row == row)).map(|c| c.from);
    place.carried_contents.get(&(leg.to_owned(), row))
        .or_else(|| carried.and_then(|from| place.carried_contents.get(&(leg.to_owned(), from))))
        .is_some_and(|stored| !stored.is_empty() && stored.iter().all(|c| c.optional))
}

/// What a staged value holds, from its cell's loans ("holds references to
/// the data behind r"). `when_present` (`stored_only_when_present`): the
/// value isn't one built here and can be `None`, so it may hold them (geo11,
/// C070). A stroke over an arm's own value doesn't hedge.
fn staged_holds(table: &StateTable, function: FunctionStart, rap: &ResourceAccessPoint, cell: Option<&crate::facts::table::Cell>, when_present: bool) -> Option<String> {
    let cell = cell.filter(|c| !rap.is_ref() && !c.holds.is_empty())?;
    let infos: Vec<_> = cell.holds.iter().filter_map(|&l| table.loan(function, l)).collect();
    let through: BTreeSet<usize> = infos.iter().flat_map(|i| i.made_through.iter().copied()).collect();
    let mut names: Vec<String> = Vec::new();
    for info in infos.iter().filter(|i| !through.contains(&i.loan)) {
        let name = match info.source {
            LoanSource::Caller => "the caller's value".to_owned(),
            LoanSource::Static => "static data".to_owned(),
            LoanSource::Temporary => "a temporary".to_owned(),
            // (A reborrow's lender `*r`: what r points to, not r.)
            _ => {
                let root = styled_name_html(info.lender.trim_start_matches('*').split(['.', '[']).next().unwrap_or(&info.lender));
                if info.lender.starts_with('*') { crate::facts::place_wording::data_behind(&root) } else { root }
            }
        };
        if !names.contains(&name) { names.push(name); }
    }
    // (A value that needs drop owns a resource besides, INIT.R1.)
    let owns = table.column_value_type(function, &cell.place).is_some_and(|t| t.resource);
    let holds = if when_present { "may hold references to" } else { "holds references to" };
    (!names.is_empty()).then(|| format!("{}{holds} {}", if owns { "owns a resource and " } else { "" }, names.join(" and ")))
}

/// Whether a partly moved stroke at `row` on `leg` (in `state`) holds no
/// resource, so is drawn as a value that may have been moved is, never in
/// the owner's style, which says it holds its resource:
/// - an enum whose payload may have been moved out (`opt` after a `match`
///   that moves it on one arm, `Cell::unnamed_maybe`);
/// - (bkcrop1) an enum whose payload was moved out on every path with
///   nothing left that has a destructor to run, an `if let Some(n) = name`
///   arm or the line after a `let Some(x) = s else`: a part with no name,
///   `Parts` lists none, and `Cell::partial_without_drop`, `state.rs`. A
///   payload moved out of a variant with another field that owns one,
///   `Both(a, b)`, keeps the owner's style, as does a struct or tuple with
///   such an enum field: it still owns its other fields;
/// - a stroke after an entry join some way into which leaves the place
///   whole (`entry_join_maybe`);
/// - (lv1 item 3) one whose part an or-pattern's alternative moved
///   (`alternative_part_moved`).
///
/// `ends_in_drop`: the stroke ends in a drop of what may be left (D5's drop
/// flag). Only an enum whose gone parts are all payload
/// (`Cell::enum_payload_part`, geo11 item 2) is then drawn so: a struct or
/// tuple keeps the owner's style, it still owns its other fields.
///
/// The span strokes and (geo11) the jump strokes ask this of their cell
/// (`stroke_cell`).
#[allow(clippy::too_many_arguments)]
pub(super) fn partly_holds_no_resource(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel,
    leg: &Leg, row: usize, state: &Permission, lane_of: &dyn Fn(&Leg, usize) -> Leg, source: Option<&Leg>, entering: bool, gives_value: bool,
    ends_in_drop: bool) -> bool {
    stroke_cell(body, table, place, leg, row, state, lane_of, source, entering, gives_value)
        .and_then(|o| o.cell.ok()).filter(|c| !ends_in_drop || c.enum_payload_part).is_some_and(|c| c.init == crate::facts::table::Init::Partly && c.unnamed_maybe
            || c.init == crate::facts::table::Init::Partly && c.parts.as_ref().is_none_or(|parts| parts.moved.is_empty() && parts.maybe.is_empty())
                && (c.partial_without_drop || entry_join_maybe(body, table, place, leg, row, lane_of))
            || c.init == crate::facts::table::Init::Partly && alternative_part_moved(body, place, row))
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

#[allow(clippy::too_many_arguments)]
fn stroke_title(
    body: &SingleBody,
    vd: &VisualizationData,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &Leg,
    row: usize,
    state: &Permission,
    shown_state: &State,
    lane_of: &dyn Fn(&Leg, usize) -> Leg,
    source: Option<&Leg>,
    entering: bool,
    gives_value: bool,
    through: usize,
) -> String {
    let title = stroke_title_inner(
        body,
        vd,
        columns,
        place,
        rap,
        leg,
        row,
        state,
        shown_state,
        lane_of,
        source,
        entering,
        gives_value,
        through,
    );
    let title = explain_vague(
        body,
        &vd.state_table,
        place,
        rap,
        leg,
        row,
        through,
        state,
        title,
    );
    if place
        .local
        .and_then(|l| body.model.temporaries.get(&l))
        .is_some_and(|t| !t.moves.is_empty())
        && (title == crate::svg_generator::hover_messages::state_full_privilege(rap.name())
            || title == crate::svg_generator::hover_messages::state_full_privilege_value(rap.name()))
    {
        return format!(
            "{} owns only the parts of its value that haven't been moved out",
            styled_name_html(rap.name())
        );
    }
    // Captures happen at closure creation, but its body is drawn
    // inline. The ownership and capture clauses describe the completed
    // binding, which cannot be used inside its own initializer.
    if rap.is_closure() && has_value(state) && place.locals.iter().any(|l| body.model.pending_binding(&PlaceId::local(*l), row)) {
        return format!("Once the initializer finishes, {}", lower_first(&title));
    }
    if has_value(state) && place.locals.iter().any(|l| body.model.iterator_ready.get(l).is_some_and(|&end| row < end)) {
        return format!("When the iterator yields an item, {}", lower_first(&title));
    }
    match dead_reference_arm(body, &vd.state_table, place, rap, leg, row, through, state) {
        // (NC13: what the reference permits is said for the paths that use
        // it, not on this arm's rows; what it refers to stays true.)
        Some((arm_leg, direct)) => {
            let n = styled_name_html(rap.name());
            let name = rap.name().to_owned();
            // (REF.R1: the sentence it replaces said shared or mutable.)
            let permits = [(true, hm_ref_permits(&name, true)), (false, hm_ref_permits(&name, false))];
            let found = permits.iter().find_map(|(m, ps)| ps.iter().find(|p| title.starts_with(p.as_str())).map(|p| (*m, p)));
            let kind = match found { Some((true, _)) => "mutable reference", Some((false, _)) => "shared reference", None => "reference" };
            // (txfix18 C090: where no other path reads the slot itself, its
            // line goes on for a reference reborrowed from it, `r2 = &*r`
            // used on the else path: not "r is still used".)
            let why = if !direct && rap.is_member() {
                format!("the borrow checker still tracks the borrow on another path through the containing value")
            } else if direct { format!("{n} is still used on another path") }
                else { format!("on another path {n}, or a reference reborrowed from it, is still in use") };
            // After the last use, the former referent can already
            // have been moved out or replaced on this arm.
            let title = if body.model.transfer_inventory.iter().any(|t| {
                t.how == "move"
                    && t.runs
                    && t.row < through
                    && matches!(&t.id.slot,crate::facts::effects::EffectSlot::Place(p)
                    if vd.state_table.loans(body.function).any(|(_,i)| i.lender_local==Some(p.local)
                        && i.holders.iter().any(|h|place.locals.contains(&h.local))))
            }) {
                title.replace(
                    &format!("{n} is a {kind} to "),
                    &format!("{n} was a {kind} to "),
                )
            } else {
                title
            };
            let said = format!("On {}, the {kind} {n} holds here is not used again. Its line goes on because {why}", path_phrase(body, &arm_leg));
            match found {
                Some((_, p)) => format!("{said}{}", &title[p.len()..]),
                None => format!("{said}. {title}"),
            }
        }
        None => title,
    }
}

/// What a live reference's line says it permits (`hover_messages`), for
/// either referent type.
fn hm_ref_permits(name: &String, mutable: bool) -> Vec<String> {
    use crate::svg_generator::hover_messages as hm;
    [true, false].into_iter().map(|copy| if mutable { hm::state_mut_ref_full_privilege(name, copy) } else { hm::state_static_ref_full_privilege(name, copy) }).collect()
}

/// NC13: a reference drawn undivided through a conditional (D9, m167: its
/// last use on one arm's path doesn't divide it) is drawn live for the
/// paths that still use it. Over the rows of an arm on whose path the
/// reference it holds is no longer used (NLL liveness: its value is dead
/// there, whether or not the place gets another value later), which run
/// only on that path, while another arm's path uses it: that arm's leg.
/// The arm, and whether another arm's path uses the slot itself (MIR
/// liveness, `reference_used_later`) rather than only keeping a reference
/// reborrowed from it in use (`reference_live`'s other evidence).
fn dead_reference_arm(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, rap: &ResourceAccessPoint, leg: &Leg, row: usize, through: usize, state: &Permission) -> Option<(Leg, bool)> {
    if !rap.is_ref() || state.reference_live != Some(true) { return None; }
    let rows = row..through.max(row + 1);
    dead_reference_arm_in(body, table, place, leg, row, &rows, false)
}

/// `dead_reference_arm` for the branches directly under `leg`, innermost
/// arm first (txfix28 C057: `if n > 3 { a.push('a'); } else { m.push('b');
/// }` nested in arms of `if n > 2` and `if n > 1`: the inner If arm is
/// where m isn't used again, while its sibling's path uses it).
///
/// In a nested arm, only a sibling arm below the stroke's rows counts as
/// "another path" that still uses the reference: `if d { u.len(); } else {
/// u.len(); }`'s If arm (above the else's rows) doesn't make u's line go on
/// past the else's use (vfix14c NC13).
fn dead_reference_arm_in(body: &SingleBody, table: &StateTable, place: &crate::facts::draw_model::PlaceModel, leg: &Leg, row: usize,
    rows: &std::ops::Range<usize>, nested: bool) -> Option<(Leg, bool)> {
    place.plan.branches.iter().filter(|(_, b)| !b.forks && b.parent == *leg).find_map(|(key, branch)| {
        let arm = branch.arms.iter().find(|a| a.rows.is_some_and(|(lo, hi)| lo <= row && rows.end <= hi))?;
        if branch.arms.iter().any(|o| o.index != arm.index && o.rows.is_some_and(|(lo, hi)| lo < rows.end && row < hi)) { return None; }
        let arm_leg = leg.child(*key, arm.index);
        if let Some(inner) = dead_reference_arm_in(body, table, place, &arm_leg, row, rows, true) { return Some(inner); }
        let ivs = place.legs.get(&arm_leg)?;
        // (The line goes on for another arm whose path uses the reference:
        // MIR liveness of the slot (not the loans it still holds) on the
        // real edge into that arm's own first block
        // (`ArmBoundaries::real_entry`), where taking the arm has already ended what
        // only the other paths use. Without that cell, at a point observed
        // on that arm's legs, before one of its rows but its last (the
        // join's, where a parameter's reference can be live only for the
        // caller), that no leg outside the arm shares: a shared one, the
        // switch's, carries the liveness before the switch.)
        let column = place_column(body, place);
        // (None: not live there; Some(read): live, and whether MIR reads
        // the slot itself there, txfix18 C090: the liveness also counts a
        // reference reborrowed from it, `r2 = &*r` used on the else path,
        // where "r is still used" would be false.)
        let use_elsewhere = branch.arms.iter().filter(|o| o.index != arm.index)
            .filter(|o| !nested || o.rows.is_some_and(|(lo, _)| lo >= rows.end)).filter_map(|o| {
            let o_leg = leg.child(*key, o.index);
            let entry = place.arm_real.get(&(*key, o.index)).and_then(|hir| table.row_plan_arm_real(body.function, column,
                crate::facts::SourceArm { branch: *hir, index: o.index })).and_then(|c| c.cell.ok());
            if let Some(c) = entry {
                return (c.reference_used_later() == Some(true)).then(|| c.reference_read_later() == Some(true));
            }
            let shared: Vec<_> = place.cell_before.iter().filter(|((l, _), _)| !l.starts_with(&o_leg)).map(|(_, pt)| *pt).collect();
            let live: Vec<_> = o.rows.map(|(lo, hi)| place.cell_before.iter()
                .filter(|((l, r), pt)| l.starts_with(&o_leg) && lo <= *r && *r < hi && !shared.contains(pt))
                .filter_map(|(_, pt)| table.row_plan_cell(body.function, column, *pt))
                .filter(|c| permission_of(c.cell).reference_live == Some(true)).collect()).unwrap_or_default();
            (!live.is_empty()).then(|| live.iter().any(|c| c.cell.ok().and_then(|c| c.reference_read_later()) == Some(true)))
        }).reduce(|x, y| x || y);
        let used_elsewhere = use_elsewhere.is_some();
        let direct = use_elsewhere == Some(true);
        (used_elsewhere && rows.clone().all(|r| {
            // (vfix14a2: a row inside the stroke where one interval ends
            // and the next starts is the next one's: the stroke below it
            // is drawn in that state. txfix28: so is the stroke's first
            // row, the one it starts below.)
            let mut on = ivs.iter().filter(|iv| iv.from <= r && r <= iv.to
                && !(iv.to == r && (r + 1 < rows.end || r == row) && ivs.iter().any(|o| o.from == r))).peekable();
            on.peek().is_some() && on.all(|iv| iv.state.reference_live == Some(false))
        })).then_some((arm_leg, direct))
    })
}

/// txp1 classes 1 and 2: a stroke's or slant's title that says only "Part
/// of k2 was moved out" names the part (OWN.C2, by the MIR moves out of the
/// place's parts); one that says only that the borrow checker can't prove
/// the place holds a value says why (OWN.C3: cn2 F1's join reason, else the
/// state table's cause for its cell).
#[allow(clippy::too_many_arguments)]
fn explain_vague(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &Leg,
    row: usize,
    through: usize,
    state: &Permission,
    mut title: String,
) -> String {
    for maybe in [true, false] {
        let unnamed = crate::svg_generator::hover_messages::state_unnamed_part(rap.name(), maybe);
        if title.contains(&unnamed) {
            if let Some(named) = moved_part_title(body, table, place, rap, maybe, None) {
                title = title.replacen(&unnamed, &named, 1);
            }
        }
    }
    let vague = crate::svg_generator::hover_messages::state_maybe(rap.name(), None);
    if !title.contains(&vague) { return title; }
    let cause = join_why(body, table, place, rap, row, state).filter(|c| matches!(*c, EmptyCause::Moved | EmptyCause::Unassigned))
        .or_else(|| stroke_maybe_cause(body, table, place, rap, leg, row, through, state))
        .filter(|c| matches!(*c, EmptyCause::Moved | EmptyCause::Unassigned));
    match cause {
        Some(cause) => title.replacen(&vague, &crate::svg_generator::hover_messages::state_maybe(rap.name(), Some(cause)), 1),
        None => title,
    }
}

/// txp1 class 2: why a maybe stroke's place may hold nothing, from the
/// state table: the first cell observed on the stroke's leg over its rows,
/// its own cause, else its row's cause where that row's state is maybe too.
#[allow(clippy::too_many_arguments)]
fn stroke_maybe_cause(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &Leg,
    row: usize,
    through: usize,
    state: &Permission,
) -> Option<EmptyCause> {
    if state.init != crate::facts::table::Init::Maybe || rap.is_ref() { return None; }
    let col = place_column(body, place);
    // (A place initialized where it is declared becomes uninitialized only
    // by a move: a maybe state of one is "may have been moved out".)
    let declared_init = || {
        let first = place.boundaries.iter().filter(|b| b.leg.is_empty()).min_by_key(|b| b.row)?;
        let c = place.cell_after.get(&(Leg::default(), first.row)).and_then(|cref| resolve_cell(table, body.function, col, *cref))?.cell.ok()?;
        c.init.definitely_present().then_some(EmptyCause::Moved)
    };
    let obs = (row..=through.max(row)).find_map(|r| place.cell_after.get(&(leg.to_owned(), r))
        .and_then(|cref| resolve_cell(table, body.function, col, *cref)));
    let Some(cell) = obs.and_then(|o| o.cell.ok()) else { return declared_init() };
    cell.cause.or_else(|| table.cell(body.function, &cell.place, row, row)
        .filter(|c| c.init == crate::facts::table::Init::Maybe).and_then(|c| c.cause))
        // (Else a move the cell itself records on its way here, `Why::Moved`.)
        .or_else(|| cell.why.iter().any(|w| matches!(w, crate::facts::table::Why::Moved { .. })).then_some(EmptyCause::Moved))
        .or_else(declared_init)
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

/// lv1 item 3: the latest move of a part of `place` at or above `row` (by
/// MIR place, `ArrowRecord`) is made by an or-pattern's alternatives
/// (`alternative_move_at`), and some alternative of that pattern (its own
/// binding block) moves no part of `place`: `(Some(x), _) | (_, Some(x))`
/// moves t.1's payload only in the second, so after it the part may have
/// been moved. Never where every alternative moves a part of it, `Ok(s) |
/// Err(s)` of r, `(true, x, y) | (false, y, x)` of t.1: moved whichever
/// matches.
pub(super) fn alternative_part_moved(body: &SingleBody, place: &crate::facts::draw_model::PlaceModel, row: usize) -> bool {
    let col = place_column(body, place);
    let moves = || body.model.arrow_records.iter().filter(|r| matches!(r.arrow, Arrow::Move { .. }));
    let Some(last) = moves().filter(|r| body.model.source_is_part(r, col.places) == Some(true))
        .map(|r| arrow_row(&r.arrow)).filter(|w| *w <= row).max() else { return false };
    // (Every move on that row, by the alternative, its binding block, that
    // makes it; whether it is of a part of this place.)
    let mut alternatives: BTreeMap<rustc_middle::mir::BasicBlock, bool> = BTreeMap::new();
    for r in moves().filter(|r| arrow_row(&r.arrow) == last) {
        let Some(at) = r.at else { continue };
        let mine = body.model.source_is_part(r, col.places).is_some();
        if !alternative_move_at(body, at) {
            if mine { return false; }
            continue;
        }
        *alternatives.entry(at.block).or_default() |= mine;
    }
    alternatives.len() > 1 && alternatives.values().any(|m| *m) && alternatives.values().any(|m| !*m)
}

/// txp1 class 1 (OWN.C2, OWN.C4): a partly moved place's stroke sentence
/// naming the part that left, where the part has no column of its own (an
/// enum payload, a Box's contents): from the MIR moves out of the place's
/// parts (`ArrowRecord`s whose source is a strict part of the place), each
/// with where it went and, for a part that held a reference (the place's
/// `carried_contents` at that part), what it referred to. Only where every
/// such move is on one row (one pattern or one call): with moves on
/// several rows the stroke can't say which reached it, so None (the
/// caller keeps the unnamed sentence).
fn moved_part_title(
    body: &SingleBody,
    table: &StateTable,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    maybe: bool,
    arm: Option<(&str, usize)>,
) -> Option<String> {
    use crate::svg_generator::hover_messages as hm;
    let col = place_column(body, place);
    // (Each move: the part, its destination, its row, its MIR place, and
    // what its value is: a reference, else its aggregate noun.)
    #[allow(clippy::type_complexity)]
    let mut moves: Vec<(PlacePhrase, Option<String>, usize, Option<PlaceId>, (bool, Option<PlacePhrase>))> = Vec::new();
    let mut contents = false;
    let mut alternative = false;
    let mut said_rows: BTreeSet<usize> = BTreeSet::new();
    for r in &body.model.arrow_records {
        let to = match &r.arrow {
            Arrow::Move { to, .. } => Some(to),
            Arrow::Return { .. } => None,
            _ => continue,
        };
        // (By MIR place: a strict part of the place, `(k2 as Some).0`, `*b`,
        // `(*bq).b`; `*b` itself is a Box's whole contents.)
        if body.model.source_is_part(r, col.places) != Some(true) { continue; }
        let deref = r.source_place.as_ref().is_some_and(|s| col.places.iter()
            .any(|p| p.local == s.local && s.projection.len() == p.projection.len() + 1
                && s.projection.last() == Some(&crate::facts::EndProjection::Deref)));
        // (As the student writes it: never a MIR spelling, `(r as Ok).0`, G1.)
        let phrase = payload_source_phrase(body, &r.arrow).or_else(|| r.place_words.clone())
            .or_else(|| r.place_label.clone().map(PlacePhrase::code))
            .filter(|p| !p.to_plain().contains(" as "));
        contents |= deref;
        let Some(phrase) = phrase else { if deref { continue } else { return None } };
        let dest = match to {
            None => Some("the caller".to_owned()),
            Some(t) if t.is_caller() => Some("the caller".to_owned()),
            Some(t) => endpoint_destination(&body.model, t).map(|d| styled_name_html(&d)),
        };
        let row = arrow_row(&r.arrow);
        said_rows.insert(r.at.and_then(|at| body.let_else_stores.iter().find(|s| s.at == at)).map_or(row, |s| s.pattern_row));
        alternative |= r.at.is_some_and(|at| alternative_move_at(body, at));
        if !moves.iter().any(|(p, d, w, _, _)| p.to_plain() == phrase.to_plain() && *d == dest && *w == row) {
            let reference = r.value_type.is_some_and(|t| t.reference.is_some());
            moves.push((phrase, dest, row, r.source_place.clone(), (reference, r.value_noun.clone())));
        }
    }
    if contents && table.is_box(body.function, col.places) {
        return arm.is_none().then(|| hm::state_box_contents_moved(rap.name(), maybe, table.box_allocates(body.function, col.places)));
    }
    let row = moves.first()?.2;
    if moves.iter().any(|m| m.2 != row) { return None; }
    // (c6_08: a `let … else` binding's move is drawn past its `else`
    // block, rule 4; it runs at its pattern, which is the line named.)
    let said_row = match said_rows.iter().collect::<Vec<_>>().as_slice() { [only] => **only, _ => row };
    // (Two parts into one destination are alternatives, an or-pattern's
    // `Ok(s) | Err(s)`: only one runs, which the stroke can't say.)
    if moves.iter().enumerate().any(|(i, a)| moves[i + 1..].iter().any(|b| a.1.is_some() && a.1 == b.1)) { return None; }
    // (What the place stored just before the move's row: its latest stored
    // references above that row, never an earlier value's, `y = …` above.)
    let before = place.carried_contents.keys().map(|(_, r)| *r).filter(|r| *r < row).max();
    // (txfix7 C: a move by one of an or-pattern's alternatives, `(Some(x),
    // _) | (_, Some(x))`, happens only when that alternative is the one
    // that matches: after the pattern, the part may have been moved, never
    // was, whatever path the stroke is on.)
    let maybe = maybe || alternative;
    if let Some((label, start)) = arm {
        // A single named payload transfer explains both the path and
        // the restriction. Preserve separate origin notes for references.
        let [(phrase, Some(dest), _, Some(src), (false, _))] = moves.as_slice() else { return None };
        if maybe || before.is_some() || !src.projection.iter().any(|p| matches!(p, crate::facts::EndProjection::Downcast(_))) {
            return None;
        }
        let path = hm::on_arm_path(label, styled_name_html);
        let n = styled_name_html(rap.name());
        // The exit can be several statements past the actual move.
        // Keep its location unless the connector already starts there.
        let when = if start == said_row { String::new() }
            else { format!(" (L{})", crate::row_space::shown_line(said_row)) };
        let part = if body.errors.contains(src) { "the error".to_owned() } else { phrase.to_html() };
        let moved = format!("{path}, {part} moves to {dest}{when}");
        return Some(format!("{moved}, so you can't use {n} as a whole"));
    }
    let verb = if maybe { "may have been" } else { "was" };
    let items: Vec<String> = moves.iter().map(|(phrase, dest, _, source, (reference, noun))| {
        // (What the moved part referred to: the place's stored references
        // inside that part, by MIR place, per reference slot.)
        let mut slots: BTreeMap<Vec<crate::facts::EndProjection>, BTreeSet<String>> = BTreeMap::new();
        for c in source.iter().flat_map(|s| place.carried_contents.iter()
            .filter(|((_, r), _)| Some(*r) == before).flat_map(|(_, v)| v)
            .filter(move |c| c.component.local == s.local.index() && c.component.projection.starts_with(&s.projection))) {
            slots.entry(c.component.projection.clone()).or_default().extend(titles::reference_target_labels(&c.targets));
        }
        slots.retain(|_, targets| !targets.is_empty());
        let alternatives = |targets: &BTreeSet<String>| targets.iter().cloned().collect::<Vec<_>>().join(" or ");
        // (txfix7 B: the part itself is a reference only when its value is
        // one, its slot the part's own place; a struct payload holding
        // references, `Part { part: &s }`, is that value, holding them, all
        // at once: never "a reference to k or data within s".)
        let whole = *reference || source.as_ref().is_some_and(|s| slots.keys().all(|k| *k == s.projection));
        let refers = if slots.is_empty() { String::new() } else if whole {
            format!(" (a reference to {})", alternatives(&slots.values().flatten().cloned().collect()))
        } else {
            let mut held: Vec<String> = slots.values().map(alternatives).collect();
            held.dedup();
            let what = noun.as_ref().map_or_else(|| "a value".to_owned(), PlacePhrase::to_html);
            let held = if slots.len() == 1 { format!("a reference to {}", held[0]) }
                else if slots.values().all(|t| t.len() == 1) { format!("references to {}", crate::svg_generator::svg_frontend::statement::and_list(&held)) }
                else { crate::svg_generator::svg_frontend::statement::and_list(&held.iter().map(|h| format!("a reference to {h}")).collect::<Vec<_>>()) };
            format!(" ({what} holding {held})")
        };
        match dest {
            Some(d) => format!("{}{refers} {verb} moved to {d}", phrase.to_html()),
            None => format!("{}{refers} {verb} moved out", phrase.to_html()),
        }
    }).collect();
    // (The established sentence first, then which part, D20: "Part of k2
    // may have been moved out, …. At L8, the Some payload of k2 …".)
    Some(format!("{}. At L{}, {}", hm::state_unnamed_part(rap.name(), maybe), crate::row_space::shown_line(said_row), items.join(" and ")))
}

#[allow(clippy::too_many_arguments)]
fn stroke_title_inner(
    body: &SingleBody,
    vd: &VisualizationData,
    columns: &BodyColumns<'_>,
    place: &crate::facts::draw_model::PlaceModel,
    rap: &ResourceAccessPoint,
    leg: &Leg,
    row: usize,
    state: &Permission,
    shown_state: &State,
    lane_of: &dyn Fn(&Leg, usize) -> Leg,
    source: Option<&Leg>,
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
            let copy = table.place_value_type(body.function, &body.model.sites.places[place.place_ix.0 as usize].typed).is_some_and(|t| t.copy);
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
                        stroke_cell(body, table, place, leg, row, state, lane_of, source, entering, gives_value).and_then(|o| o.cell.ok()), false)
                    .or_else(|| binding_value(rap, copy).0.map(str::to_owned)),
            };
            // A break on a sibling leg can prepare a result before
            // the continuing leg has even evaluated its tail expression.
            let preparing = place
                .boundaries
                .iter()
                .any(|b| b.staged == Some(sb) && b.row > row)
                || place.boundaries.iter().any(|b| {
                    b.staged == Some(sb)
                        && b.row == row
                        && b.at.is_some_and(|at| {
                            body.required_arms
                                .get(&at.block)
                                .is_some_and(|l| !l.0.is_empty())
                        })
                });
            let title = crate::svg_generator::hover_messages::staged_binding_value(
                rap.name(),
                staged_pattern(body, sb),
                what.as_deref(),
                sb.init,
                body.model.sites.places[place.place_ix.0 as usize]
                    .typed
                    .iter()
                    .any(|p| !p.projection.is_empty()),
            );
            // (sp3 V: a stroke that carries one arm's value past rows of
            // the branch's other arms, which leave it without a value, `Err(_)
            // => continue`: the value is on the producing arm's path alone,
            // the arm that dominates its MIR store.)
            let producers: BTreeSet<Leg> = place.boundaries.iter().filter(|b| b.staged == Some(sb))
                .filter_map(|b| b.at).map(|at| labelled_arms(body, body.required_arms.get(&at.block).map_or(&[][..], |l| &l.0[..]))).collect();
            let alternative_results = producers.len() > 1;
            let title = match &producers.into_iter().collect::<Vec<_>>()[..] {
                [producer] if sb.init == crate::facts::draw_model::LetInit::Branch && !producer.0.is_empty() && !producer.0.iter().all(|arm| leg.0.contains(arm))
                    && producer.0.last().and_then(|arm| body.model.arm_rows.get(arm)).is_some_and(|&(lo, hi)| row < lo || hi < row)
                    && !leg_path_labels(body, producer).is_empty() => lead_with_path(body, producer, &title),
                _ => title,
            };
            if preparing
                && alternative_results
                && !dead
                && sb.init == crate::facts::draw_model::LetInit::Block
            {
                return format!("Once computed, {}", lower_first(&title));
            }
            return if dead { titles::unreachable_title(true, &title) } else { title };
        }
    }
    let obs = stroke_cell(body, table, place, leg, row, state, lane_of, source, entering, gives_value);
    // A stroke with unchanged permission can cross a join. A break,
    // for example, may join the fall-through only at the next instruction.
    // Consider its input as well as the observations inside the stroke,
    // never the next iteration's input or a different set of loans.
    let obs = obs.map(|first| {
        let Ok(c) = first.cell else { return first };
        if entering || rap.is_ref() || !(state.shared || state.mutable) || c.may_lend || c.lend_ended { return first; }
        let col = place_column(body, place);
        let inside = rows.clone().filter_map(|r| {
            let site = place.cell_after.get(&(leg.clone(), r))?;
            resolve_cell(table, body.function, col, *site)
        });
        let end = (through > row && !body.model.loop_rows.contains(&through)).then(|| {
            let pt = place.cell_before.get(&(leg.clone(), through))?;
            table.row_plan_cell(body.function, col, *pt)
        }).flatten();
        inside.chain(end).find(|next| next.cell.is_ok_and(|other|
            // A destructor can itself keep the old value borrowed.
            // Preserve its own scope and path evidence.
            (other.lend_ended || other.may_lend && table.shared_drop_holder(body.function, other).is_none())
                && other.place == c.place && permission_of(next.cell) == *state
                && other.lent.iter().map(|l| l.loan).eq(c.lent.iter().map(|l| l.loan))
        )).unwrap_or(first)
    });
    // (txfix15 C043: a stroke that goes on from an inner conditional's
    // join, read from one inner arm's cell (`source`), where the arms
    // disagree on a partial move: `if let Some(x2) = o {}` in an `else`
    // moves o's payload on one arm only, so after the join part of o *may*
    // have been moved, as the join's own dot says.)
    let inner_join_maybe = source.is_some_and(|s| s != leg && s.0.starts_with(&leg.0)) && {
        let col = place_column(body, place);
        // (One arm leaves part of it moved, another leaves it whole. An
        // or-pattern's alternatives that move different parts, one of
        // which never runs, leave no arm whole: their wording stays.)
        let cells: Vec<(bool, bool)> = place.cell_after.iter().filter(|((l, r), _)| *r == row && l != leg && l.0.starts_with(&leg.0))
            .filter_map(|(_, cref)| resolve_cell(table, body.function, col, *cref).and_then(|o| o.cell.ok())
                .map(|c| (titles::has_partial_move(c), c.init == crate::facts::table::Init::Own)))
            .collect();
        cells.iter().any(|&(partly, _)| partly) && cells.iter().any(|&(partly, own)| !partly && own)
    };
    let entry_maybe = inner_join_maybe || entry_join_maybe(body, table, place, leg, row, lane_of);
    // (r57k4 C1: a stroke that starts on a join's row, `'blk: { if c {
    // break 'blk; } s = p.a; }` at the block's end, is read from the cell
    // of the one way in that falls through (the edge into the join, after
    // the move). The cell before the stroke's end, past the join with no
    // effect of the place's in between, has the parts the `break` path
    // kept as maybe-moved, as the field's own column and the join's dot
    // say: those are maybe-moved on the whole stroke.)
    // (Not where the stroke ends on a loop's row: the cell there is the
    // next pass's head, which a pass that went round also enters.)
    let end_maybe: Vec<String> = obs.and_then(|o| o.cell.ok())
        .filter(|c| !entering && through > row && !body.model.loop_rows.contains(&through) && titles::has_partial_move(c))
        .and_then(|c| {
            let pt = place.cell_before.get(&(leg.clone(), through))?;
            let end = table.row_plan_cell(body.function, place_column(body, place), *pt)?.cell.ok()?;
            let (parts, end_parts) = (c.parts.as_ref()?, end.parts.as_ref()?);
            (end.place == c.place).then(|| parts.moved.iter()
                .filter(|m| end_parts.maybe.contains(m) && !end_parts.moved.contains(m)).cloned().collect())
        })
        .unwrap_or_default();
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
    let end_hedged: Option<crate::facts::table::Cell> = obs.and_then(|o| o.cell.ok()).filter(|_| hedged.is_none() && !end_maybe.is_empty()).map(|c| {
        let mut c = c.clone();
        if let Some(parts) = c.parts.as_mut() {
            parts.moved.retain(|m| !end_maybe.contains(m));
            parts.maybe.extend(end_maybe.iter().cloned());
            parts.maybe.sort();
            parts.maybe.dedup();
        }
        c
    });
    let unhedged = obs.and_then(|o| o.cell.ok());
    let obs = match (hedged.as_ref().or(end_hedged.as_ref()), obs) { (Some(c), Some(o)) => Some(o.with_cell(c)), (_, o) => o };
    let unique_capture = rap.is_ref() && state.mutable
        && obs.and_then(|o| o.cell.ok()).is_some_and(|cell| cell.lent.iter().any(|loan| LoanKind::from(loan.kind) == LoanKind::Unique));
    // (The unique capture's place when it is the referent of this reference,
    // `*r`, and the closure holding it: one capture, one holder.)
    let unique_referent: Option<(String, String)> = unique_capture.then(|| obs.and_then(|o| o.cell.ok())).flatten().and_then(|cell| {
        let mut uniq = cell.lent.iter().filter(|l| LoanKind::from(l.kind) == LoanKind::Unique);
        let (l, None) = (uniq.next()?, uniq.next()) else { return None };
        let lender = &table.loan(body.function, l.loan)?.lender;
        let holder = l.holder_place.as_ref().and_then(|h| table.column_name(body.function, h)).unwrap_or(&l.holder);
        (lender.strip_prefix('*') == Some(rap.name().as_str()) && !holder.is_empty())
            .then(|| (lender.clone(), styled_name_html(holder)))
    });
    // An uninterrupted exclusive stroke can span a move of the
    // reference. The original holder's lifetime may still keep the
    // loan live, even though another variable now has the reference.
    let handoff = obs.and_then(|o| o.cell.ok()).and_then(|c| {
        let [l] = c.lent.as_slice() else { return None };
        if !l.kind.is_exclusive() || rap.is_ref() || c.may_lend { return None; }
        let from = l.holder_place.as_ref()?;
        let end = body.model.ends.iter().find(|e| e.loan == l.loan && e.leg == *leg && !e.conditional
            && row < e.row && e.row < through && matches!(e.reason, crate::facts::draw_model::EndReason::ForwardedTo(_))
            && e.holders.iter().any(|h| h.place.id() == *from && h.proven))?;
        let crate::facts::draw_model::EndReason::ForwardedTo(to) = &end.reason else { return None };
        let [to] = to.as_slice() else { return None };
        body.model.arrow_records.iter().find(|r| r.at == Some(end.occurrence.at) &&
            matches!(&r.arrow, Arrow::Move { from: Endpoint::Place(p), to: Endpoint::Place(q), .. } if p == from && *q == to.id()))?;
        Some((styled_name_html(table.column_name(body.function, from)?), styled_name_html(&to.name)))
    });
    let mut title = if let Some((from, to)) = handoff {
        let n = styled_name_html(rap.name());
        format!("{n}'s {} is mutably borrowed first by {from}. The reference moves to {to}. {n} can't be used until the borrow ends", noun(rap))
    } else if let Some((referent, closure)) = unique_referent {
        // (Maintainer decision 12-13: a unique capture through a `&mut`
        // binding is the closure's mutable reborrow of what it points to.)
        crate::svg_generator::hover_messages::closure_reborrows_referent(&closure, &referent)
    } else if unique_capture {
        let n = styled_name_html(rap.name());
        // (clfix1 class 4: a unique capture of a `&mut` binding: the closure
        // writes through it to what it points to, never to the binding.)
        format!("{n} is uniquely borrowed by the closure, which can write through {n} to what it points to ({n} itself can't be changed); other code cannot use {n} while this borrow is live")
    } else if let Some(obs) = obs {
        let captures = table.closure_captures(body.function, &body.model.sites.places[place.place_ix.0 as usize].typed).unwrap_or(0);
        let cell_opt = obs.cell.ok();
        let fallback = |st: &State, _with_row: bool| {
            titles::model_owner_fallback_title(rap, st, captures, cell_opt)
        };
        let mut side = SideFacts::for_model(&fallback);
        side.in_arm = !leg.0.is_empty();
        side.installing = place
            .boundaries
            .iter()
            .any(|b| row <= b.row && b.row < rows.end && b.reassigned_value);
        side.protocol_calls = Some(&body.protocol_calls);
        let call_result_holder = |loan: usize| loan_call_result(body, loan);
        side.call_result_holder = Some(&call_result_holder);
        let holder_repointed_away = |holder_places: &[PlaceId], loans: &[usize]| {
            // (intR46: txfix14's `holder_points_away`, which also requires
            // that the holder pointed to the place before on this path, then
            // txfix11's check for an earlier arm that still points here.)
            if !holder_points_away(body, table, place, holder_places, loans, leg, row) { return false; }
            let Some(hp) = body.model.places.get(holder_places) else { return false };
            // An observation inside a branch may still be path-local;
            // when an earlier branch arm (e.g. a constant-skipped `match` arm in
            // `dead_loan_write_796`) still ends with `holder` pointing to `place`,
            // borrowck keeps the loan because of that arm — not because `holder`
            // was unconditionally repointed away.
            let mut arm_last: BTreeMap<&Leg, (usize, Option<&Vec<crate::facts::draw_model::ReferenceTarget>>)> = BTreeMap::new();
            // (intR46: only an arm that has ended before this row, not one
            // still running beside the stroke's own, `_ => {}` of a guarded
            // match while the guard's swap has repointed the holder,
            // rv3_1957_shared_payload_swap L87-88.)
            let arm_ended = |l: &Leg| hp.contents.keys().filter(|(k, _)| k == l).all(|(_, r)| *r < row);
            for ((l, r), ts) in &hp.contents {
                if !l.is_empty() && *r < row && arm_ended(l) {
                    arm_last.entry(l).and_modify(|e| {
                        if *r > e.0 { *e = (*r, ts.as_ref()); }
                    }).or_insert((*r, ts.as_ref()));
                }
            }
            // (intR46: not an arm the holder was repointed after, on the
            // trunk, before this row: `let borrow = if flag { &mut slot }
            // else { return }; *borrow = &b;` (y2_owner_value L22-23), where
            // txfix14's "no longer points to" sentence is the true one.)
            // (A store on the trunk after the arm that leaves the holder
            // pointing elsewhere: its contents there don't point here, and
            // the boundary is the holder's own repoint or a MIR write
            // through a reference, `*borrow = &b`. A join (dead_loan_write_796
            // L61) stores nothing.)
            let repointed_after = |arm_row: usize| hp.boundaries.iter().any(|o| o.leg.is_empty()
                && arm_row < o.row && o.row <= row && o.at.is_some()
                && (o.effects.contains(&Fx::Repoint) || body.writes.iter().any(|(w, _)| Some(w.site.at) == o.at))
                && hp.contents.get(&(Leg::default(), o.row)).is_some_and(|ts| ts.as_ref().is_some_and(|ts| !ts.is_empty()
                    && ts.iter().all(|t| t.caller || !place.locals.contains(&rustc_middle::mir::Local::from_usize(t.place.local))))));
            let arm_still_points_here = leg.is_empty() && arm_last.values().any(|(r, ts)| !repointed_after(*r) && {
                ts.is_some_and(|ts| ts.iter().any(|t| !t.caller && place.locals.contains(&rustc_middle::mir::Local::from_usize(t.place.local))))
            });
            !arm_still_points_here || cell_opt.is_none_or(|c| {
                let exc: Vec<usize> = c.lent.iter().filter(|l| l.kind.is_exclusive()).map(|l| l.loan).collect();
                !exc.is_empty() && exc.iter().all(|&l| {
                    table.loan(body.function, l).is_some_and(|i| i.region_holder.is_some())
                        || body.model.ends.iter().any(|e| e.loan == l && e.why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Region(_))))
                })
            })
        };
        side.holder_repointed_away = Some(&holder_repointed_away);
        let uncertain_repoint = |holders: &[PlaceId], loans: &[usize]| {
            !leg.is_empty() && body.model.places.get(holders).is_some_and(|p| reference_contents_at(p, leg, row).is_none())
                && holder_points_away(body, table, place, holders, loans, &Leg::default(), row)
        };
        side.uncertain_repoint = Some(&uncertain_repoint);
        // (A stroke entering an arm, or one within its row, `f(arg?)`'s
        // lanes: uses later on the row count.)
        // (txfix16 C049: nor a binding whose `let` isn't finished on this
        // row, `r` in `let mut r = if outer { … } else { &c };` on the else
        // arm: no variable holds the loan yet; the stroke's loan lines name
        // the value being prepared for r.)
        let alternative_field = |holder: &PlaceId| body.model.place_at(holder)
            .and_then(|p| reference_contents_at(p, leg, row).flatten()).is_some_and(|targets| {
                // An or-pattern's selected reference can come from a
                // different field even when borrowck restricts both.
                let overlaps = |t: &crate::facts::draw_model::ReferenceTarget| place_column(body, place).places.iter().any(|id|
                    !id.projection.is_empty() && id.local.index() == t.place.local && t.place.projection.starts_with(&id.projection));
                targets.iter().any(overlaps) && targets.iter().any(|t| !overlaps(t))
                    && targets.iter().all(|t| t.place.local == targets[0].place.local)
            });
        side.alternative_field = Some(&alternative_field);
        let pending = |p: &PlaceId| body.model.pending_binding(p, row);
        side.pending = Some(&pending);
        let stale_holder = |loan: usize, holder: &PlaceId| if pending(holder) || body.model.place_at(holder).is_some_and(|p| staged_on_leg(p, leg, row)) { Some(Vec::new()) }
            else { nll_keepers_instead(body, loan, holder, place, row, entering || through <= row)
            .map(|ks| ks.into_iter().map(PlaceId::local).collect::<Vec<_>>()) };
        side.stale_holder = Some(&stale_holder);
        // (txfix28 C087: a holder given another reference on a later row of
        // the stroke, `r = &b` under `let old = r;`, doesn't hold the loan
        // on every row the stroke stands for; its single lifetime still
        // keeps the place borrowed while it is in use.)
        let repointed_in_stroke = |loan: usize, holder: &PlaceId| !holder_points_away(body, table, place, std::slice::from_ref(holder), &[loan], leg, row)
            && (row + 1..through).any(|r| holder_points_away(body, table, place, std::slice::from_ref(holder), &[loan], leg, r));
        side.repointed_in_stroke = Some(&repointed_in_stroke);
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
    } else if state.init == crate::facts::table::Init::Maybe && !rap.is_ref() {
        // (OWN.C3, mf7: a stroke with no cell of its own, a connector into
        // or out of an arm, says why the place may hold nothing, from the
        // first cell its leg observes over its rows.)
        let col = place_column(body, place);
        let cause = rows.clone().find_map(|r| place.cell_after.get(&(leg.to_owned(), r))
            .and_then(|cref| resolve_cell(table, body.function, col, *cref)))
            .and_then(|o| o.cell.ok()).filter(|c| c.init == crate::facts::table::Init::Maybe).and_then(|c| c.cause);
        crate::svg_generator::hover_messages::state_maybe(rap.name(), cause)
    } else {
        fallback_permission_title(rap, state)
    };
    // A stroke can span a break target with no separate join mark.
    // If the elaborated drop still tests a field marked moved at
    // the start, that move describes only paths through this point.
    // (Read from the stroke's own cell, before `end_hedged` made the
    // fields the break path keeps maybe-moved: this says which.)
    if let Some(c) = (if end_hedged.is_some() { unhedged } else { obs.and_then(|o| o.cell.ok()) }).filter(|c| c.init == crate::facts::table::Init::Partly) {
        if let Some(parts) = c.parts.as_ref().filter(|parts| !parts.moved.is_empty() && parts.maybe.is_empty()) {
            let places = &body.model.sites.places[place.place_ix.0 as usize].typed;
            if let Some(drop) = table.partial_drop(body.function, places, through, c.place.local, None)
                .filter(|d| d.flag && d.conditional.iter().any(|p| parts.moved.contains(p))) {
                let fields = drop.conditional.iter().map(|f| styled_name_html(f)).collect::<Vec<_>>().join(", ");
                let moved = parts.moved.iter().filter(|p| !drop.conditional.contains(p)).cloned().collect::<Vec<_>>();
                if table.fields_complete(body.function, &c.place)
                    && table.fields_of(body.function, &c.place).iter().all(|p|
                        table.column_name(body.function, p).is_some_and(|name| parts.moved.iter().any(|m| m == name))) {
                    let mixed = crate::svg_generator::hover_messages::state_table_fields_maybe_gone(rap.name(), &moved, &drop.conditional);
                    title = format!("{mixed}. On paths through this move, nothing remains to drop. On other paths, {fields} may still need dropping");
                }
            }
        }
    }
    // (After an entry join some way into which leaves the place whole, the
    // arm's cell's parts are one way's: a part may have been moved, as the
    // join's mark says, never the definite sentence, D36.)
    if hedged.is_some() { title = crate::svg_generator::hover_messages::state_unnamed_part(rap.name(), true); }
    // (OWN.C3, mf7: a maybe stroke over rows whose leg's cells say every
    // path that runs moved the place, only borrow checking counting one
    // that didn't, says so. A merged entry's edges outrank a single
    // pre-merge observation on the same row.)
    if state.init == crate::facts::table::Init::Maybe && !rap.is_ref() && !entry_maybe && !title.contains("borrow checker") {
        let col = place_column(body, place);
        let checked = (row..=through.max(row)).find_map(|r| place.cell_after.get(&(leg.to_owned(), r))
            .and_then(|cref| resolve_cell(table, body.function, col, *cref)))
            .and_then(|o| o.cell.ok()).is_some_and(|c| c.borrowck_maybe && matches!(c.init, crate::facts::table::Init::Maybe | crate::facts::table::Init::Moved) && c.cause != Some(EmptyCause::Unassigned));
        if checked {
            let n = styled_name_html(rap.name());
            title = format!("{n} was moved out, so it can't be used here");
        }
    }
    let mut seen_join_reasons: BTreeSet<String> = BTreeSet::new();
    for branch in place.join_cells.iter().filter(|((l, r), _)| *r == row && lane_of(l, row) == *leg).flat_map(|(_, branches)| branches) {
        if let Some(jc) = table.join_cell(body.function.body, *branch, &body.model.sites.places[place.place_ix.0 as usize].typed) {
            if jc.runtime_init == Some(crate::facts::table::Init::Own) && !titles::has_partial_move(&jc.cell) {
                // (lfM, R2: every path that runs reaches the join assigned,
                // and only the borrow checker's path that never runs, the
                // irrefutable `if let`'s else edge, leaves it unassigned:
                // never "hasn't been assigned on every path", which is false
                // for what runs, and no "every path that reaches this point".)
                let unassigned = crate::svg_generator::hover_messages::state_maybe(rap.name(), Some(EmptyCause::Unassigned));
                let imaginary = crate::svg_generator::hover_messages::state_imaginary_unassigned(rap.name());
                if state.init == crate::facts::table::Init::Maybe && !rap.is_ref() && title.contains(&unassigned) {
                    title = title.replacen(&unassigned, &imaginary, 1);
                    continue;
                }
                // (agg5: the cell's own title says it already, #995's
                // `assigned_on_running_paths`.)
                if state.init == crate::facts::table::Init::Maybe && !rap.is_ref() && title.contains(&imaginary) { continue; }
                // (A stroke whose checked state isn't own, the borrow
                // checker's merge with a path that never runs: that path
                // doesn't leave the place initialized.)
                for part in join_reason_parts(rap.name(), jc, state.init == crate::facts::table::Init::Own) {
                    if seen_join_reasons.insert(part.clone()) {
                        let sep = if title.trim_end().ends_with('.') { " " } else { ". " };
                        title.push_str(sep);
                        title.push_str(&part);
                    }
                }
            }
        }
    }
    // OWN.C5: what a closure it owns captured, and how (rustc's capture
    // analysis), not only how many values it holds.
    if rap.is_closure() && state.init == crate::facts::table::Init::Own && !state.partial {
        let list = table.closure_capture_list(body.function, &body.model.sites.places[place.place_ix.0 as usize].typed);
        if !list.is_empty() {
            let items: Vec<Option<String>> = list.iter().map(|(place, how)| Some(format!("{} {how}", styled_name_html(place)))).collect();
            title.push_str(&format!(". The closure captures {}", crate::svg_generator::hover_messages::place_list(&items, "and")));
        }
    }
    if !rap.is_ref() && state.init == crate::facts::table::Init::Own && !state.partial {
        if let Some(contents) = stored_reference_title(body, table, place, leg, row, rows.end) {
            // (bkfix 9: the contents named, the hedge that they aren't goes.)
            title = title.replace(titles::REFERENCES_UNKNOWN, "");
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
        let col = place_column(body, place);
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
        Some(lenders) if exposed_rows(body, place, leg, rows.clone()) => format!("{title}. {}", uncertain_lender(rap, &lenders)),
        Some(lenders) => format!("{title}. {}", titles::reference_lender_title(rap, &lenders)),
        // (A reference's stroke says which kind it is, REF.R1, where its
        // other clauses don't: "y is mutably borrowed by z" doesn't.)
        None if rap.is_ref() && !states_reference_kind(&title, rap.is_mutref()) =>
            format!("{}. {}", title.trim_end_matches('.'), binding_value(rap, false).1),
        None => title,
    };
    let title = with_stroke_loans(body, table, columns, place, rap, leg, rows, state, title);
    // (txfix15 C043: the hedged title above doesn't list the parts every
    // inner arm leaves owned, as the unhedged one did: "pair still owns
    // pair.1" stays true after the join.)
    let title = if inner_join_maybe && !title.contains("still owns") {
        let col = place_column(body, place);
        let kept: Vec<String> = col.places.iter().flat_map(|p| table.fields_of(body.function, p)).filter_map(|f| body.model.place_at(&f))
            .filter(|fp| {
                let fcol = place_column(body, fp);
                let cells: Vec<_> = fp.cell_after.iter().filter(|((l, r), _)| *r == row && l.0.starts_with(&leg.0))
                    .map(|(_, cref)| resolve_cell(table, body.function, fcol, *cref).and_then(|o| o.cell.ok()).map(|c| c.init)).collect();
                !cells.is_empty() && cells.iter().all(|c| matches!(c, Some(crate::facts::table::Init::Own)))
            })
            .map(|fp| styled_name_html(&fp.name)).collect();
        match kept.split_last() {
            Some((last, first)) => format!("{title}&lt;br&gt;{} still owns {}", styled_name_html(rap.name()),
                if first.is_empty() { last.clone() } else { format!("{} and {last}", first.join(", ")) }),
            None => title,
        }
    } else { title };
    // (txfix15 C044: what it refers to was moved out since: the reference
    // is still there, but reading it would be an error.)
    let title = match reference_targets_moved(body, table, place, leg, row).filter(|_| rap.is_ref() && state.init == crate::facts::table::Init::Own) {
        Some(names) => format!("{} still holds a {} reference to {}, but {} {} been moved out since, so this reference can't be used",
            styled_name_html(rap.name()), if rap.is_mutref() { "mutable" } else { "shared" }, names.join(" or "),
            crate::svg_generator::hover_messages::place_list(&names.iter().cloned().map(Some).collect::<Vec<_>>(), "and"),
            if names.len() > 1 { "have" } else { "has" }),
        None => title,
    };
    if table.segment_never_runs(body.function, row) {
        titles::unreachable_title(true, &title)
    } else {
        title
    }
}

/// A move on an exiting path contributes no state to the continuation.
/// `others_init`: the paths into the join without the assignment leave
/// the place initialized in the drawn (checked) state.
fn join_reason_parts(name: &str, jc: &crate::facts::table::JoinCell, others_init: bool) -> Vec<String> {
    let n = styled_name_html(name);
    let mut parts = Vec::new();
    if jc.change.replaces_moved {
        parts.push(format!("On paths that moved out of {n} and reach here, an assignment provides a replacement"));
    } else if jc.change.writes_on_all_paths && jc.change.entry_own {
        // (txfix14: a place already initialized where the branch starts,
        // `n += 1` on every path: the assignment replaces its value; it
        // doesn't initialize it.)
        parts.push(format!("An assignment gives {n} a new value on every path that reaches this point"));
    } else if jc.change.writes_on_all_paths && jc.change.entry_some_paths {
        // (txfix28 C020: a place maybe moved where the branch starts, `if c
        // { drop(k); }` above: on a path that skipped the move the
        // assignment replaces the value k still holds, and drops it.)
        parts.push(format!("An assignment gives {n} a value on every path that reaches this point: on paths where {n} had no value, it initializes {n}; on the others, it replaces the value {n} still held"));
    } else if jc.change.writes_on_all_paths {
        parts.push(format!("An assignment initializes {n} on every path that reaches this point"));
    } else if jc.change.wrote && others_init {
        parts.push(format!("On a path with an assignment, {n} holds the assigned value; the other incoming paths leave it initialized"));
    } else if jc.change.wrote {
        parts.push(format!("On a path with an assignment, {n} holds the assigned value"));
    }
    if !jc.leaving_moves.is_empty() {
        parts.push(format!("A branch that moved {n} {} before this join",
            if jc.leaving_moves.iter().all(|returns| *returns) { "returned" } else { "left" }));
    } else if jc.has_leaving_paths && (jc.change.wrote || jc.change.writes_on_all_paths || jc.change.replaces_moved) {
        parts.push("A branch exits without reaching this join; it contributes no value here".to_owned());
    }
    parts
}

fn join_reason(name: &str, jc: &crate::facts::table::JoinCell, others_init: bool) -> String {
    join_reason_parts(name, jc, others_init).into_iter().map(|p| format!(". {p}")).collect()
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
fn note_annotation_text(note: &BodyNote, typed: &ResourceAccessPoint) -> Option<String> {
    use crate::svg_generator::hover_messages as hm;
    let name = typed.name();
    Some(match note {
        BodyNote::ReslicedInPlace { lender, mutable, part } => {
            hm::event_dot_resliced_in_place(name, lender, *mutable, *part)
        }
        BodyNote::DeadLoan { lender, borrower, repoint: None, other_branch: false, .. } =>
            format!("By this write, {}'s borrow of {} is already over. The reference is no longer used.", styled_name_html(borrower), styled_name_html(lender)),
        BodyNote::DeadLoan { lender, borrower, repoint, unused_after, lent_on, .. } => {
            hm::event_dot_dead_loan_note(lender, borrower, *repoint, *unused_after, *lent_on)
        }
        BodyNote::ChainFailAssign { place, drops_old, rc_drop, path } => {
            let rc = if place.is_some() { None } else { (*rc_drop).or_else(|| typed.rc_drop()) };
            hm::event_dot_chain_fail_assign(place.as_ref().unwrap_or(name), *drops_old, rc, *path)
        }
        BodyNote::ChainFailUse { uses, definite, path, is_ref, points_to_copy, .. } => {
            hm::event_dot_chain_fail_use(name, uses, *definite, *path, *is_ref, *points_to_copy)
        }
        BodyNote::LoopExitKept { reassigned } => {
            hm::event_dot_loop_exit_kept(name, *reassigned, typed.holds_value())
        }
        BodyNote::LoopMaybeInit { nested: true, .. } => {
            hm::event_dot_loop_maybe_init_nested(name, typed.holds_value(), typed.is_mut())
        }
        BodyNote::LoopMaybeInit { before_loop, prior_assignment, reassigned, .. } => {
            hm::event_dot_loop_maybe_init(name, typed.holds_value(), typed.is_mut(), *reassigned, *before_loop, *prior_assignment)
        }
    })
}

/// lfQ (R7): the function node of a closure written where it is called.
const INLINE_CLOSURE: &str = "the inline closure";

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
    qual: Option<PathQualifier>,
    name: String,
    /// R2: the clause for the loan ends; `None` for an R3 scope end.
    text: Option<String>,
    identity: MarkIdentity,
    /// R3: the scope ends the mark stated, which the scope notes then don't.
    ends: Vec<crate::facts::ScopeEnd>,
}

/// R2, R3 (lfD): the column whose value the `return` on source `row`
/// gives the caller (its `Arrow::Return`), as the drawing names it.
fn return_column(body: &SingleBody, row: usize) -> Option<String> {
    body.model.arrows.iter().find_map(|a| match a {
        Arrow::Return { from, row: r } if *r == row => endpoint_shown(&body.model, from),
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
        let part = if info.source == LoanSource::Caller {
            let holder = if end.hold_end { name.to_owned() } else { shown(&end_holder_names(body, table, end).into_iter().next()?)? };
            format!("{} no longer uses the reference it got from the caller; the caller's borrow continues {}", styled_name_html(&holder), body.caller_borrow_lasts())
        } else {
            let kind = crate::svg_generator::hover_messages::loan_kind_word(info).map_or(String::new(), |k| format!("{k} "));
            let target = match end.lender.as_ref()? {
                Lender::Column(c @ Endpoint::Place(_)) => styled_name_html(body.model.endpoint_wording(c)),
                Lender::Deref(c @ Endpoint::Place(_)) => crate::facts::place_wording::data_behind(&styled_name_html(body.model.endpoint_wording(c))),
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
    /// Scope ends this dot already states (`scope::exit_text`), so the
    /// drop census doesn't state them again.
    stated_ends: Vec<crate::facts::ScopeEnd>,
    /// The D10 exit condition its boundaries state, by MIR location.
    exit_conditions: BTreeMap<rustc_middle::mir::Location, String>,
    /// Task A: what the dot stands for (`MarkIdentity`).
    identity: MarkIdentity,
    drops: Vec<crate::facts::draw_model::DropEffect>,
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

/// agg3 (OPCALL-INDEX): an overloaded compound assignment into an
/// indexed element, `names[0] += "!"` (the operator trait's method, by its
/// lang item, called on `&mut *index_mut(&mut names, 0)`): the collection's
/// element is changed inside the call, which MIR shows as no write of
/// ours. (source line, the collection, sentence).
fn op_assign_index_writes<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> Vec<(usize, String, String)> {
    use rustc_middle::mir::{Local, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
    let items = tcx.lang_items();
    let op_assign = [items.add_assign_trait(), items.sub_assign_trait(), items.mul_assign_trait(), items.div_assign_trait(),
        items.rem_assign_trait(), items.bitand_assign_trait(), items.bitor_assign_trait(), items.bitxor_assign_trait(),
        items.shl_assign_trait(), items.shr_assign_trait()];
    let name_of = |local: Local| body.var_debug_info.iter().find_map(|v| match v.value {
        rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(local) => Some(v.name.to_string()),
        _ => None,
    });
    let assigned = |local: Local| body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
        StatementKind::Assign(a) if a.0.as_local() == Some(local) => Some(&a.1), _ => None,
    });
    let trait_of = |func: &Operand<'tcx>| match *func.ty(&body.local_decls, tcx).kind() {
        rustc_middle::ty::TyKind::FnDef(method, _) => tcx.trait_of_assoc(method),
        _ => None,
    };
    let mut out = Vec::new();
    for data in body.basic_blocks.iter() {
        let TerminatorKind::Call { func, args, fn_span, .. } = &data.terminator().kind else { continue };
        if fn_span.from_expansion() || !trait_of(func).is_some_and(|t| op_assign.contains(&Some(t))) { continue; }
        // (The receiver: `&mut (*_r)`, `_r` the result of `index_mut`.)
        let Some(recv) = args.first().and_then(|a| a.node.place()).and_then(|p| p.as_local()) else { continue };
        let index_call = |local: Local| body.basic_blocks.iter().any(|d| matches!(&d.terminator().kind,
            TerminatorKind::Call { func, destination, .. } if destination.as_local() == Some(local)
                && trait_of(func).is_some_and(|t| Some(t) == items.index_mut_trait())));
        // (Through the reborrows MIR stages the receiver in.)
        let mut result = recv;
        for _ in 0..4 {
            if index_call(result) { break; }
            let Some(Rvalue::Ref(_, _, p)) = assigned(result) else { break };
            if p.projection.as_slice() != [ProjectionElem::Deref] { break; }
            result = p.local;
        }
        if !index_call(result) { continue; }
        let Some((index_span, collection)) = body.basic_blocks.iter().find_map(|d| match &d.terminator().kind {
            TerminatorKind::Call { func, args, destination, .. } if destination.as_local() == Some(result)
                && trait_of(func).is_some_and(|t| Some(t) == items.index_mut_trait()) => {
                let mut arg = args.first()?.node.place()?.as_local()?;
                // (Through the argument's reborrow, `&mut (*_t)`.)
                for _ in 0..4 {
                    let Some(Rvalue::Ref(_, _, c)) = assigned(arg) else { return None };
                    // (The indexing as written, `names[0]`: the call's own span.)
                    if let Some(c) = c.as_local().filter(|&c| name_of(c).is_some()) { return Some((d.terminator().source_info.span, c)); }
                    if c.projection.as_slice() != [ProjectionElem::Deref] { return None; }
                    arg = c.local;
                }
                None
            }
            _ => None,
        }) else { continue };
        let Some(label) = name_of(collection) else { continue };
        let Ok(written) = tcx.sess.source_map().span_to_snippet(index_span) else { continue };
        // (A span of the brackets alone names the collection first.)
        let written = if written.starts_with('[') { format!("{label}{written}") } else { written };
        let noun = if crate::facts::value_flow::always_needs_drop(tcx, body.local_decls[collection].ty, body.typing_env(tcx)) { "resource" } else { "value" };
        let line = tcx.row_of(*fn_span).0;
        out.push((line, label.clone(), format!("{}'s {noun} is modified through {}, only if indexing succeeds", styled_name_html(&label), styled_name_html(&written))));
    }
    out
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

/// agg4 (NEVER-FN): how a call that never returns leaves, as a clause:
/// "it loops forever", "it ends the program".
fn never_kind_words(kind: crate::facts::Divergence) -> &'static str {
    match kind {
        crate::facts::Divergence::LoopsForever => "loops forever",
        crate::facts::Divergence::Exits => "ends the program",
        crate::facts::Divergence::Panics => "panics",
    }
}

/// agg4 (NEVER-FN): a call whose body loops forever or ends the process
/// (`callee_divergence`), where `n` is in scope: the code after it never
/// runs and nothing of `n`'s is dropped, neither there nor later. `held`
/// is `n`'s noun and whether it owns its whole value there; `None` for a
/// place with nothing to drop.
fn never_kind_text(call: &str, kind: crate::facts::Divergence, n: &str, held: Option<(&str, bool)>) -> String {
    let lead = format!("`{call}` never returns: it {}, so the code after it never runs", never_kind_words(kind));
    match held {
        None => format!("{lead}. {n} holds no resource to drop"),
        Some((res, true)) => format!("{lead} and {n}'s {res} is never dropped"),
        Some((_, false)) => format!("{lead} and whatever {n} still holds is never dropped"),
    }
}

/// agg4 (NEVER-FN): `SingleBody::never_drops`.
fn never_drops<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>, model: &BodyModel, facts: &crate::facts::BodyFacts) -> Vec<(usize, String, String)> {
    let running = crate::facts::draw_model::running_blocks(tcx, body);
    let mut out: Vec<(usize, String, String)> = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && running.contains(bb)) {
        let rustc_middle::mir::TerminatorKind::Call { target: None, func, fn_span, .. } = &data.terminator().kind else { continue };
        // (A function or closure of the student's crate: a call of the
        // standard library's `process::exit` says it on its own marks, R12.)
        let ours = func.const_fn_def().is_some_and(|(def, args)| def.is_local()
            || args.types().next().is_some_and(|t| matches!(t.kind(), rustc_middle::ty::TyKind::Closure(id, _) if id.is_local())));
        if !ours { continue; }
        let Some(kind) = crate::facts::callee_divergence(tcx, func).filter(|k| *k != crate::facts::Divergence::Panics) else { continue };
        let at = body.terminator_loc(bb);
        let call = crate::facts::draw_model::written_call(tcx, func, *fn_span);
        if call.is_empty() { continue; }
        let line = tcx.row_of(data.terminator().source_info.span.source_callsite()).0;
        // (By MIR's scope at the call, not its unwind drop records: a call
        // that can't unwind, `loop {}`, has none, `scope_call_can_unwind`.)
        for (mine, whole) in facts.diverging_scope.get(&at).into_iter().flatten() {
            let Some(column) = model.place_at(mine).map(|p| p.name.clone()) else { continue };
            let text = never_kind_text(&call, kind, &styled_name_html(&column), Some(("resource", *whole)));
            if !out.iter().any(|(_, c, t)| *c == column && *t == text) { out.push((line, column, text)); }
        }
    }
    out
}

/// agg3 (MD-DROP): `ManuallyDrop::drop(&mut md)` runs the wrapped
/// value's destructor by hand (the standard library's inherent
/// `ManuallyDrop::drop`, by its impl's type, as `manually_drop_take`
/// finds `take`): what it drops, named by the place the `&mut` borrows.
fn manual_drops<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> Vec<(usize, String, String)> {
    use rustc_middle::mir::{Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
    let name_of = |local: rustc_middle::mir::Local| body.var_debug_info.iter().find_map(|v| match v.value {
        rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local() == Some(local) => Some(v.name.to_string()),
        _ => None,
    });
    let mut out = Vec::new();
    for data in body.basic_blocks.iter() {
        let TerminatorKind::Call { func, args, fn_span, .. } = &data.terminator().kind else { continue };
        let rustc_middle::ty::TyKind::FnDef(method, _) = *func.ty(&body.local_decls, tcx).kind() else { continue };
        let ours = tcx.item_name(method).as_str() == "drop" && tcx.impl_of_assoc(method).is_some_and(|imp|
            tcx.impl_opt_trait_ref(imp).is_none() && tcx.type_of(imp).skip_binder().ty_adt_def().is_some_and(|d| d.is_manually_drop()));
        if !ours || fn_span.from_expansion() { continue; }
        // (The argument is a `&mut` of the wrapper, `_t = &mut md`.)
        let Some(arg) = args.first().and_then(|a| a.node.place()).and_then(|p| p.as_local()) else { continue };
        let source = |local: rustc_middle::mir::Local| body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
            StatementKind::Assign(a) if a.0.as_local() == Some(local) => match &a.1 {
                Rvalue::Ref(_, _, p) => Some(*p),
                Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) => Some(*p),
                _ => None,
            },
            _ => None,
        });
        // (Through the argument's reborrow, `_19 = &mut (*_20)` with
        // `_20 = &mut md`.)
        let Some(mut place) = source(arg) else { continue };
        for _ in 0..4 {
            if place.projection.as_slice() != [ProjectionElem::Deref] || name_of(place.local).is_some() { break; }
            let Some(next) = source(place.local) else { break };
            place = next;
        }
        let Some(mut label) = name_of(place.local) else { continue };
        let mut ty = body.local_decls[place.local].ty;
        let mut named = true;
        for elem in place.projection.iter() {
            match elem {
                ProjectionElem::Field(f, field_ty) => {
                    match ty.kind() {
                        rustc_middle::ty::TyKind::Adt(def, _) if def.is_struct() => label = format!("{label}.{}", def.non_enum_variant().fields[f].name),
                        rustc_middle::ty::TyKind::Tuple(_) => label = format!("{label}.{}", f.index()),
                        _ => { named = false; break; }
                    }
                    ty = field_ty;
                }
                _ => { named = false; break; }
            }
        }
        if !named { continue; }
        let line = tcx.row_of(*fn_span).0;
        let text = format!("{} drops the value {} wraps, by hand: its destructor runs here, so that value must not be used again",
            styled_name_html("ManuallyDrop::drop"), styled_name_html(&label));
        out.push((line, label, text));
    }
    out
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

/// Task A: a scope end's effects: the drop and scope-end facts of its
/// local at the locations it names.
fn scope_end_identity(model: &BodyModel, local: rustc_middle::mir::Local, end: &crate::facts::ScopeEnd) -> MarkIdentity {
    let mut id = MarkIdentity::default();
    // (The local's drop / scope-end effects at the end's own locations.)
    let candidates: Vec<&crate::facts::effects::EffectId> = model.effect_ids.iter().map(|(e, _)| e)
        .filter(|e| end.effect_locations.contains(&e.occurrence.at)
            && matches!(e.role, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead)
            && matches!(&e.slot, crate::facts::effects::EffectSlot::Place(p) if p.local == local)).collect();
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
    for effect in bound { id.effect(effect.clone()); }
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
    stated_effects: std::cell::RefCell<Vec<crate::facts::effects::EffectId>>,
    /// Task A: the fact layer's scope-end records (`ScopeEnds::for_place`)
    /// the last `dot` call read for a scope-end clause, with their local:
    /// identity only (`stated_ends` is the drop notes' bookkeeping).
    identity_ends: std::cell::RefCell<Vec<(rustc_middle::mir::Local, crate::facts::ScopeEnd)>>,
    cols: &'a BodyColumns<'a>,
    /// The never-returning calls' cleanup drops (`EffectId`s) a dot
    /// states, so the drop reconciliation doesn't state them again.
    stated_cleanup: &'a std::cell::RefCell<BTreeSet<EffectId>>,
    /// cx-rv3-lfL K5: the staged residual drops a dot states (their
    /// temporaries' drop `EffectId`s, and which source columns
    /// stated them), so the reconciliation states them nowhere else.
    stated_staged: &'a std::cell::RefCell<StatedStaged>,
    /// Each binding's own drop note, by column name and MIR local (its
    /// registration's scope end), for columns shared by same-named
    /// bindings (#308).
    /// tr3: the part with no column of its own whose transfer the boundary
    /// `dot` reads is (`part_transfer_boundaries`), drawn on this column.
    part: RefCell<Option<(String, PlacePhrase)>>,
}

impl<'a> Ctx<'a> {
    fn returned_by(&self, calls: &BTreeSet<Location>) -> bool {
        !calls.is_empty() && self.body.model.transfers.iter().any(|t|
            t.producer.is_some_and(|at| calls.contains(&at))
                && t.proof.store.as_ref().is_some_and(|p| self.column_key().places.contains(p)))
    }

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

    /// The record of a closure call's whole result that this store (at
    /// `at`, into `name`) installs: the call itself, or the assignment that
    /// installs its result (`result_store`). Not a part of it (`Some(c())`).
    fn closure_result_at(&self, at: rustc_middle::mir::Location, _name: &str) -> Option<&'a crate::facts::draw_model::ArrowRecord> {
        self.body.model.arrow_records.iter().find(|r| r.from_protocol == Some("closure-call") && r.destination_part.is_none()
            && (r.at.as_ref() == Some(&at) || r.result_store.as_ref() == Some(&at))
            && matches!(&r.arrow, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if self.body.model.endpoint_is(to, self.place)))
    }

    /// The drops a never-returning call's cleanup edge (at `at`) makes of
    /// this column's value: its places' own records and their parts'.
    fn cleanup_drops_at(&self, at: rustc_middle::mir::Location) -> Vec<&'a crate::facts::draw_model::DropRecord> {
        let places = self.column_key().places;
        self.body.model.drop_records.iter().filter(|d| d.route == crate::facts::schema::DropRoute::Unwind
            && d.id.occurrence.exit == Some(at) && d.how != DropHow::NothingToDrop && !d.temporary
            && self.place.locals.contains(&d.place.local)
            && places.iter().any(|p| p.contains(&d.place)))
            .collect()
    }

    /// rgap (#1884): the loans of this column a never-returning call's
    /// cleanup (at `at`) releases, each where a holder's drop ends it
    /// (`SingleBody::unwind_releases`): "guard is dropped first, which ends
    /// guard.0's shared borrow of text: text's resource is no longer
    /// immutably borrowed". Borrowck orders every such end before the
    /// lender's own drop.
    fn unwind_releases_at(&self, at: rustc_middle::mir::Location) -> Vec<String> {
        let n = styled_name_html(self.rap.name());
        let mut out: Vec<String> = Vec::new();
        for (loan, _, place, holder) in self.body.unwind_releases.get(&at).into_iter().flatten()
            .filter(|(_, lender, ..)| self.place.locals.contains(lender)) {
            let (kind, adverb) = if self.body.loan_kinds.get(loan).is_some_and(|k| k.exclusive()) { ("mutable", "mutably") } else { ("shared", "immutably") };
            let text = format!("{} is dropped first, which ends {}'s {kind} borrow of {n}: {n}'s {} is no longer {adverb} borrowed",
                styled_name_html(holder), styled_name_html(place), noun(self.rap));
            if !out.contains(&text) { out.push(text); }
        }
        out
    }

    /// A cleanup drop's clause: "s's resource is dropped" for the whole
    /// column's value, else the drop's own wording ("the initialized parts
    /// remaining in p are dropped", "the value held in p.b is dropped").
    fn cleanup_drop_clause(&self, d: &crate::facts::draw_model::DropRecord) -> CleanupClause {
        let n = styled_name_html(self.rap.name());
        let whole = d.how == DropHow::Drops && self.column_key().places.contains(&d.place);
        if whole {
            let mut text = format!("{n}'s {} is dropped", noun(self.rap));
            if d.frees_box { text.push_str(" and any Box allocation it still owns is freed"); }
            return CleanupClause { text, after: None, whole: true };
        }
        // (txfix4 item 2: a Box whose contents were moved out earlier:
        // only its allocation is freed, never "the initialized parts
        // remaining in b".)
        if let Some(has_allocation) = d.box_emptied {
            let label = d.label_phrase.as_ref().map_or_else(|| styled_name_html(&d.label), PlacePhrase::to_html);
            let hedge = crate::svg_generator::hover_messages::box_allocation_hedge(has_allocation);
            return CleanupClause { text: format!("{label}'s Box allocation{hedge} is freed"), after: Some("its contents were moved out earlier".to_owned()), whole: false };
        }
        let normal = crate::facts::draw_model::DropRecord { route: crate::facts::schema::DropRoute::Normal, ..d.clone() };
        let text = scope::drop_text(&normal);
        CleanupClause { text: lower_first(text.strip_suffix('.').unwrap_or(&text)).replace(" is dropped here", " is dropped").replace(" are dropped here", " are dropped"), after: None, whole: false }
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
        let part = crate::facts::draw_model::transfer_census::argument_part_words(arrival, &f, &styled_name_html);
        Some(match (arrival.how, arrival.through_reference) {
            ("move", _) => format!("{n} takes ownership of {part}"),
            ("copy", _) => format!("{n} is given a copy of {part}"),
            (how, true) => format!("{n} is a {} reference to {part}", if how == "mut" { "mutable" } else { "shared" }),
            (_, false) => {
                let borrowed = if arrival.part.is_empty() { "it".to_owned() }
                    else { arrival.part.iter().fold("it".to_owned(), |words, p| format!("{} of {words}", p.words(&styled_name_html))) };
                format!("The caller passes the argument for this parameter to {f} by value, so {f} owns it while {n} borrows {borrowed}")
            }
        })
    }

    fn staged_ref_line(&self, b: &ModelBoundary, sb: crate::facts::draw_model::StagedBinding) -> Option<String> {
        use crate::svg_generator::hover_messages as hm;
        let name = self.rap.name();
        let row = b.row;
        let mut lenders: Vec<String> = Vec::new();
        let mut mutable = false;
        // (The loans this path makes on the row: an `Init` that stores the
        // branch's value (`if inner { &a } else { &b }`, bb3[2]) has no loan
        // of its own; the borrow its path made on the row (`&b`, bb3[1]) is
        // what it stores, not the other path's `&a`. txfix12.)
        let path_loans: BTreeSet<usize> = self.place.boundaries.iter().filter(|o| o.row == row && o.leg == b.leg)
            .flat_map(|o| o.loans.iter().copied()).chain(b.loans.iter().copied()).collect();
        let has_holder_loan = path_loans.iter().any(|&l| self.table.loan(self.body.function, l)
            .is_some_and(|i| !i.lender_local.is_some_and(|loc| self.place.locals.contains(&loc))));
        // (vfix14a2, NC5: in a `break`'s value, only what that `break`'s
        // own MIR borrows, by its records' locations: `break ra` moves ra
        // and borrows nothing, even where `break rb` on its row reborrows.
        // Inside one `break`'s value, a borrow under the other outcome of
        // a test written in it is not this path's either.)
        let in_break = |at: Option<rustc_middle::mir::Location>| at.and_then(|at| self.body.break_values.get(&at));
        let own_break = in_break(b.at);
        let other_break = |other: &BreakValue| own_break.is_some_and(|own| own.written != other.written
            || own.test.is_some() && other.test.is_some() && own.test != other.test);
        for a in self.arrows_at(row) {
            let Arrow::Borrow { holder, lender, kind, .. } = a else { continue };
            if !self.body.model.endpoint_is(holder, self.place) { continue; }
            let rec = self.body.model.arrow_records.iter().find(|r| r.arrow == *a);
            if has_holder_loan && rec.and_then(|r| r.loan).is_some_and(|l| !path_loans.contains(&l)) {
                continue;
            }
            if rec.and_then(|r| in_break(r.at)).is_some_and(other_break) { continue; }
            let label = styled_name_html(&rec.and_then(|r| r.place_label.clone().filter(|_| r.projected))
                .unwrap_or_else(|| self.body.model.endpoint_wording(lender).to_owned()));
            // (A borrow of a temporary, `&String::from("x")`, says so.)
            let temporary = rec.and_then(|r| r.loan).and_then(|id| self.table.loan(self.body.function, id)).is_some_and(|i| i.source == LoanSource::Temporary);
            let label = if temporary { format!("the temporary {label}") } else { label };
            mutable |= LoanKind::from_fact(kind).exclusive();
            if !lenders.contains(&label) { lenders.push(label); }
        }
        if lenders.is_empty() { return None; }
        let downgraded = mutable && (
            (self.rap.is_ref() && !self.rap.is_mutref())
            || self.cell_after_at(&b.leg, row).and_then(|o| o.cell.ok())
                .is_some_and(|c| c.reference_type.is_some_and(|ty| !ty.mutable) || c.option_ref_copy() == Some(true))
            || self.column_key().places.iter().any(|p| self.table.option_ref_copy(self.body.function, p, Some(row)) == Some(true))
        );
        let verb = if downgraded {
            "relies on a mutable borrow of"
        } else if mutable {
            "mutably borrows"
        } else {
            "immutably borrows"
        };
        // (D1's arm wording, `event_dot_branch_value_borrows`, for a branch.)
        let pattern = staged_pattern(self.body, sb);
        let component = self.column_key().places.iter().any(|p| !p.projection.is_empty());
        Some(match (sb.init, lenders.as_slice()) {
            (_, _) if component => hm::staged_binding_value(name, pattern, Some(&format!("{verb} {}", lenders.join(" or "))), sb.init, true),
            (crate::facts::draw_model::LetInit::Branch, [one]) =>
                format!("This branch's value {verb} {one}; {}.", hm::staged_binding_when(name, pattern, sb.init)),
            (crate::facts::draw_model::LetInit::Branch, _) =>
                format!("The selected branch's value {verb} {}; {}.", lenders.join(" or "), hm::staged_binding_when(name, pattern, sb.init)),
            _ => hm::staged_binding_value(name, pattern, Some(&format!("{verb} {}", lenders.join(" or "))), sb.init, false),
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
    fn staged_let_sources(
        &self,
        row: usize,
        local: Option<rustc_middle::mir::Local>,
        tokens: &mut Vec<String>,
    ) -> Option<String> {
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
            if !self.body.model.endpoint_is(to, self.place) || !matches!(sb.init, LetInit::Block | LetInit::Loop) { continue; }
            if init.is_some_and(|i| i != sb.init) { return None; }
            init = Some(sb.init);
            let mut what = if let Some(call) = &r.from_call {
                let call = r.producer_at().and_then(|at| self.body.model.written_calls.get(at)).unwrap_or(call);
                if r.from_protocol == Some("index") && self.rap.is_ref() {
                    let how = if self.rap.is_mutref() { "mutable" } else { "shared" };
                    format!("a {how} reference to {}", styled_name_html(crate::facts::draw_model::operator_written(call)?))
                } else {
                    crate::facts::draw_model::result_words(call, &|n: &str| styled_name_html(n))
                }
            } else {
                let from_word = self.body.model.endpoint_wording(from);
                if !matches!(from, Endpoint::Place(_) | Endpoint::Static(_)) || from_word.starts_with(['(', '<', '_']) || from_word.contains(' ') {
                    return None;
                } else if copy {
                    format!("a copy of {}'s value", styled_name_html(from_word))
                } else {
                    format!("{}'s {}", styled_name_html(from_word), if resource { "resource" } else { "value" })
                }
            };
            let exits = self.body.exits.get(&at).map(Vec::as_slice).unwrap_or(&[]);
            // (Two `break`s written on the row: the one whose code makes
            // this record, by its column (cn2 F7); say nothing if unknown.)
            let breaks: Vec<_> = self.body.model.exit_points.iter()
                .filter(|e| e.kind == crate::facts::exits::ExitKind::Break && e.written.0 == at).collect();
            let path = if breaks.len() > 1 {
                let own = |e: &&crate::facts::exits::ExitPoint| r.at.as_ref().is_some_and(|x| e.own.iter().chain(e.departure.iter().map(|(f, _)| f))
                    .any(|l| l == x));
                match breaks.iter().copied().find(own) {
                    Some(e) => format!("on the path through the `break` at L{}:C{}", crate::row_space::shown_line(at), e.written.1),
                    None => return None,
                }
            } else if exits.iter().filter(|x| matches!(x, Exit::BreakLoop | Exit::BreakBlock)).count() == 1 {
                format!("on the path through the `break` at L{}", crate::row_space::shown_line(at))
            } else if exits.is_empty() && sb.init == LetInit::Block {
                format!("on the path that ends with the block's last expression, at L{}", crate::row_space::shown_line(at))
            } else { continue };
            if let (Some(l), Some(&call)) = (local, r.producer_at()) {
                let mut stores:Vec<_> = r.result_store.or(r.at).into_iter().collect();
                // Short circuiting inside a break may store a constant
                // without executing the call on the other operand.
                for exit in &self.body.model.exit_points {
                    if exit.kind==crate::facts::exits::ExitKind::Break && exit.own.contains(&call) {
                        stores.extend(self.body.flow.defs(l).filter(|at|exit.own.contains(at)));
                    }
                }
                stores.sort();
                stores.dedup();
                let producer=Some(flow_point(call));
                let to=l.index();
                let pred=if stores.len()==1 && self.body.flow.variant(stores[0])==Some("Some") {
                    what=format!("Some containing {what}");
                    FlowClaim::Derived{producer,to,relation:Relation::Wrapped}
                } else if let Some(value)=stores.iter().find_map(|&a|self.body.flow.constant(a)).filter(|_|stores.len()==2 && stores.contains(&call)) {
                    what=format!("{value} if the expression short-circuits, otherwise {what}");
                    FlowClaim::Derived{producer,to,relation:Relation::ShortCircuit(value)}
                } else {FlowClaim::Returned{producer,to}};
                if let Some(reg)=&self.body.claims {
                    tokens.push(reg.flow(&self.body.model,pred,l,stores,styled_name_html(name),&Leg::default()));
                }
            }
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
        binding_value(self.rap, self.value_type(local).is_some_and(|t| t.copy))
    }

    fn value_type(&self, local: Option<rustc_middle::mir::Local>) -> Option<crate::facts::semantics::ValueType> {
        local.and_then(|l| self.table.place_value_type(self.body.function, &self.column_key().places.iter().filter(|p| p.local == l).cloned().collect::<Vec<_>>()))
            .or_else(|| self.table.place_value_type(self.body.function, self.column_key().places))
            .or_else(|| self.column_key().synthetic.and_then(|id| self.body.model.synthetic_types.get(id).copied()))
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
        type MoveKey = (bool, bool, Option<String>, Option<String>, Option<(String, bool)>, Vec<crate::facts::draw_model::StagedTake>);
        let mut moves: Vec<(MoveKey, Vec<TempValue>)> = Vec::new();
        for m in t.moves.iter().filter(|m| at.contains(&m.at)) {
            let key = (m.whole, m.variant, m.part.clone(), m.to.clone(), m.staged_in.clone(), m.staged_takes.clone());
            match moves.iter_mut().find(|(k, _)| *k == key) {
                Some((_, afters)) => if !afters.contains(&m.after) { afters.push(m.after); },
                None => moves.push((key, vec![m.after])),
            }
        }
        moves.into_iter().map(|((whole, variant, part, to, staged, takes), afters)| {
            // (Into a larger temporary: the value lives on in it, so what
            // it leaves in this one is not its fate.)
            if let Some((noun, dropped_with)) = staged {
                let that = noun.split_once(' ').map_or(noun.clone(), |(_, rest)| format!("that {rest}"));
                // (rgap, lfS 7: the later moves that take parts of it out of
                // that temporary, each where and on what path it runs, and
                // what that temporary keeps of it, `staged_takes`.)
                if !takes.is_empty() {
                    let mut clauses: Vec<String> = Vec::new();
                    for take in &takes {
                        let row = *self.source_to_panel.get(&take.row).unwrap_or(&take.row);
                        let leg = take.destination.as_ref().and_then(|p| self.body.model.place_at(p)).and_then(|p| p.boundaries.iter()
                            .find(|b| b.occurrences.iter().any(|o| o.id.occurrence.at == take.at)).map(|b| b.leg.clone()));
                        let path = leg.filter(|l| !l.is_empty()).map(|l| format!("on {}", path_phrase(self.body, &l)));
                        let lead = match (take.row == b.row, path) {
                            (true, Some(path)) => format!("{}, its", upper_first(&path)),
                            (true, None) => "Then its".to_owned(),
                            (false, Some(path)) => format!("At L{row}, {path}, its"),
                            (false, None) => format!("At L{row}, its"),
                        };
                        let rest = match take.rest {
                            TempValue::Empty => format!("nothing of it that needs dropping is left in {that}"),
                            _ if dropped_with => format!("{that} keeps the rest, which is dropped with it"),
                            _ => format!("{that} keeps the rest"),
                        };
                        clauses.push(format!("{lead} {} is moved out into {}; {rest}", take.part, styled_name_html(&take.to)));
                    }
                    return format!("{n}'s value is moved into {noun}. {}", clauses.join(". "));
                }
                let rest = if dropped_with {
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
            let what = if variant && self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init)) {
                format!("On the matching variant path, {}", lower_first(&what))
            } else { what };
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
    fn temporary_drop_text_meta(&self, t: &crate::facts::draw_model::TempPlaceModel, d: &crate::facts::draw_model::DropRecord, qualified: bool) -> (String, LineMeta) {
        // (Named as its drop record names it: the code that makes it.)
        let n = styled_name_html(self.rap.name());
        let label = d.label_phrase.as_ref()
            .map_or_else(|| styled_name_html(&d.label), PlacePhrase::to_html);
        let subject = if t.iterator { format!("{n}, the `for` loop's iterator ({label})") } else { format!("{n}, {label}") };
        let exit = d.id.occurrence.exit.and_then(|_| self.body.exits.get(&d.row)).and_then(|exits| match exits.as_slice() {
            [exit] => Some((*exit, self.body.exit_words_at(self.body.drops.exit_position_of(d.id.occurrence), d.row)
                .map(|(t, _)| t)
                .unwrap_or_else(|| self.body.exit_cond_text(*exit, d.row)))),
            _ => None,
        });
        // (Where: the loop's end for its iterator, the end of the statement
        // the region scope tree gives it, when no exit leaves early.)
        // (txfix13 item 4: a `let`-`else` scrutinee's temporary on the
        // path whose pattern doesn't match is dropped before the `else`
        // block runs; that block leaves, so the statement never ends.)
        let here = match (exit.is_none() && d.id.occurrence.exit.is_none(), t.iterator, t.statement_scope && !d.extended) {
            _ if d.before_else => " here, before the `else` block runs",
            (true, true, _) if self.body.model.drop_records.iter().any(|other|
                other.place == d.place && other.id.occurrence.exit.is_some()
                && self.body.exits.get(&other.row).is_some_and(|e| e.contains(&Exit::BreakLoop))) =>
                " here if the iterator runs out of items",
            (true, true, _) => " here, when the `for` loop ends",
            // (txfix16 C011: a destructuring assignment's temporary ends
            // with the `let` it desugars to, before the assignment stores
            // its parts and drops what the assigned places held.)
            (true, false, true) if t.assign_desugar => " here, before the destructuring assignment stores its parts",
            (true, false, true) => " at the end of this statement",
            _ => " here",
        };
        let mut text = match d.how {
            DropHow::DropsRest => format!("{subject}, is dropped{here}, with what is left of its value (the parts not moved out)"),
            DropHow::DropsIfInit => format!("{subject}, is dropped{here} if it still holds a value"),
            DropHow::Drops | DropHow::NothingToDrop => format!("{subject}, is dropped{here}"),
        };
        if d.flag { text.push_str(if d.how == DropHow::DropsRest { "; a runtime drop flag decides what still needs dropping" } else { " (a runtime drop flag decides)" }); }
        // (r57k4 C2a: the code after this drop is also reached on a path
        // that never created the temporary, a let chain's earlier test
        // failing: the drop runs only where it was created.)
        if d.bypassed { text.push_str(" if it was created"); }
        if d.generic { text.push_str(" if its concrete type needs drop"); }
        if d.frees_box { text.push_str("; any Box allocation it still owns is freed"); }
        if d.extended { text.push_str(". A let binding extended its lifetime beyond its statement"); }
        if let Some(rest) = scope::iterator_remainder_text(d) {
            return (format!("{rest} {}", upper_first(&text)), LineMeta::default());
        }
        match exit.filter(|_| !qualified) {
            Some((Exit::Return, exit_text)) => (upper_first(&text), LineMeta::qual(PathQualifier::phrase(exit_text.clone(), exit_text, true))),
            Some((Exit::Try, exit_text)) => (upper_first(&text), LineMeta::qual(PathQualifier::early_return(early_return_site(&exit_text), exit_text, true, false))),
            Some((_, exit_text)) => (format!("{exit_text}, {text}"), LineMeta::default()),
            None => (upper_first(&text), LineMeta::default()),
        }
    }

    fn temporary_drop_text(&self, t: &crate::facts::draw_model::TempPlaceModel, d: &crate::facts::draw_model::DropRecord, qualified: bool) -> String {
        let (text, meta) = self.temporary_drop_text_meta(t, d, qualified);
        rendered_line(&text, &meta)
    }

    /// TEMP: the destructor runs of a temporary at this boundary (its own
    /// `TempDrop` effects, by identity), in the drop record's words. A run on
    /// one exit's edge is stated where that exit leaves (`fn_exit`), not at
    /// the drop block several exits share: `None` when that is all of them.
    fn temporary_drop_lines(&self, b: &ModelBoundary, qualified: bool) -> Option<Vec<String>> {
        let mut lines: Vec<String> = Vec::new();
        let t = self.temporary()?;
        let records: Vec<_> = self.body.model.drop_records.iter().filter(|d| d.temporary && d.how != DropHow::NothingToDrop
            && b.occurrences.iter().any(|o| o.id == d.id)).collect();
        let at_exit = |d: &&crate::facts::draw_model::DropRecord| self.place.boundaries.iter().any(|o| o.structure == "fn_exit"
            && d.id.occurrence.exit.is_some() && segment_location(o.point) == d.id.occurrence.exit);
        if !records.is_empty() && records.iter().all(at_exit) { return None; }
        // (r57k4 C2a: a dot that also states the temporary's creation is
        // on a path that created it; no hedge there.)
        let created_here = self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init));
        for d in records.into_iter().filter(|d| !at_exit(d)) {
            let unhedged;
            let d = if created_here && d.bypassed { unhedged = crate::facts::draw_model::DropRecord { bypassed: false, ..(*d).clone() }; &unhedged } else { d };
            let text = self.temporary_drop_text(t, d, qualified);
            self.stated_effects.borrow_mut().push(d.id.clone());
            if !lines.contains(&text) { lines.push(text); }
        }
        Some(lines)
    }

    /// The drop note for a cell of `local` (CR21): the note of that
    /// local's own MIR type (`BodyModel::drop_notes`), so same-named
    /// bindings of sibling blocks, which share one column and one RAP
    /// (#308), each say what dropping their own value does. Without a
    /// local of the place, the column's single local's, else the RAP's.
    fn drop_note_for(&self, local: Option<rustc_middle::mir::Local>) -> crate::svg_generator::hover_messages::DropNote {
        let local = local.or_else(|| (self.place.locals.len() == 1).then(|| *self.place.locals.first().unwrap()));
        match local {
            // (A whole binding's column: a field column's note is its field's.)
            Some(local) if self.body.model.sites.places.get(self.place.place_ix.0 as usize)
                .is_some_and(|p| p.typed.iter().any(|t| t.local == local && t.projection.is_empty())) =>
                self.body.model.drop_notes.get(&local).cloned().unwrap_or_default(),
            _ => self.rap.drop_note(),
        }
    }

    /// CR24: the MIR locals the boundary's own effects act on (its
    /// occurrences' places and drops), not every same-name binding the
    /// column draws; for a boundary that names none (a structural mark),
    /// the column's local when it has one. Empty: say less.
    fn boundary_locals(&self, b: &ModelBoundary) -> BTreeSet<rustc_middle::mir::Local> {
        boundary_own_locals(&self.place.locals, b)
    }

    /// txfix2: whether a scope end of a loop body's binding ends a pass
    /// (D31 (b)): its storage end is one that only scope ends follow up to
    /// the loop's back edge. One on an edge that leaves the loop (`while let
    /// Some(a) = v.pop() && c`, where `c` turns out false) ends no pass: `a`
    /// goes out of scope once, as the loop ends. (A boundary that falls
    /// through to no judged storage end keeps D31's wording.)
    fn ends_pass(&self, b: &ModelBoundary) -> bool {
        let locals = self.boundary_locals(b);
        let judged: Vec<bool> = b.occurrences.iter()
            .flat_map(|o| locals.iter().filter_map(move |l| self.body.model.pass_deads.get(&(o.id.occurrence.at, *l)).copied()))
            .collect();
        judged.is_empty() || judged.iter().any(|&ends| ends)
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
    /// lfO (#1888, G5): the one line for the loans that end together on
    /// `holder` at `row` where `holder` isn't a reference and its cell
    /// before the ends doesn't establish what it contains (a `Vec` of
    /// references, `nested.push(pick(&mut p, &q, flag))`): the borrow
    /// checker kept each lender borrowed while the holder was in use, but
    /// the holder holds one of the references, not all of them. `None` for
    /// one loan, or where the holder's contents are definite.
    fn union_end_line(&self, holder: &str, row: usize) -> Option<String> {
        use crate::facts::{draw_model::EndReason, semantics::Occupancy};
        if self.rap.is_ref() { return None; }
        let ends: Vec<&crate::facts::draw_model::EndOccurrence> = self.body.model.ends.iter()
            .filter(|e| e.row == row && e.reason == EndReason::LoanEnds && e.path.is_none() && !e.conditional
                && e.holders.iter().any(|h| h.place.name == holder && h.live && !h.through_referent))
            .collect();
        let loans: BTreeSet<usize> = ends.iter().map(|e| e.loan).collect();
        // (Two or more loans made on one row that reach the holder through
        // a call's result, whose signature ties them: `pick(&mut p, &q,
        // flag)`. The holder got the one reference that call returned, not
        // each of them. Not one argument's chain, `v.push(&gx)` with `gx =
        // &c`: that stored reference refers to c.)
        let mut tied: BTreeMap<usize, usize> = BTreeMap::new();
        for info in loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)).filter(|i| !i.via_call.is_empty()) {
            *tied.entry(info.line).or_default() += 1;
        }
        if loans.len() < 2 || !tied.values().any(|&n| n >= 2) { return None; }
        let definite = ends.iter().flat_map(|e| e.holders.iter().filter(|h| h.place.name == holder)).any(|h| {
            let CellRef::Point(point) = h.before else { return false };
            let col = RowPlanColumn { places: &[h.place.id()], synthetic: None };
            self.table.row_plan_cell(self.body.function, col, point).and_then(|obs| obs.cell.ok())
                .is_some_and(|c| matches!(c.occupancy, Occupancy::Definite(_) | Occupancy::Empty))
        });
        if definite { return None; }
        // (By kind: a mutable and a shared loan stay two facts, intU2.)
        let mut by_kind: BTreeMap<bool, BTreeSet<String>> = BTreeMap::new();
        for e in &ends {
            let lender = match &e.lender {
                Some(Lender::Column(l @ Endpoint::Place(_))) => styled_name_html(self.body.model.endpoint_wording(l)),
                Some(Lender::Deref(l @ Endpoint::Place(_))) => crate::facts::place_wording::data_behind(&styled_name_html(self.body.model.endpoint_wording(l))),
                _ => continue,
            };
            by_kind.entry(e.kind.exclusive()).or_default().insert(lender);
        }
        let count = by_kind.values().map(BTreeSet::len).sum::<usize>();
        if count < 2 { return None; }
        let list = |set: &BTreeSet<String>| and_list(&set.iter().cloned().collect::<Vec<_>>());
        let kept = match (by_kind.get(&true), by_kind.get(&false)) {
            (Some(m), Some(s)) => format!("{} mutably borrowed, and {} immutably borrowed,", list(m), list(s)),
            (Some(one), None) | (None, Some(one)) => format!("{} borrowed", list(one)),
            (None, None) => return None,
        };
        let n = styled_name_html(holder);
        // (nrfix5, Book c10_07: two lenders are "neither", more "none of them".)
        let none = if count == 2 { "neither" } else { "none of them" };
        Some(format!("The borrow checker kept {kept} while {n} was in use; {none} stays borrowed through {n} after this"))
    }

    fn held_reference(&self, holder: &crate::facts::draw_model::EndHolder, loan: LoanKind, ending: usize)
        -> (Option<crate::facts::schema::ReferenceType>, bool) {
        let cell = resolve_cell(self.table, self.body.function, self.column_key(), holder.before)
            .and_then(|o| o.cell.ok());
        let stored = cell.and_then(|c| c.reference_type);
        // (txfix18 C080: a value that isn't itself a reference, `h = Holder
        // { view: &*m }`, whose loans just before the end are all shared and
        // don't include the ending mutable one: it holds shared references
        // only, which rely on that mutable borrow, as `h.view`'s does on
        // m's.)
        // (The loans it holds directly, MIR's store of their reference into
        // it or a part of it, `direct_holders`: the others reach it by its
        // lifetime only.)
        let places = self.column_key().places;
        let mine = |p: &crate::facts::PlaceId| places.iter().any(|q| p.local == q.local && p.projection.starts_with(&q.projection));
        let direct = |l: usize| self.table.loan(self.body.function, l).filter(|i| i.direct_holders.iter().any(mine));
        // (Over the body: the holder's mark can be on the row that gives
        // it its value, `let h = Holder { view: &*m }; println!("{}",
        // h.view);`, where its cell before the end holds nothing yet.)
        let aggregate_shared = stored.is_none() && !self.rap.is_ref() && direct(ending).is_none() && {
            let held: Vec<_> = self.table.loans(self.body.function).filter_map(|(l, _)| direct(l)).collect();
            !held.is_empty() && held.iter().all(|i| i.kind == FactBorrowKind::Shared)
        };
        let shared_only = stored.is_some_and(|ty| !ty.mutable)
            || cell.and_then(crate::facts::table::Cell::option_ref_copy) == Some(true)
            || aggregate_shared;
        (stored, shared_only && loan == LoanKind::Mutable)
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

    /// Syntax-context annotations for this place's effect on `row`: by the
    /// effect's HIR ancestry (nearest first), else by row.
    fn annotations(&self, row: usize, kind: AnnKind) -> Vec<&BodyAnnotation> {
        let name = self.rap.name();
        // (txfix14: a let chain's note for the path that skips an `if`
        // with no `else` is recorded once per row of the condition: a mark
        // on another row inside the `if`, its body, which runs only when the
        // chain was true, doesn't take it.)
        let chain_fail = |a: &BodyAnnotation| a.ingredients.iter().any(|i|
            matches!(i, Ingredient::Note(BodyNote::ChainFailAssign { path: crate::svg_generator::data::FailPath::NoElse, .. } | BodyNote::ChainFailUse { path: crate::svg_generator::data::FailPath::NoElse, .. })));
        let mine = |a: &&BodyAnnotation| a.place == *name && a.kind.same_effect(kind)
            && (a.line == row || !chain_fail(a));
        if let Some(hirs) = self.body.boundary_hirs.get(&(name.clone(), row)) {
            for hir in hirs {
                let found: Vec<_> = self.body.annotations.iter().filter(mine).filter(|a| a.hir == *hir).collect();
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
            Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. }
                if endpoint_callee(&self.body.model, to).is_some_and(|c| callee_of(c) == callee_of(callee)) =>
                self.body.model.records_of(a).any(|r| into_loop(self.body, r)),
            _ => false,
        })
    }

    fn into_loop_endpoint(&self, row: usize, ep: &Endpoint) -> bool {
        protocol_of_endpoint(self.body, ep) == Some(Protocol::ForLoop) || self.arrows_at(row).any(|a| match a {
            Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } if to == ep =>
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
            && matches!(&i.id.slot, crate::facts::effects::EffectSlot::Place(p) if self.place.locals.contains(&p.local)));
        moves().find(|i| i.from == *name)
            .or_else(|| moves().filter(|i| name.starts_with(&format!("{}.", i.from))).max_by_key(|i| i.from.len()))
    }

    /// D53: where this boundary's move or copy (`role`) of the column takes
    /// the value when the fact layer names no destination (a compiler
    /// temporary's): the MIR consumer the census types it by, in words, a
    /// static ("the static `LOG`") or an aggregate ("a tuple"). `None` for
    /// any other: say less.
    fn consumer_phrase(&self, b: &ModelBoundary, role: Fx) -> Option<PlacePhrase> {
        use crate::facts::draw_model::transfer_census::Consumer;
        let occurrences: Vec<_> = b.occurrences.iter().filter(|o| o.id.role == role).map(|o| o.id.occurrence).collect();
        // (agg4, COPY-DEST: a copy into a macro's own binding, `dbg!(x)`,
        // has no inventory destination; its arrow record, by the same MIR
        // effect, names the macro it goes into, as a move's does.)
        if role == Fx::Copy {
            let ids: Vec<_> = b.occurrences.iter().filter(|o| o.id.role == role).map(|o| &o.id).collect();
            if let Some(name) = self.body.model.arrow_records.iter().filter(|r| r.effect.as_ref().is_some_and(|e| ids.contains(&e)))
                .filter_map(|r| r.destination_label.as_ref().map(PlacePhrase::to_plain)).find(|m| m.ends_with('!') && !m.contains(' ')) {
                return Some(PlacePhrase::code(name.to_owned()));
            }
        }
        let item = self.body.model.transfer_inventory.iter().find(|i| i.id.role == role && occurrences.contains(&i.id.occurrence)
            && match &i.id.slot {
                crate::facts::effects::EffectSlot::Place(p) => self.place.locals.contains(&p.local),
                crate::facts::effects::EffectSlot::Loan(_) => true,
                _ => false,
            })?;
        // (A macro the student wrote takes it, `dbg!(x)`: that macro.)
        if let Some(name) = Some(item.to.trim_end_matches("()")).filter(|m| m.ends_with('!')) { return Some(PlacePhrase::code(name.to_owned())); }
        match item.consumer.as_ref()? {
            Consumer::Static { name, .. } => Some(PlacePhrase::lead("the static ", PlacePhrase::code(name.clone()))),
            Consumer::Aggregate(built) => Some(match built.as_str() {
                "tuple" => PlacePhrase::plain("a tuple"),
                "array" => PlacePhrase::plain("an array"),
                name => {
                    let mut out = PlacePhrase::plain(format!("{} ", crate::facts::draw_model::transfers::article(name)));
                    out.push_code(name.to_owned());
                    out.push_plain(" value");
                    out
                }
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
            .min_by_key(|t| t.column.len()).map(|t| t.source_phrase.to_html())
    }

    /// A move fact's destination as a tooltip names it: a call, the caller
    /// for the return place, or a drawn place (`destination`). Nothing for
    /// another spelling (a part of an aggregate temporary's binding).
    fn fact_destination(&self, item: &crate::facts::draw_model::InventoryTransfer) -> Option<String> {
        let to = item.to.as_str();
        if matches!(to, "<return>" | "<caller>") || to == crate::facts::draw_model::RETURN_PLACE_NAME { return Some("the caller".to_owned()); }
        shown(to)?;
        (to.ends_with("()") || self.body.model.arrow_records.iter().any(|r| r.effect.as_ref() == Some(&item.id) && self.body.model.destination_model(r).is_some())).then(|| destination(to)).flatten()
    }

    fn arrows_at(&self, row: usize) -> impl Iterator<Item = &Arrow> {
        let model = &self.body.model;
        let mut out: Vec<&Arrow> = model.arrows.iter().filter(move |a| arrow_row(a) == row).collect();
        out.sort_by(|a, b| arrow_presentation_cmp(model, a, b));
        out.into_iter()
    }

    /// D13: the desugared call (not written on the row) whose result the
    /// place receives on `row`.
    fn init_protocol(&self, row: usize) -> Option<Protocol> {
        self.arrows_at(row).find_map(|a| match a {
            Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if self.body.model.endpoint_is(to, self.place)
                && !self.body.model.records_of(a).any(|r| r.from_places.iter().any(|p| self.body.model.place_at(p).is_some())) =>
                protocol_of_endpoint(self.body, from),
            _ => None,
        })
    }

    /// A change on the place that a fact on one of its parts explains
    /// (`Attachment::Place`) and that leaves it partly moved: a field or
    /// payload moved out of it (`Some(s) =>`). Gives where that part went,
    /// from the arrow record at the boundary's MIR location, if it names it.
    fn part_moved_out(&self, b: &ModelBoundary) -> Vec<(Option<PlacePhrase>, Option<String>)> {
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
        // (geo10: a loop's arm whose `break` leaves on the row it starts
        // on, `if c { break l.name; }`, enters it in the state of the leg
        // it forks from.)
        let breaks_here = !b.leg.is_empty() && self.body.exits.get(&b.row).is_some_and(|e| e.iter().any(|x| matches!(x, Exit::BreakLoop)));
        let forked_from = || breaks_here.then(|| self.place.legs.iter().filter(|(l, _)| **l != b.leg && b.leg.starts_with(l))).into_iter().flatten()
            .max_by_key(|(l, _)| l.0.len())
            .and_then(|(_, ivs)| ivs.iter().filter(|iv| iv.from < b.row && b.row <= iv.to).max_by_key(|iv| iv.from));
        let Some(before) = ivs.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from)
            .or_else(|| ivs.iter().find(|iv| entered && iv.from == b.row && iv.to == b.row && !iv.state.partial))
            .or_else(forked_from) else { return Vec::new() };
        // (mf7: or a partly moved place that loses another part here, its
        // cells' moved parts growing with its permission unchanged: its
        // interval goes on over the row.)
        let moved_parts = |o: Option<ObservedCell<'_>>| o.and_then(|o| o.cell.ok()).and_then(|c| c.parts.as_ref()).map(|p| p.moved.clone()).unwrap_or_default();
        let further = before.state.partial && {
            let (was, now) = (moved_parts(self.cell_before_at(&b.leg, b.row, self.body.model.boundary_pos(b))), moved_parts(self.cell_after_at(&b.leg, b.row)));
            now.len() > was.len() && was.iter().all(|p| now.contains(p))
        };
        // (geo10: on a loop's arm whose `break` leaves on this row, the
        // place's leg goes on past the exit with the arm's own samples,
        // its intervals at the row `own, partly, own`: the move's is the
        // partly moved one, `break l.name`.)
        let at_row = || ivs.iter().filter(|iv| iv.from == b.row);
        let Some(after) = at_row().filter(|iv| breaks_here && iv.state.partial && has_value(&iv.state)).last().or_else(|| at_row().last()).or_else(|| further.then_some(before).filter(|iv| iv.to > b.row)) else { return Vec::new() };
        if !(before.state.init == crate::facts::table::Init::Own && !before.state.partial || further) || !after.state.partial || !has_value(&after.state) { return Vec::new(); }
        // (r57k4 C302: an arm's leg whose first interval, on the row the
        // arm forks, is the state before that row's move (`if let P { a:
        // ref r, b } = *bq`, the pattern moving `bq.b`): the leg it forks
        // from already has the place partly moved on that row, and states
        // the move there. Nothing is moved out on this row.)
        if !further && self.place.legs.iter().any(|(l, ivs)| l != &b.leg && b.leg.starts_with(l)
            && ivs.iter().any(|iv| iv.from >= before.from && iv.from < b.row && iv.state.partial && has_value(&iv.state))) { return Vec::new(); }
        let at = b.at;
        // (PART.R3: the other parts the same statements move, `let (a, b) =
        // pair;`: the projected moves of this place later in the boundary's
        // block, before any other boundary of the place, on its leg.)
        let next = b.at.and_then(|l| self.place.boundaries.iter().filter_map(|o| o.at).filter(|o| o.block == l.block && o.statement_index > l.statement_index)
            .map(|o| o.statement_index).min());
        let later: BTreeSet<Location> = b.at.map(|l| (l.statement_index + 1..next.unwrap_or(usize::MAX).min(l.statement_index + 64))
            .map(|i| Location { block: l.block, statement_index: i }).collect()).unwrap_or_default();
        // (Task A: the part's move is the fact effect at the boundary's own
        // location that moves (a projection of) this column's local, also
        // when no `Move` arrow names it: a part returned to the caller. The
        // fact layer can name the whole local for a part, `..user1`.)
        if let Some(location) = b.at {
            for (effect, _) in self.body.model.effect_ids.iter().filter(|(e, _)| e.occurrence.at == location && e.role == Fx::Move
                && matches!(&e.slot, crate::facts::effects::EffectSlot::Place(p) if self.place.locals.contains(&p.local))) {
                self.stated_effects.borrow_mut().push(effect.clone());
            }
        }
        let mut out: Vec<(Option<PlacePhrase>, Option<String>)> = Vec::new();
        for r in &self.body.model.arrow_records {
            let own = r.at == at && at.is_some();
            let more = !out.is_empty() && r.at.as_ref().is_some_and(|l| later.contains(l)) && self.body.model.source_is_part(r, self.column_key().places) == Some(true);
            let (to, from): (Option<&Endpoint>, &Endpoint) = match &r.arrow {
                Arrow::Move { to, from, .. } => (Some(to), from),
                // (A part returned to the caller, `self.name` of `self`; a
                // Copy part, `u.active`, is copied, not moved.)
                Arrow::Return { from, .. } if r.transfer_kind() != TransferKind::Copy => (None, from),
                _ => continue,
            };
            // (A field's column the move starts on, `..user1`'s
            // `user1.username`: a part of this place too.)
            let field = from.place().is_some_and(|p| self.column_key().places.iter().any(|parent| parent != p && parent.contains(p)
                && matches!(p.projection.get(parent.projection.len()), Some(crate::facts::schema::EndProjection::Field(_)))));
            if !(r.projected || field) || !(own || more) { continue; }
            if let Some(effect) = &r.effect { self.stated_effects.borrow_mut().push(effect.clone()); }
            // Keep the existing destination clause for parent columns.
            // Only attach the new exact label when this record identifies
            // the displayed source column itself.
            let part = r.from_columns.iter().any(|c| c == self.rap.name()).then(||
                payload_source_phrase(self.body, &r.arrow).or_else(|| r.place_words.clone())).flatten()
                .or_else(|| field.then(|| self.body.model.endpoint_phrase(from)));
            // (Where it goes, as the clause says it: D19's expression for
            // an operator, D22's iterator for a `for` loop.)
            let operator = r.at.as_ref().and_then(|at| self.body.operator_moves.get(at));
            let called_as_fn = to.is_some_and(|to| protocol_of_endpoint(self.body, to) == Some(Protocol::Call)
                && to.call_at().and_then(|cat| self.body.model.calls.get(&cat))
                    .and_then(|c| c.callable_place.as_ref())
                    .is_some_and(|cp| r.source_place.as_ref() == Some(cp) || from.place() == Some(cp)));
            let to = match to {
                None => Some("to the caller".to_owned()),
                Some(to) if to.is_caller() => Some("to the caller".to_owned()),
                Some(_) if operator.is_some() => operator.map(|expression| format!("into {}", with_code_spans(&format!("`{expression}`")))),
                Some(to) if self.into_loop_endpoint(b.row, to) || into_loop(self.body, r) => Some(format!("into {}", crate::svg_generator::hover_messages::LOOP_ITERATOR_HOLDER)),
                Some(_) if called_as_fn => part.as_ref().map(|p| format!("into the call {} and consumed", styled_name_html(&format!("{}()", p.to_plain())))),
                // (sp1 A1: a part a `move` closure captures, MIR's `{closure}
                // { p: move (_16.0) }`: moved into the closure, which is
                // what goes to the call, never into the call itself.)
                Some(_) if let Some((raw, passed, _)) = part.as_ref().and_then(|p| self.body.teaching.captures.get(&(p.to_plain(), b.row))) => {
                    let d = styled_name_html(raw);
                    Some(if *passed { format!("into the closure passed to {d}") } else if raw.starts_with('(') { format!("into the closure {d}") } else { format!("into closure {d}") })
                }
                Some(to) if r.preparing || r.staged_binding.is_some() =>
                    endpoint_destination_phrase(&self.body.model, to).map(|d| format!("into the value being prepared for {}{}", d.to_html(),
                        self.move_receipt(b.row, r, to).map(|w| format!("; {} gets it only {}", d.to_html(), w.to_html())).unwrap_or_default())),
                // (sp3 P1: a pattern's binding that gets the part only where
                // its pattern matches: the part moves out on every edge.)
                Some(to) => match (self.argument_part(r), endpoint_destination_phrase(&self.body.model, to), self.move_receipt(b.row, r, to)) {
                    (None, Some(d), Some(words)) => Some(format!("out; {} gets it only {}", d.to_html(), words.to_html())),
                    (arg, dest, _) => arg.or(dest).map(|d| format!("to {}", d.to_html())),
                },
            };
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
    /// bkfix3 (m_15): the column of the binding a field column is part of
    /// (`s` for `s.items`), when the field is stored in that binding itself
    /// or in the heap data of a `Box` it owns (`b.tag` of a `Box<T>`), never
    /// behind a reference: the field lives as long as the binding, and is
    /// dropped as part of it. (A column several bindings draw needs one name
    /// for all of them.)
    fn binding_of_field(&self) -> Option<String> {
        use crate::facts::schema::EndProjection;
        if !self.rap.is_member() { return None; }
        let mut parent: Option<&str> = None;
        for p in self.column_key().places {
            let root = PlaceId::local(p.local);
            let own = match p.projection.split_first() {
                None => return None,
                Some((EndProjection::Deref, rest)) => !rest.is_empty() && !rest.iter().any(|e| matches!(e, EndProjection::Deref))
                    && self.table.is_box(self.body.function, std::slice::from_ref(&root)),
                Some(_) => !p.projection.iter().any(|e| matches!(e, EndProjection::Deref)),
            };
            if !own { return None; }
            let name = self.table.column_name(self.body.function, &root)?;
            if parent.is_some_and(|n| n != name) { return None; }
            parent = Some(name);
        }
        parent.filter(|n| *n != self.rap.name()).map(str::to_owned)
    }

    fn boxed_allocation(&self) -> Option<bool> {
        self.table.is_box(self.body.function, self.column_key().places).then(|| self.table.box_allocates(self.body.function, self.column_key().places))
    }

    /// txp2: the place an end's loan borrowed, where it lies strictly inside
    /// this column's place (`(*b).1` in `b`, `(*p).a` in `p`).
    fn lent_inside<'e>(&self, end: &'e crate::facts::draw_model::EndOccurrence) -> Option<&'e PlaceId> {
        use crate::facts::draw_model::Lender;
        let l = match &end.lender { Some(Lender::Column(e) | Lender::Deref(e)) => e.place()?, _ => return None };
        let typed = &self.body.model.sites.places[self.place.place_ix.0 as usize].typed;
        (!typed.contains(l) && typed.iter().any(|p| p.contains(l))).then_some(l)
    }

    /// txp2: whether a drawn column of a place between this column's and
    /// the part an end's loan borrowed (that part included) states the end.
    fn deeper_column_lends(&self, end: &crate::facts::draw_model::EndOccurrence) -> bool {
        let Some(l) = self.lent_inside(end) else { return false };
        let typed = &self.body.model.sites.places[self.place.place_ix.0 as usize].typed;
        let own = typed.iter().filter(|p| p.contains(l)).map(|p| p.projection.len()).max().unwrap_or(0);
        (own + 1..=l.projection.len()).any(|k| {
            let q = PlaceId { local: l.local, projection: l.projection[..k].to_vec() };
            !typed.contains(&q) && self.cols.column_for_place(self.body.function.body, &q).is_some()
        })
    }

    /// txp2: an end's borrowed part of this owned column (not through a
    /// reference: a Box's or a struct's field), as the model words it
    /// (`b.age`), where it has a column-free name.
    fn lent_part_of_column(&self, end: &crate::facts::draw_model::EndOccurrence) -> Option<String> {
        use crate::facts::draw_model::{Endpoint, Lender};
        if self.rap.is_ref() || !matches!(end.endpoint, crate::facts::draw_model::release_ends::EndEndpoint::LenderOnly) { return None; }
        self.lent_inside(end)?;
        let Some(Lender::Column(e @ Endpoint::Place(_))) = &end.lender else { return None };
        let words = self.body.model.endpoint_wording(e);
        (words != self.rap.name().as_str() && !words.is_empty()).then(|| words.to_owned())
    }

    /// txfix13 item 2: the end is rustc's kill of a reborrow through a
    /// reference local (`&mut *r2`) where that local's storage ends (its
    /// scope end sites), not the holder's: a holder of the reborrow is
    /// still live there (`Some(r2)` stored in y, y used later), and the
    /// loan r2 made goes on in it (borrowck's outlives constraints).
    fn reborrow_killed_with_reference(&self, end: &crate::facts::draw_model::EndOccurrence) -> bool {
        let Some(info) = self.table.loan(self.body.function, end.loan) else { return false };
        let Some(local) = info.lender_local else { return false };
        info.source == crate::facts::LoanSource::Borrow
            && info.lender_place.as_ref().is_some_and(|p| p.local == local && p.projection.first() == Some(&crate::facts::EndProjection::Deref))
            && self.body.scope_end_sites.get(&local).is_some_and(|sites| sites.contains(&end.occurrence.at))
            && end.holders.iter().any(|h| h.live)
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
    /// rtfix1 F12: a Box's scope-end mark that states all of what its drop
    /// does there (what is left of its contents, if anything, and its
    /// allocation) states the place's normal scope end on that row: its
    /// scope note ("the initialized parts remaining in b are dropped
    /// here") isn't added again.
    fn state_box_scope_end(&self, b: &ModelBoundary, name: &str, row_end: Option<&crate::facts::ScopeEnd>) {
        let mut stated = self.stated_ends.borrow_mut();
        let ends = self.place.locals.iter().flat_map(|&l| self.body.scope_ends.for_place(l, name))
            .filter(|e| e.row == b.row && e.site.is_none()).chain(row_end);
        for end in ends {
            if !stated.contains(end) { stated.push(end.clone()); }
        }
    }

    fn with_move_condition(&self, b: &ModelBoundary, from: &str, line: String) -> String {
        let at = b.at;
        let matches_from = |f: &Endpoint| {
            if from == self.rap.name().as_str() {
                self.body.model.endpoint_is(f, self.place)
            } else {
                self.body.model.endpoint_wording(f) == from
            }
        };
        let moves: Vec<_> = self.body.model.arrow_records.iter()
            .filter(|r| match &r.arrow {
                Arrow::Move { from: f, row, .. } if at.is_some() && r.at == at => *row == b.row && (matches_from(f) || r.from_columns.iter().any(|c| c == from)),
                Arrow::Move { from: f, row, .. } => at.is_none() && matches_from(f) && *row == b.row,
                _ => false,
            }).collect();
        let conditions: BTreeSet<_> = moves.iter().map(|r| r.condition.clone()).collect();
        // (r57k1 F10: the alternative of the move itself, by its records'
        // MIR locations, not of what else this dot's boundary does: a
        // binding an or-pattern's alternatives make, then moved whichever
        // matched, `One(x) | Two(x, _) => drop(x)`.)
        let move_ats: Vec<_> = moves.iter().filter_map(|r| r.at).collect();
        // (No move record at the boundary: its own transfer out of this
        // place, an alternative's binding, `(Some(x), _) | (_, Some(x))`
        // moving t.0's payload.)
        let own_transfer = || b.at.is_some_and(|at| self.body.model.transfers.iter().any(|t| t.at == at && t.source_side && self.place.locals.contains(&t.local)));
        let alternative = if move_ats.is_empty() { self.alternative_move(b) && own_transfer() } else { move_ats.iter().all(|&a| alternative_move_at(self.body, a)) };
        match (conditions.len(), conditions.first()) {
            (1, Some(Some((place, value)))) => format!("When {} is {value}: {line}", styled_name_html(place)),
            // (N4: an alternative with no test of its own to name,
            // `(Some(x), _) | (_, Some(x))`: it moves only where it matches.)
            _ if alternative => format!("{line}, depending on which alternative of the pattern matches"),
            _ => line,
        }
    }

    /// lfJ (K16): whether a shared borrow of this column may still see
    /// data inside it change, through interior mutability (`Mutex`,
    /// `Cell`, a closure capturing one) or a generic type that may have
    /// it: "read-only" would be false there.
    fn interior_or_generic(&self) -> bool {
        self.rap.may_have_interior_mut() || self.body.drops.generic(self.column_key().local())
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
    /// sp3 (P1): `receipt_words` for the destination column `to` of the
    /// transfer record `r` on `row`.
    fn move_receipt(&self, row: usize, r: &crate::facts::draw_model::ArrowRecord, to: &Endpoint) -> Option<PlacePhrase> {
        receipt_words(self.body, self.body.model.endpoint_column(to)?, row, r.at?)
    }

    /// sp3 (P1): where `loans` are issued, when that is one MIR location.
    fn loans_issue(&self, loans: &BTreeSet<usize>) -> Option<Location> {
        let issues: BTreeSet<Location> = loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)?.issue).collect();
        (issues.len() == 1).then(|| issues.first().copied()).flatten()
    }

    fn keepers_phrase(&self, row: usize, loans: &BTreeSet<usize>) -> Option<PlacePhrase> {
        let mut parts: Vec<PlacePhrase> = Vec::new();
        for l in loans {
            // (CR49: a loan whose keeper isn't known, or isn't shown, names
            // none; the others still name theirs.)
            let Some(info) = self.table.loan(self.body.function, *l) else { continue };
            // (The place the reference is first stored in: the places it is
            // copied on to hold it only later.)
            if let Some(part) = info.first_direct_holder().into_iter().chain(&info.via_call).find_map(|h| {
                let phrase = info.place_phrase(h)?.clone();
                let mut phrase = if !h.projection.is_empty() && self.body.model.place_at(h).is_some_and(|p| staged_at(p, row)) {
                    PlacePhrase::lead("the value being prepared for ", phrase)
                } else { phrase };
                // (sp3 P1: a binding that keeps it only on some of the
                // paths through the loan's issue.)
                if let Some(words) = info.issue.and_then(|at| receipt_words(self.body, h, row, at)) {
                    phrase.push_plain(" ");
                    phrase.extend(words);
                }
                Some(phrase)
            }) {
                if !parts.contains(&part) { parts.push(part); }
            }
        }
        if parts.is_empty() { return None; }
        let mut out = PlacePhrase::default();
        for (i, part) in parts.into_iter().enumerate() {
            if i > 0 { out.push_plain(" or "); }
            out.extend(part);
        }
        Some(out)
    }

    /// The captured place of a closure's unique capture when every loan in
    /// `loans` is the one capture through a deref, `*r` (rustc's `r[Deref] ->
    /// Mutable`, MIR `&mut (*r)`): the closure mutably reborrows what r points
    /// to. `None` for a capture of a non-reference place (`h[] ->
    /// UniqueImmutable`) or when the loans disagree.
    fn unique_capture_referent(&self, loans: &BTreeSet<usize>) -> Option<String> {
        let mut lenders = loans.iter().map(|&l| self.table.loan(self.body.function, l).map(|i| i.lender.clone()));
        let first = lenders.next()??;
        (first.starts_with('*') && lenders.all(|l| l.as_ref() == Some(&first))).then_some(first)
    }

    /// CR48: `lend_protocol`.
    fn lend_protocol(&self, row: usize, holder: &Endpoint, loans: &BTreeSet<usize>, lends_here: &dyn Fn(&Endpoint) -> bool) -> Option<Protocol> {
        lend_protocol(self.body, row, holder, loans, lends_here)
    }

    fn part_borrower(&self, row: usize, holder: &Endpoint, kind: LoanKind, loans: &BTreeSet<usize>, lends_here: &dyn Fn(&Endpoint) -> bool) -> String {
        part_borrower(self.body, self.table, row, holder, kind, loans, lends_here)
    }

    fn holder_phrase(&self, holder: &Endpoint, loans: &BTreeSet<usize>) -> Option<PlacePhrase> {
        let endpoint_phrase = |ep: &Endpoint| -> Option<PlacePhrase> {
            match ep {
                Endpoint::ClosureCall(_) => endpoint_callee(&self.body.model, ep).map(PlacePhrase::closure_passed_to),
                Endpoint::Place(_) => self.body.model.endpoint_column_deref(ep)
                    .and_then(|p| self.body.model.place_phrase(&p).cloned())
                    .or_else(|| endpoint_shown(&self.body.model, ep).map(PlacePhrase::code)),
                _ => endpoint_shown(&self.body.model, ep).map(PlacePhrase::code),
            }
        };
        let mut parts: Vec<PlacePhrase> = Vec::new();
        match holder {
            Endpoint::Caller => {
                parts.push(PlacePhrase::plain("the caller"));
            }
            Endpoint::Scrutinee(kind) => {
                let construct = match kind {
                    crate::facts::schema::ScrutineeKind::Match => PlacePhrase::plain("the match"),
                    crate::facts::schema::ScrutineeKind::IfLet => PlacePhrase::if_let(),
                    crate::facts::schema::ScrutineeKind::WhileLet => PlacePhrase::plain("the while let"),
                };
                parts.push(construct);
            }
            Endpoint::ClosureCall(_) => {
                let lent: BTreeSet<(Endpoint, usize)> = self.body.model.arrow_records.iter().filter(|r| r.loan.is_some_and(|l| loans.contains(&l)))
                    .filter_map(|r| match &r.arrow { Arrow::Borrow { lender, holder: k, row, .. } if k == holder => Some((lender.clone(), *row)), _ => None }).collect();
                let kept: BTreeSet<PlacePhrase> = self.body.model.arrow_records.iter()
                    .filter(|r| r.loan.is_some_and(|l| loans.contains(&l)) || matches!(&r.arrow, Arrow::Borrow { lender, row, .. } if lent.contains(&(lender.clone(), *row))))
                    .filter_map(|r| match &r.arrow {
                        Arrow::Borrow { holder: k, .. } if matches!(k, Endpoint::Place(_) | Endpoint::Static(_)) => endpoint_phrase(k),
                        _ => None,
                    }).collect();
                if let [k] = kept.into_iter().collect::<Vec<_>>().as_slice() {
                    parts.push(k.clone());
                } else {
                    parts.push(endpoint_phrase(holder)?);
                }
            }
            Endpoint::Place(p) => {
                let kept = current_holder_places(self.table, self.body.function, std::slice::from_ref(p), loans);
                for hp in kept {
                    let ep = Endpoint::Place(hp);
                    let word = self.body.model.endpoint_wording(&ep);
                    let part = self.body.model.payload_holders.get(word).cloned()
                        .or_else(|| endpoint_phrase(&ep))?;
                    if !parts.contains(&part) { parts.push(part); }
                }
            }
            Endpoint::Holders(ps) => {
                let kept = current_holder_places(self.table, self.body.function, ps, loans);
                for hp in kept {
                    let ep = Endpoint::Place(hp);
                    let word = self.body.model.endpoint_wording(&ep);
                    let part = self.body.model.payload_holders.get(word).cloned()
                        .or_else(|| endpoint_phrase(&ep))?;
                    if !parts.contains(&part) { parts.push(part); }
                }
            }
            _ => {
                let word = self.body.model.endpoint_wording(holder);
                let part = self.body.model.payload_holders.get(word).cloned()
                    .or_else(|| endpoint_phrase(holder))?;
                parts.push(part);
            }
        }
        if parts.is_empty() { return None; }
        let mut out = PlacePhrase::default();
        for (i, part) in parts.into_iter().enumerate() {
            if i > 0 { out.push_plain(" or "); }
            out.extend(part);
        }
        Some(out)
    }

    /// G1: an array element a transfer reads, as MIR's constant index names
    /// it (`a[0][0]`): the transfer's own source label (`place_wording`)
    /// for this record's source place, when the model's place label only
    /// says `a[_]`.
    fn exact_element(&self, rec: &crate::facts::draw_model::ArrowRecord) -> Option<String> {
        if !rec.place_label.as_deref().is_some_and(|l| l.contains("[_]")) { return None; }
        let at = rec.at.as_ref()?;
        let labels = self.body.model.transfers.iter().filter(|t| t.at == *at
            && t.proof.source.is_some() && t.proof.source == rec.source_place).map(|t| t.source.clone());
        // (The transfers of one source place: the element, and the parts of
        // it that travel with it, `(*b)[0]` and `(*b)[0].0`.)
        let mut all: Vec<String> = labels.collect();
        all.sort_by_key(String::len);
        let label = all.first()?.clone();
        (all.iter().all(|l| l.starts_with(&label)) && label.contains('[') && !label.contains(' ')).then_some(label)
    }

    /// A field used to build an argument moves into the aggregate.
    /// Link it to the destination phrase by its MIR operand effect.
    fn argument_part(&self, r: &crate::facts::draw_model::ArrowRecord) -> Option<PlacePhrase> {
        let effect = r.effect.as_ref()?;
        let Arrow::Move { to, .. } = &r.arrow else { return None };
        let call = to.call_at()?;
        r.destination_label.as_ref()?;
        self.body.model.transfers.iter().find(|t| t.source_side && t.proof.final_at == Some(call) && t.proof.argument.is_some()
            && t.proof.operand.is_some() && t.proof.effects.contains(effect))
            .map(|t| t.destination_phrase.clone())
    }

    /// Projected moves out of `name` on `row` (e.g. `*b`, `arr[0]`, `(opt as Some).0`),
    /// from `Cell::why` (`Why::FieldMoved`) and `ArrowRecord.projected`.
    fn projected_moves_at(&self, b: &ModelBoundary, after_cell: Option<&crate::facts::table::Cell>) -> Vec<(PlacePhrase, Option<String>, Option<crate::facts::semantics::ValueType>, bool, Option<PlacePhrase>)> {
        use crate::facts::table::Why;
        let row = b.row;
        let at = b.at;
        let is_self_fn_call = |rec: &crate::facts::draw_model::ArrowRecord| {
            matches!(&rec.arrow, Arrow::Move { from, to, .. }
                if protocol_of_endpoint(self.body, to) == Some(Protocol::Call)
                    && to.call_at().and_then(|cat| self.body.model.calls.get(&cat))
                        .and_then(|c| c.callable_place.as_ref())
                        .is_some_and(|cp| rec.source_place.as_ref() == Some(cp) || from.place() == Some(cp)))
        };
        let destination_part = |rec: &crate::facts::draw_model::ArrowRecord| {
            if let Arrow::Move { to, .. } = &rec.arrow {
                if (rec.preparing || rec.staged_binding.is_some()) && to.place().is_some() {
                    return Some(PlacePhrase::lead("the value being prepared for ", self.body.model.endpoint_phrase(to)));
                }
            }
            self.argument_part(rec)
        };
        let mut out = Vec::new();
        if let Some(cell) = after_cell {
            for w in &cell.why {
                if let Why::FieldMoved { place, field, to } = w {
                    let dest = (!to.is_empty()).then(|| to.clone());
                    let record = self.body.model.arrow_records.iter().filter(|r| r.at == at && at.is_some())
                        .find(|r| r.source_place.as_ref() == Some(place));
                    if let Some(effect) = record.and_then(|r| r.effect.as_ref()) { self.stated_effects.borrow_mut().push(effect.clone()); }
                    let label = record.and_then(|r| payload_source_phrase(self.body, &r.arrow)
                        .or_else(|| self.exact_element(r).map(PlacePhrase::code))
                        .or_else(|| r.place_words.clone()))
                        .unwrap_or_else(|| PlacePhrase::code(field.clone()));
                    let called_as_fn = record.is_some_and(is_self_fn_call) || self.body.model.arrow_records.iter()
                        .any(|r| arrow_row(&r.arrow) == row
                            && (r.source_place.as_ref() == Some(place) || matches!(&r.arrow, Arrow::Move { from, .. } if from.place() == Some(place)))
                            && is_self_fn_call(r));
                    if !out.iter().any(|(f, _, _, _, _)| f == &label) {
                        out.push((label, dest, record.and_then(|r| r.value_type).or_else(|| self.table.column_value_type(self.body.function, place)), called_as_fn, record.and_then(destination_part)));
                    }
                }
            }
        }
        for rec in &self.body.model.arrow_records {
            if arrow_row(&rec.arrow) != row || self.body.model.source_is_part(rec, self.column_key().places) != Some(true) { continue; }
            if rec.payload_label.is_some() && (rec.at != at || at.is_none()) { continue; }
            let Arrow::Move { to, .. } = &rec.arrow else { continue };
            // (As the student writes it: a variant's part by its payload, when
            // every occurrence agrees, `place_wording`'s words else.)
            let Some(display) = payload_source_phrase(self.body, &rec.arrow)
                .or_else(|| self.exact_element(rec).map(PlacePhrase::code))
                .or_else(|| rec.place_words.clone()) else { continue };
            if !out.iter().any(|(f, _, _, _, _)| *f == display) {
                if let Some(effect) = &rec.effect { self.stated_effects.borrow_mut().push(effect.clone()); }
                let dest = if to.is_caller() { Some("<return>".to_owned()) } else { endpoint_destination(&self.body.model, to) };
                out.push((display, dest, rec.value_type, is_self_fn_call(rec), destination_part(rec)));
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
        b.at.is_some_and(|at| alternative_move_at(self.body, at))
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
        let mut chain = false;
        for arm in pb.arms.iter().filter(|a| a.leaves.is_empty()) {
            let raw_label = labels.get(arm.index)?;
            let label = hm::escape_tooltip_name(raw_label);
            // ("the X path", D71.3's words for an `if` with no `else`.)
            let the_path = hm::the_arm_path(raw_label, hm::escape_tooltip_name);
            let chain_failure = crate::svg_generator::data::no_else_case(raw_label) == Some(CHAIN_FAILURE);
            chain |= chain_failure;
            let on = |b: &&ModelBoundary| arm.legs.contains(&b.leg);
            // (A move on a branch nested in the arm happens on some of the
            // arm's paths only: no single cause for the arm, say less.)
            let depth = |leg: &Leg| leg.len();
            let own = arm.legs.iter().map(|l| depth(l)).min()?;
            if self.place.boundaries.iter().filter(on).any(|b| b.effects.contains(&Fx::Move) && depth(&b.leg) > own) { return None; }
            let mut moves: Vec<String> = Vec::new();
            for mb in self.place.boundaries.iter().filter(on).filter(|b| b.effects.contains(&Fx::Move)) {
                let after = self.cell_after_at(&mb.leg, mb.row).and_then(|o| o.cell.ok());
                // (N4: one of several alternatives, an or-pattern's, moves it.)
                let was = if self.alternative_move(mb) { "may have been" } else { "was" };
                for (part, dest, _, called_as_fn, argument_part) in self.projected_moves_at(mb, after) {
                    if called_as_fn {
                        moves.push(format!("{} {was} moved into the call {} at L{}", part.to_html(), styled_name_html(&format!("{}()", part.to_plain())), crate::row_space::shown_line(mb.row)));
                    } else {
                        let to = dest.filter(|d| d != "<return>").map_or_else(|| "the caller".to_owned(), |d| styled_name_html(&d));
                        let destination = argument_part.map_or(to, |p| p.to_html());
                        moves.push(format!("{} {was} moved to {destination} at L{}", part.to_html(), crate::row_space::shown_line(mb.row)));
                    }
                }
            }
            // (fx8: a move of this place inside the branch, before any arm is
            // chosen, that a path into this arm runs after: a let-chain's
            // binding moves a payload when the first test passes, and the
            // else arm is entered when a later test fails.)
            let moved_before: Option<usize> = (moves.is_empty()).then(|| {
                let (fork, join) = self.body.branches.get(&key).copied().unwrap_or((None, None));
                let fork_at = self.body.model.branch_forks.get(&key).copied();
                let join_at = self.body.model.branch_joins.get(&key).copied();
                let region = self.body.before_arm.get(&(key.clone(), arm.index))?;
                self.place.boundaries.iter().filter(|b| b.effects.contains(&Fx::Move) && match (b.at, fork_at) {
                    (Some(at), Some(f)) => self.body.model.exec_order.acyclic_reaches(f, at)
                        && join_at.map_or(true, |j| self.body.model.exec_order.acyclic_reaches(at, j)),
                    _ => Some(b.row) >= fork && Some(b.row) <= join.or(Some(usize::MAX)),
                })
                    .find(|b| b.at.is_some_and(|at| region.contains(&at.block))).map(|b| b.row)
            }).flatten();
            if let Some(row) = moved_before.filter(|_| !self.body.fieldless_arms.contains(&(key.clone(), arm.index))) {
                let line = crate::row_space::shown_line(row);
                causes.push(if chain_failure {
                    format!("rust checks for a partial move from {n} at L{line} even if a later test fails")
                } else {
                    format!("on {the_path}, {n} may already have been partly moved out at L{line}: some routes into this path run after that move")
                });
            } else if !moves.is_empty() {
                moved_on += 1;
                causes.push(format!("on {the_path}, {}", moves.join(" and ")));
            } else if self.body.fieldless_arms.contains(&(key.clone(), arm.index)) {
                causes.push(format!("on {the_path}, nothing was moved out of {n}: {label} carries no payload"));
            } else {
                let copies: Vec<(String, Option<PlacePhrase>)> = self.place.boundaries.iter().filter(on).filter(|b| b.effects.contains(&Fx::Copy))
                    .flat_map(|b| self.arrows_at(b.row).filter_map(|a| match a {
                        Arrow::Copy { from, to, .. } if self.body.model.endpoint_is(from, self.place) => Some((endpoint_destination(&self.body.model, to)?, payload_source_phrase(self.body, a))),
                        _ => None,
                    })).collect();
                causes.push(match copies.first() {
                    Some((to, Some(part))) => format!("on {the_path}, {} got a copy of {} and nothing was moved out of {n}",
                        styled_name_html(to), part.to_html()),
                    Some((to, None)) => format!("on {the_path}, {} got a copy and nothing was moved out of {n}", styled_name_html(to)),
                    None => format!("on {the_path}, nothing was moved out of {n}"),
                });
            }
        }
        (moved_on > 0 && causes.len() > moved_on).then(|| {
            for cause in causes.iter_mut().take(if chain { usize::MAX } else { 1 }) {
                cause.replace_range(..1, &cause[..1].to_ascii_uppercase());
            }
            let text = causes.join(if chain { ". " } else { "; " });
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
    fn drops_nothing_after_join(&self, branch: Option<&BranchId>, row: usize, runtime: bool) -> bool {
        let Some(lane) = branch.and_then(|key| self.place.plan.branches.get(key)?.lane.clone()) else { return false };
        let (local, name) = (self.column_key().local(), self.rap.name());
        let here: Vec<&ModelBoundary> = self.place.boundaries.iter().filter(|o| o.row == row && o.after_join.as_ref() == Some(&lane)).collect();
        let nothing = |o: &&ModelBoundary| self.body.drops.how(local, name, o).or_else(|| self.body.drops.end(local, name, o.at)
            .and_then(|e| (e.effect == crate::facts::ScopeDrop::Empty).then_some(DropHow::NothingToDrop))) == Some(DropHow::NothingToDrop);
        if !here.is_empty() { return here.iter().any(nothing); }
        runtime && self.next_end_drops_nothing(branch, row)
    }

    /// Whether the place's first boundaries after the join at `row` (on the
    /// join's lane) are scope ends or drops, every one of which drops
    /// nothing: no path out of the join reaches them holding a resource.
    fn next_end_drops_nothing(&self, branch: Option<&BranchId>, row: usize) -> bool {
        let Some(lane) = branch.and_then(|key| self.place.plan.branches.get(key)?.lane.clone()) else { return false };
        let (local, name) = (self.column_key().local(), self.rap.name());
        let lane_at = |o: &ModelBoundary| crate::facts::draw_model::lane_of(&self.place.plan.branches, &o.leg, o.row, true);
        let join_at = branch.and_then(|key| self.body.model.branch_joins.get(key).copied());
        let after = |o: &&ModelBoundary| o.after_join.is_none() && lane_at(o) == lane
            && match (join_at, self.body.model.boundary_pos(o)) {
                (Some(j), Some(p)) => o.row != row && self.body.model.exec_order.acyclic_reaches(j, p),
                _ => o.row > row,
            };
        let Some(first) = self.place.boundaries.iter().filter(after)
            .min_by_key(|o| (self.body.model.boundary_pos(o).map_or((u32::MAX, usize::MAX), |p| self.body.model.exec_order.location_key(p.at)), o.row))
            .map(|o| o.row) else { return false };
        let next: Vec<&ModelBoundary> = self.place.boundaries.iter().filter(after).filter(|o| o.row == first).collect();
        // (Every drop there drops nothing: not where a path that left the
        // join's lane, a `break` that moved the place, has its own drop on
        // that row.)
        let hows: BTreeSet<DropHow> = next.iter().filter(|o| o.effects.contains(&Fx::Drop) || o.effects.contains(&Fx::ScopeEnd))
            .filter_map(|o| self.body.drops.how(local, name, o).or_else(|| self.body.drops.end(local, name, o.at).and_then(|e| match e.effect {
                crate::facts::ScopeDrop::Empty => Some(DropHow::NothingToDrop),
                effect if effect.runs() => Some(DropHow::Drops),
                _ => None,
            }))).collect();
        next.iter().all(|o| matches!(o.structure, "cleanup" | "fn_exit") && o.effects.iter().all(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead)))
            && hows == BTreeSet::from([DropHow::NothingToDrop])
    }

    fn join_meta(&self, at: Option<Location>) -> LineMeta {
        let mut meta = LineMeta::default();
        if let (Some(at), [place]) = (at, self.column_key().places) {
            if let Some(path) = text_claims::Binding::fields(place) {
                meta.tokens.push(text_claims::Binding::Join(at, path).token(self.body, place.local, self.rap.name()));
            }
        }
        meta
    }

    /// Join text has one producer for structural and deferred bindings.
    fn join_title(&self, branch: Option<rustc_hir::HirId>, row: usize, before: Option<&Permission>) -> String {
        use crate::facts::table::Init;
        use crate::svg_generator::hover_messages as hm;
        let name = self.rap.name();
        let n = styled_name_html(name);
        let join_info = branch.and_then(|branch| self.table.join_cell(self.body.function.body, branch, self.column_key().places));
        if let Some(jc) = join_info {
            let cell = &jc.cell;
            // At a replacement join, the incoming state describes the old
            // value only. The same mark also reports the subsequent store.
            if cell.init == Init::Maybe && cell.cause == Some(EmptyCause::Moved)
                && branch.and_then(|id| self.body.model.branch_joins.get(&crate::facts::draw_model::branch_key(id)))
                    .is_some_and(|&at| self.place.boundaries.iter().any(|b| b.row == row && b.reassigned_value
                        && b.effects.contains(&Fx::Init) && self.body.model.boundary_pos(b).is_some_and(|p|
                            self.body.model.exec_order.acyclic_reaches(SegmentPoint::Before(at), p)))) {
                return format!("The previous value of {n} may have been moved out before this assignment");
            }
            if cell.init == Init::Own && !titles::has_partial_move(cell) {
                // (intG2, D37.3: where the place's scope end after the join
                // is stated in this join's dot and drops nothing, no payload
                // being left on any path that reaches it (`None`), the join
                // says what it holds without the type's "resource".)
                let drops_nothing = self.drops_nothing_after_join(branch.map(crate::facts::draw_model::branch_key).as_ref(), row, jc.runtime_init == Some(Init::Own));
                let what = if self.rap.is_ref() {
                    if self.rap.is_mutref() { "a mutable reference" } else { "a shared reference" }
                } else if self.rap.holds_value() || drops_nothing { "a value" } else { "a resource" };
                let inner = branch.and_then(|b| self.body.model.branch_joins.get(&crate::facts::draw_model::branch_key(b)))
                    .is_some_and(|at| self.body.model.branch_joins.iter().any(|(other, then)|
                        self.body.branches.get(other).is_some_and(|&(_, join)| join == Some(row))
                        && self.body.model.exec_order.strictly_acyclic_reaches(*at, *then)));
                let mut text = if inner && jc.runtime_init == Some(Init::Own) {
                    format!("On every path reaching this inner join, {n} holds {what}")
                } else if jc.runtime_init == Some(Init::Own) {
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
                // (vfix14b NC8: the join's cell is the place's state where
                // the paths meet. A store into the place later on the same
                // row, `t = if c { (r, 2) } else { … };` writing the joined
                // value into `t` after the join, replaces that reference:
                // its being unused is about the value overwritten, not the
                // one this dot shows.)
                let join_at = branch.and_then(|b| self.body.model.branch_joins.get(&crate::facts::draw_model::branch_key(b)).copied());
                let overwritten_on_row = join_at.is_some_and(|j| self.place.boundaries.iter()
                    .filter(|o| o.row == row && o.effects.contains(&Fx::Init))
                    .filter_map(|o| self.body.model.boundary_pos(o))
                    .any(|p| self.body.model.exec_order.acyclic_reaches(SegmentPoint::Before(j), p)));
                if self.rap.is_ref() && cell.reference_live() == Some(false) && !overwritten_on_row {
                    text.push_str(". The reference is no longer used here; its slot is still initialized");
                }
                text
            } else if !self.rap.is_ref() && cell.init == Init::Maybe && cell.cause == Some(EmptyCause::Moved)
                && before.is_some_and(has_value)
                && !self.place.legs.values().flatten().any(|iv| iv.from == row && iv.to > row && iv.state.init == crate::facts::table::Init::Own)
            {
                // (mf7, Join R2: why the paths differ, from the join's own
                // changes. A move in the conditional's test or scrutinee
                // happens before any arm is chosen, never "in a branch"; a
                // path that moved the old value and gave a new one leaves no
                // arm that "didn't move it".)
                let change = &jc.change;
                let by_cond = change.test_moved.then(|| branch.and_then(|b| self.body.branch_keywords.get(&b).copied())).flatten();
                // Only this return expression consumes the value. A
                // sibling arm can still use it after the enclosing if.
                if change.moved && !change.replaces_moved && !change.test_moved
                    && branch.and_then(|b| self.body.model.branch_joins.get(&crate::facts::draw_model::branch_key(b)))
                        .is_some_and(|at| self.body.model.exit_points.iter().any(|exit|
                            exit.kind == crate::facts::exits::ExitKind::Return && exit.own.contains(at))) {
                    return format!("Within this return expression, a branch may move {n}, so it can't be used after this join");
                }
                if change.test_moved || change.replaces_moved {
                    let reassigned = cell.reassigned;
                    hm::event_dot_branch_merge_replaced_or_moved(name, (!self.rap.drops_nothing()).then(|| noun(self.rap)), self.rap.is_mut(), reassigned, by_cond,
                        change.moves_on_all_paths && !change.test_moved, &self.rap.drop_note())
                } else {
                    // (gd2, D18: else what the incoming paths did: an arm's
                    // move or one above the branches; every arm's or not.)
                    // (D41: "if a panic unwinds before the assignment…" is an
                    // unwind note, off unless `RV_UNWIND_NOTES=1`.)
                    let mut cell = cell.clone();
                    cell.unwind_before_write &= unwind_notes();
                    // (r57k4 C1: where the scope end after the join drops
                    // nothing, every path into it having moved what needs
                    // dropping (`Err(self)` in one arm, both fields in the
                    // other), no "if the branch that ran didn't move it
                    // … it is dropped there": that path doesn't exist.)
                    let nothing_after = self.next_end_drops_nothing(branch.map(crate::facts::draw_model::branch_key).as_ref(), row);
                    // (r57k4 C068: a field whose whole binding was moved, `eat(m)`
                    // for `m.a`: rustc rejects assigning the field alone
                    // (E0382, "assign to part of moved value"); only a new
                    // value for the binding makes it usable again.)
                    let whole_moved = self.binding_of_field().filter(|_| self.column_key().places.iter().all(|p| !p.projection.is_empty()))
                        .filter(|_| branch.is_some_and(|b| {
                            let roots: Vec<PlaceId> = self.column_key().places.iter().map(|p| PlaceId::local(p.local)).collect();
                            self.table.join_cell(self.body.function.body, b, &roots)
                                .is_some_and(|root| matches!(root.cell.init, Init::Maybe | Init::Moved))
                        }));
                    // A folded row can move the entire value on one
                    // arm and only a field on another. At that join the
                    // whole value isn't available on both paths.
                    if change.moved && self.body.model.transfer_inventory.iter().any(|i| i.how == "move"
                        && i.row == row && matches!(&i.id.slot, crate::facts::effects::EffectSlot::Place(p)
                            if self.column_key().places.iter().any(|root| root != p && root.contains(p)))) {
                        cell.unnamed_maybe = true;
                    }
                    hm::event_dot_branch_merge_move_on_paths(name, (!self.rap.drops_nothing() && !nothing_after).then(|| noun(self.rap)), self.rap.is_mut(), &self.rap.drop_note(), None, Some(&cell),
                        change.moved, change.moves_on_all_paths, whole_moved.as_deref())
                }
            } else if cell.init == Init::Maybe && cell.cause == Some(EmptyCause::Unassigned) && jc.runtime_init == Some(Init::Own)
                && !self.rap.is_ref() && !titles::has_partial_move(cell) {
                // (txfix16: as the strokes say it, lfM R2: every path that
                // runs reaches the join assigned, only the borrow checker's
                // path that never runs, an irrefutable `if let`'s else edge,
                // leaves it unassigned: never "hasn't been assigned on every
                // path".)
                hm::state_imaginary_unassigned(name)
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

    /// lfQ, D82.3: why the place holds what it holds where a test's false
    /// path goes on (`ModelBoundary::cond_why`): the test moved it, lent it
    /// to a call, or gave the reference a new referent before it turned out
    /// false. A new referent is said only where the place may refer to what
    /// it referred to before too (the place's value-flow contents there),
    /// with the referents it can have.
    fn cond_why_lines(&self, b: &ModelBoundary) -> Vec<String> {
        use crate::facts::draw_model::CondPathKind as K;
        use crate::svg_generator::data::{ChainUse, FailPath};
        use crate::svg_generator::hover_messages as hm;
        let Some(cw) = &b.cond_why else { return Vec::new() };
        let name = self.rap.name();
        let n = styled_name_html(name);
        let kind = cw.path.unwrap_or(K::Guard);
        let line = *self.source_to_panel.get(&cw.guard_row).unwrap_or(&cw.guard_row);
        let cond = if kind == K::Guard { format!("the guard on line {line}") } else { "the condition".to_owned() };
        let mut out = Vec::new();
        // (Each loan a guard took of this place, if it ran: the place's own
        // call as its receiver, or a callee's, which a mutable loan lets
        // change it. Skip if this row's `Note` annotation already emits a
        // `ChainFailUse` for the same `fail` path covering every `cw.uses`
        // entry, avoiding duplicate reversed-order bullets.)
        if !cw.uses.is_empty() {
            let fail = match kind { K::Guard => FailPath::Guard(line), K::NoElse => FailPath::NoElse, K::Else | K::While => FailPath::Else };
            let own_account = b.structure == "break_jump" || b.merge;
            let covered_by_note = !own_account && self.annotations(b.row, AnnKind::Note).iter().any(|ann| {
                ann.ingredients.iter().any(|ing| matches!(ing, Ingredient::Note(BodyNote::ChainFailUse { uses: note_uses, path, .. })
                    if *path == fail && cw.uses.iter().all(|(mutable, to)| {
                        note_uses.iter().any(|u| u.mutable == *mutable && match to {
                            None => u.call_receiver,
                            Some(callee) => u.to == *callee,
                        })
                    })))
            });
            if !covered_by_note {
                let uses: Vec<ChainUse> = cw.uses.iter().map(|(mutable, to)| ChainUse {
                    to: to.clone().unwrap_or_default(), mutable: *mutable, binding: false, changes: *mutable && to.is_some(), call_receiver: to.is_none(), definite: false,
                }).collect();
                out.push(hm::event_dot_chain_fail_use(name, &uses, false, fail, self.rap.is_ref(), self.rap.points_to_copy()));
            }
        }
        let (then, here) = match kind {
            K::Guard => ("matching goes on with the later arms", "here".to_owned()),
            K::Else => ("the else branch runs", "here".to_owned()),
            K::NoElse => ("the body is skipped", format!("after the {}", styled_name_html("if"))),
            K::While => ("the while loop ends", "after the loop".to_owned()),
        };
        if !cw.moved_to.is_empty() {
            // (A closure called by value, `f()`, is moved into its own call.)
            let to: Vec<String> = cw.moved_to.iter().filter(|t| !t.starts_with('<') && *t != name).map(|t| styled_name_html(t)).collect();
            let to = if !to.is_empty() { format!(" to {}", and_list(&to)) }
                else if cw.moved_to.iter().any(|t| t == name) { " into its own call".to_owned() } else { String::new() };
            out.push(format!("If {cond} fails, {then}. Rust checks for a possible move of {n}{to} during {cond}, so {n} can't be used {here}"));
        }
        if let Some((rhs, lenders)) = &cw.repoint {
            // (Where the false path goes on, the referents it can have, up
            // to the place's next new value: those of the test's new loans
            // (by their lenders' locals), then the rest, which it referred
            // to before. With no other, every way here assigned it.)
            let b_pos = self.body.model.boundary_pos(b);
            let next = self.place.boundaries.iter().filter(|o| o.leg == b.leg
                    && match (b_pos, self.body.model.boundary_pos(o)) {
                        (Some(bp), Some(op)) => o.row != b.row && self.body.model.exec_order.strictly_acyclic_reaches(bp, op),
                        _ => o.row > b.row,
                    }
                    && o.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Repoint)))
                .min_by_key(|o| (self.body.model.boundary_pos(o).map_or(crate::facts::exec::ExecKey::MAX, |p| self.body.model.exec_order.key(p)), o.row))
                .map(|o| o.row).unwrap_or(usize::MAX);
            // (A row's contents can hold one incoming path's only, the
            // entry row's: their union up to the next new value.)
            let targets: Vec<crate::facts::draw_model::ReferenceTarget> = (b.row..(b.row + 8).min(next))
                .filter_map(|row| reference_contents_at(self.place, &b.leg, row).flatten()).flatten().cloned().collect();
            let (new, old): (Vec<_>, Vec<_>) = targets.into_iter().partition(|t| !t.constant && lenders.contains(&t.place.local));
            // (agg3: a parameter's referent is named by the parameter's
            // place, `*t`, as written: "q points to *t or to *s".)
            let named = |targets: Vec<crate::facts::draw_model::ReferenceTarget>| titles::reference_target_labels(
                &targets.into_iter().map(|mut t| { t.caller = false; t }).collect::<Vec<_>>());
            let (new, old) = (named(new), named(old));
            let list = |labels: Vec<&String>| {
                let list: Vec<String> = labels.into_iter().map(|l| format!("to {l}")).collect();
                match list.as_slice() {
                    [init @ .., last] if !init.is_empty() => format!("{} or {last}", init.join(", ")),
                    _ => list.concat(),
                }
            };
            let assigned = rhs.as_ref().map_or_else(|| format!("assigns a new reference to {n}"), |r| format!("assigns {} to {n}", styled_name_html(r)));
            if !new.is_empty() && old.is_empty() {
                let list = list(new.iter().collect());
                let reached = match kind {
                    K::Guard => "this arm is reached",
                    K::Else => "the else branch runs",
                    K::NoElse => "the body is skipped",
                    K::While => "the while loop ends",
                };
                // (sp4, C1222/C1224: a guard's later arm is also reached, for
                // the borrow checker, by MIR's `falseEdge` past the guard (its
                // imaginary target): on that path the place keeps the reference
                // it held before, which it holds a value of here.)
                let held_before = kind == K::Guard && self.place.observations.values().flatten().filter(|o| o.row < cw.guard_row)
                    .max_by_key(|o| o.row).and_then(|o| o.state.as_ref()).is_some_and(|s| s.has_value());
                if held_before {
                    out.push(format!("{n} was assigned a new reference: {reached} at runtime only after {cond} {assigned} and turns out false, so {here} {n} points {list}. The borrow checker also checks this arm on a path that skips the guard, on which {n} still holds the reference it held before"));
                } else {
                    out.push(format!("{n} was assigned a new reference: {reached} only after {cond} {assigned} and turns out false, so {here} {n} points {list}"));
                }
            } else if !new.is_empty() {
                let list = list(new.iter().chain(&old).collect());
                let lead = format!("{n} may have been assigned a new reference: when {cond} {assigned} and then turns out false");
                out.push(match kind {
                    K::Guard => format!("{lead}, {then} after that assignment, so here {n} points {list} (the borrow checker counts every later arm as one that may run after a failed guard)"),
                    K::NoElse => format!("{lead}, {then} but the assignment has happened, so {here} {n} points {list}"),
                    K::Else => format!("{lead}, {then} after that assignment, so here {n} points {list}"),
                    K::While => format!("{lead}, {then} after that assignment, so {here} {n} points {list}"),
                });
            }
        }
        out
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
        let cell = cell.filter(|c| merged.as_ref().is_none_or(|m| crate::facts::permission::Drawn::of(Ok(c)).permission().init == m.init));
        // (fubatch4 item 5: a `while let` scrutinee's temporary is dropped
        // on the test's false edge and at each pass's end before those edges
        // meet the `break`s, which dropped it before they jumped. The merged
        // cell is the state after every one of those drops, while this mark
        // also states the drop this row runs: "unassigned here" beside "is
        // dropped here" says both of one moment. Say which paths still hold
        // it up to the drop here, then the state after it.)
        let unassigned = cell.map(|c| c.init == Init::Unassigned).unwrap_or_else(|| merged.as_ref().is_some_and(|m| m.init == crate::facts::table::Init::Unassigned));
        let drops_here = self.place.boundaries.iter().any(|o| o.row == b.row && (o.leg == b.leg || b.leg.starts_with(&o.leg) || o.leg.starts_with(&b.leg))
            && o.effects.iter().any(|e| matches!(e, Fx::TempDrop | Fx::Drop)));
        let breaks_arrive = b.looped_exit.is_some_and(|lp| lp.own_break)
            || self.place.boundaries.iter().any(|o| o.structure == "break_jump" && o.jumps_to == Some(b.row));
        if unassigned && drops_here && breaks_arrive {
            let text = self.merge_exits_suffix(b, format!(
                "On the paths that drop it here, {n} holds its {res} until this point. Paths that leave the loop through a `break` no longer hold it when they arrive"));
            return format!("{}. After this point the borrow checker considers {n} unassigned; it cannot be used", text.trim_end_matches('.'));
        }
        let text = match (cell, merged) {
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
                (crate::facts::table::Init::Maybe, _) => { let _ = before; hm::state_maybe(name, b.merge_cause) }
                (crate::facts::table::Init::Own, false) if b.imaginary && (m.shared || m.mutable) => format!(
                    "As the borrow checker sees it, {n} may still be {} borrowed here: it also checks a way into this arm through an earlier arm's guard",
                    if m.mutable { "mutably" } else { "immutably" }),
                (crate::facts::table::Init::Own, false) if b.entry && (m.shared || m.mutable) => format!(
                    "On at least one of the paths into this branch, {n} is still {} borrowed, so the borrow checker treats {n} as borrowed here",
                    if m.mutable { "mutably" } else { "immutably" }),
                (crate::facts::table::Init::Own, false) => format!("On every path that reaches this point, {n} holds its {res}"),
                (crate::facts::table::Init::Moved, _) => format!("{n}'s value was moved out on every path that reaches this point"),
                (crate::facts::table::Init::Unassigned, _) => format!("The borrow checker considers {n} unassigned here; it cannot be used here"),
                _ => format!("Part of {n} may have been moved out on a path that reaches this point, so {n} can't be used as a whole"),
            },
            // (Nothing goes on from it: no state to state, and no reason.)
            (None, None) => return hm::event_dot_branch_merge_conditional_ends(),
        };
        self.merge_exits_suffix(b, text)
    }

    /// The part of a break target's join title that says where the paths
    /// that meet there come from (`merge_title`).
    fn merge_exits_suffix(&self, b: &ModelBoundary, mut text: String) -> String {
        let n = styled_name_html(self.rap.name());
        if b.entry && !b.imaginary {
            text = format!("{}. This branch is entered from more than one place, and the paths leave {n} in different states", text.trim_end_matches('.'));
        }
        let breaks: Vec<String> = self.place.boundaries.iter().filter(|o| o.structure == "break_jump" && o.jumps_to == Some(b.row))
            .map(|o| format!("L{}", crate::row_space::shown_line(o.row))).collect::<BTreeSet<_>>().into_iter().collect();
        // (txfix6 item 3: a loop with a written exit that leaves it for
        // somewhere else, `break 'search` or a `return`, has paths that
        // never arrive here: only the ones that leave by the loop's own test
        // meet here, and a `loop`'s join says nothing of which.)
        let elsewhere = b.looped_exit.is_some_and(|lp| lp.exits_elsewhere);
        if breaks.is_empty() && b.branch.is_some() {
            match b.looped_exit {
                // (A `break` of the loop itself arrives here too.)
                Some(lp) if lp.exits_elsewhere => if let Some(how) = lp.test_exit {
                    let by_break = if lp.own_break { " or through its `break`" } else { "" };
                    text = format!("{}. This is where the paths that leave the loop {how}{by_break} meet", text.trim_end_matches('.'));
                },
                Some(_) => text = format!("{}. This is where the paths that leave the loop meet", text.trim_end_matches('.')),
                None => {}
            }
        }
        if !breaks.is_empty() {
            // (txfix25 C017: several `break`s are several paths, each
            // through one of them; no path goes through two.)
            let (path, reaches) = match breaks.as_slice() {
                [one] => (format!("the path through the `break` at {one}"), "reaches"),
                [init @ .., last] => (format!("the paths through the `break`s at {} and {last}", init.join(", ")), "each reach"),
                [] => unreachable!(),
            };
            let head = b.looped_exit.is_some_and(|lp| breaks.contains(&format!("L{}", crate::row_space::shown_line(lp.head))));
            text = if head && breaks.len() == 1 {
                format!("{}. The path that leaves the loop at its head reaches this point without running the loop's body", text.trim_end_matches('.'))
            } else if b.looped_exit.is_some() && !elsewhere {
                format!("{}. This is where the loop's exits meet: {path} {reaches} this point without running the code in between", text.trim_end_matches('.'))
            } else {
                format!("{}. {}{} {reaches} this point without running the code in between", text.trim_end_matches('.'), path[..1].to_uppercase(), &path[1..])
            };
        }
        text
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

/// txfix14: a store into a union's field, `d.a = 3`: the fields share the
/// union's storage, so the store overwrites the union's contents in place.
/// No drop runs (a union's fields have no drop glue, and the union's own
/// `Drop` runs only when the whole union is dropped or reassigned).
fn union_field_assigned_title(name: &str, part: &str) -> String {
    let n = styled_name_html(name);
    format!("{} is assigned a new value. A union's fields share one storage, so this overwrites what {n} holds in place; nothing is dropped", styled_name_html(part))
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

/// True when `source_line` has a meaningful ownership/borrow effect or
/// variable/return/move arrow (excluding bare `Copy` into an operator/predicate
/// like `if i < 3 { continue; }`).
fn line_has_active_branch_effect(
    body: &SingleBody,
    places: &[&crate::facts::draw_model::PlaceModel],
    source_line: usize,
) -> bool {
    let has_boundary_fx = places.iter().any(|p| {
        p.boundaries.iter().any(|b| {
            b.row == source_line
                && b.effects
                    .iter()
                    .any(|fx| !matches!(fx, Fx::Copy | Fx::StorageDead))
        })
    });
    if has_boundary_fx {
        return true;
    }
    body.model.arrows.iter().any(|a| {
        arrow_row(a) == source_line
            && match a {
                Arrow::Copy { to, .. } => matches!(
                    to,
                    Endpoint::Place(_) | Endpoint::Temporary(_) | Endpoint::Caller
                ),
                Arrow::Move { .. }
                | Arrow::Borrow { .. }
                | Arrow::Release { .. }
                | Arrow::Return { .. } => true,
            }
    })
}

/// Source-line `(fork, join)` pairs for every collapsed (one-line) branch in
/// `BODIES` that draws a diamond (`why == "no rows for its arms"` and at least
/// one drawn place has an effect or arrow on that line). Used by
/// `svg_generation::insert_blank_rows` to reserve diamond/header space without
/// reading 2.x walk events.
pub(crate) fn collapsed_branches(vd: &VisualizationData, bodies: &[SingleBody]) -> Vec<(usize, usize)> {
        // (Lines from the graph leave and meet on their dots: they need no room.)
        if crate::facts::graph_lines::enabled() { return Vec::new(); }
        let mut out: Vec<(usize, usize)> = Vec::new();
        for body in bodies.iter() {
            let places: Vec<&crate::facts::draw_model::PlaceModel> = vd
                .timelines
                .iter()
                .filter(|(_, tl)| !tl.resource_access_point.is_fn())
                .filter(|(hash, _)| {
                    vd.fn_source_lines
                        .get(hash)
                        .is_some_and(|s| s.body == body.function.body)
                })
                .filter_map(|(hash, _)| {
                    body.model
                        .column_place(
                            vd.column_places.get(hash).map_or(&[], Vec::as_slice),
                            vd.synthetic_places.get(hash),
                        )
                        .map(|(p, _)| p)
                })
                .collect();
            if places.is_empty() {
                continue;
            }
            for (bid, &(fork, join)) in &body.branches {
                if let (Some(fork), Some(join)) = (fork, join) {
                    let is_one_line_diamond = places.iter().any(|p| {
                        p.plan.branches.get(bid).is_some_and(|pb| {
                            pb.base_why == "no rows for its arms"
                                && pb.split == Some(fork)
                                && pb.join == Some(join)
                        })
                    });
                    if is_one_line_diamond
                        && line_has_active_branch_effect(body, &places, fork)
                    {
                        out.push((fork, join));
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
}

/// Extra blank rows needed below `source_line` for a spread one-line
/// conditional whose arms disagree (Q1) or whose arrows overlap horizontally
/// (`#1187`, `#1264`), reserved in addition to the collapsed diamond's blank
/// row below. Stacked arrow lane rows are computed separately from the exact
/// arrows `model_arrow_events` draws (`timeline_panel::plan_arrow_stack_rows`).
pub(crate) fn line_arm_gap_rows(vd: &VisualizationData, source_line: usize, bodies: &[SingleBody]) -> usize {
        if crate::facts::graph_lines::enabled() { return 0; }
        // (Only a branch that begins and ends on this line can need rows.)
        let on_line = |b: &SingleBody| b.branches.values().any(|&(fork, join)| fork == Some(source_line) && join == Some(source_line));
        if bodies.iter().any(|b| b.fn_line == source_line) || !bodies.iter().any(on_line) {
            return 0;
        }
        let body_cols = BodyColumns::from_registration(vd);

        let mut var_arrows: Vec<(u64, u64)> = Vec::new();
        let mut collapsed_count = 0usize;
        let mut collapsed_disagrees = false;

        for body in bodies.iter() {
            let body_places: Vec<&crate::facts::draw_model::PlaceModel> = vd
                .timelines
                .iter()
                .filter(|(_, tl)| !tl.resource_access_point.is_fn())
                .filter(|(hash, _)| {
                    vd.fn_source_lines
                        .get(hash)
                        .is_some_and(|s| s.body == body.function.body)
                })
                .filter_map(|(hash, _)| {
                    body.model
                        .column_place(
                            vd.column_places.get(hash).map_or(&[], Vec::as_slice),
                            vd.synthetic_places.get(hash),
                        )
                        .map(|(p, _)| p)
                })
                .collect();
            let active_on_line = line_has_active_branch_effect(body, &body_places, source_line);
            let collapsed_here: Vec<&BranchId> = if active_on_line {
                body.branches
                    .iter()
                    .filter_map(|(bid, &(fork, join))| {
                        let (Some(f), Some(j)) = (fork, join) else {
                            return None;
                        };
                        (f == source_line
                            && j == source_line
                            && body_places.iter().any(|p| {
                                p.plan
                                    .branches
                                    .get(bid)
                                    .is_some_and(|pb| pb.base_why == "no rows for its arms")
                            }))
                        .then_some(bid)
                    })
                    .collect()
            } else {
                Vec::new()
            };
            if collapsed_here.is_empty() {
                continue;
            }
            collapsed_count += collapsed_here.len();
            if body_places.iter().any(|place| {
                collapsed_here.iter().any(|bid| {
                    place.plan.branches.get(*bid).is_some_and(|pb| {
                        pb.arms.windows(2).any(|w| w[0].exit != w[1].exit)
                    })
                })
            }) {
                collapsed_disagrees = true;
            }
            let resolve_ep = |ep: &Endpoint| -> Option<u64> {
                match ep {
                    Endpoint::Place(_) | Endpoint::Temporary(_) => {
                        let p = body.model.endpoint_column_deref(ep)?;
                        body_cols
                            .column_for_place(body.function.body, &p)
                            .or_else(|| body_cols.unique_temp_root(body.function.body, p.local))
                            .map(|r| *r.hash())
                    }
                    Endpoint::Static(def) => body_cols
                        .statics
                        .get(&(body.function.body, *def))
                        .map(|r| *r.hash()),
                    _ => None,
                }
            };
            for instance in &body.model.arrow_instances {
                let arrow = &body.model.arrows[instance.arrow];
                if arrow_row(arrow) != source_line {
                    continue;
                }
                match arrow {
                    Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => {
                        if let (Some(f), Some(t)) = (resolve_ep(from), resolve_ep(to)) {
                            if f != t {
                                var_arrows.push((f, t));
                            }
                        }
                    }
                    Arrow::Borrow { lender, holder, .. } => {
                        if let (Some(f), Some(t)) = (resolve_ep(lender), resolve_ep(holder)) {
                            if f != t {
                                var_arrows.push((f, t));
                            }
                        }
                    }
                    Arrow::Release {
                        holder: Some(h),
                        lender: Some(crate::facts::draw_model::Lender::Column(l) | crate::facts::draw_model::Lender::Deref(l)),
                        ..
                    } => {
                        if let (Some(f), Some(t)) = (resolve_ep(h), resolve_ep(l)) {
                            if f != t {
                                var_arrows.push((f, t));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        if collapsed_count == 0 {
            return 0;
        }
        let mut has_overlap = collapsed_disagrees || collapsed_count >= 2;
        if !has_overlap && var_arrows.len() >= 2 {
            let mut order: Vec<u64> = var_arrows
                .iter()
                .flat_map(|&(a, b)| [a, b])
                .chain(vd.binding_columns.iter().flat_map(|&(f, t)| [f, t]))
                .collect();
            order.sort_unstable();
            order.dedup();
            for &(from, to) in &vd.binding_columns {
                if let (Some(_), Some(k)) = (
                    order.iter().position(|&h| h == from),
                    order.iter().position(|&h| h == to),
                ) {
                    let to = order.remove(k);
                    let i = order.iter().position(|&h| h == from).unwrap_or(k);
                    order.insert(i + 1, to);
                }
            }
            let rank = |h: u64| order.iter().position(|&o| o == h).unwrap_or(0);
            let spans: Vec<(usize, usize)> = var_arrows
                .iter()
                .map(|&(a, b)| {
                    let (ra, rb) = (rank(a), rank(b));
                    (ra.min(rb), ra.max(rb))
                })
                .collect();
            has_overlap = spans.iter().enumerate().any(|(i, &(lo_i, hi_i))| {
                spans[i + 1..].iter().any(|&(lo_j, hi_j)| lo_i.max(lo_j) < hi_i.min(hi_j))
            });
        }
        if has_overlap {
            2 * collapsed_count
        } else {
            0
        }
}

/// Each column's room left and right of its line, in branch-weight
/// units (`layout::extent` of its place's lane tree), for
/// `compute_column_layout`: the tree `SiteLayout` places the lanes with,
/// so the reserved width and the drawn lanes can't drift.
pub(super) fn column_extents(vd: &VisualizationData, bodies: &[SingleBody]) -> BTreeMap<u64, (i64, i64)> {
    if crate::facts::graph_lines::enabled() {
        return bodies.iter().flat_map(|b| &b.graph.columns).map(|c| (c.drawn.hash, (0, c.drawn.lanes.max(1) as i64 - 1))).collect();
    }
    vd.timelines.iter().filter(|(_, t)| !t.resource_access_point.is_fn()).filter_map(|(&hash, _)| {
        let start = vd.fn_source_lines.get(&hash)?;
        let body = bodies.iter().find(|b| b.function.body == start.body)?;
        let (place, _) = body.model.column_place(vd.column_places.get(&hash).map_or(&[], Vec::as_slice), vd.synthetic_places.get(&hash))?;
        Some((hash, layout::extent(&lane_tree(&place.plan.branches, &Leg::default()))))
    }).collect()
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
    if crate::facts::graph_lines::enabled() {
        let drawn: BTreeSet<u64> = bodies.iter().flat_map(|b| &b.graph.columns).filter(|c| !c.drawn.pieces.is_empty() || !c.drawn.dots.is_empty()).map(|c| c.drawn.hash).collect();
        return vd.timelines.iter().filter(|(h, t)| !t.resource_access_point.is_fn() && !drawn.contains(h)).map(|(h, _)| *h).collect();
    }
    vd.timelines.iter().filter(|(_, t)| !t.resource_access_point.is_fn()).filter_map(|(&hash, _)| {
        let start = vd.fn_source_lines.get(&hash)?;
        // A static's declaration gets a single receipt in V2. It has
        // no local variable lifetime or scope-exit line. References
        // to that item in other bodies keep their existing layout.
        if matches!(&vd.timelines[&hash].resource_access_point,
            ResourceAccessPoint::Owner(o) if o.static_def == Some(start.body))
            && crate::text_oracle::v2::enabled() {
            return None;
        }
        let body = bodies.iter().find(|b| b.function.body == start.body)?;
        body.model.column_place(vd.column_places.get(&hash).map_or(&[], Vec::as_slice), vd.synthetic_places.get(&hash))
            .is_none().then_some(hash)
    }).collect()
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

/// D58.1: the calls `body` makes to functions of this crate
/// (`SingleBody::local_calls`): a trait method's call by the method of the
/// impl it resolves to, the function whose body runs.
fn local_calls<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> Vec<(Location, usize, rustc_span::def_id::DefId)> {
    use rustc_hir::def::DefKind;
    body.basic_blocks.iter_enumerated().filter_map(|(bb, data)| {
        let rustc_middle::mir::TerminatorKind::Call { func, .. } = &data.terminator().kind else { return None };
        let (def, args) = func.const_fn_def()?;
        let callee = rustc_middle::ty::Instance::try_resolve(tcx, body.typing_env(tcx), def, tcx.erase_and_anonymize_regions(args)).ok().flatten()
            .filter(|instance| matches!(instance.def, rustc_middle::ty::InstanceKind::Item(_))).map_or(def, |instance| instance.def_id());
        if !callee.is_local() || !matches!(tcx.def_kind(callee), DefKind::Fn | DefKind::AssocFn) { return None; }
        let at = body.terminator_loc(bb);
        let row = tcx.row_of(body.source_info(at).span.source_callsite()).0;
        Some((at, row, callee))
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

/// D58.4: what kind of statement one with no mark of its function on its
/// row is, by its facts (never its text): the classes cx-rv3-nhprop sorted
/// the `no_home` statements into. D58.4 homes `WildOwned`, `Never`,
/// `StaticRef`, `VecElement` and `TempDrop`; cxfix1 also preserves `PassedResult`
/// explanations after removing empty-state panic ends. The caller's mark for the call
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
    /// A call's result passed into another call, with no drawn source column.
    PassedResult,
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
            NoHomeClass::TempDrop => "D-temp", NoHomeClass::PassedResult => "C-result", NoHomeClass::Other => "other",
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
        "note:result" if !stated.results.is_empty() => return NoHomeClass::PassedResult,
        "note:drop" if transfer.is_none() && !stated.drops.is_empty() && stated.drops.iter().all(|id|
            body.model.drop_records.iter().any(|d| d.id == *id && d.temporary && d.route == crate::facts::schema::DropRoute::Normal)) =>
            return NoHomeClass::TempDrop,
        _ => {}
    }
    let Some(index) = transfer else { return NoHomeClass::Other };
    let t = &body.model.transfers[index];
    if t.how == "argument" && t.producer.is_some() { return NoHomeClass::PassedResult; }
    if t.reference && body.static_references.contains(&index) { return NoHomeClass::StaticRef; }
    if body.static_sources.contains_key(&t.at) { return NoHomeClass::StaticCopy; }
    if body.vec_elements.contains(&index) { return NoHomeClass::VecElement; }
    if body.constant_returns.contains(&index) { return NoHomeClass::Constant; }
    if t.returned && t.how == "return" && t.producer.is_some() { return NoHomeClass::CallResult; }
    NoHomeClass::Other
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

/// sp1 F6: where a part of each local is copied or moved whole into
/// another local (`SingleBody::parts_into`), by MIR: `_6 = copy (_7.0)`, a
/// binding a pattern takes out of a temporary. Fields and constant indices
/// of the local's own value only, no `Deref`.
fn parts_into<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, body: &rustc_middle::mir::Body<'tcx>) -> BTreeMap<rustc_middle::mir::Local, Vec<(rustc_middle::mir::Local, usize)>> {
    use rustc_middle::mir::{Operand, ProjectionElem, Rvalue, StatementKind};
    let mut out: BTreeMap<rustc_middle::mir::Local, Vec<(rustc_middle::mir::Local, usize)>> = BTreeMap::new();
    for data in body.basic_blocks.iter() {
        for st in &data.statements {
            let StatementKind::Assign(a) = &st.kind else { continue };
            if !a.0.projection.is_empty() { continue; }
            let Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) = &a.1 else { continue };
            if p.projection.is_empty() || p.local == a.0.local
                || !p.projection.iter().all(|e| matches!(e, ProjectionElem::Field(..) | ProjectionElem::ConstantIndex { .. })) { continue; }
            let row = tcx.row_of(st.source_info.span.source_callsite()).0;
            let into = out.entry(p.local).or_default();
            if !into.contains(&(a.0.local, row)) { into.push((a.0.local, row)); }
        }
    }
    out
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
    let crate::facts::effects::EffectSlot::Loan(loan) = &item.id.slot else { return None };
    // (txfix8 item 1: not a copy of a reference passed by value,
    // `r.into_iter()`'s implicit `&*r`: no call took a borrow.)
    let info = table.loan(body.function, loan.loan).filter(|info| !info.by_value_argument)?;
    let end = body.model.ends.iter().find(|e| e.occurrence == item.id.occurrence && e.loan == loan.loan);
    let holder = shown(&item.to).filter(|_| !item.to.ends_with("()") && !item.to.ends_with('!'));
    if info.source == LoanSource::Caller {
        let h = holder?;
        let unused = info.lender_local.is_some_and(|local| body.model.unused_args.contains(&local));
        let n = styled_name_html(&h);
        let here = if body.closure_frame.is_some() { "closure" } else { "function" };
        return unused.then(|| (h, format!("{n} isn't used in this {here}; the caller's borrow continues {}", body.caller_borrow_lasts())));
    }
    let lender_column = match end.and_then(|e| e.lender.as_ref()) {
        Some(Lender::Column(c @ Endpoint::Place(_)) | Lender::Deref(c @ Endpoint::Place(_))) => Some(body.model.endpoint_wording(c).to_owned()),
        _ => shown(&item.from),
    };
    let text = call_borrow_end_text(body, info, end?, lender_column.as_deref())?;
    // (txfix25 C095: a lender no column draws, reached through a reference,
    // `item.name` for `item.name.len()` with `item: &Item` (MIR `&(*item).0`):
    // the statement is about the column of the reference the loan's place
    // dereferences, never another mark the row's fallback home picks,
    // `longest` beside it.)
    let through_column = info.lender_place.as_ref()
        .filter(|p| p.projection.first() == Some(&crate::facts::schema::EndProjection::Deref))
        .and_then(|p| body.model.place_for(&crate::facts::schema::PlaceId::local(p.local)))
        .map(|place| place.name.clone());
    let home = match end.and_then(|e| e.lender.as_ref()) {
        None => through_column.or(lender_column),
        _ => lender_column,
    };
    Some((home?, text))
}

/// D53: "The shared borrow of the data behind r that len took ends when len
/// returns": a call's own borrow ending when the call returns (D19: an
/// operator is named by its expression and is evaluated; D52: a desugared
/// call by its construct), by its lender (`column`: the lender column's
/// words, where the end's lender has none). `None` where no call's return
/// ends it. (txp2: also the lender column's own mark's sentence for such
/// an end, `lender_ends`.)
pub(super) fn call_borrow_end_text(body: &SingleBody, info: &crate::facts::schema::LoanInfo, end: &crate::facts::draw_model::EndOccurrence, column: Option<&str>) -> Option<String> {
    let kind = crate::svg_generator::hover_messages::loan_kind_word(info).map_or(String::new(), |k| format!("{k} "));
    // (txfix18 C087/C099: a loan of what lies behind a place other than a
    // column, `**a` for `a.speak()` with `a: &Box<dyn Speak>` (MIR `&(*_32)`
    // through the Box's pointer) or `*self.0` for `self.0.is_empty()`: by
    // the loan's own place, never the column `a` or the data behind `self`.)
    let base = match end.lender.as_ref() {
        Some(Lender::Column(c @ Endpoint::Place(_)) | Lender::Deref(c @ Endpoint::Place(_))) => Some(body.model.endpoint_wording(c)),
        _ => column,
    };
    let deeper = info.lender.strip_prefix('*').filter(|rest| info.projected.is_none()
        && base.is_some_and(|b| *rest != b) && (rest.starts_with('*') || rest.contains('.')) && !rest.contains([' ', '(', '[']))
        .map(|rest| crate::facts::place_wording::data_behind(&styled_name_html(rest)));
    let lender = deeper.or_else(|| info.projected.as_ref().map(crate::svg_generator::hover_messages::projected_place_html)).or_else(|| match end.lender.as_ref() {
        Some(Lender::Column(c @ Endpoint::Place(_))) => Some(styled_name_html(body.model.endpoint_wording(c))),
        Some(Lender::Deref(c @ Endpoint::Place(_))) => Some(crate::facts::place_wording::data_behind(&styled_name_html(body.model.endpoint_wording(c)))),
        // Reborrows from iteration bindings can have no drawn
        // lender endpoint. The MIR place still identifies the dereference.
        _ if info.lender_place.as_ref().is_some_and(|p| matches!(p.projection.as_slice(), [crate::facts::schema::EndProjection::Deref])) =>
            info.through.as_ref().map(|r| crate::facts::place_wording::data_behind(&styled_name_html(r))),
        _ => None,
    }).or_else(|| column.map(styled_name_html))?;
    let call = end.call_return.as_deref()?;
    let operator = end.why.iter().find_map(|w| match w {
        crate::facts::draw_model::EndWhy::CallReturns(_, Some(operator)) => Some(operator.clone()),
        _ => None,
    });
    Some(match (protocol_construct(body, end.loan).or(operator), call) {
        (Some(construct), _) => format!("The {kind}borrow of {lender} that {0} took ends once it has been evaluated", with_code_spans(&construct)),
        (None, call) => {
            // (r57k3 B2: the call whose return ends the loan isn't always
            // the one that took it: `names.first().copied()`, first takes
            // the borrow of `*names` and copied consumes the Option holding
            // the reference it returned.)
            let short = |c: &str| c.trim_end_matches("()").rsplit("::").next().unwrap_or(c).to_owned();
            let ends = short(call);
            match info.to_call.clone().or_else(|| loan_call(body, end.loan)).as_deref().map(short) {
                Some(took) if took != ends => format!("The {kind}borrow of {lender} that {} took ends when {} returns", styled_name_html(&took), styled_name_html(&ends)),
                _ => format!("The {kind}borrow of {lender} that {0} took ends when {0} returns", styled_name_html(&ends)),
            }
        }
    })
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

    #[test]
    fn only_values_in_use_are_stroked() {
        let p = |init, live| Permission { init, partial: false, shared: false, mutable: false, reference_live: live, reserved: false };
        assert!(has_value(&p(crate::facts::table::Init::Own, None)));
        assert!(has_value(&p(crate::facts::table::Init::Maybe, None)));
        assert!(!has_value(&p(crate::facts::table::Init::Moved, None)));
        assert!(!has_value(&p(crate::facts::table::Init::Own, Some(false))));
    }
}
