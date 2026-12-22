//! Proof-first tooltip pipeline. Layout supplies *questions*, never answers.
//! No V1 wording, state, event tag or source row is an input to verification.
use crate::facts::{
    claims::{self, Cut, Domain, MarkRef, MarkWitness, View, Window},
    BodyFacts, CrateFacts, PlaceId,
};
use crate::svg_generator::svg_frontend::timeline_panel::single::SingleBody;
use rustc_middle::{mir::Location, ty::TyCtxt};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

mod census;
mod components;
mod classify;
mod exit_dot;
use exit_dot::{BoundExit, ExitCause, ExitDot};
pub(crate) mod marks;
mod plan;
mod replay;
mod svg;
// Keep the student-facing spelling separate from the stable
// internal "shared" transfer and loan tags.
macro_rules! immutable {
    ($s:literal)=>{immutable!("",$s)};
    ($p:literal,$s:literal)=>{concat!($p,"immutable",$s)};
}
mod templates;
mod verify;

/// V2 text is the default. `RV3_TOOLTIP_V2=0` is the only opt-out, for the
/// tests written for V1 wording.
pub(crate) fn enabled() -> bool {
    std::env::var_os("RV3_TOOLTIP_V2").is_none_or(|v| v != "0")
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Place(PlaceId),
    Call(Location),
    Return,
}
#[derive(Clone, Copy, Debug)]
struct LoanSite {
    // A lookup token, never proof of a rustc BorrowIndex.
    slot: usize,
    issue: Option<Location>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum InvocationKind {
    Closure,
    Fn,
    FnMut,
    FnOnce,
}

#[derive(Debug, Clone)]
enum SourceSlot {
    Place(PlaceId),
    Operand(usize),
}

#[derive(Debug, Clone)]
enum Question {
    CallBoundary,
    ReturnOperand(Option<usize>),
    Temporary(rustc_middle::mir::Local),
    Transfer {
        from: Target,
        to: Target,
        call_marker: bool,
        operand: Option<usize>,
    },
    Change(PlaceId, Option<LoanSite>, Option<SourceSlot>),
    Caller(PlaceId, usize),
    CallerCopy(PlaceId, usize),
    CallerAlias {
        parameter: PlaceId,
        alias: PlaceId,
        slot: usize,
    },
    Inline {
        outer: rustc_hir::def_id::LocalDefId,
        local: rustc_middle::mir::Local,
        loan: LoanSite,
    },
    GuardDrop {
        column: PlaceId,
        guard: PlaceId,
    },
    ReplaceThrough {
        column: PlaceId,
        place: PlaceId,
    },
    Destruction {
        place: PlaceId,
        temporary: bool,
        exit: Option<Location>,
    },
    Entry(PlaceId),
    Join(PlaceId),
    Meet(PlaceId, Vec<(Location, Location)>),
    ExitJoin(PlaceId, Location),
    Emptied(PlaceId),
    Access(PlaceId),
    // A physical stroke under a column shared between declarations.
    // The checker must resolve storage identity before stating a fact.
    Column(Vec<PlaceId>),
    MergedAccess(PlaceId, Vec<(Location, Location)>),
}

/// One selected occurrence on a physical SVG mark. The associated cuts
/// include other occurrences folded into that same mark.
enum Candidate {
    Loan(LoanSite),
    Caller(usize, PlaceId),
    Read(SourceSlot),
    Pattern(PlaceId),
}
// The transport ledger may ask about a read, component, or
// call. It cannot supply the answer (origin, path, final recipient).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
enum ArmLabel {
    Else,
    Wildcard,
    Pass(Box<Cue>),
    ShortCircuit(Box<[Cue; 2]>),
    Inner {
        expression: u32,
        yes: bool,
        tests: Box<[Cue; 2]>,
    },
}

struct Demand {
    staged: bool,
    alternative: bool,
    boxed: Option<PlaceId>,
    carried: Option<PlaceId>,
    selection: Option<Vec<Location>>,
    index: usize,
    row: usize,
    read: Location,
    at: Location,
    operand: Option<usize>,
    argument: Option<usize>,
    source_side: bool,
    receipt: bool,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
enum ItemOrigin {
    Projection {
        part: Named,
        #[serde(serialize_with = "location")]
        producer: Location,
        #[serde(serialize_with = "location")]
        normal: Location,
    },
    Binding {
        place: Named,
        mode: Pass,
    },
    Borrow {
        producer: Option<String>,
        source: Named,
        kind: LoanKind,
        #[serde(serialize_with = "location")]
        issue: Location,
    },
    Call {
        callee: String,
        slot: PlaceId,
        #[serde(serialize_with = "location")]
        producer: Location,
        #[serde(serialize_with = "location")]
        normal: Location,
    },
    Constant,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
enum Parcel {
    InterruptedVector { list: VectorList, index: usize, diverges: String },
    Pending {
        store: String,
    },
    Assertion {
        mac: &'static str,
        operand: usize,
        failure: bool,
        comparison: String,
    },
    Writer {
        activation: String,
        issue: String,
    },
    Calculation {
        operation: &'static str,
        input_slot: usize,
        result: PlaceId,
    },
    YieldCopy,
    YieldLoan {
        kind: LoanKind,
        index: Option<usize>,
        region: u32,
    },
    Invocation {
        argument: usize,
        reservation: Option<String>,
        deref: Option<String>,
    },
    ReturnBorrow {
        producer: Option<String>,
        #[serde(serialize_with = "locations")]
        via: Vec<Location>,
    },
    TemporaryLoan {
        producer: String,
    },
    Cast {
        target: String,
        boxed: bool,
    },
    Lifetime {
        target: String,
    },
    Constant {
        item: String,
    },
    Static {
        item: String,
        address: PlaceId,
        slice: bool,
    },
    Formatting {
        proof: FormatUse,
    },
    Success {
        arrow: usize,
        local: PlaceId,
        arrival: Option<String>,
    },
    Vector {
        list: VectorList,
        index: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        reborrow_input: Option<PlaceId>,
        outer: Vec<Component>,
        unique: Option<String>,
        pack: Option<String>,
        #[serde(serialize_with = "location")]
        normal: Location,
    },
    Carried {
        from: PlaceId,
        by: Option<Named>,
        producer: Option<String>,
    },
    Contents {
        issue: Loan,
        #[serde(serialize_with = "locations")]
        via: Vec<Location>,
    },
}
#[derive(Debug, PartialEq, Eq, Serialize)]
enum Recipient {
    Binding { root: PlaceId, dest: Named },
    Argument { callee: String, slot: usize },
}
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Delivery {
    or_pattern: Option<String>,
    reborrow: Option<String>,
    binding_read: Option<String>,
    same_arm: bool,
    selector: Option<usize>,
    parcel: Option<Parcel>,
    extracted: bool,
    #[serde(serialize_with = "locations")]
    selection: Vec<Location>,
    origin: ItemOrigin,
    destination: Recipient,
    components: Vec<Component>,
    source_side: bool,
    receipt: bool,
    mode: Pass,
    input: Option<PlaceId>,
    operand: Option<usize>,
    #[serde(serialize_with = "location")]
    read: Location,
    #[serde(serialize_with = "locations")]
    definitions: Vec<Location>,
}
struct Proposal {
    exit: Option<Location>,
    unused: Vec<PlaceId>,
    domain: Domain,
    kind: Candidate,
    token: String,
    row: usize,
}
struct Portion {
    arrow: u32,
    call: Location,
    read: Location,
    selected: PlaceId,
    borrow: Option<&'static str>,
    target: Target,
    node: Option<usize>,
    row: usize,
}
struct ResultUse {
    consumer: Option<Location>,
    store: Option<Location>,
    selected: PlaceId,
    borrow: Option<&'static str>,
}
struct SuccessGoal {
    arrow: usize,
    source: PlaceId,
    read: Location,
    call: Option<Location>,
    arrival: Option<(usize, Location)>,
    copy: bool,
    row: usize,
}
struct Unplaced {
    references: Vec<crate::facts::liveness::ReferenceLimit>,
    successes: Vec<SuccessGoal>,
    detached: Option<Vec<rustc_hir::def_id::LocalDefId>>,
    retained: BTreeSet<(Location, PlaceId)>,
    portions: Vec<Portion>,
    uses: BTreeMap<Location, Vec<ResultUse>>,
    transports: bool,
    events: Vec<Proposal>,
    base: Domain,
    entry: usize,
    params: BTreeSet<PlaceId>,
    calls: BTreeSet<Location>,
    drops: Vec<(
        PlaceId,
        Location,
        Option<Location>,
        bool,
        usize,
        Option<Location>,
    )>,
}
impl Unplaced {
    fn empty(&self) -> bool {
        self.references.is_empty() && self.successes.is_empty()
            && self.portions.is_empty()
            && self.uses.is_empty()
            && !self.transports
            && self.events.is_empty()
            && self.params.is_empty()
            && self.calls.is_empty()
            && self.drops.is_empty()
    }
}
struct Single {
    request: Request,
    token: String,
}

#[derive(Clone)]
struct Request {
    node: usize,
    domain: Domain,
    question: Question,
    folded: Vec<Cut>,
    anchors: Vec<Cut>,
    // Additional ends of this same issue retained on a single dot.
    ends: Vec<(Location, Location)>,
    arm_edge: Option<(Location, Location)>,
    // A candidate inferred from a coalesced terminal is weaker
    // than an explicit arm. It cannot suppress a common prefix.
    terminal_edge: Option<(Location, Location)>,
    // A unique terminal on this dot can feed a common cleanup tail.
    departure: Option<Location>,
    after_join: Option<JoinInput>,
}

#[derive(Clone, Copy, Debug)]
enum JoinInput {
    Point(Location),
    // The model has the arm switch but no sample for its merge.
    Split(Location),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct SpanProof {
    samples: usize,
    filtered: bool,
    cyclic: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Cleanup {
    entry: (u32, u32),
    runtime_call: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct VariantDrop {
    field: PlaceId,
    variant: String,
    split: u32,
    test: u32,
    drop: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum PartAction { Drop, DropIfSet, Skip }
#[derive(Debug, PartialEq, Eq, Serialize)]
struct RetainedPart{
    name:String,
    place:PlaceId,
    block:u32,
    guard:Option<u32>,
    action:PartAction,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum TagDispatch {
    Selected {
        switch: u32, drop: u32, root: Named, part: Named, selected: String, known: Option<String>,
    },
    All { switch: u32, arms: Vec<VariantFate> },
}
#[derive(Debug, PartialEq, Eq, Serialize)]
struct VariantFate {
    variant: String,
    target: u32,
    drop: Option<(PlaceId, String)>,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
enum Lowering {
    Whole,
    Parts,
    Flag,
    Discriminant,
    ConditionalParts,
    Allocation,
    ConditionalAllocation,
    Member { owner: Named },
}
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "decision")]
enum DropDecision {
    Inside {
        frame: String,
        visit: Option<(u32, (u32, u32))>,
        /// A creation site is not a visit to the body. The result
        /// column is only the subject of a conditional statement.
        future: Option<(u32, (u32, u32), PlaceId, usize)>,
        operation: Box<DropDecision>,
    },
    Runtime {
        how: Lowering,
        retained: PlaceId,
        entry: u32,
        tests: Vec<u32>,
        cleanup: Option<Cleanup>,
    },
    Alongside {
        other: Named,
        call: Option<String>,
        assertion: Option<&'static str>,
        index: usize,
        operation: String,
    },
    Direct,
    Guard {
        guard: GuardProof,
    },
    Unwind {
        cleanup: Cleanup,
        staged:Option<Named>,
    },
    Replacement {
        replacement: String,
    },
    BoxDestructor,
    Pointee {
        box_pointer: u32,
    },
    Partial {
        parts: OpenProduct,
    },
    ConditionalFields {
        field_flag: PlaceId,
    },
    Fields {
        retained: PlaceId,
    },
    Variant {
        variant: VariantDrop,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct OpenProduct {
    moved: bool,
    skipped: Named,
    retained: Named,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct GuardEnd {
    guard: GuardProof,
    local: PlaceId,
    block: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct GuardProof {
    input: Named,
    issue: String,
    deref: Option<String>,
    borrow: String,
    call: String,
    exclusive: bool,
}

#[derive(Debug, Clone, Serialize)]
struct MacroSite {
    mac:String,
    expansion:String,
    #[serde(serialize_with="location")]
    effect:Location,
}
#[derive(Debug, Clone, Serialize)]
struct CaptureProof {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    through: Vec<(u32, usize, String, Option<String>, PlaceId)>,
    outer: u32,
    column: PlaceId,
    #[serde(skip_serializing_if = "Option::is_none")]
    environment: Option<PlaceId>,
    field: usize,
    aggregate: String,
    via_ref: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    other_sites: Vec<(String, Option<String>)>,
    source: Named,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
enum Choice {
    AwaitReady,
    Variant(String),
    Continue,
    Residual,
    Next(String),
    Tuple {
        variant: String,
        input: Named,
        borrow: String,
        pack: String,
        field: usize,
        arity: usize,
        first: Option<(String, String, String)>,
    },
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct SliceLength {
    line: usize,
    count: usize,
    minimum: bool,
}

// Two distinct pattern tests share a row. The read is an exact MIR
// discriminant. A fresh reference can add one preceding definition.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct TestedInput {
    #[serde(flatten)]
    subject: PatternSubject,
    /// True only where the resolved outer pattern constructor is
    /// different from the variant on the selected edge.
    mismatch: bool,
    #[serde(serialize_with = "location")]
    split: Location,
    #[serde(serialize_with = "location")]
    other: Location,
    #[serde(serialize_with = "locations")]
    reads: Vec<Location>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum PatternSubject {
    Place { place: Named },
    Result {
        written: String,
        expression: u32,
        #[serde(serialize_with = "location")]
        call: Location,
    },
    Unnamed { discriminant: PlaceId },
}

impl TestedInput {
    fn place(&self) -> Option<&Named> {
        match &self.subject {
            PatternSubject::Place { place } => Some(place),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
enum Cue {
    GuardCommit {
        branch: u32,
        arm: usize,
        #[serde(serialize_with="location")]
        view: Location,
        #[serde(serialize_with="location")]
        at: Location,
    },
    Evaluated {
        expression: u32,
        line: Option<usize>,
        chain: Box<Cue>,
    },
    Question {
        expression: u32,
        #[serde(serialize_with="location")]
        call: Location,
        written: String,
        line: Option<usize>,
        success: bool,
        prior: Option<Box<Cue>>,
    },
    ExitBranch {
        branch: u32,
        written: String,
        condition: Box<Cue>,
        chain: Option<Box<Cue>>,
    },
    CallTest {
        expression: u32,
        #[serde(serialize_with="location")]
        call: Location,
        written: String,
        value: bool,
    },
    SourceArm {
        label:String,
        branch:u32,
        arm:usize,
        inside:bool,
        #[serde(serialize_with="location")]
        anchor:Location,
    },
    LoopPass {
        branch:u32,
        #[serde(serialize_with="location")]
        header:Location,
        condition:Box<Cue>,
    },
    ForPass {
        #[serde(serialize_with="location")]
        test:Location,
        #[serde(serialize_with="location")]
        arrival:Location,
        item:bool,
        condition:Option<Box<Cue>>,
    },
    // Ordered, short-circuit alternatives within one pass.
    PassExits {
        #[serde(serialize_with = "location")]
        test: Location,
        #[serde(serialize_with = "location")]
        arrival: Location,
        arms: Vec<(String, String, Cue)>,
    },
    // A binding introduced by the first pattern. The other two
    // selected legs are alternatives leading to the same end.
    FailedChain {
        condition: u32,
        selections: [(String, String); 3],
    },
    LoopExit {
        repeat: String,
        operation: String,
    },
    AfterJoin {
        target: String,
        join: String,
        incoming: Vec<String>,
    },
    Frontier {
        target: String,
        edges: Vec<(String, String)>,
        label: Option<ArmLabel>,
    },
    Route {
        choices: Vec<(String, String)>,
    },
    LiteralTest {
        definition: String,
        value: bool,
    },
    All(Vec<(String, String, Cue)>),
    WrittenArm {
        label:String,
        #[serde(serialize_with="location")]
        operation:Location,
        path:Box<Cue>,
    },
    Wildcard {
        operation: String,
    },
    AssertFailure {
        mac: String,
    },
    AssertSuccess {
        mac: &'static str,
        failure: String,
    },
    Enum {
        source: PlaceId,
        def: String,
        value: String,
        #[serde(skip)]
        selected: rustc_hir::def_id::DefId,
        #[serde(skip_serializing_if = "Option::is_none")]
        subjects: Option<Box<(Named, Named)>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        tested: Option<Box<TestedInput>>,
        choice: Choice,
    },
    Boolean {
        tested: Named,
        value: bool,
    },
    Comparison {
        written:Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        slice: Option<SliceLength>,
        definition: String,
        value: bool,
        condition: Option<(Named, &'static str, String)>,
    },
    Pattern {
        tested: Option<Named>,
        local: u32,
        number: String,
        otherwise: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
enum Component {
    Field {
        index: usize,
        field: String,
        adt: String,
    },
    Tuple(usize),
    Array {
        index: usize,
        length: usize,
    },
    Variant {
        variant: usize,
        index: usize,
        field: String,
        variant_name: String,
        option_string:bool,
        arity: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Named {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    components: Vec<Component>,
    id: PlaceId,
    name: String,
    ty: Category,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum Category {
    SharedRef,
    MutRef,
    Value,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum InitialContents {
    Literal,
    Produced { callee: String },
    Array { count: u64 },
    Struct { name: String, fields: usize },
    Value { label: String },
    Reference { slice: bool },
}

fn component_label(field:impl std::fmt::Display, owner:&str)->String{
    let label=field.to_string();
    let Ok(index)=label.parse::<usize>() else{return format!("field {label} of {owner}")};
    match index {
        0=>format!("the first field of {owner}"),
        1=>format!("the second field of {owner}"),
        2=>format!("the third field of {owner}"),
        _=>format!("field number {} in {owner}",index+1),
    }
}
fn variant_label(field:&str,variant:&str,owner:&str)->String {
    if field.parse::<usize>().is_ok() {
        component_label(field,&format!("{variant}(…) in {owner}"))
    } else {format!("{field} in the {variant} variant of {owner}")}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum LoanKind {
    Unique,
    Shared,
    Mutable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
enum Destination {
    Unspecified,
    Place(Named),
    Call {
        callee: String,
        argument: usize,
        at: String,
        explicit_drop: bool,
        for_loop: bool,
    },
    Invocation {
        at: String,
        kind: InvocationKind,
    },
    CapturedArgument {
        static_bound: Option<u32>,
        at: String,
        callee: String,
        argument: usize,
        field: usize,
    },
    Capture {
        closure: Named,
        field: usize,
    },
    Return,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Intermediate {
    #[serde(serialize_with = "location")]
    issue: Location,
    #[serde(serialize_with = "location")]
    borrowed: Location,
    base: Named,
    region: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Loan {
    #[serde(skip_serializing_if = "Option::is_none")]
    reborrow_through: Option<Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    needs_mut: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    via: Option<Box<Intermediate>>,
    index: Option<usize>,
    region: u32,
    source: Named,
    // The original receiver, never presumed to be the current holder.
    receiver: Option<Named>,
    kind: LoanKind,
    issue: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct TryDuration {
    carrier:Option<(Named,usize)>,
    reborrow: Loan,
    slot: usize,
    #[serde(serialize_with = "location")]
    split: Location,
    #[serde(serialize_with = "location")]
    success: Location,
    #[serde(serialize_with = "location")]
    residual: Location,
    #[serde(serialize_with = "location")]
    continued: Location,
    #[serde(serialize_with = "location")]
    end: Location,
    #[serde(serialize_with = "location")]
    after: Location,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum Boundary {
    CleanupRead { exit:(u32,u32), before:bool, during:bool },
    UnusedReturn {
        exit: (u32, u32),
    },
    Unwind {
        cleanup: String,
        issue: String,
    },
    Demand {
        before: bool,
        during: bool,
        branch: bool,
    },
    Slot {
        before: bool,
        during: bool,
        unwind: bool,
    },
    Reassigned {
        before: bool,
        during: bool,
        store: String,
    },
    Carried {
        via: Named,
        #[serde(serialize_with = "locations")]
        trail: Vec<Location>,
        region: Option<u32>,
    },
    Direct,
    ThroughTry(Box<TryDuration>),
    Leg,
    Both,
    Unused,
    Reborrow {
        issue: String,
        region: u32,
    },
    BorrowSlot {
        issue: String,
        region: u32,
    },
    Staged {
        read: String,
        callee: String,
        argument: usize,
    },
    Alias {
        read: String,
        alias: Named,
    },
}
#[derive(Debug, PartialEq, Eq, Serialize)]
struct SplitLoan {
    join: String,
    present: String,
    absent: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum ProjectionCall {
    Index,
    Deref,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Selection {
    input: Named,
    operation: ProjectionCall,
    #[serde(serialize_with = "location")]
    issue: Location,
    #[serde(serialize_with = "location")]
    call: Location,
    #[serde(serialize_with = "location")]
    normal: Location,
    #[serde(serialize_with = "location")]
    store: Location,
    selected: PlaceId,
    reborrow: bool,
    final_input: PlaceId,
    // Unique intermediate reborrows between the overloaded
    // operation and the final store.
    #[serde(serialize_with = "locations")]
    through: Vec<Location>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct IndexPurpose {
    selection: Selection,
    recipient: Named,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum RelayMode {
    Tested {
        literal: String,
        selected: PlaceId,
        consumer: String,
    },
    Compared {
        mac: &'static str,
        side: usize,
        failure: bool,
        selected: PlaceId,
        consumer: String,
    },
    Invoked {
        kind: LoanKind,
        selected: PlaceId,
        consumer: String,
    },
    Packed {
        parts: Vec<Component>,
        how: Pass,
    },
    Lent {
        kind: LoanKind,
        deref: bool,
    },
    ForLoop(Pass),
    QuestionMark(Pass),
    Reborrow {
        source: Named,
        kind: LoanKind,
        target: Option<String>,
    },
    Method {
        source: Named,
        how: Pass,
    },
    Direct(Pass),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
enum Pass {
    ByValue,
    Move,
    Copy,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum Part {
    Field(String),
    Element(u64),
    Deref,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum Extraction {
    Borrow,
    Move,
    Copy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct ReceiverUse {
    method: String,
    receiver: PlaceId,
    constant: Option<u8>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct ProducedArgument {
    #[serde(serialize_with = "location")]
    call: Location,
    #[serde(serialize_with = "location")]
    normal: Location,
    temporary: PlaceId,
    argument: usize,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum ResultPath {
    EarlyReturn {
        #[serde(serialize_with="location")]
        branch: Location,
        residual: PlaceId,
        input: PlaceId,
        family: &'static str,
        moves_parse_error: bool,
    },
    Portion {
        arrow: u32,
        source: Named,
        operand: Option<usize>,
        mode: Extraction,
        #[serde(serialize_with = "location")]
        call: Location,
        #[serde(serialize_with = "location")]
        normal: Location,
    },
    Prepared {
        slot: PlaceId,
        #[serde(serialize_with = "location")]
        store: Location,
    },
    Scratch,
    /// The deref method is selected by its trait, not by its spelling.
    /// The source, when present, is the referent of its actual argument.
    Deref {
        receiver: Option<Named>,
        produced: Option<DerefInput>,
        borrow: Option<String>,
        target: Option<String>,
    },
    FormattedReturn,
    VectorReturn,
    IntegerCast {
        source: PlaceId,
        ty: String,
    },
    Temporary,
    ForFormatting {
        loan: Loan,
        formatting: FormatUse,
    },
    WithInputs {
        producer: String,
        how: Pass,
        first: ProducedArgument,
        second: Option<ProducedArgument>,
    },
    Staged {
        field: Option<Component>,
        source: PlaceId,
        operand: usize,
        copy: bool,
        assignment: Option<Reassignment>,
    },
    Projection {
        source: PlaceId,
        path: Vec<Part>,
        mode: Extraction,
    },
    Whole,
    Reborrow,
    Selection(Selection),
    Payload {
        source: PlaceId,
        field: String,
        inner: Vec<String>,
        variant: String,
        arity: usize,
        copy: bool,
        #[serde(serialize_with = "location")]
        split: Location,
        #[serde(serialize_with = "location")]
        leg: Location,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct PreparedArgument {
    callee: String,
    argument: usize,
    #[serde(serialize_with = "locations")]
    route: Vec<Location>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum EndLink {
    StorageKilled { base:Named, conditional:bool, states:usize },
    Analysis {
        unreachable: bool,
        checked: usize,
    },
    Demand {
        before: bool,
        during: bool,
        region_before: bool,
        region_after: bool,
    },
    Departure {
        exit: (u32, u32),
    },
    Unused {
        holder: Named,
        store: String,
        captured: bool,
    },
    Tracked {
        replacement: Option<Named>,
        conditional: bool,
        states: usize,
        #[serde(skip_serializing_if = "Option::is_none")]
        through_line: Option<usize>,
    },
    Unwind {
        cleanup: String,
    },
    Repointed {
        base: Named,
    },
    Retired {
        base: Named,
    },
    Signature {
        input: Loan,
        result: Named,
        call: String,
        callee: String,
    },
    Shared {
        input: Loan,
        holder: Named,
        #[serde(serialize_with = "locations")]
        copies: Vec<Location>,
        #[serde(serialize_with = "location")]
        issue: Location,
        prepared: Option<PreparedArgument>,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct SecondaryEnd {
    prepared: Option<PreparedArgument>,
    site: ReborrowSite,
    slot: usize,
    region: u32,
    via: PlaceId,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct ReborrowSite {
    #[serde(serialize_with = "location")]
    at: Location,
    index: Option<usize>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum MacroUse {
    Formatting,
    Comparison,
    Failure,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct MutableInput {
    #[serde(serialize_with = "location")]
    reserve:Location,
    #[serde(serialize_with = "location")]
    activation:Location,
    #[serde(serialize_with = "location")]
    after:Location,
    passed:PlaceId,
    loan:usize,
    callee:String,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
enum BorrowUse {
    MacroTuple {
        mac: String,
        #[serde(serialize_with="location")]
        pack: Location,
        field: usize,
    },
    Returned {steps:Vec<ReborrowSite>,holder:Named,kind:LoanKind},
    Guard { slot: PlaceId, binding:String },
    AfterDivergence {
        #[serde(serialize_with = "location")]
        split: Location,
        #[serde(serialize_with = "location")]
        diverges: Location,
        #[serde(serialize_with = "locations")]
        definitions: Vec<Location>,
    },
    Environment {
        owner: u32,
        #[serde(serialize_with = "location")]
        aggregate: Location,
        field: usize,
        kind: String,
        closure: Option<Named>,
        passed: Option<Passed>,
    },
    Assertion {
        mac: &'static str,
        operand: usize,
        #[serde(serialize_with = "location")]
        packed: Location,
        #[serde(serialize_with = "location")]
        unpacked: Location,
        #[serde(serialize_with = "location")]
        read: Location,
        #[serde(serialize_with = "location")]
        comparison: Location,
        passed: PlaceId,
        reborrow: bool,
    },
    Index(IndexPurpose),
    Argument {
        second: Option<ReborrowSite>,
        via: PlaceId,
        passed: PlaceId,
        kind: LoanKind,
        region: u32,
    },
    Loop {
        passed: PlaceId,
        #[serde(serialize_with = "location")]
        into: Location,
    },
    Return {
        second: Option<ReborrowSite>,
        via: PlaceId,
        kind: LoanKind,
        region: u32,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct VectorList {
    arity: usize,
    #[serde(serialize_with = "location")]
    build: Location,
    #[serde(serialize_with = "location")]
    pass: Location,
    array: PlaceId,
    boxed: PlaceId,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum Construction {
    Tuple,
    Array,
    Struct(String),
    Variant { index: usize, name: String },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum Reassignment {
    Replaced {
        #[serde(serialize_with = "location")]
        drop: Location,
        block: u32,
    },
    Restored {
        #[serde(serialize_with = "location")]
        moved: Location,
    },
}

/// The part of a yielded value selected by a for pattern. A plain
/// pair binding and a copy through its reference are distinct reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ItemPart {
    Pair(usize, bool),
    Nested(usize, usize),
    Pointee { mutable: bool },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum Supply {
    Selection(Box<Selection>),
    Shared {
        through: Named,
    },
    Payload {
        selected: PlaceId,
        #[serde(flatten)]
        part: Option<ItemPart>,
        variant: String,
        callee: String,
        question: bool,
        iterator: bool,
        #[serde(serialize_with = "location")]
        call: Location,
        #[serde(serialize_with = "location")]
        split: Location,
        #[serde(serialize_with = "location")]
        leg: Location,
    },
    Binding(Named),
    Produced {
        #[serde(serialize_with = "location")]
        at: Location,
        #[serde(serialize_with = "location")]
        normal: Location,
        callee: String,
    },
}
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Stored {
    input: PlaceId,
    source: Supply,
    mode: Pass,
    operand: Option<usize>,
    #[serde(serialize_with = "location")]
    read: Location,
    #[serde(serialize_with = "locations")]
    definitions: Vec<Location>,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
struct EmptyInput {
    #[serde(serialize_with="location")]
    build: Location,
    argument: usize,
    slot: PlaceId,
    variant: Option<(String,usize,String)>,
    closure: Option<u32>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct MacroField {
    mac: String,
    #[serde(serialize_with="location")]
    produce: Location,
    slot: PlaceId,
    index: usize,
    name: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum StoreOrigin {
    Element {
        operand: usize,
        #[serde(serialize_with = "location")]
        read: Location,
        aggregate: PlaceId,
        vector: bool,
        string: bool,
        literal: bool,
    },
    Member {
        operand: usize,
        string: bool,
        copy_type: bool,
        copied_from: Option<Named>,
        constant: bool,
    },
    Aggregate {
        record_copy: Option<bool>,
        expanded: Option<MacroField>,
        form: Construction,
        arity: usize,
        constants: bool,
    },
    ReturnedAdt {
        type_name: String,
        copy: bool,
        no_lifetimes: bool,
        no_deref_mut: bool,
        #[serde(serialize_with = "location")]
        normal: Location,
    },
    Update {
        binding: String,
    },
    StaticStr,
    ConstantStr,
    Scalar,
    NamedConstant {
        item: String,
    },
    StaticRead {
        item: String,
        source: PlaceId,
        #[serde(serialize_with = "location")]
        address: Location,
    },
    Closure,
    OwnedString,
    StringAgain {
        needs_mut: Option<String>,
        assignment: Reassignment,
    },
    Formatted {
        #[serde(serialize_with = "location")]
        normal: Location,
    },
    Vector {
        list: Option<VectorList>,
        #[serde(serialize_with = "location")]
        normal: Location,
    },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum CallEnd {
    Named(String),
    InMacro(String),
    Anonymous,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct PatternField {
    copied: bool,
    arrival: Option<Category>,
    last_input: bool,
    index: bool,
    arg: usize,
    source: PlaceId,
    field: String,
    indirect: bool,
    borrowed: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct FormatUse {
    mac: String,
    #[serde(serialize_with = "location")]
    packed: Location,
    field: usize,
    #[serde(serialize_with = "location")]
    reborrow: Location,
    #[serde(serialize_with = "location")]
    builder: Location,
    passed: PlaceId,
}

fn locations<S: serde::Serializer>(at: &[Location], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(at.iter().map(|x| format!("{x:?}")))
}

fn location<S: serde::Serializer>(at: &Location, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{at:?}"))
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Passed {
    at: String,
    argument: usize,
    callee: String,
}
#[derive(Debug, PartialEq, Eq, Serialize)]
enum ActivationSite {
    // An activation of the saved receiver, not continued access
    // through a variable whose contents have since changed.
    Saved,
    SavedArgument(Passed),
    Call,
    Direct,
    Aggregate,
    Slice,
    SliceInput(Passed),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum StaticAction {
    Write { moved: Option<Named>, replaced: Option<(String, u32)>, another: bool },
    Copy,
    Lend { callee:String, argument:usize, mutable:bool },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind")]
enum Fact {
    Caption{label:verify::captions::Label},
    // A type property is invariant even at an incoming bevel with
    // no single program point. It asserts no initialized value.
    ReferenceType{place:Named},
    Shadow{dest:Named,prior:Named,retained:bool,different:bool},
    CopyBehavior{subject:Named,ty:String,copy:bool,origin:String},
    Constructed {
        passed: Passed,
        slot: PlaceId,
        adt: String,
        tag: usize,
        variant: String,
        fields: usize,
        tuple: bool,
    },
    TestRead { source: Named },
    RegionEnd { certificate: Box<verify::lifetimes::Horizon> },
    GuardView {
        source: PlaceId,
        slot: PlaceId,
        binding: Named,
        copy: bool,
    },
    Consumed {
        source: Named,
        recipient: Option<Named>,
        resource: bool,
        mutable: bool,
        replaced: bool,
        macro_name: Option<String>,
        expansion_input: Option<Box<Delivery>>,
    },
    CheckedUse {
        place: Named,
        cleanup:Option<(String,String,u32)>,
        blocks: Vec<u32>,
        moves: Vec<String>,
    },
    NoPayload {
        place: Named,
        subject: PlaceId,
        boxed: bool,
        known: Option<String>,
        checked: bool,
        variant: Option<String>,
        blocks: Vec<u32>,
        moves: Vec<String>,
    },
    Duration {
        loan: Loan,
        holder: Named,
        states: usize,
    },
    Handoff {
        delivery: Box<Delivery>,
    },
    BreakInputs {
        alternatives: Box<verify::break_inputs::Sources>,
        deliveries: Vec<Delivery>,
    },
    Output {
        source: Named,
        dest: Named,
        mode: Pass,
        operation: Option<&'static str>,
        slot: Option<usize>,
        #[serde(serialize_with = "locations")]
        steps: Vec<Location>,
    },
    StaticInit {
        dest: Named,
        hash: u64,
        mutable: bool,
        value: InitialContents,
    },
    StaticAccess {
        item:u32,
        name:String,
        place:PlaceId,
        action:StaticAction,
    },
    StaticCopy {
        initialized: Option<u32>,
        dest: Named,
        item: String,
        source: PlaceId,
        #[serde(serialize_with = "location")]
        address: Location,
    },
    MacroInput {
        mac: String,
        purpose: MacroUse,
        loan: Loan,
        producer: Option<String>,
        #[serde(serialize_with = "locations")]
        source_call: Vec<Location>,
        arg: usize,
        passed: PlaceId,
    },
    Move {
        source: Named,
        to: Destination,
        operand: usize,
    },
    Copy {
        source: Named,
        to: Destination,
        operand: usize,
    },
    Parameter {
        wild: bool,
        dest: Named,
        part: Option<PatternField>,
    },
    Yielded {
        source: Named,
        kind_of_input: LoanKind,
        dest: Named,
        adapter: Option<String>,
        iterator: PlaceId,
        item: PlaceId,
        #[serde(serialize_with = "locations")]
        setup: Vec<Location>,
    },
    Relay {
        mode: RelayMode,
        callee: String,
        receiver: String,
        argument: usize,
        passed: PlaceId,
    },
    Constant {
        dest: Named,
        operand: usize,
    },
    Result {
        callee: String,
        dest: Named,
        via: ResultPath,
    },
    Borrow {
        loan: Loan,
        to: Option<Destination>,
        formatting: Option<FormatUse>,
        usage: Option<BorrowUse>,
    },
    Reserve {
        loan: Loan,
        slice_coercion: bool,
        aggregate: Option<(String, usize)>,
    },
    Activate {
        site: ActivationSite,
        method: Option<ReceiverUse>,
        loan: Loan,
    },
    End {
        loan: Loan,
        secondary: Option<SecondaryEnd>,
        operand: Option<EndOperand>,
        returning: Option<CallEnd>,
        link: Option<EndLink>,
        possible: Option<SplitLoan>,
        purpose: Option<IndexPurpose>,
        guard_end: Option<GuardEnd>,
    },
    CallerBoundary {
        holder: Named,
        slot: usize,
        boundary: Boundary,
    },
    DirectLimit {
        holder: Named,
        limit: ReferenceLimitKind,
        exposed: bool,
    },
    LastUse {
        holder: Named,
        definition: String,
    },
    Store {
        dest: Named,
        iterator: bool,
        origin: Option<StoreOrigin>,
        #[serde(skip_serializing_if = "Option::is_none")]
        stored: Option<Box<Stored>>,
    },
    IndirectWrite {
        slot: PlaceId,
        anchor: Named,
        via: WriteRoute,
        #[serde(skip_serializing_if = "Option::is_none")]
        replaced: Option<Box<ReplacedValue>>,
    },
    ReferentWrite {
        dest: Named,
        holder: Named,
        target: Named,
        source: Option<Named>,
        #[serde(serialize_with = "location")]
        issue: Location,
    },
    WriteThrough {
        closure: Option<(usize, String)>,
        dest: Named,
    },
    Drop {
        place: Named,
        #[serde(flatten)]
        decision: DropDecision,
        /// Some iff this is the binding's scope end, and then true
        /// only for a concrete type requiring drop.
        scope_resource: Option<bool>,
        flag: bool,
        block: u32,
        temporary: bool,
        exit: Option<(u32, u32)>,
        #[serde(skip_serializing_if = "Option::is_none")]
        leg: Option<(u32, u32)>,
    },
    StorageEnd {
        #[serde(skip_serializing_if="std::ops::Not::not")]
        parameter:bool,
        initialized: Option<bool>,
        place: Named,
    },
    Access {
        iterator: bool,
        place: Named,
        access: Access,
        span: SpanProof,
        readable_fields: Vec<Named>,
        copy:bool,
        owned_type:Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        gap:Option<FreeOwner>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cleanup_holder:Option<Named>,
        holder:Option<Named>,
    },
    PartTaken {
        place: Named,
        part: Named,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        temporary: bool,
        /// One source pattern gives both destinations their values.
        /// Its byte range and the two MIR instructions (block, first, last).
        #[serde(skip_serializing_if = "Option::is_none")]
        some_pair: Option<[u32; 5]>,
    },
    FieldsMoved {
        place: Named,
        paths: Vec<PlaceId>,
    },
    Join {
        moved: Option<Named>,
        place: Named,
        incoming: Vec<(String, bool)>,
    },
    HeldThrough {
        loan: Loan,
        second: Option<Loan>,
        holder: Named,
        last: String,
        argument: usize,
    },
    Signature {
        #[serde(serialize_with="location")]
        call:Location,
        callee: String,
        argument: usize,
        dest: Named,
        actual: PlaceId,
        input: Option<Named>,
        second: Option<(PlaceId, Named)>,
        receiver: bool,
    },
}
#[derive(Debug, PartialEq, Eq, Serialize)]
enum ReferenceLimitKind { TestedLocal, Unread, UnreadResult, Mention, Branch, Pattern, Current, Updated }

#[derive(Debug, PartialEq, Eq, Serialize)]
struct ReplacedValue {
    #[serde(serialize_with = "location")]
    drop: Location,
    block: u32,
    lhs: String,
    value: WrittenValue,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum WrittenValue {
    Moved(Named),
    Returned(String),
    Constructed(String),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum WriteRoute {
    Assignment,
    Indexed(Option<Named>),
    ReplacedElement {
        #[serde(serialize_with = "location")]
        drop: Location,
        block: u32,
    },
    RawPointer,
    Pointer(Named),
    Guard(GuardProof),
    Item(Named),
    Calls {holder:Named,first:String,second:String},
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Callback {
    body: u32,
    first: usize,
    last: usize,
    #[serde(serialize_with="location")]
    activation: Location,
    /// The call can keep the closure and run it later.
    kept: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct ReferenceGap {
    row: usize,
    #[serde(serialize_with = "locations")]
    sites: Vec<Location>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct ReferenceWindow {
    #[serde(serialize_with = "location")]
    issue: Location,
    loan: usize,
    until_call: bool,
    samples: Vec<ReferenceGap>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
enum Access {
    StaticReadDenied,
    ConditionalTemporary,
    TemporaryPartial {
        moves: Vec<((usize, usize), PlaceId)>,
    },
    BeforeBinding{binding:String,first:usize,last:usize},
    LoopBack{head:usize},
    ArmValue{arm:String},
    CheckedMove{line:usize,only_dead:bool},
    CheckedField{field:Named,readable:Named,line:usize,merge:usize},
    CheckedWithPart{whole:Named,line:usize,child:Named,taken:usize},
    Pending{
        method:String,line:usize,loan:usize,
        #[serde(skip_serializing_if="Option::is_none")]
        callback:Option<Callback>,
    },
    Crossing{target:Named,mutable:bool,line:usize,loan:usize,through:bool,reserved:bool,carried:bool,imaginary:bool,conditional:bool,specific:bool},
    Contact{
        target:Named,mutable:bool,line:usize,loan:usize,via:Option<Named>,reserved:bool,pattern:bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        window: Option<Box<ReferenceWindow>>,
    },
    CheckedLoan{target:Named,mutable:bool,line:usize,loan:usize,pattern:bool,reserved:bool},
    AtBranch{target:Named,line:usize,loan:usize,mutable:bool,ending:bool},
    // A loan must be accounted for statically throughout this visit,
    // but need not have been issued on every predecessor of a join.
    Constraint{target:Named, specific:bool, mutable:bool, line:usize, loan:usize, guarded:bool, through:bool, entire:bool},
    Reborrowed { holder: Option<Named> },
    SharedDuring,
    Initialized,
    FieldOfReference {
        root: Named,
        #[serde(skip_serializing_if="Option::is_none")]
        after_direct_use: Option<(usize, usize)>,
        entry_read_write: bool,
    },
    NotYet,
    StoredValue,
    ReferenceSlot,
    UntilDead,
    Refilled {
        part: Option<Named>,
        partial: bool,
    },
    Read,
    Unavailable,
    Moved {
        possible: bool,
    },
    MovedOrUnassigned {
        #[serde(serialize_with="locations")]
        moved: Vec<Location>,
        #[serde(serialize_with="locations")]
        unassigned: Vec<Location>,
    },
    BoxContents {
        possible: bool,
    },
    PartMoved {
        missing: Option<Named>,
        readable: Option<Named>,
    },
    Partial {
        missing: Named,
        readable: Option<Named>,
    },
    SharedLoan,
    ExclusiveLoan,
}

/// Replace each caption with checked V2 text. Report any rejected
/// marks to the user. A broken panel mapping invalidates the panel.
pub(crate) fn finish<'tcx>(
    tcx: TyCtxt<'tcx>,
    code: &mut String,
    timeline: &mut String,
    bodies: &[SingleBody],
    facts: &CrateFacts,
    contract: Option<&Value>,
    rows: &marks::Rows,
    columns: &marks::Columns,
) -> (Value, Option<String>) {
    let mut audit = svg::Audit::default();
    let mut failed = Vec::new();
    // The driver asks for this dump, unless it couldn't make a directory for
    // it. Without it no body with a borrow has any checked text.
    if tcx.sess.opts.unstable_opts.dump_mir.as_deref() != Some("nll") {
        failed.push("the compiler's borrow regions are missing".to_owned());
    }
    // No fall-through to unchecked prose, including on malformed input.
    let tokens = marks::FunctionTokens::read(code);
    for (panel, xml) in [("code", code), ("timeline", timeline)] {
        let first = audit.records.len();
        let before = audit.errors.len();
        let result = if bodies.iter().any(|b| crate::injected(panel, &tcx.def_path_str(b.function.body))) {
            Err("injected failure")
        } else {
            svg::emit(tcx, xml, panel, bodies, facts, &mut audit, rows,columns,&tokens)
        };
        match result {
            Ok(s) => {
                let missing = audit.errors.len() - before;
                if missing > 0 {
                    let noun = if missing == 1 { "mark" } else { "marks" };
                    failed.push(format!("{panel} panel: could not check {missing} {noun}"));
                } else if svg::captioned(xml) && !svg::captioned(&s) {
                    failed.push(format!("{panel} panel: no caption could be checked"));
                }
                *xml = s
            }
            Err(reason) => {
                // The census credits only words present in the output.
                audit.records.truncate(first);
                audit.printed.truncate(first);
                audit.errors.push(format!("{panel} {reason}"));
                failed.push(format!("{panel} panel: {reason}"));
                // Preserve the layout but never expose unchecked V1 text.
                *xml = svg::without_tooltips(xml);
            }
        }
    }
    let which = if svg::captioned(timeline) { "some of the explanations" } else { "the explanations" };
    let warning = (!failed.is_empty()).then(|| format!(
        "This figure isn't complete: {which} that appear when you hover over it are missing, \
         because RustViz couldn't check them ({}). Please report it at {} with your snippet.",
        failed.join("; "), crate::ISSUES_URL));
    // Validation and visible diagnostics above always run. The detailed
    // report is for the teaching contract and the explicit proof log.
    if contract.is_none() && std::env::var_os("RV3_TOOLTIP_LOG").is_none() {
        return (Value::Null, warning);
    }
    let contract = contract.unwrap_or(&Value::Null);
    for gap in &audit.unproved {
        if gap["reason"].as_str().is_some_and(|r|r.starts_with("recheck:")) {
            audit.errors.push(gap.to_string());
        }
    }
    let obligations = census::required(tcx, &audit, contract, bodies);
    let symbols: BTreeMap<_, _> = facts
        .bodies
        .iter()
        .map(|b| {
            let id = b.def_id;
            (
                id.index.as_u32(),
                tcx.def_path(id).to_filename_friendly_no_crate(),
            )
        })
        .collect();
    let mut extra = BTreeMap::<String, usize>::new();
    if let Some(entries) = contract["census"].as_array() {
        for row in entries.iter().filter(|r| r["rule"] == "CENSUS.STORE") {
            *extra
                .entry(row["disposition"].as_str().unwrap_or("other").to_owned())
                .or_default() += 1;
        }
    }
    let report = json!({"mir_bodies":symbols,"legacy_store_checks":extra,"records":audit.records,"gaps":audit.gaps,"unproved":audit.unproved,"errors":audit.errors,
                        "internal":audit.internal,"field_writes":audit.field_writes,"components":components::required(tcx,facts,&audit),
                        "cohorts":census::cohorts(tcx,facts),"obligations":obligations});
    if let Some(path) = std::env::var_os("RV3_TOOLTIP_LOG") {
        if let Err(e) = std::fs::write(path, report.to_string()) {
            eprintln!("rustviz: cannot write V2 log: {e}");
        }
    }
    (report, warning)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum EndOperand {
    Component {
        dest: Named,
        #[serde(serialize_with = "locations")]
        route: Vec<Location>,
    },
    Reborrow(PreparedArgument),
    Formatting(FormatUse),
    Parameter(usize),
}


/// Whole local, still initialized, with no outstanding loans at *any*
/// compiler cut in the source gap. The enclosing span can include a
/// temporary borrow during evaluation of either adjacent expression.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct FreeOwner {
    cuts: Vec<(usize,usize)>,
    movable: bool,
    writable: bool,
}


#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct DerefInput {
    producer: String,
    callee: String,
    through: Option<Named>,
}

impl Fact {
    /// The binding introduced by a receipt. A source-side account of
    /// the same transfer can already be true during the initializer.
    fn receipt(&self) -> Option<&Named> {
        match self {
            Self::Store { dest, .. } | Self::Result { dest, .. }
                | Self::Borrow { loan: Loan { receiver: Some(dest), .. }, .. } => Some(dest),
            Self::Handoff { delivery } if !delivery.source_side => match &delivery.destination {
                Recipient::Binding { dest, .. } => Some(dest),
                Recipient::Argument { .. } => None,
            },
            _ => None,
        }
    }
}
