//! The end of a local pointer's storage can charge several
//! reborrows. Separately read the outstanding loan on the object
//! from the trail of the last MIR definition of that pointer.
use super::*;

impl Walk<'_, '_> {
    pub(super) fn retirement(
        &self,
        h: &mut History,
        i: usize,
        live: &BTreeSet<usize>,
    ) -> Check<()> {
        let loc = self.path[i];
        let body = &self.facts.body;
        let Some(S::StorageDead(pointer)) = body[loc.block]
            .statements
            .get(loc.statement_index)
            .map(|s| &s.kind)
        else {
            return Ok(());
        };
        let Some(slot) = self.outline.named(*pointer) else {
            return Ok(());
        };
        if !self.outline.vars[slot].kind.is_mutable_reference() {
            return Ok(());
        }
        let at = self
            .events(i)
            .find(|&k| matches!(h.events[k].action, Retire { slot: s } if s == slot))
            .ok_or(bad(i, "unnamed pointer retirement"))?;
        // A reborrow through an incoming pointer can itself be
        // the first public issue. Otherwise every fresh borrow of
        // a whole place on this trail is a root of the result.
        let supplied = self.carriers.at(*pointer, i);
        let map = self.facts.borrow_set.location_map();
        let mut record = AcrossStorage::new();
        for &index in live {
            let Some(&issue) = self.issued.get(&index) else {
                continue;
            };
            let place = map
                .get_index(index)
                .ok_or(bad(i, "missing issue"))?
                .1
                .borrowed_place();
            if place.local == *pointer {
                if self.killed.get(&index) != Some(&(i + 1)) {
                    return Err(bad(i, "storage did not kill the reborrow"));
                }
            } else {
                if !supplied.is_some_and(|c| c.trail.contains(&index)) {
                    continue;
                }
                // A call can have several roots through different
                // parameters. Inspect the base when *this* loan was
                // issued. Its position in a combined trail is immaterial.
                if !place.projection.is_empty() {
                    let parent = self
                        .carriers
                        .at(place.local, self.points[issue] - 1)
                        .ok_or(bad(i, "missing base of retiring loan"))?;
                    if parent.trail.iter().any(|k| self.issued.contains_key(k)) {
                        continue;
                    }
                }
            }
            let mut users = BTreeSet::new();
            if let Some(names) = self.universal.get(&index) {
                users.extend(names);
            }
            for (&local, origins) in &self.origins {
                if !origins.contains(&index)
                    || self.formats.private.contains_key(&local)
                    || !self.live.needed(local, loc)
                {
                    continue;
                }
                if let Some(slot) = self.outline.named(local) {
                    users.insert(self.named_holder(slot, index, i));
                } else if let Some(operand) = self.carriers.at(local, i).and_then(|c| c.operand) {
                    // The first scratch of a block result can still be
                    // live before the final adjustment to the formal.
                    let Some(&actual) = self.saved.iter().find_map(|(l, saved)| {
                        match saved.supplier(&h.events)? {
                            Holder::Argument { operand: k, .. }
                            | Holder::Contribution { operand: k, .. }
                                if k == operand && saved.indices.contains(&index) =>
                            {
                                Some(l)
                            }
                            _ => None,
                        }
                    }) else {
                        continue;
                    };
                    let by = self
                        .saved_holder(&h.shared, &h.events, actual, issue)
                        .ok_or(bad(i, "unidentified argument on retirement"))?;
                    let (first, last) = match by {
                        Holder::Argument { operand, call }
                        | Holder::Lifetime {
                            argument: Some((operand, call)),
                            ..
                        } => (operand, call),
                        Holder::Contribution { operand, build } => (operand, build),
                        _ => return Err(bad(i, "unknown saved operand")),
                    };
                    if !(first < at && at < last) {
                        return Err(bad(i, "unavailable argument on retirement"));
                    }
                    users.insert(by);
                }
            }
            for period in self.lifetimes.iter().filter(|p| p.live(i)) {
                if self.interior[&period.local].contains(&index) {
                    users.extend(self.product_holder(period));
                }
            }
            for operand in &self.packed {
                if operand.index == index && operand.live(i) {
                    users.extend(operand.by);
                }
            }
            record.insert(issue, users.into_iter().collect());
        }
        if !record.is_empty() && h.shared.at_retirement.insert(at, record).is_some() {
            return Err(bad(i, "repeated retirement"));
        }
        Ok(())
    }
}
