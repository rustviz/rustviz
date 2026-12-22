//! A loan can be issued on just one incoming path. A use after
//! convergence can still force that loan to be live on its own path.
//! Require an actual normal continuation as well as the borrow replay.
use super::*;

impl Compiler<'_, '_> {
    // The defining assignment need not be adjacent to the loan.
    // A conditional input can flow through temporaries into a single
    // aggregate, or into one of its binding's alternative initializers.
    // This path is necessary, not sufficient: the replay below must
    // still put exactly this loan in the holder at the invalidation.
    pub(super) fn carries(&self, from: Location, to: Location, defs: &[Location]) -> bool {
        let dom = self.mir.basic_blocks.dominators();
        let mut todo = vec![from];
        let mut seen = BTreeSet::new();
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            if p == to {
                return true;
            }
            for &q in self.next.get(&p).into_iter().flatten() {
                if self.real_edge(p, q)
                    && !self.mir[q.block].is_cleanup
                    && !q.dominates(p, dom)
                    && (q == to || !defs.contains(&q))
                {
                    todo.push(q);
                }
            }
        }
        false
    }

    pub(super) fn alternate_holder(
        &self,
        local: Local,
        issue: Location,
        defs: &[Location],
        at: Location,
    ) -> Option<Location> {
        if self.mir.local_decls[local].mutability.is_mut() {
            return None;
        }
        let mut issued = defs
            .iter()
            .copied()
            .filter(|&d| self.carries(issue, d, defs) && self.carries(d, at, defs));
        let def = issued.next()?;
        issued.next().is_none().then_some(def)
    }
}

// Prove a one-to-one match between immutable constructors and the
// actual incoming edges of the marked join. The loan need not be in
// every variant. A use must still keep it live on a conflicting path.
impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn joined_holder(
        &self,
        local: Local,
        issue: Location,
        defs: &[Location],
        at: Location,
        witness: &MarkWitness,
    ) -> bool {
        let MarkWitness::Union(ws) = witness else {
            return false;
        };
        let Some(MarkWitness::DrawnSpan {
            from: Cut::OnEdge(_, head),
            to: stops,
            ..
        }) = ws.first()
        else {
            return false;
        };
        let dom = self.mir.basic_blocks.dominators();
        if self.mir.local_decls[local].mutability.is_mut()
            || !head.dominates(at, dom)
            || !self.carries(*head, at, defs)
            || defs.len() != ws.len()
        {
            return false;
        }
        let mut arrivals = BTreeSet::new();
        let mut variants = BTreeSet::new();
        for w in ws {
            let MarkWitness::DrawnSpan {
                from: Cut::OnEdge(a, b),
                to,
                avoid,
                arms,
            } = w
            else {
                return false;
            };
            if b != head
                || to != stops
                || !avoid.is_empty()
                || !arms.is_empty()
                || !self.real_edge(*a, *b)
                || !arrivals.insert(*a)
            {
                return false;
            }
            let mut init = defs.iter().copied().filter(|&d| self.run(d, *a).is_some());
            let Some(d) = init.next() else { return false };
            let Some((dst, Rvalue::Aggregate(kind, _))) = self.assignment(d) else {
                return false;
            };
            let AggregateKind::Adt(_, variant, ..) = **kind else {
                return false;
            };
            if dst.as_local() != Some(local)
                || init.next().is_some()
                || !variants.insert(variant)
                || !issue.dominates(d, dom)
                || !self.carries(issue, d, defs)
                || defs
                    .iter()
                    .any(|&other| d != other && self.carries(d, other, defs))
            {
                return false;
            }
        }
        self.prev.get(head).is_some_and(|ps| {
            ps.iter()
                .all(|a| !self.real_edge(*a, *head) || arrivals.contains(a))
        })
    }

    // Recognize only a standard printing macro whose formatting chain
    // consumes this exact borrow, up to the call where rustc ends it.
    pub(super) fn print_conflict(
        &self,
        at: Location,
        borrowed: Place<'tcx>,
    ) -> Option<(Location, Location, Action, rustc_span::Span)> {
        let loan = self.at_issue(at)?;
        if loan.source.id != PlaceId::new(self.tcx, borrowed) {
            return None;
        }
        let usage = self.formatting(at, &loan)?;
        let expected = match usage.mac.as_str() {
            "print" | "println" => "_print",
            "eprint" | "eprintln" => "_eprint",
            _ => return None,
        };
        let builder = self.expansion_site(usage.builder)?;
        if builder.mac != usage.mac {
            return None;
        }
        let mut p = usage.builder;
        for _ in 0..=self.next.len() {
            let q = self
                .next
                .get(&p)?
                .iter()
                .copied()
                .find(|&q| self.normal_step(p, q))?;
            if self.ends(at, &loan, p, q) {
                let TerminatorKind::Call {
                    func,
                    target: Some(target),
                    ..
                } = self.term(p)?
                else {
                    return None;
                };
                let site = self.expansion_site(p)?;
                let span = self.mir.source_info(p).span.source_callsite();
                if target.start_location() != q
                    || self.tcx.item_name(func.const_fn_def()?.0).as_str() != expected
                    || site.expansion != builder.expansion
                    || site.mac != usage.mac
                    || span != self.mir.source_info(usage.builder).span.source_callsite()
                {
                    return None;
                }
                return Some((p, q, Action::Call(format!("{}!", usage.mac)), span));
            }
            p = q;
        }
        None
    }
}
