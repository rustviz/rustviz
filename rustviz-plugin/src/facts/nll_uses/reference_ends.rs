use super::*;

impl NllRows {
    // An invalidation is a candidate boundary, never a claim about
    // whether the loan is live. Check that separately on the actual
    // arm in its per-place observations. Keep exact MIR locations so
    // a sibling with a different value cannot supply that boundary.
    pub(super) fn invalidated_references(
        body: &Body<'_>,
        bwf: &BodyWithBorrowckFacts<'_>,
        holders: &BTreeMap<usize, BTreeSet<Local>>,
        stored: &BTreeMap<Location, BTreeSet<Local>>,
    ) -> BTreeMap<Local, BTreeSet<Location>> {
        let mut out = BTreeMap::<Local, BTreeSet<Location>>::new();
        let (Some(input), Some(table)) = (&bwf.input_facts, &bwf.location_table) else {
            return out;
        };
        let dom = body.basic_blocks.dominators();
        for &(point, loan) in &input.loan_invalidated_at {
            let at = table.to_location(point);
            if table.start_index(at) != point
                || !dom.is_reachable(at.block)
                || body[at.block].is_cleanup
            {
                continue;
            }
            let Some((&issue, data)) = bwf.borrow_set.location_map().get_index(loan.index()) else {
                continue;
            };
            if issue == at
                || !issue.dominates(at, dom)
                || !matches!(
                    body[at.block]
                        .statements
                        .get(at.statement_index)
                        .map(|s| &s.kind),
                    Some(StatementKind::Assign(_))
                )
            {
                continue;
            }
            for &local in holders.get(&loan.index()).into_iter().flatten() {
                if body.local_decls[local].ty.is_ref()
                    && local != data.borrowed_place().local
                    && stored.get(&at).is_some_and(|ls| ls.contains(&local))
                {
                    out.entry(local).or_default().insert(at);
                }
            }
        }
        out
    }

    pub(crate) fn reads(&self, at: Location, local: Local) -> bool {
        self.used_at.get(&at).is_some_and(|ls| ls.contains(&local))
    }
}
