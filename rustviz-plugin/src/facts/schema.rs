//! The fact layer's output: what is true about each place on each row,
//! from MIR and borrowck only. Serialized as JSON (`RV3_FACTS`), version
//! [`VERSION`]. Every map is a `BTreeMap` and every list is in MIR
//! evaluation order or sorted, so the dump is deterministic.

use rustc_middle::mir::{BasicBlock, Local, Location};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Bumped whenever a field changes meaning or goes away. 2: `Lent.kind`
/// tells `unique` and `reserved` from `mut`; `Lent.holder` is who holds
/// the loan on that row. 3: `loans` also lists the loans borrowck doesn't
/// track (`LoanInfo.source`: a reference parameter's, a constant's, an
/// untracked shared borrow, a kept temporary's), with their `BorrowEnd`s;
/// `LoanInfo.made_through`, `direct_holders`, `via_call`, `implicit`; the
/// `HoldEnd` fact. 4: `State.holds` (the loans each variable's value
/// keeps borrowed after the row, as the borrow checker counts them).
/// 5: `Ev.place` identifies every move/copy operand, initialization and
/// storage/drop endpoint; it replaces the drop-only `drop_place`.
/// 6: loan holders and columns are `PlaceId` sets; `place_words` supplies
/// display text without using that text as identity.
pub const VERSION: u32 = 6;

/// Bound the space used to enumerate individual elements of an array
/// pattern. Larger arrays still have their partial-move state.
pub const MAX_NAMED_ARRAY_LEN: usize = 64;

#[derive(Serialize)]
pub struct CrateFacts {
    pub version: u32,
    pub bodies: Vec<BodyFacts>,
    /// Bodies the fact layer failed on (a panic caught per body), as
    /// "<def path>: <file:line>: <message>". Empty in a healthy run (a
    /// render with one fails, naming the body).
    pub errors: Vec<crate::BodyFailure>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extraction {
    pub inner: String,
    /// A real path also reaches this boundary without extracted contents.
    pub maybe: bool,
}

#[derive(Clone, Copy, Serialize)]
pub struct AggregateLoan {
    pub loan: usize,
    /// This operand makes a reference, rather than carrying an older one.
    pub issued: bool,
    /// The aggregate can be constructed on a path that skips the issue.
    pub conditional: bool,
}

#[derive(Serialize)]
pub(crate) struct VariantConstruction {
    #[serde(serialize_with = "location")]
    pub location: Location,
    pub destination: EndPlace,
    pub variant: usize,
    pub fields: Vec<VariantField>,
    #[serde(skip)]
    pub operands: Vec<AggregateLoan>,
}

#[derive(Serialize)]
pub(crate) struct VariantField {
    pub place: EndPlace,
    pub loans: Vec<AggregateLoan>,
}

/// The source-level name and the typed steps that have no column of their own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ProjectedPlace {
    pub base: String,
    pub steps: Vec<PlaceStep>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PlaceStep {
    Deref,
    Field(String),
    Element,
    Subslice,
    Payload,
}

/// How the MIR operand carries this loan into a receiver.
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StoredOperand {
    /// A reference with an identified referent, or an aggregate of direct references.
    Direct,
    /// A shared reference whose target or access rights differ from what
    /// the individual loan would suggest.
    SharedReference,
    /// The loan flows into the receiver's lifetimes. Its contents at run time are unknown.
    Carrier,
}

/// The argument index includes the receiver at index zero. A loan already
/// in the receiver needs an independent signature tie to this argument.
#[derive(Serialize)]
pub struct ReceiverLoan {
    pub loan: usize,
    pub argument: usize,
    pub operand: StoredOperand,
    pub newly_held: bool,
    pub signature_tied: bool,
}

/// A possible write through an argument, with both places in the caller
/// before invocation. A strong update also establishes the new value.
#[derive(Serialize)]
pub(crate) struct CallStore {
    pub argument: usize,
    pub destination_argument: usize,
    pub source: EndPlace,
    pub target_argument: EndPlace,
    pub destination: EndPlace,
    pub holder_place: PlaceId,
    pub holder: String,
    #[serde(skip)]
    pub sibling_use: bool,
    pub loans: BTreeSet<usize>,
    pub replaces: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub guaranteed: bool,
    #[serde(skip)]
    pub iterator: bool,
    pub through_source: bool,
    pub reference_value: bool,
    /// A single incoming loan proved by the reaching definition.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_loan: Option<usize>,
    /// First instruction on the call's normal return edge.
    #[serde(skip)]
    pub returned_at: Location,
}

#[derive(Default, Serialize)]
pub(crate) struct CallHolders {
    /// Assignment which receives the result, following direct staging moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<CallHolderResult>,
    /// Lifetimes through the mutable receiver can keep these loans.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receiver: Option<ReceiverHolds>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stores: Vec<CallStore>,
}

#[derive(Serialize)]
pub(crate) struct CallHolderResult {
    pub destination: EndPlace,
    #[serde(serialize_with = "location")]
    pub arrival: Location,
    /// Borrow-checker loans at the call edge, in the result's own projections.
    pub slots: Vec<CallHolderSlot>,
    /// Loans actually carried into this call at the operand reads.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub argument_loans: BTreeSet<usize>,
}

#[derive(Serialize)]
pub(crate) struct CallHolderSlot {
    pub place: EndPlace,
    pub loans: BTreeSet<usize>,
}

#[derive(Serialize)]
pub(crate) struct ReceiverHolds {
    pub place: EndPlace,
    pub loans: Vec<ReceiverLoan>,
    pub unchanged: bool,
    /// Inputs whose values the normal-return effect can establish are stored.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub stored_arguments: BTreeSet<usize>,
    #[serde(skip)]
    pub extends_vec: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub operands: Vec<AggregateLoan>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalArgument {
    Borrowed,
    Formatted,
}

/// A HIR call can lower to multiple MIR call sites. Preserve each occurrence.
pub(crate) type ClosureResults = rustc_data_structures::fx::FxIndexMap<
    rustc_hir::HirId, BTreeMap<rustc_middle::mir::Local, Vec<Option<ClosureResultLoans>>>,
>;

fn closure_calls<S: serde::Serializer>(calls: &ClosureResults, s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(calls.values().flat_map(|sites| sites.values().flatten().flatten()))
}

#[derive(Serialize)]
pub struct ClosureResultLoans {
    #[serde(serialize_with = "location")]
    pub call_location: Location,
    /// The call writes here before a possible drop of the eventual holder.
    #[serde(serialize_with = "local")]
    pub destination: rustc_middle::mir::Local,
    #[serde(serialize_with = "local")]
    pub holder: rustc_middle::mir::Local,
    #[serde(serialize_with = "location")]
    pub arrival: rustc_middle::mir::Location,
    pub row: usize,
    pub holders: BTreeMap<String, ClosureResultHolder>,
}

#[derive(Serialize)]
pub struct ClosureResultHolder {
    pub loans: BTreeSet<usize>,
    /// Loans also carried by an ordinary argument into this place.
    pub argument_loans: BTreeSet<usize>,
}

/// Within one body, a declaration identifies a user MIR local. Several locals
/// can intentionally share a visual column in disjoint scopes.
#[derive(Debug, Default)]
pub struct BodyBindings {
    pub locals: BTreeMap<rustc_middle::mir::Local, String>,
    pub arrays: BTreeMap<rustc_middle::mir::Local, crate::svg_generator::data::ElemsLeft>,
    pub emptied_boxes: BTreeSet<rustc_middle::mir::Local>,
    pub declarations: std::collections::HashMap<rustc_hir::HirId, rustc_middle::mir::Local>,
    pub columns: BTreeSet<PlaceId>,
}

#[cfg(test)]
impl BodyBindings {
    /// Test fixture selection only; production never resolves a label to a local.
    pub(crate) fn locals_named(&self, name: &str) -> Vec<Local> {
        self.locals.iter().filter_map(|(&local, label)| (label == name).then_some(local)).collect()
    }
}

/// CR72: kind of a MIR body in `BodyFacts`.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum BodyKind {
    Fn,
    Closure,
}

/// CR72: ownership/reference kind of a variable in `VarInfo`.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum VarKind {
    Owner,
    SharedRef,
    MutRef,
}

/// CR72: how a closure captures a variable from its enclosing body.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum CaptureKind {
    ByValue,
    ByRef,
    ByMutRef,
    ByUniqueRef,
}

/// CR72: kind of a displayed column in `ColumnInfo`.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ColumnKind {
    Var,
    Field,
    BoxPayload,
}

/// CR72: provenance of a loan in `LoanInfo`.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum LoanSource {
    Borrow,
    Caller,
    Static,
    Temporary,
    Untracked,
}

/// CR72: mutability/uniqueness of a borrow in `LoanInfo`, `HolderStore`, and `Fact::Borrow`.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum FactBorrowKind {
    Shared,
    Mut,
    Unique,
}

impl FactBorrowKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Mut => "mut",
            Self::Unique => "unique",
        }
    }

    pub fn is_exclusive(self) -> bool {
        matches!(self, Self::Mut | Self::Unique)
    }
}

/// CR72: state of a loan restricting a place in `Lent`.
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum LentKind {
    #[default]
    Shared,
    Mut,
    Unique,
    Reserved,
}

impl LentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Mut => "mut",
            Self::Unique => "unique",
            Self::Reserved => "reserved",
        }
    }

    pub fn is_exclusive(self) -> bool {
        matches!(self, Self::Mut | Self::Unique)
    }
}

impl From<FactBorrowKind> for LentKind {
    fn from(k: FactBorrowKind) -> Self {
        match k {
            FactBorrowKind::Shared => Self::Shared,
            FactBorrowKind::Mut => Self::Mut,
            FactBorrowKind::Unique => Self::Unique,
        }
    }
}

/// CR72: elaborated drop outcome in `Fact::Drop`, `ReplacementDrop`, `ResidualDrop`, and `DropRecord`.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum DropHow {
    Drops,
    DropsIfInit,
    DropsRest,
    NothingToDrop,
}

impl DropHow {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Drops => "drops",
            Self::DropsIfInit => "drops_if_init",
            Self::DropsRest => "drops_rest",
            Self::NothingToDrop => "nothing_to_drop",
        }
    }
}

