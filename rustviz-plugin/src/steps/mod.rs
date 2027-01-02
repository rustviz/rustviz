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
mod drawing;
mod expansion;
pub(crate) mod facts;
mod file;
mod formatting;
mod groups;
mod history;
pub(crate) mod inputs;
mod lowered;
mod page;
mod paths;
mod query;
mod replay;
mod roles;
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
    MutableSupplier,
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
    ArmLimit(usize),
    PatternLimit(usize),
    SelectionLimit(usize),
    MembersLimit(usize),
    Name,
    Pattern,
    FieldUse(words::FieldLimit),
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
    ReassignedReference,
    MutableBlock,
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

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "decision")]
enum Decision {
    Inside,
    Author {
        line: usize,
        // A hide also takes the declaration off the page.
        hidden: bool,
    },
    Outside,
    Unchecked,
    InternalError,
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
struct Record {
    #[serde(skip)]
    def: LocalDefId,
    #[serde(skip)]
    positions: roles::Positions,
    name: String,
    owner: u32,
    heading: Site,
    #[serde(flatten)]
    decision: Decision,
    #[serde(skip_serializing_if = "Option::is_none")]
    obstacle: Option<Obstacle>,
    written: Result<written::Function, Exclusion>,
    lowered: Result<lowered::Program, Exclusion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    values: Option<Result<Paths<history::History>, values::Error>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    proof: Option<Result<Paths<replay::Proof>, replay::Error>>,
}

impl Record {
    // Prefer an independently locatable obstruction. Otherwise
    // retain only specific source refusals.
    fn outside_notice(&self) -> (words::Notice, Option<Site>) {
        use words::Notice;
        if let Some(o) = self.obstacle {
            return (o.kind, Some(o.site));
        }
        let refusal = self.written.as_ref().err();
        let kind = match refusal.map(|e| e.reason) {
            Some(Reason::FieldUse(why)) => Notice::Field(why),
            Some(Reason::Repeated) => Notice::Repeated,
            Some(Reason::Substitution) => Notice::Substitution,
            Some(Reason::DropHint) => Notice::DropHint,
            Some(Reason::PatternBinding) => {
                return (Notice::PatternBinding, refusal.and_then(|e| e.site))
            }
            Some(Reason::PatternFields) => {
                return (Notice::PatternFields, refusal.and_then(|e| e.site))
            }
            Some(Reason::BlockAssignment) => Notice::BlockAssignment,
            Some(Reason::ReassignedReference) => {
                return (Notice::ReassignedReference, refusal.and_then(|e| e.site));
            }
            Some(Reason::MutableBlock) => Notice::MutableBlock,
            Some(Reason::ImplItem) => Notice::Impl,
            Some(Reason::MutableSupplier) => Notice::MutableSupplier,
            Some(Reason::DropCall) => Notice::DropCall,
            Some(Reason::VectorElements) => Notice::VectorElements,
            _ => Notice::Outside,
        };
        (kind, None)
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
                    && b.members == r.members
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
fn decide(source: &Check<written::Function>, code: &Check<lowered::Program>) -> Decision {
    const PER_ROW: usize = 16;
    let written = match source {
        Err((Reason::PatternLimit(measured), _)) => {
            return Decision::TooLarge {
                dimension: "patterns",
                measured: *measured,
                limit: 8,
            };
        }
        Err((Reason::ArmLimit(measured), _)) => {
            return Decision::TooLarge {
                dimension: "lanes",
                measured: *measured,
                limit: 8,
            };
        }
        Err((Reason::MembersLimit(measured), _)) => {
            return Decision::TooLarge {
                dimension: "members",
                measured: *measured,
                limit: history::Member::BYTES,
            }
        }
        Err((Reason::SelectionLimit(measured), _)) => {
            return Decision::TooLarge {
                dimension: "field",
                measured: *measured,
                limit: history::Selection::MAX_BYTES,
            }
        }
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
    if let Some((dimension, measured, limit)) = chain.size.excess(written.inline) {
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
    file.listing.author = author::plan(tcx, file, &owners);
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
            let positions = roles::Positions::read(tcx.hir_body_owned_by(d));
            let (written, lowered) = match boundary {
                Some(why) => (Err(why), Err(why)),
                None => (
                    written::at_positions(tcx, file, d, &positions),
                    lowered::read(tcx, file, d),
                ),
            };
            let decision = decide(&written, &lowered);
            Record {
                def: d,
                name: tcx.def_path_str(d),
                owner,
                heading,
                decision,
                obstacle: if boundary.is_none() && decision == Decision::Outside {
                    barriers::first(tcx, file, d, &positions)
                } else {
                    None
                },
                positions,
                written: written.map_err(explain),
                lowered: lowered.map_err(explain),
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
                let result = values::evaluate(f);
                if let (Trace::Checked | Trace::Page, Ok(proposed), Ok(chain)) =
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
    let mut diagnostics = drawing::Diagnostics::for_command(args.snippet);
    let json = match trace {
        Trace::Page => audit::deliver(tcx, &file, &mut records, args.page_bytes, &mut diagnostics),
        // A trace reports membership and evidence for the original
        // file. Only the page has an author projection.
        _ => serde_json::to_string(&records).map_err(anyhow::Error::from),
    };
    if json.is_err() {
        eprint!("{}", diagnostics.text);
    }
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
            if let Err(e) = selection::write(tcx, args, &file, text, diagnostics.text) {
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
    fn normalizing_the_receiver_must_not_change_the_output_lifetime() {
        use super::compiler_test::with_compiler;
        with_compiler("39/elided_receiver", |tcx, file| {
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
        with_compiler("31/through", |tcx, file| {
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
                    decide(&Ok(source), &Ok(code)),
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
            dot_calls: Default::default(),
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
                subject: None,
                name: "n".into(),
                label: "n".into(),
                spelling: "n".into(),
                declared: site,
                scope: site,
                last: site,
                token: site,
                ty: Kind::Value(Ground::I32),
                members: vec![],
                mutable: false,
            }],
            busiest: Some((1, 1)),
            inline: 0,
        });
        let compare = |local, ty, mutable, members| {
            let chain = lowered::Program {
                subjects: Default::default(),
                interfaces: Interfaces::new(),
                arithmetic: Default::default(),
                formats: Default::default(),
                vectors: Default::default(),
                roots: vec![lowered::Root {
                    name: "n".into(),
                    token: site,
                    local,
                    ty,
                    members,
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
            decide(&f, &Ok(chain))
        };
        assert!(matches!(
            compare(1, Kind::Value(Ground::I32), false, vec![]),
            Decision::Inside
        ));
        for fail in [
            compare(2, Kind::Value(Ground::I32), false, vec![]),
            compare(1, Kind::Value(Ground::Bool), false, vec![]),
            compare(1, Kind::Value(Ground::I32), true, vec![]),
            compare(
                1,
                Kind::Value(Ground::I32),
                false,
                vec![history::Member {
                    path: vec![0],
                    definition: Some(1),
                    name: "s".into(),
                    visible: true,
                    transfer: Some(words::Transfer::Copy),
                }],
            ),
            decide(&f, &Err((Reason::MissingFacts, rustc_span::DUMMY_SP))),
        ] {
            assert!(matches!(fail, Decision::Unchecked));
        }
    }
}
