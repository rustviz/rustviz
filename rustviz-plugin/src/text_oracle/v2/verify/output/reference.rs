//! The last reborrow into _0 is distinct from the borrow that supplied
//! its operand. StorageDead can kill its BorrowIndex even though rustc
//! requires its region to contain the normal return. Neither that cut
//! nor a shared signature lifetime says what a later caller will do.
use super::*;
use rustc_hir::def::DefKind;

#[derive(Clone, Copy, Debug)]
pub(super) enum Receipt {
    // A bound transfer or result already describes the delivery.
    Stated,
    IndexExit,
    // A field dot in one arm supplies a reborrow at the join.
    Field,
    // The operand of _0 is the subject of this same borrow proof.
    Direct,
    // This proof already identifies the intermediate reborrow.
    Reborrow,
    // A second Ref reads the temporary written by this proof.
    ThroughTemporary,
    // The successful invocation supplies one temporary and the first
    // reborrow supplies another. Both slots die on this same path.
    Invocation { issue: Location, kill: Location },
}

// This evidence supplements an existing occurrence. Its source, label,
// arm, and (for a capture) enclosing column stay on that same proof.
#[derive(Debug)]
pub(in super::super::super) struct ReferenceOutput {
    pub(super) receipt: Receipt,
    pub(super) kind: LoanKind,
    pub(super) tracking: bool,
}

