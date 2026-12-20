//! Two loans of one place can end on the same dot. Identify each
//! from its own checked issue and consumer, never by the order of
//! those ends or by the proximity of a use on the displayed row.
use super::*;
use crate::row_space::RowOf;

#[derive(PartialEq, Eq, Serialize)]
pub(in super::super) enum Origin {
    Parameter { name: String, callee: String },
    Index(String),
    Method(String),
    Earlier(usize),
}

#[derive(PartialEq, Eq, Serialize)]
pub(in super::super) struct Outcome {
    #[serde(serialize_with = "location")]
    invoked: Location,
    #[serde(serialize_with = "location")]
    split: Location,
    local: PlaceId,
    pub choice: String,
}

#[derive(PartialEq, Eq, Serialize)]
pub(in super::super) struct EndOrigin {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comparison: Option<(String, usize, bool)>,
    #[serde(serialize_with = "location")]
    issue: Location,
    #[serde(serialize_with = "locations")]
    route: Vec<Location>,
    argument: usize,
    pub origin: Origin,
}

fn candidate(p: &Proven) -> Option<&Loan> {
    let Fact::End {
        loan,
        possible: None,
        operand: None,
        link: None,
        secondary: None,
        purpose: None,
        guard_end: None,
        ..
    } = p.fact()
    else {
        return None;
    };
    (loan.index.is_some()
        && loan.kind == LoanKind::Shared
        && loan.receiver.is_none()
        && loan.via.is_none()
        && loan.reborrow_through.is_none()
        && loan.source.id.projection.is_empty()
        && p.execution.earlier_issue.is_none()
        && p.execution.pointer_input.is_none()
        && p.both.is_none()
        && p.contrast.is_none()
        && p.departure.is_none()
        && p.capture.is_none()
        && p.execution.poll.is_none())
    .then_some(loan)
}

impl Compiler<'_, '_> {
    // Name a flat Option test only when the result of this very
    // receiver call is the discriminant input. The None end is the
    // switch edge. The Some end is a read of field 0, not an end
    // deeper in the arm conditional on another operation.
    fn tested_result(
        &self,
        p: &Proven,
        start: &Proven,
        call: Location,
        method: &str,
    ) -> Option<Outcome> {
        if templates::prefix(p).as_deref() != Some("On this path, ") {
            return None;
        }
        let (split, leg) = p.arm?;
        let Cue::Enum {
            source,
            choice: Choice::Variant(choice),
            ..
        } = self.single_cue(split, leg)?
        else {
            return None;
        };
        if !source.projection.is_empty() || self.exposed.contains(&source.local) {
            return None;
        }
        let invoked = match &start.execution.written {
            Some(Written::Method { .. }) => {
                let TerminatorKind::Call {
                    target: Some(to), ..
                } = self.term(call)?
                else {
                    return None;
                };
                self.mir.terminator_loc(*to)
            }
            None => call,
            _ => return None,
        };
        if self.definitions.get(&source.local)?.as_slice() != [invoked] {
            return None;
        }
        let TerminatorKind::Call {
            func,
            destination,
            target: Some(to),
            ..
        } = self.term(invoked)?
        else {
            return None;
        };
        let ty::Adt(adt, _) = destination.ty(self.mir, self.tcx).ty.kind() else {
            return None;
        };
        if !self
            .tcx
            .is_lang_item(adt.did(), rustc_hir::LangItem::Option)
            || self.tcx.item_name(func.const_fn_def()?.0).as_str() != method
            || destination.as_local() != Some(source.local)
            || to != &split.block
        {
            return None;
        }
        let MarkWitness::Edge(at, after) = p.domain.witness else {
            return None;
        };
        match choice.as_str() {
            "None" if (at, after) == (split, leg) => {}
            "Some" if after == at.successor_within_block() => {
                let (slot, Rvalue::Use(operand)) = self.assignment(at)? else {
                    return None;
                };
                let q = operand.place()?;
                if !self.mir.local_decls[slot.as_local()?].is_user_variable()
                    || q.local != source.local
                    || !matches!(&q.projection[..],[ProjectionElem::Downcast(_,v),ProjectionElem::Field(f,_)]
                        if f.index()==0 && self.tcx.is_lang_item(adt.variant(*v).def_id,rustc_hir::LangItem::OptionSome))
                {
                    return None;
                }
                self.run(leg, at)?;
            }
            _ => return None,
        }
        Some(Outcome {
            invoked,
            split,
            local: source,
            choice,
        })
    }

