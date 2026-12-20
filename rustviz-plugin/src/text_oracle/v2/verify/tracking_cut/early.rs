use super::*;

// Reuse the existing dot for this temporary at its loan. A later
// conditional drop does not supply a condition for an earlier borrow.
// Layout omits the proof if there is no such dot on this place.
impl Compiler<'_, '_> {
    pub(super) fn early_inputs(
        &self,
        proofs: &[Proven],
        extra: &mut marks::Extra<'_>,
    ) -> Vec<Proven> {
        let mut seen = BTreeSet::new();
        proofs
            .iter()
            .filter_map(|p| {
                let Fact::Drop {
                    place,
                    decision: DropDecision::Direct,
                    temporary: true,
                    flag: false,
                    exit: None,
                    ..
                } = p.fact()
                else {
                    return None;
                };
                let local = place.id.local;
                if place.id != PlaceId::local(local)
                    || place.ty != Category::Value
                    || p.execution.empty_drop
                    || p.execution.overwrite.is_some()
                    || !seen.insert(local)
                {
                    return None;
                }
                let (maker, issue) = self.tracking_temp(local)?;
                let (dest, Rvalue::Aggregate(agg, _)) = self.assignment(maker)? else {
                    return None;
                };
                let (_, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(issue)? else {
                    return None;
                };
                let span = self.mir.source_info(issue).span;
                if !matches!(**agg, AggregateKind::Adt(..))
                    || dest.as_local() != Some(local)
                    || maker.successor_within_block() != issue
                    || self.branch(issue).is_some()
                    || span.is_dummy()
                    || span.from_expansion()
                    || self.tcx.row_of(span) != self.tcx.row_of(span.shrink_to_hi())
                    || proofs.iter().any(|q| {
                        matches!(q.domain.witness, MarkWitness::Point(Cut::At(z)) if z==issue)
                            || matches!(q.fact(),Fact::Borrow{loan,..} if loan.source.id==place.id)
                    })
                {
                    return None;
                }
                let bound = self
                    .early_method(maker, issue, proofs, &place.id)
                    .or_else(|| {
                        let mut drop = self.discarded_reference(maker, issue, place)?;
                        drop.view = View::Wild;
                        Some(drop)
                    })?;
                let end = bound.loans.first()?;
                let mut domain = p.domain.clone();
                domain.mark = MarkRef::Operand(issue);
                domain.witness = MarkWitness::Point(Cut::At(issue));
                let node = extra.reserve(
                    domain.body.def_index(),
                    issue,
                    self.tcx.row_of(span).0,
                    "dot",
                    "static_lend",
                    place.name.clone(),
                )?;
                let evidence = format!(
                    "borrow {} of {local:?} at {issue:?} through {:?}",
                    end.index, end.from
                );
                let loan = Loan {
                    source: place.clone(),
                    index: Some(end.index),
                    region: end.region,
                    issue: format!("{issue:?}"),
                    kind: LoanKind::Shared,
                    receiver: None,
                    reborrow_through: None,
                    needs_mut: None,
                    via: None,
                };
                Some(Proven {
                    execution: Execution {
                        tracking_cut: Some(bound),
                        ..Default::default()
                    },
                    node,
                    domain,
                    evidence,
                    context: vec![Cut::At(issue)],
                    route: vec![maker, issue],
                    fact: Fact::Borrow {
                        loan,
                        to: None,
                        usage: None,
                        formatting: None,
                    },
                    arm: None,
                    cue: None,
                    order: (0, 0, local.index()),
                    both: None,
                    expansion: None,
                    capture: None,
                    departure: None,
                    last_read: None,
                    approach: None,
                    contrast: None,
                })
            })
            .collect()
    }

    fn early_method(
        &self,
        maker: Location,
        issue: Location,
        proofs: &[Proven],
        source: &PlaceId,
    ) -> Option<Bound> {
        let (temp, _) = self.assignment(issue)?;
        let call = self.consumer(issue, *temp)?;
        let TerminatorKind::Call {
            target: Some(target),
            args,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let full = self.mir.source_info(call).span;
        let span = self.mir.source_info(issue).span;
        if self.mir.source_info(maker).span != span
            || args.len() != 1
            || args[0].span != span
            || full.from_expansion()
            || !full.contains(span)
            || span.lo() != full.lo()
            || self.tcx.row_of(full) != self.tcx.row_of(full.shrink_to_hi())
        {
            return None;
        }
        let name = self.activation_method(issue, call)?.method;
        let after = target.start_location();
        // Record just those Drop witnesses that must follow the
        // normal return of this invocation. They may be on different
        // paths, so there is no ordering between the Drops themselves.
        let later = proofs
            .iter()
            .filter_map(|p| {
                let Fact::Drop {
                    place,
                    temporary: true,
                    ..
                } = p.fact()
                else {
                    return None;
                };
                let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
                    return None;
                };
                (place.id == *source && self.setup_dominates(after, at)).then_some(at)
            })
            .collect();
        Some(Bound::new(
            View::Early {
                method: name,
                later,
            },
            self.tracking_end(issue, call, after)?,
            vec![maker, issue, call, after],
        ))
    }
}
