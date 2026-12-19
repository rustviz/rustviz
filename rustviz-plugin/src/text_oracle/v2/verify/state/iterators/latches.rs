//! The set at a loop header also includes the first entry. A reference
//! reassigned on the way back can have a different, unique loan there.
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
                    access: Access::Crossing { mutable: true, .. },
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
                access:
                    Access::Crossing {
                        loan,
                        target,
                        line,
                        mutable: true,
                        reserved: false,
                        carried: false,
                        imaginary: false,
                        conditional: false,
                        through,
                    },
                span,
                ..
            } = &mut proof.fact
            else {
                continue;
            };
            let Some((&old, prior)) = loans.get_index(*loan) else {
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
                || *through
                    && (!c.mir.args_iter().any(|l| l == target.id.local)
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
                    || k == *loan
                    || !matches!(bd.kind(), BorrowKind::Mut { .. })
                    || !matches!(bd.activation_location(), TwoPhaseActivation::NotTwoPhase)
                    || !(prior.assigned_place().as_local() == Some(holder)
                        || bindings.iter().any(|&(at, l, _)| at == old && l == holder))
                {
                    continue;
                }
                let Some((latch, header)) = c.carrier_back_edge(holder, store, &points, a, z)
                else {
                    continue;
                };
                if !old.dominates(header, dom)
                    || !issue.dominates(latch, dom)
                    || !self.in_scope(k, latch, false)
                    || !c.continuous(k, latch)
                    || self.in_scope(*loan, latch, false)
                    || self.in_scope(*loan, issue, false)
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
                found.push((issue, k, start, holder, store, latch, header, *region));
            }
            let &[(issue, k, start, holder, store, latch, header, region)] = found.as_slice()
            else {
                continue;
            };
            proof.evidence = format!(
                "bw{k} at {issue:?}, reassignment of {holder:?} at {store:?}, \
                 in {region:?} on {latch:?} -> {header:?}, previous bw{} absent before the back edge",
                *loan
            );
            *line = start;
            *loan = k;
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
    ) -> Option<(Location, Location)> {
        let dom = self.mir.basic_blocks.dominators();
        let run = self.run_through(store);
        // Require the back edge to lead to the *same* cycle as the
        // original witness. No other definition may intervene on this run.
        let mut edges = run.iter().filter_map(|(&at, &n)| {
            let TerminatorKind::Goto { target } = self.term(at)? else {
                return None;
            };
            let head = target.start_location();
            (n > 0
                && dom.dominates(*target, store.block)
                && self.real_edge(at, head)
                && points.iter().all(|&p| self.run(head, p).is_some()))
            .then_some((at, head, n))
        });
        let (latch, header, end) = edges.next()?;
        if edges.next().is_some()
            || self
                .definitions
                .get(&holder)?
                .iter()
                .any(|at| run.get(at).is_some_and(|&step| step > 0 && step <= end))
        {
            return None;
        }
        // Identify the source block by its implicit unit result on this
        // straight-line path. Only then check the stroke's endpoints.
        let span = self.mir.source_info(store).span;
        let owner = self
            .tcx
            .local_def_id_to_hir_id(self.mir.source.def_id().expect_local())
            .owner;
        let exact = self.tcx.hir_owner_nodes(owner).nodes.iter().any(|h| {
            let rustc_hir::Node::Block(b) = h.node else {
                return false;
            };
            let last_row = |sp| self.rows.get(&self.tcx.end_row_of(sp).0).map(|q| q.0);
            if b.span.from_expansion() || b.expr.is_some() || last_row(b.span) != Some(z) {
                return false;
            }
            let assignment = b.stmts.iter().any(|s| {
                !s.span.from_expansion() && s.span.contains(span) && last_row(s.span) == Some(a)
            });
            assignment
                && run.iter().any(|(&at, &step)| {
                    step > 0
                        && step < end
                        && self.mir.source_info(at).span == b.span
                        && matches!(self.assignment(at),
                        Some((dest, Rvalue::Use(Operand::Constant(_))))
                            if dest.ty(self.mir, self.tcx).ty.is_unit())
                })
        });
        exact.then_some((latch, header))
    }
}