    fn identify_end(&self, p: &Proven, start: &Proven, rows: &marks::Rows) -> Option<EndOrigin> {
        let loan = candidate(p)?;
        let MarkWitness::Edge(at, after) = p.domain.witness else {
            return None;
        };
        let Fact::Borrow {
            loan: input,
            to:
                Some(Destination::Call {
                    argument,
                    callee,
                    at: label,
                    ..
                }),
            usage,
            formatting: None,
        } = start.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(issue)) = start.domain.witness else {
            return None;
        };
        let call = *start.route.last()?;
        if input != loan
            || start.domain.body != p.domain.body
            || self.at_issue(issue).as_ref() != Some(loan)
            || start.route.first() != Some(&issue)
            || *label != format!("{call:?}")
            || !self.ends(issue, loan, at, after)
        {
            return None;
        }
        let origin = match (&start.execution.written, usage) {
            (Some(Written::Index(code)), _) if *argument == 1 => Origin::Index(code.clone()),
            (
                None,
                Some(BorrowUse::Argument {
                    kind: LoanKind::Shared,
                    ..
                }),
            ) => {
                let slot = start.execution.input.as_ref()?;
                if slot.receiver {
                    return None;
                }
                Origin::Parameter {
                    name: slot.name.clone()?,
                    callee: callee.clone(),
                }
            }
            (Some(Written::Method { method, .. }), _) if *argument == 1 => {
                Origin::Method(method.clone())
            }
            (None, _) if *argument == 1 && start.execution.input.as_ref()?.receiver => {
                Origin::Method(callee.clone())
            }
            (Some(Written::Coercion), _) => {
                let span = self.mir.source_info(issue).span;
                let end = self.mir.source_info(at).span;
                if span.is_dummy()
                    || span.from_expansion()
                    || end.is_dummy()
                    || self.tcx.row_of(span).0 >= self.tcx.row_of(end).0
                {
                    return None;
                }
                Origin::Earlier(rows.get(&self.tcx.row_of(span).0)?.0)
            }
            _ => return None,
        };
        let outcome = if let Origin::Method(name) = &origin {
            self.tested_result(p, start, call, name)
        } else {
            None
        };
        // The false edge of one test may be drawn at an else-if
        // that tests the very same expression again. Name the
        // decision behind this edge, not the one at the anchor.
        let comparison = if outcome.is_none()
            && p.arm() == Some((at, after))
            && templates::prefix(p).as_deref() == Some("On this path, ")
        {
            self.exit_comparison(at, after, rows)
        } else {
            None
        };
        Some(EndOrigin {
            outcome,
            comparison,
            issue,
            argument: *argument,
            route: start.route.clone(),
            origin,
        })
    }

    fn exit_comparison(
        &self,
        at: Location,
        after: Location,
        rows: &marks::Rows,
    ) -> Option<(String, usize, bool)> {
        let Cue::Comparison {
            written: Some(code),
            value,
            ..
        } = self.single_cue(at, after)?
        else {
            return None;
        };
        let span = self.mir.source_info(at).span;
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let src = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        if src.split_whitespace().ne(code.split_whitespace()) {
            return None;
        }
        Some((code, rows.get(&self.tcx.row_of(span).0)?.0, value))
    }

    // A folded branch may attach its entry to an earlier loop exit or
    // the start of a previous arm. An end on the deciding SwitchInt
    // belongs to the test itself when issue and switch are on that
    // same source row. Layout resolves the precise column, which
    // may be a field even when the proposal was for its parent.
    fn test_row(
        &self,
        p: &Proven,
        starts: &[usize],
        proofs: &[Proven],
        rows: &marks::Rows,
        nodes: &[roxmltree::Node<'_, '_>],
    ) -> Option<usize> {
        let Fact::End { loan, .. } = p.fact() else {
            return None;
        };
        let MarkWitness::Edge(at, to) = p.domain.witness else {
            return None;
        };
        if self.mir.terminator_loc(at.block) != at
            || p.capture.is_some()
            || !matches!(
                self.mir[at.block].terminator().kind,
                TerminatorKind::SwitchInt { .. }
            )
        {
            return None;
        }
        let old = nodes.get(p.node)?;
        let span = self.mir.source_info(at).span;
        if old.attribute("data-rv-kind") != Some("dot") || span.is_dummy() || span.from_expansion()
        {
            return None;
        }
        let line = rows.get(&self.tcx.row_of(span).0)?.0;
        if line <= old.attribute("data-rv-line")?.parse::<usize>().ok()? {
            return None;
        }
        let issue = starts.iter().find_map(|&k| {
            let start = &proofs[k];
            let Fact::Borrow { loan: input, .. } = start.fact() else {
                return None;
            };
            let MarkWitness::Point(Cut::At(issue)) = start.domain.witness else {
                return None;
            };
            let src = self.mir.source_info(issue).span;
            (start.domain.body == p.domain.body
                && input == loan
                && !src.is_dummy()
                && !src.from_expansion()
                && self.tcx.row_of(src) == self.tcx.row_of(span))
            .then_some(issue)
        })?;
        if self.at_issue(issue).as_ref() != Some(loan) || !self.ends(issue, loan, at, to) {
            return None;
        }
        Some(line)
    }

    // A reference can be replaced on a loop back edge. At the same
    // exit the checker may stop tracking the initial and a later loan
    // of the same place. The initial receiver is not a discriminator
    // for the later one. Use the locations of the actual issuances.
    fn split_origins(&self, proofs: &mut [Proven], rows: &marks::Rows) {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (i, p) in proofs.iter().enumerate() {
            let Fact::End {
                loan,
                possible: Some(_),
                link: None,
                operand: None,
                secondary: None,
                purpose: None,
                guard_end: None,
                returning: None,
            } = p.fact()
            else {
                continue;
            };
            let MarkWitness::Edge(a, b) = p.domain.witness else {
                continue;
            };
            if loan.kind == LoanKind::Mutable && loan.via.is_none() && self.real_edge(a, b) {
                groups
                    .entry((p.node, loan.source.id.clone(), a, b))
                    .or_default()
                    .push(i);
            }
        }
        for group in groups.values().filter(|v| v.len() > 1) {
            let mut lines = BTreeSet::new();
            let edits: Option<Vec<_>> = group
                .iter()
                .map(|&i| {
                    let p = &proofs[i];
                    let Fact::End { loan, .. } = p.fact() else {
                        return None;
                    };
                    let (&issue, data) =
                        self.bwf.borrow_set.location_map().get_index(loan.index?)?;
                    let src = self.mir.source_info(issue).span;
                    if p.execution.earlier_issue.is_some()
                        || src.is_dummy()
                        || src.from_expansion()
                        || !matches!(data.kind(), BorrowKind::Mut { .. })
                        || PlaceId::new(self.tcx, data.borrowed_place()) != loan.source.id
                        || self.at_issue(issue).as_ref() != Some(loan)
                    {
                        return None;
                    }
                    let line = rows.get(&self.tcx.row_of(src).0)?.0;
                    lines.insert(line).then_some((i, line))
                })
                .collect();
            let Some(edits) = edits else { continue };
            let mut fit = true;
            for (i, line) in edits {
                proofs[i].execution.earlier_issue = Some(line);
                let (a, b) = templates::render(&proofs[i]);
                fit &= a.split_whitespace().count() <= 25 && b.split_whitespace().count() <= 25;
            }
            if !fit {
                for &i in group {
                    proofs[i].execution.earlier_issue = None;
                }
            }
        }
    }

    pub(super) fn distinguish_ends(
        &self,
        proofs: &mut [Proven],
        rows: &marks::Rows,
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        self.split_origins(proofs, rows);
        let mut starts = BTreeMap::<_, Vec<_>>::new();
        for (i, p) in proofs.iter().enumerate() {
            if let Fact::Borrow { loan, .. } = p.fact() {
                if let Some(k) = loan.index {
                    starts.entry(k).or_default().push(i);
                }
            }
        }
        for i in 0..proofs.len() {
            if let Fact::End { loan, .. } = proofs[i].fact() {
                if let Some(target) = loan
                    .index
                    .and_then(|l| starts.get(&l))
                    .and_then(|ix| self.test_row(&proofs[i], ix, proofs, rows, nodes))
                {
                    proofs[i].execution.test_row = Some(target);
                }
            }
        }
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (i, p) in proofs.iter().enumerate() {
            if let Some(q) = candidate(p) {
                groups
                    .entry((p.node, q.source.id.local))
                    .or_default()
                    .push(i);
            }
        }
        if groups.values().all(|g| g.len() < 2) {
            return;
        }
        for group in groups.values().filter(|g| g.len() > 1) {
            let mut loans = BTreeSet::new();
            let mut seen = vec![];
            let mut edits = vec![];
            for &i in group {
                let end = &proofs[i];
                let loan = candidate(end).unwrap();
                if !loans.insert(loan.index) {
                    break;
                }
                // A repeated proof on a dot and an arrow must give
                // the same route and student-facing description.
                seen.clear();
                for &j in starts.get(&loan.index.unwrap()).into_iter().flatten() {
                    if let Some(c) = self.identify_end(end, &proofs[j], rows) {
                        if !seen.contains(&c) {
                            seen.push(c);
                        }
                    }
                }
                if seen.len() != 1 {
                    break;
                }
                edits.push(seen.pop().unwrap());
            }
            if edits.len() != group.len()
                || edits
                    .iter()
                    .enumerate()
                    .any(|(i, p)| edits[..i].iter().any(|q| q.origin == p.origin))
            {
                continue;
            }
            // Wording can trigger a clarification, never prove it.
            if !group[1..]
                .iter()
                .all(|&i| templates::render(&proofs[i]) == templates::render(&proofs[group[0]]))
            {
                continue;
            }
            let mut fit = true;
            for (&i, edit) in group.iter().zip(edits) {
                proofs[i].execution.end_origin = Some(edit);
                let (a, b) = templates::render(&proofs[i]);
                fit &= a.split_whitespace().count() <= 25 && b.split_whitespace().count() <= 25;
            }
            if !fit {
                for &i in group {
                    proofs[i].execution.end_origin = None;
                }
            }
        }
    }
}