#[derive(Serialize)]
pub struct BodyFacts {
    /// The MIR result can carry a non-static lifetime back to the caller.
    #[serde(skip)]
    pub(crate) borrowed_result: bool,
    /// Explicit stores at their compiler source spans. Each replacement is
    /// joined to its store by the normal MIR successor, before row layout.
    #[serde(skip)]
    pub(crate) writes: BTreeMap<rustc_span::Span, Vec<AssignmentWrite>>,
    /// Resolved invocations and environment construction at distinct MIR sites.
    #[serde(skip_serializing_if = "super::call_relationships::CallRelationships::is_empty")]
    pub(crate) call_relationships: super::call_relationships::CallRelationships,
    /// Mutable call operands whose own loan ends on the normal return edge.
    #[serde(skip)]
    pub short_call_borrows: BTreeSet<(rustc_span::Span, usize)>,
    /// Executable ends of named locals and their owned field columns, including
    /// storage with no drop glue. Each binding keeps its own MIR identity.
    #[serde(skip)]
    pub(crate) scope_ends: ScopeEnds,
    #[serde(skip)]
    pub(crate) value_flow: super::value_flow::ValueFlow,
    /// Complete sources of a joined reference operand, keyed by its MIR call
    /// and argument index. Missing entries include opaque or unknown sources.
    #[serde(skip)]
    pub(crate) joined_argument_loans: BTreeMap<(Location, usize), BTreeSet<usize>>,
    /// The one loan that supplied the whole reference at reborrow issuance.
    #[serde(skip)]
    pub(crate) exact_reborrow_parents: BTreeMap<usize, usize>,
    /// Normal loan ends that leave the initialized lender unrestricted.
    #[serde(skip)]
    pub(crate) usable_after_release: BTreeSet<(usize, Occurrence)>,
    /// Number of owned resource fields in the binding's closure type.
    #[serde(skip)]
    pub closure_captures: BTreeMap<PlaceId, usize>,
    /// A direct holder named without its enum variant (`o.0` for the Some
    /// payload of `o`, which has no Rust place expression): its typed
    /// description ("the Some payload of o").
    #[serde(skip)]
    pub(crate) payload_holders: BTreeMap<String, super::place_wording::PlacePhrase>,
    /// What the binding's closure captures, and how ("by value", "by
    /// mutable reference", …), in rustc's capture order.
    #[serde(skip)]
    pub closure_capture_list: BTreeMap<PlaceId, Vec<(String, &'static str)>>,
    #[serde(skip)]
    pub(crate) segment_points: BTreeMap<SegmentPoint, State>,
    /// Additional point cells for the row planner. These do not affect
    /// the selection or ordering of display marks.
    #[serde(skip)]
    pub(crate) row_plan_points: BTreeMap<SegmentPoint, State>,
    /// Compiler samples and the edges of the drawn control-flow legs.
    #[serde(skip)]
    pub(crate) legs: super::legs::LegMap<State>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) leg_census: Option<super::legs::Census>,
    /// Additional boundaries for marks with individually identified MIR
    /// effects. The source-row layout need not split at these points.
    #[serde(skip)]
    pub(crate) window_only_points: BTreeSet<SegmentPoint>,
    /// Executable inputs to a shared destructor, keyed by the dropped
    /// place and the compiler edge that enters its common cleanup (read by
    /// the shared-cleanup unit test, `scope_tests`).
    #[cfg(test)]
    #[serde(skip)]
    pub(crate) synthetic_cleanup: SyntheticCleanup,
    /// Projected columns by exact compiler place; labels are display metadata.
    #[serde(skip)]
    pub(crate) projected_columns: BTreeMap<PlaceId, String>,
    /// Named holders still carrying each loan when their destructor runs.
    #[serde(skip)]
    pub drop_holders: BTreeMap<usize, BTreeSet<PlaceId>>,
    /// Old loans kept alive by drop-use at an assignment's destructor.
    #[serde(skip)]
    pub(crate) reassign_drop_loans: BTreeMap<Location, BTreeSet<usize>>,
    /// Reference fields taken by moves into `std::mem::drop` in a
    /// short-circuit operand, keyed by the instruction moving the place.
    #[serde(skip)]
    pub(crate) drop_moves: BTreeMap<Location, DropMove>,
    #[serde(skip)]
    pub(crate) short_circuit_branches: rustc_data_structures::fx::FxHashSet<rustc_hir::HirId>,
    /// Named source fields proven to carry a loan into an explicit drop.
    #[serde(skip)]
    pub(crate) explicit_drop_ends: BTreeMap<(Location, usize), BTreeSet<EndPlace>>,
    #[serde(skip)]
    pub bindings: std::rc::Rc<BodyBindings>,
    /// Copies of references from indexed MIR places, keyed by source span.
    #[serde(skip)]
    pub(crate) indexed_reads: BTreeMap<rustc_span::Span, IndexedRead>,
    /// Loans carried by the operands of this MIR aggregate, in operand order.
    #[serde(skip)]
    pub aggregate_loans: std::collections::HashMap<rustc_span::Span, Vec<AggregateLoan>>,
    /// Loans in the outer reference origin on this call's normal return edge.
    #[serde(skip)]
    pub(crate) returned_reference_loans: BTreeMap<Location, BTreeSet<usize>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) variant_constructions: Vec<VariantConstruction>,
    /// Loans from a closure operand that reach the named call destination.
    #[serde(serialize_with = "closure_calls", skip_serializing_if = "ClosureResults::is_empty")]
    pub(crate) closure_result_loans: ClosureResults,
    /// A single proven source for this holder at release. True when its whole owner is also usable.
    #[serde(skip)]
    pub(crate) direct_releases: BTreeMap<(usize, Occurrence), bool>,
    /// A reborrow end after which no loan still restricts its parent on this CFG edge.
    #[serde(skip)]
    pub restored_reborrows: BTreeSet<(rustc_middle::mir::Location, rustc_middle::mir::Location, usize)>,
    /// Holder ends absorbed into a give-back on the same row. The edge still
    /// identifies where this individual copy stopped carrying its loan.
    #[serde(skip)]
    pub inline_holder_ends: Vec<(usize, Ev)>,
    /// rgap2 (D29): at a call that never returns and can't unwind
    /// (`process::exit`, `spin()` of `fn spin() -> ! { loop {} }`), the
    /// program's places that still hold something to drop there: what its
    /// never-taken cleanup edge would drop. None of it is ever dropped.
    #[serde(skip)]
    pub never_return_drops: BTreeSet<(Location, rustc_middle::mir::Local)>,
    /// Slots that carry this loan on every path to the holder end.
    #[serde(skip)]
    pub(crate) definite_hold_origins: BTreeMap<(Occurrence, usize), BTreeSet<PlaceId>>,
    /// A whole-pointee reborrow's one proven reference origin at issuance.
    #[serde(skip)]
    pub(crate) definite_reborrow_sources: BTreeMap<usize, usize>,
    #[serde(skip)]
    pub evaluated_spans: Vec<rustc_span::Span>,
    /// Mutable reborrows of a whole referent at the operand's MIR source span.
    #[serde(skip)]
    pub implicit_mut_reborrows: BTreeSet<(rustc_span::Span, rustc_middle::mir::Local)>,
    /// Assignment and call sites, with their reachability on the runtime CFG.
    #[serde(skip)]
    pub effect_sites: BTreeMap<rustc_span::Span, Vec<(rustc_middle::mir::BasicBlock, bool)>>,
    /// Drop sites with a flag before the additional runtime CFG refinements.
    #[serde(skip)]
    pub drop_flags: BTreeSet<rustc_middle::mir::Location>,
    /// Drop sites where one part of the place has its own flag.
    #[serde(skip)]
    pub drop_part_flags: BTreeSet<(rustc_middle::mir::Location, String)>,
    /// D58.4: a temporary's destructor after a merge of paths (a `match`'s
    /// end): each incoming edge's predecessor (its terminator's location)
    /// and whether the destructor still has something to drop when it is
    /// reached that way (the temporary's initialized parts, by MIR's move
    /// paths: `match (x, y) { (Some(a), Some(b)) => …, _ => … }` drops
    /// only what the `_` arm left). Keyed by the drop's location.
    #[serde(skip)]
    pub temp_drop_inputs: BTreeMap<rustc_middle::mir::Location, Vec<(rustc_middle::mir::Location, bool)>>,
    /// K3/K10 (lfG1): columns whose value may refer to constant data (a
    /// promoted or static reference: `longest(s1.as_str(), "xyz")`,
    /// `v.first().unwrap_or(&0)`), which no loan records.
    #[serde(skip)]
    pub constant_ref_holders: BTreeSet<PlaceId>,
    /// Borrow issues whose references are staged directly in an aggregate.
    #[serde(skip)]
    pub issued_operand_loans: BTreeSet<usize>,
    /// Loans whose references themselves reach an aggregate assigned to the return place.
    #[serde(skip)]
    pub returned_operand_loans: BTreeSet<usize>,
    /// A path reaching an end of this loan can bypass the borrow altogether.
    #[serde(skip)]
    pub conditional_ends: BTreeSet<usize>,
    #[serde(skip)]
    pub imaginary_edges: Vec<ImaginaryEdge>,
    /// Standard vec! constructions that can complete on the body's normal CFG.
    #[serde(skip)]
    pub constructed_vecs: std::collections::HashMap<rustc_span::hygiene::ExpnId, usize>,
    #[serde(skip)]
    pub def_id: rustc_hir::def_id::DefId,
    /// Source spans of real MIR calls to the standard ManuallyDrop::take.
    #[serde(skip)]
    pub take_calls: BTreeSet<rustc_span::Span>,
    /// Blocks only reached by assuming a local non-returning closure can
    /// return, with the initiating call when there is only one.
    #[serde(skip)]
    pub skipped_closure_returns: BTreeMap<BasicBlock, Option<Location>>,
    /// `main`, `Foo::bar`, `main::{closure#0}`.
    pub func: String,
    /// `BodyKind::Fn` ("fn") or `BodyKind::Closure` ("closure").
    pub kind: BodyKind,
    /// For a closure: the body it is defined in.
    pub parent: Option<String>,
    pub first_line: usize,
    pub last_line: usize,
    /// Source position of a function body's opening brace (line, zero-based column).
    #[serde(skip)]
    pub function_body_start: Option<(usize, usize)>,
    pub vars: Vec<VarInfo>,
    /// The places that get a state of their own: variables, their field
    /// paths (`p.a`, `t.0`) and Box payloads (`*b`, `b.a`).
    pub columns: Vec<ColumnInfo>,
    /// Columns whose MIR places all have the same Option reference type
    /// classification, including where a boundary has no state.
    #[serde(skip)]
    pub uniform_option_refs: BTreeMap<String, bool>,
    pub switches: Vec<SwitchExit>,
    pub loans: Vec<LoanInfo>,
    /// Storage and item transfers of compiler-lowered for loops.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub iterators: Vec<IteratorStorage>,
    /// Borrowck loans at MIR assignments to pattern bindings.
    #[serde(skip)]
    pub binding_loans: BTreeMap<rustc_middle::mir::Local, BTreeMap<rustc_middle::mir::Location, Vec<usize>>>,
    /// The reaching reference of a single-slot holder initialized from a
    /// swapped value. `None` means that a lender could not be proved.
    #[serde(skip)]
    pub(crate) swapped_holder_bindings: BTreeMap<(rustc_middle::mir::Location, rustc_middle::mir::Local), Option<usize>>,
    pub rows: Vec<Row>,
    /// Drop elaboration at individual residual edges, including named
    /// fields covered by a whole-place drop and unnamed temporaries.
    #[serde(skip)]
    pub residual_drops: Vec<ResidualDrop>,
    /// Residual conversions that borrowck checks but cannot execute.
    #[serde(skip)]
    pub skipped_residuals: BTreeSet<rustc_span::Span>,
    /// Temporaries that hold a value needing drop.
    pub temps: Vec<TempInfo>,
    /// Source anchors of typed operands rustc lifted into promoted MIR.
    #[serde(skip)]
    pub(crate) promoted_operands: rustc_data_structures::fx::FxHashSet<rustc_hir::HirId>,
    pub notes: Vec<String>,
    /// Source lines whose code borrowck checks but that never runs.
    /// Their rows' states are those of the checked path.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub dead_lines: BTreeSet<usize>,
    /// Those lines as regions, each with why it never runs (`notes`).
    #[serde(skip)]
    pub(crate) dead_regions: Vec<super::notes::DeadRegion>,
    /// lfI (K13): rows where code that never runs shares the row with code
    /// that runs (a one-line `else { … }` after a pattern that always
    /// matches), as regions with why (`notes`).
    #[serde(skip)]
    pub(crate) partly_dead: Vec<super::notes::DeadRegion>,
    /// The rows with code that runs (`notes`: a region another body's
    /// rows share is named by its body).
    #[serde(skip)]
    pub(crate) run_lines: BTreeSet<usize>,
    /// geoX (M3): the MIR blocks the borrow checker checks that never run
    /// (not cleanup), the dead-region set `dead_lines` and `dead_regions`
    /// are the rows of. Nothing that happens there is a runtime event.
    #[serde(skip)]
    pub(crate) dead_blocks: BTreeSet<rustc_middle::mir::BasicBlock>,
    /// geo6 (a): rule 1's exemptions and captures (`RowModel::floor_exempt`,
    /// `RowModel::capture`), for the drawing model's row plan.
    #[serde(skip)]
    pub(crate) floor_exempt: BTreeSet<Location>,
    #[serde(skip)]
    pub(crate) capture: BTreeSet<Location>,
    /// geo6 (b): rule 4's exit paths, each location an early exit's path
    /// runs with the exits' own locations (`RowModel::exit_site` and
    /// `shared_exits`), for the route census (`RV3_ROUTE_DUMP`).
    #[serde(skip)]
    pub(crate) row_exit_paths: BTreeMap<Location, BTreeSet<Location>>,
    /// The body's normal end never runs: the code of its last statement or
    /// tail has MIR only on blocks that never run (an always-taken `return`
    /// leaves first). Its scope ends there are the checked path's.
    #[serde(skip)]
    pub(crate) normal_end_dead: bool,
    /// Each join only the borrow checker reaches, with why (`notes`).
    #[serde(skip)]
    pub(crate) checked_joins: Vec<(rustc_hir::HirId, super::notes::DeadCause)>,
    /// Each `let … else` binding's store that runs (`notes`).
    #[serde(skip)]
    pub(crate) let_else_stores: Vec<super::notes::LetElseStore>,
    /// Source arms for which none of the MIR entry edges executes.
    #[serde(skip)]
    pub(crate) dead_arms: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, BTreeSet<usize>>,
    /// Guarded arms whose guards can run but whose bodies have no runtime entry.
    #[serde(skip)]
    pub(crate) dead_guarded_bodies: rustc_data_structures::fx::FxHashSet<rustc_hir::HirId>,
    /// Binding assignments on both checked and executable MIR paths.
    #[serde(skip)]
    pub binding_sources: Vec<BindingSource>,
    /// The state at a conditional's normal MIR continuation, before its first instruction.
    #[serde(serialize_with = "conditional_joins", skip_serializing_if = "rustc_data_structures::fx::FxIndexMap::is_empty")]
    pub joins: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, Join>,
    /// Loop boundaries keyed by the compiler's loop expression.
    #[serde(serialize_with = "loop_states", skip_serializing_if = "rustc_data_structures::fx::FxIndexMap::is_empty")]
    pub loops: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, LoopState>,
    /// The state at the first MIR decision of a drawn conditional.
    #[serde(skip)]
    pub branch_entries: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, State>,
    /// States at the normal entry and continuing edges of drawn arms.
    #[serde(skip)]
    pub arm_boundaries: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, BTreeMap<usize, ArmBoundaries>>,
}

