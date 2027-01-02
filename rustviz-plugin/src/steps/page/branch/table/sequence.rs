//! A payment selects one position on this row. The order of
//! positions comes from the table. At a position, mark the
//! operation before its consequences, in the plan's local order.
use super::*;
use crate::steps::page::model::{Fact, Moment};
use history::{Cause, Element, End};

pub(in crate::steps::page::branch) struct Sequence<'a, 'h> {
    table: &'a Table<'h>,
    row: Row,
}

impl<'h> Table<'h> {
    pub(in crate::steps::page::branch) fn sequence(&self, i: usize) -> Sequence<'_, 'h> {
        Sequence {
            table: self,
            row: Row(i),
        }
    }

    // The named destructions have no separate position. Give
    // each the date of the installation or closing that pays it.
    pub(super) fn destructions(&mut self) -> Result<()> {
        for (i, a) in self.arrivals.iter().enumerate() {
            let h = a.history;
            let mut closing = BTreeMap::new();
            for (j, c) in h.closes.iter().enumerate() {
                for &s in &c.slots {
                    closing.insert(s, Local::Close(j));
                }
            }
            let mut next = BTreeMap::new();
            for (id, e) in h.events.iter().enumerate().skip(a.first).rev() {
                let place = match e.action {
                    Action::Write { target, .. } => {
                        next.insert(target.slot, Local::Event(id));
                        continue;
                    }
                    Action::Drop {
                        cause: Cause::Replace(s),
                        ..
                    } => *next.get(&s).context("missing installation")?,
                    Action::Drop {
                        cause: Cause::Exit(s),
                        ..
                    } => *closing.get(&s).context("missing close")?,
                    _ => continue,
                };
                let date = self.date(Row(i), place)?;
                ensure!(
                    self.dates[i].insert(Local::Event(id), date).is_none(),
                    "a named destruction has its own position"
                );
            }
        }
        Ok(())
    }
}

impl<'h> Sequence<'_, 'h> {
    pub(in crate::steps::page::branch) fn history(&self) -> &'h History {
        self.table.history(self.row)
    }

    pub(in crate::steps::page::branch) fn departure(&self) -> Result<Date> {
        self.table.date(self.row, Local::Break)
    }
    pub(in crate::steps::page::branch) fn split(&self, i: usize) -> Result<Date> {
        self.table.date(self.row, Local::Split(i))
    }
    pub(in crate::steps::page::branch) fn join(&self, i: usize) -> Result<Date> {
        self.table.date(self.row, Local::Join(i))
    }

    // Also return the local cut just after the mark. An
    // installation packed into it can advance the cut further.
    pub(in crate::steps::page::branch) fn payment(
        &self,
        fact: Fact,
        m: &Moment,
        closes: &mut impl Iterator<Item = usize>,
    ) -> Result<(Date, Id)> {
        let h = self.history();
        let (local, cut) = match fact {
            Fact::End(_) => {
                let i = closes.next().context("extra close")?;
                (Local::Close(i), h.closes[i].cut)
            }
            Fact::TestEnd(..) => {
                let k = m.dots[0].drop.context("missing tested temporary")?;
                (Local::Event(k), k + 1)
            }
            Fact::Element(id, n) => {
                let Action::Build { fields, .. } = &h.events[id].action else {
                    bail!("no assembly")
                };
                let Element::Constant { cut, .. } = fields[n].element else {
                    bail!("no constant")
                };
                (Local::Element(id, n), cut)
            }
            Fact::Event(k) if self.table.dates[self.row.0].contains_key(&Local::Literal(k)) => {
                (Local::Literal(k), k)
            }
            Fact::Event(k) | Fact::Direct(k, _) => (Local::Event(k), k + 1),
            Fact::Release(r) => match h.shared.ends[r].point {
                End::Use(u) => (Local::Event(u.after), u.after + 1),
                End::Entry { turn, .. } => (Local::Entrance(turn), h.turns[turn].start),
            },
            _ => bail!("no position for {fact:?}"),
        };
        let date = self.table.date(self.row, local)?;
        Ok((date, cut))
    }
}
