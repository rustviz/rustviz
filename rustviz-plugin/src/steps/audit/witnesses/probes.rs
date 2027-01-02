//! One inspection can be carried out by several reads of
//! the same place. Check the dates directly on the chosen
//! instructions, including every use of a pointer.
use super::*;
use history::Probe;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{self, Operand, Rvalue, StatementKind as S, TerminatorKind as T};

// At most one decision takes this operand event. The checked
// interval ends past the last empty candidate. No statement
// there defines a named place.
pub(super) fn inspection(proof: &Proof, k: Id) -> Option<[usize; 2]> {
    let h = &proof.observed;
    if !matches!(h.events.get(k)?.action, Load { .. }) {
        return None;
    }
    let n = h.turns.iter().position(|t| {
        t.trial.as_ref().is_some_and(history::Trial::comparisons) && t.input == Input::From(k)
    })?;
    let d = &proof.loans.instructions;
    Some([*d.points.get(k)?, d.switches.get(n)?[1]])
}

pub(super) fn verify(facts: &BodyWithBorrowckFacts<'_>, proof: &Proof) -> Result<()> {
    let d = &proof.loans.instructions;
    let h = &proof.observed;
    if d.path.is_empty()
        || h.turns
            .iter()
            .all(|t| t.trial.as_ref().is_none_or(|trial| !trial.comparisons()))
    {
        return Ok(());
    }
    let body = &facts.body;
    let location = |i: usize| -> Result<mir::Location> {
        let &[block, statement_index] = d.path.get(i).context("missing test instruction")?;
        ensure!(block < body.basic_blocks.len(), "missing test block");
        let block = mir::BasicBlock::from_usize(block);
        ensure!(
            statement_index <= body[block].statements.len(),
            "date outside test block"
        );
        Ok(mir::Location {
            block,
            statement_index,
        })
    };
    let mut dispatches = Vec::new();
    let facts_used = std::cell::OnceCell::new();
    ensure!(d.switches.len() == h.turns.len(), "wrong decision count");
    for (turn, &[first, entry]) in h.turns.iter().zip(&d.switches) {
        ensure!(
            first > 0 && first <= entry && entry < d.path.len(),
            "wrong decision interval"
        );
        let Some(trial) = turn.trial.as_ref().filter(|trial| trial.comparisons()) else {
            dispatches.push(first - 1);
            continue;
        };
        let mut address = None;
        let mut uses = vec![];
        let mut cursor = first - 1;
        let mut start = 0;
        for (n, probe) in trial.tests.iter().enumerate() {
            let keys = matches!(probe, Probe::Keys(_));
            if n > 0 && !keys {
                cursor += 1;
            }
            let pos = location(cursor)?;
            let block = &body[pos.block];
            let T::SwitchInt { discr, targets } = &block.terminator().kind else {
                bail!("no scalar switch")
            };
            ensure!(pos == body.terminator_loc(pos.block), "wrong test date");
            dispatches.push(cursor);
            let read = cursor
                .checked_sub(usize::from(!keys))
                .context("test before entry")?;
            let at = location(read)?;
            ensure!(
                pos.block == at.block
                    && at.statement_index + usize::from(!keys) == pos.statement_index
                    && (n == 0 || at.statement_index == 0),
                "interrupted comparison"
            );
            let p = if keys {
                let Operand::Copy(place) = discr else {
                    bail!("missing key read")
                };
                *place
            } else {
                let Operand::Move(flag) = discr else {
                    bail!("missing bound result")
                };
                let S::Assign(a) = &block.statements[at.statement_index].kind else {
                    bail!("missing comparison")
                };
                let Rvalue::BinaryOp(op, pair) = &a.1 else {
                    bail!("wrong bound operation")
                };
                ensure!(
                    a.0 == *flag
                        && flag
                            .as_local()
                            .is_some_and(|l| !body.local_decls[l].is_user_variable()),
                    "bound not private"
                );
                match (probe, op, &pair.0, &pair.1) {
                    (Probe::Low(_), mir::BinOp::Le, Operand::Constant(_), Operand::Copy(p))
                    | (
                        Probe::High(_),
                        mir::BinOp::Lt | mir::BinOp::Le,
                        Operand::Copy(p),
                        Operand::Constant(_),
                    ) => *p,
                    _ => bail!("wrong bound operands"),
                }
            };
            if n == 0 {
                let before = read.checked_sub(1).context("no mention before test")?;
                let mention = location(before)?;
                ensure!(
                    mention.block == at.block
                        && mention.statement_index + 1 == at.statement_index
                        && matches!(&block.statements[mention.statement_index].kind,
                    S::PlaceMention(q) if **q==p || (q.as_local()==Some(p.local) && p.is_indirect())),
                    "wrong subject mention"
                );
                address = Some(p);
                start = read + 1;
                uses.push(read);
            }
            ensure!(address == Some(p), "different test place");
            uses.push(read + 1);
            cursor += 1;
            let next = location(cursor)?;
            ensure!(
                next.statement_index == 0 && targets.all_targets().contains(&next.block),
                "wrong test successor"
            );
        }
        if turn.arm + 1 < turn.fork.arms.len() {
            let edge = location(cursor)?;
            let b = &body[edge.block];
            ensure!(
                b.statements.is_empty()
                    && matches!(b.terminator().kind,
                T::FalseEdge{real_target,..} if d.path[entry]==[real_target.index(),0]),
                "wrong empty candidate"
            );
            cursor += 1;
        }
        ensure!(cursor == entry, "wrong end of scalar inspection");
        let p = address.context("no probes")?;
        if p.is_indirect() {
            let Input::From(k) = turn.input else {
                bail!("missing test operand")
            };
            let Load { source, .. } = h.events.get(k).context("no test access")?.action else {
                bail!("missing pointer inspection")
            };
            ensure!(
                inspection(proof, k) == Some([start, entry])
                    && d.named.get(&source.slot) == Some(&p.local.index()),
                "wrong pointer or date"
            );
            let observed = d
                .uses
                .get(&p.local.index())
                .context("missing pointer demand")?;
            ensure!(
                observed
                    .iter()
                    .copied()
                    .filter(|&n| start - 1 <= n && n <= entry)
                    .eq(uses.iter().copied()),
                "different test uses"
            );
            let table = facts.location_table.as_ref().context("no locations")?;
            let raw = facts.input_facts.as_ref().context("no use facts")?;
            let used =
                facts_used.get_or_init(|| raw.var_used_at.iter().copied().collect::<BTreeSet<_>>());
            for date in start - 1..=entry {
                let mid = table.mid_index(location(date - 1)?);
                ensure!(
                    uses.contains(&date) == used.contains(&(p.local, mid)),
                    "different compiler demands"
                );
            }
        }
    }
    // Require the actual switch positions, including ordinary
    // decisions before or after this one.
    let mut expected = dispatches.into_iter();
    for i in 0..d.path.len() {
        let at = location(i)?;
        if body.terminator_loc(at.block) == at
            && matches!(body[at.block].terminator().kind, T::SwitchInt { .. })
        {
            ensure!(expected.next() == Some(i), "unpaid switch");
        }
    }
    ensure!(expected.next().is_none(), "extra switch");
    Ok(())
}
