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
#[derive(Debug, Clone)]
enum SourceSlot {
    Place(PlaceId),
    Operand(usize),
}

#[derive(Debug, Clone)]
enum Question {
    Transfer {
        from: Target,
        to: Target,
        operand: Option<usize>,
    },
    Change(PlaceId, Option<LoanSite>, Option<SourceSlot>),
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
struct Request {
    node: usize,
    domain: Domain,
    question: Question,
    folded: Vec<Cut>,
    anchors: Vec<Cut>,
    arm_edge: Option<(Location, Location)>,
    after_join: Option<Location>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Named {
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
    Field {
        root: Named,
        field: String,
        variant: Option<String>,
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
    packed: String,
    field: usize,
    reborrow: String,
    builder: String,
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
    Result {
        callee: String,
        dest: Named,
        reborrow: bool,
    },
    Borrow {
        loan: Loan,
        to: Option<Destination>,
        formatting: Option<FormatUse>,
    },
    Reserve {
        loan: Loan,
    },
    Activate {
        loan: Loan,
    },
    End {
        loan: Loan,
        returning: Option<CallEnd>,
    },
    LastUse {
        holder: Named,
        definition: String,
    },
    Store {
        dest: Named,
        iterator: bool,
    },
    WriteThrough {
        dest: Named,
    },
    Drop {
        place: Named,
        flag: bool,
        block: Option<u32>,
        temporary: bool,
        exit: Option<(u32, u32)>,
    },
    StorageEnd {
        place: Named,
    },
    Access {
        place: Named,
        access: Access,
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