pub(crate) struct IndexedRead {
    pub at: Location,
    /// The displayed prefix, which may name a binding leading to the storage.
    pub source: Option<String>,
    pub through_element: bool,
    pub trait_index: bool,
    /// A named storage place and the loans its drop may use.
    pub container: Option<(EndPlace, BTreeSet<usize>)>,
    pub destination: Option<EndPlace>,
    pub destination_drop: BTreeSet<usize>,
    /// Referents in every slot of a fixed-size array, when all are proved.
    pub stored_referents: Option<BTreeSet<usize>>,
    /// Complete set of reaching referent loans, when the MIR walk can prove it.
    pub candidates: Option<BTreeSet<usize>>,
    /// Loans carried by the copied reference's region at the read.
    pub restrictions: BTreeSet<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IteratorInput { Move, Copy, Shared, Mutable }

#[derive(Serialize)]
pub struct IteratorHead {
    #[serde(skip)]
    pub borrow_at: Option<Location>,
    pub place: EndPlace,
    pub access: IteratorInput,
}

#[derive(Serialize)]
pub struct IteratorBinding {
    #[serde(serialize_with = "local")]
    pub local: rustc_middle::mir::Local,
    #[serde(serialize_with = "location")]
    pub at: Location,
    pub access: IteratorInput,
    /// Displayable projection relative to the yielded payload.
    pub part: Option<String>,
    pub derefs: usize,
    pub loans: BTreeSet<usize>,
    /// The move into a call, while iterator storage continues carrying the loan.
    #[serde(serialize_with = "optional_location", skip_serializing_if = "Option::is_none")]
    pub consumed: Option<Location>,
    /// The item stops holding these loans on this move edge; the iterator
    /// still carries them at its successor.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub handoffs: Vec<IteratorHandoff>,
}

#[derive(Serialize)]
pub struct IteratorHandoff {
    pub loan: usize,
    pub occurrence: Occurrence,
    pub next_on_all_paths: bool,
    #[serde(skip)]
    pub(crate) row: usize,
}

#[derive(Serialize)]
pub struct IteratorStorage {
    #[serde(serialize_with = "location")]
    pub constructor: Location,
    #[serde(skip)]
    pub site: rustc_span::Span,
    #[serde(serialize_with = "local")]
    pub storage: rustc_middle::mir::Local,
    #[serde(serialize_with = "location")]
    pub next: Location,
    #[serde(serialize_with = "local")]
    pub result: rustc_middle::mir::Local,
    pub head: Option<IteratorHead>,
    pub head_loan_retained: bool,
    /// The standard traversal borrows its collection while yielding items.
    pub borrows_collection: bool,
    /// The owned collection hands out its stored mutable references by move.
    pub moves_references: bool,
    pub identity: bool,
    pub collection: bool,
    pub slice_iter: bool,
    /// A standard slice traversal or an explicit library collection conversion.
    pub direct_items: bool,
    pub consumed_collection: Option<EndPlace>,
    #[serde(skip)]
    pub arguments: Vec<IteratorArgument>,
    /// Calls with unknown item provenance, even when their signature carries a loan.
    pub opaque_item_loans: BTreeSet<usize>,
    pub loans: BTreeSet<usize>,
    pub bindings: Vec<IteratorBinding>,
    pub drops: Vec<IteratorDrop>,
}

impl IteratorStorage {
    pub(crate) fn after_item_on_exit(&self, span: rustc_span::Span) -> Option<&str> {
        let mut paths = self.drops.iter().filter(|d| d.exit_span.is_some_and(|s| s.source_equal(span)));
        let name = paths.next()?.after_item.as_deref()?;
        paths.all(|d| d.after_item.as_deref() == Some(name)).then_some(name)
    }
}

/// A head call operand whose loan reaches that call's result.
pub struct IteratorArgument {
    pub reaches_storage: bool,
    pub ends_after_call: Option<String>,
    pub site: rustc_span::Span,
    pub operand: rustc_span::Span,
    pub call: String,
    pub input: Option<IteratorHead>,
    pub loans: BTreeSet<usize>,
}

#[derive(Serialize)]
pub struct IteratorDrop {
    pub occurrence: Occurrence,
    #[serde(skip)]
    pub exit_span: Option<rustc_span::Span>,
    /// A definite item destructor on this same cleanup path, before storage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_item: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreviousOption {
    NoneOnAllPaths,
    NoneOrMoved,
}

#[derive(Clone, Debug)]
pub(crate) struct AssignmentWrite {
    pub at: rustc_middle::mir::Location,
    pub checked_index: bool,
    pub previous_option: Option<PreviousOption>,
    pub row: usize,
    pub runs: bool,
    pub skipped: bool,
    pub copy: bool,
    pub direct: bool,
    pub dest: Option<WriteColumn>,
    pub staged_move: Option<WriteColumn>,
    pub self_assignment: bool,
    pub drop_at: Option<rustc_middle::mir::Location>,
    pub replacing: Option<ReplacementDrop>,
}

/// A drawn place or the payload drawn on a Box's own column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WriteColumn {
    pub local: rustc_middle::mir::Local,
    pub name: String,
    pub payload: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReplacementDrop {
    pub how: DropHow,
    pub empty: bool,
    pub flag: bool,
    pub may_have_moved: bool,
    pub may_be_refilled: bool,
    pub moved_columns: Vec<WriteColumn>,
    pub box_parts: bool,
    pub box_has_allocation: bool,
    pub box_payload_maybe_moved: bool,
    pub contents_gone: bool,
    pub partial: Option<PartialDrop>,
    pub fields: Vec<ReplacementField>,
    /// RHS values reaching a shared replacement, sampled after evaluation.
    pub inputs: Vec<(rustc_span::Span, DropHow)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReplacementField {
    pub column: WriteColumn,
    pub conditional: bool,
    pub flag: bool,
    pub may_have_moved: bool,
    pub partial: Option<PartialDrop>,
    pub contents_gone: bool,
}

impl ReplacementDrop {
    pub(crate) fn on_input(&self, site: rustc_span::Span) -> Option<DropHow> {
        if self.how != DropHow::DropsIfInit { return Some(self.how); }
        let mut kinds = self.inputs.iter().filter(|(span, _)| site.contains(*span)).map(|(_, how)| *how);
        let first = kinds.next()?;
        Some(if kinds.all(|how| first == how) { first } else { self.how })
    }
}

pub(crate) struct DropMove {
    pub local: Local,
    pub fields: Vec<String>,
}

fn loop_states<S: serde::Serializer>(
    loops: &rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, LoopState>, s: S,
) -> Result<S::Ok, S::Error> {
    s.collect_seq(loops.values())
}

#[derive(Serialize)]
pub struct LoopState {
    #[serde(serialize_with = "location")]
    pub at: Location,
    pub row: usize,
    pub entry: State,
    pub head: State,
    pub next_iteration: Option<State>,
    pub continuation: Option<State>,
    pub edges: Vec<LoopEdge>,
    #[serde(skip)]
    pub(crate) exhaustion_releases: Vec<IteratorRelease>,
    /// #2020: the loans of `exhaustion_releases` that a path through the
    /// loop also ends inside it, before its exit (a `break` or `return`
    /// after the iterator's last `next`).
    #[serde(skip)]
    pub(crate) released_inside: BTreeSet<usize>,
    #[serde(skip)]
    pub constant_pruned_backedge: bool,
    /// Every run of the loop makes its first pass (`loop`, `while true`,
    /// a constant nonempty range): on the runtime CFG no path from its
    /// entry leaves through an exhaustion exit before a back edge.
    #[serde(skip)]
    pub always_enters: bool,
    #[serde(skip)]
    pub changes: BTreeMap<String, LoopChange>,
}

#[derive(Clone, Debug)]
pub(crate) struct IteratorRelease {
    /// (The iterator's storage, the state where its input is read and the
    /// cells either side of the release are read only by the #1884 unit
    /// test, `scope_tests`.)
    #[cfg(test)]
    pub storage: PlaceId,
    pub loan: usize,
    pub edge: Occurrence,
    #[cfg(test)]
    pub input_at: Location,
    #[cfg(test)]
    pub before: SyntheticCell,
    #[cfg(test)]
    pub after: SyntheticCell,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LoopEdgeKind {
    Entry,
    Backedge,
    Break,
    Exhaustion,
}

#[derive(Serialize)]
pub struct LoopEdge {
    #[serde(serialize_with = "location")]
    pub from: Location,
    #[serde(serialize_with = "location")]
    pub to: Location,
    #[serde(skip)]
    pub(crate) landing_row: Option<usize>,
    pub kind: LoopEdgeKind,
    pub runs: bool,
    #[serde(skip)]
    pub jump: Option<rustc_hir::HirId>,
    /// The shared cleanup, if it consists only of ending local storage.
    #[serde(skip)]
    pub(crate) shared_storage_ends: Option<BTreeSet<rustc_middle::mir::Local>>,
    pub state: State,
}

#[derive(Default)]
pub struct LoopChange {
    pub moved: bool,
    pub moved_part: bool,
    pub entry_empty_at_runtime: bool,
    pub wrote: bool,
    pub writes_on_all_exits: bool,
    pub carried: bool,
    pub moved_away: bool,
    pub wrote_away: bool,
    pub changes_next_iteration: bool,
    pub moved_at_break: bool,
    pub branch_move: bool,
    pub moved_at_exhaustion: bool,
}

#[derive(Default)]
pub struct ArmBoundaries {
    /// The first source row of any MIR entry used for this snapshot.
    pub entry_row: Option<usize>,
    pub entry: Option<State>,
    /// The first instruction after the test's storage cleanup, read on
    /// the executable arm entries that reach this source row.
    pub(crate) row_entry: Option<(usize, State)>,
    pub join: Option<State>,
    /// Source row of a normal join when all executable predecessors
    /// leave this arm on the same row.
    pub(crate) join_from_row: Option<usize>,
    /// At least one normal incoming edge belongs to this arm, and all
    /// edges contributing to its join snapshot execute on some path.
    pub(crate) join_runs: bool,
    pub(crate) join_references_only: bool,
}

fn conditional_joins<S: serde::Serializer>(
    joins: &rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, Join>, s: S,
) -> Result<S::Ok, S::Error> {
    s.collect_seq(joins.values())
}

#[derive(Serialize)]
pub struct Join {
    #[serde(serialize_with = "location")]
    pub at: Location,
    #[serde(skip)]
    pub(crate) continuation_row: Option<usize>,
    #[serde(flatten)]
    pub state: State,
    /// Checked incoming edges, including any edges that cannot execute.
    pub incoming: Vec<JoinEdge>,
    /// Moves on executable arms with no normal CFG route to this join.
    /// Kept apart from incoming edges: these paths contribute no join state.
    pub diverging: Vec<JoinDiverging>,
    #[serde(skip)]
    pub checked_only: bool,
    /// A checked-only join flows straight to an executable continuation
    /// where these places hold nothing on every path.
    #[serde(skip)]
    pub empty_at_runtime: BTreeSet<String>,
    /// Effects within the conditional on paths that reach its join.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub changes: BTreeMap<String, JoinChange>,
    /// A real write reaches this join on one edge. The other leaves the
    /// place empty (`Sometimes`), skips initialization only in borrowck
    /// (`Always`), or runs no write at all (`Skipped`).
    #[serde(skip)]
    pub assignments: BTreeMap<String, JoinAssignment>,
    /// Shared reference bindings that keep their existing value.
    #[serde(skip)]
    pub unchanged_shared_refs: BTreeMap<rustc_middle::mir::Local, SharedReferenceJoin>,
    #[serde(skip)]
    pub dead_implicit_else: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharedReferenceJoin {
    Unchanged,
    /// The binding no longer keeps at least one of its incoming loans live.
    LoanEnded,
}

#[derive(Serialize)]
pub struct JoinEdge {
    #[serde(serialize_with = "location")]
    pub from: Location,
    pub runs: bool,
    /// Index of the source arm selected on every executable path to this edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arm: Option<usize>,
    pub state: BTreeMap<String, &'static str>,
    #[serde(skip)]
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) synthetic: SyntheticCells,
}

#[derive(Serialize)]
pub struct JoinDiverging {
    #[serde(serialize_with = "location")]
    pub from: Location,
    pub moved: BTreeSet<String>,
    pub returns: bool,
}

impl Join {
    /// The single executable incoming edge on which this assignment
    /// leaves the local initialized at a mixed join.
    pub(crate) fn assignment_input(&self, column: &str) -> Option<(Location, Location)> {
        if self.assignments.get(column) != Some(&JoinAssignment::Sometimes) { return None; }
        let mut inputs = self.incoming.iter().filter(|edge| edge.runs && edge.state.get(column) == Some(&"own"));
        let from = inputs.next()?.from;
        inputs.next().is_none().then_some((from, self.at))
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct JoinChange {
    pub moved: bool,
    pub moves_on_all_paths: bool,
    pub wrote: bool,
    pub writes_on_all_paths: bool,
    pub entry_maybe: bool,
    /// Some continuing path can write a replacement after moving the old value.
    pub replaces_moved: bool,
    /// The join produced a value in a staging place which this destination receives.
    pub staged_result: bool,
    #[serde(skip)]
    pub(crate) result_store: Option<Location>,
    /// The condition or match guard itself moved this place.
    pub test_moved: bool,
    pub test_wrote: bool,
    pub test_writes_on_all_paths: bool,
    pub writes_away: bool,
    pub entry_own: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JoinAssignment {
    Sometimes,
    Always,
    Skipped,
}

pub struct BindingSource {
    /// Source local, pictured column, and the part taken by the binding.
    pub projected_move: Option<(rustc_middle::mir::Local, String, String)>,
    /// A fixed array slot used as the operand of a shared reference copy.
    pub(crate) fixed_array_copy: Option<(rustc_middle::mir::Local, String, String)>,
    pub location: rustc_middle::mir::Location,
    pub(crate) row: usize,
    pub runs: bool,
    pub declaration: rustc_middle::mir::Local,
    pub site: rustc_span::Span,
    pub into: String,
    pub from: Option<String>,
    /// The source's named enclosing fields and its named subplaces.
    pub parents: Vec<String>,
    pub covers: Vec<String>,
    pub moves: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OtherBindings {
    pub moves: BTreeSet<(String, String)>,
    pub retained: bool,
    /// Some sibling takes an unpictured projection, such as an enum payload.
    pub unpictured_move: bool,
}

impl OtherBindings {
    /// Compare complete sets of simultaneous MIR pattern bindings. A move
    /// of an enclosing place carries its fields; a field move takes only
    /// that field out of the enclosing place.
    pub fn for_place(sites: &[&BindingSource], declaration: rustc_middle::mir::Local, place: &str) -> Self {
        let mut result = Self::default();
        let declarations: BTreeSet<_> = sites.iter().map(|s| s.declaration).collect();
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for &s in sites { groups.entry(s.location.block).or_default().push(s); }
        for group in groups.values() {
            let mut touched = false;
            for s in group.iter().filter(|s| s.moves) {
                if s.covers.iter().chain(&s.parents).any(|p| p == place) {
                    touched = true;
                    if s.declaration != declaration {
                        if let Some(from) = &s.from {
                            result.moves.insert((from.clone(), s.into.clone()));
                        } else {
                            result.unpictured_move = true;
                        }
                    }
                }
            }
            if !touched && group.iter().all(|s| !s.moves || !s.covers.is_empty())
                && group.iter().map(|s| s.declaration).collect::<BTreeSet<_>>() == declarations {
                result.retained = true;
            }
        }
        result
    }
}

/// The source span of an arm that only the borrow checker reaches.
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug, Clone, Copy)]
pub struct ImaginaryEdgeId(pub rustc_span::Span);

pub struct ImaginaryEdge {
    pub id: ImaginaryEdgeId,
    pub entry: State,
    /// Borrow-checker states after this arm's written code on each row.
    pub after: BTreeMap<usize, State>,
    /// Borrow-checker state where this arm would rejoin executable code.
    pub join: State,
    /// Changes written on the dead arm, with runtime overlap marked.
    pub changes: BTreeMap<String, ImaginaryChange>,
    /// Places emptied while evaluating the scrutinee before matching.
    pub scrutinee_moves: BTreeSet<String>,
    /// Columns with live storage whose binding enters scope after its initializer.
    pub initializer_bindings: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ImaginaryChange {
    Move,
    Assign,
    AlsoChangesAtRuntime,
}

#[derive(Serialize)]
pub struct VarInfo {
    /// The column name the 2.x visitor gives it (`s`, `s₂`).
    pub name: String,
    pub local: usize,
    pub decl_line: usize,
    /// "owner" | "shared_ref" | "mut_ref"
    pub kind: VarKind,
    pub copy: bool,
    pub needs_drop: bool,
    pub ty: String,
    /// In a closure body: a captured variable of the enclosing body
    /// ("by_value" | "by_ref" | "by_mut_ref"); None for its own locals.
    pub capture: Option<CaptureKind>,
}

#[derive(Serialize)]
pub struct ColumnInfo {
    /// Compiler identity; the name below is presentation metadata.
    #[serde(skip)]
    pub place: PlaceId,
    #[serde(skip)]
    pub local: rustc_middle::mir::Local,
    pub name: String,
    /// Nearest displayed ancestor, obtained from the MIR place projection.
    #[serde(skip)]
    pub parent: Option<String>,
    /// The variable it belongs to.
    pub root: String,
    /// "var" | "field" | "box_payload"
    pub kind: ColumnKind,
    pub copy: bool,
    pub needs_drop: bool,
    #[serde(skip)]
    pub(crate) value_type: super::semantics::ValueType,
    /// It has fields this body can't name (private to another module):
    /// they have no columns, so its field columns aren't all of it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hidden_fields: bool,
    #[serde(skip)]
    pub array_len: Option<usize>,
    #[serde(skip)]
    pub is_box: bool,
    /// K10 (lfG1): a Box whose payload has a nonzero size, so it owns a
    /// heap allocation (a zero-sized payload has none, #1608).
    #[serde(skip)]
    pub box_allocates: bool,
}

impl BodyFacts {
    /// Resolve a registered column within its compiler local. The label selects
    /// column metadata only; a same-named local is never a candidate.
    pub(crate) fn registered_place(&self, local: Local, label: &str) -> Option<&PlaceId> {
        let mut places = self.columns.iter().filter(|c| c.local == local && c.name == label).map(|c| &c.place);
        let place = places.next()?;
        places.all(|other| other == place).then_some(place)
    }

    /// The deepest displayed ancestor of a compiler place. Display names
    /// are returned as metadata, and never participate in the selection.
    pub(crate) fn column(&self, place: &PlaceId) -> Option<&ColumnInfo> {
        self.columns.iter().filter(|column| column.place.contains(place))
            .max_by_key(|column| column.place.projection.len())
    }

    /// The drawn ancestor of an operand. A Box payload has a state-table
    /// cell but shares its Box's drawn column; its owned fields may have
    /// columns of their own.
    pub(crate) fn drawn_column(&self, place: &PlaceId) -> Option<&ColumnInfo> {
        self.columns.iter().filter(|column| column.kind != ColumnKind::BoxPayload && column.place.contains(place))
            .max_by_key(|column| column.place.projection.len())
    }
}

fn local<S: serde::Serializer>(local: &rustc_middle::mir::Local, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_u64(local.index() as u64)
}

fn optional_local<S: serde::Serializer>(local: &Option<rustc_middle::mir::Local>, s: S) -> Result<S::Ok, S::Error> {
    local.map(|l| l.index()).serialize(s)
}

/// Borrowed place relative to a displayed MIR reference slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReferenceTarget {
    Binding,
    Ancestor,
    Referent,
    NestedReferent,
    VariantPayload,
    Coerced,
    Part,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ReferenceType {
    pub mutable: bool,
    pub referent_needs_drop: bool,
}

/// The boundary at a displayed MIR effect. An ending edge may select one
/// successor independently of the other ways out of the instruction.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum SegmentPoint {
    Before(Location),
    After(Location),
    Edge { from: Location, to: Location },
}

pub(crate) type SyntheticCleanup = BTreeMap<(Location, PlaceId), BTreeMap<SegmentPoint, TempRemainder>>;

/// The borrow-checker's state of a compiler place with a synthetic column.
/// Drop remainders are kept separately because only executable paths drop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SyntheticCell {
    pub init: crate::facts::table::Init,
    pub reference_type: Option<ReferenceType>,
    pub absent: Vec<PlaceId>,
    pub maybe_absent: Vec<PlaceId>,
    pub lent: Vec<Lent>,
    pub may_lend: bool,
    pub holds: BTreeSet<usize>,
    /// The reference it holds is still in use (`liveness.rs`).
    pub(crate) live: super::liveness::Live,
    /// For an enum: what the moves that can reach here left in each variant
    /// they took fields from (`emptied`: every field that needs drop is
    /// gone; `kept`: some still own a value).
    pub variant_rest: Option<VariantRest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VariantRest {
    pub emptied: bool,
    pub kept: bool,
}

pub(crate) type SyntheticCells = BTreeMap<PlaceId, SyntheticCell>;

fn place_words<S: serde::Serializer>(words: &BTreeMap<PlaceId, String>, s: S) -> Result<S::Ok, S::Error> {
    words.iter().collect::<Vec<_>>().serialize(s)
}

#[derive(Serialize, Clone, Debug)]
pub struct LoanInfo {
    /// Display-only cache, made by `place_wording` while MIR types are available.
    /// Never used to resolve or compare holders.
    #[serde(serialize_with = "place_words")]
    pub(crate) place_words: BTreeMap<PlaceId, String>,
    #[serde(skip)]
    pub(crate) place_phrases: BTreeMap<PlaceId, super::place_wording::PlacePhrase>,
    #[serde(skip)]
    pub(crate) borrowed_type: Option<super::semantics::ValueType>,
    #[serde(skip)]
    pub(crate) borrow_target: Option<super::semantics::BorrowTarget>,
    /// Holders the fact layer names for this loan's ends that the walk's own
    /// slots never held: a killed reborrow's holder, or the carrier left after
    /// the loan's variable got another reference. The release planner owns
    /// such a loan (`ReleaseClass::NamedHolder`).
    #[serde(skip)]
    pub inherited_holders: BTreeSet<PlaceId>,
    /// D2: the loan's own variable, given another reference before this
    /// loan's release, when no other place carries the loan there. NLL's
    /// single lifetime of that variable is all that keeps it borrowed.
    #[serde(skip)]
    pub region_holder: Option<PlaceId>,
    #[serde(skip)]
    pub issue: Option<rustc_middle::mir::Location>,
    /// Base local of the actual borrowed place, including projected places.
    #[serde(serialize_with = "optional_local", skip_serializing_if = "Option::is_none")]
    pub lender_local: Option<rustc_middle::mir::Local>,
    /// The lender named by the fact, after compiler-inserted coercions are
    /// expressed through their written place. The borrow set retains the
    /// exact underlying borrowed place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lender_place: Option<PlaceId>,
    /// The borrowed place as the student writes it (`place_wording`): "the
    /// Some payload of o", "an element of v", `next` for a deref coercion's
    /// `**next`. `lender` is the model's identity label.
    #[serde(skip)]
    pub(crate) reference_label: Option<String>,
    #[serde(skip)]
    pub(crate) reference_phrase: Option<super::place_wording::PlacePhrase>,
    /// Type checking inserted the dereferences at this coercion site.
    #[serde(skip)]
    pub(crate) deref_coercion: bool,
    #[serde(skip)]
    pub(crate) reference_drop_holders: BTreeSet<PlaceId>,
    #[serde(skip)]
    pub(crate) reference_targets: BTreeMap<PlaceId, ReferenceTarget>,
    /// #2026: the reference local this loan borrows a part of the data
    /// behind, `&(*cur as Cons).1` for `cur: &List`: the borrowed place is
    /// `*cur` followed by a field or variant projection. Nothing of the
    /// reference itself is borrowed. Set for tracked and untracked loans.
    #[serde(skip)]
    pub(crate) part_behind_reference: Option<rustc_middle::mir::Local>,
    /// Private display fields wholly covered by the borrowed MIR place.
    #[serde(skip)]
    pub(crate) private_fields: BTreeSet<PlaceId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issued_on: Option<SwitchEdge>,
    /// Switch edges required to reach the MIR issuance, including enclosing
    /// decisions on other source rows. The row-local edge above is for layout.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub issuance_path: Vec<SwitchEdge>,
    pub loan: usize,
    /// "borrow": a borrow borrowck tracks (its `BorrowIndex`) of a user
    /// place. The others restrict no column (`columns` is empty, no `lent`
    /// entry); all but "temporary" have ids after borrowck's:
    /// - "caller": what a reference parameter holds (`self` of `&mut
    ///   self`): the caller's loan, `lender` `*p`, on the signature's row.
    ///   It is in use while the parameter is used or anything made from it
    ///   (a copy, a reborrow, a call's result) holds it; it ends where
    ///   nothing does, and doesn't end on a path that returns it.
    /// - "static": a reference to a constant (`"hi"`, a promoted `&5`) that
    ///   a variable keeps; `lender` is the constant as written.
    /// - "temporary": a borrow (tracked) of a MIR temporary that a variable
    ///   keeps (`let t = &String::from("x");`, `&make().0`): `lender` is the
    ///   temporary's code in parentheses, then the borrowed field.
    /// - "untracked": a borrow borrowck ignores because nothing can
    ///   conflict with it: a shared reborrow through a shared reference
    ///   (`&*r`, `&r.f`, the auto-ref of `r.len()`), or a borrow of an
    ///   immutable parameter that is never moved.
    pub source: LoanSource,
    pub line: usize,
    pub col: usize,
    /// The borrowed place as the source writes it (`s`, `p.a`, `v[_]`,
    /// `*b`, `(o as Some).0`).
    pub lender: String,
    /// The issued borrow is of the contents of a Box.
    #[serde(skip)]
    pub(crate) box_payload: bool,
    /// Field suffix of a temporary lender, resolved on its MIR type.
    /// The root is identified by lender_local even with identical source text.
    #[serde(skip)]
    pub(crate) temp_fields: Option<String>,
    /// Direct binding of a borrow of the whole temporary and whether
    /// that borrowed type has drop glue.
    #[serde(skip)]
    pub(crate) temp_borrow: Option<(rustc_middle::mir::Local, bool)>,
    #[serde(skip)]
    pub(crate) projected: Option<ProjectedPlace>,
    #[serde(skip)]
    pub(crate) payload: Option<ProjectedPlace>,
    /// The columns this loan restricts (every column whose place
    /// overlaps the borrowed place: `v` for `v[_]`, `p` and `p.a` for
    /// `p.a`).
    pub columns: BTreeSet<PlaceId>,
    /// Overlapping columns covered by the entire borrow, including a
    /// Box that lends its whole payload.
    #[serde(skip)]
    pub whole: BTreeSet<PlaceId>,
    #[serde(skip)]
    pub direct_holder: Option<PlaceId>,
    /// The direct destination keeps a reference to the borrowed reference slot.
    #[serde(skip)]
    pub holds_ref_slot: bool,
    #[serde(skip)]
    pub runs: bool,
    /// Conflicting columns for which the borrowed MIR place selects a field
    /// or element inside them. Dereferencing a whole Box alone is not a
    /// field or element borrow.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub part_of: BTreeSet<PlaceId>,
    /// "shared" | "mut" | "unique" (a closure's unique immutable
    /// capture: the closure may not mutate it, but nobody else may use it)
    pub kind: FactBorrowKind,
    /// A two-phase borrow (`v.push(v.len())`: reserved first, activated
    /// at the call).
    pub two_phase: bool,
    /// CR12: a two-phase borrow whose place is used while the borrow is
    /// only reserved, after its issue and before its activation (rustc's
    /// `TwoPhaseActivation` location), by MIR dominance: the other loans
    /// of that place taken there (`v.len()` in `v.push(v.len())`), which
    /// may be none where the place is only read (`s.set(s.n)`).
    #[serde(skip)]
    pub(crate) reserved_uses: Option<Vec<usize>>,
    /// #1717: the store, while the two-phase borrow is only reserved, that
    /// gives the reference it goes through a new reference (`q = &mut b`
    /// in `q.push({ q = &mut b; q.len() })`). Borrowck kills the loan
    /// there; the call still gets the reference reserved before it.
    #[serde(skip)]
    pub(crate) reserved_repoint: Option<Location>,
    /// CR13: the borrowed place is reached through a raw pointer's
    /// dereference (`&*p`): borrowck tracks no conflict with the pointer.
    #[serde(skip)]
    pub(crate) through_raw: bool,
    /// The reference the place is reached through (`r` for `&mut *r`,
    /// i.e. a reborrow): the presentation says "through r".
    pub through: Option<String>,
    /// Everyone who holds the loan at some point: the place it is stored
    /// in (`r`, a struct field `h.r`), and other compiler places that hold
    /// it (`s` after `let s = r;`). Who holds it on a
    /// given row: `Lent.holder`.
    pub holders: BTreeSet<PlaceId>,
    /// Destination reached from the issuing MIR store, before later carriers.
    /// This preserves the issue's display focus independently of set ordering.
    #[serde(skip)]
    pub initial_holder: Option<PlaceId>,
    /// The call it is passed to, when no variable keeps it
    /// (`push_str`, `len`, `println!`).
    pub to_call: Option<String>,
    /// Taken in a macro's expansion, or on an argument the expansion
    /// wraps (`println!("{s}")` borrows `s`): the macro, as written. A
    /// `macro_rules!` that pastes its argument unchanged leaves it
    /// ordinary code (rustc's MIR has no trace of the macro there).
    pub in_macro: Option<String>,
    /// Rows where the loan goes out of scope on some CFG edge, sorted and
    /// deduplicated (the edges themselves: the `BorrowEnd` events).
    pub end_lines: Vec<usize>,
    /// For a borrow through a reference (`through`: `&mut *a`, `&a.f` of a
    /// reference `a`, a caller's `&*self`): the loans that reference held
    /// where this one was taken, sorted. Giving this loan back gives it to
    /// `through`, which still holds those (the reborrow chain).
    pub made_through: Vec<usize>,
    /// The places whose own reference value is this loan: where it was
    /// stored (`r`, a field `h.r`, the parameter of a "caller" loan) and
    /// every copy or move of that reference (`let z = y;`, `S { ..s1 }`,
    /// `Holder { r: y }`). `holders`
    /// also has those that hold it only through a reborrow of it, a call's
    /// result or a reference to a holder.
    pub direct_holders: BTreeSet<PlaceId>,
    /// First direct installation in MIR collection order, for display focus.
    #[serde(skip)]
    pub(crate) direct_holder_focus: Option<PlaceId>,
    /// Exact projected stores that may install this loan's reference.
    /// The kind describes the stored reference, including a shared
    /// reference reached through an originally mutable loan.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holder_stores: Vec<HolderStore>,
    /// Named locals carrying the reference directly, including MIR copies and moves.
    #[serde(skip)]
    pub direct_locals: BTreeSet<rustc_middle::mir::Local>,
    /// F2 (cn2): the loan a match guard's binding is made from while the
    /// guard runs (MIR's `RefForGuard` local, `_5 = &_1` for `x if x < 0`):
    /// the binding's name and the guard as written (at most 30 characters).
    #[serde(skip)]
    pub(crate) guard: Option<(String, Option<String>)>,
    /// Variables that hold it through a call's result: the call was given
    /// the loan, or a reference to something holding it, and its result
    /// carries it (`let b = s.as_bytes();`, `let m = v.iter().max();`, `for
    /// item in list`), and copies of those. Named by the fields whose types
    /// carry the loan as rustc's lifetimes say: `pair<'a>(x: &'a mut A, y:
    /// &'a mut A) -> (&'a mut A, &'a mut A)` gives both loans to `t.0` and
    /// `t.1`, as borrowck counts them (which referent each field points to
    /// is in the callee's body, not this one's).
    pub via_call: BTreeSet<PlaceId>,
    /// The borrow isn't written in the source: a method call's auto-ref
    /// (`v.len()`), the reborrow of a reference that is passed on (`G(r)`,
    /// `Holder { r }`, `f(m)` with `m: &mut T`), a macro's. (Not for a
    /// parameter's, a constant's or a temporary's loan.)
    pub implicit: bool,
    /// Borrowck keeps this mutable call-argument loan in scope at the call's
    /// normal return block (e.g. `IndexMut::index_mut(&mut *rv, 0)` passed
    /// to `add(&mut rv[0])` or `rv[0].push('y')` on the same source row).
    #[serde(skip)]
    pub(crate) outlives_call: bool,
    /// A reborrow through a reference local (`*local`) whose local is directly
    /// assigned in MIR while this loan is still in scope in borrowck (e.g.
    /// `while let Some(n) = cur.as_mut() { cur = &mut n.next; }` or
    /// `slice = &mut slice[1..];`).
    #[serde(skip)]
    pub(crate) lender_reassigned_while_live: bool,
}

impl LoanInfo {
    /// Display focus follows the first MIR installation, independently of the
    /// local-number ordering of the holder set.
    pub(crate) fn first_direct_holder(&self) -> Option<&PlaceId> {
        self.direct_holder_focus.as_ref().or(self.direct_holders.first())
    }

    pub(crate) fn place_wording(&self, place: &PlaceId) -> Option<&str> {
        self.place_words.get(place).map(String::as_str)
    }

    pub(crate) fn place_phrase(&self, place: &PlaceId) -> Option<&super::place_wording::PlacePhrase> {
        self.place_phrases.get(place)
    }

    /// A reference to a constant (`"hi"`, a promoted `&5`): the fact
    /// layer's "static" record, not a borrowck loan (MIR stores the
    /// constant, `_4 = const "hi"`). It lends no place, so no text names a
    /// lender for it and no borrow of it ends. The one test every renderer
    /// and contract filter uses.
    pub(crate) fn is_constant(&self) -> bool {
        self.source == LoanSource::Static
    }

    pub(crate) fn target_for(&self, places: &[PlaceId]) -> super::semantics::BorrowTarget {
        use super::semantics::BorrowTarget;
        // This displayed reference column is the borrowed MIR place itself,
        // including a field slot such as h.r (not a dereference of that slot).
        if self.borrowed_type.is_some_and(|ty| ty.reference.is_some())
            && self.lender_place.as_ref().is_some_and(|p| places.contains(p)) {
            return BorrowTarget::BindingSlot;
        }
        let mut targets = places.iter().filter_map(|p| self.reference_targets.get(p));
        let target = targets.next().filter(|first| targets.all(|other| other == *first));
        match target {
            Some(ReferenceTarget::Binding | ReferenceTarget::Ancestor) => BorrowTarget::BindingSlot,
            Some(ReferenceTarget::Referent | ReferenceTarget::NestedReferent | ReferenceTarget::Coerced) => BorrowTarget::Referent,
            Some(ReferenceTarget::Part | ReferenceTarget::VariantPayload) => BorrowTarget::Projected,
            None => self.borrow_target.unwrap_or(BorrowTarget::Unknown),
        }
    }

    pub(crate) fn alternative_to(&self, other: &Self) -> bool {
        self.issuance_path.iter().any(|a| other.issuance_path.iter()
            .any(|b| a.switch == b.switch && a.successor != b.successor))
    }
}

/// One place's state after a row (or an arm of a row).
#[derive(Serialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Lent {
    pub loan: usize,
    /// "shared" | "mut" | "unique" (a closure's unique immutable capture)
    /// | "reserved" (a two-phase `&mut` before its activation: the place
    /// can still be read, as in `v.push(v.len())`).
    pub kind: LentKind,
    /// The variable whose value holds the loan on this row (`r`, or `h`
    /// for a field `h.r`; `s` once `let s = r;` ran), or the call / macro
    /// it was passed to.
    pub holder: String,
    #[serde(skip)]
    pub(crate) holder_place: Option<PlaceId>,
    /// The hidden iterator carries this loan at this boundary.
    #[serde(skip)]
    pub iterator: Option<rustc_middle::mir::Local>,
    /// The item move and its successor, when this boundary follows that edge on every path.
    #[serde(skip)]
    pub iterator_handoff: Option<(Location, Location)>,
    /// Named places proven to carry this loan here. Multiple independent
    /// holders need not denote the same borrow on every incoming path.
    #[serde(skip)]
    pub current: BTreeSet<String>,
    /// Compiler identities behind the current-holder display labels. Keep
    /// membership decisions independent of merged same-name table columns.
    #[serde(skip)]
    pub(crate) current_places: BTreeSet<PlaceId>,
    /// References proved to contain this loan's value after a call.
    #[serde(skip)]
    pub(crate) forwarded_to: BTreeSet<PlaceId>,
    /// The drop-use origins of this holder carry the loan to a reassignment drop.
    #[serde(skip)]
    pub drop_holder: Option<DropLoanHolder>,
    /// The column is a reference and the loan is of a strict part of what
    /// it points to (`self.items` through `self: &mut Bag`): the reference
    /// itself stays usable for the other parts (#1073).
    #[serde(skip)]
    pub referent_part: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropLoanHolder {
    pub name: String,
    pub some_paths: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolderType {
    /// The local matters when different bindings share a display column.
    OptionRef { local: usize, copy: bool },
    /// A primitive sharing a column with an Option cannot hold borrows.
    Primitive,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// Field paths moved out on every path.
    pub moved: Vec<String>,
    /// Field paths moved out on some paths.
    pub maybe: Vec<String>,
}

pub struct ResidualDrop {
    pub local: rustc_middle::mir::Local,
    pub site: rustc_span::Span,
    pub path: Option<String>,
    pub how: DropHow,
    /// The initialized paths come from assignments and no move can
    /// explain why the drop is conditional.
    pub only_assigned: bool,
    pub flag: bool,
    /// A temporary contains a value previously moved from this place.
    pub staged: Option<(ResidualStaging, StagedDrop)>,
    /// cx-rv3-lfL K5: for a staged drop, the MIR temporary the residual
    /// edge drops (the half-built value holding what was moved from this
    /// place: `(left,)` of `((left,), right?)`, `Box::new(s)`'s Box).
    pub staged_temp: Option<rustc_middle::mir::Local>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResidualStaging {
    Operand,
    Constructed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StagedDrop {
    Resource,
    Value,
    VariantPayload { variant: String, payload: String },
}

/// What happens to the named fields of a partially moved aggregate at a
/// drop site. These lists come from the executable CFG at that site.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartialDrop {
    /// The elaborated drop ladder for this place tests a Boolean.
    pub flag: bool,
    pub moved: Vec<String>,
    pub conditional: Vec<String>,
    /// Only a replacement can reach the drop of these fields.
    pub refilled: Vec<String>,
    /// The two conditional fields have complementary initialized paths.
    pub one_of_two: bool,
    pub dropped: Vec<String>,
    /// A value was taken from inside this field, which still has a column.
    pub payloads_moved: Vec<String>,
    pub payloads_conditional: Vec<String>,
    /// No value inside this enum field reaches its destructor.
    pub payloads_empty: Vec<String>,
    pub variant_drops: Vec<VariantDrop>,
    pub drops_resource: bool,
    /// Part of the drop has no named field.
    pub incomplete: bool,
}

/// Drop information for a variant of a partially moved enum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariantDrop {
    pub column: String,
    pub variant: String,
    pub payload: VariantPayload,
    /// The drop ladder tests a Boolean guarding the downcast move path.
    pub tracks_variant_init: bool,
    /// A tested Boolean guards the variant payload.
    pub payload_flag: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VariantPayload {
    Empty,
    Copy(String),
    Moved(String),
    Conditional(String),
}

/// The borrow checker considers both a skipped assignment and a move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MixedInit {
    pub may_hold_value: bool,
    pub may_hold_value_at_runtime: bool,
    pub whole_move: bool,
    pub imaginary_move: bool,
    /// At a join, a write reaches it from one arm and another skips it.
    pub assigned_in_some_arms: bool,
}

/// States of the columns after a row, as the next row sees them.
#[derive(Serialize, Clone, Default)]
pub struct State {
    /// Exact compiler places for the displayed state entries. Labels are
    /// serialization metadata; table consumers use these identities.
    #[serde(skip)]
    pub(crate) places: BTreeMap<String, PlaceId>,
    #[serde(skip)]
    pub(crate) synthetic: SyntheticCells,
    /// The MIR local for the active place on a presentation column. A boundary
    /// reached with different sibling bindings has no single local for it.
    #[serde(skip)]
    pub locals: BTreeMap<String, Option<rustc_middle::mir::Local>>,
    /// column -> "own" | "moved" | "maybe" | "partly" | "unassigned"
    pub state: BTreeMap<String, &'static str>,
    /// For "partly" columns (and "own" columns some of whose fields may
    /// have been moved): which fields.
    pub parts: BTreeMap<String, Parts>,
    /// column -> loans in scope that restrict it.
    pub lent: BTreeMap<String, Vec<Lent>>,
    /// For a "maybe" column: "moved" (moved out on some way here),
    /// "unassigned" (never given a value on some way here) or "imaginary"
    /// (moved only on a way borrowck checks but that never runs: an
    /// or-pattern's unreachable alternative; still not usable).
    pub cause: BTreeMap<String, &'static str>,
    /// For wording where both a move and a skipped assignment reach the
    /// boundary. Runtime drop wording uses the executable paths (Q5).
    #[serde(skip)]
    pub mixed_init: BTreeMap<String, MixedInit>,
    /// variable column (a whole local: `r`, `h`; not a field column such
    /// as `h.r` or `p.0`) -> the loans its value keeps borrowed where the
    /// next row of the same path starts, as the borrow checker counts
    /// them: the loans its origins contain at the last point of the row's
    /// path and at the next row's first point (Polonius
    /// `origin_contains_loan_at`), by loan id, sorted. A dead reference
    /// (no later use), a moved-out or unassigned variable, holds none;
    /// columns that hold none are left out. This can be more than what it
    /// points to when it runs: a field overwrite (`h.r = &b`) leaves `a`'s
    /// loan in `h`, and a copy made before it (`let old = h.r`) gets `b`'s
    /// too, as rustc counts them.
    pub holds: BTreeMap<String, Vec<usize>>,
    /// Unchanged parameter slots whose caller loan still flows through a
    /// reborrow, even after the parameter's own origin stops being live.
    #[serde(skip)]
    pub(crate) caller_reborrow: BTreeSet<rustc_middle::mir::Local>,
    /// An initialized reference whose slot or current referent is still borrowed.
    #[serde(skip)]
    pub(crate) lent_references: BTreeSet<String>,
    /// Reference columns whose slot is still in use here (`liveness.rs`).
    #[serde(skip)]
    pub(crate) live_references: BTreeSet<String>,
    /// Reference projections use the origins of their own MIR place.
    #[serde(skip)]
    pub(crate) field_holds: BTreeMap<String, BTreeSet<usize>>,
    /// Active MIR types for Option reference holders and primitives that
    /// share their display columns.
    #[serde(skip)]
    pub holder_types: BTreeMap<String, HolderType>,
    #[serde(skip)]
    pub(crate) reference_types: BTreeMap<String, ReferenceType>,
    #[serde(skip)]
    pub(crate) reference_moved_with: BTreeMap<String, String>,
    /// A loan through this slot can outlast the reference value it used.
    #[serde(skip)]
    pub(crate) replaced_references: BTreeSet<(String, usize)>,
    /// Both the original and a replacement can reach this boundary.
    #[serde(skip)]
    pub(crate) maybe_replaced_references: BTreeSet<(String, usize)>,
    #[serde(skip)]
    pub(crate) reference_carriers: BTreeMap<usize, BTreeSet<String>>,
    /// Initialized ManuallyDrop wrappers whose contents a resolved unsafe
    /// call took out on at least one real path to this boundary.
    #[serde(skip)]
    pub manually_taken: BTreeMap<String, Extraction>,
    /// Loans live through an Option field or a reference to the whole Option.
    #[serde(skip)]
    pub option_holds: BTreeMap<String, Vec<usize>>,
    /// Borrow checking permits an empty place here, but every executable
    /// path reaches this boundary with the place initialized.
    #[serde(skip)]
    pub always_assigned: BTreeSet<String>,
    /// agg5 (#995): borrow checking sees the place maybe unassigned, but no
    /// path that runs leaves it unassigned (it was given a value on each,
    /// though it may since have been moved out or dropped): only a path
    /// that never runs, an irrefutable `if let`'s else edge, skips the
    /// assignment. Unlike `always_assigned`, not that it holds a value here.
    #[serde(skip)]
    pub assigned_on_running_paths: BTreeSet<String>,
    /// The runtime paths all moved the place, but borrow checking still
    /// counts a path that holds a value (a write only a dead path reaches).
    #[serde(skip)]
    pub borrowck_maybe: BTreeSet<String>,
    /// Places proved empty by an explicitly supplied executable continuation.
    #[serde(skip)]
    pub runtime_empty: BTreeSet<(rustc_middle::mir::Local, String)>,
    /// A partial value whose remaining fields have no destructor to run.
    #[serde(skip)]
    pub partial_without_drop: BTreeSet<String>,
    /// For a possibly empty place, a later assignment before scope exit on
    /// every (true) or only some (false) continuing runtime paths.
    #[serde(skip)]
    pub reassigned: BTreeMap<String, bool>,
    /// A cleanup edge before the next write can drop the previous value.
    #[serde(skip)]
    pub unwind_before_write: BTreeSet<String>,
    /// Only at an expression join: a move inside an arm reaches one
    /// executable incoming edge and another still owns the value.
    #[serde(skip)]
    pub moved_in_arm: BTreeSet<String>,
    /// A real CFG path to this boundary can bypass all the live loans
    /// of the strongest kind restricting the column.
    #[serde(skip)]
    pub may_lend: BTreeSet<String>,
    /// Columns a part of which, with no name of its own (an enum payload),
    /// was moved out on some paths only (`parts` can't list it).
    #[serde(skip)]
    pub unnamed_maybe: BTreeSet<String>,
    /// A Box whose payload is missing on some incoming paths.
    #[serde(skip)]
    pub maybe_empty_box: BTreeSet<String>,
    /// Named values whose origins contain a live loan at this boundary.
    #[serde(skip)]
    pub holder_sources: BTreeMap<String, BTreeSet<usize>>,
    #[serde(skip)]
    pub(crate) occupancy: BTreeMap<String, super::semantics::Occupancy>,
    #[serde(skip)]
    pub(crate) value_types: BTreeMap<String, super::semantics::ValueType>,
}

#[derive(Serialize, Default)]
pub struct Row {
    pub line: usize,
    /// Executable MIR points supplying this row's common post-row state.
    /// Provenance uses the same points, including macro rows and completed
    /// bindings with no separate drawing-model sample.
    #[serde(skip)]
    pub(crate) provenance_points: Vec<Location>,
    /// A single forward MIR edge with no join or fork. Blank display rows
    /// up to this successor lie on the same path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continues_to: Option<usize>,
    /// The compiler source scopes and dominating arm entries of each exit.
    #[serde(skip)]
    pub(crate) arm_paths: Vec<Vec<super::SourceArm>>,
    #[serde(skip)]
    pub(crate) before_arm_paths: Vec<Vec<super::SourceArm>>,
    /// The sides of a shared source row, grouped by the selected MIR leg.
    #[serde(skip)]
    pub(crate) leg_entries: Vec<(Vec<super::SourceArm>, State)>,
    #[serde(skip)]
    pub(crate) leg_exits: Vec<(Vec<super::SourceArm>, State)>,
    /// Forward CFG edges grouped by destination row. Each edge retains
    /// both compiler paths, including edges that enter or leave an arm.
    #[serde(skip)]
    pub(crate) arm_continuations: BTreeMap<usize, Vec<RowContinuation>>,
    /// The columns' states after the row, as the next row of the same
    /// path sees them. A row with no MIR location on a path that goes on
    /// (blank, `} else {`, the `};` of a `let ... else { return }`) is
    /// absent or has empty maps: the previous row's state holds.
    #[serde(flatten)]
    pub after: State,
    /// State on forward edges entering this row, before its first effect.
    /// Used for the straight segment that meets it, including at CFG joins.
    #[serde(skip)]
    pub before: Option<State>,
    /// Incoming states for scoped columns, restricted to MIR entries on
    /// which their storage may be live. Each state describes one column.
    #[serde(skip)]
    pub(crate) before_scope_end: BTreeMap<String, State>,
    /// Whether any of this row's forward incoming edges can execute.
    #[serde(skip)]
    pub runtime_entry: Option<bool>,
    /// Bindings initialized by a labeled-block result on this row,
    /// at the end of the row on paths through MIR's completed-binding read.
    #[serde(skip)]
    pub completed_bindings: Vec<State>,
    #[serde(skip)]
    pub block_end: bool,
    /// Snapshot at the MIR read of a completed statement binding.
    #[serde(skip)]
    pub completed_let: bool,
    /// The row's code that runs leaves it only by jumps past the next row
    /// the paths come into (`break k;`, `return i;`).
    #[serde(skip)]
    pub jumps: bool,
    /// Events on the row, in MIR evaluation order.
    pub facts: Vec<Ev>,
    #[serde(skip)]
    pub partial_drops: Vec<(Option<rustc_span::Span>, PlaceId, PartialDrop)>,
    /// Several arms of one branch on this row (`if c { a } else { b }`
    /// on one line): each arm's own state at its exit. Recorded for the
    /// presentation layer; how to draw them is a design decision.
    pub arms: Vec<Arm>,
}

pub(crate) struct RowContinuation {
    pub from: Vec<super::SourceArm>,
    pub to: Vec<super::SourceArm>,
    pub state: State,
}

/// Coordinates in borrowck MIR, serialized independently of rustc's debug format.
pub(super) fn location<S: serde::Serializer>(loc: &Location, s: S) -> Result<S::Ok, S::Error> {
    (loc.block.index(), loc.statement_index).serialize(s)
}

pub(super) fn optional_location<S: serde::Serializer>(loc: &Option<Location>, s: S) -> Result<S::Ok, S::Error> {
    loc.map(|l| (l.block.index(), l.statement_index)).serialize(s)
}

fn block<S: serde::Serializer>(bb: &BasicBlock, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_u64(bb.index() as u64)
}

/// A normal successor of one SwitchInt in this body. Several switch values
/// leading to the same block take the same CFG edge.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub struct SwitchEdge {
    #[serde(serialize_with = "location")]
    pub switch: Location,
    #[serde(serialize_with = "block")]
    pub successor: BasicBlock,
}

#[derive(Serialize)]
pub struct SwitchExit {
    #[serde(flatten)]
    pub edge: SwitchEdge,
    #[serde(skip)]
    pub branch: Option<rustc_hir::HirId>,
    /// Pattern whose MatchCmp result is being tested, before any guard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tested_pattern: Option<usize>,
    /// Drawn arm entered, when this test commits to one.
    pub arm: Option<usize>,
}

/// The effect of drop elaboration on one displayed place. Ending storage
/// is a separate event from running drop glue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScopeDrop {
    Storage,
    ExitStorage,
    ByPath,
    Empty,
    Whole,
    Conditional,
    Remaining,
}

impl ScopeDrop {
    pub(crate) fn runs(self) -> bool {
        matches!(self, Self::Whole | Self::Conditional | Self::Remaining | Self::ByPath)
    }

    pub(super) fn from_how(how: DropHow) -> Self {
        match how {
            DropHow::Drops => Self::Whole,
            DropHow::DropsIfInit => Self::Conditional,
            DropHow::DropsRest => Self::Remaining,
            DropHow::NothingToDrop => Self::Empty,
        }
    }
}

/// Initialized and missing array slots at one MIR drop. Names label typed
/// ConstantIndex projections, including indices expanded from a Subslice.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScopeArray {
    pub empty_payload: Vec<String>,
    pub moved_payload: Vec<String>,
    pub absent_variant: Vec<(String, String)>,
    pub may_be_refilled: bool,
    pub moved: Vec<String>,
    pub conditional: Vec<String>,
    pub left: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScopeEnd {
    /// Exact compiler place retained by the cleanup producer.
    pub place: PlaceId,
    /// Borrowck MIR effects whose cleanup this record describes, including
    /// shared cleanup displayed separately from its source exit.
    pub effect_locations: BTreeSet<Location>,
    pub inputs: BTreeSet<ScopeInput>,
    pub definitely_initialized: bool,
    /// This edge is an alternative to the normal return of a call.
    pub optional_unwind: bool,
    pub legs: Vec<rustc_span::Span>,
    pub array: Option<ScopeArray>,
    pub partial: Option<PartialDrop>,
    pub span: rustc_span::Span,
    /// Ordinary storage boundary, also when an inline exit stands in for it.
    pub boundary: usize,
    pub has_value: bool,
    pub payload_moved: bool,
    pub payload_maybe: bool,
    pub box_contents_need_drop: Option<bool>,
    pub box_has_allocation: bool,
    pub row: usize,
    pub site: Option<rustc_span::Span>,
    pub effect: ScopeDrop,
    /// The drop elaborated for this exit tests a runtime drop flag.
    pub flag: bool,
    /// Correlated MIR branches leave the place empty on this exit.
    pub empty_after_refinement: bool,
    /// Every incoming MIR path selected a fieldless variant, without a
    /// subsequent replacement. Used by the single-source exit wording.
    pub fieldless_on_exit: bool,
    /// Some variants have no droppable payload and the enum has no Drop
    /// implementation of its own. Whole-slot initialization alone does
    /// not establish that a resource exists on this exit.
    pub may_have_empty_variant: bool,
    pub flag_on_some_paths: bool,
    /// Field indices in declaration order within this MIR local.
    pub field_order: Vec<usize>,
    pub moved: bool,
    pub unassigned: bool,
    /// D5: a drop-flag scope end reached only through one loop's exits,
    /// each of which leaves the place surely holding its value or surely
    /// moved: what each way out of the loop leaves to drop.
    pub loop_exits: Option<Vec<LoopExitDrop>>,
}

/// How a loop was left on the way to a scope end (D5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LoopExitWay {
    /// A `break` on this source line.
    Break(usize),
    /// A `while` loop's condition was false.
    Condition,
    /// A `for` loop's iterator ran out.
    Exhausted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LoopExitDrop {
    pub way: LoopExitWay,
    /// The place holds its value on this exit, so the scope end drops it.
    pub drops: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ScopeInput {
    Normal { effect: Occurrence, incoming: Option<SegmentPoint> },
    Exit(SegmentPoint),
    Unlocated,
}

impl ScopeEnd {
    #[cfg(test)]
    pub(crate) fn is_exact_initialized_normal(&self) -> bool {
        self.has_initialized_input() && self.normal_effect().is_some()
    }

    fn has_initialized_input(&self) -> bool {
        self.definitely_initialized
            && matches!(self.effect, ScopeDrop::Storage | ScopeDrop::Whole)
            && !self.payload_moved && !self.payload_maybe
    }

    pub(crate) fn display_input(&self) -> Option<SegmentPoint> {
        self.has_initialized_input().then_some(())?;
        self.input()
    }

    /// The selected occurrence can have a partial, moved or uninitialized
    /// input. The row planner draws that state up to the cleanup mark.
    pub(crate) fn input(&self) -> Option<SegmentPoint> {
        match self.single_input()? {
            ScopeInput::Normal { effect, .. } => Some(SegmentPoint::Before(effect.at)),
            ScopeInput::Exit(point) => Some(point),
            ScopeInput::Unlocated => None,
        }
    }

    pub(crate) fn single_input(&self) -> Option<ScopeInput> {
        self.inputs.first().copied().filter(|_| self.inputs.len() == 1)
    }

    pub(crate) fn normal_effect(&self) -> Option<Occurrence> {
        let ScopeInput::Normal { effect, .. } = self.single_input()? else { return None };
        Some(effect)
    }

    /// A collapsed column can summarize several incoming edges of one
    /// destructor. Keep only the properties shared by those occurrences.
    pub(crate) fn across(ends: &[&Self]) -> Option<Self> {
        let mut end = (*ends.iter().min_by_key(|e| (e.span, e.boundary, e.row))?).clone();
        end.inputs.extend(ends.iter().flat_map(|end| end.inputs.iter().copied()));
        end.effect_locations.extend(ends.iter().flat_map(|end| end.effect_locations.iter().copied()));
        end.definitely_initialized = ends.iter().all(|e| e.definitely_initialized);
        let same_site = ends.iter().all(|e| e.site == end.site);
        if !ends.iter().all(|e| e.span == end.span) && !(same_site && end.site.is_some()) { return None; }
        end.legs.retain(|leg| ends.iter().all(|e| e.legs.contains(leg)));
        if !ends.iter().all(|e| e.array == end.array) { end.array = None; }
        if !ends.iter().all(|e| e.partial == end.partial) { end.partial = None; }
        end.flag = ends.iter().all(|e| e.flag);
        end.empty_after_refinement = ends.iter().all(|e| e.empty_after_refinement);
        end.fieldless_on_exit = ends.iter().all(|e| e.fieldless_on_exit);
        end.flag_on_some_paths = !end.flag && ends.iter().any(|e| e.flag || e.flag_on_some_paths);
        if !ends.iter().all(|e| e.effect == end.effect) {
            end.effect = if end.flag && !ends.iter().any(|e| e.effect == ScopeDrop::ByPath) {
                ScopeDrop::Conditional
            } else if same_site {
                ScopeDrop::ByPath
            } else { return None };
        }
        end.moved = ends.iter().any(|e| e.moved);
        end.unassigned = ends.iter().any(|e| e.unassigned);
        end.payload_moved = ends.iter().all(|e| e.payload_moved);
        end.payload_maybe = ends.iter().any(|e| e.payload_maybe || e.payload_moved != end.payload_moved);
        end.has_value = ends.iter().any(|e| e.has_value);
        end.optional_unwind = ends.iter().all(|e| e.optional_unwind);
        if !same_site { end.site = None; }
        Some(end)
    }
}

#[derive(Default, Debug, Clone)]
pub(crate) struct ScopeEnds {
    /// Arguments moved directly into the future returned by an async wrapper.
    pub(crate) future_arguments: BTreeSet<rustc_middle::mir::Local>,
    /// Unnamed ABI arguments that drop a wholly initialized value on ordinary exits.
    pub(crate) whole_argument_drops: BTreeSet<rustc_middle::mir::Local>,
    /// Calls with no normal successor, observed while the local's storage is live.
    /// These mark the end of a timeline even when no destructor executes.
    pub(crate) terminal_calls: BTreeMap<rustc_middle::mir::Local, Vec<(rustc_span::Span, usize)>>,
    pub(crate) terminal_points: BTreeMap<rustc_span::Span, BTreeSet<Location>>,
    pub(crate) boundaries: BTreeMap<rustc_middle::mir::Local, rustc_span::Span>,
    /// Named bindings whose storage never becomes live in executable MIR.
    pub(crate) unreachable: BTreeMap<rustc_middle::mir::Local, bool>,
    /// Lexical storage boundaries that exist on checked paths only.
    pub(crate) unreached_boundaries: BTreeSet<rustc_middle::mir::Local>,
    places: BTreeMap<rustc_middle::mir::Local, BTreeMap<String, Vec<ScopeEnd>>>,
}

impl ScopeEnds {
    pub(super) fn insert(&mut self, local: rustc_middle::mir::Local, column: &str, end: ScopeEnd) {
        let ends = self.places.entry(local).or_default().entry(column.to_owned()).or_default();
        // Effect identity is additive renderer metadata. Preserve the
        // existing coalescing of otherwise identical scope descriptions.
        if let Some(existing) = ends.iter_mut().find(|existing| {
            let mut candidate = end.clone();
            candidate.effect_locations = existing.effect_locations.clone();
            candidate == **existing
        }) {
            existing.effect_locations.extend(end.effect_locations);
        } else {
            ends.push(end);
        }
    }

    pub(super) fn ends_mut(&mut self) -> impl Iterator<Item = (&String, &mut ScopeEnd)> {
        self.places.values_mut().flat_map(|paths| paths.iter_mut().flat_map(|(name, ends)| ends.iter_mut().map(move |end| (name, end))))
    }

    pub(crate) fn for_place(&self, local: rustc_middle::mir::Local, column: &str) -> &[ScopeEnd] {
        self.places.get(&local).and_then(|paths| paths.get(column)).map_or(&[], Vec::as_slice)
    }

    pub(super) fn initialized_inputs(&self) -> impl Iterator<Item = SegmentPoint> + '_ {
        self.places.values().flat_map(|paths| paths.values().flatten())
            .filter_map(ScopeEnd::display_input)
    }

    pub(super) fn inputs(&self) -> impl Iterator<Item = SegmentPoint> + '_ {
        self.located_inputs().map(|(_, point)| point)
    }

    pub(super) fn located_inputs(&self) -> impl Iterator<Item = (Local, SegmentPoint)> + '_ {
        self.places.iter().flat_map(|(&local, paths)| paths.values().flatten()
            .filter_map(move |end| Some((local, end.input()?))))
    }

    pub(super) fn normal_inputs(&self) -> impl Iterator<Item = (&PlaceId, usize, SegmentPoint)> + '_ {
        self.places.values().flat_map(|paths| paths.values().flatten())
            .filter_map(|end| Some((&end.place, end.row, SegmentPoint::Before(end.normal_effect()?.at))))
    }

    pub(crate) fn at_exit(&self, site: rustc_span::Span) -> impl Iterator<Item = (rustc_middle::mir::Local, &str, ScopeEnd)> {
        self.places.iter().flat_map(move |(&local, paths)| paths.iter().filter_map(move |(name, ends)| {
            let incoming: Vec<_> = ends.iter().filter(|end| end.site == Some(site)).collect();
            Some((local, name.as_str(), ScopeEnd::across(&incoming)?))
        }))
    }
}

/// One execution site in this body. Drops on two early exits can execute the
/// same MIR instruction. A borrow can end on just one successor of that site.
#[derive(Hash, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize)]
pub struct Occurrence {
    #[serde(serialize_with = "location")]
    pub at: Location,
    #[serde(serialize_with = "optional_location", skip_serializing_if = "Option::is_none")]
    pub exit: Option<Location>,
    #[serde(serialize_with = "optional_location", skip_serializing_if = "Option::is_none")]
    pub successor: Option<Location>,
}

#[cfg(test)]
impl Occurrence {
    pub(crate) fn at(at: Location) -> Self { Self { at, exit: None, successor: None } }
}

#[derive(Serialize)]
pub struct Arm {
    pub edge: SwitchEdge,
    #[serde(skip)]
    pub runs: bool,
    #[serde(skip)]
    pub runs_at_runtime: bool,
    /// Index of the branch on this row (one per `SwitchInt` with arms
    /// here), and of the arm within it (MIR successor order).
    pub branch: usize,
    pub arm: usize,
    /// The arm this branch sits in, when branches nest on one row
    /// (`else if`): an index into the row's `arms`.
    pub parent: Option<usize>,
    /// Source columns (1-based, chars) the arm's code spans on the row.
    pub col_lo: usize,
    pub col_hi: usize,
    /// A reachable MIR edge leaves the arm's locations on this row, or
    /// one of those locations terminates execution in this body.
    #[serde(skip)]
    pub has_exit: bool,
    /// State on the continuing exits of an arm with a nested switch.
    #[serde(skip)]
    pub continuing: Option<State>,
    #[serde(flatten)]
    pub after: State,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DropRoute {
    #[default]
    Normal,
    Shared,
    ExitOnly,
    Unwind,
}

impl DropRoute {
    fn is_normal(&self) -> bool {
        *self == Self::Normal
    }
}

/// A slot carrying the loan on an ending edge. The local index distinguishes
/// bindings sharing a display column. Named slots include their field path;
/// a hidden for-loop iterator has the name `<iterator>`.
#[derive(Serialize, Clone, Debug)]
pub struct EndPlace {
    pub local: usize,
    /// The complete MIR projection, independent of the presentation name.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projection: Vec<EndProjection>,
    pub name: String,
    #[serde(skip)]
    pub(crate) phrase: Option<super::place_wording::PlacePhrase>,
}

#[derive(Serialize, Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum EndProjection {
    Deref,
    Field(usize),
    Index(usize),
    ConstantIndex { offset: u64, min_length: u64, from_end: bool },
    Subslice { from: u64, to: u64, from_end: bool },
    Downcast(usize),
    OpaqueCast(String),
    UnwrapUnsafeBinder(String),
}

/// A place within this MIR body. No display name participates in equality.
#[derive(Serialize, Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlaceId {
    #[serde(serialize_with = "local")]
    pub local: rustc_middle::mir::Local,
    pub projection: Vec<EndProjection>,
}

