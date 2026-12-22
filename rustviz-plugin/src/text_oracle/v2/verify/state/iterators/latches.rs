//! The set at a loop header also includes the first entry. A reference
//! reassigned on the way back can carry a different set of loans there.
//! Prove this on the predecessor before restriction proofs are rechecked.
use super::*;

impl<'tcx> State<'_, 'tcx> {
    pub(in super::super::super) fn loop_carriers(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        proofs: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        if !proofs.iter().any(|p| {
            matches!(
                p.fact(),
                Fact::Access {
                    access: Access::Crossing { mutable: true, .. }
                        | Access::Contact { mutable: true, .. },
                    ..
                }
            )
        }) {
            return;
        }
        // Reuse the independently traced transfer, including any intermediate
        // reborrow. It identifies the actual reference local and store.
        let mut bindings = BTreeSet::new();
        for p in proofs.iter() {
            let Fact::Handoff { delivery: d } = p.fact() else {
                continue;
            };
            let (
                ItemOrigin::Borrow {
                    source,
                    kind: LoanKind::Mutable,
                    ..
                },
                Recipient::Binding { root, dest },
                Some(&issue),
            ) = (&d.origin, &d.destination, d.definitions.last())
            else {
                continue;
            };
            if dest.ty == Category::MutRef
                && root == &dest.id
                && root.projection.is_empty()
                && !c.exposed.contains(&root.local)
                && !c.shadowed.contains(&root.local)
                && c.assignment(d.read)
                    .is_some_and(|(dst, _)| dst.as_local() == Some(root.local))
                && c.definitions
                    .get(&root.local)
                    .is_some_and(|ds| ds.len() > 1 && ds.contains(&d.read))
                && c.run(issue, d.read).is_some()
                && c.bwf
                    .borrow_set
                    .location_map()
                    .get(&issue)
                    .is_some_and(|bd| PlaceId::new(c.tcx, bd.borrowed_place()) == source.id)
            {
                bindings.insert((issue, root.local, d.read));
            }
        }
        if bindings.is_empty() {
            return;
        }
        let Some(input) = &c.bwf.input_facts else {
            return;
        };
        let Some(table) = &c.bwf.location_table else {
            return;
        };
        let loans = c.bwf.borrow_set.location_map();
        let dom = c.mir.basic_blocks.dominators();
        for proof in proofs {
            let Fact::Access {
                place,
                access,
                span,
                ..
            } = &mut proof.fact
            else {
                continue;
            };
            let (loan, target, through) = match access {
                Access::Crossing {
                    loan,
                    target,
                    mutable: true,
                    reserved: false,
                    carried: false,
                    imaginary: false,
                    conditional: false,
                    through,
                    ..
                } => (*loan, target.clone(), *through),
                Access::Contact {
                    loan,
                    target,
                    mutable: true,
                    reserved: false,
                    pattern: false,
                    via,
                    ..
                } if proof.execution.capture_loan.is_none()
                    && proof.execution.completed_method.is_none() =>
                {
                    if let Some(holder) = via {
                        if place.id != holder.id
                            || !holder.id.projection.is_empty()
                            || holder.ty != Category::MutRef
                        {
                            continue;
                        }
                    }
                    (*loan, target.clone(), via.is_some())
                }
                _ => continue,
            };
            let Some((&old, prior)) = loans.get_index(loan) else {
                continue;
            };
            let Some(n) = nodes.get(proof.node) else {
                continue;
            };
            let row = |key| n.attribute(key)?.parse::<usize>().ok();
            let (Some(a), Some(z)) = (row("data-rv-line"), row("data-rv-line-end")) else {
                continue;
            };
            let Some((points, _)) = Self::sampling_points(c, &proof.domain.witness) else {
                continue;
            };
            if !matches!(
                proof.domain.mark,
                MarkRef::Stroke { .. } | MarkRef::Piece { .. }
            ) || a >= z
                || points.len() != 1
                || proof.cue.is_some()
                || proof.arm.is_some()
                || through
                    && (prior.borrowed_place().projection.as_slice() != [ProjectionElem::Deref]
                        || !c.mir.args_iter().any(|l| l == target.id.local)
                        || c.exposed.contains(&target.id.local)
                        || c.definitions.contains_key(&target.id.local))
            {
                continue;
            }
            let mut found = vec![];
            for &(issue, holder, store) in &bindings {
                let Some((k, _, bd)) = loans.get_full(&issue) else {
                    continue;
                };
                if bd.borrowed_place() != prior.borrowed_place()
                    || !matches!(bd.kind(), BorrowKind::Mut { .. })
                    || !matches!(bd.activation_location(), TwoPhaseActivation::NotTwoPhase)
                    || !(prior.assigned_place().as_local() == Some(holder)
                        || bindings.iter().any(|&(at, l, _)| at == old && l == holder))
                {
                    continue;
                }
                let Some((latch, header, conditional)) =
                    c.carrier_back_edge(holder, store, &points, a, z)
                else {
                    continue;
                };
                if (!conditional && (!issue.dominates(latch, dom) || !c.continuous(k, latch)))
                    || !self.in_scope(k, latch, false)
                    || !c.continuous(k, store)
                {
                    continue;
                }
                let src = c.mir.source_info(issue).span;
                let Some(&(start, _)) = c.rows.get(&c.tcx.row_of(src).0) else {
                    continue;
                };
                if src.is_dummy()
                    || src.from_expansion()
                    || !c.mir.source_info(store).span.contains(src)
                {
                    continue;
                }
                let pol = crate::portable::full_polonius(c.mir.source.def_id(), input);
                let Some(origins) = pol.origin_contains_loan_at.get(&table.start_index(latch))
                else {
                    continue;
                };
                let Some((_, region)) = input.use_of_var_derefs_origin.iter().find(|(l, r)| {
                    *l == holder
                        && origins
                            .get(r)
                            .is_some_and(|held| held.iter().any(|t| t.index() == k))
                }) else {
                    continue;
                };
                found.push((
                    issue,
                    k,
                    start,
                    holder,
                    store,
                    latch,
                    header,
                    *region,
                    conditional,
                ));
            }
            let Some(&(issue, k, start, holder, store, latch, header, region, conditional)) =
                found.first()
            else {
                continue;
            };
            if found
                .iter()
                .any(|&(_, _, _, h, _, p, q, _, _)| (holder, latch, header) != (h, p, q))
            {
                continue;
            }
            // The point at the header can already select a loan from
            // this iteration. Require it to be among the final stores
            // and recover the displaced input of the very same holder.
            // Check its absence against *all* the candidates together.
            let displaced = if self.in_scope(loan, latch, false) {
                if !found.iter().any(|t| t.1 == loan) {
                    continue;
                }
                let Some((j, _)) = loans.iter().enumerate().find(|(j, (&at, b))| {
                    at.dominates(header, dom)
                        && b.borrowed_place() == prior.borrowed_place()
                        && matches!(b.kind(), BorrowKind::Mut { .. })
                        && (b.assigned_place().as_local() == Some(holder)
                            || bindings.iter().any(|&(q, l, _)| q == at && l == holder))
                        && self.in_scope(*j, header, false)
                        && !self.in_scope(*j, latch, false)
                }) else {
                    continue;
                };
                j
            } else {
                loan
            };
            if found
                .iter()
                .any(|t| t.1 == displaced || self.in_scope(displaced, t.0, false))
            {
                continue;
            }
            proof.evidence = format!(
                "bw{k} at {issue:?}, reassignment of {holder:?} at {store:?}, \
                 in {region:?} on {latch:?} -> {header:?}, previous bw{displaced} absent before the back edge"
            );
            *access = if found.len() == 1 {
                Access::Crossing {
                    loan: k,
                    line: start,
                    mutable: true,
                    reserved: false,
                    through,
                    target,
                    carried: false,
                    imaginary: false,
                    conditional,
                    specific: true,
                }
            } else {
                // Each incoming store borrows the same place. The point
                // proves the restriction but no single issuing line.
                proof
                    .evidence
                    .push_str(&format!(", alternatives {found:?}"));
                Access::Constraint {
                    loan: k,
                    line: start,
                    mutable: true,
                    through,
                    target,
                    specific: false,
                    guarded: false,
                    entire: false,
                }
            };
            span.samples = 1;
            proof.domain.witness = MarkWitness::Point(Cut::Before(latch));
        }
    }
}

