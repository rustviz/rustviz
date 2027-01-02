//! Match each installation to the lifetime edges at that particular
//! compiler instruction. Every assignment to the same binding ends at
//! the same region. The final region alone cannot date the supplier.
mod subscript;
use super::*;
use crate::steps::replay::Source;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::{
    mir::{self, Location, Operand, Rvalue, StatementKind, TerminatorKind},
    ty,
};

fn region(t: ty::Ty<'_>) -> Result<usize> {
    let ty::Ref(r, _, _) = *t.kind() else {
        bail!("missing pointer type")
    };
    let ty::ReVar(v) = r.kind() else {
        bail!("unassigned region")
    };
    Ok(v.as_usize())
}

pub(super) fn verify(
    facts: &BodyWithBorrowckFacts<'_>,
    paths: &crate::steps::Paths<Proof>,
) -> Result<()> {
    if paths
        .iter()
        .all(|p| p.value.loans.instructions.pointers.is_empty() && p.value.loans.flows.is_empty())
    {
        return Ok(());
    }
    let table = facts.location_table.as_ref().context("no location table")?;
    let raw = facts.input_facts.as_ref().context("no input facts")?;
    read_conflicts(facts, paths)?;
    let edges = raw
        .subset_base
        .iter()
        .map(|&(a, b, k)| (a.as_usize(), b.as_usize(), k))
        .collect::<BTreeSet<_>>();
    let universal = raw
        .universal_region
        .iter()
        .map(|r| r.as_usize())
        .collect::<BTreeSet<_>>();
    let body = &facts.body;
    let local = |id: usize| -> Result<usize> {
        ensure!(id < body.local_decls.len(), "invalid pointer local");
        region(body.local_decls[mir::Local::from_usize(id)].ty)
    };
    for walk in paths.iter() {
        let loans = &walk.value.loans;
        let d = &loans.instructions;
        let paths = loans.ordered_paths().context("unmatched pointer paths")?;
        for (p, path) in d.pointers.iter().zip(paths) {
            let &first = path.first().context("empty region path")?;
            let end = local(p.local)?;
            ensure!(path.last() == Some(&end), "wrong path to a reference");
            if let Source::Parameter = p.from {
                let entry = table.start_index(Location {
                    block: mir::START_BLOCK,
                    statement_index: 0,
                });
                ensure!(
                    p.defined == 0
                        && path.len() == 2
                        && universal.contains(&first)
                        && edges.contains(&(first, end, entry))
                        && edges.contains(&(end, first, entry)),
                    "wrong parameter path"
                );
                continue;
            }
            let i = p.defined.checked_sub(1).context("late parameter")?;
            let &[block, statement_index] = d.path.get(i).context("missing pointer date")?;
            ensure!(block < body.basic_blocks.len(), "invalid definition block");
            let at = Location {
                block: mir::BasicBlock::from_usize(block),
                statement_index,
            };
            let b = &body[at.block];
            ensure!(
                statement_index <= b.statements.len(),
                "invalid pointer date"
            );
            let mid = table.mid_index(at);
            let length = match p.from {
                Source::Borrow(Some(_)) | Source::Reborrow(_) | Source::Slice(_) | Source::Conversion(_) => 3,
                Source::Element(_) if b.statements.get(statement_index).is_some_and(|s|
                    matches!(&s.kind,StatementKind::Assign(a) if matches!(a.1,Rvalue::Ref(..))))=>3,
                Source::Local(_) | Source::Literal | Source::Borrow(None) | Source::Saved(_) | Source::Element(_) if first == end => 1,
                _ => 2,
            };
            ensure!(path.len() == length, "wrong path to a reference");
            ensure!(
                path.windows(2).all(|w| edges.contains(&(w[0], w[1], mid))),
                "wrong path to a reference at {at:?}"
            );

            if let Some(s) = b.statements.get(statement_index) {
                let StatementKind::Assign(pair) = &s.kind else {
                    bail!("no assignment")
                };
                ensure!(
                    pair.0.as_local().is_some_and(|l| l.index() == p.local),
                    "wrong assignment target"
                );
                let from = match (p.from, &pair.1) {
                    (
                        Source::Local(l),
                        Rvalue::Use(Operand::Copy(place) | Operand::Move(place)),
                    ) if place.as_local().is_some_and(|v| v.index() == l) => local(l)?,
                    (Source::Literal, Rvalue::Use(Operand::Constant(c))) => region(c.const_.ty())?,
                    (Source::Element(l), operation) => {
                        // Read the inner region at the dereference.
                        // A second dereference reborrows that address.
                        let source = body
                            .local_decls
                            .get(mir::Local::from_usize(l))
                            .context("missing index local")?;
                        let ty::Ref(_, inner, mir::Mutability::Not) = *source.ty.kind() else {
                            bail!("missing element address")
                        };
                        use mir::ProjectionElem::Deref;
                        match operation {
                            Rvalue::Use(Operand::Copy(p))
                                if p.local.index() == l
                                    && matches!(p.projection.as_ref(), [Deref]) => {}
                            Rvalue::Ref(v, mir::BorrowKind::Shared, p)
                                if p.local.index() == l
                                    && matches!(p.projection.as_ref(), [Deref, Deref]) =>
                            {
                                let ty::ReVar(r) = v.kind() else {
                                    bail!("missing reborrow of an element")
                                };
                                ensure!(
                                    path.get(1) == Some(&r.as_usize()),
                                    "wrong path to an element"
                                );
                            }
                            _ => bail!("wrong read of an element"),
                        }
                        region(inner)?
                    }
                    (Source::Saved(l), Rvalue::Ref(r, _, place))
                        if place.as_local().is_some_and(|p| p.index() == l)
                            && body.local_decls[place.local].ty.is_ref() =>
                    {
                        let ty::ReVar(v) = r.kind() else {
                            bail!("missing outer region")
                        };
                        v.as_usize()
                    }
                    (Source::Borrow(None), Rvalue::Ref(r, _, place))
                        if place.projection.is_empty() =>
                    {
                        let ty::ReVar(v) = r.kind() else {
                            bail!("missing issue region")
                        };
                        v.as_usize()
                    }
                    (Source::Borrow(Some(l)) | Source::Reborrow(l), Rvalue::Ref(r, _, place))
                        if !place.projection.is_empty() && place.local.index() == l =>
                    {
                        let ty::ReVar(v) = r.kind() else {
                            bail!("missing reborrow region")
                        };
                        ensure!(
                            path.get(1) == Some(&v.as_usize()),
                            "wrong path to a reference"
                        );
                        local(l)?
                    }
                    _ => bail!("wrong pointer instruction"),
                };
                ensure!(first == from, "wrong path to a reference");
            } else {
                let TerminatorKind::Call {
                    destination, args, ..
                } = &b.terminator().kind
                else {
                    bail!("not a result supplier")
                };
                ensure!(
                    statement_index == b.statements.len()
                        && destination.as_local().is_some_and(|l| l.index() == p.local),
                    "wrong result target"
                );
                let from = match p.from {
                    Source::Conversion(l) | Source::Slice(l) => {
                        let ty::Ref(_, inner, _) = *body.local_decls[destination.local].ty.kind()
                        else {
                            bail!("missing view type")
                        };
                        ensure!(
                            matches!(p.from, Source::Slice(_)) == inner.is_slice(),
                            "wrong kind of conversion"
                        );
                        ensure!(
                            matches!(args.as_ref(), [arg] if arg.node.place().and_then(|p| p.as_local()).is_some_and(|v| v.index()==l)),
                            "wrong input of conversion"
                        );
                        local(l)?
                    }
                    Source::Call => {
                        let mut calls = loans
                            .instances
                            .iter()
                            .filter(|a| d.points.get(a.call) == Some(&p.defined));
                        let output = calls
                            .next()
                            .and_then(|a| a.result)
                            .context("missing result region")?;
                        ensure!(calls.next().is_none(), "ambiguous call result");
                        output
                    }
                    _ => bail!("wrong source of result"),
                };
                ensure!(first == from, "wrong path to a reference");
            }
        }
    }
    Ok(())
}