// One guard reference, with one end on *each* outcome of the same
// switch. Keep both certificates and the original paths. A second
// guard or an earlier short circuit cannot supply a missing outcome.
pub(in super::super) fn guard_ends(
    tcx: TyCtxt<'_>,
    bodies: &BTreeMap<u32, rustc_hir::def_id::LocalDefId>,
    proofs: &mut [Proven],
) {
    let mut groups = BTreeMap::new();
    for (i, p) in proofs.iter().enumerate() {
        groups.entry(p.node()).or_insert_with(Vec::new).push(i);
    }
    // Placement can bring a guard loan to a dot whose ends were
    // collected first. All the pattern views issued together in one
    // block precede the test and its releases. Keep unrelated loans
    // and other pattern alternatives in their existing relative order.
    for ids in groups.values().filter(|g| g.len() >= 2) {
        for (k, &i) in ids.iter().enumerate().skip(1) {
            let p = &proofs[i];
            let Some(arm) = p.execution.guard_attempt else { continue };
            let MarkWitness::Point(Cut::At(at)) = p.domain.witness else { continue };
            let Some(first) = ids[..k].iter().position(|&j| {
                let end = &proofs[j];
                let Fact::End { loan, .. } = end.fact() else { return false };
                end.domain.body == p.domain.body && ids.iter().any(|&s| {
                    let start = &proofs[s];
                    start.domain.body == p.domain.body && start.execution.guard_attempt == Some(arm)
                        && matches!(start.domain.witness, MarkWitness::Point(Cut::At(q)) if q.block == at.block)
                        && matches!(start.fact(), Fact::Borrow { loan: other, .. } if loan == other)
                })
            }) else { continue };
            for j in (first + 1..=k).rev() {
                proofs.swap(ids[j - 1], ids[j]);
            }
        }
    }
    for ids in groups.values().filter(|g| g.len() >= 3) {
        for seq in ids.windows(3) {
            let Some(&first) = seq.iter().find(|&&i| {
                matches!(
                    proofs[i].fact(),
                    Fact::Borrow {
                        usage: Some(BorrowUse::Guard { .. }),
                        ..
                    }
                )
            }) else {
                continue;
            };
            let begin = &proofs[first];
            let Fact::Borrow {
                loan,
                usage: Some(BorrowUse::Guard { binding, .. }),
                ..
            } = begin.fact()
            else {
                continue;
            };
            let body = begin.domain.body.def_index();
            if loan.kind != LoanKind::Shared
                || loan.index.is_none()
                || loan.receiver.is_some()
                || loan.via.is_some()
                || loan.reborrow_through.is_some()
                || seq.iter().any(|&i| {
                    let p = &proofs[i];
                    p.domain.body != begin.domain.body
                        || p.capture.is_some()
                        || p.both.is_some()
                        || p.contrast.is_some()
                        || p.departure.is_some()
                        || p.expansion.is_some()
                        || p.execution.phrase.is_some()
                        || p.execution.poll.is_some()
                        || !p.execution.early_exits.is_empty()
                })
            {
                continue;
            }
            let Some(&def) = bodies.get(&body) else {
                continue;
            };
            let mir = &crate::portable::get_body_with_borrowck_facts(tcx, def).body;
            let leg = |i: usize| {
                let p = &proofs[i];
                let Fact::End {
                    loan: q,
                    secondary: None,
                    possible: None,
                    purpose: None,
                    link: None,
                    guard_end: None,
                    returning: None,
                    operand: None,
                } = p.fact()
                else {
                    return None;
                };
                let MarkWitness::Edge(at, to) = p.domain.witness else {
                    return None;
                };
                let (split, entry) = p.arm()?;
                if q != loan
                    || p.cue().is_some()
                    || p.execution.earlier_issue.is_some()
                    || p.execution.pointer_input.is_some()
                    || p.execution.end_origin.is_some()
                    || templates::prefix(p).as_deref() != Some("On this path, ")
                {
                    return None;
                }
                if (at, to) != (split, entry)
                    && !(at.block == entry.block
                        && to == at.successor_within_block()
                        && mir[at.block].statements[..at.statement_index]
                            .iter()
                            .all(|s| {
                                matches!(
                                    s.kind,
                                    StatementKind::StorageDead(_)
                                        | StatementKind::StorageLive(_)
                                        | StatementKind::FakeRead(_)
                                )
                            }))
                {
                    return None;
                }
                Some((split, entry))
            };
            let mut branches = seq.iter().filter_map(|&i| leg(i));
            let (Some((x, a)), Some((y, b))) = (branches.next(), branches.next()) else {
                continue;
            };
            if x != y || a == b || mir.terminator_loc(x.block) != x {
                continue;
            }
            let TerminatorKind::SwitchInt { targets, .. } = &mir[x.block].terminator().kind else {
                continue;
            };
            if targets.all_targets().len() != 2
                || ![a, b].iter().all(|p| {
                    targets.all_targets().contains(&p.block)
                        && *p == p.block.start_location()
                        && !mir[p.block].is_cleanup
                })
            {
                continue;
            }
            let binding = binding.clone();
            proofs.swap(seq[0], first);
            proofs[seq[1]].execution.phrase = Some(templates::Phrase::GuardLoan { binding });
            proofs[seq[2]].execution.phrase = Some(templates::Phrase::GuardExits);
        }
    }
}
