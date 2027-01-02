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
        // A static borrow index can have been generated again
        // since this pointer was filled. Only its actual suppliers
        // can be the roots still owed by this retired pointer.
        let actual = self
            .carriers
            .at(*pointer, i)
            .map(|c| h.shared.obligations(c.origin))
            .unwrap_or_default();
        let mut public = self
            .carriers
            .at(*pointer, i)
            .into_iter()
            .flat_map(|c| c.trail.iter().copied())
            .filter(|k| self.issued.contains_key(k));
        let first = public.next();
        let remaining = public.collect::<BTreeSet<_>>();
        let map = self.facts.borrow_set.location_map();
        let mut record = AcrossStorage::new();
        for &index in live {
            let Some(paid) = self.active[i].get(&index) else {
                continue;
            };
            for &issue in paid {
                let place = map
                    .get_index(index)
                    .ok_or(bad(i, "missing issue"))?
                    .1
                    .borrowed_place();
                if place.local == *pointer {
                    if self.killed.get(&(index, self.points[issue] - 1)) != Some(&(i + 1)) {
                        return Err(bad(i, "storage did not kill the reborrow"));
                    }
                } else if !actual.contains(&issue)
                    || (first != Some(index)
                        && !(remaining.contains(&index) && place.projection.is_empty()))
                {
                    continue;
                }
                let mut users = BTreeSet::new();
                if let Some(&slot) = self.universal.get(&index) {
                    users.insert(Holder::Parameter { slot });
                }
                for (&local, origins) in &self.origins {
                    if !origins.contains(&index)
                        || self.formats.private.contains_key(&local)
                        || !self.live.needed(local, loc)
                    {
                        continue;
                    }
                    if let Some(slot) = self.outline.named(local) {
                        users.insert(self.named_holder(&h.shared, slot, issue, i));
                    } else if let Some(operand) = self
                        .carriers
                        .at(local, i)
                        .and_then(|c| c.operand)
                        .or_else(|| self.saved.get(&local).map(|s| s.operand))
                    {
                        // Private copies in flight can supply a call or a
                        // future assignment. Only the former already has
                        // a public consumer at this point.
                        if let Some(saved) = self
                            .saved
                            .values()
                            .find(|v| v.operand == operand && v.needs(index))
                        {
                            let call = saved.call;
                            if !(operand < at && at < call) {
                                return Err(bad(i, "unavailable argument on retirement"));
                            }
                            users.insert(
                                self.argument_holder(&h.shared, &h.events, operand, call, issue)
                                    .ok_or(bad(i, "unidentified argument on retirement"))?,
                            );
                        }
                    }
                }
                record.insert(issue, users.into_iter().collect());
            }
        }
        if i >= self.paid
            && !record.is_empty()
            && h.shared.at_retirement.insert(at, record).is_some()
        {
            return Err(bad(i, "repeated retirement"));
        }
        Ok(())
    }
}
