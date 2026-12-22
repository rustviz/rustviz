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

fn only<T>(mut iter: impl Iterator<Item = T>) -> Option<T> {
    let x = iter.next()?;
    iter.next().is_none().then_some(x)
}

mod aggregate;
pub(super) mod break_inputs;
mod arms;
mod pattern_subject;
mod source_path;
pub(super) mod scope_exit;
mod attachment;
mod guarded;
mod guard_exits;
mod selected_drop;
mod unwind_marks;
pub(super) mod before_lender;
pub(super) mod short_guard;
mod guard_departure;
mod departed;
mod literal_tests;
mod local_tests;
pub(super) use local_tests::LocalTest;
mod message;
mod arguments;
mod binding;
mod brief;
mod referent;
mod replacement;
pub(super) mod overwrite;
mod recheck;
mod statics;
mod builders;
mod caller;
pub(super) mod captions;
pub(super) mod book_scope;
mod counterexample;
mod chains;
pub(super) mod components_in_call;
pub(super) mod constructed_members;
mod companions;
pub(super) mod consequences;
pub(super) mod copy_trait;
mod delivery;
mod demand;
mod detached;
pub(super) mod drop_order;
mod elements;
mod environment;
mod escape;
mod extract;
pub(super) mod inline;
mod interval;
mod iteration;
mod kept;
mod invoked;
pub(super) mod lifetimes;
pub(super) mod reborrow;
mod literal;
mod macros;
mod missing;
mod occurrence;
mod output;
pub(super) use output::reference::ReferenceOutput;
mod path;
pub(super) mod end_origin;
mod intermediate_cut;
pub(super) use intermediate_cut::IntermediateCut;
pub(super) mod pointer_input;
pub(super) mod converted_argument;
pub(super) use pointer_input::PointerInput;
mod receipts;
pub(super) mod receiver_order;
pub(super) mod recovery;
mod runtime;
mod selection;
pub(super) use selection::Written;
mod signature;
mod staging;
mod state;
pub(super) use state::iterators::Action as HolderAction;
mod success;
mod expanded_try;
pub(super) use expanded_try::ExpandedTry;
mod supply;
mod transfer;
pub(super) mod temporary_loans;
pub(super) mod tracking_cut;
mod visits;

#[derive(Clone, Serialize)]
pub(super) struct BothArms {
    #[serde(serialize_with = "location")]
    pub split: Location,
    pub second: Loan,
    pub first_method: ReceiverUse,
    pub second_method: ReceiverUse,
}

/// A borrow that ends beside others of the same place.
#[derive(Serialize)]
pub(super) struct Beside {
    /// The first borrow is the only value its reference ever gets.
    pub through: bool,
    /// What stays borrowed on the ended side, and through which
    /// reference that can still be used there, if that is proven.
    pub remains: Option<(Named, Option<Named>)>,
}

impl Beside {
    pub fn which(&self, loan: &Loan) -> String {
        let h = &loan.receiver.as_ref().expect("checked holder").name;
        if self.through { format!("through {h}") } else { format!("created for {h}") }
    }
}

#[derive(Serialize)]
pub(super) struct Contrast {
    #[serde(serialize_with = "location")]
    pub other: Location,
    pub ended: Cue,
    pub continues: Cue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chain_test_line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<Box<short_guard::Release>>,
    /// The other borrows of the same place. Some iff there may be one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beside: Option<Beside>,
    pub use_at: Option<String>,
    pub recipient: Option<(Named, String)>,
}

#[derive(Serialize)]
pub(super) struct Adjustment {
    pub input:PlaceId,
    pub result:PlaceId,
    pub standard:bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slice_owner: Option<Named>,
}
#[derive(Serialize)]
pub(super) struct CallInput{
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qualified: Option<String>,
    /// One-based among the arguments in parentheses at a method call.
    /// The operand in the fact keeps its original MIR position.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written_argument: Option<usize>,
    pub name: Option<String>,
    pub receiver: bool,
    pub distinct: bool,
}
#[derive(Clone, Copy)]
pub(super) enum NestedLoop {
    Line(usize),
    Inner,
}

#[derive(Clone, Copy)]
pub(super) enum PassEnd {
    Last,
    After,
}

#[derive(Clone, Copy)]
pub(super) enum PassHeading {
    AfterExitTest,
    Where,
    GuardFailed(usize),
    Neither,
    Iterator { row: usize, item: bool },
    After,
}

