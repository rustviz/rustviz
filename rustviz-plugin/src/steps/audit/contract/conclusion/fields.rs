//! Check the inventory by deletion. Every visible reason must
//! consume all and only its witnesses, every local reason must
//! be accounted for. Dates of moves count occurrences while
//! dates of restrictions count ends.
use super::*;

impl JointEvidence {
    pub(super) fn fields(&self, a: &Across, local: &[&Line]) -> Result<()> {
        let mut needed = false;
        let mut lost = BTreeMap::<&String, (BTreeSet<usize>, u64)>::new();
        let mut loans = vec![];
        let mut readable = BTreeSet::<&String>::new();
        let mut movable = BTreeSet::<&String>::new();
        let mut refill = BTreeSet::<&String>::new();
        for (bit, &line) in bits(self.arrivals).zip(local) {
            match line {
                Line::MissingRoot {
                    field,
                    owner,
                    moved,
                    ..
                } => {
                    ensure!(*field == a.name, "another member lost its parent");
                    needed = true;
                    if let Some(date) = moved {
                        let (dates, on) = lost.entry(owner).or_default();
                        dates.insert(*date);
                        *on |= bit;
                    }
                }
                Line::Record(r) => {
                    ensure!(r.name == a.name, "inventory of another record");
                    needed = true;
                    for (path, n) in &r.missing {
                        let (dates, on) = lost.entry(path).or_default();
                        dates.insert(*n);
                        *on |= bit;
                    }
                    for loan in &r.loans {
                        for holder in &loan.holders {
                            loans.push((bit, loan, holder));
                        }
                    }
                    readable.extend(&r.readable);
                    movable.extend(&r.movable);
                    refill.extend(&r.refill);
                }
                _ => {}
            }
        }
        ensure!(needed == a.fields.is_some(), "missing or extra inventory");
        let Some(fields) = &a.fields else {
            ensure!(self.field_moves.is_empty(), "unmentioned move");
            return Ok(());
        };
        ensure!(
            a.restrictions.is_empty() && !a.opposite,
            "ambiguous path of a loan"
        );
        for (name, movement) in &fields.missing {
            let (dates, on) = lost.remove(name).context("unearned loss")?;
            let hits = self
                .field_moves
                .get(name)
                .copied()
                .context("uncited move")?;
            ensure!(
                movement.vacant == on
                    && on != 0
                    && on & !hits == 0
                    && hits & !self.arrivals == 0
                    && movement.occurred
                        == Coverage {
                            arrivals: self.arrivals,
                            on: hits
                        }
                    && dates.into_iter().eq(movement.lines.iter().copied()),
                "wrong certainty of a field move"
            );
        }
        ensure!(
            lost.is_empty() && self.field_moves.len() == fields.missing.len(),
            "missing field move"
        );
        for claim in &fields.loans {
            let mut dates = BTreeSet::new();
            let mut owed = 0;
            let mut indirect = false;
            loans.retain(|&(bit, loan, holder)| {
                if loan.access != claim.access
                    || claim.holder != *holder
                    || loan.place != claim.place
                {
                    return true;
                }
                owed |= bit;
                indirect |= loan.indirect
                    || (loan.holders.len() > 1 && loan.access.kind == BorrowKind::Mutable);
                dates.insert(loan.until);
                false
            });
            ensure!(
                owed != 0
                    && claim.coverage
                        == Coverage {
                            arrivals: self.arrivals,
                            on: owed
                        }
                    && indirect == claim.indirect
                    && dates.into_iter().eq(claim.until.iter().copied()),
                "wrong grant or holder at a break"
            );
        }
        ensure!(loans.is_empty(), "missing field loan");
        for (mut due, names) in [
            (readable, &fields.readable),
            (movable, &fields.movable),
            (refill, &fields.refill),
        ] {
            for field in names {
                ensure!(due.remove(field), "wrong offer on a field");
            }
            ensure!(due.is_empty(), "omitted field offer");
        }
        Ok(())
    }
}