impl PlaceId {
    pub(crate) fn local(local: Local) -> Self {
        Self { local, projection: Vec::new() }
    }

    pub(crate) fn contains(&self, other: &Self) -> bool {
        self.local == other.local && other.projection.starts_with(&self.projection)
    }

    pub(crate) fn new<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, p: rustc_middle::mir::Place<'tcx>) -> Self {
        use rustc_middle::mir::ProjectionElem::*;
        let projection = p.projection.iter().map(|step| match step {
            Deref => EndProjection::Deref,
            Field(f, _) => EndProjection::Field(f.index()),
            Index(i) => EndProjection::Index(i.index()),
            ConstantIndex { offset, min_length, from_end } => EndProjection::ConstantIndex { offset, min_length, from_end },
            Subslice { from, to, from_end } => EndProjection::Subslice { from, to, from_end },
            Downcast(_, v) => EndProjection::Downcast(v.index()),
            OpaqueCast(ty) => EndProjection::OpaqueCast(format!("{:032x}", tcx.type_id_hash(ty))),
            UnwrapUnsafeBinder(ty) => EndProjection::UnwrapUnsafeBinder(format!("{:032x}", tcx.type_id_hash(ty))),
        }).collect();
        Self { local: p.local, projection }
    }
}

impl EndPlace {
    pub(crate) fn id(&self) -> PlaceId {
        PlaceId { local: Local::from_usize(self.local), projection: self.projection.clone() }
    }
    pub(crate) fn matches<'tcx>(&self, tcx: rustc_middle::ty::TyCtxt<'tcx>, p: rustc_middle::mir::Place<'tcx>) -> bool {
        self.id() == PlaceId::new(tcx, p)
    }

    pub(crate) fn new<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, p: rustc_middle::mir::Place<'tcx>, name: String) -> Self {
        let place = PlaceId::new(tcx, p);
        Self { local: place.local.index(), projection: place.projection, name, phrase: None }
    }

    pub(crate) fn with_phrase<'tcx>(tcx: rustc_middle::ty::TyCtxt<'tcx>, p: rustc_middle::mir::Place<'tcx>, phrase: super::place_wording::PlacePhrase) -> Self {
        let place = PlaceId::new(tcx, p);
        let name = phrase.to_plain();
        Self { local: place.local.index(), projection: place.projection, name, phrase: Some(phrase) }
    }

    pub(crate) fn to_html(&self) -> String {
        self.phrase.as_ref().map_or_else(
            || crate::svg_generator::hover_messages::code_html(&self.name),
            super::place_wording::PlacePhrase::to_html,
        )
    }
}

