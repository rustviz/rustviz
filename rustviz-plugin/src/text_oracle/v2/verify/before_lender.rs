//! A loan can end on the normal edge of a destructor on the way
//! out. Its lender leaves scope later, with or without a destructor.
use super::*;

#[derive(Clone, Eq, PartialEq, Serialize)]
pub(in super::super) struct Sequence {
    pub(in super::super) holder: Named,
    owner: Named,
    exit: holders::Loc,
    #[serde(serialize_with = "location")]
    earlier: Location,
    #[serde(serialize_with = "location")]
    next: Location,
    #[serde(serialize_with = "location")]
    later: Location,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    storage_only: bool,
}

impl Compiler<'_, '_> {
    fn before_lender(&self, p: &Proven, proofs: &[Proven]) -> Option<(Sequence, usize)> {
        let Fact::End {
            loan,
            link: Some(EndLink::Departure { exit }),
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(earlier, next) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Drop {
            place,
            target,
            replace: false,
            ..
        } = self.term(earlier)?
        else {
            return None;
        };
        let held = place.as_local()?;
        let base = loan.source.id.local;
        if held == base
            || target.start_location() != next
            || !self.normal_step(earlier, next)
            || !matches!(
                loan.source.id.projection.as_slice(),
                [] | [crate::facts::EndProjection::Deref]
            )
            || p.route.first().copied().map(loc) != Some(*exit)
            || p.route.last() != Some(&earlier)
            || p.execution.phrase.is_some()
            || self.mir[earlier.block].is_cleanup
        {
            return None;
        }
        // Require a separately verified, unconditional, elaborated drop
        // for each resource on precisely this exit. Never name an unwind,
        // replacement, or drop-flag test as an executed destructor.
        let direct = |local| {
            let mut found = proofs.iter().enumerate().filter_map(|(i, q)| {
                let Fact::Drop {
                    decision: DropDecision::Direct,
                    scope_resource: Some(true),
                    flag: false,
                    temporary: false,
                    place,
                    exit: Some(out),
                    ..
                } = q.fact()
                else {
                    return None;
                };
                let MarkWitness::Point(Cut::At(at)) = q.domain.witness else {
                    return None;
                };
                let TerminatorKind::Drop {
                    place: target,
                    replace: false,
                    ..
                } = self.term(at)?
                else {
                    return None;
                };
                if exit != out
                    || place.id != PlaceId::local(local)
                    || target.as_local() != Some(local)
                    || q.domain.body != p.domain.body
                    || q.arm != p.arm
                    || q.cue != p.cue
                    || q.execution.phrase.is_some()
                    || q.execution.scope_contents.is_some()
                    || self.mir[at.block].is_cleanup
                {
                    return None;
                }
                Some((i, at, place.clone()))
            });
            let one = found.next()?;
            found.next().is_none().then_some(one)
        };
        let (_, start, holder) = direct(held)?;
        // A Copy lender has no destructor. In that case require its
        // actual StorageDead immediately after the guard's StorageDead
        // on this normal edge. Do not infer the order from source rows.
        let storage = || {
            if self.mir.local_decls[base].ty.needs_drop(self.tcx, self.mir.typing_env(self.tcx))
                || !loan.source.id.projection.is_empty()
            {
                return None;
            }
            let [a, b, ..] = self.mir[next.block].statements.as_slice() else {
                return None;
            };
            if !matches!(a.kind, StatementKind::StorageDead(l) if l == held)
                || !matches!(b.kind, StatementKind::StorageDead(l) if l == base)
            {
                return None;
            }
            let at = Location { block: next.block, statement_index: 1 };
            let mut found = proofs.iter().enumerate().filter_map(|(i, q)| {
                let Fact::StorageEnd {
                    parameter: false,
                    initialized: Some(true),
                    place,
                } = q.fact() else {
                    return None;
                };
                if place != &loan.source
                    || !matches!(q.domain.witness, MarkWitness::Point(Cut::At(x)) if x == at)
                    || q.domain.body != p.domain.body
                    || q.arm != p.arm
                    || q.cue != p.cue
                    || q.execution.phrase.is_some()
                    || q.execution.scope_contents.is_some()
                    || q.execution.chain_step.is_some()
                    || q.execution.early_exits.len() != 1
                    || loc(q.execution.early_exits[0].2) != *exit
                {
                    return None;
                }
                Some((i, at, place.clone()))
            });
            let one = found.next()?;
            found.next().is_none().then_some(one)
        };
        let (i, later, owner) = direct(base).or_else(storage)?;
        let storage_only = matches!(proofs[i].fact(), Fact::StorageEnd { .. });
        let route = self.destruction_route(Some(earlier), None, later)?;
        if earlier != start
            || route.get(1) != Some(&next)
            || proofs[i].execution.early_exits.len() != 1
            || !proofs[i].execution.on_exit_row
            || proofs[i].execution.early_exits[0].1
            || loc(proofs[i].execution.early_exits[0].2) != *exit
            || holder.name == owner.name
        {
            return None;
        }
        Some((
            Sequence {
                holder,
                owner,
                exit: *exit,
                earlier,
                next,
                later,
                storage_only,
            },
            i,
        ))
    }

    pub(super) fn order_destructors(&self, out: &mut [Proven]) {
        for i in 0..out.len() {
            let Some((sequence, j)) = self.before_lender(&out[i], out) else {
                continue;
            };
            out[i].evidence.push_str(&format!(
                "; drop({}) at {:?} returns to {:?} before {}({}) at {:?}",
                sequence.holder.name,
                sequence.earlier,
                sequence.next,
                if sequence.storage_only { "StorageDead" } else { "drop" },
                sequence.owner.name,
                sequence.later
            ));
            out[i].execution.drop_sequence = Some(Box::new(sequence.clone()));
            out[j].execution.drop_sequence = Some(Box::new(sequence));
        }
    }
}

// Supplemental exit marks are folded onto their owner's dot during
// layout. Only then can these two facts be stated as a sequence. Move
// the release immediately before that owner's exit on the same target.
pub(in super::super) fn folded(out: &mut [Proven]) {
    for i in 0..out.len() {
        let Some(proof) = out[i].execution.drop_sequence.as_ref() else {
            continue;
        };
        if !matches!(out[i].fact(), Fact::End { .. }) {
            continue;
        }
        let mut peers = out.iter().enumerate().filter(|(_, q)| {
            q.node == out[i].node
                && q.domain.body == out[i].domain.body
                && matches!(q.fact(), Fact::Drop { .. } | Fact::StorageEnd { .. })
                && q.execution.drop_sequence.as_ref() == Some(proof)
        });
        let Some((j, _)) = peers.next() else { continue };
        if peers.next().is_some() {
            continue;
        }
        out[i].execution.early_exits = out[j].execution.early_exits.clone();
        out[i].execution.on_exit_row = out[j].execution.on_exit_row;
        let a = out[i].order;
        let z = out[j].order;
        out[i].order = a.min(z);
        out[j].order = a.max(z);
        if j < i {
            out.swap(i, j)
        }
    }
}
