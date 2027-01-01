//! Dots and words for reads and writes through pointers.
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
            .to(*link);
        let column = &mut self.columns[source.slot];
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
        let release = h
            .shared
            .ends
            .iter()
            .any(|end| completion(h, end) == (read, usize::MAX));
        let separate = release
            || source.slot == target.slot
            || (!store && target.slot == h.shared.contents[&read].root);
        if store || separate {
            ensure!(
                read + 1 == write && h.events[read].row == h.events[write].row,
                "separated load and assignment"
            );
        }
        if !separate {
            return Ok(false);
        }
        self.load(h, read, ReadFor::Assignment, Some(target.token))?;
        let via = self.columns[source.slot].label.clone();
        let column = &mut self.columns[target.slot];
        let (claim, link) = if let Some((p, link)) = h.indirect.get(&write) {
            (
                Claim::IndirectWrite(p.clone(), result.clone(), WriteFrom::Saved(via)),
                *link,
            )
        } else {
            ensure!(*result == column.kind, "different saved copy type");
            (
                Claim::SavedCopy {
                    pointer: via,
                    owner: column.label.clone(),
                },
                None,
            )
        };
        let word = Sentence::event(write, claim, source.token)
            .to(Some(target.token))
            .to(link);
        column.add(write, h.events[write].row, word, column.full);
        Ok(true)
    }
}
