//! The control detail added by while. Common MIR readers own all
//! ordinary instructions, drops, named places and borrow facts.
use super::*;
use crate::steps::{lowered, written::Function, Check, LocalDefId, Reason};
use anyhow::{bail, ensure, Context, Result};
use rustc_middle::mir::{
    self, BasicBlock, Body, Operand, Rvalue, StatementKind as S, TerminatorKind as T,
};
use rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts;

pub(in crate::steps) mod construction;
mod forever;
pub(in crate::steps) mod items;
mod leaving;
mod outline;
pub(in crate::steps) use outline::candidate;
#[cfg(test)]
mod tests;

#[derive(PartialEq, Eq, Serialize)]
pub(in crate::steps) struct Program {
    pub syntax: Syntax,
    #[serde(skip)]
    pub(in crate::steps) items: Option<items::Protocol>,
    #[serde(skip)]
    head: BasicBlock,
    #[serde(skip)]
    cut: BasicBlock,
    #[serde(skip)]
    crossings: construction::Crossings,
    #[serde(skip)]
    pub(in crate::steps) jumps: std::collections::BTreeMap<mir::Location, Site>,
    #[serde(skip)]
    pub(in crate::steps) continues: std::collections::BTreeMap<(mir::Location, usize), Site>,
    #[serde(skip)]
    back: BTreeSet<BasicBlock>,
    #[serde(skip)]
    context: rustc_span::SyntaxContext,
    #[serde(skip)]
    pub(in crate::steps) storage: Option<(mir::Location, mir::Local)>,
}

impl Program {
    pub(in crate::steps) fn generated(&self, at: rustc_span::Span) -> bool {
        at.ctxt() == self.context && at.from_expansion()
    }

    pub(in crate::steps) fn control(&self) -> BasicBlock {
        self.head
    }
    pub(in crate::steps) fn header(&self) -> BasicBlock {
        self.cut
    }
    pub(in crate::steps) fn repeats(&self) -> bool {
        !self.back.is_empty()
    }

    pub(in crate::steps) fn edge(&self, from: BasicBlock, to: BasicBlock) -> Option<Leg> {
        (to == self.cut).then_some(if self.back.contains(&from) {
            Leg::Back
        } else {
            Leg::Entry
        })
    }

    pub(in crate::steps) fn agrees(&self, f: &Function, s: &Syntax) -> bool {
        &self.syntax == s && s.outer == f.body.block
    }
}

