use super::*;

impl Compiler<'_, '_> {
    pub(super) fn discarded_reference(
        &self,
        maker: Location,
        after: Location,
        dest: &Named,
    ) -> Option<Bound> {
        use rustc_hir::{
            intravisit::{self, Visitor},
            ExprKind, LetStmt, PatKind,
        };
        let (at, issue) = self.tracking_temp(dest.id.local)?;
        if at != maker || issue != after || !dest.id.projection.is_empty() {
            return None;
        }
        let (hold, Rvalue::Ref(_, BorrowKind::Shared, _)) = self.assignment(issue)? else {
            return None;
        };
        let mention = issue.successor_within_block();
        let StatementKind::PlaceMention(q) = &self.mir[mention.block]
            .statements
            .get(mention.statement_index)?
            .kind
        else {
            return None;
        };
        let span = self.mir.source_info(mention).span;
        if **q != *hold
            || span.from_expansion()
            || span.is_dummy()
            || span != self.mir.source_info(issue).span
        {
            return None;
        }
        struct Wild(rustc_span::Span, rustc_span::Span, usize);
        impl<'v> Visitor<'v> for Wild {
            fn visit_local(&mut self, l: &'v LetStmt<'v>) {
                if matches!(l.pat.kind, PatKind::Wild)
                    && !l.span.from_expansion()
                    && l.els.is_none()
                {
                    if let Some(init) = l.init {
                        if let ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, Mutability::Not, val) =
                            init.kind
                        {
                            if init.span == self.0 && val.span == self.1 {
                                self.2 += 1
                            }
                        }
                    }
                }
                intravisit::walk_local(self, l);
            }
        }
        let mut wild = Wild(span, self.mir.source_info(maker).span, 0);
        wild.visit_body(
            self.tcx
                .hir_maybe_body_owned_by(self.mir.source.def_id().as_local()?)?,
        );
        if wild.2 != 1 {
            return None;
        }
        let next = mention.successor_within_block();
        Some(Bound::new(
            View::Discard,
            self.tracking_end(issue, mention, next)?,
            vec![maker, issue, mention, next],
        ))
    }

    // Both outcomes of the same, non-short-circuiting guard must
    // terminate the very same loan. On success the final use is a
    // synthetic guard read before moving the *matched projection*.
    pub(super) fn guard_borrow(&self, p: &Proven) -> Option<Bound> {
        let Fact::GuardView {
            binding,
            source,
            slot,
            copy: false,
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
            return None;
        };
        let (guard, Rvalue::Ref(_, BorrowKind::Shared, input)) = self.assignment(issue)? else {
            return None;
        };
        let LocalInfo::User(BindingForm::RefForGuard(actual)) =
            self.mir.local_decls[guard.as_local()?].local_info()
        else {
            return None;
        };
        if binding.id != PlaceId::local(*actual)
            || *slot != PlaceId::new(self.tcx, *guard)
            || *source != PlaceId::new(self.tcx, *input)
            || source.projection.is_empty()
        {
            return None;
        }
        let mut split = issue;
        for _ in 0..self.next.len() {
            let [next] = self.next.get(&split)?.as_slice() else {
                break;
            };
            if !self.real_edge(split, *next)
                || self.prev.get(next)?.as_slice() != [split]
                || *next == issue
            {
                return None;
            }
            split = *next;
        }
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        if !discr.ty(self.mir, self.tcx).is_bool() || self.next.get(&split)?.len() != 2 {
            return None;
        }
        let mut ends = vec![];
        let mut route = vec![issue, split];
        for bb in targets.all_targets() {
            let entry = bb.start_location();
            if self.prev.get(&entry)?.as_slice() != [split] || !self.real_edge(split, entry) {
                return None;
            }
            if let Some(end) = self.tracking_end(issue, split, entry) {
                route.push(entry);
                ends.insert(0, end);
                continue;
            }
            let mut at = entry;
            for stmt in &self.mir[*bb].statements {
                match &stmt.kind {
                    StatementKind::StorageDead(l) if *l != guard.local => {}
                    StatementKind::FakeRead(pair)
                        if matches!(pair.0, FakeReadCause::ForGuardBinding) && pair.1 == *guard =>
                    {
                        break
                    }
                    StatementKind::FakeRead(pair)
                        if matches!(pair.0, FakeReadCause::ForMatchGuard) => {}
                    _ => return None,
                }
                at = at.successor_within_block();
            }
            let next = at.successor_within_block();
            let end = self.tracking_end(issue, at, next)?;
            let move_at = next.successor_within_block();
            let (out, Rvalue::Use(Operand::Move(q))) = self.assignment(move_at)? else {
                return None;
            };
            if q != input
                || out.as_local() != Some(*actual)
                || !matches!(self.mir[*bb].statements.get(next.statement_index)?.kind,StatementKind::StorageLive(l) if l==*actual)
            {
                return None;
            }
            route.extend([at, next, move_at]);
            ends.push(end);
        }
        if ends.len() != 2 || ends[0].from != split || ends[1].from == split {
            return None;
        }
        Some(Bound {
            view: View::Guard(binding.name.clone()),
            loans: ends,
            route,
            activation: None,
        })
    }
}

