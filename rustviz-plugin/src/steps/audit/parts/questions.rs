//! Check each attempted use on its own. An additional take is
//! propagated to the first dependent operation, not to the last use.
//! A reference read asks for its original issue back to its supply.
use super::*;

pub(super) struct Cut<'a> {
    pub at: Break,
    pub receipts: &'a [Receipt],
    pub loans: &'a BTreeMap<Slot, Loan>,
    pub uses: &'a [Vec<Slot>],
    pub active: &'a BTreeSet<Slot>,
    pub absent: &'a BTreeSet<usize>,
    pub mutable: bool,
    pub fields: usize,
}

impl Cut<'_> {
    pub fn check(&self) -> Result<Gap> {
        let mut answers = vec![];
        for p in std::iter::once(Place::Root(0))
            .chain((0..self.fields).map(Place::Field))
            .chain((1..=self.at.after).map(Place::Root))
        {
            let mut losses = vec![];
            let mut keepers = vec![];
            let mut demand = None;
            let mut read = true;
            let mut take = true;
            let mut assign = self.mutable;
            let mut exclusive = self.mutable;
            if let Place::Root(slot @ 1..) = p {
                exclusive = false;
                assign = false;
                if let Some(issue) = self.receipts[slot - 1].issue {
                    if let Some(lost) = self.loans[&issue].loss.filter(|&k| k <= self.at.after) {
                        losses.push(lost);
                        read = false;
                        take = false;
                    }
                }
            } else {
                let overlaps = |k| p == Place::Root(0) || p == Place::Field(k);
                for &k in self.absent.iter().filter(|&&k| overlaps(k)) {
                    read = false;
                    take = false;
                    exclusive = false;
                    losses.push(
                        self.receipts[..self.at.after]
                            .iter()
                            .find(|r| r.mode == Mode::Move && r.field == k)
                            .context("hole without taker")?
                            .into,
                    );
                }
                let mut live = BTreeSet::new();
                for r in &self.receipts[..self.at.after] {
                    let Some(issue) = r.issue else { continue };
                    if let Some(&next) = self.uses[r.into].iter().find(|&&i| i > self.at.after) {
                        live.insert(issue);
                        if overlaps(r.field) {
                            keepers.push(Keeper {
                                issue,
                                holder: r.into,
                                next,
                            });
                            take = false;
                            assign = false;
                            exclusive = false;
                        }
                    }
                }
                ensure!(&live == self.active, "holder and live loan disagree");
                keepers.sort_by_key(|k| (self.loans[&k.issue].field, k.issue, k.holder));
                for r in &self.receipts[self.at.after..] {
                    if let Place::Field(k) = r.from {
                        if overlaps(k) {
                            demand = Some(r.into);
                            take = false;
                            break;
                        }
                    }
                }
            }
            answers.push(Answer {
                place: p,
                read,
                mutable: exclusive,
                take,
                assign,
                losses,
                keepers,
                demand,
            });
        }
        Ok(Gap {
            at: self.at,
            answers,
        })
    }
}
