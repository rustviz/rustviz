//! A negative answer for a product needs the particular paths that
//! explain it. Read permission and the offers for intact siblings
//! have already been intersected at this edit, independently for
//! each subtree.
use super::*;
use crate::steps::words::{FieldLoan, FieldReasons};

impl Table<'_> {
    pub(super) fn field_reasons(
        &self,
        f: &Function,
        at: Date,
        col: Slot,
        entries: &On<Interval>,
    ) -> Result<Box<FieldReasons>> {
        let root = self.groups.place(col).slot;
        let b = &f.bindings[root];
        let mut holes = BTreeMap::<String, States>::new();
        let mut readable = BTreeSet::new();
        let mut movable = BTreeSet::new();
        let mut refill = BTreeSet::new();
        let mut holders = BTreeMap::new();
        for (r, i) in entries.iter() {
            let h = self.history(r);
            let Local::Question(k) = self.columns[at]
                .visits
                .get(r)
                .copied()
                .context("unknown break")?
            else {
                bail!("missing edit")
            };
            let g = &h.gaps[k];
            let Claim::AtBreak(line, _) = &i.word.claim else {
                bail!("not a break")
            };
            match line {
                Line::MissingRoot {
                    owner,
                    moved: Some(_),
                    ..
                } => {
                    let a = g.answer(self.groups.place(col)).context("missing child")?;
                    holes
                        .entry(owner.clone())
                        .or_default()
                        .add(self, r, a.state)?;
                }
                Line::Record(v) => {
                    let parent = g
                        .answer(history::Subject::root(root))
                        .context("absent parent")?;
                    for (name, _) in &v.missing {
                        let index = b
                            .members
                            .iter()
                            .position(|p| crate::steps::words::part(&b.label, &p.name) == *name)
                            .context("unknown field")?;
                        holes.entry(name.clone()).or_default().add(
                            self,
                            r,
                            parent.fields[index].state,
                        )?;
                    }
                    readable.extend(v.readable.iter().cloned());
                    movable.extend(v.movable.iter().cloned());
                    refill.extend(v.refill.iter().cloned());
                    for loan in &v.loans {
                        for holder in &loan.holders {
                            let key = (loan.place.clone(), loan.access, holder.clone());
                            let (on, indirect, dates) =
                                holders.entry(key).or_insert((0u64, false, BTreeSet::new()));
                            *on |= r.bit();
                            *indirect |= loan.indirect
                                || (loan.access.kind == BorrowKind::Mutable
                                    && loan.holders.len() > 1);
                            dates.insert(loan.until);
                        }
                    }
                }
                Line::Borrowed { .. } => bail!("missing path of an active loan"),
                _ => {}
            }
        }
        let mut parts = Box::<FieldReasons>::default();
        for (name, lost) in holes {
            let moved = lost.moves(entries.ways).context("missing field move")?;
            parts.missing.push((name, moved));
        }
        // Keep offers in declaration order even when the first arm
        // mentions a later sibling and the second an earlier one.
        for field in &b.members {
            let name = crate::steps::words::part(&b.label, &field.name);
            if readable.remove(&name) {
                parts.readable.push(name.clone());
            }
            if movable.remove(&name) {
                parts.movable.push(name.clone());
            }
            if refill.remove(&name) {
                parts.refill.push(name);
            }
        }
        ensure!(
            readable.is_empty() && movable.is_empty() && refill.is_empty(),
            "offer on a different path"
        );
        for ((place, access, holder), (on, indirect, until)) in holders {
            parts.loans.push(FieldLoan {
                place,
                access,
                holder,
                indirect,
                coverage: Coverage {
                    arrivals: entries.ways,
                    on,
                },
                until: until.into_iter().collect(),
            });
        }
        Ok(parts)
    }
}