impl Compiler<'_, '_> {
    fn carrier_back_edge(
        &self,
        holder: Local,
        store: Location,
        points: &BTreeSet<Location>,
        a: usize,
        z: usize,
    ) -> Option<(Location, Location, bool)> {
        // A continue also jumps to the loop header. Identify the
        // normal completion by the HIR block and rustc's implicit
        // unit assignment on this very path, before considering rows.
        let span = self.mir.source_info(store).span;
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().expect_local())
            .owner;
        let dom = self.mir.basic_blocks.dominators();
        let mut candidates = BTreeSet::new();
        for h in self.tcx.hir_owner_nodes(owner).nodes.iter() {
            let rustc_hir::Node::Block(b) = h.node else {
                continue;
            };
            let last_row = |sp| self.rows.get(&self.tcx.end_row_of(sp).0).map(|q| q.0);
            if b.span.from_expansion()
                || !b.span.contains(span)
                || last_row(b.span) != Some(z)
                || !last_row(span).is_some_and(|n| n <= a)
                || !b
                    .stmts
                    .iter()
                    .map(|s| s.span)
                    .chain(b.expr.map(|e| e.span))
                    .any(|sp| !sp.from_expansion() && last_row(sp) == Some(a))
            {
                continue;
            }
            // With a final if/match expression each branch may supply
            // the inner unit itself. The desugared loop body still has
            // its own implicit unit just before its normal back edge.
            let enclosing = self.tcx.hir_parent_iter(b.hir_id).find_map(|(_, node)| {
                let rustc_hir::Node::Expr(expr) = node else {
                    return None;
                };
                let rustc_hir::ExprKind::Loop(body, ..) = expr.kind else {
                    return None;
                };
                Some(body.span)
            });
            for &at in &self.reachable {
                let sp = self.mir.source_info(at).span;
                let complete = sp == b.span || (Some(sp) == enclosing && last_row(sp) == Some(z));
                if !complete
                    || !matches!(self.assignment(at),
                    Some((dest, Rvalue::Use(Operand::Constant(_))))
                        if dest.ty(self.mir, self.tcx).ty.is_unit())
                {
                    continue;
                }
                for (latch, n) in self.run_through(at) {
                    if n <= 0 {
                        continue;
                    }
                    let Some(TerminatorKind::Goto { target }) = self.term(latch) else {
                        continue;
                    };
                    let head = target.start_location();
                    if dom.dominates(*target, store.block)
                        && self.real_edge(latch, head)
                        && points.iter().all(|&p| self.run(head, p).is_some())
                    {
                        candidates.insert((latch, head));
                    }
                }
            }
        }
        if candidates.len() != 1 {
            return None;
        }
        let (latch, header) = candidates.pop_first()?;
        // Reconstruct the *last* store on each path to this edge.
        // Every route must define the holder on this iteration.
        // A choice at the end of the body can deliver distinct loans.
        let definitions = self.definitions.get(&holder)?;
        let mut pending = vec![latch];
        let mut seen = BTreeSet::new();
        let mut roots = BTreeSet::new();
        while let Some(at) = pending.pop() {
            if !seen.insert(at) {
                continue;
            }
            if at == header || !dom.dominates(header.block, at.block) {
                return None;
            }
            if definitions.contains(&at) {
                roots.insert(at);
                continue;
            }
            let mut any = false;
            for &prior in self.prev.get(&at)? {
                if self.real_edge(prior, at) {
                    any = true;
                    pending.push(prior);
                }
            }
            if !any {
                return None;
            }
        }
        roots
            .contains(&store)
            .then_some((latch, header, roots.len() > 1))
    }
}