struct ReturnWrite<'tcx> {
    at: Location,
    source: Place<'tcx>,
    kind: LoanKind,
    region: u32,
    index: Option<usize>,
    exit: Location,
    cut: Option<(Location, Location)>,
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn returned_reference(
        &self,
        state: &mut state::State<'_, 'tcx>,
        at: Location,
    ) -> Option<ReturnWrite<'tcx>> {
        let (dest, Rvalue::Ref(region, borrow, source)) = self.assignment(at)? else {
            return None;
        };
        let ty::ReVar(vid) = region.kind() else {
            return None;
        };
        let kind = match (borrow, self.category(self.mir.return_ty())) {
            (BorrowKind::Shared, Category::SharedRef) => LoanKind::Shared,
            (
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                Category::MutRef,
            ) => LoanKind::Mutable,
            _ => return None,
        };
        let span = self.mir.source_info(at).span;
        if dest.as_local() != Some(RETURN_PLACE)
            || span.is_dummy()
            || span.from_expansion()
            || !self.returns_intact(at)
        {
            return None;
        }
        let region = vid.as_u32();
        let site = self.second_site(at, region)?;
        if let Some(k) = site.index {
            let (_, bd) = self.bwf.borrow_set.location_map().get_index(k)?;
            if bd.borrowed_place() != *source
                || bd.assigned_place() != *dest
                || bd.kind() != *borrow
            {
                return None;
            }
        } else if kind == LoanKind::Mutable {
            return None;
        }

        // Only the loss of the anonymous reference *used by _0* can
        // explain this cut. Do not use the loan of an input, capture,
        // receiver or a previous link in a chain.
        let local = source.local;
        let through_temp = source.projection.as_slice() == [ProjectionElem::Deref]
            && self.mir.local_decls[local].ty.is_ref()
            && local.index() > self.mir.arg_count
            && !self.mir.local_decls[local].is_user_variable()
            && !self.names.contains_key(&local)
            && !self.exposed.contains(&local);
        let mut step = at;
        let mut cut = None;
        // returns_intact established a finite chain ending at Return.
        while !matches!(self.term(step), Some(TerminatorKind::Return)) {
            let &[next] = self.next.get(&step)?.as_slice() else {
                return None;
            };
            if !self.real_edge(step, next) || self.mir[next.block].is_cleanup {
                return None;
            }
            if through_temp
                && matches!(
                    self.mir[step.block].statements.get(step.statement_index).map(|s| &s.kind),
                    Some(StatementKind::StorageDead(dead)) if *dead == local
                )
            {
                if site.index.is_some() && cut.replace((step, next)).is_some() {
                    return None;
                }
            }
            step = next;
        }
        if let Some((before, after)) = cut {
            self.checked_reference_cut(state, at, before, after, step)?;
        }
        Some(ReturnWrite {
            at,
            source: *source,
            kind,
            region,
            index: site.index,
            exit: step,
            cut,
        })
    }

    // A storage cut needs the loan of this particular Ref, killed at
    // the death of the slot it dereferences. An inferred region alone
    // establishes neither the kill nor the loss of local tracking.
    fn checked_reference_cut(
        &self,
        state: &mut state::State<'_, 'tcx>,
        at: Location,
        before: Location,
        after: Location,
        exit: Location,
    ) -> Option<()> {
        let (dst, Rvalue::Ref(r, kind, p)) = self.assignment(at)? else {
            return None;
        };
        let ty::ReVar(v) = r.kind() else { return None };
        let region = v.as_u32();
        let k = self.second_site(at, region)?.index?;
        let (_, b) = self.bwf.borrow_set.location_map().get_index(k)?;
        let facts = self.bwf.input_facts.as_ref()?;
        let table = self.bwf.location_table.as_ref()?;
        let issued = table.mid_index(at);
        let dead = table.mid_index(before);
        let (_, loan, _) = facts.loan_issued_at.iter().find(|(r, token, when)| {
            r.as_u32() == region && token.index() == k && *when == issued
        })?;
        let points = self.raw.regions.get(&region)?;
        (b.borrowed_place() == *p
            && b.assigned_place() == *dst
            && b.kind() == *kind
            && p.projection.as_slice() == [ProjectionElem::Deref]
            && matches!(self.mir[before.block].statements.get(before.statement_index)?.kind,
                StatementKind::StorageDead(local) if local == p.local)
            && self.run(at, before).is_some()
            && facts.loan_killed_at.contains(&(*loan, dead))
            && facts.var_defined_at.contains(&(p.local, dead))
            && facts.cfg_edge.contains(&(dead, table.start_index(after)))
            && state.in_scope(k, before, false)
            && !state.in_scope(k, before, true)
            && !state.in_scope(k, after, false)
            && [at, before, after, exit]
                .iter()
                .all(|&p| points.contains(&loc(p))))
        .then_some(())
    }

    // A call through a generic FnOnce can produce a temporary that
    // gets reborrowed twice before the caller receives the result.
    // Follow the exact successful edge, never another invocation or
    // an arm that happens to share a result type with this one.
    fn returned_invocation(
        &self,
        state: &mut state::State<'_, 'tcx>,
        proof: &Proven,
        write: &ReturnWrite<'tcx>,
    ) -> Option<(Location, Receipt)> {
        let Fact::Result {
            dest,
            via: ResultPath::Scratch,
            ..
        } = proof.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(call, issue) = proof.domain.witness else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(target),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let (
            temp,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                p,
            ),
        ) = self.assignment(issue)?
        else {
            return None;
        };
        let first = destination.as_local()?;
        let span = self.mir.source_info(call).span;
        if proof.capture().is_some()
            || proof.arm().is_some()
            || proof.cue().is_some()
            || proof.route != [call]
            || self.invocation_kind(call, func) != Some(InvocationKind::FnOnce)
            || dest.id != PlaceId::local(first)
            || dest.ty != Category::MutRef
            || write.kind != LoanKind::Mutable
            || write.cut.is_none()
            || target.start_location() != issue
            || !self.real_edge(call, issue)
            || self.mir[issue.block].is_cleanup
            || self.run(call, write.at).is_none()
            || span.is_dummy()
            || span.from_expansion()
            || !span.source_equal(self.mir.source_info(issue).span)
            || !span.source_equal(self.mir.source_info(write.at).span)
            || p.local != first
            || p.projection.as_slice() != [ProjectionElem::Deref]
            || temp.as_local() != Some(write.source.local)
            || self.prior_value(*destination, issue, true) != Some(call)
            || self.prior_value(*temp, write.at, true) != Some(issue)
            || issue.block != write.at.block
        {
            return None;
        }
        // Only storage deaths intervene. The first slot is already
        // gone when _0 reborrows through the second.
        let mut kill = None;
        for statement_index in issue.statement_index + 1..write.at.statement_index {
            let at = Location {
                block: issue.block,
                statement_index,
            };
            let StatementKind::StorageDead(l) = self.mir[at.block].statements[statement_index].kind
            else {
                return None;
            };
            if l == first && kill.replace(at).is_some() {
                return None;
            }
        }
        let kill = kill?;
        self.checked_reference_cut(
            state,
            issue,
            kill,
            kill.successor_within_block(),
            write.exit,
        )?;
        Some((call, Receipt::Invocation { issue, kill }))
    }

    // A call and its result are not interchangeable. A captured
    // indexing expression supplies a reference on the normal edge,
    // which the closure may then reborrow for its own caller.
    fn captured_result(&self, proof: &Proven, write: &ReturnWrite<'tcx>) -> Option<Location> {
        let Fact::Result {
            dest,
            via: ResultPath::Scratch,
            ..
        } = proof.fact()
        else {
            return None;
        };
        let MarkWitness::Edge(at, normal) = proof.domain.witness else {
            return None;
        };
        let TerminatorKind::Call {
            destination,
            target: Some(target),
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let l = write.source.local;
        (proof.capture.is_some()
            && proof.route == [at]
            && target.start_location() == normal
            && self.real_edge(at, normal)
            && write.source.projection.as_slice() == [ProjectionElem::Deref]
            && destination.as_local() == Some(l)
            && dest.id == PlaceId::local(l)
            && self.prior_value(*destination, write.at, true) == Some(at)
            && self.straight(at, write.at).is_some())
        .then_some(at)
    }

    // In a by-value closure, one arm can move a captured reference
    // straight into _0 and another can move it to a fresh temporary.
    // Only the second shape needs a receipt for an additional Ref.
    fn captured_move(&self, proof: &Proven, write: &ReturnWrite<'tcx>) -> Option<Location> {
        let Fact::Move {
            source,
            to: Destination::Unspecified,
            operand: 0,
        } = proof.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = proof.domain.witness else {
            return None;
        };
        let (slot, Rvalue::Use(Operand::Move(value))) = self.assignment(at)? else {
            return None;
        };
        (proof.route == [at]
            && proof.capture()?.source == *source
            && source.ty == Category::MutRef
            && source.id == PlaceId::new(self.tcx, *value)
            && write.source.projection.as_slice() == [ProjectionElem::Deref]
            && slot.as_local() == Some(write.source.local)
            && at.successor_within_block() == write.at
            && self.prior_value(*slot, write.at, true) == Some(at)
            && !self.mir.source_info(at).span.from_expansion()
            && self
                .mir
                .source_info(at)
                .span
                .source_equal(self.mir.source_info(write.at).span))
        .then_some(at)
    }

    fn returned_capture_borrow(
        &self,
        proof: &Proven,
        write: &ReturnWrite<'tcx>,
    ) -> Option<(Location, Receipt)> {
        let capture = proof.capture()?;
        let Fact::Borrow {
            loan,
            to: None,
            usage: None,
            formatting: None,
        } = proof.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = proof.domain.witness else {
            return None;
        };
        let (slot, Rvalue::Ref(r, _, source)) = self.assignment(at)? else {
            return None;
        };
        let ty::ReVar(v) = r.kind() else { return None };
        if !self.reachable.contains(&at)
            || self.mir.source_info(at).span.from_expansion()
            || loan.issue != format!("{at:?}")
            || loan.region != v.as_u32()
            || loan.source.id != PlaceId::new(self.tcx, *source)
            || loan
                .via
                .as_ref()
                .map_or(&loan.source.id, |via| &via.base.id)
                != &capture.source.id
        {
            return None;
        }
        if at == write.at {
            return Some((
                at,
                if loan.via.is_some() {
                    Receipt::Reborrow
                } else {
                    Receipt::Direct
                },
            ));
        }
        if write.source.projection.as_slice() != [ProjectionElem::Deref]
            || slot.as_local() != Some(write.source.local)
            || self.prior_value(*slot, write.at, true) != Some(at)
            || self.straight(at, write.at).is_none()
            || !self
                .mir
                .source_info(at)
                .span
                .source_equal(self.mir.source_info(write.at).span)
        {
            return None;
        }
        Some((at, Receipt::ThroughTemporary))
    }

    // Some arms start with an actual field borrow on a dot, while
    // another arm starts with a transfer arrow. Follow only the path
    // leaving this exact field occurrence. At a join, the staging
    // slot can have another definition on the other incoming edge.
    fn returned_field(&self, proof: &Proven, write: &ReturnWrite<'tcx>) -> Option<Location> {
        let Fact::Borrow {
            loan,
            to: None,
            usage: None,
            formatting: None,
        } = proof.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(at)) = proof.domain.witness else {
            return None;
        };
        let (
            slot,
            Rvalue::Ref(
                _,
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                field,
            ),
        ) = self.assignment(at)?
        else {
            return None;
        };
        if proof.route != [at]
            || proof.capture().is_some()
            || proof.cue().is_none()
            || proof.arm()? != self.branch(at)?
            || write.kind != LoanKind::Mutable
            || self.mir.source_info(at).span.is_dummy()
            || self.mir.source_info(at).span.from_expansion()
            || !matches!(field.projection.last(), Some(ProjectionElem::Field(..)))
            || self.named(*field)? != loan.source
            || loan.index.is_none()
            || self.issues.get(&at).copied() != loan.index
        {
            return None;
        }
        let mut base = slot.as_local()?;
        let mut cursor = at;
        for _ in 0..self.next.len() {
            if base.index() <= self.mir.arg_count
                || self.names.contains_key(&base)
                || self.exposed.contains(&base)
                || self.mir.local_decls[base].is_user_variable()
                || !self.mir.local_decls[base].ty.is_ref()
            {
                return None;
            }
            let &[next] = self.next.get(&cursor)?.as_slice() else {
                return None;
            };
            if !self.real_edge(cursor, next) || self.mir[next.block].is_cleanup {
                return None;
            }
            cursor = next;
            if matches!(self.term(cursor), Some(TerminatorKind::Goto { .. })) {
                continue;
            }
            let stmt = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)?;
            match &stmt.kind {
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l != base => {
                    continue
                }
                StatementKind::Nop => continue,
                _ => {}
            }
            let (
                dst,
                Rvalue::Ref(
                    r,
                    BorrowKind::Mut {
                        kind: MutBorrowKind::Default,
                    },
                    p,
                ),
            ) = self.assignment(cursor)?
            else {
                return None;
            };
            if p.local != base || p.projection.as_slice() != [ProjectionElem::Deref] {
                return None;
            }
            let ty::ReVar(vid) = r.kind() else {
                return None;
            };
            self.second_site(cursor, vid.as_u32())?.index?;
            base = dst.as_local()?;
            if base == RETURN_PLACE {
                return (cursor == write.at).then_some(at);
            }
        }
        None
    }

    // For a standard indexed return the transfer arrow describes the
    // element. Put the tracking cut at the source parameter's own
    // Return point if that exit has exactly this one supplying write.
    // A conditional return must keep its own path-qualified arrow.
    fn indexed_exit(
        &self,
        proof: &Proven,
        write: &ReturnWrite<'tcx>,
        proofs: &[Proven],
    ) -> Option<(usize, Location)> {
        let Fact::Result {
            dest,
            via: ResultPath::Selection(op),
            ..
        } = proof.fact()
        else {
            return None;
        };
        if proof.execution.indexed_owner.is_none()
            || proof.arm().is_some()
            || proof.cue().is_some()
            || !op.reborrow
            || op.operation != ProjectionCall::Index
            || !self.real_edge(op.call, op.normal)
            || op.store != write.at
            || op.final_input != PlaceId::new(self.tcx, write.source)
            || dest.id != PlaceId::local(RETURN_PLACE)
            || self.definitions.get(&RETURN_PLACE)?.as_slice() != [write.at]
            || self.run(write.at, write.exit).is_none()
        {
            return None;
        }
        let (_, Rvalue::Ref(_, _, base)) = self.assignment(op.issue)? else {
            return None;
        };
        if base.projection.as_slice() != [ProjectionElem::Deref]
            || base.local.index() > self.mir.arg_count
            || op.input.id != PlaceId::new(self.tcx, *base)
        {
            return None;
        }
        let mut exits = proofs.iter().enumerate().filter(|(_, p)| {
            matches!(p.fact(), Fact::StorageEnd { parameter: true, initialized: Some(true), place }
                if place.id == PlaceId::local(base.local) && place.ty == Category::MutRef)
                && matches!(p.domain.witness, MarkWitness::Point(Cut::At(at)) if at == write.exit)
                && p.capture().is_none()
                && p.expansion.is_none()
                && p.arm().is_none()
                && p.cue().is_none()
        });
        let (i, _) = exits.next()?;
        exits.next().is_none().then_some((i, op.issue))
    }

    // This runs after operand and placement checks. An arrow from one
    // arm can end in a shared _0 assignment. Keep the original arm and
    // source rather than selecting a predecessor of the merge.
    pub(in super::super) fn reference_outputs(
        &self,
        state: &mut state::State<'_, 'tcx>,
        proofs: &mut [Proven],
    ) -> Vec<(usize, ReferenceOutput)> {
        let mut results = Vec::new();
        let closure = match self.tcx.def_kind(self.mir.source.def_id()) {
            DefKind::Closure if self.raw.mir.closure_body => true,
            DefKind::Fn | DefKind::AssocFn => false,
            _ => return results,
        };
        if !self.mir.return_ty().is_ref() {
            return results;
        }
        for &at in self.definitions.get(&RETURN_PLACE).into_iter().flatten() {
            let Some(write) = self.returned_reference(state, at) else {
                continue;
            };
            if !closure && write.cut.is_none() {
                continue;
            }
            let mut anchors = Vec::new();
            for (i, proof) in proofs.iter().enumerate() {
                if proof.expansion.is_some() || proof.execution.poll.is_some() {
                    continue;
                }
                if closure {
                    if let Some((source, receipt)) =
                        self.returned_capture_borrow(proof, &write).or_else(|| {
                            self.captured_move(proof, &write)
                                .or_else(|| self.captured_result(proof, &write))
                                .map(|call| (call, Receipt::ThroughTemporary))
                        })
                    {
                        anchors.push((i, source, receipt));
                    }
                } else if let Some((end, source)) = self.indexed_exit(proof, &write, proofs) {
                    anchors.push((end, source, Receipt::IndexExit));
                } else if proof.delivery() == Some(at)
                    && match proof.fact() {
                        Fact::Borrow {
                            to: Some(Destination::Return),
                            usage: Some(BorrowUse::Return { .. } | BorrowUse::Returned { .. }),
                            ..
                        } => true,
                        Fact::Handoff { delivery: d } => {
                            d.read == at
                                && d.input.as_ref() == Some(&PlaceId::new(self.tcx, write.source))
                                && matches!(&d.destination, Recipient::Binding{dest,..} if dest.id==PlaceId::local(RETURN_PLACE))
                        }
                        Fact::Result {
                            dest,
                            via: ResultPath::Selection(_) | ResultPath::Reborrow,
                            ..
                        } => dest.id == PlaceId::local(RETURN_PLACE),
                        _ => false,
                    }
                {
                    anchors.push((i, at, Receipt::Stated));
                } else if let Some((call, receipt)) = self.returned_invocation(state, proof, &write)
                {
                    anchors.push((i, call, receipt));
                } else if let Some(source) = self.returned_field(proof, &write) {
                    anchors.push((i, source, Receipt::Field));
                }
            }
            // Where both legs are already printed, attach the receipt
            // to the second Ref, not the earlier creation of its input.
            let direct = closure && anchors.iter().any(|&(_, x, _)| x == at);
            let routes = anchors
                .iter()
                .filter_map(|&(i, _, r)| {
                    (matches!(r, Receipt::Stated)
                        && !matches!(proofs[i].fact(), Fact::Handoff { .. }))
                    .then_some(i)
                })
                .collect::<Vec<_>>();
            for (i, source, receipt) in anchors {
                if (direct && source != at)
                    || (matches!(proofs[i].fact(), Fact::Handoff { .. })
                        && routes.iter().any(|&j| proofs[j].route == proofs[i].route))
                {
                    continue;
                }
                let mut evidence = format!(
                    " | {receipt:?} from {source:?}: {at:?} {} intact to Return at {:?}",
                    self.raw.mir.steps[&loc(at)].stmt,
                    write.exit
                );
                if let Receipt::Invocation { issue, kill } = receipt {
                    evidence.push_str(&format!(
                        " | {issue:?} {}, loan {} killed by {kill:?} {}, region includes Return",
                        self.raw.mir.steps[&loc(issue)].stmt,
                        self.issues[&issue],
                        self.raw.mir.steps[&loc(kill)].stmt
                    ));
                }
                if let (Some(k), Some((kill, after))) = (write.index, write.cut) {
                    evidence.push_str(&format!(
                        " | loan {k} issued at {at:?} killed by {kill:?} StorageDead({:?}) -> {after:?}, region '?{} includes Return",
                        write.source.local, write.region
                    ));
                }
                proofs[i].evidence.push_str(&evidence);
                results.push((
                    i,
                    ReferenceOutput {
                        receipt,
                        kind: write.kind,
                        tracking: write.cut.is_some(),
                    },
                ));
            }
        }
        results
    }
}