// A condition may test the result of a read much later. A second
// read of the same place can even have its own conflicting fact.
// From the reserve of each exclusive loan, require the first
// incompatible access on this path at the cited instruction.
fn read_conflicts(
    facts: &BodyWithBorrowckFacts<'_>,
    paths: &crate::steps::Paths<Proof>,
) -> Result<()> {
    let table = facts.location_table.as_ref().context("no location table")?;
    let raw = facts.input_facts.as_ref().context("no input facts")?;
    let conflicts = std::cell::OnceCell::new();
    let location = |[block, statement_index]: [usize; 2]| -> Result<Location> {
        ensure!(block < facts.body.basic_blocks.len(), "missing read block");
        let block = mir::BasicBlock::from_usize(block);
        ensure!(
            statement_index <= facts.body[block].statements.len(),
            "invalid read date"
        );
        Ok(Location {
            block,
            statement_index,
        })
    };
    for path in paths.iter() {
        let proof = &path.value;
        let d = &proof.loans.instructions;
        let mut checked = BTreeSet::new();
        for r in proof.observed.shared.references.values() {
            for &(issue, loss) in &r.conflicts {
                let Loss::Read(k) = loss else { continue };
                if !checked.insert((issue, k)) {
                    continue;
                }
                let start = *d.points.get(issue).context("missing issue date")?;
                let end = *d.points.get(k).context("missing read date")?;
                let reserve = proof
                    .loans
                    .issues
                    .get(&issue)
                    .context("missing issue")?
                    .reserve;
                ensure!(
                    start > 0
                        && d.path.get(start - 1) == Some(&reserve)
                        && start < end
                        && end <= d.path.len(),
                    "invalid read interval"
                );
                let index = facts
                    .borrow_set
                    .location_map()
                    .get_index_of(&location(reserve)?)
                    .context("no loan at reserve")?;
                let hits = conflicts.get_or_init(|| {
                    raw.loan_invalidated_at
                        .iter()
                        .map(|&(p, l)| (l.as_usize(), p))
                        .collect::<BTreeSet<_>>()
                });
                let mut found = Vec::new();
                let (_, loan) = facts
                    .borrow_set
                    .location_map()
                    .get_index(index)
                    .context("missing loan at read")?;
                let from = match loan.activation_location() {
                    rustc_borrowck::consumers::TwoPhaseActivation::ActivatedAt(activation) => {
                        let pos = d.path[start..end]
                            .iter()
                            .position(|&site| {
                                site == [activation.block.index(), activation.statement_index]
                            })
                            .context("activation missing before conflict")?;
                        start + pos + 1
                    }
                    _ => start,
                };
                for point in &d.path[from..end] {
                    let loc = location(*point)?;
                    if hits.contains(&(index, table.start_index(loc))) {
                        found.push(loc);
                    }
                }
                let last = location(d.path[end - 1])?;
                let indexed = matches!(
                    proof.observed.events.get(k).map(|e| &e.action),
                    Some(Load { index: Some(_), .. })
                );
                ensure!(
                    found.last() == Some(&last) && found.len() == 1 + usize::from(indexed),
                    "wrong first compiler conflict at read"
                );
                if indexed {
                    let (_, data) = facts
                        .borrow_set
                        .location_map()
                        .get_index(index)
                        .context("missing borrowed slice")?;
                    subscript::check(&facts.body, data.borrowed_place(), found[0], last)?;
                }
            }
        }
    }
    Ok(())
}
