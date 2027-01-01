//! The first lesson accepts a small intersection of two languages.
//! Keep the two decisions and the evidence for an exclusion. Rendering
//! and even the presence of named variables are irrelevant here.
use rustc_hir::def::DefKind;
use rustc_hir::def_id::LocalDefId;
use rustc_middle::ty::TyCtxt;
use rustc_span::Span;
use serde::{Deserialize, Serialize};

mod answer;
mod arithmetic;
mod audit;
mod author;
mod barriers;
#[cfg(test)]
mod compiler_test;
mod expansion;
pub(crate) mod facts;
mod file;
mod formatting;
mod history;
pub(crate) mod inputs;
mod loops;
mod lowered;
mod page;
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
    DropCall,
    VectorElements,
    Header,
    Generic,
    Expansion,
    Repeated,
    Substitution,
    DropHint,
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
    Adjustment,
    Call,
    Projection,
    UnsupportedOperand,
    UnsupportedValue,
    If,
    Match,
    IfArgument,
    MatchArgument,
    IfWithReference,
    MatchWithReference,
    PatternBinding,
    PatternFields,
    BlockAssignment,
    MutableBlock,
    Branch,
    Cycle,
    Detached,
    Cleanup,
    MissingSource,
    MissingFacts,
}

type Check<T> = Result<T, (Reason, Span)>;

#[derive(Serialize)]
struct Exclusion {
    reason: Reason,
    site: Option<Site>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "decision")]
