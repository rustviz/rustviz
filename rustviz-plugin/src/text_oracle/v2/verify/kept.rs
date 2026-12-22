//! A reference made on one pass of a loop can outlive the variable it was
//! made through. By the end of that borrow the name in the loop header
//! belongs to another item, so the borrow is told by who kept it.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Ordinary control flow from the point after `from`. `stop` is where
    // the walk ends, `edge` tells which edges it may take.
    fn walks(&self, from: Location, to: Location, stop: impl Fn(Location) -> bool,
             edge: impl Fn(Location, Location) -> bool) -> bool {
        let mut seen = BTreeSet::new();
        let mut work = vec![from];
        while let Some(at) = work.pop() {
            for &next in self.next.get(&at).into_iter().flatten() {
                if !self.real_edge(at, next) || self.mir[next.block].is_cleanup || !edge(at, next) { continue }
                if next == to { return true }
                if !stop(next) && seen.insert(next) { work.push(next) }
            }
        }
        false
    }

    // The whole variable gets another value, or its storage ends.
    fn renewed(&self, local: Local, at: Location) -> bool {
        match self.mir[at.block].statements.get(at.statement_index).map(|s| &s.kind) {
            Some(StatementKind::StorageDead(l) | StatementKind::StorageLive(l)) => *l == local,
            Some(StatementKind::Assign(a)) => a.0.as_local() == Some(local),
            Some(_) => false,
            None => matches!(self.term(at), Some(TerminatorKind::Call { destination, .. })
                if destination.as_local() == Some(local)),
        }
    }

    // Every way from the borrow to its end starts another pass, and the
    // variable it was made through is renewed on the way.
    fn issued_on_earlier_pass(&self, issue: Location, through: Local, end: Location) -> bool {
        let dom = self.mir.basic_blocks.dominators();
        let forward = |a: Location, b: Location| a.block == b.block && a.statement_index < b.statement_index
            || !dom.dominates(b.block, a.block);
        self.walks(issue, end, |_| false, |_, _| true)
            && !self.walks(issue, end, |_| false, forward)
            && !self.walks(issue, end, |at| self.renewed(through, at), |_, _| true)
    }

    // The variables that take this one reference on the way out of its
    // borrow: unchanged, packed into a value, reborrowed, or handed through
    // a call whose signature ties the result to it. A branch ends the walk.
    fn takers(&self, issue: Location) -> Vec<(Named, Location)> {
        let mut found = Vec::new();
        let Some(first) = self.assignment(issue).and_then(|a| a.0.as_local()) else { return found };
        let mut slots = BTreeSet::from([first]);
        let mut seen = BTreeSet::new();
        let mut at = issue;
        let mut dest = Some(first);
        while seen.insert(at) {
            if let Some(slot) = dest {
                if self.mir.local_decls[slot].is_user_variable() && !self.shadowed.contains(&slot)
                    && !self.exposed.contains(&slot)
                {
                    found.extend(self.named(Place::from(slot)).map(|name| (name, at)));
                }
            }
            let mut ways = self.next.get(&at).into_iter().flatten().copied()
                .filter(|&q| self.real_edge(at, q) && !self.mir[q.block].is_cleanup);
            let (Some(next), None) = (ways.next(), ways.next()) else { break };
            at = next;
            dest = self.takes_over(at, &slots);
            slots.retain(|&l| !self.renewed(l, at));
            slots.extend(dest);
            if slots.is_empty() { break }
        }
        found
    }

    fn takes_over(&self, at: Location, slots: &BTreeSet<Local>) -> Option<Local> {
        let holds = |p: &Place<'tcx>| p.as_local().is_some_and(|l| slots.contains(&l));
        let this = |o: &Operand<'tcx>| matches!(o, Operand::Move(p) | Operand::Copy(p) if holds(p));
        if let Some((dest, value)) = self.assignment(at) {
            let carried = match value {
                Rvalue::Use(o) | Rvalue::Cast(_, o, _) => this(o),
                // Reborrowing behind a shared reference keeps its lifetime.
                Rvalue::Ref(_, BorrowKind::Shared, p) => slots.contains(&p.local)
                    && matches!(p.projection.first(), Some(ProjectionElem::Deref))
                    && matches!(self.mir.local_decls[p.local].ty.kind(), ty::Ref(_, _, m) if !m.is_mut()),
                Rvalue::Aggregate(_, parts) => parts.iter().any(this),
                _ => false,
            };
            return if carried { dest.as_local() } else { None };
        }
        let TerminatorKind::Call { func, args, destination, .. } = self.term(at)? else { return None };
        let sig = self.tcx.fn_sig(func.const_fn_def()?.0).instantiate_identity().skip_binder();
        let tied = args.iter().zip(sig.inputs()).any(|(arg, input)| this(&arg.node)
            && matches!(input.kind(), ty::Ref(r, ..) if sig.output().walk().any(|g| g.as_region() == Some(*r))));
        if tied { destination.as_local() } else { None }
    }

    /// Replaces "the borrow of *item ends here if present" where the item is
    /// no longer the one that was borrowed.
    pub(super) fn kept_borrows(&mut self, out: &mut Vec<Proven>) {
        let mut told = BTreeSet::new();
        out.retain_mut(|p| {
            let Fact::End { loan, link, possible, secondary: None, returning: None, guard_end: None, .. } = &p.fact
                else { return true };
            let unsure = match link {
                Some(EndLink::Demand { region_before: true, region_after: false, .. }) => true,
                None => possible.is_some() && loan.index.is_none() && loan.via.is_none(),
                _ => false,
            };
            let Some(&(issue, ..)) = self.uses.refs.get(&loan.issue) else { return true };
            let (at, to) = match p.domain.witness {
                MarkWitness::Edge(a, b) => (a, b),
                MarkWitness::Point(cut) => (origin(cut), origin(cut)),
                _ => return true,
            };
            if !unsure || !self.issued_on_earlier_pass(issue, loan.source.id.local, at) { return true }
            let holder = self.takers(issue).into_iter().find(|(h, store)| {
                // Still this value at the end, read until then and not after.
                let l = h.id.local;
                self.live.seek_after_primary_effect(at);
                let before = self.live.get().contains(l);
                self.live.seek_after_primary_effect(to);
                let after = self.live.get().contains(l);
                before && !after && at != to
                    && self.walks(*store, at, |q| self.renewed(l, q), |_, _| true)
            });
            let Some((holder, store)) = holder else { return false };
            // Two borrows kept by the same variable are one sentence.
            if !told.insert((p.node, at, to, holder.id.clone())) { return false }
            p.evidence.push_str(&format!("; {} got this borrow at {store:?} on an earlier pass and has it at {at:?}, \
                not live at {to:?}", holder.name));
            p.execution.kept_by = Some(holder);
            true
        });
    }
}
