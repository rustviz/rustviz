//! Connect the rows of the position table. A back edge can
//! change the receipts and the number of leaves it leads to.
//! Neither endpoint borrows the mask of the other.
use super::*;
#[cfg(test)]
mod tests;
use crate::steps::page::describe::construction::{fresh, Mount};

impl<'h> Table<'h> {
    pub(in crate::steps::page) fn for_paths(
        file: &File,
        f: &Function,
        paths: &'h Paths<History>,
    ) -> Result<Self> {
        if f.iteration.is_none() {
            return Self::ordinary(file, f, paths);
        }
        let mut arrivals = vec![];
        for (entry, (tree, exits)) in paths.entries().enumerate() {
            for (path, dest) in tree.iter().zip(exits) {
                let h = &path.value;
                let p = h.piece.as_ref().context("missing visit")?;
                ensure!(
                    (entry == 0) == p.from.is_none() && p.to.is_some() == dest.is_some(),
                    "wrong entrance or exit"
                );
                arrivals.push(Arrival {
                    entry,
                    history: h,
                    first: h.first(),
                });
            }
        }
        Self::new(file, f, arrivals)
    }

    pub(super) fn check_entries(&self, f: &Function) -> Result<()> {
        let Some(s) = &f.iteration else { return Ok(()) };
        let mut initial = 0;
        let mut heads = 0;
        let mut leaving = 0;
        for (r, a) in self.rows() {
            let h = a.history;
            let p = h.piece.as_ref().context("no loop boundary")?;
            ensure!(
                p.from.into_iter().chain(p.to).all(|site| site == s.keyword),
                "different loop on one edge"
            );
            if a.entry == 0 {
                initial |= r.bit();
            } else {
                heads |= r.bit();
                if p.to.is_none() {
                    leaving |= r.bit();
                }
                if let Some(d) = p.departure {
                    ensure!(
                        d.target == s.keyword
                            && if p.to.is_some() {
                                s.continues.contains(&d.site)
                            } else {
                                s.breaks.contains(&d.site)
                            },
                        "unresolved jump"
                    );
                    self.date(r, Local::Break)?;
                }
                let Some(test) = s.test else {
                    ensure!(
                        p.to.is_some() || p.departure.is_some(),
                        "plain loop without a continuation"
                    );
                    continue;
                };
                let turn = h
                    .turns
                    .iter()
                    .position(|t| t.fork.test == test)
                    .context("missing test")?;
                let d = self.date(r, Local::Split(turn))?;
                ensure!(
                    self.columns[d].visits.get(r) == Some(&Local::Split(turn)),
                    "test on another row"
                );
            }
        }
        // A main-list position belongs to the prelude, the
        // head (all of a plain loop), or the continuation.
        // Structure checked each proper arm.
        for &d in &self.structure.main {
            let domain = self.crossing(d);
            ensure!(
                [initial, heads, leaving, self.continuing(heads, 0, d)].contains(&domain)
                    || matches!(self.columns[d].position.role, Operation::Join(_)),
                "partial visit at {:?}",
                self.columns[d].position
            );
        }
        Ok(())
    }

    pub(in crate::steps::page::branch) fn controls(
        &self,
        f: &Function,
    ) -> Result<super::super::repeat::Holdings> {
        use super::super::repeat::{Holdings, StrokeStart};
        let mut states = Holdings::default();
        for (_, a) in self.rows() {
            if a.entry != 0 {
                states.control(a.history, StrokeStart::Head, a.first);
                if let Some(d) = a
                    .history
                    .piece
                    .as_ref()
                    .filter(|p| p.to.is_none())
                    .and_then(|p| p.departure)
                {
                    states.control(a.history, StrokeStart::Leave, d.end);
                }
            }
        }
        for c in &self.columns {
            let Operation::Join(site) = c.position.role else {
                continue;
            };
            let positions = c.visits.partition(|r, &local| {
                let Local::Join(i) = local else {
                    unreachable!()
                };
                let h = self.history(r);
                let p = h.piece.as_ref()?;
                let turn = &h.turns[i];
                // The loop itself dispatches without rejoining.
                let mark = if f
                    .iteration
                    .as_ref()
                    .is_some_and(|s| s.test == Some(turn.fork.test))
                {
                    let arm = if turn.arm == 0 {
                        StrokeStart::Enter
                    } else {
                        StrokeStart::Leave
                    };
                    (arm, turn.start)
                } else if p
                    .departure
                    .is_some_and(|d| site.0 < d.site.start && d.site.end <= site.1)
                {
                    return None;
                } else {
                    (StrokeStart::Join(site.0), turn.end)
                };
                Some(mark)
            })?;
            for (at, visits) in positions {
                for (r, &cut) in visits.iter() {
                    states.control(self.history(r), at, cut);
                }
            }
        }
        Ok(states)
    }

    // Packing an assembly in the receiving column requires
    // unanimous permission at the build. Save each row's actual
    // write even if local event numbers differ across arms.
    pub(in crate::steps::page) fn mounts(&self, f: &Function) -> Vec<BTreeMap<Id, Mount>> {
        let mut out: Vec<_> = self.rows().map(|_| BTreeMap::new()).collect();
        let mut heads = vec![];
        for c in &self.columns {
            if let Operation::Build(head) = c.position.role {
                heads.push((head, &c.visits));
            }
        }
        heads.sort_by_key(|&(head, _)| head);
        let mut number = 0;
        for (_, visits) in heads {
            let proposals = visits.map(|r, &local| {
                let Local::Event(k) = local else {
                    unreachable!()
                };
                let h = self.history(r);
                let Action::Build { site, fields, .. } = &h.events[k].action else {
                    unreachable!()
                };
                (k, fresh(f, h, k, *site, fields))
            });
            let packed = proposals.supporting(|_, (_, m)| m.is_some()) == visits.ways;
            if !packed {
                number += 1;
            }
            for (r, &(k, m)) in proposals.iter() {
                let mount = if packed {
                    m.unwrap()
                } else {
                    Mount::Number(number)
                };
                out[r.0].insert(k, mount);
            }
        }
        out
    }
}