fn graph<'t>(
    tcx: TyCtxt<'t>,
    file: &File,
    b: &Body<'t>,
    syntax: Syntax,
    context: rustc_span::SyntaxContext,
) -> Result<Program> {
    // Before optimization rustc preserves the test token on the
    // SwitchInt and gives the loop its own empty FalseUnwind block.
    // Check every incoming goto, including the real target of the
    // synthetic break on the false side through the ordinary walk.
    let mut headers = b.basic_blocks.iter_enumerated().filter_map(|(id, row)| {
        matches!(row.terminator().kind, T::FalseUnwind { .. }).then_some(id)
    });
    let head = headers.next().context("no header")?;
    let at_loop = |span| {
        file.site(span).is_some_and(|site| {
            syntax.expression.start <= site.start
                && site.start <= syntax.keyword.start
                && syntax.body.end <= site.end
                && site.end <= syntax.expression.end
        })
    };
    ensure!(
        headers.next().is_none()
            && !b[head].is_cleanup
            && at_loop(b[head].terminator().source_info.span),
        "header"
    );
    let mut back = BTreeSet::new();
    let mut forward = vec![];
    let mut reached = false;
    for &id in b.basic_blocks.reverse_postorder() {
        reached |= id == head;
        let t = b[id].terminator();
        if t.successors().any(|next| next == head) {
            ensure!(!b[id].is_cleanup, "incoming edge");
            if reached {
                ensure!(
                    (matches!(t.kind,T::Goto{target} if target==head)
                        && (at_loop(t.source_info.span) || syntax.has_jumps()))
                        || (!syntax.continues.is_empty()
                            && (matches!(t.kind, T::FalseEdge { .. } | T::SwitchInt { .. })
                                || matches!(t.kind, T::FalseUnwind{real_target,..} if id == head && real_target == head))),
                    "return to header"
                );
                back.insert(id);
            } else {
                forward.push(id);
            }
        }
    }
    // A sole visit permits SimplifyCfg to fold the header into
    // the prefix. In that case the edge *out* of FalseUnwind is
    // the first cut, even at START_BLOCK.
    let cut = if back.is_empty() {
        ensure!(!syntax.breaks.is_empty(), "missing return edge");
        let T::FalseUnwind { real_target, .. } = b[head].terminator().kind else {
            bail!("header")
        };
        ensure!(
            b.basic_blocks.predecessors()[real_target].as_slice() == [head],
            "second entry"
        );
        real_target
    } else {
        ensure!(
            forward.len() == 1 && b[head].statements.is_empty(),
            "missing entry"
        );
        let enter = b[forward[0]].terminator();
        ensure!(
            matches!(enter.kind,T::Goto{target} if target==head) && at_loop(enter.source_info.span),
            "entering edge"
        );
        head
    };
    let storage = if syntax.diverges() {
        forever::storage(file, b, &syntax, forward[0])?
    } else {
        None
    };
    let items = syntax
        .items
        .map(|s| items::read(tcx, file, b, head, context, &syntax, s))
        .transpose()?;
    let p = Program {
        items,
        syntax,
        storage,
        context,
        head,
        cut,
        crossings: Default::default(),
        jumps: Default::default(),
        continues: Default::default(),
        back,
    };
    // A for expression has its own checked receiver, dispatch,
    // projections and unit destinations. All body instructions
    // still go through the same ordinary readers.
    if p.items.is_some() {
        return Ok(p);
    }
    // Only the trailing unit result and storage for compiler
    // temporaries can disappear from the common statement walk.
    let mut exits = 0;
    for row in b.basic_blocks.iter() {
        for s in &row.statements {
            if !p.generated(s.source_info.span) {
                continue;
            }
            let private =
                |l: mir::Local| l.index() > b.arg_count && !b.local_decls[l].is_user_variable();
            match &s.kind {
                S::StorageLive(l)
                    if private(*l)
                        && p.generated(b.local_decls[*l].source_info.span)
                        && b.local_decls[*l].ty.is_unit() => {}
                S::StorageDead(l) if private(*l) => (),
                S::Assign(a)
                    if matches!(&a.1,Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit())
                        && a.0.as_local().is_some_and(|l| {
                            (l == mir::RETURN_PLACE || private(l)) && b.local_decls[l].ty.is_unit()
                        }) =>
                {
                    exits += 1
                }
                _ => bail!("unexpected effect in generated code"),
            }
        }
    }
    ensure!(exits == usize::from(p.syntax.test.is_some()), "unit exit");
    Ok(p)
}

pub(in crate::steps) fn read(tcx: TyCtxt<'_>, file: &File, id: LocalDefId) -> Check<Program> {
    let b = &get_body_with_borrowck_facts(tcx, id).body;
    let mut reason = Reason::Branch;
    let mut read = || -> Result<Program> {
        let (syntax, context) = outline::read(tcx, file, id)?;
        let mut p = graph(tcx, file, b, syntax, context)?;
        if p.syntax.has_jumps() {
            // Missing evidence after establishing the graph and
            // the typed jump must prevent publication.
            reason = Reason::MissingFacts;
            leaving::conversions(tcx, id, b, p.syntax.diverges().then_some((file, &p.syntax)))?;
            p.validate_jumps(file, id, b)?;
        }
        Ok(p)
    };
    read().map_err(|error| {
        if std::env::var_os("RUSTVIZ_DEBUG").is_some() {
            eprintln!("while in {}: {error:#}", tcx.def_path_str(id));
        }
        (reason, b.span)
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
                        && t.matching == u.matching)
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
    let origins: BTreeSet<_> = fresh
        .iter()
        .filter_map(|path| path.value.observed.piece.as_ref()?.departure)
        .map(|d| (d.site.start, d.site.end))
        .collect();
    let expected: BTreeSet<_> = saved
        .jumps
        .values()
        .chain(saved.continues.values())
        .map(|site| (site.start, site.end))
        .collect();
    ensure!(origins == expected, "missing visit at a reachable transfer");
    for (actual, recorded) in fresh.pair(proof).context("changed loop successors")? {
        ensure!(
            actual.same_piece(recorded),
            "loop evidence differs from rustc"
        );
    }
    Ok(())
}
