//! A restriction on the tuple covers the shared body of an or-pattern.
//! A single BorrowIndex describes just one incoming path.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    fn pattern_source(
        &self,
        root: Local,
        holder: Local,
        issue: Location,
    ) -> Option<(usize, Loan, Location)> {
        use rustc_middle::mir::ProjectionElem::{Downcast, Field};
        let (dest, Rvalue::Ref(_, kind, source)) = self.assignment(issue)? else {
            return None;
        };
        let [Field(field, option), Downcast(_, variant), Field(element, inner)] =
            source.projection.as_slice()
        else {
            return None;
        };
        let some = option.ty_adt_def()?.variant(*variant);
        let loan = self.at_issue(issue)?;
        let (&at, data) = self.bwf.borrow_set.location_map().get_index(loan.index?)?;
        if !self.reachable.contains(&issue)
            || source.local != root
            || dest.as_local() != Some(holder)
            || at != issue
            || data.assigned_place() != *dest
            || data.borrowed_place() != *source
            || !matches!(
                kind,
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default
                }
            )
            || !matches!(data.activation_location(), TwoPhaseActivation::NotTwoPhase)
            || loan.kind != LoanKind::Mutable
            || loan.source.id != PlaceId::new(self.tcx, *source)
            || loan.receiver.as_ref()?.id != PlaceId::local(holder)
            || !self
                .tcx
                .is_lang_item(some.def_id, rustc_hir::LangItem::OptionSome)
            || element.index() != 0
            || self.string_origin(*inner).is_none()
        {
            return None;
        }
        // No intervening statements or decisions between the issuance
        // and the common continuation.
        let end = issue.successor_within_block();
        let TerminatorKind::Goto { target } = self.term(end)? else {
            return None;
        };
        Some((field.index(), loan, target.start_location()))
    }
}

impl<'tcx> State<'_, 'tcx> {
    pub(super) fn pattern_loan(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        owner: Place<'tcx>,
        k: usize,
        run: &BTreeSet<Location>,
        cuts: &BTreeSet<Location>,
    ) -> Option<Box<PatternLoan>> {
        let root = owner.as_local()?;
        let ty::Tuple(fields) = c.mir.local_decls[root].ty.kind() else {
            return None;
        };
        if fields.len() != 2 {
            return None;
        }
        let (_, data) = c.bwf.borrow_set.location_map().get_index(k)?;
        let holder = data.assigned_place().as_local()?;
        if !c.mir.local_decls[holder].is_user_variable()
            || c.shadowed.contains(&holder)
            || c.exposed.contains(&holder)
        {
            return None;
        }
        let &[a, b] = c.definitions.get(&holder)?.as_slice() else {
            return None;
        };
        c.reference_choices([a, b])?;
        let (i, x, join) = c.pattern_source(root, holder, a)?;
        let (j, y, also) = c.pattern_source(root, holder, b)?;
        let [u, v] = [a, b].map(|site| site.successor_within_block());
        let &[left, right] = c.prev.get(&join)?.as_slice() else {
            return None;
        };
        if join != also
            || !([left, right] == [u, v] || [left, right] == [v, u])
            || x.receiver != y.receiver
            || ![x.index?, y.index?].contains(&k)
            || !run.contains(&join)
        {
            return None;
        }
        let last = run
            .iter()
            .chain(cuts)
            .filter(|q| q.block == join.block)
            .copied()
            .max()?;
        if run
            .iter()
            .chain(cuts)
            .any(|p| p.block != join.block && *p != u && *p != v)
        {
            return None;
        }
        // Check each predecessor with its own loan. A union of the
        // incoming dataflow states at the join would be insufficient.
        for (edge, loan) in [(u, &x), (v, &y)] {
            let key = loan.index?;
            let region = c.raw.regions.get(&loan.region)?;
            let prefix = (0..=last.statement_index).map(|statement_index| Location {
                statement_index,
                ..join
            });
            for at in std::iter::once(edge).chain(prefix) {
                if !region.contains(&loc(at))
                    || !self.in_scope(key, at, false)
                    || (at != last && c.raw.killed.contains(&(key as u32, loc(at))))
                {
                    return None;
                }
            }
        }
        let alternatives = match (i, j) {
            (0, 1) => [x, y],
            (1, 0) => [y, x],
            _ => return None,
        };
        Some(Box::new(PatternLoan { alternatives, join }))
    }
}