impl PartialEq for EndPlace {
    fn eq(&self, other: &Self) -> bool {
        self.local == other.local && self.projection == other.projection
    }
}

impl Eq for EndPlace {}

impl PartialOrd for EndPlace {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}

impl Ord for EndPlace {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (&self.local, &self.projection).cmp(&(&other.local, &other.projection))
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct HolderStore {
    #[serde(flatten)]
    pub place: EndPlace,
    pub occurrence: Occurrence,
    pub kind: FactBorrowKind,
    /// Every reaching source of the stored reference was identified.
    pub complete: bool,
}

/// A holder along a reaching MIR value transfer. `assigned_at` is the
/// defining basic block and statement index when the definition is unique.
#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HolderStep {
    #[serde(flatten)]
    pub place: EndPlace,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assigned_at: Option<(usize, usize)>,
}

/// An actual value read along the path to a holder or loan end. If the
/// read uses an argument's incoming value, it has no defining store.
#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct HolderEndProof {
    pub slot: EndPlace,
    #[serde(serialize_with = "location")]
    pub input: Location,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub definition: Option<Occurrence>,
    /// An inserted reborrow can retain the issuing loan through a new slot.
    pub retains: bool,
}

/// Kind of scrutinee construct holding a borrow before an arm binds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrutineeKind {
    Match,
    IfLet,
    WhileLet,
}

