//! The reference slot can be initialized while loans of distinct
//! fields restrict the pointee. The holder's ordinary style does not
//! imply that the student can read every field through that reference.
use super::*;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;

impl<'tcx> State<'_, 'tcx> {
    // A parameter may be reassigned *later*. To identify a loan
    // issued from the original input, walk all real incoming paths
    // back to entry and reject any intervening slot definition.
    pub(super) fn initial_parameter(c: &Compiler<'_, 'tcx>, l: Local, at: Location) -> bool {
        if !c.mir.args_iter().any(|arg| arg == l) || c.exposed.contains(&l) {
            return false;
        }
        let mut work = vec![at];
        let mut seen = BTreeSet::new();
        while let Some(q) = work.pop() {
            if !seen.insert(q) || q == Location::START {
                continue;
            }
            let mut incoming = false;
            for &prev in c.prev.get(&q).into_iter().flatten() {
                if !c.real_edge(prev, q) {
                    continue;
                }
                if c.definitions.get(&l).is_some_and(|xs| xs.contains(&prev))
                    || c.uses.storage.contains(&(l, prev))
                {
                    return false;
                }
                incoming = true;
                work.push(prev);
            }
            if !incoming {
                return false;
            }
        }
        seen.contains(&Location::START)
    }

    // A loop body's unit result belongs to the whole block in MIR.
    // Check the cut on both sides of its implicit unit assignment,
    // up to the actual end of storage for this exact reference.
    fn final_field_cuts(
        c: &Compiler<'_, 'tcx>,
        l: Local,
        visit: &BTreeSet<Location>,
        rows: &marks::Rows,
        row: usize,
    ) -> Option<BTreeSet<Location>> {
        use crate::row_space::RowOf;
        let mut batch = Self::closing_cuts(c, rows, visit, row);
        for &at in &batch.clone() {
            let (dest, Rvalue::Use(Operand::Constant(_))) = c.assignment(at)? else {
                return None;
            };
            if !dest.ty(c.mir, c.tcx).ty.is_unit() || dest.local == l {
                return None;
            }
            let next = at.successor_within_block();
            let statement = c.mir[next.block].statements.get(next.statement_index)?;
            let span = statement.source_info.span;
            // A parameter's lifetime need not end with the local
            // iteration variable. A for loop disposes of that variable
            // after assigning unit for the body, before the back edge.
            // Require both neighboring cuts and the original input on
            // each side. Never borrow a cut from a subsequent iteration.
            if Self::initial_parameter(c, l, at)
                && Self::initial_parameter(c, l, next)
                && matches!(statement.kind,StatementKind::StorageDead(k) if k != l)
                && span.is_desugaring(rustc_span::DesugaringKind::ForLoop)
                && span.source_callsite().contains(c.mir.source_info(at).span)
                && rows.get(&c.tcx.end_row_of(span.source_callsite()).0)?.0 == row + 1
                && visit.contains(&next)
                && c.normal_step(at, next)
            {
                batch.insert(next);
                continue;
            }
            if !matches!(statement.kind,StatementKind::StorageDead(k) if k==l)
                || !visit.contains(&next)
                || !c.real_edge(at, next)
                || span.is_dummy()
                || span.from_expansion()
                || rows.get(&c.tcx.row_of(span).0)?.0 != row + 1
            {
                return None;
            }
            batch.insert(next);
        }
        (!batch.is_empty()).then_some(batch)
    }

    pub(super) fn loans_of_fields(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        l: Local,
        at: Location,
    ) -> Option<Vec<Loan>> {
        self.field_loans(c, l, at, false)
    }

    fn field_loans(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        l: Local,
        at: Location,
        with_capture: bool,
    ) -> Option<Vec<Loan>> {
        self.loans.seek_before_primary_effect(at);
        let mut live = Vec::new();
        let mut fields = BTreeSet::new();
        for index in self.loans.get().iter() {
            let k = index.index();
            let (&issue, data) = c.bwf.borrow_set.location_map().get_index(k)?;
            let origin = data.borrowed_place();
            if origin.local != l {
                continue;
            }
            let Some((ProjectionElem::Field(_, _), base)) = origin.projection.split_last() else {
                return None;
            };
            // Rust field syntax here uses only the built-in auto-deref
            // of &mut and Box. A user Deref would require a call proof.
            if base.is_empty()
                || base.iter().any(|v| !matches!(v, ProjectionElem::Deref))
                || origin
                    .iter_projections()
                    .take(base.len())
                    .enumerate()
                    .any(|(i, (place, _))| i != 0 && !place.ty(c.mir, c.tcx).ty.is_box())
                || c.mir.source_info(issue).span.from_expansion()
                || issue == at
                || !issue.dominates(at, c.mir.basic_blocks.dominators())
                || !c.continuous(k, at)
                // A method receiver can reserve a mutable borrow while
                // Rust evaluates the arguments. Only describe it as
                // exclusive once every path has activated it. Check
                // both forward and back from each actual visible gap.
                || c.phase_at(k, at) != Some(Phase::Active)
                || Self::replay_active(c, k, at) != Some(true)
            {
                return None;
            }
            let parameter =
                Self::initial_parameter(c, l, issue) && Self::initial_parameter(c, l, at);
            if !parameter
                && !(c.unique_reference(l, issue).is_some()
                    && c.unique_reference(l, issue) == c.unique_reference(l, at))
            {
                return None;
            }
            let mut loan = c.kind(k)?;
            let exact = c.named(origin)?;
            // A closure may store either an &mut to a field or a
            // unique immutable borrow of a reference. Check the typed
            // upvar and its actual slot in the closure aggregate.
            if with_capture
                && parameter
                && loan.kind == LoanKind::Unique
                && c.captured_borrow(k, &exact)? == (k, LoanKind::Mutable)
            {
                loan.kind = LoanKind::Mutable;
                loan.needs_mut = c.mut_binding(origin);
            }
            if loan.index != Some(k)
                || loan.source != exact
                || !fields.insert(exact.id)
                || !matches!(loan.kind, LoanKind::Mutable | LoanKind::Shared)
            {
                return None;
            }
            live.push(loan)
        }
        // Describe all the fields with one or two restrictions. A
        // shared loan by itself does not prohibit a whole shared read.
        if !(1..=2).contains(&live.len()) || !live.iter().any(|x| x.kind == LoanKind::Mutable) {
            return None;
        }
        live.sort_by_key(|v| (v.kind == LoanKind::Shared, v.index));
        Some(live)
    }

    pub(super) fn active_fields(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
        n: Node<'_, '_>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        rows: &marks::Rows,
    ) -> Option<FieldBorrows> {
        let Fact::Access {
            place,
            access: Access::ReferenceSlot,
            ..
        } = &p.fact
        else {
            return None;
        };
        let l = place.id.local;
        if place.ty != Category::MutRef
            || !place.id.projection.is_empty()
            || p.execution.shared_target.is_some()
            || p.capture.is_some()
            || p.cue.is_some()
            || p.arm.is_some()
            || n.attribute("data-rv-state") != Some("full_privilege")
            || match n.attribute("data-rv-kind")? {
                "line" => !n.attribute("data-rv-leg").unwrap_or("").is_empty(),
                "branch_line" => {
                    n.attribute("data-rv-leg")?.is_empty()
                        || !matches!(&p.domain.witness,MarkWitness::DrawnSpan{arms,..} if !arms.is_empty())
                }
                _ => true,
            }
            || c.named(Place::from(l))?.ne(place)
            || c.exposed.contains(&l)
            || !matches!(c.mir.local_decls[l].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
        {
            return None;
        }
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        let (visit, _) = Self::sampling_points(c, &p.domain.witness)?;
        let mut points = BTreeSet::new();
        let mut interior = Vec::new();
        for row in lo..hi {
            if let Some(batch) = cuts.get(&row) {
                // The selected path must cross the actual gap. Include
                // all other cuts unless a sibling arm dominates them
                // or every incoming path has already returned. A new
                // use after the last one must not inherit an old loan.
                if batch.is_disjoint(&visit) {
                    return None;
                }
                let mut visible = batch.clone();
                Self::remove_sibling_cuts(c, &p.domain.witness, &visit, &mut visible);
                points.extend(visible.into_iter().filter(|q| {
                    visit.contains(q) || !c.returned_before_retirement(*q, lo, rows)
                }));
            } else if lo + 1 == hi && n.attribute("data-rv-kind") == Some("line") {
                points.extend(Self::final_field_cuts(c, l, &visit, rows, row)?);
            } else if lo < row && row + 1 < hi && n.attribute("data-rv-kind") == Some("line") {
                interior.push(row);
            } else {
                return None;
            }
        }
        let loans = self.field_loans(c, l, *points.first()?, true)?;
        if !interior.is_empty() {
            // Lines inside the closure belong to a different MIR
            // body. Fill a missing row only inside the exact span of
            // the captured field and check the completed environment.
            use crate::row_space::RowOf;
            let first = loans.first()?;
            let k = first.index?;
            let (&issue, data) = c.bwf.borrow_set.location_map().get_index(k)?;
            let (_, init) = c.capture_slot(issue, &first.source.id, LoanKind::Mutable)?;
            let span = c.mir.source_info(issue).span;
            if !matches!(
                data.kind(),
                BorrowKind::Mut {
                    kind: MutBorrowKind::ClosureCapture
                }
            ) || span.is_dummy()
                || span.from_expansion()
                || span != c.mir.source_info(init).span
                || !visit.contains(&issue)
                || rows.get(&c.tcx.row_of(span).0)?.0 != lo
                || rows.get(&c.tcx.end_row_of(span).0)?.0 + 1 != hi
                || init != issue.successor_within_block()
                || !c.normal_step(issue, init)
            {
                return None;
            }
            let end = init.successor_within_block();
            if !c.normal_step(init, end) || !visit.contains(&init) || !visit.contains(&end) {
                return None;
            }
            points.extend([init, end]);
        }
        let paths = self.paths(l)?;
        for &q in &points {
            self.reference_slot(c, Place::from(l), &paths, q)?;
            if self.field_loans(c, l, q, true)? != loans {
                return None;
            }
        }
        let mut captures = Vec::new();
        for loan in &loans {
            let key = loan.index?;
            let original = c.kind(key)?;
            if original.kind == LoanKind::Unique {
                let (&issue, data) = c.bwf.borrow_set.location_map().get_index(key)?;
                if !matches!(
                    data.kind(),
                    BorrowKind::Mut {
                        kind: MutBorrowKind::ClosureCapture
                    }
                ) || loan.kind != LoanKind::Mutable
                    || original.source != loan.source
                {
                    return None;
                }
                let (slot, _) = c.capture_slot(issue, &loan.source.id, LoanKind::Mutable)?;
                captures.push((original, slot));
            }
        }
        Some(FieldBorrows {
            loans,
            captures,
            lines: vec![],
            part: None,
            cuts: points.into_iter().collect(),
        })
    }

    /// The exclusive loans in force at `at` that went through the
    /// reference in `l`, whatever they borrowed of its target: a field of
    /// a field, an element, what a pattern matched.
    fn lent_through(&mut self, c: &Compiler<'_, 'tcx>, l: Local, at: Location) -> Vec<usize> {
        self.loans.seek_before_primary_effect(at);
        let live = self.loans.get().iter().map(|k| k.index()).collect::<Vec<_>>();
        live.into_iter().filter(|&k| {
            let Some((_, data)) = c.bwf.borrow_set.location_map().get_index(k) else {
                return false;
            };
            let origin = data.borrowed_place();
            origin.local == l
                && origin.projection.first() == Some(&ProjectionElem::Deref)
                && matches!(data.kind(), BorrowKind::Mut { .. })
                && c.phase_at(k, at).is_some_and(|p| !p.reserved())
                // (Up to the call that activates it, it is only reserved.)
                && !matches!(data.activation_location(), TwoPhaseActivation::ActivatedAt(call) if call == at)
        }).collect()
    }

    /// The same restriction in the gaps of a stroke in which rustc refuses
    /// even a read of the whole target. They have to be next to each other;
    /// the loans may differ from gap to gap and from arm to arm.
    fn active_target(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
        n: Node<'_, '_>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        rows: &marks::Rows,
    ) -> Option<FieldBorrows> {
        use crate::row_space::RowOf;
        let Fact::Access { place, access: Access::ReferenceSlot, .. } = &p.fact else {
            return None;
        };
        let l = place.id.local;
        if place.ty != Category::MutRef
            || !place.id.projection.is_empty()
            || p.execution.shared_target.is_some()
            || p.capture.is_some()
            || p.cue.is_some()
            || p.arm.is_some()
            // (A jump goes beside code its path does not run, and is proved
            // where other paths have joined it.)
            || n.attribute("data-rv-jump").is_some()
            || n.attribute("data-rv-state") != Some("full_privilege")
            || !matches!(n.attribute("data-rv-kind")?, "line" | "branch_line")
            || !matches!(c.mir.local_decls[l].ty.kind(), ty::Ref(_, _, m) if m.is_mut())
        {
            return None;
        }
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        let (visit, _) = Self::sampling_points(c, &p.domain.witness)?;
        let mut points = BTreeSet::new();
        let mut loans = BTreeSet::new();
        let (mut lent, mut free) = (Vec::new(), Vec::new());
        let arm = n.attribute("data-rv-mark").and_then(MarkHandle::parse).and_then(|m| {
            let MarkHandle::Stroke { leg, .. } = m else { return None };
            let (branch, i) = leg.0.last()?;
            super::rails::selection(c, branch.0, *i)
        });
        for row in lo..hi {
            let mut gap = Self::gap(c, cuts, &visit, row);
            if let Some((arm, _)) = arm {
                gap = Self::of_arm(c, rows, arm, row, false, &gap).unwrap_or_default();
            }
            if gap.is_empty() {
                continue;
            }
            // Within the expression that borrows, a closure's body, the
            // reborrow is what one uses there.
            let within = |k: usize| c.bwf.borrow_set.location_map().get_index(k).is_some_and(|(&issue, _)| {
                let span = c.mir.source_info(issue).span.source_callsite();
                rows.get(&c.tcx.row_of(span).0).zip(rows.get(&c.tcx.end_row_of(span).0))
                    .is_some_and(|(a, z)| a.0 <= row && row < z.0)
            });
            let live = gap.iter().map(|&q| self.lent_through(c, l, q).into_iter().filter(|&k| !within(k)).collect::<Vec<_>>())
                .collect::<Vec<_>>();
            if live.iter().any(Vec::is_empty) {
                free.push(row);
            } else {
                lent.push(row);
                points.extend(gap);
                loans.extend(live.into_iter().flatten());
            }
        }
        // A row without a point of its own lies inside one statement and
        // goes with the lent gaps on both its sides.
        let (from, to) = (*lent.first()?, *lent.last()? + 1);
        if free.iter().any(|row| (from..to).contains(row)) {
            return None;
        }
        let part = ((from, to) != (lo, hi)).then_some((from, to));
        if part.is_some() && n.has_tag_name("line") {
            return None;
        }
        let first = *points.first()?;
        let named = self.field_loans(c, l, first, false)
            .filter(|named| points.iter().all(|&q| self.field_loans(c, l, q, false).as_ref() == Some(named)));
        let mut lines = BTreeSet::new();
        if named.is_none() {
            for k in loans {
                let (&issue, _) = c.bwf.borrow_set.location_map().get_index(k)?;
                let span = c.mir.source_info(issue).span.source_callsite();
                lines.insert(rows.get(&c.tcx.row_of(span).0)?.0);
            }
        }
        Some(FieldBorrows {
            loans: named.unwrap_or_default(),
            captures: vec![],
            lines: lines.into_iter().collect(),
            part,
            cuts: points.into_iter().collect(),
        })
    }

    /// "`r` holds a mutable reference here." is proved at one point. Ask in
    /// each gap the line crosses instead, in an arm at that arm's. Gives
    /// what the proof was, for a line that turns out not to be lent.
    fn held_in_every_gap(
        &self,
        c: &Compiler<'_, 'tcx>,
        p: &mut Proven,
        n: Node<'_, '_>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        rows: &marks::Rows,
    ) -> Option<(Fact, MarkWitness)> {
        let Fact::Caption { label: captions::Label::Holding { place, arm: None, .. } } = &p.fact else {
            return None;
        };
        if place.ty != Category::MutRef
            || !place.id.projection.is_empty()
            || n.attribute("data-rv-jump").is_some()
        {
            return None;
        }
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        let mut points = BTreeSet::new();
        let leg = match n.attribute("data-rv-mark").and_then(MarkHandle::parse) {
            Some(MarkHandle::Stroke { leg, .. }) => leg.0,
            _ => return None,
        };
        let arm = match leg.last() {
            Some(&(branch, i)) => Some(super::rails::selection(c, branch.0, i)?.0),
            None => None,
        };
        for row in lo..hi {
            let visit = c.reachable.iter().copied().filter(|&at| {
                !c.mir[at.block].is_cleanup && !c.returned_before_retirement(at, row + 1, rows)
            }).collect();
            let gap = Self::gap(c, cuts, &visit, row);
            points.extend(match arm {
                Some(arm) => Self::of_arm(c, rows, arm, row, false, &gap).unwrap_or_default(),
                None => gap,
            });
        }
        if points.is_empty() {
            return None;
        }
        let fact = Fact::Access {
            place: place.clone(),
            access: Access::ReferenceSlot,
            span: SpanProof { samples: points.len(), filtered: true, cyclic: false },
            copy: false,
            owned_type: None,
            holder: None,
            readable_fields: vec![],
            gap: None,
            iterator: false,
            cleanup_holder: None,
        };
        let witness = MarkWitness::Union(points.into_iter().map(|at| MarkWitness::Point(Cut::Before(at))).collect());
        Some((std::mem::replace(&mut p.fact, fact), std::mem::replace(&mut p.domain.witness, witness)))
    }

    pub(in super::super) fn fields_of_held_references(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        out: &mut [Proven],
        nodes: &[Node<'_, '_>],
        rows: &marks::Rows,
    ) {
        let is_holder = |p: &Proven| matches!(&p.fact, Fact::Access{place,access:Access::ReferenceSlot,..}
            | Fact::Caption{label:captions::Label::Holding{place,arm:None,..}} if place.ty==Category::MutRef);
        if !out.iter().any(is_holder) {
            return;
        }
        let cuts = Self::visible_cuts(c, rows);
        for p in out {
            let Some(&n) = nodes.get(p.node) else {
                continue;
            };
            let held = self.held_in_every_gap(c, p, n, &cuts, rows);
            if let Some(detail) = self.active_fields(c, p, n, &cuts, rows)
                .or_else(|| self.active_target(c, p, n, &cuts, rows))
            {
                if !detail.lines.is_empty() {
                    p.evidence.push_str(&format!(
                        "; lent from L{:?} at {:?}", detail.lines, detail.cuts
                    ));
                }
                for loan in &detail.loans {
                    p.evidence.push_str(&format!(
                        "; {:?} of {} at {} through {:?}",
                        loan.kind, loan.source.name, loan.issue, detail.cuts
                    ));
                }
                p.execution.field_borrows = Some(Box::new(detail));
            } else if let Some((fact, witness)) = held {
                p.fact = fact;
                p.domain.witness = witness;
            }
        }
    }
}
