//! The static transfer closure and the continuation of a test.
//! This computation takes only ordinary source operations.
use super::*;

#[derive(Default)]
pub(in crate::steps::values) struct Profile {
    transfers: Transfers,
    checks: Vec<edits::Checks>,
    // Per name, all uses before its next definition on any path
    // from the test. The header is the only recursive variable:
    // a path reaching it unchanged adds precisely this set again.
    header: BTreeMap<Slot, Sites>,
}

impl Profile {
    pub(in crate::steps::values) fn observe(&mut self, f: &Function, h: &History) -> Check<()> {
        self.transfers.observe(h)?;
        if h.piece.as_ref().ok_or(Error::Choices)?.from.is_none() {
            return Ok(());
        }
        let mut defined = BTreeSet::new();
        for e in &h.events[h.first()..] {
            let source = match e.action {
                Empty { slot }
                | Write {
                    target: Place { slot, .. },
                    ..
                } => {
                    defined.insert(slot);
                    continue;
                }
                Read { source, .. }
                | Borrow { source, .. }
                | Load { source, .. }
                | Store { target: source, .. }
                | DropThrough { target: source, .. }
                | Mention { source, .. } => source,
                _ => continue,
            };
            if f.bindings[source.slot].ty.is_reference() && !defined.contains(&source.slot) {
                self.header
                    .entry(source.slot)
                    .or_default()
                    .insert(source.token.start, source.token);
            }
        }
        Ok(())
    }

    pub(in crate::steps::values) fn edits(&self, paths: &mut Paths<History>) -> Check<()> {
        edits::check(paths, &self.checks)
    }

    pub(in crate::steps::values) fn tree(
        &mut self,
        f: &Function,
        rows: &mut [Path<History>],
        incoming: &BTreeSet<Id>,
        hits: Vec<carriers::Hits>,
        parent: Option<usize>,
    ) -> Check<()> {
        let mut tests = Tests::new();
        let mut names = Vec::new();
        for path in rows.iter() {
            let h = &path.value;
            let future = h
                .piece
                .as_ref()
                .ok_or(Error::Choices)?
                .to
                .map(|_| &self.header);
            names.push(uses(f, h, &mut tests, future)?);
        }
        for ((path, names), first) in rows.iter_mut().zip(names).zip(hits) {
            let h = &mut path.value;
            let (intervals, supply) = pay(f, h, names, &tests, &self.transfers, Some(incoming))?;
            let at = h.events.len();
            // Any unpaid last use is an obligation on the edge.
            // A real last use is always strictly inside the row.
            let stop = h
                .shared
                .ends
                .partition_point(|e| e.last().is_none_or(|u| u.after < at));
            for end in h.shared.ends.split_off(stop) {
                if !matches!(end.last(), Some(LastUse{after,..}) if after==at)
                    || h.piece.as_ref().is_none_or(|p| p.to.is_none())
                {
                    return Err(Error::Carrier);
                }
                let mut debts = Vec::new();
                for s in &intervals[&end.issue] {
                    if s.until != Requirement::Use(at) {
                        continue;
                    }
                    let (slot, receipt) = match s.by {
                        Holder::Named { slot, receipt } => (slot, Some(receipt)),
                        Holder::Lifetime {
                            slot,
                            receipt,
                            argument: None,
                        } => (slot, receipt),
                        Holder::Parameter { slot } => (slot, None),
                        _ => return Err(Error::Carrier),
                    };
                    let uses = self
                        .header
                        .get(&slot)
                        .into_iter()
                        .flat_map(|v| v.values().copied())
                        .collect();
                    debts.push(Departed {
                        slot,
                        receipt,
                        uses,
                    });
                }
                if debts.is_empty() {
                    return Err(Error::Carrier);
                }
                debts.sort_by_key(|d| (d.slot, d.receipt));
                h.shared.suspended.insert(end.issue, debts);
            }
            let prior = parent.map(|i| (i, &self.checks[i]));
            let check = edits::required(f, h, &first, &intervals, supply, prior)?;
            self.checks.push(check);
        }
        Ok(())
    }
}