/// Compiler destination of a transfer or borrow fact, established while tracing
/// MIR temporaries in `body_facts` (never parsed back from `Fact`'s strings).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FactDest {
    Place(PlaceId),
    Temporary(PlaceId),
    Call(rustc_middle::mir::Location),
    /// A borrow inside a macro expansion whose temporary does not resolve to a
    /// single user place; keyed by the borrow statement's MIR location.
    Macro(rustc_middle::mir::Location),
    /// A closure aggregate passed directly to a call at this MIR location.
    ClosureCall(rustc_middle::mir::Location),
    /// A closure aggregate bound to a user place.
    ClosurePlace(PlaceId),
    Scrutinee(ScrutineeKind),
    Operand(rustc_middle::mir::Location),
    Return,
}

/// A fact with its position on the row.
#[derive(Serialize, Clone, PartialEq, Eq)]
pub struct Ev {
    /// Final named destination of this transfer, followed through staging
    /// temporaries by the same MIR flow that supplies its wording.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<PlaceId>,
    /// Compiler destination of a transfer or borrow event (`Move`, `Copy`, `Borrow`).
    #[serde(skip)]
    pub(crate) dest: Option<FactDest>,
    /// Exact places named by a loan event's holder clause. Labels are display
    /// metadata; release planning consumes these identities.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub loan_holders: BTreeSet<PlaceId>,
    /// MIR site used when placing this event in the drawing. On an early
    /// exit this is the exit itself, even if its drop runs in a shared block;
    /// for an unwind drop it is the initiating call.
    #[serde(skip)]
    pub location: rustc_middle::mir::Location,
    /// An unwind drop is displayed at the call that can enter its cleanup.
    #[serde(skip_serializing_if = "DropRoute::is_normal")]
    pub drop_route: DropRoute,
    /// Exact compiler place acted on by this fact. For transfers this is
    /// the particular operand, including at multi-operand instructions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<PlaceId>,
    /// Actual instruction, including the exit or successor that distinguishes this occurrence.
    pub occurrence: Occurrence,
    /// MIR location used by the row model to display an early exit.
    #[serde(skip)]
    pub display_location: rustc_middle::mir::Location,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub end_places: Vec<EndPlace>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holder_proofs: Vec<HolderEndProof>,
    /// Ending reference values traced to the issuing borrow without crossing
    /// an opaque call or an ambiguous reaching definition.
    #[serde(skip)]
    pub exact_end_places: Vec<EndPlace>,
    /// Named holders whose reaching value at this release proves this loan.
    #[serde(skip)]
    pub(crate) wording_end_places: Vec<EndPlace>,
    /// Visible reference slots from which an ending call operand was
    /// traced. They can carry this loan through a derived reference.
    #[serde(skip)]
    pub(crate) operand_end_places: Vec<EndPlace>,
    /// Reference slots on this edge with no live loan in their origins
    /// on the successor, including loans other than the one ending.
    #[serde(skip)]
    pub(crate) stopped_references: BTreeSet<PlaceId>,
    /// A mutable owned local is initialized and unrestricted on this successor.
    #[serde(skip)]
    pub lender_writable: bool,
    /// Initialized, named reference slots whose MIR origins contain this loan
    /// on the HoldEnd successor. Unpictured temporaries can carry it too.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub continuing_places: Vec<EndPlace>,
    /// Hidden iterator storage that still carries the collection loan
    /// on this loop binding's HoldEnd successor.
    #[serde(skip)]
    pub continuing_iterator: Option<rustc_middle::mir::Local>,
    /// The collection borrowed by this loan is initialized and has no
    /// overlapping borrowck loan on its normal release successor.
    #[serde(skip)]
    pub collection_released: bool,
    /// A unique named reference whose separate shared loan of this same
    /// collection still restricts writes on the release successor.
    #[serde(skip)]
    pub collection_shared_holder: Option<String>,
    /// On this discriminator edge the tested place has a variant with no
    /// fields. It cannot carry a loan in its payload here, even if a
    /// BorrowEnd names it among the possible holders at the switch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fieldless_operand: Option<EndPlace>,
    /// Original caller slot still initialized when this loan ends. A reborrow
    /// can keep it restricted after its own origin stops carrying the loan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caller_slot: Option<EndPlace>,
    /// Slots along each proven transfer chain, from earlier to later. For an
    /// iterator end, includes transfers to still-initialized loop bindings.
    /// Locals are MIR local indices in this body. A path may stop at a merge.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub transfer_paths: Vec<Vec<HolderStep>>,
    /// Source column (1-based) where the MIR location's span starts.
    pub col: usize,
    /// The innermost arm of this event's row. For an early-exit drop,
    /// this indexes the exit row's arms, including when several exits on
    /// that row share a destructor in MIR.
    pub arm: Option<usize>,
    #[serde(flatten)]
    pub fact: Fact,
    /// (reverse postorder of the block, statement index, phase): a
    /// `BorrowEnd` comes after the location's other events.
    #[serde(skip)]
    pub order: (usize, usize, u8),
}

