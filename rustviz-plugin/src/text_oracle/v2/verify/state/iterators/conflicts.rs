//! Identify the expression at rustc's invalidation point. The caller
//! separately proves that the loan would still be held by this value.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // Only compare a place to itself or a known child. In particular
    // there is no conflict between two fields merely sharing a local.
    pub(super) fn conflicting_part(
        &self,
        borrowed: Place<'tcx>,
        used: Place<'tcx>,
    ) -> Option<Option<String>> {
        if borrowed.local != used.local {
            return None;
        }
        let parent = PlaceId::new(self.tcx, borrowed);
        let part = PlaceId::new(self.tcx, used);
        if parent == part {
            return Some(None);
        }
        if !parent.contains(&part)
            || !used.projection.iter().all(|p| {
                matches!(p, ProjectionElem::Deref | ProjectionElem::Field(..))
            })
        {
            return None;
        }
        Some(Some(self.named(used)?.name))
    }

    pub(super) fn operand_conflict(
        &self,
        rv: &Rvalue<'tcx>,
        borrowed: Place<'tcx>,
    ) -> Option<Action> {
        let read = |operand: &Operand<'tcx>| {
            let Operand::Copy(src) = operand else { return None };
            Some(Action::Read(self.conflicting_part(borrowed, *src)?))
        };
        match rv {
            Rvalue::Use(op) => read(op),
            Rvalue::BinaryOp(_, args) => read(&args.0).or_else(|| read(&args.1)),
            Rvalue::Aggregate(kind, inputs) if matches!(&**kind, AggregateKind::Closure(..)) =>
                inputs.iter().find_map(|op| match op {
                    Operand::Move(src) if *src == borrowed => Some(Action::Move),
                    _ => read(op),
                }),
            _ => None,
        }
    }

    pub(super) fn projected_conflict(
        &self,
        at: Location,
        borrowed: Place<'tcx>,
    ) -> Option<(Location, Location, Action, rustc_span::Span)> {
        let loan = self.bwf.borrow_set.location_map().get(&at)?;
        let target = loan.borrowed_place();
        let name = self.conflicting_part(borrowed, target)??;
        if let Some((event, after, _, span)) = self.print_conflict(at, target) {
            return Some((event, after, Action::Read(Some(name)), span));
        }
        let (event, after, action @ Action::Call(_)) = self.conflicting_action(at, target)? else {
            return None;
        };
        Some((event, after, action, self.mir.source_info(event).span))
    }

    // In assert_eq! and assert_ne! compare the actual references,
    // not the call to the failure handler on the other branch.
    pub(super) fn assertion_conflict(
        &self,
        at: Location,
        borrowed: Place<'tcx>,
    ) -> Option<(Location, Location, Action, rustc_span::Span)> {
        let target = self.bwf.borrow_set.location_map().get(&at)?.borrowed_place();
        let part = self.conflicting_part(borrowed, target)?;
        let BorrowUse::Assertion { comparison, .. } = self.assertion(at, &self.at_issue(at)?)?
            else { return None };
        let after = if self.assignment(comparison).is_some() {
            comparison.successor_within_block()
        } else {
            let TerminatorKind::Call { target: Some(next), .. } = self.term(comparison)? else {
                return None;
            };
            next.start_location()
        };
        Some((comparison, after, Action::Read(part), self.mir.source_info(at).span.source_callsite()))
    }
}