impl Compiler<'_, '_> {
    // A guard can be compiled as a switch on its *negated* operand.
    // Determine commitment from the checked move out of the matched
    // place, then independently verify the HIR guard and switch polarity.
    // A later successful move does not guard the earlier read itself.
    fn commit_after_view(&self, p: &Proven) -> Option<((Location, Location), Cue)> {
        use rustc_hir as hir;
        use rustc_utils::BodyExt;
        let bound = p.execution.tracking_cut.as_ref()?;
        if !matches!(bound.view, View::Guard(_)) || p.arm.is_some() {
            return None;
        }
        let [failure, success] = bound.loans.as_slice() else {
            return None;
        };
        let start = success.issue;
        let split = failure.from;
        let at = success.to.successor_within_block();
        let (test, entry) = self.branch(at)?;
        if test != split
            || failure.to == entry
            || self.prev.get(&entry)?.as_slice() != [split]
            || !self.real_edge(split, entry)
            || !start.dominates(split, self.mir.basic_blocks.dominators())
            || self.straight(entry, at).is_none()
        {
            return None;
        }
        let which = crate::facts::guarded_arm_attempt(
            self.tcx,
            self.mir.location_to_hir_id(start),
            self.mir.source_info(start).span,
        )?;
        let hir::Node::Expr(expr) = self.tcx.hir_node(which.branch) else {
            return None;
        };
        let hir::ExprKind::Match(_, arms, hir::MatchSource::Normal) = expr.kind else {
            return None;
        };
        if arms.iter().filter(|a| a.guard.is_some()).count() != 1 {
            return None;
        }
        let arm = arms.get(which.index)?;
        let guard = arm.guard?;
        let (body, inverted) = match guard.kind {
            hir::ExprKind::Unary(hir::UnOp::Not, operand) => (operand, true),
            _ => (guard, false),
        };
        if guard.span.from_expansion()
            || arm.pat.span.from_expansion()
            || !arm.pat.span.contains(self.mir.source_info(at).span)
            || !body.span.source_equal(self.mir.source_info(split).span)
        {
            return None;
        }
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        if !discr.ty(self.mir, self.tcx).is_bool()
            || targets.target_for_value(u128::from(!inverted)) != entry.block
            || targets.target_for_value(u128::from(inverted)) != failure.to.block
        {
            return None;
        }
        Some((
            (split, entry),
            Cue::GuardCommit {
                branch: which.branch.local_id.as_u32(),
                arm: which.index,
                view: start,
                at,
            },
        ))
    }

    pub(super) fn label_commits(&self, proofs: &mut [Proven]) {
        let commits = proofs
            .iter()
            .filter_map(|p| self.commit_after_view(p))
            .collect::<Vec<_>>();
        if commits.is_empty() {
            return;
        }
        for p in proofs {
            if p.cue.is_some() || p.capture.is_some() || p.execution.tracking_cut.is_some() {
                continue;
            }
            let Some(edge) = p.arm else { continue };
            let mut choices = commits.iter().filter(|(e, _)| *e == edge);
            let Some((_, cue)) = choices.next() else {
                continue;
            };
            if choices.next().is_some() || templates::prefix(p).as_deref() != Some("On this path, ")
            {
                continue;
            }
            let witness = match p.domain.witness {
                MarkWitness::Point(c) => c.at(),
                MarkWitness::Edge(a, _) => a,
                _ => continue,
            };
            if !self.setup_dominates(edge.1, witness) {
                continue;
            }
            p.cue = Some(cue.clone());
            p.evidence.push_str(&format!(", committing on {edge:?}"));
        }
    }
}
