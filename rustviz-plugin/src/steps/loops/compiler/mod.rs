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

mod coverage;
mod edits;
mod outline;
mod places;
mod replay;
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
    pub size: lowered::Size,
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

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(in crate::steps) struct Proof {
    pub observed: History,
    pub cuts: Vec<(Point, usize, usize)>,
    pub checked_locations: usize,
    pub runtime_pairs: usize,
    pub loans: usize,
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
    let (mut size, _) = lowered::size(facts, snippet.lines().count())?;
    size.ways = 2;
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
        Ok(Program {
            context: out.context,
            syntax: out.syntax,
            names: out.names,
            newlines: out.newlines,
            schedule,
            size,
        })
    };
    read().map_err(|error| {
        if std::env::var_os("RUSTVIZ_DEBUG").is_some() {
            eprintln!("while in {}: {error:#}", tcx.def_path_str(id));
        }
        (Reason::Branch, b.span)
    })
}

pub(super) fn check(
    tcx: TyCtxt<'_>,
    file: &File,
    def: LocalDefId,
    f: &Function,
    syntax: &Syntax,
    proposed: &History,
    program: &Program,
) -> Result<Proof> {
    let facts = get_body_with_borrowck_facts(tcx, def);
    empty_loans(facts)?;
    let b = &facts.body;
    let schedule = &program.schedule;
    let ports = replay::walk(b, program)?;
    let checked_locations = places::verify(tcx, b, program, &ports)?;
    let runtime_pairs = runtime::verify(tcx, b, schedule)?;
    let questions = edits::questions(b, program, &ports)?;
    let observed = History {
        ports,
        questions,
        newlines: program.newlines.clone(),
    };
    let cuts = schedule
        .cuts
        .iter()
        .map(|(loc, p)| (*p, loc.block.index(), loc.statement_index))
        .collect();
    ensure!(program.agrees(f, syntax), "inconsistent cyclic inventory");
    compare(file, &program.syntax, proposed, &observed)?;
    Ok(Proof {
        observed,
        cuts,
        checked_locations,
        runtime_pairs,
        loans: 0,
    })
}

// Publication may receive two equally damaged histories. Rebuild the
// schedule and the observations from rustc before trusting either.
pub(in crate::steps) fn inspect(
    tcx: TyCtxt<'_>,
    file: &File,
    r: &crate::steps::Record,
    saved: &Program,
) -> Result<()> {
    let current = read(tcx, file, r.def)
        .ok()
        .context("missing compiler graph")?;
    ensure!(saved == &current, "changed loop schedule");
    let f = r
        .written
        .as_ref()
        .ok()
        .context("missing written function")?;
    let syntax = f.iteration.as_ref().context("missing loop")?;
    let evidence = r.iteration.as_ref().context("missing loop history")?;
    let h = evidence.values.as_ref().ok().context("missing proposals")?;
    let actual = check(tcx, file, r.def, f, syntax, h, &current)?;
    ensure!(
        evidence.proof.as_ref().and_then(|p| p.as_ref().ok()) == Some(&actual),
        "loop history differs from rustc"
    );
    Ok(())
}

fn compare(file: &File, s: &Syntax, written: &History, actual: &History) -> Result<()> {
    // The byte census is independent of both lists. Dropping a
    // detached terminator's question from both is still a failure.
    for h in [written, actual] {
        coverage::check(file, s, h)?;
        let mut seen = BTreeMap::new();
        for port in &h.ports {
            ensure!(seen.insert(&port.here, port).is_none(), "duplicate arrival");
        }
        let root = h.ports.first().context("empty graph")?;
        ensure!(
            root.here.at == Point::Before && root.here.arrival == Arrival::Entry && root.rank == 0,
            "missing entry"
        );
        let mut queue = VecDeque::from([(&root.here, 0)]);
        let mut reached = BTreeSet::new();
        while let Some((here, rank)) = queue.pop_front() {
            if !reached.insert(here) {
                continue;
            }
            let port = seen.get(here).context("absent successor")?;
            ensure!(port.rank == rank, "unjustified rank");
            for next in port.outgoing.iter().filter_map(|e| e.next.as_ref()) {
                queue.push_back((next, rank + 1));
            }
        }
        ensure!(seen.len() == reached.len(), "self-supporting row");
    }
    // Both descriptions are sorted by the whole visit key. Comparing
    // every pair including its targets compares all finite prefixes.
    ensure!(
        written.ports == actual.ports,
        "visit, order, link or continuation differs"
    );
    ensure!(
        written.newlines == actual.newlines,
        "wrong break or completion"
    );
    ensure!(
        written.questions == actual.questions,
        "edit verdict or first failure differs: {:?} vs {:?}",
        written.questions,
        actual.questions
    );
    Ok(())
}
