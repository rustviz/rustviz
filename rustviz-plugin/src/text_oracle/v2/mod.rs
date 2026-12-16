//! Opt-in tooltip pipeline. Layout supplies *questions*, never answers.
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
mod plan;
mod replay;
mod svg;
mod templates;
mod verify;

pub(crate) fn enabled() -> bool {
    std::env::var_os("RV3_TOOLTIP_V2").is_some_and(|v| v == "1")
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
    Access(PlaceId),
}

/// One selected occurrence on a physical SVG mark. The associated cuts
/// include other occurrences folded into that same mark.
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

#[derive(Debug, PartialEq, Eq, Serialize)]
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
#[serde(tag = "decision")]
enum DropDecision {
    Direct,
    Guard { guard: GuardProof },
    Unwind { cleanup: Cleanup },
    Replacement { replacement: String },
    BoxDestructor,
    Pointee { box_pointer: u32 },
    Partial { parts: OpenProduct },
    ConditionalFields { field_flag: PlaceId },
    Fields { retained: PlaceId },
    Variant { variant: VariantDrop },
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct OpenProduct {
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
struct CaptureProof {
    outer: u32,
    column: PlaceId,
    field: usize,
    aggregate: String,
    via_ref: Option<String>,
    source: Named,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
enum Choice {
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
enum Cue {
    AssertSuccess {
        mac: &'static str,
        failure: String,
    },
    Enum {
        source: PlaceId,
        def: String,
        value: String,
        choice: Choice,
    },
    Boolean {
        tested: Named,
        value: bool,
    },
    Comparison {
        definition: String,
        value: bool,
        condition: Option<(Named, &'static str, String)>,
    },
    Pattern {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
enum LoanKind {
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
    },
    Invocation {
        at: String,
        kind: InvocationKind,
    },
    CapturedArgument {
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
struct Loan {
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

#[derive(Debug, PartialEq, Eq, Serialize)]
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
enum BorrowUse {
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

#[derive(Debug, PartialEq, Eq, Serialize)]
enum StoreOrigin {
    Member {
        operand: usize,
        string: bool,
        copy: bool,
        constant: bool,
    },
    Aggregate {
        form: Construction,
        arity: usize,
        constants: bool,
    },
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
#[serde(tag = "kind")]
enum Fact {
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
    },
    Activate {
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
    LastUse {
        holder: Named,
        definition: String,
    },
    Store {
        dest: Named,
        iterator: bool,
        origin: Option<StoreOrigin>,
    },
    WriteThrough {
        dest: Named,
    },
    Drop {
        place: Named,
        #[serde(flatten)]
        decision: DropDecision,
        flag: bool,
        block: u32,
        temporary: bool,
        exit: Option<(u32, u32)>,
    },
    StorageEnd {
        place: Named,
    },
    Access {
        place: Named,
        access: Access,
        span: SpanProof,
    },
    Join {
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
enum Access {
    Read,
    Unavailable,
    Partial {
        missing: Named,
        readable: Option<Named>,
    },
    SharedLoan,
    ExclusiveLoan,
}

pub(crate) fn finish<'tcx>(
    tcx: TyCtxt<'tcx>,
    code: &mut String,
    timeline: &mut String,
    bodies: &[SingleBody],
    facts: &CrateFacts,
    contract: &Value,
) -> Value {
    let mut audit = svg::Audit::default();
    // No fall-through to unchecked prose, including on malformed input.
    for (panel, xml) in [("code", code), ("timeline", timeline)] {
        let result = svg::emit(tcx, xml, panel, bodies, facts, &mut audit);
        match result {
            Ok(s) => *xml = s,
            Err(reason) => {
                audit.errors.push(format!("{panel} {reason}"));
                xml.clear();
                xml.push_str(r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#);
            }
        }
    }
    if !crate::facts::enabled()
        && !claims::export()
        && std::env::var_os("RV3_TOOLTIP_LOG").is_none()
    {
        return Value::Null;
    }
    let obligations = census::required(&audit, contract, bodies);
    let symbols: BTreeMap<_, _> = bodies
        .iter()
        .map(|b| {
            let id = b.function.body;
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
                        "cohorts":census::cohorts(tcx,facts),"obligations":obligations});
    if let Some(path) = std::env::var_os("RV3_TOOLTIP_LOG") {
        if let Err(e) = std::fs::write(path, report.to_string()) {
            eprintln!("rustviz: cannot write V2 log: {e}");
        }
    }
    report
}

#[derive(Debug, PartialEq, Eq, Serialize)]
enum EndOperand {
    Reborrow(PreparedArgument),
    Formatting(FormatUse),
    Parameter(usize),
}
