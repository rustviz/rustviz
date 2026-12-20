//! A pattern such as (s, n) can move one field and copy the next.
//! Prove each read independently, including dereferences of a yielded
//! reference. A binding's type or the destructor of the tuple is not
//! evidence for the mode of a particular read.
use super::*;

impl Compiler<'_, '_> {
    fn direct_item_read(&self, p: &Proven) -> Option<(Location, Location, Pass)> {
        let Fact::Handoff { delivery: d } = p.fact() else {
            return None;
        };
        let (ItemOrigin::Projection { part, producer, .. }, Recipient::Binding { dest, root }) =
            (&d.origin, &d.destination)
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(read)) = p.domain.witness else {
            return None;
        };
        if d.source_side
            || d.receipt
            || d.extracted
            || d.parcel.is_some()
            || d.reborrow.is_some()
            || d.binding_read.is_some()
            || d.operand.is_some()
            || !d.components.is_empty()
            || !d.selection.is_empty()
            || d.read != read
            || p.route() != [*producer, read]
            || d.definitions != [*producer]
            || !matches!(d.mode, Pass::Move | Pass::Copy)
        {
            return None;
        }
        let (out, Rvalue::Use(op)) = self.assignment(read)? else {
            return None;
        };
        let local = out.as_local()?;
        let src = op.place()?;
        // Downcast(Some).0 is the entire item. Only a projection
        // beyond it needs this additional transfer statement.
        if src.projection.len() <= 2
            || !self.mir.local_decls[local].is_user_variable()
            || dest.id != PlaceId::local(local)
            || &dest.id != root
            || d.input.as_ref() != Some(&part.id)
            || part.id != PlaceId::new(self.tcx, src)
            || self.passing(op)? != d.mode
            || self.checked_next(self.branch(read)?, true)? != *producer
        {
            return None;
        }
        // Match the path as well as the producer. In particular, a
        // field read through &T copies from T, not from the reference.
        let (origin, via) = self.desugared_item(src, read)?;
        (origin == d.origin && via == [*producer]).then_some((*producer, read, d.mode))
    }

    pub(super) fn item_parts(&self, proofs: &mut [Proven]) {
        if self.iterators.is_empty() {
            return;
        }
        for p in proofs {
            if let Some((producer, read, mode)) = self.direct_item_read(p) {
                p.execution.iterator_part = true;
                p.evidence.push_str(&format!(
                    "; iterator item from {producer:?} on Some, component {mode:?} at {read:?}"
                ));
            }
        }
    }
}
