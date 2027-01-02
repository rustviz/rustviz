//! Derive obligations place by place. A move may have happened
//! before the split, including on an arrival on which the hole
//! was repaired. Count its written occurrence on that arrival too.
use super::*;
use crate::steps::words::{FieldLoan, FieldReasons};

impl Arrivals<'_> {
    pub(super) fn fields(
        &self,
        f: &Function,
        root: Slot,
        visits: &[(&Facts<'_>, &Contract)],
        forks: &BTreeMap<usize, Fork>,
        occurrences: &Occurrences,
        proof: &mut JointEvidence,
    ) -> Result<Box<FieldReasons>> {
        let mut result = Box::<FieldReasons>::default();
        let b = &f.bindings[root];
        let mut holes = BTreeMap::<String, Losses>::new();
        let mut products = vec![];
        let mut keys = BTreeSet::new();
        for &(bit, w) in &self.reasons {
            let h = visits[bit.trailing_zeros() as usize].0;
            let Fact::Gap(k, _) = w.fact else {
                bail!("undated question")
            };
            let g = &h.gaps[k];
            let record = g
                .answer(history::Subject::root(root))
                .context("missing parent")?;
            let mut lost = |name: &String, date: usize| -> Result<()> {
                let state = if *name == b.label {
                    record.state
                } else {
                    let prefix = format!("{}.", b.label);
                    let path = name
                        .strip_prefix(&prefix)
                        .context("not part of this record")?;
                    let i = b
                        .members
                        .iter()
                        .position(|m| m.name == path)
                        .context("missing member")?;
                    record.fields[i].state
                };
                let State::Moved(id) = state else {
                    bail!("no move on this path")
                };
                ensure!(h.events[id].row == date, "wrong move date");
                holes
                    .entry(name.clone())
                    .or_default()
                    .observe(bit, h, root, state)
            };
            match line(w)? {
                Line::Record(r) => {
                    for (name, when) in &r.missing {
                        lost(name, *when)?;
                    }
                    products.push((bit, r.as_ref()));
                    for loan in &r.loans {
                        for holder in &loan.holders {
                            keys.insert((&loan.place, loan.access, holder));
                        }
                    }
                }
                Line::MissingRoot {
                    owner,
                    moved: Some(n),
                    ..
                } => lost(owner, *n)?,
                _ => {}
            }
        }
        for (name, loss) in holes {
            let m = loss
                .moves(self.ways, visits.len(), forks, occurrences)?
                .context("unwitnessed vacancy")?;
            proof.field_moves.insert(name.clone(), m.occurred.on);
            result.missing.push((name, m));
        }
        for member in &b.members {
            let label = format!("{}.{}", b.label, member.name);
            if products.iter().any(|(_, r)| r.readable.contains(&label)) {
                result.readable.push(label.clone());
            }
            if products.iter().any(|(_, r)| r.movable.contains(&label)) {
                result.movable.push(label.clone());
            }
            if products.iter().any(|(_, r)| r.refill.contains(&label)) {
                result.refill.push(label);
            }
        }
        for (place, access, holder) in keys {
            let mut until = BTreeSet::new();
            let mut indirect = false;
            let mut on = 0;
            for &(bit, p) in &products {
                for l in &p.loans {
                    if l.place == *place && l.access == access && l.holders.contains(holder) {
                        on |= bit;
                        until.insert(l.until);
                        if l.indirect
                            || (l.access.kind == history::BorrowKind::Mutable
                                && l.holders.len() != 1)
                        {
                            indirect = true;
                        }
                    }
                }
            }
            result.loans.push(FieldLoan {
                place: place.clone(),
                holder: holder.clone(),
                access,
                indirect,
                coverage: Coverage {
                    arrivals: self.ways,
                    on,
                },
                until: until.into_iter().collect(),
            });
        }
        Ok(result)
    }
}
