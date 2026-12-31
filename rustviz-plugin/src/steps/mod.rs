//! The first lesson accepts a small intersection of two languages.
//! Keep the two decisions and the evidence for an exclusion. Rendering
//! and even the presence of named variables are irrelevant here.
use rustc_hir::def::DefKind;
use rustc_hir::def_id::LocalDefId;
use rustc_middle::ty::TyCtxt;
use rustc_span::Span;
use serde::{Deserialize, Serialize};

mod arithmetic;
mod audit;
#[cfg(test)]
mod compiler_test;
mod expansion;
mod file;
mod formatting;
mod history;
mod lowered;
mod page;
mod parts;
mod paths;
mod replay;
pub(crate) mod selection;
mod style;
mod themes;
mod values;
mod vectors;
mod whole;
mod written;
use file::{File, Site};
use paths::Paths;

#[derive(Clone, Copy, Debug, clap::ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Trace {
    Membership,
    Values,
    Checked,
    Page,
}

mod words;
use words::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(super) enum Reason {
    FunctionItem,
    ImplItem,
    Header,
    Generic,
    Expansion,
    Attribute,
    Type,
    TypeLimit(usize, usize),
    Budget {
        ways: usize,
        dimension: &'static str,
        measured: usize,
        limit: usize,
    },
    Name,
    Pattern,
    Block,
    UnsupportedStatement,
    Expression,
    ChangedOperand,
    SecondReference,
    Adjustment,
    Call,
    Projection,
    UnsupportedOperand,
    UnsupportedValue,
    If,
    Match,
    BlockAssignment,
    Branch,
    Cycle,
    Detached,
    Cleanup,
    MissingSource,
    MissingFacts,
}

type Check<T> = Result<T, (Reason, Span)>;

