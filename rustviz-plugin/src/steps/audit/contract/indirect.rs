//! Dots and words for reads and writes through pointers.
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
            .to(*link);
        let column = &mut self.columns[self.places.column(source.subject(field.as_ref()))];
        column.add(id, h.events[id].row, word, column.full);
        Ok(())
    }
    // When a copy cannot share a height with its receipt, charge
    // both dots here. Otherwise the consumer requires one arrow.
    pub(super) fn saved(
        &mut self,
        h: &Facts<'_>,
        read: Id,
        write: Id,
        target: Place,
    ) -> Result<bool> {
        let Action::Load {
            source,
            ref result,
            implicit: false,
            ..
        } = h.events[read].action
        else {
            bail!("no explicit load")
        };
        let store = matches!(h.events[write].action, Action::Store { .. });
        let release = h.shared.ends.iter().any(|end| end.after == read);
        let separate = release
            || source.slot == target.slot
            || (!store && target.slot == h.shared.contents[&read].object.root);
        if store || separate {
            ensure!(
                read + 1 == write && h.events[read].row == h.events[write].row,
                "separated load and assignment"
            );
        }
        if !separate {
            return Ok(false);
        }
        let field = h.events[write].action.destination_field();
        self.load(
            h,
            read,
            ReadFor::Assignment,
            Some((target.token, field.map(|s| s.token))),
        )?;
        let via = self.columns[source.slot].label.clone();
        let (slot, label, kind) = self.operand(target, field);
        let column = &mut self.columns[slot];
        let (claim, link) = if let Some((p, link)) = h.indirect.get(&write) {
            (
                Claim::IndirectWrite(p.clone(), result.clone(), WriteFrom::Saved(via)),
                *link,
            )
        } else {
            ensure!(*result == kind, "different saved copy type");
            (
                Claim::SavedCopy {
                    pointer: via,
                    owner: label,
                },
                None,
            )
        };
        let word = Sentence::event(write, claim, source.token)
            .to(h.events[read].action.selection().map(|(_, s)| s.token))
            .to(Some(target.token))
            .to(field.map(|s| s.token))
            .to(link);
        column.add(write, h.events[write].row, word, column.full);
        Ok(true)
    }
}
