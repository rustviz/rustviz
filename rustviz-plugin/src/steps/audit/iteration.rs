//! What the page owes for a cyclic member. A complete path to Return
//! is no longer a unit of work. Charge transitions and questions on
//! every arrival, including multiple spellings of the same question.
use super::*;
use crate::steps::{
    loops::{compiler, Boundary, History, Point},
    Code,
};

pub(super) fn proof(r: &Record) -> Option<&compiler::Proof> {
    r.iteration.as_ref()?.proof.as_ref()?.as_ref().ok()
}

pub(super) fn member(r: &Record) -> Result<Member<'_>> {
    let f = r.written.as_ref().ok().context("missing cyclic function")?;
    let Ok(Code::Loop(program)) = &r.lowered else {
        bail!("missing loop program")
    };
    let p = proof(r).context("unverified loop")?;
    let syntax = f.iteration.as_ref().context("missing written loop")?;
    ensure!(
        program.agrees(f, syntax)
            && p.loans == 0
            && p.observed.newlines == program.newlines
            && r.iteration.as_ref().and_then(|h| h.values.as_ref().ok()) == Some(&p.observed)
            && r.proof.is_none()
            && r.values.is_none(),
        "changed loop evidence"
    );
    Ok(Member {
        owner: r.owner,
        top: r.heading.first,
        f,
        iteration: Some((program, p)),
        visits: vec![],
        reads_through: vec![],
        required_reads: BTreeMap::new(),
        end_order: BTreeMap::new(),
        contracts: vec![],
        forks: BTreeMap::new(),
    })
}

pub(super) fn work(h: &History) -> usize {
    let steps = h
        .ports
        .iter()
        .fold(0usize, |n, p| n.saturating_add(p.outgoing.len()));
    h.newlines.iter().fold(steps, |n, line| {
        let Boundary::Gap(at) = line.at else { return n };
        let Some(q) = h.questions.iter().find(|q| q.at == at) else {
            return usize::MAX;
        };
        q.cases
            .iter()
            .fold(n.saturating_add(q.failures.len()), |count, c| {
                count.saturating_add(c.slots.len())
            })
    })
}

// Count independently from the source. One entry, then per arrival
// both outcomes, each action, the back edge and the ordinary close.
pub(super) fn price(r: &Record) -> Result<usize> {
    let f = r.written.as_ref().ok().context("missing function")?;
    let s = f.iteration.as_ref().context("missing loop")?;
    let h = r
        .iteration
        .as_ref()
        .and_then(|e| e.values.as_ref().ok())
        .context("missing values")?;
    let mut total = (s.actions.len() + 4) * 2 + 1;
    for line in &h.newlines {
        if let Boundary::Gap(at) = line.at {
            let q = h
                .questions
                .iter()
                .find(|q| q.at == at)
                .context("missing loop question")?;
            let ways = if at == Point::Before { 1 } else { 2 };
            ensure!(q.cases.len() == ways, "missing arrival at a break");
            total = total
                .saturating_add(f.bindings.len().saturating_mul(ways))
                .saturating_add(q.failures.len());
        }
    }
    ensure!(
        proof(r).is_some_and(|p| work(&p.observed) == total),
        "different loop budgets"
    );
    Ok(total)
}
