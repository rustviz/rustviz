//! The second reader starts from typed HIR, G and the normalized file.
//! The proposal is used only after reconstructing the obligations.
use super::*;
use crate::steps::{lowered, written::Function, Check, Kind, LocalDefId, Reason};
use anyhow::{bail, ensure, Context, Result};
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{
    self, BasicBlock, Body, Local, Location, Operand, Rvalue, StatementKind as S,
    TerminatorKind as T,
};
use rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts;
use std::collections::{BTreeMap, VecDeque};

mod edits;
mod outline;
mod runtime;
mod skeleton;
#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(in crate::steps) struct Name {
    pub token: Site,
    pub name: String,
    pub label: String,
    pub mutable: bool,
}

#[derive(PartialEq, Eq, Serialize)]
pub(in crate::steps) struct Program {
    pub syntax: Syntax,
    pub names: Vec<Name>,
    pub newlines: Vec<Newline>,
    #[serde(skip)]
    schedule: Schedule,
    #[serde(skip)]
    context: rustc_span::SyntaxContext,
}

impl Program {
    pub(in crate::steps) fn body_unit(&self, loc: Location) -> bool {
        self.schedule.body_unit == Some(loc)
    }

    pub(in crate::steps) fn generated(&self, at: rustc_span::Span) -> bool {
        at.ctxt() == self.context && at.from_expansion()
    }

    pub(in crate::steps) fn header(&self) -> BasicBlock {
        self.schedule
            .cuts
            .iter()
            .find(|(_, p)| **p == Point::Test)
            .expect("the checked loop has a header")
            .0
            .block
    }

    pub(in crate::steps) fn edge(&self, from: BasicBlock, to: BasicBlock) -> Option<Leg> {
        self.schedule.choices.get(&(from, to)).copied()
    }

    pub(in crate::steps) fn cut(&self, before: usize) -> Option<Location> {
        let s = &self.syntax;
        let point = if before == s.expression.start {
            Point::Before
        } else if before == s.outer.end - 1 {
            Point::After
        } else if before == s.body.end - 1 {
            Point::Body(s.actions.len())
        } else {
            Point::Body(s.actions.iter().position(|a| a.statement.start == before)?)
        };
        self.schedule
            .cuts
            .iter()
            .find_map(|(loc, &p)| (p == point).then_some(*loc))
    }

    pub(in crate::steps) fn failures(
        &self,
        body: &Body<'_>,
        loc: Location,
    ) -> Result<BTreeSet<Failure>> {
        edits::failures(body, self, loc)
    }

    pub(in crate::steps) fn agrees(&self, f: &Function, s: &Syntax) -> bool {
        &self.syntax == s
            && s.outer == f.body.block
            && f.parameters == 2
            && f.result == Kind::UNIT
            && f.bindings.len() == self.names.len()
            && f.bindings
                .iter()
                .zip(&self.names)
                .enumerate()
                .all(|(i, (a, b))| {
                    a.name == b.name
                        && a.label == b.label
                        && a.token == b.token
                        && a.mutable == b.mutable
                        && a.ty
                            == if i == 0 {
                                Kind::Value(crate::steps::words::Ground::Bool)
                            } else {
                                Kind::STRING
                            }
                })
    }
}

// Record compiler locations, not suggested events or answers.
#[derive(Debug, Default, PartialEq, Eq)]
struct Schedule {
    cuts: BTreeMap<Location, Point>,
    body_unit: Option<Location>,
    choices: BTreeMap<(BasicBlock, BasicBlock), Leg>,
    calls: BTreeMap<BasicBlock, usize>,
    stores: BTreeMap<Location, usize>,
    moves: BTreeMap<Location, usize>,
    drops: BTreeSet<BasicBlock>,
}

pub(in crate::steps) fn candidate(tcx: TyCtxt<'_>, id: LocalDefId) -> bool {
    use rustc_hir::{ExprKind as E, StmtKind as S};
    let E::Block(block, _) = tcx.hir_body_owned_by(id).value.kind else {
        return false;
    };
    let e = match (block.stmts, block.expr) {
        ([], Some(tail)) => tail,
        ([s], None) => match s.kind {
            S::Semi(e) => e,
            _ => return false,
        },
        _ => return false,
    };
    matches!(e.kind, E::Loop(_, _, rustc_hir::LoopSource::While, _))
}

fn empty_loans(facts: &BodyWithBorrowckFacts<'_>) -> Result<()> {
    let raw = facts.input_facts.as_deref().context("no loan facts")?;
    no_conflicts(facts, raw)
}

