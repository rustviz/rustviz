//! Which assignment supplied this pointer? Which borrow is live?
//! When would extending it first conflict? These have different
//! witnesses, even for an unused binding.
use super::*;
use rustc_borrowck::consumers::{Borrows, TwoPhaseActivation};
use rustc_mir_dataflow::Analysis;

#[derive(Serialize)]
pub(in crate::steps) struct Issue {
    pub index: usize,
    pub slot: Slot,
    pub region: usize,
    pub reserve: [usize; 2],
    pub end: [usize; 2],
}

pub(super) struct Evidence {
    pub issues: Vec<Issue>,
    pub loans: BTreeMap<Slot, Loan>,
    pub receipts: Vec<Receipt>,
    pub live: BTreeMap<usize, BTreeSet<Slot>>,
}

fn location(l: Location) -> [usize; 2] {
    [l.block.index(), l.statement_index]
}

pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, facts: &Facts<'tcx>, p: &Program) -> Result<Evidence> {
    let b = &facts.body;
    let input = facts.input_facts.as_ref().context("borrow facts")?;
    let table = facts.location_table.as_ref().context("loan locations")?;
    let map = facts.borrow_set.location_map();
    let mut receipts: Vec<Receipt> = vec![];
    let mut loans = BTreeMap::<Slot, Loan>::new();
    let mut issues = vec![];
    let mut uses = BTreeSet::new();
    let mut origins = BTreeSet::new();
    let mut constraints = BTreeSet::new();
    let mut by_index = BTreeMap::new();
    let region = |l: Local| -> Result<_> {
        let ty::Ref(r, _, _) = *b.local_decls[l].ty.kind() else {
            bail!("reference")
        };
        let ty::ReVar(v) = r.kind() else {
            bail!("region")
        };
        Ok(v)
    };
    for (i, &step) in p.assignments.iter().enumerate() {
        let loc = p.path[step];
        let S::Assign(pair) = &b[loc.block].statements[loc.statement_index].kind else {
            bail!("receipt")
        };
        let into = p.slot(pair.0.local)?;
        ensure!(into == i + 1, "receipt order");
        let mid = table.mid_index(loc);
        let (mode, from, issue, field, source) = match pair.1 {
            Rvalue::Ref(r, kind, place) => {
                let ty::ReVar(v) = r.kind() else {
                    bail!("issue region")
                };
                let (index, _, actual) = map.get_full(&loc).context("borrow set")?;
                ensure!(
                    actual.kind() == kind
                        && kind == mir::BorrowKind::Shared
                        && actual.borrowed_place() == place
                        && actual.assigned_place() == pair.0
                        && actual.region() == v
                        && actual.reserve_location() == loc
                        && matches!(
                            actual.activation_location(),
                            TwoPhaseActivation::NotTwoPhase
                        )
                        && input
                            .loan_issued_at
                            .iter()
                            .any(|&(q, k, m)| q.as_usize() == v.as_usize()
                                && k.as_usize() == index
                                && m == mid),
                    "borrow issue"
                );
                let field = projection(tcx, b, place)?;
                by_index.insert(index, into);
                issues.push(Issue {
                    index,
                    slot: into,
                    region: v.as_usize(),
                    reserve: location(loc),
                    end: [0, 0],
                });
                loans.insert(
                    into,
                    Loan {
                        field,
                        holders: vec![],
                        last: 0,
                        loss: None,
                    },
                );
                (
                    Mode::Borrow,
                    Place::Field(field),
                    Some(into),
                    field,
                    Some(v),
                )
            }
            Rvalue::Use(Operand::Copy(src)) => {
                uses.insert((src.local, mid));
                let slot = p.slot(src.local)?;
                let r = receipts
                    .get(slot.checked_sub(1).context("copy of input")?)
                    .context("copy before definition")?;
                let issue = r.issue.context("copied non-pointer")?;
                (
                    Mode::Copy,
                    Place::Root(slot),
                    Some(issue),
                    r.field,
                    Some(region(src.local)?),
                )
            }
            Rvalue::Use(Operand::Move(src)) => {
                let k = projection(tcx, b, src)?;
                (Mode::Move, Place::Field(k), None, k, None)
            }
            _ => bail!("unexpected receipt"),
        };
        if let Some(v) = source {
            let dest = region(pair.0.local)?;
            origins.insert((pair.0.local, dest));
            constraints.insert((v, dest, mid));
            let inspection = p.path[p.cuts[into] - 1];
            uses.insert((pair.0.local, table.mid_index(inspection)));
        }
        receipts.push(Receipt {
            mode,
            from,
            issue,
            into,
            field,
        });
    }
    ensure!(
        map.len() == issues.len()
            && input.loan_issued_at.len() == issues.len()
            && facts.borrow_set.activation_map().is_empty(),
        "unaccounted loan"
    );
    ensure!(
        uses == input
            .var_used_at
            .iter()
            .copied()
            .filter(|(l, _)| b.local_decls[*l].ty.is_ref())
            .collect()
            && origins
                == input
                    .use_of_var_derefs_origin
                    .iter()
                    .map(|&(l, v)| (l, ty::RegionVid::from_usize(v.as_usize())))
                    .collect()
            && input.drop_of_var_derefs_origin.is_empty(),
        "reference demands"
    );
    ensure!(
        constraints
            == input
                .subset_base
                .iter()
                .map(|&(r, s, k)| (
                    ty::RegionVid::from_usize(r.as_usize()),
                    ty::RegionVid::from_usize(s.as_usize()),
                    k
                ))
                .collect(),
        "outlives edges"
    );

    // Prove absence of additional suppliers over rustc's full graph.
    let graph = facts.region_inference_context.constraint_sccs();
    let scc = |r: ty::RegionVid| graph.scc_indices()[r];
    let mut ancestry = vec![BTreeSet::new(); graph.num_sccs()];
    for &(r, k, _) in &input.loan_issued_at {
        ancestry[scc(ty::RegionVid::from_usize(r.as_usize())).as_usize()]
            .insert(by_index[&k.as_usize()]);
    }
    for (r, t, _) in constraints {
        ensure!(
            scc(r) == scc(t) || graph.successors(scc(r)).contains(&scc(t)),
            "foreign constraint"
        );
    }
    for a in graph.all_sccs().collect::<Vec<_>>().into_iter().rev() {
        let incoming = ancestry[a.as_usize()].clone();
        for &z in graph.successors(a) {
            ancestry[z.as_usize()].extend(incoming.iter().copied());
        }
    }
    for &r in &input.universal_region {
        ensure!(
            ancestry[scc(ty::RegionVid::from_usize(r.as_usize())).as_usize()].is_empty(),
            "escape"
        );
    }
    for (l, v) in origins {
        let slot = p.slot(l)?;
        let who = receipts[slot - 1].issue.context("missing issue")?;
        ensure!(
            ancestry[scc(v).as_usize()].iter().copied().eq([who]),
            "mixed origins"
        );
        loans
            .get_mut(&who)
            .context("reference tree")?
            .holders
            .push(slot);
    }
    for loan in loans.values_mut() {
        loan.holders.sort_unstable();
    }

    let mut cursor = Borrows::new(tcx, b, &facts.region_inference_context, &facts.borrow_set)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut previous = BTreeSet::new();
    let mut live = BTreeMap::new();
    let invalidations: BTreeSet<_> = input
        .loan_invalidated_at
        .iter()
        .map(|&(at, k)| (at, k.as_usize()))
        .collect();
    for (step, &loc) in p.path.iter().enumerate() {
        cursor.seek_before_primary_effect(loc);
        let before: BTreeSet<_> = cursor.get().iter().map(|k| k.as_usize()).collect();
        ensure!(before.is_subset(&previous), "unexplained issue");
        for index in previous.difference(&before) {
            let id = by_index[index];
            let last = p
                .cuts
                .binary_search(&step)
                .map_err(|_| anyhow::anyhow!("end between statements"))?;
            let loan = loans.get_mut(&id).context("missing release")?;
            ensure!(
                loan.last == 0 && loan.holders.last() == Some(&last),
                "last inspection"
            );
            loan.last = last;
            let issue = issues
                .iter_mut()
                .find(|a| a.slot == id)
                .context("unmatched loan")?;
            issue.end = location(p.path[step - 1]);
        }
        if let Ok(cut) = p.cuts.binary_search(&step) {
            live.insert(cut, before.iter().map(|k| by_index[k]).collect());
        }
        if let Ok(pos) = p.assignments.binary_search(&step) {
            let access = &receipts[pos];
            for &(_, index) in invalidations
                .range((table.start_index(loc), 0)..=(table.start_index(loc), usize::MAX))
            {
                let key = by_index[&index];
                if key < access.into {
                    let loan = loans.get_mut(&key).context("conflict with unknown loan")?;
                    ensure!(
                        access.mode == Mode::Move
                            && access.field == loan.field
                            && loan.loss.replace(access.into).is_none(),
                        "wrong conflict"
                    );
                }
            }
        }
        let mut expected = before;
        if let Some((k, _, _)) = map.get_full(&loc) {
            expected.insert(k);
        }
        cursor.seek_after_primary_effect(loc);
        previous = cursor.get().iter().map(|k| k.as_usize()).collect();
        ensure!(previous == expected, "loan generation or kill");
    }
    ensure!(
        previous.is_empty() && loans.values().all(|l| l.last != 0),
        "unfinished borrow"
    );
    Ok(Evidence {
        issues,
        loans,
        receipts,
        live,
    })
}