impl Ev {
    /// Local whose initialization or storage this event changes. Reads and
    /// borrows have an operand place too, but do not change its value state.
    pub(crate) fn changed_local(&self) -> Option<Local> {
        matches!(self.fact, Fact::Init { .. } | Fact::Move { .. } | Fact::Drop { .. }
            | Fact::ScopeEnd { .. } | Fact::TempDrop { .. })
            .then(|| self.place.as_ref().map(|p| p.local)).flatten()
    }

    /// Display coordinates can coincide for two different MIR edges.
    pub(super) fn same_occurrence(&self, other: &Self) -> bool {
        self.fact == other.fact && self.occurrence == other.occurrence && self.drop_route == other.drop_route
            && self.place == other.place
    }
}

#[cfg(test)]
mod tests {
    use super::{DropRoute, Ev, Fact};
    use rustc_middle::mir::{BasicBlock, Location};

    #[test]
    fn holder_identity_ignores_words_but_keeps_locals_and_projections() {
        use super::{EndPlace, EndProjection};
        let first = EndPlace { local: 1, projection: vec![], name: "x".into(), phrase: None };
        let renamed = EndPlace { name: "display only".into(), ..first.clone() };
        assert_eq!(first, renamed);
        assert_eq!(std::collections::BTreeSet::from([first.clone(), renamed]).len(), 1);
        assert_ne!(first, EndPlace { local: 2, ..first.clone() });
        assert_ne!(first, EndPlace { projection: vec![EndProjection::Deref], ..first.clone() });
    }

