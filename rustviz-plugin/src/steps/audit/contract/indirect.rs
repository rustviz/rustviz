//! Reads and writes through pointers, and transfers needing two dots.
use super::*;
use written::Place;

impl Contract {
    // An arrow ending at a star delivers the inner value.
    pub(super) fn receives(&self, h: &Facts<'_>, write: Id, slot: Slot) -> Result<Kind> {
        let ty = &self.columns[slot].kind;
        if !h.indirect.contains_key(&write) {
            return Ok(ty.clone());
        }
        let Kind::Mutable(base) = ty else {
            bail!("indirect write to nonmutable reference")
        };
        Ok(Kind::Value(base.clone()))
    }

    pub(super) fn index(
        &mut self,
        h: &Facts<'_>,
        f: &Function,
        id: Id,
        key: &Input,
        seen: &mut BTreeSet<Id>,
    ) -> Result<()> {
        let ty = match *key {
            Input::Constant => return Ok(()),
            Input::Computed(k) => Self::calculated(h, k, id, seen)?.0,
            Input::From(k) => {
                ensure!(k < id && seen.insert(k), "index late or used twice");
                let ty = supply(f, h.events, k)?.clone();
                match h.events[k].action {
                    Action::Read {
                        source,
                        mode: Mode::Copy,
                        ..
                    } => {
                        let col = &mut self.columns[source.slot];
                        let word = Sentence::event(k, Claim::Read(col.label.clone()), source.token);
                        col.add(k, h.events[k].row, word, col.full);
                    }
                    Action::Load {
                        implicit: false, ..
                    } => self.load(h, k, ReadFor::Calculation, None)?,
                    Action::Call { .. } => {}
                    _ => bail!("wrong supplier of index"),
                }
                ty
            }
        };
        ensure!(ty == Kind::Value(Ground::Usize), "wrong index type");
        Ok(())
    }

    pub(super) fn load(
        &mut self,
        h: &Facts<'_>,
        id: Id,
        usage: ReadFor,
        target: Option<Site>,
    ) -> Result<()> {
        let Action::Load { source, .. } = h.events[id].action else {
            bail!("missing indirect read")
        };
        let (p, link) = h.indirect.get(&id).context("missing pointer")?;
        let word = Sentence::event(id, Claim::IndirectCopy(p.clone(), usage), source.token)
            .to(target)
            .with_sites(link);
        let column = &mut self.columns[source.slot];
        column.add(id, h.events[id].row, word, column.full);
        Ok(())
    }

    // A transfer between columns needs one height. Otherwise charge
    // the source now and return a separate sentence for the write.
    pub(super) fn saved(
        &mut self,
        h: &Facts<'_>,
        read: Id,
        write: Id,
        target: Place,
    ) -> Result<Option<Sentence>> {
        // On a leg the supply of an adjusted address has its own
        // stamp. Its transfer is checked at that stamp.
        if self.deliveries.contains_key(&write) {
            return Ok(None);
        }
        let event = &h.events[read];
        let finish = h.events[write].row;
        // This is the exact Input::From of the write. A copied
        // operand survives the end of the loan used to read it.
        ensure!(read < write && event.row <= finish, "receipt before input");
        let via = h.indirect.get(&write);
        let dest = self.columns[target.slot].label.clone();
        let (from, claim) = match event.action {
            Action::Load {
                source,
                ref result,
                direct: None,
                implicit: false,
                ..
            } => {
                let separate = event.row != finish || h.saved.contains(&read);
                if !separate {
                    return Ok(None);
                }
                self.load(h, read, ReadFor::Assignment, Some(target.token))?;
                let pointer = self.columns[source.slot].label.clone();
                ensure!(
                    *result == self.receives(h, write, target.slot)?,
                    "different saved copy type"
                );
                let receipt = match via {
                    Some((p, _)) => {
                        Claim::IndirectWrite(p.clone(), result.clone(), WriteFrom::Saved(pointer))
                    }
                    None => Claim::SavedCopy {
                        pointer,
                        owner: dest,
                    },
                };
                (source, receipt)
            }
            Action::Read {
                source, ref mode, ..
            } if event.row != finish => {
                let col = &mut self.columns[source.slot];
                let name = col.label.clone();
                let moves = *mode == Mode::Move;
                let sent = Sentence::event(
                    read,
                    Claim::ForAssignment(name.clone(), moves),
                    source.token,
                )
                .to(Some(target.token));
                col.add(
                    read,
                    event.row,
                    sent,
                    if moves { Access::None } else { col.full },
                );
                let receipt = match via {
                    Some((p, _)) => {
                        Claim::IndirectWrite(p.clone(), col.kind.clone(), WriteFrom::Value(name))
                    }
                    None => Claim::Received(name, dest),
                };
                (source, receipt)
            }
            Action::Borrow { source, access, .. } if event.row != finish => {
                let col = &mut self.columns[source.slot];
                let sent = Sentence::event(
                    read,
                    Claim::BorrowForAssignment(
                        col.label.clone(),
                        access,
                        h.shared.returned.contains(&read),
                    ),
                    source.token,
                )
                .to(Some(target.token));
                col.add(read, event.row, sent, col.full);
                (
                    source,
                    Claim::Assigned(dest, self.columns[target.slot].kind.clone()),
                )
            }
            _ => return Ok(None),
        };
        Ok(Some(
            Sentence::event(write, claim, from.token)
                .to(Some(target.token))
                .with_sites(via.map_or(&[][..], |p| p.1.as_slice())),
        ))
    }
}