// The vertices here have names from lifetime declarations (including
// elided ones), not names from any particular instantiation. Compare
// the two descriptions before using either selection of arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
enum Lifetime {
    Static,
    Parameter(u32),
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct Signature {
    parameters: std::collections::BTreeSet<Lifetime>,
    inputs: Vec<Option<Lifetime>>,
    output: Option<Lifetime>,
    bounds: std::collections::BTreeSet<[Lifetime; 2]>,
    selected: Vec<usize>,
}

// One declaration per local item, including the function itself.
// Replay checks every application of each declaration separately.
type Interfaces = std::collections::BTreeMap<u32, Signature>;

#[derive(Serialize)]
struct Exclusion {
    reason: Reason,
    site: Option<Site>,
}

#[derive(PartialEq, Eq, Serialize)]
#[serde(tag = "decision")]
enum Decision {
    Inside,
    Author {
        line: usize,
        hidden: bool,
    },
    Outside,
    Unchecked,
    Crowded {
        line: usize,
        transfers: usize,
        limit: usize,
    },
    TooLarge {
        dimension: &'static str,
        measured: usize,
        limit: usize,
    },
}

#[derive(Serialize)]
struct Record {
    #[serde(skip)]
    def: LocalDefId,
    name: String,
    owner: u32,
    heading: Site,
    #[serde(flatten)]
    decision: Decision,
    #[serde(flatten)]
    lesson: Lesson,
}

// A history of whole variables cannot be attached to an opened
// product. Keep the existing trace schema for earlier lessons.
#[derive(Serialize)]
#[serde(untagged)]
enum Lesson {
    Whole(Box<Whole>),
    Parts(Box<parts::Report>),
}

#[derive(Serialize)]
struct Whole {
    written: Result<written::Function, Exclusion>,
    lowered: Result<lowered::Program, Exclusion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<Result<Paths<history::History>, values::Error>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proof: Option<Result<Paths<replay::Proof>, replay::Error>>,
}

impl Record {
    // Report the construct that actually stopped the source reader.
    // Another such construct in the same function may be supported.
    fn outside_notice(&self) -> words::Notice {
        use words::Notice;
        let Lesson::Whole(whole) = &self.lesson else {
            return Notice::Outside;
        };
        match whole.written.as_ref().err().map(|e| e.reason) {
            Some(Reason::If) => Notice::If,
            Some(Reason::Match) => Notice::Match,
            Some(Reason::BlockAssignment) => Notice::BlockAssignment,
            Some(Reason::ImplItem) => Notice::Impl,
            _ => Notice::Outside,
        }
    }
}

// A spelling may refer to several locals. Both sequences must list
// exactly the same declaration tokens in increasing source order.
fn agree(chain: &lowered::Program, f: &written::Function) -> bool {
    chain.normal.len() == f.ways
        && chain.interfaces == f.interfaces
        && chain.result == f.result
        && chain.parameters == f.parameters
        && chain.roots.len() == f.bindings.len()
        && f.bindings.iter().enumerate().all(|(i, b)| {
            chain.roots.get(i).is_some_and(|r| {
                b.name == r.name
                    && b.token == r.token
                    && b.ty == r.ty
                    && b.mutable == r.mutable
                    && if i < f.parameters {
                        r.local == i + 1
                    } else {
                        r.local > chain.parameters
                    }
            })
        })
}

// Only a successful pair can reach the constructor. A compiler
// disagreement on a source member is a finding, never an exclusion
// by syntax. A source exclusion can survive erasure in MIR.
fn decide(
    author: Option<file::Omission>,
    source: &Check<written::Function>,
    code: &Check<lowered::Program>,
) -> Decision {
    const PER_ROW: usize = 16;
    if let Some(file::Omission { line, hidden }) = author {
        return Decision::Author { line, hidden };
    }
    let written = match source {
        Err((Reason::TypeLimit(measured, limit), _)) => {
            return Decision::TooLarge {
                dimension: "type",
                measured: *measured,
                limit: *limit,
            };
        }
        Err((
            Reason::Budget {
                dimension,
                measured,
                limit,
                ..
            },
            _,
        )) => {
            return Decision::TooLarge {
                dimension,
                measured: *measured,
                limit: *limit,
            };
        }
        Err((Reason::MissingSource, _)) => return Decision::Unchecked,
        Err(_) => return Decision::Outside,
        Ok(f) => f,
    };
    let chain = match code {
        Ok(chain) => chain,
        // MIR can reach the work limit before we allocate its paths.
        // A disagreement on the number of paths is still a discrepancy.
        Err((
            Reason::Budget {
                ways,
                dimension,
                measured,
                limit,
            },
            _,
        )) if *ways == written.ways => {
            return Decision::TooLarge {
                dimension,
                measured: *measured,
                limit: *limit,
            }
        }
        _ => return Decision::Unchecked,
    };
    if !agree(chain, written) {
        return Decision::Unchecked;
    }
    if let Some(&(line, transfers)) = written.busiest.as_ref().filter(|p| p.1 > PER_ROW) {
        return Decision::Crowded {
            line,
            transfers,
            limit: PER_ROW,
        };
    }
    if let Some((dimension, measured, limit)) = chain.size.excess() {
        return Decision::TooLarge {
            dimension,
            measured,
            limit,
        };
    }
    Decision::Inside
}

fn read(tcx: TyCtxt<'_>, file: &mut File) -> Vec<Record> {
    let mut owners: Vec<_> = tcx
        .hir_body_owners()
        .filter(|&d| matches!(tcx.def_kind(d), DefKind::Fn | DefKind::AssocFn))
        .filter_map(|d| Some((d, file.site(tcx.def_span(d).source_callsite())?)))
        .collect();
    owners.sort_by_key(|&(d, s)| (s.start, d.local_def_index.as_u32()));
    let omissions = file.omissions(tcx, &owners);
    let explain = |(reason, span): (Reason, Span)| Exclusion {
        reason,
        site: file.site(span.source_callsite()),
    };
    owners
        .into_iter()
        .map(|(d, heading)| {
            let owner = d.local_def_index.as_u32();
            if !omissions.contains_key(&owner) && file.hidden.is_empty() {
                if let Some((decision, report)) = parts::read(tcx, file, d) {
                    return Record {
                        def: d,
                        name: tcx.def_path_str(d),
                        owner,
                        heading,
                        decision,
                        lesson: Lesson::Parts(Box::new(report)),
                    };
                }
            }
            // A macro can keep the original spans of every token it
            // forwards, even when it discards or reorders other tokens.
            // Ask the resolver which expansion created the definition.
            let (written, lowered) =
                if tcx.expn_that_defined(d.to_def_id()) == rustc_span::ExpnId::root() {
                    (written::read(tcx, file, d), lowered::read(tcx, file, d))
                } else {
                    let why = (Reason::Expansion, tcx.def_span(d));
                    (Err(why), Err(why))
                };
            let decision = decide(omissions.get(&owner).copied(), &written, &lowered);
            Record {
                def: d,
                name: tcx.def_path_str(d),
                owner,
                heading,
                decision,
                lesson: Lesson::Whole(Box::new(Whole {
                    written: written.map_err(explain),
                    lowered: lowered.map_err(explain),
                    values: None,
                    proof: None,
                })),
            }
        })
        .collect()
}

fn evidence(tcx: TyCtxt<'_>, file: &File, records: &mut [Record], trace: Trace) {
    if let Trace::Values | Trace::Checked | Trace::Page = trace {
        for record in records {
            if !matches!(record.decision, Decision::Inside) {
                continue;
            }
            let whole = match &mut record.lesson {
                Lesson::Parts(report) => {
                    report.evidence(tcx, record.def, trace);
                    continue;
                }
                Lesson::Whole(whole) => whole,
            };
            if let Ok(f) = &whole.written {
                let result = values::evaluate(f);
                if let (Trace::Checked | Trace::Page, Ok(proposed), Ok(chain)) =
                    (trace, &result, &whole.lowered)
                {
                    whole.proof = Some(replay::check(tcx, file, record.def, f, proposed, chain));
                }
                whole.values = Some(result);
            }
        }
    }
}

pub(super) fn emit(tcx: TyCtxt<'_>, args: &crate::RVPluginArgs, trace: Trace) {
    if tcx.dcx().has_errors().is_some() {
        return;
    }
    let Some(mut file) = File::select(tcx, args.file.as_deref()) else {
        if args.stage.is_some() {
            return;
        }
        tcx.dcx()
            .err("rustviz: the requested source file is unavailable in this crate");
        return;
    };
    let mut records = read(tcx, &mut file);
    evidence(tcx, &file, &mut records, trace);
    let json = match trace {
        Trace::Page => audit::publish(tcx, &file, &records, page::render(&file, &records)),
        _ => serde_json::to_string(&records).map_err(anyhow::Error::from),
    };
    match json {
        Ok(text) => {
            if let Err(e) = selection::write(tcx, args, file.path.as_deref(), text) {
                tcx.dcx().err(format!("rustviz: cannot save output: {e}"));
            }
        }
        Err(error) => {
            tcx.dcx().err(format!(
                "{}RustViz couldn’t verify this page ({error:#}). Please report it at {}.",
                crate::UNSUPPORTED_PREFIX,
                crate::ISSUES_URL
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::words::Ground;
    use super::*;

    #[test]
    fn normalizing_the_receiver_must_not_change_the_output_lifetime() {
        use super::compiler_test::with_compiler;
        with_compiler("39/elided_receiver", |tcx| {
            let file = File::select(tcx, None).unwrap();
            let locate = |name: &str| {
                tcx.hir_body_owners()
                    .find(|&d| tcx.def_path_str(d) == name)
                    .unwrap()
            };
            let method = locate("S::aliased");
            for def in [method, locate("alias")] {
                let mut source = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                let code = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                assert!(agree(&code, &source));
                let s = source
                    .interfaces
                    .get_mut(&method.local_def_index.as_u32())
                    .unwrap();
                assert_eq!(s.selected, [1]);
                assert_eq!(s.output, s.inputs[1]);
                // A rule that always selects &self would agree with the
                // normalized type of the receiver and the two signatures
                // would differ only at the output.
                s.output = s.inputs[0];
                s.selected = vec![0];
                assert!(!agree(&code, &source));
            }
        });
    }

    #[test]
    fn a_shortcut_changes_the_interface_even_with_the_same_selected_inputs() {
        use super::compiler_test::with_compiler;
        with_compiler("31/through", |tcx| {
            let file = File::select(tcx, None).unwrap();
            let item = |name: &str| {
                tcx.hir_body_owners()
                    .find(|&d| tcx.def_path_str(d) == name)
                    .unwrap()
            };
            let through = item("through");
            for def in [through, item("again")] {
                let mut source = written::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                let code = lowered::read(tcx, &file, def).map_err(|e| e.0).unwrap();
                assert!(agree(&code, &source));
                let s = source
                    .interfaces
                    .get_mut(&through.local_def_index.as_u32())
                    .unwrap();
                let from = s.inputs[0].unwrap();
                let to = s.output.unwrap();
                assert_eq!(s.bounds.len(), 2);
                assert_eq!(s.selected, [0, 1]);
                // Keep the declarations and replace a -> b -> c by
                // a -> c. Neither input is at b. Reachability from
                // both inputs to the result remains unchanged.
                assert!(!s.bounds.contains(&[from, to]));
                s.bounds = std::collections::BTreeSet::from([[from, to]]);
                assert!(!agree(&code, &source));
                assert!(matches!(
                    decide(None, &Ok(source), &Ok(code)),
                    Decision::Unchecked
                ));
            }
        });
    }

    #[test]
    fn disagreement_is_never_a_syntax_or_capacity_refusal() {
        let site = Site {
            first: 1,
            last: 1,
            start: 0,
            end: 1,
        };
        let f = Ok(written::Function {
            ways: 1,
            interfaces: Interfaces::new(),
            body: written::Scope {
                block: site,
                statements: vec![],
                tail: None,
                enclosure: None,
            },
            discards: vec![],
            in_comment: Default::default(),
            result: Kind::UNIT,
            parameters: 1,
            bindings: vec![written::Binding {
                name: "n".into(),
                label: "n".into(),
                spelling: "n".into(),
                declared: site,
                scope: site,
                token: site,
                ty: Kind::Value(Ground::I32),
                mutable: false,
            }],
            busiest: Some((1, 1)),
        });
        let compare = |local, ty, mutable| {
            let chain = lowered::Program {
                interfaces: Interfaces::new(),
                arithmetic: Default::default(),
                formats: Default::default(),
                vectors: Default::default(),
                roots: vec![lowered::Root {
                    name: "n".into(),
                    token: site,
                    local,
                    ty,
                    mutable,
                }],
                normal: Paths::straight(vec![0]),
                switches: Default::default(),
                controls: Default::default(),
                cleanup: Default::default(),
                parameters: 1,
                result: Kind::UNIT,
                size: Default::default(),
            };
            decide(None, &f, &Ok(chain))
        };
        assert!(matches!(
            compare(1, Kind::Value(Ground::I32), false),
            Decision::Inside
        ));
        for fail in [
            compare(2, Kind::Value(Ground::I32), false),
            compare(1, Kind::Value(Ground::Bool), false),
            compare(1, Kind::Value(Ground::I32), true),
            decide(None, &f, &Err((Reason::MissingFacts, rustc_span::DUMMY_SP))),
        ] {
            assert!(matches!(fail, Decision::Unchecked));
        }
    }
}