enum Decision {
    Inside,
    Author {
        line: usize,
        // Retained for readers of the existing wire format. Always false.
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

/// A sufficient reason to decline the body, with its own source
/// occurrence. Independent of the order of the membership tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
struct Obstacle {
    kind: words::Notice,
    site: Site,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Code {
    Paths(Box<lowered::Program>),
    Loop(Box<loops::compiler::Program>),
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
    #[serde(skip_serializing_if = "Option::is_none")]
    obstacle: Option<Obstacle>,
    written: Result<written::Function, Exclusion>,
    lowered: Result<Code, Exclusion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    iteration: Option<loops::Evidence>,
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<Result<Paths<history::History>, values::Error>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proof: Option<Result<Paths<replay::Proof>, replay::Error>>,
}

impl Record {
    // Prefer an independently locatable obstruction. Otherwise
    // retain only specific source refusals.
    fn outside_notice(&self) -> words::Notice {
        use words::Notice;
        if let Some(o) = self.obstacle {
            return o.kind;
        }
        match self.written.as_ref().err().map(|e| e.reason) {
            Some(Reason::Repeated) => Notice::Repeated,
            Some(Reason::Substitution) => Notice::Substitution,
            Some(Reason::DropHint) => Notice::DropHint,
            Some(Reason::PatternBinding) => Notice::PatternBinding,
            Some(Reason::PatternFields) => Notice::PatternFields,
            Some(Reason::BlockAssignment) => Notice::BlockAssignment,
            Some(Reason::MutableBlock) => Notice::MutableBlock,
            Some(Reason::ImplItem) => Notice::Impl,
            Some(Reason::DropCall) => Notice::DropCall,
            Some(Reason::VectorElements) => Notice::VectorElements,
            _ => Notice::Outside,
        }
    }
}

// A spelling may refer to several locals. Both sequences must list
// exactly the same declaration tokens in increasing source order.
fn agree(chain: &lowered::Program, f: &written::Function) -> bool {
    chain.normal.len() == f.ways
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
fn decide(source: &Check<written::Function>, code: &Check<Code>) -> Decision {
    const PER_ROW: usize = 16;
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
    let size = match (chain, &written.iteration) {
        (Code::Paths(p), None) if agree(p, written) => &p.size,
        (Code::Loop(p), Some(s)) if p.agrees(written, s) => &p.size,
        _ => return Decision::Unchecked,
    };
    if let Some(&(line, transfers)) = written.busiest.as_ref().filter(|p| p.1 > PER_ROW) {
        return Decision::Crowded {
            line,
            transfers,
            limit: PER_ROW,
        };
    }
    if let Some((dimension, measured, limit)) = size.excess() {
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
        // The compiler creates implementations for derives. There
        // is no editable function at the derive's invocation site.
        .filter(|&d| {
            !matches!(
                tcx.expn_that_defined(d.to_def_id()).expn_data().kind,
                rustc_span::ExpnKind::Macro(rustc_span::MacroKind::Derive, _)
            )
        })
        .filter_map(|d| Some((d, file.site(tcx.def_span(d).source_callsite())?)))
        .collect();
    owners.sort_by_key(|&(d, s)| (s.start, d.local_def_index.as_u32()));
    let mut headings = std::collections::BTreeSet::new();
    let repeated = file.reused()
        || owners.iter().any(|(d, site)| {
            tcx.expn_that_defined(d.to_def_id()) == rustc_span::ExpnId::root()
                && !headings.insert(site.start)
        });
    // A literal elsewhere in the file can select the type of a
    // local through a macro. Check the entire input once.
    let substituted = file.text.chars().any(|c| file::xml_char(c) != c);
    file.author = author::plan(tcx, file, &owners);
    file.names = whole::names(tcx, file);
    let explain = |(reason, span): (Reason, Span)| Exclusion {
        reason,
        site: file.site(span.source_callsite()),
    };
    owners
        .into_iter()
        .map(|(d, heading)| {
            let owner = d.local_def_index.as_u32();
            // A macro can keep the original spans of every token it
            // forwards, even when it discards or reorders other tokens.
            // Ask the resolver which expansion created the definition.
            let boundary = if substituted {
                Some((Reason::Substitution, tcx.def_span(d)))
            } else if repeated {
                Some((Reason::Repeated, tcx.def_span(d)))
            } else if tcx.expn_that_defined(d.to_def_id()) != rustc_span::ExpnId::root() {
                Some((Reason::Expansion, tcx.def_span(d)))
            } else {
                facts::drop_hint(tcx, d).map(|at| (Reason::DropHint, at))
            };
            let (written, lowered) = match boundary {
                Some(why) => (Err(why), Err(why)),
                None => {
                    let code = if loops::compiler::candidate(tcx, d) {
                        loops::compiler::read(tcx, file, d).map(|p| Code::Loop(Box::new(p)))
                    } else {
                        lowered::read(tcx, file, d).map(|p| Code::Paths(Box::new(p)))
                    };
                    (written::read(tcx, file, d), code)
                }
            };
            let decision = decide(&written, &lowered);
            Record {
                def: d,
                name: tcx.def_path_str(d),
                owner,
                heading,
                decision,
                obstacle: if boundary.is_none() && decision == Decision::Outside {
                    barriers::first(tcx, file, d)
                } else {
                    None
                },
                written: written.map_err(explain),
                lowered: lowered.map_err(explain),
                iteration: None,
                values: None,
                proof: None,
            }
        })
        .collect()
}

fn evidence(tcx: TyCtxt<'_>, file: &File, records: &mut [Record], trace: Trace) {
    if let Trace::Values | Trace::Checked | Trace::Page = trace {
        for record in records {
            if let (Decision::Inside, Ok(f)) = (&record.decision, &record.written) {
                if let (Some(s), Ok(Code::Loop(program))) = (&f.iteration, &record.lowered) {
                    record.iteration = Some(loops::evaluate(
                        tcx,
                        file,
                        record,
                        f,
                        s,
                        program,
                        matches!(trace, Trace::Checked | Trace::Page),
                    ));
                    continue;
                }
                let result = values::evaluate(f);
                if let (Trace::Checked | Trace::Page, Ok(proposed), Ok(Code::Paths(chain))) =
                    (trace, &result, &record.lowered)
                {
                    record.proof = Some(replay::check(tcx, file, record.def, f, proposed, chain));
                }
                record.values = Some(result);
            }
        }
    }
}

pub(super) fn emit(
    tcx: TyCtxt<'_>,
    args: &crate::RVPluginArgs,
    trace: Trace,
    reads: &inputs::Reads,
) {
    if tcx.dcx().has_errors().is_some() {
        return;
    }
    let inputs = match reads.inputs() {
        Ok(list) => list,
        Err(e) => {
            tcx.dcx()
                .err(format!("rustviz: cannot identify the source inputs: {e}"));
            return;
        }
    };
    let Some(mut file) = File::select(tcx, args.file.as_deref(), inputs) else {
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
        Trace::Page => audit::deliver(tcx, &file, &records, args.page_bytes),
        // A trace reports membership and evidence for the original
        // file. Only the page has an author projection.
        _ => serde_json::to_string(&records).map_err(anyhow::Error::from),
    };
    match json {
        Ok(text) => {
            if tcx.dcx().has_errors().is_some() {
                return;
            }
            if let Err(e) = reads.verify(&file.inputs) {
                tcx.dcx()
                    .err(format!("rustviz: cannot verify the source inputs: {e}"));
                return;
            }
            if let Err(e) = selection::write(tcx, args, &file, text) {
                tcx.dcx().err(format!("rustviz: cannot save output: {e}"));
            }
        }
        Err(error) if error.is::<audit::DoesNotFit>() => {
            tcx.dcx()
                .err(format!("{}{error}", crate::UNSUPPORTED_PREFIX));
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
    fn disagreement_is_never_a_syntax_or_capacity_refusal() {
        let site = Site {
            first: 1,
            last: 1,
            start: 0,
            end: 1,
        };
        let f = Ok(written::Function {
            iteration: None,
            ways: 1,
            body: written::Scope {
                block: site,
                statements: vec![],
                tail: None,
                outgoing: None,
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
                iteration: None,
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
                definitions: Paths::straight(vec![]),
                switches: Default::default(),
                controls: Default::default(),
                cleanup: Default::default(),
                parameters: 1,
                result: Kind::UNIT,
                size: Default::default(),
            };
            decide(&f, &Ok(Code::Paths(Box::new(chain))))
        };
        assert!(matches!(
            compare(1, Kind::Value(Ground::I32), false),
            Decision::Inside
        ));
        for fail in [
            compare(2, Kind::Value(Ground::I32), false),
            compare(1, Kind::Value(Ground::Bool), false),
            compare(1, Kind::Value(Ground::I32), true),
            decide(&f, &Err((Reason::MissingFacts, rustc_span::DUMMY_SP))),
        ] {
            assert!(matches!(fail, Decision::Unchecked));
        }
    }
}