// Keep the full checked path even when its tests cannot describe one
// execution. Only a separate HIR and MIR match may name an inner arm.
#[derive(Serialize)]
pub(super) enum BranchDescription {
    Path,
    Retest { first: usize, next: usize, written: String, subject: String, variant: String, compact: bool },
    ElseIf { first: usize, next: usize, written: String },
    Matched { branch: u32, pattern: String, #[serde(serialize_with="locations")] entries: Vec<Location> },
    Questions { second: bool, success: bool, #[serde(serialize_with="locations")] calls: Vec<Location> },
    BreakTest { expression:u32, written:String, #[serde(serialize_with="locations")] sites:Vec<Location> },
    BreakCondition { expression:u32, condition:String, #[serde(serialize_with="locations")] sites:Vec<Location> },
    Inner { expression: u32, negated: bool, yes: bool },
    Guard { expression: u32, line: usize, right: u32, later: String },
    GuardCall { expression: u32, guard: u32, call: String, written: String },
}

pub(super) enum ArgumentSource {
    Field,
    Receiver,
    Reassigned {
        slot: String,
        replacement: Location,
        reborrow: Location,
        owners: Option<(Named, Named, Vec<Location>)>,
    },
}

pub(super) struct ArgumentRead {
    pub method: String,
    pub expression: String,
    pub source: ArgumentSource,
    pub read: Location,
    pub active: Location,
}

pub(super) enum ReceiverLimit {
    Old(String),
    New(String),
}

#[derive(Clone)]
pub(super) enum ChainStep {
    Failed,
    Moved,
    LeftAfterMove(usize),
    WithNamedEnd(Location),
    LeftOnFalse(usize, Box<(String, Location)>),
}

#[derive(Serialize)]
pub(super) struct PendingReference {
    first: usize,
    last: usize,
    pub str_slice: bool,
}

#[derive(Serialize)]
pub(super) struct PatternLoan {
    // Sorted by the actual field index, independent of arm and MIR order.
    pub alternatives: [Loan; 2],
    #[serde(serialize_with = "location")]
    join: Location,
}

pub(super) struct LoopJoin {
    pub lines: [usize; 2],
    // Two Gotos to one join and a skipped return, or the item
    // route, its break, the join and the loop's next-item switch.
    pub points: [Location; 4],
    pub proof: String,
}

pub(super) enum PriorVariant {
    Empty {
        name: String,
        installed: bool,
        sites: BTreeSet<Location>,
    },
    Uncertain,
}

#[derive(Default)]
pub(super) struct Execution {
    pub bound_exit: Option<Box<BoundExit>>,
    pub guarded_move: Option<Box<scope_exit::GuardedMove>>,
    pub copy_again: Option<Location>,
    pub lazy_rhs: bool,
    pub joined_payload: bool,
    pub shared_frontier: bool,
    break_plan: Option<Box<break_inputs::Branch>>,
    pub pattern_loan: Option<Box<PatternLoan>>,
    pub simultaneous_loan: Option<Box<[Loan; 2]>>,
    pub lent_through_slot: bool,
    book_scope: Option<Box<book_scope::Candidate>>,
    // Connected linear visit, instruction offset, then the outgoing edge.
    visit: Option<(Location, isize, bool)>,
    relay_use: Option<(Location, isize)>,
    pub joined: Option<receiver_order::joint::Receipt>,
    earlier_moves: Option<Box<BTreeSet<Location>>>,
    pub chain_step: Option<ChainStep>,
    receiver_step: Option<(usize, usize)>,
    before_local_end: bool,
    // A loan can span a branch or the body of a for loop. In that
    // case a single borrow must still precede its own release.
    after_issue: Option<Location>,
    // Signed offsets on the unique normal visit through a store.
    write_steps: BTreeMap<Location, isize>,
    operand: Option<Box<receiver_order::OperandVisit>>,
    binding_steps: Option<Box<receiver_order::Receipts>>,
    pub before_reassignment: Option<Location>,
    last_loan: Option<Box<receiver_order::LastBorrow>>,
    joined_bindings: Option<Box<BTreeSet<Location>>>,
    // The binding store and its one-based position in a written or-pattern.
    pub pattern_choice: Option<(Location, usize)>,
    pub before_dot: Option<String>,
    // For repeated uses on one glyph, offsets on the same MIR run.
    call_steps: Option<(usize, usize, usize)>,
    // A transfer at a field of an unnamed literal is one leg of a
    // later binding's provenance. It cannot replace the whole route.
    pub literal:Option<literal::Direction>,
    // Keep the full arm proof when a continuing line needs no heading.
    pub continuation:bool,
    // Terms of the condition that this line is behind on every path.
    // The certificate keeps them, the text leaves them out.
    pub settled: Vec<usize>,
    // The variable that kept this borrow from an earlier pass of the loop.
    pub kept_by: Option<Named>,
    // The panel line of the ? in the condition, when it isn't this one.
    pub question_line: Option<usize>,
    pub join_store:bool,
    pub brief_read_only: bool,
    pub brief_empty_variant: bool,
    pub brief_whole_only: bool,
    pub pending_let:Option<usize>,
    pub pending_reference: Option<Box<PendingReference>>,
    pub crosses_binding: bool,
    pub shadows_binding: bool,
    pub qualified_lender: bool,
    pub scope_end:Option<Location>,
    pub break_values:Option<[Location;2]>,
    // Rendered source row, true for a ? residual, and the MIR
    // location of the write to the function result on that exit.
    pub early_exits:Vec<(usize,bool,Location)>,
    pub drop_sequence:Option<Box<before_lender::Sequence>>,
    pub return_operand: Option<Box<source_path::ReturnOperand>>,
    // On a shared StorageDead, returns after binding have their own clause.
    pub bound_returns: Option<Box<scope_exit::BoundReturns>>,
    pub question_exit: bool,
    // Keep the checked jump even when the exit and scope end
    // already have the same row and no relocation is needed.
    pub jump_origin: Option<Location>,
    // The only jump that reaches a lexical end whose own row has
    // no separate dot at that exit. The number is a panel line.
    pub jump: Option<(usize, &'static str)>,
    // A drop on the row of its own jump. If the full path has no
    // short caption, the jump itself still names the departing arm.
    pub jump_here: Option<(usize, &'static str)>,
    // Once the owner moves to an exit dot, its field may still
    // have only a lexical dot. Keep both verified panel lines.
    pub jump_dot: Option<(usize, &'static str, usize)>,
    pub jump_fields: Vec<(PlaceId, usize)>,
    pub on_exit_row:bool,
    pub binding_case:Option<bool>,
    pub skipped_binding:bool,
    // A discriminant or literal test proves a choice. Claim a
    // location only if the particular occurrence is in a branch.
    pub in_arm:bool,
    // A binding declared and retired in the same HIR arm.
    pub arm_local_exit: Option<Local>,
    pub else_branch:bool,
    pub written:Option<Written>,
    pub operator_place:Option<String>,
    pub index_copy: bool,
    pub terminal_pass: bool,
    pub pass_end: Option<PassEnd>,
    pub byte_view: Option<Location>,
    pub comparison:Option<String>,
    pub guard_copy:Option<Location>,
    pub carriers:Vec<(Named,usize)>,
    pub holder_conflict: Option<Box<state::iterators::Conflict>>,
    pub next_pair: Option<Box<state::iterators::NextPair>>,
    pub shared_iterator_drop: bool,
    /// A direct component read from the Some payload of the loop iterator.
    pub iterator_part: bool,
    /// The implicit IntoIterator call reached by this named move.
    pub iterator_input: Option<Location>,
    /// The setup receives the iterator for a directly consumed vec! result.
    pub iterator_vector: bool,
    /// A selected method result moves to the loop at the common join.
    pub iterator_branch: bool,
    /// The receiver's next call returns a directly tested Option.
    pub iterator_outcome: bool,
    pub tracked_holder: Option<Box<state::iterators::TrackedHolder>>,
    pub adjustment:Option<Adjustment>,
    pub element:bool,
    pub return_copy:bool,
    pub shared_target:Option<usize>,
    pub reborrow_entry:Option<Location>,
    pub indexed_owner:Option<String>,
    pub index_result:Option<Box<selection::index_result::IndexResult>>,
    pub consumed_call:Option<String>,
    pub addition:bool,
    pub addition_input:bool,
    pub closure_result:bool,
    /// The checked MIR body that owns this event is a non-coroutine
    /// closure. Its caller can itself be a function or another closure.
    pub closure_body: bool,
    pub reference_output:Option<ReferenceOutput>,
    pub intermediate_cut:Option<IntermediateCut>,
    pub result_holder:Option<Box<Named>>,
    pub consumed_place:Option<Named>,
    pub short_reason:bool,
    pub result_owner:Option<Named>,
    pub next_move:Option<(usize,Named,String)>,
    pub next_call:Option<(usize,String,String,String)>,
    pub static_ref:Option<(String,Vec<String>)>,
    pub exhaustion_only:bool,
    pub exhausted_loop:Option<NestedLoop>,
    pub while_pass:bool,
    pub pass_heading:Option<PassHeading>,
    pub while_exit:bool,
    pub empty_break:bool,
    pub match_write:Option<(usize,usize)>,
    pub simple_activation: Option<Location>,
    pub argument_read: Option<ArgumentRead>,
    pub receiver_limit: Option<ReceiverLimit>,
    pub borrow_assignment: Option<String>,
    // Number of actual operands on the call that produced the
    // reborrowed reference, not the later call that receives it.
    pub relay_inputs: Option<usize>,
    // A call on &mut T produced a T, or Iterator::next yielded its
    // result, in a separate slot for a consuming method.
    pub name_returned_value: bool,
    pub packed_type:Option<&'static str>,
    pub boxed_fields: Option<[Location; 2]>,
    pub component_move:Option<components_in_call::Transfer>,
    pub mutable_input:Option<MutableInput>,
    pub pointer_input:Option<PointerInput>,
    pub converted_argument: Option<Box<converted_argument::Conversion>>,
    pub earlier_issue:Option<usize>,
    pub end_origin:Option<end_origin::EndOrigin>,
    pub test_row:Option<usize>,
    /// The arm being tested. This does not assert that its guard succeeded.
    pub literal_tests: Option<literal_tests::Pair>,
    pub local_test: Option<Box<LocalTest>>,
    pub message: Option<(Location, Location)>,
    pub report_input: Option<(Location, Location)>,
    pub prior_transfer:Option<(usize,String)>,
    pub guard_pattern: Option<(usize,Option<bool>,Location,Location)>,
    pub guard_argument: Option<guarded::PassedView>,
    pub guard_writes: Option<(Location,String)>,
    pub retired_column: Option<u64>,
    pub empty_after_break: Option<(usize,usize)>,
    pub repeated_test: bool,
    pub branch_description: Option<Box<BranchDescription>>,
    pub guard_departure: Option<Box<guard_departure::Departure>>,
    // The guard's two retirements can be combined only after placement.
    possible_guard_limit: Option<Box<guard_departure::Departure>>,
    pub guard_attempt: Option<crate::facts::SourceArm>,
    pub guard_exits: Option<Box<guard_exits::GuardExits>>,
    pub expanded_try:Option<ExpandedTry>,
    pub supplied:Option<EmptyInput>,
    pub called:Option<invoked::CalledResult>,
    pub drop_regions:Vec<u32>,
    pub moved_string:bool,
    pub argument_end:Option<Box<(Location, Vec<Location>)>>,
    pub capture_moved:Option<Location>,
    pub(super) drop_step: Option<Box<drop_order::Step>>,
    pub(super) through: Option<Box<drop_order::Replacement>>,
    // A conditional destructor in the shared return block can be
    // unconditional on this particular incoming path.
    pub parts:Vec<RetainedPart>,
    pub aggregate_drop:Option<bool>,
    pub concrete_part:bool,
    pub terminal_drop:Option<Location>,
    pub selected_payload:Option<Location>,
    pub stale_drop:Option<Location>,
    pub prior_variant:Option<PriorVariant>,
    pub empty_temporary:Option<String>,
    // This end of the scope is reached on a path that drops no part of
    // the owner: its value was moved out, or it never had one.
    pub undropped:bool,
    pub terminal_fields:Vec<PlaceId>,
    pub open_input:bool,
    pub definite_drop:Option<bool>,
    pub return_resource: bool,
    pub scope_contents: Option<Box<scope_exit::Contents>>,
    pub drop_handle: Option<book_scope::Handle>,
    pub dispatch:Option<TagDispatch>,
    pub retained_slice:Option<RetainedPart>,
    pub empty_tag:Option<(String,String,String)>,
    pub variant_gate:Option<bool>,
    pub cleanup_end:Option<(Loan,String,String)>,
    pub cleanup_only:bool,
    pub input_drop:Option<(PlaceId,String,String)>,
    pub input_end:Option<(String,String,String,PlaceId,PlaceId,u32,String)>,
    pub empty_drop:bool,
    pub destructuring:bool,
    pub refill:Option<(String,String,PlaceId,Vec<u32>,String)>,
    pub drop_suffix:Vec<String>,
    pub completion:Option<Box<Proven>>,
    pub phrase: Option<templates::Phrase>,
    pub input:Option<CallInput>,
    pub result_type:Option<String>,
    pub scalar:Option<String>,
    pub stroke_value: Option<aggregate::StrokeValue>,
    pub assignment_order:Option<usize>,
    pub overwrite:Option<Box<overwrite::Overwrite>>,
    pub reassignment:Option<usize>,
    copy_trait:Option<copy_trait::Classification>,
    pub readable_after_copy: Option<Location>,
    chain:Vec<(Location,Location,usize)>,
    pub mutable_owner:bool,
    pub exclusive:Option<Named>,
    pub capture_loan:Option<(usize,LoanKind)>,
    pub completed_method:Option<CompletedMethod>,
    // Separately proved from the call's historical contact.
    pub connector_loan: Option<LoanKind>,
    pub owner_after_call: Option<Location>,
    pub field_borrows: Option<Box<FieldBorrows>>,
    pub across_for_header: bool,
    pub test_borrow:bool,
    pub moved_elements:Vec<Named>,
    pub exclusive_moves:Vec<Vec<Named>>,
    pub one_moved:bool,
    pub retained_box:bool,
    pub nonzero_box_payload:bool,
    pub conditional_fields:Vec<Named>,
    pub exhaustive_pair:bool,
    pub variant_pairs:Option<([String;2],Option<[&'static str;2]>)>,
    pub asserted_equality: Option<(&'static str,Location,bool)>,
    pub assertion_end:Option<&'static str>,
    pub real_partial:Option<Named>,
    // A final field move occurs inside the interval, before its only
    // exit at the drop of the aggregate. Name the outgoing state.
    pub closing_move: Option<(usize, Location, Location)>,
    pub block_join: Option<[Location; 4]>,
    pub bypass_assignment: Option<[Location; 6]>,
    pub loop_join: Option<Box<LoopJoin>>,
    pub field_gap:Option<(usize,bool,Vec<Named>)>,
    pub initializer:Option<String>,
    pub poll:Option<String>,
    pub creation:bool,
    pub order:(usize,usize),
    pub(super) interval: Option<temporary_loans::Interval>,
    pub(super) tracking_cut: Option<tracking_cut::Bound>,
    pub(super) show_temporary_position: bool,
    pub(super) reborrow: Option<reborrow::Binding>,
    pub(super) horizons: Vec<lifetimes::Horizon>,
    pub(super) construction: Option<Box<constructed_members::Detail>>,
}

impl Execution {
    // This end belongs to a `return` or `?`, which has a mark of its own.
    // It is no arrival at the closing brace.
    pub(super) fn leaves_early(&self)->bool{
        !self.early_exits.is_empty() || self.bound_returns.is_some()
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct FieldWrite {
    pub body: u32,
    pub place: Named,
    pub mark: String,
    pub cuts: Vec<(usize, usize, usize)>,
    /// The line from which on a change is no longer proved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<usize>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct FieldBorrows {
    pub loans: Vec<Loan>,
    // The borrow set records a ClosureCapture loan as unique. Keep
    // its original identity alongside the typed by-reference upvar.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub captures: Vec<(Loan, BorrowUse)>,
    // Where the target was lent, if no one or two fields can say what.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<usize>,
    // The rows between which it was, if not over the whole stroke.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<(usize, usize)>,
    #[serde(serialize_with = "locations")]
    pub cuts: Vec<Location>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct CompletedMethod {
    pub method: String,
    #[serde(serialize_with = "location")]
    pub call: Location,
    #[serde(serialize_with = "location")]
    pub normal: Location,
}

pub(super) struct Proven {
    pub(super) execution:Execution,
    pub last_read: Option<Location>,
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
    pub(super) expansion:Option<MacroSite>,
    capture: Option<CaptureProof>,
}
impl Proven {
    pub fn literal_input(&self) -> bool {
        self.execution.literal == Some(literal::Direction::Into)
    }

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
    /// The part of the condition a reader of this line still needs.
    pub fn shown_cue(&self) -> Option<Cue> {
        let Some(Cue::All(terms)) = &self.cue else { return self.cue.clone() };
        let mut left: Vec<_> = terms.iter().enumerate()
            .filter(|(i, _)| !self.execution.settled.contains(i)).map(|(_, t)| t.clone()).collect();
        if left.len() == 1 { left.pop().map(|t| t.2) } else { Some(Cue::All(left)) }
    }
    pub fn context(&self) -> &[Cut] {
        &self.context
    }
    pub fn placed(&mut self, index: usize) {
        self.node = index;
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
            Fact::WriteThrough { .. } | Fact::Store { .. } | Fact::Signature { .. } | Fact::PartTaken{..}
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
            Fact::Caption{label}=>format!("{id}:caption:{}:{label:?}",self.node),
            // Each physical hit target is responsible for the state
            // over the piece it draws, even when two pieces cover
            // exactly the same compiler interval.
            Fact::Access { .. } | Fact::ReferenceType{..} => format!("{id}:piece:{}", self.node),
            Fact::Drop {
                place,
                decision: DropDecision::Inside { visit, future, .. },
                ..
            } => format!("{id}:{w:?}:drop:{place:?}:{visit:?}:{future:?}"),
            Fact::Drop {
                place, exit, leg, ..
            } => format!("{id}:{w:?}:drop:{place:?}:{exit:?}:{leg:?}"),
            Fact::Relay {
                passed, argument, ..
            } => format!("{id}:{w:?}:relay:{passed:?}:{argument}"),
            Fact::Result { dest, .. } => format!("{id}:{w:?}:result:{:?}", dest.id),
            Fact::CallerBoundary {
                slot,
                boundary: Boundary::UnusedReturn { exit } | Boundary::CleanupRead { exit, .. },
                ..
            } => format!("{id}:{w:?}:caller:{slot}:{exit:?}"),
            Fact::End {
                loan,
                link: Some(EndLink::Departure { exit }),
                ..
            } => format!("{id}:{w:?}:end:{}:{}:{exit:?}", loan.region, loan.issue),
            Fact::CallerBoundary { slot, .. } => format!("{id}:{w:?}:caller:{slot}"),
            Fact::End {
                loan,
                link: Some(EndLink::Unused { holder, .. }),
                ..
            } => format!(
                "{id}:{w:?}:unused:{}:{}:{:?}",
                loan.region, loan.issue, holder.id
            ),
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
    rows: &'a marks::Rows,
    extents: attachment::Extents,
    // This cache lives for one verification of one MIR body. Its
    // key includes all lane stops, exclusions and paths. It contains
    // only traversal results, never a permission or a loan conclusion.
    samples: std::cell::RefCell<BTreeMap<MarkWitness,Option<(BTreeSet<Location>,SpanProof)>>>,
    phases: std::cell::RefCell<BTreeMap<usize, BTreeMap<Location, state::Phase>>>,
    uses: binding::Uses<'tcx>,
    tcx: TyCtxt<'tcx>,
    mir: &'tcx Body<'tcx>,
    bwf: &'tcx BodyWithBorrowckFacts<'tcx>,
    raw: &'a holders::Body,
    input_scope: std::cell::OnceCell<Option<demand::InputDemand>>,
    pattern_peers: std::cell::OnceCell<BTreeMap<Location, pattern_subject::Peer>>,
    capture_inputs: BTreeSet<Local>,
    exposed: BTreeSet<Local>,
    next: BTreeMap<Location, Vec<Location>>,
    prev: BTreeMap<Location, Vec<Location>>,
    reachable: BTreeSet<Location>,
    names: BTreeMap<Local, String>,
    binding_names: crate::expr_visitor_utils::BindingNameCache,
    question_slots: BTreeSet<Local>,
    shadowed: BTreeSet<Local>,
    iterators: BTreeSet<Local>,
    inline: Option<Named>,
    formats: Vec<(rustc_span::Span, rustc_hir::def_id::DefId)>,
    issues: BTreeMap<Location, usize>,
    /// Ends of one borrow beside another of the same place, with no name
    /// for the reference that held it. No other pass may tell them.
    unnamed_ends: BTreeSet<(usize, Location, Location)>,
    definitions: BTreeMap<Local, Vec<Location>>,
    live: ResultsCursor<'tcx, 'tcx, MaybeLiveLocals>,
}

// The approaches to the same scope end can be distinct, even though
// the drop outcome is identical. Keep each checked witness and both
// occurrences in the audit. Only combine the prose if the pair
// accounts for every normal drop of the place.
pub(super) fn common_empty_drops(tcx:TyCtxt<'_>,bodies:&BTreeMap<u32,rustc_hir::def_id::LocalDefId>,
    proofs:&mut [Proven]){
    let mut nodes=BTreeMap::<usize,Vec<usize>>::new();
    for (i,p) in proofs.iter().enumerate(){nodes.entry(p.node).or_default().push(i)}
    for group in nodes.values(){
        let &[i,j]=group.as_slice() else{continue};
        let (left,right)=(&proofs[i],&proofs[j]);
        let body=left.domain.body.def_index();
        let eligible=|p:&Proven|{
            if p.execution.phrase.is_some() || p.execution.moved_string || !p.execution.drop_regions.is_empty()
                || !p.execution.early_exits.is_empty() || p.execution.jump.is_some()
                || p.capture.is_some() || p.expansion.is_some() || p.execution.poll.is_some()
                || p.departure.is_some() || p.approach.is_some() || p.domain.body.def_index()!=body {return None}
            let Fact::NoPayload{place,subject,known:None,variant:None,checked:true,boxed:false,..}=&p.fact else{return None};
            let MarkWitness::Point(Cut::At(x))=p.domain.witness else{return None};
            (place.id==*subject && subject.projection.is_empty()).then_some((place.clone(),x))
        };
        let (Some((place,a)),Some((owner,b)))=(eligible(left),eligible(right)) else{continue};
        if place!=owner || a==b{continue}
        let Some(&def)=bodies.get(&body) else{continue};
        let mir=&crate::portable::get_body_with_borrowck_facts(tcx,def).body;
        let span=mir.source_info(a).span;
        if span.is_dummy() || !span.source_equal(mir.source_info(b).span) ||
            !tcx.sess.source_map().span_to_snippet(span).is_ok_and(|s|s=="}"){continue}
        let all=scope_exit::direct_drops(mir, place.id.local);
        if all!=BTreeSet::from([a,b]){continue}
        proofs[i].execution.phrase=Some(templates::Phrase::CommonScope);
        proofs[j].execution.phrase=Some(templates::Phrase::CommonEmpty);
    }
}

// The verifier sees distinct requests before placement. Compare
// physical dots only after layout has assigned their final nodes.
// Keep the original wording unless the matching witness survived.
fn placed_chain_steps(proofs: &mut [Proven]) {
    for i in 0..proofs.len() {
        let p = &proofs[i];
        let (end, name, split) = match (p.execution.chain_step.as_ref(), p.fact()) {
            (Some(ChainStep::WithNamedEnd(at)), Fact::Drop { place, .. }) => (*at, place, None),
            (Some(ChainStep::LeftOnFalse(line, info)), Fact::StorageEnd { place, .. }) => {
                (info.1, place, Some((*line, info.0.as_str())))
            }
            _ => continue,
        };
        // A failing end with a dot of its own keeps its heading there.
        let apart=split.is_none() && proofs.iter().filter(|q|q.node==p.node).count()==1;
        let mut peers=proofs.iter().filter(|q|{
            q.domain.body==p.domain.body && (q.node==p.node || apart)
                && q.domain.witness==MarkWitness::Point(Cut::At(end))
                && matches!(q.fact(), Fact::StorageEnd{place,parameter:false,initialized:Some(true)} if place==name)
                && match split {
                    Some((_,text))=> matches!(q.execution.jump,Some((_,"break")))
                        && matches!(q.cue(),Some(Cue::ExitBranch{written,..}) if written==text),
                    None=>matches!(q.cue(),Some(Cue::Evaluated{..})),
                }
        });
        let together = peers.next().is_some() && peers.next().is_none();
        match split {
            None => proofs[i].execution.chain_step = together.then_some(ChainStep::Failed),
            Some((line, _)) if !together => {
                proofs[i].execution.chain_step = Some(ChainStep::LeftAfterMove(line))
            }
            _ => {}
        }
    }
}

// One lexical scope can have several StorageDead points, e.g. break,
// return and the loop backedge. Combine only after binding each proof,
// after layout, on the same physical dot and the same closing brace.
// Every normal StorageDead of this local must be accounted for.
pub(super) fn common_scope_ends(tcx:TyCtxt<'_>,bodies:&BTreeMap<u32,rustc_hir::def_id::LocalDefId>,
    proofs:&mut Vec<Proven>, nodes:&[roxmltree::Node<'_, '_>]){
    placed_chain_steps(proofs);
    // An end without a destructor matters where another arrival at the
    // same dot has one.
    let dropped:BTreeSet<_>=proofs.iter().filter_map(|p|match p.fact(){
        Fact::Drop{place,exit:None,..}=>Some((p.node,p.domain.body.def_index(),place.id.local)),
        _=>None,
    }).collect();
    for p in proofs.iter_mut().filter(|p|p.execution.undropped){
        p.execution.undropped=matches!(p.fact(),Fact::StorageEnd{place,..}
            if !p.execution.leaves_early()
                && dropped.contains(&(p.node,p.domain.body.def_index(),place.id.local)));
    }
    // Layout has now folded the separately proved endpoints onto their
    // physical dots. Keep exact arm labels where possible. When several
    // routes share a tail, name the proven binding history of that tail.
    let mut histories=BTreeMap::new();
    for p in proofs.iter(){
        if let Fact::StorageEnd{place,initialized:Some(set),parameter:false}=p.fact(){
            let labels=histories.entry((p.domain.body.def_index(),p.node,place.id.clone()))
                .or_insert_with(||[BTreeSet::new(),BTreeSet::new()]);
            labels[usize::from(*set)].insert(templates::prefix(p));
        }
    }
    for p in proofs.iter_mut(){
        if let Fact::StorageEnd{place,initialized:Some(set),parameter:false}=p.fact(){
            let other=&histories[&(p.domain.body.def_index(),p.node,place.id.clone())][usize::from(!*set)];
            let label=templates::prefix(p);
            if !other.is_empty() && p.execution.early_exits.is_empty() && (label.is_none() || other.contains(&label)) {
                p.execution.binding_case=Some(*set);
            }
        }
    }
    let mut groups=BTreeMap::<_,Vec<_>>::new();
    for (i,p) in proofs.iter().enumerate(){
        let Fact::StorageEnd{parameter:false,initialized:Some(true),place}=&p.fact else{continue};
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{continue};
        // A failed guard and the completed arm can share one brace.
        // Both are distinct named exits, also used by the edge claims.
        if p.execution.guard_exits.is_some(){continue}
        if p.capture.is_some() || p.expansion.is_some() || p.execution.poll.is_some() ||
            p.approach.is_some() || p.contrast.is_some() || p.departure.is_some() || p.cue.is_some(){continue}
        if !p.execution.early_exits.is_empty() || p.execution.jump.is_some(){continue}
        groups.entry((p.domain.body.def_index(),p.node,place.id.clone())).or_default().push((i,at));
    }
    let mut remove=BTreeSet::new();
    for ((body,_,id),points) in groups{
        if points.len()<2 || !id.projection.is_empty(){continue}
        let Some(&owner)=bodies.get(&body) else{continue};
        let mir=&crate::portable::get_body_with_borrowck_facts(tcx,owner).body;
        let all=scope_exit::storage_ends(mir, id.local);
        if all.len()<2 || all!=points.iter().map(|&(_,at)|at).collect(){continue}
        let (first,at)=points[0];
        let span=mir.source_info(at).span;
        if span.is_dummy() || !tcx.sess.source_map().span_to_snippet(span).is_ok_and(|s|s=="}") ||
            !points.iter().all(|&(i,x)|span.source_equal(mir.source_info(x).span) && proofs[i].fact==proofs[first].fact){continue}
        let p=&mut proofs[first];
        p.domain.witness=MarkWitness::Union(all.iter().map(|&x|MarkWitness::Point(Cut::At(x))).collect());
        p.context=all.iter().copied().map(Cut::At).collect();
        p.route.clear();
        p.arm=None;
        p.execution=Default::default();
        p.evidence=format!("all normal StorageDead({:?}) on the same lexical brace: {all:?}",id.local);
        if nodes.get(p.node).is_some_and(|n| n.attribute("data-rv-leg").is_none_or(str::is_empty)) {
            if let Some((write, test, skipped)) = scope_exit::optional::bypass(tcx, mir, id.local, &all) {
                p.execution.skipped_binding = true;
                p.evidence.push_str(&format!("; {test:?} → {skipped:?} bypasses binding at {write:?}"));
            }
        }
        remove.extend(points.iter().skip(1).map(|&(i,_)|i));
    }
    let mut indices=0..;
    proofs.retain(|_|!remove.contains(&indices.next().unwrap()));
    guard_departure::shared_limits(proofs,nodes);
}

pub(super) fn prove<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: rustc_hir::def_id::LocalDefId,
    requests: &[Request],
    singles: &[Single],
    results: &BTreeSet<Location>,
    wanted: &Unplaced,
    required: &dyn Fn(&[Proven]) -> Vec<Demand>,
    accept: &dyn Fn(usize, &Proven) -> bool,
    extra: &mut marks::Extra<'_>,
    nodes: &[roxmltree::Node<'_, '_>],
    gaps: &mut Vec<Value>,
) -> Vec<Proven> {
    if requests.is_empty() && singles.is_empty() && (!extra.timeline || (wanted.empty()
        && !extra.static_notes.keys().any(|&(b,_,_)|b==body.local_def_index.as_u32())
        && !matches!(tcx.def_kind(body),rustc_hir::def::DefKind::Closure | rustc_hir::def::DefKind::Static{..}))) {
        return vec![];
    }
    let Some(raw) = holders::Body::read_regions(tcx, body, true) else {
        return vec![];
    };
    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, body);
    let mir = &bwf.body;
    // A closure's debug scopes start a new MIR body. The lexical
    // scopes of its enclosing function still count for shadow labels.
    // Resolve the HIR binding through the MIR lint root using a fresh
    // naming table, independent of column registration and layout.
    let binding_names = crate::expr_visitor_utils::BindingNameCache::default();
    let lexical = binding_names.body_binding_names(&tcx, body);
    let qualified = captions::shadow::sites(tcx, mir, &binding_names, extra.rows);
    let mut names = BTreeMap::new();
    let mut counts = BTreeMap::<_, Vec<Local>>::new();
    for (&id, name) in &raw.mir.names {
        let l = Local::from_u32(id);
        let span=mir.local_decls[l].source_info.span;
        let async_input=span.is_desugaring(rustc_span::DesugaringKind::Async) &&
            mir.args_iter().any(|q|q==l) &&
            matches!(tcx.def_kind(body),rustc_hir::def::DefKind::Fn|rustc_hir::def::DefKind::AssocFn) &&
            tcx.asyncness(body).is_async() && tcx.sess.source_map().span_to_snippet(span).ok()
                .is_some_and(|src|src.split(|ch:char|!ch.is_alphanumeric() && ch!='_').any(|x|x==name));
        if !raw.mir.bindings.contains_key(&id)
            || span.from_expansion() && !async_input
        {
            continue;
        }
        if l.index()==2 && mir.args_iter().any(|a|a==l) &&
            matches!(tcx.coroutine_kind(body),Some(rustc_hir::CoroutineKind::Desugared(rustc_hir::CoroutineDesugaring::Async,_))){
            continue
        }
        let display=lexical.local(tcx,mir,l)
            .map(|(_,s)|crate::expr_visitor_utils::display_text(&s))
            .unwrap_or_else(||raw.mir.numbered.get(&id).unwrap_or(name).clone());
        counts.entry(display.clone()).or_default().push(l);
        let name = qualified.get(&l).map_or_else(|| display.clone(), |(_, site)| site.name(&display));
        names.insert(l, name);
    }
    for group in counts.values().filter(|g| g.len() > 1) {
        if !binding::separate(tcx, mir, &lexical, group) {
            for local in group {
                names.remove(local);
            }
        }
    }
    let mut next = BTreeMap::new();
    let mut prev: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut reachable = BTreeSet::new();
    let mut queue = vec![START_BLOCK.start_location()];
    let mut capture_inputs = BTreeSet::new();
    let mut definitions: BTreeMap<_, Vec<_>> = BTreeMap::new();
    while let Some(at) = queue.pop() {
        if !reachable.insert(at) {
            continue;
        }
        let block = &mir[at.block];
        let mut edges = vec![];
        if let Some(stmt) = block.statements.get(at.statement_index) {
            if let StatementKind::Assign(a) = &stmt.kind {
                if let Rvalue::Aggregate(kind, ops) = &a.1 {
                    if matches!(**kind, AggregateKind::Closure(..)) {
                        capture_inputs.extend(ops.iter().filter_map(|op| op.place()?.as_local()));
                    }
                }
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
    let mut question_slots = BTreeSet::new();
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
            question_slots.insert(l);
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
        rows: extra.rows,
        extents: if extra.timeline {attachment::Extents::read(tcx.hir_body_owned_by(body))} else {Default::default()},
        samples: Default::default(),
        phases: Default::default(),
        uses:binding::Uses::read(tcx,mir),
        input_scope: Default::default(),
        pattern_peers: Default::default(),
        capture_inputs,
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
        // Derive the veto independently from MIR, even for reborrows.
        exposed: escape::escaped(tcx, mir),
        next,
        prev,
        reachable,
        names,
        binding_names,
        question_slots,
        issues,
        unnamed_ends: BTreeSet::new(),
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
        let mut join_request;
        let r = if let Question::Meet(p, _) | Question::ExitJoin(p, _) = &r.question {
            let at = match &r.question {
                Question::Meet(_, edges) => c.first_meet(edges),
                Question::ExitJoin(_, anchor) => {
                    let at = anchor.block.start_location();
                    // A carried exit can sample a later call in the
                    // same block. Check the common entry itself.
                    c.straight(at, *anchor).map(|_| at)
                }
                _ => None,
            };
            let Some(at) = at else {
                omit(r, "no verified merge", None);
                continue;
            };
            join_request = r.clone();
            join_request.domain.witness = MarkWitness::Point(Cut::Before(at));
            join_request.folded.push(Cut::Before(at));
            join_request.question = Question::Join(p.clone());
            &join_request
        } else {
            r
        };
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
                let assertion_end = if matches!(fact, Fact::End { .. }) {
                    c.assertion_end(&witness)
                } else { None };
                let mut domain = r.domain.clone();
                domain.witness = witness;
                out.push(Proven {
                    execution:Execution{assertion_end,..Default::default()},
                    last_read: None,
                    contrast: None,
                    both: None,
                    approach: None,
                    node: r.node,
                    domain,
                    departure: None,
                    route: vec![],
                    arm: None,
                    cue: None,
                    expansion: None,
                    capture: None,
                    fact,
                    evidence,
                    order: (r.folded.len() + 1, 5, slot),
                    context: r.folded.iter().chain(&r.anchors).copied().collect(),
                });
            } else if let Some(pair) = c.contrast(r, nodes) {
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
                Question::Access(_)
                    | Question::MergedAccess(..)
                    | Question::Join(_)
                    | Question::Entry(_)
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
                execution:Default::default(),
                last_read: None,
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
                expansion: None,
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
                    let literal=c.literal_direction(&fact,&route);
                    let evidence = route
                        .iter()
                        .map(|&at| format!("{at:?} {}", raw.mir.steps[&loc(at)].stmt))
                        .collect::<Vec<_>>()
                        .join(" → ");
                    answer(fact, 0, index, evidence);
                    out[before].route = route;
                    out[before].execution.literal=literal;
                } else if let Some((fact, route, normal)) = c.relay(at, from, to, *operand, r) {
                    let mut result = r.clone();
                    result.domain.witness = MarkWitness::Edge(at, normal);
                    if let Some((_, rank, _)) = c.home(&result) {
                        let evidence = route
                            .iter()
                            .map(|&x| format!("{x:?} {}", raw.mir.steps[&loc(x)].stmt))
                            .collect::<Vec<_>>()
                            .join(" → ");
                        let inputs = match (&fact, c.term(at)) {
                            (Fact::Relay { mode: RelayMode::Reborrow { .. }, .. },
                                Some(TerminatorKind::Call { args, .. })) => Some(args.len()),
                            _ => None,
                        };
                        let name_returned_value = matches!((&fact, c.term(at)),
                            (Fact::Relay { mode: RelayMode::Method { source, how: Pass::Move }, passed, .. },
                                Some(TerminatorKind::Call { func, args, destination, .. }))
                            if args.len() == 1 && destination.as_local().is_some()
                                && destination.local != source.id.local
                                && PlaceId::new(c.tcx,*destination) == *passed
                                && matches!(args[0].node.ty(c.mir, c.tcx).kind(),
                                    ty::Ref(_,inner,m)
                                        if m.is_mut() && ((!inner.is_ref() && *inner == destination.ty(c.mir,c.tcx).ty)
                                            || func.const_fn_def().is_some_and(|(id, _)|
                                                c.tcx.is_lang_item(id, rustc_hir::LangItem::IteratorNext)))));
                        answer(fact, 1, 0, evidence);
                        out[before].execution.name_returned_value = name_returned_value;
                        out[before].execution.relay_inputs = inputs;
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
                if let (Some(SourceSlot::Place(part)),MarkWitness::Point(Cut::At(_)))=(operand,&r.domain.witness){
                    if let Some((fact,proof))=state.taken_part(&c,p,part,at){answer(fact,2,1,proof);}
                    else if part==p {
                        if let Some(fact)=c.literal_argument(at,p,&md) {
                            answer(fact,2,1,raw.mir.steps[&loc(at)].stmt.clone());
                        }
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
            Question::Emptied(p) => {
                if let Some((fact, evidence)) = state.emptied(&c, p, at) {
                    answer(fact, 1, 0, evidence)
                }else if matches!(r.domain.witness,MarkWitness::Point(Cut::AfterNormal(x)) if x==at){
                    for &m in &md.loc_map[at]{
                        let q=md.move_paths[md.moves[m].path].place;
                        if let Some((fact,evidence))=state.taken_part(&c,p,&PlaceId::new(c.tcx,q),at){
                            answer(fact,1,m.index(),evidence)
                        }
                    }
                }
            }
            Question::Column(_)=>{},
            Question::MergedAccess(p, paths) => {
                if let MarkWitness::Span { from, to } = &r.domain.witness {
                    if let Some(join) = c.first_meet(paths).filter(|_| from.is_empty()) {
                        let interval = MarkWitness::Span {
                            from: vec![Cut::Before(join)],
                            to: to.clone(),
                        };
                        if let Some((fact, proof)) = state.access(&mut c, p, &interval) {
                            answer(fact, 0, 0, format!("{paths:?} meet at {join:?}; {proof}"));
                            out[before].domain.witness = interval;
                        }
                    }
                }
            }
            Question::Access(p) => {
                if let Some((fact, proof)) = state.access(&mut c, p, &r.domain.witness) {
                    answer(fact, 0, 0, proof);
                } else if let Some((fact,proof,domain))=state.distinct_column_denial(&mut c,p,r,nodes,extra) {
                    answer(fact,0,0,proof);
                    out[before].domain.witness=domain;
                } else if let Some((fact,proof,domain))=state.chain_owner(&mut c,p,r,nodes,extra) {
                    answer(fact,0,0,proof);
                    out[before].domain.witness=domain;
                } else if let Some((fact,proof,domain))=state.pattern_exit(&c,p,r,nodes,extra) {
                    answer(fact,0,0,proof);
                    out[before].domain.witness=domain;
                } else if let Some((fact,proof,domain,fields))=state.folded_arm(&mut c,p,r,nodes,extra.rows) {
                    answer(fact,0,0,proof);
                    out[before].domain.witness=domain;
                    out[before].execution.moved_elements=fields;
                } else if let Some((fact,proof,domain))=state.split_partial(&mut c,p,r,nodes,extra.rows){
                    answer(fact,0,0,proof);
                    out[before].domain.witness=domain;
                } else if let MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(split, chosen),
                    to,
                    ..
                } = &r.domain.witness
                {
                    // A folded nested branch can pair the entry of one
                    // leg with the final observation on its sibling.
                    // Prove the whole diamond including both boundaries.
                    if let (Some(join), [Cut::Before(stop)]) =
                        (c.merge_after(*split), to.as_slice())
                    {
                        if c.real_edge(*split, *chosen)
                            && c.next[split]
                                .iter()
                                .any(|&other| other != *chosen && c.run(other, *stop).is_some())
                        {
                            let both = MarkWitness::Span {
                                from: vec![Cut::Before(*split)],
                                to: vec![Cut::Before(join)],
                            };
                            if let Some((fact, proof)) = state.access(&mut c, p, &both) {
                                answer(
                                    fact,
                                    0,
                                    0,
                                    format!("entire diamond {split:?} to {join:?}: {proof}"),
                                );
                                out[before].domain.witness = both;
                            }
                        }
                    }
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
                            Fact::Parameter {
                                wild: c.wildcard(dest.id.local),
                                dest,
                                part: None,
                            },
                            0,
                            0,
                            format!("argument {:?}: {:?}", p.local, mir.local_decls[p.local].ty),
                        );
                    }
                }
            }
            Question::Meet(..) | Question::ExitJoin(..) => unreachable!("resolved above"),
            Question::Join(p) => {
                if let Some((fact, proof)) = state.join(&c, p, at) {
                    answer(fact, 0, 0, proof);
                }
            }
        }
        // A read of a static leaves the original in static storage.
        // Its copy is a separate installation in local storage.
        if out.len() > before {
            if let Fact::Store {
                dest,
                origin:
                    Some(StoreOrigin::StaticRead {
                        item,
                        source,
                        address,
                    }),
                ..
            } = &out[before].fact
            {
                let fact = Fact::StaticCopy {
                    initialized:c.constant_static(source,*address),
                    dest: dest.clone(),
                    item: item.clone(),
                    source: source.clone(),
                    address: *address,
                };
                let saved = &out[before];
                out.push(Proven {
                    execution:Default::default(),
                    fact,
                    domain: saved.domain.clone(),
                    node: saved.node,
                    order: (saved.order.0, 1, 0),
                    evidence: saved.evidence.clone(),
                    route: saved.route.clone(),
                    context: saved.context.clone(),
                    arm: saved.arm,
                    cue: saved.cue.clone(),
                    expansion: None,
                    capture: None,
                    contrast: None,
                    approach: saved.approach,
                    departure: saved.departure,
                    both: None,
                    last_read: None,
                });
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
                (!matches!(r.question, Question::Access(_) | Question::MergedAccess(..)))
                    .then_some(at),
            )
        }
    }
    c.companion_drops(requests, &mut state, &mut out);
    c.paired_calls(requests, &mut out);
    c.alias_arguments(requests, &mut out);
    c.occurrences(singles, &mut state, &mut out, nodes);
    out.retain(|p| !matches!((&p.fact, &p.domain.witness), (Fact::End { loan, .. }, MarkWitness::Edge(at, _))
        if state.behind_ended(&loan.via.as_ref().map_or(&loan.source, |v| &v.base).id, *at)));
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
    c.nested_calls(&mut out, results, nodes);
    c.macro_inputs(requests, &mut out, nodes);
    c.outputs(&mut out, nodes);
    c.qualify_paths(&mut out);
    let mut part_inputs=Vec::new();
    for result in &mut out {
        state.reassignment(&c, result);
        c.supply(result, &mut part_inputs, |_| true);
        state.explain_use(&c, result);
    }
    c.elements(&mut out);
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
    // Coalesce a separately proved final read with the local caller
    // boundary on the very same surface and branch. Preserve both cuts
    // in the proof log. A later loan end remains a distinct sentence.
    let mut reads = BTreeMap::new();
    for p in &out {
        if let (Fact::LastUse { holder, .. }, MarkWitness::Point(Cut::At(at))) =
            (&p.fact, &p.domain.witness)
        {
            reads
                .entry((p.node, p.arm, holder.id.local))
                .or_insert_with(BTreeSet::new)
                .insert(*at);
        }
    }
    let mut combined = BTreeSet::new();
    for p in &mut out {
        let Fact::CallerBoundary {
            holder, boundary, ..
        } = &p.fact
        else {
            continue;
        };
        let local = if let Boundary::Alias { alias, .. } = boundary {
            alias.id.local
        } else {
            holder.id.local
        };
        let Some(points) = reads.get(&(p.node, p.arm, local)) else {
            continue;
        };
        let Some(&at) = points.first().filter(|_| points.len() == 1) else {
            continue;
        };
        let same = match boundary {
            Boundary::Staged { read, .. } => *read == format!("{at:?}"),
            Boundary::Reborrow { issue, .. } | Boundary::BorrowSlot { issue, .. } => {
                *issue == format!("{at:?}")
            }
            Boundary::Alias { .. } => matches!(p.domain.witness,MarkWitness::Edge(x,_) if x==at),
            _ => false,
        };
        if same && combined.insert((p.node, p.arm, local, at)) {
            p.last_read = Some(at);
            p.evidence
                .push_str(&format!("; final direct read of {local:?} at {at:?}"));
        }
    }
    out.retain(|p| !matches!((&p.fact,&p.domain.witness),(Fact::LastUse{holder,..},MarkWitness::Point(Cut::At(at))) if combined.contains(&(p.node,p.arm,holder.id.local,*at))));
    state.visible_permissions(&mut c,&mut out,nodes,extra.rows,gaps);

    if extra.timeline {
        c.relay_marks(&mut out, nodes, extra);
        let n = c.missing(wanted, extra, &mut state, &mut out);
        // Some loop bindings first acquire an occurrence here (e.g.
        // multiple loops with a shadowed binding). Use the same checked
        // Some payload as on a dot. A projected receipt waits until
        // any more specific handoff has been proved.
        for result in &mut out[n..] {
            c.supply(result, &mut part_inputs, |source| {
                matches!(source, Supply::Payload { iterator: true, .. })
            });
        }
        c.capture_writes(wanted, extra, &mut out);
        c.capture_drops(wanted,extra,&mut out);
        c.describe_captures(&mut out);
        c.macro_operands(&mut out);
        c.successes(wanted, extra, &mut out);
        c.early_returns(wanted,extra,&mut out);
        c.consequences(wanted, &md, extra, &mut out);
        c.test_reads(wanted,extra,&mut out);
        c.scope_drops(&mut out);
        c.unstated_ends(wanted,extra,&mut out);
        c.argument_scopes(wanted,extra,&mut out);
        if wanted.detached.is_none() {
            c.static_accesses(wanted, extra, nodes, &mut out);
        }
        c.qualify_paths(&mut out[n..]);
        c.separate_returns(&mut out,nodes,extra);
        if wanted.detached.is_none() {
            c.static_initializer(wanted, extra, &mut out);
        }
        // Keep a separate receipt for the original source of a
        // destructured binding. The arrow only describes one step.
        let components:Vec<_>=out.extract_if(..,|p|p.execution.literal.is_some()).collect();
        let demands = required(&out);
        c.handoffs(wanted, &demands, accept, extra, nodes, &mut out);
        out.retain(|p| !matches!((p.fact(), &p.domain.witness),
            (Fact::End { loan: Loan { index: Some(k), .. }, .. }, &MarkWitness::Edge(at, to))
                if c.unnamed_ends.contains(&(*k, at, to))));
        out.extend(components);
        c.item_stores(&mut out,part_inputs);
        c.field_recipients(&mut out);
        if c.raw.mir.closure_body {
            let outer=c.tcx.local_parent(body);
            let upper=&crate::portable::get_body_with_borrowck_facts(c.tcx,outer).body;
            // Resolve an inner operand by its MIR environment slot. The
            // closure aggregate in the parent proves which outer place
            // supplied that slot. The operation and path stay in the child.
            for p in &mut out[n..] {
                // Index and deref often receive a temporary reborrow
                // of an environment field. Trace that operand before
                // resolving its slot in the outer closure aggregate.
                if p.node>=extra.first && matches!(p.fact(),Fact::Result{..}|Fact::Relay{..}){
                    if let Some(related)=c.related_place(p){
                        // Captured operands follow the same preference
                        // as locals. Keep the consumer's own token.
                        if related.alongside && extra.has_call(tcx,c.mir,p){continue}
                        p.capture=related.places.iter().find_map(|place|{
                            let q=*c.uses.environment.get(place)?;
                            let (_,_,field,..)=c.environment(q)?;
                            upper.local_decls.indices().find_map(|col|c.capture_column(outer,col,q,field))
                        });
                        if p.capture.is_some(){continue}
                    }
                }
                let source=match p.fact(){
                    Fact::Move{source,..}|Fact::Copy{source,..}|Fact::Consumed{source,..}=>source,
                    Fact::Borrow{loan,..}|Fact::Reserve{loan,..}|Fact::Activate{loan,..}|Fact::End{loan,..}=>loan.via.as_ref().map_or(&loan.source,|v|&v.base),
                    Fact::WriteThrough{dest,..}=>dest,
                    Fact::Drop{decision:DropDecision::Guard{guard},temporary:true,..}=>&guard.input,
                    Fact::Drop{place,..}=>place,
                    Fact::Result{via:ResultPath::Deref{receiver:Some(q),..},..}=>q,
                    _=>continue,
                };
                let Some(&q)=c.uses.environment.get(&source.id) else{continue};
                let Some((_,_,field,..))=c.environment(q) else{continue};
                p.capture=upper.local_decls.indices().find_map(|col|c.capture_column(outer,col,q,field));
            }
        }
    }
    // Include derived requests and new marks in the independent
    // operand pass. No proposal gets a late path around it.
    if !extra.timeline{c.scope_drops(&mut out);}
    for proof in &mut out{
        let Fact::Borrow{loan,to:None,usage,formatting:None}=&mut proof.fact else{continue};
        if usage.is_some(){continue}
        let MarkWitness::Point(Cut::At(at))=proof.domain.witness else{continue};
        if let Some((slot,binding))=c.guard_binding(at,&loan.source.id){
            use rustc_utils::BodyExt;
            proof.execution.guard_attempt = crate::facts::guarded_arm_attempt(
                tcx, c.mir.location_to_hir_id(at), c.mir.source_info(at).span,
            );
            *usage=Some(BorrowUse::Guard{slot,binding});
        }
    }
    state.conflicts(&mut c,requests,&mut out,nodes,extra.rows);
    state.occupancy(&mut c,requests,&mut out,nodes,extra);
    // Include the incoming restrictions, initialization and scope
    // drops before separating strokes on opposite sides of a dot.
    state.cleanup_slopes(&mut c,&mut out,nodes,extra.rows);
    c.assignment_paths(&mut out);
    c.name_selected_paths(&mut out);
    c.name_shared_breaks(&mut out);
    for p in &mut out {
        if let Some(node) = nodes.get(p.node) {
            if let Some(points) = state.bypass_assignment(&mut c, p, *node) {
                let [test, other, store, exit, tail, join] = points;
                p.execution.bypass_assignment = Some(points);
                p.evidence.push_str(&format!("; if let at {test:?}, String assigned at {store:?} before {exit:?}, unassigned from {other:?} through {tail:?}, mixed at {join:?}"));
            } else if let Some(sites) = state.block_join(&c, p, *node, extra.rows) {
                p.execution.block_join = Some(sites);
                p.evidence.push_str(&format!("; fieldless move in labelled break at {:?}, Gotos {:?} and {:?} join at {:?}", sites[0], sites[1], sites[2], sites[3]));
            } else if let Some(join) = state.loop_join(&c, p, *node, extra.rows) {
                p.evidence.push_str(&format!("; loop exit {:?}, {}", join.points[2], join.proof));
                p.execution.loop_join = Some(Box::new(join));
            }
        }
    }
    for p in &mut out {
        if let Some(cue) = c.fallthrough(p) {
            p.cue = Some(cue);
        }
    }
    scope_exit::name_operands(&c,&mut out);
    if extra.timeline { c.qualify_joined_reborrow(&mut state,&mut out); }
    c.check_conditions(&mut out,gaps);
    c.local_tests(&mut out);
    c.assertion_continuations(&mut out);
    c.continuations(&mut out,nodes,extra.rows);
    c.byte_view_ends(&mut out);
    state.loop_carriers(&c, &mut out, nodes);
    state.check_restrictions(&c,&mut out,gaps,extra.rows,nodes,requests);
    // A borrow whose only consumer is a call can identify the actual
    // recipient even in a closure or coroutine body, where there need
    // not be a separately drawn argument arrow.
    c.name_borrow_inputs(&mut out);
    c.name_indexed_temporaries(&mut out);
    c.captured_inputs(&mut out);
    if c.raw.mir.closure_body {
        for proof in &mut out {
            proof.execution.capture_moved = c.empty_capture(proof, &md);
        }
    }
    c.check_claims(&mut out,gaps);
    out.retain(|p| {
        if p.execution.literal.is_none() || c.check_literal_route(p,&md).is_some() {return true}
        gaps.push(json!({"reason":"recheck: literal route","node":p.node,
            "body":p.domain.body.def_index(),"fact":p.fact,"at":format!("{:?}",p.domain.witness)}));
        false
    });
    state.check_permissions(&mut c,&mut out,gaps);
    brief::conditions(&c, &md, &mut out);
    state.explain_cleanup(&c,&mut out);
    state.explain_empty_drops(&c,&mut out);
    let mut parts=None;
    c.terminal_marks(&mut out,nodes,extra,&mut parts);
    c.release_terminals(&mut out, nodes, extra, &mut state);
    c.unwind_marks(&out,nodes,extra,&mut parts);
    drop_order::certify(&c, &mut parts, &mut out, |execution, step| {
        execution.drop_step = Some(Box::new(step));
    });
    let field_drops=out.iter().filter_map(|r|match r.fact(){
        Fact::Drop{decision:DropDecision::Variant{variant},flag:true,exit,..}=>
            Some((r.node,variant.drop,*exit)),_=>None,
    }).collect::<BTreeSet<_>>();
    for p in &mut out{
        if let (Fact::Drop{exit:Some((bb,i)),leg,..},MarkWitness::Point(Cut::At(at)))=(&p.fact,&p.domain.witness){
            let from=Location{block:BasicBlock::from_u32(*bb),statement_index:*i as usize};
            let via=leg.map(|(b,n)|Location{block:BasicBlock::from_u32(b),statement_index:n as usize});
            if let Some(route)=c.destruction_route(Some(from),via,*at){
                p.execution.drop_suffix=route.iter().map(|x|format!("{x:?}")).collect();
            }
        }
        if let (Fact::Drop{decision:DropDecision::Variant{variant},flag:false,exit,..},MarkWitness::Point(Cut::At(at)))=(&p.fact,&p.domain.witness){
            if parts.get_or_insert_with(||runtime::Replay::new(&c)).as_ref().and_then(|rt|rt.variant_gate(&c,*at,variant)).is_some(){
                if let Some((bb,n))=*exit{
                    let from=Location{block:BasicBlock::from_u32(bb),statement_index:n as usize};
                    p.execution.empty_tag=c.empty_tag_exit(from,*at,&PlaceId::local(variant.field.local));
                }
                p.execution.variant_gate=Some(!field_drops.contains(&(p.node,variant.drop,*exit)));
                p.evidence.push_str(&format!(" | tag, flag and destructor checked at {variant:?}"));
            }
        }
        let mut empty=false;
        if let (Fact::Drop{decision:DropDecision::Variant{variant},flag:true,temporary:false,exit:None,leg:None,..},MarkWitness::Point(Cut::At(at)))=(&p.fact,&p.domain.witness){
            if let Some(entry)=parts.get_or_insert_with(||runtime::Replay::new(&c)).as_ref()
                .and_then(|rt|rt.variant_gate(&c,*at,variant))
                .and_then(|()|c.continue_payload(p,variant,*at,nodes,extra,&mut state)){
                p.execution.selected_payload=Some(entry);
                p.evidence.push_str(&format!(" | whole payload on continue from {entry:?} into {at:?}"));
            }
        }
        let definite=state.definite_drop(&c,p,&mut empty);
        state.skipped_group(&c,p);
        p.execution.concrete_part=scope_exit::concrete_part(&c,p).is_some();
        if matches!(p.fact,Fact::Drop{decision:DropDecision::ConditionalFields{..},exit:None,leg:None,..}|
            Fact::Drop{decision:DropDecision::Runtime{how:Lowering::ConditionalParts,..},temporary:false,exit:None,leg:None,..}){
            p.execution.aggregate_drop=parts.get_or_insert_with(||runtime::Replay::new(&c)).as_ref()
                .and_then(|rt|rt.aggregate(&c,p));
        }
        if matches!(p.fact,Fact::Drop{decision:DropDecision::Partial{..}|DropDecision::ConditionalFields{..}|
            DropDecision::Fields{..}|DropDecision::Runtime{how:Lowering::Parts,..},temporary:false,..}) &&
            p.execution.input_drop.is_none(){
            if let Some(plan)=parts.get_or_insert_with(||runtime::Replay::new(&c)).as_ref()
                .and_then(|rt|rt.retained_parts(&c,p,&mut state)){
                p.execution.parts=plan;
                let (a,b)=templates::render(p);
                if a.split_whitespace().count()>25 || b.split_whitespace().count()>25{p.execution.parts.clear()}
            }
        }else{
            p.execution.return_resource = matches!(p.fact(),
                Fact::Drop { decision: DropDecision::Direct, flag: true, temporary: false, .. })
                && definite.is_some_and(|(returns,q)|returns && c.resource_type(q));
            p.execution.definite_drop=definite.map(|(returns,_)|returns);
            p.execution.empty_drop=empty;
        }
        if p.execution.parts.is_empty() && matches!(p.fact,
            Fact::Drop{temporary:true,decision:DropDecision::Runtime{how:Lowering::Discriminant,..},..}|
            Fact::Drop{temporary:false,
            decision:DropDecision::Fields{..}|DropDecision::ConditionalFields{..}|
                DropDecision::Runtime{how:Lowering::ConditionalParts|Lowering::Parts|Lowering::Discriminant,..},..}){
            p.execution.dispatch=parts.get_or_insert_with(||runtime::Replay::new(&c)).as_ref()
                .and_then(|rt|rt.tag_dispatch(&c,p));
            if p.execution.dispatch.is_some(){
                let (a,b)=templates::render(p);
                if a.split_whitespace().count()>25 || b.split_whitespace().count()>25{p.execution.dispatch=None}
            }
        }
        if p.execution.parts.is_empty() && matches!(p.fact,Fact::Drop{temporary:false,
                decision:DropDecision::Partial{..}|DropDecision::Fields{..}|DropDecision::ConditionalFields{..}|
                DropDecision::Runtime{how:Lowering::Parts|Lowering::ConditionalParts|Lowering::Flag,..},..}){
            p.execution.retained_slice=parts.get_or_insert_with(||runtime::Replay::new(&c)).as_ref()
                .and_then(|rt|rt.retained_slice(&c,p));
            if p.execution.retained_slice.is_some(){
                let (a,b)=templates::render(p);
                if a.split_whitespace().count()>25 || b.split_whitespace().count()>25{p.execution.retained_slice=None}
            }
        }
    }
    for p in &mut out{
        c.check_open_variant(p,extra);
        p.execution.static_ref=c.static_reference(p);
        p.execution.input=c.call_input_name(p);
        p.execution.mutable_input=c.mutable_input(p);
        p.execution.supplied=c.empty_input(p);
        p.execution.called=c.called_result(p);
        if p.execution.called.is_some(){
            let (a,b)=templates::render(p);
            if a.split_whitespace().count()>25 || b.split_whitespace().count()>25{p.execution.called=None}
        }
        if let Fact::Relay{mode:RelayMode::Packed{..},..}=p.fact(){
            if let Some(TerminatorKind::Call{destination,..})=p.route().first().and_then(|at|c.term(*at)){
                let t=destination.ty(c.mir,c.tcx).ty;
                p.execution.boxed_fields = c.boxed_fields(p);
                p.execution.packed_type=if t.is_box(){Some("Box")}else if t.ty_adt_def().is_some_and(|d|
                    c.tcx.is_lang_item(d.did(),rustc_hir::LangItem::String)){Some("String")}else{None};
            }
        }
        if let Fact::Access { access: Access::Constraint { target, .. }, .. } = &p.fact {
            p.execution.qualified_lender = c.shadowed.contains(&target.id.local);
        }
        p.execution.adjustment=c.adjustment(p);
        p.execution.written=c.written_operation(p);
        p.execution.operator_place=c.operator_place(p);
        if let Some(store) = c.index_copy(p) {
            p.execution.index_copy = true;
            p.evidence.push_str(&format!(" | copied index result at {store:?}"));
        }
        p.execution.addition=c.addition(p);
        if let Fact::Result{via:ResultPath::WithInputs{producer,first,second,..},..}=&p.fact {
            // Even two calls selected from the same impl can use
            // different syntax. Check the source of every input.
            p.execution.addition_input=std::iter::once(first).chain(second)
                .all(|arg|c.addition_call(arg.call,producer,Some(arg.normal)));
        }
        p.execution.closure_result=p.execution.addition &&
            matches!(&p.fact,Fact::Result{dest,via:ResultPath::Whole,..}
                if dest.id.local==RETURN_PLACE && dest.id.projection.is_empty()) &&
            matches!(c.tcx.def_kind(body),rustc_hir::def::DefKind::Closure);
        if let Fact::Handoff{delivery}=&p.fact{
            if let Recipient::Binding{root,..}=&delivery.destination{
                if delivery.source_side && root.projection.is_empty() && !c.shadowed.contains(&root.local) &&
                    c.mir.local_decls[root.local].ty.ty_adt_def().is_some_and(|d|
                        c.tcx.is_diagnostic_item(rustc_span::sym::Result,d.did())){
                    p.execution.result_owner=c.named(Place::from(root.local));
                }
            }
        }
        if let (Fact::End{returning:Some(CallEnd::Named(callee)),..},MarkWitness::Edge(at,to))=(&p.fact,&p.domain.witness){
            if let Some(TerminatorKind::Call{call_source:CallSource::OverloadedOperator,func,target:Some(target),..})=c.term(*at){
                if target.start_location()==*to && c.callee(*at,func).as_ref()==Some(callee) &&
                    func.const_fn_def().and_then(|(id,_)|c.tcx.trait_of_assoc(id)).is_some_and(|tr|
                        [c.tcx.lang_items().eq_trait(),c.tcx.lang_items().partial_ord_trait()].contains(&Some(tr))){
                    p.execution.comparison=c.written_comparison(*at);
                    let (a,b)=templates::render(p);
                    if a.split_whitespace().count()>25 || b.split_whitespace().count()>25{
                        p.execution.comparison=None;
                    }
                }
            }
        }
        p.execution.element=c.element_of_collection(p).is_some();
        p.execution.return_copy=c.named_immutable_return(p).is_some();
        p.execution.indexed_owner=c.indexed_owner(p);
        p.execution.simple_activation=state.uncontested(&c,p);
        p.execution.argument_read=c.argument_read(p);
        if let Some(ArgumentRead {read, active, source, ..})=&p.execution.argument_read{
            p.evidence.push_str(&format!("; argument read {read:?} precedes mutable receiver use {active:?}"));
            if let ArgumentSource::Reassigned { replacement, owners, .. }=source {
                p.evidence.push_str(&format!("; receiver slot overwritten at {replacement:?}, saved reference reaches activation"));
                if let Some((old,new,path))=owners {
                    p.evidence.push_str(&format!("; {:?} then {:?} via {path:?}",old.id,new.id));
                }
            }
        }
        // For a direct assignment and a call's normal return use
        // rustc's actual result place. Do not infer a type from a name.
        let value=match p.fact(){
            Fact::Store{dest,origin:None|Some(StoreOrigin::Member{copied_from:None,constant:false,string:false,..}),..} if dest.ty==Category::Value=>Some(&dest.id),
            Fact::Result{via:ResultPath::Scratch,dest,..} if dest.ty==Category::Value=>Some(&dest.id),
            Fact::Result{via:ResultPath::Prepared{slot,..},dest,..} if dest.ty==Category::Value=>Some(slot),
            _=>None,
        };
        if let Some(q)=value.and_then(|id|state::State::product_place(&c,id).or_else(||{
            let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
            let dst=c.assignment(at)?.0;
            (PlaceId::new(c.tcx,dst)==*id).then_some(dst)
        })){
            p.execution.result_type=c.value_label(q);
        }
        if let Fact::Access{place,access:Access::Read|Access::SharedDuring,..}=p.fact(){
            if let Some(q)=state::State::product_place(&c,&place.id) {
                let ty=q.ty(c.mir,c.tcx).ty;
                if matches!(ty.kind(),ty::Bool|ty::Char|ty::Int(_)|ty::Uint(_)|ty::Float(_)){
                    p.execution.scalar=Some(ty.to_string());
                }
            }
        }
        let Fact::Store{dest,origin:Some(StoreOrigin::Scalar|StoreOrigin::Member{constant:true,..}|StoreOrigin::Element{literal:true,..}),..}=p.fact() else{continue};
        let Some(q)=state::State::product_place(&c,&dest.id) else{continue};
        let t=q.ty(c.mir,c.tcx).ty;
        if matches!(t.kind(),ty::Bool|ty::Char|ty::Int(_)|ty::Uint(_)|ty::Float(_)){
            p.execution.scalar=Some(t.to_string());
        }
    }
    if extra.timeline && wanted.detached.is_none(){
        c.frame_captions(wanted,nodes,extra.rows,&mut out);
        c.surface_captions(wanted,nodes,extra,requests,&mut out);
        state.restricted_arms(&mut c,&mut out,nodes,requests,extra,gaps);
    }
    c.bind(&mut out,nodes,extra,gaps);
    state.bracket_access(&c,nodes,extra.rows,&mut out);
    if extra.timeline && wanted.detached.is_none(){
        state.held_lines(&c,wanted,nodes,extra,&mut out);
        state.held_reborrows(&mut c, &mut out, nodes, requests, extra, gaps);
    }
    if extra.timeline {
        c.source_intervals(&mut out,nodes,extra);
        state.alternative_fields(&mut c, &mut out, requests, nodes, extra);
        state.returned_owners(&mut c, &mut out, nodes, extra.rows);
        state.fields_of_held_references(&c, &mut out, nodes, extra.rows);
        if wanted.detached.is_none() {
            state.mutable_rails(&c, nodes, extra, &out);
            state.grey_lanes(&c, nodes, extra);
        }
        scope_exit::returning::endings(&c, &mut out);
    }
    // In particular, an origin can be live before its multiline let
    // has introduced a visible name. Classify only surviving holders.
    state.iterator_holders(&c, &mut out, nodes);
    // This includes the actual exits of the iterator itself.
    c.final_visits(&mut out);
    for p in &mut out {
        if let Some(sites) = nodes.get(p.node).and_then(|&n| c.across_for_header(p,n)) {
            p.execution.across_for_header = true;
            p.evidence.push_str(&format!("; multiline for input, next and binding {sites:?}"));
        }
    }
    c.guard_copies(&mut out);
    c.next_moves(&mut out,extra.rows,nodes);
    state.shadows(&c,&mut out);
    c.order_replacements(&mut out);
    c.elided_replacements(&mut out);
    state.cleanup_limits(&c,&mut out);
    transfer::receiver_limits(&mut out);
    c.patterned_inputs(&mut out);
    c.input_ends(&mut out);
    for q in &mut out {
        if let Some(mut reason) = c.classification(q) {
            if let Fact::Copy { source, to, .. } = q.fact() {
                reason.readable = state.after_copy(&mut c, source, to, &q.route);
            }
            q.execution.copy_trait = Some(reason);
        }
    }
    state.condition_exits(&c,&mut out,extra.rows);
    state.horizons(&c,&mut out,extra.rows);
    state.temporary_intervals(&c,&mut out,gaps);
    for p in &mut out {
        p.execution.reborrow = state.bound_reborrow(&c, p, extra.rows);
        if let Some((name,path))=c.borrow_assignment(p) {
            p.evidence.push_str(&format!("; assigned to {name} via {path:?}"));
            p.execution.borrow_assignment=Some(name);
        }
    }
    c.component_moves(&mut out, &md);
    if extra.timeline {
        c.message_actions(&mut out, nodes);
        c.guarded_transfers(&mut out, nodes, extra.rows);
        c.guarded_scope_ends(&mut out, extra);
        c.short_guard_releases(&mut out, nodes, extra.rows);
        c.distinguish_assertions(&mut out);
        c.earlier_exit_moves(&mut out, nodes, extra.rows);
    }
    let pointers=c.raw_arguments(&md);
    c.pointer_inputs(&mut out,&pointers,extra.rows);
    c.distinguish_ends(&mut out,extra.rows,nodes);
    if extra.timeline {
        c.literal_tests(&mut out);
        c.distinct_headings(&mut out);
    }
    c.check_overwrites(&mut out);
    c.expanded_questions(&mut out);
    c.success_holders(&mut out,extra.rows);
    c.expansion_sites(&mut out);
    path::binding_effects(&mut out);
    if extra.timeline {
        c.receiver_steps(&mut out);
    }
    // A macro can interpolate the pattern while generating both
    // its declaration and initializer. Synthetic result icons for
    // such a private slot expose no source event.
    if out.iter().any(|p|matches!(p.fact,Fact::Result{..}) && p.route.iter()
        .any(|&x|c.mir.source_info(x).span.from_expansion())){
        classify::omit_private_receipts(c.tcx,c.mir,&mut out);
    }
    classify::omit_iterator_ends(c.tcx,c.mir,&mut out);
    c.omit_unrestricting_ends(extra.first,&mut out);
    out.retain_mut(|p|{
        if c.builtin_read(p) { return false }
        let Some(entry)=c.cleanup_origin(p) else { return true };
        // Still audit explicit panic cleanups through the exact
        // landing pad. Neither kind is an ordinary student action.
        p.execution.cleanup_only=true;
        classify::panic_action(c.tcx,c.mir,entry)
    });
    // The anonymous payload bound by a lowered question mark has
    // no source identifier. Prefer the actual recipient of that
    // precise operand, if any. This list is local to one MIR body
    // and only includes transfers that survived rebinding.
    let mut recipients = BTreeMap::new();
    for proof in &out {
        let (at,input,dest)=match &proof.fact {
            Fact::Handoff{delivery:d}=> {
                let (Some(input),Recipient::Binding{dest,..},Pass::Move)=(&d.input,&d.destination,&d.mode) else{continue};
                (d.read,input,dest)
            },
            Fact::Move{source,to:Destination::Place(dest),..}=>{
                let Some(&at)=proof.route.first() else{continue};
                (at,&source.id,dest)
            },
            _=>continue,
        };
        recipients.entry((at,input.clone())).or_insert_with(BTreeSet::new).insert(dest.id.clone());
    }
    for p in out.iter_mut().filter(|p|p.node>=extra.first){
        let mut partner=c.related_place(p);
        if let Fact::Consumed{source, recipient,..}=&p.fact {
            if let (true,Some(&at))=(source.name=="the success value from ?",p.route.first()) {
                let related=partner.get_or_insert_with(marks::Related::default);
                if let Some(dest)=recipient{related.places.push(dest.id.clone())}
                if let Some(dest)=recipients.get(&(at,source.id.clone())){related.places.extend(dest.iter().cloned())}
            }
        }
        if let Some(origin)=partner{
            for &(op,ref name) in &origin.calls {
                p.evidence.push_str(&format!(" | {op:?} {name} returned this operand"));
                if !p.context.contains(&Cut::At(op)){p.context.push(Cut::At(op))}
            }
            if !origin.places.is_empty(){p.evidence.push_str(&format!(" | referenced {:?}",origin.places))}
            extra.related.insert((p.node,p.key()),origin);
        }
    }
    if extra.timeline {
        // Only now does the context include the matching producer
        // call for values projected out of a call result.
        c.visit_positions(&mut out);
    }
    if matches!(c.tcx.def_kind(body),rustc_hir::def::DefKind::Const{..} |
        rustc_hir::def::DefKind::AssocConst{..}|rustc_hir::def::DefKind::Static{..}){
        let name=c.tcx.item_name(body.to_def_id()).to_string();
        for p in &mut out {p.execution.initializer=Some(name.clone())}
    }
    if matches!(c.tcx.coroutine_kind(body),Some(rustc_hir::CoroutineKind::Desugared(rustc_hir::CoroutineDesugaring::Async,_))) {
        let frame=c.async_frame().unwrap_or_else(||"this future".into());
        let rpo:BTreeMap<_,_>=traversal::reverse_postorder(c.mir).enumerate().map(|(i,(bb,_))|(bb,i)).collect();
        for p in &mut out{
            if !matches!(p.fact,Fact::Drop{decision:DropDecision::Inside{..},..}){
                p.execution.poll=Some(frame.clone());
                let at=match p.domain.witness{
                    MarkWitness::Point(cut)=>cut.at(),
                    MarkWitness::Edge(a,_)=>a,
                    _=>continue,
                };
                p.execution.order=(rpo.get(&at.block).copied().unwrap_or(usize::MAX),at.statement_index);
            }
        }
    }
    for p in &mut out{
        // Keeping a Box or running Box::drop does not establish that
        // it owns an allocation. Look up the exact MIR owner, even
        // when the displayed name is the dereferenced payload.
        let owner = match &p.fact {
            Fact::Access { place, access: Access::BoxContents { .. }, .. } => Some(place.id.local),
            Fact::Access { place, access: Access::Partial { .. }, .. } if p.execution.retained_box =>
                Some(place.id.local),
            Fact::NoPayload { subject, boxed: true, .. } => Some(subject.local),
            _ => None,
        };
        if let Some(local) = owner {
            let ty = c.mir.local_decls[local].ty;
            p.execution.nonzero_box_payload = crate::facts::box_allocates(c.tcx, c.mir.typing_env(c.tcx), ty);
            if p.execution.nonzero_box_payload {
                p.evidence.push_str(&format!(" | rustc layout of {local:?}'s Box payload is nonzero"));
            }
        }
        if let Fact::Result{via:ResultPath::Whole,..}=p.fact{
            let [op]=p.route.as_slice() else{continue};
            let Some(TerminatorKind::Call{func,..})=c.term(*op) else{continue};
            let Some((id,_))=func.const_fn_def() else{continue};
            p.execution.creation=matches!(c.tcx.def_kind(id),rustc_hir::def::DefKind::Fn|rustc_hir::def::DefKind::AssocFn)
                && c.tcx.asyncness(id).is_async();
        }
    }
    for p in &mut out {
        p.execution.drop_handle = c.dropped_handle(p);
        if let Some(handle) = p.execution.drop_handle {
            p.evidence.push_str(&format!(" | rustc diagnostic item for a {handle:?} handle"));
        }
    }
    if extra.timeline {
        c.book_candidates(&md, &mut out);
        for proof in &mut out {
            proof.execution.stroke_value = c.stroke_value(proof.fact());
            proof.execution.result_holder = c.result_holder(proof);
            if let Some((kind, evidence)) = state.intermediate_cut(&c, proof) {
                proof.execution.intermediate_cut = Some(kind);
                proof.evidence.push_str(&evidence);
            }
            c.describe_index_result(proof);
        }
        c.converted_arguments(&mut out, &md);
        for (i, result) in c.reference_outputs(&mut state, &mut out) {
            out[i].execution.reference_output = Some(result);
        }
    }
    c.constructed_members(&mut out, &md);
    if extra.timeline {
        // Preserve the earlier construction even when only one
        // clause fits. Test the loan together with that statement.
        state.tracking_cuts(&c, &mut out, extra);
    }
    c.describe_conversions(&mut out,&pointers,&md);
    c.pointer_destinations(&mut out,&md);
    if extra.timeline {
        c.guard_departures(&mut out, nodes, extra);
        c.repeated_tests(&mut out);
        c.distinguish_choices(&mut out);
        c.conditional_breaks(&mut out, nodes);
        c.common_break_inputs(&mut out);
        c.departing_columns(&mut out, extra.columns);
        state.empty_continuations(&c,&mut out);
        state.connector_loans(&c,&mut out,nodes);
        state.covered_loans(&mut c,&mut out,nodes);
        if wanted.detached.is_none() {
            state.partly_moved_owners(&c, &out, nodes, extra);
        }
        for i in 0..out.len() {
            if !out[i].execution.early_exits.is_empty() {
                out[i].execution.return_operand = c.return_copy_end(&out[i], &out);
            }
        }
        c.order_destructors(&mut out);
        c.match_writes(nodes, extra, &mut out);
        c.exit_scope_dots(body.local_def_index.as_u32(), extra, &mut out);
    }
    c.kept_borrows(&mut out);
    // Include terminal and companion events. A callee name, a closure
    // type or an enclosing source range says nothing about this body.
    if c.raw.mir.closure_body
        && matches!(c.tcx.def_kind(body), rustc_hir::def::DefKind::Closure)
        && c.tcx.coroutine_kind(body).is_none()
    {
        for proof in &mut out {
            proof.execution.closure_body =
                proof.domain.body.def_index() == body.local_def_index.as_u32();
        }
    }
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
        if matches!(r.question, Question::Column(_) | Question::Access(_) | Question::MergedAccess(..)) {
            return matches!(
                r.domain.mark,
                MarkRef::Stroke { .. } | MarkRef::Piece { .. }
            )
            .then_some((START_BLOCK.start_location(), 0, None));
        }
        if r.domain.window != Window::At {
            return None;
        }
        let at=self.operation(r)?;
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
        let mut skip = 0;
        let name = if let Some(n) = self.names.get(&p.local) {
            n.clone()
        } else if let Some(i)=self.future_parameter(p) {
            skip=1;
            format!("argument {i} stored in the future")
        } else if let Some((n, root, ..)) = self.environment(p) {
            skip = n;
            format!("the captured {root}")
        } else if self.ref_pattern(p.local) {
            format!("parameter {}", p.local.index())
        } else {
            return None;
        };
        self.name_projection(p, skip, name)
    }
    fn name_projection(&self, p: Place<'tcx>, skip: usize, mut name: String) -> Option<Named> {
        let mut variant = None;
        for (base, e) in p.iter_projections().skip(skip) {
            if self.iterators.contains(&p.local) {
                return None;
            }
            let ty = base.ty(self.mir, self.tcx).ty;
            match e {
                ProjectionElem::Deref if ty.is_ref() || ty.is_box() => {
                    name = if name.contains(' ') {
                        if ty.is_box(){format!("the contents of {name}")}else{format!("the value behind {name}")}
                    } else {
                        format!("*{name}")
                    };
                }
                ProjectionElem::Index(i) if ty.is_array() || ty.is_slice() => {
                    // Keep the index local in PlaceId. Rust's bracket
                    // syntax dereferences the base, not the element.
                    name = match self.receiver_index(p, i) {
                        Some(key) if !name.contains(' ') => format!("{}[{key}]", name.trim_start_matches('*')),
                        _ => format!("the indexed element of {name}"),
                    }
                }
                ProjectionElem::Field(f, _) => {
                    let field = match ty.kind() {
                        ty::Tuple(_) => f.index().to_string(),
                        ty::Adt(adt, _) if adt.is_struct() => {
                            adt.non_enum_variant().fields[f].name.to_string()
                        }
                        ty::Adt(adt, _) if adt.is_enum() => {
                            let v = adt.variant(variant.take()?);
                            name = if v.fields.len()==1 && Some(adt.did())==self.tcx.lang_items().option_type() &&
                                matches!(ty.kind(),ty::Adt(_,args) if args.type_at(0).ty_adt_def()
                                    .is_some_and(|d|self.tcx.is_lang_item(d.did(),rustc_hir::LangItem::String))){
                                format!("the String in {name}")
                            }else if v.fields.len() == 1 {
                                format!("the {} part of {name}", v.name)
                            } else {
                                variant_label(v.fields[f].name.as_str(),v.name.as_str(),&name)
                            };
                            continue;
                        }
                        _ => return None,
                    };
                    // Keep an unknown index explicit. A field belongs
                    // to the selected element, not to the collection.
                    if let Some(owner)=name.strip_prefix("the indexed element of ").filter(|s|!s.contains(' ')){
                        name=format!("{}[…].{field}",owner.trim_start_matches('*'));
                        continue;
                    }
                    if name.contains(' ') {
                        name = component_label(field,&name);
                        continue;
                    }
                    // Field access implicitly dereferences a & or Box.
                    // Avoid writing the compiler's explicit (*self).
                    if name.starts_with('*') {
                        name=name.trim_start_matches('*').to_owned();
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
                ProjectionElem::ConstantIndex {
                    offset,
                    from_end: false,
                    ..
                } if ty.is_slice() || ty.is_array() => name = format!("element {offset} of {name}"),
                ProjectionElem::ConstantIndex {
                    offset,
                    from_end: true,
                    ..
                } if offset > 0 => {
                    name = if offset == 1 {
                        format!("the last element of {name}")
                    } else {
                        format!("element {offset} from the end of {name}")
                    };
                }
                ProjectionElem::Subslice {
                    from,
                    to,
                    from_end: false,
                } => name = format!("the slice {from}..{to} of {name}"),
                ProjectionElem::Subslice {
                    from,
                    to,
                    from_end: true,
                } => {
                    name = match (from, to) {
                        (0, 0) => format!("the entire slice of {name}"),
                        (i, 0) => format!("the slice of {name} starting at {i}"),
                        (0, j) => format!("the slice of {name} excluding its last {j} elements"),
                        (i, j) => format!(
                            "the slice of {name} excluding the first {i} and last {j} elements"
                        ),
                    }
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
    // Mutable access to a binding or its direct fields requires mut
    // on the binding. Do not infer that from a write through &mut,
    // a closure environment, an index projection or a compiler temp.
    fn mut_binding(&self, p: Place<'tcx>) -> Option<String> {
        let decl = &self.mir.local_decls[p.local];
        if !decl.is_user_variable()
            || !decl.mutability.is_mut()
            || !p
                .projection
                .iter()
                .all(|e| matches!(e, ProjectionElem::Field(..)))
            || self.shadowed.contains(&p.local)
        {
            return None;
        }
        self.names.get(&p.local).cloned()
    }
    fn kind(&self, k: usize) -> Option<Loan> {
        let (&at, bd) = self.bwf.borrow_set.location_map().get_index(k)?;
        if !self.raw.issued.contains(&(k as u32, loc(at))) {
            return None;
        }
        let kind = match bd.kind() {
            BorrowKind::Shared => LoanKind::Shared,
            BorrowKind::Mut {
                kind: MutBorrowKind::ClosureCapture,
            } => LoanKind::Unique,
            BorrowKind::Mut {
                kind: MutBorrowKind::Default | MutBorrowKind::TwoPhaseBorrow,
            } => LoanKind::Mutable,
            _ => return None,
        };
        let source = self
            .named(bd.borrowed_place())
            .or_else(|| self.temporary_subject(at, bd.borrowed_place()))
            .or_else(|| self.borrow_subject(at, bd.borrowed_place()))?;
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
            reborrow_through:None,
            needs_mut: if kind == LoanKind::Mutable {
                self.mut_binding(bd.borrowed_place())
            } else {
                None
            },
            via: None,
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
        let source = self
            .named(*p)
            .or_else(|| self.temporary_subject(at, *p))
            .or_else(|| self.borrow_subject(at, *p))?;
        Some(Loan {
            reborrow_through:if matches!(p.projection.as_slice(),[ProjectionElem::Deref]) &&
                self.mir.local_decls[p.local].ty.is_ref() && source.id==PlaceId::new(self.tcx,*p){
                self.named(Place::from(p.local))
            }else{None},
            needs_mut: None,
            via: None,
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
        if self.exposed.contains(&l) || self.mir.local_decls[l].mutability.is_mut() {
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
            || self.exposed.contains(&l)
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
                    answer(
                        Fact::WriteThrough {
                            dest,
                            closure: None,
                        },
                        2,
                        0,
                        s.stmt.clone(),
                    );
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
                                            aggregate: None,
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
                                            aggregate: None,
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
                                Some(TwoPhaseActivation::ActivatedAt(active))
                                    if self.consumer(at, *dest) == Some(active) =>
                                {
                                    if let Some((_, Rvalue::Aggregate(_, ops))) =
                                        self.assignment(active)
                                    {
                                        if let Some(i) =
                                            ops.iter().position(|op| op.place() == Some(*dest))
                                        {
                                            answer(
                                                Fact::Reserve {
                                                    loan,
                                                    slice_coercion: false,
                                                    aggregate: Some((format!("{active:?}"), i)),
                                                },
                                                1,
                                                site.slot,
                                                format!(
                                                    "{} activation {active:?} operand {i} {}",
                                                    s.stmt,
                                                    self.raw.mir.steps[&loc(active)].stmt
                                                ),
                                            )
                                        }
                                    }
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
                if let Some(fact) = self.member_store(at, p, *dest, rv) {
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
                            wild: false,
                            dest,
                            part: Some(part),
                        }
                    } else if dest
                        .id
                        .projection
                        .contains(&crate::facts::EndProjection::Deref)
                    {
                        Fact::WriteThrough {
                            dest,
                            closure: None,
                        }
                    } else {
                        Fact::Store {
                            stored: None,
                            iterator: self.iterators.contains(&dest.id.local),
                            origin,
                            dest,
                        }
                    };
                    answer(fact, 2, 0, s.stmt.clone());
                } else if dest.as_local()==Some(p.local) && p.projection.is_empty() {
                    if let Some(mut owner) = self.literal_product(at, *dest) {
                        owner.name = "this temporary".into();
                        answer(Fact::Store {
                            dest:owner, stored:None, iterator:false, origin:self.construction(rv),
                        }, 2, 0, s.stmt.clone());
                    }
                }
            }
            if let Some(Statement {
                kind: StatementKind::StorageDead(l),
                ..
            }) = self.mir[at.block].statements.get(at.statement_index)
            {
                if let Some(place) = self.named(Place::from(*l)).filter(|d| &d.id == p) {
                    answer(Fact::StorageEnd { parameter:false,initialized:self.was_bound(*l,at),place }, 3, 0, s.stmt.clone());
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
                            stored: None,
                            iterator: self.iterators.contains(&dest.id.local),
                            origin: self
                                .store_origin(at)
                                .or_else(|| {
                                    self.string_origin(destination.ty(self.mir, self.tcx).ty)
                                })
                                .or_else(|| self.returned_adt(at)),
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
                        site: ActivationSite::Call,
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

impl Compiler<'_, '_> {
    fn cleanup_origin(&self,p:&Proven)->Option<Location>{
        let (at,to)=match p.domain.witness{
            MarkWitness::Point(c)=>(c.at(),None),
            MarkWitness::Edge(a,b)=>(a,Some(b)),
            _=>return None,
        };
        if !self.mir[at.block].is_cleanup && !to.is_some_and(|b|self.mir[b.block].is_cleanup){return None}
        let entry=match p.fact(){
            Fact::CheckedUse{cleanup:Some(_),..}=>p.route.first().copied().unwrap_or(at),
            Fact::Drop{exit:Some((bb,i)),..}|Fact::End{link:Some(EndLink::Departure{exit:(bb,i)}),..}
            |Fact::CallerBoundary{boundary:Boundary::CleanupRead{exit:(bb,i),..},..}
                =>Location{block:BasicBlock::from_u32(*bb),statement_index:*i as usize},
            _=>at,
        };
        Some(entry)
    }
}