fn no_conflicts(
    facts: &BodyWithBorrowckFacts<'_>,
    raw: &rustc_borrowck::consumers::PoloniusInput,
) -> Result<()> {
    ensure!(
        facts.borrow_set.location_map().is_empty()
            && facts.borrow_set.activation_map().is_empty()
            && raw.loan_issued_at.is_empty()
            && raw.loan_killed_at.is_empty()
            && raw.loan_invalidated_at.is_empty(),
        "unexpected loan or conflict"
    );
    Ok(())
}

pub(in crate::steps) fn read(tcx: TyCtxt<'_>, file: &File, id: LocalDefId) -> Check<Program> {
    lowered::signature(tcx, file, id.to_def_id(), tcx.def_span(id))?;
    let facts = get_body_with_borrowck_facts(tcx, id);
    let b = &facts.body;
    let snippet = file.snippet(file.written(b.span)?);
    let read = || -> Result<Program> {
        use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind as K};
        ensure!(
            !b.is_polymorphic && b.coroutine.is_none(),
            "polymorphic or coroutine"
        );
        ensure!(
            !tokenize(snippet, FrontmatterAllowed::No).any(|t| matches!(
                t.kind,
                K::Pound
                    | K::Bang
                    | K::LineComment { doc_style: Some(_) }
                    | K::BlockComment {
                        doc_style: Some(_),
                        ..
                    }
            )),
            "expanded item"
        );
        let out = outline::read(tcx, file, id)?;
        empty_loans(facts)?;
        let schedule = skeleton::read(tcx, file, b, &out)?;
        runtime::verify(tcx, b, &schedule)?;
        Ok(Program {
            context: out.context,
            syntax: out.syntax,
            names: out.names,
            newlines: out.newlines,
            schedule,
        })
    };
    read().map_err(|error| {
        if std::env::var_os("RUSTVIZ_DEBUG").is_some() {
            eprintln!("while in {}: {error:#}", tcx.def_path_str(id));
        }
        (Reason::Branch, b.span)
    })
}

/// A publication may carry two identically damaged histories. Recover
/// the compiler graph anew, compare every source visit, then require
/// the saved observations and all demand links to be those just read.
pub(in crate::steps) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    r: &crate::steps::Record,
    saved: &Program,
) -> Result<()> {
    let program = lowered::read(tcx, file, r.def)
        .ok()
        .context("missing loop control")?;
    let previous = r.lowered.as_ref().ok().context("missing control graph")?;
    ensure!(
        program.iteration.as_deref() == Some(saved)
            && program
                .normal
                .pair(&previous.normal)
                .is_some_and(|mut pairs| pairs.all(|(a, b)| a == b))
            && program
                .definitions
                .pair(&previous.definitions)
                .is_some_and(|mut pairs| pairs.all(|(a, b)| a == b))
            && program.roots == previous.roots
            && program.result == previous.result
            && program.parameters == previous.parameters
            && program.size == previous.size
            && program.controls == previous.controls
            && program.cleanup == previous.cleanup
            && program.switches.len() == previous.switches.len()
            && program
                .switches
                .iter()
                .all(
                    |(loc, t)| previous.switches.get(loc).is_some_and(|u| t.test == u.test
                        && t.join == u.join
                        && t.then_value() == u.then_value()
                        && t.matching.is_none()
                        && u.matching.is_none())
                ),
        "changed loop inventory"
    );
    let f = r.written.as_ref().ok().context("missing syntax")?;
    let h = r
        .values
        .as_ref()
        .and_then(|h| h.as_ref().ok())
        .context("missing proposals")?;
    let proof = r
        .proof
        .as_ref()
        .and_then(|p| p.as_ref().ok())
        .context("missing replay")?;
    let fresh = crate::steps::replay::check(tcx, file, r.def, f, h, &program)
        .map_err(|why| anyhow::anyhow!("inconsistent with rustc {why:?}"))?;
    for (actual, recorded) in fresh.pair(proof).context("changed loop successors")? {
        ensure!(
            actual.same_piece(recorded),
            "loop evidence differs from rustc"
        );
    }
    Ok(())
}

impl Schedule {
    pub(super) fn ordinary(&self, body: &Body<'_>, loc: Location) -> Vec<(Location, Option<Leg>)> {
        if loc != body.terminator_loc(loc.block) {
            return vec![(loc.successor_within_block(), None)];
        }
        let mut out: Vec<_> = body[loc.block]
            .terminator()
            .successors()
            .filter(|&to| !body[to].is_cleanup)
            .map(|to| {
                (
                    Location {
                        block: to,
                        statement_index: 0,
                    },
                    self.choices.get(&(loc.block, to)).copied(),
                )
            })
            .collect();
        out.sort_by_key(|(_, leg)| *leg);
        out
    }
}
