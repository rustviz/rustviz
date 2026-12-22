//! At a dot for a whole assignment, separate the old destination,
//! the destructor (if retained), and the value installed on return.
//! rustc may emit the drop at a different source span from the store.
use super::*;

#[derive(Serialize)]
pub(in super::super) struct Overwrite {
    #[serde(serialize_with = "location")]
    drop: Location,
    #[serde(serialize_with = "location")]
    store: Location,
    base: PlaceId,
    #[serde(serialize_with = "locations")]
    earlier: Vec<Location>,
}

fn point(p: &Proven) -> Option<Location> {
    match p.domain.witness {
        MarkWitness::Point(Cut::At(at)) => Some(at),
        // A referent write can also be certified on the immediate
        // edge out of its statement. Never take a distant successor.
        MarkWitness::Edge(at, next)
            if matches!(p.fact(), Fact::WriteThrough { .. })
                && at.successor_within_block() == next =>
        {
            Some(at)
        }
        _ => None,
    }
}

fn destination(p: &Proven) -> Option<&Named> {
    match p.fact() {
        Fact::Store { dest, .. } | Fact::WriteThrough { dest, .. } => Some(dest),
        _ => None,
    }
}

impl Compiler<'_, '_> {
    fn overwrite(&self, p: &Proven) -> Option<Overwrite> {
        let at = point(p)?;
        let (drop, subject) = match p.fact() {
            Fact::Drop {
                place,
                temporary: false,
                exit: None,
                ..
            } => (at, &place.id),
            _ => {
                let name = destination(p)?;
                let &[prev] = self.prev.get(&at)?.as_slice() else {
                    return None;
                };
                (prev, &name.id)
            }
        };
        let TerminatorKind::Drop {
            place,
            target,
            replace: true,
            ..
        } = self.term(drop)?
        else {
            return None;
        };
        let store = target.start_location();
        let (dest, _) = self.assignment(store)?;
        let base = PlaceId::new(self.tcx, *place);
        // Field projection types include borrow-checker region
        // variables. Compare every projection, and every type after
        // erasing regions. A fresh region at the store is expected
        // when its new occupant borrows a different value.
        let erase = |ty| self.tcx.erase_and_anonymize_regions(ty);
        if (at != drop && at != store)
            || PlaceId::new(self.tcx, *dest) != base
            || erase(place.ty(self.mir, self.tcx).ty) != erase(dest.ty(self.mir, self.tcx).ty)
            || !place
                .projection
                .iter()
                .zip(dest.projection.iter())
                .all(|(p, q)| match (p, q) {
                    (ProjectionElem::Field(_, a), ProjectionElem::Field(_, b)) => {
                        erase(a) == erase(b)
                    }
                    _ => p == q,
                })
            || !base.contains(subject)
            || self.mir[drop.block].is_cleanup
            || self.run(drop, store) != Some(1)
        {
            return None;
        }
        Some(Overwrite {
            drop,
            store,
            base,
            earlier: vec![],
        })
    }

    pub(super) fn check_overwrites(&self, proofs: &mut [Proven]) {
        let mut candidates = BTreeMap::<_, BTreeSet<_>>::new();
        for p in proofs.iter() {
            if let Some(dest) = destination(p) {
                if let Some(at) = point(p) {
                    candidates.entry(&dest.id).or_default().insert(at);
                }
            } else if let Fact::Consumed { source, .. } = p.fact() {
                if let Some(at) = point(p) {
                    candidates.entry(&source.id).or_default().insert(at);
                }
            }
        }
        let links = proofs
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let mut edge = self.overwrite(p)?;
                if let Some(points) = candidates.get(&edge.base) {
                    for &earlier in points {
                        if earlier != edge.store
                            && self.run(earlier, edge.drop).is_some()
                            && self.run(edge.store, earlier).is_none()
                        {
                            edge.earlier.push(earlier);
                        }
                    }
                }
                Some((i, edge))
            })
            .collect::<Vec<_>>();
        for (i, edge) in links {
            proofs[i].execution.overwrite = Some(Box::new(edge));
        }
    }
}

fn fits(p: &Proven) -> bool {
    let (a, b) = templates::render(p);
    a.split_whitespace().count() <= 25 && b.split_whitespace().count() <= 25
}

