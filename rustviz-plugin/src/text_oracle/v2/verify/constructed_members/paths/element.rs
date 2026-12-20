//! A vector can already have a proof for an individual element. Refine
//! that exact receipt, so the old and new forms never describe the same
//! movement twice. The list, operand and enclosing definition all have
//! to come from the same evaluation of the standard builder.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    pub(in super::super) fn element_members(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let Fact::Store {
            dest,
            origin:
                Some(StoreOrigin::Element {
                    vector: true,
                    literal: false,
                    operand,
                    read,
                    aggregate,
                    ..
                }),
            stored: Some(stored),
            iterator: false,
        } = p.fact()
        else {
            return None;
        };
        let Supply::Produced { at, normal, .. } = stored.source else {
            return None;
        };
        let outer = p.delivery()?;
        let StoreOrigin::Vector { normal: end, .. } = self.store_origin(outer)? else {
            return None;
        };
        let TerminatorKind::Call { destination, .. } = self.term(outer)? else {
            return None;
        };
        let owner = self.named(*destination)?;
        if owner.id != dest.id
            || !dest.id.projection.is_empty()
            || !self.real_edge(outer, end)
            || !self.real_edge(at, normal)
            || stored.mode != Pass::Move
            || stored.operand != Some(*operand)
            || stored.read != *read
            || stored.definitions != [at]
            || p.execution.reassignment.is_some()
            || p.execution.reborrow.is_some()
        {
            return None;
        }
        let list = self.vector_array(outer)?;
        self.run(list.build, outer)?;
        let (out, Rvalue::Aggregate(kind, fields)) = self.assignment(*read)? else {
            return None;
        };
        let input = fields.iter().nth(*operand)?;
        let (slot, start) = self.prior_member(md, *read, input)?;
        if at != start
            || stored.input != PlaceId::new(self.tcx, slot)
            || self.consumer(start, slot) != Some(*read)
            || PlaceId::new(self.tcx, *out) != *aggregate
            || self.run(start, *read).is_none()
        {
            return None;
        }
        match &dest.components[..] {
            [part @ Component::Array { .. }] => {
                if *read != list.build || self.component(kind, *operand, fields.len())? != *part {
                    return None;
                }
                let StoreOrigin::Vector { .. } = self.store_origin(start)? else {
                    return None;
                };
                let inner = self.vector_array(start)?;
                self.run(inner.build, start)?;
                let mut m = Members {
                    home: Home::Binding(dest.name.clone()),
                    moves: Vec::new(),
                };
                self.members_at(md, outer, inner.build, vec![], true, &mut m);
                // Keep the outer element's independent, already named vec!
                // transfer. State only direct String inputs of this list.
                m.moves.retain(|s| {
                    matches!(s.source, Source::StringCall(_))
                        && matches!(s.into[..], [Component::Array { .. }])
                });
                m.finish(outer)
            }
            [part @ Component::Array { index, .. }, variant @ Component::Variant {
                arity: 1,
                variant_name,
                ..
            }] => {
                let (_, Rvalue::Aggregate(array, ops)) = self.assignment(list.build)? else {
                    return None;
                };
                let (item, def) = self.prior_member(md, list.build, ops.iter().nth(*index)?)?;
                if item != *out
                    || def != *read
                    || self.consumer(def, item) != Some(list.build)
                    || self.component(kind, *operand, fields.len())? != *variant
                    || self.component(array, *index, ops.len())? != *part
                    || self.run(def, list.build).is_none()
                {
                    return None;
                }
                let Source::CloneCall(source) = self.cloned_payload(start)? else {
                    return None;
                };
                let element = format!("{}[{index}]", owner.name);
                Some((
                    Detail::ClonePayload {
                        source,
                        payload: dest.name.clone(),
                        element,
                        variant: variant_name.clone(),
                    },
                    format!(
                        "{start:?} clone -> {slot:?}, {def:?} operand {operand} -> {item:?}, \
                              {:?} input {index}, vec! at {outer:?}",
                        list.build
                    ),
                ))
            }
            _ => None,
        }
    }
}
