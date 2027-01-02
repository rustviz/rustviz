//! Reads and writes through pointers, and transfers needing two dots.
use super::*;
use written::Place;

impl Contract {
    // An arrow ending at a star delivers the inner value.
    pub(super) fn receives(&self, h: &Facts<'_>, write: Id, slot: Slot) -> Result<Kind> {
        if let Some(s) = h.events[write].action.destination_field() {
            ensure!(
                match h.events[write].action {
                    Action::Store { target, .. } =>
                        target.slot == slot
                            && h.indirect.contains_key(&write)
                            && matches!(self.columns[slot].kind, Kind::Mutable(_)),
                    Action::WriteField { target, .. } =>
                        target.slot == slot
                            && !h.indirect.contains_key(&write)
                            && matches!(self.columns[slot].kind, Kind::Value(_)),
                    _ => false,
                },
                "wrong field route"
            );
            return Ok(s.ty.clone());
        }
        let ty = &self.columns[slot].kind;
        if !h.indirect.contains_key(&write) {
            return Ok(ty.clone());
        }
        let Kind::Mutable(base) = ty else {
            bail!("indirect write to nonmutable reference")
        };
        Ok(Kind::Value(base.clone()))
    }

    pub(super) fn load(
        &mut self,
        h: &Facts<'_>,
        id: Id,
        usage: ReadFor,
        target: Option<(Site, Option<Site>)>,
    ) -> Result<()> {
        let Action::Load {
            source, ref field, ..
        } = h.events[id].action
        else {
            bail!("missing indirect read")
        };
        let (p, link) = h.indirect.get(&id).context("missing pointer")?;
        let word = Sentence::event(id, Claim::IndirectCopy(p.clone(), usage), source.token)
            .to(field.as_ref().map(|f| f.token))
            .to(target.map(|t| t.0))
            .to(target.and_then(|t| t.1))
            .with_sites(link);
        let column = &mut self.columns[self.places.column(source.subject(field.as_ref()))];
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
        ensure!(event.row <= finish, "receipt before input");
        let via = h.indirect.get(&write);
        let target_field = h.events[write].action.destination_field();
        let (_, dest, kind) = self.operand(target, target_field);
        let field = event.action.selection().map(|(_, f)| f);
        let link = target_field.map(|f| f.token);
        let (from, claim) = match event.action {
            Action::Load {
                source,
                ref result,
                direct: None,
                implicit: false,
                ..
            } => {
                let separate = event.row != finish || h.saved.contains(&read);
                if via.is_some() || separate {
                    ensure!(read + 1 == write, "separated load and assignment");
                }
                if !separate {
                    return Ok(None);
                }
                self.load(h, read, ReadFor::Assignment, Some((target.token, link)))?;
                let (_, pointer, _) = self.operand(source, field);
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
                let (slot, name, ty) = self.operand(source, field);
                let col = &mut self.columns[slot];
                let moves = *mode == Mode::Move;
                let sent = Sentence::event(
                    read,
                    Claim::ForAssignment(name.clone(), moves),
                    source.token,
                )
                .to(field.map(|f| f.token))
                .to(Some(target.token))
                .to(link);
                col.add(
                    read,
                    event.row,
                    sent,
                    if moves { Access::None } else { col.full },
                );
                let receipt = match via {
                    Some((p, _)) => Claim::IndirectWrite(p.clone(), ty, WriteFrom::Value(name)),
                    None => Claim::Received(name, dest),
                };
                (source, receipt)
            }
            Action::Borrow { source, access, .. } if event.row != finish => {
                let (slot, name, _) = self.operand(source, field);
                let col = &mut self.columns[slot];
                let sent = Sentence::event(
                    read,
                    Claim::BorrowForAssignment(name, access.named(field.is_some())),
                    source.token,
                )
                .to(field.map(|f| f.token))
                .to(Some(target.token))
                .to(link);
                col.add(read, event.row, sent, col.full);
                (source, Claim::Assigned(dest, kind))
            }
            _ => return Ok(None),
        };
        Ok(Some(
            Sentence::event(write, claim, from.token)
                .to(event.action.selection().map(|(_, s)| s.token))
                .to(Some(target.token))
                .to(h.events[write].action.destination_field().map(|s| s.token))
                .with_sites(via.map_or(&[][..], |p| p.1.as_slice())),
        ))
    }
}
