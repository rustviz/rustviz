//! A call of next has two private receiver issues. The direct
//! address feeds the reservation. Neither can reach the dispatch.
use super::*;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Receiver {
    call: Id,
    pub(super) address: Witness,
    pub(super) reservation: Witness,
    formal: usize,
}

impl Walk<'_, '_> {
    pub(super) fn receivers(
        &mut self,
        h: &mut History,
        raw: &PoloniusInput,
        regions: &Regions,
        issues: &BTreeSet<(usize, usize, usize)>,
    ) -> Check<usize> {
        let Some(it) = self.iterator else {
            return Ok(0);
        };
        let table = self
            .facts
            .location_table
            .as_ref()
            .ok_or(bad(0, "locations"))?;
        let terminal = calls::terminal_edges(raw);
        let base = self.region(it.direct.1, regions)?;
        let arg = self.region(it.reservation.1, regions)?;
        let outlives = |a: usize, b: usize, at| {
            raw.subset_base.iter().any(|&(x, y, p)| {
                x.as_usize() == a && y.as_usize() == b && p == table.mid_index(at)
            })
        };
        let conflicts = |index: usize, at| {
            raw.loan_invalidated_at
                .iter()
                .any(|&(p, k)| p == table.start_index(at) && k.as_usize() == index)
        };
        let defined = |l, at| raw.var_defined_at.contains(&(l, table.mid_index(at)));
        for (i, &loc) in self.path.iter().enumerate() {
            if loc != it.next {
                continue;
            }
            if i < 2
                || self.path[i - 2] != it.direct.0
                || self.path[i - 1] != it.reservation.0
                || !defined(it.direct.1, it.direct.0)
                || !defined(it.reservation.1, it.reservation.0)
                || !self.live.uses(it.direct.1, it.reservation.0)
                || !self.live.uses(it.reservation.1, it.next)
            {
                return Err(bad(i, "receiver succession"));
            }
            let (a, r, first) = self.reserve(h, i - 2, issues)?;
            let (b, s, second) = self.reserve(h, i - 1, issues)?;
            let &(point, formal) = terminal.get(&arg).ok_or(bad(i, "receiver formal"))?;
            if first.is_some()
                || second.is_some()
                || a == b
                || !outlives(r, base, it.direct.0)
                || !outlives(base, s, it.reservation.0)
                || !outlives(s, arg, it.reservation.0)
                || point != table.mid_index(loc).as_usize()
                || !conflicts(a, it.direct.0)
                || !conflicts(b, it.reservation.0)
                || self.origins.get(&it.direct.1) != Some(&BTreeSet::from([a]))
                || self.origins.get(&it.reservation.1) != Some(&BTreeSet::from([a, b]))
            {
                return Err(bad(i, "iterator address chain"));
            }
            let mut calls = self.events(i);
            let call = calls.next().ok_or(bad(i, "next call"))?;
            if calls.next().is_some() || !matches!(h.events[call].action, Next { .. }) {
                return Err(bad(i, "delivery by next"));
            }
            self.evidence.receivers.push(Receiver {
                call,
                address: Witness {
                    index: a,
                    reserve: position(it.direct.0),
                },
                reservation: Witness {
                    index: b,
                    reserve: position(it.reservation.0),
                },
                formal,
            });
        }
        Ok(2 * self.evidence.receivers.len())
    }

    pub(super) fn check_receivers(&self) -> Check<()> {
        let Some(it) = self.iterator else {
            return Ok(());
        };
        for pair in &self.evidence.receivers {
            let step = self.points[pair.call] - 1;
            if step < self.paid {
                continue;
            }
            let a = pair.address.index;
            let b = pair.reservation.index;
            let returned = self
                .path
                .get(step + 1)
                .ok_or(bad(step, "missing next return"))?;
            for (loc, first, second) in [
                (it.direct.0, false, false),
                (it.reservation.0, true, false),
                (it.next, true, true),
                (*returned, false, false),
                (it.dispatch, false, false),
            ] {
                let active = &self
                    .evidence
                    .at
                    .get(&loc)
                    .ok_or(bad(step, "missing phase of next"))?
                    .before;
                if active.contains(&a) != first || active.contains(&b) != second {
                    return Err(bad(step, "private receiver lifetime"));
                }
            }
        }
        Ok(())
    }
}
