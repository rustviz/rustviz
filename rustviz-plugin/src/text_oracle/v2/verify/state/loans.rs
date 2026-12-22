//! A connector into a pattern decision can end exactly at a
//! loan-end dot. Its incoming state belongs to the tested value,
//! before the selected continuation releases it.
use super::*;
use roxmltree::Node;

impl<'tcx> State<'_, 'tcx> {
    // A reservation alone still permits reads. For the exclusive
    // style, require activation at or before every represented cut.
    pub(super) fn active_at_all(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        k: usize,
        run: &BTreeSet<Location>,
    ) -> bool {
        let Some((&issue, bd)) = c.bwf.borrow_set.location_map().get_index(k) else {
            return false;
        };
        let Some(region) = c.raw.regions.get(&bd.region().as_u32()) else {
            return false;
        };
        !run.is_empty()
            && c.raw.issued.contains(&(k as u32, loc(issue)))
            && run.iter().all(|&at| {
                region.contains(&loc(at))
                    && self.in_scope(k, at, false)
                    && c.phase_at(k, at).is_some_and(|p| !p.reserved())
            })
    }

    // A caption about one field can coexist with an exclusive loan of
    // another. The parent's stroke represents the stronger restriction.
    pub(super) fn other_exclusive(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        place: &PlaceId,
        run: &BTreeSet<Location>,
    ) -> Option<usize> {
        self.loans.seek_before_primary_effect(*run.first()?);
        let candidates = self
            .loans
            .get()
            .iter()
            .map(|b| b.index())
            .collect::<Vec<_>>();
        candidates.into_iter().find(|&k| {
            let Some((&issue, bd)) = c.bwf.borrow_set.location_map().get_index(k) else {
                return false;
            };
            let borrowed = PlaceId::new(c.tcx, bd.borrowed_place());
            matches!(bd.kind(), BorrowKind::Mut { .. })
                && place.contains(&borrowed)
                && self.active_at_all(c, k, run)
                && run.iter().all(|&at| {
                    issue != at
                        && issue.dominates(at, c.mir.basic_blocks.dominators())
                        && c.continuous(k, at)
                })
        })
    }

    // Merged availability is defined by rustc's set of possible loans.
    // Require two real incoming edges, with a live loan on just one,
    // and no intervening break between the join and the return cut.
    fn possible_on_entry(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        k: usize,
        mut at: Location,
    ) -> Option<()> {
        let mut seen = BTreeSet::new();
        while seen.insert(at) && self.in_scope(k, at, false) {
            let before = c
                .prev
                .get(&at)?
                .iter()
                .copied()
                .filter(|&p| c.real_edge(p, at))
                .collect::<Vec<_>>();
            match before.as_slice() {
                [pred] if self.in_scope(k, *pred, true) => at = *pred,
                [a, b] => {
                    let (live, dry) = match (self.in_scope(k, *a, true), self.in_scope(k, *b, true))
                    {
                        (true, false) => (*a, *b),
                        (false, true) => (*b, *a),
                        _ => return None,
                    };
                    return (self.in_scope(k, live, false)
                        && c.continuous(k, live)
                        && !self.in_scope(k, dry, false))
                    .then_some(());
                }
                _ => return None,
            }
        }
        None
    }

    // A sibling cut can share the source row with the live reference.
    // Discard it only when the witness rules its edge out and the
    // selected edge dominates the entire run.
    pub(super) fn rejected_successor(
        c: &Compiler<'_, 'tcx>,
        run: &BTreeSet<Location>,
        alternatives: &[(Location, Location, bool)],
        test: Location,
        other: Location,
    ) -> bool {
        if !alternatives.contains(&(test, other, false)) || !c.real_edge(test, other) {
            return false;
        }
        let Some(chosen) = only(alternatives.iter().filter_map(|&(t, edge, take)| {
            (t == test && take && edge != other && c.real_edge(t, edge)).then_some(edge)
        })) else {
            return false;
        };
        let dom = c.mir.basic_blocks.dominators();
        !run.is_empty() && run.iter().all(|&at| {
            chosen.dominates(at, dom) && !other.dominates(at, dom)
        })
    }

    // A branch and its sibling can start on the same source row.
    // Keep every cut at and beyond the join, even when the drawn
    // interval happens to start or finish on the selected branch.
    pub(super) fn remove_sibling_cuts(
        c: &Compiler<'_, 'tcx>,
        witness: &MarkWitness,
        run: &BTreeSet<Location>,
        cuts: &mut BTreeSet<Location>,
    ) {
        let MarkWitness::DrawnSpan { arms, .. } = witness else {
            return;
        };
        let dom = c.mir.basic_blocks.dominators();
        for alternatives in arms {
            for &(test, other, on) in alternatives {
                if !on && Self::rejected_successor(c, run, alternatives, test, other) {
                    cuts.retain(|p| !other.dominates(*p, dom));
                }
            }
        }
    }

    fn restriction(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
        node: Node<'_, '_>,
    ) -> Option<(LoanKind, Option<usize>)> {
        let Fact::Access {
            place,
            access:
                Access::Constraint {
                    target,
                    loan: k,
                    mutable,
                    specific,
                    guarded,
                    through,
                    entire: true,
                    ..
                },
            ..
        } = p.fact()
        else {
            return None;
        };
        let whole = place.ty == Category::MutRef
            && *through
            && *mutable
            && place.id.projection.is_empty()
            && target.id.projection.first() == Some(&crate::facts::EndProjection::Deref);
        if !(whole || place.ty == Category::Value && !through)
            || !place.id.contains(&target.id)
            || node.has_attribute("data-rv-part")
            || node.attribute("data-rv-state")? != "full_privilege"
        {
            return None;
        }
        let run = Self::sampling_points(c, &p.domain.witness)?.0;
        match (
            node.attribute("data-rv-kind")?,
            node.attribute("data-rv-rule")?,
            &p.domain.witness,
        ) {
            ("branch_line", "fork_cell", MarkWitness::Point(Cut::Before(_)))
                if *specific
                    && !guarded
                    && node.attribute("data-rv-incoming") == Some("true")
                    && !node.has_attribute("data-rv-line-end") =>
            {
                ()
            }
            ("branch_line", "observed", MarkWitness::Edge(a, b))
                if *specific && !guarded && c.real_edge(*a, *b) =>
            {
                ()
            }
            (
                "branch_line",
                "observed",
                MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(a, b),
                    arms,
                    ..
                },
            ) if *specific && (!guarded || !arms.is_empty()) && c.real_edge(*a, *b) => (),
            (
                "branch_line",
                "observed",
                MarkWitness::DrawnSpan {
                    from: Cut::AfterNormal(_),
                    arms,
                    avoid,
                    ..
                },
            ) if whole && *specific && !guarded && avoid.is_empty() => {
                let [edges] = arms.as_slice() else { return None };
                if !edges.iter().any(|&(test, other, on)| {
                    !on && Self::rejected_successor(c, &run, edges, test, other)
                }) {
                    return None;
                }
            }
            ("line", "loan_end", MarkWitness::Union(parts)) if whole && !specific && !guarded => {
                let [MarkWitness::Point(Cut::Before(at))] = parts.as_slice() else {
                    return None;
                };
                self.possible_on_entry(c, *k, *at)?;
            }
            // A line of the trunk that no event of this loan bounds. The
            // proof holds every gap it crosses, all checked below.
            ("line", "observed", MarkWitness::Union(parts))
                if whole && *specific && !guarded
                    && parts.iter().all(|w| matches!(w, MarkWitness::Point(Cut::Before(_)))) => {}
            _ => return None,
        }
        let (_, bd) = c.bwf.borrow_set.location_map().get_index(*k)?;
        if PlaceId::new(c.tcx, bd.borrowed_place()) != target.id || !self.active_at_all(c, *k, &run)
        {
            return None;
        }
        match (bd.kind(), *mutable) {
            (BorrowKind::Shared, false) => {
                let other = self.other_exclusive(c, &place.id, &run);
                Some((
                    if other.is_some() {
                        LoanKind::Mutable
                    } else {
                        LoanKind::Shared
                    },
                    other,
                ))
            }
            (BorrowKind::Mut { .. }, true) => Some((LoanKind::Mutable, None)),
            _ => None,
        }
    }

    pub(in super::super) fn connector_loans(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        out: &mut [Proven],
        nodes: &[Node<'_, '_>],
    ) {
        for p in out {
            let Some(&node) = nodes.get(p.node()) else {
                continue;
            };
            // The full reference slot can outlive an exclusive loan
            // of its target. Use the very same per-gap field proof
            // as the caption, including the current leg at a fork.
            if p.execution.field_borrows.as_ref().is_some_and(|detail| {
                !detail.cuts.is_empty()
                    && (!detail.lines.is_empty() || detail.loans.iter().any(|l| l.kind == LoanKind::Mutable))
            }) {
                if p.execution.field_borrows.as_ref().is_some_and(|detail| detail.part.is_none()) {
                    p.execution.connector_loan = Some(LoanKind::Mutable);
                }
                continue;
            }
            // Between its reservation and the call a receiver can still
            // be read, but not from a closure that the call runs.
            if matches!(p.fact(), Fact::Access { access: Access::Pending { callback: Some(_), .. }, .. })
                && node.attribute("data-rv-state") == Some("partial_privilege")
            {
                p.execution.connector_loan = Some(LoanKind::Mutable);
                continue;
            }
            if let Some((kind, other)) = self.restriction(c, p, node) {
                p.execution.connector_loan = Some(kind);
                if let Some(k) = other {
                    p.evidence
                        .push_str(&format!(", simultaneous exclusive bw{k} throughout"));
                }
            }
        }
    }
}