// Different arms can write to the same slot. Number only a single
// unbroken chain, and only when both writes are on this very mark.
// Earlier moves and operand handoffs keep their own witness and
// occur before the first store that consumes the staged input.
fn sequence(lines: &mut [Proven], group: &[usize], slots: &[usize]) {
    let mut chain = vec![];
    for &i in slots {
        let p = &lines[i];
        let edge = p.execution.overwrite.as_ref().unwrap();
        if p.arm().is_some()
            || p.cue().is_some()
            || p.capture().is_some()
            || p.execution.poll.is_some()
            || p.execution.phrase.is_some()
            || p.expansion.is_some()
        {
            return;
        }
        let rank = slots
            .iter()
            .filter(|&&j| point(&lines[j]).is_some_and(|at| edge.earlier.contains(&at)))
            .count();
        chain.push((rank, i, edge.drop, edge.store))
    }
    chain.sort();
    if chain.len() < 2 || chain.iter().enumerate().any(|(i, t)| t.0 != i) {
        return;
    }
    let first = lines[chain[0].1].execution.overwrite.as_ref().unwrap();
    let mut plan = vec![];
    for &i in group {
        let p = &lines[i];
        let Some(at) = point(p) else { continue };
        if matches!(p.fact(), Fact::CopyBehavior { .. }) {
            continue;
        }
        if let Some((rank, writer, drop, _)) =
            chain.iter().find(|(_, _, a, z)| *a == at || *z == at)
        {
            let timing = if *drop == at {
                0
            } else if *writer == i {
                1
            } else {
                2
            };
            let numbered = (*writer == i
                || matches!(
                    p.fact(),
                    Fact::Drop {
                        decision: DropDecision::Replacement { .. },
                        ..
                    }
                ))
                && p.execution
                    .overwrite
                    .as_ref()
                    .is_some_and(|e| e.base == first.base);
            plan.push((i, 1 + rank * 3 + timing, numbered.then_some(rank + 1)))
        } else if first.earlier.contains(&at) {
            plan.push((i, 0, None));
        }
    }
    for &(i, _, n) in &plan {
        lines[i].execution.reassignment = n
    }
    if plan
        .iter()
        .any(|&(i, _, n)| n.is_some() && !fits(&lines[i]))
    {
        for &(i, _, _) in &plan {
            lines[i].execution.reassignment = None
        }
        return;
    }
    let positions: Vec<_> = plan.iter().map(|t| t.0).collect();
    for j in 1..positions.len() {
        let mut k = j;
        while k > 0 && plan[k].1 < plan[k - 1].1 {
            lines.swap(positions[k], positions[k - 1]);
            plan.swap(k, k - 1);
            k -= 1;
        }
    }
}

// A borrow used up by a write ends on the edge out of that write. The
// drawing asks for the end first. Tell the write before it. Later
// steps then give the shared condition to the new first sentence.
pub(in super::super) fn writes_before_ends(lines: &mut [Proven]) {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (i, p) in lines.iter().enumerate() {
        groups.entry((p.domain.body.def_index(), p.node)).or_default().push(i);
    }
    for ids in groups.values() {
        for j in 1..ids.len() {
            let p = &lines[ids[j]];
            let (Fact::ReferentWrite { .. } | Fact::IndirectWrite { .. }) = p.fact() else {
                continue;
            };
            let (MarkWitness::Point(Cut::At(at)) | MarkWitness::Edge(at, _)) = p.domain.witness else {
                continue;
            };
            let end = |q: &Proven| {
                q.capture.is_none() && p.capture.is_none() && q.arm == p.arm
                    && q.execution.phrase.is_none()
                    && matches!(q.fact(), Fact::End { .. })
                    && matches!(q.domain.witness, MarkWitness::Edge(from, _) if from == at)
            };
            let Some(first) = ids[..j].iter().position(|&i| end(&lines[i])) else {
                continue;
            };
            for k in (first + 1..=j).rev() {
                lines.swap(ids[k - 1], ids[k]);
            }
        }
    }
}

// Keep other marks in their original order. In particular no order
// is inferred between unrelated exits or different closure bodies.
pub(in super::super) fn arrange(lines: &mut [Proven]) {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for (i, p) in lines.iter().enumerate() {
        groups
            .entry((p.domain.body.def_index(), p.node))
            .or_default()
            .push(i);
    }
    for group in groups.values() {
        if !group
            .iter()
            .any(|&i| lines[i].execution.overwrite.is_some())
        {
            continue;
        }
        for (j, &i) in group.iter().enumerate() {
            let p = &lines[i];
            if !matches!(p.fact(), Fact::Drop { .. }) {
                continue;
            }
            let Some(edge) = &p.execution.overwrite else {
                continue;
            };
            if let Some(k) = group[..j]
                .iter()
                .position(|&q| point(&lines[q]) == Some(edge.store))
            {
                for step in (k + 1..=j).rev() {
                    lines.swap(group[step - 1], group[step])
                }
            }
        }
        let mut by_place = BTreeMap::<_, Vec<_>>::new();
        for &i in group {
            let p = &lines[i];
            if let (Some(dest), Some(edge)) = (destination(p), &p.execution.overwrite) {
                if edge.base == dest.id {
                    by_place.entry(dest.id.clone()).or_default().push(i);
                }
            }
        }
        for slots in by_place.values().filter(|v| v.len() >= 2) {
            sequence(lines, group, slots);
        }
    }
    // Old-value drops have now been collected ahead of their store.
    // Reorder only adjacent parts of the same elaboration on one mark.
    for ids in groups.values() {
        for j in 1..ids.len() {
            let mut k = j;
            while k > 0 {
                let (a, b) = (&lines[ids[k]], &lines[ids[k - 1]]);
                let (Some(x), Some(y)) = (&a.execution.drop_step, &b.execution.drop_step) else {
                    break;
                };
                if !drop_order::precedes(a, x, b, y) {
                    break;
                }
                lines.swap(ids[k], ids[k - 1]);
                k -= 1;
            }
        }
    }
}