    #[test]
    fn dedup_keeps_ends_with_distinct_mir_successors() {
        let first = Ev {
            destination: None,
            dest: None,
            loan_holders: Default::default(),
            location: Location::START, display_location: Location::START, drop_route: DropRoute::Normal, place: None, occurrence: super::Occurrence { at: Location::START, exit: None, successor: Some(BasicBlock::from_usize(1).start_location()) },
            end_places: vec![], holder_proofs: vec![], exact_end_places: vec![], wording_end_places: vec![], operand_end_places: vec![], stopped_references: Default::default(), lender_writable: false, continuing_places: vec![], continuing_iterator: None, collection_released: false, collection_shared_holder: None, fieldless_operand: None, caller_slot: None, transfer_paths: vec![],
            col: 8, arm: None, order: (0, 0, 1),
            fact: Fact::HoldEnd { loan: 0, holder: "other.r".into(), to_line: 4, to_col: 1 },
        };
        let mut second = first.clone();
        second.occurrence.successor = Some(BasicBlock::from_usize(2).start_location());
        let mut facts = vec![first.clone(), first, second];
        facts.dedup_by(|a, b| a.same_occurrence(b));
        assert_eq!(facts.len(), 2);
    }
}

#[derive(Serialize, Clone, PartialEq, Eq)]
#[serde(tag = "ev")]
pub enum Fact {
    /// `path` gets a value: the first time on every path (`reassign`
    /// false), or again (`reassign`, with `maybe_had` when it may have
    /// had no value just before).
    Init { path: String, from: String, reassign: bool, maybe_had: bool },
    /// A move out of a user place. `to` is a variable, `f()` (a call's
    /// argument), `<return>`, or `<temp>`.
    Move { path: String, to: String, in_macro: Option<String> },
    Copy { path: String, to: String, in_macro: Option<String> },
    Borrow { loan: usize, lender: String, kind: FactBorrowKind, holder: String },
    /// The loan is no longer in scope for rustc's borrowck after this
    /// row, on the CFG edge to `to_line` (the next row of that path, past
    /// temporaries' drops) at source column `to_col` (one event per edge:
    /// two arms on one row are two; `to_line` 0: the path returns from the
    /// function here, or the call has no normal successor). `holder`: who holds it as it ends.
    /// `why`: "no further use" (nothing uses the loan on this path any
    /// more), "holder overwritten", "<x> out of scope", "<x> dropped",
    /// "unused, the function returns" (a reference parameter the body
    /// never uses: the caller's loan ends with the call), "non-returning call".
    BorrowEnd { loan: usize, lender: String, holder: String, why: String, to_line: usize, to_col: usize },
    /// `holder`, which holds the loan as its own reference (one of the
    /// loan's `direct_holders` or `via_call`), no longer holds it after
    /// this row, on the CFG edge to `to_line`, while someone else still
    /// does (else it is the loan's `BorrowEnd`): a loop binding at its last
    /// use in each iteration while the iterator keeps the loan, a copied
    /// reference at its last use while the copy goes on.
    HoldEnd { loan: usize, holder: String, to_line: usize, to_col: usize },
    /// `holder` (a reference) gets a new loan while it held `old`.
    Repoint {
        holder: String,
        old: Vec<usize>,
        new: Vec<usize>,
        /// Loans carried by the definitions that reach this overwrite,
        /// including a definition whose loan has already gone out of scope.
        #[serde(skip_serializing_if = "Option::is_none")]
        reaching: Option<Vec<usize>>,
        /// Definition sites of the slot on the incoming normal CFG paths.
        /// The same loan can be installed again by copying a reference.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        definitions: Vec<Occurrence>,
        /// At least one incoming normal path has no value in the slot.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        maybe_uninitialized: bool,
    },
    /// A `Drop` of `path`. `how` (what runs, as drop elaboration decides:
    /// borrowck's imaginary `else` of an irrefutable `if let` doesn't
    /// count): "drops" (it holds a value on every path), "drops_if_init"
    /// (a drop flag decides), "drops_rest" (some fields were moved out),
    /// "nothing_to_drop". `early_exit`: the row of
    /// the `return` / `break` / `continue` / `?` whose path alone runs
    /// this drop (its MIR span is the scope's `}`); `also_on_exits`: rows
    /// of exits sharing this MIR drop. Each exit that drops a value has
    /// its own event with the arm and drop kind for that path.
    Drop { path: String, how: DropHow, at_reassign: bool, early_exit: Option<usize>, also_on_exits: Vec<usize> },
    /// `StorageDead` of a variable with nothing to drop.
    ScopeEnd { path: String, note: &'static str },
    /// A temporary holding a value that needs drop is dropped. `extended`:
    /// its lifetime was extended past its own row (`let r = &make();`).
    TempDrop {
        place: PlaceId,
        what: String,
        created_line: usize,
        extended: bool,
        early_exit: Option<usize>,
        remainder: TempRemainder,
        /// Initialized fields left in a for-loop's yielded Some payload.
        iterator_rest: Option<Vec<String>>,
        /// The elaborated destructor actually tests a drop flag. An exit
        /// supplying one known value can still pass through that test.
        flag: bool,
    },
}

/// What is still owned at this occurrence. `Remaining` covers a
/// partially initialized aggregate, including a path-dependent remainder.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TempValue {
    Whole,
    Conditional,
    Remaining,
    Empty,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct TempRemainder {
    pub value: TempValue,
    /// Move paths known to be absent or possibly absent here. Keep their
    /// variant / field / array identity even for parts with no column.
    pub absent: Vec<PlaceId>,
    pub maybe_absent: Vec<PlaceId>,
}

#[derive(Serialize)]
pub struct TempMove {
    /// Source field suffix for a projection consisting entirely of fields.
    #[serde(skip)]
    pub(crate) field: Option<String>,
    #[serde(serialize_with = "location")]
    pub at: Location,
    pub from: PlaceId,
    /// Direct value transfers only. A call argument needn't produce the result.
    pub into: Option<PlaceId>,
    pub after: TempValue,
    /// Where the value goes, as `Fact::Move` names a destination: a user
    /// place the assignment stores into, or the call (`f()`) it is passed to.
    #[serde(skip)]
    pub(crate) to: Option<String>,
    /// The remainder of each enclosing field when the displayed value was staged there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub enclosing: Vec<(PlaceId, TempValue)>,
}

#[derive(Serialize)]
pub struct TempInfo {
    #[serde(serialize_with = "local")]
    pub local: rustc_middle::mir::Local,
    /// Unique typed expression for this local, if the compiler gives one.
    #[serde(skip)]
    pub(crate) expression: Option<rustc_hir::HirId>,
    #[serde(skip)]
    pub(crate) extension: Option<TempExtension>,
    #[serde(skip)]
    pub(crate) scope: Option<rustc_span::Span>,
    #[serde(skip)]
    pub(crate) iterator_binding: Option<rustc_span::Span>,
    /// Some normal paths through the extending initializer bypass creation.
    pub conditional: bool,
    #[serde(serialize_with = "locations")]
    pub created_at: Vec<Location>,
    pub moves: Vec<TempMove>,
    /// For each exit (or normal continuation), do all executable root drops check a flag?
    #[serde(skip)]
    pub(crate) root_flags: BTreeMap<Option<rustc_span::Span>, bool>,
    /// Root drops before elaboration, including occurrences that drop nothing.
    #[serde(skip)]
    pub(crate) root_ends: BTreeMap<Option<rustc_span::Span>, BTreeMap<Occurrence, TempValue>>,
    #[serde(skip)]
    pub(crate) has_root_drop: bool,
    pub what: String,
    pub ty: String,
    pub created_line: usize,
    pub drop_lines: Vec<usize>,
    /// Lives past the row it is made on (lifetime extension by `let`).
    pub extended: bool,
    /// User variables that hold a loan of it.
    pub held_by: Vec<String>,
    /// Its type needs drop: only then does it own a resource.
    #[serde(skip)]
    pub(crate) needs_drop: bool,
    /// The callee (as written, `Cx::call_name`) whose result every creating
    /// assignment stores, directly or moved from the call's destination.
    #[serde(skip)]
    pub(crate) returned_by: Option<String>,
    /// The MIR call terminator producing `returned_by` when unique.
    #[serde(skip)]
    pub(crate) returned_by_call: Option<rustc_middle::mir::Location>,
    /// Its lifetime is its enclosing statement's (the region scope tree's
    /// temporary scope is a statement): it is dropped where that ends.
    #[serde(skip)]
    pub(crate) statement_scope: bool,
}

/// The compiler's remainder scope identifies the very let that extends
/// the temporary. Its borrow expression is a presentation anchor.
pub(crate) struct TempExtension {
    pub initializer: rustc_hir::HirId,
    pub borrow: Option<rustc_hir::HirId>,
    pub fields: String,
    pub end: usize,
}

impl BodyFacts {
    pub(crate) fn temporary(&self, local: rustc_middle::mir::Local) -> Option<&TempInfo> {
        self.temps.binary_search_by_key(&local, |t| t.local).ok().map(|i| &self.temps[i])
    }

    pub(crate) fn expression_temp(&self, id: rustc_hir::HirId) -> Option<&TempInfo> {
        self.temps.iter().find(|t| t.expression == Some(id))
    }

    /// The compiler places the model tracks as temporaries' own places:
    /// every destroyed temporary's (`Fact::TempDrop`), a `let`-extended
    /// one's, and every temporary that needs drop and has per-point cells
    /// (`TempInfo::has_cells`), from its creation on.
    pub(crate) fn temporary_places(&self) -> BTreeSet<PlaceId> {
        let dropped = self.rows.iter().flat_map(|row| &row.facts)
            .filter_map(|ev| match &ev.fact { Fact::TempDrop { place, .. } => Some(place.clone()), _ => None });
        let held = self.temps.iter().filter(|t| t.extended || t.extension.is_some() || t.needs_drop && t.has_cells())
            .map(|t| PlaceId { local: t.local, projection: Vec::new() });
        dropped.chain(held).collect()
    }
}

impl TempInfo {
    /// The fact layer keeps a per-point cell for this temporary (its
    /// `synthetic_places`): it has one expression, or is a loop's iterator.
    pub(crate) fn has_cells(&self) -> bool {
        self.expression.is_some() || self.iterator_binding.is_some()
    }
}

fn locations<S: serde::Serializer>(sites: &[Location], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(sites.iter().map(|l| (l.block.index(), l.statement_index)))
}
