//! A raw argument to ptr::eq is formed *before* the call. Never
//! infer which loan a named reference contains from an NLL exit.
//! A separate &place at the call site has its own Ref and exit.
use super::*;
use crate::row_space::RowOf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in super::super) struct PointerInput {
    #[serde(serialize_with = "location")]
    pub address: Location,
    #[serde(serialize_with = "location")]
    pub after: Location,
    #[serde(serialize_with = "location")]
    pub call: Location,
    pub source: PlaceId,
    pub passed: PlaceId,
    pub holder: Option<Named>,
    pub argument: usize,
    pub callee: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spelling: Option<String>,
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn pointer_input(&self, p: &Proven, md: &MoveData<'tcx>) -> Option<PointerInput> {
        let (at, end) = match (p.fact(), &p.domain.witness) {
            (
                Fact::End {
                    loan,
                    returning: None,
                    possible: None,
                    purpose: None,
                    link: None,
                    operand: None,
                    secondary: None,
                    guard_end: None,
                },
                MarkWitness::Edge(at, to),
            ) if loan.kind == LoanKind::Shared
                && loan.via.is_none()
                && loan.reborrow_through.is_none() =>
            {
                (*at, Some((loan, *to)))
            }
            (
                Fact::DirectLimit {
                    limit: ReferenceLimitKind::Current,
                    ..
                }
                | Fact::LastUse { .. },
                MarkWitness::Point(Cut::At(at)),
            ) => (*at, None),
            _ => return None,
        };
        let (tmp, Rvalue::RawPtr(_, src)) = self.assignment(at)? else {
            return None;
        };
        if src.projection.as_slice() != [ProjectionElem::Deref] {
            return None;
        }
        let ty::Ref(_, referent, Mutability::Not) = *self.mir.local_decls[src.local].ty.kind()
        else {
            return None;
        };
        let ty::RawPtr(pointee, Mutability::Not) = *tmp.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if self.tcx.erase_and_anonymize_regions(pointee)
            != self.tcx.erase_and_anonymize_regions(referent)
        {
            return None;
        }
        let call = self.consumer(at, *tmp)?;
        let TerminatorKind::Call {
            func,
            args,
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let (def, _) = func.const_fn_def()?;
        if !self
            .tcx
            .is_diagnostic_item(rustc_span::Symbol::intern("ptr_eq"), def)
            || args.len() != 2
            || !self.independent_slot(tmp.local)
            || (!self.exposed.contains(&tmp.local) && self.prior(*tmp, call)? != at)
            || call.block != at.block
            || self.run(at, call)? == 0
            || !md.loc_map[call]
                .iter()
                .any(|&i| md.move_paths[md.moves[i].path].place == *tmp)
        {
            return None;
        }
        // The pointer can come from an exposed reference (e.g. after
        // swap). It is the argument slot that must keep its value, not
        // the pointee. Check the complete straight-line suffix. Only
        // allow storage of other slots and formation of other addresses.
        for s in &self.mir[at.block].statements[at.statement_index + 1..call.statement_index] {
            match &s.kind {
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l)
                    if *l != tmp.local => {}
                StatementKind::Assign(a)
                    if a.0.as_local().is_some_and(|l| l != tmp.local)
                        && matches!(a.1, Rvalue::Ref(_,BorrowKind::Shared,p) | Rvalue::RawPtr(_,p)
                            if p.local!=tmp.local) => {}
                _ => return None,
            }
        }
        let i = args
            .iter()
            .position(|a| matches!(a.node,Operand::Move(q) if q==*tmp))?;
        let span = self.mir.source_info(call).span;
        let arg = args[i].span;
        if span.from_expansion()
            || span.is_dummy()
            || !span.contains(arg)
            || self.tcx.row_of(span) != self.tcx.row_of(span.shrink_to_hi())
            || !arg.source_equal(self.mir.source_info(at).span)
            || arg.from_expansion()
        {
            return None;
        }
        let callee = self.written_path(call, def)?;
        let source = Place::from(src.local);
        let holder = self.named(source);
        let after = at.successor_within_block();
        if let Some((loan, to)) = end {
            let (&start, bd) = self.bwf.borrow_set.location_map().get_index(loan.index?)?;
            if to != after
                || !self.ends(start, loan, at, to)
                || !self.real_edge(at, to)
                || loan.issue != format!("{start:?}")
                || bd.kind() != BorrowKind::Shared
                || PlaceId::new(self.tcx, bd.borrowed_place()) != loan.source.id
            {
                return None;
            }
            if holder.is_none() {
                let (dest, Rvalue::Ref(_, BorrowKind::Shared, place)) = self.assignment(start)?
                else {
                    return None;
                };
                if *dest != source
                    || *place != bd.borrowed_place()
                    || loan.receiver.is_some()
                    || start.successor_within_block() != at
                    || self.prior(source, at)? != start
                    || !self.mir.source_info(start).span.source_equal(arg)
                {
                    return None;
                }
            }
        } else {
            let (Fact::DirectLimit { holder: read, .. } | Fact::LastUse { holder: read, .. }) =
                p.fact()
            else {
                return None;
            };
            if read != holder.as_ref()? {
                return None;
            }
        }
        Some(PointerInput {
            address: at,
            after,
            call,
            source: PlaceId::new(self.tcx, source),
            passed: PlaceId::new(self.tcx, *tmp),
            holder,
            argument: i + 1,
            callee,
            spelling: None,
        })
    }

    pub(super) fn pointer_inputs(
        &self,
        proofs: &mut [Proven],
        md: &MoveData<'tcx>,
        rows: &marks::Rows,
    ) {
        let mut short = Vec::new();
        for p in proofs.iter_mut() {
            if p.both.is_some()
                || p.contrast.is_some()
                || p.departure.is_some()
                || p.capture.is_some()
                || p.execution.poll.is_some()
            {
                continue;
            }
            let Some(input) = self.pointer_input(p, md) else {
                continue;
            };
            p.execution.pointer_input = Some(input);
            let (a, b) = templates::render(p);
            if a.split_whitespace().count() > 25 || b.split_whitespace().count() > 25 {
                p.execution.pointer_input = None;
            } else if let (Fact::End { loan, .. }, Some(link)) =
                (p.fact(), &p.execution.pointer_input)
            {
                if link.holder.is_none() {
                    short.push((loan.source.id.clone(), link.call, loan.index));
                }
            }
        }
        if short.is_empty() {
            return;
        }
        // With two comparisons of the same place on a row, even
        // "the second pointer" is ambiguous. Use the exact written
        // calls, including their other arguments. The row chooses
        // presentation only, never which call or loan is involved.
        for p in proofs.iter_mut() {
            let Fact::End { loan, .. } = &p.fact else {
                continue;
            };
            let Some(link) = &mut p.execution.pointer_input else {
                continue;
            };
            let span = self.mir.source_info(link.call).span;
            if link.holder.is_some()
                || !short.iter().any(|(place, at, _)| {
                    *place == loan.source.id
                        && *at != link.call
                        && self.tcx.row_of(span) == self.tcx.row_of(self.mir.source_info(*at).span)
                })
            {
                continue;
            }
            let Some(text) = self
                .tcx
                .sess
                .source_map()
                .span_to_snippet(span)
                .ok()
                .filter(|s| {
                    s.len() <= 76
                        && s.split_whitespace().count() <= 4
                        && s.chars()
                            .all(|c| c.is_alphanumeric() || "_ :(),&".contains(c))
                })
            else {
                continue;
            };
            link.spelling = Some(text);
            let (a, b) = templates::render(p);
            if a.split_whitespace().count() > 25 || b.split_whitespace().count() > 25 {
                p.execution.pointer_input.as_mut().unwrap().spelling = None;
            }
        }
        // An earlier loan of this same binding can stay alive *past*
        // address formation. Its true exit is the normal call edge.
        for p in proofs {
            let Fact::End {
                loan,
                returning: Some(CallEnd::Named(name)),
                guard_end: None,
                possible: None,
                operand: None,
                link: None,
                secondary: None,
                purpose: None,
            } = p.fact()
            else {
                continue;
            };
            let MarkWitness::Edge(call, after) = p.domain.witness else {
                continue;
            };
            if loan.kind != LoanKind::Shared
                || loan.receiver.is_some()
                || loan.via.is_some()
                || loan.reborrow_through.is_some()
                || p.contrast.is_some()
                || p.both.is_some()
                || p.departure.is_some()
                || p.capture.is_some()
                || p.execution.poll.is_some()
                || !short.iter().any(|(place, at, index)| {
                    *place == loan.source.id && *at == call && *index != loan.index
                })
            {
                continue;
            }
            let Some(TerminatorKind::Call {
                func,
                target: Some(target),
                ..
            }) = self.term(call)
            else {
                continue;
            };
            let Some((&issue, data)) = loan
                .index
                .and_then(|k| self.bwf.borrow_set.location_map().get_index(k))
            else {
                continue;
            };
            let span = self.mir.source_info(issue).span;
            if span.is_dummy() || span.from_expansion() {
                continue;
            }
            let Some(&(line, _)) = rows.get(&self.tcx.row_of(span).0) else {
                continue;
            };
            if self.tcx.row_of(span).0 >= self.tcx.row_of(self.mir.source_info(call).span).0
                || loan.issue != format!("{issue:?}")
                || data.kind() != BorrowKind::Shared
                || PlaceId::new(self.tcx, data.borrowed_place()) != loan.source.id
                || !self.ends(issue, loan, call, after)
                || target.start_location() != after
                || !self.real_edge(call, after)
                || self.callee(call, func).as_ref() != Some(name)
            {
                continue;
            }
            p.execution.earlier_issue = Some(line);
            let (a, b) = templates::render(p);
            if a.split_whitespace().count() > 25 || b.split_whitespace().count() > 25 {
                p.execution.earlier_issue = None
            }
        }
    }
}
